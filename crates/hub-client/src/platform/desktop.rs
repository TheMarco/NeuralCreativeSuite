//! Signed Windows and Linux packages. A receipt authenticates relative names and
//! hashes, never an absolute path from the installer or the local registry.
//! A single atomic index switch activates all packages after staged verification.
use super::{denied, digest, private, testing_kit, Build, Registry};
use crate::wire::parse;
use ed25519_dalek::{Signature, VerifyingKey};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, HashSet},
    env::consts::{ARCH, EXE_SUFFIX, OS},
    fs, io,
    io::{Read, Write},
    path::{Path, PathBuf},
};
use tempfile::{Builder, NamedTempFile};

pub mod updates;

pub(super) const INDEX: &str = "desktop.json";
pub const PACKAGES: [&str; 5] = ["hub", "audacity", "chroma", "ovp", "vektor"];
const LIMIT: u64 = 8 << 20;

#[derive(Serialize, Deserialize, Clone)]
#[serde(deny_unknown_fields)]
struct Receipt {
    manifest: String,
    signature: String,
}
type Index = BTreeMap<String, Receipt>;

#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct Manifest {
    format: String,
    os: String,
    arch: String,
    channel: String,
    package: String,
    version: String,
    files: BTreeMap<String, String>,
}

#[derive(Serialize)]
pub struct Package {
    pub id: String,
    pub version: String,
}

fn binaries(package: &str) -> io::Result<&'static [(&'static str, &'static str)]> {
    Ok(match package {
        "hub" => &[
            ("manager", "neural-manager"),
            ("broker", "neural-hubd"),
            ("help-runtime", "neural-help-model"),
        ],
        "audacity" => &[("audacity", "audacity-studio-desktop")],
        "chroma" => &[("chroma", "gimp-next-desktop")],
        "ovp" => &[("ovp", "ovp-desktop")],
        "vektor" => &[("vektor", "neuralvektor")],
        _ => return Err(denied()),
    })
}

fn disk_file(p: &Path) -> io::Result<()> {
    if !p.symlink_metadata()?.is_file() || p.canonicalize()?.as_os_str() != p.as_os_str() {
        return Err(denied());
    }
    Ok(())
}

fn read(p: &Path) -> io::Result<Vec<u8>> {
    disk_file(p)?;
    let mut bytes = Vec::new();
    fs::File::open(p)?.take(LIMIT + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > LIMIT {
        return Err(denied());
    }
    Ok(bytes)
}

fn safe_name(relative: &str) -> bool {
    relative.len() <= 512
        && relative.split('/').all(|part| {
            !part.is_empty()
                && part.len() <= 220
                && !part.ends_with(['.', ' '])
                && part
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b" ._@+-()".contains(&b))
                && !matches!(
                    part.split('.')
                        .next()
                        .unwrap_or("")
                        .to_ascii_uppercase()
                        .as_str(),
                    "AUX"
                        | "NUL"
                        | "PRN"
                        | "CON"
                        | "COM1"
                        | "COM2"
                        | "COM3"
                        | "COM4"
                        | "COM5"
                        | "COM6"
                        | "COM7"
                        | "COM8"
                        | "COM9"
                        | "LPT1"
                        | "LPT2"
                        | "LPT3"
                        | "LPT4"
                        | "LPT5"
                        | "LPT6"
                        | "LPT7"
                        | "LPT8"
                        | "LPT9"
                )
        })
}

// Linux application packages can preserve their normal bin/ and lib/<app>/
// layout so Tauri resolves engines within this exact installation. The
// package chooses neither the executable name nor an arbitrary launch path.
fn executable(m: &Manifest, stem: &str) -> io::Result<String> {
    let flat = format!("{stem}{EXE_SUFFIX}");
    let nested = format!("bin/{flat}");
    match (m.files.contains_key(&flat), m.files.contains_key(&nested)) {
        (true, false) => Ok(flat),
        (false, true) if cfg!(target_os = "linux") && m.package != "hub" => Ok(nested),
        _ => Err(denied()),
    }
}

