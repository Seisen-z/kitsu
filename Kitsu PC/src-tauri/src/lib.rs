//! Tauri shell. It holds no logic: every command calls `kitsu_core`.

mod commands;
mod presence;

use kitsu_core::anilist::{unix_now, HttpTransport};
use kitsu_core::{AniList, CachedJsonSource, CachedTransport, Cinema, Db, HttpJson, Playback, SharedDb};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{Emitter, Manager, WindowEvent};

/// AniList and cinema replies stay fresh for an hour.
const CACHE_TTL_S: i64 = 3600;
const CACHE_PRUNE_AGE_S: i64 = 7 * 24 * 3600;

pub struct AppState {
    pub db: SharedDb,
    pub anilist: AniList<CachedTransport<HttpTransport>>,
    pub playback: Playback,
    pub cinema: Cinema<CachedJsonSource<HttpJson>>,
    pub presence: Arc<presence::Presence>,
    /// Closing the window hides it to the tray instead of quitting. Mirrors the "close_to_tray" setting.
    pub close_to_tray: AtomicBool,
}

impl AppState {
    pub fn now(&self) -> i64 {
        unix_now()
    }
}

fn show_main(app: &tauri::AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.unminimize();
        let _ = window.show();
        let _ = window.set_focus();
    }
}

pub fn run() {
    tauri::Builder::default()
        // Must come first. A second start (a shortcut clicked twice, or an update reopening the app) brings the
        // window that is already open to the front instead of opening another one.
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| show_main(app)))
        .plugin(tauri_plugin_autostart::init(tauri_plugin_autostart::MacosLauncher::LaunchAgent, Some(vec!["--autostart"])))
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_process::init())
        .plugin(tauri_plugin_libmpv::init())
        .setup(|app| {
            let dir = app.path().app_data_dir()?;
            std::fs::create_dir_all(&dir)?;
            let db = Db::open(&dir.join("kitsu.db"))?;
            let _ = db.cache_prune(unix_now() - CACHE_PRUNE_AGE_S);
            let db = db.shared();
            let anilist = AniList::with_transport(CachedTransport::new(HttpTransport::new(), db.clone(), CACHE_TTL_S));
            let cinema = Cinema::with_cache(db.clone(), CACHE_TTL_S);
            let playback = tauri::async_runtime::block_on(Playback::start(db.clone(), dir.join("downloads")))?;
            let setting = |key: &str| db.lock().ok().and_then(|d| d.setting(key).ok().flatten());
            let close_to_tray = setting("close_to_tray").as_deref() == Some("on");
            let start_minimized = setting("start_minimized").as_deref() == Some("on");
            app.manage(AppState { db, anilist, playback, cinema, presence: Arc::default(), close_to_tray: AtomicBool::new(close_to_tray) });

            // The tray icon is how a hidden window comes back.
            let open = MenuItem::with_id(app, "open", "Open Kitsu", true, None::<&str>)?;
            let quit = MenuItem::with_id(app, "quit", "Quit", true, None::<&str>)?;
            let menu = Menu::with_items(app, &[&open, &quit])?;
            let mut tray = TrayIconBuilder::new()
                .tooltip("Kitsu")
                .menu(&menu)
                .show_menu_on_left_click(false)
                .on_menu_event(|app, event| match event.id().as_ref() {
                    "open" => show_main(app),
                    "quit" => {
                        app.state::<AppState>().presence.clear();
                        app.exit(0);
                    }
                    _ => {}
                })
                .on_tray_icon_event(|tray, event| {
                    if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = event {
                        show_main(tray.app_handle());
                    }
                });
            if let Some(icon) = app.default_window_icon() {
                tray = tray.icon(icon.clone());
            }
            tray.build(app)?;

            // Started by Windows at sign-in: go straight to the tray when the user asked for that.
            if start_minimized && std::env::args().any(|a| a == "--autostart") {
                if let Some(window) = app.get_webview_window("main") {
                    let _ = window.hide();
                }
            }
            Ok(())
        })
        .on_window_event(|window, event| {
            if let WindowEvent::CloseRequested { api, .. } = event {
                if window.state::<AppState>().close_to_tray.load(Ordering::Relaxed) {
                    api.prevent_close();
                    let _ = window.emit("kitsu://hide-to-tray", ());
                    let _ = window.hide();
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            commands::search,
            commands::popular,
            commands::home_feed,
            commands::anime_categories,
            commands::latest_episodes,
            commands::random_anime,
            commands::airing_this_week,
            commands::airing_schedule,
            commands::anime_details,
            commands::anime_seasons,
            commands::cinema_catalog,
            commands::credit_titles,
            commands::skip_times,
            commands::file_skip_times,
            commands::subtitle_tracks,
            commands::subtitle_urls,
            commands::subtitle_focus,
            commands::subtitle_cues,
            commands::image_base,
            commands::download_start,
            commands::download_list,
            commands::download_qualities,
            commands::download_folder,
            commands::set_download_folder,
            commands::download_remove,
            commands::continue_list,
            commands::start_watching,
            commands::watchlist,
            commands::watch_entry,
            commands::set_status,
            commands::remove_from_list,
            commands::episode_progress,
            commands::releases,
            commands::open_stream,
            commands::close_stream,
            commands::stream_ready,
            commands::storage_bytes,
            commands::clear_storage,
            commands::save_progress,
            commands::finish_episode,
            commands::next_episode,
            commands::set_presence,
            commands::clear_presence,
            commands::get_setting,
            commands::set_setting,
            commands::export_history,
            commands::import_history,
        ])
        .run(tauri::generate_context!())
        .expect("error while running Kitsu");
}
