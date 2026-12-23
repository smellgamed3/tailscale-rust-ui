//! Native cross-platform system tray icon & dynamic context menu using Tauri v2.

use std::collections::HashMap;
use std::sync::Mutex;

use tauri::menu::{CheckMenuItemBuilder, MenuBuilder, MenuItemBuilder, SubmenuBuilder};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Manager};
use tauri_plugin_opener::OpenerExt;
use ts_localapi::{IpnState, MaskedPrefs};

use crate::backend::{BackendCommand, BackendHandle, BackendSnapshot, ToastKind};
use crate::config::Lang;
use crate::icons::{IconState, make_tray_image};

#[derive(Debug, Clone)]
pub enum TrayAction {
    ShowWindow,
    ToggleConnect,
    CopyText(String),
    SetExitNode(String),
    SetAutoExitNode(bool),
    ClearExitNode,
    SetAllowLanAccess(bool),
    SetAdvertiseExitNode(bool),
    SuggestExitNode,
    SwitchProfile(String),
    ToggleRouteAll(bool),
    ToggleCorpDns(bool),
    ToggleShieldsUp(bool),
    ToggleForceDaemon(bool),
    OpenAdminConsole,
    CheckAppUpdate,
    InstallAppUpdate,
    Quit,
}

pub const TRAY_ID: &str = "ts-main-tray";

#[derive(Default)]
pub struct TrayState {
    inner: Mutex<TrayInner>,
}

#[derive(Default)]
struct TrayInner {
    actions: HashMap<String, TrayAction>,
    last_fingerprint: String,
    last_icon_state: Option<IconState>,
}

pub fn show_main_window(app: &AppHandle) {
    if let Some(win) = app.get_webview_window("main") {
        let _ = win.show();
        let _ = win.unminimize();
        let _ = win.set_focus();
    }
}

pub fn setup_tray(app: &AppHandle) -> tauri::Result<()> {
    let menu = MenuBuilder::new(app)
        .text("show", "Open Dashboard")
        .separator()
        .text("quit", "Quit")
        .build()?;

    TrayIconBuilder::with_id(TRAY_ID)
        .icon(make_tray_image(IconState::Offline))
        .tooltip("Tailscale Rust UI")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                show_main_window(tray.app_handle());
            }
        })
        .on_menu_event(|app, event| {
            let id = event.id().0.as_str();
            let handle = app.state::<BackendHandle>();
            let act = handle
                .tray_state
                .inner
                .lock()
                .unwrap()
                .actions
                .get(id)
                .cloned();
            let Some(action) = act else {
                if id == "show" {
                    show_main_window(app);
                } else if id == "quit" {
                    handle.shutdown_managed_daemon();
                    app.exit(0);
                }
                return;
            };

            let snap = handle.read();
            match action {
                TrayAction::ShowWindow => show_main_window(app),
                TrayAction::ToggleConnect => {
                    let want = snap.prefs.as_ref().is_some_and(|p| p.want_running);
                    if want || snap.ipn_state_enum() == IpnState::Running {
                        handle.send(BackendCommand::Disconnect);
                    } else {
                        handle.send(BackendCommand::Connect);
                    }
                }
                TrayAction::CopyText(text) => {
                    if let Ok(mut cb) = arboard::Clipboard::new() {
                        let _ = cb.set_text(text.clone());
                    }
                    handle.send(BackendCommand::NotifyToast {
                        kind: ToastKind::Success,
                        text: format!("Copied: {text}"),
                    });
                }
                TrayAction::SetExitNode(id) => handle.send(BackendCommand::SetExitNode(id)),
                TrayAction::SetAutoExitNode(v) => handle.send(BackendCommand::SetAutoExitNode(v)),
                TrayAction::ClearExitNode => handle.send(BackendCommand::ClearExitNode),
                TrayAction::SetAllowLanAccess(v) => handle.send(BackendCommand::SetAllowLanAccess(v)),
                TrayAction::SetAdvertiseExitNode(v) => {
                    handle.send(BackendCommand::SetAdvertiseExitNode(v))
                }
                TrayAction::SuggestExitNode => handle.send(BackendCommand::SuggestExitNode),
                TrayAction::SwitchProfile(id) => handle.send(BackendCommand::SwitchProfile(id)),
                TrayAction::ToggleRouteAll(v) => {
                    handle.send(BackendCommand::PatchPrefs(MaskedPrefs::route_all(v)))
                }
                TrayAction::ToggleCorpDns(v) => {
                    handle.send(BackendCommand::PatchPrefs(MaskedPrefs::corp_dns(v)))
                }
                TrayAction::ToggleShieldsUp(v) => {
                    handle.send(BackendCommand::PatchPrefs(MaskedPrefs::shields_up(v)))
                }
                TrayAction::ToggleForceDaemon(v) => {
                    handle.send(BackendCommand::PatchPrefs(MaskedPrefs::force_daemon(v)))
                }
                TrayAction::OpenAdminConsole => {
                    let url = handle
                        .config
                        .read()
                        .unwrap()
                        .resolve_admin_console_url(snap.current_control_url());
                    let _ = app.opener().open_url(url, None::<&str>);
                }
                TrayAction::CheckAppUpdate => {
                    handle.send(BackendCommand::CheckAppUpdate {
                        manual: true,
                        auto_install: false,
                    });
                }
                TrayAction::InstallAppUpdate => {
                    handle.send(BackendCommand::InstallAppUpdate);
                }
                TrayAction::Quit => {
                    handle.shutdown_managed_daemon();
                    app.exit(0);
                }
            }
        })
        .build(app)?;

    Ok(())
}

