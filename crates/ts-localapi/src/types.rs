//! Serde data models matching Tailscale's Go LocalAPI v0 JSON schema.
//!
//! Go encodes nil slices and maps as JSON `null`, so collection fields use
//! [`deserialize_null_default`] to avoid deserialization failures.

use std::collections::HashMap;
use std::fmt;

use serde::{Deserialize, Deserializer, Serialize};

/// Deserializes JSON `null` as `T::default()`.
pub fn deserialize_null_default<'de, D, T>(deserializer: D) -> std::result::Result<T, D::Error>
where
    T: Default + Deserialize<'de>,
    D: Deserializer<'de>,
{
    let opt = Option::deserialize(deserializer)?;
    Ok(opt.unwrap_or_default())
}

/// Mirrors `ipn.State`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum IpnState {
    #[default]
    NoState = 0,
    InUseOtherUser = 1,
    NeedsLogin = 2,
    NeedsMachineAuth = 3,
    Stopped = 4,
    Starting = 5,
    Running = 6,
}

impl IpnState {
    pub fn from_i32(v: i32) -> Self {
        match v {
            1 => Self::InUseOtherUser,
            2 => Self::NeedsLogin,
            3 => Self::NeedsMachineAuth,
            4 => Self::Stopped,
            5 => Self::Starting,
            6 => Self::Running,
            _ => Self::NoState,
        }
    }

    pub fn from_str_name(s: &str) -> Self {
        match s {
            "InUseOtherUser" => Self::InUseOtherUser,
            "NeedsLogin" => Self::NeedsLogin,
            "NeedsMachineAuth" => Self::NeedsMachineAuth,
            "Stopped" => Self::Stopped,
            "Starting" => Self::Starting,
            "Running" => Self::Running,
            _ => Self::NoState,
        }
    }

    pub fn as_str(&self) -> &'static str {
        match self {
            Self::NoState => "NoState",
            Self::InUseOtherUser => "InUseOtherUser",
            Self::NeedsLogin => "NeedsLogin",
            Self::NeedsMachineAuth => "NeedsMachineAuth",
            Self::Stopped => "Stopped",
            Self::Starting => "Starting",
            Self::Running => "Running",
        }
    }
}

impl fmt::Display for IpnState {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl Serialize for IpnState {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_i32(*self as i32)
    }
}

impl<'de> Deserialize<'de> for IpnState {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct Visitor;
        impl<'de> serde::de::Visitor<'de> for Visitor {
            type Value = IpnState;
            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("an integer (0..=6) or ipn.State string")
            }
            fn visit_i64<E: serde::de::Error>(self, v: i64) -> Result<Self::Value, E> {
                Ok(IpnState::from_i32(v as i32))
            }
            fn visit_u64<E: serde::de::Error>(self, v: u64) -> Result<Self::Value, E> {
                Ok(IpnState::from_i32(v as i32))
            }
            fn visit_str<E: serde::de::Error>(self, v: &str) -> Result<Self::Value, E> {
                Ok(IpnState::from_str_name(v))
            }
        }
        deserializer.deserialize_any(Visitor)
    }
}

/// Bitmask constants for `GET /localapi/v0/watch-ipn-bus?mask=<u64>`.
///
/// NOTE: Do NOT include obsolete bits `1 << 3` (`ObsoleteNotifyInitialNetMap`)
/// or `1 << 8` (`ObsoleteNotifyRateLimit`), which Tailscale v1.106+ rejects with HTTP 400.
pub mod notify_opt {
    pub const WATCH_ENGINE_UPDATES: u64 = 1 << 0;
    pub const INITIAL_STATE: u64 = 1 << 1;
    pub const INITIAL_PREFS: u64 = 1 << 2;
    pub const INITIAL_DRIVE_SHARES: u64 = 1 << 5;
    pub const INITIAL_OUTGOING_FILES: u64 = 1 << 6;
    pub const INITIAL_HEALTH_STATE: u64 = 1 << 7;
    pub const HEALTH_ACTIONS: u64 = 1 << 9;
    pub const INITIAL_SUGGESTED_EXIT_NODE: u64 = 1 << 10;
    pub const INITIAL_CLIENT_VERSION: u64 = 1 << 11;
    pub const PEER_CHANGES: u64 = 1 << 12;
    pub const INITIAL_STATUS: u64 = 1 << 14;
    pub const SUSPEND_WHEN_BEHIND: u64 = 1 << 19;

