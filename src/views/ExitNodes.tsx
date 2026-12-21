import { useMemo, useState } from "react";
import { Star } from "lucide-react";
import { api } from "../api";
import { Badge, Button, Card, CheckRow, Input, PageHeader } from "../components/ui";
import { tr } from "../i18n";
import {
  type BackendSnapshot,
  type Lang,
  isAdvertisingExitNode,
  isMullvadPeer,
  peerDisplayName,
  peerIPv4,
} from "../types";

export function ExitNodes({ snap, lang }: { snap: BackendSnapshot; lang: Lang }) {
  const [search, setSearch] = useState("");
  const [onlineOnly, setOnlineOnly] = useState(false);
  const [pinnedOnly, setPinnedOnly] = useState(false);
  const [hideMullvad, setHideMullvad] = useState(false);
  const [manualIp, setManualIp] = useState("");

  const curExit = snap.prefs?.ExitNodeID || "";
  const curExitIp = snap.prefs?.ExitNodeIP || "";
  const autoExit = !!snap.prefs?.AutoExitNode;
  const hasPrior = !!snap.prefs?.InternalExitNodePrior;
  const noneActive = !curExit && !curExitIp && !autoExit;

  const pinnedIds = useMemo(
    () => new Set((snap.pins.ExitNodes ?? []).map((e) => e.ID)),
    [snap.pins.ExitNodes],
  );

  const nodes = useMemo(() => {
    const q = search.trim().toLowerCase();
    return Object.values(snap.status?.Peer ?? {})
      .filter((p) => p.ExitNodeOption)
      .filter((p) => !onlineOnly || p.Online)
      .filter((p) => !pinnedOnly || pinnedIds.has(p.ID))
      .filter((p) => !hideMullvad || !isMullvadPeer(p))
      .filter((p) => {
        if (!q) return true;
        const loc = p.Location
          ? `${p.Location.City} ${p.Location.Country}`.toLowerCase()
          : "";
        return (
          peerDisplayName(p).toLowerCase().includes(q) ||
          loc.includes(q) ||
          p.TailscaleIPs?.some((ip) => ip.includes(q))
        );
      })
      .sort((a, b) => {
        const ap = pinnedIds.has(a.ID) ? 1 : 0;
        const bp = pinnedIds.has(b.ID) ? 1 : 0;
        if (bp !== ap) return bp - ap;
        if (a.Online !== b.Online) return a.Online ? -1 : 1;
        return peerDisplayName(a).localeCompare(peerDisplayName(b));
      });
  }, [snap.status?.Peer, onlineOnly, pinnedOnly, hideMullvad, search, pinnedIds]);

  return (
    <div className="space-y-4">
      <PageHeader
        title={tr(lang, "出口节点 (Exit Nodes)", "Exit Nodes")}
        actions={
          <>
            <Button onClick={() => api.runCommand("run_route_check")}>RouteCheck</Button>
            <Button onClick={() => api.runCommand("suggest_exit_node")}>
              {tr(lang, "快速推荐", "Suggest")}
            </Button>
            <Button
              variant="primary"
              onClick={() => api.runCommand("suggest_exit_node_probe")}
            >
              {tr(lang, "探测并推荐", "Probe & Suggest")}
            </Button>
          </>
        }
      />

      <Card className="space-y-3">
        <div className="flex flex-wrap gap-5">
          <CheckRow
            checked={!!snap.prefs?.ExitNodeAllowLANAccess}
            onChange={(v) => api.runCommand("set_allow_lan_access", v)}
            label={tr(
              lang,
              "允许访问本地局域网 (Allow LAN Access)",
              "Allow local network access",
            )}
          />
          <CheckRow
            checked={isAdvertisingExitNode(snap.prefs)}
            onChange={(v) => api.runCommand("set_advertise_exit_node", v)}
            label={tr(
              lang,
              "将本机宣告为出口节点 (0.0.0.0/0, ::/0)",
              "Advertise as exit node",
            )}
          />
        </div>

        <div className="flex flex-wrap items-center gap-2">
          <span className="text-xs text-[var(--muted)]">
            {tr(lang, "按 IP 手动指定:", "Manual IP:")}
          </span>
          <Input
            value={manualIp}
            onChange={setManualIp}
            placeholder="100.64.0.10"
            className="w-40"
          />
          <Button
            size="sm"
            disabled={!manualIp.trim()}
            onClick={() => api.runCommand("set_exit_node_ip", manualIp.trim())}
          >
            {tr(lang, "应用 IP", "Set IP")}
          </Button>
          {hasPrior && noneActive && (
            <Button
              size="sm"
              onClick={() => api.runCommand("toggle_exit_node_enabled", true)}
            >
              {tr(lang, "恢复上次出口节点", "Resume Prior")}
            </Button>
          )}
          {!!curExit && (
            <Button
              size="sm"
              onClick={() => api.runCommand("toggle_exit_node_enabled", false)}
            >
              {tr(lang, "暂停当前出口", "Pause Exit Node")}
            </Button>
          )}
        </div>

        {snap.suggested_exit_node && (
          <div className="flex items-center gap-2 text-xs text-emerald-400">
            <span>
              {tr(lang, "推荐节点", "Suggested")}:{" "}
              <strong>{snap.suggested_exit_node.Name}</strong> (
              {snap.suggested_exit_node.ID})
            </span>
            <Button
              size="sm"
              variant="primary"
              onClick={() =>
                api.runCommand("set_exit_node", snap.suggested_exit_node!.ID)
              }
            >
              {tr(lang, "立即使用", "Use Now")}
            </Button>
          </div>
        )}
      </Card>

      <div className="grid grid-cols-1 gap-3 sm:grid-cols-2">
        <Card className="flex items-center justify-between">
          <div className="flex items-center gap-2">
            <span className="font-semibold">
              {tr(lang, "不使用（直连公网）", "None (direct)")}
            </span>
            {noneActive && <Badge tone="accent">{tr(lang, "当前", "Active")}</Badge>}
          </div>
          {!noneActive && (
            <Button size="sm" onClick={() => api.runCommand("clear_exit_node")}>
              {tr(lang, "选择", "Select")}
            </Button>
          )}
        </Card>

        <Card className="flex items-center justify-between">
          <div className="flex items-center gap-2">
            <span className="font-semibold">
              {tr(lang, "自动选择最佳 (auto:any)", "Auto (auto:any)")}
            </span>
            {autoExit && <Badge tone="success">{tr(lang, "当前", "Active")}</Badge>}
          </div>
          {!autoExit && (
            <Button
              size="sm"
              variant="primary"
              onClick={() => api.runCommand("set_auto_exit_node", true)}
            >
              {tr(lang, "启用", "Enable")}
            </Button>
          )}
        </Card>
      </div>

      <div className="flex flex-wrap items-center gap-4">
        <Input
          value={search}
          onChange={setSearch}
          placeholder={tr(lang, "搜索名称 / 地区 / IP...", "Search name / location / IP...")}
          className="w-56"
        />
        <CheckRow checked={onlineOnly} onChange={setOnlineOnly} label={tr(lang, "仅在线", "Online")} />
        <CheckRow checked={pinnedOnly} onChange={setPinnedOnly} label={tr(lang, "仅收藏", "Pinned")} />
        <CheckRow
          checked={hideMullvad}
          onChange={setHideMullvad}
          label={tr(lang, "隐藏 Mullvad", "Hide Mullvad")}
        />
      </div>

      {snap.last_routecheck && (
        <Card>
          <p className="mb-1 text-xs font-semibold">RouteCheck</p>
          <pre className="font-mono-code max-h-40 overflow-auto text-[11px] text-[var(--muted)]">
            {snap.last_routecheck}
          </pre>
        </Card>
      )}

      <div className="space-y-2">
        {nodes.length === 0 ? (
          <Card>
            <p className="text-sm text-[var(--muted)]">
              {tr(lang, "当前没有匹配的 Exit Node 节点。", "No matching exit nodes.")}
            </p>
          </Card>
        ) : (
          nodes.map((p) => {
            const active = curExit === p.ID || p.ExitNode;
            const pinned = pinnedIds.has(p.ID);
            const loc = p.Location ? ` · ${p.Location.City}, ${p.Location.Country}` : "";
            return (
              <Card key={p.ID} className="flex items-center justify-between gap-2">
                <div className="flex items-center gap-2.5">
                  <span
                    className={`h-2.5 w-2.5 rounded-full ${p.Online ? "bg-emerald-400" : "bg-slate-500"}`}
                  />
                  <div>
                    <div className="flex flex-wrap items-center gap-1.5">
                      {pinned && (
                        <Star className="h-3.5 w-3.5 fill-amber-400 text-amber-400" />
                      )}
                      <span className="font-semibold">{peerDisplayName(p)}</span>
                      {active && <Badge tone="success">{tr(lang, "当前", "Active")}</Badge>}
                      {isMullvadPeer(p) && <Badge tone="purple">Mullvad</Badge>}
                    </div>
                    <p className="text-xs text-[var(--muted)]">
                      {peerIPv4(p) ?? "-"} · {p.OS}
                      {loc}
                    </p>
                  </div>
                </div>
                <div className="flex items-center gap-2">
                  <Button
                    size="sm"
                    onClick={() => api.runCommand("toggle_pin_exit_node", p.ID)}
                  >
                    <Star
                      className={`h-3.5 w-3.5 ${pinned ? "fill-amber-400 text-amber-400" : ""}`}
                    />
                  </Button>
                  {!active && (
                    <Button
                      size="sm"
                      variant="primary"
                      disabled={!p.Online}
                      onClick={() => api.runCommand("set_exit_node", p.ID)}
                    >
                      {tr(lang, "设为出口", "Use Exit Node")}
                    </Button>
                  )}
                </div>
              </Card>
            );
          })
        )}
      </div>
    </div>
  );
}
