# Tailscale 官方 Windows GUI 能力范围、边界、用户需求分析与 Rust 开源平替设计

> 本文档面向开源替代项目 `tailscale-rust-ui`，基于 Tailscale 官方 Windows 客户端（`v1.106.x` 源码与本机实测环境）的深入剖析，明确官方 GUI 的能力边界、IPC 协议细节、Headscale 兼容差距及 Rust 平替版的架构方案。

---

## 一、官方 Tailscale Windows 架构剖析

Tailscale 在 Windows 上采用**前后端分离**的双进程架构：

1. **后端守护进程 `tailscaled.exe`（开源，BSD-3-Clause）**
   - 负责 WireGuard 隧道、MagicSock/NAT 穿透、DERP 中继、DNS/MagicDNS 接管、路由表配置、Taildrop PeerAPI 文件传输、控制面长连接以及 LocalAPI HTTP 服务。
   - 两种主要运行模式：
     - **标准 Windows Service 模式**：以 `SYSTEM` 权限运行，默认监听受管理员保护的命名管道：
       `\\.\pipe\ProtectedPrefix\Administrators\Tailscale\tailscaled`
       通常配合 WinTUN 内核网卡驱动提供全局三层网络。
     - **开发者 / 用户态模式（`--windows-mode=dev` / `--tun=userspace-networking`）**：以当前用户权限运行，默认监听用户专属 SID 命名管道：
       `\\.\pipe\tailscale-<SID>`
       在 `--tun=userspace-networking` 下不创建 WinTUN 网卡，通过 netstack 在用户态提供代理与 LocalAPI（如 Taildrop 依然经由 `tailscaled` 的 LocalAPI 代理发送，无需客户端直接访问 TUN）。

2. **官方前端 GUI `tailscale-ipn.exe`（闭源）**
   - 本质是 LocalAPI + IPN Bus 的 Windows 客户端外壳。
   - 现代版本（v1.106+）包含：
     - **系统托盘菜单**（Classic System Tray，动态展示连接状态、本机 IP、设备列表、Exit Node、账号切换与偏好设置）。
     - **WinUI 3 窗口化 Dashboard**（依赖 Windows App SDK，可通过 `TS_WINUI=0` 或 MDM 策略 `HideWindowedUI` 关闭）。
   - **闭源痛点**：代码不透明、绑定 Windows App SDK 体积与依赖较重、对私有 Headscale 控制面支持极弱（无 GUI 入口填写自定义 Control URL / AuthKey / 自定义 Admin Console URL），且默认假设以标准 Windows Service 模式运行。

3. **LocalAPI IPC 与 Windows 命名管道安全机制**
   - 官方通过 `safesocket` 包封装跨平台本地套接字，在 Windows 上使用 Named Pipe 承载 HTTP/1.1 协议。
   - **关键实测要求（Token Impersonation）**：
     - `tailscaled` 服务端会调用 `ImpersonateNamedPipeClient` 校验客户端用户令牌以执行权限控制（`PermitRead` / `PermitWrite` / SID 级策略）。
     - 客户端打开命名管道时**必须**显式指定安全 QoS 标志：
       `SECURITY_SQOS_PRESENT | SECURITY_IDENTIFICATION`（`0x00100000 | 0x00010000 = 0x00110000`）。
       若使用默认的 Anonymous 级别，LocalAPI 将直接返回 HTTP `401 Unauthorized`:
       `"authentication failed: Unable to impersonate using a named pipe until data has been read from that pipe."`
   - **防 DNS Rebinding 校验**：
     - 请求头必须使用 `Host: local-tailscaled.sock`（或其他合法本地 Host），且**不得**包含 `Origin` 或 `Referer` 头，否则返回 `403 Forbidden`。
   - **实时事件总线 `watch-ipn-bus`**：
     - 通过 `GET /localapi/v0/watch-ipn-bus?mask=<u64>` 返回 chunked NDJSON 事件流。
     - **v1.106+ 兼容注意**：旧位 `ObsoleteNotifyInitialNetMap (1 << 3)` 与 `ObsoleteNotifyRateLimit (1 << 8)` 已被移除，请求中携带会返回 `400 Bad Request`。推荐掩码：
       `NotifyInitialState (1<<1) | NotifyInitialPrefs (1<<2) | NotifyInitialHealthState (1<<7) | NotifyInitialSuggestedExitNode (1<<10) | NotifyInitialStatus (1<<14) | NotifyPeerChanges (1<<12) | NotifySuspendWhenBehind (1<<19)`，并对旧版 `tailscaled` 保留降级到 `(1<<1) | (1<<2)` 的能力。
   - **Go JSON 序列化细节**：
     - Go 的 nil slice / nil map 在 JSON 中编码为 `null`（如 `Files`、`Addrs`、`Health`、`CertDomains`、`Peer`），Rust 反序列化必须全面使用 `null` 安全默认值。
     - `PATCH /localapi/v0/prefs` 接收的 `MaskedPrefs` 是**扁平结构**（`Prefs` 字段与 `*Set` 布尔掩码位于同一 JSON 顶层，而非嵌套在 `"Prefs": {...}` 下）。

