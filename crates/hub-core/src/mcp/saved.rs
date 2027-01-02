//! Only the authenticated manager restores accounts. The system credential
//! store holds a random wrapping key, never a potentially oversized OAuth
//! response. Each authenticated record is bound to its account and revision.
use super::*;
use crate::auth::{Secret, SystemVault, Vault};
use ring::{
    aead,
    rand::{SecureRandom, SystemRandom},
};
use rusqlite::params;
use zeroize::Zeroize;

const LOCKED: Error = Error("VAULT_LOCKED");
const LOST: Error = Error("VAULT_MISSING");
const SLOT: &str = "mcp-accounts-v1";
const STALE: Error = Error("CONNECTION_EXPIRED");
const LOGIN: Error = Error("AUTH_REQUIRED");
static OPEN: Mutex<()> = Mutex::new(());
static RENEW: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

fn load(vault: &mut impl Vault, create: bool) -> Result<Secret> {
    if let Some(key) = vault.read(SLOT)? {
        if key.len() != 32 {
            return Err(LOCKED);
        }
        return Ok(key);
    }
    if !create {
        return Err(LOST);
    }
    let mut key = Zeroizing::new(vec![0; 32]);
    SystemRandom::new().fill(&mut key).map_err(|_| LOCKED)?;
    vault.put(SLOT, &key)?;
    if vault.read(SLOT)?.as_ref() != Some(&key) {
        return Err(LOCKED);
    }
    Ok(key)
}

fn unlock(db: Db) -> JoinHandle<Result<Secret>> {
    tokio::task::spawn_blocking(move || {
        // Serialize first use without holding Hub's database lock over OS I/O.
        let _lock = OPEN.lock().map_err(|_| LOCKED)?;
        let create = !db
            .lock()
            .unwrap()
            .db
            .prepare("SELECT 1 FROM remembered_servers")?
            .exists([])?;
        load(&mut SystemVault::enrolled().map_err(|_| LOCKED)?, create)
    })
}

#[derive(serde::Serialize, serde::Deserialize)]
struct Record {
    provider: String,
    label: String,
    mode: String,
    endpoint: String,
    #[serde(default)]
    trust_reads: bool,
    value: String,
    expires: Option<i64>,
    refresh: Option<oauth::RefreshGrant>,
}
impl Drop for Record {
    fn drop(&mut self) {
        self.value.zeroize()
    }
}

fn cipher(key: &[u8]) -> Result<aead::LessSafeKey> {
    aead::UnboundKey::new(&aead::AES_256_GCM, key)
        .map(aead::LessSafeKey::new)
        .map_err(|_| LOCKED)
}

fn aad(account: &str, rev: &str) -> aead::Aad<String> {
    aead::Aad::from(format!("{SLOT}/{account}/{rev}"))
}

fn seal(key: &[u8], account: &str, rev: &str, c: &Config) -> Result<Vec<u8>> {
    if !c.remember || c.local || c.program.is_some() {
        return Err(BAD);
    }
    let record = Record {
        provider: c.profile.id.to_owned(),
        label: c.label.clone(),
        mode: c.mode.clone(),
        endpoint: c.endpoint.as_ref().ok_or(BAD)?.to_string(),
        trust_reads: c.trust_reads,
        value: c.credential.as_ref().ok_or(BAD)?.stored(),
        expires: c.expires,
        refresh: c.refresh.clone(),
    };
    protect(key, aad(account, rev), &record)
}

// The associated data separates credential records from workflow receipts.
pub(super) fn protect(
    key: &[u8],
    binding: aead::Aad<String>,
    record: &impl serde::Serialize,
) -> Result<Vec<u8>> {
    let mut data = Zeroizing::new(serde_json::to_vec(record)?);
    let mut nonce = [0; 12];
    SystemRandom::new().fill(&mut nonce).map_err(|_| LOCKED)?;
    cipher(key)?
        .seal_in_place_append_tag(
            aead::Nonce::assume_unique_for_key(nonce),
            binding,
            &mut *data,
        )
        .map_err(|_| LOCKED)?;
    let mut output = nonce.to_vec();
    output.extend_from_slice(&data);
    Ok(output)
}

