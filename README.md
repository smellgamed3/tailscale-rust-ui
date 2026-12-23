# tailscale-rust-ui

**开源、跨平台（Windows + macOS）的 Tauri v2 桌面客户端，完整覆盖 Tailscale 官方 GUI、`tailscale` CLI、`tailscaled` LocalAPI 与私有 Headscale 的全部常用及高级能力。**

Open-source cross-platform **Tauri v2** (Rust + React + TypeScript + Tailwind CSS) desktop GUI for Tailscale & Headscale — zero dependency on native OS UI frameworks (`eframe`/`egui`/WinUI 3), with full LocalAPI parity for both Windows and macOS.

> 📖 完整能力范围、边界与架构分析见：[docs/TAILSCALE_WIN_GUI_ANALYSIS.md](docs/TAILSCALE_WIN_GUI_ANALYSIS.md)

---

## All-in-One 集成架构（内置开源 `tailscaled` + `tailscale` CLI）

从 `v0.4.0` 起，GitHub Releases 安装包已**直接编译并内嵌**最新开源版 `tailscale/tailscale`（`tailscaled` 守护进程 + `-tags=ts_include_cli` 单二进制集成 CLI）：
- **零依赖开箱即用**：用户只需下载并安装一个安装包，无需单独安装官方 Tailscale 或 Homebrew。
- **智能共存**：启动时优先自动连接系统中已有的 `tailscaled`（Windows 服务 / Dev 管道、macOS 官方 `sameuserproof` 或 Homebrew Unix Socket）；仅在未检测到运行中守护进程时自动启动内置 `tailscaled`（状态保存在应用配置目录 `tailscaled-state/`，日志在 `tailscaled.log`）。
- **可控生命周期**：在「设置与进程」页可查看内置引擎版本与 PID、手动启停/重启、配置 `--tun` / `--socks5-server` / `--outbound-http-proxy-listen` / `--no-logs-no-support`、开关自动启动与退出时停止。
- **自动集成 CLI**：未安装外部 `tailscale` CLI 时，自动以 `TS_BE_CLI=true <bundled tailscaled>` 调用 `netcheck`、`ssh` 等功能。

## 跨平台 LocalAPI 传输层（`crates/ts-localapi`）

- **Windows**：自动探测受保护服务管道 `\\.\pipe\ProtectedPrefix\Administrators\Tailscale\tailscaled` 与用户态 Dev 管道 `\\.\pipe\tailscale-<SID>`，显式使用 `SECURITY_SQOS_PRESENT | SECURITY_IDENTIFICATION` 打开管道满足令牌校验。
- **macOS**：自动发现官方客户端 `sameuserproof` loopback TCP + HTTP Basic Auth（独立版 `/Library/Tailscale/ipnport` 与 App Store Group Containers）、运行时进程 `--socket`（支持含空格路径）、Homebrew 与内置引擎 Unix Domain Socket。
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
| **设置与进程 (`Settings & Daemon`)** | 软件自动更新（检查/自动下载安装重启/间隔/镜像源/代理）、语言（中文/English）/ 深浅主题 / 关闭藏托盘 / 开机自启（Tauri plugin）、端点探测与覆写、本机 `tailscaled` 进程检测与便携 Dev 启动器、完整 `tailscale set`（含 `AppConnector`、`Peer Relay`、`AutoUpdate Check/Apply`、`Web Client`、`SSH`、`Posture`、`NotepadURLs`、`RemoteConfig`） |
| **诊断与工具 (`Diagnostics`)** | **网络检测**（Ping DISCO/TSMP/ICMP+Size、WhoIs、Netcheck、Portmap、RouteCheck、DERP Map）· **DNS 与证书**（纯 Rust RFC 1035 `/dns-query` 解码、DNS/OS DNS、IP 转发、TLS Cert 导出 `.crt`/`.key`/`.pem`）· **安全与策略**（Tailnet Lock 状态/日志/签名、SysPolicy 查看/重载、包过滤规则）· **指标与日志**（Prometheus User/Debug Metrics、实时 **LogTap**、组件调试日志、BugReport、IPN Bus 事件日志） |
| **系统托盘** | 6 态点阵图标、置顶收藏设备（`★`）、`auto:any` 自动出口、节点 IP 复制、Exit Node/Profile/偏好快捷切换、打开主界面与自定义控制台 |

---

## 自动更新（`tauri-plugin-updater` + 签名校验）

- **自动检测与升级**：Release 构建启动后 15 秒自动检查 GitHub Releases 的 `latest.json`，之后按设定间隔（默认 4 小时，可在「设置与进程」页切换 `1h / 4h / 12h / 24h`）后台检查。检测到新版后自动下载、显示进度与 5 秒可取消倒计时，并安全停止内置 `tailscaled` 后静默安装重启至最新版本。
- **签名校验**：所有官方安装包均通过 minisign 私钥签名（GitHub Secret: `TAURI_SIGNING_PRIVATE_KEY`），客户端使用内嵌在 `src-tauri/tauri.conf.json` 的 `pubkey` 强制校验。
- **自定义源与代理**：在「设置与进程 → 软件自动更新」中支持配置自定义更新源 URL（如加速镜像）与 HTTP/SOCKS 代理，也支持在系统托盘一键检查或更新。

## 下载发布版

前往 GitHub [Releases](../../releases) 下载对应平台 **All-in-One** 安装包（已内置最新开源版 `tailscaled` + `tailscale` CLI）：
- **Windows (x64)**：`.exe`（NSIS）/ `.msi`
- **macOS (Apple Silicon `aarch64` & Intel `x86_64`)**：`.dmg` / `.app.tar.gz`

> macOS 首次打开未公证的 `.app` 如遇 Gatekeeper 拦截，可在「隐私与安全性」中点击“仍要打开”，或执行 `xattr -cr "/Applications/Tailscale Rust UI.app"`。

## 本地开发与构建

```bash
pnpm install
pnpm tauri dev        # 纯 UI 开发模式（连接已有 tailscaled）
pnpm build            # 仅构建前端
```

构建 **All-in-One**（包含源码编译开源 `tailscaled`）安装包：

```powershell
# Windows (需要 Go)
.\scripts\build-tailscaled.ps1 -Version latest
pnpm tauri build --config src-tauri/tauri.bundle.conf.json
```

```bash
# macOS (需要 Go + Xcode Command Line Tools，支持双架构)
./scripts/build-tailscaled.sh --version latest --target all
pnpm tauri build --target aarch64-apple-darwin --config src-tauri/tauri.bundle.conf.json
pnpm tauri build --target x86_64-apple-darwin --config src-tauri/tauri.bundle.conf.json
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
