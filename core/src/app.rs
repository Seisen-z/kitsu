//! The whole app behind one call: `App::call("home_feed", {})`. Each command takes a JSON object and returns JSON,
//! the same shapes the PC app already uses, so a UI in any language only has to pass JSON in and read JSON out.

use crate::anilist::{random_seed, unix_now, HttpTransport};
use crate::error::{CoreError, ErrorKind, Result};
use crate::model::*;
use crate::{is_cinema, releases, AniList, CachedJsonSource, CachedTransport, Cinema, CinemaKind, CinemaOrder, Db, HlsProvider, HttpJson, Playback, SearchFilters, SharedDb};
use serde::de::DeserializeOwned;
use serde::Serialize;
use serde_json::Value;
use std::path::Path;

/// AniList and cinema replies stay fresh for an hour.
const CACHE_TTL_S: i64 = 3600;
/// Remove cached catalog entries older than 7 days on start.
const CACHE_PRUNE_AGE_S: i64 = 7 * 24 * 3600;

pub struct App {
    db: SharedDb,
    anilist: AniList<CachedTransport<HttpTransport>>,
    cinema: Cinema<CachedJsonSource<HttpJson>>,
    playback: Playback,
}

fn arg<T: DeserializeOwned>(args: &Value, key: &str) -> Result<T> {
    serde_json::from_value(args.get(key).cloned().unwrap_or(Value::Null))
        .map_err(|e| CoreError::new(ErrorKind::Invalid, format!("Bad value for {key}: {e}")))
}

fn json<T: Serialize>(value: T) -> Result<Value> {
    serde_json::to_value(value).map_err(|e| CoreError::new(ErrorKind::Invalid, e.to_string()))
}

impl App {
    /// Opens the app's data under `dir`: the database and downloaded videos. Must run inside a tokio runtime.
    pub async fn start(dir: &Path) -> Result<Self> {
        std::fs::create_dir_all(dir).map_err(|e| CoreError::new(ErrorKind::Storage, format!("Could not create the data folder: {e}")))?;
        let db = Db::open(&dir.join("kitsu.db"))?;
        let _ = db.cache_prune(unix_now() - CACHE_PRUNE_AGE_S);
        let db = db.shared();
        let anilist = AniList::with_transport(CachedTransport::new(HttpTransport::new(), db.clone(), CACHE_TTL_S));
        let cinema = Cinema::with_cache(db.clone(), CACHE_TTL_S);
        let playback = Playback::start(db.clone(), dir.join("downloads")).await?;
        Ok(Self { db, anilist, cinema, playback })
    }

