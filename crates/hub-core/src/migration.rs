//! Offline cutover journal. IDs in this ledger are random handles or keyed
//! fingerprints. The editor retains the mapping back to its own document IDs.
use super::*;
use crate::auth::Vault;
use ring::hmac;
use rusqlite::{params, OptionalExtension};
use serde::{Deserialize, Serialize};
use std::{fs, io::Write, path::Path};
#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
pub enum Owner {
    Legacy,
    Frozen,
    Hub,
    Reverted,
}
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct Fence {
    pub import: String,
    pub epoch: i64,
    pub owner: Owner,
}
impl Fence {
    pub fn write(&self, path: &Path) -> Result<()> {
        let parent = path.parent().ok_or(Error("MIGRATION_CONFLICT"))?;
        let mut tmp = tempfile::NamedTempFile::new_in(parent)?;
        tmp.write_all(&serde_json::to_vec(self)?)?;
        tmp.as_file().sync_all()?;
        tmp.persist(path)
            .map_err(|_| Error("STORAGE_UNAVAILABLE"))?;
        #[cfg(unix)]
        fs::File::open(parent)?.sync_all()?;
        Ok(())
    }
    pub fn read(path: &Path) -> Result<Self> {
        if !path.symlink_metadata()?.is_file() {
            return Err(Error("MIGRATION_CONFLICT"));
        }
        Ok(serde_json::from_slice(&fs::read(path)?)?)
    }
}
pub fn owner(local: Owner, remote: Owner) -> Owner {
    match (local, remote) {
        (Owner::Legacy, Owner::Legacy) | (Owner::Legacy, Owner::Reverted) => Owner::Legacy,
        (Owner::Hub, Owner::Hub) => Owner::Hub,
        _ => Owner::Frozen,
    }
}
pub fn fingerprint(key: &[u8], bytes: &[u8]) -> String {
    hex::encode(hmac::sign(&hmac::Key::new(hmac::HMAC_SHA256, key), bytes))
}
pub struct Source<'a> {
    pub app: &'a str,
    pub instance: &'a str,
    pub snapshot: &'a str,
    pub legacy: &'a str,
}
pub struct Approval {
    import: String,
    epoch: i64,
    action: Owner,
    until: std::time::Instant,
}
#[derive(Clone, Debug)]
pub struct Route {
    pub import: String,
    pub connection: String,
    pub epoch: i64,
    pub owner: Owner,
    pub receipt: Option<String>,
}
impl Route {
    pub fn fence(&self) -> Fence {
        Fence {
            import: self.import.clone(),
            epoch: self.epoch,
            owner: Owner::Frozen,
        }
    }
    pub fn approve(&self, action: Owner) -> Approval {
        Approval {
            import: self.import.clone(),
            epoch: self.epoch,
            action,
            until: std::time::Instant::now() + std::time::Duration::from_secs(120),
        }
    }
}
impl Hub {
    pub fn stage(&mut self, src: &Source<'_>, definition: &str) -> Result<Route> {
        if !matches!(src.app, "chroma" | "audacity")
            || src.instance.len() != 32
            || ![src.snapshot, src.legacy]
                .iter()
                .all(|v| v.len() == 64 && v.bytes().all(|b| b.is_ascii_hexdigit()))
        {
            return Err(Error("INVALID_PARAMS"));
        }
        if !catalog::legacy()["providers"]
            .as_array()
            .unwrap()
            .iter()
            .any(|v| v["definitionId"] == definition)
        {
            return Err(Error("NEEDS_RELINK"));
        }
        let old=self.db.query_row("SELECT r.import_id,i.snapshot_mac,c.definition FROM routes r JOIN imports i ON i.id=r.import_id JOIN connections c ON c.id=r.connection WHERE r.profile='user' AND r.source_app=? AND r.source_instance=? AND r.legacy_id=?",params![src.app,src.instance,src.legacy],|r|Ok((r.get::<_,String>(0)?,r.get::<_,String>(1)?,r.get::<_,String>(2)?))).optional()?;
        if let Some((import, mac, def)) = old {
            if mac != src.snapshot || def != definition {
                return Err(Error("SOURCE_CHANGED"));
            }
            return self.route(&import);
        }
        let tx = self.db.transaction()?;
        let import = id();
        let cn = id();
        tx.execute(
            "INSERT INTO imports VALUES('user',?,?,?,?,'staged',?)",
            params![import, src.app, src.instance, src.snapshot, now()],
        )?;
        tx.execute("INSERT INTO connections(profile,id,definition,definition_rev,endpoint_binding,state) VALUES('user',?,?,1,?,'staged')",params![cn,definition,id()])?;
        tx.execute(
            "INSERT INTO routes VALUES('user',?,?,?,?,?,'legacy',1)",
            params![src.app, src.instance, src.legacy, import, cn],
        )?;
        tx.execute(
            "INSERT INTO import_items VALUES(?,?,'importKey')",
            params![import, src.legacy],
        )?;
        tx.commit()?;
        self.route(&import)
    }
    pub fn route(&self, import: &str) -> Result<Route> {
        self.db.query_row("SELECT connection,owner,r.epoch,receipt FROM routes r LEFT JOIN source_receipts s ON s.import_id=r.import_id WHERE r.profile='user' AND r.import_id=?",[import],|r|Ok(Route{import:import.to_owned(),connection:r.get(0)?,epoch:r.get(2)?,owner:match r.get::<_,String>(1)?.as_str(){"legacy"=>Owner::Legacy,"hub"=>Owner::Hub,"retired"=>Owner::Reverted,_=>Owner::Frozen},receipt:r.get(3)?})).optional()?.ok_or(Error("MIGRATION_CONFLICT"))
    }
    pub fn decide(
        &mut self,
        vault: &impl Vault,
        fence: &Fence,
        approval: Approval,
        mac: &str,
    ) -> Result<Route> {
        let old = self.route(&fence.import)?;
        if fence.owner != Owner::Frozen
            || approval.until <= std::time::Instant::now()
            || approval.import != fence.import
            || fence.epoch != old.epoch
            || approval.epoch != old.epoch
        {
            return Err(Error("MIGRATION_CONFLICT"));
        }
        let(app,snapshot,slot):(String,String,Option<String>)=self.db.query_row("SELECT i.source_app,i.snapshot_mac,c.auth_ref FROM imports i JOIN routes r ON r.import_id=i.id JOIN connections c ON c.id=r.connection WHERE i.id=?",[&fence.import],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?)))?;
        if snapshot != mac {
            return Err(Error("SOURCE_CHANGED"));
        }
        let (next, phase) = match (old.owner, approval.action) {
            (Owner::Legacy, Owner::Hub) => {
                if vault.read(&slot.ok_or(Error("AUTH_REQUIRED"))?)?.is_none() {
                    return Err(Error("AUTH_REQUIRED"));
                }
                ("hub", "active")
            }
            (Owner::Hub, Owner::Reverted) => ("retired", "reverted"),
            _ => return Err(Error("MIGRATION_CONFLICT")),
        };
        let tx = self.db.transaction()?;
        if tx.prepare("SELECT 1 FROM jobs WHERE app=? AND connection=? AND status IN ('queued','running','dispatching','outcome_unknown','reconciling')")?.exists(params![app,old.connection])?{return Err(Error("OUTCOME_UNKNOWN"))}
        changed(tx.execute(
            "UPDATE routes SET owner=?,epoch=epoch+1 WHERE import_id=? AND epoch=?",
            params![next, fence.import, old.epoch],
        )?)?;
        changed(tx.execute(
            "UPDATE imports SET phase=? WHERE id=?",
            params![phase, fence.import],
        )?)?;
        if next == "hub" {
            changed(tx.execute(
                "UPDATE connections SET state='review' WHERE id=? AND state='staged'",
                [&old.connection],
            )?)?;
        } else {
            tx.execute(
                "UPDATE grants SET policy_ref='denied',epoch=epoch+1 WHERE app=? AND connection=?",
                params![app, old.connection],
            )?;
        }
        tx.execute("INSERT INTO source_receipts VALUES(?,?,?) ON CONFLICT(import_id) DO UPDATE SET epoch=excluded.epoch,receipt=excluded.receipt",params![fence.import,id(),old.epoch+1])?;
        tx.commit()?;
        self.route(&fence.import)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn resume_and_reverse() {
        let d = tempfile::tempdir().unwrap();
        let path = d.path();
        let fence = path.join("source.fence");
        let key = [9; 32];
        let instance = id();
        let legacy = fingerprint(&key, b"old-1");
        let mac = fingerprint(&key, b"fixture-v1");
        let src = Source {
            app: "chroma",
            instance: &instance,
            legacy: &legacy,
            snapshot: &mac,
        };
        let mut vault = auth::MemoryVault::default();
        let staged = Hub::open(path).unwrap().stage(&src, "chroma.bfl").unwrap();
        let mut hub = Hub::open(path).unwrap();
        assert_eq!(
            hub.stage(&src, "chroma.bfl").unwrap().connection,
            staged.connection
        );
        vault.locked = true;
        assert_eq!(
            hub.activate_secret(&mut vault, &staged.connection, 0, b"canary-secret"),
            Err(Error("VAULT_LOCKED"))
        );
        drop(hub);
        let mut hub = Hub::open(path).unwrap();
        vault.locked = false;
        hub.activate_secret(&mut vault, &staged.connection, 0, b"canary-secret")
            .unwrap();
        staged.fence().write(&fence).unwrap();
        let stale = staged.approve(Owner::Hub);
        assert!(hub
            .decide(
                &vault,
                &Fence::read(&fence).unwrap(),
                staged.approve(Owner::Hub),
                "wrong"
            )
            .is_err());
        let activated = hub
            .decide(
                &vault,
                &Fence::read(&fence).unwrap(),
                staged.approve(Owner::Hub),
                &mac,
            )
            .unwrap();
        assert!(hub
            .decide(&vault, &Fence::read(&fence).unwrap(), stale, &mac)
            .is_err());
        drop(hub);
        for _ in 0..3 {
            let mut hub = Hub::open(path).unwrap();
            let check = hub.stage(&src, "chroma.bfl").unwrap();
            assert_eq!(check.receipt, activated.receipt);
            assert_eq!(
                owner(Fence::read(&fence).unwrap().owner, check.owner),
                Owner::Frozen
            );
        }
        let mut hub = Hub::open(path).unwrap();
        Fence {
            owner: Owner::Hub,
            ..activated.fence()
        }
        .write(&fence)
        .unwrap();
        assert_eq!(
            owner(Fence::read(&fence).unwrap().owner, activated.owner),
            Owner::Hub
        );
        activated.fence().write(&fence).unwrap();
        let reversed = hub
            .decide(
                &vault,
                &Fence::read(&fence).unwrap(),
                activated.approve(Owner::Reverted),
                &mac,
            )
            .unwrap();
        assert_eq!(owner(Owner::Frozen, reversed.owner), Owner::Frozen);
        Fence {
            owner: Owner::Legacy,
            ..reversed.fence()
        }
        .write(&fence)
        .unwrap();
        drop(hub);
        let mut hub = Hub::open(path).unwrap();
        let old = hub.stage(&src, "chroma.bfl").unwrap();
        assert_eq!(old.owner, Owner::Reverted);
        assert_eq!(
            owner(Fence::read(&fence).unwrap().owner, old.owner),
            Owner::Legacy
        );
        for item in fs::read_dir(path)
            .unwrap()
            .flatten()
            .filter(|e| e.path().is_file())
        {
            let b = fs::read(item.path()).unwrap();
            assert!(!String::from_utf8_lossy(&b).contains("canary-secret"))
        }
    }
}