impl TrayState {
    pub fn sync(&self, app: &AppHandle, snap: &BackendSnapshot, lang: Lang) {
        let Some(tray) = app.tray_by_id(TRAY_ID) else {
            return;
        };

        let icon_state = snap.icon_state();
        let fp = build_fingerprint(snap, lang);

        let (need_icon, need_menu) = {
            let mut inner = self.inner.lock().unwrap();
            let ni = inner.last_icon_state != Some(icon_state);
            let nm = inner.last_fingerprint != fp;
            if ni {
                inner.last_icon_state = Some(icon_state);
            }
            if nm {
                inner.last_fingerprint = fp;
            }
            (ni, nm)
        };

        if need_icon {
            let _ = tray.set_icon(Some(make_tray_image(icon_state)));
        }
        if !need_menu {
            return;
        }

        let tooltip = if !snap.connected_to_daemon {
            format!(
                "Tailscale Rust UI - {}",
                lang.pick("未连接到 tailscaled", "Daemon Offline")
            )
        } else {
            let st_label = lang.state_label(snap.ipn_state_enum());
            let ip = snap.self_ipv4().unwrap_or("-");
            format!("Tailscale Rust UI - {st_label} ({ip})")
        };
        let _ = tray.set_tooltip(Some(tooltip));

        if let Ok((menu, actions)) = build_menu(app, snap, lang) {
            self.inner.lock().unwrap().actions = actions;
            let _ = tray.set_menu(Some(menu));
        }
    }
}

fn build_fingerprint(snap: &BackendSnapshot, lang: Lang) -> String {
    let mut parts = vec![
        format!("{lang:?}"),
        format!("{}", snap.connected_to_daemon),
        snap.ipn_state.clone(),
        snap.self_ipv4().unwrap_or("").to_string(),
        snap.current_control_url().to_string(),
    ];
    if let Some(p) = &snap.prefs {
        parts.push(format!(
            "{}{}{}{}{}{}|{}|{}|{}",
            p.want_running as u8,
            p.route_all as u8,
            p.corp_dns as u8,
            p.shields_up as u8,
            p.force_daemon as u8,
            p.exit_node_allow_lan_access as u8,
            p.exit_node_id,
            p.auto_exit_node,
            p.is_advertising_exit_node() as u8
        ));
    }
    let pin_ids: Vec<_> = snap.pins.devices.iter().map(|d| d.id.as_str()).collect();
    parts.push(format!("pins:{}", pin_ids.join(",")));
    parts.push(format!("serve:{}", snap.serve_config.rule_count()));
    if let Some(st) = &snap.status {
        let mut peers: Vec<_> = st
            .peer
            .values()
            .map(|p| format!("{}:{}:{}", p.id, p.online as u8, p.exit_node_option as u8))
            .collect();
        peers.sort();
        parts.push(peers.join(","));
    }
    let profs: Vec<_> = snap.profiles.iter().map(|p| p.id.clone()).collect();
    parts.push(profs.join(","));
    if let Some(cp) = &snap.current_profile {
        parts.push(cp.id.clone());
    }
    parts.push(format!(
        "upd:{:?}:{}:{}",
        snap.app_update.phase,
        snap.app_update.latest_version.as_deref().unwrap_or(""),
        crate::updater::progress_bucket(
            snap.app_update.downloaded_bytes,
            snap.app_update.total_bytes
        )
    ));
    parts.join("|")
}

