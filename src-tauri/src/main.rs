#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use clap::Parser;
use tracing_subscriber::EnvFilter;

use tailscale_rust_ui_lib::config::{AppConfig, Lang};

#[derive(Debug, Parser)]
#[command(
    name = "tailscale-rust-ui",
    about = "Open-source cross-platform Tauri v2 GUI for Tailscale & Headscale"
)]
struct CliArgs {
    /// Override tailscaled LocalAPI socket / named pipe path
    #[arg(long)]
    socket: Option<String>,

    /// Start minimized to the system tray
    #[arg(long)]
    minimized: bool,

    /// UI language override (zh-CN / en-US)
    #[arg(long)]
    lang: Option<String>,

    /// Run a non-destructive live verification check, write summary JSON, and exit
    #[arg(long)]
    smoke_test: bool,

    /// Also run an isolated end-to-end test of the bundled tailscaled sidecar (requires --smoke-test)
    #[arg(long)]
    test_bundled: bool,
}

fn init_logging() {
    let dir = AppConfig::config_dir();
    let _ = std::fs::create_dir_all(&dir);
    let log_file = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(AppConfig::log_path())
        .ok();
    let filter = EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info"));
    if let Some(file) = log_file {
        let _ = tracing_subscriber::fmt()
            .with_env_filter(filter)
            .with_ansi(false)
            .with_writer(std::sync::Mutex::new(file))
            .try_init();
    } else {
        let _ = tracing_subscriber::fmt().with_env_filter(filter).try_init();
    }
}

fn run_bundled_isolated_test(
    bundled_path: &std::path::Path,
) -> anyhow::Result<serde_json::Value> {
    use std::process::{Command, Stdio};
    use std::time::Duration;
    #[cfg(windows)]
    use std::os::windows::process::CommandExt;

    let pid = std::process::id();
    let temp_dir = std::env::temp_dir().join(format!("ts-rust-ui-smoke-{pid}"));
    let _ = std::fs::remove_dir_all(&temp_dir);
    std::fs::create_dir_all(&temp_dir)?;

    let version = tailscale_rust_ui_lib::daemon::probe_tailscaled_version(bundled_path)
        .unwrap_or_default();

    let mut cli_cmd = Command::new(bundled_path);
    cli_cmd.env("TS_BE_CLI", "true").args(["version", "--help"]);
    #[cfg(windows)]
    cli_cmd.creation_flags(0x0800_0000);
    let be_cli_ok = cli_cmd.output().map(|o| o.status.success()).unwrap_or(false);

    #[cfg(windows)]
    let socket = format!(r"\\.\pipe\tailscale-rust-ui-smoke-{pid}");
    #[cfg(not(windows))]
    let socket = temp_dir.join("tailscaled.sock").to_string_lossy().to_string();

    let mut cmd = Command::new(bundled_path);
    cmd.args([
        "--tun=userspace-networking",
        &format!("--statedir={}", temp_dir.display()),
        &format!("--socket={socket}"),
        "--no-logs-no-support",
    ]);
    #[cfg(windows)]
    {
        cmd.arg("--windows-mode=dev");
        cmd.creation_flags(0x0800_0000);
    }
    cmd.stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());

    let mut child = cmd.spawn()?;
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?;
    let res = rt.block_on(async {
        let ep = ts_localapi::Endpoint::from_path(&socket);
        let client = ts_localapi::LocalApiClient::from_endpoint(ep);
        let mut last_err = String::new();
        for _ in 0..32 {
            tokio::time::sleep(Duration::from_millis(250)).await;
            if let Ok(Some(status)) = child.try_wait() {
                return Err(anyhow::anyhow!(
                    "isolated bundled tailscaled exited early: {status}"
                ));
            }
            match client.status(false).await {
                Ok(st) => {
                    return Ok(serde_json::json!({
                        "ok": true,
                        "version": version,
                        "be_cli_ok": be_cli_ok,
                        "socket": socket,
                        "backend_state": st.backend_state,
                        "daemon_version": st.version,
                        "tun": st.tun,
                    }));
                }
                Err(e) => {
                    last_err = e.to_string();
                }
            }
        }
        Err(anyhow::anyhow!(
            "isolated bundled tailscaled did not answer LocalAPI in 8s: {last_err}"
        ))
    });

    #[cfg(unix)]
    {
        let _ = Command::new("kill")
            .args(["-TERM", &child.id().to_string()])
            .status();
        std::thread::sleep(Duration::from_millis(400));
    }
    let _ = child.kill();
    let _ = child.wait();
    let _ = std::fs::remove_dir_all(&temp_dir);
    res
}