fn manifest(r: &Receipt, package: &str, key: &VerifyingKey) -> io::Result<Manifest> {
    let sig = hex::decode(&r.signature).map_err(|_| denied())?;
    let raw = r.manifest.as_bytes();
    key.verify_strict(raw, &Signature::from_slice(&sig).map_err(|_| denied())?)
        .map_err(|_| denied())?;
    let m: Manifest = serde_json::from_value(parse(raw)?)?;
    let mut paths = HashSet::new();
    if m.format != "neural-desktop-v1"
        || m.os != OS
        || m.arch != ARCH
        || m.package != package
        || m.channel != if testing_kit() { "testing" } else { "stable" }
        || m.version.is_empty()
        || m.version.len() > 64
        || !m
            .version
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b".+-".contains(&b))
        || m.files.len() > 16_384
        || !m.files.iter().all(|(name, hash)| {
            safe_name(name)
                && paths.insert(name.to_ascii_lowercase())
                && hash.len() == 64
                && hash.bytes().all(|b| b.is_ascii_hexdigit())
        })
        || !binaries(package)?
            .iter()
            .all(|(_, stem)| executable(&m, stem).is_ok())
    {
        return Err(denied());
    }
    Ok(m)
}

fn location(root: &Path, package: &str, r: &Receipt) -> PathBuf {
    let id = hex::encode(Sha256::digest(r.manifest.as_bytes()));
    root.join("packages")
        .join(format!("{package}-{}", &id[..24]))
}

fn from_index(root: &Path, rows: &Index, key: &VerifyingKey) -> io::Result<Registry> {
    if !rows.contains_key("hub") || rows.len() > PACKAGES.len() {
        return Err(denied());
    }
    let mut builds = Vec::new();
    for (name, r) in rows {
        let m = manifest(r, name, key)?;
        let dir = location(root, name, r);
        for (role, stem) in binaries(name)? {
            let exe = executable(&m, stem)?;
            builds.push(Build {
                role: role.to_string(),
                path: dir.join(&exe),
                sha256: m.files[&exe].clone(),
                version: m.version.clone(),
            });
        }
    }
    Ok(Registry {
        builds,
        domain: if testing_kit() { "testing" } else { "stable" }.into(),
    })
}

fn read_index(root: &Path) -> io::Result<Index> {
    Ok(serde_json::from_value(parse(&read(&root.join(INDEX))?)?)?)
}

pub(super) fn installed(root: &Path, key: &VerifyingKey) -> io::Result<Registry> {
    from_index(root, &read_index(root)?, key)
}

fn incoming(kit: &Path, key: &VerifyingKey) -> io::Result<Vec<(Manifest, Receipt)>> {
    let mut result = Vec::new();
    for id in PACKAGES {
        let dir = kit.join(id);
        if !dir.try_exists()? {
            continue;
        }
        let receipt = Receipt {
            manifest: String::from_utf8(read(&dir.join("manifest.json"))?).map_err(|_| denied())?,
            signature: hex::encode(read(&dir.join("manifest.sig"))?),
        };
        result.push((manifest(&receipt, id, key)?, receipt))
    }
    if result.is_empty() {
        return Err(denied());
    }
    Ok(result)
}

/// The native setup UI offers only packages bound to the key in this build.
pub fn inspect(kit: &Path) -> io::Result<Vec<Package>> {
    Ok(incoming(kit, &super::release_key()?)?
        .into_iter()
        .map(|(m, _)| Package {
            id: m.package,
            version: m.version,
        })
        .collect())
}

fn verify_files(dir: &Path, m: &Manifest) -> io::Result<()> {
    for (name, expected) in &m.files {
        let file = dir.join(name);
        disk_file(&file)?;
        if digest(&file)? != *expected {
            return Err(denied());
        }
    }
    Ok(())
}

fn stage(root: &Path, src: &Path, m: &Manifest, receipt: &Receipt) -> io::Result<()> {
    let to = location(root, &m.package, receipt);
    let occupied = to.try_exists()?;
    if occupied && verify_files(&to, m).is_ok() {
        return Ok(());
    }
    let tmp = Builder::new()
        .prefix("setup-")
        .tempdir_in(root.join("packages"))?;
    for (relative, sha) in &m.files {
        let from = src.join(relative);
        disk_file(&from)?;
        let dest = tmp.path().join(relative);
        fs::create_dir_all(dest.parent().ok_or_else(denied)?)?;
        let mut reader = fs::File::open(from)?;
        let mut writer = fs::File::create_new(&dest)?;
        io::copy(&mut reader, &mut writer)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let stem = relative.strip_prefix("bin/").unwrap_or(relative);
            let exe = binaries(&m.package)?.iter().any(|(_, s)| *s == stem)
                || reader.metadata()?.permissions().mode() & 0o111 != 0;
            writer.set_permissions(fs::Permissions::from_mode(if exe { 0o700 } else { 0o600 }))?;
        }
        writer.sync_all()?;
        drop(writer);
        if digest(&dest)? != *sha {
            return Err(denied());
        }
    }
    if !occupied {
        return fs::rename(tmp.path(), to);
    }
    // Repair only after a complete replacement verifies. Keep damaged files
    // apart from the new package, even when an unexpected user file is present.
    let backup = root
        .join("packages")
        .join(format!("damaged-{}", uuid::Uuid::new_v4()));
    fs::rename(&to, &backup)?;
    if let Err(e) = fs::rename(tmp.path(), &to) {
        fs::rename(backup, to)?;
        return Err(e);
    }
    Ok(())
}

