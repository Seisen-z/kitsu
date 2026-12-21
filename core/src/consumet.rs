//! Movies & TV direct HTTP/HLS source via a self-hosted Consumet API instance
//! (`https://github.com/consumet/api.consumet.org`).
//! Resolves titles via `/movies/flixhq/{query}` -> `/info` -> `/watch` and routes
//! `.m3u8` streams through Kitsu's local Axum HLS proxy (`hls-direct://`).

use crate::cinema::{encode, split_episode, HttpJson, JsonSource};
use crate::error::Result;
use crate::model::AnimeSummary;
use crate::source::{Candidate, SourceProvider};
use crate::stremio_http::encode_hls_direct;
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, Instant};

pub struct ConsumetProvider<S: JsonSource = HttpJson> {
    base: String,
    source: S,
}

impl ConsumetProvider<HttpJson> {
    pub fn new(base_url: &str) -> Self {
        Self::with_source(base_url, HttpJson::new())
    }
}

impl<S: JsonSource> ConsumetProvider<S> {
    pub fn with_source(base_url: &str, source: S) -> Self {
        Self { base: base_url.trim().trim_end_matches('/').to_string(), source }
    }
}

impl<S: JsonSource> SourceProvider for ConsumetProvider<S> {
    fn name(&self) -> &str {
        "Consumet"
    }

    async fn search(&self, anime: &AnimeSummary, episode: u32) -> Result<Vec<Candidate>> {
        if self.base.is_empty() {
            return Ok(Vec::new());
        }
        let is_movie = anime.format.as_deref() == Some("MOVIE");
        let search_url = format!("{}/movies/flixhq/{}", self.base, encode(anime.title.trim()));
        let search_json = self.source.get(&search_url).await?;
        let Some(media_id) = pick_media_id(&search_json, &anime.title, anime.year, is_movie) else {
            return Ok(Vec::new());
        };

        let info_url = format!("{}/movies/flixhq/info?id={}", self.base, encode(&media_id));
        let info_json = self.source.get(&info_url).await?;
        let Some(ep_id) = pick_episode_id(&info_json, episode, is_movie) else {
            return Ok(Vec::new());
        };

        let watch_url = format!(
            "{}/movies/flixhq/watch?episodeId={}&mediaId={}",
            self.base,
            encode(&ep_id),
            encode(&media_id)
        );
        let watch_json = self.source.get(&watch_url).await?;
        Ok(parse_watch_sources(&watch_json))
    }
}

fn norm_title(s: &str) -> String {
    s.to_lowercase()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { ' ' })
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn pick_media_id(json: &Value, title: &str, year: Option<u32>, is_movie: bool) -> Option<String> {
    let target = norm_title(title);
    let target_words: HashSet<&str> = target.split_whitespace().collect();
    let results = json["results"].as_array()?;
    results
        .iter()
        .filter_map(|item| {
            let id = item["id"].as_str()?;
            let item_title = item["title"].as_str().unwrap_or("");
            let cand = norm_title(item_title);
            let mut score: i32 = if cand == target {
                1000
            } else if cand.contains(&target) || target.contains(&cand) {
                500 - (cand.len() as i32 - target.len() as i32).abs()
            } else {
                let cw: HashSet<&str> = cand.split_whitespace().collect();
                (cw.intersection(&target_words).count() as i32) * 20
            };
            let kind = item["type"].as_str().unwrap_or("").to_ascii_lowercase();
            let item_is_movie = kind.contains("movie");
            let item_is_tv = kind.contains("tv") || kind.contains("series");
            if (is_movie && item_is_movie) || (!is_movie && item_is_tv) {
                score += 150;
            } else if (is_movie && item_is_tv) || (!is_movie && item_is_movie) {
                score -= 200;
            }
            if let (Some(y), Some(rel)) = (year, item["releaseDate"].as_str()) {
                if rel.contains(&y.to_string()) {
                    score += 80;
                }
            }
            Some((score, id.to_string()))
        })
        .max_by_key(|(s, _)| *s)
        .filter(|(s, _)| *s > 0)
        .map(|(_, id)| id)
}

fn pick_episode_id(json: &Value, episode: u32, is_movie: bool) -> Option<String> {
    let eps = json["episodes"].as_array()?;
    if is_movie {
        return eps.first().and_then(|e| e["id"].as_str()).map(str::to_string);
    }
    let (season, ep_num) = split_episode(episode);
    eps.iter()
        .find(|e| {
            let s = e["season"].as_u64().unwrap_or(1) as u32;
            let n = e["number"].as_u64().unwrap_or(0) as u32;
            s == season && n == ep_num
        })
        .or_else(|| eps.iter().find(|e| e["number"].as_u64() == Some(u64::from(ep_num))))
        .and_then(|e| e["id"].as_str())
        .map(str::to_string)
}