fn run_smoke_test(config: &AppConfig, test_bundled: bool) -> anyhow::Result<()> {
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?;
    let explicit = if config.socket_override.trim().is_empty() {
        None
    } else {
        Some(config.socket_override.as_str())
    };
    let procs = tailscale_rust_ui_lib::daemon::inspect_daemon_processes();
    let bundled = tailscale_rust_ui_lib::daemon::detect_bundled_tailscaled();
    let cli = tailscale_rust_ui_lib::daemon::find_tailscale_cli(
        &procs,
        bundled.as_ref().map(|b| b.path.as_path()),
    );
    let cli_path = cli.as_ref().map(|c| c.path.to_string_lossy().to_string());
    let cli_be_cli = cli.as_ref().is_some_and(|c| c.use_be_cli_env);

    let mut summary = rt.block_on(async {
        let discovered = ts_localapi::discover_endpoints(explicit);
        let candidate = if explicit.is_some() {
            discovered
                .iter()
                .find(|c| c.kind == ts_localapi::EndpointKind::Custom && c.available)
                .cloned()
                .ok_or_else(|| ts_localapi::LocalApiError::PipeNotFound {
                    checked: vec![explicit.unwrap_or("").to_string()],
                })?
        } else {
            discovered
                .iter()
                .find(|c| c.available)
                .cloned()
                .ok_or_else(|| ts_localapi::LocalApiError::PipeNotFound {
                    checked: discovered.iter().map(|c| c.path.clone()).collect(),
                })?
        };
        let endpoint = candidate
            .endpoint
            .unwrap_or_else(|| ts_localapi::Endpoint::from_path(&candidate.path));
        let client = ts_localapi::LocalApiClient::from_endpoint(endpoint);
        let status = client.status(true).await?;
        let prefs = client.prefs().await?;
        let profiles = client.profiles().await?;
        let derp = client.derp_map().await?;
        let pins = client.pins().await.unwrap_or_default();
        let file_targets = client.file_targets().await.unwrap_or_default();
        let waiting_files = client.waiting_files(None).await.unwrap_or_default();
        let serve = client.serve_config().await.ok();
        let tka = client.tka_status().await.ok();
        let fwd = client.check_ip_forwarding().await.ok();
        let _suggested = client.suggest_exit_node().await.ok();
        let _dns_cfg = client.dns_config().await.ok();
        Ok::<serde_json::Value, anyhow::Error>(serde_json::json!({
            "ok": true,
            "endpoint": candidate.path,
            "endpoint_kind": format!("{:?}", candidate.kind),
            "discovered_endpoints": discovered,
            "daemon_processes": procs,
            "tailscale_cli_path": cli_path,
            "tailscale_cli_uses_be_cli": cli_be_cli,
            "bundled_tailscaled_path": bundled.as_ref().map(|b| b.path.to_string_lossy().to_string()),
            "bundled_tailscaled_version": bundled.as_ref().and_then(|b| b.version.clone()),
            "version": status.version,
            "backend_state": status.backend_state,
            "tun": status.tun,
            "tailnet": status.current_tailnet.map(|t| t.name),
            "control_url": prefs.control_url,
            "self_ips": status.tailscale_ips,
            "peer_count": status.peer.len(),
            "profile_count": profiles.len(),
            "derp_region_count": derp.regions.len(),
            "file_target_count": file_targets.len(),
            "waiting_file_count": waiting_files.len(),
            "serve_rule_count": serve.as_ref().map(|s| s.config.rule_count()).unwrap_or(0),
            "tka_enabled": tka.as_ref().map(|t| t.enabled),
            "ip_forwarding_warning": fwd.as_ref().map(|f| f.warning.clone()).unwrap_or_default(),
            "pins_count": pins.devices.len() + pins.exit_nodes.len() + pins.services.len(),
        }))
    })?;

    if test_bundled {
        let b_res = match bundled.as_ref() {
            Some(b) => match run_bundled_isolated_test(&b.path) {
                Ok(v) => v,
                Err(e) => serde_json::json!({ "ok": false, "error": e.to_string() }),
            },
            None => serde_json::json!({ "ok": false, "error": "bundled tailscaled binary not found" }),
        };
        if let Some(obj) = summary.as_object_mut() {
            obj.insert("bundled_test".to_string(), b_res);
        }
    }

    let json = serde_json::to_string_pretty(&summary)?;
    let out_path = AppConfig::config_dir().join("smoke-test.json");
    let _ = std::fs::create_dir_all(AppConfig::config_dir());
    std::fs::write(&out_path, &json)?;
    let _ = std::io::Write::write_all(&mut std::io::stdout(), format!("{json}\n").as_bytes());
    let _ = std::io::Write::flush(&mut std::io::stdout());
    tracing::info!("Smoke test passed: {}", out_path.display());
    Ok(())
}

fn main() {
    let args = CliArgs::parse();
    init_logging();

    let mut config = AppConfig::load();
    if let Some(s) = args.socket {
        config.socket_override = s;
    }
    if let Some(l) = args.lang.as_deref().and_then(Lang::from_code) {
        config.lang = l;
    }

    if args.smoke_test {
        if let Err(e) = run_smoke_test(&config, args.test_bundled) {
            tracing::error!("Smoke test failed: {e}");
            std::process::exit(1);
        }
        return;
    }

    let start_minimized = args.minimized || config.start_minimized;
    tailscale_rust_ui_lib::run(config, start_minimized);
}
