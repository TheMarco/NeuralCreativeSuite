//! Offline account and accounting rehearsal. There is no RPC for creating
//! these accounts. All storage, including the credential store, is disposable.
use super::*;
use auth::{MemoryVault, Vault};
use rusqlite::{params, OptionalExtension};
use sha2::{Digest, Sha256};

struct FakeProvider {
    calls: u32,
    charged: i64,
    login: String,
}
struct Offer {
    app: &'static str,
    operation: &'static str,
    model: &'static str,
    output: &'static str,
    ceiling: i64,
}
const VECTOR: Offer = Offer {
    app: "vektor",
    operation: "vector.generate.v1",
    model: "mock-vector-1",
    output: "svg.v1",
    ceiling: 3,
};
const IMAGE: Offer = Offer {
    app: "chroma",
    operation: "image.generate.v1",
    model: "mock-image-1",
    output: "image.png.v1",
    ceiling: 4,
};
struct Approved {
    account: String,
    binding: String,
    grant: i64,
    generation: i64,
    intent: String,
    plan: String,
    operation: &'static Offer,
    projection: Value,
    until: i64,
}

fn register(h: &mut Hub, v: &mut MemoryVault, login: &str) -> Result<String> {
    let cn = id();
    h.db.execute("INSERT INTO connections(profile,id,definition,definition_rev,endpoint_binding,state) VALUES ('user',?,'fixture.mixed',1,?,'staged')",params![cn,id()])?;
    h.activate_secret(v, &cn, 0, login.as_bytes())?;
    let tx = h.db.transaction()?;
    tx.execute("UPDATE connections SET state='ready' WHERE id=?", [&cn])?;
    for op in [&VECTOR, &IMAGE] {
        tx.execute(
            "INSERT INTO grants VALUES('user',?,?,?,1,'approved',NULL,1)",
            params![cn, op.app, op.operation],
        )?;
    }
    tx.commit()?;
    Ok(cn)
}

fn authorize(h: &Hub, account: &str, app: &str, op: &str, args: &Value) -> Result<Approved> {
    let operation = [&VECTOR, &IMAGE]
        .into_iter()
        .find(|o| o.app == app && o.operation == op)
        .ok_or(Error("POLICY_DENIED"))?;
    keys(args, &["prompt"])?;
    let prompt = field(args, "prompt")?;
    let (binding,grant,generation)=h.db.query_row("SELECT c.endpoint_binding,g.epoch,c.auth_generation FROM connections c JOIN grants g ON c.id=g.connection AND c.profile=g.profile WHERE c.id=? AND c.profile='user' AND c.definition='fixture.mixed' AND c.state='ready' AND g.app=? AND g.operation=? AND g.policy_ref='approved'",params![account,app,op],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?))).optional()?.ok_or(Error("GRANT_REQUIRED"))?;
    let projection =
        json!({"model":operation.model,"output":operation.output,"count":1,"prompt":prompt});
    Ok(Approved {
        account: account.into(),
        binding,
        grant,
        generation,
        intent: id(),
        plan: id(),
        operation,
        projection,
        until: now() + 120_000,
    })
}

