//! Shared, single-use price review. Only the signed manager can approve a
//! specific account, exact input set and the current grant before expiry.
use super::*;
use creative::Action;
const DENIED: Error = Error("POLICY_DENIED");
const PRICE: Error = Error("UNVERIFIED_QUOTE");
// Keep credits and monetary units distinct. A provider may report both.
// The display is built only from bounded numbers and known currency codes.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum Cost {
    Credits(u64),
    Report {
        credits: Option<String>,
        money: Option<(String, String)>,
    },
}
impl Cost {
    fn from_estimate(e: &Value) -> Result<Self> {
        fn decimal(value: &Value) -> Result<String> {
            let n = value
                .as_f64()
                .filter(|n| (0.0..=9_007_199_254_740_991.0).contains(n))
                .ok_or(PRICE)?;
            let digits = n.to_string();
            if digits.len() > 32 || !digits.bytes().all(|b| b.is_ascii_digit() || b == b'.') {
                return Err(PRICE);
            }
            Ok(digits)
        }
        let credits = (!e["credits"].is_null())
            .then(|| decimal(&e["credits"]))
            .transpose()?;
        let money = if !e["price_cents"].is_null() {
            let cents = decimal(&e["price_cents"])?;
            let currency = e["currency"]
                .as_str()
                .unwrap_or_default()
                .to_ascii_uppercase();
            // Only interpret currencies with a known 100:1 minor unit.
            if !matches!(
                currency.as_str(),
                "USD"
                    | "EUR"
                    | "GBP"
                    | "CAD"
                    | "AUD"
                    | "NZD"
                    | "CHF"
                    | "BRL"
                    | "SGD"
                    | "MXN"
                    | "INR"
            ) {
                return Err(Error("ESTIMATE_CURRENCY"));
            }
            Some((currency, cents))
        } else {
            None
        };
        if money.is_none() {
            if let Ok(whole) = credits.as_deref().ok_or(PRICE)?.parse::<u64>() {
                return Ok(Self::Credits(whole));
            }
        }
        Ok(Self::Report { credits, money })
    }

    fn present(&self, v: &mut Value) {
        match self {
            Self::Credits(n) => v["credits"] = json!(n),
            Self::Report { credits, money } => {
                let mut parts = Vec::new();
                if let Some(credits) = credits {
                    parts.push(format!("{credits} credits"));
                }
                if let Some((currency, cents)) = money {
                    // Move the decimal point without rounding fractional cents.
                    let (whole, sub) = cents.split_once('.').unwrap_or((cents, ""));
                    let padded = format!("{whole:0>3}");
                    let (major, minor) = padded.split_at(padded.len() - 2);
                    parts.push(format!("{currency} {major}.{minor}{sub}"));
                }
                // Older managers only understand integer credits. Omit that
                // field for a mixed estimate so they cannot approve half of it.
                v["estimateText"] = json!(parts.join(" · "));
            }
        }
    }
}
#[derive(Clone)]
pub(super) struct Ready {
    pub(super) cost: Cost,
    pub(super) needs_confirmation: bool,
    // Only the original, Hub-built preview. Never cache a provider reply as arguments.
    pub(super) args: Value,
}

// Only the manager's one-use decision can produce this value. Keep the price,
// private request identity and expiry together across the queue and transport.
pub(super) struct Approved {
    pub(super) preview: Ready,
    pub(super) expires: i64,
}
impl Approved {
    pub(super) fn current(&self) -> Result<()> {
        if self.expires <= now() {
            return Err(Error("QUOTE_EXPIRED"));
        }
        Ok(())
    }
}
pub(super) struct Request {
    pub(super) account: String,
    pub(super) token: String,
    pub(super) epoch: i64,
    pub(super) args: Value,
    pub(super) approval: String,
    pub(super) expires: i64,
    pub(super) result: Option<Result<Ready>>,
}
impl Request {
    pub(super) fn valid(&self) -> bool {
        self.expires > now()
    }
    pub(super) fn matches(&self, p: &Value, epoch: i64) -> bool {
        self.valid()
            && self.account == p["account"]
            && self.token == p["token"]
            && self.epoch == epoch
            && self.args == p["args"]
    }
    pub(super) fn summary(&self, manager: bool) -> Value {
        match &self.result {
            None => json!({"state":"pricing"}),
            Some(Err(e)) => json!({"state":"failed","error":e.0}),
            Some(Ok(price)) => {
                let mut v = json!({"state":"quoted","priceKind":"estimate","outputCount":1,"expires":self.expires});
                price.cost.present(&mut v);
                if manager {
                    v["approvalId"] = json!(self.approval)
                }
                v
            }
        }
    }
    pub(super) fn approved(&self, p: &Value, epoch: i64) -> Result<Approved> {
        // Older managers described a hard cap. Require a manager that
        // presented this approval as a one-render estimate.
        if p["priceKind"] != "estimate"
            || !self.matches(p, epoch)
            || p["approvalId"] != self.approval
        {
            return Err(DENIED);
        }
        let Some(Ok(ready)) = &self.result else {
            return Err(PRICE);
        };
        Ok(Approved {
            preview: ready.clone(),
            expires: self.expires,
        })
    }
}

