export type Lang = "zh_cn" | "en_us";
export type ThemeMode = "system" | "dark" | "light";
export type TabId =
  | "overview"
  | "devices"
  | "exit_nodes"
  | "serve"
  | "files"
  | "accounts"
  | "settings"
  | "diagnostics";

export type EndpointKind =
  | "Custom"
  | "Service"
  | "UserDev"
  | "UnixSocket"
  | "MacOsSameUserProof";

export interface EndpointCandidate {
  path: string;
  kind: EndpointKind;
  available: boolean;
}

export interface DaemonProcessInfo {
  pid: number;
  exe_path: string;
  command_line: string;
  tun_mode: string;
  statedir: string;
  socks5_server: string;
  http_proxy: string;
  wg_port: string;
  windows_mode: string;
  socket: string;
}

export interface DaemonLauncherConfig {
  tailscaled_path: string;
  statedir: string;
  tun_mode: string;
  socks5_addr: string;
  http_proxy_addr: string;
  wg_port: string;
  socket_path?: string;
  windows_dev_mode: boolean;
  no_logs_no_support: boolean;
}

export interface HeadscaleServer {
  id: string;
  name: string;
  control_url: string;
  admin_console_url: string;
  default_hostname: string;
  default_tags: string[];
  corp_dns: boolean;
  route_all: boolean;
  advertise_exit_node: boolean;
  notes: string;
}

export interface HeadscaleProbeResult {
  ok: boolean;
  normalized_url: string;
  http_status?: number | null;
  latency_ms: number;
  noise_public_key?: string | null;
  message: string;
}

export interface AppConfig {
  lang: Lang;
  theme: ThemeMode;
  socket_override: string;
  minimize_to_tray: boolean;
  start_minimized: boolean;
  taildrop_download_dir: string;
  taildrop_auto_receive: boolean;
  admin_console_urls: Record<string, string>;
  saved_headscale_urls: string[];
  headscale_servers: HeadscaleServer[];
  auto_open_auth_url: boolean;
  auto_start_bundled_daemon: boolean;
  stop_bundled_daemon_on_exit: boolean;
  bundled_tun_mode: string;
  bundled_socks5_addr: string;
  bundled_http_proxy_addr: string;
  bundled_no_logs_no_support: boolean;
  app_auto_check_updates: boolean;
  app_auto_install_updates: boolean;
  app_update_check_interval_hours: number;
  app_update_endpoint_override: string;
  app_update_proxy: string;
  app_update_skipped_version: string;
  daemon_launcher: DaemonLauncherConfig;
}

export type AppUpdatePhase =
  | "idle"
  | "checking"
  | "up_to_date"
  | "available"
  | "downloading"
  | "installing"
  | "restarting"
  | "error";

export interface AppUpdateStatus {
  current_version: string;
  phase: AppUpdatePhase;
  latest_version?: string | null;
  release_notes?: string | null;
  release_date?: string | null;
  downloaded_bytes: number;
  total_bytes?: number | null;
  countdown_secs?: number | null;
  last_checked_at?: string | null;
  error?: string | null;
  auto_apply_pending: boolean;
}

export interface PeerLocation {
  Country: string;
  CountryCode: string;
  City: string;
  CityCode: string;
  Priority: number;
}

export interface PeerStatus {
  ID: string;
  NodeID: number;
  PublicKey: string;
  HostName: string;
  DNSName: string;
  OS: string;
  UserID: number;
  TailscaleIPs: string[];
  AllowedIPs: string[];
  PrimaryRoutes: string[];
  Tags: string[];
  Addrs: string[];
  CurAddr: string;
  Relay: string;
  RxBytes: number;
  TxBytes: number;
  Online: boolean;
  ExitNode: boolean;
  ExitNodeOption: boolean;
  LastProtocol: string;
  Location?: PeerLocation | null;
}

export interface Status {
  Version: string;
  TUN: boolean;
  BackendState: string;
  HaveNodeKey: boolean;
  AuthURL: string;
  TailscaleIPs: string[];
  Self?: PeerStatus | null;
  Health: string[];
  MagicDNSSuffix: string;
  CurrentTailnet?: {
    Name: string;
    MagicDNSSuffix: string;
    MagicDNSEnabled: boolean;
  } | null;
  Peer: Record<string, PeerStatus>;
}