pub(super) fn unprotect<T: serde::de::DeserializeOwned>(
    key: &[u8],
    binding: aead::Aad<String>,
    sealed: Vec<u8>,
) -> Result<T> {
    let mut data = Zeroizing::new(sealed);
    let (nonce, body) = data.split_at_mut_checked(12).ok_or(LOCKED)?;
    let plain = cipher(key)?
        .open_in_place(
            aead::Nonce::try_assume_unique_for_key(nonce).map_err(|_| LOCKED)?,
            binding,
            body,
        )
        .map_err(|_| LOCKED)?;
    Ok(serde_json::from_slice(plain)?)
}

fn unseal(key: &[u8], account: &str, rev: &str, sealed: Vec<u8>) -> Result<Config> {
    let mut r: Record = unprotect(key, aad(account, rev), sealed)?;
    let profile = Profile::reviewed(&r.provider)?;
    let endpoint = net::address(&r.endpoint, false)?;
    if !profile.modes.contains(&r.mode.as_str())
        || (profile.id != "custom.http" && net::address(profile.address, false)? != endpoint)
    {
        return Err(BAD);
    }
    let (header, prefix) = match r.mode.as_str() {
        "key" if profile.id == "chroma.scenario" => ("authorization", "Basic "),
        "key" => profile.header.ok_or(BAD)?,
        "oauth" | "token" => ("authorization", "Bearer "),
        _ => return Err(BAD),
    };
    let credential = Credential::new(header, prefix, r.value.strip_prefix(prefix).ok_or(BAD)?)?;
    if r.mode == "oauth" && r.expires.is_none() {
        return Err(BAD);
    }
    Ok(Config {
        trust_reads: r.trust_reads && profile.id == "custom.http",
        profile,
        endpoint: Some(endpoint),
        label: r.label.clone(),
        mode: r.mode.clone(),
        credential: Some(credential),
        remember: true,
        local: false,
        manual: false,
        program: None,
        expires: r.expires,
        refresh: r.refresh.take(),
    })
}

fn versions(db: &Db) -> Result<BTreeMap<String, String>> {
    let locked = db.lock().unwrap();
    let mut sql = locked
        .db
        .prepare("SELECT id, revision FROM remembered_servers LIMIT 33")?;
    let rows = sql
        .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?
        .collect::<rusqlite::Result<BTreeMap<_, _>>>()?;
    Ok(rows)
}

// CAS protects a disconnected or replaced account against late callbacks.
fn save(
    db: &Db,
    key: &[u8],
    account: &str,
    previous: Option<&str>,
    config: &Config,
) -> Result<String> {
    let rev = id();
    let bytes = seal(key, account, &rev, config)?;
    let hub = db.lock().unwrap();
    let count = if let Some(old) = previous {
        hub.db.execute(
            "UPDATE remembered_servers SET revision=?,sealed=? WHERE id=? AND revision=?",
            params![rev, bytes, account, old],
        )?
    } else {
        hub.db.execute("INSERT INTO remembered_servers SELECT ?,?,? WHERE (SELECT count(*) FROM remembered_servers)<32 ON CONFLICT DO NOTHING",params![account,rev,bytes])?
    };
    changed(count)?;
    Ok(rev)
}

fn remove(db: &Db, account: &str, revision: &str) -> Result<()> {
    changed(db.lock().unwrap().db.execute(
        "DELETE FROM remembered_servers WHERE id=? AND revision=?",
        params![account, revision],
    )?)
}

