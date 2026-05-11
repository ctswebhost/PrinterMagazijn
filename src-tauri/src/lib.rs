// PrinterMagazijn tray UI (Tauri).
//
// This binary:
//   • Starts hidden in the system tray
//   • Opens the main window on tray double-click or menu choice
//   • Connects to the service over 127.0.0.1:47823 and proxies the IPC
//     calls to Tauri commands that the frontend (HTML/JS) invokes

mod ipc_client;
mod commands;

use tauri::{Manager, tray::{TrayIconBuilder, MouseButton, MouseButtonState, TrayIconEvent}, menu::{Menu, MenuItem}};

pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_shell::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_autostart::init(
            tauri_plugin_autostart::MacosLauncher::LaunchAgent,
            Some(vec!["--hidden"]),
        ))
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_process::init())
        .invoke_handler(tauri::generate_handler![
            commands::get_status,
            commands::get_config,
            commands::set_config,
            commands::get_jobs,
            commands::get_failed_jobs,
            commands::retry_job,
            commands::retry_all_failed,
            commands::list_printers,
            commands::test_print,
            commands::open_printer_prefs,
            commands::open_print_queue,
            commands::get_logs,
            commands::clear_log_file,
            commands::check_for_updates,
        ])
        .setup(|app| {
            let handle = app.handle().clone();

            // Tray menu
            let show     = MenuItem::with_id(app, "show",     "Open venster",       true, None::<&str>)?;
            let sep1     = tauri::menu::PredefinedMenuItem::separator(app)?;
            let status   = MenuItem::with_id(app, "status",   "● Verbonden",        false, None::<&str>)?;
            let sep2     = tauri::menu::PredefinedMenuItem::separator(app)?;
            let settings = MenuItem::with_id(app, "settings", "Instellingen…",      true, None::<&str>)?;
            let updates  = MenuItem::with_id(app, "updates",  "Controleer op updates", true, None::<&str>)?;
            let sep3     = tauri::menu::PredefinedMenuItem::separator(app)?;
            let quit     = MenuItem::with_id(app, "quit",     "Afsluiten",          true, None::<&str>)?;
            let menu     = Menu::with_items(app, &[&show, &sep1, &status, &sep2, &settings, &updates, &sep3, &quit])?;

            TrayIconBuilder::with_id("main-tray")
                .icon(app.default_window_icon().unwrap().clone())
                .tooltip("PrinterMagazijn")
                .menu(&menu)
                .on_menu_event(move |app, event| {
                    match event.id.as_ref() {
                        "show"     => if let Some(w) = app.get_webview_window("main") { let _ = w.show(); let _ = w.set_focus(); },
                        "settings" => if let Some(w) = app.get_webview_window("main") { let _ = w.show(); let _ = w.eval("location.hash='settings'"); },
                        "updates"  => { let _ = app.emit("check-for-updates", ()); }
                        "quit"     => app.exit(0),
                        _ => {}
                    }
                })
                .on_tray_icon_event(|tray, event| {
                    if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = event {
                        if let Some(w) = tray.app_handle().get_webview_window("main") {
                            let _ = w.show();
                            let _ = w.set_focus();
                        }
                    }
                })
                .build(app)?;

            // Bridge service events → frontend
            tokio::spawn(ipc_client::run_event_bridge(handle));
            Ok(())
        })
        .on_window_event(|window, event| {
            // Hide to tray instead of quitting when window is closed
            if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                let _ = window.hide();
                api.prevent_close();
            }
        })
        .run(tauri::generate_context!())
        .expect("error while running PrinterMagazijn");
}
