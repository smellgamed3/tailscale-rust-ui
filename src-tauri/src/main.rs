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

fn run_smoke_test(config: &AppConfig) -> anyhow::Result<()> {
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?;
    let explicit = if config.socket_override.trim().is_empty() {
        None
    } else {
        Some(config.socket_override.as_str())
    };
    let summary = rt.block_on(async {
        let candidate = ts_localapi::auto_select_endpoint(explicit)?;
        let endpoint = candidate
            .endpoint
            .unwrap_or_else(|| ts_localapi::Endpoint::from_path(&candidate.path));
        let client = ts_localapi::LocalApiClient::from_endpoint(endpoint);
        let status = client.status(true).await?;
        let prefs = client.prefs().await?;
        let profiles = client.profiles().await?;
        let derp = client.derp_map().await?;
        Ok::<serde_json::Value, anyhow::Error>(serde_json::json!({
            "ok": true,
            "endpoint": candidate.path,
            "endpoint_kind": format!("{:?}", candidate.kind),
            "version": status.version,
            "backend_state": status.backend_state,
            "tun": status.tun,
            "tailnet": status.current_tailnet.map(|t| t.name),
            "control_url": prefs.control_url,
            "self_ips": status.tailscale_ips,
            "peer_count": status.peer.len(),
            "profile_count": profiles.len(),
            "derp_region_count": derp.regions.len(),
        }))
    })?;

    let out_path = AppConfig::config_dir().join("smoke-test.json");
    let _ = std::fs::create_dir_all(AppConfig::config_dir());
    std::fs::write(&out_path, serde_json::to_string_pretty(&summary)?)?;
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
        if let Err(e) = run_smoke_test(&config) {
            tracing::error!("Smoke test failed: {e}");
            std::process::exit(1);
        }
        return;
    }

    let start_minimized = args.minimized || config.start_minimized;
    tailscale_rust_ui_lib::run(config, start_minimized);
}