---

## 二、全面能力矩阵对比

| 能力域 | 具体功能 | 官方 Win GUI | 官方 CLI | LocalAPI 端点 | Headscale 兼容性 | `tailscale-rust-ui` |
| :--- | :--- | :---: | :---: | :--- | :---: | :---: |
| **连接与认证** | 连接 / 断开 (`WantRunning`) | ✅ | ✅ | `PATCH /prefs` | ✅ | ✅（主界面+托盘） |
| | 交互式登录 / `BrowseToURL` 跳转 | ✅ | ✅ | `POST /login-interactive` + IPN Bus | ✅ | ✅（自动弹窗/按钮+复制链接） |
| | 登出 (`Logout`) | ✅ | ✅ | `POST /logout` | ✅ | ✅（带二次确认） |
| | 节点密钥过期提醒 / 健康警告 | ✅ | ✅ | `Status.Health` / `Notify.Health` | ✅ | ✅ |
| **Headscale / 私有控制面** | GUI 直接输入 `ControlURL` | ❌（需 CLI/注册表） | ✅ (`--login-server`) | `POST /start` (`UpdatePrefs.ControlURL`) | 核心场景 | ✅（原生一等公民） |
| | GUI 直接使用 `AuthKey` 注册 | ❌ | ✅ (`--auth-key`) | `POST /start` (`AuthKey`) | 核心场景 | ✅ |
| | 自定义 Admin Console URL | ❌（固定跳转 Tailscale） | N/A | 客户端配置 | 核心场景 | ✅（按 ControlURL 映射） |
| | 自定义主机名 (`Hostname`) | ❌ | ✅ (`--hostname`) | `UpdatePrefs.Hostname` / `PATCH /prefs` | ✅ | ✅ |
| **多账号 / Profiles** | 列表与快速切换 Profile | ✅ | ✅ (`switch`) | `GET /profiles/`, `POST /profiles/<id>` | ✅ | ✅（主界面+托盘） |
| | 新增空 Profile 并独立登录 | ✅ | ✅ | `PUT /profiles/` + `POST /start` | ✅ | ✅（支持同时保留官方与 Headscale） |
| | 删除 Profile | ✅ | ✅ | `DELETE /profiles/<id>` | ✅ | ✅（带二次确认） |
| **设备与节点** | 本机信息（Tailscale IPv4/IPv6、DNSName、NodeKey、OS、Relay） | ✅ | ✅ | `GET /status` | ✅ | ✅（一键复制） |
| | 节点列表（搜索、按在线/OS/标签筛选、排序） | ✅（WinUI 3） | ✅ | `GET /status` | ✅ | ✅ |
| | 节点详情（直连/DERP、Endpoints、Rx/Tx、LastSeen、LastHandshake、AllowedIPs、Tags） | ✅（部分） | ✅ (`--json`) | `GET /status` | ✅ | ✅（完整详情抽屉/面板） |
| | 一键 Ping 节点 (`disco` / `tsmp` / `icmp`) | ❌ | ✅ (`ping`) | `POST /ping?ip=&type=` | ✅ | ✅（节点卡片+诊断页） |
| **Exit Node** | 列出可选 Exit Node 并切换/关闭 | ✅ | ✅ | `PATCH /prefs` (`ExitNodeID` / `ExitNodeIP`) | ✅ | ✅（主界面+托盘） |
| | Allow LAN Access（局域网访问） | ✅ | ✅ | `PATCH /prefs` (`ExitNodeAllowLANAccess`) | ✅ | ✅ |
| | 自动推荐 Exit Node (`suggest`) | ✅（新版） | ✅ | `GET /suggest-exit-node` | 部分（依版本） | ✅ |
| | 宣告本机作为 Exit Node (`0.0.0.0/0`, `::/0`) | ✅ | ✅ | `PATCH /prefs` (`AdvertiseRoutes`) | ✅（需控制台批准） | ✅ |
| | Mullvad 商业出口节点 | ✅ | ✅ | `Status.Peer` (`Mullvad`) | ❌（SaaS 专属） | 显示兼容，不强依赖 |
| **路由 / DNS / 偏好** | Accept Routes (`RouteAll`) | ✅ | ✅ | `PATCH /prefs` (`RouteAll`) | ✅ | ✅ |
| | Accept DNS / MagicDNS (`CorpDNS`) | ✅ | ✅ | `PATCH /prefs` (`CorpDNS`) | ✅ | ✅ |
| | Shields Up（屏蔽入站） | ✅ | ✅ | `PATCH /prefs` (`ShieldsUp`) | ✅ | ✅ |
| | Unattended / Server Mode (`ForceDaemon`) | ✅（Service 模式） | ✅ | `PATCH /prefs` (`ForceDaemon`) | ✅ | ✅（非 Service 模式提示说明） |
| | Advertise Routes（子网路由） | ❌（主要 CLI） | ✅ | `PATCH /prefs` (`AdvertiseRoutes`) | ✅ | ✅ |
| | Run Web Client / SSH / PostureChecking / AutoUpdate Check | 部分 | ✅ | `PATCH /prefs` | 部分 | ✅（高级偏好设置） |
| **Taildrop 文件传输** | 列出可接收目标节点 | ✅ | ✅ (`file cp`) | `GET /file-targets` | ✅（依 ACL/策略） | ✅ |
| | 发送文件（支持拖拽 + 进度条） | ✅（右键菜单/拖拽） | ✅ | `PUT /file-put/<stableID>/<name>` | ✅ | ✅（全局拖拽，兼容 userspace 模式） |
| | 查看待接收文件、保存下载、删除 | ✅（自动落盘） | ✅ (`file get`) | `GET/DELETE /files/` | ✅ | ✅（手动/自动接收目录配置） |
| **诊断与排障** | DERP Map 查看（含私有嵌入式 DERP） | ❌ | ✅ (`netcheck`) | `GET /derpmap` | ✅ | ✅ |
| | DNS 配置查看 | ❌ | ✅ (`dns status`) | `GET /dns-config` | ✅ | ✅ |
| | IP 转发检查警告 | ❌ | ✅ | `GET /check-ip-forwarding` | ✅ | ✅ |
| | 生成 BugReport ID | ✅ | ✅ (`bugreport`) | `POST /bugreport` | ⚠️（可能上报官方） | ✅（明确提示隐私行为） |
| | 实时 IPN Bus 事件日志查看 | ❌ | ❌ | `watch-ipn-bus` | ✅ | ✅（便于排查 Headscale 问题） |
| **Windows 集成** | 系统托盘图标（多状态变色）与动态菜单 | ✅ | ❌ | N/A | ✅ | ✅ |
| | 关闭窗口隐藏到托盘 / 最小化启动 | ✅ | N/A | N/A | ✅ | ✅ |
| | 开机自启 (`HKCU\...\Run`) | ✅ | N/A | N/A | ✅ | ✅ |
| | 单实例互斥（避免多开托盘） | ✅ | N/A | N/A | ✅ | ✅ |
| | 双管道自动探测（Service + Dev 模式） | ❌（绑定 Service） | 部分（需环境变量） | Named Pipe | 核心场景 | ✅（支持手动覆写） |
| | 中英双语界面 & 深浅色主题 | 系统跟随 | 英文 | N/A | ✅ | ✅ |

