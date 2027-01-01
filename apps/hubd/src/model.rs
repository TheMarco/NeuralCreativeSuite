// Adapted from OVP Studio's local helper (GPL-3.0-or-later).
//! One explicitly installed, local-only model. Neither a project nor a prompt
//! can specify a URL, executable, destination or model file.
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc, Mutex, OnceLock,
};
use std::time::{Duration, Instant};

const MANIFEST: &str = include_str!("../../../licenses/help/model.json");
const LICENSE: &str = include_str!("../../../licenses/help/LFM-Open-License-v1.0.txt");
const PART: &str = "LFM3-1.7B-Q4_K_M.gguf.part";
const TERMS_FILE: &str = "LFM-Open-License-v1.0.txt";
const UNAVAILABLE: &str =
    "Local answers are unavailable in this build. You can still search the manual.";
pub(crate) const INVALID: &str =
    "The local model or its license failed verification. Remove the model and install it again.";
pub(crate) const BUSY: &str = "Neural Hub is busy. Wait for it to finish or cancel first.";
pub(crate) const CANCELLED: &str = "Cancelled.";
pub(crate) const LOCAL_ERROR: &str =
    "Hub could not access the local help folder. Check permissions and free space.";
const MODEL_ERROR: &str =
    "The local model could not finish. The relevant manual sections are still available.";

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Manifest {
    name: String,
    file: String,
    url: String,
    bytes: u64,
    pub sha256: String,
    license: String,
    licensor: String,
    terms: String,
    pub license_sha256: String,
    summary: String,
}

pub fn manifest() -> &'static Manifest {
    static SPEC: OnceLock<Manifest> = OnceLock::new();
    SPEC.get_or_init(|| serde_json::from_str(MANIFEST).expect("checked Neural Hub model manifest"))
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ModelInfo {
    pub model: &'static Manifest,
    pub license_text: &'static str,
    pub status: Status,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    pub installed: bool,
    pub incomplete: bool,
    pub unavailable: Option<&'static str>,
    pub work: Option<Progress>,
}

#[derive(Copy, Clone, Serialize)]
pub struct Progress {
    pub stage: &'static str,
    bytes: u64,
}

struct Job {
    stop: Arc<AtomicBool>,
    progress: Mutex<Progress>,
}

impl Job {
    fn report(&self, stage: &'static str, bytes: u64) -> Result<(), String> {
        *self.progress.lock().unwrap() = Progress { stage, bytes };
        if self.stop.load(Ordering::Relaxed) {
            return Err(CANCELLED.into());
        }
        Ok(())
    }
}

pub struct Runtime {
    root: PathBuf,
    helper: PathBuf,
    expected: Option<String>,
    legacy: Option<PathBuf>,
    current: Mutex<Option<Arc<Job>>>,
}

impl Runtime {
    pub fn new(root: &Path, registry: &hub_client::platform::Registry) -> Self {
        let helper = std::env::current_exe()
            .and_then(|p| p.canonicalize())
            .ok()
            .map(|p| p.with_file_name(format!("neural-help-model{}", std::env::consts::EXE_SUFFIX)))
            .unwrap_or_default();
        let expected = registry
            .builds
            .iter()
            .find(|b| b.role == "help-runtime" && b.path == helper)
            .map(|b| b.sha256.clone());
        let legacy = dirs::data_local_dir().map(|base| {
            base.join("OVP Studio")
                .join("Ask Studio")
                .join("LFM3-1.7B-Q4_K_M")
        });
        Self {
            root: root.join("Help"),
            helper,
            expected,
            legacy,
            current: Mutex::new(None),
        }
    }

    pub fn accepts(&self, selection: &neural_help::Selection) -> bool {
        self.folder()
            .join(&manifest().file)
            .to_str()
            .is_some_and(|p| selection.fits(p.len()))
    }

    pub fn legacy_available(&self) -> bool {
        self.legacy
            .as_deref()
            .is_some_and(|dir| !dir.is_symlink() && installed(dir))
    }
}

