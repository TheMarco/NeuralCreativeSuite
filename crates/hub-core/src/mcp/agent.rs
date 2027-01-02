//! Editor-visible projection of the manager's live creative directory.
//! Neither the credentials nor arbitrary MCP methods cross this boundary.
use super::*;
use creative::Action;
use gateway::Approval;
use rusqlite::{params, OptionalExtension};
use sha2::{Digest, Sha256};
use std::sync::Weak;

struct Listing {
    account: String,
    provider: &'static str,
    label: String,
    expires: Option<i64>,
    action: Action,
    approval: Approval,
}

pub(crate) struct Proposal {
    pub account: String,
    pub token: String,
    pub args: Value,
    pub epoch: i64,
    pub context: String,
    until: i64,
    pub(super) approval: Approval,
}
#[derive(Default)]
pub(crate) struct AgentDirectory {
    manager: Weak<tokio::sync::Notify>,
    tools: Vec<Listing>,
    pub(crate) pending: BTreeMap<String, Proposal>,
    pub(super) quotes: BTreeMap<String, pricing::Request>,
    pub(super) cache: gateway::Cache,
}

impl AgentDirectory {
    pub(crate) fn automatic(&self, offer: &str) -> bool {
        self.pending
            .get(offer)
            .is_some_and(|p| p.approval == Approval::Automatic)
    }
    pub(crate) fn pricing(&self, offer: &str) -> bool {
        self.pending
            .get(offer)
            .is_some_and(|p| p.approval == Approval::QuoteThenOnce)
            && !self
                .quotes
                .get(offer)
                .is_some_and(|q| q.valid() && matches!(q.result, Some(Ok(_))))
    }
    pub(crate) fn dismiss(&mut self, offer: &str) {
        self.quotes.remove(offer);
    }
    pub(crate) fn forget(&mut self, account: &str) {
        self.cache.forget(account);
        self.quotes.retain(|_, q| q.valid() && q.account != account);
        self.pending.retain(|_, p| p.account != account);
    }

    pub(super) fn source_active(&self, scope: &gateway::Scope) -> bool {
        self.manager.upgrade().is_some()
            && self.tools.iter().any(|t| {
                t.account == scope.account
                    && t.action.op.kind == scope.kind
                    && t.action.fingerprint() == scope.fingerprint
                    && t.expires.is_none_or(|e| e > now())
            })
    }
    pub(super) fn active(&self, token: &str) -> bool {
        self.manager.upgrade().is_some()
            && self
                .tools
                .iter()
                .any(|t| t.action.token == token && t.expires.is_none_or(|e| e > now()))
    }
}

impl DirectorySession {
    /// Wake only the authenticated manager session. No credentials are shared
    /// with editor sessions, and dispatch does not depend on a visible window.
    pub async fn automatic_requested(&self) {
        self.lifetime.notified().await;
    }

    pub fn process_automatic(&self, db: Db) -> Result<()> {
        let requests = {
            let h = db.lock().map_err(|_| OFFLINE)?;
            if !h.agent.manager.ptr_eq(&Arc::downgrade(&self.lifetime)) {
                return Ok(());
            }
            h.agent
                .pending
                .iter()
                .filter_map(|(offer, p)| {
                    if p.until <= now()
                        || matches!(p.approval, Approval::Once(_))
                        || h.agent.quotes.contains_key(offer)
                    {
                        return None;
                    }
                    Some((
                        offer.clone(),
                        p.approval,
                        json!({
                            "id":offer,"account":p.account,"token":p.token,"args":p.args
                        }),
                    ))
                })
                .collect::<Vec<_>>()
        };
        for (offer, approval, params) in requests {
            let result = match approval {
                Approval::Automatic => self.start_read(db.clone(), &params),
                Approval::QuoteThenOnce => self.start_quote(db.clone(), &params),
                Approval::Once(_) => continue,
            };
            if let Err(error) = result {
                let mut h = db.lock().map_err(|_| OFFLINE)?;
                if !h.agent.pending.contains_key(&offer) || h.agent.quotes.contains_key(&offer) {
                    continue;
                }
                if error == Error("CONNECTION_BUSY") {
                    // Capacity is checked before any provider request. Wake
                    // when a slot becomes available, never retry a submission.
                    let slots = h.media_jobs.clone();
                    let session = Arc::downgrade(&self.lifetime);
                    tokio::spawn(async move {
                        if let Ok(slot) = slots.acquire_owned().await {
                            drop(slot);
                            if let Some(signal) = session.upgrade() {
                                signal.notify_one();
                            }
                        }
                    });
                    break;
                }
                let tx = h.db.transaction()?;
                if tx.execute(
                    "UPDATE offers SET state='failed' WHERE id=? AND state='open'",
                    [&offer],
                )? > 0
                {
                    tx.execute(
                        "UPDATE agent_policy SET error=? WHERE offer=?",
                        params![error.0, offer],
                    )?;
                }
                tx.commit()?;
                h.agent.pending.remove(&offer);
            }
        }
        Ok(())
    }

