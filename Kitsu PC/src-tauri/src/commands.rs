//! One thin function per core call. The UI calls these through `invoke`.

use crate::AppState;
use kitsu_core::anilist::random_seed;
use kitsu_core::model::*;
use kitsu_core::{is_cinema, releases as core_releases, Candidate, CinemaKind, CinemaOrder, CoreError, HlsProvider, ImportReport, SearchFilters, StreamHandle};
use std::path::Path;
use tauri::State;

type Res<T> = Result<T, CoreError>;

fn lock(state: &AppState) -> std::sync::MutexGuard<'_, kitsu_core::Db> {
    state.db.lock().unwrap_or_else(|e| e.into_inner())
}

#[tauri::command]
pub async fn search(
    state: State<'_, AppState>,
    query: String,
    season: Option<String>,
    year: Option<u32>,
    genre: Option<String>,
    format: Option<String>,
    sort: Option<Sort>,
    page: u32,
) -> Res<Vec<AnimeSummary>> {
    let filters = SearchFilters { query, season, year, genre, format, sort };
    state.anilist.search(&filters, page).await
}

#[tauri::command]
pub async fn popular(state: State<'_, AppState>, page: u32) -> Res<Vec<AnimeSummary>> {
    state.anilist.popular(page).await
}

#[tauri::command]
pub async fn home_feed(state: State<'_, AppState>) -> Res<HomeFeed> {
    state.anilist.home_feed(state.now()).await
}

#[tauri::command]
pub async fn latest_episodes(state: State<'_, AppState>, page: u32) -> Res<Vec<AiringItem>> {
    state.anilist.latest_episodes(state.now(), page).await
}

#[tauri::command]
pub async fn random_anime(state: State<'_, AppState>) -> Res<AnimeSummary> {
    state.anilist.random(random_seed()).await
}

#[tauri::command]
pub async fn airing_this_week(state: State<'_, AppState>, page: u32) -> Res<Vec<AiringItem>> {
    state.anilist.airing_this_week(state.now(), page).await
}

#[tauri::command]
pub async fn airing_schedule(state: State<'_, AppState>) -> Res<Vec<AiringItem>> {
    state.anilist.airing_schedule(state.now(), 14).await
}

#[tauri::command]
pub async fn anime_seasons(state: State<'_, AppState>, id: u32) -> Res<Vec<AnimeSummary>> {
    if is_cinema(id) {
        return Ok(Vec::new());
    }
    state.anilist.seasons(id).await
}

#[tauri::command]
pub async fn anime_details(state: State<'_, AppState>, id: u32) -> Res<AnimeDetails> {
    if is_cinema(id) {
        return state.cinema.details(id, state.now()).await;
    }
    state.anilist.details(id).await
}

#[tauri::command]
pub async fn credit_titles(state: State<'_, AppState>, id: u32, name: String, page: u32) -> Res<kitsu_core::model::TitlePage> {
    if is_cinema(id) {
        return state.cinema.credit_titles(id, &name, page).await;
    }
    state.anilist.studio_titles(&name, page).await
}

#[tauri::command]
pub async fn cinema_catalog(
    state: State<'_, AppState>,
    kind: CinemaKind,
    order: CinemaOrder,
    genre: Option<String>,
    search: Option<String>,
    page: u32,
) -> Res<Vec<AnimeSummary>> {
    state.cinema.catalog(kind, order, genre.as_deref(), search.as_deref(), page).await
}

#[tauri::command]
pub async fn subtitle_focus(state: State<'_, AppState>, stream_id: String, seconds: f64) -> Res<()> {
    state.playback.subtitle_focus(&stream_id, seconds);
    Ok(())
}

#[tauri::command]
pub async fn subtitle_tracks(state: State<'_, AppState>, stream_id: String) -> Res<Vec<kitsu_core::SubTrack>> {
    Ok(state.playback.subtitle_tracks(&stream_id).await)
}

#[tauri::command]
pub async fn subtitle_cues(state: State<'_, AppState>, stream_id: String, track: u64, from: usize) -> Res<kitsu_core::CuePage> {
    Ok(state.playback.subtitle_cues(&stream_id, track, from).await)
}

#[tauri::command]
pub async fn download_start(state: State<'_, AppState>, anime: serde_json::Value, episode: u32, magnet: String) -> Res<()> {
    state.playback.download_start(anime, episode, &magnet).await
}

#[tauri::command]
pub async fn download_list(state: State<'_, AppState>) -> Res<Vec<serde_json::Value>> {
    Ok(state.playback.download_list().await)
}

#[tauri::command]
pub async fn download_remove(state: State<'_, AppState>, anime_id: u64, episode: u32) -> Res<()> {
    state.playback.download_remove(anime_id, episode).await;
    Ok(())
}

#[tauri::command]
pub fn download_folder(state: State<'_, AppState>) -> String {
    state.playback.download_folder()
}

#[tauri::command]
pub fn set_download_folder(state: State<'_, AppState>, path: String) -> Res<String> {
    Ok(state.playback.set_download_folder(&path)?)
}

#[tauri::command]
pub async fn download_qualities(state: State<'_, AppState>, input: String) -> Res<Vec<u32>> {
    Ok(state.playback.download_qualities(&input).await)
}

/// Where pictures are loaded from. They are fetched once and kept on disk.
#[tauri::command]
pub fn image_base(state: State<'_, AppState>) -> String {
    state.playback.image_base()
}

#[tauri::command]
pub async fn audio_fallback(state: State<'_, AppState>, stream_id: String) -> Res<kitsu_core::AudioFallback> {
    state.playback.audio_fallback(&stream_id).await
}

#[tauri::command]
pub async fn audio_start(state: State<'_, AppState>, stream_id: String, at: f64) -> Res<f64> {
    Ok(state.playback.audio_start(&stream_id, at).await)
}