export interface Prefs {
  ControlURL: string;
  RouteAll: boolean;
  ExitNodeID: string;
  ExitNodeIP: string;
  AutoExitNode: string;
  InternalExitNodePrior: string;
  ExitNodeAllowLANAccess: boolean;
  CorpDNS: boolean;
  RunSSH: boolean;
  RunWebClient: boolean;
  WantRunning: boolean;
  LoggedOut: boolean;
  ShieldsUp: boolean;
  AdvertiseTags: string[];
  Hostname: string;
  NotepadURLs: boolean;
  ForceDaemon: boolean;
  AdvertiseRoutes: string[];
  ProfileName: string;
  AutoUpdate: {
    Check: boolean;
    Apply?: boolean | string | null;
  };
  AppConnector: {
    Advertise: boolean;
  };
  PostureChecking: boolean;
  RemoteConfig: boolean;
  RelayServerPort?: number | null;
  RelayServerStaticEndpoints: string[];
}

export interface PinSet {
  Devices: { ID: string }[];
  ExitNodes: { ID: string }[];
  Services: { Name: string }[];
}

export interface LoginProfile {
  ID: string;
  Name: string;
  NetworkProfile: {
    MagicDNSName: string;
    DomainName: string;
    DisplayName: string;
  };
  UserProfile: {
    ID: number;
    LoginName: string;
    DisplayName: string;
  };
  ControlURL: string;
}

export interface FileTarget {
  Node: {
    ID: number;
    StableID: string;
    Name: string;
    ComputedName: string;
    Addresses: string[];
    Online?: boolean | null;
  };
  PeerAPIURL: string;
}

export interface WaitingFile {
  Name: string;
  Size: number;
}

export interface DriveShare {
  Name: string;
  Path: string;
  As?: string;
}

export interface TcpPortHandler {
  HTTPS?: boolean;
  HTTP?: boolean;
  TCPForward?: string;
  TerminateTLS?: string;
}

export interface HttpHandler {
  Path?: string;
  Proxy?: string;
  Text?: string;
  Redirect?: string;
}

export interface ServeConfig {
  TCP?: Record<string, TcpPortHandler>;
  Web?: Record<string, { Handlers: Record<string, HttpHandler> }>;
  Services?: Record<string, unknown>;
  AllowFunnel?: Record<string, boolean>;
}

export interface DerpMap {
  Regions: Record<
    string,
    {
      RegionID: number;
      RegionCode: string;
      RegionName: string;
      Nodes: {
        Name: string;
        HostName: string;
        STUNPort: number;
        DERPPort: number;
      }[];
    }
  >;
}

export interface TransferItem {
  id: number;
  direction: "send" | "receive";
  peer_name: string;
  file_name: string;
  bytes_done: number;
  total_bytes: number;
  status:
    | { state: "in_progress" }
    | { state: "done" }
    | { state: "failed"; error: string };
}

export interface PingHistoryEntry {
  timestamp: string;
  target_ip: string;
  ping_type: string;
  ok: boolean;
  result?: {
    LatencySeconds: number;
    Endpoint: string;
    DERPRegionCode: string;
    Err: string;
    IsLocalIP: boolean;
  } | null;
  error?: string | null;
}

export interface ToastMessage {
  id: number;
  kind: "info" | "success" | "warning" | "error";
  text: string;
  timestamp_ms: number;
}

export interface BackendSnapshot {
  connected_to_daemon: boolean;
  pipe_path: string;
  pipe_kind?: EndpointKind | null;
  available_pipes: EndpointCandidate[];
  last_error?: string | null;

  daemon_processes: DaemonProcessInfo[];
  tailscale_cli_path?: string | null;
  tailscale_cli_uses_be_cli?: boolean;
  bundled_tailscaled_path?: string | null;
  bundled_tailscaled_version?: string | null;
  managed_daemon_running: boolean;
  managed_daemon_pid?: number | null;
  managed_daemon_log_path: string;

  ipn_state: string;
  status?: Status | null;
  prefs?: Prefs | null;
  pins: PinSet;
  profiles: LoginProfile[];
  current_profile?: LoginProfile | null;
  file_targets: FileTarget[];
  waiting_files: WaitingFile[];
  drive_shares: DriveShare[];
  drive_error?: string | null;
  serve_config: ServeConfig;
  serve_etag?: string | null;
  funnel_query_result?: string | null;
  services?: unknown;
  appc_routes?: unknown;
  update_info?: {
    RunningLatest: boolean;
    LatestVersion: string;
  } | null;
  cert_domains: string[];
  last_cert_status?: {
    Domain: string;
    Missing: boolean;
    Expired: boolean;
    ExpiresAt?: string | null;
  } | null;
  tka_status?: {
    Enabled: boolean;
    PublicKey: string;
    NodeKeySigned: boolean;
  } | null;
  tka_log?: string | null;
  syspolicy?: unknown;
  derp_map?: DerpMap | null;
  dns_config?: unknown;
  dns_osconfig?: {
    Nameservers: string[];
    SearchDomains: string[];
  } | null;
  dns_osconfig_error?: string | null;
  suggested_exit_node?: {
    ID: string;
    Name: string;
  } | null;
  ip_forwarding_warning: string;
  browse_to_url?: string | null;
  last_bug_report?: string | null;

