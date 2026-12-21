# tailscale-rust-ui

**开源、跨平台（Windows + macOS）的 Tauri v2 桌面客户端，完整覆盖 Tailscale 官方 GUI、`tailscale` CLI、`tailscaled` LocalAPI 与私有 Headscale 的全部常用及高级能力。**

Open-source cross-platform **Tauri v2** (Rust + React + TypeScript + Tailwind CSS) desktop GUI for Tailscale & Headscale — zero dependency on native OS UI frameworks (`eframe`/`egui`/WinUI 3), with full LocalAPI parity for both Windows and macOS.

> 📖 完整能力范围、边界与架构分析见：[docs/TAILSCALE_WIN_GUI_ANALYSIS.md](docs/TAILSCALE_WIN_GUI_ANALYSIS.md)

---

## 跨平台 LocalAPI 传输层（`crates/ts-localapi`）

- **Windows**：自动探测受保护服务管道 `\\.\pipe\ProtectedPrefix\Administrators\Tailscale\tailscaled` 与用户态 Dev 管道 `\\.\pipe\tailscale-<SID>`，显式使用 `SECURITY_SQOS_PRESENT | SECURITY_IDENTIFICATION` 打开管道满足令牌校验。
- **macOS**：自动发现官方客户端 `sameuserproof` loopback TCP + HTTP Basic Auth（支持独立版 `/Library/Tailscale/ipnport` 与 App Store Group Containers），并兼容开源 `tailscaled` Unix Domain Socket（`/var/run/tailscaled.socket`、`/tmp/tailscaled.sock`）。
- **手动覆写**：支持 `--socket` 参数或在设置页输入 Named Pipe、Unix Socket 或 `tcp://127.0.0.1:<port>`。

## 全量能力覆盖

| 页面 | 功能范围 |
| :--- | :--- |
| **概览 (`Overview`)** | 连接/断开、状态徽章（Headscale / Userspace / Shields Up / 更新提醒）、本机 IPv4/IPv6/MagicDNS 一键复制、检测 `tailscaled` 的 `SOCKS5` / `HTTP Proxy`、收藏设备快捷栏、Serve/Drive 统计、常用开关（Accept Routes / DNS / Shields Up / 宣告出口 / `auto:any`） |
| **网络设备 (`Devices`)** | 筛选（全部 / 在线 / ★收藏 / Exit Node / 含标签）、搜索、`/pins` 收藏置顶、完整详情（Relay/Direct、流量、协议、Tags、AllowedIPs、NodeKey）、一键 `Ping`、`WhoIs`、端点历史、`SSH`、`RDP`、发送文件 |
| **出口节点 (`Exit Nodes`)** | `None` / **`auto:any`** / 暂停与恢复上次出口 / 手动 IP / 主动探测推荐（`POST /suggest-exit-node?probe=true`）/ `RouteCheck` / Allow LAN / 宣告本机出口 / 收藏置顶 / 隐藏 Mullvad |
| **服务与转发 (`Serve / Funnel`)** | 可视化管理 HTTP/HTTPS 代理、静态目录、文本、重定向与 TCP 转发（`ETag` / `If-Match` 安全写入）、Funnel 资格查询、Services、App Connector Routes、原始 JSON 编辑器 |
| **文件与共享 (`Files & Drive`)** | **Taildrop**（原生窗口拖拽发送、实时进度条、兼容 userspace-networking、自动/手动接收）+ **Taildrive**（共享目录增删改重命名、WebDAV 地址复制、ACL 提示） |
| **账号 / Headscale (`Accounts / HS`)** | 多 Profile 列表/新增/切换/删除、完整 `tailscale up` / Headscale 连接向导（`ControlURL` / `AuthKey` / `Hostname` / `Nickname` / `AdvertiseTags` / 宣告出口 / 自定义 Admin Console URL）、强制重认证、重载配置、断开控制面、加速密钥过期、Reset Auth、Logout |
| **设置与进程 (`Settings & Daemon`)** | 语言（中文/English）/ 深浅主题 / 关闭藏托盘 / 开机自启（Tauri plugin）、端点探测与覆写、本机 `tailscaled` 进程检测与便携 Dev 启动器、完整 `tailscale set`（含 `AppConnector`、`Peer Relay`、`AutoUpdate Check/Apply`、`Web Client`、`SSH`、`Posture`、`NotepadURLs`、`RemoteConfig`） |
| **诊断与工具 (`Diagnostics`)** | **网络检测**（Ping DISCO/TSMP/ICMP+Size、WhoIs、Netcheck、Portmap、RouteCheck、DERP Map）· **DNS 与证书**（纯 Rust RFC 1035 `/dns-query` 解码、DNS/OS DNS、IP 转发、TLS Cert 导出 `.crt`/`.key`/`.pem`）· **安全与策略**（Tailnet Lock 状态/日志/签名、SysPolicy 查看/重载、包过滤规则）· **指标与日志**（Prometheus User/Debug Metrics、实时 **LogTap**、组件调试日志、BugReport、IPN Bus 事件日志） |
| **系统托盘** | 6 态点阵图标、置顶收藏设备（`★`）、`auto:any` 自动出口、节点 IP 复制、Exit Node/Profile/偏好快捷切换、打开主界面与自定义控制台 |

---

## 下载发布版

前往 GitHub [Releases](../../releases) 下载对应平台安装包：
- **Windows (x64)**：`.exe`（NSIS）/ `.msi`
- **macOS (Apple Silicon `aarch64` & Intel `x86_64`)**：`.dmg`

## 本地开发与构建

```bash
pnpm install
pnpm tauri dev        # 开发模式
pnpm tauri build      # 打包发布版
```

## 测试与检查

```bash
pnpm build
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
```

> 安全说明：所有变更类 LocalAPI 接口仅在 `mock_pipe_tests.rs` 与 `mock_tcp_tests.rs` 的 Mock 服务端上验证；对本机运行的 `tailscaled` 仅执行只读检查。

## 许可证

MIT License
