//! No shell, imported launch strings, workspace discovery, credential environment,
//! inherited working directory, package downloads or background restarts.
use super::*;
#[cfg(any(unix, windows))]
use net::{INVALID, LIMIT, TOO_LARGE};
const BAD: Error = Error("UNTRUSTED_PROGRAM");

#[derive(Clone)]
pub(super) struct Program {
    pub path: String,
    pub args: Vec<String>,
    pub digest: String,
}
impl Program {
    pub fn parse(v: &Value) -> Result<Self> {
        let path = v["path"].as_str().filter(|x| x.len() <= 4096).ok_or(BAD)?;
        let args = v["args"].as_array().filter(|a| a.len() <= 16).ok_or(BAD)?;
        let mut program = Program {
            path: path.into(),
            args: Vec::with_capacity(args.len()),
            digest: v["digest"].as_str().unwrap_or("").to_owned(),
        };
        if program.path.is_empty() || program.path.chars().any(char::is_control) {
            return Err(BAD);
        }
        for s in args {
            let a = s.as_str().ok_or(BAD)?;
            let b = a.to_ascii_lowercase();
            if a.is_empty()
                || a.len() > 128
                || !a
                    .bytes()
                    .all(|x| x.is_ascii_alphanumeric() || b"-_.,/+=".contains(&x))
                || [
                    "key",
                    "secret",
                    "password",
                    "token",
                    "bearer",
                    "auth",
                    "cookie",
                    "credential",
                    "env-file",
                    "--eval",
                    "--exec",
                    "--script",
                    "--command",
                    "--require",
                    "--import",
                    "--studio-mac-voices-mcp",
                ]
                .iter()
                .any(|k| b.contains(k))
                || matches!(a, "-c" | "-e" | "-r" | "-y" | "install" | "exec" | "run")
            {
                return Err(Error("UNSAFE_ARGUMENT"));
            }
            program.args.push(a.to_owned());
        }
        Ok(program)
    }
}

#[cfg(windows)]
mod win;

#[cfg(any(unix, windows))]
mod native {
    #[cfg(windows)]
    use super::win::{resolved, Child};
    use super::*;
    use bytes::BytesMut;
    use rmcp::transport::async_rw::JsonRpcMessageCodec;
    use serde_json::value::RawValue;
    use sha2::{Digest, Sha256};
    #[cfg(unix)]
    use std::{
        fs,
        os::unix::fs::{OpenOptionsExt, PermissionsExt},
        process::Stdio,
    };
    use std::{
        io::Read,
        path::{Path, PathBuf},
    };
    #[cfg(unix)]
    use tokio::process::{Child, Command};
    use tokio::{
        io::{AsyncReadExt, AsyncWriteExt},
        process::{ChildStdin, ChildStdout},
    };
    use tokio_util::codec::{Decoder, Encoder};

