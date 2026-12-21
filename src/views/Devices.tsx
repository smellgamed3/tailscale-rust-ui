import { useMemo, useState } from "react";
import { Send, Star, Terminal } from "lucide-react";
import { api } from "../api";
import { Badge, Button, Card, CopyChip, Input, PageHeader } from "../components/ui";
import { tr } from "../i18n";
import {
  type BackendSnapshot,
  type Lang,
  type PeerStatus,
  type TabId,
  formatBytes,
  peerDisplayName,
  peerIPv4,
} from "../types";

type Filter = "all" | "online" | "pinned" | "exit" | "tagged";

export function Devices({
  snap,
  lang,
  selectedPeerId,
  onSelectPeer,
  onNavigate,
  onJumpTaildrop,
  onJumpDiag,
}: {
  snap: BackendSnapshot;
  lang: Lang;
  selectedPeerId: string | null;
  onSelectPeer: (id: string) => void;
  onNavigate: (tab: TabId) => void;
  onJumpTaildrop: (id: string) => void;
  onJumpDiag: (ip: string) => void;
}) {
  const [search, setSearch] = useState("");
  const [filter, setFilter] = useState<Filter>("all");

  const st = snap.status;
  const pinnedIds = useMemo(
    () => new Set((snap.pins.Devices ?? []).map((d) => d.ID)),
    [snap.pins.Devices],
  );

  const peers = useMemo(() => {
    const q = search.trim().toLowerCase();
    return Object.values(st?.Peer ?? {})
      .filter((p) => {
        if (filter === "online") return p.Online;
        if (filter === "pinned") return pinnedIds.has(p.ID);
        if (filter === "exit") return p.ExitNodeOption;
        if (filter === "tagged") return (p.Tags?.length ?? 0) > 0;
        return true;
      })
      .filter((p) => {
        if (!q) return true;
        return (
          peerDisplayName(p).toLowerCase().includes(q) ||
          p.HostName.toLowerCase().includes(q) ||
          p.DNSName.toLowerCase().includes(q) ||
          p.OS.toLowerCase().includes(q) ||
          p.TailscaleIPs?.some((ip) => ip.includes(q)) ||
          p.Tags?.some((t) => t.toLowerCase().includes(q))
        );
      })
      .sort((a, b) => {
        const ap = pinnedIds.has(a.ID) ? 1 : 0;
        const bp = pinnedIds.has(b.ID) ? 1 : 0;
        if (bp !== ap) return bp - ap;
        if (a.Online !== b.Online) return a.Online ? -1 : 1;
        return peerDisplayName(a).localeCompare(peerDisplayName(b));
      });
  }, [st?.Peer, filter, search, pinnedIds]);

  const activePeer: PeerStatus | null | undefined =
    selectedPeerId && st?.Self?.ID === selectedPeerId
      ? st.Self
      : peers.find((p) => p.ID === selectedPeerId) ??
        Object.values(st?.Peer ?? {}).find((p) => p.ID === selectedPeerId) ??
        st?.Self;

  const isSelf = !!activePeer && st?.Self?.ID === activePeer.ID;

  return (
    <div className="space-y-4">
      <PageHeader
        title={tr(lang, "网络设备", "Devices")}
        actions={
          <Input
            value={search}
            onChange={setSearch}
            placeholder={tr(lang, "搜索名称 / IP / 标签 / OS...", "Search name / IP / tag / OS...")}
            className="w-60"
          />
        }
      />

      <div className="flex flex-wrap gap-2">
        {(
          [
            ["all", tr(lang, "全部", "All")],
            ["online", tr(lang, "在线", "Online")],
            ["pinned", tr(lang, "★ 收藏", "★ Pinned")],
            ["exit", "Exit Node"],
            ["tagged", tr(lang, "含标签", "Tagged")],
          ] as [Filter, string][]
        ).map(([k, lbl]) => (
          <Button
            key={k}
            size="sm"
            variant={filter === k ? "primary" : "default"}
            onClick={() => setFilter(k)}
          >
            {lbl}
          </Button>
        ))}
      </div>

      {!st ? (
        <Card>
          <p className="text-sm text-[var(--muted)]">
            {tr(lang, "暂未获取到节点状态", "No status data available yet.")}
          </p>
        </Card>
      ) : (
        <div className="grid grid-cols-1 gap-4 lg:grid-cols-[1.15fr_1fr]">
          <div className="space-y-2">
            {st.Self && (
              <PeerRow
                peer={st.Self}
                isSelf
                pinned={false}
                selected={activePeer?.ID === st.Self.ID}
                onSelect={() => onSelectPeer(st.Self!.ID)}
              />
            )}
            {peers.map((p) => (
              <PeerRow
                key={p.ID}
                peer={p}
                isSelf={false}
                pinned={pinnedIds.has(p.ID)}
                selected={activePeer?.ID === p.ID}
                onSelect={() => onSelectPeer(p.ID)}
              />
            ))}
            {peers.length === 0 && (
              <Card>
                <p className="text-sm text-[var(--muted)]">
                  {tr(lang, "没有匹配的设备", "No matching devices")}
                </p>
              </Card>
            )}
          </div>

          {activePeer && (
            <Card className="h-fit space-y-3">
              <div className="flex items-start justify-between gap-2">
                <div>
                  <div className="flex flex-wrap items-center gap-2">
                    <h2 className="text-lg font-bold">
                      {peerDisplayName(activePeer)}
                    </h2>
                    <Badge tone={activePeer.Online ? "success" : "muted"}>
                      {activePeer.Online
                        ? tr(lang, "在线", "Online")
                        : tr(lang, "离线", "Offline")}
                    </Badge>
                    {activePeer.ExitNode && <Badge tone="accent">Exit</Badge>}
                  </div>
                  <p className="font-mono-code text-xs text-[var(--muted)]">
                    {activePeer.DNSName.replace(/\.$/, "")}
                  </p>
                </div>
                {!isSelf && (
                  <Button
                    size="sm"
                    onClick={() => api.runCommand("toggle_pin_device", activePeer.ID)}
                  >
                    <Star
                      className={`h-3.5 w-3.5 ${pinnedIds.has(activePeer.ID) ? "fill-amber-400 text-amber-400" : ""}`}
                    />
                  </Button>
                )}
              </div>

              <div className="grid grid-cols-[100px_1fr] gap-y-2 border-t border-[var(--border)] pt-3 text-xs">
                <span className="text-[var(--muted)]">{tr(lang, "主机名", "Hostname")}</span>
                <span>{activePeer.HostName}</span>

                <span className="text-[var(--muted)]">{tr(lang, "系统", "OS")}</span>
                <span>{activePeer.OS}</span>

                <span className="text-[var(--muted)]">Relay / DERP</span>
                <span>
                  {activePeer.CurAddr
                    ? `Direct ${activePeer.CurAddr}`
                    : `DERP (${activePeer.Relay})`}
                </span>

                <span className="text-[var(--muted)]">{tr(lang, "流量", "Traffic")}</span>
                <span>
                  ↓ {formatBytes(activePeer.RxBytes)} · ↑ {formatBytes(activePeer.TxBytes)}
                </span>

                {activePeer.LastProtocol && (
                  <>
                    <span className="text-[var(--muted)]">{tr(lang, "协议", "Protocol")}</span>
                    <span className="font-mono-code">{activePeer.LastProtocol}</span>
                  </>
                )}

                {activePeer.Tags?.length > 0 && (
                  <>
                    <span className="text-[var(--muted)]">{tr(lang, "标签", "Tags")}</span>
                    <div className="flex flex-wrap gap-1">
                      {activePeer.Tags.map((t) => (
                        <Badge key={t} tone="accent">
                          {t}
                        </Badge>
                      ))}
                    </div>
                  </>
                )}

                {activePeer.AllowedIPs?.length > 0 && (
                  <>
                    <span className="text-[var(--muted)]">AllowedIPs</span>
                    <span className="font-mono-code break-all">
                      {activePeer.AllowedIPs.join(", ")}
                    </span>
                  </>
                )}

                <span className="text-[var(--muted)]">NodeKey</span>
                <CopyChip
                  value={
                    activePeer.PublicKey.length > 26
                      ? `${activePeer.PublicKey.slice(0, 26)}…`
                      : activePeer.PublicKey
                  }
                  onCopy={() => api.copyText(activePeer.PublicKey)}
                />
              </div>

              {peerIPv4(activePeer) && (
                <div className="flex flex-wrap gap-2 border-t border-[var(--border)] pt-3">
                  <Button
                    size="sm"
                    onClick={() => {
                      const ip = peerIPv4(activePeer)!;
                      api.runCommand("ping_peer", { ip, ping_type: "disco", size: null });
                      onJumpDiag(ip);
                    }}
                  >
                    Ping DISCO
                  </Button>
                  <Button
                    size="sm"
                    onClick={() => {
                      const ip = peerIPv4(activePeer)!;
                      api.runCommand("ping_peer", { ip, ping_type: "icmp", size: null });
                      onJumpDiag(ip);
                    }}
                  >
                    Ping ICMP
                  </Button>
                  <Button
                    size="sm"
                    onClick={() => {
                      const ip = peerIPv4(activePeer)!;
                      api.runCommand("run_who_is", ip);
                      onNavigate("diagnostics");
                    }}
                  >
                    WhoIs
                  </Button>
                  <Button
                    size="sm"
                    onClick={() => {
                      api.runCommand("fetch_peer_endpoints", peerIPv4(activePeer)!);
                      onNavigate("diagnostics");
                    }}
                  >
                    {tr(lang, "端点历史", "Endpoints")}
                  </Button>
                  {!isSelf && (
                    <Button
                      size="sm"
                      onClick={() =>
                        api.launchSsh(
                          activePeer.DNSName.replace(/\.$/, "") ||
                            peerIPv4(activePeer)!,
                        )
                      }
                    >
                      <Terminal className="h-3 w-3" /> SSH
                    </Button>
                  )}
                  {!isSelf && activePeer.OS.toLowerCase() === "windows" && (
                    <Button
                      size="sm"
                      onClick={() => api.launchRdp(peerIPv4(activePeer)!)}
                    >
                      RDP
                    </Button>
                  )}
                  {!isSelf && (
                    <Button
                      size="sm"
                      variant="primary"
                      onClick={() => onJumpTaildrop(activePeer.ID)}
                    >
                      <Send className="h-3 w-3" />
                      {tr(lang, "发送文件", "Send File")}
                    </Button>
                  )}
                </div>
              )}
            </Card>
          )}
        </div>
      )}
    </div>
  );
}