  last_whois?: {
    addr: string;
    ok: boolean;
    data?: {
      Node?: unknown;
      UserProfile?: { ID: number; LoginName: string };
    } | null;
    error?: string | null;
  } | null;
  last_dns_query?: {
    name: string;
    qtype: string;
    ok: boolean;
    rcode: string;
    answers: { name: string; rtype: string; ttl: number; data: string }[];
    error?: string | null;
    resolvers: { Addr: string }[];
  } | null;
  last_routecheck?: string | null;
  last_netcheck?: string | null;
  last_portmap?: string | null;
  last_packet_filters?: string | null;
  last_peer_endpoints?: { ip: string; text: string } | null;
  last_metrics?: { internal: boolean; text: string } | null;

  logtap_active: boolean;
  logtap_lines: string[];

  transfers: TransferItem[];
  ping_history: PingHistoryEntry[];
  event_log: { timestamp: string; summary: string }[];
  toast?: ToastMessage | null;
  app_version: string;
  app_update: AppUpdateStatus;
}

export function peerDisplayName(p: PeerStatus): string {
  if (p.DNSName) {
    const short = p.DNSName.split(".")[0];
    if (short) return short;
    return p.DNSName.replace(/\.$/, "");
  }
  return p.HostName || p.ID;
}

export function peerIPv4(p: PeerStatus): string | undefined {
  return p.TailscaleIPs?.find((ip) => !ip.includes(":"));
}

export function peerIPv6(p: PeerStatus): string | undefined {
  return p.TailscaleIPs?.find((ip) => ip.includes(":"));
}

export function isAdvertisingExitNode(prefs?: Prefs | null): boolean {
  return !!prefs?.AdvertiseRoutes?.some(
    (r) => r === "0.0.0.0/0" || r === "::/0",
  );
}

export function subnetRoutes(prefs?: Prefs | null): string[] {
  return (
    prefs?.AdvertiseRoutes?.filter(
      (r) => r !== "0.0.0.0/0" && r !== "::/0",
    ) ?? []
  );
}

export function isCustomControlUrl(url?: string | null): boolean {
  const u = (url ?? "").trim();
  return u.length > 0 && !u.includes("controlplane.tailscale.com");
}

export function normalizeControlUrl(url: string): string {
  const trimmed = url.trim().replace(/\/+$/, "");
  if (!trimmed) return "";
  if (/^https?:\/\//i.test(trimmed)) return trimmed;
  return `https://${trimmed}`;
}

export function sameControlUrl(a?: string | null, b?: string | null): boolean {
  const na = normalizeControlUrl(a ?? "").toLowerCase();
  const nb = normalizeControlUrl(b ?? "").toLowerCase();
  return !!na && na === nb;
}

export function serverDisplayHost(url: string): string {
  const norm = normalizeControlUrl(url);
  return norm.replace(/^https?:\/\//i, "").split("/")[0] || norm;
}

export function extractHeadscaleRegisterKey(url?: string | null): string | null {
  if (!url) return null;
  const match = url.match(/\/register\/([^/?#]+)/i);
  return match?.[1] ? decodeURIComponent(match[1]) : null;
}

export function isMullvadPeer(p: PeerStatus): boolean {
  return (
    p.DNSName.endsWith(".mullvad.ts.net.") ||
    p.DNSName.endsWith(".mullvad.ts.net") ||
    p.Tags?.includes("tag:mullvad-exit-node")
  );
}

export function formatBytes(bytes: number): string {
  const b = Math.max(0, bytes);
  if (b < 1024) return `${b.toFixed(0)} B`;
  if (b < 1024 * 1024) return `${(b / 1024).toFixed(1)} KB`;
  if (b < 1024 * 1024 * 1024) return `${(b / (1024 * 1024)).toFixed(2)} MB`;
  return `${(b / (1024 * 1024 * 1024)).toFixed(2)} GB`;
}

export function profileDisplayTailnet(p: LoginProfile): string {
  return (
    p.NetworkProfile?.DisplayName ||
    p.NetworkProfile?.DomainName ||
    p.ControlURL ||
    "Tailnet"
  );
}

export function profileDisplayAccount(p: LoginProfile): string {
  return (
    p.Name ||
    p.UserProfile?.LoginName ||
    p.UserProfile?.DisplayName ||
    p.ID
  );
}
