use std::collections::HashMap;
use std::path::PathBuf;

use directories::ProjectDirs;
use serde::{Deserialize, Serialize};

use crate::daemon::DaemonLauncherConfig;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum Lang {
    #[default]
    ZhCn,
    EnUs,
}

impl Lang {
    pub fn pick<'a>(&self, zh: &'a str, en: &'a str) -> &'a str {
        match self {
            Lang::ZhCn => zh,
            Lang::EnUs => en,
        }
    }

    pub fn from_code(code: &str) -> Option<Self> {
        match code.trim().to_ascii_lowercase().as_str() {
            "zh" | "zh-cn" | "zh_cn" | "cn" => Some(Lang::ZhCn),
            "en" | "en-us" | "en_us" => Some(Lang::EnUs),
            _ => None,
        }
    }

    pub fn state_label(&self, state: ts_localapi::IpnState) -> &'static str {
        match (self, state) {
            (Lang::ZhCn, ts_localapi::IpnState::Running) => "已连接",
            (Lang::EnUs, ts_localapi::IpnState::Running) => "Connected",
            (Lang::ZhCn, ts_localapi::IpnState::Starting) => "正在连接",
            (Lang::EnUs, ts_localapi::IpnState::Starting) => "Connecting",
            (Lang::ZhCn, ts_localapi::IpnState::Stopped) => "已断开",
            (Lang::EnUs, ts_localapi::IpnState::Stopped) => "Disconnected",
            (Lang::ZhCn, ts_localapi::IpnState::NeedsLogin) => "需要登录",
            (Lang::EnUs, ts_localapi::IpnState::NeedsLogin) => "Needs Login",
            (Lang::ZhCn, ts_localapi::IpnState::NeedsMachineAuth) => "等待审批",
            (Lang::EnUs, ts_localapi::IpnState::NeedsMachineAuth) => "Needs Approval",
            (Lang::ZhCn, ts_localapi::IpnState::InUseOtherUser) => "被其他用户占用",
            (Lang::EnUs, ts_localapi::IpnState::InUseOtherUser) => "In Use by Other User",
            (Lang::ZhCn, ts_localapi::IpnState::NoState) => "未就绪",
            (Lang::EnUs, ts_localapi::IpnState::NoState) => "No State",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum ThemeMode {
    System,
    #[default]
    Dark,
    Light,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AppConfig {
    pub lang: Lang,
    pub theme: ThemeMode,
    pub socket_override: String,
    pub minimize_to_tray: bool,
    pub start_minimized: bool,
    pub taildrop_download_dir: String,
    pub taildrop_auto_receive: bool,
    pub admin_console_urls: HashMap<String, String>,
    pub saved_headscale_urls: Vec<String>,
    pub auto_start_bundled_daemon: bool,
    pub stop_bundled_daemon_on_exit: bool,
    pub bundled_tun_mode: String,
    pub bundled_socks5_addr: String,
    pub bundled_http_proxy_addr: String,
    pub bundled_no_logs_no_support: bool,
    pub daemon_launcher: DaemonLauncherConfig,
}

impl Default for AppConfig {
    fn default() -> Self {
        let default_dl = directories::UserDirs::new()
            .and_then(|u| u.download_dir().map(|p| p.to_path_buf()))
            .unwrap_or_else(|| PathBuf::from("."))
            .to_string_lossy()
            .to_string();

        Self {
            lang: Lang::ZhCn,
            theme: ThemeMode::Dark,
            socket_override: String::new(),
            minimize_to_tray: true,
            start_minimized: false,
            taildrop_download_dir: default_dl,
            taildrop_auto_receive: false,
            admin_console_urls: HashMap::new(),
            saved_headscale_urls: Vec::new(),
            auto_start_bundled_daemon: true,
            stop_bundled_daemon_on_exit: true,
            bundled_tun_mode: "userspace-networking".to_string(),
            bundled_socks5_addr: String::new(),
            bundled_http_proxy_addr: String::new(),
            bundled_no_logs_no_support: true,
            daemon_launcher: DaemonLauncherConfig::default(),
        }
    }
}

impl AppConfig {
    pub fn config_dir() -> PathBuf {
        ProjectDirs::from("", "", "tailscale-rust-ui")
            .map(|p| p.config_dir().to_path_buf())
            .unwrap_or_else(|| PathBuf::from("."))
    }

    pub fn config_path() -> PathBuf {
        Self::config_dir().join("config.json")
    }

    pub fn log_path() -> PathBuf {
        Self::config_dir().join("ui.log")
    }

    pub fn load() -> Self {
        let path = Self::config_path();
        let Ok(raw) = std::fs::read_to_string(&path) else {
            return Self::default();
        };
        serde_json::from_str(&raw).unwrap_or_default()
    }

    pub fn save(&self) -> anyhow::Result<()> {
        let dir = Self::config_dir();
        std::fs::create_dir_all(&dir)?;
        let raw = serde_json::to_string_pretty(self)?;
        std::fs::write(Self::config_path(), raw)?;
        Ok(())
    }

    pub fn normalize_url(url: &str) -> String {
        url.trim().trim_end_matches('/').to_ascii_lowercase()
    }

    pub fn resolve_admin_console_url(&self, control_url: &str) -> String {
        let norm = Self::normalize_url(control_url);
        if !norm.is_empty() {
            for (k, v) in &self.admin_console_urls {
                if Self::normalize_url(k) == norm && !v.trim().is_empty() {
                    return v.trim().to_string();
                }
            }
            if !norm.contains("controlplane.tailscale.com") {
                return control_url.trim().to_string();
            }
        }
        "https://login.tailscale.com/admin".to_string()
    }
}
