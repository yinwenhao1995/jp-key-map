// JpKeyMap - Japanese keyboard mapping (Tauri setup window).
//
// The window is only used while configuring. Closing it exits this UI process
// so the WebView2 memory is released; the mapping itself keeps running in the
// native Rust supervisor + Kanata background processes.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod commands;
mod detect_child;
mod hook;
mod mapping;
mod model;
mod ops;
mod paths;
mod state;
mod system;
mod util;

use tauri::{
    menu::{Menu, MenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    Manager, WindowEvent,
};

fn show_main_window<R: tauri::Runtime>(app: &tauri::AppHandle<R>) {
    if let Some(win) = app.get_webview_window("main") {
        let _ = win.show();
        let _ = win.unminimize();
        let _ = win.set_focus();
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let op = args
        .windows(2)
        .find(|w| w[0] == "--op")
        .map(|w| w[1].clone());
    let detect_token = args
        .windows(2)
        .find(|w| w[0] == "--detect")
        .map(|w| w[1].clone());

    if let Some(op) = op {
        if op == "run-kanata" {
            ops::run_kanata_supervisor();
        }
        let r = ops::run(&op);
        std::process::exit(if r.ok { 0 } else { 1 });
    }

    let is_detect_child = detect_token.is_some();
    let detect_token_for_setup = detect_token.clone();

    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![
            commands::get_status,
            commands::install_driver,
            commands::launch_detection,
            commands::poll_detection,
            commands::get_report,
            commands::get_target_options,
            commands::apply_mapping,
            commands::set_autostart,
            commands::start_mapping,
            commands::stop_mapping,
            commands::rollback_all,
            commands::verify_begin,
            commands::verify_end,
            commands::hook_snapshot,
            commands::exit_app,
            commands::get_logs,
            commands::read_log,
            commands::open_folder,
            commands::detect_view,
            commands::detect_start,
        ])
        .setup(move |app| {
            let handle = app.handle().clone();
            if let Some(token) = detect_token_for_setup.clone() {
                commands::detect_mode_init(&handle, token)?;
                return Ok(());
            }

            hook::start();

            // System tray: only present while the settings UI process is running.
            // At boot the scheduled task runs `--op run-kanata` (background only),
            // which never creates a window or tray icon.
            let show_item = MenuItem::with_id(app, "tray-show", "打开日文键盘映射", true, None::<&str>)?;
            let quit_item = MenuItem::with_id(
                app,
                "tray-quit",
                "退出设置界面（后台映射继续运行）",
                true,
                None::<&str>,
            )?;
            let menu = Menu::with_items(app, &[&show_item, &quit_item])?;
            let icon = tauri::image::Image::from_bytes(include_bytes!("../icons/icon32.png"))?;
            TrayIconBuilder::with_id("jpkeymap-tray")
                .icon(icon)
                .tooltip("日文键盘映射")
                .menu(&menu)
                .show_menu_on_left_click(false)
                .on_menu_event(|app, event| match event.id.as_ref() {
                    "tray-show" => show_main_window(app),
                    "tray-quit" => {
                        hook::stop();
                        app.exit(0);
                    }
                    _ => {}
                })
                .on_tray_icon_event(|tray, event| match event {
                    TrayIconEvent::Click {
                        button: MouseButton::Left,
                        button_state: MouseButtonState::Up,
                        ..
                    }
                    | TrayIconEvent::DoubleClick {
                        button: MouseButton::Left,
                        ..
                    } => show_main_window(tray.app_handle()),
                    _ => {}
                })
                .build(app)?;
            Ok(())
        })
        .on_window_event(move |window, event| {
            if let WindowEvent::CloseRequested { api, .. } = event {
                if is_detect_child {
                    hook::stop();
                    window.app_handle().exit(0);
                } else {
                    // Keep the settings process and its tray icon alive; explicit
                    // quit is available from the tray menu or the UI quit button.
                    api.prevent_close();
                    let _ = window.hide();
                }
            }
        })
        .run(tauri::generate_context!())
        .expect("failed to run JpKeyMap");
}