// Renewal consumes a potentially single-use token. Manager disconnects can
// cancel a directory fetch, but the daemon must let an in-flight rotation save.
pub async fn drain_renewal() {
    let _ = timeout(Duration::from_secs(32), async {
        let _guard = RENEW.lock().await;
    })
    .await;
}

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Followup {
    Idle,
    Renew,
    VerifyRotation,
}
enum Change {
    Listed(Account),
    Rotated(Config, String),
}
type SavedTask = JoinHandle<Result<Change>>;
#[derive(Default)]
pub(super) struct Session {
    pub(super) key: Option<Secret>,
    opening: Option<JoinHandle<Result<Secret>>>,
    locked: bool,
    missing: bool,
    unreadable: BTreeMap<String, String>,
    confirmation: String,
    tasks: BTreeMap<String, SavedTask>,
}
impl Session {
    fn report_unavailable(&mut self, value: &mut Value, rows: BTreeMap<String, String>) {
        if self.unreadable != rows {
            self.unreadable = rows;
            self.confirmation = id();
        }
        if !self.unreadable.is_empty() {
            value["serverLost"] =
                json!({"count":self.unreadable.len(),"confirmation":self.confirmation})
        }
    }
    pub(super) fn forget_unavailable(&mut self, db: &Db, confirmation: &str) -> Result<()> {
        if self.confirmation != confirmation || self.unreadable.is_empty() {
            return Err(STALE);
        }
        let mut hub = db.lock().unwrap();
        let tx = hub.db.transaction()?;
        for (id, rev) in &self.unreadable {
            changed(tx.execute(
                "DELETE FROM remembered_servers WHERE id=? AND revision=?",
                params![id, rev],
            )?)?;
        }
        tx.commit()?;
        for id in self.unreadable.keys() {
            hub.cancel_media(id)?;
        }
        self.unreadable.clear();
        self.confirmation.clear();
        self.missing = false;
        Ok(())
    }
    pub(super) fn checking(&self, id: &str) -> bool {
        self.tasks.contains_key(id)
    }
    fn cancel(&mut self, id: &str) {
        if let Some(task) = self.tasks.remove(id) {
            task.abort()
        }
    }
}
impl Drop for Session {
    fn drop(&mut self) {
        for job in self.tasks.values() {
            job.abort()
        }
    }
}

impl DirectorySession {
    pub(super) fn forget(&mut self, db: &Db, account: &str) -> Result<()> {
        if self
            .accounts
            .get(account)
            .is_some_and(|a| a.revision.is_some())
        {
            // A refresh may just have committed a rotation. Disconnect always
            // removes the selected account, including its latest credential.
            db.lock()
                .unwrap()
                .db
                .execute("DELETE FROM remembered_servers WHERE id=?", [account])?;
        }
        self.saved.cancel(account);
        Ok(())
    }
    pub(super) async fn finish_save(
        &mut self,
        db: &Db,
        pending: &Pending,
        account: &mut Account,
    ) -> Result<()> {
        let name = &pending.account;
        let prior = pending.previous.as_deref();
        if pending.recheck {
            if prior.is_some() && versions(db)?.get(name) != pending.previous.as_ref() {
                return Err(STALE);
            }
            account.revision = pending.previous.clone();
            return Ok(());
        }
        if account.config.remember {
            if self.saved.key.is_none() {
                let job = self
                    .saved
                    .opening
                    .take()
                    .unwrap_or_else(|| unlock(db.clone()));
                self.saved.key = timeout(Duration::from_secs(5), job)
                    .await
                    .ok()
                    .and_then(|v| v.ok())
                    .and_then(Result::ok);
            }
            Policy(db.clone()).check()?;
            if let Some(key) = &self.saved.key {
                account.revision = Some(save(db, key, name, prior, &account.config)?);
            } else if prior.is_some() {
                return Err(LOCKED);
            } else {
                // A locked credential store must never cause plaintext fallback.
                account.config.refresh = None;
            }
        } else if let Some(rev) = prior {
            remove(db, name, rev)?;
        }
        self.saved.cancel(name);
        Ok(())
    }