fn exclusive(file: &Path) -> io::Result<fs::File> {
    if file.is_symlink() {
        return Err(denied());
    }
    let f = fs::OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(file)?;
    f.try_lock().map_err(io::Error::from)?;
    Ok(f)
}

/// Only the installer holds this lock. A crash drops the lock automatically.
pub fn update_requested(root: &Path) -> bool {
    let file = root.join("update.lock");
    file.is_file() && exclusive(&file).is_err_and(|e| e.kind() == io::ErrorKind::WouldBlock)
}

fn quiesce(root: &Path) -> io::Result<(fs::File, fs::File)> {
    let pending = exclusive(&root.join("update.lock"))?;
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(6);
    // Keep the owner lock until the atomic switch. A busy broker must never
    // abandon a live editor, a download, or background work to make room.
    loop {
        match exclusive(&root.join("owner.lock")) {
            Ok(owner) => return Ok((pending, owner)),
            Err(e)
                if e.kind() == io::ErrorKind::WouldBlock
                    && std::time::Instant::now() < deadline =>
            {
                std::thread::sleep(std::time::Duration::from_millis(80))
            }
            Err(e) => return Err(e),
        }
    }
}

fn activate(root: &Path, kit: &Path, key: &VerifyingKey) -> io::Result<(Registry, bool)> {
    let packages = incoming(kit, key)?;
    private(&root.join("packages"))?;
    let _guard = exclusive(&root.join("install.lock"))?;
    let mut repair = None;
    let mut index = Index::new();
    let file = root.join(INDEX);
    if file.try_exists()? {
        let raw = read(&file)?;
        let decoded = parse(&raw)
            .ok()
            .and_then(|value| value.as_object().cloned());
        if let Some(rows) = &decoded {
            for (id, row) in rows {
                if let Ok(r) = serde_json::from_value::<Receipt>(row.clone()) {
                    if manifest(&r, id, key).is_ok() {
                        index.insert(id.clone(), r);
                    }
                }
            }
        }
        if !index.contains_key("hub") || !decoded.is_some_and(|rows| rows.len() == index.len()) {
            if !packages.iter().any(|(m, _)| m.package == "hub") {
                return Err(denied());
            }
            repair = Some(raw);
        }
    }
    let replace_core = repair.is_some()
        || packages.iter().any(|(m, r)| {
            m.package == "hub"
                && index.get("hub").is_some_and(|installed| {
                    installed.manifest != r.manifest
                        || verify_files(&location(root, "hub", r), m).is_err()
                })
        });
    for (m, r) in &packages {
        index.insert(m.package.clone(), r.clone());
    }
    let reg = from_index(root, &index, key)?;
    let data = serde_json::to_vec(&index)?;
    if data.len() as u64 > LIMIT {
        return Err(denied());
    }
    let _update = replace_core.then(|| quiesce(root)).transpose()?;
    for (m, r) in &packages {
        stage(root, &kit.join(&m.package).join("payload"), m, r)?;
    }
    let mut next = NamedTempFile::new_in(root)?;
    next.write_all(&data)?;
    next.as_file().sync_all()?;
    if let Some(damaged) = &repair {
        let mut backup =
            fs::File::create_new(root.join(format!("damaged-{}.json", uuid::Uuid::new_v4())))?;
        backup.write_all(damaged)?;
        backup.sync_all()?;
    }
    next.persist(root.join(INDEX)).map_err(|e| e.error)?;
    Ok((reg, repair.is_some()))
}

pub fn install(kit: &Path) -> io::Result<(Registry, bool)> {
    if cfg!(debug_assertions) {
        return Err(denied());
    }
    let root = super::root()?;
    let installed = activate(&root, kit, &super::release_key()?)?;
    // Forgetting a moved installer must never invalidate a completed setup.
    let _ = updates::remember(&root, kit);
    Ok(installed)
}

