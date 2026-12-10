//! Tauri shell. It holds no logic: every command calls `kitsu_core`.

mod commands;
mod presence;

use kitsu_core::anilist::{unix_now, HttpTransport};
use kitsu_core::{AniList, CachedTransport, Cinema, Db, Playback, SharedDb};
use tauri::Manager;

/// AniList replies stay fresh for an hour.
const CACHE_TTL_S: i64 = 3600;

pub struct AppState {
    pub db: SharedDb,
    pub anilist: AniList<CachedTransport<HttpTransport>>,
    pub playback: Playback,
    pub cinema: Cinema,
    pub presence: presence::Presence,
}

impl AppState {
    pub fn now(&self) -> i64 {
        unix_now()
    }
}

pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_process::init())
        .setup(|app| {
            let dir = app.path().app_data_dir()?;
            std::fs::create_dir_all(&dir)?;
            let db = Db::open(&dir.join("kitsu.db"))?.shared();
            let anilist = AniList::with_transport(CachedTransport::new(HttpTransport::new(), db.clone(), CACHE_TTL_S));
            let playback = tauri::async_runtime::block_on(Playback::start(db.clone(), dir.join("downloads")))?;
            app.manage(AppState { db, anilist, playback, cinema: Cinema::new(), presence: Default::default() });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::search,
            commands::popular,
            commands::home_feed,
            commands::latest_episodes,
            commands::random_anime,
            commands::airing_this_week,
            commands::airing_schedule,
            commands::anime_details,
            commands::anime_seasons,
            commands::cinema_catalog,
            commands::skip_times,
            commands::file_skip_times,
            commands::subtitle_tracks,
            commands::subtitle_focus,
            commands::subtitle_cues,
            commands::audio_fallback,
            commands::audio_start,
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
