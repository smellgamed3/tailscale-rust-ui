use tauri::{AppHandle, Emitter, State};
use tauri_plugin_autostart::ManagerExt;
use tauri_plugin_opener::OpenerExt;

use crate::backend::{BackendCommand, BackendHandle, BackendSnapshot, SNAPSHOT_EVENT, ToastKind};
use crate::config::AppConfig;
use crate::daemon;

#[tauri::command]
pub fn get_snapshot(handle: State<'_, BackendHandle>) -> BackendSnapshot {
    handle.read()
}

#[tauri::command]
pub fn get_config(handle: State<'_, BackendHandle>) -> AppConfig {
    handle.config.read().unwrap().clone()
}

#[tauri::command]
pub fn save_config(
    app: AppHandle,
    handle: State<'_, BackendHandle>,
    config: AppConfig,
) -> Result<(), String> {
    let prev_socket = handle.config.read().unwrap().socket_override.clone();
    config.save().map_err(|e| e.to_string())?;
    let next_socket = config.socket_override.clone();
    let auto_recv = config.taildrop_auto_receive;
    let dl_dir = config.taildrop_download_dir.clone();
    let lang = config.lang;
    *handle.config.write().unwrap() = config;

    handle.send(BackendCommand::SetAutoReceive {
        enabled: auto_recv,
        dir: dl_dir,
    });
    if prev_socket != next_socket {
        handle.send(BackendCommand::SetSocketOverride(next_socket));
    }

    let snap = handle.read();
    handle.tray_state.sync(&app, &snap, lang);
    let _ = app.emit(SNAPSHOT_EVENT, &snap);
    Ok(())
}

#[tauri::command]
pub fn run_command(handle: State<'_, BackendHandle>, cmd: BackendCommand) {
    handle.send(cmd);
}

#[tauri::command]
pub fn copy_text(handle: State<'_, BackendHandle>, text: String) -> Result<(), String> {
    arboard::Clipboard::new()
        .and_then(|mut cb| cb.set_text(text.clone()))
        .map_err(|e| e.to_string())?;
    let label = handle.config.read().unwrap().lang.pick("已复制", "Copied");
    handle.send(BackendCommand::NotifyToast {
        kind: ToastKind::Success,
        text: format!("{label}: {text}"),
    });
    Ok(())
}

#[tauri::command]
pub fn open_url(app: AppHandle, url: String) -> Result<(), String> {
    app.opener()
        .open_url(url, None::<&str>)
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn open_path(app: AppHandle, path: String) -> Result<(), String> {
    let trimmed = path.trim();
    if trimmed.is_empty() {
        return Err("Path is empty".to_string());
    }
    let _ = std::fs::create_dir_all(trimmed);
    app.opener()
        .open_path(trimmed, None::<&str>)
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn open_admin_console(app: AppHandle, handle: State<'_, BackendHandle>) -> Result<(), String> {
    let snap = handle.read();
    let url = handle
        .config
        .read()
        .unwrap()
        .resolve_admin_console_url(snap.current_control_url());
    app.opener()
        .open_url(url, None::<&str>)
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn launch_ssh(handle: State<'_, BackendHandle>, target: String) -> Result<(), String> {
    let snap = handle.read();
    let cli = snap.tailscale_cli_path.as_deref().map(|p| daemon::TailscaleCli {
        path: std::path::PathBuf::from(p),
        use_be_cli_env: snap.tailscale_cli_uses_be_cli,
    });
    let cfg_sock = handle.config.read().unwrap().socket_override.clone();
    let sock = if !cfg_sock.is_empty() {
        Some(cfg_sock)
    } else if !snap.pipe_path.is_empty() {
        Some(snap.pipe_path.clone())
    } else {
        None
    };
    daemon::launch_ssh(cli.as_ref(), sock.as_deref(), &target).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn launch_rdp(target: String) -> Result<(), String> {
    daemon::launch_rdp(&target).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn launch_daemon(handle: State<'_, BackendHandle>) -> Result<u32, String> {
    let launcher = handle.config.read().unwrap().daemon_launcher.clone();
    let pid = launcher.spawn_daemon().map_err(|e| e.to_string())?;
    handle.send(BackendCommand::RefreshDaemonInfo);
    Ok(pid)
}

#[tauri::command]
pub fn get_autostart(app: AppHandle) -> Result<bool, String> {
    app.autolaunch().is_enabled().map_err(|e| e.to_string())
}

#[tauri::command]
pub fn set_autostart(app: AppHandle, enabled: bool) -> Result<(), String> {
    let mgr = app.autolaunch();
    if enabled {
        mgr.enable().map_err(|e| e.to_string())
    } else {
        mgr.disable().map_err(|e| e.to_string())
    }
}

#[tauri::command]
pub async fn probe_headscale_server(url: String) -> daemon::HeadscaleProbeResult {
    let url_clone = url.clone();
    tokio::task::spawn_blocking(move || daemon::probe_headscale_server(&url_clone))
        .await
        .unwrap_or_else(|e| daemon::HeadscaleProbeResult {
            ok: false,
            normalized_url: AppConfig::normalize_control_url(&url),
            http_status: None,
            latency_ms: 0,
            noise_public_key: None,
            message: format!("Probe task error: {e}"),
        })
}
