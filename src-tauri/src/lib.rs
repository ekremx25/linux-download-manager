mod autostart;
mod app;
mod bridge;
mod browser;
pub mod capture;
mod commands;
mod download;
mod jobs;
mod library;
mod platform;
mod periodic;
mod preferences;
mod storage;
mod torrent;
#[cfg(target_os = "macos")]
mod tools_installer;
mod trusted_executable;

use app::AppState;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

/// Set only when the user picks Quit from the tray. While it is false the
/// close button hides to the tray instead of terminating the app.
static IS_QUITTING: AtomicBool = AtomicBool::new(false);
use tauri::image::Image;
use tauri::menu::{MenuBuilder, MenuItemBuilder};
use tauri::tray::TrayIconBuilder;
use tauri::{Manager, WindowEvent};

pub use browser::{
    BrowserDownloadRequest, BrowserRequestOptions, new_browser_download_request,
    stage_browser_request,
};
pub use platform::{
    PRODUCT_NAME, prepare_process_environment, package_firefox_extension, resolve_app_data_dir, resolve_browser_socket_path, resolve_default_download_dir,
};

/// Restores and focuses the existing main window. Never creates a window: the
/// whole point is to bring back the one instance that is already running.
fn focus_main_window(app: &tauri::AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.show();
        let _ = window.unminimize();
        let _ = window.set_focus();
    }
}