    /// Safe modern subscription mask compatible with Tailscale v1.106+.
    pub const DEFAULT_GUI_MASK: u64 = INITIAL_STATE
        | INITIAL_PREFS
        | INITIAL_OUTGOING_FILES
        | INITIAL_HEALTH_STATE
        | INITIAL_SUGGESTED_EXIT_NODE
        | PEER_CHANGES
        | INITIAL_STATUS
        | SUSPEND_WHEN_BEHIND;

    /// Minimal fallback mask for older `tailscaled` versions that reject newer bits.
    pub const MINIMAL_MASK: u64 = INITIAL_STATE | INITIAL_PREFS;
}

/// `ipnstate.Status`
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "PascalCase")]
pub struct Status {
    pub version: String,
    #[serde(rename = "TUN")]
    pub tun: bool,
    pub backend_state: String,
    pub have_node_key: bool,
    #[serde(rename = "AuthURL")]
    pub auth_url: String,
    #[serde(rename = "TailscaleIPs", deserialize_with = "deserialize_null_default")]
    pub tailscale_ips: Vec<String>,
    #[serde(rename = "Self")]
    pub self_node: Option<PeerStatus>,
    #[serde(deserialize_with = "deserialize_null_default")]
    pub health: Vec<String>,
    #[serde(rename = "MagicDNSSuffix")]
    pub magic_dns_suffix: String,
    pub current_tailnet: Option<TailnetStatus>,
    #[serde(deserialize_with = "deserialize_null_default")]
    pub cert_domains: Vec<String>,
    #[serde(deserialize_with = "deserialize_null_default")]
    pub peer: HashMap<String, PeerStatus>,
    #[serde(deserialize_with = "deserialize_null_default")]
    pub user: HashMap<String, UserProfile>,
    pub client_version: Option<ClientVersion>,
    pub exit_node_status: Option<ExitNodeStatus>,
}

impl Status {
    pub fn ipn_state(&self) -> IpnState {
        IpnState::from_str_name(&self.backend_state)
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "PascalCase")]
pub struct TailnetStatus {
    pub name: String,
    #[serde(rename = "StableID")]
    pub stable_id: String,
    #[serde(rename = "MagicDNSSuffix")]
    pub magic_dns_suffix: String,
    #[serde(rename = "MagicDNSEnabled")]
    pub magic_dns_enabled: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "PascalCase")]
pub struct ExitNodeStatus {
    #[serde(rename = "ID")]
    pub id: String,
    pub online: bool,
    #[serde(rename = "TailscaleIPs", deserialize_with = "deserialize_null_default")]
    pub tailscale_ips: Vec<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "PascalCase")]
pub struct PeerStatus {
    #[serde(rename = "ID")]
    pub id: String,
    #[serde(rename = "NodeID")]
    pub node_id: i64,
    pub public_key: String,
    pub host_name: String,
    #[serde(rename = "DNSName")]
    pub dns_name: String,
    #[serde(rename = "OS")]
    pub os: String,
    #[serde(rename = "UserID")]
    pub user_id: i64,
    #[serde(rename = "TailscaleIPs", deserialize_with = "deserialize_null_default")]
    pub tailscale_ips: Vec<String>,
    #[serde(rename = "AllowedIPs", deserialize_with = "deserialize_null_default")]
    pub allowed_ips: Vec<String>,
    #[serde(deserialize_with = "deserialize_null_default")]
    pub primary_routes: Vec<String>,
    #[serde(deserialize_with = "deserialize_null_default")]
    pub tags: Vec<String>,
    #[serde(deserialize_with = "deserialize_null_default")]
    pub addrs: Vec<String>,
    pub cur_addr: String,
    pub relay: String,
    pub peer_relay: String,
    pub rx_bytes: i64,
    pub tx_bytes: i64,
    pub created: String,
    pub last_write: String,
    pub last_seen: String,
    pub last_handshake: String,
    pub online: bool,
    pub exit_node: bool,
    pub exit_node_option: bool,
    pub active: bool,
    pub last_protocol: String,
    #[serde(rename = "PeerAPIURL", deserialize_with = "deserialize_null_default")]
    pub peer_api_url: Vec<String>,
    pub taildrop_target: i32,
    pub no_file_sharing_reason: String,
    #[serde(rename = "KeyExpiry")]
    pub key_expiry: Option<String>,
    pub expired: bool,
    pub sharee_node: bool,
    pub in_network_map: bool,
    pub in_magic_sock: bool,
    pub in_engine: bool,
    pub location: Option<PeerLocation>,
}

impl PeerStatus {
    /// Best human-readable display name for this node.
    pub fn display_name(&self) -> &str {
        if !self.dns_name.is_empty() {
            if let Some((short, _)) = self.dns_name.split_once('.')
                && !short.is_empty() {
                    return short;
                }
            return self.dns_name.trim_end_matches('.');
        }
        if !self.host_name.is_empty() {
            return &self.host_name;
        }
        &self.id
    }

