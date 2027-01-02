//! Credential generations and native authorization-code attempts. Nothing in this
//! module is a renderer DTO. Protected values never cross the editor RPC boundary.
use super::*;
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use ring::rand::{SecureRandom, SystemRandom};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeSet, HashMap},
    time::{Duration, Instant},
};
use url::Url;
use zeroize::Zeroizing;
pub type Secret = Zeroizing<Vec<u8>>;
pub trait Vault {
    fn read(&self, slot: &str) -> Result<Option<Secret>>;
    fn put(&mut self, slot: &str, value: &[u8]) -> Result<()>;
}
pub struct SystemVault {
    namespace: String,
}
impl SystemVault {
    pub fn enrolled() -> Result<Self> {
        if cfg!(debug_assertions) {
            // Opt-in for a private, enrolled development profile only. Never
            // use a distribution or production key in a development build.
            if std::env::var("NEURAL_HUB_DEV_KEYCHAIN").as_deref() != Ok("1")
                || std::env::var_os("NEURAL_HUB_DEV_ROOT").is_none()
            {
                return Err(Error("PEER_DENIED"));
            }
            let root = hub_client::platform::root().map_err(|_| Error("PEER_DENIED"))?;
            if !root.join("enrollment.json").is_file() {
                return Err(Error("PEER_DENIED"));
            }
            let suffix = hex::encode(Sha256::digest(root.as_os_str().as_encoded_bytes()));
            return Ok(Self {
                namespace: format!("studio.neural.hub.development.{suffix}"),
            });
        }
        Ok(Self {
            namespace: if hub_client::platform::testing_kit() {
                format!(
                    "studio.neural.hub.testing.{}",
                    hub_client::platform::testing_id()
                )
            } else {
                "studio.neural.hub.stable.user".into()
            },
        })
    }
    fn entry(&self, slot: &str) -> Result<keyring::Entry> {
        keyring::Entry::new(&self.namespace, slot).map_err(|_| Error("VAULT_LOCKED"))
    }
}
impl Vault for SystemVault {
    fn read(&self, slot: &str) -> Result<Option<Secret>> {
        match self.entry(slot)?.get_secret() {
            Ok(v) => Ok(Some(Zeroizing::new(v))),
            Err(keyring::Error::NoEntry) => Ok(None),
            _ => Err(Error("VAULT_LOCKED")),
        }
    }
    fn put(&mut self, slot: &str, value: &[u8]) -> Result<()> {
        self.entry(slot)?
            .set_secret(value)
            .map_err(|_| Error("VAULT_LOCKED"))
    }
}
#[derive(Default)]
pub struct MemoryVault {
    pub locked: bool,
    values: HashMap<String, Secret>,
}
impl Vault for MemoryVault {
    fn read(&self, slot: &str) -> Result<Option<Secret>> {
        if self.locked {
            return Err(Error("VAULT_LOCKED"));
        }
        Ok(self.values.get(slot).cloned())
    }
    fn put(&mut self, slot: &str, value: &[u8]) -> Result<()> {
        if self.locked {
            return Err(Error("VAULT_LOCKED"));
        }
        self.values
            .insert(slot.into(), Zeroizing::new(value.to_vec()));
        Ok(())
    }
}
impl Hub {
    pub fn activate_secret(
        &mut self,
        vault: &mut impl Vault,
        cn: &str,
        expected: i64,
        value: &[u8],
    ) -> Result<i64> {
        if value.is_empty()
            || value.len() > 2048
            || value == b"__KEYCHAIN__"
            || value.starts_with(b"__nc_")
        {
            return Err(Error("AUTH_REQUIRED"));
        }
        let generation = expected + 1;
        let tx = self.db.transaction()?;
        changed(tx.execute("INSERT INTO vault_intents SELECT id,?,?,'staging' FROM connections WHERE profile='user' AND id=? AND auth_generation=? AND state IN ('staged','ready','reconnect') AND endpoint_binding!='offline' ON CONFLICT DO NOTHING",rusqlite::params![generation,id(),cn,expected])?).or_else(|_|{
 if tx.prepare("SELECT 1 FROM vault_intents WHERE binding=? AND generation=? AND state='staging'")?.exists(rusqlite::params![cn,generation])?{Ok(())}else{Err(Error("CONFLICT"))}})?;
        let slot: String = tx.query_row(
            "SELECT slot FROM vault_intents WHERE binding=? AND generation=? AND state='staging'",
            rusqlite::params![cn, generation],
            |r| r.get(0),
        )?;
        tx.commit()?;
        if vault.read(&slot)?.is_none() {
            vault.put(&slot, value)?
        }
        if !vault.read(&slot)?.is_some_and(|x| x.as_slice() == value) {
            return Err(Error("VAULT_LOCKED"));
        }
        let tx = self.db.transaction()?;
        changed(tx.execute("UPDATE connections SET auth_ref=?,auth_generation=? WHERE profile='user' AND id=? AND auth_generation=?",rusqlite::params![slot,generation,cn,expected])?)?;
        tx.execute(
            "UPDATE vault_intents SET state='retiring' WHERE binding=? AND state='active'",
            [cn],
        )?;
        changed(tx.execute(
            "UPDATE vault_intents SET state='active' WHERE slot=? AND state='staging'",
            [slot],
        )?)?;
        tx.commit()?;
        Ok(generation)
    }
}
fn nonce() -> Result<String> {
    let mut v = [0; 32];
    SystemRandom::new()
        .fill(&mut v)
        .map_err(|_| Error("AUTH_REQUIRED"))?;
    Ok(URL_SAFE_NO_PAD.encode(v))
}
// The hosted client document lists distinct loopback paths per issuer. Only the
// ephemeral port varies (RFC 8252 §7.3). All other clients use nonce paths.
pub(crate) const HOSTED_CLIENT_ID: &str =
    "https://themarco.github.io/NeuralCreativeSuite/neural-hub.json";
