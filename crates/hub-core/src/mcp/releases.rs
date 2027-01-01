//! Manager-only Mac installer downloads. The publisher authorizes the exact
//! bytes. IPC supplies a signed record, never a URL, header or output path.
use super::*;
use ring::signature::{UnparsedPublicKey, ED25519};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::{
    path::Path,
    sync::atomic::{AtomicU64, Ordering},
};
use tempfile::TempPath;
use tokio::io::AsyncWriteExt;

const INVALID: Error = Error("INVALID_RELEASE");
const UNAVAILABLE: Error = Error("DOWNLOAD_UNAVAILABLE");

#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct Release {
    product: String,
    version: String,
    build: String,
    #[serde(rename = "minimumMacOS")]
    minimum: String,
    hub_version: String,
    hub_build: String,
    architecture: String,
    tag: String,
    bytes: u64,
    sha256: String,
    proof: String,
}

fn numeric(text: &str) -> bool {
    text.split('.').count() <= 3
        && text
            .split('.')
            .all(|n| !n.is_empty() && n.len() <= 9 && n.bytes().all(|c| c.is_ascii_digit()))
}

impl Release {
    fn message(&self) -> String {
        format!(
            "NeuralHub-Mac-Archive-v1\n{}\n{}\n{}\n{}\n{}\n{}\n{}\n{}\n{}\n{}\n",
            self.product,
            self.version,
            self.build,
            self.minimum,
            self.hub_version,
            self.hub_build,
            self.architecture,
            self.tag,
            self.bytes,
            self.sha256
        )
    }

    fn verify(&self, key: &[u8]) -> Result<Url> {
        let name = match self.product.as_str() {
            "hub" => "Neural-Hub",
            "chroma" => "NeuralChroma-Mac",
            "vektor" => "NeuralVektor",
            "audacity" => "Audacity-Studio",
            "ovp" => "OVP-Studio",
            _ => return Err(INVALID),
        };
        if self.architecture != "arm64"
            || !numeric(&self.version)
            || !numeric(&self.build)
            || !numeric(&self.minimum)
            || !numeric(&self.hub_version)
            || !numeric(&self.hub_build)
            || !self.tag.strip_prefix('v').is_some_and(numeric)
            || !(1..=1_500_000_000).contains(&self.bytes)
            || self.sha256.len() != 64
            || !self.sha256.bytes().all(|c| c.is_ascii_hexdigit())
            || self.proof.len() != 128
        {
            return Err(INVALID);
        }
        let proof = hex::decode(&self.proof).map_err(|_| INVALID)?;
        UnparsedPublicKey::new(&ED25519, key)
            .verify(self.message().as_bytes(), &proof)
            .map_err(|_| INVALID)?;
        net::address(&format!(
            "https://github.com/TheMarco/NeuralCreativeSuite/releases/download/{}/Install-{name}-{}-macOS-arm64.zip",
            self.tag, self.version
        ), false)
    }

    fn authorized_url(&self) -> Result<Url> {
        let key =
            hex::decode(option_env!("HUB_RELEASE_KEY").ok_or(INVALID)?).map_err(|_| INVALID)?;
        self.verify(&key)
    }
}

pub(super) fn validate_index(index: &Value) -> Result<()> {
    keys(index, &["format", "hubProtocol", "releases"])?;
    let rows = index["releases"].as_array().ok_or(INVALID)?;
    if index["format"] != 1 || index["hubProtocol"] != "1.0" || rows.len() > 5 {
        return Err(INVALID);
    }
    let mut products = std::collections::HashSet::new();
    for row in rows {
        let release: Release = serde_json::from_value(row.clone()).map_err(|_| INVALID)?;
        release.authorized_url()?;
        if !products.insert(release.product) {
            return Err(INVALID);
        }
    }
    Ok(())
}

fn github_asset(location: &str) -> Result<Url> {
    let url = Url::parse(location).map_err(|_| INVALID)?;
    if location.len() > 8192
        || url.scheme() != "https"
        || url.host_str() != Some("release-assets.githubusercontent.com")
        || url.port().is_some()
        || !url.username().is_empty()
        || url.password().is_some()
        || url.fragment().is_some()
        || !url.path().starts_with("/github-production-release-asset/")
    {
        return Err(INVALID);
    }
    Ok(url)
}