fn installed(dir: &Path) -> bool {
    let spec = manifest();
    dir.symlink_metadata().is_ok_and(|m| m.is_dir())
        && dir
            .join(&spec.file)
            .symlink_metadata()
            .is_ok_and(|m| m.is_file() && m.len() == spec.bytes)
        && matches_file(&dir.join(TERMS_FILE), LICENSE)
        && matches_file(&dir.join("model.json"), MANIFEST)
}

fn supported_cpu() -> bool {
    #[cfg(target_arch = "x86_64")]
    {
        std::is_x86_feature_detected!("avx2")
            && std::is_x86_feature_detected!("avx")
            && std::is_x86_feature_detected!("sse4.2")
            && std::is_x86_feature_detected!("fma")
            && std::is_x86_feature_detected!("f16c")
    }
    #[cfg(not(target_arch = "x86_64"))]
    {
        true
    }
}

impl Runtime {
    fn folder(&self) -> PathBuf {
        self.root.join(&manifest().sha256)
    }

    fn unavailable(&self) -> Option<&'static str> {
        if !supported_cpu() {
            Some("The local model needs an AVX2 processor with SSE4.2, AVX, FMA and F16C.")
        } else if self.expected.is_none()
            || !self.helper.is_file()
            || self.helper.is_symlink()
            || self.root.is_symlink()
        {
            Some(UNAVAILABLE)
        } else {
            None
        }
    }

    pub fn status(&self) -> Status {
        let work = self
            .current
            .lock()
            .unwrap()
            .as_ref()
            .map(|job| *job.progress.lock().unwrap());
        let dir = self.folder();
        let installed = !self.root.is_symlink() && installed(&dir);
        Status {
            installed,
            incomplete: !self.root.is_symlink()
                && !dir.is_symlink()
                && (dir.join(PART).exists()
                    || (!installed
                        && [TERMS_FILE, "model.json", &manifest().file]
                            .iter()
                            .any(|file| dir.join(file).symlink_metadata().is_ok()))),
            unavailable: self.unavailable(),
            work,
        }
    }

    pub fn info(&self) -> ModelInfo {
        ModelInfo {
            model: manifest(),
            license_text: LICENSE,
            status: self.status(),
        }
    }

    fn run<T>(
        &self,
        stage: &'static str,
        stop: Arc<AtomicBool>,
        action: impl FnOnce(&Job) -> Result<T, String>,
    ) -> Result<T, String> {
        let job = Arc::new(Job {
            stop,
            progress: Mutex::new(Progress { stage, bytes: 0 }),
        });
        {
            let mut current = self.current.lock().unwrap();
            if current.is_some() {
                return Err(BUSY.into());
            }
            *current = Some(Arc::clone(&job));
        }
        let result = (|| {
            job.report(stage, 0)?;
            hub_client::platform::private(&self.root).map_err(|_| LOCAL_ERROR)?;
            if self.root.join("help.lock").is_symlink() {
                return Err(LOCAL_ERROR.into());
            }
            let lock = File::options()
                .create(true)
                .truncate(false)
                .read(true)
                .write(true)
                .open(self.root.join("help.lock"))
                .map_err(|_| LOCAL_ERROR)?;
            lock.try_lock().map_err(|_| BUSY)?;
            let result = action(&job);
            // Another thread may have forked a decoder while we held the
            // descriptor. Release the lock explicitly before the next request.
            let _ = lock.unlock();
            result
        })();
        *self.current.lock().unwrap() = None;
        result
    }

    /// The UI passes back the digest displayed with the complete license only
    /// after explicit consent. A different revision cannot silently reuse it.
    pub fn install(
        &self,
        accepted_license_sha256: &str,
        copy_studio: bool,
        stop: Arc<AtomicBool>,
    ) -> Result<(), String> {
        let spec = manifest();
        if accepted_license_sha256 != spec.license_sha256
            || hex::encode(Sha256::digest(LICENSE)) != spec.license_sha256
        {
            return Err("Read and accept the current Liquid AI model license first.".into());
        }
        if let Some(reason) = self.unavailable() {
            return Err(reason.into());
        }
        self.run(if copy_studio { "copy" } else { "download" }, stop, |job| {
            let dir = self.folder();
            if dir.is_symlink() {
                return Err(LOCAL_ERROR.into());
            }
            let final_file = dir.join(&spec.file);
            if final_file.is_symlink() || final_file.try_exists().map_err(|_| LOCAL_ERROR)? {
                return Err("Remove the existing model before installing another copy.".into());
            }
            fs::create_dir_all(&dir).map_err(|_| LOCAL_ERROR)?;
            clear_partial(&dir)?;
            let path = dir.join(PART);
            let result = (|| {
                if copy_studio {
                    if !self.legacy_available() {
                        return Err(INVALID.into());
                    }
                    let origin = self.legacy.as_ref().ok_or(INVALID)?.join(&spec.file);
                    let mut src = File::open(origin)
                        .map_err(|_| INVALID)?
                        .take(spec.bytes + 1);
                    let mut out = File::create_new(&path).map_err(|_| LOCAL_ERROR)?;
                    let mut buf = vec![0; 1 << 20];
                    let mut bytes = 0;
                    loop {
                        job.report("copy", bytes)?;
                        let n = src.read(&mut buf).map_err(|_| INVALID)?;
                        if n == 0 {
                            break;
                        }
                        out.write_all(&buf[..n]).map_err(|_| LOCAL_ERROR)?;
                        bytes += n as u64;
                    }
                    out.sync_all().map_err(|_| LOCAL_ERROR)?;
                } else {
                    download(job, &path, spec)?;
                }
                verify(job, &path, spec.bytes, &spec.sha256)?;
                for (file, data) in [(TERMS_FILE, LICENSE), ("model.json", MANIFEST)] {
                    File::create_new(dir.join(file))
                        .and_then(|mut f| f.write_all(data.as_bytes()))
                        .map_err(|_| LOCAL_ERROR)?;
                }
                job.report("verify", spec.bytes)?;
                fs::rename(&path, final_file).map_err(|_| LOCAL_ERROR.to_string())
            })();
            if result.is_err() {
                clear_partial(&dir)?;
            }
            result
        })
    }

    /// Keep user-created files and metadata, including Finder's .DS_Store.
    pub fn remove(&self) -> Result<(), String> {
        self.run("remove", Arc::default(), |_| {
            let dir = self.folder();
            if dir.is_symlink() {
                return Err(LOCAL_ERROR.into());
            }
            remove_if_present(&dir.join(&manifest().file))?;
            clear_partial(&dir)?;
            match fs::remove_dir(dir) {
                Ok(()) => Ok(()),
                Err(e)
                    if matches!(
                        e.kind(),
                        std::io::ErrorKind::NotFound | std::io::ErrorKind::DirectoryNotEmpty
                    ) =>
                {
                    Ok(())
                }
                Err(_) => Err(LOCAL_ERROR.into()),
            }
        })
    }

    pub(crate) fn complete(
        &self,
        selection: &neural_help::Selection,
        stop: Arc<AtomicBool>,
    ) -> Result<usize, String> {
        let last = char::from(b'A' + selection.count() as u8 - 1);
        if let Some(reason) = self.unavailable() {
            return Err(reason.into());
        }
        self.run("verify", stop, |job| {
            let spec = manifest();
            let dir = self.folder();
            let path = dir.join(&spec.file);
            if dir.is_symlink()
                || !matches_file(&dir.join(TERMS_FILE), LICENSE)
                || !matches_file(&dir.join("model.json"), MANIFEST)
            {
                return Err(INVALID.into());
            }
            verify(job, &path, spec.bytes, &spec.sha256)?;
            let path = path.to_str().ok_or(LOCAL_ERROR)?;
            if !selection.fits(path.len()) {
                return Err(MODEL_ERROR.into());
            }
            let checked = hub_client::platform::digest(&self.helper).map_err(|_| UNAVAILABLE)?;
            if self.expected.as_ref() != Some(&checked) || self.helper.is_symlink() {
                return Err(UNAVAILABLE.into());
            }
            job.report("answer", 0)?;
            let prompt = format!("{path}\0{}\0{}", neural_help::SYSTEM, selection.prompt());
            let label = infer(job, &self.helper, prompt, last)?;
            selection.decode(&label).ok_or_else(|| MODEL_ERROR.into())
        })
    }
}

