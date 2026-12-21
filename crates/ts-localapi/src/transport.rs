//! Cross-platform LocalAPI transport discovery and async stream abstraction.
//!
//! Supports:
//! - Windows Service Named Pipe (`\\.\pipe\ProtectedPrefix\Administrators\Tailscale\tailscaled`)
//! - Windows Dev Named Pipe (`\\.\pipe\tailscale-<SID>`)
//! - macOS official `tailscaled` (`sameuserproof` loopback TCP + HTTP Basic Auth)
//! - Unix Domain Sockets (`/var/run/tailscaled.socket`, `/run/tailscale/tailscaled.sock`, `/tmp/tailscaled.sock`)

use std::io;
use std::pin::Pin;
use std::task::{Context, Poll};

use serde::{Deserialize, Serialize};
use tokio::io::{AsyncRead, AsyncWrite, ReadBuf};

use crate::error::{LocalApiError, Result};

/// Environment variable matching Tailscale conventions for explicit socket override.
pub const TAILSCALE_SOCKET_ENV: &str = "TAILSCALE_SOCKET";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum EndpointKind {
    Custom,
    Service,
    UserDev,
    UnixSocket,
    MacOsSameUserProof,
}

impl EndpointKind {
    pub fn label_zh(&self) -> &'static str {
        match self {
            EndpointKind::Custom => "自定义端点",
            EndpointKind::Service => "Windows 服务模式",
            EndpointKind::UserDev => "用户态 / Dev 模式",
            EndpointKind::UnixSocket => "Unix Socket",
            EndpointKind::MacOsSameUserProof => "macOS Tailscale (sameuserproof)",
        }
    }

    pub fn label_en(&self) -> &'static str {
        match self {
            EndpointKind::Custom => "Custom Endpoint",
            EndpointKind::Service => "Windows Service",
            EndpointKind::UserDev => "User / Dev Mode",
            EndpointKind::UnixSocket => "Unix Socket",
            EndpointKind::MacOsSameUserProof => "macOS Tailscale (sameuserproof)",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Endpoint {
    #[cfg(windows)]
    WindowsPipe { path: String },
    #[cfg(unix)]
    UnixSocket { path: String },
    TcpLoopback {
        port: u16,
        token: String,
    },
}

impl Endpoint {
    pub fn display_path(&self) -> String {
        match self {
            #[cfg(windows)]
            Endpoint::WindowsPipe { path } => path.clone(),
            #[cfg(unix)]
            Endpoint::UnixSocket { path } => path.clone(),
            Endpoint::TcpLoopback { port, .. } => format!("tcp://127.0.0.1:{port}"),
        }
    }

    pub fn auth_header_value(&self) -> Option<String> {
        match self {
            Endpoint::TcpLoopback { token, .. } if !token.is_empty() => {
                let raw = format!(":{token}");
                Some(format!("Basic {}", encode_base64(raw.as_bytes())))
            }
            _ => None,
        }
    }

    pub fn from_path(path: &str) -> Self {
        let trimmed = path.trim();
        if let Some(rest) = trimmed.strip_prefix("tcp://") {
            let port = rest
                .rsplit_once(':')
                .and_then(|(_, p)| p.parse::<u16>().ok())
                .unwrap_or(41112);
            return Endpoint::TcpLoopback {
                port,
                token: String::new(),
            };
        }
        #[cfg(windows)]
        {
            Endpoint::WindowsPipe {
                path: trimmed.to_string(),
            }
        }
        #[cfg(unix)]
        {
            Endpoint::UnixSocket {
                path: trimmed.to_string(),
            }
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EndpointCandidate {
    pub path: String,
    pub kind: EndpointKind,
    pub available: bool,
    #[serde(skip)]
    pub endpoint: Option<Endpoint>,
}

/// Unified async byte stream for Hyper HTTP/1.1 connections across platforms.
pub enum LocalStream {
    #[cfg(windows)]
    WindowsPipe(tokio::net::windows::named_pipe::NamedPipeClient),
    #[cfg(unix)]
    Unix(tokio::net::UnixStream),
    Tcp(tokio::net::TcpStream),
}

impl AsyncRead for LocalStream {
    fn poll_read(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &mut ReadBuf<'_>,
    ) -> Poll<io::Result<()>> {
        match self.get_mut() {
            #[cfg(windows)]
            LocalStream::WindowsPipe(p) => Pin::new(p).poll_read(cx, buf),
            #[cfg(unix)]
            LocalStream::Unix(u) => Pin::new(u).poll_read(cx, buf),
            LocalStream::Tcp(t) => Pin::new(t).poll_read(cx, buf),
        }
    }
}

impl AsyncWrite for LocalStream {
    fn poll_write(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &[u8],
    ) -> Poll<io::Result<usize>> {
        match self.get_mut() {
            #[cfg(windows)]
            LocalStream::WindowsPipe(p) => Pin::new(p).poll_write(cx, buf),
            #[cfg(unix)]
            LocalStream::Unix(u) => Pin::new(u).poll_write(cx, buf),
            LocalStream::Tcp(t) => Pin::new(t).poll_write(cx, buf),
        }
    }

    fn poll_flush(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        match self.get_mut() {
            #[cfg(windows)]
            LocalStream::WindowsPipe(p) => Pin::new(p).poll_flush(cx),
            #[cfg(unix)]
            LocalStream::Unix(u) => Pin::new(u).poll_flush(cx),
            LocalStream::Tcp(t) => Pin::new(t).poll_flush(cx),
        }
    }

    fn poll_shutdown(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        match self.get_mut() {
            #[cfg(windows)]
            LocalStream::WindowsPipe(p) => Pin::new(p).poll_shutdown(cx),
            #[cfg(unix)]
            LocalStream::Unix(u) => Pin::new(u).poll_shutdown(cx),
            LocalStream::Tcp(t) => Pin::new(t).poll_shutdown(cx),
        }
    }
}

/// Standard Base64 encoder for HTTP Basic Auth headers.
pub fn encode_base64(input: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(input.len().div_ceil(3) * 4);
    for chunk in input.chunks(3) {
        let b0 = u32::from(chunk[0]);
        let b1 = if chunk.len() > 1 {
            u32::from(chunk[1])
        } else {
            0
        };
        let b2 = if chunk.len() > 2 {
            u32::from(chunk[2])
        } else {
            0
        };
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(TABLE[((n >> 18) & 0x3F) as usize] as char);
        out.push(TABLE[((n >> 12) & 0x3F) as usize] as char);
        if chunk.len() > 1 {
            out.push(TABLE[((n >> 6) & 0x3F) as usize] as char);
        } else {
            out.push('=');
        }
        if chunk.len() > 2 {
            out.push(TABLE[(n & 0x3F) as usize] as char);
        } else {
            out.push('=');
        }
    }
    out
}

pub async fn connect_endpoint(endpoint: &Endpoint) -> io::Result<LocalStream> {
    match endpoint {
        #[cfg(windows)]
        Endpoint::WindowsPipe { path } => {
            let p = crate::pipe::connect_named_pipe(path).await?;
            Ok(LocalStream::WindowsPipe(p))
        }
        #[cfg(unix)]
        Endpoint::UnixSocket { path } => {
            let s = tokio::net::UnixStream::connect(path).await?;
            Ok(LocalStream::Unix(s))
        }
        Endpoint::TcpLoopback { port, .. } => {
            let s = tokio::net::TcpStream::connect(("127.0.0.1", *port)).await?;
            Ok(LocalStream::Tcp(s))
        }
    }
}

#[cfg(target_os = "macos")]
fn discover_macos_sameuserproof() -> Option<EndpointCandidate> {
    use std::fs;
    use std::net::{SocketAddr, TcpStream};
    use std::path::Path;
    use std::time::Duration;

    // 1. Standalone macsys Tailscale (/Library/Tailscale/ipnport symlink)
    let shared = Path::new("/Library/Tailscale");
    let ipnport = shared.join("ipnport");
    if let Ok(target) = fs::read_link(&ipnport)
        && let Ok(port) = target.to_string_lossy().trim().parse::<u16>()
    {
        let rw_path = shared.join(format!("sameuserproof-{port}"));
        let ro_path = shared.join(format!("sameuserproof-ro-{port}"));
        let token = fs::read_to_string(&rw_path)
            .or_else(|_| fs::read_to_string(&ro_path))
            .ok()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());
        if let Some(tok) = token {
            let addr: SocketAddr = ([127, 0, 0, 1], port).into();
            let avail = TcpStream::connect_timeout(&addr, Duration::from_millis(200)).is_ok();
            return Some(EndpointCandidate {
                path: format!("tcp://127.0.0.1:{port}"),
                kind: EndpointKind::MacOsSameUserProof,
                available: avail,
                endpoint: Some(Endpoint::TcpLoopback { port, token: tok }),
            });
        }
    }

    // 2. Mac App Store Tailscale (~/Library/Group Containers/*io.tailscale.ipn.macos/sameuserproof-<port>-<token>)
    if let Ok(home) = std::env::var("HOME") {
        let gc = Path::new(&home).join("Library/Group Containers");
        if let Ok(entries) = fs::read_dir(gc) {
            for entry in entries.flatten() {
                let name = entry.file_name().to_string_lossy().to_string();
                if !name.ends_with(".io.tailscale.ipn.macos") {
                    continue;
                }
                if let Ok(files) = fs::read_dir(entry.path()) {
                    for f in files.flatten() {
                        let fname = f.file_name().to_string_lossy().to_string();
                        if let Some(rest) = fname.strip_prefix("sameuserproof-")
                            && let Some((port_s, tok)) = rest.split_once('-')
                            && let Ok(port) = port_s.parse::<u16>()
                            && !tok.is_empty()
                        {
                            let addr: SocketAddr = ([127, 0, 0, 1], port).into();
                            let avail =
                                TcpStream::connect_timeout(&addr, Duration::from_millis(200))
                                    .is_ok();
                            return Some(EndpointCandidate {
                                path: format!("tcp://127.0.0.1:{port}"),
                                kind: EndpointKind::MacOsSameUserProof,
                                available: avail,
                                endpoint: Some(Endpoint::TcpLoopback {
                                    port,
                                    token: tok.to_string(),
                                }),
                            });
                        }
                    }
                }
            }
        }
    }

    None
}

#[cfg(unix)]
fn probe_unix_socket(path: &str) -> bool {
    std::os::unix::net::UnixStream::connect(path).is_ok()
}

/// Discovers all candidate LocalAPI endpoints in priority order across platforms.
pub fn discover_endpoints(explicit: Option<&str>) -> Vec<EndpointCandidate> {
    let mut candidates = Vec::new();
    let mut seen = std::collections::HashSet::new();

    let mut push = |cand: EndpointCandidate| {
        let key = cand.path.to_ascii_lowercase();
        if seen.insert(key) {
            candidates.push(cand);
        }
    };

    if let Some(p) = explicit.map(str::trim).filter(|s| !s.is_empty()) {
        let ep = Endpoint::from_path(p);
        let available = probe_endpoint(&ep);
        push(EndpointCandidate {
            path: p.to_string(),
            kind: EndpointKind::Custom,
            available,
            endpoint: Some(ep),
        });
    }

    if let Ok(env_sock) = std::env::var(TAILSCALE_SOCKET_ENV)
        && !env_sock.trim().is_empty()
    {
        let p = env_sock.trim();
        let ep = Endpoint::from_path(p);
        let available = probe_endpoint(&ep);
        push(EndpointCandidate {
            path: p.to_string(),
            kind: EndpointKind::Custom,
            available,
            endpoint: Some(ep),
        });
    }

    #[cfg(windows)]
    {
        let svc_path = crate::pipe::WINDOWS_SERVICE_PIPE;
        push(EndpointCandidate {
            path: svc_path.to_string(),
            kind: EndpointKind::Service,
            available: crate::pipe::probe_pipe(svc_path),
            endpoint: Some(Endpoint::WindowsPipe {
                path: svc_path.to_string(),
            }),
        });
        if let Some(dev_pipe) = crate::pipe::windows_dev_pipe() {
            let avail = crate::pipe::probe_pipe(&dev_pipe);
            push(EndpointCandidate {
                path: dev_pipe.clone(),
                kind: EndpointKind::UserDev,
                available: avail,
                endpoint: Some(Endpoint::WindowsPipe { path: dev_pipe }),
            });
        }
    }

    #[cfg(target_os = "macos")]
    {
        if let Some(mac) = discover_macos_sameuserproof() {
            push(mac);
        }
    }

    #[cfg(unix)]
    {
        for sock in [
            "/var/run/tailscaled.socket",
            "/run/tailscale/tailscaled.sock",
            "/tmp/tailscaled.sock",
        ] {
            let avail = probe_unix_socket(sock);
            push(EndpointCandidate {
                path: sock.to_string(),
                kind: EndpointKind::UnixSocket,
                available: avail,
                endpoint: Some(Endpoint::UnixSocket {
                    path: sock.to_string(),
                }),
            });
        }
    }

    candidates
}

fn probe_endpoint(ep: &Endpoint) -> bool {
    match ep {
        #[cfg(windows)]
        Endpoint::WindowsPipe { path } => crate::pipe::probe_pipe(path),
        #[cfg(unix)]
        Endpoint::UnixSocket { path } => probe_unix_socket(path),
        Endpoint::TcpLoopback { port, .. } => {
            use std::net::{SocketAddr, TcpStream};
            use std::time::Duration;
            let addr: SocketAddr = ([127, 0, 0, 1], *port).into();
            TcpStream::connect_timeout(&addr, Duration::from_millis(200)).is_ok()
        }
    }
}

/// Selects the best available LocalAPI endpoint.
pub fn auto_select_endpoint(explicit: Option<&str>) -> Result<EndpointCandidate> {
    if let Some(p) = explicit.map(str::trim).filter(|s| !s.is_empty()) {
        let ep = Endpoint::from_path(p);
        if probe_endpoint(&ep) {
            return Ok(EndpointCandidate {
                path: p.to_string(),
                kind: EndpointKind::Custom,
                available: true,
                endpoint: Some(ep),
            });
        }
        return Err(LocalApiError::PipeNotFound {
            checked: vec![p.to_string()],
        });
    }

    let candidates = discover_endpoints(None);
    if let Some(found) = candidates.iter().find(|c| c.available) {
        return Ok(found.clone());
    }
    Err(LocalApiError::PipeNotFound {
        checked: candidates.into_iter().map(|c| c.path).collect(),
    })
}