pub fn run() {
    let first_run = platform::is_first_run();
    let start_hidden = std::env::args().any(|arg| arg == "--background");
    let state = AppState::bootstrap().unwrap_or_else(|error| {
        panic!("failed to initialize application state: {error}");
    });

    tauri::Builder::default()
        // Must stay first: a second launch focuses the running window instead
        // of starting a duplicate engine with its own download state.
        .plugin(tauri_plugin_single_instance::init(|app, argv, _cwd| {
            if !argv.iter().any(|arg| arg == "--background") {
                focus_main_window(app);
            }
        }))
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_notification::init())
        .manage(state)
        .setup(move |app| {
            let app_handle = app.handle().clone();
            let state = app_handle.state::<AppState>();
            state.restore_download_queue(&app_handle)?;
            let bridge_handle = app_handle.clone();
            tauri::async_runtime::spawn(async move {
                if let Err(error) = bridge::start(bridge_handle) {
                    eprintln!("Browser control: {error}");
                }
            });

            let show_item =
                MenuItemBuilder::with_id("show", format!("Open {PRODUCT_NAME}")).build(app)?;
            let quit_item = MenuItemBuilder::with_id("quit", "Quit").build(app)?;
            let tray_menu = MenuBuilder::new(app)
                .item(&show_item)
                .separator()
                .item(&quit_item)
                .build()?;

            // Dedicated flat/monochrome icon for the system tray — the
            // full-colour app icon turns into mush at 16–22 px.
            let icon_bytes = include_bytes!("../icons/tray-icon.png");
            let tray_icon = Image::from_bytes(icon_bytes)?;

            let handle_for_tray = app_handle.clone();
            TrayIconBuilder::new()
                .icon(tray_icon)
                // macOS tints template images to match the menu bar.
                .icon_as_template(cfg!(target_os = "macos"))
                .tooltip(PRODUCT_NAME)
                .menu(&tray_menu)
                .on_menu_event(move |_tray, event| {
                    match event.id().as_ref() {
                        "show" => focus_main_window(&handle_for_tray),
                        "quit" => {
                            // Mark the shutdown as intentional so any pending
                            // close event is allowed to proceed.
                            IS_QUITTING.store(true, Ordering::Relaxed);
                            handle_for_tray.exit(0);
                        }
                        _ => {}
                    }
                })
                .on_tray_icon_event({
                    let handle = app_handle.clone();
                    move |_tray, event| {
                        if let tauri::tray::TrayIconEvent::Click {
                            button: tauri::tray::MouseButton::Left,
                            ..
                        } = event
                        {
                            focus_main_window(&handle);
                        }
                    }
                })
                .build(app)?;

            for label in ["main", "add-download", "download-detail"] {
                let handle_for_window = app_handle.clone();
                let label_for_window = label.to_string();
                if let Some(window) = app.get_webview_window(label) {
                    let handle_for_drop = app_handle.clone();
                    window.on_window_event(move |event| {
                        // A .torrent file dropped on any window is queued at once.
                        if let WindowEvent::DragDrop(tauri::DragDropEvent::Drop { paths, .. }) =
                            event
                        {
                            let sources = jobs::torrent_sources_from_paths(paths);
                            if !sources.is_empty() {
                                jobs::queue_opened_torrents(&handle_for_drop, sources);
                                focus_main_window(&handle_for_drop);
                            }
                            return;
                        }
                        if let WindowEvent::CloseRequested { api, .. } = event {
                            if IS_QUITTING.load(Ordering::Relaxed) {
                                return;
                            }
                            // Close means "hide to tray": the window disappears
                            // but the download engine, queue, browser inbox
                            // poller and tray icon all keep running.
                            api.prevent_close();
                            if let Some(w) = handle_for_window.get_webview_window(&label_for_window)
                            {
                                let _ = w.hide();
                            }
                        }
                    });
                }
            }

            if (first_run || !start_hidden)
                && let Some(window) = app.get_webview_window("main")
            {
                let _ = window.show();
                let _ = window.set_focus();
            }

            // Only the primary instance reaches setup, after windows and tray
            // are initialized. Tool probes are bounded and never run on the UI.
            tauri::async_runtime::spawn(async move {
                // macOS has no package manager we can rely on: fetch missing
                // media helpers (latest releases, SHA-256 verified) first.
                #[cfg(target_os = "macos")]
                {
                    let installed = tools_installer::ensure_media_tools().await;
                    if !installed.is_empty() {
                        eprintln!("Media tools ready: {}", installed.join(", "));
                    }
                }
                let _ = tauri::async_runtime::spawn_blocking(|| {
                    if let Err(error) = platform::run_first_time_setup() {
                        eprintln!("First-time setup incomplete: {error}");
                    }
                })
                .await;
            });

            let scheduler_handle = app_handle.clone();
            tauri::async_runtime::spawn(periodic::run_periodic(Duration::from_secs(1), move || {
                let handle = scheduler_handle.clone();
                async move {
                    let _ = handle.state::<AppState>().schedule_pending(&handle);
                }
            }));
            tauri::async_runtime::spawn(periodic::run_periodic(Duration::from_secs(1), move || {
                let handle = app_handle.clone();
                async move {
                    let _ = handle.state::<AppState>().poll_browser_inbox(&handle).await;
                }
            }));

            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::inspect_url,
            commands::list_downloads,
            commands::open_download_folder,
            commands::start_download,
            commands::pick_save_directory,
            commands::pick_torrent_file,
            commands::app_settings,
            commands::update_app_settings,
            commands::pause_download,
            commands::resume_download,
            commands::cancel_download,
            commands::clear_completed,
            commands::clear_download,
            commands::delete_download_files,
            commands::system_status,
            commands::show_add_download_window,
            commands::show_download_detail_window,
            commands::hide_app_window,
            commands::minimize_download_detail,
            commands::system_theme,
            commands::capture_settings,
            commands::download_detail
        ])
        .build(tauri::generate_context!())
        .expect("error while building tauri application")
        .run(|_app, _event| {
            // Clicking the Dock icon after the window was hidden brings it back.
            #[cfg(target_os = "macos")]
            if let tauri::RunEvent::Reopen { .. } = _event {
                focus_main_window(_app);
            }
            // Finder (double-click, "Open With", a drop on the Dock icon) and
            // the browser (a clicked magnet link) hand files and links over here.
            #[cfg(target_os = "macos")]
            if let tauri::RunEvent::Opened { urls } = _event {
                let sources = urls.into_iter().map(|url| url.to_string()).collect();
                jobs::queue_opened_torrents(_app, sources);
                focus_main_window(_app);
            }
        });
}
