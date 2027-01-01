use crate::wire::invalid;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    fs, io,
    path::{Path, PathBuf},
};
#[derive(Clone, Serialize, Deserialize, Debug, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Build {
    pub role: String,
    pub path: PathBuf,
    pub sha256: String,
    pub version: String,
}
#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Registry {
    pub domain: String,
    pub builds: Vec<Build>,
}
pub fn denied() -> io::Error {
    io::ErrorKind::PermissionDenied.into()
}
pub fn digest(path: &Path) -> io::Result<String> {
    let mut hash = Sha256::new();
    io::copy(&mut fs::File::open(path)?, &mut hash)?;
    Ok(hex::encode(hash.finalize()))
}
pub fn private(path: &Path) -> io::Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::{DirBuilderExt, MetadataExt};
        if !path.exists() {
            fs::DirBuilder::new()
                .recursive(true)
                .mode(0o700)
                .create(path)?
        }
        let m = path.symlink_metadata()?;
        if !m.is_dir() || m.mode() & 0o077 != 0 || m.uid() != unsafe { libc::geteuid() } {
            return Err(denied());
        }
    }
    #[cfg(windows)]
    {
        fs::create_dir_all(path)?;
        if !path.symlink_metadata()?.is_dir() {
            return Err(denied());
        }
    }
    Ok(())
}
/// A separately compiled test kit must never read public installations or secrets.
pub fn testing_kit() -> bool {
    cfg!(any(windows, target_os = "linux")) && option_env!("HUB_DESKTOP_TESTING") == Some("1")
}

/// Independent test signing keys must not share receipts, models or credentials.
pub fn testing_id() -> String {
    let bytes = option_env!("HUB_RELEASE_KEY")
        .unwrap_or_default()
        .as_bytes();
    hex::encode(&Sha256::digest(bytes)[..8])
}

pub fn root() -> io::Result<PathBuf> {
    let mut p = dirs::data_local_dir().ok_or_else(denied)?;
    if cfg!(debug_assertions) {
        p.push("NeuralHub-development");
    } else if testing_kit() {
        p.push(format!("NeuralHub-testing-{}", testing_id()));
    } else {
        p.push("NeuralHub");
    }
    if cfg!(debug_assertions) {
        if let Some(v) = std::env::var_os("NEURAL_HUB_DEV_ROOT") {
            p = PathBuf::from(v);
            if !p.is_absolute() {
                return Err(denied());
            }
        }
    }
    private(&p)?;
    p.canonicalize()
}
pub fn endpoint(root: &Path) -> io::Result<PathBuf> {
    #[cfg(unix)]
    {
        let suffix = hex::encode(Sha256::digest(root.as_os_str().as_encoded_bytes()));
        let p = PathBuf::from(format!(
            "/tmp/nh-{}-{}",
            unsafe { libc::geteuid() },
            &suffix[..16]
        ));
        private(&p)?;
        Ok(p.join("rpc"))
    }
    #[cfg(windows)]
    {
        Ok(format!(
            r"\\.\pipe\NeuralHub-{}",
            hex::encode(Sha256::digest(root.as_os_str().as_encoded_bytes()))
        )
        .into())
    }
}
#[cfg(any(target_os = "linux", windows, test))]
pub mod desktop;
#[cfg(any(target_os = "macos", test))]
mod mac_release;

#[cfg(any(target_os = "macos", test))]
pub const MAC_SHARED_SUITE: &str = "/Applications/Neural Creative Suite";

pub fn release_key() -> io::Result<ed25519_dalek::VerifyingKey> {
    let key =
        hex::decode(option_env!("HUB_RELEASE_KEY").ok_or_else(denied)?).map_err(|_| denied())?;
    ed25519_dalek::VerifyingKey::from_bytes(&key.try_into().map_err(|_| denied())?)
        .map_err(|_| denied())
}

impl Registry {
    pub fn load(root: &Path) -> io::Result<Self> {
        #[cfg(any(target_os = "linux", windows))]
        if !cfg!(debug_assertions) && root.join(desktop::INDEX).try_exists()? {
            return desktop::installed(root, &release_key()?);
        }
        #[cfg(target_os = "macos")]
        if !cfg!(debug_assertions)
            && std::env::current_exe()?
                .canonicalize()?
                .starts_with(MAC_SHARED_SUITE)
        {
            // The executable selects one fixed root. A receipt, environment
            // variable or per-user preference can never redirect a shared app.
            return mac_release::shared(&release_key()?);
        }
        let bytes = fs::read(root.join("enrollment.json"))?;
        if !cfg!(debug_assertions) {
            let verifying = release_key()?;
            let signature = match fs::read(root.join("enrollment.sig")) {
                Ok(bytes) => bytes,
                #[cfg(target_os = "macos")]
                Err(err) if err.kind() == io::ErrorKind::NotFound => {
                    let home = dirs::home_dir().ok_or_else(denied)?.canonicalize()?;
                    return mac_release::load(
                        &bytes,
                        &verifying,
                        &home.join("Applications/Neural Creative Suite"),
                    );
                }
                Err(err) => return Err(err),
            };
            verifying
                .verify_strict(
                    &bytes,
                    &ed25519_dalek::Signature::from_slice(&signature).map_err(|_| denied())?,
                )
                .map_err(|_| denied())?;
        }
        let reg: Self = serde_json::from_value(crate::wire::parse(&bytes)?)?;
        if reg.domain
            != if cfg!(debug_assertions) {
                "development"
            } else {
                "stable"
            }
        {
            return Err(denied());
        }
        Ok(reg)
    }
    pub fn identify(&self, path: &Path) -> io::Result<Build> {
        let build = self
            .builds
            .iter()
            .find(|b| b.path == path)
            .ok_or_else(denied)?;
        if build.path.canonicalize()? != build.path || digest(path)? != build.sha256 {
            return Err(denied());
        }
        Ok(build.clone())
    }
    pub fn launch(&self, role: &str) -> io::Result<()> {
        if !matches!(role, "broker" | "manager") {
            return Err(denied());
        }
        let build = self
            .builds
            .iter()
            .find(|b| b.role == role)
            .ok_or_else(denied)?;
        self.identify(&build.path)?;
        spawn(&build.path)
    }
}

