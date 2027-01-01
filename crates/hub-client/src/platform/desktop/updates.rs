//! Notifications only. No package, command or download URL is accepted here.
use super::{
    denied, incoming, manifest, read, read_index, testing_kit, Receipt, ARCH, OS, PACKAGES,
};
use ed25519_dalek::{Signature, VerifyingKey};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{
    collections::BTreeMap,
    io,
    path::{Path, PathBuf},
};

const SOURCE: &str = "installer-folder.json";

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Version {
    version: String,
    build: u32,
}

impl Version {
    // Carry build numbers inside the existing signed version field. An SDK
    // built with the v1 receipt reader rejects new manifest keys.
    fn from_kit(value: String) -> Self {
        if let Some((version, number)) = value.split_once("+build.") {
            if let Ok(build) = number.parse::<u32>() {
                return Self {
                    version: version.to_owned(),
                    build,
                };
            }
        }
        Self {
            version: value,
            build: 0,
        }
    }

    // Only monotonically ordered release numbers are eligible for promotion.
    fn rank(&self) -> Option<[u32; 5]> {
        let mut order = [0; 5];
        for (i, piece) in self.version.split('.').enumerate() {
            if i >= 4 || piece.len() > 9 || !piece.bytes().all(|x| x.is_ascii_digit()) {
                return None;
            }
            order[i] = piece.parse().ok()?;
        }
        order[4] = self.build;
        Some(order)
    }
}

