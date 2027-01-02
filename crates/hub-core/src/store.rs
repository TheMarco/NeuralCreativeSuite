use super::*;
use rusqlite::{params, Connection, OptionalExtension};
use sha2::{Digest, Sha256};
use std::{
    collections::HashMap,
    fs,
    io::Write,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};
pub struct Hub {
    pub(crate) agent: mcp::AgentDirectory,
    pub(crate) db: Connection,
    pub(crate) boot: String,
    pub(crate) navigation: Option<(Instant, String, &'static str)>,
    pub(crate) plans: HashMap<String, Plan>,
    tickets: HashMap<String, Ticket>,
    pub(crate) media_jobs: std::sync::Arc<tokio::sync::Semaphore>,
    spool: PathBuf,
}
impl Hub {
    fn validate_db(db: &Connection) -> Result<()> {
        if db.query_row("pragma quick_check(1)", [], |r| r.get::<_, String>(0))? != "ok"
            || db.prepare("pragma foreign_key_check")?.exists([])?
        {
            return Err(Error("STORAGE_UNAVAILABLE"));
        }
        Ok(())
    }
    pub fn open(root: &Path) -> Result<Self> {
        let spool = root.join("spool");
        hub_client::platform::private(&spool)?;
        let path = root.join("hub.sqlite3");
        if path.is_symlink() {
            return Err(Error("STORAGE_UNAVAILABLE"));
        }
        let mut db = Connection::open(&path)?;
        db.busy_timeout(Duration::from_secs(2))?;
        let version: i64 = db.pragma_query_value(None, "user_version", |r| r.get(0))?;
        if version > 2 {
            return Err(Error("VERSION_MISMATCH"));
        }
        db.execute_batch("PRAGMA foreign_keys=ON; PRAGMA journal_mode=WAL; PRAGMA synchronous=FULL; PRAGMA trusted_schema=OFF;")?;
        if version == 1 {
            Self::validate_db(&db)?;
            let bytes: i64 = db.query_row(
                "SELECT page_count * page_size FROM pragma_page_count,pragma_page_size",
                [],
                |r| r.get(0),
            )?;
            if fs2::available_space(root)?
                < (bytes as u64).saturating_mul(2).saturating_add(1 << 20)
            {
                return Err(Error("QUOTA_EXCEEDED"));
            }
            let backup = tempfile::NamedTempFile::new_in(root)?;
            db.backup(
                "main",
                backup.path(),
                None::<fn(rusqlite::backup::Progress)>,
            )?;
            Self::validate_db(&Connection::open(backup.path())?)?;
            backup.as_file().sync_all()?;
            backup
                .persist_noclobber(root.join(format!("pre-v2-{}.sqlite3", id())))
                .map_err(|_| Error("STORAGE_UNAVAILABLE"))?;
        }
        if version < 2 {
            let tx = db.transaction()?;
            if version == 0 {
                tx.execute_batch(include_str!("base.sql"))?;
                tx.execute_batch(include_str!("ledger.sql"))?;
            }
            tx.execute_batch(include_str!("transfer.sql"))?;
            Self::validate_db(&tx)?;
            tx.commit()?;
        } else {
            Self::validate_db(&db)?;
        }
        let tx = db.transaction()?;
        tx.execute_batch(
            "CREATE TABLE IF NOT EXISTS media_sources(job TEXT PRIMARY KEY,account TEXT NOT NULL)",
        )?;
        tx.execute_batch("CREATE TABLE IF NOT EXISTS remembered_servers(id TEXT PRIMARY KEY, revision TEXT NOT NULL, sealed BLOB NOT NULL)")?;
        // No prompts, raw results, provider job IDs or URLs in the activity history.
        tx.execute_batch("CREATE TABLE IF NOT EXISTS agent_plans(
            id TEXT PRIMARY KEY,app TEXT NOT NULL,context TEXT NOT NULL,request TEXT NOT NULL,digest TEXT NOT NULL,UNIQUE(app,request));
            CREATE TABLE IF NOT EXISTS agent_steps(offer TEXT PRIMARY KEY,account TEXT NOT NULL,plan TEXT,
            tool TEXT NOT NULL,kind TEXT NOT NULL,step TEXT NOT NULL,fingerprint TEXT NOT NULL,created INTEGER NOT NULL);
            CREATE INDEX IF NOT EXISTS gateway_account ON agent_steps(account,fingerprint);
            CREATE TABLE IF NOT EXISTS agent_policy(offer TEXT PRIMARY KEY REFERENCES agent_steps(offer) ON DELETE CASCADE,
               approval TEXT NOT NULL, reason TEXT NOT NULL, error TEXT);
            CREATE TABLE IF NOT EXISTS agent_receipts(
              offer TEXT PRIMARY KEY REFERENCES agent_steps(offer) ON DELETE CASCADE,
              account TEXT NOT NULL REFERENCES remembered_servers(id) ON DELETE CASCADE,
              expires INTEGER NOT NULL, sealed BLOB NOT NULL);
")?;
        // Retain only scope and idempotency hashes. Unapproved inputs live in memory.
        tx.execute_batch("CREATE TABLE IF NOT EXISTS agent_requests(
            offer TEXT PRIMARY KEY, app TEXT NOT NULL, context TEXT NOT NULL,
            request TEXT NOT NULL, digest TEXT NOT NULL, UNIQUE(app,request));
            CREATE INDEX IF NOT EXISTS gateway_document ON agent_requests(app,context);
            UPDATE offers SET state='cancelled' WHERE state='open' AND id IN (SELECT offer FROM agent_requests);")?;
        tx.execute("UPDATE jobs SET status=CASE WHEN status='queued' THEN 'failed' ELSE 'outcome_unknown' END,revision=revision+1,updated_ms=? WHERE status IN ('queued','dispatching','running','validating','cancel_requested')",[now()])?;
        tx.execute("UPDATE offers SET state='failed' WHERE state='queued'", [])?;
        tx.execute("DELETE FROM agent_receipts WHERE expires<=?", [now()])?;
        tx.commit()?;
        let hub = Self {
            db,
            spool,
            boot: id(),
            agent: Default::default(),
            navigation: None,
            plans: HashMap::new(),
            tickets: HashMap::new(),
            media_jobs: std::sync::Arc::new(tokio::sync::Semaphore::new(2)),
        };
        for entry in fs::read_dir(&hub.spool)? {
            let entry = entry?;
            let k = entry.file_name();
            let Some(k) = k.to_str() else { continue };
            if entry.file_type()?.is_file()
                && (k.starts_with(".tmp")
                    || (k.len() == 32
                        && k.bytes().all(|b| b.is_ascii_hexdigit())
                        && !hub
                            .db
                            .prepare("SELECT 1 FROM artifacts WHERE spool_key=?")?
                            .exists([k])?))
            {
                fs::remove_file(entry.path())?
            }
        }
        hub.prune()?;
        Ok(hub)
    }
    pub fn fail_local(&self, w: &Work) -> Result<()> {
        let tx = self.db.unchecked_transaction()?;
        tx.execute("UPDATE jobs SET status='failed',revision=revision+1,updated_ms=? WHERE app=? AND id=? AND status IN ('queued','dispatching') ",params![now(),w.app,w.job])?;
        tx.execute(
            "UPDATE offers SET state='failed' WHERE job=? AND state='queued'",
            [&w.job],
        )?;
        tx.commit()?;
        Ok(())
    }
    pub fn busy(&self) -> bool {
        self.db.query_row("SELECT EXISTS(SELECT 1 FROM jobs WHERE status in ('queued','dispatching','running'))",[],|r|r.get(0)).unwrap_or(true)
    }
    pub fn checkpoint(&self) -> Result<()> {
        self.db.execute_batch("PRAGMA wal_checkpoint(TRUNCATE)")?;
        Ok(())
    }
    pub(crate) fn local(&self, op: &catalog::Operation) -> Result<String> {
        let binding = if op.local() { "offline" } else { op.id };
        let existing=self.db.query_row("SELECT id FROM connections WHERE definition=? AND profile='user' AND endpoint_binding=?",params![op.provider,binding],|r|r.get(0)).optional()?;
        if let Some(c) = existing {
            for app in op.apps {
                self.db.execute("INSERT INTO grants VALUES('user',?,?,?,1,'denied',NULL,1) ON CONFLICT DO NOTHING",params![c,app,op.id])?;
            }
            return Ok(c);
        }
        let cn = id();
        let tx = self.db.unchecked_transaction()?;
        tx.execute("INSERT INTO connections(profile,id,definition,definition_rev,endpoint_binding,state) VALUES ('user',?,?,1,?,'ready')",params![cn,op.provider,binding])?;
        for app in op.apps {
            tx.execute(
                "INSERT INTO grants VALUES('user',?,?,?,1,?,NULL,1)",
                params![cn, app, op.id, if op.local() { "local" } else { "ask" }],
            )?;
        }
        if !op.local() {
            tx.execute(
                "INSERT INTO grants VALUES('user',?,'manager',?,1,'ask',NULL,1)",
                params![cn, op.id],
            )?;
        }
        tx.commit()?;
        Ok(cn)
    }
    pub(crate) fn grant(&self, app: &str, op: &catalog::Operation) -> Result<(String, i64)> {
        if !op.eligible(app) && (app != "manager" || op.local()) {
            return Err(Error("POLICY_DENIED"));
        }
        let cn = self.local(op)?;
        let epoch=self.db.query_row("SELECT g.epoch FROM grants g JOIN connections c ON c.profile=g.profile AND c.id=g.connection WHERE g.profile='user' AND g.connection=? AND g.app=? AND g.operation=? AND g.operation_rev=1 AND g.policy_ref IN ('local','ask','always') AND c.state='ready' AND (g.expires_ms IS NULL OR g.expires_ms>?)",params![cn,app,op.id,now()],|r|r.get(0)).optional()?.ok_or(Error("GRANT_REQUIRED"))?;
        Ok((cn, epoch))
    }
    pub(crate) fn set_grant(&mut self, p: &Value) -> Result<Value> {
        let cn = field(p, "connectionId")?;
        let app = field(p, "app")?;
        let enabled = p["enabled"].as_bool().ok_or(Error("INVALID_PARAMS"))?;
        let epoch = p["expectedEpoch"].as_i64().ok_or(Error("INVALID_PARAMS"))?;
        if !catalog::APPS.contains(&app) {
            return Err(Error("POLICY_DENIED"));
        }
        let tx = self.db.transaction()?;
        changed(tx.execute("UPDATE connections SET epoch=epoch+1 WHERE id=? AND profile='user' AND epoch=? AND state='ready'",params![cn,epoch])?)?;
        changed(tx.execute("UPDATE grants SET epoch=epoch+1,policy_ref=CASE WHEN NOT ? THEN 'denied' WHEN (SELECT endpoint_binding FROM connections WHERE id=?)='offline' THEN 'local' ELSE 'ask' END WHERE profile='user' AND connection=? AND app=? AND (policy_ref='denied')=? ",params![enabled,cn,cn,app,enabled])?)?;
        tx.execute("UPDATE jobs SET status='cancelled',revision=revision+1,updated_ms=? WHERE connection=? AND app=? AND status IN ('queued','dispatching')",params![now(),cn,app])?;
        tx.execute("UPDATE offers SET state='cancelled' WHERE job IN (SELECT id FROM jobs WHERE app=? AND connection=?) AND state IN ('ready','queued')",params![app,cn])?;
        tx.execute("UPDATE offers SET state='cancelled' WHERE state='ready' AND job IN (SELECT h.job FROM handoffs h JOIN jobs j ON j.id=h.source AND j.app=h.origin WHERE h.origin=? AND j.connection=?)",params![app,cn])?;
        // Re-enabling a grant must not revive a prior document's proposals
        // or encrypted provider receipts.
        let mut withdrawn = vec![];
        if !enabled {
            tx.execute("DELETE FROM agent_receipts WHERE offer IN (SELECT o.id FROM offers o JOIN jobs j ON j.id=o.job WHERE j.connection=? AND o.app=?)",params![cn,app])?;
            let operation: String = tx.query_row(
                "SELECT endpoint_binding FROM connections WHERE id=?",
                [cn],
                |row| row.get(0),
            )?;
            if let Some(op) = catalog::DELIVERIES.iter().find(|op| op.id == operation) {
                withdrawn=tx.prepare("UPDATE offers SET state='cancelled' WHERE state='open' AND app=? AND id IN (SELECT offer FROM agent_steps WHERE kind=?) RETURNING id")?
                    .query_map(params![app,op.kind],|r|r.get::<_,String>(0))?.collect::<rusqlite::Result<Vec<_>>>()?;
            }
        }
        tx.commit()?;
        for offer in withdrawn {
            self.agent.pending.remove(&offer);
            self.agent.dismiss(&offer);
        }
        self.tickets.retain(|_, t| t.app != app);
        Ok(json!({"epoch":epoch+1}))
    }
    pub(crate) fn prepare(&mut self, app: &str, p: &Value) -> Result<Value> {
        keys(
            p,
            &[
                "connectionId",
                "operation",
                "operationRevision",
                "args",
                "inputIds",
                "intentId",
            ],
        )?;
        if p["operationRevision"] != 1 || p["inputIds"] != json!([]) {
            return Err(Error("SCHEMA_CHANGED"));
        }
        let op = catalog::lookup(field(p, "operation")?)?;
        let args = op.normalize(&p["args"])?;
        if !op.local() && !self.online() {
            return Err(Error("OFFLINE"));
        }
        let (cn, epoch) = self.grant(app, op)?;
        if field(p, "connectionId")? != cn {
            return Err(Error("POLICY_DENIED"));
        }
        self.plans.retain(|_, p| p.until > Instant::now());
        if self.plans.len() >= 256 {
            return Err(Error("QUOTA_EXCEEDED"));
        }
        let plan_id = id();
        let confirm = !op.local() && !self.remembered(app, &cn);
        self.plans.insert(
            plan_id.clone(),
            Plan {
                cn,
                app: app.into(),
                op,
                args,
                intent: opaque(p, "intentId")?,
                epoch,
                until: Instant::now() + Duration::from_secs(120),
            },
        );
        Ok(
            json!({"planId":plan_id,"expiresInMs":120000,"permissionEpoch":epoch,"requiresConfirmation":confirm,"destination":if op.local(){"offline"}else{"design.googleapis.com"},"dataClasses":if op.local(){json!([])}else if op.kind=="paletteRoles.v1"{json!(["color"])}else{json!(["query"])},"charge":{"kind":"noBillingAuthority"}}),
        )
    }
    pub(crate) fn commit(&mut self, app: &str, p: &Value, offer: Option<&str>) -> Result<Reply> {
        keys(p, &["planId", "intentId"])?;
        let pid = field(p, "planId")?;
        let intent = opaque(p, "intentId")?;
        if let Some((old, job, state)) = self
            .db
            .query_row(
                "SELECT plan_id,id,status FROM jobs WHERE profile='user' AND app=? AND intent=?",
                params![app, intent],
                |r| {
                    Ok((
                        r.get::<_, String>(0)?,
                        r.get::<_, String>(1)?,
                        r.get::<_, String>(2)?,
                    ))
                },
            )
            .optional()?
        {
            if old != pid {
                return Err(Error("INTENT_CONFLICT"));
            }
            return Ok(json!({"jobId":job,"state":state,"replayed":true}).into());
        }
        let plan = self
            .plans
            .get(pid)
            .filter(|a| a.app == app && a.intent == intent && a.until > Instant::now())
            .ok_or(Error("PLAN_EXPIRED"))?;
        let (cn, epoch) = self.grant(app, plan.op)?;
        if cn != plan.cn || epoch != plan.epoch {
            return Err(Error("GRANT_REQUIRED"));
        }
        let job = id();
        let at = now();
        if !plan.op.local() && !self.online() {
            return Err(Error("OFFLINE"));
        }
        // Only a broker-classified helper proposal can use the existing grant
        // without a per-call consent. No synthetic user decision is recorded.
        let routine =
            plan.op.provider == "mcp.media" && offer.is_some_and(|id| self.agent.automatic(id));
        let confirm = !routine && !plan.op.local() && !self.remembered(app, &cn);
        let mac = hex::encode(Sha256::digest(serde_json::to_vec(&json!([
            pid, app, cn, plan.op.id, epoch, plan.args
        ]))?));
        let tx = self.db.transaction()?;
        if confirm {
            changed(tx.execute("UPDATE consents SET consumed=1 WHERE app=? AND plan=? AND epoch=? AND consumed=0 AND expires>?",params![app,pid,epoch,at])?).map_err(|_|Error("GRANT_REQUIRED"))?;
        }
        if tx.query_row(
            "SELECT count(*) FROM jobs WHERE status IN ('queued','dispatching')",
            [],
            |r| r.get::<_, u32>(0),
        )? >= 64
        {
            return Err(Error("QUOTA_EXCEEDED"));
        }
        tx.execute(
            "INSERT INTO jobs VALUES ('user',?,?,?,?,?,?,?,1,?,'queued',1,NULL,?,?)",
            params![app, job, intent, pid, mac, cn, plan.op.id, epoch, at, at],
        )?;
        if plan.op.provider == "mcp.media" {
            tx.execute(
                "INSERT INTO media_sources VALUES(?,?)",
                params![job, field(&plan.args, "source")?],
            )?;
        }
        if let Some(o) = offer {
            changed(tx.execute("UPDATE offers SET state='queued',job=? WHERE id=? AND app=? AND state='open' AND expires>?",params![job,o,app,at])?)?
        }
        tx.commit()?;
        let plan = self.plans.remove(pid).unwrap();
        Ok(Reply {
            value: json!({"jobId":job,"state":"queued","replayed":false}),
            work: Some(Work {
                cn,
                app: app.into(),
                job,
                op: plan.op,
                args: plan.args,
                epoch,
            }),
        })
    }
    pub(crate) fn cancel_media(&mut self, account: &str) -> Result<()> {
        let tx = self.db.transaction()?;
        tx.execute("UPDATE offers SET state='cancelled' WHERE state='open' AND id IN (SELECT offer FROM agent_steps WHERE account=?)",[account])?;
        tx.execute("UPDATE jobs SET status='cancelled',revision=revision+1,updated_ms=? WHERE id IN (SELECT job FROM media_sources WHERE account=?) AND status IN ('queued','dispatching','running','validating','cancel_requested','ready') AND id IN (SELECT job FROM offers WHERE state IN ('queued','ready'))",params![now(),account])?;
        tx.execute("UPDATE offers SET state='cancelled' WHERE job IN (SELECT job FROM media_sources WHERE account=?) AND state IN ('queued','ready')",[account])?;
        tx.execute("DELETE FROM media_sources WHERE account=?", [account])?;
        tx.execute("DELETE FROM agent_receipts WHERE account=?", [account])?;
        tx.commit()?;
        self.agent.forget(account);
        Ok(())
    }
    pub fn online(&self) -> bool {
        self.db
            .query_row(
                "SELECT value=0 FROM settings WHERE key='offline'",
                [],
                |r| r.get(0),
            )
            .unwrap_or(false)
    }
    pub(crate) fn remembered(&self, app: &str, cn: &str) -> bool {
        self.db.query_row("SELECT policy_ref='always' FROM grants WHERE profile='user' AND connection=? AND app=?",params![cn,app],|r|r.get(0)).unwrap_or(false)
    }
    pub fn permitted(&self, w: &Work) -> bool {
        (w.op.local() || self.online())
            && self
                .grant(&w.app, w.op)
                .is_ok_and(|v| v.0 == w.cn && v.1 == w.epoch)
            && self
                .db
                .query_row(
                    "SELECT status='dispatching' FROM jobs WHERE id=? AND app=?",
                    params![w.job, w.app],
                    |r| r.get(0),
                )
                .unwrap_or(false)
    }
    pub fn dispatch(&self, w: &Work) -> Result<()> {
        if !w.op.local() && !self.online() {
            return Err(Error("OFFLINE"));
        }
        if self.grant(&w.app, w.op)? != (w.cn.clone(), w.epoch) {
            return Err(Error("GRANT_REQUIRED"));
        }
        changed(self.db.execute("UPDATE jobs SET status='dispatching',revision=revision+1,updated_ms=? WHERE app=? AND id=? AND status='queued' AND permission_epoch=?",params![now(),w.app,w.job,w.epoch])?)
    }
    pub fn finish(&mut self, w: &Work, product: Result<catalog::Product>) -> Result<()> {
        self.finish_report(w, product, None, None)
    }
    pub(crate) fn finish_report(
        &mut self,
        w: &Work,
        product: Result<catalog::Product>,
        submission_error: Option<(Option<i32>, Option<&'static str>)>,
        receipt: Option<(&str, &[u8], i64)>,
    ) -> Result<()> {
        let allowed = self.permitted(w);
        let state = if allowed && product.is_ok() {
            "ready"
        } else {
            "failed"
        };
        let intermediate = product
            .as_ref()
            .is_ok_and(|v| v.output["intermediate"] == true);
        let at = now();
        let tx = self.db.transaction()?;
        changed(tx.execute("UPDATE jobs SET status=?,revision=revision+1,updated_ms=? WHERE app=? AND id=? AND status='dispatching'",params![if allowed && matches!(&product,Err(Error("OUTCOME_UNKNOWN" | "RESULT_UNAVAILABLE"))){"outcome_unknown"}else{state},at,w.app,w.job])?)?;
        if state == "failed" {
            let reason = if !allowed {
                "GRANT_REQUIRED"
            } else {
                product.as_ref().err().map_or("PROVIDER_ERROR", |e| e.0)
            };
            let mut descriptor = json!({"error":reason});
            if let Some((code, field)) =
                submission_error.filter(|_| reason == "DREAMINA_SUBMISSION_REJECTED")
            {
                descriptor["providerCode"] = json!(code);
                descriptor["parameter"] = json!(field);
            }
            tx.execute(
                "INSERT INTO results VALUES(?,?)",
                params![w.job, descriptor.to_string()],
            )?;
        }
        if let Some(product) = product.ok().filter(|_| allowed) {
            if let Some((offer, bytes, until)) = receipt.filter(|_| intermediate) {
                tx.execute("INSERT INTO agent_receipts(offer,account,expires,sealed)
                    SELECT t.offer,t.account,?,? FROM agent_steps t JOIN remembered_servers a ON a.id=t.account
                    JOIN offers o ON o.id=t.offer WHERE t.offer=? AND o.job=?",
                    params![until,bytes,offer,w.job])?;
                tx.execute(
                    "DELETE FROM agent_receipts WHERE expires<=? OR offer NOT IN
                    (SELECT offer FROM agent_receipts ORDER BY rowid DESC LIMIT 128)",
                    [at],
                )?;
            }
            if let Some((mime, data)) = product.media {
                let k = id();
                let mut tmp = tempfile::NamedTempFile::new_in(&self.spool)?;
                tmp.write_all(&data)?;
                tmp.as_file().sync_all()?;
                tmp.persist_noclobber(self.spool.join(&k))
                    .map_err(|_| Error("STORAGE_UNAVAILABLE"))?;
                tx.execute(
                    "INSERT INTO artifacts VALUES ('user',?,?,?,?,?,?,?,?)",
                    params![
                        w.app,
                        id(),
                        w.job,
                        k,
                        mime,
                        data.len() as i64,
                        hex::encode(Sha256::digest(data)),
                        at + 72 * 3600000
                    ],
                )?;
            }
            tx.execute(
                "INSERT INTO results VALUES(?,?)",
                params![w.job, product.output.to_string()],
            )?;
        }
        tx.execute(
            "UPDATE offers SET state=?,expires=? WHERE job=? AND state='queued'",
            params![
                if intermediate && allowed {
                    "accepted"
                } else {
                    state
                },
                at + 600000,
                w.job
            ],
        )?;
        tx.commit()?;
        Ok(())
    }
    pub(crate) fn job(&self, app: &str, job: &str) -> Result<Value> {
        let (op,state,epoch,rev,cn):(String,String,i64,i64,String)=self.db.query_row("SELECT operation,status,permission_epoch,revision,connection FROM jobs WHERE profile='user' AND app=? AND id=?",params![app,job],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?,r.get(4)?))).optional()?.ok_or(Error("POLICY_DENIED"))?;
        let mut result = json!({"jobId":job,"state":state,"operation":op,"revision":rev});
        if matches!(state.as_str(), "failed" | "outcome_unknown") {
            let reason: Option<String> = self
                .db
                .query_row(
                    "SELECT json_extract(descriptor,'$.error') FROM results WHERE job=?",
                    [job],
                    |r| r.get(0),
                )
                .optional()?;
            result["error"] = json!(reason);
        }
        if state == "ready" {
            if app == "ovp" {
                let source:Option<(String,String,i64,String)>=self.db.query_row(
                    "SELECT h.origin,h.source,o.expires,o.state FROM handoffs h JOIN offers o ON h.job=o.job WHERE h.job=?",
                    [job],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?))).optional()?;
                if let Some((owner, original, expires, status)) = source {
                    if expires <= now() || status != "ready" {
                        return Err(Error("LEASE_EXPIRED"));
                    }
                    if !matches!(owner.as_str(), "audacity" | "chroma")
                        || self.job(&owner, &original)?["state"] != "ready"
                    {
                        return Err(Error("GRANT_REQUIRED"));
                    }
                }
            }
            if self.grant(
                app,
                catalog::DELIVERIES
                    .iter()
                    .find(|v| v.id == op)
                    .map(Ok)
                    .unwrap_or_else(|| catalog::lookup(&op))?,
            )? != (cn, epoch)
            {
                return Err(Error("GRANT_REQUIRED"));
            }
            let desc: String =
                self.db
                    .query_row("SELECT descriptor FROM results WHERE job=?", [job], |r| {
                        r.get(0)
                    })?;
            result["output"] = serde_json::from_str(&desc)?;
            let art=self.db.query_row("SELECT id,content_type,bytes,sha256,spool_key,expires_ms FROM artifacts WHERE app=? AND job=?",params![app,job],|r|Ok((json!({"id":r.get::<_,String>(0)?,"contentType":r.get::<_,String>(1)?,"bytes":r.get::<_,i64>(2)?,"sha256":r.get::<_,String>(3)?}),r.get::<_,String>(4)?,r.get::<_,i64>(5)?))).optional()?;
            if let Some((a, k, t)) = art {
                if t <= now() || !self.spool.join(k).is_file() {
                    return Err(Error("LEASE_EXPIRED"));
                }
                result["artifacts"] = json!([a])
            } else {
                result["artifacts"] = json!([])
            }
        }
        Ok(result)
    }
    /// A human-approved local handoff creates a new recipient-specific job and
    /// lease. It never schedules the originating operation a second time.
    pub(crate) fn share(&mut self, p: &Value) -> Result<Value> {
        keys(p, &["jobId", "recipient"])?;
        if field(p, "recipient")? != "ovp" {
            return Err(Error("POLICY_DENIED"));
        }
        let source = opaque(p, "jobId")?;
        let owner:String=self.db.query_row("SELECT app FROM jobs WHERE id=? AND app IN ('chroma','audacity') AND status='ready'", [&source],|r|r.get(0)).optional()?.ok_or(Error("POLICY_DENIED"))?;
        let original = self.job(&owner, &source)?;
        let op = catalog::lookup(field(&original, "operation")?)?;
        let (cn, epoch) = self.grant("ovp", op)?;
        let label = match (owner.as_str(), op.kind) {
            ("chroma", "image.png.v1") => "NeuralChroma",
            ("audacity", "audio.wav.v1") => "Audacity Studio",
            _ => return Err(Error("UNSUPPORTED_OUTPUT")),
        };
        let existing:Option<(String,String,i64)>=self.db.query_row("SELECT o.id,o.state,o.expires FROM offers o JOIN handoffs h ON h.job=o.job WHERE h.origin=? AND h.source=?",params![owner,source],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?))).optional()?;
        let mut out = original["output"].clone();
        out["source"] = json!(label);
        out["message"] = json!(format!("{label} · {}", field(&out, "message")?));
        let (key, until): (String, i64) = self.db.query_row(
            "SELECT spool_key,expires_ms FROM artifacts WHERE job=? AND app=?",
            params![source, owner],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?;
        let at = now();
        let expiry = until.min(at + 600_000);
        if expiry <= at || !self.spool.join(&key).symlink_metadata()?.is_file() {
            return Err(Error("LEASE_EXPIRED"));
        }
        // Keep one stable logical transfer ID. An explicit re-offer rotates
        // the asset and grant epoch, never the editor's deduplication key.
        if let Some((oid, state, expires)) = existing {
            if state == "accepted" {
                return Err(Error("ALREADY_RECEIVED"));
            }
            if state == "ready" && expires > at {
                return Ok(json!({"id":oid,"state":state,"replayed":true}));
            }
            let tx = self.db.transaction()?;
            let (old_asset,old_key):(String,String)=tx.query_row("SELECT a.id,a.spool_key FROM artifacts a JOIN offers o ON a.job=o.job WHERE o.id=? AND a.app='ovp'",[&oid],|r|Ok((r.get(0)?,r.get(1)?)))?;
            changed(tx.execute("UPDATE jobs SET permission_epoch=?,revision=revision+1,updated_ms=? WHERE app='ovp' AND id=(SELECT job FROM offers WHERE id=?) AND connection=? AND status='ready'",params![epoch,at,oid,cn])?)?;
            changed(tx.execute("UPDATE offers SET state='ready',receipt=NULL,expires=? WHERE id=? AND app='ovp' AND state!='accepted'",params![expiry,oid])?)?;
            let fresh = id();
            changed(tx.execute(
                "UPDATE artifacts SET id=?,spool_key=?,expires_ms=? WHERE app='ovp' AND id=?",
                params![id(), fresh, expiry, old_asset],
            )?)?;
            let dest = self.spool.join(fresh);
            fs::hard_link(self.spool.join(&key), &dest)?;
            if let Err(e) = tx.commit() {
                let _ = fs::remove_file(dest);
                return Err(e.into());
            }
            self.tickets.retain(|_, t| t.asset != old_asset);
            if old_key.len() == 32 && old_key.bytes().all(|b| b.is_ascii_hexdigit()) {
                let _ = fs::remove_file(self.spool.join(old_key));
            }
            return Ok(json!({"id":oid,"state":"ready","replayed":false}));
        }
        let job = id();
        let oid = id();
        let copy = id();
        let tx = self.db.transaction()?;
        tx.execute(
            "INSERT INTO jobs VALUES('user','ovp',?,?,?,?,?,?,1,?,'ready',1,NULL,?,?)",
            params![job, id(), id(), id(), cn, op.id, epoch, at, at],
        )?;
        tx.execute(
            "INSERT INTO results VALUES(?,?)",
            params![job, out.to_string()],
        )?;
        changed(tx.execute("INSERT INTO artifacts SELECT 'user','ovp',?,?,?,content_type,bytes,sha256,? FROM artifacts WHERE job=? AND app=?",params![id(),job,copy,expiry,source,owner])?)?;
        tx.execute(
            "INSERT INTO offers VALUES(?,'ovp',?,?,'ready',?,NULL)",
            params![oid, json!([op.kind]).to_string(), expiry, job],
        )?;
        tx.execute(
            "INSERT INTO handoffs VALUES(?,?,?)",
            params![job, owner, source],
        )?;
        // Immutable spool files share blocks only. Neither editor learns a path.
        let dest = self.spool.join(copy);
        fs::hard_link(self.spool.join(key), &dest)?;
        if let Err(e) = tx.commit() {
            let _ = fs::remove_file(dest);
            return Err(e.into());
        }
        Ok(json!({"id":oid,"state":"ready","replayed":false}))
    }
    fn asset(&self, app: &str, asset: &str) -> Result<(String, String)> {
        let (job, k): (String, String) = self
            .db
            .query_row(
                "SELECT job,spool_key FROM artifacts WHERE id=? AND app=? AND expires_ms>?",
                params![asset, app, now()],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?
            .ok_or(Error("LEASE_EXPIRED"))?;
        let j = self.job(app, &job)?;
        if j["state"] != "ready" {
            return Err(Error("POLICY_DENIED"));
        }
        Ok((job, k))
    }
    pub(crate) fn ticket(&mut self, app: &str, session: &str, asset: &str) -> Result<Value> {
        self.asset(app, asset)?;
        self.tickets.retain(|_, v| v.until > Instant::now());
        if self.tickets.len() >= 128 {
            return Err(Error("QUOTA_EXCEEDED"));
        }
        let t = id();
        self.tickets.insert(
            t.clone(),
            Ticket {
                app: app.into(),
                session: session.into(),
                asset: asset.into(),
                until: Instant::now() + Duration::from_secs(30),
            },
        );
        Ok(json!({"ticket":t}))
    }
    pub fn redeem(&mut self, app: &str, session: &str, ticket: &str) -> Result<(fs::File, String)> {
        let t = self
            .tickets
            .remove(ticket)
            .filter(|t| t.app == app && t.session == session && t.until > Instant::now())
            .ok_or(Error("LEASE_EXPIRED"))?;
        let (_, key) = self.asset(app, &t.asset)?;
        let path = self.spool.join(key);
        if !path.symlink_metadata()?.is_file() {
            return Err(Error("INVALID_ARTIFACT"));
        }
        Ok((fs::File::open(path)?, t.asset))
    }
    pub fn can_read(&self, app: &str, asset: &str) -> bool {
        self.asset(app, asset).is_ok()
    }
    pub fn prune(&self) -> Result<Value> {
        let mut n = 0;
        for item in self
            .db
            .prepare("SELECT spool_key FROM artifacts WHERE expires_ms<=?")?
            .query_map([now()], |r| r.get::<_, String>(0))?
        {
            let k = item?;
            if k.len() == 32
                && k.bytes().all(|x| x.is_ascii_hexdigit())
                && fs::remove_file(self.spool.join(k)).is_ok()
            {
                n += 1
            }
        }
        Ok(json!({"removed":n}))
    }
}
