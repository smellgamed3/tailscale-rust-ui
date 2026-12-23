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

fn default_true() -> bool {
    true
}

fn default_update_interval_hours() -> u32 {
    4
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct HeadscaleServer {
    pub id: String,
    pub name: String,
    pub control_url: String,
    pub admin_console_url: String,
    pub default_hostname: String,
    pub default_tags: Vec<String>,
    #[serde(default = "default_true")]
    pub corp_dns: bool,
    #[serde(default = "default_true")]
    pub route_all: bool,
    pub advertise_exit_node: bool,
    pub notes: String,
}

impl Default for HeadscaleServer {
    fn default() -> Self {
        Self {
            id: String::new(),
            name: String::new(),
            control_url: String::new(),
            admin_console_url: String::new(),
            default_hostname: String::new(),
            default_tags: Vec::new(),
            corp_dns: true,
            route_all: true,
            advertise_exit_node: false,
            notes: String::new(),
        }
    }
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
    pub headscale_servers: Vec<HeadscaleServer>,
    #[serde(default = "default_true")]
    pub auto_open_auth_url: bool,
    pub auto_start_bundled_daemon: bool,
    pub stop_bundled_daemon_on_exit: bool,
    pub bundled_tun_mode: String,
    pub bundled_socks5_addr: String,
    pub bundled_http_proxy_addr: String,
    pub bundled_no_logs_no_support: bool,
    #[serde(default = "default_true")]
    pub app_auto_check_updates: bool,
    #[serde(default = "default_true")]
    pub app_auto_install_updates: bool,
    #[serde(default = "default_update_interval_hours")]
    pub app_update_check_interval_hours: u32,
    #[serde(default)]
    pub app_update_endpoint_override: String,
    #[serde(default)]
    pub app_update_proxy: String,
    #[serde(default)]
    pub app_update_skipped_version: String,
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
            headscale_servers: Vec::new(),
            auto_open_auth_url: true,
            auto_start_bundled_daemon: true,
            stop_bundled_daemon_on_exit: true,
            bundled_tun_mode: "userspace-networking".to_string(),
            bundled_socks5_addr: String::new(),
            bundled_http_proxy_addr: String::new(),
            bundled_no_logs_no_support: true,
            app_auto_check_updates: true,
            app_auto_install_updates: true,
            app_update_check_interval_hours: default_update_interval_hours(),
            app_update_endpoint_override: String::new(),
            app_update_proxy: String::new(),
            app_update_skipped_version: String::new(),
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
        let mut cfg: Self = serde_json::from_str(&raw).unwrap_or_default();
        cfg.migrate_legacy_servers();
        cfg
    }

    pub fn migrate_legacy_servers(&mut self) {
        if !self.headscale_servers.is_empty() || self.saved_headscale_urls.is_empty() {
            return;
        }
        let mut seen = std::collections::HashSet::new();
        for (idx, raw_url) in self.saved_headscale_urls.iter().enumerate() {
            let normalized = Self::normalize_control_url(raw_url);
            let key = Self::normalize_url(&normalized);
            if key.is_empty() || !seen.insert(key.clone()) {
                continue;
            }
            let admin_url = self
                .admin_console_urls
                .iter()
                .find(|(k, v)| Self::normalize_url(k) == key && !v.trim().is_empty())
                .map(|(_, v)| v.trim().to_string())
                .unwrap_or_default();
            let host = normalized
                .split("://")
                .nth(1)
                .unwrap_or(&normalized)
                .split('/')
                .next()
                .unwrap_or(&normalized)
                .to_string();
            self.headscale_servers.push(HeadscaleServer {
                id: format!("hs-legacy-{}", idx + 1),
                name: host,
                control_url: normalized,
                admin_console_url: admin_url,
                ..Default::default()
            });
        }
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

    pub fn normalize_control_url(url: &str) -> String {
        let trimmed = url.trim().trim_end_matches('/');
        if trimmed.is_empty() {
            return String::new();
        }
        let lower = trimmed.to_ascii_lowercase();
        if lower.starts_with("http://") || lower.starts_with("https://") {
            trimmed.to_string()
        } else {
            format!("https://{trimmed}")
        }
    }

    pub fn resolve_admin_console_url(&self, control_url: &str) -> String {
        let norm = Self::normalize_url(control_url);
        if !norm.is_empty() {
            for srv in &self.headscale_servers {
                if Self::normalize_url(&srv.control_url) == norm
                    && !srv.admin_console_url.trim().is_empty()
                {
                    return srv.admin_console_url.trim().to_string();
                }
            }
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalize_and_migrate_headscale_servers() {
        assert_eq!(AppConfig::normalize_control_url("  "), "");
        assert_eq!(
            AppConfig::normalize_control_url("hs.example.com:8443/"),
            "https://hs.example.com:8443"
        );
        assert_eq!(
            AppConfig::normalize_control_url("http://10.0.0.5:8080///"),
            "http://10.0.0.5:8080"
        );

        let mut cfg = AppConfig {
            saved_headscale_urls: vec![
                "hs.local13.top:32123/".into(),
                "https://hs.local13.top:32123".into(),
            ],
            ..Default::default()
        };
        cfg.admin_console_urls.insert(
            "https://hs.local13.top:32123".into(),
            "https://hs-ui.local13.top:32123/admin".into(),
        );
        cfg.migrate_legacy_servers();
        assert_eq!(cfg.headscale_servers.len(), 1);
        assert_eq!(cfg.headscale_servers[0].name, "hs.local13.top:32123");
        assert_eq!(
            cfg.headscale_servers[0].control_url,
            "https://hs.local13.top:32123"
        );
        assert_eq!(
            cfg.resolve_admin_console_url("https://hs.local13.top:32123/"),
            "https://hs-ui.local13.top:32123/admin"
        );
    }

    #[test]
    fn updater_config_defaults_on_legacy_json() {
        let cfg: AppConfig = serde_json::from_str("{}").expect("deserialize empty config");
        assert!(cfg.app_auto_check_updates);
        assert!(cfg.app_auto_install_updates);
        assert_eq!(cfg.app_update_check_interval_hours, 4);
        assert_eq!(cfg.app_update_endpoint_override, "");
        assert_eq!(cfg.app_update_proxy, "");
        assert_eq!(cfg.app_update_skipped_version, "");
    }
}
