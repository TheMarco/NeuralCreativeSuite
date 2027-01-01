//! The manager can approve a standalone, local executable. Never pass the
//! selected path to a shell or run from a user's project or downloads folder.
use super::{native, Error, Result, BAD};
use std::{
    ffi::OsString,
    fs::{self, File},
    io::Read,
    os::windows::{
        ffi::OsStringExt,
        fs::{MetadataExt, OpenOptionsExt},
        io::{AsRawHandle, FromRawHandle, OwnedHandle},
        process::{ChildExt, CommandExt},
    },
    path::{Component, Path, PathBuf, Prefix},
    process::{Command, Stdio},
};
use tokio::process::{ChildStdin, ChildStdout};
use windows_sys::Win32::{
    Storage::FileSystem::{
        GetDriveTypeW, FILE_ATTRIBUTE_REPARSE_POINT, FILE_FLAG_OPEN_REPARSE_POINT, FILE_SHARE_READ,
    },
    System::{
        JobObjects::*,
        SystemInformation::GetWindowsDirectoryW,
        Threading::{ResumeThread, CREATE_NO_WINDOW, CREATE_SUSPENDED},
        WindowsProgramming::DRIVE_FIXED,
    },
};

fn windows_dir() -> Result<PathBuf> {
    let mut buffer = [0; 32768];
    let len = unsafe { GetWindowsDirectoryW(buffer.as_mut_ptr(), buffer.len() as u32) } as usize;
    if len == 0 || len >= buffer.len() {
        return Err(BAD);
    }
    Ok(PathBuf::from(OsString::from_wide(&buffer[..len])))
}

