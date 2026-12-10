//! Movies and TV series that are not anime. Titles and episode lists come from Cinemeta
//! (a free IMDb-based catalog). Ids are mapped into a range AniList never uses, so the
//! watchlist and watch history can hold both kinds side by side.

use crate::error::{CoreError, ErrorKind, Result};
use crate::model::{Airing, AnimeDetails, AnimeSummary, EpisodeInfo};
use serde_json::Value;
use std::time::Duration;

const CATALOG: &str = "https://v3-cinemeta.strem.io";
/// Cinema ids start here. `BASE + 903747` is IMDb `tt0903747`.
pub const BASE: u32 = 2_000_000_000;
/// Cinemeta returns 50 titles per page.
pub const PAGE_SIZE: usize = 50;

pub fn is_cinema(id: u32) -> bool {
    id >= BASE
}

/// IMDb id for a cinema id, such as `tt0903747`.
pub fn imdb_id(id: u32) -> String {
    format!("tt{:07}", id.saturating_sub(BASE))
}

fn local_id(imdb: &str) -> Option<u32> {
    imdb.strip_prefix("tt")?.parse::<u32>().ok().filter(|n| *n < BASE).map(|n| n + BASE)
}

/// Series episodes are numbered `season * 1000 + episode`, so they fit the existing episode column.
pub fn episode_number(season: u32, episode: u32) -> u32 {
    season * 1000 + episode
}

pub fn split_episode(number: u32) -> (u32, u32) {
    (number / 1000, number % 1000)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Kind {
    Movie,
    Series,
}

impl Kind {
    fn path(self) -> &'static str {
        match self {
            Kind::Movie => "movie",
            Kind::Series => "series",
        }
    }
}

/// Which list to read.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Order {
    Popular,
    TopRated,
    Newest,
}

impl Order {
    fn catalog(self) -> &'static str {
        match self {
            Order::Popular => "top",
            Order::TopRated => "imdbRating",
            Order::Newest => "year",
        }
    }
}

/// Fetches JSON. A trait so tests run without the network.
#[allow(async_fn_in_trait)]
pub trait JsonSource {
    async fn get(&self, url: &str) -> Result<Value>;
}

pub struct HttpJson {
    client: reqwest::Client,
}

impl HttpJson {
    pub fn new() -> Self {
        Self::with_timeouts(Duration::from_secs(20), Duration::from_secs(60))
    }

    /// `idle` is how long the catalog may go quiet; `total` caps the whole download. Series pages
    /// carry every episode, so they are big and a phone connection needs more than a few seconds.
    fn with_timeouts(idle: Duration, total: Duration) -> Self {
        let client = reqwest::Client::builder().connect_timeout(Duration::from_secs(10)).read_timeout(idle).timeout(total).build().expect("http client");
        Self { client }
    }
}

impl Default for HttpJson {
    fn default() -> Self {
        Self::new()
    }
}

impl JsonSource for HttpJson {
    async fn get(&self, url: &str) -> Result<Value> {
        let res = self.client.get(url).send().await.map_err(|e| CoreError::new(ErrorKind::Network, format!("Could not reach the movie catalog: {e}")))?;
        match res.status().as_u16() {
            429 => return Err(CoreError::new(ErrorKind::RateLimited, "The movie catalog is busy. Try again soon")),
            404 => return Err(CoreError::new(ErrorKind::NotFound, "Not found")),
            s if !(200..300).contains(&s) => return Err(CoreError::new(ErrorKind::Network, format!("The movie catalog returned status {s}"))),
            _ => {}
        }
        res.json().await.map_err(|e| CoreError::new(ErrorKind::Network, format!("The movie catalog sent something unreadable: {}", cause(&e))))
    }
}

/// reqwest hides the real reason behind "error decoding response body"; walk down to it.
fn cause(e: &dyn std::error::Error) -> String {
    let mut last = e.to_string();
    let mut source = e.source();
    while let Some(s) = source {
        last = s.to_string();
        source = s.source();
    }
    last
}

pub struct Cinema<S: JsonSource = HttpJson> {
    source: S,
    /// Whether each title seen in a catalog is a movie or a series. Some imdb ids exist as both in Cinemeta.
    kinds: std::sync::Mutex<std::collections::HashMap<u32, Kind>>,
}

impl Cinema<HttpJson> {
    pub fn new() -> Self {
        Self { source: HttpJson::new(), kinds: Default::default() }
    }
}

impl Default for Cinema<HttpJson> {
    fn default() -> Self {
        Self::new()
    }
}

impl<S: JsonSource> Cinema<S> {
    pub fn with_source(source: S) -> Self {
        Self { source, kinds: Default::default() }
    }