fn parse_watch_sources(json: &Value) -> Vec<Candidate> {
    let referer = json["headers"]
        .as_object()
        .and_then(|h| h.iter().find(|(k, _)| k.eq_ignore_ascii_case("referer")).and_then(|(_, v)| v.as_str()));
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    for (i, s) in json["sources"].as_array().into_iter().flatten().enumerate() {
        let Some(url) = s["url"].as_str().map(str::trim) else { continue };
        if !url.starts_with("http://") && !url.starts_with("https://") {
            continue;
        }
        let raw_q = s["quality"].as_str().unwrap_or("Auto").trim();
        let is_auto = raw_q.eq_ignore_ascii_case("auto") || raw_q.is_empty();
        let quality = if is_auto {
            "1080p".to_string()
        } else if raw_q.chars().all(|c| c.is_ascii_digit()) {
            format!("{raw_q}p")
        } else {
            raw_q.to_string()
        };
        let is_m3u8 = s["isM3U8"].as_bool().unwrap_or_else(|| url.to_ascii_lowercase().contains(".m3u8"));
        let link = if is_m3u8 { encode_hls_direct(url, referer) } else { url.to_string() };
        if !seen.insert(link.clone()) {
            continue;
        }
        out.push(Candidate {
            label: if is_auto { "Auto HLS".to_string() } else { format!("Consumet {quality}") },
            quality,
            size_bytes: 0,
            seeders: if is_auto { 200 } else { 100u32.saturating_sub(i as u32) },
            magnet: link,
            subtitles: Vec::new(),
            codec: String::new(),
        });
    }
    out
}

/// Built-in Cinema HTTP/HLS addon URL embedded from `.env` (`KITSU_CINEMA_ADDON`) at build time.
pub fn default_cinema_addon() -> &'static str {
    option_env!("KITSU_CINEMA_ADDON").unwrap_or("")
}

/// How long found releases are reused. The player, the next-episode preload, the mirror list and
/// downloads all ask for the same episode, and each repeat counts against the addon's rate limit.
const REUSE_FOR: Duration = Duration::from_secs(60 * 60);
type Recent = HashMap<(u32, u32), (Instant, Vec<Candidate>)>;
static RECENT: LazyLock<Mutex<Recent>> = LazyLock::new(Default::default);

/// Drops the saved releases holding a link that failed to open, so the next lookup asks the addon again.
pub(crate) fn forget_link(link: &str) {
    drop_holding(&mut RECENT.lock().unwrap_or_else(|e| e.into_inner()), link);
}

fn drop_holding(recent: &mut Recent, link: &str) {
    recent.retain(|_, (_, list)| list.iter().all(|c| c.magnet != link));
}

/// Resolves Cinema (Movies & TV) releases from the Stremio addon in `KITSU_CINEMA_ADDON` only.
pub async fn default_cinema_releases(anime: &AnimeSummary, episode: u32) -> Result<Vec<Candidate>> {
    let key = (anime.id, episode);
    if let Some((at, list)) = RECENT.lock().unwrap_or_else(|e| e.into_inner()).get(&key) {
        if at.elapsed() < REUSE_FOR {
            return Ok(list.clone());
        }
    }
    let list = cinema_http_releases(default_cinema_addon(), anime, episode).await?;
    // An empty answer is not kept, so a retry asks again.
    if !list.is_empty() {
        let mut recent = RECENT.lock().unwrap_or_else(|e| e.into_inner());
        recent.retain(|_, (at, _)| at.elapsed() < REUSE_FOR);
        recent.insert(key, (Instant::now(), list.clone()));
    }
    Ok(list)
}

const AVAIL_TTL_S: i64 = 24 * 3600;
const AVAIL_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(5);

