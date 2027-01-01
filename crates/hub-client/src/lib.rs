pub mod platform;
pub mod wire;
use platform::{Registry, Stream};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    io,
    path::PathBuf,
    time::{Duration, Instant},
};
use tokio::{
    io::{AsyncReadExt, AsyncWrite, AsyncWriteExt},
    time::{sleep, timeout},
};
use wire::{id, invalid, Asset, Offer};
pub type Result<T> = std::result::Result<T, String>;
fn unavailable(_: impl std::fmt::Debug) -> String {
    "HUB_UNAVAILABLE".into()
}
pub struct Client {
    broken: bool,
    help_v1: bool,
    stream: Stream,
    pub session: String,
    pub app: String,
    endpoint: PathBuf,
    registry: Registry,
    build: String,
}
impl Client {
    pub async fn open() -> Result<Self> {
        timeout(Duration::from_secs(3), async {
            #[cfg(target_os = "macos")]
            if std::env::current_exe()
                .map_err(unavailable)?
                .components()
                .any(|part| part.as_os_str() == "AppTranslocation")
            {
                // Never map an arbitrary copy to an enrolled executable.
                return Err("HUB_TRANSLOCATED".into());
            }
            let root = platform::root().map_err(unavailable)?;
            let reg = Registry::load(&root).map_err(unavailable)?;
            let build = reg
                .identify(
                    &std::env::current_exe()
                        .and_then(|p| p.canonicalize())
                        .map_err(unavailable)?,
                )
                .map_err(|_| "PEER_DENIED")?;
            let p = platform::endpoint(&root).map_err(unavailable)?;
            let mut launched = false;
            loop {
                match platform::connect(&p).await {
                    Ok(s) => return Self::hello(s, p, reg, build.version, &build.role).await,
                    Err(e)
                        if matches!(
                            e.kind(),
                            io::ErrorKind::NotFound
                                | io::ErrorKind::ConnectionRefused
                                | io::ErrorKind::WouldBlock
                        ) =>
                    {
                        if !launched {
                            reg.launch("broker").map_err(unavailable)?;
                            launched = true
                        }
                        sleep(Duration::from_millis(
                            30 + uuid::Uuid::new_v4().as_bytes()[0] as u64 % 50,
                        ))
                        .await;
                    }
                    Err(e) => return Err(unavailable(e)),
                }
            }
        })
        .await
        .map_err(unavailable)?
    }
    async fn hello(
        stream: Stream,
        endpoint: PathBuf,
        registry: Registry,
        build: String,
        app: &str,
    ) -> Result<Self> {
        let peer = platform::peer(&stream, &registry).map_err(|_| "PEER_DENIED")?;
        if peer.role != "broker" {
            return Err("PEER_DENIED".into());
        }
        let mut client = Self {
            broken: false,
            help_v1: false,
            stream,
            endpoint,
            registry,
            build,
            app: app.into(),
            session: String::new(),
        };
        let response=client.request("session.hello",json!({"build":client.build,"versions":[wire::VERSION],"features":["stream","composer","events","help.select.v1"]})).await?;
        if response["app"] != app || response["version"] != wire::VERSION {
            return Err("VERSION_MISMATCH".into());
        }
        client.help_v1 = response["features"]
            .as_array()
            .is_some_and(|items| items.iter().any(|f| f == "help.select.v1"));
        client.session = response["session"].as_str().ok_or("PEER_DENIED")?.into();
        Ok(client)
    }
    pub async fn request(&mut self, method: &str, params: Value) -> Result<Value> {
        if method.starts_with("help.") && !self.help_v1 {
            return Err("VERSION_MISMATCH".into());
        }
        if self.broken {
            return Err("HUB_UNAVAILABLE".into());
        }
        self.broken = true;
        let rid = id();
        let req = json!({"jsonrpc":"2.0","id":rid,"method":method,"params":params});
        let reply = timeout(Duration::from_secs(10), async {
            wire::write(&mut self.stream, &req).await?;
            wire::read(&mut self.stream).await
        })
        .await
        .map_err(unavailable)?
        .map_err(unavailable)?;
        if reply["jsonrpc"] != "2.0" || reply["id"] != rid {
            return Err("INVALID_REQUEST".into());
        }
        self.broken = false;
        if let Some(value) = reply.get("result") {
            return Ok(value.clone());
        }
        Err(reply["error"]["data"]["kind"]
            .as_str()
            .unwrap_or("INVALID_REQUEST")
            .to_owned())
    }
    pub async fn open_manager(&mut self, provider: Option<&str>) -> Result<Value> {
        self.request("manager.open", json!({"providerId":provider}))
            .await
    }
    pub async fn create(&mut self, kinds: &[String], context: &str) -> Result<String> {
        let o = self
            .request(
                "composer.open",
                json!({"acceptedKinds":kinds,"localContextId":context,"inputIds":[]}),
            )
            .await?;
        let handle = o["id"].as_str().ok_or("INVALID_REQUEST")?.to_string();
        if let Err(e) = self.open_manager(None).await {
            let _ = self.cancel(&handle).await;
            return Err(e);
        }
        Ok(handle)
    }
    pub async fn status(&mut self, handle: &str) -> Result<Offer> {
        let v = self
            .request("composer.status", json!({"id":handle}))
            .await?;
        serde_json::from_value(v).map_err(|_| "INVALID_REQUEST".into())
    }
    pub async fn observe(&mut self, handle: &str) -> Result<Offer> {
        let start = Instant::now();
        let mut cursor = self.request("state.snapshot", json!({})).await?;
        loop {
            match self.status(handle).await {
                Ok(o) if !matches!(o.state.as_str(), "queued" | "open") => return Ok(o),
                Ok(_) => {}
                Err(e) if e == "HUB_UNAVAILABLE" => {
                    *self = Self::open().await?;
                    cursor = self.request("state.snapshot", json!({})).await?;
                    continue;
                }
                Err(e) => return Err(e),
            }
            if start.elapsed() > Duration::from_secs(600) {
                return Err("LEASE_EXPIRED".into());
            }
            sleep(Duration::from_millis(500)).await;
            match self
                .request(
                    "events.subscribe",
                    json!({"cursor":cursor["cursor"],"epoch":cursor["epoch"]}),
                )
                .await
            {
                Ok(v) => {
                    if let Some(last) = v["events"].as_array().and_then(|a| a.last()) {
                        cursor["cursor"] = last["cursor"].clone()
                    }
                }
                Err(e) if e == "CURSOR_EXPIRED" => {
                    cursor = self.request("state.snapshot", json!({})).await?
                }
                Err(e) if e == "HUB_UNAVAILABLE" => {
                    *self = Self::open().await?;
                    cursor = self.request("state.snapshot", json!({})).await?;
                }
                Err(e) => return Err(e),
            }
        }
    }
    pub async fn receive(
        &mut self,
        a: &Asset,
        sink: &mut (impl AsyncWrite + Unpin),
        limit: u64,
    ) -> Result<()> {
        if a.bytes == 0 || a.bytes > limit {
            return Err("QUOTA_EXCEEDED".into());
        }
        let t = self
            .request("artifacts.open", json!({"artifactId":a.id}))
            .await?;
        let s = platform::connect(&self.endpoint)
            .await
            .map_err(unavailable)?;
        let mut other = Self::hello(
            s,
            self.endpoint.clone(),
            self.registry.clone(),
            self.build.clone(),
            &self.app,
        )
        .await?;
        let s = &mut other.stream;
        wire::write(s,&json!({"jsonrpc":"2.0","id":id(),"method":"transfer.read","params":{"ticket":t["ticket"],"session":self.session}})).await.map_err(unavailable)?;
        let mut hash = Sha256::new();
        let mut offset = 0;
        let mut b = vec![0; wire::CHUNK];
        loop {
            let n = timeout(Duration::from_secs(12), async {
                if s.read_u64().await? != offset {
                    return Err(invalid());
                }
                let n = s.read_u32().await? as usize;
                if n > b.len() || offset + n as u64 > a.bytes {
                    return Err(invalid());
                }
                s.read_exact(&mut b[..n]).await?;
                Ok(n)
            })
            .await
            .map_err(unavailable)?
            .map_err(|_| "INVALID_ARTIFACT")?;
            if n == 0 {
                break;
            }
            hash.update(&b[..n]);
            offset += n as u64;
            sink.write_all(&b[..n]).await.map_err(unavailable)?;
        }
        if offset != a.bytes || hex::encode(hash.finalize()) != a.sha256 {
            return Err("INVALID_ARTIFACT".into());
        }
        sink.flush().await.map_err(unavailable)
    }
    pub async fn finish(&mut self, offer: &str, receipt: Option<&str>) -> Result<Value> {
        self.request(
            if receipt.is_some() {
                "artifacts.ack"
            } else {
                "artifacts.release"
            },
            json!({"id":offer,"receipt":receipt}),
        )
        .await
    }
    pub async fn cancel(&mut self, handle: &str) -> Result<Value> {
        self.request("composer.cancel", json!({"id":handle})).await
    }
}
mod ffi;
mod help;
pub mod inventory;
