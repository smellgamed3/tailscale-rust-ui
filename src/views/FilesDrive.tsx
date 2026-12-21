import { useState } from "react";
import { open } from "@tauri-apps/plugin-dialog";
import { api } from "../api";
import { Badge, Button, Card, CopyChip, Input, Modal, PageHeader } from "../components/ui";
import { tr } from "../i18n";
import { type AppConfig, type BackendSnapshot, type Lang, formatBytes } from "../types";

export function FilesDrive({
  snap,
  config,
  lang,
  subTab,
  setSubTab,
  targetId,
  setTargetId,
  pendingFiles,
  setPendingFiles,
}: {
  snap: BackendSnapshot;
  config: AppConfig;
  lang: Lang;
  subTab: "taildrop" | "taildrive";
  setSubTab: (t: "taildrop" | "taildrive") => void;
  targetId: string;
  setTargetId: (id: string) => void;
  pendingFiles: string[];
  setPendingFiles: React.Dispatch<React.SetStateAction<string[]>>;
}) {
  const [driveName, setDriveName] = useState("");
  const [drivePath, setDrivePath] = useState("");
  const [renameTarget, setRenameTarget] = useState<{ old: string; next: string } | null>(null);

  const selectedTarget =
    targetId || snap.file_targets[0]?.Node.StableID || "";

  const chooseFiles = async () => {
    const res = await open({ multiple: true, directory: false });
    if (!res) return;
    const list = Array.isArray(res) ? res : [res];
    setPendingFiles((prev) => Array.from(new Set([...prev, ...list])));
  };

  const sendPending = () => {
    if (!selectedTarget || pendingFiles.length === 0) return;
    const tgt = snap.file_targets.find((t) => t.Node.StableID === selectedTarget);
    const peerName = tgt?.Node.ComputedName || tgt?.Node.Name || selectedTarget;
    for (const file_path of pendingFiles) {
      api.runCommand("send_file", {
        stable_id: selectedTarget,
        peer_name: peerName,
        file_path,
      });
    }
    setPendingFiles([]);
  };

  const pickDriveFolder = async () => {
    const res = await open({ directory: true, multiple: false });
    if (typeof res === "string") {
      setDrivePath(res);
      if (!driveName.trim()) {
        const base = res.split(/[/\\]/).filter(Boolean).pop() ?? "";
        setDriveName(base.toLowerCase());
      }
    }
  };

  return (
    <div className="space-y-4">
      <PageHeader
        title={tr(lang, "文件与共享 (Taildrop / Taildrive)", "Files & Drive")}
        actions={
          subTab === "taildrop" ? (
            <Button onClick={() => api.openPath(config.taildrop_download_dir)}>
              {tr(lang, "打开下载目录", "Open Downloads")}
            </Button>
          ) : undefined
        }
      />

      <div className="flex gap-2">
        <Button
          size="sm"
          variant={subTab === "taildrop" ? "primary" : "default"}
          onClick={() => setSubTab("taildrop")}
        >
          Taildrop
        </Button>
        <Button
          size="sm"
          variant={subTab === "taildrive" ? "primary" : "default"}
          onClick={() => setSubTab("taildrive")}
        >
          Taildrive
        </Button>
      </div>

      {subTab === "taildrop" ? (
        <div className="space-y-4">
          <Card className="space-y-3">
            <div>
              <p className="text-sm font-semibold">
                {tr(lang, "发送文件到节点", "Send Files to Peer")}
              </p>
              <p className="text-xs text-[var(--muted)]">
                {tr(
                  lang,
                  "支持将文件直接拖拽到本窗口任意位置；通过 LocalAPI 发送，兼容 userspace-networking 模式。",
                  "Drag & drop files anywhere onto this window. Uses LocalAPI so it works in userspace-networking mode too.",
                )}
              </p>
            </div>

            {snap.file_targets.length === 0 ? (
              <p className="text-xs text-amber-400">
                {tr(
                  lang,
                  "当前暂无可接收 Taildrop 文件的在线节点（取决于 ACL 与文件共享设置）。",
                  "No peers are currently eligible to receive Taildrop files.",
                )}
              </p>
            ) : (
              <div className="flex flex-wrap items-center gap-2">
                <select
                  value={selectedTarget}
                  onChange={(e) => setTargetId(e.target.value)}
                  className="rounded-lg border border-[var(--border)] bg-[var(--bg)] px-3 py-1.5 text-sm text-[var(--text)]"
                >
                  {snap.file_targets.map((t) => (
                    <option key={t.Node.StableID} value={t.Node.StableID}>
                      {t.Node.ComputedName || t.Node.Name} ({t.Node.StableID})
                    </option>
                  ))}
                </select>
                <Button onClick={chooseFiles}>
                  {tr(lang, "选择文件...", "Choose Files...")}
                </Button>
              </div>
            )}

            {pendingFiles.length > 0 && (
              <div className="space-y-2 rounded-lg border border-[var(--border)] bg-[var(--bg)] p-3">
                {pendingFiles.map((f) => (
                  <div key={f} className="flex items-center justify-between gap-2 text-xs">
                    <span className="font-mono-code truncate">{f}</span>
                    <button
                      onClick={() =>
                        setPendingFiles((prev) => prev.filter((x) => x !== f))
                      }
                      className="cursor-pointer text-[var(--muted)] hover:text-rose-400"
                    >
                      ×
                    </button>
                  </div>
                ))}
                <div className="flex gap-2 pt-1">
                  <Button
                    variant="primary"
                    disabled={!selectedTarget}
                    onClick={sendPending}
                  >
                    {tr(lang, "立即发送", "Send Now")}
                  </Button>
                  <Button onClick={() => setPendingFiles([])}>
                    {tr(lang, "清空", "Clear")}
                  </Button>
                </div>
              </div>
            )}
          </Card>

          <Card className="space-y-2">
            <p className="text-sm font-semibold">
              {tr(lang, "待接收文件", "Incoming Waiting Files")}
            </p>
            {snap.waiting_files.length === 0 ? (
              <p className="text-xs text-[var(--muted)]">
                {tr(lang, "暂无待接收文件", "No waiting files")}
              </p>
            ) : (
              snap.waiting_files.map((wf) => (
                <div
                  key={wf.Name}
                  className="flex flex-wrap items-center justify-between gap-2 rounded-lg border border-[var(--border)] bg-[var(--bg)] px-3 py-2 text-xs"
                >
                  <div>
                    <span className="font-semibold">{wf.Name}</span>{" "}
                    <span className="text-[var(--muted)]">{formatBytes(wf.Size)}</span>
                  </div>
                  <div className="flex gap-2">
                    <Button
                      size="sm"
                      variant="primary"
                      onClick={() =>
                        api.runCommand("download_waiting_file", {
                          name: wf.Name,
                          dest_dir: config.taildrop_download_dir,
                          delete_after: true,
                        })
                      }
                    >
                      {tr(lang, "保存到下载目录", "Save")}
                    </Button>
                    <Button
                      size="sm"
                      variant="danger"
                      onClick={() => api.runCommand("delete_waiting_file", wf.Name)}
                    >
                      {tr(lang, "删除", "Delete")}
                    </Button>
                  </div>
                </div>
              ))
            )}
          </Card>

          <Card className="space-y-2">
            <p className="text-sm font-semibold">{tr(lang, "传输记录", "Transfers")}</p>
            {snap.transfers.length === 0 ? (
              <p className="text-xs text-[var(--muted)]">
                {tr(lang, "暂无记录", "No transfers yet")}
              </p>
            ) : (
              snap.transfers.map((item) => {
                const pct =
                  item.total_bytes > 0
                    ? Math.min(100, Math.round((item.bytes_done / item.total_bytes) * 100))
                    : 0;
                return (
                  <div
                    key={item.id}
                    className="flex flex-wrap items-center justify-between gap-2 text-xs"
                  >
                    <div className="flex items-center gap-2">
                      <span>{item.direction === "send" ? "↑" : "↓"}</span>
                      <span className="font-medium">{item.file_name}</span>
                      <span className="text-[var(--muted)]">({item.peer_name})</span>
                    </div>
                    {item.status.state === "done" && (
                      <Badge tone="success">{tr(lang, "完成", "Done")}</Badge>
                    )}
                    {item.status.state === "failed" && (
                      <Badge tone="danger">{item.status.error}</Badge>
                    )}
                    {item.status.state === "in_progress" && (
                      <div className="flex items-center gap-2">
                        <div className="h-2 w-28 overflow-hidden rounded-full bg-[var(--chip)]">
                          <div
                            className="h-full bg-blue-500 transition-all"
                            style={{ width: `${pct}%` }}
                          />
                        </div>
                        <span className="text-[var(--muted)]">{pct}%</span>
                      </div>
                    )}
                  </div>
                );
              })
            )}
          </Card>
        </div>
      ) : (
        <div className="space-y-4">
          <Card className="space-y-3">
            <div className="flex flex-wrap items-center justify-between gap-2">
              <p className="text-sm font-semibold">
                {tr(lang, "Taildrive 目录共享 (WebDAV)", "Taildrive Folder Sharing")}
              </p>
              <div className="flex items-center gap-1.5 text-xs">
                <span className="text-[var(--muted)]">WebDAV:</span>
                <CopyChip value="http://100.100.100.100:8080" onCopy={api.copyText} />
              </div>
            </div>

            {snap.drive_error && (
              <div className="rounded-lg border border-amber-500/40 bg-amber-500/10 p-3 text-xs text-amber-300">
                <p>
                  {tr(lang, "Taildrive 不可用 / 缺少 ACL 权限：", "Taildrive unavailable: ")}
                  {snap.drive_error}
                </p>
                <p className="mt-1 text-[var(--muted)]">
                  {tr(
                    lang,
                    '提示：需在控制面 ACL 的 nodeAttrs 中为本机添加 "drive:share" 与 "drive:access"。',
                    'Tip: Add "drive:share" and "drive:access" to nodeAttrs in your ACL policy.',
                  )}
                </p>
              </div>
            )}

            {snap.drive_shares.length === 0 ? (
              <p className="text-xs text-[var(--muted)]">
                {tr(lang, "暂无共享目录", "No shared folders")}
              </p>
            ) : (
              snap.drive_shares.map((sh) => (
                <div
                  key={sh.Name}
                  className="flex flex-wrap items-center justify-between gap-2 rounded-lg border border-[var(--border)] bg-[var(--bg)] px-3 py-2 text-xs"
                >
                  <div className="flex flex-wrap items-center gap-2">
                    <Badge tone="accent">{sh.Name}</Badge>
                    <span className="font-mono-code">{sh.Path}</span>
                    {sh.As && (
                      <span className="text-[var(--muted)]">as {sh.As}</span>
                    )}
                  </div>
                  <div className="flex gap-2">
                    <Button
                      size="sm"
                      onClick={() => setRenameTarget({ old: sh.Name, next: sh.Name })}
                    >
                      {tr(lang, "重命名", "Rename")}
                    </Button>
                    <Button
                      size="sm"
                      variant="danger"
                      onClick={() => api.runCommand("drive_remove_share", sh.Name)}
                    >
                      {tr(lang, "取消共享", "Unshare")}
                    </Button>
                  </div>
                </div>
              ))
            )}
          </Card>

          <Card className="space-y-3">
            <p className="text-sm font-semibold">
              {tr(lang, "新增共享目录", "Add Shared Folder")}
            </p>
            <div className="grid grid-cols-1 gap-2 sm:grid-cols-[110px_1fr] sm:items-center">
              <span className="text-xs text-[var(--muted)]">
                {tr(lang, "共享名称", "Share Name")}
              </span>
              <Input value={driveName} onChange={setDriveName} placeholder="docs" className="w-52" />
              <span className="text-xs text-[var(--muted)]">
                {tr(lang, "本地路径", "Folder Path")}
              </span>
              <div className="flex gap-2">
                <Input value={drivePath} onChange={setDrivePath} className="w-full max-w-md" />
                <Button onClick={pickDriveFolder}>{tr(lang, "浏览...", "Browse...")}</Button>
              </div>
            </div>
            <Button
              variant="primary"
              disabled={!driveName.trim() || !drivePath.trim()}
              onClick={() => {
                api.runCommand("drive_add_share", {
                  name: driveName.trim().toLowerCase(),
                  path: drivePath.trim(),
                });
                setDriveName("");
                setDrivePath("");
              }}
            >
              {tr(lang, "添加共享", "Share Folder")}
            </Button>
          </Card>
        </div>
      )}

      {renameTarget && (
        <Modal
          title={tr(lang, "重命名共享", "Rename Share")}
          onClose={() => setRenameTarget(null)}
        >
          <p className="mb-2 text-xs text-[var(--muted)]">{renameTarget.old} →</p>
          <Input
            value={renameTarget.next}
            onChange={(v) => setRenameTarget({ ...renameTarget, next: v })}
            className="mb-4 w-full"
          />
          <div className="flex justify-end gap-2">
            <Button onClick={() => setRenameTarget(null)}>
              {tr(lang, "取消", "Cancel")}
            </Button>
            <Button
              variant="primary"
              onClick={() => {
                api.runCommand("drive_rename_share", {
                  old_name: renameTarget.old,
                  new_name: renameTarget.next.trim().toLowerCase(),
                });
                setRenameTarget(null);
              }}
            >
              {tr(lang, "确定", "Rename")}
            </Button>
          </div>
        </Modal>
      )}
    </div>
  );
}
