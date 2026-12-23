pub mod backend;
pub mod commands;
pub mod config;
pub mod daemon;
pub mod icons;
pub mod tray;
pub mod updater;

use std::sync::{Arc, RwLock};

use tauri::Manager;

use crate::backend::spawn_backend;
use crate::config::AppConfig;
use crate::tray::{TrayState, setup_tray, show_main_window};

pub fn run(initial_config: AppConfig, start_minimized: bool) {
    let cfg_arc = Arc::new(RwLock::new(initial_config));
    let tray_state = Arc::new(TrayState::default());

    let cfg_setup = cfg_arc.clone();
    let tray_setup = tray_state.clone();

    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            show_main_window(app);
        }))
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_autostart::init(
            tauri_plugin_autostart::MacosLauncher::LaunchAgent,
            Some(vec!["--minimized"]),
        ))
        .on_window_event(|window, event| {
            if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                let minimize = window
                    .app_handle()
                    .state::<crate::backend::BackendHandle>()
                    .config
                    .read()
                    .unwrap()
                    .minimize_to_tray;
                if minimize {
                    api.prevent_close();
                    let _ = window.hide();
                }
            }
        })
        .setup(move |app| {
            let app_handle = app.handle().clone();
            setup_tray(&app_handle)?;
            let backend = spawn_backend(app_handle.clone(), cfg_setup, tray_setup);
            app.manage(backend);
            if start_minimized && let Some(win) = app.get_webview_window("main") {
                let _ = win.hide();
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_snapshot,
            commands::get_config,
            commands::save_config,
            commands::run_command,
            commands::copy_text,
            commands::open_url,
            commands::open_path,
            commands::open_admin_console,
            commands::launch_ssh,
            commands::launch_rdp,
            commands::launch_daemon,
            commands::get_autostart,
            commands::set_autostart,
            commands::probe_headscale_server,
        ])
        .build(tauri::generate_context!())
        .expect("error while building tauri application")
        .run(|app_handle, event| {
            #[cfg(target_os = "macos")]
            if let tauri::RunEvent::Reopen {
                has_visible_windows: false,
                ..
            } = event
            {
                show_main_window(app_handle);
            }
            if let tauri::RunEvent::Exit = event
                && let Some(handle) = app_handle.try_state::<crate::backend::BackendHandle>()
            {
                handle.shutdown_managed_daemon();
            }
        });
}