    // Share only the broker's projected creative schemas and account labels.
    pub(super) fn publish(&self, db: &Db) -> Result<()> {
        let mut listings = vec![];
        for (key, a) in self.accounts.iter().filter(|(_, a)| a.usable()) {
            for action in &a.directory.actions {
                listings.push(Listing {
                    account: key.clone(),
                    provider: a.config.profile.id,
                    label: a.config.label.clone(),
                    expires: a.config.expires,
                    action: action.clone(),
                    approval: a.config.approval(action),
                });
            }
        }
        let mut hub = db.lock().map_err(|_| OFFLINE)?;
        if let Some(key) = &self.saved.key {
            let h = &mut *hub;
            for (account, a) in &self.accounts {
                if a.usable()
                    && a.revision.is_some()
                    && !h.agent.tools.iter().any(|t| t.account == *account)
                {
                    h.agent.cache.restore(&h.db, account, key)?;
                }
            }
        }
        if !hub.agent.manager.ptr_eq(&Arc::downgrade(&self.lifetime)) {
            // A new manager must not inherit work from the previous session.
            let stale = hub
                .agent
                .pending
                .iter()
                .filter(|(_, p)| !matches!(p.approval, Approval::Once(_)))
                .map(|(id, _)| id.clone())
                .collect::<Vec<_>>();
            for id in stale {
                hub.db.execute(
                    "UPDATE offers SET state='cancelled' WHERE id=? AND state='open'",
                    [&id],
                )?;
                hub.agent.pending.remove(&id);
                hub.agent.dismiss(&id);
            }
        }
        hub.agent.manager = Arc::downgrade(&self.lifetime);
        hub.agent.tools = listings;
        hub.agent.cache.expire();
        hub.agent.pending.retain(|_, p| p.until > now());
        hub.agent.quotes.retain(|_, q| q.valid());
        Ok(())
    }
}

impl Listing {
    fn summary(&self) -> Value {
        let mut row = json!({"providerId":self.account,"toolId":self.action.token,"name":self.action.name,
            "kind":self.action.op.kind,"declared":self.action.declared,"step":self.action.step().name(),
            "compatibility":"experimental"});
        self.approval.annotate(&mut row);
        row
    }
    fn schema(&self) -> Result<Value> {
        let mut row = self.action.describe(self.approval);
        row["providerId"] = json!(self.account);
        Ok(row)
    }
}