---

## 三、能力边界划分

明确边界是避免“做大做重”和“越权做错”的关键：

1. **GUI 层 vs `tailscaled` 守护进程层**
   - GUI **不负责** WireGuard 加解密、TUN 网卡创建、系统路由表/NRPT DNS 修改或用户态代理转发——这些全部由本机已有的 `tailscaled.exe` 承担。
   - 这样既保持了开源 GUI 的轻量安全（无需管理员权限即可控制 `--windows-mode=dev` 守护进程），也确保了与官方/自编译 `tailscaled` 100% 协议兼容。

2. **GUI 层 vs 控制面（Headscale / Tailscale SaaS）**
   - 节点审批（Machine Auth）、Exit Node / Subnet Route 批准、ACL 策略、MagicDNS 后缀与用户管理属于控制面职责。
   - 本项目只调用客户端 LocalAPI，并在“打开控制台”时支持跳转到用户自定义的 Headscale Web UI（如 Headplane 或自建管理页）。

3. **标准 Windows Service 模式 vs `--windows-mode=dev` / `userspace-networking` 模式**
   - 在 `--tun=userspace-networking` 下，`Status.TUN == false`，操作系统不会直接路由 `100.64.0.0/10`。GUI 会清晰标识当前处于 **Userspace 模式**，并避免误导用户以为可直接系统级访问。
   - `ForceDaemon`（无人值守/Server 模式）仅在 Windows Service 模式下具有跨注销保持连接的语义；在 dev 模式下仍可展示状态并提示其边界。
   - Taildrop 使用 LocalAPI `/file-put` 和 `/files/` 接口而非直连 PeerAPI，因此在 userspace 模式下同样可用。

