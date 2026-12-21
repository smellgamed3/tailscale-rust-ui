//! Windows Named Pipe discovery and SQOS-authenticated connection helpers.
//! On non-Windows platforms, re-exports cross-platform transport helpers cleanly.

pub use crate::transport::{
    EndpointCandidate as PipeCandidate, EndpointKind as PipeKind, TAILSCALE_SOCKET_ENV,
    auto_select_endpoint as auto_select_pipe, discover_endpoints as discover_pipes,
};

/// Default named pipe created by the official Tailscale Windows Service (`SYSTEM`).
pub const WINDOWS_SERVICE_PIPE: &str =
    r"\\.\pipe\ProtectedPrefix\Administrators\Tailscale\tailscaled";

#[cfg(windows)]
mod win {
    use std::io;
    use std::path::Path;
    use std::ptr;
    use std::time::Duration;

    use tokio::net::windows::named_pipe::{ClientOptions, NamedPipeClient};
    use windows_sys::Win32::Foundation::{CloseHandle, ERROR_PIPE_BUSY, HANDLE, LocalFree};
    use windows_sys::Win32::Security::Authorization::ConvertSidToStringSidW;
    use windows_sys::Win32::Security::{GetTokenInformation, TOKEN_QUERY, TOKEN_USER, TokenUser};
    use windows_sys::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};

    /// Security QoS flags required by `tailscaled` so `ImpersonateNamedPipeClient` can
    /// inspect the calling user's SID/token.
    /// `SECURITY_SQOS_PRESENT (0x0010_0000) | SECURITY_IDENTIFICATION (0x0001_0000)`.
    pub const SECURITY_SQOS_IDENTIFICATION: u32 = 0x0010_0000 | 0x0001_0000;

    /// Returns the current Windows user's SID string (e.g. `S-1-5-21-...`).
    pub fn current_user_sid() -> io::Result<String> {
        unsafe {
            let mut token: HANDLE = ptr::null_mut();
            if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) == 0 {
                return Err(io::Error::last_os_error());
            }

            struct HandleGuard(HANDLE);
            impl Drop for HandleGuard {
                fn drop(&mut self) {
                    unsafe {
                        if !self.0.is_null() {
                            CloseHandle(self.0);
                        }
                    }
                }
            }
            let _guard = HandleGuard(token);

            let mut needed: u32 = 0;
            GetTokenInformation(token, TokenUser, ptr::null_mut(), 0, &mut needed);
            if needed == 0 {
                return Err(io::Error::last_os_error());
            }

            let mut buf = vec![0u8; needed as usize];
            if GetTokenInformation(
                token,
                TokenUser,
                buf.as_mut_ptr().cast(),
                needed,
                &mut needed,
            ) == 0
            {
                return Err(io::Error::last_os_error());
            }

            let token_user = &*(buf.as_ptr() as *const TOKEN_USER);
            let mut sid_str_ptr: *mut u16 = ptr::null_mut();
            if ConvertSidToStringSidW(token_user.User.Sid, &mut sid_str_ptr) == 0 {
                return Err(io::Error::last_os_error());
            }

            let mut len = 0usize;
            while *sid_str_ptr.add(len) != 0 {
                len += 1;
            }
            let slice = std::slice::from_raw_parts(sid_str_ptr, len);
            let sid = String::from_utf16_lossy(slice);
            LocalFree(sid_str_ptr.cast());
            Ok(sid)
        }
    }

    /// Returns the default user-mode `--windows-mode=dev` named pipe path for the current user.
    pub fn windows_dev_pipe() -> Option<String> {
        current_user_sid()
            .ok()
            .map(|sid| format!(r"\\.\pipe\tailscale-{sid}"))
    }

    /// Probes whether a Windows named pipe is currently reachable with identification QoS.
    pub fn probe_pipe(path: &str) -> bool {
        match ClientOptions::new()
            .security_qos_flags(SECURITY_SQOS_IDENTIFICATION)
            .open(path)
        {
            Ok(_client) => true,
            Err(e) => {
                if e.raw_os_error() == Some(ERROR_PIPE_BUSY as i32) {
                    return true;
                }
                Path::new(path).exists() && e.raw_os_error() != Some(2)
            }
        }
    }

    /// Opens a Windows Named Pipe with `SECURITY_SQOS_PRESENT | SECURITY_IDENTIFICATION`,
    /// retrying briefly when the server returns `ERROR_PIPE_BUSY`.
    pub async fn connect_named_pipe(path: &str) -> io::Result<NamedPipeClient> {
        const MAX_ATTEMPTS: usize = 25;
        for attempt in 0..MAX_ATTEMPTS {
            match ClientOptions::new()
                .security_qos_flags(SECURITY_SQOS_IDENTIFICATION)
                .open(path)
            {
                Ok(client) => return Ok(client),
                Err(e)
                    if e.raw_os_error() == Some(ERROR_PIPE_BUSY as i32)
                        && attempt + 1 < MAX_ATTEMPTS =>
                {
                    tokio::time::sleep(Duration::from_millis(20)).await;
                }
                Err(e) => return Err(e),
            }
        }
        ClientOptions::new()
            .security_qos_flags(SECURITY_SQOS_IDENTIFICATION)
            .open(path)
    }
}

#[cfg(windows)]
pub use win::{
    SECURITY_SQOS_IDENTIFICATION, connect_named_pipe, current_user_sid, probe_pipe,
    windows_dev_pipe,
};

#[cfg(not(windows))]
pub fn current_user_sid() -> std::io::Result<String> {
    Err(std::io::Error::new(
        std::io::ErrorKind::Unsupported,
        "SID is Windows-only",
    ))
}

#[cfg(not(windows))]
pub fn windows_dev_pipe() -> Option<String> {
    None
}

#[cfg(not(windows))]
pub fn probe_pipe(_path: &str) -> bool {
    false
}
