//! Asynchronous background supervisor managing LocalAPI endpoint discovery,
//! IPN Bus streaming, periodic refresh, Taildrop, Taildrive, Serve/Funnel, Pins,
//! Diagnostics, LogTap, Tauri event emission, and system tray synchronization.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, RwLock};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use chrono::Local;
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter};
use tauri_plugin_opener::OpenerExt;
use tokio::sync::{mpsc, watch};
use ts_localapi::{
    CertStatus, ClientVersion, DerpMap, DnsOsConfig, DnsResolver, DriveShare, EndpointCandidate,
    EndpointKind, FileTarget, IpnState, LocalApiClient, LoginProfile, MaskedPrefs, PinSet,
    PinSetRequest, PingResult, PingType, PinnedDevice, PinnedExitNode, Prefs, ServeConfig,
    StartOptions, Status, SuggestedExitNode, TkaStatus, WaitingFile, WhoIsResponse,
    decode_dns_query_bytes, discover_endpoints, notify_opt,
};

use crate::config::AppConfig;
use crate::daemon::{self, DaemonProcessInfo, ManagedDaemon, TailscaleCli};
use crate::icons::IconState;
use crate::tray::TrayState;

pub const SNAPSHOT_EVENT: &str = "ts://snapshot";

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}

fn now_hms() -> String {
    Local::now().format("%H:%M:%S").to_string()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ToastKind {
    Info,
    Success,
    Warning,
    Error,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ToastMessage {
    pub id: u64,
    pub kind: ToastKind,
    pub text: String,
    pub timestamp_ms: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TransferDirection {
    Send,
    Receive,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum TransferStatus {
    InProgress,
    Done,
    Failed { error: String },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TransferItem {
    pub id: u64,
    pub direction: TransferDirection,
    pub peer_name: String,
    pub file_name: String,
    pub bytes_done: u64,
    pub total_bytes: u64,
    pub status: TransferStatus,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PingHistoryEntry {
    pub timestamp: String,
    pub target_ip: String,
    pub ping_type: String,
    pub ok: bool,
    pub result: Option<PingResult>,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EventLogEntry {
    pub timestamp: String,
    pub summary: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DecodedDnsAnswerDto {
    pub name: String,
    pub rtype: String,
    pub ttl: u32,
    pub data: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DnsQueryResultView {
    pub name: String,
    pub qtype: String,
    pub ok: bool,
    pub rcode: String,
    pub answers: Vec<DecodedDnsAnswerDto>,
    pub error: Option<String>,
    pub resolvers: Vec<DnsResolver>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WhoIsView {
    pub addr: String,
    pub ok: bool,
    pub data: Option<WhoIsResponse>,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MetricsView {
    pub internal: bool,
    pub text: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PeerEndpointsView {
    pub ip: String,
    pub text: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct BackendSnapshot {
    pub connected_to_daemon: bool,
    pub pipe_path: String,
    pub pipe_kind: Option<EndpointKind>,
    pub available_pipes: Vec<EndpointCandidate>,
    pub last_error: Option<String>,

    pub daemon_processes: Vec<DaemonProcessInfo>,
    pub tailscale_cli_path: Option<String>,
    pub tailscale_cli_uses_be_cli: bool,
    pub bundled_tailscaled_path: Option<String>,
    pub bundled_tailscaled_version: Option<String>,
    pub managed_daemon_running: bool,
    pub managed_daemon_pid: Option<u32>,
    pub managed_daemon_log_path: String,

    pub ipn_state: String,
    pub status: Option<Status>,
    pub prefs: Option<Prefs>,
    pub pins: PinSet,
    pub profiles: Vec<LoginProfile>,
    pub current_profile: Option<LoginProfile>,
    pub file_targets: Vec<FileTarget>,
    pub waiting_files: Vec<WaitingFile>,
    pub drive_shares: Vec<DriveShare>,
    pub drive_error: Option<String>,
    pub serve_config: ServeConfig,
    pub serve_etag: Option<String>,
    pub funnel_query_result: Option<String>,
    pub services: Option<serde_json::Value>,
    pub appc_routes: Option<serde_json::Value>,
    pub update_info: Option<ClientVersion>,
    pub cert_domains: Vec<String>,
    pub last_cert_status: Option<CertStatus>,
    pub tka_status: Option<TkaStatus>,
    pub tka_log: Option<String>,
    pub syspolicy: Option<serde_json::Value>,
    pub derp_map: Option<DerpMap>,
    pub dns_config: Option<serde_json::Value>,
    pub dns_osconfig: Option<DnsOsConfig>,
    pub dns_osconfig_error: Option<String>,
    pub suggested_exit_node: Option<SuggestedExitNode>,
    pub ip_forwarding_warning: String,
    pub browse_to_url: Option<String>,
    pub last_bug_report: Option<String>,

    pub last_whois: Option<WhoIsView>,
    pub last_dns_query: Option<DnsQueryResultView>,
    pub last_routecheck: Option<String>,
    pub last_netcheck: Option<String>,
    pub last_portmap: Option<String>,
    pub last_packet_filters: Option<String>,
    pub last_peer_endpoints: Option<PeerEndpointsView>,
    pub last_metrics: Option<MetricsView>,

    pub logtap_active: bool,
    pub logtap_lines: Vec<String>,

    pub transfers: Vec<TransferItem>,
    pub ping_history: Vec<PingHistoryEntry>,
    pub event_log: Vec<EventLogEntry>,
    pub toast: Option<ToastMessage>,
    pub app_version: String,
    pub app_update: crate::updater::AppUpdateStatus,
}

impl BackendSnapshot {
    pub fn ipn_state_enum(&self) -> IpnState {
        IpnState::from_str_name(&self.ipn_state)
    }

    pub fn icon_state(&self) -> IconState {
        if !self.connected_to_daemon {
            return IconState::Offline;
        }
        match self.ipn_state_enum() {
            IpnState::Running => {
                if self.prefs.as_ref().is_some_and(|p| {
                    !p.exit_node_id.is_empty()
                        || !p.exit_node_ip.is_empty()
                        || !p.auto_exit_node.is_empty()
                }) {
                    IconState::ExitNodeActive
                } else {
                    IconState::Connected
                }
            }
            IpnState::Starting => IconState::Starting,
            IpnState::NeedsLogin | IpnState::NeedsMachineAuth => IconState::NeedsLogin,
            IpnState::Stopped | IpnState::InUseOtherUser | IpnState::NoState => IconState::Stopped,
        }
    }

    pub fn current_control_url(&self) -> &str {
        self.prefs
            .as_ref()
            .map(|p| p.control_url.as_str())
            .filter(|s| !s.is_empty())
            .or_else(|| {
                self.current_profile
                    .as_ref()
                    .map(|p| p.control_url.as_str())
                    .filter(|s| !s.is_empty())
            })
            .unwrap_or("")
    }

    pub fn self_ipv4(&self) -> Option<&str> {
        self.status
            .as_ref()?
            .tailscale_ips
            .iter()
            .find(|ip| !ip.contains(':'))
            .map(String::as_str)
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct HeadscaleConnectReq {
    pub control_url: String,
    #[serde(default)]
    pub auth_key: String,
    #[serde(default)]
    pub hostname: String,
    #[serde(default = "default_true")]
    pub corp_dns: bool,
    #[serde(default = "default_true")]
    pub route_all: bool,
    #[serde(default = "default_true")]
    pub create_new_profile: bool,
    #[serde(default)]
    pub advertise_tags: Vec<String>,
    #[serde(default)]
    pub advertise_exit_node: bool,
    #[serde(default)]
    pub profile_name: String,
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, Deserialize)]
#[serde(tag = "type", content = "payload", rename_all = "snake_case")]
pub enum BackendCommand {
    RefreshAll,
    RefreshDaemonInfo,
    StartBundledDaemon,
    StopBundledDaemon,
    RestartBundledDaemon,
    SetSocketOverride(String),
    Connect,
    Disconnect,
    LoginInteractive,
    HeadscaleConnect(HeadscaleConnectReq),
    Logout,
    ResetAuth,
    SetExpirySooner(i64),
    DisconnectControl,
    ReloadConfig,
    AddProfile,
    SwitchProfile(String),
    DeleteProfile(String),
    TogglePinDevice(String),
    TogglePinExitNode(String),
    SetExitNode(String),
    SetExitNodeIp(String),
    SetAutoExitNode(bool),
    ToggleExitNodeEnabled(bool),
    ClearExitNode,
    SuggestExitNode,
    SuggestExitNodeProbe,
    RunRouteCheck,
    SetAllowLanAccess(bool),
    SetAdvertiseExitNode(bool),
    SetAdvertiseRoutes(Vec<String>),
    PatchPrefs(MaskedPrefs),
    ApplyServeConfig(ServeConfig),
    ResetServeConfig,
    QueryFunnelFeature,
    DriveAddShare {
        name: String,
        path: String,
    },
    DriveRenameShare {
        old_name: String,
        new_name: String,
    },
    DriveRemoveShare(String),
    PingPeer {
        ip: String,
        ping_type: String,
        size: Option<u32>,
    },
    RunWhoIs(String),
    RunDnsQuery {
        name: String,
        qtype: String,
    },
    CheckCertStatus(String),
    FetchCert {
        domain: String,
        kind: String,
        save_dir: String,
    },
    LoadTkaLog,
    TkaSignNode(String),
    ReloadSysPolicy,
    FetchMetrics {
        internal: bool,
    },
    FetchPortmap,
    FetchPacketFilters,
    FetchPeerEndpoints(String),
    SetComponentDebug {
        component: String,
        secs: u32,
    },
    StartLogTap,
    StopLogTap,
    RunNetcheck,
    SendFile {
        stable_id: String,
        peer_name: String,
        file_path: String,
    },
    DownloadWaitingFile {
        name: String,
        dest_dir: String,
        delete_after: bool,
    },
    DeleteWaitingFile(String),
    GenerateBugReport(String),
    ClearBrowseUrl,
    SetAutoReceive {
        enabled: bool,
        dir: String,
    },
    NotifyToast {
        kind: ToastKind,
        text: String,
    },
    CheckAppUpdate {
        #[serde(default)]
        manual: bool,
        #[serde(default)]
        auto_install: bool,
    },
    InstallAppUpdate,
    CancelAppUpdate,
    SkipAppUpdateVersion(String),
}

#[derive(Clone)]
pub struct BackendHandle {
    pub snapshot: Arc<RwLock<BackendSnapshot>>,
    pub config: Arc<RwLock<AppConfig>>,
    pub tray_state: Arc<TrayState>,
    pub managed_daemon: Arc<Mutex<ManagedDaemon>>,
    cmd_tx: mpsc::UnboundedSender<BackendCommand>,
}

impl BackendHandle {
    pub fn send(&self, cmd: BackendCommand) {
        let _ = self.cmd_tx.send(cmd);
    }

    pub fn read(&self) -> BackendSnapshot {
        self.snapshot.read().unwrap().clone()
    }

    pub fn shutdown_managed_daemon(&self) {
        let stop_on_exit = self.config.read().unwrap().stop_bundled_daemon_on_exit;
        if stop_on_exit {
            self.managed_daemon.lock().unwrap().stop();
        }
    }

    pub fn force_shutdown_managed_daemon(&self) {
        self.managed_daemon.lock().unwrap().stop();
    }
}

pub fn spawn_backend(
    app: AppHandle,
    config: Arc<RwLock<AppConfig>>,
    tray_state: Arc<TrayState>,
) -> BackendHandle {
    let initial_cfg = config.read().unwrap().clone();
    let managed_daemon = Arc::new(Mutex::new(ManagedDaemon::new()));
    let snapshot = Arc::new(RwLock::new(BackendSnapshot {
        ipn_state: "NoState".to_string(),
        managed_daemon_log_path: ManagedDaemon::default_log_path()
            .to_string_lossy()
            .to_string(),
        app_version: env!("CARGO_PKG_VERSION").to_string(),
        app_update: crate::updater::AppUpdateStatus::initial(),
        ..Default::default()
    }));
    let (cmd_tx, cmd_rx) = mpsc::unbounded_channel();
    let cmd_tx_bg = cmd_tx.clone();

    let snap_bg = snapshot.clone();
    let cfg_bg = config.clone();
    let tray_bg = tray_state.clone();
    let md_bg = managed_daemon.clone();
    std::thread::Builder::new()
        .name("ts-backend".into())
        .spawn(move || {
            let rt = tokio::runtime::Builder::new_multi_thread()
                .worker_threads(2)
                .enable_all()
                .build()
                .expect("build tokio runtime");
            rt.block_on(backend_loop(
                app,
                snap_bg,
                cfg_bg,
                tray_bg,
                md_bg,
                cmd_tx_bg,
                cmd_rx,
                initial_cfg.socket_override,
                initial_cfg.taildrop_auto_receive,
                PathBuf::from(initial_cfg.taildrop_download_dir),
            ));
        })
        .expect("spawn backend thread");

    BackendHandle {
        snapshot,
        config,
        tray_state,
        managed_daemon,
        cmd_tx,
    }
}

pub(crate) fn emit_and_sync(
    app: &AppHandle,
    snap: &Arc<RwLock<BackendSnapshot>>,
    cfg: &Arc<RwLock<AppConfig>>,
    tray_state: &Arc<TrayState>,
) {
    let snapshot = snap.read().unwrap().clone();
    let lang = cfg.read().unwrap().lang;
    let _ = app.emit(SNAPSHOT_EVENT, &snapshot);
    tray_state.sync(app, &snapshot, lang);
}

pub(crate) fn push_event(snap: &Arc<RwLock<BackendSnapshot>>, summary: String) {
    let mut s = snap.write().unwrap();
    s.event_log.push(EventLogEntry {
        timestamp: now_hms(),
        summary,
    });
    if s.event_log.len() > 250 {
        let drain = s.event_log.len() - 250;
        s.event_log.drain(0..drain);
    }
}

pub(crate) fn set_toast(
    app: &AppHandle,
    snap: &Arc<RwLock<BackendSnapshot>>,
    cfg: &Arc<RwLock<AppConfig>>,
    tray_state: &Arc<TrayState>,
    kind: ToastKind,
    text: String,
) {
    let id = now_ms();
    {
        let mut s = snap.write().unwrap();
        s.toast = Some(ToastMessage {
            id,
            kind,
            text,
            timestamp_ms: id,
        });
    }
    emit_and_sync(app, snap, cfg, tray_state);
}

fn sync_managed_status(snap: &Arc<RwLock<BackendSnapshot>>, md: &Arc<Mutex<ManagedDaemon>>) {
    let (running, pid) = {
        let mut guard = md.lock().unwrap();
        let r = guard.is_running();
        let p = guard.pid;
        (r, p)
    };
    let mut s = snap.write().unwrap();
    s.managed_daemon_running = running;
    s.managed_daemon_pid = pid;
}

fn spawn_daemon_info_refresh(
    app: AppHandle,
    snap: Arc<RwLock<BackendSnapshot>>,
    cfg: Arc<RwLock<AppConfig>>,
    tray_state: Arc<TrayState>,
) {
    tokio::task::spawn_blocking(move || {
        let procs = daemon::inspect_daemon_processes();
        let bundled = daemon::detect_bundled_tailscaled();
        let bundled_path = bundled.as_ref().map(|b| b.path.as_path());
        let cli = daemon::find_tailscale_cli(&procs, bundled_path);
        {
            let mut s = snap.write().unwrap();
            s.daemon_processes = procs;
            s.bundled_tailscaled_path = bundled
                .as_ref()
                .map(|b| b.path.to_string_lossy().to_string());
            s.bundled_tailscaled_version = bundled.and_then(|b| b.version);
            s.tailscale_cli_uses_be_cli = cli.as_ref().is_some_and(|c| c.use_be_cli_env);
            s.tailscale_cli_path = cli.map(|c| c.path.to_string_lossy().to_string());
        }
        emit_and_sync(&app, &snap, &cfg, &tray_state);
    });
}

fn parse_ping_type(s: &str) -> PingType {
    match s.trim().to_ascii_lowercase().as_str() {
        "tsmp" => PingType::Tsmp,
        "icmp" => PingType::Icmp,
        _ => PingType::Disco,
    }
}

#[allow(clippy::too_many_arguments)]
async fn refresh_all(
    client: &LocalApiClient,
    app: &AppHandle,
    snap: &Arc<RwLock<BackendSnapshot>>,
    cfg: &Arc<RwLock<AppConfig>>,
    tray_state: &Arc<TrayState>,
    auto_receive: bool,
    download_dir: &Path,
    include_slow: bool,
) -> anyhow::Result<()> {
    let (
        status_res,
        prefs_res,
        pins_res,
        profiles_res,
        cur_prof_res,
        targets_res,
        waiting_res,
        derp_res,
        dns_res,
        fwd_res,
        sug_res,
    ) = tokio::join!(
        client.status(true),
        client.prefs(),
        client.pins(),
        client.profiles(),
        client.current_profile(),
        client.file_targets(),
        client.waiting_files(None),
        client.derp_map(),
        client.dns_config(),
        client.check_ip_forwarding(),
        client.suggest_exit_node(),
    );

    let (
        serve_res,
        drive_res,
        services_res,
        appc_res,
        upd_res,
        certs_res,
        tka_res,
        pol_res,
        dns_os_res,
    ) = tokio::join!(
        client.serve_config(),
        client.drive_shares(),
        client.services(),
        client.appc_route_info(),
        async {
            if include_slow {
                Some(client.update_check().await)
            } else {
                None
            }
        },
        client.cert_domains(),
        client.tka_status(),
        client.syspolicy(None),
        client.dns_osconfig(),
    );

    let status = status_res?;
    let waiting_files_to_auto: Vec<WaitingFile> = if auto_receive {
        waiting_res.as_ref().ok().cloned().unwrap_or_default()
    } else {
        Vec::new()
    };

    {
        let mut s = snap.write().unwrap();
        s.connected_to_daemon = true;
        s.last_error = None;
        s.ipn_state = status.backend_state.clone();
        if !status.auth_url.is_empty() && s.browse_to_url.is_none() {
            s.browse_to_url = Some(status.auth_url.clone());
        } else if s.ipn_state_enum() == IpnState::Running {
            s.browse_to_url = None;
        }
        s.status = Some(status);
        if let Ok(p) = prefs_res {
            s.prefs = Some(p);
        }
        if let Ok(pins) = pins_res {
            s.pins = pins;
        }
        if let Ok(ps) = profiles_res {
            s.profiles = ps;
        }
        if let Ok(cp) = cur_prof_res {
            s.current_profile = if cp.is_empty_profile() {
                None
            } else {
                Some(cp)
            };
        }
        if let Ok(t) = targets_res {
            s.file_targets = t;
        }
        if let Ok(w) = waiting_res {
            s.waiting_files = w;
        }
        if let Ok(d) = derp_res {
            s.derp_map = Some(d);
        }
        if let Ok(dns) = dns_res {
            s.dns_config = Some(dns);
        }
        if let Ok(f) = fwd_res {
            s.ip_forwarding_warning = f.warning;
        }
        if let Ok(sug) = sug_res {
            s.suggested_exit_node = if sug.id.is_empty() { None } else { Some(sug) };
        }
        if let Ok(sc) = serve_res {
            s.serve_config = sc.config;
            s.serve_etag = sc.etag;
        }
        match drive_res {
            Ok(shares) => {
                s.drive_shares = shares;
                s.drive_error = None;
            }
            Err(e) => {
                s.drive_error = Some(e.to_string());
            }
        }
        if let Ok(svcs) = services_res {
            s.services = Some(svcs);
        }
        if let Ok(appc) = appc_res {
            s.appc_routes = Some(appc);
        }
        if let Some(Ok(upd)) = upd_res {
            s.update_info = Some(upd);
        }
        if let Ok(certs) = certs_res {
            s.cert_domains = certs;
        }
        if let Ok(tka) = tka_res {
            s.tka_status = Some(tka);
        }
        if let Ok(pol) = pol_res {
            s.syspolicy = Some(pol);
        }
        match dns_os_res {
            Ok(c) => {
                s.dns_osconfig = Some(c);
                s.dns_osconfig_error = None;
            }
            Err(e) => {
                s.dns_osconfig_error = Some(e.to_string());
            }
        }
    }
    emit_and_sync(app, snap, cfg, tray_state);

    if auto_receive && !waiting_files_to_auto.is_empty() {
        for wf in waiting_files_to_auto {
            let dest = download_dir.join(&wf.name);
            if client.download_waiting_file(&wf.name, &dest).await.is_ok() {
                let _ = client.delete_waiting_file(&wf.name).await;
                push_event(snap, format!("Taildrop auto-received: {}", wf.name));
                set_toast(
                    app,
                    snap,
                    cfg,
                    tray_state,
                    ToastKind::Success,
                    format!("Auto-received: {}", wf.name),
                );
            }
        }
    }

    Ok(())
}

#[allow(clippy::too_many_arguments)]
async fn backend_loop(
    app: AppHandle,
    snap: Arc<RwLock<BackendSnapshot>>,
    cfg: Arc<RwLock<AppConfig>>,
    tray_state: Arc<TrayState>,
    managed_daemon: Arc<Mutex<ManagedDaemon>>,
    cmd_tx: mpsc::UnboundedSender<BackendCommand>,
    mut cmd_rx: mpsc::UnboundedReceiver<BackendCommand>,
    mut socket_override: String,
    mut auto_receive: bool,
    mut download_dir: PathBuf,
) {
    let mut transfer_seq = 1u64;
    let mut current_client: Option<LocalApiClient> = None;
    let mut watch_stop_tx: Option<watch::Sender<bool>> = None;
    let mut logtap_stop_tx: Option<watch::Sender<bool>> = None;
    let (bus_err_tx, mut bus_err_rx) = mpsc::unbounded_channel::<String>();
    let (refresh_req_tx, mut refresh_req_rx) = mpsc::unbounded_channel::<()>();

    let updater_ctrl = crate::updater::spawn_updater_supervisor(
        app.clone(),
        snap.clone(),
        cfg.clone(),
        tray_state.clone(),
        managed_daemon.clone(),
        cmd_tx,
    );

    spawn_daemon_info_refresh(app.clone(), snap.clone(), cfg.clone(), tray_state.clone());

    let connect_and_watch = |override_str: &str,
                             app: &AppHandle,
                             snap: &Arc<RwLock<BackendSnapshot>>,
                             cfg: &Arc<RwLock<AppConfig>>,
                             tray_state: &Arc<TrayState>,
                             bus_err_tx: &mpsc::UnboundedSender<String>,
                             refresh_req_tx: &mpsc::UnboundedSender<()>|
     -> Option<(LocalApiClient, watch::Sender<bool>)> {
        let explicit = if override_str.trim().is_empty() {
            None
        } else {
            Some(override_str.trim())
        };
        let endpoints = discover_endpoints(explicit);
        let selected = if explicit.is_some() {
            endpoints
                .iter()
                .find(|c| c.kind == EndpointKind::Custom && c.available)
                .cloned()
                .ok_or_else(|| ts_localapi::LocalApiError::PipeNotFound {
                    checked: vec![explicit.unwrap_or("").to_string()],
                })
        } else {
            endpoints
                .iter()
                .find(|c| c.available)
                .cloned()
                .ok_or_else(|| ts_localapi::LocalApiError::PipeNotFound {
                    checked: endpoints.iter().map(|c| c.path.clone()).collect(),
                })
        };

        match selected {
            Ok(candidate) => {
                let endpoint = candidate
                    .endpoint
                    .clone()
                    .unwrap_or_else(|| ts_localapi::Endpoint::from_path(&candidate.path));
                {
                    let mut s = snap.write().unwrap();
                    s.available_pipes = endpoints;
                    s.pipe_path = candidate.path.clone();
                    s.pipe_kind = Some(candidate.kind);
                    s.connected_to_daemon = true;
                    s.last_error = None;
                }
                push_event(snap, format!("Connected to {}", candidate.path));
                emit_and_sync(app, snap, cfg, tray_state);

                let client = LocalApiClient::from_endpoint(endpoint);
                let (stop_tx, stop_rx) = watch::channel(false);
                let watch_client = client.clone();
                let watch_app = app.clone();
                let watch_snap = snap.clone();
                let watch_cfg = cfg.clone();
                let watch_tray = tray_state.clone();
                let err_tx = bus_err_tx.clone();
                let ref_tx = refresh_req_tx.clone();

                tokio::spawn(async move {
                    let res = watch_client
                        .watch_ipn_bus(notify_opt::DEFAULT_GUI_MASK, stop_rx, |n| {
                            let mut trigger_refresh = false;
                            let mut auto_open_url: Option<String> = None;
                            let mut log_parts = Vec::new();
                            {
                                let mut s = watch_snap.write().unwrap();
                                if let Some(st) = n.state {
                                    let st_str = st.as_str().to_string();
                                    if s.ipn_state != st_str {
                                        log_parts.push(format!("State={st}"));
                                        trigger_refresh = true;
                                    }
                                    s.ipn_state = st_str;
                                    if st == IpnState::Running {
                                        s.browse_to_url = None;
                                    }
                                }
                                if let Some(p) = n.prefs {
                                    s.prefs = Some(p);
                                    log_parts.push("Prefs updated".into());
                                }
                                if let Some(url) = n.browse_to_url
                                    && !url.is_empty()
                                {
                                    let is_new = s.browse_to_url.as_deref() != Some(url.as_str());
                                    log_parts.push(format!("BrowseToURL={url}"));
                                    s.browse_to_url = Some(url.clone());
                                    if is_new {
                                        auto_open_url = Some(url);
                                    }
                                }
                                if let Some(init_st) = n.initial_status {
                                    s.ipn_state = init_st.backend_state.clone();
                                    s.status = Some(init_st);
                                    log_parts.push("InitialStatus".into());
                                }
                                if let Some(err) = n.err_message
                                    && !err.is_empty()
                                {
                                    log_parts.push(format!("Err={err}"));
                                }
                                if n.files_waiting.is_some() || !n.incoming_files.is_empty() {
                                    log_parts.push("FilesWaiting".into());
                                    trigger_refresh = true;
                                }
                                if n.login_finished.is_some() {
                                    log_parts.push("LoginFinished".into());
                                    trigger_refresh = true;
                                }
                                if n.suspended {
                                    log_parts.push("Suspended(auto-resuming)".into());
                                }
                            }
                            if let Some(url) = auto_open_url
                                && watch_cfg.read().unwrap().auto_open_auth_url
                            {
                                let _ = watch_app.opener().open_url(&url, None::<&str>);
                            }
                            if !log_parts.is_empty() {
                                push_event(&watch_snap, log_parts.join(" | "));
                            }
                            if trigger_refresh {
                                let _ = ref_tx.send(());
                            }
                            emit_and_sync(&watch_app, &watch_snap, &watch_cfg, &watch_tray);
                        })
                        .await;
                    if let Err(e) = res {
                        let _ = err_tx.send(e.to_string());
                    } else {
                        let _ = err_tx.send("IPN bus closed".into());
                    }
                });

                Some((client, stop_tx))
            }
            Err(e) => {
                {
                    let mut s = snap.write().unwrap();
                    s.available_pipes = endpoints;
                    s.connected_to_daemon = false;
                    s.last_error = Some(e.to_string());
                }
                emit_and_sync(app, snap, cfg, tray_state);
                None
            }
        }
    };

    let initial_bundled = daemon::detect_bundled_tailscaled();
    if let Some(ref info) = initial_bundled {
        let mut s = snap.write().unwrap();
        s.bundled_tailscaled_path = Some(info.path.to_string_lossy().to_string());
        s.bundled_tailscaled_version = info.version.clone();
    }

    if let Some((c, tx)) = connect_and_watch(
        &socket_override,
        &app,
        &snap,
        &cfg,
        &tray_state,
        &bus_err_tx,
        &refresh_req_tx,
    ) {
        let _ = refresh_all(&c, &app, &snap, &cfg, &tray_state, auto_receive, &download_dir, true).await;
        current_client = Some(c);
        watch_stop_tx = Some(tx);
    } else if socket_override.trim().is_empty()
        && cfg.read().unwrap().auto_start_bundled_daemon
        && let Some(info) = initial_bundled.clone()
    {
        let app_cfg = cfg.read().unwrap().clone();
        let start_res = managed_daemon.lock().unwrap().start(&info.path, &app_cfg);
        match start_res {
            Ok(pid) => {
                sync_managed_status(&snap, &managed_daemon);
                push_event(&snap, format!("Auto-started bundled tailscaled (PID {pid})"));
                let managed_sock = managed_daemon.lock().unwrap().socket_path.clone();
                let mut connected = false;
                for _ in 0..24 {
                    tokio::time::sleep(Duration::from_millis(250)).await;
                    if !managed_daemon.lock().unwrap().is_running() {
                        break;
                    }
                    let probe = if managed_sock.is_empty() { "" } else { managed_sock.as_str() };
                    if let Some((c, tx)) = connect_and_watch(
                        probe,
                        &app,
                        &snap,
                        &cfg,
                        &tray_state,
                        &bus_err_tx,
                        &refresh_req_tx,
                    ) {
                        let _ = refresh_all(&c, &app, &snap, &cfg, &tray_state, auto_receive, &download_dir, true).await;
                        current_client = Some(c);
                        watch_stop_tx = Some(tx);
                        connected = true;
                        set_toast(
                            &app,
                            &snap,
                            &cfg,
                            &tray_state,
                            ToastKind::Success,
                            format!("Built-in tailscaled started (PID {pid})"),
                        );
                        break;
                    }
                }
                sync_managed_status(&snap, &managed_daemon);
                if !connected {
                    let tail = managed_daemon.lock().unwrap().tail_log(8);
                    let msg = if tail.is_empty() {
                        "Built-in tailscaled failed to become ready".to_string()
                    } else {
                        format!("Built-in tailscaled error:\n{tail}")
                    };
                    snap.write().unwrap().last_error = Some(msg.clone());
                    set_toast(&app, &snap, &cfg, &tray_state, ToastKind::Error, msg);
                }
                spawn_daemon_info_refresh(app.clone(), snap.clone(), cfg.clone(), tray_state.clone());
            }
            Err(e) => {
                let msg = format!("Failed to start bundled tailscaled: {e}");
                snap.write().unwrap().last_error = Some(msg.clone());
                set_toast(&app, &snap, &cfg, &tray_state, ToastKind::Error, msg);
            }
        }
    }

    let mut tick = tokio::time::interval(Duration::from_secs(10));
    tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);

    loop {
        tokio::select! {
            _ = tick.tick() => {
                sync_managed_status(&snap, &managed_daemon);
                if let Some(c) = &current_client {
                    if let Err(e) = refresh_all(c, &app, &snap, &cfg, &tray_state, auto_receive, &download_dir, false).await {
                        tracing::warn!("refresh_all failed: {e}");
                        if let Some(tx) = watch_stop_tx.take() {
                            let _ = tx.send(true);
                        }
                        current_client = None;
                        {
                            let mut s = snap.write().unwrap();
                            s.connected_to_daemon = false;
                            s.last_error = Some(e.to_string());
                        }
                        emit_and_sync(&app, &snap, &cfg, &tray_state);
                    }
                } else if let Some((c, tx)) = connect_and_watch(&socket_override, &app, &snap, &cfg, &tray_state, &bus_err_tx, &refresh_req_tx) {
                    let _ = refresh_all(&c, &app, &snap, &cfg, &tray_state, auto_receive, &download_dir, true).await;
                    current_client = Some(c);
                    watch_stop_tx = Some(tx);
                }
            }
            Some(()) = refresh_req_rx.recv() => {
                if let Some(c) = &current_client {
                    let _ = refresh_all(c, &app, &snap, &cfg, &tray_state, auto_receive, &download_dir, false).await;
                }
            }
            Some(err_msg) = bus_err_rx.recv() => {
                if watch_stop_tx.is_some() {
                    push_event(&snap, format!("IPN bus stopped: {err_msg}"));
                    watch_stop_tx = None;
                    current_client = None;
                    {
                        let mut s = snap.write().unwrap();
                        s.connected_to_daemon = false;
                        s.last_error = Some(err_msg);
                    }
                    emit_and_sync(&app, &snap, &cfg, &tray_state);
                }
            }
            Some(cmd) = cmd_rx.recv() => {
                match cmd {
                    BackendCommand::NotifyToast { kind, text } => {
                        set_toast(&app, &snap, &cfg, &tray_state, kind, text);
                    }
                    BackendCommand::CheckAppUpdate {
                        manual,
                        auto_install,
                    } => {
                        updater_ctrl.check(manual, auto_install);
                    }
                    BackendCommand::InstallAppUpdate => {
                        updater_ctrl.install_now();
                    }
                    BackendCommand::CancelAppUpdate => {
                        updater_ctrl.cancel();
                    }
                    BackendCommand::SkipAppUpdateVersion(ver) => {
                        updater_ctrl.skip_version(ver);
                    }
                    BackendCommand::ClearBrowseUrl => {
                        snap.write().unwrap().browse_to_url = None;
                        emit_and_sync(&app, &snap, &cfg, &tray_state);
                    }
                    BackendCommand::RefreshDaemonInfo => {
                        sync_managed_status(&snap, &managed_daemon);
                        spawn_daemon_info_refresh(app.clone(), snap.clone(), cfg.clone(), tray_state.clone());
                    }
                    BackendCommand::StartBundledDaemon | BackendCommand::RestartBundledDaemon => {
                        let is_restart = matches!(cmd, BackendCommand::RestartBundledDaemon);
                        if is_restart {
                            if let Some(tx) = watch_stop_tx.take() {
                                let _ = tx.send(true);
                            }
                            if let Some(tx) = logtap_stop_tx.take() {
                                let _ = tx.send(true);
                            }
                            current_client = None;
                            managed_daemon.lock().unwrap().stop();
                            sync_managed_status(&snap, &managed_daemon);
                        }
                        let Some(info) = daemon::detect_bundled_tailscaled() else {
                            set_toast(&app, &snap, &cfg, &tray_state, ToastKind::Error, "Bundled tailscaled binary not found".into());
                            continue;
                        };
                        let app_cfg = cfg.read().unwrap().clone();
                        let start_res = managed_daemon.lock().unwrap().start(&info.path, &app_cfg);
                        match start_res {
                            Ok(pid) => {
                                sync_managed_status(&snap, &managed_daemon);
                                let managed_sock = managed_daemon.lock().unwrap().socket_path.clone();
                                let mut connected = false;
                                for _ in 0..24 {
                                    tokio::time::sleep(Duration::from_millis(250)).await;
                                    if !managed_daemon.lock().unwrap().is_running() {
                                        break;
                                    }
                                    let probe = if !socket_override.trim().is_empty() {
                                        socket_override.as_str()
                                    } else {
                                        managed_sock.as_str()
                                    };
                                    if let Some((c, tx)) = connect_and_watch(
                                        probe,
                                        &app,
                                        &snap,
                                        &cfg,
                                        &tray_state,
                                        &bus_err_tx,
                                        &refresh_req_tx,
                                    ) {
                                        let _ = refresh_all(&c, &app, &snap, &cfg, &tray_state, auto_receive, &download_dir, true).await;
                                        current_client = Some(c);
                                        watch_stop_tx = Some(tx);
                                        connected = true;
                                        break;
                                    }
                                }
                                sync_managed_status(&snap, &managed_daemon);
                                if connected {
                                    set_toast(
                                        &app,
                                        &snap,
                                        &cfg,
                                        &tray_state,
                                        ToastKind::Success,
                                        format!("Built-in tailscaled {} (PID {pid})", if is_restart { "restarted" } else { "started" }),
                                    );
                                } else {
                                    let tail = managed_daemon.lock().unwrap().tail_log(8);
                                    let msg = if tail.is_empty() {
                                        "Built-in tailscaled failed to connect".into()
                                    } else {
                                        format!("Built-in tailscaled error:\n{tail}")
                                    };
                                    snap.write().unwrap().last_error = Some(msg.clone());
                                    set_toast(&app, &snap, &cfg, &tray_state, ToastKind::Error, msg);
                                }
                                spawn_daemon_info_refresh(app.clone(), snap.clone(), cfg.clone(), tray_state.clone());
                            }
                            Err(e) => {
                                set_toast(&app, &snap, &cfg, &tray_state, ToastKind::Error, e.to_string());
                            }
                        }
                    }
                    BackendCommand::StopBundledDaemon => {
                        let managed_sock = managed_daemon.lock().unwrap().socket_path.clone();
                        let was_on_managed = {
                            let s = snap.read().unwrap();
                            s.pipe_path == managed_sock
                        };
                        managed_daemon.lock().unwrap().stop();
                        sync_managed_status(&snap, &managed_daemon);
                        if was_on_managed {
                            if let Some(tx) = watch_stop_tx.take() {
                                let _ = tx.send(true);
                            }
                            if let Some(tx) = logtap_stop_tx.take() {
                                let _ = tx.send(true);
                            }
                            current_client = None;
                            let mut s = snap.write().unwrap();
                            s.connected_to_daemon = false;
                            s.ipn_state = "NoState".to_string();
                        }
                        set_toast(&app, &snap, &cfg, &tray_state, ToastKind::Info, "Built-in tailscaled stopped".into());
                        spawn_daemon_info_refresh(app.clone(), snap.clone(), cfg.clone(), tray_state.clone());
                    }
                    BackendCommand::RunNetcheck => {
                        let (cli_path, use_be_cli) = {
                            let s = snap.read().unwrap();
                            (s.tailscale_cli_path.clone(), s.tailscale_cli_uses_be_cli)
                        };
                        let sock = if socket_override.trim().is_empty() {
                            let p = snap.read().unwrap().pipe_path.clone();
                            if p.is_empty() { None } else { Some(p) }
                        } else {
                            Some(socket_override.clone())
                        };
                        let a_bg = app.clone();
                        let s_bg = snap.clone();
                        let c_bg = cfg.clone();
                        let t_bg = tray_state.clone();
                        tokio::task::spawn_blocking(move || {
                            let Some(path) = cli_path else {
                                set_toast(&a_bg, &s_bg, &c_bg, &t_bg, ToastKind::Warning, "tailscale CLI not found".into());
                                return;
                            };
                            let cli = TailscaleCli {
                                path: PathBuf::from(path),
                                use_be_cli_env: use_be_cli,
                            };
                            match daemon::run_netcheck(&cli, sock.as_deref()) {
                                Ok(out) => {
                                    s_bg.write().unwrap().last_netcheck = Some(out);
                                    emit_and_sync(&a_bg, &s_bg, &c_bg, &t_bg);
                                }
                                Err(e) => {
                                    s_bg.write().unwrap().last_netcheck = Some(format!("Error: {e}"));
                                    set_toast(&a_bg, &s_bg, &c_bg, &t_bg, ToastKind::Error, e.to_string());
                                }
                            }
                        });
                    }
                    BackendCommand::StopLogTap => {
                        if let Some(tx) = logtap_stop_tx.take() {
                            let _ = tx.send(true);
                        }
                        snap.write().unwrap().logtap_active = false;
                        emit_and_sync(&app, &snap, &cfg, &tray_state);
                    }
                    BackendCommand::StartLogTap => {
                        let Some(c) = current_client.clone() else {
                            set_toast(&app, &snap, &cfg, &tray_state, ToastKind::Error, "Not connected to tailscaled".into());
                            continue;
                        };
                        if let Some(tx) = logtap_stop_tx.take() {
                            let _ = tx.send(true);
                        }
                        let (tx, rx) = watch::channel(false);
                        logtap_stop_tx = Some(tx);
                        {
                            let mut s = snap.write().unwrap();
                            s.logtap_active = true;
                            s.logtap_lines.clear();
                        }
                        emit_and_sync(&app, &snap, &cfg, &tray_state);
                        let a_bg = app.clone();
                        let s_bg = snap.clone();
                        let c_bg = cfg.clone();
                        let t_bg = tray_state.clone();
                        tokio::spawn(async move {
                            let res = c.logtap(rx, |line| {
                                {
                                    let mut s = s_bg.write().unwrap();
                                    s.logtap_lines.push(line);
                                    if s.logtap_lines.len() > 500 {
                                        let drain = s.logtap_lines.len() - 500;
                                        s.logtap_lines.drain(0..drain);
                                    }
                                }
                                emit_and_sync(&a_bg, &s_bg, &c_bg, &t_bg);
                            }).await;
                            {
                                let mut s = s_bg.write().unwrap();
                                s.logtap_active = false;
                                if let Err(e) = res {
                                    s.logtap_lines.push(format!("[logtap error] {e}"));
                                }
                            }
                            emit_and_sync(&a_bg, &s_bg, &c_bg, &t_bg);
                        });
                    }
                    BackendCommand::SetAutoReceive { enabled, dir } => {
                        auto_receive = enabled;
                        download_dir = PathBuf::from(dir);
                    }
                    BackendCommand::SetSocketOverride(new_override) => {
                        socket_override = new_override;
                        if let Some(tx) = watch_stop_tx.take() {
                            let _ = tx.send(true);
                        }
                        if let Some(tx) = logtap_stop_tx.take() {
                            let _ = tx.send(true);
                        }
                        current_client = None;
                        if let Some((c, tx)) = connect_and_watch(&socket_override, &app, &snap, &cfg, &tray_state, &bus_err_tx, &refresh_req_tx) {
                            let path_label = c.pipe_path().to_string();
                            let _ = refresh_all(&c, &app, &snap, &cfg, &tray_state, auto_receive, &download_dir, true).await;
                            current_client = Some(c);
                            watch_stop_tx = Some(tx);
                            set_toast(&app, &snap, &cfg, &tray_state, ToastKind::Success, format!("Connected: {path_label}"));
                        } else {
                            set_toast(&app, &snap, &cfg, &tray_state, ToastKind::Error, "Failed to connect to LocalAPI endpoint".into());
                        }
                        spawn_daemon_info_refresh(app.clone(), snap.clone(), cfg.clone(), tray_state.clone());
                    }
                    BackendCommand::RefreshAll => {
                        spawn_daemon_info_refresh(app.clone(), snap.clone(), cfg.clone(), tray_state.clone());
                        if let Some(c) = &current_client {
                            if let Err(e) = refresh_all(c, &app, &snap, &cfg, &tray_state, auto_receive, &download_dir, true).await {
                                set_toast(&app, &snap, &cfg, &tray_state, ToastKind::Error, e.to_string());
                            }
                        } else if let Some((c, tx)) = connect_and_watch(&socket_override, &app, &snap, &cfg, &tray_state, &bus_err_tx, &refresh_req_tx) {
                            let _ = refresh_all(&c, &app, &snap, &cfg, &tray_state, auto_receive, &download_dir, true).await;
                            current_client = Some(c);
                            watch_stop_tx = Some(tx);
                        }
                    }
                    other => {
                        let Some(c) = current_client.clone() else {
                            set_toast(&app, &snap, &cfg, &tray_state, ToastKind::Error, "Not connected to tailscaled".into());
                            continue;
                        };
                        handle_daemon_cmd(c, other, &app, &snap, &cfg, &tray_state, auto_receive, &download_dir, &mut transfer_seq).await;
                    }
                }
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
async fn handle_daemon_cmd(
    c: LocalApiClient,
    cmd: BackendCommand,
    app: &AppHandle,
    snap: &Arc<RwLock<BackendSnapshot>>,
    cfg: &Arc<RwLock<AppConfig>>,
    tray_state: &Arc<TrayState>,
    auto_receive: bool,
    download_dir: &Path,
    transfer_seq: &mut u64,
) {
    let report = |res: anyhow::Result<()>, ok_msg: Option<&str>| match res {
        Ok(()) => {
            if let Some(m) = ok_msg {
                set_toast(app, snap, cfg, tray_state, ToastKind::Success, m.to_string());
            }
        }
        Err(e) => {
            push_event(snap, format!("Error: {e}"));
            set_toast(app, snap, cfg, tray_state, ToastKind::Error, e.to_string());
        }
    };

    match cmd {
        BackendCommand::Connect => {
            let r = c.edit_prefs(&MaskedPrefs::want_running(true)).await.map(|_| ()).map_err(Into::into);
            report(r, None);
            let _ = refresh_all(&c, app, snap, cfg, tray_state, auto_receive, download_dir, false).await;
        }
        BackendCommand::Disconnect => {
            let r = c.edit_prefs(&MaskedPrefs::want_running(false)).await.map(|_| ()).map_err(Into::into);
            report(r, None);
            let _ = refresh_all(&c, app, snap, cfg, tray_state, auto_receive, download_dir, false).await;
        }
        BackendCommand::LoginInteractive => {
            let r = c.login_interactive().await.map_err(Into::into);
            report(r, Some("Interactive login requested"));
        }
        BackendCommand::HeadscaleConnect(req) => {
            snap.write().unwrap().browse_to_url = None;
            let has_existing_profile = {
                let s = snap.read().unwrap();
                !s.profiles.is_empty() || s.current_profile.is_some()
            };
            let res: anyhow::Result<()> = async {
                if req.create_new_profile && has_existing_profile {
                    c.add_profile().await?;
                }
                let mut advertise_routes = Vec::new();
                if req.advertise_exit_node {
                    advertise_routes.push("0.0.0.0/0".into());
                    advertise_routes.push("::/0".into());
                }
                let mut control_url = AppConfig::normalize_control_url(&req.control_url);
                if control_url.is_empty() {
                    control_url = "https://controlplane.tailscale.com".to_string();
                }
                let prefs = Prefs {
                    control_url,
                    want_running: true,
                    corp_dns: req.corp_dns,
                    route_all: req.route_all,
                    hostname: req.hostname.trim().to_string(),
                    profile_name: req.profile_name.trim().to_string(),
                    advertise_tags: req.advertise_tags,
                    advertise_routes,
                    ..Default::default()
                };
                let opts = StartOptions {
                    update_prefs: Some(prefs),
                    auth_key: req.auth_key.trim().to_string(),
                    ..Default::default()
                };
                c.start(&opts).await?;
                if req.auth_key.trim().is_empty() {
                    c.login_interactive().await?;
                }
                Ok(())
            }
            .await;
            report(res, Some("Connection started"));
            let _ = refresh_all(&c, app, snap, cfg, tray_state, auto_receive, download_dir, false).await;
        }
        BackendCommand::Logout => {
            let r = c.logout().await.map_err(Into::into);
            report(r, Some("Logged out"));
            let _ = refresh_all(&c, app, snap, cfg, tray_state, auto_receive, download_dir, false).await;
        }
        BackendCommand::ResetAuth => {
            let r = c.reset_auth().await.map_err(Into::into);
            report(r, Some("Auth state reset"));
            let _ = refresh_all(&c, app, snap, cfg, tray_state, auto_receive, download_dir, false).await;
        }
        BackendCommand::SetExpirySooner(ts) => {
            let r = c.set_expiry_sooner(ts).await.map_err(Into::into);
            report(r, Some("Key expiry updated"));
            let _ = refresh_all(&c, app, snap, cfg, tray_state, auto_receive, download_dir, false).await;
        }
        BackendCommand::DisconnectControl => {
            let r = c.disconnect_control().await.map_err(Into::into);
            report(r, Some("Control disconnected"));
        }
        BackendCommand::ReloadConfig => match c.reload_config().await {
            Ok(resp) => {
                if resp.err.is_empty() {
                    set_toast(app, snap, cfg, tray_state, ToastKind::Success, format!("Config reloaded: {}", resp.reloaded));
                } else {
                    set_toast(app, snap, cfg, tray_state, ToastKind::Warning, resp.err);
                }
            }
            Err(e) => set_toast(app, snap, cfg, tray_state, ToastKind::Error, e.to_string()),
        },
        BackendCommand::AddProfile => {
            let r = c.add_profile().await.map_err(Into::into);
            report(r, Some("New profile created"));
            let _ = refresh_all(&c, app, snap, cfg, tray_state, auto_receive, download_dir, false).await;
        }
        BackendCommand::SwitchProfile(id) => {
            let r = c.switch_profile(&id).await.map_err(Into::into);
            report(r, Some("Switched profile"));
            let _ = refresh_all(&c, app, snap, cfg, tray_state, auto_receive, download_dir, false).await;
        }
        BackendCommand::DeleteProfile(id) => {
            let r = c.delete_profile(&id).await.map_err(Into::into);
            report(r, Some("Profile deleted"));
            let _ = refresh_all(&c, app, snap, cfg, tray_state, auto_receive, download_dir, false).await;
        }
        BackendCommand::TogglePinDevice(id) => {
            let mut pins = snap.read().unwrap().pins.clone();
            if let Some(idx) = pins.devices.iter().position(|d| d.id == id) {
                pins.devices.remove(idx);
            } else {
                pins.devices.push(PinnedDevice { id });
            }
            match c.set_pins(&PinSetRequest { pins, devices_set: true, ..Default::default() }).await {
                Ok(updated) => {
                    snap.write().unwrap().pins = updated;
                    emit_and_sync(app, snap, cfg, tray_state);
                }
                Err(e) => set_toast(app, snap, cfg, tray_state, ToastKind::Error, e.to_string()),
            }
        }
        BackendCommand::TogglePinExitNode(id) => {
            let mut pins = snap.read().unwrap().pins.clone();
            if let Some(idx) = pins.exit_nodes.iter().position(|d| d.id == id) {
                pins.exit_nodes.remove(idx);
            } else {
                pins.exit_nodes.push(PinnedExitNode { id });
            }
            match c.set_pins(&PinSetRequest { pins, exit_nodes_set: true, ..Default::default() }).await {
                Ok(updated) => {
                    snap.write().unwrap().pins = updated;
                    emit_and_sync(app, snap, cfg, tray_state);
                }
                Err(e) => set_toast(app, snap, cfg, tray_state, ToastKind::Error, e.to_string()),
            }
        }
        BackendCommand::SetExitNode(id) => {
            let r = c.edit_prefs(&MaskedPrefs::exit_node_id(id)).await.map(|_| ()).map_err(Into::into);
            report(r, Some("Exit node updated"));
            let _ = refresh_all(&c, app, snap, cfg, tray_state, auto_receive, download_dir, false).await;
        }
        BackendCommand::SetExitNodeIp(ip) => {
            let r = c.edit_prefs(&MaskedPrefs::exit_node_ip(ip)).await.map(|_| ()).map_err(Into::into);
            report(r, Some("Exit node IP updated"));
            let _ = refresh_all(&c, app, snap, cfg, tray_state, auto_receive, download_dir, false).await;
        }
        BackendCommand::SetAutoExitNode(enabled) => {
            let expr = if enabled { "any" } else { "" };
            let r = c.edit_prefs(&MaskedPrefs::auto_exit_node(expr)).await.map(|_| ()).map_err(Into::into);
            report(r, Some(if enabled { "Auto exit node enabled" } else { "Auto exit node disabled" }));
            let _ = refresh_all(&c, app, snap, cfg, tray_state, auto_receive, download_dir, false).await;
        }
        BackendCommand::ToggleExitNodeEnabled(enabled) => {
            let r = c.set_use_exit_node_enabled(enabled).await.map_err(Into::into);
            report(r, None);
            let _ = refresh_all(&c, app, snap, cfg, tray_state, auto_receive, download_dir, false).await;
        }
        BackendCommand::ClearExitNode => {
            let r = c.edit_prefs(&MaskedPrefs::clear_exit_node()).await.map(|_| ()).map_err(Into::into);
            report(r, Some("Exit node disabled"));
            let _ = refresh_all(&c, app, snap, cfg, tray_state, auto_receive, download_dir, false).await;
        }
        BackendCommand::SuggestExitNode => match c.suggest_exit_node().await {
            Ok(sug) => {
                snap.write().unwrap().suggested_exit_node = if sug.id.is_empty() { None } else { Some(sug.clone()) };
                let msg = if sug.id.is_empty() {
                    "No exit node suggestion available".into()
                } else {
                    format!("Suggested: {} ({})", sug.name, sug.id)
                };
                set_toast(app, snap, cfg, tray_state, ToastKind::Info, msg);
            }
            Err(e) => set_toast(app, snap, cfg, tray_state, ToastKind::Error, e.to_string()),
        },
        BackendCommand::SuggestExitNodeProbe => {
            let a_bg = app.clone();
            let s_bg = snap.clone();
            let c_bg = cfg.clone();
            let t_bg = tray_state.clone();
            tokio::spawn(async move {
                match c.suggest_exit_node_probe(true).await {
                    Ok(sug) => {
                        s_bg.write().unwrap().suggested_exit_node = if sug.id.is_empty() { None } else { Some(sug.clone()) };
                        let msg = if sug.id.is_empty() {
                            "No reachable exit node suggested".into()
                        } else {
                            format!("Suggested: {} ({})", sug.name, sug.id)
                        };
                        set_toast(&a_bg, &s_bg, &c_bg, &t_bg, ToastKind::Info, msg);
                    }
                    Err(e) => set_toast(&a_bg, &s_bg, &c_bg, &t_bg, ToastKind::Error, e.to_string()),
                }
            });
        }
        BackendCommand::RunRouteCheck => {
            let a_bg = app.clone();
            let s_bg = snap.clone();
            let c_bg = cfg.clone();
            let t_bg = tray_state.clone();
            tokio::spawn(async move {
                match c.routecheck().await {
                    Ok(v) => {
                        s_bg.write().unwrap().last_routecheck = Some(serde_json::to_string_pretty(&v).unwrap_or_default());
                        emit_and_sync(&a_bg, &s_bg, &c_bg, &t_bg);
                    }
                    Err(e) => {
                        s_bg.write().unwrap().last_routecheck = Some(format!("Error: {e}"));
                        set_toast(&a_bg, &s_bg, &c_bg, &t_bg, ToastKind::Error, e.to_string());
                    }
                }
            });
        }
        BackendCommand::SetAllowLanAccess(val) => {
            let r = c.edit_prefs(&MaskedPrefs::exit_node_allow_lan_access(val)).await.map(|_| ()).map_err(Into::into);
            report(r, None);
            let _ = refresh_all(&c, app, snap, cfg, tray_state, auto_receive, download_dir, false).await;
        }
        BackendCommand::SetAdvertiseExitNode(enable) => {
            let current_routes = snap.read().unwrap().prefs.as_ref().map(|p| p.subnet_routes()).unwrap_or_default();
            let mut next = current_routes;
            if enable {
                next.push("0.0.0.0/0".into());
                next.push("::/0".into());
            }
            let r = c.edit_prefs(&MaskedPrefs::advertise_routes(next)).await.map(|_| ()).map_err(Into::into);
            report(r, Some(if enable { "Advertising exit node" } else { "Stopped advertising exit node" }));
            let _ = refresh_all(&c, app, snap, cfg, tray_state, auto_receive, download_dir, false).await;
        }
        BackendCommand::SetAdvertiseRoutes(subnet_routes) => {
            let adv_exit = snap.read().unwrap().prefs.as_ref().is_some_and(|p| p.is_advertising_exit_node());
            let mut next: Vec<String> = subnet_routes
                .into_iter()
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty() && s != "0.0.0.0/0" && s != "::/0")
                .collect();
            if adv_exit {
                next.push("0.0.0.0/0".into());
                next.push("::/0".into());
            }
            let r = c.edit_prefs(&MaskedPrefs::advertise_routes(next)).await.map(|_| ()).map_err(Into::into);
            report(r, Some("Advertised routes updated"));
            let _ = refresh_all(&c, app, snap, cfg, tray_state, auto_receive, download_dir, false).await;
        }
        BackendCommand::PatchPrefs(mp) => {
            let r = c.edit_prefs(&mp).await.map(|_| ()).map_err(Into::into);
            report(r, None);
            let _ = refresh_all(&c, app, snap, cfg, tray_state, auto_receive, download_dir, false).await;
        }
        BackendCommand::ApplyServeConfig(sc) => {
            let etag = snap.read().unwrap().serve_etag.clone();
            let r = c.set_serve_config(&sc, etag.as_deref()).await.map_err(Into::into);
            report(r, Some("Serve config updated"));
            let _ = refresh_all(&c, app, snap, cfg, tray_state, auto_receive, download_dir, false).await;
        }
        BackendCommand::ResetServeConfig => {
            let etag = snap.read().unwrap().serve_etag.clone();
            let r = c.set_serve_config(&ServeConfig::default(), etag.as_deref()).await.map_err(Into::into);
            report(r, Some("Serve config reset"));
            let _ = refresh_all(&c, app, snap, cfg, tray_state, auto_receive, download_dir, false).await;
        }
        BackendCommand::QueryFunnelFeature => match c.query_feature("funnel").await {
            Ok(v) => {
                snap.write().unwrap().funnel_query_result = Some(serde_json::to_string_pretty(&v).unwrap_or_default());
                emit_and_sync(app, snap, cfg, tray_state);
            }
            Err(e) => {
                snap.write().unwrap().funnel_query_result = Some(format!("Error: {e}"));
                set_toast(app, snap, cfg, tray_state, ToastKind::Error, e.to_string());
            }
        },
        BackendCommand::DriveAddShare { name, path } => {
            let r = c.drive_set_share(&DriveShare { name, path, as_user: String::new() }).await.map_err(Into::into);
            report(r, Some("Share added"));
            let _ = refresh_all(&c, app, snap, cfg, tray_state, auto_receive, download_dir, false).await;
        }
        BackendCommand::DriveRenameShare { old_name, new_name } => {
            let r = c.drive_rename_share(&old_name, &new_name).await.map_err(Into::into);
            report(r, Some("Share renamed"));
            let _ = refresh_all(&c, app, snap, cfg, tray_state, auto_receive, download_dir, false).await;
        }
        BackendCommand::DriveRemoveShare(name) => {
            let r = c.drive_remove_share(&name).await.map_err(Into::into);
            report(r, Some("Share removed"));
            let _ = refresh_all(&c, app, snap, cfg, tray_state, auto_receive, download_dir, false).await;
        }
        BackendCommand::PingPeer { ip, ping_type, size } => {
            let pt = parse_ping_type(&ping_type);
            let a_bg = app.clone();
            let s_bg = snap.clone();
            let c_bg = cfg.clone();
            let t_bg = tray_state.clone();
            tokio::spawn(async move {
                let entry = match c.ping(&ip, pt, size).await {
                    Ok(r) => PingHistoryEntry {
                        timestamp: now_hms(),
                        target_ip: ip,
                        ping_type: pt.as_str().to_string(),
                        ok: r.err.is_empty(),
                        error: if r.err.is_empty() { None } else { Some(r.err.clone()) },
                        result: Some(r),
                    },
                    Err(e) => PingHistoryEntry {
                        timestamp: now_hms(),
                        target_ip: ip,
                        ping_type: pt.as_str().to_string(),
                        ok: false,
                        result: None,
                        error: Some(e.to_string()),
                    },
                };
                {
                    let mut s = s_bg.write().unwrap();
                    s.ping_history.insert(0, entry);
                    s.ping_history.truncate(50);
                }
                emit_and_sync(&a_bg, &s_bg, &c_bg, &t_bg);
            });
        }
        BackendCommand::RunWhoIs(addr) => {
            let a_bg = app.clone();
            let s_bg = snap.clone();
            let c_bg = cfg.clone();
            let t_bg = tray_state.clone();
            tokio::spawn(async move {
                let view = match c.whois(&addr).await {
                    Ok(w) => WhoIsView {
                        addr,
                        ok: true,
                        data: Some(w),
                        error: None,
                    },
                    Err(e) => WhoIsView {
                        addr,
                        ok: false,
                        data: None,
                        error: Some(e.to_string()),
                    },
                };
                s_bg.write().unwrap().last_whois = Some(view);
                emit_and_sync(&a_bg, &s_bg, &c_bg, &t_bg);
            });
        }
        BackendCommand::RunDnsQuery { name, qtype } => {
            let a_bg = app.clone();
            let s_bg = snap.clone();
            let c_bg = cfg.clone();
            let t_bg = tray_state.clone();
            tokio::spawn(async move {
                let view = match c.dns_query(&name, &qtype).await {
                    Ok(resp) => match decode_dns_query_bytes(&resp.bytes) {
                        Ok(msg) => DnsQueryResultView {
                            name,
                            qtype,
                            ok: true,
                            rcode: msg.rcode_name().to_string(),
                            answers: msg
                                .answers
                                .into_iter()
                                .map(|a| DecodedDnsAnswerDto {
                                    name: a.name,
                                    rtype: a.rtype,
                                    ttl: a.ttl,
                                    data: a.data,
                                })
                                .collect(),
                            error: None,
                            resolvers: resp.resolvers,
                        },
                        Err(e) => DnsQueryResultView {
                            name,
                            qtype,
                            ok: false,
                            rcode: String::new(),
                            answers: Vec::new(),
                            error: Some(e),
                            resolvers: resp.resolvers,
                        },
                    },
                    Err(e) => DnsQueryResultView {
                        name,
                        qtype,
                        ok: false,
                        rcode: String::new(),
                        answers: Vec::new(),
                        error: Some(e.to_string()),
                        resolvers: Vec::new(),
                    },
                };
                s_bg.write().unwrap().last_dns_query = Some(view);
                emit_and_sync(&a_bg, &s_bg, &c_bg, &t_bg);
            });
        }
        BackendCommand::CheckCertStatus(domain) => match c.cert_status(&domain).await {
            Ok(cs) => {
                snap.write().unwrap().last_cert_status = Some(cs);
                emit_and_sync(app, snap, cfg, tray_state);
            }
            Err(e) => set_toast(app, snap, cfg, tray_state, ToastKind::Error, e.to_string()),
        },
        BackendCommand::FetchCert { domain, kind, save_dir } => {
            let a_bg = app.clone();
            let s_bg = snap.clone();
            let c_bg = cfg.clone();
            let t_bg = tray_state.clone();
            tokio::spawn(async move {
                match c.cert_pem(&domain, &kind).await {
                    Ok(bytes) => {
                        let ext = match kind.as_str() {
                            "key" => "key",
                            "pair" => "pem",
                            _ => "crt",
                        };
                        let dest = PathBuf::from(&save_dir).join(format!("{domain}.{ext}"));
                        match tokio::fs::write(&dest, bytes).await {
                            Ok(()) => set_toast(&a_bg, &s_bg, &c_bg, &t_bg, ToastKind::Success, format!("Saved: {}", dest.display())),
                            Err(e) => set_toast(&a_bg, &s_bg, &c_bg, &t_bg, ToastKind::Error, e.to_string()),
                        }
                    }
                    Err(e) => set_toast(&a_bg, &s_bg, &c_bg, &t_bg, ToastKind::Error, e.to_string()),
                }
            });
        }
        BackendCommand::LoadTkaLog => match c.tka_log(50).await {
            Ok(v) => {
                snap.write().unwrap().tka_log = Some(serde_json::to_string_pretty(&v).unwrap_or_default());
                emit_and_sync(app, snap, cfg, tray_state);
            }
            Err(e) => set_toast(app, snap, cfg, tray_state, ToastKind::Error, e.to_string()),
        },
        BackendCommand::TkaSignNode(node_key) => {
            let r = c.tka_sign(&node_key).await.map_err(Into::into);
            report(r, Some("Node signed"));
            let _ = refresh_all(&c, app, snap, cfg, tray_state, auto_receive, download_dir, false).await;
        }
        BackendCommand::ReloadSysPolicy => match c.reload_syspolicy(None).await {
            Ok(v) => {
                snap.write().unwrap().syspolicy = Some(v);
                set_toast(app, snap, cfg, tray_state, ToastKind::Success, "SysPolicy reloaded".into());
            }
            Err(e) => set_toast(app, snap, cfg, tray_state, ToastKind::Error, e.to_string()),
        },
        BackendCommand::FetchMetrics { internal } => {
            let res = if internal { c.debug_metrics().await } else { c.user_metrics().await };
            match res {
                Ok(text) => {
                    snap.write().unwrap().last_metrics = Some(MetricsView { internal, text });
                    emit_and_sync(app, snap, cfg, tray_state);
                }
                Err(e) => set_toast(app, snap, cfg, tray_state, ToastKind::Error, e.to_string()),
            }
        }
        BackendCommand::FetchPortmap => match c.debug_portmap().await {
            Ok(text) => {
                snap.write().unwrap().last_portmap = Some(text);
                emit_and_sync(app, snap, cfg, tray_state);
            }
            Err(e) => {
                snap.write().unwrap().last_portmap = Some(format!("Error: {e}"));
                emit_and_sync(app, snap, cfg, tray_state);
            }
        },
        BackendCommand::FetchPacketFilters => match c.debug_packet_filter_rules().await {
            Ok(text) => {
                snap.write().unwrap().last_packet_filters = Some(text);
                emit_and_sync(app, snap, cfg, tray_state);
            }
            Err(e) => set_toast(app, snap, cfg, tray_state, ToastKind::Error, e.to_string()),
        },
        BackendCommand::FetchPeerEndpoints(ip) => match c.debug_peer_endpoint_changes(&ip).await {
            Ok(text) => {
                snap.write().unwrap().last_peer_endpoints = Some(PeerEndpointsView { ip, text });
                emit_and_sync(app, snap, cfg, tray_state);
            }
            Err(e) => set_toast(app, snap, cfg, tray_state, ToastKind::Error, e.to_string()),
        },
        BackendCommand::SetComponentDebug { component, secs } => {
            match c.set_component_debug_logging(&component, secs).await {
                Ok(resp) if resp.error.is_empty() => {
                    set_toast(app, snap, cfg, tray_state, ToastKind::Success, format!("Debug logging: {component} ({secs}s)"));
                }
                Ok(resp) => set_toast(app, snap, cfg, tray_state, ToastKind::Warning, resp.error),
                Err(e) => set_toast(app, snap, cfg, tray_state, ToastKind::Error, e.to_string()),
            }
        }
        BackendCommand::SendFile { stable_id, peer_name, file_path } => {
            let path = PathBuf::from(&file_path);
            let id = *transfer_seq;
            *transfer_seq += 1;
            let file_name = path.file_name().and_then(|n| n.to_str()).unwrap_or("file").to_string();
            let total_bytes = std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
            {
                let mut s = snap.write().unwrap();
                s.transfers.insert(0, TransferItem {
                    id,
                    direction: TransferDirection::Send,
                    peer_name: peer_name.clone(),
                    file_name: file_name.clone(),
                    bytes_done: 0,
                    total_bytes,
                    status: TransferStatus::InProgress,
                });
            }
            emit_and_sync(app, snap, cfg, tray_state);

            let a_bg = app.clone();
            let s_bg = snap.clone();
            let c_bg = cfg.clone();
            let t_bg = tray_state.clone();
            tokio::spawn(async move {
                let pa = a_bg.clone();
                let ps = s_bg.clone();
                let pc = c_bg.clone();
                let pt = t_bg.clone();
                let cb = Arc::new(move |done: u64, total: u64| {
                    {
                        let mut s = ps.write().unwrap();
                        if let Some(item) = s.transfers.iter_mut().find(|t| t.id == id) {
                            item.bytes_done = done;
                            item.total_bytes = total;
                        }
                    }
                    let _ = pa.emit(SNAPSHOT_EVENT, &ps.read().unwrap().clone());
                    let _ = (&pc, &pt);
                });
                let res = c.put_file(&stable_id, &path, Some(cb)).await;
                {
                    let mut s = s_bg.write().unwrap();
                    if let Some(item) = s.transfers.iter_mut().find(|t| t.id == id) {
                        match &res {
                            Ok(()) => {
                                item.bytes_done = item.total_bytes;
                                item.status = TransferStatus::Done;
                            }
                            Err(e) => {
                                item.status = TransferStatus::Failed { error: e.to_string() };
                            }
                        }
                    }
                }
                match res {
                    Ok(()) => set_toast(&a_bg, &s_bg, &c_bg, &t_bg, ToastKind::Success, format!("Sent {file_name} → {peer_name}")),
                    Err(e) => set_toast(&a_bg, &s_bg, &c_bg, &t_bg, ToastKind::Error, format!("Send failed: {e}")),
                }
            });
        }
        BackendCommand::DownloadWaitingFile { name, dest_dir, delete_after } => {
            let dest_root = PathBuf::from(&dest_dir);
            let dest = dest_root.join(&name);
            let id = *transfer_seq;
            *transfer_seq += 1;
            let total_bytes = snap.read().unwrap().waiting_files.iter().find(|w| w.name == name).map(|w| w.size.max(0) as u64).unwrap_or(0);
            {
                let mut s = snap.write().unwrap();
                s.transfers.insert(0, TransferItem {
                    id,
                    direction: TransferDirection::Receive,
                    peer_name: "Taildrop".into(),
                    file_name: name.clone(),
                    bytes_done: 0,
                    total_bytes,
                    status: TransferStatus::InProgress,
                });
            }
            emit_and_sync(app, snap, cfg, tray_state);

            let a_bg = app.clone();
            let s_bg = snap.clone();
            let c_bg = cfg.clone();
            let t_bg = tray_state.clone();
            tokio::spawn(async move {
                let res = c.download_waiting_file(&name, &dest).await;
                {
                    let mut s = s_bg.write().unwrap();
                    if let Some(item) = s.transfers.iter_mut().find(|t| t.id == id) {
                        match &res {
                            Ok(written) => {
                                item.bytes_done = *written;
                                item.total_bytes = (*written).max(item.total_bytes);
                                item.status = TransferStatus::Done;
                            }
                            Err(e) => {
                                item.status = TransferStatus::Failed { error: e.to_string() };
                            }
                        }
                    }
                }
                match res {
                    Ok(_) => {
                        if delete_after {
                            let _ = c.delete_waiting_file(&name).await;
                        }
                        set_toast(&a_bg, &s_bg, &c_bg, &t_bg, ToastKind::Success, format!("Saved: {}", dest.display()));
                        let _ = refresh_all(&c, &a_bg, &s_bg, &c_bg, &t_bg, auto_receive, &dest_root, false).await;
                    }
                    Err(e) => set_toast(&a_bg, &s_bg, &c_bg, &t_bg, ToastKind::Error, format!("Download failed: {e}")),
                }
            });
        }
        BackendCommand::DeleteWaitingFile(name) => {
            let r = c.delete_waiting_file(&name).await.map_err(Into::into);
            report(r, Some("File deleted"));
            let _ = refresh_all(&c, app, snap, cfg, tray_state, auto_receive, download_dir, false).await;
        }
        BackendCommand::GenerateBugReport(note) => {
            let n = if note.trim().is_empty() { None } else { Some(note.as_str()) };
            match c.bugreport(n).await {
                Ok(id) => {
                    snap.write().unwrap().last_bug_report = Some(id.clone());
                    set_toast(app, snap, cfg, tray_state, ToastKind::Success, format!("Bug report: {id}"));
                }
                Err(e) => set_toast(app, snap, cfg, tray_state, ToastKind::Error, e.to_string()),
            }
        }
        _ => {}
    }
}