fn spawn(path: &Path) -> io::Result<()> {
    use std::process::{Command, Stdio};
    let mut cmd = Command::new(path);
    cmd.current_dir(path.parent().ok_or_else(invalid)?)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        cmd.process_group(0);
    }
    let mut child = cmd.spawn()?;
    std::thread::spawn(move || {
        let _ = child.wait();
    });
    Ok(())
}
#[cfg(unix)]
pub type Stream = tokio::net::UnixStream;
#[cfg(unix)]
pub async fn connect(p: &Path) -> io::Result<Stream> {
    Stream::connect(p).await
}
#[cfg(unix)]
pub fn peer(stream: &Stream, reg: &Registry) -> io::Result<Build> {
    let cred = stream.peer_cred()?;
    if cred.uid() != unsafe { libc::geteuid() } {
        return Err(denied());
    }
    let pid = cred.pid().ok_or_else(denied)?;
    #[cfg(target_os = "linux")]
    {
        let proc = PathBuf::from(format!("/proc/{pid}/exe"));
        let path = fs::read_link(&proc)?;
        let build = reg.identify(&path)?;
        if digest(&proc)? != build.sha256 {
            return Err(denied());
        }
        Ok(build)
    }
    #[cfg(target_os = "macos")]
    {
        use std::os::{fd::AsRawFd, unix::ffi::OsStrExt};
        let mut token = [0u32; 8];
        let mut size = 32;
        // LOCAL_PEERTOKEN binds the peer to its process generation as well as PID.
        let rc = unsafe {
            libc::getsockopt(
                stream.as_raw_fd(),
                libc::SOL_LOCAL,
                6,
                token.as_mut_ptr().cast(),
                &mut size,
            )
        };
        if rc != 0 || size != 32 || token[5] != pid as u32 || token[1] != cred.uid() {
            return Err(denied());
        }
        let mut path = [0u8; 4096];
        let n = unsafe { libc::proc_pidpath(pid, path.as_mut_ptr().cast(), 4096) };
        if n <= 0 {
            return Err(denied());
        }
        let path = Path::new(std::ffi::OsStr::from_bytes(&path[..n as usize]));
        let build = reg.identify(path)?;
        if !cfg!(debug_assertions) {
            verify_signed(token, &build)?
        }
        Ok(build)
    }
}
#[cfg(target_os = "macos")]
fn verify_signed(token: [u32; 8], build: &Build) -> io::Result<()> {
    use std::ffi::c_void;
    type Obj = *const c_void;
    #[link(name = "Security", kind = "framework")]
    unsafe extern "C" {
        static kSecGuestAttributeAudit: Obj;
        fn SecCodeCopyGuestWithAttributes(host: Obj, attrs: Obj, flags: u32, out: *mut Obj) -> i32;
        fn SecRequirementCreateWithString(text: Obj, flags: u32, out: *mut Obj) -> i32;
        fn SecCodeCheckValidity(code: Obj, flags: u32, requirement: Obj) -> i32;
    }
    #[link(name = "CoreFoundation", kind = "framework")]
    unsafe extern "C" {
        fn CFDataCreate(a: Obj, bytes: *const u8, len: isize) -> Obj;
        fn CFDictionaryCreate(
            a: Obj,
            keys: *const Obj,
            values: *const Obj,
            n: isize,
            k: Obj,
            v: Obj,
        ) -> Obj;
        fn CFStringCreateWithBytes(
            a: Obj,
            bytes: *const u8,
            len: isize,
            encoding: u32,
            ext: u8,
        ) -> Obj;
        fn CFRelease(x: Obj);
    }
    let team = option_env!("HUB_APPLE_TEAM").ok_or_else(denied)?;
    let identifier = build.version.split_once('@').ok_or_else(denied)?.1;
    if !identifier
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || ".-".contains(c))
    {
        return Err(denied());
    }
    let rule = format!(
        r#"anchor apple generic and certificate leaf[subject.OU] = "{team}" and identifier "{identifier}""#
    );
    let null = std::ptr::null();
    // Keep all CF arguments alive until validation of the audit-token guest finishes.
    unsafe {
        let data = CFDataCreate(null, token.as_ptr().cast(), 32);
        let dict = CFDictionaryCreate(
            null,
            &raw const kSecGuestAttributeAudit,
            &data,
            1,
            null,
            null,
        );
        let text = CFStringCreateWithBytes(null, rule.as_ptr(), rule.len() as isize, 0x08000100, 0);
        let (mut code, mut req) = (null, null);
        let ok = !dict.is_null()
            && !text.is_null()
            && SecCodeCopyGuestWithAttributes(null, dict, 0, &mut code) == 0
            && SecRequirementCreateWithString(text, 0, &mut req) == 0
            && SecCodeCheckValidity(code, 0, req) == 0;
        for o in [req, code, text, dict, data] {
            if !o.is_null() {
                CFRelease(o)
            }
        }
        if !ok {
            return Err(denied());
        }
    }
    Ok(())
}
#[cfg(windows)]
mod windows;
#[cfg(windows)]
pub use windows::*;
