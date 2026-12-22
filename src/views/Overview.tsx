import { ExternalLink, RefreshCw, Star } from "lucide-react";
import { api } from "../api";
import { Badge, Button, Card, CheckRow, CopyChip, PageHeader } from "../components/ui";
import { stateLabel, tr } from "../i18n";
import {
  type BackendSnapshot,
  type Lang,
  type TabId,
  formatBytes,
  isAdvertisingExitNode,
  isCustomControlUrl,
  peerDisplayName,
  peerIPv4,
  peerIPv6,
} from "../types";

export function Overview({
  snap,
  lang,
  onNavigate,
  onSelectPeer,
}: {
  snap: BackendSnapshot;
  lang: Lang;
  onNavigate: (tab: TabId) => void;
  onSelectPeer: (id: string) => void;
}) {
  const controlUrl =
    snap.prefs?.ControlURL || snap.current_profile?.ControlURL || "";
  const isCustom = isCustomControlUrl(controlUrl);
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

      {snap.browse_to_url && (
        <Card className="border-amber-500/60 bg-amber-500/10">
          <div className="flex flex-wrap items-center justify-between gap-2">
            <div>
              <p className="text-sm font-semibold text-amber-400">
                {tr(lang, "需要完成浏览器认证", "Browser authentication required")}
              </p>
              <p className="font-mono-code mt-1 break-all text-xs text-[var(--muted)]">
                {snap.browse_to_url}
              </p>
            </div>
            <div className="flex items-center gap-2">
              <Button variant="primary" onClick={() => api.openUrl(snap.browse_to_url!)}>
                {tr(lang, "打开浏览器", "Open Browser")}
              </Button>
              <Button onClick={() => api.copyText(snap.browse_to_url!)}>
                {tr(lang, "复制链接", "Copy URL")}
              </Button>
              <Button variant="ghost" onClick={() => api.runCommand("clear_browse_url")}>
                {tr(lang, "关闭", "Dismiss")}
              </Button>
            </div>
          </div>
        </Card>
      )}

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
                  <p className="font-mono-code mt-0.5 text-xs text-[var(--muted)]">
                    {controlUrl}
                  </p>
                )}
              </div>

              <div>
                {snap.ipn_state === "NeedsLogin" ? (
                  <Button
                    variant="primary"
                    onClick={() => api.runCommand("login_interactive")}
                  >
                    {tr(lang, "登录", "Log In")}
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