    pub fn ipv4(&self) -> Option<&str> {
        self.tailscale_ips
            .iter()
            .find(|ip| !ip.contains(':'))
            .map(String::as_str)
    }

    pub fn ipv6(&self) -> Option<&str> {
        self.tailscale_ips
            .iter()
            .find(|ip| ip.contains(':'))
            .map(String::as_str)
    }

    pub fn is_mullvad(&self) -> bool {
        self.dns_name.ends_with(".mullvad.ts.net.")
            || self.dns_name.ends_with(".mullvad.ts.net")
            || self.tags.iter().any(|t| t == "tag:mullvad-exit-node")
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "PascalCase")]
pub struct PeerLocation {
    pub country: String,
    pub country_code: String,
    pub city: String,
    pub city_code: String,
    pub priority: i32,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "PascalCase")]
pub struct UserProfile {
    #[serde(rename = "ID")]
    pub id: i64,
    pub login_name: String,
    pub display_name: String,
    #[serde(rename = "ProfilePicURL")]
    pub profile_pic_url: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "PascalCase")]
pub struct ClientVersion {
    pub running_latest: bool,
    pub latest_version: String,
    pub urgent_security_update: bool,
    pub notify: bool,
}

/// `ipn.AutoUpdatePrefs`
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default, rename_all = "PascalCase")]
pub struct AutoUpdatePrefs {
    pub check: bool,
    pub apply: Option<serde_json::Value>,
}

/// `ipn.AppConnectorPrefs`
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default, rename_all = "PascalCase")]
pub struct AppConnectorPrefs {
    pub advertise: bool,
}

/// `ipn.Prefs`
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "PascalCase")]
pub struct Prefs {
    #[serde(rename = "ControlURL")]
    pub control_url: String,
    pub route_all: bool,
    #[serde(rename = "ExitNodeID")]
    pub exit_node_id: String,
    #[serde(rename = "ExitNodeIP")]
    pub exit_node_ip: String,
    #[serde(default)]
    pub auto_exit_node: String,
    pub internal_exit_node_prior: String,
    #[serde(rename = "ExitNodeAllowLANAccess")]
    pub exit_node_allow_lan_access: bool,
    #[serde(rename = "CorpDNS")]
    pub corp_dns: bool,
    #[serde(rename = "RunSSH")]
    pub run_ssh: bool,
    pub run_web_client: bool,
    pub want_running: bool,
    pub logged_out: bool,
    pub shields_up: bool,
    #[serde(deserialize_with = "deserialize_null_default")]
    pub advertise_tags: Vec<String>,
    pub hostname: String,
    #[serde(rename = "NotepadURLs")]
    pub notepad_urls: bool,
    pub force_daemon: bool,
    #[serde(deserialize_with = "deserialize_null_default")]
    pub advertise_routes: Vec<String>,
    #[serde(deserialize_with = "deserialize_null_default")]
    pub advertise_services: Vec<String>,
    #[serde(rename = "NoSNAT")]
    pub no_snat: bool,
    pub netfilter_mode: i32,
    pub operator_user: String,
    pub profile_name: String,
    pub auto_update: AutoUpdatePrefs,
    pub app_connector: AppConnectorPrefs,
    pub posture_checking: bool,
    pub remote_config: bool,
    pub tailnet: String,
    #[serde(default)]
    pub relay_server_port: Option<u16>,
    #[serde(deserialize_with = "deserialize_null_default")]
    pub relay_server_static_endpoints: Vec<String>,
    #[serde(rename = "Config")]
    pub config: Option<serde_json::Value>,
}

impl Prefs {
    /// Returns true if the node currently advertises itself as an exit node (`0.0.0.0/0` or `::/0`).
    pub fn is_advertising_exit_node(&self) -> bool {
        self.advertise_routes
            .iter()
            .any(|r| r == "0.0.0.0/0" || r == "::/0")
    }

    /// Returns non-default subnet routes (excluding exit-node default routes).
    pub fn subnet_routes(&self) -> Vec<String> {
        self.advertise_routes
            .iter()
            .filter(|r| r.as_str() != "0.0.0.0/0" && r.as_str() != "::/0")
            .cloned()
            .collect()
    }

    /// Returns true if `ControlURL` points to a non-default (likely Headscale) server.
    pub fn is_custom_control_url(&self) -> bool {
        let u = self.control_url.trim();
        !u.is_empty() && !u.contains("controlplane.tailscale.com")
    }
}

