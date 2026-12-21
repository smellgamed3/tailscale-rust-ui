import { useEffect, useState } from "react";
import { open } from "@tauri-apps/plugin-dialog";
import { api } from "../api";
import { Badge, Button, Card, CopyChip, Input, PageHeader } from "../components/ui";
import { tr } from "../i18n";
import type { BackendSnapshot, Lang } from "../types";

type Sub = "network" | "dns" | "security" | "metrics";

export function Diagnostics({
  snap,
  lang,
  pingTarget,
  setPingTarget,
}: {
  snap: BackendSnapshot;
  lang: Lang;
  pingTarget: string;
  setPingTarget: (v: string) => void;
}) {
  const [sub, setSub] = useState<Sub>("network");
  const [pingType, setPingType] = useState<"disco" | "tsmp" | "icmp">("disco");
  const [pingSize, setPingSize] = useState("");
  const [whoisAddr, setWhoisAddr] = useState("");
  const [dnsName, setDnsName] = useState(
    snap.status?.Self?.DNSName?.replace(/\.$/, "") ?? "",
  );
  const [dnsType, setDnsType] = useState("A");
  const [certDomain, setCertDomain] = useState(
    snap.status?.Self?.DNSName?.replace(/\.$/, "") ?? "",
  );
  const [tkaKey, setTkaKey] = useState("");
  const [metricsFilter, setMetricsFilter] = useState("");
  const [debugComp, setDebugComp] = useState("magicsock");
  const [debugSecs, setDebugSecs] = useState("60");
  const [bugNote, setBugNote] = useState("");

  useEffect(() => {
    const selfDns = snap.status?.Self?.DNSName?.replace(/\.$/, "") ?? "";
    if (selfDns) {
      setDnsName((prev) => prev || selfDns);
      setCertDomain((prev) => prev || selfDns);
    }
  }, [snap.status?.Self?.DNSName]);

  useEffect(() => {
    if (snap.last_whois?.addr) {
      setWhoisAddr(snap.last_whois.addr);
    }
  }, [snap.last_whois?.addr]);

  const downloadCert = async (kind: "cert" | "key" | "pair") => {
    if (!certDomain.trim()) return;
    const dir = await open({ directory: true, multiple: false });
    if (typeof dir !== "string") return;
    api.runCommand("fetch_cert", {
      domain: certDomain.trim(),
      kind,
      save_dir: dir,
    });
  };

  const regions = Object.values(snap.derp_map?.Regions ?? {}).sort(
    (a, b) => a.RegionID - b.RegionID,
  );

  return (
    <div className="space-y-4">
      <PageHeader title={tr(lang, "诊断与高级工具", "Diagnostics & Tools")} />

      <div className="flex flex-wrap gap-2">
        {(
          [
            ["network", tr(lang, "网络检测", "Network")],
            ["dns", tr(lang, "DNS 与证书", "DNS & Certs")],
            ["security", tr(lang, "安全与策略", "Lock & Policy")],
            ["metrics", tr(lang, "指标与日志", "Metrics & Logs")],
          ] as [Sub, string][]
        ).map(([k, lbl]) => (
          <Button
            key={k}
            size="sm"
            variant={sub === k ? "primary" : "default"}
            onClick={() => setSub(k)}
          >
            {lbl}
          </Button>
        ))}
      </div>

      {sub === "network" && (
        <div className="space-y-4">
          <Card className="space-y-3">
            <p className="text-sm font-semibold">
              {tr(lang, "节点 Ping 测试", "Tailscale Ping")}
            </p>
            <div className="flex flex-wrap items-center gap-2">
              <Input
                value={pingTarget}
                onChange={setPingTarget}
                placeholder="100.64.0.2"
                className="w-44"
              />
              {(["disco", "tsmp", "icmp"] as const).map((t) => (
                <Button
                  key={t}
                  size="sm"
                  variant={pingType === t ? "primary" : "default"}
                  onClick={() => setPingType(t)}
                >
                  {t.toUpperCase()}
                </Button>
              ))}
              {pingType === "disco" && (
                <Input
                  value={pingSize}
                  onChange={setPingSize}
                  placeholder="size"
                  className="w-20"
                />
              )}
              <Button
                variant="primary"
                disabled={!pingTarget.trim()}
                onClick={() =>
                  api.runCommand("ping_peer", {
                    ip: pingTarget.trim(),
                    ping_type: pingType,
                    size: pingSize.trim() ? Number(pingSize.trim()) : null,
                  })
                }
              >
                Ping
              </Button>
            </div>
            <div className="space-y-1.5">
              {snap.ping_history.slice(0, 12).map((h, i) => (
                <div key={i} className="flex flex-wrap items-center gap-2 text-xs">
                  <span className="font-mono-code text-[var(--muted)]">{h.timestamp}</span>
                  <span className="font-mono-code">[{h.ping_type}]</span>
                  <span className="font-mono-code">{h.target_ip}</span>
                  {h.ok && h.result ? (
                    <Badge tone="success">
                      {(h.result.LatencySeconds * 1000).toFixed(1)} ms ·{" "}
                      {h.result.Endpoint
                        ? `direct ${h.result.Endpoint}`
                        : `DERP(${h.result.DERPRegionCode})`}
                    </Badge>
                  ) : (
                    <Badge tone="warning">{h.error || "failed"}</Badge>
                  )}
                </div>
              ))}
            </div>
          </Card>

          <Card className="space-y-2">
            <p className="text-sm font-semibold">WhoIs</p>
            <div className="flex flex-wrap gap-2">
              <Input
                value={whoisAddr}
                onChange={setWhoisAddr}
                placeholder="100.64.0.6"
                className="w-52"
              />
              <Button
                disabled={!whoisAddr.trim()}
                onClick={() => api.runCommand("run_who_is", whoisAddr.trim())}
              >
                {tr(lang, "查询", "Lookup")}
              </Button>
            </div>
            {snap.last_whois && (
              <div className="text-xs">
                {snap.last_whois.ok ? (
                  <>
                    <p className="text-emerald-400">
                      {snap.last_whois.addr} →{" "}
                      {snap.last_whois.data?.UserProfile?.LoginName} (ID{" "}
                      {snap.last_whois.data?.UserProfile?.ID})
                    </p>
                    <pre className="font-mono-code mt-1 max-h-48 overflow-auto text-[11px] text-[var(--muted)]">
                      {JSON.stringify(snap.last_whois.data?.Node, null, 2)}
                    </pre>
                  </>
                ) : (
                  <p className="text-rose-400">{snap.last_whois.error}</p>
                )}
              </div>
            )}
          </Card>

          <Card className="space-y-2">
            <div className="flex flex-wrap items-center gap-2">
              <span className="text-sm font-semibold">Netcheck / Portmap / RouteCheck</span>
              <Button size="sm" onClick={() => api.runCommand("run_netcheck")}>
                Netcheck
              </Button>
              <Button size="sm" onClick={() => api.runCommand("fetch_portmap")}>
                Portmap
              </Button>
              <Button size="sm" onClick={() => api.runCommand("run_route_check")}>
                RouteCheck
              </Button>
            </div>
            {snap.last_netcheck && (
              <pre className="font-mono-code max-h-44 overflow-auto text-[11px] text-[var(--muted)]">
                {snap.last_netcheck}
              </pre>
            )}
            {snap.last_portmap && (
              <pre className="font-mono-code max-h-36 overflow-auto text-[11px] text-[var(--muted)]">
                Portmap: {snap.last_portmap}
              </pre>
            )}
            {snap.last_routecheck && (
              <pre className="font-mono-code max-h-36 overflow-auto text-[11px] text-[var(--muted)]">
                RouteCheck: {snap.last_routecheck}
              </pre>
            )}
            {snap.last_peer_endpoints && (
              <pre className="font-mono-code max-h-36 overflow-auto text-[11px] text-[var(--muted)]">
                Endpoints ({snap.last_peer_endpoints.ip}): {snap.last_peer_endpoints.text}
              </pre>
            )}
          </Card>

          <Card className="space-y-2">
            <p className="text-sm font-semibold">
              {tr(lang, "DERP 中继地图（含私有嵌入式 DERP）", "DERP Relay Map")}
            </p>
            {regions.map((r) => (
              <div key={r.RegionID} className="flex flex-wrap items-center gap-2 text-xs">
                <Badge tone="accent">
                  {r.RegionCode} ({r.RegionID})
                </Badge>
                <span className="font-semibold">{r.RegionName}</span>
                {r.Nodes.map((n) => (
                  <span key={n.Name} className="font-mono-code text-[var(--muted)]">
                    {n.HostName} (DERP:{n.DERPPort} STUN:{n.STUNPort})
                  </span>
                ))}
              </div>
            ))}
          </Card>
        </div>
      )}

      {sub === "dns" && (
        <div className="space-y-4">
          <Card className="space-y-3">
            <p className="text-sm font-semibold">
              {tr(lang, "内部 DNS 查询 (/dns-query)", "Internal DNS Query")}
            </p>
            <div className="flex flex-wrap items-center gap-2">
              <Input
                value={dnsName}
                onChange={setDnsName}
                placeholder="host.tail.example.com"
                className="w-64"
              />
              {["A", "AAAA", "CNAME", "TXT", "MX", "NS", "PTR", "SRV"].map((t) => (
                <Button
                  key={t}
                  size="sm"
                  variant={dnsType === t ? "primary" : "default"}
                  onClick={() => setDnsType(t)}
                >
                  {t}
                </Button>
              ))}
              <Button
                variant="primary"
                disabled={!dnsName.trim()}
                onClick={() =>
                  api.runCommand("run_dns_query", {
                    name: dnsName.trim(),
                    qtype: dnsType,
                  })
                }
              >
                {tr(lang, "查询", "Query")}
              </Button>
            </div>
            {snap.last_dns_query && (
              <div className="space-y-1 text-xs">
                {snap.last_dns_query.ok ? (
                  <>
                    <p className="text-emerald-400">
                      {snap.last_dns_query.name} ({snap.last_dns_query.qtype}) →{" "}
                      {snap.last_dns_query.rcode}
                    </p>
                    {snap.last_dns_query.answers.map((a, i) => (
                      <p key={i} className="font-mono-code">
                        {a.name} &nbsp; {a.ttl} &nbsp; {a.rtype} &nbsp; {a.data}
                      </p>
                    ))}
                  </>
                ) : (
                  <p className="text-rose-400">{snap.last_dns_query.error}</p>
                )}
                {snap.last_dns_query.resolvers.length > 0 && (
                  <p className="text-[11px] text-[var(--muted)]">
                    Resolvers:{" "}
                    {snap.last_dns_query.resolvers.map((r) => r.Addr).join(", ")}
                  </p>
                )}
              </div>
            )}
          </Card>

          <Card className="space-y-2">
            <p className="text-sm font-semibold">DNS Config & IP Forwarding</p>
            <p
              className={`text-xs ${snap.ip_forwarding_warning ? "text-amber-400" : "text-emerald-400"}`}
            >
              IP Forwarding: {snap.ip_forwarding_warning || "OK"}
            </p>
            {snap.dns_osconfig ? (
              <p className="font-mono-code text-[11px] text-[var(--muted)]">
                OS DNS: {snap.dns_osconfig.Nameservers.join(", ")} | Search:{" "}
                {snap.dns_osconfig.SearchDomains.join(", ")}
              </p>
            ) : (
              snap.dns_osconfig_error && (
                <p className="text-[11px] text-[var(--muted)]">
                  OS DNS: {snap.dns_osconfig_error}
                </p>
              )
            )}
            <pre className="font-mono-code max-h-48 overflow-auto text-[11px] text-[var(--muted)]">
              {JSON.stringify(snap.dns_config ?? {}, null, 2)}
            </pre>
          </Card>

          <Card className="space-y-3">
            <p className="text-sm font-semibold">
              {tr(lang, "TLS 证书管理 (/cert)", "TLS Certificates")}
            </p>
            {snap.cert_domains.length === 0 ? (
              <p className="text-xs text-[var(--muted)]">
                {tr(
                  lang,
                  "当前控制面未下发 CertDomains（Headscale 需启用 HTTPS 证书）",
                  "No CertDomains advertised",
                )}
              </p>
            ) : (
              <div className="flex flex-wrap gap-2">
                {snap.cert_domains.map((d) => (
                  <Button key={d} size="sm" onClick={() => setCertDomain(d)}>
                    {d}
                  </Button>
                ))}
              </div>
            )}
            <div className="flex flex-wrap items-center gap-2">
              <Input
                value={certDomain}
                onChange={setCertDomain}
                placeholder="node.example.ts.net"
                className="w-64"
              />
              <Button
                size="sm"
                disabled={!certDomain.trim()}
                onClick={() => api.runCommand("check_cert_status", certDomain.trim())}
              >
                {tr(lang, "查看状态", "Status")}
              </Button>
              <Button size="sm" onClick={() => downloadCert("cert")}>.crt</Button>
              <Button size="sm" onClick={() => downloadCert("key")}>.key</Button>
              <Button size="sm" onClick={() => downloadCert("pair")}>.pem</Button>
            </div>
            {snap.last_cert_status && (
              <p className="font-mono-code text-[11px]">
                {snap.last_cert_status.Domain} | missing=
                {String(snap.last_cert_status.Missing)} expired=
                {String(snap.last_cert_status.Expired)}
              </p>
            )}
          </Card>
        </div>
      )}

      {sub === "security" && (
        <div className="space-y-4">
          <Card className="space-y-2">
            <div className="flex items-center justify-between">
              <p className="text-sm font-semibold">Tailnet Lock (TKA)</p>
              <Button size="sm" onClick={() => api.runCommand("load_tka_log")}>
                {tr(lang, "查看日志", "Load Log")}
              </Button>
            </div>
            {snap.tka_status && (
              <>
                <div className="flex items-center gap-2 text-xs">
                  <Badge tone={snap.tka_status.Enabled ? "success" : "muted"}>
                    {snap.tka_status.Enabled ? "ENABLED" : "DISABLED"}
                  </Badge>
                  <span>signed={String(snap.tka_status.NodeKeySigned)}</span>
                </div>
                <p className="font-mono-code break-all text-[11px] text-[var(--muted)]">
                  PublicKey: {snap.tka_status.PublicKey}
                </p>
                <div className="flex flex-wrap gap-2">
                  <Input
                    value={tkaKey}
                    onChange={setTkaKey}
                    placeholder="nodekey:..."
                    className="w-72"
                  />
                  <Button
                    size="sm"
                    disabled={!tkaKey.trim()}
                    onClick={() => api.runCommand("tka_sign_node", tkaKey.trim())}
                  >
                    {tr(lang, "签名节点", "Sign Node")}
                  </Button>
                </div>
              </>
            )}
            {snap.tka_log && (
              <pre className="font-mono-code max-h-40 overflow-auto text-[11px] text-[var(--muted)]">
                {snap.tka_log}
              </pre>
            )}
          </Card>

          <Card className="space-y-2">
            <div className="flex items-center justify-between">
              <p className="text-sm font-semibold">SysPolicy / MDM</p>
              <Button size="sm" onClick={() => api.runCommand("reload_sys_policy")}>
                {tr(lang, "重载策略", "Reload Policy")}
              </Button>
            </div>
            <pre className="font-mono-code max-h-44 overflow-auto text-[11px] text-[var(--muted)]">
              {JSON.stringify(snap.syspolicy ?? {}, null, 2)}
            </pre>
          </Card>

          <Card className="space-y-2">
            <div className="flex items-center justify-between">
              <p className="text-sm font-semibold">
                {tr(lang, "包过滤规则 (Packet Filter)", "Packet Filter Rules")}
              </p>
              <Button size="sm" onClick={() => api.runCommand("fetch_packet_filters")}>
                {tr(lang, "加载", "Load")}
              </Button>
            </div>
            {snap.last_packet_filters && (
              <pre className="font-mono-code max-h-60 overflow-auto text-[11px] text-[var(--muted)]">
                {snap.last_packet_filters}
              </pre>
            )}
          </Card>
        </div>
      )}

      {sub === "metrics" && (
        <div className="space-y-4">
          <Card className="space-y-2">
            <div className="flex flex-wrap items-center gap-2">
              <span className="text-sm font-semibold">Prometheus Metrics</span>
              <Button
                size="sm"
                onClick={() => api.runCommand("fetch_metrics", { internal: false })}
              >
                User Metrics
              </Button>
              <Button
                size="sm"
                onClick={() => api.runCommand("fetch_metrics", { internal: true })}
              >
                Debug Metrics
              </Button>
              <Input
                value={metricsFilter}
                onChange={setMetricsFilter}
                placeholder={tr(lang, "过滤", "Filter")}
                className="w-36"
              />
            </div>
            {snap.last_metrics && (
              <pre className="font-mono-code max-h-52 overflow-auto text-[10.5px] text-[var(--muted)]">
                {snap.last_metrics.text
                  .split("\n")
                  .filter(
                    (l) =>
                      !metricsFilter.trim() ||
                      l.toLowerCase().includes(metricsFilter.trim().toLowerCase()),
                  )
                  .slice(0, 140)
                  .join("\n")}
              </pre>
            )}
          </Card>

          <Card className="space-y-2">
            <div className="flex flex-wrap items-center gap-2">
              <span className="text-sm font-semibold">tailscaled LogTap</span>
              {snap.logtap_active ? (
                <>
                  <Badge tone="success">LIVE</Badge>
                  <Button size="sm" onClick={() => api.runCommand("stop_log_tap")}>
                    {tr(lang, "停止", "Stop")}
                  </Button>
                </>
              ) : (
                <Button size="sm" onClick={() => api.runCommand("start_log_tap")}>
                  {tr(lang, "开始实时日志", "Start Stream")}
                </Button>
              )}
            </div>
            <pre className="font-mono-code max-h-48 overflow-auto text-[10.5px] text-[var(--muted)]">
              {snap.logtap_lines.join("\n") || tr(lang, "点击开始接收实时日志流", "Click Start to stream logs")}
            </pre>
          </Card>

          <Card className="space-y-3">
            <div className="flex flex-wrap items-center gap-2">
              <span className="text-xs font-semibold">
                {tr(lang, "组件调试日志", "Component Debug")}
              </span>
              {["magicsock", "sockstats", "syspolicy"].map((c) => (
                <Button
                  key={c}
                  size="sm"
                  variant={debugComp === c ? "primary" : "default"}
                  onClick={() => setDebugComp(c)}
                >
                  {c}
                </Button>
              ))}
              <Input value={debugSecs} onChange={setDebugSecs} className="w-20" />
              <Button
                size="sm"
                onClick={() =>
                  api.runCommand("set_component_debug", {
                    component: debugComp,
                    secs: Number(debugSecs) || 60,
                  })
                }
              >
                {tr(lang, "开启(秒)", "Enable(s)")}
              </Button>
            </div>
            <div className="flex flex-wrap items-center gap-2 border-t border-[var(--border)] pt-3">
              <Input
                value={bugNote}
                onChange={setBugNote}
                placeholder={tr(lang, "BugReport 备注", "BugReport note")}
                className="w-60"
              />
              <Button
                size="sm"
                onClick={() => api.runCommand("generate_bug_report", bugNote)}
              >
                {tr(lang, "生成 BugReport", "Generate")}
              </Button>
              {snap.last_bug_report && (
                <CopyChip value={snap.last_bug_report} onCopy={api.copyText} />
              )}
            </div>
          </Card>

          <Card className="space-y-2">
            <p className="text-sm font-semibold">
              {tr(lang, "IPN Bus 实时事件日志", "IPN Bus Event Log")}
            </p>
            <div className="font-mono-code max-h-48 space-y-1 overflow-auto text-[11px]">
              {snap.event_log.map((ev, i) => (
                <p key={i}>
                  <span className="text-[var(--muted)]">{ev.timestamp}</span>{" "}
                  <span>{ev.summary}</span>
                </p>
              ))}
            </div>
          </Card>
        </div>
      )}
    </div>
  );
}