async fn download(
    policy: Policy,
    url: Url,
    release: Release,
    root: &Path,
    count: Arc<AtomicU64>,
) -> Result<TempPath> {
    let client = net::client(&url, false).await?;
    policy.check()?;
    let first = client
        .get(url)
        .timeout(Duration::from_secs((release.bytes / 32_768).max(1800)))
        .send()
        .await
        .map_err(|_| UNAVAILABLE)?;
    let mut response = if first.status() == reqwest::StatusCode::FOUND {
        // GitHub's one-time asset query is sent only to the pinned CDN. Resolve
        // and check the address separately, with redirects and proxies disabled.
        let target = github_asset(
            first
                .headers()
                .get("location")
                .and_then(|h| h.to_str().ok())
                .ok_or(INVALID)?,
        )?;
        let mut origin = target.clone();
        origin.set_query(None);
        let cdn = net::client(&origin, false).await?;
        policy.check()?;
        cdn.get(target)
            .timeout(Duration::from_secs((release.bytes / 32_768).max(1800)))
            .send()
            .await
            .map_err(|_| UNAVAILABLE)?
    } else {
        first
    };
    if response.status() != reqwest::StatusCode::OK
        || response
            .content_length()
            .is_some_and(|length| length != release.bytes)
    {
        return Err(UNAVAILABLE);
    }
    let (file, path) = tempfile::Builder::new()
        .prefix(".installer-")
        .suffix(".zip")
        .tempfile_in(root)?
        .into_parts();
    let mut file = tokio::fs::File::from_std(file);
    let mut hash = Sha256::new();
    let mut bytes = 0u64;
    while let Some(chunk) = timeout(Duration::from_secs(45), response.chunk())
        .await
        .map_err(|_| UNAVAILABLE)?
        .map_err(|_| UNAVAILABLE)?
    {
        policy.check()?;
        bytes += chunk.len() as u64;
        if bytes > release.bytes {
            return Err(INVALID);
        }
        file.write_all(&chunk).await?;
        hash.update(&chunk);
        count.store(bytes, Ordering::Relaxed);
    }
    file.flush().await?;
    policy.check()?;
    if bytes != release.bytes || hex::encode(hash.finalize()) != release.sha256 {
        return Err(INVALID);
    }
    Ok(path)
}

