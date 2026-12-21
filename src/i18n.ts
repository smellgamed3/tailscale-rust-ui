import type { EndpointKind, Lang } from "./types";

export function tr(lang: Lang, zh: string, en: string): string {
  return lang === "zh_cn" ? zh : en;
}

export function stateLabel(lang: Lang, state: string): string {
  const map: Record<string, [string, string]> = {
    Running: ["已连接", "Connected"],
    Starting: ["正在连接", "Connecting"],
    Stopped: ["已断开", "Disconnected"],
    NeedsLogin: ["需要登录", "Needs Login"],
    NeedsMachineAuth: ["等待审批", "Needs Approval"],
    InUseOtherUser: ["被其他用户占用", "In Use by Other"],
    NoState: ["未就绪", "No State"],
  };
  const pair = map[state] ?? map.NoState;
  return tr(lang, pair[0], pair[1]);
}

export function endpointKindLabel(lang: Lang, kind?: EndpointKind | null): string {
  switch (kind) {
    case "Service":
      return tr(lang, "Windows 服务模式", "Windows Service");
    case "UserDev":
      return tr(lang, "用户态 / Dev 模式", "User / Dev Mode");
    case "MacOsSameUserProof":
      return tr(lang, "macOS (sameuserproof)", "macOS (sameuserproof)");
    case "UnixSocket":
      return "Unix Socket";
    case "Custom":
      return tr(lang, "自定义端点", "Custom Endpoint");
    default:
      return "-";
  }
}