/// Mask for nested `AutoUpdatePrefs` inside `MaskedPrefs`.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct AutoUpdatePrefsMask {
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub check_set: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub apply_set: bool,
}

impl AutoUpdatePrefsMask {
    pub fn is_empty(&self) -> bool {
        !self.check_set && !self.apply_set
    }
}

/// Flat Go `ipn.MaskedPrefs` structure.
///
/// IMPORTANT: Tailscale's Go struct embeds `Prefs` at the top level alongside
/// the `*Set` boolean mask fields — they MUST be serialized as sibling keys in
/// the same JSON object, NOT nested under `"Prefs": { ... }`.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct MaskedPrefs {
    // Prefs fields (only sent when explicitly populated)
    #[serde(rename = "ControlURL", skip_serializing_if = "Option::is_none")]
    pub control_url: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub route_all: Option<bool>,
    #[serde(rename = "ExitNodeID", skip_serializing_if = "Option::is_none")]
    pub exit_node_id: Option<String>,
    #[serde(rename = "ExitNodeIP", skip_serializing_if = "Option::is_none")]
    pub exit_node_ip: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub auto_exit_node: Option<String>,
    #[serde(rename = "ExitNodeAllowLANAccess", skip_serializing_if = "Option::is_none")]
    pub exit_node_allow_lan_access: Option<bool>,
    #[serde(rename = "CorpDNS", skip_serializing_if = "Option::is_none")]
    pub corp_dns: Option<bool>,
    #[serde(rename = "RunSSH", skip_serializing_if = "Option::is_none")]
    pub run_ssh: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub run_web_client: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub want_running: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub logged_out: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub shields_up: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub advertise_tags: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hostname: Option<String>,
    #[serde(rename = "NotepadURLs", skip_serializing_if = "Option::is_none")]
    pub notepad_urls: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub force_daemon: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub advertise_routes: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub profile_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub auto_update: Option<AutoUpdatePrefs>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub app_connector: Option<AppConnectorPrefs>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub posture_checking: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub remote_config: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tailnet: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub relay_server_port: Option<Option<u16>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub relay_server_static_endpoints: Option<Vec<String>>,

    // Corresponding *Set mask flags
    #[serde(rename = "ControlURLSet", skip_serializing_if = "std::ops::Not::not", default)]
    pub control_url_set: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not", default)]
    pub route_all_set: bool,
    #[serde(rename = "ExitNodeIDSet", skip_serializing_if = "std::ops::Not::not", default)]
    pub exit_node_id_set: bool,
    #[serde(rename = "ExitNodeIPSet", skip_serializing_if = "std::ops::Not::not", default)]
    pub exit_node_ip_set: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not", default)]
    pub auto_exit_node_set: bool,
    #[serde(rename = "ExitNodeAllowLANAccessSet", skip_serializing_if = "std::ops::Not::not", default)]
    pub exit_node_allow_lan_access_set: bool,
    #[serde(rename = "CorpDNSSet", skip_serializing_if = "std::ops::Not::not", default)]
    pub corp_dns_set: bool,
    #[serde(rename = "RunSSHSet", skip_serializing_if = "std::ops::Not::not", default)]
    pub run_ssh_set: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not", default)]
    pub run_web_client_set: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not", default)]
    pub want_running_set: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not", default)]
    pub logged_out_set: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not", default)]
    pub shields_up_set: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not", default)]
    pub advertise_tags_set: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not", default)]
    pub hostname_set: bool,
    #[serde(rename = "NotepadURLsSet", skip_serializing_if = "std::ops::Not::not", default)]
    pub notepad_urls_set: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not", default)]
    pub force_daemon_set: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not", default)]
    pub advertise_routes_set: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not", default)]
    pub profile_name_set: bool,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub auto_update_set: Option<AutoUpdatePrefsMask>,
    #[serde(skip_serializing_if = "std::ops::Not::not", default)]
    pub app_connector_set: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not", default)]
    pub posture_checking_set: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not", default)]
    pub remote_config_set: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not", default)]
    pub tailnet_set: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not", default)]
    pub relay_server_port_set: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not", default)]
    pub relay_server_static_endpoints_set: bool,
}

impl MaskedPrefs {
    pub fn want_running(val: bool) -> Self {
        Self {
            want_running: Some(val),
            want_running_set: true,
            ..Default::default()
        }
    }

    pub fn route_all(val: bool) -> Self {
        Self {
            route_all: Some(val),
            route_all_set: true,
            ..Default::default()
        }
    }

