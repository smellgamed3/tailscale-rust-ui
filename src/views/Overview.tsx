import { useEffect, useState } from "react";
import { ExternalLink, RefreshCw, Star } from "lucide-react";
import { api } from "../api";
import { Badge, Button, Card, CheckRow, CopyChip, Input, PageHeader } from "../components/ui";
import { stateLabel, tr } from "../i18n";
import {
  type AppConfig,
  type BackendSnapshot,
  type HeadscaleProbeResult,
  type HeadscaleServer,
  type Lang,
  type TabId,
  formatBytes,
  isAdvertisingExitNode,
  isCustomControlUrl,
  normalizeControlUrl,
  peerDisplayName,
  peerIPv4,
  peerIPv6,
  sameControlUrl,
  serverDisplayHost,
} from "../types";

export function Overview({
  snap,
  config,
  lang,
  onNavigate,
  onSelectPeer,
  onSaveConfig,
}: {
  snap: BackendSnapshot;
  config: AppConfig;
  lang: Lang;
  onNavigate: (tab: TabId) => void;
  onSelectPeer: (id: string) => void;
  onSaveConfig: (next: AppConfig) => void;
}) {
  const [quickUrl, setQuickUrl] = useState("");
  const [quickName, setQuickName] = useState("");
  const [authMode, setAuthMode] = useState<"browser" | "key">("browser");
  const [quickKey, setQuickKey] = useState("");
  const [showKey, setShowKey] = useState(false);
  const [quickHost, setQuickHost] = useState("");
  const [probing, setProbing] = useState(false);
  const [probeRes, setProbeRes] = useState<HeadscaleProbeResult | null>(null);

  useEffect(() => {
    if (!quickUrl && config.headscale_servers.length > 0) {
      setQuickUrl(config.headscale_servers[0].control_url);
      setQuickName(config.headscale_servers[0].name);
      setQuickHost(config.headscale_servers[0].default_hostname);
    }
  }, [config.headscale_servers]);

  const controlUrl =
    snap.prefs?.ControlURL || snap.current_profile?.ControlURL || "";
  const isCustom = isCustomControlUrl(controlUrl);
  const matchedServer = config.headscale_servers.find((s) =>
    sameControlUrl(s.control_url, controlUrl),
  );
  const st = snap.status;
  const peers = Object.values(st?.Peer ?? {});
  const onlinePeers = peers.filter((p) => p.Online).length;
  const totalRx = peers.reduce((sum, p) => sum + (p.RxBytes || 0), 0);
  const totalTx = peers.reduce((sum, p) => sum + (p.TxBytes || 0), 0);
  const serveRules =
    Object.values(snap.serve_config.Web ?? {}).reduce(
      (n, w) => n + Object.keys(w.Handlers ?? {}).length,
      0,
    ) +
    Object.values(snap.serve_config.TCP ?? {}).filter((t) => !!t.TCPForward)
      .length;

  const stateTone =
    snap.ipn_state === "Running"
      ? "success"
      : snap.ipn_state === "Starting"
        ? "warning"
        : snap.ipn_state === "NeedsLogin" || snap.ipn_state === "NeedsMachineAuth"
          ? "danger"
          : "muted";

  const activeExit = snap.prefs?.AutoExitNode
    ? `auto:${snap.prefs.AutoExitNode}`
    : snap.prefs?.ExitNodeID
      ? (() => {
          const found = peers.find((p) => p.ID === snap.prefs?.ExitNodeID);
          return found ? peerDisplayName(found) : snap.prefs.ExitNodeID;
        })()
      : snap.prefs?.ExitNodeIP || tr(lang, "不使用", "None");

  const proc = snap.daemon_processes[0];

  const handleQuickProbe = async () => {
    const url = normalizeControlUrl(quickUrl);
    if (!url) return;
    setProbing(true);
    try {
      const res = await api.probeHeadscaleServer(url);
      setProbeRes(res);
      if (res.normalized_url) setQuickUrl(res.normalized_url);
    } finally {
      setProbing(false);
    }
  };

  const upsertServer = (urlRaw: string, nameRaw: string, hostnameRaw: string): HeadscaleServer => {
    const url = normalizeControlUrl(urlRaw);
    const existing = config.headscale_servers.find((s) => sameControlUrl(s.control_url, url));
    const srv: HeadscaleServer = existing
      ? {
          ...existing,
          name: nameRaw.trim() || existing.name || serverDisplayHost(url),
          control_url: url,
          default_hostname: hostnameRaw.trim() || existing.default_hostname,
        }
      : {
          id: `hs-${Date.now()}`,
          name: nameRaw.trim() || serverDisplayHost(url),
          control_url: url,
          admin_console_url: "",
          default_hostname: hostnameRaw.trim(),
          default_tags: [],
          corp_dns: true,
          route_all: true,
          advertise_exit_node: false,
          notes: "",
        };
    const nextServers = existing
      ? config.headscale_servers.map((s) => (s.id === existing.id ? srv : s))
      : [srv, ...config.headscale_servers];
    const savedUrls = [
      url,
      ...config.saved_headscale_urls.filter((u) => !sameControlUrl(u, url)),
    ].slice(0, 10);
    onSaveConfig({
      ...config,
      headscale_servers: nextServers,
      saved_headscale_urls: savedUrls,
    });
    return srv;
  };

  const handleQuickLogin = () => {
    const url = normalizeControlUrl(quickUrl);
    if (!url) return;
    const srv = upsertServer(url, quickName, quickHost);
    api.runCommand("headscale_connect", {
      control_url: srv.control_url,
      auth_key: authMode === "key" ? quickKey.trim() : "",
      hostname: quickHost.trim(),
      profile_name: srv.name,
      advertise_tags: srv.default_tags,
      advertise_exit_node: srv.advertise_exit_node,
      corp_dns: srv.corp_dns,
      route_all: srv.route_all,
      create_new_profile: snap.profiles.length > 0,
    });
    setQuickKey("");
  };

  const saveCurrentCustomServer = () => {
    if (!controlUrl) return;
    upsertServer(controlUrl, "", "");
    api.runCommand("notify_toast", {
      kind: "success",
      text: tr(lang, "已收藏当前 Headscale 服务器", "Saved current Headscale server"),
    });
  };

  const showQuickHeadscale =
    snap.connected_to_daemon &&
    (snap.ipn_state === "NeedsLogin" || snap.ipn_state === "NoState");

  return (
    <div className="space-y-4">
      <PageHeader
        title={tr(lang, "概览", "Overview")}
        actions={
          <>
            {snap.connected_to_daemon && (
              <Button onClick={() => api.openAdminConsole()}>
                <ExternalLink className="h-3.5 w-3.5" />
                {tr(lang, "管理控制台", "Admin Console")}
              </Button>
            )}
            <Button onClick={() => api.runCommand("refresh_all")}>
              <RefreshCw className="h-3.5 w-3.5" />
              {tr(lang, "刷新", "Refresh")}
            </Button>
          </>
        }
      />

      {!snap.connected_to_daemon ? (
        <Card>
          <div className="flex items-center gap-2">
            <Badge tone="danger">{tr(lang, "离线", "OFFLINE")}</Badge>
            <span className="font-semibold">
              {tr(
                lang,
                "无法连接到本机 tailscaled 本地接口",
                "Cannot connect to local tailscaled LocalAPI",
              )}
            </span>
          </div>
          {snap.last_error && (
            <p className="font-mono-code mt-2 text-xs text-[var(--muted)]">
              {snap.last_error}
            </p>
          )}
          <div className="mt-3 flex flex-wrap gap-2">
            {snap.bundled_tailscaled_path && !snap.managed_daemon_running && (
              <Button
                variant="primary"
                onClick={() => api.runCommand("start_bundled_daemon")}
              >
                {tr(lang, "启动内置 tailscaled", "Start Built-in tailscaled")}
              </Button>
            )}
            <Button
              variant={snap.bundled_tailscaled_path && !snap.managed_daemon_running ? "default" : "primary"}
              onClick={() => api.runCommand("refresh_all")}
            >
              {tr(lang, "重试连接", "Retry")}
            </Button>
            <Button onClick={() => onNavigate("settings")}>
              {tr(lang, "前往设置检查 / 启动", "Open Settings & Daemon")}
            </Button>
          </div>
        </Card>
      ) : (
        <>
          <Card>
            <div className="flex flex-wrap items-start justify-between gap-4">
              <div>
                <div className="mb-2 flex flex-wrap items-center gap-2">
                  <Badge tone={stateTone}>{stateLabel(lang, snap.ipn_state)}</Badge>
                  {snap.managed_daemon_running && (
                    <Badge tone="success">{tr(lang, "内置引擎", "Built-in")}</Badge>
                  )}
                  {isCustom && <Badge tone="accent">Headscale</Badge>}
                  {st && !st.TUN && <Badge tone="warning">Userspace</Badge>}
                  {snap.prefs?.ShieldsUp && <Badge tone="warning">Shields Up</Badge>}
                  {snap.update_info &&
                    !snap.update_info.RunningLatest &&
                    snap.update_info.LatestVersion && (
                      <Badge tone="warning">
                        Update {snap.update_info.LatestVersion}
                      </Badge>
                    )}
                </div>
                <h2 className="text-2xl font-bold">
                  {st?.Self?.HostName || "Unknown"}
                </h2>
                {controlUrl && (
                  <div className="mt-1 flex flex-wrap items-center gap-2">
                    {matchedServer && (
                      <Badge tone="accent">{matchedServer.name}</Badge>
                    )}
                    <p className="font-mono-code text-xs text-[var(--muted)]">
                      {controlUrl}
                    </p>
                    {isCustom && !matchedServer && (
                      <Button size="sm" onClick={saveCurrentCustomServer}>
                        {tr(lang, "收藏此服务器", "Save Server")}
                      </Button>
                    )}
                  </div>
                )}
              </div>

              <div>
                {snap.ipn_state === "NeedsLogin" ? (
                  <Button
                    variant="primary"
                    onClick={() => onNavigate("accounts")}
                  >
                    {tr(lang, "配置 / 登录 Headscale", "Configure Headscale")}
                  </Button>
                ) : snap.prefs?.WantRunning || snap.ipn_state === "Running" ? (
                  <Button onClick={() => api.runCommand("disconnect")}>
                    {tr(lang, "断开连接", "Disconnect")}
                  </Button>
                ) : (
                  <Button
                    variant="primary"
                    onClick={() => api.runCommand("connect")}
                  >
                    {tr(lang, "连接", "Connect")}
                  </Button>
                )}
              </div>
            </div>

            {st?.Self && (
              <div className="mt-4 flex flex-wrap items-center gap-2 border-t border-[var(--border)] pt-3">
                {peerIPv4(st.Self) && (
                  <div className="flex items-center gap-1.5">
                    <span className="text-xs text-[var(--muted)]">IPv4</span>
                    <CopyChip
                      value={peerIPv4(st.Self)!}
                      onCopy={api.copyText}
                      title={tr(lang, "点击复制", "Click to copy")}
                    />
                  </div>
                )}
                {peerIPv6(st.Self) && (
                  <div className="flex items-center gap-1.5">
                    <span className="text-xs text-[var(--muted)]">IPv6</span>
                    <CopyChip
                      value={peerIPv6(st.Self)!}
                      onCopy={api.copyText}
                      title={tr(lang, "点击复制", "Click to copy")}
                    />
                  </div>
                )}
                {st.Self.DNSName && (
                  <div className="flex items-center gap-1.5">
                    <span className="text-xs text-[var(--muted)]">DNS</span>
                    <CopyChip
                      value={st.Self.DNSName.replace(/\.$/, "")}
                      onCopy={api.copyText}
                    />
                  </div>
                )}
                {st.Self.Relay && (
                  <span className="text-xs text-[var(--muted)]">
                    DERP: {st.Self.Relay}
                  </span>
                )}
              </div>
            )}

            {proc && (proc.socks5_server || proc.http_proxy) && (
              <div className="mt-2 flex flex-wrap items-center gap-3 text-xs">
                {proc.socks5_server && (
                  <div className="flex items-center gap-1.5">
                    <span className="text-[var(--muted)]">SOCKS5</span>
                    <CopyChip value={proc.socks5_server} onCopy={api.copyText} />
                  </div>
                )}
                {proc.http_proxy && (
                  <div className="flex items-center gap-1.5">
                    <span className="text-[var(--muted)]">HTTP Proxy</span>
                    <CopyChip value={proc.http_proxy} onCopy={api.copyText} />
                  </div>
                )}
              </div>
            )}
          </Card>

          {showQuickHeadscale && (
            <Card className="space-y-3 border-[var(--accent)]/50 bg-[var(--accent-soft)]/30">
              <div className="flex flex-wrap items-center justify-between gap-2">
                <div>
                  <p className="text-sm font-semibold">
                    {tr(lang, "快速登录私有 Headscale 服务器", "Quick Connect to Private Headscale")}
                  </p>
                  <p className="text-xs text-[var(--muted)]">
                    {tr(
                      lang,
                      "输入私有控制面地址并保存，支持浏览器认证或 Pre-Auth Key 一键登录。",
                      "Save your private Headscale URL and log in via browser auth or Pre-Auth Key.",
                    )}
                  </p>
                </div>
                <Button size="sm" onClick={() => onNavigate("accounts")}>
                  {tr(lang, "完整服务器管理", "Manage Servers")}
                </Button>
              </div>

              {config.headscale_servers.length > 0 && (
                <div className="flex flex-wrap items-center gap-1.5 text-xs">
                  <span className="text-[var(--muted)]">{tr(lang, "已保存:", "Saved:")}</span>
                  {config.headscale_servers.map((srv) => (
                    <Button
                      key={srv.id}
                      size="sm"
                      variant={sameControlUrl(quickUrl, srv.control_url) ? "primary" : "default"}
                      onClick={() => {
                        setQuickUrl(srv.control_url);
                        setQuickName(srv.name);
                        setQuickHost(srv.default_hostname);
                        setProbeRes(null);
                      }}
                    >
                      {srv.name}
                    </Button>
                  ))}
                </div>
              )}

              <div className="grid grid-cols-1 gap-2 sm:grid-cols-[120px_1fr] sm:items-center">
                <span className="text-xs text-[var(--muted)]">Control URL</span>
                <Input
                  value={quickUrl}
                  onChange={(v) => {
                    setQuickUrl(v);
                    setProbeRes(null);
                  }}
                  placeholder="https://headscale.example.com"
                  className="w-full max-w-md"
                />
                <span className="text-xs text-[var(--muted)]">{tr(lang, "备注名称", "Name")}</span>
                <Input
                  value={quickName}
                  onChange={setQuickName}
                  placeholder={tr(lang, "例如：公司内网 / 家庭节点", "e.g. Home / Office")}
                  className="w-60"
                />
                <span className="text-xs text-[var(--muted)]">{tr(lang, "登录方式", "Auth Mode")}</span>
                <div className="flex flex-wrap gap-2">
                  <Button
                    size="sm"
                    variant={authMode === "browser" ? "primary" : "default"}
                    onClick={() => setAuthMode("browser")}
                  >
                    {tr(lang, "浏览器认证", "Browser Auth")}
                  </Button>
                  <Button
                    size="sm"
                    variant={authMode === "key" ? "primary" : "default"}
                    onClick={() => setAuthMode("key")}
                  >
                    Pre-Auth Key
                  </Button>
                </div>
                {authMode === "key" && (
                  <>
                    <span className="text-xs text-[var(--muted)]">Auth Key</span>
                    <div className="flex flex-wrap gap-2">
                      <Input
                        type={showKey ? "text" : "password"}
                        value={quickKey}
                        onChange={setQuickKey}
                        placeholder="hskey-auth-... / tskey-auth-..."
                        className="w-full max-w-sm"
                      />
                      <Button size="sm" onClick={() => setShowKey((v) => !v)}>
                        {showKey ? tr(lang, "隐藏", "Hide") : tr(lang, "显示", "Show")}
                      </Button>
                    </div>
                  </>
                )}
                <span className="text-xs text-[var(--muted)]">{tr(lang, "主机名 (可选)", "Hostname (opt)")}</span>
                <Input value={quickHost} onChange={setQuickHost} className="w-60" />
              </div>

              {probeRes && (
                <div className="flex flex-wrap items-center gap-2 text-xs">
                  <Badge tone={probeRes.ok ? "success" : "danger"}>
                    {probeRes.ok ? `${probeRes.latency_ms} ms` : tr(lang, "连接失败", "Failed")}
                  </Badge>
                  <span className={probeRes.ok ? "text-emerald-400" : "text-rose-400"}>
                    {probeRes.message}
                  </span>
                </div>
              )}

              <div className="flex flex-wrap gap-2">
                <Button
                  variant="primary"
                  disabled={!quickUrl.trim() || (authMode === "key" && !quickKey.trim())}
                  onClick={handleQuickLogin}
                >
                  {tr(lang, "保存并登录 Headscale", "Save & Log In")}
                </Button>
                <Button disabled={!quickUrl.trim() || probing} onClick={handleQuickProbe}>
                  {probing ? tr(lang, "测试中...", "Testing...") : tr(lang, "测试连通性", "Test Server")}
                </Button>
              </div>
            </Card>
          )}

          {st && st.Health?.length > 0 && (
            <Card className="border-rose-500/50 bg-rose-500/10">
              <p className="text-sm font-semibold text-rose-400">
                {tr(lang, "健康检查提示", "Health Warnings")}
              </p>
              <ul className="mt-1 space-y-1 text-xs">
                {st.Health.map((h, i) => (
                  <li key={i}>• {h}</li>
                ))}
              </ul>
            </Card>
          )}

          <div className="grid grid-cols-2 gap-3 lg:grid-cols-4">
            <Card>
              <p className="text-xs text-[var(--muted)]">{tr(lang, "网络节点", "Peers")}</p>
              <p className="mt-1 text-2xl font-bold">
                {onlinePeers} / {peers.length}
              </p>
              <p className="text-[11px] text-[var(--muted)]">
                {tr(lang, "在线 / 总计", "Online / Total")}
              </p>
            </Card>
            <Card>
              <p className="text-xs text-[var(--muted)]">{tr(lang, "出口节点", "Exit Node")}</p>
              <p className="mt-1 truncate text-lg font-bold">{activeExit}</p>
              <p className="text-[11px] text-[var(--muted)]">
                {isAdvertisingExitNode(snap.prefs)
                  ? tr(lang, "本机已宣告出口", "Advertising exit")
                  : tr(lang, "可在出口页切换", "Manage in Exit Nodes")}
              </p>
            </Card>
            <Card>
              <p className="text-xs text-[var(--muted)]">Serve / Drive</p>
              <p className="mt-1 text-2xl font-bold">
                {serveRules} / {snap.drive_shares.length}
              </p>
              <p className="text-[11px] text-[var(--muted)]">
                {tr(lang, "规则 / 共享目录", "Rules / Shares")}
              </p>
            </Card>
            <Card>
              <p className="text-xs text-[var(--muted)]">{tr(lang, "累计流量", "Traffic")}</p>
              <p className="mt-1 text-base font-bold">↓ {formatBytes(totalRx)}</p>
              <p className="text-xs text-[var(--muted)]">↑ {formatBytes(totalTx)}</p>
            </Card>
          </div>

          {snap.pins.Devices?.length > 0 && st && (
            <Card>
              <div className="mb-2 flex items-center gap-1.5 text-sm font-semibold">
                <Star className="h-4 w-4 text-amber-400" />
                {tr(lang, "收藏设备", "Pinned Devices")}
              </div>
              <div className="flex flex-wrap gap-2">
                {snap.pins.Devices.map((pin) => {
                  const p = peers.find((x) => x.ID === pin.ID);
                  if (!p) return null;
                  return (
                    <Button
                      key={p.ID}
                      size="sm"
                      onClick={() => {
                        onSelectPeer(p.ID);
                        onNavigate("devices");
                      }}
                    >
                      <span
                        className={`h-2 w-2 rounded-full ${p.Online ? "bg-emerald-400" : "bg-slate-500"}`}
                      />
                      {peerDisplayName(p)} ({peerIPv4(p) ?? "-"})
                    </Button>
                  );
                })}
              </div>
            </Card>
          )}

          {snap.prefs && (
            <Card>
              <p className="mb-3 text-sm font-semibold">
                {tr(lang, "常用开关", "Quick Controls")}
              </p>
              <div className="flex flex-wrap gap-5">
                <CheckRow
                  checked={snap.prefs.RouteAll}
                  onChange={(v) =>
                    api.runCommand("patch_prefs", { RouteAll: v, RouteAllSet: true })
                  }
                  label={tr(lang, "接受子网路由", "Accept Routes")}
                />
                <CheckRow
                  checked={snap.prefs.CorpDNS}
                  onChange={(v) =>
                    api.runCommand("patch_prefs", { CorpDNS: v, CorpDNSSet: true })
                  }
                  label={tr(lang, "使用 Tailscale DNS", "Use Tailscale DNS")}
                />
                <CheckRow
                  checked={snap.prefs.ShieldsUp}
                  onChange={(v) =>
                    api.runCommand("patch_prefs", { ShieldsUp: v, ShieldsUpSet: true })
                  }
                  label="Shields Up"
                />
                <CheckRow
                  checked={isAdvertisingExitNode(snap.prefs)}
                  onChange={(v) => api.runCommand("set_advertise_exit_node", v)}
                  label={tr(lang, "本机作为出口节点", "Advertise Exit Node")}
                />
                <CheckRow
                  checked={!!snap.prefs.AutoExitNode}
                  onChange={(v) => api.runCommand("set_auto_exit_node", v)}
                  label={tr(lang, "自动出口 (auto:any)", "Auto Exit Node")}
                />
              </div>
            </Card>
          )}

          {st && !st.TUN && (
            <Card className="border-amber-500/30 bg-amber-500/5">
              <p className="text-xs leading-relaxed text-amber-300">
                {tr(
                  lang,
                  "提示：当前 tailscaled 运行于 userspace-networking 模式（无 TUN 网卡）。系统默认路由不会直接转发 100.64.x.x，请使用上方显示的 SOCKS5 / HTTP 代理地址；LocalAPI、Ping、Taildrop、Serve、DNS Query 与控制面功能均正常可用。",
                  "Note: tailscaled is running in userspace-networking mode (no TUN interface). OS routes do not forward 100.64.x.x directly; use the SOCKS5/HTTP proxy flags shown above. LocalAPI, Ping, Taildrop, Serve, DNS Query, and control-plane features remain available.",
                )}
              </p>
            </Card>
          )}
        </>
      )}
    </div>
  );
}
