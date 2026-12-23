//! Automatic software update engine powered by `tauri-plugin-updater`.
//!
//! Periodically checks GitHub Releases (`latest.json`), verifies minisign
//! signatures against the embedded public key, downloads the platform update
//! package with throttled progress events, cleanly stops any managed bundled
//! `tailscaled`, installs the update, and restarts into the new version.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use std::time::{Duration, Instant};

use chrono::Local;
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Url};
use tauri_plugin_updater::UpdaterExt;
use tokio::sync::{mpsc, watch};

use crate::backend::{
    BackendCommand, BackendSnapshot, ToastKind, emit_and_sync, push_event, set_toast,
};
use crate::config::AppConfig;
use crate::daemon::ManagedDaemon;
use crate::tray::TrayState;

pub const DEFAULT_UPDATE_ENDPOINT: &str =
    "https://github.com/smellgamed3/tailscale-rust-ui/releases/latest/download/latest.json";
pub const RELEASES_PAGE_URL: &str = "https://github.com/smellgamed3/tailscale-rust-ui/releases";
pub const AUTO_INSTALL_COUNTDOWN_SECS: u32 = 5;
const STARTUP_CHECK_DELAY: Duration = Duration::from_secs(15);
const HEARTBEAT_INTERVAL: Duration = Duration::from_secs(60);
const ERROR_RETRY_INTERVAL: Duration = Duration::from_secs(10 * 60);
const PROGRESS_EMIT_INTERVAL: Duration = Duration::from_millis(200);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum AppUpdatePhase {
    #[default]
    Idle,
    Checking,
    UpToDate,
    Available,
    Downloading,
    Installing,
    Restarting,
    Error,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppUpdateStatus {
    pub current_version: String,
    pub phase: AppUpdatePhase,
    pub latest_version: Option<String>,
    pub release_notes: Option<String>,
    pub release_date: Option<String>,
    pub downloaded_bytes: u64,
    pub total_bytes: Option<u64>,
    pub countdown_secs: Option<u32>,
    pub last_checked_at: Option<String>,
    pub error: Option<String>,
    pub auto_apply_pending: bool,
}

impl Default for AppUpdateStatus {
    fn default() -> Self {
        Self::initial()
    }
}

impl AppUpdateStatus {
    pub fn initial() -> Self {
        Self {
            current_version: env!("CARGO_PKG_VERSION").to_string(),
            phase: AppUpdatePhase::Idle,
            latest_version: None,
            release_notes: None,
            release_date: None,
            downloaded_bytes: 0,
            total_bytes: None,
            countdown_secs: None,
            last_checked_at: None,
            error: None,
            auto_apply_pending: false,
        }
    }
}

pub enum UpdaterAction {
    Check { manual: bool, force_install: bool },
    InstallNow,
    Cancel,
    SkipVersion(String),
}

#[derive(Clone)]
pub struct UpdaterController {
    cmd_tx: mpsc::UnboundedSender<UpdaterAction>,
    cancel_tx: Arc<Mutex<Option<watch::Sender<bool>>>>,
    install_now_tx: Arc<Mutex<Option<watch::Sender<bool>>>>,
    busy: Arc<AtomicBool>,
}

impl UpdaterController {
    pub fn check(&self, manual: bool, force_install: bool) {
        let _ = self.cmd_tx.send(UpdaterAction::Check {
            manual,
            force_install,
        });
    }

    pub fn install_now(&self) {
        if let Some(tx) = self.install_now_tx.lock().unwrap().as_ref() {
            let _ = tx.send(true);
            return;
        }
        if !self.busy.load(Ordering::SeqCst) {
            let _ = self.cmd_tx.send(UpdaterAction::InstallNow);
        }
    }

    pub fn cancel(&self) {
        if let Some(tx) = self.cancel_tx.lock().unwrap().as_ref() {
            let _ = tx.send(true);
        }
        let _ = self.cmd_tx.send(UpdaterAction::Cancel);
    }

    pub fn skip_version(&self, version: String) {
        if let Some(tx) = self.cancel_tx.lock().unwrap().as_ref() {
            let _ = tx.send(true);
        }
        let _ = self.cmd_tx.send(UpdaterAction::SkipVersion(version));
    }
}

pub fn resolve_endpoints(cfg: &AppConfig) -> anyhow::Result<Vec<Url>> {
    let raw = cfg.app_update_endpoint_override.trim();
    let target = if raw.is_empty() {
        DEFAULT_UPDATE_ENDPOINT
    } else {
        raw
    };
    let parsed = Url::parse(target).map_err(|e| anyhow::anyhow!("Invalid update endpoint URL: {e}"))?;
    match parsed.scheme() {
        "http" | "https" => Ok(vec![parsed]),
        scheme => anyhow::bail!("Unsupported update endpoint scheme: {scheme}"),
    }
}

pub fn resolve_proxy(cfg: &AppConfig) -> anyhow::Result<Option<Url>> {
    let raw = cfg.app_update_proxy.trim();
    if raw.is_empty() {
        return Ok(None);
    }
    let parsed = Url::parse(raw).map_err(|e| anyhow::anyhow!("Invalid update proxy URL: {e}"))?;
    Ok(Some(parsed))
}

pub fn should_auto_install(
    cfg: &AppConfig,
    remote_version: &str,
    manual: bool,
    force_install: bool,
) -> bool {
    if force_install {
        return true;
    }
    if !cfg.app_auto_install_updates {
        return false;
    }
    if manual {
        return true;
    }
    let skipped = cfg.app_update_skipped_version.trim();
    skipped.is_empty() || skipped != remote_version.trim()
}

pub fn effective_check_interval(cfg: &AppConfig) -> Duration {
    let hours = cfg.app_update_check_interval_hours.clamp(1, 168);
    Duration::from_secs(u64::from(hours) * 3600)
}

pub fn progress_bucket(downloaded: u64, total: Option<u64>) -> u8 {
    match total {
        Some(t) if t > 0 => {
            let pct = ((downloaded.saturating_mul(100)) / t).min(100) as u8;
            (pct / 10) * 10
        }
        _ => 0,
    }
}

pub fn dev_background_auto_update_allowed() -> bool {
    if !cfg!(debug_assertions) {
        return true;
    }
    std::env::var("TS_UI_ENABLE_DEV_AUTO_UPDATE")
        .is_ok_and(|v| v == "1" || v.eq_ignore_ascii_case("true"))
}

fn now_timestamp() -> String {
    Local::now().format("%Y-%m-%d %H:%M:%S").to_string()
}

#[derive(Clone)]
struct UpdaterContext {
    app: AppHandle,
    snap: Arc<RwLock<BackendSnapshot>>,
    cfg: Arc<RwLock<AppConfig>>,
    tray_state: Arc<TrayState>,
    managed_daemon: Arc<Mutex<ManagedDaemon>>,
    backend_cmd_tx: mpsc::UnboundedSender<BackendCommand>,
    cancel_tx: Arc<Mutex<Option<watch::Sender<bool>>>>,
    install_now_tx: Arc<Mutex<Option<watch::Sender<bool>>>>,
    busy: Arc<AtomicBool>,
}

pub fn spawn_updater_supervisor(
    app: AppHandle,
    snap: Arc<RwLock<BackendSnapshot>>,
    cfg: Arc<RwLock<AppConfig>>,
    tray_state: Arc<TrayState>,
    managed_daemon: Arc<Mutex<ManagedDaemon>>,
    backend_cmd_tx: mpsc::UnboundedSender<BackendCommand>,
) -> UpdaterController {
    let (cmd_tx, cmd_rx) = mpsc::unbounded_channel();
    let cancel_tx = Arc::new(Mutex::new(None));
    let install_now_tx = Arc::new(Mutex::new(None));
    let busy = Arc::new(AtomicBool::new(false));

    let ctx = UpdaterContext {
        app,
        snap,
        cfg,
        tray_state,
        managed_daemon,
        backend_cmd_tx,
        cancel_tx: cancel_tx.clone(),
        install_now_tx: install_now_tx.clone(),
        busy: busy.clone(),
    };

    tokio::spawn(updater_loop(ctx, cmd_rx));

    UpdaterController {
        cmd_tx,
        cancel_tx,
        install_now_tx,
        busy,
    }
}

async fn updater_loop(ctx: UpdaterContext, mut cmd_rx: mpsc::UnboundedReceiver<UpdaterAction>) {
    let startup_delay = tokio::time::sleep(STARTUP_CHECK_DELAY);
    tokio::pin!(startup_delay);
    let mut startup_fired = !dev_background_auto_update_allowed();
    let mut last_auto_check: Option<Instant> = None;
    let mut last_auto_failed = false;

    let mut heartbeat = tokio::time::interval(HEARTBEAT_INTERVAL);
    heartbeat.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    // Consume immediate initial tick.
    heartbeat.tick().await;

    loop {
        tokio::select! {
            _ = &mut startup_delay, if !startup_fired => {
                startup_fired = true;
                if ctx.cfg.read().unwrap().app_auto_check_updates
                    && !ctx.busy.load(Ordering::SeqCst)
                {
                    last_auto_check = Some(Instant::now());
                    let ok = run_check_and_maybe_install(&ctx, false, false).await;
                    last_auto_failed = !ok;
                }
            }
            _ = heartbeat.tick() => {
                if !dev_background_auto_update_allowed() {
                    continue;
                }
                let (auto_check, interval) = {
                    let c = ctx.cfg.read().unwrap();
                    (c.app_auto_check_updates, effective_check_interval(&c))
                };
                if !auto_check || ctx.busy.load(Ordering::SeqCst) {
                    continue;
                }
                let required = if last_auto_failed {
                    ERROR_RETRY_INTERVAL.min(interval)
                } else {
                    interval
                };
                let due = last_auto_check.is_none_or(|t| t.elapsed() >= required);
                if due {
                    last_auto_check = Some(Instant::now());
                    let ok = run_check_and_maybe_install(&ctx, false, false).await;
                    last_auto_failed = !ok;
                }
            }
            Some(action) = cmd_rx.recv() => {
                match action {
                    UpdaterAction::Check { manual, force_install } => {
                        let ok = run_check_and_maybe_install(&ctx, manual, force_install).await;
                        if !manual {
                            last_auto_check = Some(Instant::now());
                            last_auto_failed = !ok;
                        }
                    }
                    UpdaterAction::InstallNow => {
                        run_check_and_maybe_install(&ctx, true, true).await;
                    }
                    UpdaterAction::Cancel => {
                        let mut changed = false;
                        {
                            let mut s = ctx.snap.write().unwrap();
                            if matches!(
                                s.app_update.phase,
                                AppUpdatePhase::Downloading
                            ) || s.app_update.countdown_secs.is_some()
                            {
                                s.app_update.phase = AppUpdatePhase::Available;
                                s.app_update.countdown_secs = None;
                                s.app_update.auto_apply_pending = false;
                                changed = true;
                            }
                        }
                        if changed {
                            emit_and_sync(&ctx.app, &ctx.snap, &ctx.cfg, &ctx.tray_state);
                        }
                    }
                    UpdaterAction::SkipVersion(version) => {
                        let trimmed = version.trim().to_string();
                        if !trimmed.is_empty() {
                            let lang = {
                                let mut c = ctx.cfg.write().unwrap();
                                c.app_update_skipped_version = trimmed.clone();
                                let _ = c.save();
                                c.lang
                            };
                            {
                                let mut s = ctx.snap.write().unwrap();
                                s.app_update.countdown_secs = None;
                                s.app_update.auto_apply_pending = false;
                                if matches!(s.app_update.phase, AppUpdatePhase::Downloading) {
                                    s.app_update.phase = AppUpdatePhase::Available;
                                }
                            }
                            push_event(&ctx.snap, format!("Skipped app update version {trimmed}"));
                            set_toast(
                                &ctx.app,
                                &ctx.snap,
                                &ctx.cfg,
                                &ctx.tray_state,
                                ToastKind::Info,
                                format!(
                                    "{} v{trimmed}",
                                    lang.pick("已忽略版本", "Skipped version")
                                ),
                            );
                        }
                    }
                }
            }
        }
    }
}

struct BusyGuard(Arc<AtomicBool>);

impl Drop for BusyGuard {
    fn drop(&mut self) {
        self.0.store(false, Ordering::SeqCst);
    }
}

struct ChannelCleanupGuard {
    cancel_tx: Arc<Mutex<Option<watch::Sender<bool>>>>,
    install_now_tx: Arc<Mutex<Option<watch::Sender<bool>>>>,
}

impl Drop for ChannelCleanupGuard {
    fn drop(&mut self) {
        *self.cancel_tx.lock().unwrap() = None;
        *self.install_now_tx.lock().unwrap() = None;
    }
}

async fn run_check_and_maybe_install(
    ctx: &UpdaterContext,
    manual: bool,
    force_install: bool,
) -> bool {
    let lang = ctx.cfg.read().unwrap().lang;
    if ctx
        .busy
        .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
        .is_err()
    {
        if manual {
            set_toast(
                &ctx.app,
                &ctx.snap,
                &ctx.cfg,
                &ctx.tray_state,
                ToastKind::Info,
                lang.pick("更新任务正在进行中...", "An update task is already running...")
                    .to_string(),
            );
        }
        return true;
    }
    let _busy_guard = BusyGuard(ctx.busy.clone());

    let cfg_snapshot = ctx.cfg.read().unwrap().clone();
    {
        let mut s = ctx.snap.write().unwrap();
        s.app_update.phase = AppUpdatePhase::Checking;
        s.app_update.error = None;
        s.app_update.countdown_secs = None;
        s.app_update.auto_apply_pending = false;
    }
    emit_and_sync(&ctx.app, &ctx.snap, &ctx.cfg, &ctx.tray_state);

    let endpoints = match resolve_endpoints(&cfg_snapshot) {
        Ok(eps) => eps,
        Err(e) => {
            record_error(ctx, manual, e.to_string());
            return false;
        }
    };
    let proxy = match resolve_proxy(&cfg_snapshot) {
        Ok(p) => p,
        Err(e) => {
            record_error(ctx, manual, e.to_string());
            return false;
        }
    };

    let md_exit = ctx.managed_daemon.clone();
    let mut builder = match ctx.app.updater_builder().endpoints(endpoints) {
        Ok(b) => b,
        Err(e) => {
            record_error(ctx, manual, format!("Updater endpoint error: {e}"));
            return false;
        }
    };
    builder = builder
        .timeout(Duration::from_secs(30))
        .on_before_exit(move || {
            md_exit.lock().unwrap().stop();
        });
    if let Some(proxy_url) = proxy {
        builder = builder.proxy(proxy_url);
    }

    let updater = match builder.build() {
        Ok(u) => u,
        Err(e) => {
            record_error(ctx, manual, format!("Failed to initialize updater: {e}"));
            return false;
        }
    };

    let update_opt = match updater.check().await {
        Ok(opt) => opt,
        Err(e) => {
            record_error(ctx, manual, format!("Update check failed: {e}"));
            return false;
        }
    };

    let Some(update) = update_opt else {
        let cur = env!("CARGO_PKG_VERSION").to_string();
        {
            let mut s = ctx.snap.write().unwrap();
            s.app_update.phase = AppUpdatePhase::UpToDate;
            s.app_update.latest_version = None;
            s.app_update.release_notes = None;
            s.app_update.release_date = None;
            s.app_update.downloaded_bytes = 0;
            s.app_update.total_bytes = None;
            s.app_update.countdown_secs = None;
            s.app_update.auto_apply_pending = false;
            s.app_update.error = None;
            s.app_update.last_checked_at = Some(now_timestamp());
        }
        emit_and_sync(&ctx.app, &ctx.snap, &ctx.cfg, &ctx.tray_state);
        if manual {
            set_toast(
                &ctx.app,
                &ctx.snap,
                &ctx.cfg,
                &ctx.tray_state,
                ToastKind::Success,
                format!(
                    "{} (v{cur})",
                    lang.pick("当前已是最新版本", "Already up to date")
                ),
            );
        }
        return true;
    };

    let new_ver = update.version.clone();
    let release_notes = update.body.clone().filter(|b| !b.trim().is_empty());
    let release_date = update.date.map(|d| d.to_string());
    {
        let mut s = ctx.snap.write().unwrap();
        s.app_update.phase = AppUpdatePhase::Available;
        s.app_update.latest_version = Some(new_ver.clone());
        s.app_update.release_notes = release_notes;
        s.app_update.release_date = release_date;
        s.app_update.downloaded_bytes = 0;
        s.app_update.total_bytes = None;
        s.app_update.countdown_secs = None;
        s.app_update.auto_apply_pending = false;
        s.app_update.error = None;
        s.app_update.last_checked_at = Some(now_timestamp());
    }
    push_event(
        &ctx.snap,
        format!("App update available: v{new_ver}"),
    );

    let do_auto_install = should_auto_install(&cfg_snapshot, &new_ver, manual, force_install)
        && (force_install || manual || dev_background_auto_update_allowed());

    if !do_auto_install {
        set_toast(
            &ctx.app,
            &ctx.snap,
            &ctx.cfg,
            &ctx.tray_state,
            ToastKind::Info,
            format!(
                "{} v{new_ver}",
                lang.pick("发现新版本", "New version available")
            ),
        );
        return true;
    }

    let (cancel_tx, mut cancel_rx) = watch::channel(false);
    let (install_now_tx, mut install_now_rx) = watch::channel(false);
    *ctx.cancel_tx.lock().unwrap() = Some(cancel_tx);
    *ctx.install_now_tx.lock().unwrap() = Some(install_now_tx);
    let _chan_guard = ChannelCleanupGuard {
        cancel_tx: ctx.cancel_tx.clone(),
        install_now_tx: ctx.install_now_tx.clone(),
    };

    {
        let mut s = ctx.snap.write().unwrap();
        s.app_update.phase = AppUpdatePhase::Downloading;
        s.app_update.auto_apply_pending = !force_install;
        s.app_update.downloaded_bytes = 0;
        s.app_update.total_bytes = None;
        s.app_update.countdown_secs = None;
        s.app_update.error = None;
    }
    set_toast(
        &ctx.app,
        &ctx.snap,
        &ctx.cfg,
        &ctx.tray_state,
        ToastKind::Info,
        format!(
            "{} v{new_ver}...",
            lang.pick("正在下载更新", "Downloading update")
        ),
    );

    let progress_state = Arc::new(Mutex::new((0u64, Instant::now() - PROGRESS_EMIT_INTERVAL)));
    let dl_snap = ctx.snap.clone();
    let dl_cfg = ctx.cfg.clone();
    let dl_tray = ctx.tray_state.clone();
    let dl_app = ctx.app.clone();
    let dl_state = progress_state.clone();

    let fin_snap = ctx.snap.clone();
    let fin_cfg = ctx.cfg.clone();
    let fin_tray = ctx.tray_state.clone();
    let fin_app = ctx.app.clone();

    let bytes = match update
        .download(
            move |chunk_len, content_len| {
                let should_emit = {
                    let mut guard = dl_state.lock().unwrap();
                    guard.0 = guard.0.saturating_add(chunk_len as u64);
                    let downloaded = guard.0;
                    {
                        let mut s = dl_snap.write().unwrap();
                        s.app_update.downloaded_bytes = downloaded;
                        if let Some(total) = content_len {
                            s.app_update.total_bytes = Some(total);
                        }
                    }
                    if guard.1.elapsed() >= PROGRESS_EMIT_INTERVAL {
                        guard.1 = Instant::now();
                        true
                    } else {
                        false
                    }
                };
                if should_emit {
                    emit_and_sync(&dl_app, &dl_snap, &dl_cfg, &dl_tray);
                }
            },
            move || {
                emit_and_sync(&fin_app, &fin_snap, &fin_cfg, &fin_tray);
            },
        )
        .await
    {
        Ok(b) => b,
        Err(e) => {
            record_error(ctx, true, format!("Update download failed: {e}"));
            return false;
        }
    };

    if *cancel_rx.borrow() {
        reset_to_available(ctx, lang.pick("已取消本次自动更新", "Auto-update cancelled"));
        return true;
    }

    if !force_install {
        for remaining in (1..=AUTO_INSTALL_COUNTDOWN_SECS).rev() {
            {
                let mut s = ctx.snap.write().unwrap();
                s.app_update.countdown_secs = Some(remaining);
            }
            emit_and_sync(&ctx.app, &ctx.snap, &ctx.cfg, &ctx.tray_state);

            tokio::select! {
                _ = tokio::time::sleep(Duration::from_secs(1)) => {}
                res = cancel_rx.changed() => {
                    if res.is_ok() && *cancel_rx.borrow() {
                        reset_to_available(ctx, lang.pick("已暂缓本次安装重启", "Deferred update restart"));
                        return true;
                    }
                }
                res = install_now_rx.changed() => {
                    if res.is_ok() && *install_now_rx.borrow() {
                        break;
                    }
                }
            }
        }
    }

    if *cancel_rx.borrow() {
        reset_to_available(ctx, lang.pick("已暂缓本次安装重启", "Deferred update restart"));
        return true;
    }

    {
        let mut s = ctx.snap.write().unwrap();
        s.app_update.phase = AppUpdatePhase::Installing;
        s.app_update.countdown_secs = None;
        s.app_update.auto_apply_pending = false;
    }
    push_event(&ctx.snap, format!("Installing app update v{new_ver}"));
    emit_and_sync(&ctx.app, &ctx.snap, &ctx.cfg, &ctx.tray_state);

    let was_managed = ctx.managed_daemon.lock().unwrap().is_running();
    #[cfg(windows)]
    if was_managed {
        ctx.managed_daemon.lock().unwrap().stop();
        tokio::time::sleep(Duration::from_millis(200)).await;
    }

    let install_res = tokio::task::spawn_blocking(move || update.install(bytes)).await;
    match install_res {
        Ok(Ok(())) => {
            // On Windows, NSIS spawns and exits the app via on_before_exit;
            // on macOS/Linux we stop the managed daemon and relaunch cleanly.
            {
                let mut s = ctx.snap.write().unwrap();
                s.app_update.phase = AppUpdatePhase::Restarting;
            }
            push_event(&ctx.snap, format!("Restarting into v{new_ver}"));
            emit_and_sync(&ctx.app, &ctx.snap, &ctx.cfg, &ctx.tray_state);
            ctx.managed_daemon.lock().unwrap().stop();
            tokio::time::sleep(Duration::from_millis(250)).await;
            ctx.app.restart();
        }
        Ok(Err(e)) => {
            record_error(ctx, true, format!("Update install failed: {e}"));
            if was_managed {
                let _ = ctx.backend_cmd_tx.send(BackendCommand::StartBundledDaemon);
            }
            false
        }
        Err(e) => {
            record_error(ctx, true, format!("Update install task panicked: {e}"));
            if was_managed {
                let _ = ctx.backend_cmd_tx.send(BackendCommand::StartBundledDaemon);
            }
            false
        }
    }
}

fn reset_to_available(ctx: &UpdaterContext, message: &str) {
    {
        let mut s = ctx.snap.write().unwrap();
        s.app_update.phase = AppUpdatePhase::Available;
        s.app_update.countdown_secs = None;
        s.app_update.auto_apply_pending = false;
    }
    set_toast(
        &ctx.app,
        &ctx.snap,
        &ctx.cfg,
        &ctx.tray_state,
        ToastKind::Info,
        message.to_string(),
    );
}

fn record_error(ctx: &UpdaterContext, notify: bool, message: String) {
    tracing::warn!("{message}");
    push_event(&ctx.snap, message.clone());
    {
        let mut s = ctx.snap.write().unwrap();
        s.app_update.phase = AppUpdatePhase::Error;
        s.app_update.countdown_secs = None;
        s.app_update.auto_apply_pending = false;
        s.app_update.error = Some(message.clone());
        s.app_update.last_checked_at = Some(now_timestamp());
    }
    if notify {
        set_toast(
            &ctx.app,
            &ctx.snap,
            &ctx.cfg,
            &ctx.tray_state,
            ToastKind::Error,
            message,
        );
    } else {
        emit_and_sync(&ctx.app, &ctx.snap, &ctx.cfg, &ctx.tray_state);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    #[test]
    fn resolve_endpoints_default_override_and_rejects_bad_scheme() {
        let mut cfg = AppConfig::default();
        let eps = resolve_endpoints(&cfg).expect("default endpoint");
        assert_eq!(eps.len(), 1);
        assert_eq!(eps[0].as_str(), DEFAULT_UPDATE_ENDPOINT);

        cfg.app_update_endpoint_override = "https://mirror.example.com/latest.json".into();
        let eps = resolve_endpoints(&cfg).expect("override endpoint");
        assert_eq!(eps[0].as_str(), "https://mirror.example.com/latest.json");

        cfg.app_update_endpoint_override = "file:///etc/passwd".into();
        assert!(resolve_endpoints(&cfg).is_err());

        cfg.app_update_endpoint_override = "not a url".into();
        assert!(resolve_endpoints(&cfg).is_err());
    }

    #[test]
    fn resolve_proxy_optional_and_validates() {
        let mut cfg = AppConfig::default();
        assert!(resolve_proxy(&cfg).unwrap().is_none());

        cfg.app_update_proxy = "http://127.0.0.1:7890".into();
        let p = resolve_proxy(&cfg).unwrap().expect("proxy url");
        assert_eq!(p.as_str(), "http://127.0.0.1:7890/");

        cfg.app_update_proxy = ":::invalid:::".into();
        assert!(resolve_proxy(&cfg).is_err());
    }

    #[test]
    fn should_auto_install_respects_flags_and_skipped_version() {
        let mut cfg = AppConfig::default();
        assert!(should_auto_install(&cfg, "0.6.0", false, false));

        cfg.app_update_skipped_version = "0.6.0".into();
        assert!(!should_auto_install(&cfg, "0.6.0", false, false));
        assert!(should_auto_install(&cfg, "0.7.0", false, false));
        assert!(should_auto_install(&cfg, "0.6.0", true, false));
        assert!(should_auto_install(&cfg, "0.6.0", false, true));

        cfg.app_auto_install_updates = false;
        assert!(!should_auto_install(&cfg, "0.7.0", false, false));
        assert!(!should_auto_install(&cfg, "0.7.0", true, false));
        assert!(should_auto_install(&cfg, "0.7.0", false, true));
    }

    #[test]
    fn effective_interval_clamps_bounds() {
        let mut cfg = AppConfig {
            app_update_check_interval_hours: 0,
            ..Default::default()
        };
        assert_eq!(effective_check_interval(&cfg), Duration::from_secs(3600));

        cfg.app_update_check_interval_hours = 999;
        assert_eq!(
            effective_check_interval(&cfg),
            Duration::from_secs(168 * 3600)
        );

        cfg.app_update_check_interval_hours = 12;
        assert_eq!(
            effective_check_interval(&cfg),
            Duration::from_secs(12 * 3600)
        );
    }

    #[test]
    fn progress_bucket_quantizes_to_tens() {
        assert_eq!(progress_bucket(50, None), 0);
        assert_eq!(progress_bucket(50, Some(0)), 0);
        assert_eq!(progress_bucket(0, Some(100)), 0);
        assert_eq!(progress_bucket(9, Some(100)), 0);
        assert_eq!(progress_bucket(19, Some(100)), 10);
        assert_eq!(progress_bucket(55, Some(100)), 50);
        assert_eq!(progress_bucket(120, Some(100)), 100);
    }

    #[tokio::test]
    async fn mock_latest_json_manifest_schema_over_http() {
        let manifest = serde_json::json!({
            "version": "0.9.0",
            "notes": "Auto-update test release",
            "pub_date": "2026-12-23T12:00:00Z",
            "platforms": {
                "windows-x86_64": {
                    "signature": "dW50cnVzdGVk",
                    "url": "https://example.com/Tailscale.Rust.UI_0.9.0_x64-setup.exe"
                },
                "windows-x86_64-nsis": {
                    "signature": "dW50cnVzdGVk",
                    "url": "https://example.com/Tailscale.Rust.UI_0.9.0_x64-setup.exe"
                },
                "darwin-aarch64": {
                    "signature": "dW50cnVzdGVk",
                    "url": "https://example.com/Tailscale.Rust.UI_aarch64.app.tar.gz"
                },
                "darwin-x86_64": {
                    "signature": "dW50cnVzdGVk",
                    "url": "https://example.com/Tailscale.Rust.UI_x64.app.tar.gz"
                }
            }
        });
        let body = serde_json::to_string(&manifest).unwrap();

        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let body_srv = body.clone();
        let server = tokio::spawn(async move {
            let (mut sock, _) = listener.accept().await.unwrap();
            let mut buf = [0u8; 1024];
            let _ = sock.read(&mut buf).await;
            let resp = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body_srv}",
                body_srv.len()
            );
            sock.write_all(resp.as_bytes()).await.unwrap();
        });

        let mut stream = tokio::net::TcpStream::connect(addr).await.unwrap();
        stream
            .write_all(
                format!("GET /latest.json HTTP/1.1\r\nHost: {addr}\r\nConnection: close\r\n\r\n")
                    .as_bytes(),
            )
            .await
            .unwrap();
        let mut raw = String::new();
        stream.read_to_string(&mut raw).await.unwrap();
        server.await.unwrap();

        let (_, json_body) = raw.split_once("\r\n\r\n").unwrap();
        let parsed: serde_json::Value = serde_json::from_str(json_body).unwrap();
        assert_eq!(parsed["version"], "0.9.0");
        for key in [
            "windows-x86_64",
            "windows-x86_64-nsis",
            "darwin-aarch64",
            "darwin-x86_64",
        ] {
            assert!(parsed["platforms"][key]["url"].as_str().is_some());
            assert!(parsed["platforms"][key]["signature"].as_str().is_some());
        }
    }
}
