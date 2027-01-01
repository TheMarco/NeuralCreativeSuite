pub mod catalog;
mod circuit;
mod help;
mod rpc;
mod store;
use hub_client::wire::id;
use serde_json::{json, Value};
use std::time::{SystemTime, UNIX_EPOCH};
pub use store::Hub;
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Error(pub &'static str);
impl From<rusqlite::Error> for Error {
    fn from(_: rusqlite::Error) -> Self {
        Self("STORAGE_UNAVAILABLE")
    }
}
impl From<std::io::Error> for Error {
    fn from(_: std::io::Error) -> Self {
        Self("STORAGE_UNAVAILABLE")
    }
}
impl From<serde_json::Error> for Error {
    fn from(_: serde_json::Error) -> Self {
        Self("INVALID_PARAMS")
    }
}
pub type Result<T> = std::result::Result<T, Error>;
pub fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as i64
}
fn field<'a>(p: &'a Value, k: &str) -> Result<&'a str> {
    p[k].as_str()
        .filter(|s| !s.is_empty() && s.len() <= 256)
        .ok_or(Error("INVALID_PARAMS"))
}
fn keys(p: &Value, allowed: &[&str]) -> Result<()> {
    if p.as_object()
        .is_some_and(|o| o.keys().all(|k| allowed.contains(&k.as_str())))
    {
        Ok(())
    } else {
        Err(Error("INVALID_PARAMS"))
    }
}
fn opaque(p: &Value, k: &str) -> Result<String> {
    let s = field(p, k)?;
    if s.len() < 12
        || s.len() > 96
        || !s
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"-_".contains(&b))
    {
        return Err(Error("INVALID_PARAMS"));
    }
    Ok(s.to_string())
}
fn changed(n: usize) -> Result<()> {
    if n == 1 {
        Ok(())
    } else {
        Err(Error("CONFLICT"))
    }
}
#[derive(Clone)]
struct Plan {
    cn: String,
    app: String,
    op: &'static catalog::Operation,
    args: Value,
    intent: String,
    epoch: i64,
    until: std::time::Instant,
}
#[derive(Clone)]
pub struct Work {
    pub cn: String,
    pub app: String,
    pub job: String,
    pub op: &'static catalog::Operation,
    pub args: Value,
    pub epoch: i64,
}
struct Ticket {
    app: String,
    session: String,
    asset: String,
    until: std::time::Instant,
}
pub struct Reply {
    pub value: Value,
    pub work: Option<Work>,
}
impl From<Value> for Reply {
    fn from(value: Value) -> Self {
        Self { value, work: None }
    }
}
pub mod auth;
#[cfg(debug_assertions)]
pub mod conformance;
pub mod google;
pub mod mcp;
pub mod migration;
#[cfg(test)]
mod tests;