impl Hub {
    pub(crate) fn agent_invoke(&mut self, app: &str, p: &Value) -> Result<Value> {
        keys(p, &["name", "arguments", "context"])?;
        let name = field(p, "name")?;
        let args = &p["arguments"];
        let ctx = opaque(p, "context")?;
        let denied = Error("POLICY_DENIED");
        if matches!(name, "hub_job_status" | "hub_import_result") {
            keys(args, &["jobId"])?;
            return self.agent_status(
                app,
                &ctx,
                field(args, "jobId")?,
                name == "hub_import_result",
            );
        }
        match name {
            "hub_execute_tool" | "hub_prepare_plan" => {
                return self.prepare_agent(app, &ctx, args, name == "hub_prepare_plan")
            }
            "hub_list_jobs" => {
                keys(args, &["planId"])?;
                return self.job_list(
                    app,
                    &ctx,
                    args.get("planId")
                        .map(|_| field(args, "planId"))
                        .transpose()?,
                );
            }
            "hub_cancel_job" => {
                keys(args, &["jobId"])?;
                return self.cancel_agent(app, &ctx, field(args, "jobId")?);
            }
            _ => {}
        }
        if !self.online() {
            return Err(OFFLINE);
        }
        let _manager = self
            .agent
            .manager
            .upgrade()
            .ok_or(Error("MANAGER_REQUIRED"))?;
        let visible = |t: &&Listing| {
            t.expires.is_none_or(|e| e > now())
                && t.action.op.eligible(app)
                && self.grant(app, t.action.op).is_ok()
        };
        let mut listings = self.agent.tools.iter().filter(visible);
        let result = match name {
            "hub_list_providers" => {
                keys(args, &[])?;
                let mut rows = BTreeMap::new();
                for t in listings {
                    rows.entry(&t.account).or_insert_with(
                        || json!({"providerId":t.account,"provider":t.provider,"label":t.label,"status":"connected"}),
                    );
                }
                json!({"providers":rows.into_values().collect::<Vec<_>>()})
            }
            "hub_list_tools" => {
                keys(args, &["providerId"])?;
                let filter = args
                    .get("providerId")
                    .map(|_| field(args, "providerId"))
                    .transpose()?;
                let tools = listings
                    .filter(|t| filter.is_none_or(|k| k == t.account))
                    .map(|t| {
                        let mut row = t.summary();
                        if self.verified(&t.account, app, &t.action)? {
                            row["compatibility"] = json!("verified")
                        }
                        Ok(row)
                    })
                    .collect::<Result<Vec<_>>>()?;
                json!({"tools":tools})
            }
            "hub_get_tool_schema" => {
                keys(args, &["toolId"])?;
                let tool = field(args, "toolId")?;
                let t = listings
                    .find(|t| t.action.token == tool)
                    .ok_or(Error("SCHEMA_CHANGED"))?;
                let mut row = t.schema()?;
                if self.verified(&t.account, app, &t.action)? {
                    row["compatibility"] = json!("verified")
                }
                row
            }
            _ => return Err(denied),
        };
        if serde_json::to_vec(&result)?.len() > 900_000 {
            return Err(Error("QUOTA_EXCEEDED"));
        }
        Ok(result)
    }

