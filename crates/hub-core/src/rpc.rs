use super::*;
use catalog::{APPS, OPS};
use rusqlite::{params, OptionalExtension};
impl Hub {
    /// A short-lived view hint for the manager. Never accept an app identifier
    /// or action from the caller, including when the manager is already open.
    pub fn navigate(&mut self, app: &str, p: &Value) -> Result<()> {
        if !APPS.contains(&app) {
            return Err(Error("PEER_DENIED"));
        }
        keys(p, &["view", "providerId"])?;
        if let Some(value) = p.get("providerId").filter(|v| !v.is_null()) {
            if !OPS
                .iter()
                .any(|op| op.eligible(app) && value == op.provider)
            {
                return Err(Error("INVALID_PARAMS"));
            }
        }
        self.navigation = match p.get("view") {
            None => None,
            Some(view) if view == "connections" => {
                Some((std::time::Instant::now(), app.to_owned(), "manageAccess"))
            }
            Some(view) if view == "help" && p.get("providerId").is_none() => {
                Some((std::time::Instant::now(), app.to_owned(), "manageHelp"))
            }
            _ => return Err(Error("INVALID_PARAMS")),
        };
        Ok(())
    }
    fn list(&self, app: &str) -> Result<Value> {
        let manager = app == "manager";
        let mut connections = vec![];
        let mut ops = vec![];
        for op in OPS
            .iter()
            .chain(catalog::DELIVERIES.iter().filter(|_| manager))
            .filter(|o| manager || o.eligible(app))
        {
            let cn = self.local(op)?;
            let epoch: i64 =
                self.db
                    .query_row("SELECT epoch FROM connections WHERE id=?", [&cn], |r| {
                        r.get(0)
                    })?;
            let mut apps = vec![];
            for a in op.apps {
                if (manager || *a == app) && self.grant(a, op).is_ok() {
                    apps.push(a)
                }
            }
            if !manager && apps.is_empty() {
                continue;
            }
            let remembered: Vec<_> = apps
                .iter()
                .filter(|a| !op.local() && self.remembered(a, &cn))
                .collect();
            connections.push(json!({"operation":op.id,"remembered":remembered,"id":cn,"name":if op.local(){op.name}else{op.description},"state":if op.local(){"ready"}else{"ask before sending"},"apps":apps,"eligible":if manager{op.apps}else{&[]},"epoch":if manager{epoch}else{0}}));
            if op.provider == "mcp.media" {
                continue;
            }
            ops.push(json!({"id":op.id,"operationRevision":1,"connectionId":cn,"kind":op.kind,"name":op.name,"offline":op.local()}));
        }
        Ok(json!({"connections":connections,"operations":ops}))
    }
    fn snapshot(&self, app: &str) -> Result<Value> {
        let manager = app == "manager";
        let mut s = self.list(app)?;
        s["catalog"] = json!(catalog::cards(app));
        s["epoch"] = json!(self.boot);
        if manager {
            s["googleDisabled"]=json!(self.db.query_row("SELECT EXISTS(SELECT 1 FROM connections WHERE profile='user' AND definition='google.design' AND state='disabled')",[],|r|r.get::<_,bool>(0))?);
        }
        s["offline"] = json!(self.db.query_row(
            "SELECT value FROM settings WHERE key='offline'",
            [],
            |r| r.get::<_, bool>(0)
        )?);
        s["cursor"] = json!(self.db.query_row(
            "SELECT coalesce(max(seq),0) FROM job_transitions WHERE app=? OR ?",
            params![app, manager],
            |r| r.get::<_, i64>(0)
        )?);
        let jobs = self.db.prepare(
            "SELECT j.id,j.app,j.status,j.operation,j.revision,
                    CASE WHEN j.status IN ('failed','outcome_unknown') THEN json_extract(r.descriptor,'$.error') END,
                    CASE WHEN json_extract(r.descriptor,'$.intermediate')=1 THEN 'completed'
                         WHEN j.app='ovp' AND own.state='accepted' THEN 'imported'
                         WHEN ? AND shared.state='accepted' THEN 'delivered'
                         WHEN ? AND shared.state='ready' AND shared.expires>? THEN 'offered'
                         WHEN own.state='accepted' THEN 'received' END,
                    coalesce(json_extract(r.descriptor,'$.additionalResults'),0),
                    json_extract(r.descriptor,'$.providerCode'),json_extract(r.descriptor,'$.parameter'),t.tool,t.step,t.plan
             FROM jobs j LEFT JOIN results r ON r.job=j.id LEFT JOIN offers own ON own.job=j.id
             LEFT JOIN agent_steps t ON t.offer=own.id
             LEFT JOIN handoffs h ON h.origin=j.app AND h.source=j.id LEFT JOIN offers shared ON shared.job=h.job
             WHERE j.app=? OR ? ORDER BY j.updated_ms DESC LIMIT 100"
        )?.query_map(params![manager,manager,now(),app,manager], |r|Ok(json!({
            "jobId":r.get::<_,String>(0)?,"app":r.get::<_,String>(1)?,"state":r.get::<_,String>(2)?,
            "operation":r.get::<_,String>(3)?,"revision":r.get::<_,i64>(4)?,
            "additionalResults":r.get::<_,bool>(7)?,
            "toolName":r.get::<_,Option<String>>(10)?,"step":r.get::<_,Option<String>>(11)?,"planId":r.get::<_,Option<String>>(12)?,
            "providerCode":r.get::<_,Option<i32>>(8)?,"parameter":r.get::<_,Option<String>>(9)?,
            "error":r.get::<_,Option<String>>(5)?,"delivery":r.get::<_,Option<String>>(6)?
        })))?.collect::<rusqlite::Result<Vec<_>>>()?;
        s["jobs"] = json!(jobs);
        // Manual "receive next" reads this list. Only the manager should see
        // agent offers here. Editors claim them by job and document instead.
        let mut offers = self.db.prepare(
            "SELECT o.id,o.app,o.kinds,o.state,a.offer IS NOT NULL,t.plan,t.step,t.tool
             FROM offers o LEFT JOIN agent_requests a ON a.offer=o.id LEFT JOIN agent_steps t ON t.offer=o.id
             WHERE (? OR (o.app=? AND a.offer IS NULL))
             AND NOT (o.state='open' AND EXISTS (SELECT 1 FROM agent_policy p WHERE p.offer=o.id AND p.approval='automatic'))
             AND o.expires>? AND o.state IN ('open','ready','queued')
             ORDER BY o.rowid DESC LIMIT 50",
        )?;
        let rows = offers
            .query_map(params![manager, app, now()], |r| {
                let kinds: Value =
                    serde_json::from_str(&r.get::<_, String>(2)?).unwrap_or_default();
                let mut row = json!({
                    "id": r.get::<_,String>(0)?, "app": r.get::<_,String>(1)?,
                    "kinds": kinds, "state": r.get::<_,String>(3)?
                });
                if r.get::<_, bool>(4)? {
                    row["agent"] = json!(true);
                    row["planId"] = json!(r.get::<_, Option<String>>(5)?);
                    row["step"] = json!(r.get::<_, Option<String>>(6)?);
                    row["toolName"] = json!(r.get::<_, Option<String>>(7)?);
                }
                Ok(row)
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        // A single in-flight estimate requires no decision. Expose a
        // request only when the manager can actually show a price. Keep
        // multi-item plans together so failures cannot shrink a batch.
        let rows: Vec<_> = rows
            .into_iter()
            .filter(|r| {
                r["state"] != "open"
                    || !r["planId"].is_null()
                    || !self.agent.pricing(r["id"].as_str().unwrap_or_default())
            })
            .collect();
        s["requests"] = json!(rows);
        Ok(s)
    }
    pub(crate) fn cancel(&self, app: &str, job: &str) -> Result<Value> {
        let tx = self.db.unchecked_transaction()?;
        changed(tx.execute("UPDATE jobs SET status='cancelled',revision=revision+1,updated_ms=? WHERE id=? AND (app=? OR ?='manager') AND status IN ('queued','dispatching') ",params![now(),job,app,app])?)?;
        tx.execute("UPDATE offers SET state='cancelled' WHERE job=?", [job])?;
        tx.commit()?;
        Ok(json!({"state":"cancelled"}))
    }
    fn status(&self, app: &str, o: &str) -> Result<Value> {
        let (state, job, expires): (String, Option<String>, i64) = self
            .db
            .query_row(
                "SELECT state,job,expires FROM offers WHERE app=? AND id=?",
                params![app, o],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .optional()?
            .ok_or(Error("POLICY_DENIED"))?;
        if expires <= now() && matches!(&*state, "open" | "ready") {
            return Err(Error("LEASE_EXPIRED"));
        }
        let mut v = json!({"id":o,"state":state});
        if let Some(j) = job {
            v["jobId"] = json!(j);
            if state == "ready" {
                let r = self.job(app, &j)?;
                v["output"] = r["output"].clone();
                v["artifact"] = r["artifacts"][0].clone()
            }
        }
        Ok(v)
    }
    fn submit(&mut self, p: &Value) -> Result<Reply> {
        keys(p, &["id", "operation", "args", "consent"])?;
        let o = field(p, "id")?;
        if self.agent.pending.contains_key(o) {
            return Err(Error("POLICY_DENIED"));
        }
        let (app, kinds): (String, String) = self
            .db
            .query_row(
                "SELECT app,kinds FROM offers WHERE id=? AND state='open' AND expires>?",
                params![o, now()],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?
            .ok_or(Error("LEASE_EXPIRED"))?;
        let op = catalog::lookup(field(p, "operation")?)?;
        if !serde_json::from_str::<Vec<String>>(&kinds)?
            .iter()
            .any(|k| k == op.kind)
        {
            return Err(Error("POLICY_DENIED"));
        }
        let intent = id();
        let cn = self.grant(&app, op)?.0;
        let plan=self.prepare(&app,&json!({"connectionId":cn,"operation":op.id,"args":p["args"],"operationRevision":1,"intentId":intent,"inputIds":[]}))?;
        if !op.local() && !self.remembered(&app, &cn) {
            self.consent(field(&plan, "planId")?, field(p, "consent")?)?;
        }
        self.commit(
            &app,
            &json!({"planId":plan["planId"],"intentId":intent}),
            Some(o),
        )
    }
    pub(crate) fn consent(&self, pid: &str, choice: &str) -> Result<()> {
        let plan = self
            .plans
            .get(pid)
            .filter(|p| p.until > std::time::Instant::now())
            .ok_or(Error("PLAN_EXPIRED"))?;
        if !matches!(choice, "once" | "always") || plan.op.local() {
            return Err(Error("POLICY_DENIED"));
        }
        if choice == "always" {
            changed(self.db.execute("UPDATE grants SET policy_ref='always' WHERE connection=? AND app=? AND epoch=? AND policy_ref!='denied'",params![plan.cn,plan.app,plan.epoch])?)?
        }
        self.db.execute(
            "INSERT INTO consents VALUES(?,?,?,?,0)",
            params![pid, plan.app, plan.epoch, now() + 120000],
        )?;
        Ok(())
    }
    pub fn request(&mut self, app: &str, session: &str, method: &str, p: &Value) -> Result<Reply> {
        let manager = app == "manager";
        if !manager && !APPS.contains(&app) {
            return Err(Error("PEER_DENIED"));
        }
        if !p.is_object() || p.get("appId").is_some() || p.get("profileId").is_some() {
            return Err(Error("INVALID_PARAMS"));
        }
        let v = match method {
            "agent.invoke" if !manager => self.agent_invoke(app, p)?,
            "health.get" => json!({"version":"1.0","epoch":self.boot}),
            "state.snapshot" => {
                let mut snapshot = self.snapshot(app)?;
                if manager {
                    if let Some((when, editor, view)) = self.navigation.take() {
                        if when.elapsed().as_secs() < 15 {
                            snapshot[view] = json!(editor);
                        }
                    }
                }
                snapshot
            }
            "events.subscribe" => {
                if p["epoch"] != self.boot {
                    return Err(Error("CURSOR_EXPIRED"));
                }
                let cursor = p["cursor"]
                    .as_i64()
                    .filter(|n| *n >= 0)
                    .ok_or(Error("CURSOR_EXPIRED"))?;
                let events=self.db.prepare("SELECT seq,job,status,revision FROM job_transitions WHERE seq>? AND app=? ORDER BY seq LIMIT 101")?.query_map(params![cursor,app],|r|Ok(json!({"cursor":r.get::<_,i64>(0)?,"jobId":r.get::<_,String>(1)?,"state":r.get::<_,String>(2)?,"revision":r.get::<_,i64>(3)?})))?.collect::<rusqlite::Result<Vec<_>>>()?;
                if events.len() > 100 {
                    return Err(Error("CURSOR_EXPIRED"));
                }
                json!({"events":events,"epoch":self.boot})
            }
            "catalog.list" => json!({"items":catalog::cards(app)}),
            "connections.list" | "operations.list" => self.list(app)?,
            "operations.describe" => {
                let op = catalog::lookup(field(p, "operation")?)?;
                let (cn, _) = self.grant(app, op)?;
                json!({"id":op.id,"connectionId":cn,"kind":op.kind,"operationRevision":1})
            }
            "composer.open" if !manager => {
                keys(p, &["acceptedKinds", "localContextId", "inputIds"])?;
                opaque(p, "localContextId")?;
                if p["inputIds"] != json!([]) {
                    return Err(Error("FEATURE_UNAVAILABLE"));
                }
                let requested = p["acceptedKinds"]
                    .as_array()
                    .ok_or(Error("INVALID_PARAMS"))?;
                let mut kinds: Vec<_> = OPS
                    .iter()
                    .chain(catalog::DELIVERIES)
                    .filter(|op| {
                        op.eligible(app)
                            && requested.iter().any(|k| k == op.kind)
                            && self.grant(app, op).is_ok()
                    })
                    .map(|o| o.kind)
                    .collect();
                kinds.sort_unstable();
                kinds.dedup();
                if kinds.is_empty() {
                    return Err(Error("FEATURE_UNAVAILABLE"));
                }
                let o = id();
                self.db.execute(
                    "INSERT INTO offers(id,app,kinds,expires,state) VALUES(?,?,?,?,'open')",
                    params![o, app, json!(kinds).to_string(), now() + 600000],
                )?;
                json!({"id":o,"state":"open","kinds":kinds})
            }
            "handoffs.create" if manager => self.share(p)?,
            "composer.dismiss" if manager => {
                keys(p, &["id"])?;
                changed(self.db.execute(
                    "UPDATE offers SET state='cancelled' WHERE id=? AND state='open'",
                    [field(p, "id")?],
                )?)?;
                self.agent.pending.remove(field(p, "id")?);
                self.agent.dismiss(field(p, "id")?);
                json!({"state":"cancelled"})
            }
            "composer.submit" if manager => return self.submit(p),
            "composer.status" => self.status(app, field(p, "id")?)?,
            "composer.cancel" | "handoffs.reject" => {
                let o = field(p, "id")?;
                let s = self.status(app, o)?;
                if s["state"] == "queued" {
                    self.cancel(app, field(&s, "jobId")?)?
                } else {
                    let tx = self.db.unchecked_transaction()?;
                    changed(tx.execute("UPDATE offers SET state='cancelled' WHERE app=? AND id=? AND state IN ('open','ready','cancelled')",params![app,o])?)?;
                    tx.execute("UPDATE artifacts SET expires_ms=? WHERE job=(SELECT job FROM offers WHERE id=?)",params![now(),o])?;
                    tx.commit()?;
                    json!({"state":"cancelled"})
                }
            }
            "preview.run" if manager => {
                let op = catalog::lookup(field(p, "operation")?)?;
                if !op.local() {
                    let cn = self.grant(app, op)?.0;
                    let intent = id();
                    let plan=self.prepare(app,&json!({"connectionId":cn,"operation":op.id,"operationRevision":1,"args":p["args"],"intentId":intent,"inputIds":[]}))?;
                    self.consent(field(&plan, "planId")?, field(p, "consent")?)?;
                    return self.commit(
                        app,
                        &json!({"planId":plan["planId"],"intentId":intent}),
                        None,
                    );
                }
                catalog::execute(op, &p["args"])?.output
            }
            "grants.set" if manager => self.set_grant(p)?,
            "settings.set" if manager => {
                let b = p["offline"].as_bool().ok_or(Error("INVALID_PARAMS"))?;
                self.db
                    .execute("UPDATE settings SET value=? WHERE key='offline'", [b])?;
                json!({"offline":b})
            }
            "storage.prune" if manager => self.prune()?,
            "diagnostics.export" if manager => {
                let count: i64 = self
                    .db
                    .query_row("SELECT count(*) FROM jobs", [], |r| r.get(0))?;
                json!({"schema":2,"protocol":"1.0","jobs":count,"domain":if cfg!(debug_assertions){"development"}else{"stable"}})
            }
            "calls.prepare" if app != "ovp" => self.prepare(app, p)?,
            "calls.abandon" => {
                let k = field(p, "planId")?;
                if !self.plans.get(k).is_some_and(|a| a.app == app) {
                    return Err(Error("POLICY_DENIED"));
                }
                self.plans.remove(k);
                json!({})
            }
            "calls.commit" if app != "ovp" => return self.commit(app, p, None),
            "jobs.list" => json!({"jobs":self.snapshot(app)?["jobs"]}),
            "jobs.get" | "jobs.reconcile" => {
                let j = if let Some(j) = p["jobId"].as_str() {
                    j.to_owned()
                } else {
                    self.db
                        .query_row(
                            "SELECT id FROM jobs WHERE app=? AND intent=?",
                            params![app, field(p, "intentId")?],
                            |r| r.get(0),
                        )
                        .optional()?
                        .ok_or(Error("POLICY_DENIED"))?
                };
                self.job(app, &j)?
            }
            "jobs.cancel" => self.cancel(app, field(p, "jobId")?)?,
            "artifacts.open" => self.ticket(app, session, field(p, "artifactId")?)?,
            "artifacts.ack" | "artifacts.release" => {
                let o = field(p, "id")?;
                let accept = method == "artifacts.ack";
                let receipt = if accept {
                    opaque(p, "receipt")?
                } else {
                    String::new()
                };
                let target = if accept { "accepted" } else { "rejected" };
                // A receipt can arrive after the lease or the spool has expired.
                // The scoped update never grants access to the bytes.
                let tx = self.db.unchecked_transaction()?;
                changed(tx.execute("UPDATE offers SET state=?,receipt=? WHERE app=? AND id=? AND (state='ready' OR (state=? AND receipt=?))",params![target,receipt,app,o,target,receipt])?)?;
                tx.execute("UPDATE artifacts SET expires_ms=min(expires_ms,?) WHERE job=(SELECT job FROM offers WHERE id=?)",params![now()+if accept{86400000}else{0},o])?;
                tx.commit()?;
                json!({"state":target})
            }
            "connections.create"
            | "connections.disconnect"
            | "auth.begin"
            | "imports.stage"
            | "grants.set"
            | "settings.set"
            | "handoffs.create"
            | "composer.submit"
            | "diagnostics.export"
            | "storage.prune"
                if !manager =>
            {
                return Err(Error("POLICY_DENIED"))
            }
            _ => return Err(Error("METHOD_NOT_FOUND")),
        };
        Ok(v.into())
    }
}