fn remove_if_present(path: &Path) -> Result<(), String> {
    match fs::remove_file(path) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(_) => Err(LOCAL_ERROR.into()),
    }
}

fn clear_partial(dir: &Path) -> Result<(), String> {
    for name in [PART, TERMS_FILE, "model.json"] {
        remove_if_present(&dir.join(name))?;
    }
    Ok(())
}

fn matches_file(path: &Path, expected: &str) -> bool {
    fs::symlink_metadata(path).is_ok_and(|m| m.is_file() && m.len() == expected.len() as u64)
        && fs::read(path).is_ok_and(|data| data == expected.as_bytes())
}

fn verify(job: &Job, path: &Path, size: u64, hash: &str) -> Result<(), String> {
    let meta = fs::symlink_metadata(path).map_err(|_| INVALID)?;
    if !meta.is_file() || meta.len() != size {
        return Err(INVALID.into());
    }
    let mut file = File::open(path).map_err(|_| INVALID)?.take(size + 1);
    let mut digest = Sha256::new();
    let mut buf = vec![0; 1024 * 1024];
    let mut count = 0;
    job.report("verify", 0)?;
    loop {
        let n = file.read(&mut buf).map_err(|_| INVALID)?;
        if n == 0 {
            break;
        }
        digest.update(&buf[..n]);
        count += n as u64;
        job.report("verify", count)?;
    }
    if count != size || hex::encode(digest.finalize()) != hash {
        return Err(INVALID.into());
    }
    Ok(())
}