4. **Headscale 与官方 SaaS 的差异**
   - Headscale 默认不支持 Tailscale SaaS 独有的 Mullvad 商业出口节点、Tailnet Lock SaaS 控制台、官方自动更新服务或 Tailscale Funnel 托管域名。GUI 对这些字段做优雅降级与可选显示，不报错、不阻塞核心流程。
   - 私有 Headscale 常使用嵌入式 DERP（如本机实测的 `Region 999: local13`），诊断页面会完整展示自定义 DERP 节点与 STUN/DERP 端口。

5. **安全与隐私边界**
   - 所有 IPC 均通过 Windows 受保护命名管道或当前用户专属 SID 命名管道进行，并使用 `SECURITY_IDENTIFICATION` 令牌模拟级别，杜绝 DNS rebinding 或跨用户劫持。
   - 不主动向 `log.tailscale.com` 发送任何遥测数据；`bugreport` 仅在用户主动点击时调用并附带说明。
   - 敏感操作（登出、删除 Profile、切换 ControlURL）均设有明确提示/二次确认。

---

## 四、目标用户画像与核心需求

| 用户画像 | 典型痛点 | 本项目核心价值 |
| :--- | :--- | :--- |
| **私有 Headscale 自托管用户** | 官方 GUI 无 ControlURL / AuthKey 配置入口；托盘“Admin Console”永远跳到 Tailscale 官网；每次重连要开命令行 | 原生 Headscale 连接向导、AuthKey 支持、按 ControlURL 映射管理后台 URL、嵌入式 DERP 可视化 |
| **开发者 / Userspace Networking 用户** | 在无管理员权限或不想装 WinTUN 的环境下运行 `tailscaled --windows-mode=dev --tun=userspace-networking`，官方 GUI 完全无法连接该管道 | 自动探测 Service 管道与 `\\.\pipe\tailscale-<SID>` 用户态管道，并清晰展示模式状态 |
| **重视开源与轻量化的 Windows 用户** | 官方 GUI 闭源且依赖庞大的 WinAppSDK/WinUI 3；在精简版/LTSC/旧 Win10 上兼容性差 | 单一静态 Rust 可执行文件、纯开源 MIT 协议、无 WebView2/WinAppSDK 依赖、极低内存占用 |
| **多 Tailnet 切换用户** | 同时使用公司官方 Tailscale 与家庭私有 Headscale，频繁切换易混淆 | 一键新增/切换/删除 Profile，托盘菜单实时区分当前控制面域名与账号 |