#[tauri::command]
pub async fn audio_tracks(state: State<'_, AppState>, stream_id: String) -> Res<Vec<kitsu_core::server::transcode::AudioTrack>> {
    Ok(state.playback.audio_tracks(&stream_id).await)
}

#[tauri::command]
pub async fn file_skip_times(state: State<'_, AppState>, stream_id: String) -> Res<kitsu_core::SkipTimes> {
    Ok(state.playback.file_skip(&stream_id).await)
}

#[tauri::command]
pub async fn skip_times(mal_id: u32, episode: u32, length: Option<f64>) -> Res<kitsu_core::SkipTimes> {
    kitsu_core::skip_times(mal_id, episode, length.unwrap_or(0.0)).await
}

#[tauri::command]
pub fn continue_list(state: State<'_, AppState>, limit: usize, scope: kitsu_core::db::Scope) -> Res<Vec<ContinueItem>> {
    lock(&state).continue_list(limit, scope)
}

#[tauri::command]
pub fn start_watching(state: State<'_, AppState>, anime: kitsu_core::model::AnimeSummary) -> Res<()> {
    lock(&state).start_watching(&anime, state.now())
}

#[tauri::command]
pub fn watchlist(state: State<'_, AppState>, status: WatchStatus) -> Res<Vec<WatchEntry>> {
    lock(&state).watchlist(status)
}

#[tauri::command]
pub fn watch_entry(state: State<'_, AppState>, id: u32) -> Res<Option<WatchEntry>> {
    lock(&state).watch_entry(id)
}

#[tauri::command]
pub fn set_status(state: State<'_, AppState>, anime: AnimeSummary, status: WatchStatus) -> Res<()> {
    lock(&state).set_status(&anime, status, state.now())
}

#[tauri::command]
pub fn remove_from_list(state: State<'_, AppState>, id: u32) -> Res<()> {
    lock(&state).remove_from_list(id)
}

#[tauri::command]
pub fn episode_progress(state: State<'_, AppState>, id: u32) -> Res<Vec<Progress>> {
    lock(&state).episode_progress(id)
}

#[tauri::command]
pub async fn releases(anime: AnimeSummary, episode: u32) -> Res<Vec<Candidate>> {
    if is_cinema(anime.id) {
        return kitsu_core::consumet::default_cinema_releases(&anime, episode).await;
    }
    core_releases(&HlsProvider::new(), &anime, episode).await
}

#[tauri::command]
pub async fn open_stream(state: State<'_, AppState>, anime_id: u32, episode: u32, input: String) -> Res<StreamHandle> {
    state.playback.open_stream(anime_id, episode, &input).await
}

#[tauri::command]
pub async fn close_stream(state: State<'_, AppState>, stream_id: String) -> Res<()> {
    // Watched videos are deleted unless the user turned that off.
    let delete = lock(&state).setting("auto_clear").ok().flatten().as_deref() == Some("on");
    state.playback.close_stream(&stream_id, delete).await;
    Ok(())
}

#[tauri::command]
pub async fn stream_ready(state: State<'_, AppState>, stream_id: String) -> Res<Option<f64>> {
    Ok(state.playback.stream_ready(&stream_id))
}

#[tauri::command]
pub async fn storage_bytes(state: State<'_, AppState>) -> Res<u64> {
    Ok(state.playback.storage_bytes().await)
}

#[tauri::command]
pub async fn clear_storage(state: State<'_, AppState>) -> Res<u64> {
    Ok(state.playback.clear_storage().await)
}

#[tauri::command]
pub fn save_progress(state: State<'_, AppState>, anime_id: u32, episode: u32, position_s: f64, duration_s: f64) -> Res<Progress> {
    lock(&state).save_progress(anime_id, episode, position_s, duration_s, state.now())
}

#[tauri::command]
pub fn finish_episode(state: State<'_, AppState>, anime_id: u32, episode: u32) -> Res<()> {
    lock(&state).finish_episode(anime_id, episode, state.now())
}

#[tauri::command]
pub fn next_episode(episode: u32, total: Option<u32>) -> Option<u32> {
    kitsu_core::db::next_episode(episode, total)
}

#[tauri::command]
pub fn get_setting(state: State<'_, AppState>, key: String) -> Res<Option<String>> {
    lock(&state).setting(&key)
}

#[tauri::command]
pub fn set_setting(state: State<'_, AppState>, key: String, value: String) -> Res<()> {
    if key == "close_to_tray" {
        state.close_to_tray.store(value == "on", std::sync::atomic::Ordering::Relaxed);
    }
    lock(&state).set_setting(&key, &value)
}

#[tauri::command]
pub fn export_history(state: State<'_, AppState>, path: String) -> Res<()> {
    lock(&state).export_history(Path::new(&path))
}

#[tauri::command]
pub fn import_history(state: State<'_, AppState>, path: String) -> Res<ImportReport> {
    lock(&state).import_history(Path::new(&path))
}

/// Shows what is playing on Discord. Does nothing when Discord is not running.
#[tauri::command]
pub async fn set_presence(state: State<'_, AppState>, title: String, episode: String, image: Option<String>, started_at: Option<i64>) -> Res<()> {
    let presence = state.presence.clone();
    let _ = tauri::async_runtime::spawn_blocking(move || {
        presence.show(&title, &episode, image.as_deref(), started_at);
    })
    .await;
    Ok(())
}

#[tauri::command]
pub async fn clear_presence(state: State<'_, AppState>) -> Res<()> {
    let presence = state.presence.clone();
    let _ = tauri::async_runtime::spawn_blocking(move || {
        presence.clear();
    })
    .await;
    Ok(())
}
