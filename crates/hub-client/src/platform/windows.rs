use super::*;
use std::{
    os::windows::{ffi::OsStringExt, io::AsRawHandle},
    ptr::null_mut,
};
use tokio::net::windows::named_pipe::{
    ClientOptions, NamedPipeClient, NamedPipeServer, ServerOptions,
};
use windows_sys::Win32::{
    Foundation::{CloseHandle, LocalFree, HANDLE, STILL_ACTIVE},
    Security::{Authorization::*, *},
    System::{Pipes::*, Threading::*},
};
pub type Stream = NamedPipeClient;
struct Owned(HANDLE);
impl Drop for Owned {
    fn drop(&mut self) {
        unsafe {
            CloseHandle(self.0);
        }
    }
}
fn sid(process: HANDLE) -> io::Result<String> {
    unsafe {
        let mut token = null_mut();
        if OpenProcessToken(process, TOKEN_QUERY, &mut token) == 0 {
            return Err(denied());
        }
        let token = Owned(token);
        let mut data = [0usize; 128];
        let mut needed = 0;
        if GetTokenInformation(
            token.0,
            TokenUser,
            data.as_mut_ptr().cast(),
            std::mem::size_of_val(&data) as u32,
            &mut needed,
        ) == 0
        {
            return Err(denied());
        }
        let user = &*data.as_ptr().cast::<TOKEN_USER>();
        let mut raw = null_mut();
        if ConvertSidToStringSidW(user.User.Sid, &mut raw) == 0 {
            return Err(denied());
        }
        let mut n = 0;
        while *raw.add(n) != 0 {
            n += 1
        }
        let s = String::from_utf16_lossy(std::slice::from_raw_parts(raw, n));
        LocalFree(raw.cast());
        Ok(s)
    }
}
pub fn pipe(p: &Path, first: bool) -> io::Result<NamedPipeServer> {
    let who = sid(unsafe { GetCurrentProcess() })?;
    let acl: Vec<u16> = format!("D:P(A;;GA;;;{who})\0").encode_utf16().collect();
    unsafe {
        let mut desc = null_mut();
        if ConvertStringSecurityDescriptorToSecurityDescriptorW(
            acl.as_ptr(),
            SDDL_REVISION_1,
            &mut desc,
            null_mut(),
        ) == 0
        {
            return Err(denied());
        }
        let mut attr = SECURITY_ATTRIBUTES {
            nLength: std::mem::size_of::<SECURITY_ATTRIBUTES>() as u32,
            lpSecurityDescriptor: desc,
            bInheritHandle: 0,
        };
        let result = ServerOptions::new()
            .first_pipe_instance(first)
            .reject_remote_clients(true)
            .create_with_security_attributes_raw(p, (&mut attr as *mut SECURITY_ATTRIBUTES).cast());
        LocalFree(desc);
        result
    }
}
pub async fn connect(p: &Path) -> io::Result<Stream> {
    let mut options = ClientOptions::new();
    // Prevent a pipe server from impersonating the caller.
    options.security_qos_flags(0x00100000);
    for _ in 0..10 {
        match options.open(p) {
            Err(e) if e.raw_os_error() == Some(231) => {
                tokio::time::sleep(std::time::Duration::from_millis(20)).await
            }
            other => return other,
        }
    }
    Err(io::ErrorKind::WouldBlock.into())
}
pub trait End: AsRawHandle {
    const SERVER: bool;
}
impl End for NamedPipeClient {
    const SERVER: bool = false;
}
impl End for NamedPipeServer {
    const SERVER: bool = true;
}
pub fn peer<S: End>(s: &S, reg: &Registry) -> io::Result<Build> {
    unsafe {
        let h = s.as_raw_handle();
        let mut pid = 0;
        let inspect = if S::SERVER {
            GetNamedPipeClientProcessId
        } else {
            GetNamedPipeServerProcessId
        };
        if inspect(h, &mut pid) == 0 {
            return Err(denied());
        }
        let process = Owned(OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid));
        if process.0.is_null() || sid(process.0)? != sid(GetCurrentProcess())? {
            return Err(denied());
        }
        let mut name = vec![0u16; 32768];
        let mut size = name.len() as u32;
        if QueryFullProcessImageNameW(process.0, 0, name.as_mut_ptr(), &mut size) == 0 {
            return Err(denied());
        }
        let path =
            PathBuf::from(std::ffi::OsString::from_wide(&name[..size as usize])).canonicalize()?;
        let build = reg.identify(&path)?;
        let mut status = 0;
        let mut check = 0;
        if inspect(h, &mut check) == 0
            || check != pid
            || GetExitCodeProcess(process.0, &mut status) == 0
            || status != STILL_ACTIVE as u32
        {
            return Err(denied());
        }
        Ok(build)
    }
}
