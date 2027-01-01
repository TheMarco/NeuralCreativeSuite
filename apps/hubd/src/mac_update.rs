//! Release the service lock for setup only after the normal idle checks.
//! A request is a held flock, never the mere existence of a file. Cancellation
//! and installer crashes therefore cannot leave a persistent shutdown flag.
use std::{
    fs::{File, OpenOptions},
    io,
    os::unix::fs::OpenOptionsExt,
    path::{Path, PathBuf},
};

pub(super) struct Guard {
    request: PathBuf,
    machine_request: Option<PathBuf>,
    // The profile lock lives in each user's home. This second, read-only
    // lease coordinates an update with services in other login sessions.
    _shared: Option<File>,
}

fn open(path: &Path) -> io::Result<File> {
    let f = OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(path)?;
    if !f.metadata()?.is_file() {
        return Err(hub_client::platform::denied());
    }
    Ok(f)
}

impl Guard {
    pub(super) fn acquire(root: &Path) -> io::Result<Self> {
        let dir = Path::new(hub_client::platform::MAC_SHARED_SUITE);
        let shared =
            !cfg!(debug_assertions) && std::env::current_exe()?.canonicalize()?.starts_with(dir);
        Self::at(root, shared.then_some(dir))
    }

    fn at(profile: &Path, shared: Option<&Path>) -> io::Result<Self> {
        let lease = if let Some(dir) = shared {
            let file = open(&dir.join(".neural-service.lock"))?;
            file.try_lock_shared().map_err(io::Error::from)?;
            Some(file)
        } else {
            None
        };
        let guard = Self {
            request: profile.join(".neural-update.lock"),
            machine_request: shared.map(|dir| dir.join(".neural-update.lock")),
            _shared: lease,
        };
        if guard.requested() {
            return Err(io::ErrorKind::WouldBlock.into());
        }
        Ok(guard)
    }

    pub(super) fn requested(&self) -> bool {
        std::iter::once(&self.request)
            .chain(&self.machine_request)
            .any(|path| {
                open(path).is_ok_and(|file| {
                    matches!(
                        file.try_lock_shared(),
                        Err(std::fs::TryLockError::WouldBlock)
                    )
                })
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn setup_request_expires_and_shared_update_waits_for_every_user() {
        let temp = tempfile::tempdir().unwrap();
        let dir = temp.path();
        let service = File::create(dir.join(".neural-service.lock")).unwrap();
        let request = File::create(dir.join(".neural-update.lock")).unwrap();
        let first = tempfile::tempdir().unwrap();
        let second = tempfile::tempdir().unwrap();
        let a = Guard::at(first.path(), Some(dir)).unwrap();
        let b = Guard::at(second.path(), Some(dir)).unwrap();
        let mine = File::create(first.path().join(".neural-update.lock")).unwrap();
        mine.try_lock().unwrap();
        assert!(a.requested() && !b.requested());
        assert!(Guard::at(first.path(), Some(dir)).is_err());
        drop(mine);
        assert!(!a.requested());
        request.try_lock().unwrap();
        assert!(a.requested() && b.requested());
        assert!(Guard::at(first.path(), Some(dir)).is_err());
        drop(a);
        assert!(service.try_lock().is_err());
        drop(b);
        service.try_lock().unwrap();
        drop(request);
        assert!(Guard::at(second.path(), Some(dir)).is_err());
        drop(service);
        assert!(!Guard::at(first.path(), Some(dir)).unwrap().requested());
        let local = Guard::at(dir, None).unwrap();
        let installer = File::open(&local.request).unwrap();
        installer.try_lock().unwrap();
        assert!(local.requested());
        drop(installer);
        assert!(!local.requested());
    }
}
