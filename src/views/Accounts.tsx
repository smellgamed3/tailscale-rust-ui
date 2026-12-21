import { useEffect, useRef, useState } from "react";
import { api } from "../api";
import { Badge, Button, Card, CheckRow, Input, Modal, PageHeader } from "../components/ui";
import { tr } from "../i18n";
import {
  type AppConfig,
  type BackendSnapshot,
  type Lang,
  isCustomControlUrl,
  profileDisplayAccount,
  profileDisplayTailnet,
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
  const [controlUrl, setControlUrl] = useState(
    config.saved_headscale_urls[0] ||
      (isCustomControlUrl(snap.prefs?.ControlURL) ? snap.prefs?.ControlURL ?? "" : ""),
  );
  const [authKey, setAuthKey] = useState("");
  const [hostname, setHostname] = useState("");
  const [profileName, setProfileName] = useState("");
  const [tags, setTags] = useState("");
  const [consoleUrl, setConsoleUrl] = useState(
    controlUrl ? config.admin_console_urls[controlUrl] ?? "" : "",
  );
  const controlTouchedRef = useRef(false);
  const consoleTouchedRef = useRef(false);

  useEffect(() => {
    if (controlTouchedRef.current || controlUrl) return;
    const candidate =
      config.saved_headscale_urls[0] ||
      (isCustomControlUrl(snap.prefs?.ControlURL) ? snap.prefs?.ControlURL ?? "" : "");
    if (candidate) {
      setControlUrl(candidate);
      if (!consoleTouchedRef.current && !consoleUrl && config.admin_console_urls[candidate]) {
        setConsoleUrl(config.admin_console_urls[candidate]);
      }
    }
  }, [config.saved_headscale_urls, config.admin_console_urls, snap.prefs?.ControlURL]);
  const [newProfile, setNewProfile] = useState(true);
  const [corpDns, setCorpDns] = useState(true);
  const [routeAll, setRouteAll] = useState(true);
  const [advExit, setAdvExit] = useState(false);

  const [confirmLogout, setConfirmLogout] = useState(false);
  const [confirmResetAuth, setConfirmResetAuth] = useState(false);
  const [deleteProfileId, setDeleteProfileId] = useState<string | null>(null);

  const curId = snap.current_profile?.ID || "";

  const connectServer = () => {
    const url = controlUrl.trim().replace(/\/+$/, "");
    if (!url) return;
    const saved = [
      url,
      ...config.saved_headscale_urls.filter(
        (u) => u.toLowerCase() !== url.toLowerCase(),
      ),
    ].slice(0, 10);
    const nextUrls = { ...config.admin_console_urls };
    if (consoleUrl.trim()) nextUrls[url] = consoleUrl.trim();
    onSaveConfig({
      ...config,
      saved_headscale_urls: saved,
      admin_console_urls: nextUrls,
    });
    const advertise_tags = tags
      .split(",")
      .map((s) => s.trim())
      .filter(Boolean)
      .map((s) => (s.startsWith("tag:") ? s : `tag:${s}`));
    api.runCommand("headscale_connect", {
      control_url: url,
      auth_key: authKey.trim(),
      hostname: hostname.trim(),
      profile_name: profileName.trim(),
      advertise_tags,
      advertise_exit_node: advExit,
      corp_dns: corpDns,
      route_all: routeAll,
      create_new_profile: newProfile,
    });
    setAuthKey("");
  };

  const saveConsoleOnly = () => {
    const target = (controlUrl.trim() || snap.prefs?.ControlURL || "").replace(/\/+$/, "");
    if (!target) return;
    const nextUrls = { ...config.admin_console_urls };
    if (consoleUrl.trim()) nextUrls[target] = consoleUrl.trim();
    else delete nextUrls[target];
    onSaveConfig({ ...config, admin_console_urls: nextUrls });
    api.runCommand("notify_toast", {
      kind: "success",
      text: tr(lang, "控制台 URL 已保存", "Admin console URL saved"),
    });
  };

  return (
    <div className="space-y-4">
      <PageHeader
        title={tr(lang, "账号与 Headscale 控制面", "Accounts & Headscale")}
        actions={
          <>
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

      <Card className="space-y-2">
        <p className="text-sm font-semibold">
          {tr(lang, "本地已保存的 Profiles", "Saved Login Profiles")}
        </p>
        {snap.profiles.length === 0 ? (
          <p className="text-xs text-[var(--muted)]">
            {tr(lang, "暂无已登录 Profile", "No saved profiles")}
          </p>
        ) : (
          snap.profiles.map((p) => {
            const active = p.ID === curId;
            const hs = isCustomControlUrl(p.ControlURL);
            return (
              <div
                key={p.ID}
                className="flex flex-wrap items-center justify-between gap-2 rounded-lg border border-[var(--border)] bg-[var(--bg)] px-3 py-2"
              >
                <div>
                  <div className="flex flex-wrap items-center gap-2 text-sm">
                    <span className="font-semibold">{profileDisplayAccount(p)}</span>
                    <span className="text-[var(--muted)]">· {profileDisplayTailnet(p)}</span>
                    {active && <Badge tone="success">{tr(lang, "当前", "Active")}</Badge>}
                    {hs && <Badge tone="accent">Headscale</Badge>}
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
        <div>
          <p className="text-sm font-semibold">
            {tr(
              lang,
              "连接私有 Headscale / 自定义控制面 (等价 tailscale up)",
              "Connect to Headscale / Custom Control Server",
            )}
          </p>
          <p className="text-xs text-[var(--muted)]">
            {tr(
              lang,
              "直接调用 LocalAPI /start 与 /login-interactive；留空 AuthKey 将触发浏览器交互式认证。",
              "Calls LocalAPI /start & /login-interactive. Leave AuthKey blank for browser auth.",
            )}
          </p>
        </div>

        <div className="grid grid-cols-1 gap-2.5 sm:grid-cols-[150px_1fr] sm:items-center">
          <span className="text-xs text-[var(--muted)]">Control URL</span>
          <Input
            value={controlUrl}
            onChange={(v) => {
              controlTouchedRef.current = true;
              setControlUrl(v);
            }}
            placeholder="https://headscale.example.com"
            className="w-full max-w-md"
          />

          <span className="text-xs text-[var(--muted)]">Auth Key ({tr(lang, "可选", "opt")})</span>
          <Input
            type="password"
            value={authKey}
            onChange={setAuthKey}
            placeholder={tr(lang, "留空则使用浏览器认证", "Leave empty for browser login")}
            className="w-full max-w-md"
          />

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

          <span className="text-xs text-[var(--muted)]">
            {tr(lang, "管理控制台 URL", "Admin Console URL")}
          </span>
          <Input
            value={consoleUrl}
            onChange={(v) => {
              consoleTouchedRef.current = true;
              setConsoleUrl(v);
            }}
            placeholder="https://headplane.example.com"
            className="w-full max-w-md"
          />
        </div>

        {config.saved_headscale_urls.length > 0 && (
          <div className="flex flex-wrap items-center gap-1.5 text-xs">
            <span className="text-[var(--muted)]">{tr(lang, "历史地址:", "Recent:")}</span>
            {config.saved_headscale_urls.map((u) => (
              <Button
                key={u}
                size="sm"
                onClick={() => {
                  controlTouchedRef.current = true;
                  consoleTouchedRef.current = true;
                  setControlUrl(u);
                  setConsoleUrl(config.admin_console_urls[u] ?? "");
                }}
              >
                {u}
              </Button>
            ))}
          </div>
        )}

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
        </div>

        <div className="flex gap-2">
          <Button
            variant="primary"
            disabled={!controlUrl.trim() || !snap.connected_to_daemon}
            onClick={connectServer}
          >
            {tr(lang, "连接到该控制面", "Connect to Server")}
          </Button>
          <Button onClick={saveConsoleOnly}>
            {tr(lang, "仅保存控制台映射", "Save Console URL")}
          </Button>
        </div>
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
