import { useEffect, useRef, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import {
  Activity,
  FolderUp,
  Globe,
  LayoutDashboard,
  Network,
  Server,
  Settings,
  Users,
} from "lucide-react";
import { api } from "./api";
import { Button, Card } from "./components/ui";
import { endpointKindLabel, tr } from "./i18n";
import {
  type AppConfig,
  type BackendSnapshot,
  type TabId,
  type ToastMessage,
  extractHeadscaleRegisterKey,
  formatBytes,
} from "./types";
import { Accounts } from "./views/Accounts";
import { Devices } from "./views/Devices";
import { Diagnostics } from "./views/Diagnostics";
import { ExitNodes } from "./views/ExitNodes";
import { FilesDrive } from "./views/FilesDrive";
import { Overview } from "./views/Overview";
import { Serve } from "./views/Serve";
import { SettingsDaemon } from "./views/SettingsDaemon";

const EMPTY_SNAPSHOT: BackendSnapshot = {
  connected_to_daemon: false,
  pipe_path: "",
  available_pipes: [],
  daemon_processes: [],
  managed_daemon_running: false,
  managed_daemon_log_path: "",
  ipn_state: "NoState",
  pins: { Devices: [], ExitNodes: [], Services: [] },
  profiles: [],
  file_targets: [],
  waiting_files: [],
  drive_shares: [],
  serve_config: {},
  cert_domains: [],
  ip_forwarding_warning: "",
  logtap_active: false,
  logtap_lines: [],
  transfers: [],
  ping_history: [],
  event_log: [],
  app_version: "0.5.0",
  app_update: {
    current_version: "0.5.0",
    phase: "idle",
    downloaded_bytes: 0,
    auto_apply_pending: false,
  },
};

const DEFAULT_CONFIG: AppConfig = {
  lang: "zh_cn",
  theme: "dark",
  socket_override: "",
  minimize_to_tray: true,
  start_minimized: false,
  taildrop_download_dir: "",
  taildrop_auto_receive: false,
  admin_console_urls: {},
  saved_headscale_urls: [],
  headscale_servers: [],
  auto_open_auth_url: true,
  auto_start_bundled_daemon: true,
  stop_bundled_daemon_on_exit: true,
  bundled_tun_mode: "userspace-networking",
  bundled_socks5_addr: "",
  bundled_http_proxy_addr: "",
  bundled_no_logs_no_support: true,
  app_auto_check_updates: true,
  app_auto_install_updates: true,
  app_update_check_interval_hours: 4,
  app_update_endpoint_override: "",
  app_update_proxy: "",
  app_update_skipped_version: "",
  daemon_launcher: {
    tailscaled_path: "",
    statedir: "",
    tun_mode: "userspace-networking",
    socks5_addr: "",
    http_proxy_addr: "",
    wg_port: "",
    socket_path: "",
    windows_dev_mode: navigator.userAgent.includes("Windows"),
    no_logs_no_support: false,
  },
};

export default function App() {
  const [snap, setSnap] = useState<BackendSnapshot>(EMPTY_SNAPSHOT);
  const [config, setConfig] = useState<AppConfig>(DEFAULT_CONFIG);
  const [tab, setTab] = useState<TabId>("overview");
  const [selectedPeerId, setSelectedPeerId] = useState<string | null>(null);
  const [filesSubTab, setFilesSubTab] = useState<"taildrop" | "taildrive">("taildrop");
  const [taildropTargetId, setTaildropTargetId] = useState("");
  const [pendingFiles, setPendingFiles] = useState<string[]>([]);
  const [pingTarget, setPingTarget] = useState("");
  const [visibleToast, setVisibleToast] = useState<ToastMessage | null>(null);
  const lastToastIdRef = useRef<number | null>(null);

  useEffect(() => {
    api.getConfig().then(setConfig).catch(() => {});
    api.getSnapshot().then((initial) => {
      setSnap(initial);
      if (initial.toast) {
        lastToastIdRef.current = initial.toast.id;
      }
    }).catch(() => {});

    const unlistenSnap = listen<BackendSnapshot>("ts://snapshot", (event) => {
      setSnap(event.payload);
      const toast = event.payload.toast;
      if (toast && toast.id !== lastToastIdRef.current) {
        lastToastIdRef.current = toast.id;
        setVisibleToast(toast);
      }
    });

    const unlistenDrop = getCurrentWebview()
      .onDragDropEvent((event) => {
        if (event.payload.type === "drop") {
          const droppedPaths = event.payload.paths;
          if (droppedPaths.length > 0) {
            setPendingFiles((prev) =>
              Array.from(new Set([...prev, ...droppedPaths])),
            );
            setFilesSubTab("taildrop");
            setTab("files");
          }
        }
      })
      .catch(() => () => {});

    return () => {
      unlistenSnap.then((fn) => fn());
      unlistenDrop.then((fn) => fn());
    };
  }, []);

  useEffect(() => {
    if (!visibleToast) return;
    const timer = setTimeout(() => setVisibleToast(null), 4000);
    return () => clearTimeout(timer);
  }, [visibleToast?.id]);

  useEffect(() => {
    const root = document.documentElement;
    const apply = () => {
      const preferDark = window.matchMedia("(prefers-color-scheme: dark)").matches;
      const isLight =
        config.theme === "light" || (config.theme === "system" && !preferDark);
      root.classList.toggle("light", isLight);
    };
    apply();
    const mq = window.matchMedia("(prefers-color-scheme: dark)");
    mq.addEventListener("change", apply);
    return () => mq.removeEventListener("change", apply);
  }, [config.theme]);

  const handleSaveConfig = (next: AppConfig) => {
    setConfig(next);
    api.saveConfig(next).catch(() => {});
  };

  const lang = config.lang;
  const dotColor = !snap.connected_to_daemon
    ? "bg-slate-500"
    : snap.ipn_state === "Running"
      ? snap.prefs?.ExitNodeID || snap.prefs?.AutoExitNode
        ? "bg-emerald-400"
        : "bg-blue-500"
      : snap.ipn_state === "Starting"
        ? "bg-amber-400"
        : snap.ipn_state === "NeedsLogin" || snap.ipn_state === "NeedsMachineAuth"
          ? "bg-rose-500"
          : "bg-slate-500";

  const navItems: { id: TabId; label: string; icon: React.ReactNode }[] = [
    { id: "overview", label: tr(lang, "概览", "Overview"), icon: <LayoutDashboard className="h-4 w-4" /> },
    { id: "accounts", label: tr(lang, "Headscale / 账号", "Headscale / Accounts"), icon: <Users className="h-4 w-4" /> },
    { id: "devices", label: tr(lang, "网络设备", "Devices"), icon: <Network className="h-4 w-4" /> },
    { id: "exit_nodes", label: tr(lang, "出口节点", "Exit Nodes"), icon: <Globe className="h-4 w-4" /> },
    { id: "serve", label: tr(lang, "服务与转发", "Serve / Funnel"), icon: <Server className="h-4 w-4" /> },
    { id: "files", label: tr(lang, "文件与共享", "Files & Drive"), icon: <FolderUp className="h-4 w-4" /> },
    { id: "settings", label: tr(lang, "设置与进程", "Settings & Daemon"), icon: <Settings className="h-4 w-4" /> },
    { id: "diagnostics", label: tr(lang, "诊断与工具", "Diagnostics"), icon: <Activity className="h-4 w-4" /> },
  ];

  const versionShort = snap.status?.Version?.split("-")[0] || "-";
  const registerKey = extractHeadscaleRegisterKey(snap.browse_to_url);

  return (
    <div className="flex h-screen overflow-hidden bg-[var(--bg)] text-[var(--text)]">
      <aside className="flex w-56 shrink-0 flex-col border-r border-[var(--border)] bg-[var(--sidebar)] p-3">
        <div className="mb-4 flex items-center gap-2.5 px-2 pt-1">
          <span className={`h-3 w-3 rounded-full ${dotColor}`} />
          <span className="text-[15px] font-bold tracking-tight">Tailscale Rust UI</span>
        </div>

        <nav className="flex-1 space-y-1">
          {navItems.map((item) => {
            const active = tab === item.id;
            return (
              <button
                key={item.id}
                onClick={() => setTab(item.id)}
                className={`flex w-full cursor-pointer items-center gap-2.5 rounded-lg px-3 py-2 text-[13.5px] font-medium transition ${
                  active
                    ? "bg-[var(--accent-soft)] text-[var(--accent)]"
                    : "text-[var(--text)] hover:bg-[var(--chip)]"
                }`}
              >
                {item.icon}
                <span>{item.label}</span>
              </button>
            );
          })}
        </nav>

        <div className="space-y-1.5 rounded-lg border border-[var(--border)] bg-[var(--chip)] p-2.5 text-xs">
          <div className="flex items-center justify-between gap-1.5">
            <p className="font-mono-code font-semibold">App v{snap.app_version || "0.5.0"}</p>
            {(snap.app_update.phase === "available" ||
              snap.app_update.phase === "downloading" ||
              snap.app_update.phase === "installing" ||
              snap.app_update.phase === "restarting") && (
              <button
                type="button"
                onClick={() => setTab("settings")}
                className="cursor-pointer rounded-full border border-blue-500/40 bg-blue-500/15 px-1.5 py-0.5 text-[10px] font-semibold text-blue-400 transition hover:bg-blue-500/25"
              >
                {snap.app_update.phase === "downloading"
                  ? `${snap.app_update.total_bytes ? Math.min(100, Math.round((snap.app_update.downloaded_bytes * 100) / snap.app_update.total_bytes)) : 0}%`
                  : snap.app_update.phase === "installing" || snap.app_update.phase === "restarting"
                    ? tr(lang, "更新中", "Updating")
                    : `v${snap.app_update.latest_version ?? "new"}`}
              </button>
            )}
          </div>
          <p className="text-[11px] text-[var(--muted)]">
            TS v{versionShort} · {endpointKindLabel(lang, snap.pipe_kind)}
          </p>
        </div>
      </aside>

      <main className="relative flex-1 overflow-y-auto p-6">
        {(snap.app_update.phase === "available" ||
          snap.app_update.phase === "downloading" ||
          snap.app_update.phase === "installing" ||
          snap.app_update.phase === "restarting") &&
          (() => {
            const u = snap.app_update;
            const pct =
              u.total_bytes && u.total_bytes > 0
                ? Math.min(100, Math.round((u.downloaded_bytes * 100) / u.total_bytes))
                : 0;
            const notesSnippet = u.release_notes?.trim().split("\n")[0]?.slice(0, 140);
            return (
              <Card className="mb-4 border-blue-500/50 bg-blue-500/10">
                <div className="flex flex-wrap items-center justify-between gap-3">
                  <div className="min-w-0 flex-1 space-y-1">
                    <p className="text-sm font-semibold text-blue-400">
                      {u.phase === "available" &&
                        tr(
                          lang,
                          `发现新版本：v${u.current_version} → v${u.latest_version ?? ""}`,
                          `Update available: v${u.current_version} → v${u.latest_version ?? ""}`,
                        )}
                      {u.phase === "downloading" &&
                        (u.countdown_secs != null
                          ? tr(
                              lang,
                              `更新 v${u.latest_version ?? ""} 已下载完成，将在 ${u.countdown_secs} 秒后自动安装并重启`,
                              `Update v${u.latest_version ?? ""} downloaded — installing & restarting in ${u.countdown_secs}s`,
                            )
                          : tr(
                              lang,
                              `正在下载更新 v${u.latest_version ?? ""}...`,
                              `Downloading update v${u.latest_version ?? ""}...`,
                            ))}
                      {u.phase === "installing" &&
                        tr(
                          lang,
                          `正在安装更新 v${u.latest_version ?? ""}，请稍候...`,
                          `Installing update v${u.latest_version ?? ""}...`,
                        )}
                      {u.phase === "restarting" &&
                        tr(
                          lang,
                          `正在重启至最新版本 v${u.latest_version ?? ""}...`,
                          `Restarting into v${u.latest_version ?? ""}...`,
                        )}
                    </p>
                    {notesSnippet && u.phase === "available" && (
                      <p className="truncate text-xs text-[var(--muted)]">{notesSnippet}</p>
                    )}
                    {u.phase === "downloading" && (
                      <div className="space-y-1 pt-0.5">
                        <div className="h-1.5 w-full max-w-md overflow-hidden rounded-full bg-blue-950/60">
                          <div
                            className="h-full rounded-full bg-blue-500 transition-all duration-150"
                            style={{ width: `${u.countdown_secs != null ? 100 : pct}%` }}
                          />
                        </div>
                        <p className="font-mono-code text-[11px] text-[var(--muted)]">
                          {formatBytes(u.downloaded_bytes)}
                          {u.total_bytes ? ` / ${formatBytes(u.total_bytes)} (${pct}%)` : ""}
                        </p>
                      </div>
                    )}
                  </div>
                  <div className="flex flex-wrap items-center gap-2">
                    {u.phase === "available" && (
                      <>
                        <Button
                          variant="primary"
                          size="sm"
                          onClick={() => api.runCommand("install_app_update")}
                        >
                          {tr(lang, "立即更新并重启", "Update & Restart")}
                        </Button>
                        {u.latest_version && (
                          <Button
                            size="sm"
                            variant="ghost"
                            onClick={() =>
                              api.runCommand("skip_app_update_version", u.latest_version)
                            }
                          >
                            {tr(lang, "忽略此版本", "Skip Version")}
                          </Button>
                        )}
                      </>
                    )}
                    {u.phase === "downloading" && (
                      <>
                        {u.countdown_secs != null && (
                          <Button
                            variant="primary"
                            size="sm"
                            onClick={() => api.runCommand("install_app_update")}
                          >
                            {tr(lang, "立即安装重启", "Install & Restart Now")}
                          </Button>
                        )}
                        <Button
                          size="sm"
                          onClick={() => api.runCommand("cancel_app_update")}
                        >
                          {u.countdown_secs != null
                            ? tr(lang, "暂缓本次", "Later")
                            : tr(lang, "取消", "Cancel")}
                        </Button>
                      </>
                    )}
                    <Button size="sm" variant="ghost" onClick={() => setTab("settings")}>
                      {tr(lang, "更新设置", "Settings")}
                    </Button>
                  </div>
                </div>
              </Card>
            );
          })()}
        {snap.browse_to_url && (
          <Card className="mb-4 border-amber-500/60 bg-amber-500/10">
            <div className="flex flex-wrap items-center justify-between gap-2">
              <div className="min-w-0 flex-1">
                <p className="text-sm font-semibold text-amber-400">
                  {registerKey
                    ? tr(lang, "等待 Headscale 设备注册 / 授权", "Waiting for Headscale Device Registration")
                    : tr(lang, "需要完成浏览器认证", "Browser authentication required")}
                </p>
                <p className="font-mono-code mt-1 break-all text-xs text-[var(--muted)]">
                  {snap.browse_to_url}
                </p>
                {registerKey && (
                  <p className="font-mono-code mt-1 text-[11px] text-amber-300/90">
                    headscale nodes register --user &lt;USER&gt; --key {registerKey}
                  </p>
                )}
              </div>
              <div className="flex flex-wrap items-center gap-2">
                <Button variant="primary" size="sm" onClick={() => api.openUrl(snap.browse_to_url!)}>
                  {tr(lang, "打开浏览器", "Open Browser")}
                </Button>
                <Button size="sm" onClick={() => api.copyText(snap.browse_to_url!)}>
                  {tr(lang, "复制链接", "Copy URL")}
                </Button>
                {registerKey && (
                  <Button
                    size="sm"
                    onClick={() =>
                      api.copyText(`headscale nodes register --user <USER> --key ${registerKey}`)
                    }
                  >
                    {tr(lang, "复制注册命令", "Copy Register Cmd")}
                  </Button>
                )}
                <Button size="sm" variant="ghost" onClick={() => api.runCommand("clear_browse_url")}>
                  {tr(lang, "关闭", "Dismiss")}
                </Button>
              </div>
            </div>
          </Card>
        )}

        {tab === "overview" && (
          <Overview
            snap={snap}
            config={config}
            lang={lang}
            onNavigate={setTab}
            onSelectPeer={setSelectedPeerId}
            onSaveConfig={handleSaveConfig}
          />
        )}
        {tab === "devices" && (
          <Devices
            snap={snap}
            lang={lang}
            selectedPeerId={selectedPeerId}
            onSelectPeer={setSelectedPeerId}
            onNavigate={setTab}
            onJumpTaildrop={(id) => {
              setTaildropTargetId(id);
              setFilesSubTab("taildrop");
              setTab("files");
            }}
            onJumpDiag={(ip) => {
              setPingTarget(ip);
              setTab("diagnostics");
            }}
          />
        )}
        {tab === "exit_nodes" && <ExitNodes snap={snap} lang={lang} />}
        {tab === "serve" && <Serve snap={snap} lang={lang} />}
        {tab === "files" && (
          <FilesDrive
            snap={snap}
            config={config}
            lang={lang}
            subTab={filesSubTab}
            setSubTab={setFilesSubTab}
            targetId={taildropTargetId}
            setTargetId={setTaildropTargetId}
            pendingFiles={pendingFiles}
            setPendingFiles={setPendingFiles}
          />
        )}
        {tab === "accounts" && (
          <Accounts
            snap={snap}
            config={config}
            lang={lang}
            onSaveConfig={handleSaveConfig}
          />
        )}
        {tab === "settings" && (
          <SettingsDaemon
            snap={snap}
            config={config}
            lang={lang}
            onSaveConfig={handleSaveConfig}
          />
        )}
        {tab === "diagnostics" && (
          <Diagnostics
            snap={snap}
            lang={lang}
            pingTarget={pingTarget}
            setPingTarget={setPingTarget}
          />
        )}

        {visibleToast && (
          <div
            onClick={() => setVisibleToast(null)}
            title={tr(lang, "点击关闭", "Click to dismiss")}
            className={`fixed right-5 bottom-5 z-40 cursor-pointer rounded-lg border bg-[var(--card)] px-4 py-2.5 text-xs font-medium shadow-xl ${
              visibleToast.kind === "success"
                ? "border-emerald-500 text-emerald-400"
                : visibleToast.kind === "error"
                  ? "border-rose-500 text-rose-400"
                  : visibleToast.kind === "warning"
                    ? "border-amber-500 text-amber-400"
                    : "border-blue-500 text-blue-400"
            }`}
          >
            {visibleToast.text}
          </div>
        )}
      </main>
    </div>
  );
}