fn command(path: &Path) -> Command {
    let mut cmd = Command::new(path);
    cmd.stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x08000000); // CREATE_NO_WINDOW
    }
    cmd
}

// Reap children on every exit path, including cancellation or a lost pipe.
fn wait(
    job: &Job,
    child: &mut std::process::Child,
    timeout: Option<Duration>,
    error: &str,
) -> Result<(), String> {
    let start = Instant::now();
    let result = loop {
        if job.stop.load(Ordering::Relaxed) {
            break Err(CANCELLED.into());
        }
        if timeout.is_some_and(|deadline| start.elapsed() >= deadline) {
            break Err(error.into());
        }
        match child.try_wait() {
            Ok(Some(status)) if status.success() => return Ok(()),
            Ok(Some(_)) => return Err(error.into()),
            Err(_) => break Err(error.into()),
            Ok(None) => {}
        }
        std::thread::sleep(Duration::from_millis(75));
    };
    let _ = child.kill();
    let _ = child.wait();
    result
}

fn download(job: &Job, path: &Path, spec: &Manifest) -> Result<(), String> {
    const FAILED: &str = "Download failed. Check your connection and free space, then retry.";
    #[cfg(windows)]
    let curl =
        PathBuf::from(std::env::var_os("SystemRoot").ok_or(FAILED)?).join("System32/curl.exe");
    #[cfg(not(windows))]
    let curl = PathBuf::from("/usr/bin/curl");
    job.report("download", 0)?;
    // Ignore user curl configuration. Only the pinned public URL is sent.
    let mut file = File::create_new(path).map_err(|_| LOCAL_ERROR)?;
    let mut child = command(&curl)
        .args([
            "-q",
            "--fail",
            "--silent",
            "--location",
            "--max-redirs",
            "6",
            "--proto",
            "=https",
            "--proto-redir",
            "=https",
            "--connect-timeout",
            "20",
            "--speed-limit",
            "1024",
            "--speed-time",
            "90",
            "--max-filesize",
            &spec.bytes.to_string(),
        ])
        .stdout(Stdio::piped())
        .arg(&spec.url)
        .spawn()
        .map_err(|_| "The system curl downloader is unavailable.")?;
    // Only Hub writes the single recoverable .part file. If Hub exits
    // unexpectedly the pipe closes. An orphan cannot keep writing to disk.
    let mut output = child.stdout.take().unwrap();
    std::thread::scope(|scope| {
        let writer = scope.spawn(move || -> Result<(), String> {
            let mut buf = vec![0; 128 * 1024];
            let mut count = 0;
            loop {
                let n = output.read(&mut buf).map_err(|_| FAILED)?;
                if n == 0 {
                    break;
                }
                count += n as u64;
                if count > spec.bytes {
                    return Err(INVALID.into());
                }
                file.write_all(&buf[..n]).map_err(|_| LOCAL_ERROR)?;
                job.report("download", count)?;
            }
            file.sync_all().map_err(|_| LOCAL_ERROR.into())
        });
        // curl's connect and low-speed timeouts bound stalls without a
        // deadline that would reject healthy transfers over a slow link.
        wait(job, &mut child, None, FAILED)?;
        writer.join().map_err(|_| FAILED)?
    })
}