pub(crate) fn hosted_path(issuer: &Url) -> Option<&'static str> {
    Some(match issuer.as_str() {
        "https://api.us.elevenlabs.io/" => "/callback/audio.elevenlabs",
        "https://studio-api-prod.suno.com/api/v2/external/oauth" => "/callback/audio.suno",
        "https://authkit.fal.ai/" => "/callback/chroma.fal",
        "https://auth.magnific.com/realms/mcp" => "/callback/chroma.magnific",
        "https://auth.hedra.com/" => "/callback/chroma.hedra",
        "https://higgsfield.ai/_clerk" => "/callback/chroma.higgsfield",
        "https://huggingface.co/" => "/callback/chroma.huggingface",
        "https://flux.bfl.ai/" => "/callback/chroma.bfl",
        _ => return None,
    })
}

pub struct Registration {
    pub issuer: Url,
    pub resource: Url,
    pub authorize: Url,
    pub token: Url,
    pub client_id: String,
    pub scopes: BTreeSet<String>,
    pub require_issuer: bool,
}
pub struct Attempt {
    registration: Registration,
    resource_id: String,
    deadline: Instant,
    redirect: Url,
    state: String,
    verifier: Zeroizing<String>,
}
pub struct Exchange {
    pub token: Url,
    pub body: Zeroizing<String>,
    pub scopes: BTreeSet<String>,
}
impl Attempt {
    pub fn begin(reg: Registration, port: u16) -> Result<(Self, Url)> {
        Self::with_callback(reg, Self::callback(port)?)
    }
    pub(crate) fn callback(port: u16) -> Result<Url> {
        if port == 0 {
            return Err(Error("AUTH_REQUIRED"));
        }
        Url::parse(&format!("http://127.0.0.1:{port}/callback/{}", nonce()?))
            .map_err(|_| Error("AUTH_REQUIRED"))
    }
    pub(crate) fn with_callback(reg: Registration, redirect: Url) -> Result<(Self, Url)> {
        let resource_id = reg.resource.to_string();
        Self::with_resource(reg, redirect, resource_id)
    }
    pub(crate) fn with_resource(
        reg: Registration,
        redirect: Url,
        resource_id: String,
    ) -> Result<(Self, Url)> {
        Self::with_review(reg, redirect, resource_id, None)
    }
    pub(crate) fn with_review(
        reg: Registration,
        redirect: Url,
        resource_id: String,
        approved_login: Option<url::Origin>,
    ) -> Result<(Self, Url)> {
        let bad = Error("AUTH_REQUIRED");
        // URL parsing inserts a slash on a bare origin. OAuth resource identifiers
        // are compared as strings, so retain the spelling from verified metadata.
        if resource_id != reg.resource.as_str()
            && !(reg.resource.path() == "/"
                && reg.resource.as_str().strip_suffix('/') == Some(resource_id.as_str()))
        {
            return Err(bad);
        }
        for u in [&reg.issuer, &reg.authorize, &reg.token, &reg.resource] {
            if u.scheme() != "https"
                || u.host_str().is_none()
                || !u.username().is_empty()
                || u.password().is_some()
                || u.fragment().is_some()
                || u.query().is_some()
            {
                return Err(bad);
            }
        }
        let eleven = reg.issuer.as_str() == "https://api.us.elevenlabs.io/"
            && reg.resource.as_str() == "https://api.elevenlabs.io/v1/mcp"
            && reg.authorize.as_str() == "https://elevenlabs.io/app/oauth/authorize";
        let valid_path = if reg.client_id == HOSTED_CLIENT_ID {
            hosted_path(&reg.issuer) == Some(redirect.path())
        } else {
            redirect.path().strip_prefix("/callback/").is_some_and(|s| {
                s.len() == 43
                    && s.bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b"-_".contains(&b))
            })
        };
        if reg.client_id.is_empty()
            || reg.client_id.len() > 1024
            || (reg.authorize.origin() != reg.issuer.origin()
                && !eleven
                && approved_login != Some(reg.authorize.origin()))
            || reg.token.origin() != reg.issuer.origin()
            || redirect.scheme() != "http"
            || redirect.host_str() != Some("127.0.0.1")
            || !redirect.username().is_empty()
            || redirect.password().is_some()
            || redirect.port().is_none_or(|p| p == 0)
            || redirect.fragment().is_some()
            || redirect.query().is_some()
            || !valid_path
            || reg
                .scopes
                .iter()
                .any(|s| s.is_empty() || s.contains(char::is_whitespace))
        {
            return Err(bad);
        }
        let verifier = Zeroizing::new(nonce()?);
        let challenge = URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()));
        let state = nonce()?;
        let mut url = reg.authorize.clone();
        url.query_pairs_mut()
            .append_pair("response_type", "code")
            .append_pair("client_id", &reg.client_id)
            .append_pair("state", &state)
            .append_pair("resource", &resource_id)
            .append_pair("redirect_uri", redirect.as_str())
            .append_pair("code_challenge", &challenge)
            .append_pair("code_challenge_method", "S256");
        if !reg.scopes.is_empty() {
            url.query_pairs_mut().append_pair(
                "scope",
                &reg.scopes.iter().cloned().collect::<Vec<_>>().join(" "),
            );
        }
        Ok((
            Self {
                registration: reg,
                resource_id,
                deadline: Instant::now() + Duration::from_secs(180),
                redirect,
                state,
                verifier,
            },
            url,
        ))
    }
    // An unrelated request to a predictable hosted path must not end the attempt.
    pub(crate) fn matches_state(&self, target: &str) -> bool {
        target.split_once('?').is_some_and(|(_, q)| {
            url::form_urlencoded::parse(q.as_bytes())
                .any(|(key, val)| key == "state" && val == self.state)
        })
    }
    pub fn accept(self, host: &str, path: &str) -> Result<Exchange> {
        let bad = Error("AUTH_REQUIRED");
        let reg = self.registration;
        let (route, q) = path.split_once('?').ok_or(bad)?;
        if Instant::now() >= self.deadline
            || path.len() > 8192
            || host != self.redirect.authority()
            || route != self.redirect.path()
        {
            return Err(bad);
        }
        let mut fields = HashMap::new();
        for (k, v) in url::form_urlencoded::parse(q.as_bytes()) {
            if fields.insert(k, v).is_some() {
                return Err(bad);
            }
        }
        if fields.contains_key("error")
            || fields.get("state").is_none_or(|s| s != &self.state)
            || fields.get("iss").map_or(reg.require_issuer, |i| {
                i != reg.issuer.as_str()
                    && !(reg.issuer.path() == "/"
                        && reg.issuer.as_str().strip_suffix('/') == Some(i.as_ref()))
            })
        {
            return Err(bad);
        }
        let code = fields.get("code").filter(|v| !v.is_empty()).ok_or(bad)?;
        let body = url::form_urlencoded::Serializer::new(String::new())
            .append_pair("grant_type", "authorization_code")
            .append_pair("code", code)
            .append_pair("redirect_uri", self.redirect.as_str())
            .append_pair("client_id", &reg.client_id)
            .append_pair("resource", &self.resource_id)
            .append_pair("code_verifier", &self.verifier)
            .finish();
        Ok(Exchange {
            token: reg.token,
            body: Zeroizing::new(body),
            scopes: reg.scopes,
        })
    }
}
impl Exchange {
    pub fn check_scopes(&self, granted: &str) -> Result<()> {
        let actual: BTreeSet<_> = granted.split_ascii_whitespace().map(String::from).collect();
        if self.scopes != actual {
            return Err(Error("SCOPE_REQUIRED"));
        }
        Ok(())
    }
}
// One instance per binding. Keep the rotated value across a failed write; no
// second exchange is possible until read-back succeeds or the user reconnects.
pub struct Refresh {
    active: i64,
    pending: Option<Secret>,
    uncertain: bool,
}
impl Refresh {
    pub fn new(generation: i64) -> Self {
        Self {
            active: generation,
            pending: None,
            uncertain: false,
        }
    }
    pub fn renew(
        &mut self,
        seen: i64,
        exchange: impl FnOnce() -> Result<Secret>,
        persist: impl FnOnce(i64, &[u8]) -> Result<i64>,
    ) -> Result<i64> {
        if seen < self.active {
            return Ok(self.active);
        }
        if self.uncertain || seen != self.active {
            return Err(Error("AUTH_REQUIRED"));
        }
        if self.pending.is_none() {
            self.uncertain = true;
            self.pending = Some(exchange()?);
            self.uncertain = false
        }
        let v = persist(seen, self.pending.as_ref().unwrap())?;
        if v != seen + 1 {
            return Err(Error("CONFLICT"));
        }
        self.pending = None;
        self.active = v;
        Ok(v)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    #[cfg(debug_assertions)]
    fn development_vault_is_opt_in_and_profile_scoped() {
        // Only construct the namespace. Never access the user's keychain.
        // A child isolates environment variables from concurrent vault tests.
        const CHILD: &str = "HUB_TEST_VAULT_PROFILE";
        if let Ok(expected) = std::env::var(CHILD) {
            match SystemVault::enrolled() {
                Ok(vault) => assert_eq!(vault.namespace, expected),
                Err(e) => {
                    assert_eq!(expected, "denied");
                    assert_eq!(e, Error("PEER_DENIED"))
                }
            }
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let run = |root: &std::path::Path, opt_in: bool, expected: &str| {
            let out = std::process::Command::new(std::env::current_exe().unwrap())
                .args([
                    "--exact",
                    "auth::tests::development_vault_is_opt_in_and_profile_scoped",
                ])
                .env(CHILD, expected)
                .env("NEURAL_HUB_DEV_ROOT", root)
                .env("NEURAL_HUB_DEV_KEYCHAIN", if opt_in { "1" } else { "0" })
                .output()
                .unwrap();
            assert!(
                out.status.success(),
                "{}",
                String::from_utf8_lossy(&out.stdout)
            );
        };
        for profile in ["one", "two"] {
            let root = dir.path().join(profile);
            run(&root, true, "denied");
            std::fs::write(root.join("enrollment.json"), "{}").unwrap();
            run(&root, false, "denied");
            let canonical = root.canonicalize().unwrap();
            let suffix = hex::encode(Sha256::digest(canonical.as_os_str().as_encoded_bytes()));
            run(
                &root,
                true,
                &format!("studio.neural.hub.development.{suffix}"),
            );
        }
    }

    fn start() -> Attempt {
        let u = |s: &str| Url::parse(s).unwrap();
        Attempt::begin(
            Registration {
                issuer: u("https://issuer.example/"),
                resource: u("https://api.example/mcp"),
                token: u("https://issuer.example/token"),
                authorize: u("https://issuer.example/authorize"),
                client_id: "hub".into(),
                scopes: ["read".into()].into(),
                require_issuer: true,
            },
            49381,
        )
        .unwrap()
        .0
    }
    #[test]
    fn callback() {
        for mode in ["good", "expired", "wrong", "cancel", "missing"] {
            let mut a = start();
            let mut path = format!("{}?code=x&state={}", a.redirect.path(), a.state);
            if mode == "cancel" {
                path.push_str("&error=access_denied")
            }
            if mode == "expired" {
                a.deadline = Instant::now()
            }
            if mode != "missing" {
                path.push_str(if mode == "wrong" {
                    "&iss=https://bad.example/"
                } else {
                    "&iss=https://issuer.example/"
                })
            }
            let r = a.accept("127.0.0.1:49381", &path);
            assert_eq!(r.is_ok(), mode == "good");
            if let Ok(x) = r {
                assert!(x.check_scopes("read").is_ok());
                assert!(x.check_scopes("").is_err())
            }
        }
    }
    #[test]
    fn refresh_once() {
        use std::sync::{
            atomic::{AtomicUsize, Ordering},
            Arc, Mutex,
        };
        let gate = Arc::new(Mutex::new(Refresh::new(1)));
        let count = AtomicUsize::default();
        std::thread::scope(|scope| {
            for _ in 0..20 {
                scope.spawn(|| {
                    assert_eq!(
                        gate.lock().unwrap().renew(
                            1,
                            || {
                                count.fetch_add(1, Ordering::Relaxed);
                                Ok(Zeroizing::new(vec![1]))
                            },
                            |_, _| Ok(2)
                        ),
                        Ok(2)
                    );
                });
            }
        });
        assert_eq!(count.load(Ordering::Relaxed), 1);
        let mut r = Refresh::new(1);
        assert!(r
            .renew(
                1,
                || Ok(Zeroizing::new(vec![1])),
                |_, _| Err(Error("VAULT_LOCKED"))
            )
            .is_err());
        assert_eq!(
            r.renew(1, || panic!("duplicate exchange"), |_, _| Ok(2)),
            Ok(2)
        );
    }
}