impl Config {
    // Pricing goes only to the exact reviewed account endpoint. Trusting
    // routine reads on a custom URL never enables a generation preview.
    pub(super) fn prices(&self, action: &Action) -> bool {
        self.program.is_none()
            && self
                .endpoint
                .as_ref()
                .is_some_and(|url| url.as_str() == self.profile.address)
            && ((action.video_quote && self.profile.id == "dreamina.remote")
                || (action.estimate_only()
                    && gateway::registered_estimate(self.profile.id, &action.name)))
    }
}
impl DirectorySession {
    // Only called on the signed manager session. Repeated checks of the same
    // offer poll its original quote without creating additional canvases.
    pub(super) fn request_quote(&self, db: Db, p: &Value) -> Result<Value> {
        keys(p, &["id", "account", "token", "args", "consent"])?;
        if p["consent"] != "quote" {
            return Err(DENIED);
        }
        self.start_quote(db, p)
    }
    pub(super) fn start_quote(&self, db: Db, p: &Value) -> Result<Value> {
        let account = field(p, "account")?;
        let a = self
            .accounts
            .get(account)
            .filter(|a| a.usable())
            .ok_or(MISSING)?;
        let action = a
            .directory
            .actions
            .iter()
            .find(|t| t.token == p["token"] && a.config.prices(t))
            .ok_or(Error("SCHEMA_CHANGED"))?
            .clone();
        action.validate(&p["args"])?;
        let offer = field(p, "id")?.to_string();
        let mut h = db.lock().map_err(|_| OFFLINE)?;
        let (app, kinds) = h.destination(&offer)?;
        if !h.online() || !action.op.eligible(&app) || !kinds.iter().any(|k| k == action.op.kind) {
            return Err(DENIED);
        }
        let epoch = h.grant(&app, action.op)?.1;
        if let Some(d) = h.agent.pending.get(&offer) {
            if d.approval != gateway::Approval::QuoteThenOnce
                || d.account != account
                || d.token != action.token
                || d.args != p["args"]
                || d.epoch != epoch
            {
                return Err(DENIED);
            }
        }
        h.agent.quotes.retain(|_, q| q.valid());
        if let Some(q) = h.agent.quotes.get(&offer) {
            if !q.matches(p, epoch) {
                return Err(Error("CONFLICT"));
            }
            return Ok(q.summary(true));
        }
        // A plan can have more shots than slots. The manager worker wakes
        // as slots free up. Polling the same proposal must not submit twice.
        let permit = match h.media_jobs.clone().try_acquire_owned() {
            Ok(slot) => slot,
            Err(_) if p["consent"] == "quote" && h.agent.pending.contains_key(&offer) => {
                return Ok(json!({"state":"pricing"}));
            }
            Err(_) => return Err(Error("CONNECTION_BUSY")),
        };
        let config = a.config.clone();
        let approval = id();
        let args = p["args"].clone();
        let request = Request {
            account: account.into(),
            token: action.token.clone(),
            epoch,
            args: args.clone(),
            approval: approval.clone(),
            expires: now() + 600_000,
            result: None,
        };
        let first = request.summary(true);
        h.agent.quotes.insert(offer.clone(), request);
        drop(h);
        let session = Arc::downgrade(&self.lifetime);
        tokio::spawn(async move {
            let _permit = permit;
            let guard = || {
                session.upgrade().is_some()
                    && db.lock().is_ok_and(|h| {
                        h.online()
                            && h.destination(&offer).is_ok()
                            && h.grant(&app, action.op).is_ok_and(|g| g.1 == epoch)
                            && h.agent
                                .quotes
                                .get(&offer)
                                .is_some_and(|q| q.valid() && q.approval == approval)
                            && h.agent.active(&action.token)
                    })
            };
            let task = async {
                let mut t = Transport::Web(Box::new(
                    Http::new(
                        config.endpoint.ok_or(MISSING)?,
                        config.local,
                        config.credential,
                        Policy(db.clone()),
                    )
                    .await?,
                ));
                let revision = t.negotiate(false).await?.0;
                let result = if action.estimate_only() {
                    t.price_single(config.profile.id, revision, &action, args, &guard)
                        .await
                } else {
                    t.price_video(revision, &action, args, &guard).await
                };
                if let Transport::Web(http) = &mut t {
                    http.close(revision).await;
                }
                result
            };
            let result = timeout(Duration::from_secs(90), task)
                .await
                .unwrap_or(Err(Error("QUOTE_TIMEOUT")));
            if let Ok(mut h) = db.lock() {
                if let Some(q) = h
                    .agent
                    .quotes
                    .get_mut(&offer)
                    .filter(|q| q.approval == approval)
                {
                    let failure = result.as_ref().err().copied();
                    q.result = Some(result);
                    if let Some(error) = failure {
                        // A failed preview never becomes a spending prompt.
                        // Plans preserve their original membership for review.
                        if h.agent.pending.contains_key(&offer)
                            && fail_preview(&h.db, &offer, error).unwrap_or(false)
                        {
                            h.agent.pending.remove(&offer);
                            h.agent.dismiss(&offer);
                        }
                    }
                }
            }
        });
        Ok(first)
    }
}

