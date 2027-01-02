use super::*;
impl DirectorySession {
    // For the authenticated manager only. Copyable report deliberately omits
    // account labels, addresses, drafts, outputs, provider IDs and credentials.
    pub(in crate::mcp) fn diagnostics(&self, db: Db, p: &Value) -> Result<Value> {
        keys(p, &["account", "toolId"])?;
        let account = field(p, "account")?;
        let a = self.accounts.get(account).ok_or(MISSING)?;
        let hub = db.lock().map_err(|_| OFFLINE)?;
        if let Some(token) = p.get("toolId") {
            let action = a
                .directory
                .actions
                .iter()
                .find(|t| t.token == *token)
                .ok_or(Error("SCHEMA_CHANGED"))?;
            let mut data = action.describe(a.config.approval(action));
            // Verification is editor-specific. The enclosing row lists the
            // corresponding editors for this account and schema.
            data.as_object_mut().ok_or(BAD)?.remove("compatibility");
            return Ok(json!({"schema":serde_json::to_string_pretty(&data)?}));
        }
        let mut tools = vec![];
        for t in &a.directory.actions {
            let mut verified = vec![];
            let mut enabled = vec![];
            for app in t.op.apps {
                if hub.verified(account, app, t)? {
                    verified.push(app)
                }
                if a.usable() && hub.online() && hub.grant(app, t.op).is_ok() {
                    enabled.push(app)
                }
            }
            let mut row = json!({"name":t.name,"kind":t.op.kind,"toolId":t.token,"step":t.step().name(),"verified":verified,"enabled":enabled});
            a.config.approval(t).annotate(&mut row);
            tools.push(row);
        }
        let rows=hub.db.prepare("SELECT t.tool,t.kind,t.step,t.fingerprint,t.created,o.app,o.state,j.status,
            json_extract(r.descriptor,'$.error'),json_extract(r.descriptor,'$.providerCode'),
            json_extract(r.descriptor,'$.parameter'),json_extract(r.descriptor,'$.intermediate'),o.id,o.expires,p.approval,p.reason,p.error
            FROM agent_steps t JOIN offers o ON t.offer=o.id LEFT JOIN agent_policy p ON p.offer=o.id LEFT JOIN jobs j ON j.id=o.job
            LEFT JOIN results r ON r.job=j.id WHERE t.account=? ORDER BY t.rowid DESC LIMIT 32")?
            .query_map([account],|r|{
                let mut state=r.get::<_,String>(6)?;
                let offer=r.get::<_,String>(12)?;
                let mut error=r.get::<_,Option<String>>(8)?;
                if state=="open"{
                    if r.get::<_,i64>(13)?<=now(){state="expired".into()}
                    else if hub.agent.automatic(&offer){state="queued".into()}
                    else if let Some(q)=hub.agent.quotes.get(&offer){
                        let v=q.summary(false);
                        state=v["state"].as_str().unwrap_or("pricing").to_owned();
                        error=v["error"].as_str().map(String::from);
                    }else{state="awaitingApproval".into()}
                }
                if r.get::<_,Option<bool>>(11)?==Some(true){state="completed".into()}
                Ok(json!({"tool":r.get::<_,String>(0)?,"kind":r.get::<_,String>(1)?,
                    "step":r.get::<_,String>(2)?,"schemaId":r.get::<_,String>(3)?,
                    "at":r.get::<_,i64>(4)?,"editor":r.get::<_,String>(5)?,"state":state,
                    "jobState":r.get::<_,Option<String>>(7)?,"error":error.or(r.get::<_,Option<String>>(16)?),
                    "approval":r.get::<_,Option<String>>(14)?,"approvalReason":r.get::<_,Option<String>>(15)?,
                    "providerCode":r.get::<_,Option<i32>>(9)?,"parameter":r.get::<_,Option<String>>(10)?}))
            })?.collect::<std::result::Result<Vec<_>,_>>()?;
        let report = json!({"version":1,"provider":a.config.profile.id,"protocol":a.directory.revision,
            "toolCount":a.directory.names.len(),"workflowSteps":tools.len(),"lastCheck":a.at,
            "offline":!hub.online(),"connectionError":a.failure.map(|e|e.0),"events":rows});
        Ok(json!({"tools":tools,"report":serde_json::to_string_pretty(&report)?}))
    }
}