fn infer(job: &Job, helper: &Path, prompt: String, last: char) -> Result<String, String> {
    let mut child = command(helper)
        .arg(last.to_string())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .current_dir(helper.parent().ok_or(UNAVAILABLE)?)
        .spawn()
        .map_err(|_| UNAVAILABLE)?;
    let mut input = child.stdin.take().unwrap();
    let output = child.stdout.take().unwrap();
    let bytes = std::thread::scope(|scope| {
        let io = scope.spawn(move || {
            input.write_all(prompt.as_bytes())?;
            drop(input);
            let mut response = Vec::new();
            output.take(4097).read_to_end(&mut response)?;
            Ok::<_, std::io::Error>(response)
        });
        wait(job, &mut child, Some(Duration::from_secs(75)), MODEL_ERROR)?;
        io.join()
            .map_err(|_| MODEL_ERROR)?
            .map_err(|_| MODEL_ERROR.to_owned())
    })?;
    job.report("answer", 0)?;
    if bytes.len() > 4096 {
        return Err(MODEL_ERROR.into());
    }
    String::from_utf8(bytes).map_err(|_| MODEL_ERROR.into())
}

#[cfg(test)]
mod tests;

#[cfg(test)]
impl Runtime {
    /// An isolated legacy installation, with the same bytes and sidecars that
    /// Studio writes. No real user directory or downloaded model is touched.
    pub(crate) fn fixture(root: &Path, licensed: bool) -> Self {
        let helper = if licensed {
            PathBuf::from(std::env::var_os("HUB_TEST_HELPER").expect("set HUB_TEST_HELPER"))
        } else {
            std::env::current_exe().unwrap()
        };
        let legacy = root.join("old-studio");
        fs::create_dir_all(&legacy).unwrap();
        let r = Runtime {
            root: root.join("help"),
            expected: Some(hub_client::platform::digest(&helper).unwrap()),
            helper,
            legacy: Some(legacy.clone()),
            current: Mutex::default(),
        };
        let dir = if licensed { legacy } else { r.folder() };
        hub_client::platform::private(&r.root).unwrap();
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join(&manifest().file);
        if licensed {
            let original =
                PathBuf::from(std::env::var_os("HUB_TEST_GGUF").expect("set HUB_TEST_GGUF"));
            if fs::hard_link(&original, &path).is_err() {
                fs::copy(&original, &path).unwrap();
            }
        } else {
            // Size alone must never authorize inference. Non-licensed tests
            // use only a sparse file and keep the worker paused.
            File::create_new(&path)
                .unwrap()
                .set_len(manifest().bytes)
                .unwrap();
        }
        fs::write(dir.join(TERMS_FILE), LICENSE).unwrap();
        fs::write(dir.join("model.json"), MANIFEST).unwrap();
        r
    }
}