    /// One page of titles. `search` overrides the order.
    pub async fn catalog(&self, kind: Kind, order: Order, genre: Option<&str>, search: Option<&str>, page: u32) -> Result<Vec<AnimeSummary>> {
        let mut extra = Vec::new();
        if let Some(q) = search.map(str::trim).filter(|q| !q.is_empty()) {
            extra.push(format!("search={}", encode(q)));
        } else {
            if let Some(g) = genre {
                extra.push(format!("genre={}", encode(g)));
            }
            let skip = page.saturating_sub(1) as usize * PAGE_SIZE;
            if skip > 0 {
                extra.push(format!("skip={skip}"));
            }
        }
        let tail = if extra.is_empty() { String::new() } else { format!("/{}", extra.join("&")) };
        let url = format!("{CATALOG}/catalog/{}/{}{tail}.json", kind.path(), order.catalog());
        let body = self.source.get(&url).await?;
        let found: Vec<AnimeSummary> = body["metas"].as_array().into_iter().flatten().filter_map(|m| summary(m, kind)).collect();
        let mut known = self.kinds.lock().unwrap_or_else(|e| e.into_inner());
        for a in &found {
            known.insert(a.id, kind);
        }
        Ok(found)
    }

    pub async fn details(&self, id: u32, now: i64) -> Result<AnimeDetails> {
        let imdb = imdb_id(id);
        // The id alone does not say movie or series, so ask for both at once and take the movie first.
        let url = |kind: Kind| format!("{CATALOG}/meta/{}/{imdb}.json", kind.path());
        let (movie, series) = futures_util::future::join(self.source.get(&url(Kind::Movie)), self.source.get(&url(Kind::Series))).await;
        // Cinemeta can answer with a different title when the type is wrong, so check type and id.
        let usable = |kind: Kind, reply: Result<Value>| match reply {
            Ok(body) if body["meta"]["type"] == kind.path() && body["meta"]["id"] == imdb.as_str() => Ok(Some(body)),
            Ok(_) => Ok(None),
            Err(e) if e.kind == ErrorKind::NotFound => Ok(None),
            Err(e) => Err(e),
        };
        let (movie, series) = (usable(Kind::Movie, movie)?, usable(Kind::Series, series)?);
        // A few ids exist as both. The catalog the user came from says which; failing that, the one with episodes wins.
        let known = self.kinds.lock().unwrap_or_else(|e| e.into_inner()).get(&id).copied();
        let has_episodes = series.as_ref().is_some_and(|b| b["meta"]["videos"].as_array().is_some_and(|v| !v.is_empty()));
        let pick_series = match (known, &movie, &series) {
            (_, None, Some(_)) => true,
            (_, Some(_), None) => false,
            (Some(k), Some(_), Some(_)) => k == Kind::Series,
            (None, Some(_), Some(_)) => has_episodes,
            (_, None, None) => return Err(CoreError::new(ErrorKind::NotFound, "Title not found")),
        };
        if pick_series {
            return details(&series.unwrap()["meta"], Kind::Series, now);
        }
        return details(&movie.unwrap()["meta"], Kind::Movie, now);
    }
}