pub(super) fn resolved(text: &str) -> Result<PathBuf> {
    let original = Path::new(text);
    let Some(Component::Prefix(prefix)) = original.components().next() else {
        return Err(BAD);
    };
    let Prefix::Disk(drive) = prefix.kind() else {
        return Err(BAD);
    };
    let root = [drive as u16, 58, 92, 0];
    if !original.is_absolute()
        || text[2..].contains(':')
        || original.components().any(|c| c == Component::ParentDir)
        || unsafe { GetDriveTypeW(root.as_ptr()) } != DRIVE_FIXED
    {
        return Err(BAD);
    }
    for item in original.ancestors().collect::<Vec<_>>().into_iter().rev() {
        if fs::symlink_metadata(item)
            .map_err(|_| BAD)?
            .file_attributes()
            & FILE_ATTRIBUTE_REPARSE_POINT
            != 0
        {
            return Err(BAD);
        }
    }
    let real = original.canonicalize().map_err(|_| BAD)?;
    let path = real
        .to_str()
        .and_then(|s| s.strip_prefix(r"\\?\"))
        .ok_or(BAD)?;
    let win = windows_dir()?.canonicalize().map_err(|_| BAD)?;
    if real
        .to_string_lossy()
        .to_lowercase()
        .starts_with(&format!("{}\\", win.to_string_lossy().to_lowercase()))
    {
        return Err(BAD);
    }
    let p = PathBuf::from(path);
    native::check_name(&p)?;
    Ok(p)
}

pub(super) fn open_file(path: &Path) -> Result<File> {
    let f = File::options()
        .read(true)
        .share_mode(FILE_SHARE_READ)
        .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
        .open(path)
        .map_err(|_| BAD)?;
    let m = f.metadata().map_err(|_| BAD)?;
    if !m.is_file() || m.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
        return Err(BAD);
    }
    Ok(f)
}

pub(super) fn copy(path: &Path, dest: &Path) -> Result<()> {
    // Copy the unnamed data stream only. No inherited metadata or sibling DLLs.
    let mut source = open_file(path)?.take(512 * 1024 * 1024 + 1);
    let mut out = File::create_new(dest)?;
    std::io::copy(&mut source, &mut out)?;
    Ok(())
}

const FAILED: Error = Error("PROGRAM_FAILED");

pub(super) struct Child {
    process: std::process::Child,
    job: OwnedHandle,
    staging: Option<tempfile::TempDir>,
}

impl Drop for Child {
    fn drop(&mut self) {
        // A failed assignment must also terminate the suspended child.
        unsafe {
            TerminateJobObject(self.job.as_raw_handle(), 1);
        }
        let _ = self.process.kill();
        let _ = self.process.wait();
        // TerminateJobObject returns before every descendant has released
        // its working directory. Keep ownership until the last handles close.
        if let Some(dir) = self.staging.take() {
            let job = self.job.try_clone().ok();
            tokio::task::spawn_blocking(move || cleanup(job, dir));
        }
    }
}

fn cleanup(job: Option<OwnedHandle>, dir: tempfile::TempDir) {
    use std::{thread::sleep, time::Duration};
    if let Some(job) = job {
        let mut info = JOBOBJECT_BASIC_ACCOUNTING_INFORMATION::default();
        for _ in 0..80 {
            let ok = unsafe {
                QueryInformationJobObject(
                    job.as_raw_handle(),
                    JobObjectBasicAccountingInformation,
                    std::ptr::from_mut(&mut info).cast(),
                    std::mem::size_of_val(&info) as u32,
                    std::ptr::null_mut(),
                )
            };
            if ok == 0 || info.ActiveProcesses == 0 {
                break;
            }
            sleep(Duration::from_millis(25));
        }
    }
    for _ in 0..10 {
        match fs::remove_dir_all(dir.path()) {
            Ok(()) => return,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return,
            Err(_) => sleep(Duration::from_millis(50)),
        }
    }
    // TempDir makes one final attempt.
}

fn job() -> Result<OwnedHandle> {
    let h = unsafe { CreateJobObjectW(std::ptr::null(), std::ptr::null()) };
    if h.is_null() {
        return Err(FAILED);
    }
    // SAFETY: CreateJobObjectW returned a new, unnamed, non-inherited handle.
    let owned = unsafe { OwnedHandle::from_raw_handle(h) };
    let mut limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
    limits.BasicLimitInformation.LimitFlags =
        JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE | JOB_OBJECT_LIMIT_PROCESS_TIME;
    limits.BasicLimitInformation.PerProcessUserTimeLimit = 30 * 10_000_000;
    if unsafe {
        SetInformationJobObject(
            h,
            JobObjectExtendedLimitInformation,
            std::ptr::from_ref(&limits).cast(),
            std::mem::size_of_val(&limits) as u32,
        )
    } == 0
    {
        return Err(FAILED);
    }
    Ok(owned)
}

pub(super) fn launch(
    staging: tempfile::TempDir,
    path: &Path,
    args: &[String],
) -> Result<(Child, ChildStdin, ChildStdout)> {
    let dir = staging.path();
    let job = job()?;
    let windows = windows_dir()?;
    let process = Command::new(path)
        .args(args)
        .current_dir(dir)
        .env_clear()
        .env("SystemRoot", &windows)
        .env("PATH", windows.join("System32"))
        .env("TEMP", dir)
        .env("TMP", dir)
        .env("USERPROFILE", dir)
        .env("HOME", dir)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .creation_flags(CREATE_NO_WINDOW | CREATE_SUSPENDED)
        .spawn()
        .map_err(|_| FAILED)?;
    let mut child = Child {
        process,
        job,
        staging: Some(staging),
    };
    // Block user code until both the process and its children are covered.
    if unsafe { AssignProcessToJobObject(child.job.as_raw_handle(), child.process.as_raw_handle()) }
        == 0
    {
        return Err(FAILED);
    }
    let stdin = ChildStdin::from_std(child.process.stdin.take().ok_or(FAILED)?)?;
    let stdout = ChildStdout::from_std(child.process.stdout.take().ok_or(FAILED)?)?;
    if unsafe { ResumeThread(child.process.main_thread_handle().as_raw_handle()) } != 1 {
        return Err(FAILED);
    }
    Ok((child, stdin, stdout))
}