    pub fn corp_dns(val: bool) -> Self {
        Self {
            corp_dns: Some(val),
            corp_dns_set: true,
            ..Default::default()
        }
    }

    pub fn shields_up(val: bool) -> Self {
        Self {
            shields_up: Some(val),
            shields_up_set: true,
            ..Default::default()
        }
    }

    pub fn force_daemon(val: bool) -> Self {
        Self {
            force_daemon: Some(val),
            force_daemon_set: true,
            ..Default::default()
        }
    }

    pub fn run_ssh(val: bool) -> Self {
        Self {
            run_ssh: Some(val),
            run_ssh_set: true,
            ..Default::default()
        }
    }

    pub fn run_web_client(val: bool) -> Self {
        Self {
            run_web_client: Some(val),
            run_web_client_set: true,
            ..Default::default()
        }
    }

    pub fn posture_checking(val: bool) -> Self {
        Self {
            posture_checking: Some(val),
            posture_checking_set: true,
            ..Default::default()
        }
    }

    pub fn notepad_urls(val: bool) -> Self {
        Self {
            notepad_urls: Some(val),
            notepad_urls_set: true,
            ..Default::default()
        }
    }

    pub fn exit_node_id(id: impl Into<String>) -> Self {
        Self {
            exit_node_id: Some(id.into()),
            exit_node_id_set: true,
            exit_node_ip: Some(String::new()),
            exit_node_ip_set: true,
            auto_exit_node: Some(String::new()),
            auto_exit_node_set: true,
            ..Default::default()
        }
    }

    pub fn exit_node_ip(ip: impl Into<String>) -> Self {
        Self {
            exit_node_id: Some(String::new()),
            exit_node_id_set: true,
            exit_node_ip: Some(ip.into()),
            exit_node_ip_set: true,
            auto_exit_node: Some(String::new()),
            auto_exit_node_set: true,
            ..Default::default()
        }
    }

    pub fn auto_exit_node(expr: impl Into<String>) -> Self {
        Self {
            auto_exit_node: Some(expr.into()),
            auto_exit_node_set: true,
            exit_node_id: Some(String::new()),
            exit_node_id_set: true,
            exit_node_ip: Some(String::new()),
            exit_node_ip_set: true,
            ..Default::default()
        }
    }

    pub fn clear_exit_node() -> Self {
        Self {
            exit_node_id: Some(String::new()),
            exit_node_id_set: true,
            exit_node_ip: Some(String::new()),
            exit_node_ip_set: true,
            auto_exit_node: Some(String::new()),
            auto_exit_node_set: true,
            ..Default::default()
        }
    }

    pub fn exit_node_allow_lan_access(val: bool) -> Self {
        Self {
            exit_node_allow_lan_access: Some(val),
            exit_node_allow_lan_access_set: true,
            ..Default::default()
        }
    }

    pub fn advertise_routes(routes: Vec<String>) -> Self {
        Self {
            advertise_routes: Some(routes),
            advertise_routes_set: true,
            ..Default::default()
        }
    }

    pub fn hostname(hostname: impl Into<String>) -> Self {
        Self {
            hostname: Some(hostname.into()),
            hostname_set: true,
            ..Default::default()
        }
    }

    pub fn auto_update_check(check: bool) -> Self {
        Self {
            auto_update: Some(AutoUpdatePrefs {
                check,
                apply: None,
            }),
            auto_update_set: Some(AutoUpdatePrefsMask {
                check_set: true,
                apply_set: false,
            }),
            ..Default::default()
        }
    }

    pub fn auto_update_apply(apply: bool) -> Self {
        Self {
            auto_update: Some(AutoUpdatePrefs {
                check: apply,
                apply: Some(serde_json::Value::Bool(apply)),
            }),
            auto_update_set: Some(AutoUpdatePrefsMask {
                check_set: apply,
                apply_set: true,
            }),
            ..Default::default()
        }
    }

    pub fn app_connector(advertise: bool) -> Self {
        Self {
            app_connector: Some(AppConnectorPrefs { advertise }),
            app_connector_set: true,
            ..Default::default()
        }
    }

    pub fn advertise_tags(tags: Vec<String>) -> Self {
        Self {
            advertise_tags: Some(tags),
            advertise_tags_set: true,
            ..Default::default()
        }
    }

    pub fn profile_name(name: impl Into<String>) -> Self {
        Self {
            profile_name: Some(name.into()),
            profile_name_set: true,
            ..Default::default()
        }
    }

    pub fn remote_config(enabled: bool) -> Self {
        Self {
            remote_config: Some(enabled),
            remote_config_set: true,
            ..Default::default()
        }
    }