/// One transfer per authenticated manager connection. Closing it on cancel or
/// after extraction removes the temporary ZIP even when a request fails.
#[derive(Default)]
pub struct MacDownload {
    task: Option<JoinHandle<Result<TempPath>>>,
    file: Option<TempPath>,
    bytes: Arc<AtomicU64>,
}
impl Drop for MacDownload {
    fn drop(&mut self) {
        if let Some(job) = self.task.take() {
            job.abort();
        }
    }
}
impl MacDownload {
    pub async fn request(
        &mut self,
        db: Db,
        app: &str,
        root: &Path,
        method: &str,
        params: &Value,
    ) -> Result<Value> {
        if app != "manager" {
            return Err(Error("PEER_DENIED"));
        }
        match method {
            "updates.download" => {
                if self.task.is_some() || self.file.is_some() {
                    return Err(Error("CONFLICT"));
                }
                let policy = Policy(db);
                policy.check()?;
                let release: Release =
                    serde_json::from_value(params.clone()).map_err(|_| INVALID)?;
                let url = release.authorized_url()?;
                let root = root.to_owned();
                let count = self.bytes.clone();
                self.task = Some(tokio::spawn(async move {
                    download(policy, url, release, &root, count).await
                }));
                Ok(json!({}))
            }
            "updates.progress" => {
                keys(params, &[])?;
                if self.task.is_none() && self.file.is_none() {
                    return Err(UNAVAILABLE);
                }
                if self.task.as_ref().is_some_and(|t| t.is_finished()) {
                    let job = self.task.take().ok_or(UNAVAILABLE)?;
                    self.file = Some(job.await.map_err(|_| UNAVAILABLE)??);
                }
                Ok(json!({"bytes":self.bytes.load(Ordering::Relaxed),
                    "archive":self.file.as_ref().map(|path| path.to_path_buf())}))
            }
            "updates.close" => {
                keys(params, &[])?;
                *self = Self::default();
                Ok(json!({}))
            }
            _ => Err(BAD),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ring::signature::{Ed25519KeyPair, KeyPair};

    #[test]
    fn archive_authorization_covers_download_details() {
        let signer = Ed25519KeyPair::from_seed_unchecked(&[6; 32]).unwrap();
        let key = signer.public_key().as_ref();
        let mut release = Release {
            product: "ovp".into(),
            version: "0.10.0".into(),
            build: "16".into(),
            architecture: "arm64".into(),
            hub_version: "0.2.0".into(),
            hub_build: "10".into(),
            tag: "v0.2.0".into(),
            minimum: "27.0".into(),
            bytes: 1234,
            sha256: "ab".repeat(32),
            proof: String::new(),
        };
        release.proof = hex::encode(signer.sign(release.message().as_bytes()).as_ref());
        assert_eq!(release.verify(key).unwrap().as_str(),
            "https://github.com/TheMarco/NeuralCreativeSuite/releases/download/v0.2.0/Install-OVP-Studio-0.10.0-macOS-arm64.zip");
        release.bytes += 1;
        assert!(release.verify(key).is_err());
        release.bytes -= 1;
        release.tag = "v0.2.1".into();
        assert!(release.verify(key).is_err());
        release.tag = "../external".into();
        release.proof = hex::encode(signer.sign(release.message().as_bytes()).as_ref());
        assert!(release.verify(key).is_err());
        assert!(github_asset("https://release-assets.githubusercontent.com/github-production-release-asset/1/file?x=1").is_ok());
        for location in ["https://github.com/file","https://release-assets.githubusercontent.com.example.com/github-production-release-asset/1/file",
            "https://127.0.0.1/a","http://release-assets.githubusercontent.com/github-production-release-asset/1/file"] {
            assert!(github_asset(location).is_err());
        }
    }

    #[tokio::test]
    async fn downloads_are_manager_only_and_respect_offline_mode() {
        let (dir, db) = super::super::tests::database(false);
        let mut download = MacDownload::default();
        for (role, error) in [("chroma", Error("PEER_DENIED")), ("manager", OFFLINE)] {
            assert_eq!(
                download
                    .request(db.clone(), role, dir.path(), "updates.download", &json!({}))
                    .await,
                Err(error)
            );
        }
        db.lock()
            .unwrap()
            .request("manager", "test", "settings.set", &json!({"offline":false}))
            .unwrap();
        assert_eq!(
            download
                .request(
                    db.clone(),
                    "manager",
                    dir.path(),
                    "updates.download",
                    &json!({"url":"https://example.com"})
                )
                .await,
            Err(INVALID)
        );
        assert!(download.task.is_none());
    }

    /// Only run by the publisher after the release is public. This exercises
    /// the normal broker transfer, public GitHub redirects, ephemeral file
    /// lifetime and exact signed sizes without installing anything.
    #[tokio::test]
    #[ignore = "explicit public release test requires the shipping public key and network"]
    async fn real_mac_downloads() {
        let (dir, db) = super::super::tests::database(true);
        let index = mac_updates(db.clone(), "manager", &json!({}))
            .await
            .unwrap();
        validate_index(&index).unwrap();
        let releases = index["releases"].as_array().unwrap();
        assert_eq!(releases.len(), 5);
        for row in releases {
            let mut download = MacDownload::default();
            download
                .request(db.clone(), "manager", dir.path(), "updates.download", row)
                .await
                .unwrap();
            let mut bytes = 0;
            loop {
                tokio::time::sleep(Duration::from_millis(350)).await;
                let state = download
                    .request(
                        db.clone(),
                        "manager",
                        dir.path(),
                        "updates.progress",
                        &json!({}),
                    )
                    .await
                    .unwrap();
                let next = state["bytes"].as_u64().unwrap();
                assert!(next >= bytes && next <= row["bytes"].as_u64().unwrap());
                bytes = next;
                if let Some(path) = state["archive"].as_str() {
                    let path = Path::new(path);
                    assert_eq!(row["bytes"], bytes);
                    assert_eq!(path.parent(), Some(dir.path()));
                    assert_eq!(hub_client::platform::digest(path).unwrap(), row["sha256"]);
                    download
                        .request(
                            db.clone(),
                            "manager",
                            dir.path(),
                            "updates.close",
                            &json!({}),
                        )
                        .await
                        .unwrap();
                    assert!(!path.exists());
                    println!(
                        "{} verified {bytes} bytes and closed the transfer",
                        row["product"]
                    );
                    break;
                }
            }
        }
    }
}
