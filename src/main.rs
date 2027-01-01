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
mod settings;
mod state;
mod system;
mod util;

use tauri::{Emitter, Manager, WindowEvent};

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
            commands::set_mapping_task,
            commands::remove_mapping_task,
            commands::start_mapping,
            commands::stop_mapping,
            commands::rollback_all,
            commands::verify_begin,
            commands::verify_end,
            commands::hook_snapshot,
            commands::get_close_check,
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
            Ok(())
        })
        .on_window_event(move |window, event| {
            if let WindowEvent::CloseRequested { api, .. } = event {
                if is_detect_child {
                    hook::stop();
                    window.app_handle().exit(0);
                } else {
                    // Ask the UI to show the close reminder (scheduled-task check)
                    // before actually exiting the settings window.
                    api.prevent_close();
                    let _ = window.emit("ui-close-requested", ());
                }
            }
        })
        .run(tauri::generate_context!())
        .expect("failed to run JpKeyMap");
}