#[derive(Serialize, Debug)]
pub struct Offer {
    id: String,
    current: Version,
    latest: Version,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Feed {
    format: u8,
    releases: Vec<Receipt>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Notice {
    format: String,
    channel: String,
    os: String,
    arch: String,
    packages: BTreeMap<String, Version>,
}

type Versions = BTreeMap<String, Version>;

fn offers(root: &Path, key: &VerifyingKey, available: Versions) -> io::Result<Vec<Offer>> {
    let mut result = Vec::new();
    for (id, receipt) in read_index(root)? {
        if let Some(latest) = available.get(&id) {
            let installed = manifest(&receipt, &id, key)?;
            let current = Version::from_kit(installed.version);
            if let (Some(a), Some(b)) = (current.rank(), latest.rank()) {
                if b > a {
                    result.push(Offer {
                        id,
                        current,
                        latest: latest.clone(),
                    });
                }
            }
        }
    }
    Ok(result)
}

fn signed_versions(feed: Value, key: &VerifyingKey) -> io::Result<Versions> {
    let feed: Feed = serde_json::from_value(feed)?;
    if feed.format != 1 || feed.releases.len() > 64 {
        return Err(denied());
    }
    let mut result = Versions::new();
    for receipt in feed.releases {
        let signature = hex::decode(receipt.signature).map_err(|_| denied())?;
        let signature = Signature::from_slice(&signature).map_err(|_| denied())?;
        let raw = receipt.manifest.as_bytes();
        // A common public list can contain several independent signing keys.
        if key.verify_strict(raw, &signature).is_err() {
            continue;
        }
        let record: Notice = serde_json::from_value(crate::wire::parse(raw)?)?;
        if record.format != "neural-desktop-updates-v1" {
            return Err(denied());
        }
        if record.os != OS
            || record.arch != ARCH
            || record.channel != if testing_kit() { "testing" } else { "stable" }
        {
            continue;
        }
        for (id, version) in record.packages {
            if !PACKAGES.contains(&id.as_str())
                || version.rank().is_none()
                || result.insert(id, version).is_some()
            {
                return Err(denied());
            }
        }
    }
    Ok(result)
}

pub fn published(feed: Value) -> io::Result<Vec<Offer>> {
    let key = crate::platform::release_key()?;
    offers(
        &crate::platform::root()?,
        &key,
        signed_versions(feed, &key)?,
    )
}

// Setup supplies the directory of its own signed Packages. The renderer can
// neither select a filesystem path nor cause this directory to be executed.
fn local_path(folder: &Path) -> bool {
    if !folder.is_absolute() || folder.file_name() != Some("Packages".as_ref()) {
        return false;
    }
    #[cfg(windows)]
    {
        use std::path::{Component, Prefix};
        use windows_sys::Win32::Storage::FileSystem::GetDriveTypeW;
        let Some(Component::Prefix(prefix)) = folder.components().next() else {
            return false;
        };
        let (Prefix::VerbatimDisk(drive) | Prefix::Disk(drive)) = prefix.kind() else {
            return false;
        };
        let volume = [drive as u16, b':' as u16, b'\\' as u16, 0];
        // SAFETY: volume contains a drive-root string terminated by a NUL.
        matches!(unsafe { GetDriveTypeW(volume.as_ptr()) }, 2 | 3 | 6)
    }
    #[cfg(target_os = "linux")]
    {
        std::fs::read_to_string("/proc/self/mountinfo")
            .is_ok_and(|mounts| on_local_mount(folder, &mounts))
    }
    #[cfg(not(any(target_os = "linux", windows)))]
    {
        true
    }
}

// Check mount metadata before touching a possibly disconnected network volume.
// Skip unknown filesystems and mounts inside Packages rather than probing them.
#[cfg(any(target_os = "linux", test))]
fn on_local_mount(folder: &Path, mounts: &str) -> bool {
    let mut closest = None;
    for line in mounts.lines() {
        let Some((left, right)) = line.split_once(" - ") else {
            continue;
        };
        let Some(raw) = left.split_ascii_whitespace().nth(4) else {
            continue;
        };
        let path = PathBuf::from(
            raw.replace("\\040", " ")
                .replace("\\011", "\t")
                .replace("\\012", "\n")
                .replace("\\134", "\\"),
        );
        if path != folder && path.starts_with(folder) {
            return false;
        }
        if folder.starts_with(&path) && closest.is_none_or(|(n, _)| path.as_os_str().len() >= n) {
            closest = Some((
                path.as_os_str().len(),
                right.split_ascii_whitespace().next().unwrap_or(""),
            ));
        }
    }
    closest.is_some_and(|(_, fs)| {
        matches!(
            fs,
            "ext2"
                | "ext3"
                | "ext4"
                | "btrfs"
                | "xfs"
                | "tmpfs"
                | "overlay"
                | "zfs"
                | "f2fs"
                | "vfat"
                | "exfat"
                | "ntfs"
                | "ntfs3"
                | "ramfs"
                | "bcachefs"
        )
    })
}

pub(super) fn remember(root: &Path, folder: &Path) -> io::Result<()> {
    let mut file = tempfile::NamedTempFile::new_in(root)?;
    let source = local_path(folder).then_some(folder);
    serde_json::to_writer(file.as_file_mut(), &source)?;
    file.persist(root.join(SOURCE)).map_err(|e| e.error)?;
    Ok(())
}

fn local_in(root: &Path, key: &VerifyingKey) -> io::Result<Vec<Offer>> {
    let Ok(data) = read(&root.join(SOURCE)) else {
        return Ok(vec![]);
    };
    let Some(folder) = serde_json::from_slice::<Option<PathBuf>>(&data)? else {
        return Ok(vec![]);
    };
    if !local_path(&folder) || folder.canonicalize().as_deref().ok() != Some(folder.as_path()) {
        return Ok(vec![]);
    }
    let packages = incoming(&folder, key)?;
    let mut versions = Versions::new();
    for (m, _) in packages {
        versions.insert(m.package, Version::from_kit(m.version));
    }
    offers(root, key, versions)
}

pub fn local() -> io::Result<Vec<Offer>> {
    local_in(&crate::platform::root()?, &crate::platform::release_key()?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::platform::desktop::{tests::sign, INDEX};
    use ed25519_dalek::{Signer, SigningKey};
    use serde_json::json;
    use std::fs;

    #[test]
    fn skip_network_volumes_without_touching_the_folder() {
        let root = "12 4 0:5 / / rw - ext4 /dev/disk rw\n";
        let folder = Path::new("/media/test kit/Packages");
        assert!(on_local_mount(folder, root));
        for extra in [
            r"23 12 0:19 / /media/test\040kit rw - nfs4 files:/share rw",
            r"24 12 0:21 / /media/test\040kit/Packages/hub rw - cifs //shared rw",
        ] {
            assert!(!on_local_mount(folder, &format!("{root}{extra}")));
        }
    }

    #[test]
    fn only_signed_updates_for_this_installation_are_offered() {
        let root = tempfile::tempdir().unwrap();
        let root = root.path().canonicalize().unwrap();
        let kit = root.join("Packages");
        let signing = SigningKey::from_bytes(&[71; 32]);
        let key = signing.verifying_key();
        sign(&kit, &signing, "hub", "0.2.0");
        let (_, receipt) = incoming(&kit, &key).unwrap().pop().unwrap();
        fs::write(root.join(INDEX), json!({"hub":receipt}).to_string()).unwrap();
        remember(&root, &kit).unwrap();
        assert!(local_in(&root, &key).unwrap().is_empty());
        sign(&kit, &signing, "hub", "0.2.0+build.2");
        sign(&kit, &signing, "ovp", "1.0");
        let updates = local_in(&root, &key).unwrap();
        assert_eq!(updates.len(), 1);
        assert_eq!(updates[0].id, "hub");
        assert_eq!(updates[0].latest.build, 2);
        sign(&kit, &SigningKey::from_bytes(&[72; 32]), "hub", "0.2.2");
        assert!(local_in(&root, &key).is_err());
        fs::remove_dir_all(&kit).unwrap();
        assert!(local_in(&root, &key).unwrap().is_empty());

        let channel = if testing_kit() { "testing" } else { "stable" };
        let notice = json!({"format":"neural-desktop-updates-v1","os":OS,"arch":ARCH,"channel":channel,
            "packages":{"hub":{"version":"0.2.0","build":10},"ovp":{"version":"1.0","build":1}}});
        let make_feed = |n: &Value| {
            let manifest = n.to_string();
            let signature = hex::encode(signing.sign(manifest.as_bytes()).to_bytes());
            json!({"format":1,"releases":[{"manifest":manifest,"signature":signature}]})
        };
        let check = |feed| offers(&root, &key, signed_versions(feed, &key).unwrap()).unwrap();
        let updates = check(make_feed(&notice));
        assert_eq!(updates.len(), 1);
        assert_eq!(updates[0].latest.build, 10);
        let mut corrupted = make_feed(&notice);
        corrupted["releases"][0]["manifest"] = json!("tampered");
        assert!(check(corrupted).is_empty());
        for field in ["os", "arch", "channel"] {
            let mut other = notice.clone();
            other[field] = json!("other");
            assert!(check(make_feed(&other)).is_empty());
        }
        let mut older = notice.clone();
        older["packages"]["hub"]["version"] = json!("0.1.99");
        assert!(check(make_feed(&older)).is_empty());
        assert!(signed_versions(
            make_feed(&notice),
            &SigningKey::from_bytes(&[72; 32]).verifying_key()
        )
        .unwrap()
        .is_empty());
        let mut duplicate = make_feed(&notice);
        let copy = duplicate["releases"][0].clone();
        duplicate["releases"].as_array_mut().unwrap().push(copy);
        assert!(signed_versions(duplicate, &key).is_err());
        let mut external = notice.clone();
        external["url"] = json!("https://example.org");
        assert!(signed_versions(make_feed(&external), &key).is_err());
    }
}