    pub fn relay_server(port: Option<u16>, static_endpoints: Vec<String>) -> Self {
        Self {
            relay_server_port: Some(port),
            relay_server_port_set: true,
            relay_server_static_endpoints: Some(static_endpoints),
            relay_server_static_endpoints_set: true,
            ..Default::default()
        }
    }
}

/// Body for `POST /localapi/v0/start`.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct StartOptions {
    #[serde(rename = "FrontendLogID", skip_serializing_if = "String::is_empty", default)]
    pub frontend_log_id: String,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub update_prefs: Option<Prefs>,
    #[serde(skip_serializing_if = "String::is_empty", default)]
    pub auth_key: String,
}

/// `ipn.NetworkProfile`
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "PascalCase")]
pub struct NetworkProfile {
    #[serde(rename = "MagicDNSName")]
    pub magic_dns_name: String,
    pub domain_name: String,
    pub display_name: String,
}

/// `ipn.LoginProfile`
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "PascalCase")]
pub struct LoginProfile {
    #[serde(rename = "ID")]
    pub id: String,
    pub name: String,
    pub network_profile: NetworkProfile,
    pub key: String,
    pub user_profile: UserProfile,
    #[serde(rename = "NodeID")]
    pub node_id: String,
    #[serde(rename = "LocalUserID")]
    pub local_user_id: String,
    #[serde(rename = "ControlURL")]
    pub control_url: String,
    pub created: String,
}

impl LoginProfile {
    pub fn display_tailnet(&self) -> &str {
        if !self.network_profile.display_name.is_empty() {
            &self.network_profile.display_name
        } else if !self.network_profile.domain_name.is_empty() {
            &self.network_profile.domain_name
        } else if !self.control_url.is_empty() {
            &self.control_url
        } else {
            "Tailnet"
        }
    }

    pub fn display_account(&self) -> &str {
        if !self.name.is_empty() {
            &self.name
        } else if !self.user_profile.login_name.is_empty() {
            &self.user_profile.login_name
        } else if !self.user_profile.display_name.is_empty() {
            &self.user_profile.display_name
        } else {
            &self.id
        }
    }

    pub fn is_empty_profile(&self) -> bool {
        self.id.is_empty()
    }
}

/// `ipn.Notify` event received from `watch-ipn-bus`.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "PascalCase")]
pub struct Notify {
    pub version: String,
    #[serde(rename = "SessionID")]
    pub session_id: String,
    pub suspended: bool,
    pub err_message: Option<String>,
    pub login_finished: Option<serde_json::Value>,
    pub state: Option<IpnState>,
    pub prefs: Option<Prefs>,
    #[serde(rename = "BrowseToURL")]
    pub browse_to_url: Option<String>,
    pub files_waiting: Option<serde_json::Value>,
    #[serde(deserialize_with = "deserialize_null_default")]
    pub incoming_files: Vec<PartialFile>,
    #[serde(deserialize_with = "deserialize_null_default")]
    pub outgoing_files: Vec<OutgoingFile>,
    pub health: Option<serde_json::Value>,
    pub suggested_exit_node: Option<String>,
    pub initial_status: Option<Status>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PingType {
    Disco,
    Tsmp,
    Icmp,
}

impl PingType {
    pub fn as_str(&self) -> &'static str {
        match self {
            PingType::Disco => "disco",
            PingType::Tsmp => "tsmp",
            PingType::Icmp => "icmp",
        }
    }
}

/// `ipnstate.PingResult`
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "PascalCase")]
pub struct PingResult {
    #[serde(rename = "IP")]
    pub ip: String,
    #[serde(rename = "NodeIP")]
    pub node_ip: String,
    pub node_name: String,
    pub err: String,
    pub latency_seconds: f64,
    pub endpoint: String,
    pub peer_relay: String,
    #[serde(rename = "DERPRegionID")]
    pub derp_region_id: i32,
    #[serde(rename = "DERPRegionCode")]
    pub derp_region_code: String,
    #[serde(rename = "IsLocalIP")]
    pub is_local_ip: bool,
}

impl PingResult {
    pub fn latency_ms(&self) -> f64 {
        self.latency_seconds * 1000.0
    }
}

/// `apitype.FileTarget`
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "PascalCase")]
pub struct FileTarget {
    pub node: FileTargetNode,
    #[serde(rename = "PeerAPIURL")]
    pub peer_api_url: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "PascalCase")]
pub struct FileTargetNode {
    #[serde(rename = "ID")]
    pub id: i64,
    #[serde(rename = "StableID")]
    pub stable_id: String,
    pub name: String,
    pub computed_name: String,
    #[serde(deserialize_with = "deserialize_null_default")]
    pub addresses: Vec<String>,
    pub online: Option<bool>,
    pub user: i64,
}