fn build_menu(
    app: &AppHandle,
    snap: &BackendSnapshot,
    lang: Lang,
) -> tauri::Result<(tauri::menu::Menu<tauri::Wry>, HashMap<String, TrayAction>)> {
    let mut actions = HashMap::new();
    let mut root = MenuBuilder::new(app);

    let header_txt = if !snap.connected_to_daemon {
        lang.pick("未连接到 tailscaled", "Disconnected from tailscaled")
            .to_string()
    } else {
        let st = lang.state_label(snap.ipn_state_enum());
        let tailnet = snap
            .status
            .as_ref()
            .and_then(|s| s.current_tailnet.as_ref())
            .map(|t| t.name.as_str())
            .filter(|s| !s.is_empty())
            .unwrap_or("Tailscale");
        format!("{st} · {tailnet}")
    };
    let header = MenuItemBuilder::with_id("hdr", header_txt)
        .enabled(false)
        .build(app)?;
    root = root.item(&header);

    if snap.connected_to_daemon {
        let want = snap.prefs.as_ref().is_some_and(|p| p.want_running);
        let toggle_lbl = if want || snap.ipn_state_enum() == IpnState::Running {
            lang.pick("断开连接", "Disconnect")
        } else {
            lang.pick("连接 Tailscale", "Connect")
        };
        let toggle = MenuItemBuilder::with_id("toggle_conn", toggle_lbl).build(app)?;
        actions.insert("toggle_conn".into(), TrayAction::ToggleConnect);
        root = root.item(&toggle);

        if let Some(ip) = snap.self_ipv4() {
            let copy_self = MenuItemBuilder::with_id(
                "copy_self_ip",
                format!("{}: {ip}", lang.pick("复制本机 IP", "Copy My IP")),
            )
            .build(app)?;
            actions.insert("copy_self_ip".into(), TrayAction::CopyText(ip.to_string()));
            root = root.item(&copy_self);
        }
    }

    root = root.separator();

    // Devices submenu
    let mut dev_sub = SubmenuBuilder::new(app, lang.pick("网络设备", "Network Devices"));
    if let Some(st) = &snap.status {
        let mut peers: Vec<_> = st.peer.values().collect();
        peers.sort_by(|a, b| {
            let ap = snap.pins.has_device(&a.id);
            let bp = snap.pins.has_device(&b.id);
            bp.cmp(&ap)
                .then_with(|| b.online.cmp(&a.online))
                .then_with(|| a.display_name().cmp(b.display_name()))
        });
        if peers.is_empty() {
            let empty = MenuItemBuilder::with_id("dev_empty", lang.pick("暂无节点", "No devices"))
                .enabled(false)
                .build(app)?;
            dev_sub = dev_sub.item(&empty);
        } else {
            for (i, p) in peers.into_iter().take(25).enumerate() {
                let star = if snap.pins.has_device(&p.id) {
                    "★ "
                } else {
                    ""
                };
                let dot = if p.online { "●" } else { "○" };
                let ip = p.ipv4().unwrap_or("-");
                let id = format!("dev_{i}");
                let item =
                    MenuItemBuilder::with_id(&id, format!("{star}{dot} {} ({ip})", p.display_name()))
                        .build(app)?;
                if let Some(ipv4) = p.ipv4() {
                    actions.insert(id, TrayAction::CopyText(ipv4.to_string()));
                }
                dev_sub = dev_sub.item(&item);
            }
        }
    }
    root = root.item(&dev_sub.build()?);

    // Exit Node submenu
    let mut exit_sub = SubmenuBuilder::new(app, lang.pick("出口节点", "Exit Node"));
    let cur_exit = snap
        .prefs
        .as_ref()
        .map(|p| p.exit_node_id.as_str())
        .unwrap_or("");
    let auto_exit = snap
        .prefs
        .as_ref()
        .is_some_and(|p| !p.auto_exit_node.is_empty());

    let none_item = CheckMenuItemBuilder::with_id("exit_none", lang.pick("不使用", "None"))
        .checked(cur_exit.is_empty() && !auto_exit)
        .build(app)?;
    actions.insert("exit_none".into(), TrayAction::ClearExitNode);
    exit_sub = exit_sub.item(&none_item);

    let auto_item = CheckMenuItemBuilder::with_id(
        "exit_auto",
        lang.pick("自动选择最佳 (auto:any)", "Auto (auto:any)"),
    )
    .enabled(snap.connected_to_daemon)
    .checked(auto_exit)
    .build(app)?;
    actions.insert("exit_auto".into(), TrayAction::SetAutoExitNode(!auto_exit));
    exit_sub = exit_sub.item(&auto_item);

    if let Some(st) = &snap.status {
        let mut exit_peers: Vec<_> = st.peer.values().filter(|p| p.exit_node_option).collect();
        exit_peers.sort_by(|a, b| {
            b.online
                .cmp(&a.online)
                .then_with(|| a.display_name().cmp(b.display_name()))
        });
        if !exit_peers.is_empty() {
            exit_sub = exit_sub.separator();
            for (i, p) in exit_peers.into_iter().take(20).enumerate() {
                let checked = cur_exit == p.id || p.exit_node;
                let dot = if p.online { "●" } else { "○" };
                let id = format!("exit_p_{i}");
                let item =
                    CheckMenuItemBuilder::with_id(&id, format!("{dot} {}", p.display_name()))
                        .enabled(p.online || checked)
                        .checked(checked)
                        .build(app)?;
                actions.insert(id, TrayAction::SetExitNode(p.id.clone()));
                exit_sub = exit_sub.item(&item);
            }
        }
    }
    exit_sub = exit_sub.separator();
    let allow_lan = snap
        .prefs
        .as_ref()
        .is_some_and(|p| p.exit_node_allow_lan_access);
    let lan_item = CheckMenuItemBuilder::with_id(
        "exit_lan",
        lang.pick("允许访问局域网", "Allow Local Network Access"),
    )
    .enabled(snap.connected_to_daemon)
    .checked(allow_lan)
    .build(app)?;
    actions.insert("exit_lan".into(), TrayAction::SetAllowLanAccess(!allow_lan));
    exit_sub = exit_sub.item(&lan_item);

    let adv_exit = snap
        .prefs
        .as_ref()
        .is_some_and(|p| p.is_advertising_exit_node());
    let adv_item = CheckMenuItemBuilder::with_id(
        "exit_adv",
        lang.pick("将本机设为出口节点", "Run as Exit Node"),
    )
    .enabled(snap.connected_to_daemon)
    .checked(adv_exit)
    .build(app)?;
    actions.insert(
        "exit_adv".into(),
        TrayAction::SetAdvertiseExitNode(!adv_exit),
    );
    exit_sub = exit_sub.item(&adv_item);

    let sug_item = MenuItemBuilder::with_id(
        "exit_sug",
        lang.pick("自动推荐最佳节点", "Suggest Best Exit Node"),
    )
    .enabled(snap.connected_to_daemon)
    .build(app)?;
    actions.insert("exit_sug".into(), TrayAction::SuggestExitNode);
    exit_sub = exit_sub.item(&sug_item);
    root = root.item(&exit_sub.build()?);

    // Profiles submenu
    let mut prof_sub = SubmenuBuilder::new(app, lang.pick("账号与 Headscale", "Accounts & HS"));
    let cur_id = snap
        .current_profile
        .as_ref()
        .map(|p| p.id.as_str())
        .unwrap_or("");
    for (i, p) in snap.profiles.iter().enumerate() {
        let id = format!("prof_{i}");
        let item = CheckMenuItemBuilder::with_id(
            &id,
            format!("{} ({})", p.display_account(), p.display_tailnet()),
        )
        .checked(p.id == cur_id)
        .build(app)?;
        actions.insert(id, TrayAction::SwitchProfile(p.id.clone()));
        prof_sub = prof_sub.item(&item);
    }
    root = root.item(&prof_sub.build()?);

    // Preferences submenu
    if let Some(p) = &snap.prefs {
        let mut pref_sub = SubmenuBuilder::new(app, lang.pick("偏好设置", "Preferences"));
        let r = CheckMenuItemBuilder::with_id("pref_routes", lang.pick("接受子网路由", "Accept Routes"))
            .checked(p.route_all)
            .build(app)?;
        actions.insert("pref_routes".into(), TrayAction::ToggleRouteAll(!p.route_all));
        pref_sub = pref_sub.item(&r);

        let d = CheckMenuItemBuilder::with_id("pref_dns", lang.pick("使用 Tailscale DNS", "Use Tailscale DNS"))
            .checked(p.corp_dns)
            .build(app)?;
        actions.insert("pref_dns".into(), TrayAction::ToggleCorpDns(!p.corp_dns));
        pref_sub = pref_sub.item(&d);

        let s = CheckMenuItemBuilder::with_id("pref_shields", lang.pick("屏蔽入站 (Shields Up)", "Shields Up"))
            .checked(p.shields_up)
            .build(app)?;
        actions.insert("pref_shields".into(), TrayAction::ToggleShieldsUp(!p.shields_up));
        pref_sub = pref_sub.item(&s);

        let u = CheckMenuItemBuilder::with_id("pref_unattended", lang.pick("无人值守模式", "Run Unattended"))
            .checked(p.force_daemon)
            .build(app)?;
        actions.insert("pref_unattended".into(), TrayAction::ToggleForceDaemon(!p.force_daemon));
        pref_sub = pref_sub.item(&u);

        root = root.item(&pref_sub.build()?);
    }

    root = root.separator();

    let open_ui = MenuItemBuilder::with_id("show", lang.pick("打开主界面", "Open Dashboard")).build(app)?;
    actions.insert("show".into(), TrayAction::ShowWindow);
    root = root.item(&open_ui);

    let open_admin =
        MenuItemBuilder::with_id("open_admin", lang.pick("打开管理控制台", "Open Admin Console"))
            .build(app)?;
    actions.insert("open_admin".into(), TrayAction::OpenAdminConsole);
    root = root.item(&open_admin);

    root = root.separator();

    match snap.app_update.phase {
        crate::updater::AppUpdatePhase::Available => {
            let ver = snap.app_update.latest_version.as_deref().unwrap_or("new");
            let lbl = match lang {
                Lang::ZhCn => format!("⬆ 更新到 v{ver} 并重启"),
                Lang::EnUs => format!("⬆ Update to v{ver} & Restart"),
            };
            let upd_item = MenuItemBuilder::with_id("app_update", lbl).build(app)?;
            actions.insert("app_update".into(), TrayAction::InstallAppUpdate);
            root = root.item(&upd_item);
        }
        crate::updater::AppUpdatePhase::Downloading => {
            let pct = crate::updater::progress_bucket(
                snap.app_update.downloaded_bytes,
                snap.app_update.total_bytes,
            );
            let lbl = match lang {
                Lang::ZhCn => format!("正在下载更新... ({pct}%)"),
                Lang::EnUs => format!("Downloading update... ({pct}%)"),
            };
            let upd_item = MenuItemBuilder::with_id("app_update", lbl)
                .enabled(false)
                .build(app)?;
            root = root.item(&upd_item);
        }
        crate::updater::AppUpdatePhase::Installing
        | crate::updater::AppUpdatePhase::Restarting => {
            let upd_item = MenuItemBuilder::with_id(
                "app_update",
                lang.pick("正在安装更新并重启...", "Installing update & restarting..."),
            )
            .enabled(false)
            .build(app)?;
            root = root.item(&upd_item);
        }
        crate::updater::AppUpdatePhase::Checking => {
            let upd_item = MenuItemBuilder::with_id(
                "app_update",
                lang.pick("正在检查更新...", "Checking for updates..."),
            )
            .enabled(false)
            .build(app)?;
            root = root.item(&upd_item);
        }
        _ => {
            let upd_item = MenuItemBuilder::with_id(
                "app_update",
                lang.pick("检查软件更新...", "Check for Updates..."),
            )
            .build(app)?;
            actions.insert("app_update".into(), TrayAction::CheckAppUpdate);
            root = root.item(&upd_item);
        }
    }

    let quit = MenuItemBuilder::with_id("quit", lang.pick("退出", "Quit")).build(app)?;
    actions.insert("quit".into(), TrayAction::Quit);
    root = root.item(&quit);

    Ok((root.build()?, actions))
}