fn fail_preview(db: &rusqlite::Connection, offer: &str, error: Error) -> Result<bool> {
    let tx = db.unchecked_transaction()?;
    if tx.execute(
        "UPDATE offers SET state='failed' WHERE id=?1 AND state='open'
        AND EXISTS (SELECT 1 FROM agent_steps WHERE offer=?1 AND plan IS NULL)",
        [offer],
    )? == 0
    {
        return Ok(false);
    }
    tx.execute(
        "UPDATE agent_policy SET error=? WHERE offer=?",
        rusqlite::params![error.0, offer],
    )?;
    tx.commit()?;
    Ok(true)
}

// The broker owns the preview switch. Never copy fields from a response
// into a paid call. Repricing and submission share the same checked input.
fn single_estimate(reply: &Value, args: Value) -> Result<Ready> {
    let v = gateway::body(reply).ok_or(PRICE)?;
    if reply["isError"] == true
        || v["ok"] == false
        || !v["error"].is_null()
        || v["has_failures"] == true
    {
        return Err(Error("PROVIDER_ERROR"));
    }
    let e = &v["estimate"];
    if e["blocking_errors"]
        .as_array()
        .is_some_and(|a| !a.is_empty())
    {
        return Err(Error("ESTIMATE_BLOCKED"));
    }
    if args["estimate_only"] != true
        || args["generations_count"] != 1
        || !e.is_object()
        || (!e["generations_count"].is_null() && e["generations_count"] != 1)
        || (!e["blocking_errors"].is_null()
            && !e["blocking_errors"].as_array().is_some_and(Vec::is_empty))
        || (!e["needs_confirmation"].is_null() && !e["needs_confirmation"].is_boolean())
        || !v["session_id"].is_null()
        || [
            "session_ids",
            "generation_links",
            "generations",
            "media",
            "pending",
            "results",
        ]
        .iter()
        .any(|k| !v[*k].is_null() && !v[*k].as_array().is_some_and(Vec::is_empty))
    {
        return Err(PRICE);
    }
    Ok(Ready {
        cost: Cost::from_estimate(e)?,
        needs_confirmation: e["needs_confirmation"] == true,
        args,
    })
}
impl Transport {
    async fn price_single(
        &mut self,
        provider: &str,
        revision: &str,
        action: &Action,
        args: Value,
        guard: &(impl Fn() -> bool + Sync),
    ) -> Result<Ready> {
        let mut current = vec![];
        self.list(provider, revision, &mut current).await?;
        if !current.iter().any(|t| action.matches(t)) {
            return Err(Error("SCHEMA_CHANGED"));
        }
        self.estimate(revision, action, args, guard).await
    }
    async fn estimate(
        &mut self,
        revision: &str,
        action: &Action,
        mut args: Value,
        guard: &(impl Fn() -> bool + Sync),
    ) -> Result<Ready> {
        action.validate(&args)?;
        if !action.estimate_only() || !guard() {
            return Err(DENIED);
        }
        args["estimate_only"] = json!(true);
        let reply = self
            .rpc(
                revision,
                "tools/call",
                json!({"name":action.name,"arguments":args}),
            )
            .await?;
        single_estimate(&reply, args)
    }
    pub(super) async fn recheck_estimate(
        &mut self,
        revision: &str,
        action: &Action,
        args: Value,
        approved: &Approved,
        guard: &(impl Fn() -> bool + Sync),
    ) -> Result<Value> {
        approved.current()?;
        let fresh = self.estimate(revision, action, args, guard).await?;
        approved.single_submission(fresh)
    }
}
impl Approved {
    fn single_submission(&self, mut fresh: Ready) -> Result<Value> {
        self.current()?;
        if self.preview.args != fresh.args
            || self.preview.cost != fresh.cost
            || self.preview.needs_confirmation != fresh.needs_confirmation
            || fresh.args["estimate_only"] != true
            || fresh.args["generations_count"] != 1
        {
            return Err(Error("QUOTE_CHANGED"));
        }
        fresh.args["estimate_only"] = json!(false);
        Ok(fresh.args)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn cents_and_credits_are_presented_and_rechecked_together() {
        let args = json!({"generations_count":1,"estimate_only":true});
        let read =
            |e: Value| single_estimate(&json!({"structuredContent":{"estimate":e}}), args.clone());
        let both = json!({"credits":10,"price_cents":0.25,"currency":"usd"});
        let approved = Approved {
            preview: read(both.clone()).unwrap(),
            expires: now() + 30000,
        };
        let mut result = json!({});
        approved.preview.cost.present(&mut result);
        assert_eq!(result, json!({"estimateText":"10 credits · USD 0.0025"}));
        assert!(approved.single_submission(read(both).unwrap()).is_ok());
        for e in [
            json!({"credits":10,"price_cents":1,"currency":"usd"}),
            json!({"credits":10,"price_cents":0.25,"currency":"eur"}),
            json!({"price_cents":0.25,"currency":"usd"}),
            json!({"credits":10}),
        ] {
            assert_eq!(
                approved.single_submission(read(e).unwrap()),
                Err(Error("QUOTE_CHANGED"))
            );
        }
        for e in [
            json!({"price_cents":3}),
            json!({"price_cents":3,"currency":"unknown"}),
            json!({"price_cents":-1,"currency":"usd"}),
            json!({"credits":-1}),
            json!({}),
        ] {
            assert!(read(e).is_err());
        }
    }
    #[test]
    fn preview_rejects_replays_and_a_changed_or_unconfirmed_price() {
        let args = json!({"generations_count":1,"estimate_only":true,"prompt":"a drop"});
        let reply = json!({"structuredContent":{"estimate":{"credits":20.0,"needs_confirmation":false,"generations_count":1}}});
        let read = |r: &Value| single_estimate(r, args.clone());
        let approved = Approved {
            preview: read(&reply).unwrap(),
            expires: now() + 30000,
        };
        let submission = approved.single_submission(read(&reply).unwrap()).unwrap();
        assert_eq!(
            submission,
            json!({"generations_count":1,"estimate_only":false,"prompt":"a drop"})
        );
        for change in [
            json!({"credits":21}),
            json!({"credits":20,"needs_confirmation":true}),
            json!({"credits":20,"blocking_errors":["no"]}),
            json!({"credits":20,"generations_count":2}),
            json!({"price_cents":1}),
            json!({"credits":-1}),
        ] {
            let changed = json!({"structuredContent":{"estimate":change}});
            assert!(read(&changed)
                .and_then(|fresh| approved.single_submission(fresh))
                .is_err());
        }
        let mut replay = reply;
        replay["structuredContent"]["session_id"] = json!("submitted");
        assert!(read(&replay).is_err());
    }
}