impl FileTargetNode {
    pub fn display_name(&self) -> &str {
        if !self.computed_name.is_empty() {
            &self.computed_name
        } else if !self.name.is_empty() {
            self.name.trim_end_matches('.')
        } else {
            &self.stable_id
        }
    }
}

/// `apitype.WaitingFile`
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "PascalCase")]
pub struct WaitingFile {
    pub name: String,
    pub size: i64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "PascalCase")]
pub struct PartialFile {
    pub name: String,
    pub started: String,
    pub declared_size: i64,
    pub received: i64,
    pub partial_path: String,
    pub final_path: String,
    pub done: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "PascalCase")]
pub struct OutgoingFile {
    #[serde(rename = "ID")]
    pub id: String,
    #[serde(rename = "PeerID")]
    pub peer_id: String,
    pub name: String,
    pub started: String,
    pub declared_size: i64,
    pub sent: i64,
    pub finished: bool,
    pub succeeded: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "PascalCase")]
pub struct DerpMap {
    #[serde(deserialize_with = "deserialize_null_default")]
    pub regions: HashMap<String, DerpRegion>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "PascalCase")]
pub struct DerpRegion {
    #[serde(rename = "RegionID")]
    pub region_id: i32,
    pub region_code: String,
    pub region_name: String,
    pub avoid: bool,
    #[serde(deserialize_with = "deserialize_null_default")]
    pub nodes: Vec<DerpNode>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "PascalCase")]
pub struct DerpNode {
    pub name: String,
    #[serde(rename = "RegionID")]
    pub region_id: i32,
    pub host_name: String,
    #[serde(rename = "IPv4")]
    pub ipv4: String,
    #[serde(rename = "IPv6")]
    pub ipv6: String,
    #[serde(rename = "STUNPort")]
    pub stun_port: i32,
    #[serde(rename = "DERPPort")]
    pub derp_port: i32,
    pub insecure_for_tests: bool,
    #[serde(rename = "STUNOnly")]
    pub stun_only: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "PascalCase")]
pub struct IpForwardingResponse {
    pub warning: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "PascalCase")]
pub struct SuggestedExitNode {
    #[serde(rename = "ID")]
    pub id: String,
    pub name: String,
}

// ── Favorites / Pins (`/localapi/v0/pins`) ─────────────────────────────────

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default, rename_all = "PascalCase")]
pub struct PinSet {
    #[serde(deserialize_with = "deserialize_null_default", skip_serializing_if = "Vec::is_empty")]
    pub devices: Vec<PinnedDevice>,
    #[serde(deserialize_with = "deserialize_null_default", skip_serializing_if = "Vec::is_empty")]
    pub exit_nodes: Vec<PinnedExitNode>,
    #[serde(deserialize_with = "deserialize_null_default", skip_serializing_if = "Vec::is_empty")]
    pub services: Vec<PinnedService>,
}

impl PinSet {
    pub fn has_device(&self, id: &str) -> bool {
        self.devices.iter().any(|d| d.id == id)
    }

    pub fn has_exit_node(&self, id: &str) -> bool {
        self.exit_nodes.iter().any(|e| e.id == id)
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default, rename_all = "PascalCase")]
pub struct PinnedDevice {
    #[serde(rename = "ID")]
    pub id: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default, rename_all = "PascalCase")]
pub struct PinnedExitNode {
    #[serde(rename = "ID")]
    pub id: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default, rename_all = "PascalCase")]
pub struct PinnedService {
    pub name: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct PinSetRequest {
    pub pins: PinSet,
    #[serde(skip_serializing_if = "std::ops::Not::not", default)]
    pub devices_set: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not", default)]
    pub exit_nodes_set: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not", default)]
    pub services_set: bool,
}

// ── Serve & Funnel (`/localapi/v0/serve-config`) ───────────────────────────

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "PascalCase")]
pub struct ServeConfig {
    #[serde(rename = "TCP", deserialize_with = "deserialize_null_default", skip_serializing_if = "HashMap::is_empty")]
    pub tcp: HashMap<String, TcpPortHandler>,
    #[serde(deserialize_with = "deserialize_null_default", skip_serializing_if = "HashMap::is_empty")]
    pub web: HashMap<String, WebServerConfig>,
    #[serde(deserialize_with = "deserialize_null_default", skip_serializing_if = "HashMap::is_empty")]
    pub services: HashMap<String, ServiceConfig>,
    #[serde(deserialize_with = "deserialize_null_default", skip_serializing_if = "HashMap::is_empty")]
    pub allow_funnel: HashMap<String, bool>,
}