---

## 五、Rust 技术架构设计

```
d:\code\tailscale-rust-ui\
├── Cargo.toml                  # Workspace 根配置
├── docs\
│   └── TAILSCALE_WIN_GUI_ANALYSIS.md
├── crates\
│   ├── ts-localapi\            # 纯异步 Windows LocalAPI 客户端库（可复用）
│   │   ├── src\
│   │   │   ├── lib.rs
│   │   │   ├── error.rs        # thiserror 错误类型
│   │   │   ├── pipe.rs         # SID 查询、双管道探测、SQOS 命名管道连接
│   │   │   ├── types.rs        # Null 安全的完整 Go 结构体与扁平 MaskedPrefs
│   │   │   └── client.rs       # Hyper HTTP/1.1 请求与 watch-ipn-bus 流式订阅
│   │   └── tests\
│   │       ├── mock_pipe_tests.rs  # Mock Windows 命名管道全接口测试（含写操作）
│   │       └── live_readonly_tests.rs # 本机真实 tailscaled 只读集成测试
│   └── ts-gui\                 # Windows 原生 GUI + 系统托盘程序
│       └── src\
│           ├── main.rs         # 单实例互斥、clap 参数、tracing 日志、eframe 启动
│           ├── config.rs       # %APPDATA% 配置持久化与开机自启注册表
│           ├── i18n.rs         # 中英双语文案
│           ├── icons.rs        # 程序化 3x3 点阵多状态 RGBA 图标
│           ├── backend.rs      # Tokio 后台状态机与指令调度
│           ├── tray.rs         # tray-icon + muda 原生动态托盘菜单
│           └── ui\
│               ├── mod.rs      # 侧边栏、全局拖拽 Taildrop、Toast、关闭藏托盘
│               ├── theme.rs    # 微软雅黑/SegoeUI/CascadiaMono 字体与深浅主题组件
│               ├── overview.rs
│               ├── devices.rs
│               ├── exit_nodes.rs
│               ├── taildrop.rs
│               ├── accounts.rs
│               ├── settings.rs
│               └── diagnostics.rs
```

### 关键架构决策
1. **UI 框架选择 `eframe`/`egui` + `glow`**：
   - 无 WebView2/WinAppSDK 外部运行时依赖，直接调用 OpenGL 渲染，启动快、体积小、跨 Win10/Win11/Server 表现一致。
   - 内建 Windows 系统字体加载（`msyh.ttc` + `segoeui.ttf` + `CascadiaMono.ttf`），确保中文与等宽 IP/Key 显示清晰锐利。
2. **托盘采用 `tray-icon` + `muda`**：
   - 主 UI 线程创建与更新 `TrayIcon`，后台线程监听 `TrayIconEvent` / `MenuEvent` 并通过 `egui::Context::request_repaint()` 驱动状态同步与窗口唤起。
   - 对托盘状态生成轻量指纹（fingerprint），仅在状态变化时重建菜单，避免闪烁与 CPU 浪费。
3. **Headscale 连接流程安全可控**：
   - 当用户在 Headscale 向导中输入新 `ControlURL` 与可选 `AuthKey` 并点击连接时：
     1. 若勾选“新建独立 Profile”，先调用 `PUT /localapi/v0/profiles/`；
     2. 构造 `StartOptions { update_prefs: Some(Prefs { control_url, want_running: true, ... }), auth_key }` 调用 `POST /localapi/v0/start`；
     3. 若未填写 `AuthKey`，立即触发 `POST /localapi/v0/login-interactive`，通过 `watch-ipn-bus` 捕获 `BrowseToURL` 并引导用户打开浏览器完成节点授权。
4. **测试策略**：
   - 所有**写操作**（`PATCH /prefs`、`POST /start`、`login-interactive`、`logout`、`profiles` 增删改、`file-put`、`files` 删除）均在 `mock_pipe_tests.rs` 中通过真实 Windows Named Pipe Mock Server 完整验证 JSON 契约与字节流行为。
   - 对本机正在运行的 `tailscaled`（连接私有 Headscale）**仅执行只读验证**，绝不破坏用户的线上连接状态。