/// No executable name, arguments, or filesystem path come from the webview.
pub fn launch_editor(editor: &str) -> io::Result<()> {
    if !matches!(editor, "audacity" | "chroma" | "ovp" | "vektor") {
        return Err(denied());
    }
    let root = super::root()?;
    let reg = Registry::load(&root)?;
    let path = &reg
        .builds
        .iter()
        .find(|b| b.role == editor)
        .ok_or(io::ErrorKind::NotFound)?
        .path;
    reg.identify(path)?;
    if !cfg!(debug_assertions) && root.join(INDEX).try_exists()? {
        let index = read_index(&root)?;
        let r = index.get(editor).ok_or_else(denied)?;
        let m = manifest(r, editor, &super::release_key()?)?;
        let dir = location(&root, editor, r);
        let (_, stem) = binaries(editor)?.first().ok_or_else(denied)?;
        if *path != dir.join(executable(&m, stem)?) {
            return Err(denied());
        }
        verify_files(&dir, &m)?;
    }
    super::spawn(path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use ed25519_dalek::{Signer, SigningKey};
    use serde_json::json;
    pub(super) fn sign(kit: &Path, key: &SigningKey, name: &str, version: &str) {
        let dir = kit.join(name);
        let payload = dir.join("payload");
        fs::create_dir_all(&payload).unwrap();
        let mut files = BTreeMap::new();
        for (_, bin) in binaries(name).unwrap() {
            let filename = format!("{bin}{EXE_SUFFIX}");
            let dest = payload.join(&filename);
            fs::write(&dest, format!("{version}-{bin}")).unwrap();
            files.insert(filename, digest(&dest).unwrap());
        }
        let manifest = serde_json::to_vec(&json!({
            "os":OS,"arch":ARCH,"format":"neural-desktop-v1",
            "channel": if testing_kit() {"testing"} else {"stable"},
            "package":name,"version":version,"files":files
        }))
        .unwrap();
        fs::write(dir.join("manifest.json"), &manifest).unwrap();
        fs::write(dir.join("manifest.sig"), key.sign(&manifest).to_bytes()).unwrap();
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn linux_packages_keep_their_private_engine_and_one_entry_point() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().canonicalize().unwrap();
        let k = SigningKey::from_bytes(&[13; 32]);
        let pk = k.verifying_key();
        let kit = root.join("kit");
        sign(&kit, &k, "hub", "1");
        sign(&kit, &k, "vektor", "1");
        let dir = kit.join("vektor");
        let payload = dir.join("payload");
        let entry = "bin/neuralvektor";
        let engine = "lib/NeuralVektor/resources/node";
        fs::create_dir_all(payload.join("bin")).unwrap();
        fs::create_dir_all(payload.join(engine).parent().unwrap()).unwrap();
        fs::rename(payload.join("neuralvektor"), payload.join(entry)).unwrap();
        fs::write(payload.join(engine), "test runtime").unwrap();
        let mut m: serde_json::Value =
            serde_json::from_slice(&fs::read(dir.join("manifest.json")).unwrap()).unwrap();
        let publish = |value: &serde_json::Value| {
            let body = serde_json::to_vec(value).unwrap();
            fs::write(dir.join("manifest.json"), &body).unwrap();
            fs::write(dir.join("manifest.sig"), k.sign(&body).to_bytes()).unwrap();
        };
        m["files"][entry] = json!(digest(&payload.join(entry)).unwrap());
        m["files"][engine] = json!(digest(&payload.join(engine)).unwrap());
        publish(&m);
        assert!(incoming(&kit, &pk).is_err());
        m["files"].as_object_mut().unwrap().remove("neuralvektor");
        publish(&m);
        let (reg, _) = activate(&root, &kit, &pk).unwrap();
        let app = reg.builds.iter().find(|b| b.role == "vektor").unwrap();
        assert!(app.path.ends_with(entry));
        let base = app.path.parent().unwrap().parent().unwrap();
        let manifest = manifest(&read_index(&root).unwrap()["vektor"], "vektor", &pk).unwrap();
        verify_files(base, &manifest).unwrap();
        fs::write(base.join(engine), "changed").unwrap();
        assert!(verify_files(base, &manifest).is_err());
    }

    #[test]
    fn independent_updates_keep_other_signed_roles_and_reject_modified_packages() {
        let base = tempfile::tempdir().unwrap();
        let root = base.path().canonicalize().unwrap();
        let key = SigningKey::from_bytes(&[22; 32]);
        let public = key.verifying_key();
        let hub = root.join("kit one");
        let edit = root.join("kit two");
        sign(&edit, &key, "ovp", "1.0");
        assert!(activate(&root, &edit, &public).is_err());
        sign(&hub, &key, "hub", "0.2.0");
        assert!(activate(
            &root,
            &hub,
            &SigningKey::from_bytes(&[23; 32]).verifying_key()
        )
        .is_err());
        let (first, _) = activate(&root, &hub, &public).unwrap();
        assert_eq!(first.builds.len(), 3);
        let (second, _) = activate(&root, &edit, &public).unwrap();
        assert_eq!(second.builds.len(), 4);
        let old = &second.builds[3];
        assert_eq!(second.identify(&old.path).unwrap().role, "ovp");
        sign(&edit, &key, "ovp", "1.1");
        fs::write(
            edit.join("ovp/payload")
                .join(format!("ovp-desktop{EXE_SUFFIX}")),
            b"changed",
        )
        .unwrap();
        assert!(activate(&root, &edit, &public).is_err());
        assert_eq!(installed(&root, &public).unwrap().builds, second.builds);
        sign(&edit, &key, "ovp", "1.1");
        let (next, _) = activate(&root, &edit, &public).unwrap();
        assert_eq!(&next.builds[..3], &first.builds);
        assert!(next.identify(&old.path).is_err());
        assert_eq!(installed(&root, &public).unwrap().builds, next.builds);
        fs::write(&next.builds[3].path, b"modified installed binary").unwrap();
        assert!(next.identify(&next.builds[3].path).is_err());
        let (repaired, _) = activate(&root, &edit, &public).unwrap();
        assert_eq!(
            repaired.identify(&next.builds[3].path).unwrap(),
            next.builds[3]
        );
    }
    #[test]
    fn recovery_keeps_valid_editors_and_requires_a_verified_core() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().canonicalize().unwrap();
        let hub = root.join("hub kit");
        let edit = root.join("editor kit");
        let k = SigningKey::from_bytes(&[15; 32]);
        let pk = k.verifying_key();
        sign(&hub, &k, "hub", "1");
        sign(&edit, &k, "ovp", "1");
        activate(&root, &hub, &pk).unwrap();
        activate(&root, &edit, &pk).unwrap();
        let mut index = read_index(&root).unwrap();
        index.get_mut("hub").unwrap().signature.clear();
        fs::write(root.join(INDEX), serde_json::to_vec(&index).unwrap()).unwrap();
        assert!(activate(&root, &edit, &pk).is_err());
        let (repaired, warning) = activate(&root, &hub, &pk).unwrap();
        assert!(warning);
        assert_eq!(repaired.builds.len(), 4);
        fs::write(root.join(INDEX), b"{truncated").unwrap();
        let (recovered, warning) = activate(&root, &hub, &pk).unwrap();
        assert!(warning);
        assert_eq!(recovered.builds.len(), 3);
        assert!(fs::read_dir(root).unwrap().flatten().any(|p| p
            .file_name()
            .to_string_lossy()
            .starts_with("damaged-")
            && fs::read(p.path()).unwrap() == b"{truncated"));
    }
    #[test]
    fn reject_aliases_and_relabelled_receipts() {
        for s in [
            "",
            "../other",
            "bin/../file",
            "c:/tmp",
            "a\\b",
            "a/b:",
            "Con.txt",
            "com1",
            "file. ",
            "a//b",
            "/root",
        ] {
            assert!(!safe_name(s), "{s}");
        }
        assert!(safe_name("assets/Third Party/License (v2).md"));
        let tmp = tempfile::tempdir().unwrap();
        let kit = tmp.path().canonicalize().unwrap();
        let k = SigningKey::from_bytes(&[8; 32]);
        sign(&kit, &k, "hub", "1.2");
        let (_, mut r) = incoming(&kit, &k.verifying_key()).unwrap().pop().unwrap();
        assert!(manifest(&r, "vektor", &k.verifying_key()).is_err());
        r.manifest = r.manifest.replace(ARCH, "other-arch");
        r.signature = hex::encode(k.sign(r.manifest.as_bytes()).to_bytes());
        assert!(manifest(&r, "hub", &k.verifying_key()).is_err());
    }
}
