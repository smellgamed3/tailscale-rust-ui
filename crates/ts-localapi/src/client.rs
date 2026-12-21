//! Async HTTP/1.1 client speaking Tailscale's `/localapi/v0/*` over Windows Named Pipes.

use std::path::Path;
use std::pin::Pin;
use std::sync::Arc;
use std::task::{Context, Poll};

use bytes::Bytes;
use http::{HeaderMap, Method, Request, StatusCode};
use http_body_util::{BodyExt, Full};
use hyper::body::Frame;
use hyper::client::conn::http1;
use hyper_util::rt::TokioIo;
use percent_encoding::{AsciiSet, CONTROLS, utf8_percent_encode};
use serde::de::DeserializeOwned;
use tokio::fs::File;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::sync::{mpsc, watch};

use crate::error::{LocalApiError, Result};
use crate::transport::{Endpoint, connect_endpoint};
use crate::types::{
    CertStatus, ClientVersion, ComponentDebugResp, DerpMap, DnsOsConfig, DnsQueryResponse,
    DriveShare, FileTarget, IpForwardingResponse, LoginProfile, MaskedPrefs, Notify, PinSet,
    PinSetRequest, PingResult, PingType, Prefs, ReloadConfigResponse, ServeConfig,
    ServeConfigWithEtag, StartOptions, Status, SuggestedExitNode, TkaStatus, WaitingFile,
    WhoIsResponse, notify_opt,
};

/// Required Host header value accepted by `tailscaled`'s DNS-rebinding guard.
const LOCALAPI_HOST: &str = "local-tailscaled.sock";

/// Callback invoked during streaming Taildrop uploads with `(bytes_sent, total_bytes)`.
pub type ProgressCallback = Arc<dyn Fn(u64, u64) + Send + Sync + 'static>;

/// Async client bound to a Tailscale LocalAPI endpoint (Named Pipe, Unix socket, or TCP loopback).
#[derive(Debug, Clone)]
pub struct LocalApiClient {
    endpoint: Endpoint,
    display_path: String,
    auth_header: Option<String>,
}

struct ChannelBody {
    rx: mpsc::Receiver<std::result::Result<Frame<Bytes>, std::io::Error>>,
}

impl hyper::body::Body for ChannelBody {
    type Data = Bytes;
    type Error = std::io::Error;

    fn poll_frame(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
    ) -> Poll<Option<std::result::Result<Frame<Self::Data>, Self::Error>>> {
        self.rx.poll_recv(cx)
    }
}

const UNRESERVED_ENCODE_SET: &AsciiSet = &CONTROLS
    .add(b' ')
    .add(b'"')
    .add(b'#')
    .add(b'$')
    .add(b'%')
    .add(b'&')
    .add(b'+')
    .add(b',')
    .add(b'/')
    .add(b':')
    .add(b';')
    .add(b'<')
    .add(b'=')
    .add(b'>')
    .add(b'?')
    .add(b'@')
    .add(b'[')
    .add(b'\\')
    .add(b']')
    .add(b'^')
    .add(b'`')
    .add(b'{')
    .add(b'|')
    .add(b'}');

fn encode_path_segment(s: &str) -> String {
    utf8_percent_encode(s, UNRESERVED_ENCODE_SET).to_string()
}

impl LocalApiClient {
    pub fn new(pipe_path: impl Into<String>) -> Self {
        let path = pipe_path.into();
        let endpoint = Endpoint::from_path(&path);
        Self::from_endpoint(endpoint)
    }

    pub fn from_endpoint(endpoint: Endpoint) -> Self {
        let display_path = endpoint.display_path();
        let auth_header = endpoint.auth_header_value();
        Self {
            endpoint,
            display_path,
            auth_header,
        }
    }

    pub fn pipe_path(&self) -> &str {
        &self.display_path
    }

    async fn connect(
        &self,
    ) -> Result<(
        http1::SendRequest<Full<Bytes>>,
        tokio::task::JoinHandle<()>,
    )> {
        let stream = connect_endpoint(&self.endpoint)
            .await
            .map_err(|source| LocalApiError::PipeConnect {
                path: self.display_path.clone(),
                source,
            })?;
        let io = TokioIo::new(stream);
        let (sender, conn) = http1::handshake(io)
            .await
            .map_err(|e| LocalApiError::Http(e.to_string()))?;
        let driver = tokio::spawn(async move {
            let _ = conn.await;
        });
        Ok((sender, driver))
    }

    fn apply_auth(&self, mut builder: http::request::Builder) -> http::request::Builder {
        if let Some(auth) = &self.auth_header {
            builder = builder.header(http::header::AUTHORIZATION, auth.as_str());
        }
        builder
    }