    #[cfg(unix)]
    fn resolved(text: &str) -> Result<PathBuf> {
        let path = Path::new(text);
        if !path.is_absolute() {
            return Err(BAD);
        }
        let p = path.canonicalize().map_err(|_| BAD)?;
        if ["/bin", "/sbin", "/usr/bin", "/usr/sbin", "/System"]
            .iter()
            .any(|s| p.starts_with(s))
        {
            return Err(BAD);
        }
        check_name(&p)?;
        Ok(p)
    }
    pub(super) fn check_name(p: &Path) -> Result<()> {
        let name = p
            .file_name()
            .and_then(|s| s.to_str())
            .ok_or(BAD)?
            .to_ascii_lowercase();
        #[cfg(windows)]
        let name = name.strip_suffix(".exe").ok_or(BAD)?.to_owned();
        if [
            "sh",
            "zsh",
            "bash",
            "fish",
            "dash",
            "node",
            "npx",
            "npm",
            "pnpm",
            "yarn",
            "deno",
            "bun",
            "bunx",
            "ruby",
            "perl",
            "uv",
            "uvx",
            "pip",
            "pipx",
            "cargo",
            "java",
            "env",
            "osascript",
            "open",
            "sudo",
            "ssh",
            "lua",
            "cmd",
            "powershell",
            "pwsh",
            "wscript",
            "cscript",
            "mshta",
            "rundll32",
            "regsvr32",
            "msiexec",
            "wmic",
            "wsl",
            "dotnet",
            "py",
            "javaw",
            "msbuild",
            "explorer",
            "conhost",
            "reg",
            "schtasks",
            "installutil",
            "winget",
            "busybox",
        ]
        .contains(&name.as_str())
            || name.starts_with("python")
        {
            return Err(BAD);
        }
        Ok(())
    }
    // Hash a regular user-selected executable. Reject scripts and world-writable files.
    fn digest(p: &Path) -> Result<String> {
        #[cfg(unix)]
        let mut f = fs::OpenOptions::new()
            .read(true)
            .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
            .open(p)
            .map_err(|_| BAD)?;
        #[cfg(windows)]
        let mut f = win::open_file(p)?;
        let m = f.metadata().map_err(|_| BAD)?;
        #[cfg(unix)]
        let mode = m.permissions().mode();
        const MAX: u64 = 512 * 1024 * 1024;
        if !m.is_file() || m.len() > MAX {
            return Err(BAD);
        }
        #[cfg(unix)]
        if mode & 0o111 == 0 || mode & 0o6002 != 0 {
            return Err(BAD);
        }
        let mut first = [0; 4];
        f.read_exact(&mut first).map_err(|_| BAD)?;
        #[cfg(windows)]
        if !first.starts_with(b"MZ") {
            return Err(BAD);
        }
        #[cfg(unix)]
        if !matches!(
            u32::from_be_bytes(first),
            0xcffaedfe | 0xfeedfacf | 0xcafebabe | 0xcafebabf | 0x7f454c46
        ) {
            return Err(BAD);
        }
        let mut h = Sha256::new();
        h.update(first);
        let size = std::io::copy(&mut f.take(MAX), &mut h).map_err(|_| BAD)?;
        if size + 4 != m.len() {
            return Err(BAD);
        }
        Ok(hex::encode(h.finalize()))
    }

    pub fn inspect(p: Program) -> Result<Value> {
        let path = resolved(&p.path)?;
        let hash = digest(&path)?;
        Ok(json!({"path":path.to_str().ok_or(BAD)?,"args":p.args,"digest":hash}))
    }