impl ServeConfig {
    pub fn rule_count(&self) -> usize {
        let web_handlers: usize = self.web.values().map(|w| w.handlers.len()).sum();
        let tcp_forwards: usize = self
            .tcp
            .values()
            .filter(|t| !t.tcp_forward.is_empty())
            .count();
        web_handlers + tcp_forwards
    }

    pub fn is_empty(&self) -> bool {
        self.tcp.is_empty() && self.web.is_empty() && self.services.is_empty() && self.allow_funnel.is_empty()
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "PascalCase")]
pub struct ServiceConfig {
    #[serde(rename = "TCP", deserialize_with = "deserialize_null_default", skip_serializing_if = "HashMap::is_empty")]
    pub tcp: HashMap<String, TcpPortHandler>,
    #[serde(deserialize_with = "deserialize_null_default", skip_serializing_if = "HashMap::is_empty")]
    pub web: HashMap<String, WebServerConfig>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub tun: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "PascalCase")]
pub struct TcpPortHandler {
    #[serde(rename = "HTTPS", skip_serializing_if = "std::ops::Not::not")]
    pub https: bool,
    #[serde(rename = "HTTP", skip_serializing_if = "std::ops::Not::not")]
    pub http: bool,
    #[serde(rename = "TCPForward", skip_serializing_if = "String::is_empty")]
    pub tcp_forward: String,
    #[serde(rename = "TerminateTLS", skip_serializing_if = "String::is_empty")]
    pub terminate_tls: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub proxy_protocol: Option<i32>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "PascalCase")]
pub struct WebServerConfig {
    #[serde(deserialize_with = "deserialize_null_default")]
    pub handlers: HashMap<String, HttpHandler>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "PascalCase")]
pub struct HttpHandler {
    #[serde(skip_serializing_if = "String::is_empty")]
    pub path: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub proxy: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub text: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub redirect: String,
}

impl HttpHandler {
    pub fn describe(&self) -> (&'static str, &str) {
        if !self.proxy.is_empty() {
            ("Proxy", &self.proxy)
        } else if !self.path.is_empty() {
            ("Path", &self.path)
        } else if !self.text.is_empty() {
            ("Text", &self.text)
        } else if !self.redirect.is_empty() {
            ("Redirect", &self.redirect)
        } else {
            ("Empty", "")
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct ServeConfigWithEtag {
    pub config: ServeConfig,
    pub etag: Option<String>,
}

// ── Taildrive (`/localapi/v0/drive/shares`) ────────────────────────────────

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default, rename_all = "PascalCase")]
pub struct DriveShare {
    pub name: String,
    pub path: String,
    #[serde(rename = "As", skip_serializing_if = "String::is_empty")]
    pub as_user: String,
}

// ── WhoIs, DNS, Certs, TKA, Reload ─────────────────────────────────────────

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "PascalCase")]
pub struct WhoIsResponse {
    pub node: Option<serde_json::Value>,
    pub user_profile: Option<UserProfile>,
    pub cap_map: Option<serde_json::Value>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "PascalCase")]
pub struct DnsResolver {
    pub addr: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "PascalCase")]
pub struct DnsQueryResponse {
    pub bytes: String,
    #[serde(deserialize_with = "deserialize_null_default")]
    pub resolvers: Vec<DnsResolver>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "PascalCase")]
pub struct DnsOsConfig {
    #[serde(deserialize_with = "deserialize_null_default")]
    pub nameservers: Vec<String>,
    #[serde(deserialize_with = "deserialize_null_default")]
    pub search_domains: Vec<String>,
    #[serde(deserialize_with = "deserialize_null_default")]
    pub match_domains: Vec<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "PascalCase")]
pub struct CertStatus {
    pub domain: String,
    pub missing: bool,
    pub expired: bool,
    pub expires_at: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "PascalCase")]
pub struct TkaStatus {
    pub enabled: bool,
    pub head: Option<String>,
    pub public_key: String,
    pub node_key: String,
    pub node_key_signed: bool,
    #[serde(deserialize_with = "deserialize_null_default")]
    pub trusted_keys: Vec<serde_json::Value>,
    #[serde(deserialize_with = "deserialize_null_default")]
    pub filtered_peers: Vec<serde_json::Value>,
    pub state_id: Option<u64>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "PascalCase")]
pub struct ReloadConfigResponse {
    pub reloaded: bool,
    pub err: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "PascalCase")]
pub struct ComponentDebugResp {
    pub error: String,
}
