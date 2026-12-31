use serde::{
    de::{DeserializeSeed, Error, MapAccess, SeqAccess, Visitor},
    Deserialize, Deserializer, Serialize,
};
use serde_json::{json, Value};
use std::{fmt, io};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
pub const MAX: usize = 1 << 20;
pub const CHUNK: usize = 256 << 10;
pub const VERSION: &str = "1.0";
pub fn id() -> String {
    uuid::Uuid::new_v4().simple().to_string()
}
pub fn invalid() -> io::Error {
    io::ErrorKind::InvalidData.into()
}
#[derive(Serialize, Deserialize, Debug, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Request {
    pub jsonrpc: String,
    pub id: String,
    pub method: String,
    pub params: Value,
}
#[derive(Serialize, Deserialize, Debug, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Asset {
    pub id: String,
    pub content_type: String,
    pub bytes: u64,
    pub sha256: String,
}
#[derive(Serialize, Deserialize, Debug, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Offer {
    pub id: String,
    pub state: String,
    pub output: Option<Value>,
    pub artifact: Option<Asset>,
}
pub fn error(kind: &str) -> Value {
    let (code, retry, message) = match kind {
        "METHOD_NOT_FOUND" => (-32601, "never", "Unsupported method."),
        "INVALID_PARAMS" => (-32602, "never", "Check the requested fields."),
        "INVALID_REQUEST" => (-32600, "never", "Invalid request."),
        "PARSE_ERROR" => (-32700, "never", "Invalid message."),
        "VERSION_MISMATCH" => (-32000, "afterUpgrade", "Update Neural Hub and the editor."),
        "OUTCOME_UNKNOWN" => (
            -32000,
            "never",
            "Check provider history before starting a new run.",
        ),
        "OFFLINE" => (-32000, "afterReview", "Network access is disabled."),
        "VAULT_LOCKED" => (-32000, "afterReview", "Unlock the system credential store."),
        _ => (-32000, "afterReview", "Review this request in Neural Hub."),
    };
    json!({"code":code,"message":message,"data":{"kind":kind,"traceId":id(),"retry":retry}})
}
// Deserialize once. serde_json::Value by itself would silently accept the last duplicate field.
#[derive(Clone, Copy)]
struct Strict(u8);
impl<'de> DeserializeSeed<'de> for Strict {
    type Value = Value;
    fn deserialize<D: Deserializer<'de>>(self, d: D) -> Result<Value, D::Error> {
        if self.0 > 32 {
            return Err(D::Error::custom("depth"));
        }
        d.deserialize_any(self)
    }
}
impl<'de> Visitor<'de> for Strict {
    type Value = Value;
    fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str("bounded JSON")
    }
    fn visit_map<A: MapAccess<'de>>(self, mut a: A) -> Result<Value, A::Error> {
        let mut m = serde_json::Map::new();
        while let Some(k) = a.next_key::<String>()? {
            if m.contains_key(&k) {
                return Err(A::Error::custom("duplicate"));
            }
            m.insert(k, a.next_value_seed(Strict(self.0 + 1))?);
        }
        Ok(Value::Object(m))
    }
    fn visit_seq<A: SeqAccess<'de>>(self, mut a: A) -> Result<Value, A::Error> {
        let mut v = vec![];
        while let Some(x) = a.next_element_seed(Strict(self.0 + 1))? {
            v.push(x)
        }
        Ok(Value::Array(v))
    }
    fn visit_str<E: Error>(self, x: &str) -> Result<Value, E> {
        Ok(x.into())
    }
    fn visit_bool<E: Error>(self, x: bool) -> Result<Value, E> {
        Ok(x.into())
    }
    fn visit_i64<E: Error>(self, x: i64) -> Result<Value, E> {
        Ok(x.into())
    }
    fn visit_u64<E: Error>(self, x: u64) -> Result<Value, E> {
        Ok(x.into())
    }
    fn visit_f64<E: Error>(self, x: f64) -> Result<Value, E> {
        Ok(x.into())
    }
    fn visit_unit<E: Error>(self) -> Result<Value, E> {
        Ok(Value::Null)
    }
}
pub fn parse(b: &[u8]) -> io::Result<Value> {
    let mut d = serde_json::Deserializer::from_slice(b);
    let v = Strict(0).deserialize(&mut d).map_err(|_| invalid())?;
    d.end().map_err(|_| invalid())?;
    Ok(v)
}
pub async fn read(r: &mut (impl AsyncRead + Unpin)) -> io::Result<Value> {
    let n = r.read_u32().await? as usize;
    if !(2..=MAX).contains(&n) {
        return Err(invalid());
    }
    let mut b = vec![0; n];
    r.read_exact(&mut b).await?;
    parse(&b)
}
pub async fn write(w: &mut (impl AsyncWrite + Unpin), v: &Value) -> io::Result<()> {
    let b = serde_json::to_vec(v)?;
    if b.len() > MAX {
        return Err(invalid());
    }
    w.write_u32(b.len() as u32).await?;
    w.write_all(&b).await?;
    w.flush().await
}
#[test]
fn limits() {
    assert!(parse(br#"{"a":1,"\u0061":2}"#).is_err());
    assert!(parse(format!("{}0{}", "[".repeat(33), "]".repeat(33)).as_bytes()).is_err());
}