pub(crate) fn encode(s: &str) -> String {
    s.bytes()
        .map(|b| if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") })
        .collect()
}

fn text(v: &Value) -> Option<String> {
    v.as_str().map(str::trim).filter(|s| !s.is_empty()).map(String::from)
}

fn summary(m: &Value, kind: Kind) -> Option<AnimeSummary> {
    let id = local_id(m["imdb_id"].as_str().or_else(|| m["id"].as_str())?)?;
    let genres = m["genres"].as_array().or_else(|| m["genre"].as_array());
    Some(AnimeSummary {
        id,
        title: text(&m["name"])?,
        title_romaji: None,
        cover_url: text(&m["poster"]),
        cover_color: None,
        format: Some(if kind == Kind::Movie { "MOVIE" } else { "TV" }.into()),
        episodes: None,
        status: None,
        // IMDb rates out of 10; the app shows scores out of 100 and divides by 10.
        score: m["imdbRating"].as_str().and_then(|r| r.parse::<f64>().ok()).map(|r| (r * 10.0).round() as u32),
        season: None,
        year: text(&m["year"]).or_else(|| text(&m["releaseInfo"])).and_then(|y| y.chars().take(4).collect::<String>().parse().ok()),
        banner_url: text(&m["background"]),
        synopsis: text(&m["description"]),
        genres: genres.into_iter().flatten().filter_map(|g| g.as_str().map(String::from)).collect(),
    })
}

fn details(m: &Value, kind: Kind, now: i64) -> Result<AnimeDetails> {
    let mut sum = summary(m, kind).ok_or_else(|| CoreError::new(ErrorKind::NotFound, "Title not found"))?;
    let minutes = text(&m["runtime"]).and_then(|r| r.split_whitespace().next().and_then(|n| n.parse::<u32>().ok()));
    let today = day_number(now);

    let mut episode_list = Vec::new();
    let mut next_airing = None;
    if kind == Kind::Movie {
        let released = m["released"].as_str().and_then(parse_day);
        episode_list.push(EpisodeInfo { number: 1, title: Some(sum.title.clone()), duration_min: minutes, thumb_url: None, aired: released.map_or(true, |d| d <= today) });
        sum.episodes = Some(1);
    } else {
        let mut videos: Vec<&Value> = m["videos"].as_array().into_iter().flatten().filter(|v| v["season"].as_u64().unwrap_or(0) > 0).collect();
        videos.sort_by_key(|v| (v["season"].as_u64(), v["episode"].as_u64().or(v["number"].as_u64())));
        for v in videos {
            let (Some(season), Some(ep)) = (v["season"].as_u64(), v["episode"].as_u64().or(v["number"].as_u64())) else { continue };
            let released = v["released"].as_str().and_then(parse_day);
            let aired = released.map_or(true, |d| d <= today);
            let number = episode_number(season as u32, ep as u32);
            if !aired && next_airing.is_none() {
                next_airing = released.map(|d| Airing { episode: number, airs_at: d * 86_400 });
            }
            episode_list.push(EpisodeInfo { number, title: text(&v["title"]).or_else(|| text(&v["name"])), duration_min: minutes, thumb_url: text(&v["thumbnail"]), aired });
        }
        sum.episodes = Some(episode_list.len() as u32);
    }

    let trailer_url = m["trailerStreams"].as_array().and_then(|t| t.first()).and_then(|t| t["ytId"].as_str()).map(|id| format!("https://www.youtube.com/watch?v={id}"));
    Ok(AnimeDetails {
        summary: sum,
        next_airing,
        episode_list,
        external_links: Vec::new(),
        studios: Vec::new(),
        producers: m["director"].as_array().into_iter().flatten().filter_map(|d| d.as_str().map(String::from)).collect(),
        trailer_url,
        mal_id: None,
        start_date: m["released"].as_str().map(|r| r.chars().take(10).collect()),
        relations: Vec::new(),
        recommendations: Vec::new(),
    })
}

fn day_number(now: i64) -> i64 {
    now.div_euclid(86_400)
}

/// Days since 1970-01-01 for an ISO date or timestamp such as "2026-10-16T00:00:00.000Z".
fn parse_day(iso: &str) -> Option<i64> {
    let mut parts = iso.get(..10)?.split('-').map(|p| p.parse::<i64>().ok());
    let (y, m, d) = (parts.next()??, parts.next()??, parts.next()??);
    // Days from civil date (Howard Hinnant's algorithm).
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    Some(era * 146_097 + doe - 719_468)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::sync::Mutex;

    struct Fake {
        replies: Vec<Result<Value>>,
        seen: Mutex<Vec<String>>,
    }

    impl JsonSource for Fake {
        async fn get(&self, url: &str) -> Result<Value> {
            let mut seen = self.seen.lock().unwrap();
            seen.push(url.to_string());
            self.replies[(seen.len() - 1).min(self.replies.len() - 1)].clone()
        }
    }

    fn fake(replies: Vec<Result<Value>>) -> Cinema<Fake> {
        Cinema::with_source(Fake { replies, seen: Mutex::new(vec![]) })
    }

    #[test]
    fn ids_round_trip_with_imdb() {
        assert_eq!(local_id("tt0903747"), Some(BASE + 903747));
        assert_eq!(imdb_id(BASE + 903747), "tt0903747");
        assert_eq!(imdb_id(BASE + 45368240), "tt45368240");
        assert!(is_cinema(BASE + 1) && !is_cinema(154587));
        assert_eq!(local_id("nm123"), None);
    }

    #[test]
    fn episodes_encode_season_and_number() {
        assert_eq!(episode_number(2, 5), 2005);
        assert_eq!(split_episode(2005), (2, 5));
    }

    #[test]
    fn days_are_read_from_iso_dates() {
        assert_eq!(parse_day("1970-01-02T00:00:00.000Z"), Some(1));
        assert_eq!(parse_day("2026-10-16"), Some(20_742));
        assert_eq!(parse_day("nope"), None);
    }

    #[tokio::test]
    async fn catalog_builds_urls_and_reads_titles() {
        let meta = json!({ "id": "tt0903747", "name": "Breaking Bad", "poster": "p", "background": "b", "imdbRating": "9.5", "year": "2008", "genres": ["Drama"], "description": "d" });
        let c = fake(vec![Ok(json!({ "metas": [meta] }))]);
        let list = c.catalog(Kind::Series, Order::TopRated, Some("Drama"), None, 3).await.unwrap();
        assert_eq!(c.source.seen.lock().unwrap()[0], format!("{CATALOG}/catalog/series/imdbRating/genre=Drama&skip=100.json"));
        let a = &list[0];
        assert_eq!((a.id, a.title.as_str(), a.score, a.year), (BASE + 903747, "Breaking Bad", Some(95), Some(2008)));
        assert_eq!(a.format.as_deref(), Some("TV"));
    }

    #[tokio::test]
    async fn search_ignores_order_and_paging() {
        let c = fake(vec![Ok(json!({ "metas": [] }))]);
        c.catalog(Kind::Movie, Order::Newest, Some("Drama"), Some("blade runner"), 2).await.unwrap();
        assert_eq!(c.source.seen.lock().unwrap()[0], format!("{CATALOG}/catalog/movie/year/search=blade%20runner.json"));
    }

    #[tokio::test]
    async fn a_series_has_numbered_episodes_and_a_next_airing() {
        let meta = json!({ "id": "tt0000001", "type": "series", "name": "Show", "runtime": "45 min", "videos": [
            { "season": 1, "episode": 2, "title": "Two", "released": "2020-01-08T00:00:00.000Z" },
            { "season": 1, "episode": 1, "title": "One", "released": "2020-01-01T00:00:00.000Z" },
            { "season": 0, "episode": 1, "title": "Special" },
            { "season": 2, "episode": 1, "title": "Later", "released": "2999-01-01T00:00:00.000Z" },
        ]});
        let wrong = json!({ "meta": { "id": "tt0000009", "type": "movie", "name": "Other" } });
        let c = fake(vec![Ok(wrong), Ok(json!({ "meta": meta }))]);
        let d = c.details(BASE + 1, 1_700_000_000).await.unwrap();
        let numbers: Vec<u32> = d.episode_list.iter().map(|e| e.number).collect();
        assert_eq!(numbers, [1001, 1002, 2001]);
        assert!(d.episode_list[0].aired && !d.episode_list[2].aired);
        assert_eq!(d.next_airing.map(|a| a.episode), Some(2001));
        assert_eq!(d.episode_list[0].duration_min, Some(45));
    }

    #[tokio::test]
    async fn a_movie_has_one_episode() {
        let meta = json!({ "id": "tt0000002", "type": "movie", "name": "Film", "runtime": "120 min", "released": "2001-01-01T00:00:00.000Z" });
        let c = fake(vec![Ok(json!({ "meta": meta }))]);
        let d = c.details(BASE + 2, 1_700_000_000).await.unwrap();
        assert_eq!(d.episode_list.len(), 1);
        assert_eq!(d.summary.format.as_deref(), Some("MOVIE"));
    }

    /// Serves one canned reply per connection and records the request head.
    async fn serve(head: &'static str, body: Vec<u8>, stall: bool) -> (String, tokio::sync::oneshot::Receiver<String>) {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}/x.json", listener.local_addr().unwrap());
        let (tx, rx) = tokio::sync::oneshot::channel();
        tokio::spawn(async move {
            let (mut sock, _) = listener.accept().await.unwrap();
            let mut buf = vec![0u8; 4096];
            let n = sock.read(&mut buf).await.unwrap();
            let _ = tx.send(String::from_utf8_lossy(&buf[..n]).to_lowercase());
            let len = if stall { body.len() * 2 } else { body.len() };
            sock.write_all(format!("HTTP/1.1 200 OK\r\ncontent-type: application/json\r\n{head}content-length: {len}\r\n\r\n").as_bytes()).await.unwrap();
            sock.write_all(&body).await.unwrap();
            if stall {
                tokio::time::sleep(Duration::from_secs(5)).await;
            }
        });
        (url, rx)
    }

    #[tokio::test]
    async fn the_catalog_is_requested_and_read_compressed() {
        // Series pages list every episode and are several hundred KB as plain text, so the client must ask for gzip or brotli.
        let gz = vec![0x1f, 0x8b, 8, 0, 0, 0, 0, 0, 2, 0xa, 0xab, 0x56, 0xca, 0x4d, 0x2d, 0x49, 0x2c, 0x56, 0xb2, 0x8a, 0x8e, 0xad, 5, 0, 0x94, 0xb2, 0xa2, 0x2f, 0xc, 0, 0, 0];
        let (url, request) = serve("content-encoding: gzip\r\n", gz, false).await;
        let body = HttpJson::new().get(&url).await.unwrap();
        assert_eq!(body, json!({ "metas": [] }));
        let request = request.await.unwrap();
        assert!(request.contains("accept-encoding") && request.contains("gzip") && request.contains("br"), "{request}");
    }

    #[tokio::test]
    async fn a_stalled_download_says_why() {
        let (url, _) = serve("", br#"{"metas":[]}"#.to_vec(), true).await;
        let err = HttpJson::with_timeouts(Duration::from_millis(300), Duration::from_secs(10)).get(&url).await.unwrap_err();
        assert!(err.message.contains("timed out"), "{}", err.message);
    }
}
