import { invoke } from "@tauri-apps/api/core";
import type { AppConfig, BackendSnapshot, HeadscaleProbeResult } from "./types";

export const api = {
  getSnapshot: () => invoke<BackendSnapshot>("get_snapshot"),
  getConfig: () => invoke<AppConfig>("get_config"),
  saveConfig: (config: AppConfig) => invoke<void>("save_config", { config }),
  runCommand: (type: string, payload?: unknown) =>
    invoke<void>("run_command", {
      cmd: payload === undefined ? { type } : { type, payload },
    }),
  copyText: (text: string) => invoke<void>("copy_text", { text }),
  openUrl: (url: string) => invoke<void>("open_url", { url }),
  openPath: (path: string) => invoke<void>("open_path", { path }),
  openAdminConsole: () => invoke<void>("open_admin_console"),
  launchSsh: (target: string) => invoke<void>("launch_ssh", { target }),
  launchRdp: (target: string) => invoke<void>("launch_rdp", { target }),
  launchDaemon: () => invoke<number>("launch_daemon"),
  getAutostart: () => invoke<boolean>("get_autostart"),
  setAutostart: (enabled: boolean) => invoke<void>("set_autostart", { enabled }),
  probeHeadscaleServer: (url: string) =>
    invoke<HeadscaleProbeResult>("probe_headscale_server", { url }),
};