    fn job_list(&self, app: &str, ctx: &str, plan: Option<&str>) -> Result<Value> {
        let ids=self.db.prepare("SELECT a.offer FROM agent_requests a LEFT JOIN agent_steps t ON t.offer=a.offer
            WHERE a.app=? AND a.context=? AND (? IS NULL OR t.plan=?) ORDER BY a.rowid DESC LIMIT 50")?
            .query_map(params![app,ctx,plan,plan],|r|r.get::<_,String>(0))?.collect::<std::result::Result<Vec<_>,_>>()?;
        let mut jobs = vec![];
        for id in ids {
            let mut row = self.agent_status(app, ctx, &id, false)?;
            row.as_object_mut().unwrap().remove("result");
            jobs.push(row);
        }
        if plan.is_some() {
            jobs.reverse();
        }
        Ok(json!({"jobs":jobs,"planId":plan}))
    }
    fn cancel_agent(&mut self, app: &str, ctx: &str, job: &str) -> Result<Value> {
        let status = self.agent_status(app, ctx, job, false)?;
        match status["state"].as_str() {
            Some("awaitingApproval" | "queued") if self.agent.pending.contains_key(job) => {
                changed(self.db.execute(
                    "UPDATE offers SET state='cancelled' WHERE id=? AND app=? AND state='open'",
                    params![job, app],
                )?)?;
                self.agent.pending.remove(job);
                self.agent.quotes.remove(job);
            }
            Some("queued" | "dispatching") => {
                let id: String = self.db.query_row(
                    "SELECT job FROM offers WHERE id=? AND app=?",
                    params![job, app],
                    |r| r.get(0),
                )?;
                self.cancel(app, &id)?;
            }
            Some("cancelled") => {}
            _ => return Err(Error("REQUEST_ENDED")),
        }
        let mut v = self.agent_status(app, ctx, job, false)?;
        v["providerCancellationConfirmed"] = json!(false);
        Ok(v)
    }

    fn prepare_agent(&mut self, app: &str, ctx: &str, args: &Value, batch: bool) -> Result<Value> {
        let (items, plan) = if batch {
            keys(args, &["requestId", "items"])?;
            let items = args["items"]
                .as_array()
                .filter(|a| (2..=8).contains(&a.len()))
                .ok_or(BAD)?;
            for item in items {
                keys(item, &["toolId", "arguments"])?
            }
            (items.as_slice(), Some(id()))
        } else {
            keys(args, &["requestId", "toolId", "arguments"])?;
            (std::slice::from_ref(args), None)
        };
        let request = uuid::Uuid::parse_str(field(args, "requestId")?)
            .map_err(|_| BAD)?
            .simple()
            .to_string();
        let mut canonical = args.clone();
        canonical.as_object_mut().unwrap().remove("requestId");
        let body = if batch {
            serde_json::to_vec(&canonical)?
        } else {
            serde_json::to_vec(&json!([args["toolId"], args["arguments"]]))?
        };
        if body.len() > 65536 {
            return Err(Error("QUOTA_EXCEEDED"));
        }
        let digest = hex::encode(Sha256::digest(body));
        let prior: Option<(String, String, String, bool)> = self
            .db
            .query_row(
                "SELECT offer,context,digest,0 FROM agent_requests WHERE app=?1 AND request=?2
            UNION ALL SELECT id,context,digest,1 FROM agent_plans WHERE app=?1 AND request=?2",
                params![app, request],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
            )
            .optional()?;
        if let Some((job, context, old, group)) = prior {
            if group != batch || context != ctx || digest != old {
                return Err(Error("CONFLICT"));
            }
            return if batch {
                self.job_list(app, ctx, Some(&job))
            } else {
                self.agent_status(app, ctx, &job, false)
            };
        }
        if !self.online() {
            return Err(OFFLINE);
        }
        let _manager = self
            .agent
            .manager
            .upgrade()
            .ok_or(Error("MANAGER_REQUIRED"))?;
        let until = now() + 600_000;
        let mut ready = vec![];
        for item in items {
            let tool = field(item, "toolId")?;
            let t = self
                .agent
                .tools
                .iter()
                .find(|t| {
                    t.action.token == tool
                        && t.expires.is_none_or(|e| e > now())
                        && t.action.op.eligible(app)
                        && self.grant(app, t.action.op).is_ok()
                })
                .ok_or(Error("SCHEMA_CHANGED"))?;
            let a = &t.action;
            let input = &item["arguments"];
            a.validate(input)?;
            let epoch = self.grant(app, a.op)?.1;
            let scope = gateway::Scope {
                app: app.into(),
                ctx: ctx.into(),
                account: t.account.clone(),
                kind: a.op.kind,
                epoch,
                fingerprint: a.fingerprint(),
            };
            self.agent.cache.resolve(self, &scope, a, input)?;
            let proposal = Proposal {
                account: t.account.clone(),
                token: tool.into(),
                args: input.clone(),
                epoch,
                context: ctx.into(),
                until,
                approval: t.approval,
            };
            ready.push((
                id(),
                proposal,
                a.op.kind,
                a.name.clone(),
                a.step().name(),
                a.fingerprint(),
            ));
        }
        let first = ready[0].0.clone();
        let tx = self.db.unchecked_transaction()?;
        let n: i64 = tx.query_row(
            "SELECT count(*) FROM offers WHERE app=? AND state='open' AND expires>?",
            params![app, now()],
            |r| r.get(0),
        )?;
        if n + ready.len() as i64 > 16 {
            return Err(Error("QUOTA_EXCEEDED"));
        }
        if let Some(plan) = &plan {
            tx.execute(
                "INSERT INTO agent_plans VALUES(?,?,?,?,?)",
                params![plan, app, ctx, request, digest],
            )?;
        }
        for (offer, proposal, kind, name, step, fingerprint) in &ready {
            tx.execute(
                "INSERT INTO offers(id,app,kinds,expires,state) VALUES(?,?,?,?,'open')",
                params![offer, app, json!([kind]).to_string(), until],
            )?;
            let unique = if batch { id() } else { request.clone() };
            tx.execute(
                "INSERT INTO agent_requests(offer,app,context,request,digest) VALUES(?,?,?,?,?)",
                params![offer, app, ctx, unique, digest],
            )?;
            tx.execute("INSERT INTO agent_steps(offer,account,plan,tool,kind,step,fingerprint,created) VALUES(?,?,?,?,?,?,?,?)",
                params![offer,proposal.account,plan,name,kind,step,fingerprint,now()])?;
            tx.execute(
                "INSERT INTO agent_policy(offer,approval,reason) VALUES(?,?,?)",
                params![offer, proposal.approval.mode(), proposal.approval.reason()],
            )?;
        }
        tx.commit()?;
        let wake = ready
            .iter()
            .any(|(_, p, ..)| !matches!(p.approval, Approval::Once(_)));
        for (offer, p, ..) in ready {
            self.agent.pending.insert(offer, p);
        }
        if wake {
            _manager.notify_one();
        }
        if batch {
            self.job_list(app, ctx, plan.as_deref())
        } else {
            self.agent_status(app, ctx, &first, false)
        }
    }

    pub(super) fn verified(&self, account: &str, app: &str, a: &Action) -> Result<bool> {
        // Only an actual receipt for this app, account and exact live schema
        // is evidence. Connection success or a job ID is not a verification.
        Ok(self
            .db
            .prepare(
                "SELECT 1 FROM agent_steps t JOIN offers o ON t.offer=o.id
          WHERE t.account=? AND o.app=? AND t.kind=? AND t.tool=? AND t.fingerprint=?
          AND o.state='accepted' AND o.receipt IS NOT NULL AND o.receipt!=''",
            )?
            .exists(params![account, app, a.op.kind, a.name, a.fingerprint()])?)
    }

    fn agent_status(&self, app: &str, context: &str, offer: &str, import: bool) -> Result<Value> {
        let (state,expires,job,error):(String,i64,Option<String>,Option<String>)=self.db.query_row(
            "SELECT o.state,o.expires,j.status,json_extract(r.descriptor,'$.error') FROM agent_requests a
            JOIN offers o ON o.id=a.offer AND o.app=a.app LEFT JOIN jobs j ON j.id=o.job LEFT JOIN results r ON r.job=j.id
            WHERE a.app=? AND a.context=? AND a.offer=?",params![app,context,offer],
            |r|Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?))).optional()?.ok_or(Error("POLICY_DENIED"))?;
        let state = match state.as_str() {
            "open" | "ready" if expires <= now() => "expired",
            "open" if self.agent.automatic(offer) => "queued",
            "open" => "awaitingApproval",
            "queued" => job.as_deref().unwrap_or("queued"),
            "accepted" => "received",
            "failed"
                if job.as_deref() == Some("outcome_unknown")
                    && error.as_deref() == Some("RESULT_UNAVAILABLE") =>
            {
                "result_unavailable"
            }
            "failed" if job.as_deref() == Some("outcome_unknown") => "outcome_unknown",
            other => other,
        };
        let intermediate = state=="received" && self.db.prepare("SELECT 1 FROM offers o JOIN results r ON r.job=o.job WHERE o.id=? AND json_extract(r.descriptor,'$.intermediate')=1")?.exists([offer])?;
        let state = if intermediate { "completed" } else { state };
        if import && state != "ready" {
            return Err(Error("RESULT_NOT_READY"));
        }
        let mut status = json!({"jobId":offer,"state":state,"error":error});
        if let Some((name, kind, step, plan, approval, reason, failure)) = self
            .db
            .query_row(
                "SELECT tool,kind,step,plan,p.approval,p.reason,p.error FROM agent_steps t LEFT JOIN agent_policy p ON p.offer=t.offer WHERE t.offer=?",
                [offer],
                |r| {
                    Ok((
                        r.get::<_, String>(0)?,
                        r.get::<_, String>(1)?,
                        r.get::<_, String>(2)?,
                        r.get::<_, Option<String>>(3)?,
                        r.get::<_, Option<String>>(4)?,
                        r.get::<_, Option<String>>(5)?,
                        r.get::<_, Option<String>>(6)?,
                    ))
                },
            )
            .optional()?
        {
            status["name"] = json!(name);
            status["kind"] = json!(kind);
            status["step"] = json!(step);
            status["planId"] = json!(plan);
            if let Some(mode) = approval {
                status["approval"] = json!(mode);
                status["approvalReason"] = json!(reason);
            }
            if let Some(code) = failure {
                status["error"] = json!(code);
            }
        }
        if error.as_deref() == Some("DREAMINA_SUBMISSION_REJECTED") {
            let (code,parameter):(Option<i32>,Option<String>)=self.db.query_row(
                "SELECT json_extract(r.descriptor,'$.providerCode'),json_extract(r.descriptor,'$.parameter')
                 FROM offers o JOIN results r ON r.job=o.job WHERE o.id=? AND o.app=?",
                params![offer,app], |r| Ok((r.get(0)?,r.get(1)?)))?;
            status["providerCode"] = json!(code);
            status["parameter"] = json!(parameter);
        }
        if intermediate {
            match self.agent.cache.read(self, offer) {
                Ok(v) => status["result"] = v,
                Err(e) => status["error"] = json!(e.0),
            }
        }
        if state == "awaitingApproval" {
            if status["planId"].is_null() && self.agent.pricing(offer) {
                status["state"] = json!("queued");
                status["quote"] = json!({"state":"pricing"});
            }
            if let Some(q) = self.agent.quotes.get(offer).filter(|q| q.valid()) {
                status["quote"] = q.summary(false);
            }
        }
        Ok(status)
    }
}