/// Non-blocking filter: immediately drops Movies/TV titles already known to have 0 streams on
/// `KITSU_CINEMA_ADDON` (cached in SQLite for 24h), and checks uncached titles in the background
/// so the catalog renders instantly without stalling on dozens of HTTP calls.
pub async fn filter_available(db: &crate::db::SharedDb, now: i64, items: Vec<AnimeSummary>) -> Vec<AnimeSummary> {
    if default_cinema_addon().trim().is_empty() || items.is_empty() {
        return items;
    }
    let mut visible = Vec::with_capacity(items.len());
    let mut to_check = Vec::new();
    for item in items {
        let key = format!("avail:{}", item.id);
        let cached = db
            .lock()
            .ok()
            .and_then(|d| d.cache_get(&key).ok().flatten())
            .filter(|e| now - e.fetched_at < AVAIL_TTL_S)
            .map(|e| e.value);
        match cached.as_deref() {
            Some("0") => {}
            Some(_) => visible.push(item),
            None => {
                to_check.push(item.clone());
                visible.push(item);
            }
        }
    }
    if !to_check.is_empty() {
        let db = db.clone();
        tokio::spawn(async move {
            let sem = std::sync::Arc::new(tokio::sync::Semaphore::new(4));
            for item in to_check {
                let sem = sem.clone();
                let db = db.clone();
                tokio::spawn(async move {
                    let Ok(_permit) = sem.acquire_owned().await else { return };
                    let key = format!("avail:{}", item.id);
                    let ep = if item.format.as_deref() == Some("MOVIE") { 1 } else { 1001 };
                    if let Ok(Ok(list)) = tokio::time::timeout(AVAIL_TIMEOUT, default_cinema_releases(&item, ep)).await {
                        let val = if list.is_empty() { "0" } else { "1" };
                        if let Ok(d) = db.lock() {
                            let _ = d.cache_put(&key, val, now);
                        }
                    }
                });
            }
        });
    }
    visible
}

/// Queries configured HTTP movie/TV sources from `cinema_addon_url` (newline- or comma-separated):
/// URLs containing `manifest.json` use `StremioHttpProvider`; all other HTTP(S) URLs use `ConsumetProvider`.
pub async fn cinema_http_releases(raw_urls: &str, anime: &AnimeSummary, episode: u32) -> Result<Vec<Candidate>> {
    let mut stremio_urls = Vec::new();
    let mut consumet_urls = Vec::new();
    for part in raw_urls.split([',', '\n', '\r']).map(str::trim).filter(|s| s.starts_with("http://") || s.starts_with("https://")) {
        if part.to_ascii_lowercase().contains("manifest.json") {
            stremio_urls.push(part);
        } else {
            consumet_urls.push(part);
        }
    }
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    let mut last_err = None;
    let mut any_ok = false;

    for base in consumet_urls {
        match crate::source::releases(&ConsumetProvider::new(base), anime, episode).await {
            Ok(list) => {
                any_ok = true;
                for c in list {
                    if seen.insert(c.magnet.clone()) {
                        out.push(c);
                    }
                }
            }
            Err(e) => last_err = Some(e),
        }
    }
    if !stremio_urls.is_empty() {
        let joined = stremio_urls.join("\n");
        match crate::source::releases(&crate::StremioHttpProvider::new(&joined), anime, episode).await {
            Ok(list) => {
                any_ok = true;
                for c in list {
                    if seen.insert(c.magnet.clone()) {
                        out.push(c);
                    }
                }
            }
            Err(e) => last_err = Some(e),
        }
    }
    if !any_ok {
        if let Some(e) = last_err {
            return Err(e);
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_failed_link_drops_only_the_results_holding_it() {
        let found = |link: &str| (Instant::now(), vec![Candidate { label: String::new(), quality: String::new(), size_bytes: 0, seeders: 0, magnet: link.into(), subtitles: Vec::new(), codec: String::new() }]);
        let mut recent = Recent::from([((1, 1), found("a")), ((2, 1), found("b"))]);
        drop_holding(&mut recent, "a");
        assert_eq!(recent.keys().copied().collect::<Vec<_>>(), [(2, 1)]);
    }

    #[test]
    fn picks_matching_movie_and_episode() {
        let search = json!({
            "results": [
                { "id": "tv/dune-1", "title": "Dune", "type": "TV Series", "releaseDate": "2000" },
                { "id": "movie/dune-2", "title": "Dune", "type": "Movie", "releaseDate": "2021" }
            ]
        });
        assert_eq!(pick_media_id(&search, "Dune", Some(2021), true).as_deref(), Some("movie/dune-2"));

        let info = json!({
            "episodes": [
                { "id": "ep-101", "season": 1, "number": 1 },
                { "id": "ep-205", "season": 2, "number": 5 }
            ]
        });
        assert_eq!(pick_episode_id(&info, 2005, false).as_deref(), Some("ep-205"));
    }

    #[test]
    fn parses_consumet_watch_sources_with_referer() {
        let watch = json!({
            "headers": { "Referer": "https://flixhq.to/" },
            "sources": [
                { "url": "https://cdn.example/master.m3u8", "quality": "auto", "isM3U8": true },
                { "url": "https://cdn.example/720.mp4", "quality": "720", "isM3U8": false }
            ]
        });
        let list = parse_watch_sources(&watch);
        assert_eq!(list.len(), 2);
        assert!(list[0].magnet.starts_with("hls-direct://https://cdn.example/master.m3u8|ref="));
        assert_eq!(list[1].magnet, "https://cdn.example/720.mp4");
        assert_eq!(list[1].quality, "720p");
    }
}
