import { useEffect, useState } from "react";
import { api } from "../api";
import { Badge, Button, Card, CheckRow, Input, Modal, PageHeader } from "../components/ui";
import { tr } from "../i18n";
import type { BackendSnapshot, HttpHandler, Lang, ServeConfig } from "../types";

type RuleKind =
  | "https_proxy"
  | "http_proxy"
  | "https_path"
  | "https_text"
  | "https_redirect"
  | "tcp_forward";

function describeHandler(h: HttpHandler): [string, string] {
  if (h.Proxy) return ["Proxy", h.Proxy];
  if (h.Path) return ["Path", h.Path];
  if (h.Text) return ["Text", h.Text];
  if (h.Redirect) return ["Redirect", h.Redirect];
  return ["Empty", ""];
}

export function Serve({ snap, lang }: { snap: BackendSnapshot; lang: Lang }) {
  const [kind, setKind] = useState<RuleKind>("https_proxy");
  const [port, setPort] = useState("443");
  const [mount, setMount] = useState("/");
  const [target, setTarget] = useState("http://127.0.0.1:3000");
  const [funnel, setFunnel] = useState(false);
  const [rawJson, setRawJson] = useState("{}");
  const [dirty, setDirty] = useState(false);
  const [confirmReset, setConfirmReset] = useState(false);

  useEffect(() => {
    if (!dirty) {
      setRawJson(JSON.stringify(snap.serve_config ?? {}, null, 2));
    }
  }, [snap.serve_config, dirty]);

  const selfDns =
    snap.status?.Self?.DNSName?.replace(/\.$/, "") || "this-node.ts.net";

  const webEntries = Object.entries(snap.serve_config.Web ?? {}).flatMap(
    ([hp, wc]) => {
      const isFunnel = !!snap.serve_config.AllowFunnel?.[hp];
      return Object.entries(wc.Handlers ?? {}).map(([mp, h]) => ({
        hp,
        mount: mp,
        handler: h,
        isFunnel,
      }));
    },
  );
  const tcpEntries = Object.entries(snap.serve_config.TCP ?? {}).filter(
    ([, h]) => !!h.TCPForward,
  );

  const addRule = () => {
    const p = Number(port.trim());
    if (!Number.isInteger(p) || p < 1 || p > 65535 || !target.trim()) {
      api.runCommand("notify_toast", {
        kind: "error",
        text: tr(lang, "端口号或目标无效", "Invalid port or target"),
      });
      return;
    }
    const next: ServeConfig = JSON.parse(JSON.stringify(snap.serve_config ?? {}));
    next.TCP = next.TCP ?? {};
    next.Web = next.Web ?? {};
    next.AllowFunnel = next.AllowFunnel ?? {};

    if (kind === "tcp_forward") {
      next.TCP[String(p)] = { TCPForward: target.trim() };
    } else {
      const isHttp = kind === "http_proxy";
      next.TCP[String(p)] = isHttp ? { HTTP: true } : { HTTPS: true };
      const mp = mount.trim()
        ? mount.trim().startsWith("/")
          ? mount.trim()
          : `/${mount.trim()}`
        : "/";
      const hp = `${selfDns}:${p}`;
      next.Web[hp] = next.Web[hp] ?? { Handlers: {} };
      const h: HttpHandler = {};
      if (kind === "https_proxy" || kind === "http_proxy") h.Proxy = target.trim();
      else if (kind === "https_path") h.Path = target.trim();
      else if (kind === "https_text") h.Text = target.trim();
      else if (kind === "https_redirect") h.Redirect = target.trim();
      next.Web[hp].Handlers[mp] = h;
      if (funnel && !isHttp) next.AllowFunnel[hp] = true;
    }
    setDirty(false);
    api.runCommand("apply_serve_config", next);
  };

  const removeWeb = (hp: string, mp: string) => {
    const next: ServeConfig = JSON.parse(JSON.stringify(snap.serve_config ?? {}));
    if (next.Web?.[hp]?.Handlers) {
      delete next.Web[hp].Handlers[mp];
      if (Object.keys(next.Web[hp].Handlers).length === 0) {
        delete next.Web[hp];
        if (next.AllowFunnel) delete next.AllowFunnel[hp];
        const portPart = hp.split(":").pop();
        if (portPart && next.TCP) delete next.TCP[portPart];
      }
    }
    setDirty(false);
    api.runCommand("apply_serve_config", next);
  };

  const removeTcp = (portKey: string) => {
    const next: ServeConfig = JSON.parse(JSON.stringify(snap.serve_config ?? {}));
    if (next.TCP) delete next.TCP[portKey];
    setDirty(false);
    api.runCommand("apply_serve_config", next);
  };

  return (
    <div className="space-y-4">
      <PageHeader
        title={tr(lang, "Serve 与 Funnel 服务", "Serve & Funnel")}
        actions={
          <>
            <Button onClick={() => api.runCommand("query_funnel_feature")}>
              {tr(lang, "检测 Funnel 资格", "Check Funnel")}
            </Button>
            <Button variant="danger" onClick={() => setConfirmReset(true)}>
              {tr(lang, "重置全部规则", "Reset All")}
            </Button>
          </>
        }
      />

      {snap.funnel_query_result && (
        <Card>
          <p className="mb-1 text-xs font-semibold">
            {tr(lang, "Funnel 特性查询结果", "Funnel Feature Query")}
          </p>
          <pre className="font-mono-code max-h-36 overflow-auto text-[11px] text-[var(--muted)]">
            {snap.funnel_query_result}
          </pre>
        </Card>
      )}

      <Card className="space-y-2">
        <p className="text-sm font-semibold">{tr(lang, "当前生效规则", "Active Rules")}</p>
        {webEntries.length === 0 && tcpEntries.length === 0 ? (
          <p className="text-xs text-[var(--muted)]">
            {tr(lang, "暂无 Serve / Funnel 规则", "No active serve or funnel rules")}
          </p>
        ) : (
          <div className="space-y-2">
            {webEntries.map(({ hp, mount: mp, handler, isFunnel }) => {
              const [k, v] = describeHandler(handler);
              return (
                <div
                  key={`${hp}${mp}`}
                  className="flex flex-wrap items-center justify-between gap-2 rounded-lg border border-[var(--border)] bg-[var(--bg)] px-3 py-2 text-xs"
                >
                  <div className="flex flex-wrap items-center gap-2">
                    <Badge tone={isFunnel ? "warning" : "accent"}>
                      {isFunnel ? "FUNNEL" : "SERVE"}
                    </Badge>
                    <span className="font-mono-code font-semibold">{hp}{mp}</span>
                    <span className="font-mono-code text-[var(--muted)]">
                      → [{k}] {v}
                    </span>
                  </div>
                  <Button size="sm" variant="danger" onClick={() => removeWeb(hp, mp)}>
                    {tr(lang, "删除", "Remove")}
                  </Button>
                </div>
              );
            })}
            {tcpEntries.map(([portKey, h]) => (
              <div
                key={portKey}
                className="flex flex-wrap items-center justify-between gap-2 rounded-lg border border-[var(--border)] bg-[var(--bg)] px-3 py-2 text-xs"
              >
                <div className="flex items-center gap-2">
                  <Badge tone="success">TCP</Badge>
                  <span className="font-mono-code font-semibold">:{portKey}</span>
                  <span className="font-mono-code text-[var(--muted)]">
                    → {h.TCPForward}
                  </span>
                </div>
                <Button size="sm" variant="danger" onClick={() => removeTcp(portKey)}>
                  {tr(lang, "删除", "Remove")}
                </Button>
              </div>
            ))}
          </div>
        )}
      </Card>

      <Card className="space-y-3">
        <p className="text-sm font-semibold">
          {tr(lang, "添加 Serve / Funnel 规则", "Add Serve / Funnel Rule")}
        </p>
        <div className="flex flex-wrap gap-2">
          {(
            [
              ["https_proxy", "HTTPS Proxy"],
              ["http_proxy", "HTTP Proxy"],
              ["https_path", "HTTPS File/Dir"],
              ["https_text", "HTTPS Text"],
              ["https_redirect", "Redirect"],
              ["tcp_forward", "TCP Forward"],
            ] as [RuleKind, string][]
          ).map(([k, lbl]) => (
            <Button
              key={k}
              size="sm"
              variant={kind === k ? "primary" : "default"}
              onClick={() => setKind(k)}
            >
              {lbl}
            </Button>
          ))}
        </div>

        <div className="grid grid-cols-1 gap-2 sm:grid-cols-[120px_1fr] sm:items-center">
          <span className="text-xs text-[var(--muted)]">
            {tr(lang, "监听端口", "Listen Port")}
          </span>
          <Input value={port} onChange={setPort} placeholder="443" className="w-28" />

          {kind !== "tcp_forward" && (
            <>
              <span className="text-xs text-[var(--muted)]">
                {tr(lang, "挂载路径", "Mount Path")}
              </span>
              <Input value={mount} onChange={setMount} placeholder="/" className="w-48" />
            </>
          )}

          <span className="text-xs text-[var(--muted)]">
            {tr(lang, "目标", "Target")}
          </span>
          <Input value={target} onChange={setTarget} className="w-full max-w-md" />
        </div>

        {kind !== "tcp_forward" && kind !== "http_proxy" && (
          <CheckRow
            checked={funnel}
            onChange={setFunnel}
            label={tr(
              lang,
              "同时开启公网 Funnel（需控制面支持）",
              "Allow public Funnel",
            )}
          />
        )}

        <Button variant="primary" onClick={addRule}>
          {tr(lang, "添加并应用", "Add & Apply")}
        </Button>
      </Card>

      <div className="grid grid-cols-1 gap-3 md:grid-cols-2">
        <Card>
          <p className="mb-1 text-xs font-semibold">Tailscale Services</p>
          <pre className="font-mono-code max-h-36 overflow-auto text-[11px] text-[var(--muted)]">
            {JSON.stringify(snap.services ?? {}, null, 2)}
          </pre>
        </Card>
        <Card>
          <p className="mb-1 text-xs font-semibold">App Connector Routes</p>
          <pre className="font-mono-code max-h-36 overflow-auto text-[11px] text-[var(--muted)]">
            {JSON.stringify(snap.appc_routes ?? {}, null, 2)}
          </pre>
        </Card>
      </div>

      <Card className="space-y-2">
        <div className="flex flex-wrap items-center justify-between gap-2">
          <div className="flex items-center gap-2">
            <span className="text-xs font-semibold">
              {tr(lang, "高级：原始 ServeConfig JSON (ETag 安全)", "Advanced: Raw ServeConfig JSON")}
            </span>
            {snap.serve_etag && <Badge tone="muted">{snap.serve_etag}</Badge>}
          </div>
          <div className="flex gap-2">
            <Button
              size="sm"
              onClick={() => {
                setRawJson(JSON.stringify(snap.serve_config ?? {}, null, 2));
                setDirty(false);
              }}
            >
              {tr(lang, "重载", "Reload")}
            </Button>
            <Button
              size="sm"
              variant="primary"
              onClick={() => {
                try {
                  const parsed = JSON.parse(rawJson) as ServeConfig;
                  setDirty(false);
                  api.runCommand("apply_serve_config", parsed);
                } catch (e) {
                  api.runCommand("notify_toast", {
                    kind: "error",
                    text: `Invalid JSON: ${String(e)}`,
                  });
                }
              }}
            >
              {tr(lang, "应用 JSON", "Apply JSON")}
            </Button>
          </div>
        </div>
        <textarea
          value={rawJson}
          onChange={(e) => {
            setRawJson(e.target.value);
            setDirty(true);
          }}
          rows={7}
          className="font-mono-code w-full rounded-lg border border-[var(--border)] bg-[var(--bg)] p-3 text-xs text-[var(--text)] focus:border-[var(--accent)] focus:outline-none"
        />
      </Card>

      {confirmReset && (
        <Modal
          title={tr(lang, "确认重置 Serve / Funnel", "Confirm Reset Serve")}
          onClose={() => setConfirmReset(false)}
        >
          <p className="mb-4 text-sm text-[var(--muted)]">
            {tr(lang, "确定清空所有 Serve 与 Funnel 规则吗？", "Clear all Serve and Funnel rules?")}
          </p>
          <div className="flex justify-end gap-2">
            <Button onClick={() => setConfirmReset(false)}>
              {tr(lang, "取消", "Cancel")}
            </Button>
            <Button
              variant="danger"
              onClick={() => {
                api.runCommand("reset_serve_config");
                setConfirmReset(false);
              }}
            >
              {tr(lang, "确认重置", "Reset")}
            </Button>
          </div>
        </Modal>
      )}
    </div>
  );
}