    async fn restore(&mut self, db: &Db, value: &mut Value) -> Result<()> {
        let rows = versions(db)?;
        let obsolete: Vec<_> = self
            .accounts
            .iter()
            .filter(|(name, a)| {
                a.revision.is_some()
                    && rows.get(*name) != a.revision.as_ref()
                    && (!rows.contains_key(*name) || !self.saved.checking(name))
            })
            .map(|(name, _)| name.clone())
            .collect();
        for name in obsolete {
            self.saved.cancel(&name);
            self.accounts.remove(&name);
        }
        if rows.is_empty() {
            self.saved.report_unavailable(value, BTreeMap::new());
            self.saved.missing = false;
            return Ok(());
        }
        if self.saved.key.is_none() {
            if self
                .saved
                .opening
                .as_ref()
                .is_some_and(JoinHandle::is_finished)
            {
                let task = self.saved.opening.take().ok_or(LOCKED)?;
                match task.await.unwrap_or(Err(LOCKED)) {
                    Ok(key) => self.saved.key = Some(key),
                    Err(LOST) => self.saved.missing = true,
                    Err(_) => self.saved.locked = true,
                }
            }
            if self.saved.key.is_none() {
                if self.saved.missing {
                    self.saved.report_unavailable(value, rows);
                } else if self.saved.locked {
                    value["serverVaultLocked"] = json!(true)
                } else if self.saved.opening.is_none() {
                    self.saved.opening = Some(unlock(db.clone()))
                }
                return Ok(());
            }
        }
        let key = self.saved.key.as_ref().ok_or(LOCKED)?;
        let mut bad = BTreeMap::new();
        for (name, revision) in rows {
            if self.accounts.contains_key(&name) {
                continue;
            }
            let bytes = db.lock().unwrap().db.query_row(
                "SELECT sealed FROM remembered_servers WHERE id=? AND revision=?",
                params![name, revision],
                |row| row.get(0),
            );
            let Ok(bytes) = bytes else { continue };
            let Ok(config) = unseal(key, &name, &revision, bytes) else {
                bad.insert(name, revision);
                continue;
            };
            self.accounts.insert(
                name,
                Account {
                    config,
                    revision: Some(revision),
                    at: 0,
                    next_attempt: 0,
                    followup: Followup::Idle,
                    failure: None,
                    directory: Directory {
                        revision: "",
                        legacy_sse: false,
                        names: vec![],
                        actions: vec![],
                    },
                },
            );
        }
        self.saved.report_unavailable(value, bad);
        Ok(())
    }

    /// Called by authenticated manager snapshots only. Do not block IPC on
    /// DNS, sign-in, keychain prompts or the provider's directory response.
    pub async fn maintain(&mut self, db: Db, value: &mut Value) -> Result<()> {
        let offline = value["offline"] == true;
        let done: Vec<_> = self
            .saved
            .tasks
            .iter()
            .filter(|(_, task)| task.is_finished())
            .map(|(k, _)| k.clone())
            .collect();
        for name in done {
            let Some(task) = self.saved.tasks.remove(&name) else {
                continue;
            };
            let Some(account) = self.accounts.get_mut(&name) else {
                continue;
            };
            match task.await.unwrap_or(Err(STALE)) {
                Ok(Change::Listed(new)) => *account = new,
                Ok(Change::Rotated(config, revision)) => {
                    account.config = config;
                    account.revision = Some(revision);
                    account.next_attempt = 0;
                    account.failure = None;
                    account.followup = Followup::VerifyRotation;
                }
                Err(LOGIN)
                    if account.config.refresh.is_some() && account.followup == Followup::Idle =>
                {
                    account.followup = Followup::Renew;
                    account.next_attempt = 0;
                }
                Err(OFFLINE) => account.next_attempt = 0,
                Err(e) => {
                    account.failure = Some(e);
                    account.next_attempt = if matches!(
                        e.0,
                        "UNREACHABLE" | "PROVIDER_TIMEOUT" | "RATE_LIMITED" | "SERVICE_DOWN"
                    ) {
                        now() + 60_000
                    } else {
                        i64::MAX
                    };
                }
            }
        }
        self.restore(&db, value).await?;
        if !offline {
            for (name, a) in &self.accounts {
                if self.saved.tasks.len() >= 4 {
                    break;
                }
                let Some(revision) = a.revision.clone() else {
                    continue;
                };
                if self.pending.as_ref().is_some_and(|p| p.account == *name)
                    || self.saved.tasks.contains_key(name)
                    || a.next_attempt > now()
                {
                    continue;
                }
                let expires = a.config.expires;
                let expired = expires.is_some_and(|t| t <= now());
                let renew = a.config.refresh.is_some()
                    && (a.followup == Followup::Renew
                        || expired
                        || (a.followup != Followup::VerifyRotation
                            && expires.is_some_and(|t| t <= now() + 60_000)));
                if !renew && ((a.at != 0 && a.followup != Followup::VerifyRotation) || expired) {
                    continue;
                }

                let key = self.saved.key.clone().ok_or(LOCKED)?;
                let task = resume(
                    db.clone(),
                    name.clone(),
                    revision,
                    key,
                    a.config.clone(),
                    renew,
                );
                self.saved.tasks.insert(name.clone(), tokio::spawn(task));
            }
        }
        self.publish(&db)?;
        self.snapshot(value)?;
        if let Some(rows) = value["servers"].as_array_mut() {
            for row in rows {
                row["checking"] = json!(row["id"]
                    .as_str()
                    .is_some_and(|id| self.saved.tasks.contains_key(id)));
            }
        }
        Ok(())
    }
}