function PeerRow({
  peer,
  isSelf,
  pinned,
  selected,
  onSelect,
}: {
  peer: PeerStatus;
  isSelf: boolean;
  pinned: boolean;
  selected: boolean;
  onSelect: () => void;
}) {
  const ip4 = peerIPv4(peer);
  return (
    <div
      onClick={onSelect}
      className={`cursor-pointer rounded-xl border p-3 transition ${
        selected
          ? "border-[var(--accent)] bg-[var(--accent-soft)]"
          : "border-[var(--border)] bg-[var(--card)] hover:bg-[var(--card-hover)]"
      }`}
    >
      <div className="flex items-center gap-2.5">
        <span
          className={`h-2.5 w-2.5 shrink-0 rounded-full ${peer.Online ? "bg-emerald-400" : "bg-slate-500"}`}
        />
        <div className="min-w-0 flex-1">
          <div className="flex flex-wrap items-center gap-1.5">
            {pinned && <Star className="h-3.5 w-3.5 fill-amber-400 text-amber-400" />}
            <span className="truncate font-semibold">{peerDisplayName(peer)}</span>
            {isSelf && <Badge tone="accent">This device</Badge>}
            {peer.ExitNodeOption && <Badge tone="success">Exit Node</Badge>}
          </div>
          <div className="mt-1 flex flex-wrap items-center gap-2 text-xs text-[var(--muted)]">
            {ip4 && <CopyChip value={ip4} onCopy={api.copyText} />}
            <span>{peer.OS}</span>
            {peer.Relay && <span>· {peer.Relay}</span>}
          </div>
        </div>
      </div>
    </div>
  );
}
