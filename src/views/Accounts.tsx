import { useEffect, useState } from "react";
import { api } from "../api";
import { Badge, Button, Card, CheckRow, Input, Modal, PageHeader } from "../components/ui";
import { tr } from "../i18n";
import {
  type AppConfig,
  type BackendSnapshot,
  type HeadscaleProbeResult,
  type HeadscaleServer,
  type Lang,
  isCustomControlUrl,
  normalizeControlUrl,
  profileDisplayAccount,
  profileDisplayTailnet,
  sameControlUrl,
  serverDisplayHost,
} from "../types";

export function Accounts({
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
  const [editingId, setEditingId] = useState<string | null>(null);
  const [name, setName] = useState("");
  const [controlUrl, setControlUrl] = useState("");
  const [consoleUrl, setConsoleUrl] = useState("");
  const [authMode, setAuthMode] = useState<"browser" | "key">("browser");
  const [authKey, setAuthKey] = useState("");
  const [showKey, setShowKey] = useState(false);
  const [hostname, setHostname] = useState("");
  const [profileName, setProfileName] = useState("");
  const [tags, setTags] = useState("");
  const [notes, setNotes] = useState("");
  const [newProfile, setNewProfile] = useState(snap.profiles.length > 0);
  const [corpDns, setCorpDns] = useState(true);
  const [routeAll, setRouteAll] = useState(true);
  const [advExit, setAdvExit] = useState(false);

  const [probingForm, setProbingForm] = useState(false);
  const [formProbe, setFormProbe] = useState<HeadscaleProbeResult | null>(null);
  const [rowProbes, setRowProbes] = useState<Record<string, HeadscaleProbeResult>>({});
  const [rowProbing, setRowProbing] = useState<Record<string, boolean>>({});

  const [confirmLogout, setConfirmLogout] = useState(false);
  const [confirmResetAuth, setConfirmResetAuth] = useState(false);
  const [deleteProfileId, setDeleteProfileId] = useState<string | null>(null);
  const [deleteServer, setDeleteServer] = useState<HeadscaleServer | null>(null);

  const curId = snap.current_profile?.ID || "";
  const activeControlUrl =
    snap.prefs?.ControlURL || snap.current_profile?.ControlURL || "";
  const hasUnsavedCurrent =
    isCustomControlUrl(activeControlUrl) &&
    !config.headscale_servers.some((s) => sameControlUrl(s.control_url, activeControlUrl));

  useEffect(() => {
    setNewProfile(snap.profiles.length > 0);
  }, [snap.profiles.length]);

  const loadServerIntoForm = (srv: HeadscaleServer) => {
    setEditingId(srv.id);
    setName(srv.name);
    setControlUrl(srv.control_url);
    setConsoleUrl(srv.admin_console_url);
    setHostname(srv.default_hostname);
    setProfileName(srv.name);
    setTags(srv.default_tags.join(", "));
    setCorpDns(srv.corp_dns);
    setRouteAll(srv.route_all);
    setAdvExit(srv.advertise_exit_node);
    setNotes(srv.notes);
    setFormProbe(rowProbes[srv.id] ?? null);
  };

  const resetForm = () => {
    setEditingId(null);
    setName("");
    setControlUrl("");
    setConsoleUrl("");
    setAuthKey("");
    setHostname("");
    setProfileName("");
    setTags("");
    setNotes("");
    setCorpDns(true);
    setRouteAll(true);
    setAdvExit(false);
    setFormProbe(null);
  };

  const parseTags = (raw: string) =>
    raw
      .split(",")
      .map((s) => s.trim())
      .filter(Boolean)
      .map((s) => (s.startsWith("tag:") ? s : `tag:${s}`));

  const persistServer = (): HeadscaleServer | null => {
    const url = normalizeControlUrl(controlUrl);
    if (!url) return null;
    const existingById = editingId
      ? config.headscale_servers.find((s) => s.id === editingId)
      : undefined;
    const existingByUrl = config.headscale_servers.find((s) =>
      sameControlUrl(s.control_url, url),
    );
    const target = existingById ?? existingByUrl;
    const srv: HeadscaleServer = {
      id: target?.id ?? `hs-${Date.now()}`,
      name: name.trim() || serverDisplayHost(url),
      control_url: url,
      admin_console_url: consoleUrl.trim(),
      default_hostname: hostname.trim(),
      default_tags: parseTags(tags),
      corp_dns: corpDns,
      route_all: routeAll,
      advertise_exit_node: advExit,
      notes: notes.trim(),
    };
    const nextServers = target
      ? config.headscale_servers.map((s) => (s.id === target.id ? srv : s))
      : [srv, ...config.headscale_servers];
    const savedUrls = [
      url,
      ...config.saved_headscale_urls.filter((u) => !sameControlUrl(u, url)),
    ].slice(0, 10);
    const nextUrls = { ...config.admin_console_urls };
    if (srv.admin_console_url) nextUrls[url] = srv.admin_console_url;
    else delete nextUrls[url];

    onSaveConfig({
      ...config,
      headscale_servers: nextServers,
      saved_headscale_urls: savedUrls,
      admin_console_urls: nextUrls,
    });
    setEditingId(srv.id);
    setControlUrl(url);
    setName(srv.name);
    return srv;
  };

  const saveServerOnly = () => {
    const srv = persistServer();
    if (!srv) return;
    api.runCommand("notify_toast", {
      kind: "success",
      text: tr(lang, `已保存服务器：${srv.name}`, `Saved server: ${srv.name}`),
    });
  };

  const saveAndConnect = () => {
    const srv = persistServer();
    if (!srv) return;
    api.runCommand("headscale_connect", {
      control_url: srv.control_url,
      auth_key: authMode === "key" ? authKey.trim() : "",
      hostname: hostname.trim(),
      profile_name: profileName.trim() || srv.name,
      advertise_tags: srv.default_tags,
      advertise_exit_node: srv.advertise_exit_node,
      corp_dns: srv.corp_dns,
      route_all: srv.route_all,
      create_new_profile: newProfile,
    });
    setAuthKey("");
  };

  const connectSavedServer = (srv: HeadscaleServer) => {
    loadServerIntoForm(srv);
    api.runCommand("headscale_connect", {
      control_url: srv.control_url,
      auth_key: "",
      hostname: srv.default_hostname,
      profile_name: srv.name,
      advertise_tags: srv.default_tags,
      advertise_exit_node: srv.advertise_exit_node,
      corp_dns: srv.corp_dns,
      route_all: srv.route_all,
      create_new_profile: snap.profiles.length > 0,
    });
  };

  const importCurrentServer = () => {
    const url = normalizeControlUrl(activeControlUrl);
    if (!url) return;
    const srv: HeadscaleServer = {
      id: `hs-${Date.now()}`,
      name: serverDisplayHost(url),
      control_url: url,
      admin_console_url: config.admin_console_urls[url] ?? "",
      default_hostname: snap.prefs?.Hostname ?? "",
      default_tags: snap.prefs?.AdvertiseTags ?? [],
      corp_dns: snap.prefs?.CorpDNS ?? true,
      route_all: snap.prefs?.RouteAll ?? true,
      advertise_exit_node: false,
      notes: "",
    };
    onSaveConfig({
      ...config,
      headscale_servers: [srv, ...config.headscale_servers],
      saved_headscale_urls: [
        url,
        ...config.saved_headscale_urls.filter((u) => !sameControlUrl(u, url)),
      ].slice(0, 10),
    });
    api.runCommand("notify_toast", {
      kind: "success",
      text: tr(lang, `已导入当前服务器：${srv.name}`, `Imported: ${srv.name}`),
    });
  };

  const probeFormServer = async () => {
    const url = normalizeControlUrl(controlUrl);
    if (!url) return;
    setProbingForm(true);
    try {
      const res = await api.probeHeadscaleServer(url);
      setFormProbe(res);
      if (res.normalized_url) setControlUrl(res.normalized_url);
    } finally {
      setProbingForm(false);
    }
  };

  const probeRowServer = async (srv: HeadscaleServer) => {
    setRowProbing((prev) => ({ ...prev, [srv.id]: true }));
    try {
      const res = await api.probeHeadscaleServer(srv.control_url);
      setRowProbes((prev) => ({ ...prev, [srv.id]: res }));
    } finally {
      setRowProbing((prev) => ({ ...prev, [srv.id]: false }));
    }
  };

  return (
    <div className="space-y-4">
      <PageHeader
        title={tr(lang, "私有 Headscale 服务器与账号", "Headscale Servers & Accounts")}
        actions={
          <>
            {hasUnsavedCurrent && (
              <Button variant="primary" onClick={importCurrentServer}>
                {tr(lang, "一键导入当前服务器", "Import Active Server")}
              </Button>
            )}
            <Button onClick={resetForm}>
              {tr(lang, "+ 新增服务器", "+ Add Server")}
            </Button>
            <Button onClick={() => api.runCommand("add_profile")}>
              {tr(lang, "新增空 Profile", "Add Empty Profile")}
            </Button>
            {snap.connected_to_daemon && (
              <Button variant="danger" onClick={() => setConfirmLogout(true)}>
                {tr(lang, "登出当前账号", "Log Out")}
              </Button>
            )}
          </>
        }
      />

      <Card className="space-y-3">
        <div className="flex items-center justify-between gap-2">
          <p className="text-sm font-semibold">
            {tr(lang, "已保存的私有 Headscale 服务器", "Saved Headscale Servers")}
          </p>
          <span className="text-xs text-[var(--muted)]">
            {config.headscale_servers.length} {tr(lang, "个", "saved")}
          </span>
        </div>

        {config.headscale_servers.length === 0 ? (
          <p className="text-xs text-[var(--muted)]">
            {tr(
              lang,
              "暂无已保存的私有服务器。在下方填写地址并点击「仅保存配置」或「保存并立即连接登录」。",
              "No saved Headscale servers yet. Add one below.",
            )}
          </p>
        ) : (
          <div className="space-y-2">
            {config.headscale_servers.map((srv) => {
              const isActive = sameControlUrl(activeControlUrl, srv.control_url);
              const matchingProfile = snap.profiles.find((p) =>
                sameControlUrl(p.ControlURL, srv.control_url),
              );
              const pr = rowProbes[srv.id];
              const isProbing = !!rowProbing[srv.id];
              return (
                <div
                  key={srv.id}
                  className="flex flex-wrap items-center justify-between gap-3 rounded-lg border border-[var(--border)] bg-[var(--bg)] px-3 py-2.5"
                >
                  <div className="min-w-0 flex-1 space-y-0.5">
                    <div className="flex flex-wrap items-center gap-2 text-sm">
                      <span className="font-semibold">{srv.name}</span>
                      {isActive && <Badge tone="success">{tr(lang, "当前连接", "Active")}</Badge>}
                      {matchingProfile && !isActive && (
                        <Badge tone="accent">{tr(lang, "已有 Profile", "Has Profile")}</Badge>
                      )}
                      {srv.default_tags.map((t) => (
                        <Badge key={t} tone="muted">{t}</Badge>
                      ))}
                      {pr && (
                        <Badge tone={pr.ok ? "success" : "danger"}>
                          {pr.ok ? `${pr.latency_ms} ms` : tr(lang, "不可达", "Offline")}
                        </Badge>
                      )}
                    </div>
                    <p className="font-mono-code break-all text-[11px] text-[var(--muted)]">
                      {srv.control_url}
                    </p>
                    {(srv.admin_console_url || srv.notes) && (
                      <p className="text-[11px] text-[var(--muted)]">
                        {srv.admin_console_url ? `${tr(lang, "控制台", "Console")}: ${srv.admin_console_url}` : ""}
                        {srv.admin_console_url && srv.notes ? " · " : ""}
                        {srv.notes}
                      </p>
                    )}
                    {pr && !pr.ok && (
                      <p className="text-[11px] text-rose-400">{pr.message}</p>
                    )}
                  </div>

                  <div className="flex flex-wrap gap-1.5">
                    {matchingProfile && !isActive && (
                      <Button
                        size="sm"
                        variant="primary"
                        onClick={() => api.runCommand("switch_profile", matchingProfile.ID)}
                      >
                        {tr(lang, "一键切换", "Switch")}
                      </Button>
                    )}
                    <Button
                      size="sm"
                      variant={matchingProfile && !isActive ? "default" : "primary"}
                      disabled={!snap.connected_to_daemon}
                      onClick={() => connectSavedServer(srv)}
                    >
                      {tr(lang, "登录 / 连接", "Connect")}
                    </Button>
                    <Button size="sm" disabled={isProbing} onClick={() => probeRowServer(srv)}>
                      {isProbing ? "..." : tr(lang, "测试", "Test")}
                    </Button>
                    <Button
                      size="sm"
                      onClick={() => api.openUrl(srv.admin_console_url || srv.control_url)}
                    >
                      {tr(lang, "控制台", "Console")}
                    </Button>
                    <Button size="sm" onClick={() => loadServerIntoForm(srv)}>
                      {tr(lang, "编辑", "Edit")}
                    </Button>
                    <Button size="sm" variant="danger" onClick={() => setDeleteServer(srv)}>
                      {tr(lang, "删除", "Delete")}
                    </Button>
                  </div>
                </div>
              );
            })}
          </div>
        )}
      </Card>

      <Card className="space-y-3">
        <div className="flex flex-wrap items-center justify-between gap-2">
          <div>
            <p className="text-sm font-semibold">
              {editingId
                ? tr(lang, "编辑并连接 Headscale 服务器", "Edit & Connect Headscale Server")
                : tr(lang, "新增并连接私有 Headscale 服务器", "Add & Connect Private Headscale")}
            </p>
            <p className="text-xs text-[var(--muted)]">
              {tr(
                lang,
                "支持保存多套私有地址、备注与默认参数；支持浏览器授权与 Pre-Auth Key 两种登录方式。",
                "Save multiple private servers and log in via browser auth or Pre-Auth Key.",
              )}
            </p>
          </div>
          {editingId && (
            <Button size="sm" onClick={resetForm}>
              {tr(lang, "取消编辑", "Cancel Edit")}
            </Button>
          )}
        </div>

        <div className="grid grid-cols-1 gap-2.5 sm:grid-cols-[150px_1fr] sm:items-center">
          <span className="text-xs text-[var(--muted)]">{tr(lang, "服务器名称", "Alias Name")}</span>
          <Input
            value={name}
            onChange={setName}
            placeholder={tr(lang, "例如：家庭 Headscale / 公司测试", "e.g. Home Headscale")}
            className="w-full max-w-md"
          />

          <span className="text-xs text-[var(--muted)]">Control URL</span>
          <Input
            value={controlUrl}
            onChange={(v) => {
              setControlUrl(v);
              setFormProbe(null);
            }}
            placeholder="https://headscale.example.com"
            className="w-full max-w-md"
          />

          <span className="text-xs text-[var(--muted)]">
            {tr(lang, "管理控制台 URL", "Admin Console URL")}
          </span>
          <Input
            value={consoleUrl}
            onChange={setConsoleUrl}
            placeholder="https://headplane.example.com"
            className="w-full max-w-md"
          />

          <span className="text-xs text-[var(--muted)]">{tr(lang, "登录方式", "Auth Mode")}</span>
          <div className="flex flex-wrap gap-2">
            <Button
              size="sm"
              variant={authMode === "browser" ? "primary" : "default"}
              onClick={() => setAuthMode("browser")}
            >
              {tr(lang, "浏览器授权 / 注册命令", "Browser Auth")}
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
                  value={authKey}
                  onChange={setAuthKey}
                  placeholder="hskey-auth-... / tskey-auth-..."
                  className="w-full max-w-md"
                />
                <Button size="sm" onClick={() => setShowKey((v) => !v)}>
                  {showKey ? tr(lang, "隐藏", "Hide") : tr(lang, "显示", "Show")}
                </Button>
              </div>
            </>
          )}

          <span className="text-xs text-[var(--muted)]">{tr(lang, "主机名 (可选)", "Hostname (opt)")}</span>
          <Input value={hostname} onChange={setHostname} className="w-60" />

          <span className="text-xs text-[var(--muted)]">{tr(lang, "账号昵称 (可选)", "Nickname (opt)")}</span>
          <Input value={profileName} onChange={setProfileName} className="w-60" />

          <span className="text-xs text-[var(--muted)]">Advertise Tags</span>
          <Input
            value={tags}
            onChange={setTags}
            placeholder="tag:dev, tag:server"
            className="w-full max-w-sm"
          />

          <span className="text-xs text-[var(--muted)]">{tr(lang, "备注 (可选)", "Notes (opt)")}</span>
          <Input
            value={notes}
            onChange={setNotes}
            placeholder={tr(lang, "例如：主网 / 仅内网访问", "Optional notes")}
            className="w-full max-w-md"
          />
        </div>

        <div className="flex flex-wrap gap-4">
          <CheckRow
            checked={newProfile}
            onChange={setNewProfile}
            label={tr(lang, "新建独立 Profile", "Create new profile")}
          />
          <CheckRow
            checked={corpDns}
            onChange={setCorpDns}
            label={tr(lang, "接受 MagicDNS", "Accept DNS")}
          />
          <CheckRow
            checked={routeAll}
            onChange={setRouteAll}
            label={tr(lang, "接受子网路由", "Accept Routes")}
          />
          <CheckRow
            checked={advExit}
            onChange={setAdvExit}
            label={tr(lang, "宣告出口节点", "Advertise Exit Node")}
          />
          <CheckRow
            checked={config.auto_open_auth_url}
            onChange={(v) => onSaveConfig({ ...config, auto_open_auth_url: v })}
            label={tr(lang, "自动打开浏览器授权链接", "Auto-open browser auth URL")}
          />
        </div>

        {formProbe && (
          <div className="rounded-lg border border-[var(--border)] bg-[var(--bg)] p-2.5 text-xs">
            <div className="flex flex-wrap items-center gap-2">
              <Badge tone={formProbe.ok ? "success" : "danger"}>
                {formProbe.ok
                  ? `${formProbe.latency_ms} ms · HTTP ${formProbe.http_status ?? "-"}`
                  : tr(lang, "检测失败", "Probe Failed")}
              </Badge>
              <span className={formProbe.ok ? "text-emerald-400" : "text-rose-400"}>
                {formProbe.message}
              </span>
            </div>
            {formProbe.noise_public_key && (
              <p className="font-mono-code mt-1 break-all text-[11px] text-[var(--muted)]">
                Noise Key: {formProbe.noise_public_key}
              </p>
            )}
          </div>
        )}

        <div className="flex flex-wrap gap-2">
          <Button
            variant="primary"
            disabled={
              !controlUrl.trim() ||
              !snap.connected_to_daemon ||
              (authMode === "key" && !authKey.trim())
            }
            onClick={saveAndConnect}
          >
            {tr(lang, "保存并立即连接登录", "Save & Connect")}
          </Button>
          <Button disabled={!controlUrl.trim()} onClick={saveServerOnly}>
            {tr(lang, "仅保存配置", "Save Only")}
          </Button>
          <Button disabled={!controlUrl.trim() || probingForm} onClick={probeFormServer}>
            {probingForm ? tr(lang, "测试中...", "Testing...") : tr(lang, "测试连通性", "Test Connectivity")}
          </Button>
        </div>
      </Card>

      <Card className="space-y-2">
        <p className="text-sm font-semibold">
          {tr(lang, "本地 tailscaled 登录 Profiles", "Saved Login Profiles")}
        </p>
        {snap.profiles.length === 0 ? (
          <p className="text-xs text-[var(--muted)]">
            {tr(lang, "暂无已登录 Profile", "No saved profiles")}
          </p>
        ) : (
          snap.profiles.map((p) => {
            const active = p.ID === curId;
            const hs = isCustomControlUrl(p.ControlURL);
            const matched = config.headscale_servers.find((s) =>
              sameControlUrl(s.control_url, p.ControlURL),
            );
            return (
              <div
                key={p.ID}
                className="flex flex-wrap items-center justify-between gap-2 rounded-lg border border-[var(--border)] bg-[var(--bg)] px-3 py-2"
              >
                <div>
                  <div className="flex flex-wrap items-center gap-2 text-sm">
                    <span className="font-semibold">{profileDisplayAccount(p)}</span>
                    <span className="text-[var(--muted)]">· {profileDisplayTailnet(p)}</span>
                    {matched && <Badge tone="accent">{matched.name}</Badge>}
                    {active && <Badge tone="success">{tr(lang, "当前", "Active")}</Badge>}
                    {hs && !matched && <Badge tone="accent">Headscale</Badge>}
                  </div>
                  <p className="font-mono-code text-[11px] text-[var(--muted)]">
                    ID: {p.ID} · {p.ControlURL}
                  </p>
                </div>
                {!active && (
                  <div className="flex gap-2">
                    <Button
                      size="sm"
                      onClick={() => api.runCommand("switch_profile", p.ID)}
                    >
                      {tr(lang, "切换", "Switch")}
                    </Button>
                    <Button
                      size="sm"
                      variant="danger"
                      onClick={() => setDeleteProfileId(p.ID)}
                    >
                      {tr(lang, "删除", "Delete")}
                    </Button>
                  </div>
                )}
              </div>
            );
          })
        )}
      </Card>

      <Card className="space-y-3">
        <p className="text-sm font-semibold">
          {tr(lang, "会话与认证维护", "Auth & Lifecycle Actions")}
        </p>
        <div className="flex flex-wrap gap-2">
          <Button
            disabled={!snap.connected_to_daemon}
            onClick={() => api.runCommand("login_interactive")}
          >
            {tr(lang, "强制重新认证", "Force Re-auth")}
          </Button>
          <Button
            disabled={!snap.connected_to_daemon}
            onClick={() => api.runCommand("reload_config")}
          >
            {tr(lang, "重载配置", "Reload Config")}
          </Button>
          <Button
            disabled={!snap.connected_to_daemon}
            onClick={() => api.runCommand("disconnect_control")}
          >
            {tr(lang, "断开控制面连接", "Disconnect Control")}
          </Button>
          <Button
            disabled={!snap.connected_to_daemon}
            onClick={() =>
              api.runCommand("set_expiry_sooner", Math.floor(Date.now() / 1000) + 60)
            }
          >
            {tr(lang, "加速密钥过期", "Expire Key Sooner")}
          </Button>
          <Button
            variant="danger"
            disabled={!snap.connected_to_daemon}
            onClick={() => setConfirmResetAuth(true)}
          >
            {tr(lang, "重置认证状态", "Reset Auth")}
          </Button>
        </div>
      </Card>

      {deleteServer && (
        <Modal
          title={tr(lang, "确认删除服务器配置", "Confirm Delete Server")}
          onClose={() => setDeleteServer(null)}
        >
          <p className="mb-4 text-sm text-[var(--muted)]">
            {tr(lang, "确定从保存列表中移除", "Remove saved server")}{" "}
            <strong>{deleteServer.name}</strong> ({deleteServer.control_url})？
          </p>
          <div className="flex justify-end gap-2">
            <Button onClick={() => setDeleteServer(null)}>
              {tr(lang, "取消", "Cancel")}
            </Button>
            <Button
              variant="danger"
              onClick={() => {
                onSaveConfig({
                  ...config,
                  headscale_servers: config.headscale_servers.filter(
                    (s) => s.id !== deleteServer.id,
                  ),
                });
                if (editingId === deleteServer.id) resetForm();
                setDeleteServer(null);
              }}
            >
              {tr(lang, "删除", "Delete")}
            </Button>
          </div>
        </Modal>
      )}

      {confirmLogout && (
        <Modal
          title={tr(lang, "确认登出", "Confirm Log Out")}
          onClose={() => setConfirmLogout(false)}
        >
          <p className="mb-4 text-sm text-[var(--muted)]">
            {tr(
              lang,
              "确定要登出当前 Tailscale / Headscale 会话吗？",
              "Are you sure you want to log out of the current session?",
            )}
          </p>
          <div className="flex justify-end gap-2">
            <Button onClick={() => setConfirmLogout(false)}>
              {tr(lang, "取消", "Cancel")}
            </Button>
            <Button
              variant="danger"
              onClick={() => {
                api.runCommand("logout");
                setConfirmLogout(false);
              }}
            >
              {tr(lang, "确认登出", "Log Out")}
            </Button>
          </div>
        </Modal>
      )}

      {confirmResetAuth && (
        <Modal
          title={tr(lang, "确认重置认证", "Confirm Reset Auth")}
          onClose={() => setConfirmResetAuth(false)}
        >
          <p className="mb-4 text-sm text-[var(--muted)]">
            {tr(lang, "此操作会清除当前节点认证状态，确定继续吗？", "This clears local auth state. Continue?")}
          </p>
          <div className="flex justify-end gap-2">
            <Button onClick={() => setConfirmResetAuth(false)}>
              {tr(lang, "取消", "Cancel")}
            </Button>
            <Button
              variant="danger"
              onClick={() => {
                api.runCommand("reset_auth");
                setConfirmResetAuth(false);
              }}
            >
              {tr(lang, "确认重置", "Reset Auth")}
            </Button>
          </div>
        </Modal>
      )}

      {deleteProfileId && (
        <Modal
          title={tr(lang, "确认删除 Profile", "Confirm Delete Profile")}
          onClose={() => setDeleteProfileId(null)}
        >
          <p className="mb-4 text-sm text-[var(--muted)]">
            {tr(lang, "确定要删除此 Profile 吗？", "Delete this profile?")} ({deleteProfileId})
          </p>
          <div className="flex justify-end gap-2">
            <Button onClick={() => setDeleteProfileId(null)}>
              {tr(lang, "取消", "Cancel")}
            </Button>
            <Button
              variant="danger"
              onClick={() => {
                api.runCommand("delete_profile", deleteProfileId);
                setDeleteProfileId(null);
              }}
            >
              {tr(lang, "删除", "Delete")}
            </Button>
          </div>
        </Modal>
      )}
    </div>
  );
}