impl Approved {
    fn submit(
        &self,
        h: &mut Hub,
        v: &MemoryVault,
        provider: &mut FakeProvider,
        disconnect: bool,
    ) -> Result<String> {
        // Re-resolve the exact account at dispatch. Approval is immutable and
        // held in memory. No raw provider arguments can be supplied here.
        let op = self.operation;
        let replay =
            h.db.query_row(
                "SELECT id,plan_id FROM jobs WHERE app=? AND intent=?",
                params![op.app, self.intent],
                |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)),
            )
            .optional()?;
        if let Some((job, plan)) = replay {
            return if plan == self.plan {
                Ok(job)
            } else {
                Err(Error("INTENT_CONFLICT"))
            };
        }
        if self.until <= now() {
            return Err(Error("PLAN_EXPIRED"));
        }
        let tx = h.db.transaction()?;
        let slot:String=tx.query_row("SELECT c.auth_ref FROM connections c JOIN grants g ON g.connection=c.id AND g.profile=c.profile WHERE c.profile='user' AND c.id=? AND c.endpoint_binding=? AND c.auth_generation=? AND c.state='ready' AND g.app=? AND g.operation=? AND g.epoch=? AND g.policy_ref='approved'",params![self.account,self.binding,self.generation,op.app,op.operation,self.grant],|r|r.get(0)).optional()?.ok_or(Error("GRANT_REQUIRED"))?;
        let key = v.read(&slot)?.ok_or(Error("AUTH_REQUIRED"))?;
        if *key != provider.login.as_bytes() {
            return Err(Error("AUTH_REQUIRED"));
        }
        let total: i64 = tx.query_row(
            "SELECT coalesce(sum(units),0) FROM reservations WHERE account=? AND state!='released'",
            [&self.account],
            |r| r.get(0),
        )?;
        if total + op.ceiling > 6 {
            return Err(Error("QUOTA_EXCEEDED"));
        }
        let job = id();
        let mac = hex::encode(Sha256::digest(serde_json::to_vec(&json!([
            self.plan,
            self.account,
            self.binding,
            op.ceiling,
            self.projection
        ]))?));
        let at = now();
        tx.execute(
            "INSERT INTO jobs VALUES('user',?,?,?,?,?,?,?,1,?,'dispatching',1,NULL,?,?)",
            params![
                op.app,
                job,
                self.intent,
                self.plan,
                mac,
                self.account,
                op.operation,
                self.grant,
                at,
                at
            ],
        )?;
        tx.execute(
            "INSERT INTO reservations VALUES(?,?,?,'reserved')",
            params![job, self.account, op.ceiling],
        )?;
        tx.commit()?;
        provider.calls += 1;
        provider.charged += op.ceiling;
        if disconnect {
            return Err(Error("OUTCOME_UNKNOWN"));
        }
        let tx = h.db.transaction()?;
        tx.execute(
            "UPDATE jobs SET receipt_ref=?,status='validating',revision=revision+1 WHERE id=?",
            params![id(), job],
        )?;
        tx.execute(
            "UPDATE reservations SET state='charged' WHERE job=?",
            [&job],
        )?;
        tx.commit()?;
        Ok(job)
    }
}

/// Rehearse a shared login with two operation scopes, a second organization,
/// a lost billable reply, a restart and an application-specific revocation.
pub fn rehearse() -> Result<Value> {
    let root = tempfile::tempdir()?;
    let mut h = Hub::open(root.path())?;
    let mut vault = MemoryVault::default();
    let mut provider = FakeProvider {
        login: id(),
        calls: 0,
        charged: 0,
    };
    let account = register(&mut h, &mut vault, &provider.login)?;
    let other = register(&mut h, &mut vault, &id())?;
    let q = json!({"prompt":"synthetic-illustration-canary"});
    for invalid in [
        json!({"prompt":"leaf","model":"raster"}),
        json!({"prompt":"leaf","options":{"count":3}}),
        json!({"prompt":"leaf","input":{"url":"file:///invalid"}}),
    ] {
        assert!(authorize(&h, &account, "vektor", VECTOR.operation, &invalid).is_err());
    }
    assert!(authorize(&h, &account, "vektor", IMAGE.operation, &q).is_err());
    let a = authorize(&h, &account, "vektor", VECTOR.operation, &q)?;
    let b = authorize(&h, &account, "chroma", IMAGE.operation, &q)?;
    assert_eq!(a.projection["output"], "svg.v1");
    assert_eq!(
        a.submit(&mut h, &vault, &mut provider, true),
        Err(Error("OUTCOME_UNKNOWN"))
    );
    drop(h);
    let mut h = Hub::open(root.path())?;
    let j = a.submit(&mut h, &vault, &mut provider, false)?;
    let status: String =
        h.db.query_row("SELECT status FROM jobs WHERE id=?", [&j], |r| r.get(0))?;
    assert_eq!(status, "outcome_unknown");
    assert_eq!(
        b.submit(&mut h, &vault, &mut provider, false),
        Err(Error("QUOTA_EXCEEDED"))
    );
    let different = authorize(&h, &other, "chroma", IMAGE.operation, &q)?;
    assert_eq!(
        different.submit(&mut h, &vault, &mut provider, false),
        Err(Error("AUTH_REQUIRED"))
    );
    let revoked = authorize(&h, &account, "vektor", VECTOR.operation, &q)?;
    h.set_grant(&json!({"app":"vektor","connectionId":account,"enabled":false,"expectedEpoch":1}))?;
    assert_eq!(
        revoked.submit(&mut h, &vault, &mut provider, false),
        Err(Error("GRANT_REQUIRED"))
    );
    assert!(authorize(&h, &account, "chroma", IMAGE.operation, &q).is_ok());
    assert_eq!((provider.calls, provider.charged), (1, 3));
    h.checkpoint()?;
    drop(h);
    let raw = std::fs::read(root.path().join("hub.sqlite3"))?;
    for canary in [&provider.login, "synthetic-illustration-canary"] {
        assert!(!String::from_utf8_lossy(&raw).contains(canary));
    }
    Ok(
        json!({"provider":"synthetic","submissions":provider.calls,"credits":provider.charged,"lostReply":status,"network":false}),
    )
}