    async fn send_bytes_with_headers(
        &self,
        method: Method,
        path: &str,
        body: Option<(Bytes, &'static str)>,
        extra_headers: &[(&'static str, &str)],
    ) -> Result<(StatusCode, HeaderMap, Bytes)> {
        let (mut sender, _driver) = self.connect().await?;
        let mut builder = self.apply_auth(
            Request::builder()
                .method(method.clone())
                .uri(path)
                .header(http::header::HOST, LOCALAPI_HOST)
                .header(http::header::CONNECTION, "close"),
        );

        for (k, v) in extra_headers {
            builder = builder.header(*k, *v);
        }

        let payload = if let Some((b, content_type)) = body {
            builder = builder.header(http::header::CONTENT_TYPE, content_type);
            b
        } else {
            Bytes::new()
        };

        let req = builder
            .body(Full::new(payload))
            .map_err(|e| LocalApiError::Http(e.to_string()))?;

        let resp = sender
            .send_request(req)
            .await
            .map_err(|e| LocalApiError::Http(e.to_string()))?;

        let status = resp.status();
        let headers = resp.headers().clone();
        let data = resp
            .into_body()
            .collect()
            .await
            .map_err(|e| LocalApiError::Http(e.to_string()))?
            .to_bytes();

        if !status.is_success() {
            return Err(LocalApiError::ApiStatus {
                method: method.to_string(),
                path: path.to_string(),
                status: status.as_u16(),
                body: String::from_utf8_lossy(&data).trim().to_string(),
            });
        }
        Ok((status, headers, data))
    }

    async fn send_bytes(
        &self,
        method: Method,
        path: &str,
        body: Option<(Bytes, &'static str)>,
    ) -> Result<(StatusCode, Bytes)> {
        let (st, _hdrs, data) = self.send_bytes_with_headers(method, path, body, &[]).await?;
        Ok((st, data))
    }

    async fn get_json<T: DeserializeOwned>(&self, path: &str) -> Result<T> {
        let (_, body) = self.send_bytes(Method::GET, path, None).await?;
        serde_json::from_slice(&body).map_err(|source| LocalApiError::Json {
            context: format!("GET {path}"),
            source,
        })
    }

    async fn get_json_or_default<T: DeserializeOwned + Default>(&self, path: &str) -> Result<T> {
        let (_, body) = self.send_bytes(Method::GET, path, None).await?;
        let trimmed = body.trim_ascii();
        if trimmed.is_empty() || trimmed == b"null" {
            return Ok(T::default());
        }
        serde_json::from_slice(&body).map_err(|source| LocalApiError::Json {
            context: format!("GET {path}"),
            source,
        })
    }

    // ── Status & Prefs ──────────────────────────────────────────────────────

    pub async fn status(&self, include_peers: bool) -> Result<Status> {
        let path = if include_peers {
            "/localapi/v0/status"
        } else {
            "/localapi/v0/status?peers=false"
        };
        self.get_json(path).await
    }

    pub async fn prefs(&self) -> Result<Prefs> {
        self.get_json("/localapi/v0/prefs").await
    }

    pub async fn edit_prefs(&self, masked: &MaskedPrefs) -> Result<Prefs> {
        let payload = serde_json::to_vec(masked).map_err(|source| LocalApiError::Json {
            context: "serialize MaskedPrefs".to_string(),
            source,
        })?;
        let (_, body) = self
            .send_bytes(
                Method::PATCH,
                "/localapi/v0/prefs",
                Some((Bytes::from(payload), "application/json")),
            )
            .await?;
        serde_json::from_slice(&body).map_err(|source| LocalApiError::Json {
            context: "PATCH /localapi/v0/prefs".to_string(),
            source,
        })
    }

    // ── Lifecycle & Auth ────────────────────────────────────────────────────

    pub async fn start(&self, opts: &StartOptions) -> Result<()> {
        let payload = serde_json::to_vec(opts).map_err(|source| LocalApiError::Json {
            context: "serialize StartOptions".to_string(),
            source,
        })?;
        self.send_bytes(
            Method::POST,
            "/localapi/v0/start",
            Some((Bytes::from(payload), "application/json")),
        )
        .await?;
        Ok(())
    }

    pub async fn login_interactive(&self) -> Result<()> {
        self.send_bytes(Method::POST, "/localapi/v0/login-interactive", None)
            .await?;
        Ok(())
    }

    pub async fn logout(&self) -> Result<()> {
        self.send_bytes(Method::POST, "/localapi/v0/logout", None)
            .await?;
        Ok(())
    }

    // ── Profiles (Multi-Account / Official + Headscale) ─────────────────────

    pub async fn profiles(&self) -> Result<Vec<LoginProfile>> {
        self.get_json_or_default("/localapi/v0/profiles/").await
    }

    pub async fn current_profile(&self) -> Result<LoginProfile> {
        self.get_json_or_default("/localapi/v0/profiles/current")
            .await
    }

    /// Creates a new empty login profile in `tailscaled` so a subsequent
    /// `start` + `login_interactive` registers under it without overwriting existing profiles.
    pub async fn add_profile(&self) -> Result<()> {
        self.send_bytes(Method::PUT, "/localapi/v0/profiles/", None)
            .await?;
        Ok(())
    }

    pub async fn switch_profile(&self, id: &str) -> Result<()> {
        if id.trim().is_empty() {
            return Err(LocalApiError::InvalidInput("profile id is empty".into()));
        }
        let path = format!("/localapi/v0/profiles/{}", encode_path_segment(id));
        self.send_bytes(Method::POST, &path, None).await?;
        Ok(())
    }

    pub async fn delete_profile(&self, id: &str) -> Result<()> {
        if id.trim().is_empty() {
            return Err(LocalApiError::InvalidInput("profile id is empty".into()));
        }
        let path = format!("/localapi/v0/profiles/{}", encode_path_segment(id));
        self.send_bytes(Method::DELETE, &path, None).await?;
        Ok(())
    }

    // ── Exit Nodes & Diagnostics ────────────────────────────────────────────

    pub async fn set_use_exit_node_enabled(&self, enabled: bool) -> Result<()> {
        let path = format!(
            "/localapi/v0/set-use-exit-node-enabled?enabled={}",
            if enabled { "true" } else { "false" }
        );
        self.send_bytes(Method::POST, &path, None).await?;
        Ok(())
    }

    pub async fn suggest_exit_node(&self) -> Result<SuggestedExitNode> {
        self.get_json_or_default("/localapi/v0/suggest-exit-node")
            .await
    }

    pub async fn ping(
        &self,
        ip: &str,
        ping_type: PingType,
        size: Option<u32>,
    ) -> Result<PingResult> {
        let mut path = format!(
            "/localapi/v0/ping?ip={}&type={}",
            encode_path_segment(ip.trim()),
            ping_type.as_str()
        );
        if let Some(sz) = size
            && sz > 0 && ping_type == PingType::Disco {
                path.push_str(&format!("&size={sz}"));
            }
        let (_, body) = self.send_bytes(Method::POST, &path, None).await?;
        serde_json::from_slice(&body).map_err(|source| LocalApiError::Json {
            context: format!("POST {path}"),
            source,
        })
    }

    pub async fn derp_map(&self) -> Result<DerpMap> {
        self.get_json_or_default("/localapi/v0/derpmap").await
    }

    pub async fn dns_config(&self) -> Result<serde_json::Value> {
        let (_, body) = self
            .send_bytes(Method::GET, "/localapi/v0/dns-config", None)
            .await?;
        if body.trim_ascii().is_empty() || body.trim_ascii() == b"null" {
            return Ok(serde_json::Value::Null);
        }
        serde_json::from_slice(&body).map_err(|source| LocalApiError::Json {
            context: "GET /localapi/v0/dns-config".to_string(),
            source,
        })
    }

    pub async fn check_ip_forwarding(&self) -> Result<IpForwardingResponse> {
        self.get_json_or_default("/localapi/v0/check-ip-forwarding")
            .await
    }

    pub async fn bugreport(&self, note: Option<&str>) -> Result<String> {
        let path = if let Some(n) = note.filter(|s| !s.trim().is_empty()) {
            format!("/localapi/v0/bugreport?note={}", encode_path_segment(n))
        } else {
            "/localapi/v0/bugreport".to_string()
        };
        let (_, body) = self.send_bytes(Method::POST, &path, None).await?;
        Ok(String::from_utf8_lossy(&body).trim().to_string())
    }

    // ── Pins / Favorites ────────────────────────────────────────────────────

    pub async fn pins(&self) -> Result<PinSet> {
        self.get_json_or_default("/localapi/v0/pins").await
    }

    pub async fn set_pins(&self, req: &PinSetRequest) -> Result<PinSet> {
        let payload = serde_json::to_vec(req).map_err(|source| LocalApiError::Json {
            context: "serialize PinSetRequest".into(),
            source,
        })?;
        let (_, body) = self
            .send_bytes(
                Method::POST,
                "/localapi/v0/pins",
                Some((Bytes::from(payload), "application/json")),
            )
            .await?;
        serde_json::from_slice(&body).map_err(|source| LocalApiError::Json {
            context: "POST /localapi/v0/pins".into(),
            source,
        })
    }

    // ── Extended Exit Node & Lifecycle ──────────────────────────────────────

    pub async fn suggest_exit_node_probe(&self, probe: bool) -> Result<SuggestedExitNode> {
        let path = if probe {
            "/localapi/v0/suggest-exit-node?probe=true"
        } else {
            "/localapi/v0/suggest-exit-node"
        };
        match self.send_bytes(Method::POST, path, None).await {
            Ok((_, body)) => {
                if body.trim_ascii().is_empty() || body.trim_ascii() == b"null" {
                    return Ok(SuggestedExitNode::default());
                }
                serde_json::from_slice(&body).map_err(|source| LocalApiError::Json {
                    context: format!("POST {path}"),
                    source,
                })
            }
            Err(LocalApiError::ApiStatus { status: 405, .. }) => self.suggest_exit_node().await,
            Err(e) => Err(e),
        }
    }

    pub async fn routecheck(&self) -> Result<serde_json::Value> {
        let (_, body) = self
            .send_bytes(Method::POST, "/localapi/v0/routecheck", None)
            .await?;
        let trimmed = body.trim_ascii();
        if trimmed.is_empty() || trimmed == b"null" {
            return Ok(serde_json::Value::Null);
        }
        serde_json::from_slice(&body).map_err(|source| LocalApiError::Json {
            context: "POST /localapi/v0/routecheck".into(),
            source,
        })
    }

    pub async fn reset_auth(&self) -> Result<()> {
        self.send_bytes(Method::POST, "/localapi/v0/reset-auth", None)
            .await?;
        Ok(())
    }

    pub async fn set_expiry_sooner(&self, unix_ts: i64) -> Result<()> {
        let path = format!("/localapi/v0/set-expiry-sooner?expiry={unix_ts}");
        self.send_bytes(Method::POST, &path, None).await?;
        Ok(())
    }

    pub async fn disconnect_control(&self) -> Result<()> {
        self.send_bytes(Method::POST, "/localapi/v0/disconnect-control", None)
            .await?;
        Ok(())
    }

    pub async fn reload_config(&self) -> Result<ReloadConfigResponse> {
        let (_, body) = self
            .send_bytes(Method::POST, "/localapi/v0/reload-config", None)
            .await?;
        if body.trim_ascii().is_empty() {
            return Ok(ReloadConfigResponse::default());
        }
        serde_json::from_slice(&body).map_err(|source| LocalApiError::Json {
            context: "POST /localapi/v0/reload-config".into(),
            source,
        })
    }

    // ── Serve, Funnel, Services & App Connectors ────────────────────────────

    pub async fn serve_config(&self) -> Result<ServeConfigWithEtag> {
        let (_, headers, body) = self
            .send_bytes_with_headers(Method::GET, "/localapi/v0/serve-config", None, &[])
            .await?;
        let etag = headers
            .get(http::header::ETAG)
            .and_then(|v| v.to_str().ok())
            .map(ToString::to_string);
        let trimmed = body.trim_ascii();
        let config = if trimmed.is_empty() || trimmed == b"null" {
            ServeConfig::default()
        } else {
            serde_json::from_slice(&body).map_err(|source| LocalApiError::Json {
                context: "GET /localapi/v0/serve-config".into(),
                source,
            })?
        };
        Ok(ServeConfigWithEtag { config, etag })
    }

    pub async fn set_serve_config(&self, cfg: &ServeConfig, etag: Option<&str>) -> Result<()> {
        let payload = serde_json::to_vec(cfg).map_err(|source| LocalApiError::Json {
            context: "serialize ServeConfig".into(),
            source,
        })?;
        let headers_vec: Vec<(&'static str, &str)> = match etag.filter(|s| !s.is_empty()) {
            Some(e) => vec![("If-Match", e)],
            None => Vec::new(),
        };
        self.send_bytes_with_headers(
            Method::POST,
            "/localapi/v0/serve-config",
            Some((Bytes::from(payload), "application/json")),
            &headers_vec,
        )
        .await?;
        Ok(())
    }

    pub async fn query_feature(&self, feature: &str) -> Result<serde_json::Value> {
        let path = format!(
            "/localapi/v0/query-feature?feature={}",
            encode_path_segment(feature)
        );
        let (_, body) = self.send_bytes(Method::POST, &path, None).await?;
        if body.trim_ascii().is_empty() || body.trim_ascii() == b"null" {
            return Ok(serde_json::Value::Null);
        }
        serde_json::from_slice(&body).map_err(|source| LocalApiError::Json {
            context: format!("POST {path}"),
            source,
        })
    }

    pub async fn services(&self) -> Result<serde_json::Value> {
        self.get_json_or_default("/localapi/v0/services").await
    }

    pub async fn appc_route_info(&self) -> Result<serde_json::Value> {
        self.get_json_or_default("/localapi/v0/appc-route-info").await
    }

    // ── Taildrive Shared Folders ────────────────────────────────────────────

    pub async fn drive_shares(&self) -> Result<Vec<DriveShare>> {
        self.get_json_or_default("/localapi/v0/drive/shares").await
    }

    pub async fn drive_set_share(&self, share: &DriveShare) -> Result<()> {
        let payload = serde_json::to_vec(share).map_err(|source| LocalApiError::Json {
            context: "serialize DriveShare".into(),
            source,
        })?;
        self.send_bytes(
            Method::PUT,
            "/localapi/v0/drive/shares",
            Some((Bytes::from(payload), "application/json")),
        )
        .await?;
        Ok(())
    }

    pub async fn drive_rename_share(&self, old_name: &str, new_name: &str) -> Result<()> {
        let payload =
            serde_json::to_vec(&[old_name, new_name]).map_err(|source| LocalApiError::Json {
                context: "serialize drive rename".into(),
                source,
            })?;
        self.send_bytes(
            Method::POST,
            "/localapi/v0/drive/shares",
            Some((Bytes::from(payload), "application/json")),
        )
        .await?;
        Ok(())
    }

    pub async fn drive_remove_share(&self, name: &str) -> Result<()> {
        self.send_bytes(
            Method::DELETE,
            "/localapi/v0/drive/shares",
            Some((Bytes::from(name.to_string()), "text/plain")),
        )
        .await?;
        Ok(())
    }

    // ── WhoIs, DNS, Certs, Update ───────────────────────────────────────────

    pub async fn whois(&self, addr: &str) -> Result<WhoIsResponse> {
        let trimmed = addr.trim();
        if trimmed.is_empty() {
            return Err(LocalApiError::InvalidInput("whois addr is empty".into()));
        }
        let target = if trimmed.contains(':') && !trimmed.starts_with('[') && trimmed.matches(':').count() > 1 {
            // Bare IPv6
            format!("[{trimmed}]:0")
        } else if !trimmed.contains(':') {
            format!("{trimmed}:0")
        } else {
            trimmed.to_string()
        };
        let path = format!("/localapi/v0/whois?addr={}", encode_path_segment(&target));
        self.get_json(&path).await
    }

    pub async fn dns_query(&self, name: &str, qtype: &str) -> Result<DnsQueryResponse> {
        let qt = if qtype.trim().is_empty() { "A" } else { qtype.trim() };
        let path = format!(
            "/localapi/v0/dns-query?name={}&type={}",
            encode_path_segment(name.trim()),
            encode_path_segment(qt)
        );
        self.get_json(&path).await
    }

    pub async fn dns_osconfig(&self) -> Result<DnsOsConfig> {
        self.get_json_or_default("/localapi/v0/dns-osconfig").await
    }

    pub async fn cert_domains(&self) -> Result<Vec<String>> {
        self.get_json_or_default("/localapi/v0/cert-domains").await
    }

    pub async fn cert_status(&self, domain: &str) -> Result<CertStatus> {
        let path = format!("/localapi/v0/cert-status/{}", encode_path_segment(domain.trim()));
        self.get_json_or_default(&path).await
    }

    pub async fn cert_pem(&self, domain: &str, kind: &str) -> Result<Vec<u8>> {
        let k = match kind {
            "key" => "key",
            "pair" => "pair",
            _ => "cert",
        };
        let path = format!(
            "/localapi/v0/cert/{}?type={k}",
            encode_path_segment(domain.trim())
        );
        let (_, body) = self.send_bytes(Method::GET, &path, None).await?;
        Ok(body.to_vec())
    }

    pub async fn update_check(&self) -> Result<ClientVersion> {
        self.get_json_or_default("/localapi/v0/update/check").await
    }

    // ── Tailnet Lock (TKA) & SysPolicy ──────────────────────────────────────

    pub async fn tka_status(&self) -> Result<TkaStatus> {
        self.get_json_or_default("/localapi/v0/tka/status").await
    }

    pub async fn tka_log(&self, limit: u32) -> Result<serde_json::Value> {
        let path = format!("/localapi/v0/tka/log?limit={limit}");
        self.get_json_or_default(&path).await
    }

    pub async fn tka_sign(&self, node_key: &str) -> Result<()> {
        let payload = serde_json::to_vec(&serde_json::json!({
            "NodeKey": node_key.trim(),
        }))
        .map_err(|source| LocalApiError::Json {
            context: "serialize tka sign".into(),
            source,
        })?;
        self.send_bytes(
            Method::POST,
            "/localapi/v0/tka/sign",
            Some((Bytes::from(payload), "application/json")),
        )
        .await?;
        Ok(())
    }

    pub async fn syspolicy(&self, scope: Option<&str>) -> Result<serde_json::Value> {
        let path = match scope.filter(|s| !s.is_empty()) {
            Some(sc) => format!("/localapi/v0/policy/{}", encode_path_segment(sc)),
            None => "/localapi/v0/policy/".to_string(),
        };
        self.get_json_or_default(&path).await
    }

    pub async fn reload_syspolicy(&self, scope: Option<&str>) -> Result<serde_json::Value> {
        let path = match scope.filter(|s| !s.is_empty()) {
            Some(sc) => format!("/localapi/v0/policy/{}", encode_path_segment(sc)),
            None => "/localapi/v0/policy/".to_string(),
        };
        let (_, body) = self.send_bytes(Method::POST, &path, None).await?;
        let trimmed = body.trim_ascii();
        if trimmed.is_empty() || trimmed == b"null" {
            return Ok(serde_json::Value::Null);
        }
        serde_json::from_slice(&body).map_err(|source| LocalApiError::Json {
            context: format!("POST {path}"),
            source,
        })
    }

    // ── Metrics, Debug & LogTap ─────────────────────────────────────────────

    pub async fn user_metrics(&self) -> Result<String> {
        let (_, body) = self
            .send_bytes(Method::GET, "/localapi/v0/usermetrics", None)
            .await?;
        Ok(String::from_utf8_lossy(&body).to_string())
    }

    pub async fn debug_metrics(&self) -> Result<String> {
        let (_, body) = self
            .send_bytes(Method::GET, "/localapi/v0/metrics", None)
            .await?;
        Ok(String::from_utf8_lossy(&body).to_string())
    }

    pub async fn debug_portmap(&self) -> Result<String> {
        let (_, body) = self
            .send_bytes(Method::GET, "/localapi/v0/debug-portmap", None)
            .await?;
        Ok(String::from_utf8_lossy(&body).to_string())
    }

    pub async fn debug_packet_filter_rules(&self) -> Result<String> {
        let (_, body) = self
            .send_bytes(Method::GET, "/localapi/v0/debug-packet-filter-rules", None)
            .await?;
        Ok(String::from_utf8_lossy(&body).to_string())
    }

    pub async fn debug_peer_endpoint_changes(&self, ip: &str) -> Result<String> {
        let path = format!(
            "/localapi/v0/debug-peer-endpoint-changes?ip={}",
            encode_path_segment(ip.trim())
        );
        let (_, body) = self.send_bytes(Method::GET, &path, None).await?;
        Ok(String::from_utf8_lossy(&body).to_string())
    }

    pub async fn set_component_debug_logging(
        &self,
        component: &str,
        secs: u32,
    ) -> Result<ComponentDebugResp> {
        let path = format!(
            "/localapi/v0/component-debug-logging?component={}&secs={secs}",
            encode_path_segment(component.trim())
        );
        let (_, body) = self.send_bytes(Method::POST, &path, None).await?;
        if body.trim_ascii().is_empty() {
            return Ok(ComponentDebugResp::default());
        }
        serde_json::from_slice(&body).map_err(|source| LocalApiError::Json {
            context: format!("POST {path}"),
            source,
        })
    }

    /// Streams live log lines from `GET /localapi/v0/logtap` until `stop_rx` signals `true`.
    pub async fn logtap<F>(&self, mut stop_rx: watch::Receiver<bool>, mut on_line: F) -> Result<()>
    where
        F: FnMut(String) + Send,
    {
        let (mut sender, _driver) = self.connect().await?;
        let req = self
            .apply_auth(
                Request::builder()
                    .method(Method::GET)
                    .uri("/localapi/v0/logtap")
                    .header(http::header::HOST, LOCALAPI_HOST),
            )
            .body(Full::new(Bytes::new()))
            .map_err(|e| LocalApiError::Http(e.to_string()))?;

        let resp = sender
            .send_request(req)
            .await
            .map_err(|e| LocalApiError::Http(e.to_string()))?;

        let status = resp.status();
        if !status.is_success() {
            let err_bytes = resp
                .into_body()
                .collect()
                .await
                .map_err(|e| LocalApiError::Http(e.to_string()))?
                .to_bytes();
            return Err(LocalApiError::ApiStatus {
                method: "GET".into(),
                path: "/localapi/v0/logtap".into(),
                status: status.as_u16(),
                body: String::from_utf8_lossy(&err_bytes).trim().to_string(),
            });
        }

        let mut body = resp.into_body();
        let mut line_buf: Vec<u8> = Vec::with_capacity(4096);
        loop {
            let next = tokio::select! {
                _ = stop_rx.changed() => {
                    if *stop_rx.borrow() {
                        return Ok(());
                    }
                    continue;
                }
                frame = body.frame() => frame,
            };
            let Some(frame_res) = next else {
                break;
            };
            let frame = frame_res.map_err(|e| LocalApiError::Http(e.to_string()))?;
            let Ok(chunk) = frame.into_data() else {
                continue;
            };
            line_buf.extend_from_slice(&chunk);
            while let Some(pos) = line_buf.iter().position(|&b| b == b'\n') {
                let raw: Vec<u8> = line_buf.drain(..=pos).collect();
                let s = String::from_utf8_lossy(&raw).trim_end().to_string();
                if !s.is_empty() {
                    on_line(s);
                }
            }
        }
        Ok(())
    }

    // ── Taildrop ────────────────────────────────────────────────────────────

    pub async fn file_targets(&self) -> Result<Vec<FileTarget>> {
        self.get_json_or_default("/localapi/v0/file-targets").await
    }

    pub async fn waiting_files(&self, wait_sec: Option<u32>) -> Result<Vec<WaitingFile>> {
        let path = match wait_sec {
            Some(s) if s > 0 => format!("/localapi/v0/files/?waitsec={s}"),
            _ => "/localapi/v0/files/".to_string(),
        };
        self.get_json_or_default(&path).await
    }

    pub async fn download_waiting_file(&self, name: &str, dest_path: &Path) -> Result<u64> {
        let path = format!("/localapi/v0/files/{}", encode_path_segment(name));
        let (mut sender, _driver) = self.connect().await?;
        let req = self
            .apply_auth(
                Request::builder()
                    .method(Method::GET)
                    .uri(&path)
                    .header(http::header::HOST, LOCALAPI_HOST)
                    .header(http::header::CONNECTION, "close"),
            )
            .body(Full::new(Bytes::new()))
            .map_err(|e| LocalApiError::Http(e.to_string()))?;

        let resp = sender
            .send_request(req)
            .await
            .map_err(|e| LocalApiError::Http(e.to_string()))?;
        let status = resp.status();
        if !status.is_success() {
            let err_bytes = resp
                .into_body()
                .collect()
                .await
                .map_err(|e| LocalApiError::Http(e.to_string()))?
                .to_bytes();
            return Err(LocalApiError::ApiStatus {
                method: "GET".into(),
                path,
                status: status.as_u16(),
                body: String::from_utf8_lossy(&err_bytes).trim().to_string(),
            });
        }

        if let Some(parent) = dest_path.parent()
            && !parent.as_os_str().is_empty() {
                tokio::fs::create_dir_all(parent).await?;
            }
        let mut out = File::create(dest_path).await?;
        let mut body = resp.into_body();
        let mut written = 0u64;
        while let Some(frame_res) = body.frame().await {
            let frame = frame_res.map_err(|e| LocalApiError::Http(e.to_string()))?;
            if let Ok(chunk) = frame.into_data() {
                out.write_all(&chunk).await?;
                written += chunk.len() as u64;
            }
        }
        out.flush().await?;
        Ok(written)
    }

    pub async fn delete_waiting_file(&self, name: &str) -> Result<()> {
        let path = format!("/localapi/v0/files/{}", encode_path_segment(name));
        self.send_bytes(Method::DELETE, &path, None).await?;
        Ok(())
    }

    /// Streams a file to a peer via `PUT /localapi/v0/file-put/:stableID/:escaped-filename`.
    /// Works in both WinTUN and `--tun=userspace-networking` modes.
    pub async fn put_file(
        &self,
        stable_id: &str,
        file_path: &Path,
        progress_cb: Option<ProgressCallback>,
    ) -> Result<()> {
        if stable_id.trim().is_empty() {
            return Err(LocalApiError::InvalidInput("target stable_id is empty".into()));
        }
        let file_name = file_path
            .file_name()
            .and_then(|n| n.to_str())
            .ok_or_else(|| LocalApiError::InvalidInput("invalid file name".into()))?
            .to_string();

        let mut file = File::open(file_path).await?;
        let total_size = file.metadata().await?.len();

        let stream = connect_endpoint(&self.endpoint)
            .await
            .map_err(|source| LocalApiError::PipeConnect {
                path: self.display_path.clone(),
                source,
            })?;
        let io = TokioIo::new(stream);
        let (mut sender, conn) = http1::handshake(io)
            .await
            .map_err(|e| LocalApiError::Http(e.to_string()))?;
        let _driver = tokio::spawn(async move {
            let _ = conn.await;
        });

        let (tx, rx) = mpsc::channel::<std::result::Result<Frame<Bytes>, std::io::Error>>(4);
        let body = ChannelBody { rx };

        let uri = format!(
            "/localapi/v0/file-put/{}/{}",
            encode_path_segment(stable_id.trim()),
            encode_path_segment(&file_name)
        );
        let req = self
            .apply_auth(
                Request::builder()
                    .method(Method::PUT)
                    .uri(&uri)
                    .header(http::header::HOST, LOCALAPI_HOST)
                    .header(http::header::CONNECTION, "close")
                    .header(http::header::CONTENT_LENGTH, total_size.to_string())
                    .header(http::header::CONTENT_TYPE, "application/octet-stream"),
            )
            .body(body)
            .map_err(|e| LocalApiError::Http(e.to_string()))?;

        let reader_task = tokio::spawn(async move {
            let mut buf = vec![0u8; 64 * 1024];
            let mut sent = 0u64;
            if let Some(cb) = &progress_cb {
                cb(0, total_size);
            }
            loop {
                match file.read(&mut buf).await {
                    Ok(0) => break,
                    Ok(n) => {
                        let chunk = Bytes::copy_from_slice(&buf[..n]);
                        if tx.send(Ok(Frame::data(chunk))).await.is_err() {
                            break;
                        }
                        sent += n as u64;
                        if let Some(cb) = &progress_cb {
                            cb(sent, total_size);
                        }
                    }
                    Err(e) => {
                        let _ = tx.send(Err(e)).await;
                        break;
                    }
                }
            }
        });

        let resp = sender
            .send_request(req)
            .await
            .map_err(|e| LocalApiError::Http(e.to_string()))?;
        let status = resp.status();
        let data = resp
            .into_body()
            .collect()
            .await
            .map_err(|e| LocalApiError::Http(e.to_string()))?
            .to_bytes();

        let _ = reader_task.await;

        if !status.is_success() {
            return Err(LocalApiError::ApiStatus {
                method: "PUT".into(),
                path: uri,
                status: status.as_u16(),
                body: String::from_utf8_lossy(&data).trim().to_string(),
            });
        }
        Ok(())
    }

    // ── IPN Bus Streaming ───────────────────────────────────────────────────

    pub async fn resume_ipn_bus(&self, session_id: &str) -> Result<()> {
        let path = format!(
            "/localapi/v0/resume-ipn-bus?session={}",
            encode_path_segment(session_id)
        );
        self.send_bytes(Method::POST, &path, None).await?;
        Ok(())
    }

    /// Streams `Notify` messages from `/localapi/v0/watch-ipn-bus?mask=<mask>`.
    /// Automatically falls back to [`notify_opt::MINIMAL_MASK`] if the daemon returns HTTP 400.
    /// Automatically calls `resume-ipn-bus` when `Notify.suspended` is true.
    pub async fn watch_ipn_bus<F>(
        &self,
        mask: u64,
        mut stop_rx: watch::Receiver<bool>,
        mut on_notify: F,
    ) -> Result<()>
    where
        F: FnMut(Notify) + Send,
    {
        match self
            .watch_ipn_bus_once(mask, &mut stop_rx, &mut on_notify)
            .await
        {
            Err(LocalApiError::ApiStatus { status: 400, .. })
                if mask != notify_opt::MINIMAL_MASK =>
            {
                tracing::warn!(
                    "watch-ipn-bus rejected mask {mask}, falling back to minimal mask"
                );
                self.watch_ipn_bus_once(notify_opt::MINIMAL_MASK, &mut stop_rx, &mut on_notify)
                    .await
            }
            other => other,
        }
    }

    async fn watch_ipn_bus_once<F>(
        &self,
        mask: u64,
        stop_rx: &mut watch::Receiver<bool>,
        on_notify: &mut F,
    ) -> Result<()>
    where
        F: FnMut(Notify) + Send,
    {
        let (mut sender, _driver) = self.connect().await?;
        let uri = format!("/localapi/v0/watch-ipn-bus?mask={mask}");
        let req = self
            .apply_auth(
                Request::builder()
                    .method(Method::GET)
                    .uri(&uri)
                    .header(http::header::HOST, LOCALAPI_HOST),
            )
            .body(Full::new(Bytes::new()))
            .map_err(|e| LocalApiError::Http(e.to_string()))?;

        let resp = sender
            .send_request(req)
            .await
            .map_err(|e| LocalApiError::Http(e.to_string()))?;

        let status = resp.status();
        if !status.is_success() {
            let err_bytes = resp
                .into_body()
                .collect()
                .await
                .map_err(|e| LocalApiError::Http(e.to_string()))?
                .to_bytes();
            return Err(LocalApiError::ApiStatus {
                method: "GET".into(),
                path: uri,
                status: status.as_u16(),
                body: String::from_utf8_lossy(&err_bytes).trim().to_string(),
            });
        }

        let mut body = resp.into_body();
        let mut line_buf: Vec<u8> = Vec::with_capacity(4096);
        let mut active_session_id = String::new();

        loop {
            let next_frame = tokio::select! {
                _ = stop_rx.changed() => {
                    if *stop_rx.borrow() {
                        return Ok(());
                    }
                    continue;
                }
                frame = body.frame() => frame,
            };

            let Some(frame_res) = next_frame else {
                break;
            };
            let frame = frame_res.map_err(|e| LocalApiError::Http(e.to_string()))?;
            let Ok(chunk) = frame.into_data() else {
                continue;
            };

            line_buf.extend_from_slice(&chunk);
            while let Some(pos) = line_buf.iter().position(|&b| b == b'\n') {
                let raw_line: Vec<u8> = line_buf.drain(..=pos).collect();
                let trimmed = raw_line.trim_ascii();
                if trimmed.is_empty() {
                    continue;
                }
                match serde_json::from_slice::<Notify>(trimmed) {
                    Ok(notify) => {
                        if !notify.session_id.is_empty() {
                            active_session_id = notify.session_id.clone();
                        }
                        let suspended = notify.suspended;
                        on_notify(notify);
                        if suspended && !active_session_id.is_empty() {
                            let client = self.clone();
                            let sid = active_session_id.clone();
                            tokio::spawn(async move {
                                let _ = client.resume_ipn_bus(&sid).await;
                            });
                        }
                    }
                    Err(e) => {
                        tracing::debug!("Ignoring unparseable IPN notify frame: {e}");
                    }
                }
            }
        }

        Ok(())
    }
}