    fn db(&self) -> std::sync::MutexGuard<'_, Db> {
        self.db.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Runs one command. The names and arguments match the PC app's commands.
    pub async fn call(&self, command: &str, args: Value) -> Result<Value> {
        let now = unix_now();
        match command {
            "search" => {
                let filters = SearchFilters {
                    query: arg(&args, "query")?,
                    season: arg(&args, "season")?,
                    year: arg(&args, "year")?,
                    genre: arg(&args, "genre")?,
                    tag: arg(&args, "tag").unwrap_or(None),
                    status: arg(&args, "status").unwrap_or(None),
                    format: arg(&args, "format")?,
                    sort: arg(&args, "sort")?,
                };
                json(self.anilist.search(&filters, arg(&args, "page")?).await?)
            }
            "popular" => json(self.anilist.popular(arg(&args, "page")?).await?),
            "home_feed" => json(self.anilist.home_feed(now).await?),
            "anime_categories" => json(self.anilist.category_shelves().await?),
            "latest_episodes" => json(self.anilist.latest_episodes(now, arg(&args, "page")?).await?),
            "random_anime" => json(self.anilist.random(random_seed()).await?),
            "airing_schedule" => json(self.anilist.airing_schedule(now, 14).await?),
            "anime_details" => {
                let id: u32 = arg(&args, "id")?;
                json(if is_cinema(id) { self.cinema.details(id, now).await? } else { self.anilist.details(id).await? })
            }
            "anime_seasons" => json(self.anilist.seasons(arg(&args, "id")?).await?),
            "credit_titles" => {
                let id: u32 = arg(&args, "id")?;
                let name: String = arg(&args, "name")?;
                let page: u32 = arg(&args, "page")?;
                json(if is_cinema(id) { self.cinema.credit_titles(id, &name, page).await? } else { self.anilist.studio_titles(&name, page).await? })
            }
            "cinema_catalog" => {
                let kind: CinemaKind = arg(&args, "kind")?;
                let order: CinemaOrder = arg(&args, "order")?;
                let genre: Option<String> = arg(&args, "genre")?;
                let search: Option<String> = arg(&args, "search")?;
                json(self.cinema.catalog(kind, order, genre.as_deref(), search.as_deref(), arg(&args, "page")?).await?)
            }
            "releases" => {
                let anime: AnimeSummary = arg(&args, "anime")?;
                let episode: u32 = arg(&args, "episode")?;
                if is_cinema(anime.id) {
                    json(crate::consumet::default_cinema_releases(&anime, episode).await?)
                } else {
                    json(releases(&HlsProvider::new(), &anime, episode).await?)
                }
            }
            "file_skip_times" => json(self.playback.file_skip(&arg::<String>(&args, "stream_id")?).await),
            "skip_times" => json(crate::skip_times(arg(&args, "mal_id")?, arg(&args, "episode")?, arg(&args, "length").unwrap_or(0.0)).await?),
            "open_stream" => json(self.playback.open_stream(arg(&args, "anime_id")?, arg(&args, "episode")?, &arg::<String>(&args, "input")?).await?),
            "close_stream" => {
                let delete = self.db().setting("auto_clear")?.as_deref() == Some("on");
                self.playback.close_stream(&arg::<String>(&args, "stream_id")?, delete).await;
                Ok(Value::Null)
            }
            "stream_ready" => json(self.playback.stream_ready(&arg::<String>(&args, "stream_id")?)),
            "subtitle_focus" => {
                self.playback.subtitle_focus(&arg::<String>(&args, "stream_id")?, arg::<f64>(&args, "seconds")?);
                json(())
            }
            "subtitle_tracks" => json(self.playback.subtitle_tracks(&arg::<String>(&args, "stream_id")?).await),
            "outside_subtitles" => json(self.playback.outside_tracks(&arg::<String>(&args, "stream_id")?).await),
            "subtitle_cues" => json(self.playback.subtitle_cues(&arg::<String>(&args, "stream_id")?, arg(&args, "track")?, arg(&args, "from")?).await),
            "download_start" => {
                self.playback.download_start(arg(&args, "anime")?, arg(&args, "episode")?, &arg::<String>(&args, "magnet")?).await?;
                Ok(Value::Null)
            }
            "download_list" => json(self.playback.download_list().await),
            "download_remove" => {
                self.playback.download_remove(arg(&args, "anime_id")?, arg(&args, "episode")?).await;
                Ok(Value::Null)
            }
            "download_qualities" => json(self.playback.download_qualities(&arg::<String>(&args, "input")?).await),
            "image_base" => json(self.playback.image_base()),
            "download_folder" => json(self.playback.download_folder()),
            "set_download_folder" => json(self.playback.set_download_folder(&arg::<String>(&args, "path")?)?),
            "download_bytes" => json(self.playback.download_bytes()),
            "storage_bytes" => json(self.playback.storage_bytes().await),
            "clear_storage" => json(self.playback.clear_storage().await),
            "continue_list" => json(self.db().continue_list(arg(&args, "limit")?, arg(&args, "scope")?)?),
            "start_watching" => {
                self.db().start_watching(&arg::<AnimeSummary>(&args, "anime")?, now)?;
                Ok(Value::Null)
            }
            "watchlist" => json(self.db().watchlist(arg(&args, "status")?)?),
            "watch_entry" => json(self.db().watch_entry(arg(&args, "id")?)?),
            "set_status" => {
                self.db().set_status(&arg::<AnimeSummary>(&args, "anime")?, arg(&args, "status")?, now)?;
                Ok(Value::Null)
            }
            "remove_from_list" => {
                self.db().remove_from_list(arg(&args, "id")?)?;
                Ok(Value::Null)
            }
            "episode_progress" => json(self.db().episode_progress(arg(&args, "id")?)?),
            "save_progress" => json(self.db().save_progress(arg(&args, "anime_id")?, arg(&args, "episode")?, arg(&args, "position_s")?, arg(&args, "duration_s")?, now)?),
            "finish_episode" => {
                self.db().finish_episode(arg(&args, "anime_id")?, arg(&args, "episode")?, now)?;
                Ok(Value::Null)
            }
            "get_setting" => json(self.db().setting(&arg::<String>(&args, "key")?)?),
            "set_setting" => {
                self.db().set_setting(&arg::<String>(&args, "key")?, &arg::<String>(&args, "value")?)?;
                Ok(Value::Null)
            }
            other => Err(CoreError::new(ErrorKind::NotFound, format!("Unknown command: {other}"))),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    async fn app() -> (App, std::path::PathBuf) {
        let dir = std::env::temp_dir().join(format!("kitsu-app-test-{}", std::process::id()));
        (App::start(&dir).await.unwrap(), dir)
    }

    #[tokio::test]
    async fn settings_round_trip_through_a_command() {
        let (app, dir) = app().await;
        app.call("set_setting", json!({"key": "theme", "value": "dark"})).await.unwrap();
        assert_eq!(app.call("get_setting", json!({"key": "theme"})).await.unwrap(), json!("dark"));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn unknown_commands_and_bad_arguments_are_clear_errors() {
        let (app, dir) = app().await;
        assert_eq!(app.call("nope", json!({})).await.unwrap_err().kind, ErrorKind::NotFound);
        assert_eq!(app.call("get_setting", json!({})).await.unwrap_err().kind, ErrorKind::Invalid);
        let _ = std::fs::remove_dir_all(dir);
    }
}
