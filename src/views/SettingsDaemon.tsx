import { useEffect, useState } from "react";
import { open } from "@tauri-apps/plugin-dialog";
import { api } from "../api";
import { Badge, Button, Card, CheckRow, Input, Modal, PageHeader } from "../components/ui";
import { endpointKindLabel, tr } from "../i18n";
import {
  type AppConfig,
  type BackendSnapshot,
  type Lang,
  type ThemeMode,
  formatBytes,
  subnetRoutes,
} from "../types";

export function SettingsDaemon({
  snap,
  config,
  lang,
  onSaveConfig,
}: {
  snap: BackendSnapshot;
  config: AppConfig;
  lang: Lang;
  onSaveConfig: (next: AppConfig) => void;
}) {
  const [socketInput, setSocketInput] = useState(config.socket_override);
  const [autostart, setAutostart] = useState(false);
  const [hostname, setHostname] = useState(snap.prefs?.Hostname ?? "");
  const [profileName, setProfileName] = useState(snap.prefs?.ProfileName ?? "");
  const [routes, setRoutes] = useState(subnetRoutes(snap.prefs).join(", "));
  const [tags, setTags] = useState((snap.prefs?.AdvertiseTags ?? []).join(", "));
  const [relayPort, setRelayPort] = useState(
    snap.prefs?.RelayServerPort != null ? String(snap.prefs.RelayServerPort) : "",
  );
  const [relayEps, setRelayEps] = useState(
    (snap.prefs?.RelayServerStaticEndpoints ?? []).join(", "),
  );
  const [confirmRemote, setConfirmRemote] = useState(false);

  const [launcher, setLauncher] = useState(config.daemon_launcher);
  const [bTun, setBTun] = useState(config.bundled_tun_mode);
  const [bSocks5, setBSocks5] = useState(config.bundled_socks5_addr);
  const [bHttp, setBHttp] = useState(config.bundled_http_proxy_addr);
  const [updEndpoint, setUpdEndpoint] = useState(config.app_update_endpoint_override);
  const [updProxy, setUpdProxy] = useState(config.app_update_proxy);
  const isWindows = navigator.userAgent.includes("Windows");

  useEffect(() => {
    api.getAutostart().then(setAutostart).catch(() => {});
  }, []);

  useEffect(() => {
    setSocketInput(config.socket_override);
  }, [config.socket_override]);

  useEffect(() => {
    setLauncher(config.daemon_launcher);
  }, [config.daemon_launcher]);

  useEffect(() => {
    setBTun(config.bundled_tun_mode);
    setBSocks5(config.bundled_socks5_addr);
    setBHttp(config.bundled_http_proxy_addr);
  }, [config.bundled_tun_mode, config.bundled_socks5_addr, config.bundled_http_proxy_addr]);

  useEffect(() => {
    setUpdEndpoint(config.app_update_endpoint_override);
    setUpdProxy(config.app_update_proxy);
  }, [config.app_update_endpoint_override, config.app_update_proxy]);

  const prefsFingerprint = snap.prefs
    ? JSON.stringify([
        snap.prefs.Hostname ?? "",
        snap.prefs.ProfileName ?? "",
        subnetRoutes(snap.prefs),
        snap.prefs.AdvertiseTags ?? [],
        snap.prefs.RelayServerPort ?? null,
        snap.prefs.RelayServerStaticEndpoints ?? [],
      ])
    : "";

  useEffect(() => {
    if (!snap.prefs) return;
    setHostname(snap.prefs.Hostname ?? "");
    setProfileName(snap.prefs.ProfileName ?? "");
    setRoutes(subnetRoutes(snap.prefs).join(", "));
    setTags((snap.prefs.AdvertiseTags ?? []).join(", "));
    setRelayPort(
      snap.prefs.RelayServerPort != null ? String(snap.prefs.RelayServerPort) : "",
    );
    setRelayEps((snap.prefs.RelayServerStaticEndpoints ?? []).join(", "));
  }, [prefsFingerprint]);

  const toggleAutostart = async (val: boolean) => {
    try {
      await api.setAutostart(val);
      setAutostart(val);
      api.runCommand("notify_toast", {
        kind: "success",
        text: tr(lang, "开机自启已更新", "Startup setting updated"),
      });
    } catch (e) {
      api.runCommand("notify_toast", { kind: "error", text: String(e) });
    }
  };

  const buildLauncherCmd = () => {
    const exe = launcher.tailscaled_path.trim() || "tailscaled";
    const parts = [`"${exe}"`];
    if (launcher.tun_mode.trim()) parts.push(`--tun=${launcher.tun_mode.trim()}`);
    if (launcher.statedir.trim()) parts.push(`--statedir=${launcher.statedir.trim()}`);
    if (launcher.socks5_addr.trim()) parts.push(`--socks5-server=${launcher.socks5_addr.trim()}`);
    if (launcher.http_proxy_addr.trim())
      parts.push(`--outbound-http-proxy-listen=${launcher.http_proxy_addr.trim()}`);
    if (launcher.wg_port.trim()) parts.push(`--port=${launcher.wg_port.trim()}`);
    if (launcher.socket_path?.trim()) parts.push(`--socket=${launcher.socket_path.trim()}`);
    if (isWindows && launcher.windows_dev_mode) parts.push("--windows-mode=dev");
    if (launcher.no_logs_no_support) parts.push("--no-logs-no-support");
    return parts.join(" ");
  };

  return (
    <div className="space-y-4">
      <PageHeader title={tr(lang, "设置与守护进程管理", "Settings & Daemon")} />

      <Card className="space-y-3">
        <p className="text-sm font-semibold">
          {tr(lang, "界面与系统集成", "UI & OS Integration")}
        </p>
        <div className="flex flex-wrap items-center gap-4">
          <div className="flex items-center gap-2 text-xs">
            <span className="text-[var(--muted)]">{tr(lang, "语言", "Language")}:</span>
            {(
              [
                ["zh_cn", "简体中文"],
                ["en_us", "English"],
              ] as [Lang, string][]
            ).map(([k, lbl]) => (
              <Button
                key={k}
                size="sm"
                variant={config.lang === k ? "primary" : "default"}
                onClick={() => onSaveConfig({ ...config, lang: k })}
              >
                {lbl}
              </Button>
            ))}
          </div>
          <div className="flex items-center gap-2 text-xs">
            <span className="text-[var(--muted)]">{tr(lang, "主题", "Theme")}:</span>
            {(
              [
                ["dark", tr(lang, "深色", "Dark")],
                ["light", tr(lang, "浅色", "Light")],
                ["system", tr(lang, "跟随系统", "System")],
              ] as [ThemeMode, string][]
            ).map(([k, lbl]) => (
              <Button
                key={k}
                size="sm"
                variant={config.theme === k ? "primary" : "default"}
                onClick={() => onSaveConfig({ ...config, theme: k })}
              >
                {lbl}
              </Button>
            ))}
          </div>
        </div>

        <div className="flex flex-wrap gap-5">
          <CheckRow
            checked={config.minimize_to_tray}
            onChange={(v) => onSaveConfig({ ...config, minimize_to_tray: v })}
            label={tr(lang, "关闭窗口时最小化到托盘", "Minimize to tray on close")}
          />
          <CheckRow
            checked={config.start_minimized}
            onChange={(v) => onSaveConfig({ ...config, start_minimized: v })}
            label={tr(lang, "启动时最小化到托盘", "Start minimized to tray")}
          />
          <CheckRow
            checked={autostart}
            onChange={toggleAutostart}
            label={tr(lang, "开机自动启动", "Launch on login")}
          />
        </div>
      </Card>

      <Card className="space-y-3">
        {(() => {
          const u = snap.app_update;
          const pct =
            u.total_bytes && u.total_bytes > 0
              ? Math.min(100, Math.round((u.downloaded_bytes * 100) / u.total_bytes))
              : 0;
          const phaseTone =
            u.phase === "up_to_date"
              ? "success"
              : u.phase === "available" ||
                  u.phase === "downloading" ||
                  u.phase === "installing" ||
                  u.phase === "restarting"
                ? "accent"
                : u.phase === "error"
                  ? "danger"
                  : "muted";
          const phaseText = (() => {
            switch (u.phase) {
              case "checking":
                return tr(lang, "正在检查...", "Checking...");
              case "up_to_date":
                return tr(lang, "已是最新", "Up to date");
              case "available":
                return tr(lang, `可更新 v${u.latest_version ?? ""}`, `Update v${u.latest_version ?? ""}`);
              case "downloading":
                return u.countdown_secs != null
                  ? tr(lang, `${u.countdown_secs}s 后重启安装`, `Restarting in ${u.countdown_secs}s`)
                  : `${tr(lang, "下载中", "Downloading")} ${pct}%`;
              case "installing":
                return tr(lang, "正在安装...", "Installing...");
              case "restarting":
                return tr(lang, "正在重启...", "Restarting...");
              case "error":
                return tr(lang, "检查/更新失败", "Error");
              default:
                return tr(lang, "未检查", "Idle");
            }
          })();
          const busy =
            u.phase === "checking" ||
            u.phase === "downloading" ||
            u.phase === "installing" ||
            u.phase === "restarting";
          return (
            <>
              <div className="flex flex-wrap items-center justify-between gap-2">
                <div className="flex flex-wrap items-center gap-2">
                  <p className="text-sm font-semibold">
                    {tr(lang, "软件自动更新", "Software Auto-Update")}
                  </p>
                  <Badge tone="muted">v{snap.app_version || u.current_version || "0.5.0"}</Badge>
                  <Badge tone={phaseTone}>{phaseText}</Badge>
                </div>
                {u.last_checked_at && (
                  <span className="font-mono-code text-[11px] text-[var(--muted)]">
                    {tr(lang, "上次检查: ", "Last checked: ")}
                    {u.last_checked_at}
                  </span>
                )}
              </div>

              <div className="flex flex-wrap gap-5">
                <CheckRow
                  checked={config.app_auto_check_updates}
                  onChange={(v) => onSaveConfig({ ...config, app_auto_check_updates: v })}
                  label={tr(lang, "启动及后台自动检查新版本", "Automatically check for updates")}
                />
                <CheckRow
                  checked={config.app_auto_install_updates}
                  onChange={(v) => onSaveConfig({ ...config, app_auto_install_updates: v })}
                  label={tr(
                    lang,
                    "检测到新版后自动下载、安装并重启",
                    "Auto-download, install & restart on new release",
                  )}
                />
              </div>

              <div className="flex flex-wrap items-center gap-2 text-xs">
                <span className="text-[var(--muted)]">
                  {tr(lang, "后台检查间隔:", "Check interval:")}
                </span>
                {[1, 4, 12, 24].map((h) => (
                  <Button
                    key={h}
                    size="sm"
                    variant={config.app_update_check_interval_hours === h ? "primary" : "default"}
                    onClick={() => onSaveConfig({ ...config, app_update_check_interval_hours: h })}
                  >
                    {h}h
                  </Button>
                ))}
              </div>

              <div className="grid grid-cols-1 gap-2 border-t border-[var(--border)] pt-3 sm:grid-cols-[190px_1fr] sm:items-center">
                <span className="text-xs text-[var(--muted)]">
                  {tr(lang, "自定义更新源 URL (可选)", "Custom Endpoint URL (opt)")}
                </span>
                <Input
                  value={updEndpoint}
                  onChange={setUpdEndpoint}
                  placeholder="https://github.com/.../releases/latest/download/latest.json"
                  className="w-full max-w-lg"
                />
                <span className="text-xs text-[var(--muted)]">
                  {tr(lang, "更新代理 (可选)", "Update Proxy (opt)")}
                </span>
                <div className="flex flex-wrap gap-2">
                  <Input
                    value={updProxy}
                    onChange={setUpdProxy}
                    placeholder="http://127.0.0.1:7890"
                    className="w-60"
                  />
                  <Button
                    size="sm"
                    onClick={() => {
                      onSaveConfig({
                        ...config,
                        app_update_endpoint_override: updEndpoint.trim(),
                        app_update_proxy: updProxy.trim(),
                      });
                      api.runCommand("notify_toast", {
                        kind: "success",
                        text: tr(lang, "已保存更新配置", "Updater settings saved"),
                      });
                    }}
                  >
                    {tr(lang, "保存更新设置", "Save")}
                  </Button>
                </div>
              </div>

              {config.app_update_skipped_version && (
                <div className="flex flex-wrap items-center gap-2 text-xs">
                  <Badge tone="warning">
                    {tr(lang, "已忽略版本: ", "Skipped: ")}v{config.app_update_skipped_version}
                  </Badge>
                  <Button
                    size="sm"
                    onClick={() => onSaveConfig({ ...config, app_update_skipped_version: "" })}
                  >
                    {tr(lang, "清除忽略", "Clear")}
                  </Button>
                </div>
              )}

              {u.phase === "downloading" && (
                <div className="space-y-1">
                  <div className="h-1.5 w-full max-w-md overflow-hidden rounded-full bg-[var(--chip)]">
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

              {u.error && (
                <p className="font-mono-code break-all text-xs text-rose-400">{u.error}</p>
              )}

              <div className="flex flex-wrap gap-2">
                <Button
                  disabled={busy}
                  onClick={() =>
                    api.runCommand("check_app_update", {
                      manual: true,
                      auto_install: false,
                    })
                  }
                >
                  {tr(lang, "立即检查更新", "Check for Updates")}
                </Button>
                {u.phase === "available" && u.latest_version && (
                  <Button
                    variant="primary"
                    onClick={() => api.runCommand("install_app_update")}
                  >
                    {tr(
                      lang,
                      `下载并安装更新 v${u.latest_version}`,
                      `Download & Install v${u.latest_version}`,
                    )}
                  </Button>
                )}
                {(u.phase === "downloading" || u.countdown_secs != null) && (
                  <>
                    {u.countdown_secs != null && (
                      <Button
                        variant="primary"
                        onClick={() => api.runCommand("install_app_update")}
                      >
                        {tr(lang, "立即安装重启", "Install & Restart Now")}
                      </Button>
                    )}
                    <Button onClick={() => api.runCommand("cancel_app_update")}>
                      {tr(lang, "取消", "Cancel")}
                    </Button>
                  </>
                )}
                <Button
                  variant="ghost"
                  onClick={() =>
                    api.openUrl("https://github.com/smellgamed3/tailscale-rust-ui/releases")
                  }
                >
                  GitHub Releases
                </Button>
              </div>
            </>
          );
        })()}
      </Card>

      <Card className="space-y-3">
        <div className="flex flex-wrap items-center justify-between gap-2">
          <div className="flex items-center gap-2">
            <p className="text-sm font-semibold">
              {tr(lang, "内置开源 Tailscale 引擎 (All-in-One)", "Built-in Open-Source Tailscale Engine")}
            </p>
            <Badge
              tone={
                snap.managed_daemon_running
                  ? "success"
                  : snap.bundled_tailscaled_path
                    ? "accent"
                    : "muted"
              }
            >
              {snap.managed_daemon_running
                ? `${tr(lang, "运行中", "Running")} · PID ${snap.managed_daemon_pid ?? "-"}`
                : snap.bundled_tailscaled_path
                  ? tr(lang, "已内置（未托管运行）", "Bundled (Idle)")
                  : tr(lang, "未内置", "Not Bundled")}
            </Badge>
          </div>
          {snap.managed_daemon_log_path && (
            <Button
              size="sm"
              onClick={() => {
                const dir = snap.managed_daemon_log_path.replace(/[/\\][^/\\]+$/, "");
                api.openPath(dir);
              }}
            >
              {tr(lang, "打开日志目录", "Open Logs")}
            </Button>
          )}
        </div>

        {snap.bundled_tailscaled_path ? (
          <>
            <div className="space-y-0.5 text-xs">
              {snap.bundled_tailscaled_version && (
                <p>
                  <span className="text-[var(--muted)]">{tr(lang, "内置版本: ", "Version: ")}</span>
                  <span className="font-mono-code font-semibold">{snap.bundled_tailscaled_version}</span>
                </p>
              )}
              <p className="font-mono-code break-all text-[11px] text-[var(--muted)]">
                {snap.bundled_tailscaled_path}
              </p>
              {snap.tailscale_cli_uses_be_cli && (
                <p className="text-[11px] text-emerald-400">
                  {tr(
                    lang,
                    "已启用单二进制集成 CLI (ts_include_cli / TS_BE_CLI=true)，无需额外安装 tailscale CLI。",
                    "Built-in multicall CLI enabled (ts_include_cli / TS_BE_CLI=true).",
                  )}
                </p>
              )}
            </div>

            <div className="flex flex-wrap gap-5">
              <CheckRow
                checked={config.auto_start_bundled_daemon}
                onChange={(v) => onSaveConfig({ ...config, auto_start_bundled_daemon: v })}
                label={tr(
                  lang,
                  "未检测到系统 tailscaled 时自动启动内置引擎",
                  "Auto-start built-in engine if no external daemon found",
                )}
              />
              <CheckRow
                checked={config.stop_bundled_daemon_on_exit}
                onChange={(v) => onSaveConfig({ ...config, stop_bundled_daemon_on_exit: v })}
                label={tr(lang, "退出应用时停止内置引擎", "Stop built-in engine on quit")}
              />
              <CheckRow
                checked={config.bundled_no_logs_no_support}
                onChange={(v) => onSaveConfig({ ...config, bundled_no_logs_no_support: v })}
                label="--no-logs-no-support"
              />
            </div>

            <div className="grid grid-cols-1 gap-2 border-t border-[var(--border)] pt-3 sm:grid-cols-[190px_1fr] sm:items-center">
              <span className="text-xs text-[var(--muted)]">--tun</span>
              <Input
                value={bTun}
                onChange={setBTun}
                placeholder="userspace-networking"
                className="w-60"
              />
              <span className="text-xs text-[var(--muted)]">--socks5-server</span>
              <Input
                value={bSocks5}
                onChange={setBSocks5}
                placeholder="127.0.0.1:1080"
                className="w-52"
              />
              <span className="text-xs text-[var(--muted)]">--outbound-http-proxy-listen</span>
              <Input
                value={bHttp}
                onChange={setBHttp}
                placeholder="127.0.0.1:1081"
                className="w-52"
              />
            </div>

            <div className="flex flex-wrap gap-2">
              {!snap.managed_daemon_running ? (
                <Button
                  variant="primary"
                  onClick={() => {
                    onSaveConfig({
                      ...config,
                      bundled_tun_mode: bTun.trim() || "userspace-networking",
                      bundled_socks5_addr: bSocks5.trim(),
                      bundled_http_proxy_addr: bHttp.trim(),
                    });
                    api.runCommand("start_bundled_daemon");
                  }}
                >
                  {tr(lang, "启动内置引擎", "Start Built-in")}
                </Button>
              ) : (
                <>
                  <Button
                    variant="primary"
                    onClick={() => {
                      onSaveConfig({
                        ...config,
                        bundled_tun_mode: bTun.trim() || "userspace-networking",
                        bundled_socks5_addr: bSocks5.trim(),
                        bundled_http_proxy_addr: bHttp.trim(),
                      });
                      api.runCommand("restart_bundled_daemon");
                    }}
                  >
                    {tr(lang, "保存并重启内置引擎", "Save & Restart")}
                  </Button>
                  <Button
                    variant="danger"
                    onClick={() => api.runCommand("stop_bundled_daemon")}
                  >
                    {tr(lang, "停止内置引擎", "Stop Built-in")}
                  </Button>
                </>
              )}
              <Button
                onClick={() => {
                  onSaveConfig({
                    ...config,
                    bundled_tun_mode: bTun.trim() || "userspace-networking",
                    bundled_socks5_addr: bSocks5.trim(),
                    bundled_http_proxy_addr: bHttp.trim(),
                  });
                  api.runCommand("notify_toast", {
                    kind: "success",
                    text: tr(lang, "已保存内置引擎配置", "Built-in engine settings saved"),
                  });
                }}
              >
                {tr(lang, "仅保存配置", "Save Config")}
              </Button>
            </div>
          </>
        ) : (
          <p className="text-xs text-[var(--muted)]">
            {tr(
              lang,
              "当前构建未内嵌 tailscaled（开发/纯 UI 模式）。GitHub Release 安装包已默认集成最新开源版 tailscaled 与 tailscale CLI。",
              "No bundled tailscaled in this build (dev/UI-only mode). Official Release installers bundle open-source tailscaled + CLI.",
            )}
          </p>
        )}
      </Card>

      <Card className="space-y-3">
        <p className="text-sm font-semibold">
          {tr(lang, "Tailscaled LocalAPI 端点", "Daemon LocalAPI Endpoint")}
        </p>
        <div className="space-y-1.5">
          {snap.available_pipes.map((p) => {
            const isActive = snap.connected_to_daemon && snap.pipe_path === p.path;
            return (
              <div key={p.path} className="flex flex-wrap items-center gap-2 text-xs">
                <Badge tone={p.available ? "success" : "muted"}>
                  {p.available ? tr(lang, "可用", "OK") : tr(lang, "不可用", "N/A")}
                </Badge>
                {isActive && (
                  <Badge tone="accent">{tr(lang, "当前", "Active")}</Badge>
                )}
                <span className="font-semibold">{endpointKindLabel(lang, p.kind)}</span>
                <span className="font-mono-code break-all text-[var(--muted)]">{p.path}</span>
                {p.available && !isActive && (
                  <Button
                    size="sm"
                    onClick={() => {
                      setSocketInput(p.path);
                      onSaveConfig({ ...config, socket_override: p.path });
                    }}
                  >
                    {tr(lang, "使用", "Use")}
                  </Button>
                )}
              </div>
            );
          })}
        </div>
        <div className="flex flex-wrap gap-2">
          <Input
            value={socketInput}
            onChange={setSocketInput}
            placeholder={tr(lang, "留空自动探测（支持 Named Pipe / Unix Socket / tcp://）", "Auto-detect")}
            className="w-full max-w-md"
          />
          <Button
            variant="primary"
            onClick={() => onSaveConfig({ ...config, socket_override: socketInput.trim() })}
          >
            {tr(lang, "应用并重连", "Apply")}
          </Button>
          <Button
            onClick={() => {
              setSocketInput("");
              onSaveConfig({ ...config, socket_override: "" });
            }}
          >
            {tr(lang, "自动探测", "Auto")}
          </Button>
        </div>
      </Card>

      <Card className="space-y-3">
        <div className="flex items-center justify-between">
          <p className="text-sm font-semibold">
            {tr(lang, "本机 tailscaled 进程与 Dev 启动器", "Daemon Inspector & Dev Launcher")}
          </p>
          <Button size="sm" onClick={() => api.runCommand("refresh_daemon_info")}>
            {tr(lang, "刷新进程", "Refresh")}
          </Button>
        </div>
        {snap.daemon_processes.length === 0 ? (
          <p className="text-xs text-[var(--muted)]">
            {tr(lang, "未检测到运行中的 tailscaled 进程", "No running tailscaled detected")}
          </p>
        ) : (
          snap.daemon_processes.map((p) => (
            <div key={p.pid} className="space-y-0.5 text-xs">
              <p className="font-mono-code">
                PID {p.pid} · {p.exe_path}
              </p>
              <p className="font-mono-code break-all text-[var(--muted)]">
                {p.command_line}
              </p>
            </div>
          ))
        )}
        {snap.tailscale_cli_path && (
          <p className="font-mono-code text-[11px] text-[var(--muted)]">
            CLI: {snap.tailscale_cli_path}
          </p>
        )}

        <div className="grid grid-cols-1 gap-2 border-t border-[var(--border)] pt-3 sm:grid-cols-[190px_1fr] sm:items-center">
          <span className="text-xs text-[var(--muted)]">tailscaled</span>
          <div className="flex gap-2">
            <Input
              value={launcher.tailscaled_path}
              onChange={(v) => setLauncher({ ...launcher, tailscaled_path: v })}
              className="w-full max-w-md"
            />
            <Button
              size="sm"
              onClick={async () => {
                const f = await open({ multiple: false, directory: false });
                if (typeof f === "string") setLauncher({ ...launcher, tailscaled_path: f });
              }}
            >
              {tr(lang, "选择", "Pick")}
            </Button>
          </div>
          <span className="text-xs text-[var(--muted)]">--statedir</span>
          <Input
            value={launcher.statedir}
            onChange={(v) => setLauncher({ ...launcher, statedir: v })}
            className="w-full max-w-md"
          />
          <span className="text-xs text-[var(--muted)]">--tun</span>
          <Input
            value={launcher.tun_mode}
            onChange={(v) => setLauncher({ ...launcher, tun_mode: v })}
            placeholder="userspace-networking"
            className="w-60"
          />
          <span className="text-xs text-[var(--muted)]">--socks5-server</span>
          <Input
            value={launcher.socks5_addr}
            onChange={(v) => setLauncher({ ...launcher, socks5_addr: v })}
            placeholder="127.0.0.1:1080"
            className="w-52"
          />
          <span className="text-xs text-[var(--muted)]">--outbound-http-proxy-listen</span>
          <Input
            value={launcher.http_proxy_addr}
            onChange={(v) => setLauncher({ ...launcher, http_proxy_addr: v })}
            placeholder="127.0.0.1:1081"
            className="w-52"
          />
          <span className="text-xs text-[var(--muted)]">--port</span>
          <Input
            value={launcher.wg_port}
            onChange={(v) => setLauncher({ ...launcher, wg_port: v })}
            placeholder="41641"
            className="w-32"
          />
          <span className="text-xs text-[var(--muted)]">--socket</span>
          <Input
            value={launcher.socket_path ?? ""}
            onChange={(v) => setLauncher({ ...launcher, socket_path: v })}
            placeholder="/path/to/tailscaled.sock"
            className="w-full max-w-md"
          />
        </div>

        <div className="flex flex-wrap gap-4">
          {isWindows && (
            <CheckRow
              checked={launcher.windows_dev_mode}
              onChange={(v) => setLauncher({ ...launcher, windows_dev_mode: v })}
              label="--windows-mode=dev"
            />
          )}
          <CheckRow
            checked={launcher.no_logs_no_support}
            onChange={(v) => setLauncher({ ...launcher, no_logs_no_support: v })}
            label="--no-logs-no-support"
          />
        </div>

        <p className="font-mono-code break-all text-[11px] text-[var(--muted)]">
          {buildLauncherCmd()}
        </p>

        <div className="flex flex-wrap gap-2">
          <Button
            onClick={() => {
              onSaveConfig({ ...config, daemon_launcher: launcher });
              api.copyText(buildLauncherCmd());
            }}
          >
            {tr(lang, "复制启动命令", "Copy Command")}
          </Button>
          <Button
            onClick={() => {
              onSaveConfig({ ...config, daemon_launcher: launcher });
              api.runCommand("notify_toast", {
                kind: "success",
                text: tr(lang, "已保存启动器配置", "Launcher config saved"),
              });
            }}
          >
            {tr(lang, "保存配置", "Save")}
          </Button>
          <Button
            variant="primary"
            disabled={!launcher.tailscaled_path.trim()}
            onClick={async () => {
              onSaveConfig({ ...config, daemon_launcher: launcher });
              try {
                const pid = await api.launchDaemon();
                api.runCommand("notify_toast", {
                  kind: "success",
                  text: `Started tailscaled (PID ${pid})`,
                });
              } catch (e) {
                api.runCommand("notify_toast", { kind: "error", text: String(e) });
              }
            }}
          >
            {tr(lang, "启动 tailscaled", "Launch Daemon")}
          </Button>
        </div>
      </Card>

      <Card className="space-y-3">
        <p className="text-sm font-semibold">
          {tr(lang, "Taildrop 接收设置", "Taildrop Receiving")}
        </p>
        <div className="flex flex-wrap gap-2">
          <Input
            value={config.taildrop_download_dir}
            onChange={(v) => onSaveConfig({ ...config, taildrop_download_dir: v })}
            className="w-full max-w-md"
          />
          <Button
            onClick={async () => {
              const d = await open({ directory: true, multiple: false });
              if (typeof d === "string") {
                onSaveConfig({ ...config, taildrop_download_dir: d });
              }
            }}
          >
            {tr(lang, "浏览...", "Browse...")}
          </Button>
        </div>
        <CheckRow
          checked={config.taildrop_auto_receive}
          onChange={(v) => onSaveConfig({ ...config, taildrop_auto_receive: v })}
          label={tr(lang, "自动接收并保存待接收文件", "Automatically save incoming files")}
        />
      </Card>

      {snap.prefs && (
        <Card className="space-y-3">
          <p className="text-sm font-semibold">
            {tr(lang, "Tailscale 核心偏好 (完整 tailscale set)", "Tailscale Preferences")}
          </p>
          <div className="flex flex-wrap gap-x-5 gap-y-2.5">
            <CheckRow
              checked={snap.prefs.RouteAll}
              onChange={(v) => api.runCommand("patch_prefs", { RouteAll: v, RouteAllSet: true })}
              label={tr(lang, "接受子网路由", "Accept Routes")}
            />
            <CheckRow
              checked={snap.prefs.CorpDNS}
              onChange={(v) => api.runCommand("patch_prefs", { CorpDNS: v, CorpDNSSet: true })}
              label={tr(lang, "使用 Tailscale DNS", "Use Tailscale DNS")}
            />
            <CheckRow
              checked={snap.prefs.ShieldsUp}
              onChange={(v) => api.runCommand("patch_prefs", { ShieldsUp: v, ShieldsUpSet: true })}
              label="Shields Up"
            />
            <CheckRow
              checked={snap.prefs.ForceDaemon}
              onChange={(v) => api.runCommand("patch_prefs", { ForceDaemon: v, ForceDaemonSet: true })}
              label={tr(lang, "无人值守 (ForceDaemon)", "Unattended")}
            />
            <CheckRow
              checked={snap.prefs.AppConnector?.Advertise ?? false}
              onChange={(v) =>
                api.runCommand("patch_prefs", {
                  AppConnector: { Advertise: v },
                  AppConnectorSet: true,
                })
              }
              label="App Connector"
            />
            <CheckRow
              checked={snap.prefs.RunWebClient}
              onChange={(v) => api.runCommand("patch_prefs", { RunWebClient: v, RunWebClientSet: true })}
              label="Web Client (5252)"
            />
            <CheckRow
              checked={snap.prefs.RunSSH}
              onChange={(v) => api.runCommand("patch_prefs", { RunSSH: v, RunSSHSet: true })}
              label="Tailscale SSH"
            />
            <CheckRow
              checked={snap.prefs.PostureChecking}
              onChange={(v) => api.runCommand("patch_prefs", { PostureChecking: v, PostureCheckingSet: true })}
              label="Posture Checking"
            />
            <CheckRow
              checked={snap.prefs.AutoUpdate?.Check ?? false}
              onChange={(v) =>
                api.runCommand("patch_prefs", {
                  AutoUpdate: { Check: v },
                  AutoUpdateSet: { CheckSet: true },
                })
              }
              label={tr(lang, "检查更新", "Update Check")}
            />
            <CheckRow
              checked={snap.prefs.AutoUpdate?.Apply === true}
              onChange={(v) =>
                api.runCommand("patch_prefs", {
                  AutoUpdate: { Check: v, Apply: v },
                  AutoUpdateSet: { CheckSet: v, ApplySet: true },
                })
              }
              label={tr(lang, "自动安装更新", "Auto Update")}
            />
            <CheckRow
              checked={snap.prefs.NotepadURLs}
              onChange={(v) => api.runCommand("patch_prefs", { NotepadURLs: v, NotepadURLsSet: true })}
              label="NotepadURLs"
            />
            <CheckRow
              checked={snap.prefs.RemoteConfig}
              onChange={(v) => {
                if (v) setConfirmRemote(true);
                else api.runCommand("patch_prefs", { RemoteConfig: false, RemoteConfigSet: true });
              }}
              label={tr(lang, "远程托管配置 (RemoteConfig)", "Remote Config")}
            />
          </div>

          <div className="grid grid-cols-1 gap-2 border-t border-[var(--border)] pt-3 sm:grid-cols-[150px_1fr] sm:items-center">
            <span className="text-xs text-[var(--muted)]">{tr(lang, "主机名覆写", "Hostname")}</span>
            <div className="flex gap-2">
              <Input value={hostname} onChange={setHostname} className="w-60" />
              <Button
                size="sm"
                onClick={() =>
                  api.runCommand("patch_prefs", {
                    Hostname: hostname.trim(),
                    HostnameSet: true,
                  })
                }
              >
                {tr(lang, "保存", "Save")}
              </Button>
            </div>

            <span className="text-xs text-[var(--muted)]">{tr(lang, "账号昵称", "Nickname")}</span>
            <div className="flex gap-2">
              <Input value={profileName} onChange={setProfileName} className="w-60" />
              <Button
                size="sm"
                onClick={() =>
                  api.runCommand("patch_prefs", {
                    ProfileName: profileName.trim(),
                    ProfileNameSet: true,
                  })
                }
              >
                {tr(lang, "保存", "Save")}
              </Button>
            </div>

            <span className="text-xs text-[var(--muted)]">{tr(lang, "宣告子网路由", "Subnet Routes")}</span>
            <div className="flex flex-wrap gap-2">
              <Input
                value={routes}
                onChange={setRoutes}
                placeholder="192.168.1.0/24, 10.0.0.0/8"
                className="w-72"
              />
              <Button
                size="sm"
                onClick={() =>
                  api.runCommand(
                    "set_advertise_routes",
                    routes.split(",").map((s) => s.trim()).filter(Boolean),
                  )
                }
              >
                {tr(lang, "更新", "Apply")}
              </Button>
            </div>

            <span className="text-xs text-[var(--muted)]">Advertise Tags</span>
            <div className="flex flex-wrap gap-2">
              <Input
                value={tags}
                onChange={setTags}
                placeholder="tag:dev, tag:server"
                className="w-72"
              />
              <Button
                size="sm"
                onClick={() =>
                  api.runCommand("patch_prefs", {
                    AdvertiseTags: tags
                      .split(",")
                      .map((s) => s.trim())
                      .filter(Boolean)
                      .map((s) => (s.startsWith("tag:") ? s : `tag:${s}`)),
                    AdvertiseTagsSet: true,
                  })
                }
              >
                {tr(lang, "更新", "Apply")}
              </Button>
            </div>

            <span className="text-xs text-[var(--muted)]">Peer Relay Server</span>
            <div className="flex flex-wrap gap-2">
              <Input
                value={relayPort}
                onChange={setRelayPort}
                placeholder="40000"
                className="w-28"
              />
              <Input
                value={relayEps}
                onChange={setRelayEps}
                placeholder="static ip:port, ..."
                className="w-60"
              />
              <Button
                size="sm"
                onClick={() =>
                  api.runCommand("patch_prefs", {
                    RelayServerPort: relayPort.trim() ? Number(relayPort.trim()) : null,
                    RelayServerPortSet: true,
                    RelayServerStaticEndpoints: relayEps
                      .split(",")
                      .map((s) => s.trim())
                      .filter(Boolean),
                    RelayServerStaticEndpointsSet: true,
                  })
                }
              >
                {tr(lang, "更新", "Apply")}
              </Button>
            </div>
          </div>
        </Card>
      )}

      {confirmRemote && (
        <Modal
          title={tr(lang, "危险操作确认", "Enable RemoteConfig?")}
          onClose={() => setConfirmRemote(false)}
        >
          <p className="mb-4 text-sm text-[var(--muted)]">
            {tr(
              lang,
              "开启 RemoteConfig 后，控制面管理员将拥有本机全部 LocalAPI 与偏好修改权限。仅在受信任的企业/自建控制面开启！",
              "RemoteConfig grants the control server full control over local prefs and LocalAPI.",
            )}
          </p>
          <div className="flex justify-end gap-2">
            <Button onClick={() => setConfirmRemote(false)}>
              {tr(lang, "取消", "Cancel")}
            </Button>
            <Button
              variant="danger"
              onClick={() => {
                api.runCommand("patch_prefs", {
                  RemoteConfig: true,
                  RemoteConfigSet: true,
                });
                setConfirmRemote(false);
              }}
            >
              {tr(lang, "确认开启", "Enable")}
            </Button>
          </div>
        </Modal>
      )}
    </div>
  );
}