fn commit_rotation(
    db: &Db,
    key: &[u8],
    name: &str,
    revision: &str,
    config: &mut Config,
    access: Credential,
) -> Result<String> {
    let previous = config.credential.replace(access);
    let new = save(db, key, name, Some(revision), config)?;
    // Only a committed refresh of this exact account may update a running
    // transport. Manual replacements and stale callbacks never reach it.
    if let (Some(old), Some(fresh)) = (previous, &mut config.credential) {
        fresh.publish_rotation(old);
    }
    Ok(new)
}

async fn resume(
    db: Db,
    name: String,
    revision: String,
    key: Secret,
    mut config: Config,
    renew: bool,
) -> Result<Change> {
    let policy = Policy(db.clone());
    if renew {
        // A rotated token is single use. Serialize competing manager sessions
        // and commit the replacement before attempting any tool list request.
        let lock = RENEW.lock().await;
        if versions(&db)?.get(&name) != Some(&revision) {
            return Err(STALE);
        }
        // Dropping the caller detaches this short, bounded exchange. CAS
        // prevents a response from undoing Disconnect or manual replacement.
        return tokio::spawn(async move {
            let _guard = lock;
            let endpoint = config.endpoint.as_ref().ok_or(BAD)?;
            let (access, until) = config
                .refresh
                .as_mut()
                .ok_or(LOGIN)?
                .renew(&config.profile, endpoint, &policy)
                .await
                .map_err(|e| {
                    if e == LOGIN {
                        Error("REAUTH_REQUIRED")
                    } else {
                        e
                    }
                })?;
            config.expires = Some(until);
            let new = commit_rotation(&db, &key, &name, &revision, &mut config, access)?;
            Ok(Change::Rotated(config, new))
        })
        .await
        .map_err(|_| STALE)?;
    }
    if versions(&db)?.get(&name) != Some(&revision) {
        return Err(STALE);
    }
    if config.expires.is_some_and(|t| t <= now()) {
        return Err(LOGIN);
    }
    let mut result = config.verify(None, policy).await?;
    result.revision = Some(revision);
    result.next_attempt = now()
        + result
            .config
            .expires
            .map_or(60_000, |t| ((t - now()) / 2).clamp(1000, 60_000));
    Ok(Change::Listed(result))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::auth::MemoryVault;

    fn saved_token() -> Config {
        Config::parse(json!({"provider":"custom.http","address":"https://remote.example/mcp","mode":"token","secret":"fake-secret","label":"Fixture","remember":true})).unwrap()
    }

    #[tokio::test]
    async fn damaged_accounts_require_confirmation_and_do_not_remove_working_accounts() {
        let (_dir, db) = crate::mcp::tests::database(false);
        let key = [1; 32];
        save(&db, &key, "good", None, &saved_token()).unwrap();
        save(&db, &[2; 32], "damaged", None, &saved_token()).unwrap();
        let mut s = DirectorySession::default();
        s.saved.key = Some(Zeroizing::new(key.to_vec()));
        let mut snap = json!({"offline":true});
        s.maintain(db.clone(), &mut snap).await.unwrap();
        assert_eq!(snap["servers"].as_array().unwrap().len(), 1);
        assert_eq!(snap["serverLost"]["count"], 1);
        assert!(s.saved.forget_unavailable(&db, "wrong").is_err());
        s.request(
            db.clone(),
            "servers.forgetUnavailable",
            snap["serverLost"].clone(),
        )
        .await
        .unwrap();
        assert_eq!(
            versions(&db).unwrap().keys().collect::<Vec<_>>(),
            vec!["good"]
        );
        assert!(s
            .request(db, "servers.forgetUnavailable", snap["serverLost"].clone())
            .await
            .is_err());
    }

    #[test]
    fn custom_read_trust_is_bound_to_the_remembered_account() {
        let mut c = saved_token();
        let key = [14; 32];
        assert!(!c.trust_reads);
        c.trust_reads = true;
        let sealed = seal(&key, "a", "r", &c).unwrap();
        assert!(unseal(&key, "a", "r", sealed.clone()).unwrap().trust_reads);
        assert!(unseal(&key, "b", "r", sealed).is_err());
    }
    #[tokio::test]
    async fn rotation_retains_directory_then_disconnect_wins_over_pending_work() {
        let (_dir, db) = crate::mcp::tests::database(false);
        let key = [1; 32];
        let rev = save(&db, &key, "a", None, &saved_token()).unwrap();
        let mut s = DirectorySession::default();
        s.saved.key = Some(Zeroizing::new(key.to_vec()));
        let mut snap = json!({"offline":true});
        s.maintain(db.clone(), &mut snap).await.unwrap();
        let a = s.accounts.get_mut("a").unwrap();
        a.directory.names = vec!["old".into()];
        a.at = now();
        let next = save(&db, &key, "a", Some(&rev), &saved_token()).unwrap();
        let job = tokio::spawn(async move { Ok(Change::Rotated(saved_token(), next)) });
        while !job.is_finished() {
            tokio::task::yield_now().await
        }
        s.saved.tasks.insert("a".into(), job);
        s.maintain(db.clone(), &mut snap).await.unwrap();
        assert!(s.accounts["a"].followup == Followup::VerifyRotation);
        assert_eq!(s.accounts["a"].directory.names, vec!["old"]);
        let job = tokio::spawn(std::future::pending());
        s.saved.tasks.insert("a".into(), job);
        assert_eq!(
            s.start(saved_token(), "a".into(), Policy(db.clone())),
            Err(Error("CONNECTION_BUSY"))
        );
        s.request(db.clone(), "servers.disconnect", json!({"account":"a"}))
            .await
            .unwrap();
        assert!(s.saved.tasks.is_empty());
        assert!(versions(&db).unwrap().is_empty());
    }

    #[test]
    fn vault_and_encrypted_records_fail_closed() {
        let mut vault = MemoryVault::default();
        assert!(load(&mut vault, false).is_err());
        let key = load(&mut vault, true).unwrap();
        assert_eq!(key, load(&mut vault, false).unwrap());
        vault.locked = true;
        assert!(load(&mut vault, true).is_err());
        let bytes = seal(&key, "a", "v1", &saved_token()).unwrap();
        assert!(!String::from_utf8_lossy(&bytes).contains("fake-secret"));
        assert!(unseal(&key, "b", "v1", bytes.clone()).is_err());
        assert!(unseal(&key, "a", "v2", bytes.clone()).is_err());
        let mut bad = bytes.clone();
        bad[12] ^= 1;
        assert!(unseal(&key, "a", "v1", bad).is_err());
        assert!(unseal(&[0; 32], "a", "v1", bytes).is_err());
        let mut c = saved_token();
        c.remember = false;
        assert!(seal(&key, "a", "v1", &c).is_err());
        assert!(Config::parse(json!({"provider":"custom.http","address":"http://127.0.0.1:9021","local":true,"mode":"none","remember":true})).is_err());
    }

    #[test]
    fn committed_refresh_reaches_queued_and_polling_requests_only_on_this_account() {
        let (_dir, db) = crate::mcp::tests::database(false);
        let key = [1; 32];
        let mut active = saved_token();
        let first = save(&db, &key, "a", None, &active).unwrap();
        let queued = active.clone();
        let in_flight = active.credential.clone().unwrap();
        let other = saved_token();
        let token = |s| Credential::new("authorization", "Bearer ", s).unwrap();
        let second = commit_rotation(&db, &key, "a", &first, &mut active, token("second")).unwrap();
        assert_eq!(in_flight.stored(), "Bearer second");
        let mut stale = active.clone();
        let third = commit_rotation(&db, &key, "a", &second, &mut active, token("third")).unwrap();
        assert!(commit_rotation(&db, &key, "a", &second, &mut stale, token("stale")).is_err());
        assert_eq!(queued.credential.as_ref().unwrap().stored(), "Bearer third");
        assert_eq!(in_flight.stored(), "Bearer third");
        assert_eq!(other.credential.unwrap().stored(), "Bearer fake-secret");
        remove(&db, "a", &third).unwrap();
        assert!(commit_rotation(&db, &key, "a", &third, &mut active, token("late")).is_err());
        assert_eq!(in_flight.stored(), "Bearer third");
    }

    #[tokio::test]
    async fn two_restarts_offline_disconnect_and_late_rotation() {
        let (dir, db) = crate::mcp::tests::database(false);
        let mut vault = MemoryVault::default();
        let key = load(&mut vault, true).unwrap();
        let old = save(&db, &key, "test", None, &saved_token()).unwrap();
        drop(db);
        let db = Arc::new(Mutex::new(Hub::open(dir.path()).unwrap()));
        let mut session = DirectorySession::default();
        session.saved.key = Some(load(&mut vault, false).unwrap());
        let mut snap = json!({"offline":true});
        session.maintain(db.clone(), &mut snap).await.unwrap();
        assert!(session.saved.tasks.is_empty());
        assert_eq!(snap["servers"][0]["remembered"], true);
        assert!(!snap.to_string().contains("fake-secret"));
        assert_eq!(
            session.accounts["test"]
                .config
                .credential
                .as_ref()
                .unwrap()
                .stored(),
            "Bearer fake-secret"
        );
        let new = save(&db, &key, "test", Some(&old), &saved_token()).unwrap();
        assert!(save(&db, &key, "test", Some(&old), &saved_token()).is_err());
        session.maintain(db.clone(), &mut snap).await.unwrap();
        session
            .request(db.clone(), "servers.disconnect", json!({"account":"test"}))
            .await
            .unwrap();
        assert!(save(&db, &key, "test", Some(&new), &saved_token()).is_err());
        drop(db);
        let db = Arc::new(Mutex::new(Hub::open(dir.path()).unwrap()));
        let mut again = DirectorySession::default();
        again.maintain(db, &mut snap).await.unwrap();
        assert_eq!(snap["servers"], json!([]));
    }

    #[tokio::test]
    async fn restore_credentials_for_every_remote_mode_without_opening_a_browser() {
        let key = [23; 32];
        for row in profiles::definitions().unwrap().as_array().unwrap() {
            let id = row["id"].as_str().unwrap();
            for mode in row["modes"]
                .as_array()
                .unwrap()
                .iter()
                .filter_map(Value::as_str)
            {
                if !matches!(mode, "key" | "token" | "oauth") {
                    continue;
                }
                let mut p = json!({"provider":id,"mode":mode,"remember":true});
                if id == "custom.http" {
                    p["address"] = json!("https://server.example/mcp")
                }
                if mode != "oauth" {
                    p["secret"] = json!(if mode == "key" && id == "chroma.scenario" {
                        "key:secret"
                    } else {
                        "test-secret"
                    })
                }
                let mut c = Config::parse(p).unwrap();
                if mode == "oauth" {
                    c.credential =
                        Some(Credential::new("authorization", "Bearer ", "fake").unwrap());
                    c.expires = Some(now() - 1);
                }
                let saved = unseal(&key, "x", "v", seal(&key, "x", "v", &c).unwrap()).unwrap();
                assert_eq!(
                    saved.credential.unwrap().stored(),
                    c.credential.unwrap().stored()
                );
                assert_eq!(saved.expires, c.expires);
                assert_eq!(saved.endpoint, c.endpoint);
            }
        }
        let (_dir, db) = crate::mcp::tests::database(true);
        let mut c =
            Config::parse(json!({"provider":"dreamina.remote","mode":"oauth","remember":true}))
                .unwrap();
        c.expires = Some(now() - 1000);
        c.credential = Some(Credential::new("authorization", "Bearer ", "fixture").unwrap());
        save(&db, &key, "expired", None, &c).unwrap();
        let mut session = DirectorySession::default();
        session.saved.key = Some(Zeroizing::new(key.to_vec()));
        let mut snap = json!({"offline":false});
        session.maintain(db, &mut snap).await.unwrap();
        assert!(session.saved.tasks.is_empty());
        assert!(session.pending.is_none());
        assert_eq!(snap["servers"][0]["expired"], true);
    }
}