    pub struct Local {
        #[cfg(unix)]
        child: Child,
        #[cfg(windows)]
        _child: Child,
        stdin: ChildStdin,
        stdout: ChildStdout,
        buffer: BytesMut,
        decoder: JsonRpcMessageCodec<Box<RawValue>>,
        total: usize,
        abandoned: Option<String>,
        #[cfg(unix)]
        _dir: tempfile::TempDir,
    }
    #[cfg(unix)]
    impl Drop for Local {
        fn drop(&mut self) {
            // The child is never reaped before its group is torn down. Never target
            // the manager's own process group, even after a failed launch.
            if let Some(pid) = self.child.id().filter(|n| *n > 1 && *n <= i32::MAX as u32) {
                unsafe {
                    libc::kill(-(pid as i32), libc::SIGKILL);
                }
                let _ = self.child.start_kill();
            }
        }
    }
    fn stage(p: &Program) -> Result<(tempfile::TempDir, PathBuf)> {
        let path = resolved(&p.path)?;
        if path.to_str() != Some(p.path.as_str()) || digest(&path)? != p.digest {
            return Err(Error("PROGRAM_CHANGED"));
        }
        // Execute the bytes approved in the review even if the source is replaced.
        let dir = tempfile::Builder::new()
            .prefix("neuralhub-local-")
            .tempdir()?;
        #[cfg(unix)]
        fs::set_permissions(dir.path(), fs::Permissions::from_mode(0o700))?;
        let executable = dir.path().join(path.file_name().ok_or(BAD)?);
        #[cfg(unix)]
        fs::copy(path, &executable).map_err(|_| BAD)?;
        #[cfg(windows)]
        win::copy(&path, &executable)?;
        if digest(&executable)? != p.digest {
            return Err(Error("PROGRAM_CHANGED"));
        }
        #[cfg(unix)]
        fs::set_permissions(&executable, fs::Permissions::from_mode(0o500))?;
        Ok((dir, executable))
    }
    impl Local {
        pub async fn launch(p: Program, policy: &Policy) -> Result<Self> {
            let args = p.args.clone();
            let (dir, path) = tokio::task::spawn_blocking(move || stage(&p))
                .await
                .map_err(|_| BAD)??;
            policy.check()?;
            #[cfg(unix)]
            let (child, stdin, stdout) = {
                let mut cmd = Command::new(path);
                cmd.args(args)
                    .env_clear()
                    .env("PATH", "/usr/bin:/bin")
                    .env("HOME", dir.path())
                    .env("TMPDIR", dir.path())
                    .current_dir(dir.path())
                    .stdin(Stdio::piped())
                    .stdout(Stdio::piped())
                    .stderr(Stdio::null())
                    .process_group(0)
                    .kill_on_drop(true);
                // Only async-signal-safe calls are permitted between fork and exec.
                unsafe {
                    cmd.pre_exec(|| {
                        let limit = libc::rlimit {
                            rlim_cur: 0,
                            rlim_max: 0,
                        };
                        if libc::setrlimit(libc::RLIMIT_CORE, &limit) != 0 {
                            return Err(std::io::Error::last_os_error());
                        }
                        let limit = libc::rlimit {
                            rlim_cur: 30,
                            rlim_max: 30,
                        };
                        if libc::setrlimit(libc::RLIMIT_CPU, &limit) != 0 {
                            return Err(std::io::Error::last_os_error());
                        }
                        Ok(())
                    });
                }
                let mut child = cmd.spawn().map_err(|_| Error("PROGRAM_FAILED"))?;
                let stdin = child.stdin.take().ok_or(BAD)?;
                let stdout = child.stdout.take().ok_or(BAD)?;
                (child, stdin, stdout)
            };
            #[cfg(windows)]
            let (child, stdin, stdout) = win::launch(dir, &path, &args)?;
            Ok(Self {
                #[cfg(unix)]
                child,
                #[cfg(windows)]
                _child: child,
                stdin,
                stdout,
                buffer: BytesMut::new(),
                decoder: JsonRpcMessageCodec::new_with_max_length(LIMIT),
                total: 0,
                abandoned: None,
                #[cfg(unix)]
                _dir: dir,
            })
        }
        pub fn abandon(&mut self, body: &Value) {
            self.abandoned = body["id"].as_str().map(str::to_owned);
        }
        pub async fn send(&mut self, body: &Value) -> Result<Value> {
            let limit = if body["method"] == "tools/call" {
                self.decoder = JsonRpcMessageCodec::new_with_max_length(32 << 20);
                self.total + (32 << 20)
            } else {
                LIMIT
            };
            let mut out = BytesMut::new();
            JsonRpcMessageCodec::new()
                .encode(body, &mut out)
                .map_err(|_| INVALID)?;
            self.stdin
                .write_all(&out)
                .await
                .map_err(|_| Error("PROGRAM_FAILED"))?;
            if body.get("id").is_none() {
                return Ok(Value::Null);
            }
            loop {
                if let Some(raw) = self.decoder.decode(&mut self.buffer).map_err(|_| INVALID)? {
                    let v = hub_client::wire::parse(raw.get().as_bytes()).map_err(|_| INVALID)?;
                    if notification(&v)? {
                        continue;
                    }
                    if self.abandoned.as_ref().is_some_and(|id| v["id"] == *id) {
                        self.abandoned = None;
                        continue;
                    }
                    return Ok(v);
                }
                let mut buf = [0; 16384];
                let n = self.stdout.read(&mut buf).await.map_err(|_| INVALID)?;
                if n == 0 {
                    return Err(Error("PROGRAM_FAILED"));
                }
                self.total += n;
                if self.total > limit {
                    return Err(TOO_LARGE);
                }
                self.buffer.extend_from_slice(&buf[..n]);
            }
        }
    }
}
#[cfg(not(any(unix, windows)))]
mod native {
    use super::*;
    pub struct Local;
    pub fn inspect(_: Program) -> Result<Value> {
        Err(Error("FEATURE_UNAVAILABLE"))
    }
    impl Local {
        pub async fn launch(_: Program, _: &Policy) -> Result<Self> {
            Err(Error("FEATURE_UNAVAILABLE"))
        }
        pub fn abandon(&mut self, _: &Value) {}
        pub async fn send(&mut self, _: &Value) -> Result<Value> {
            Err(Error("FEATURE_UNAVAILABLE"))
        }
    }
}
pub(super) use native::{inspect, Local};