---

## 六、v0.2 全量 CLI / LocalAPI 纳管扩展记录

在首版基础上，项目对照本机 `tailscale.exe`（v1.106.7）、`tailscaled.exe` 与 Go 源码树全部 `localapi.Register` 端点完成全面盘点与补齐，已将以下能力全部纳入 GUI 管理范围：

- **收藏夹 / Pins（对齐 WinUI 3 官方 GUI）**：`GET/POST /localapi/v0/pins`（置顶设备与出口节点，同步到托盘菜单与概览页）。
- **Exit Node 全能力**：新增 `AutoExitNode (auto:any)`、按 IP 指定 `ExitNodeIP`、暂停/恢复上次出口（`set-use-exit-node-enabled`）、主动探测推荐（`POST /suggest-exit-node?probe=true`）、`POST /routecheck` 可达性报告、收藏/Mullvad 筛选。
- **Serve / Funnel / Services / App Connectors**：`GET/POST /localapi/v0/serve-config`（ETag / `If-Match` 并发保护）、`POST /query-feature?feature=funnel`、`GET /services`、`GET /appc-route-info`，提供可视化规则构建器与原始 JSON 编辑器。
- **Taildrive 目录共享**：`GET/PUT/POST/DELETE /localapi/v0/drive/shares`（支持重命名、目录选择器，ACL 缺失 `drive:share` 时优雅提示）。
- **完整 `tailscale up` / `set` 与会话维护**：新增 `AdvertiseTags`、`ProfileName`、`AppConnector`、`AutoUpdate.Apply`、`RelayServerPort` / `RelayServerStaticEndpoints`、`RemoteConfig`（二次危险确认）、`NotepadURLs`、`reset-auth`、`set-expiry-sooner`、`disconnect-control`、`reload-config`。
- **深度诊断与安全策略**：纯 Rust RFC 1035 `/dns-query` 线格式解析、`/dns-osconfig`、`/whois`、`/cert-domains` / `/cert-status/` / `/cert/`（导出 `.crt`/`.key`/`.pem`）、`/tka/status` / `/tka/log` / `/tka/sign`、`/policy/` 查询与重载、`/usermetrics` / `/metrics` 过滤导出、`/debug-portmap`、`/debug-packet-filter-rules`、`/debug-peer-endpoint-changes`、`/component-debug-logging`、实时 `/logtap` 流、`tailscale netcheck --format=json`、快捷 `SSH` / `RDP` 启动。
- **本机 `tailscaled` 进程检测与便携 Dev 启动器**：展示当前运行中 `tailscaled.exe` PID/参数及 `SOCKS5`/`HTTP Proxy` 地址，支持在 GUI 内配置参数并复制命令或直接拉起 dev 模式守护进程。

---

## 七、v0.3 Tauri v2 跨平台架构重构（Windows + macOS）

为彻底去除对桌面原生 UI 框架库（`eframe`/`egui`/`glutin`/`glow`）的依赖并支持 macOS 双平台发布，项目已重构为 **Tauri v2** 架构：

- **传输层跨平台化**：`crates/ts-localapi/src/transport.rs` 统一封装 Windows Named Pipe（`SECURITY_IDENTIFICATION` QoS）、macOS 官方 `sameuserproof` loopback TCP + HTTP Basic Auth，以及 Unix Domain Socket。
- **前端层**：React 19 + TypeScript + Vite + Tailwind CSS v4（gzip 产物体积约 98 KB），完整迁移全部 8 大管理视图、全局原生拖拽 Taildrop、中英双语与深/浅/跟随系统主题。
- **壳层与系统集成**：Tauri v2 原生托盘（`TrayIconBuilder` + 动态菜单）、`tauri-plugin-single-instance`、`tauri-plugin-autostart`、`tauri-plugin-dialog`、`tauri-plugin-opener`。
- **CI/CD 双平台发布**：通过 GitHub Actions 在 `windows-latest`（x64 NSIS/MSI）与 `macos-latest`（`aarch64-apple-darwin` & `x86_64-apple-darwin` DMG）自动完成测试、Lint 与 Release 打包发布。
