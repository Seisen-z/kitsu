//! AniList metadata: search, details, popular and the airing schedule.

mod cached;
mod parse;
mod queries;
mod time;
mod transport;

pub use cached::{unix_now, CachedTransport};
pub use time::random_seed;
pub use transport::{HttpTransport, Transport};

use crate::error::{CoreError, ErrorKind, Result};
use crate::model::{AiringItem, AnimeDetails, AnimeSummary, CategoryShelf, HomeFeed, Sort, TitlePage};
use serde_json::{json, Value};

const DAY_SECONDS: i64 = 24 * 60 * 60;
/// AniList returns this many schedule rows per page.
const AIRING_PAGE_SIZE: usize = 50;
/// Stops the schedule from paging forever. About 300 episodes.
/// Pages read per week of schedule.
const AIRING_PAGES_PER_WEEK: u32 = 6;

/// Search text and filters from the Search screen.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SearchFilters {
    pub query: String,
    /// AniList season: WINTER, SPRING, SUMMER or FALL.
    pub season: Option<String>,
    pub year: Option<u32>,
    pub genre: Option<String>,
    /// AniList tag, such as "Isekai" or "Shounen".
    pub tag: Option<String>,
    /// AniList status: RELEASING, FINISHED or NOT_YET_RELEASED.
    pub status: Option<String>,
    /// AniList format: TV, MOVIE, OVA and so on.
    pub format: Option<String>,
    /// Defaults to best match for a query, and popularity without one.
    pub sort: Option<Sort>,
}

/// Longest chain of seasons followed in one direction.
const MAX_SEASONS: usize = 15;

/// The first related show with this relation that is a season (a series, not a movie or special).
fn season_link(links: &[crate::model::Related], relation: &str) -> Option<AnimeSummary> {
    links
        .iter()
        .find(|r| r.relation == relation && matches!(r.anime.format.as_deref(), Some("TV" | "TV_SHORT" | "ONA")))
        .map(|r| r.anime.clone())
}

pub struct AniList<T: Transport> {
    transport: T,
}

impl AniList<HttpTransport> {
    pub fn new() -> Self {
        Self::with_transport(HttpTransport::new())
    }
}

impl Default for AniList<HttpTransport> {
    fn default() -> Self {
        Self::new()
    }
}

impl<T: Transport> AniList<T> {
    pub fn with_transport(transport: T) -> Self {
        Self { transport }
    }

    pub async fn search(&self, filters: &SearchFilters, page: u32) -> Result<Vec<AnimeSummary>> {
        let text = filters.query.trim();
        let sort = match (filters.sort, text.is_empty()) {
            (Some(s), _) => s.anilist(),
            (None, true) => Sort::Popularity.anilist(),
            (None, false) => "SEARCH_MATCH",
        };
        // AniList treats an explicit null filter as a match on nothing, so unset ones are left out.
        let mut vars = json!({
            "page": page.max(1),
            "search": if text.is_empty() { Value::Null } else { json!(text) },
            "season": filters.season,
            "year": filters.year,
            "genre": filters.genre,
            "tag": filters.tag,
            "status": filters.status,
            "format": filters.format,
            "sort": [sort],
        });
        vars.as_object_mut().expect("object").retain(|_, v| !v.is_null());
        parse::summaries(&self.transport.query(&queries::search(), vars).await?)
    }

    pub async fn popular(&self, page: u32) -> Result<Vec<AnimeSummary>> {
        self.search(&SearchFilters::default(), page).await
    }

    pub async fn details(&self, id: u32) -> Result<AnimeDetails> {
        parse::details(&self.transport.query(&queries::details(), json!({ "id": id })).await?)
    }

    /// Anime a studio or producer worked on.
    pub async fn studio_titles(&self, name: &str, page: u32) -> Result<TitlePage> {
        parse::studio_titles(&self.transport.query(&queries::studio(), json!({ "search": name, "page": page })).await?)
    }

    /// Every season of a show, oldest first: follows PREQUEL links back to the first season, then SEQUEL links forward.
    pub async fn seasons(&self, id: u32) -> Result<Vec<AnimeSummary>> {
        let start = self.details(id).await?;
        let mut seen = vec![start.summary.id];
        let (mut before, mut after) = (Vec::new(), Vec::new());
        for (relation, found) in [("PREQUEL", &mut before), ("SEQUEL", &mut after)] {
            let mut links = start.relations.clone();
            while found.len() < MAX_SEASONS {
                let Some(next) = season_link(&links, relation).filter(|a| !seen.contains(&a.id)) else { break };
                seen.push(next.id);
                // A lookup that fails ends the chain here and keeps what was found.
                let Ok(more) = self.details(next.id).await else {
                    found.push(next);
                    break;
                };
                links = more.relations;
                found.push(next);
            }
        }
        before.reverse();
        before.push(start.summary);
        before.extend(after);
        Ok(before)
    }

    /// Episodes airing in the 7 days after `now` (unix seconds).
    pub async fn airing_this_week(&self, now: i64, page: u32) -> Result<Vec<AiringItem>> {
        self.airing_window(now, 7, page).await
    }

    async fn airing_window(&self, now: i64, days: i64, page: u32) -> Result<Vec<AiringItem>> {
        let now = time::bucket(now);
        let vars = json!({ "page": page.max(1), "from": now, "to": now + days * DAY_SECONDS });
        parse::airing_items(&self.transport.query(&queries::airing(), vars).await?)
    }

    /// Episodes that already aired, newest first.
    pub async fn latest_episodes(&self, now: i64, page: u32) -> Result<Vec<AiringItem>> {
        let vars = json!({ "page": page.max(1), "now": time::bucket(now) });
        parse::airing_items(&self.transport.query(&queries::latest(), vars).await?)
    }

    /// Every list on the Home screen, from one request.
    pub async fn home_feed(&self, now: i64) -> Result<HomeFeed> {
        let (season, year) = time::season_of(now);
        let vars = json!({ "now": time::bucket(now), "season": season, "year": year });
        let data = self.transport.query(&queries::home(), vars).await?;
        parse::home_feed(&data, time::season_label(season, year))
    }

    /// Ten curated genre and tag rows in one request.
    pub async fn category_shelves(&self) -> Result<Vec<CategoryShelf>> {
        let data = self.transport.query(&queries::categories(), json!({})).await?;
        parse::category_shelves(&data)
    }

    /// Any show from the first 40 pages of popular ones. `seed` picks which.
    /// Falls back to page 1 (typically cached) if AniList rate-limits a fresh page.
    pub async fn random(&self, seed: u64) -> Result<AnimeSummary> {
        let filters = SearchFilters { sort: Some(Sort::Popularity), ..Default::default() };
        let page = (seed % 40) as u32 + 1;
        let shows = match self.search(&filters, page).await {
            Ok(s) => s,
            Err(e) if e.kind == ErrorKind::RateLimited && page != 1 => self.search(&filters, 1).await?,
            Err(e) => return Err(e),
        };
        let len = shows.len() as u64;
        shows
            .into_iter()
            .nth(((seed / 40) % len.max(1)) as usize)
            .ok_or_else(|| CoreError::new(ErrorKind::NotFound, "No shows found"))
    }

    /// Every episode airing in the next `days` days.
    pub async fn airing_schedule(&self, now: i64, days: u32) -> Result<Vec<AiringItem>> {
        let mut all = Vec::new();
        let max_pages = AIRING_PAGES_PER_WEEK * days.div_ceil(7);
        for page in 1..=max_pages {
            let items = self.airing_window(now, days as i64, page).await?;
            let last = items.len() < AIRING_PAGE_SIZE;
            all.extend(items);
            if last {
                break;
            }
        }
        Ok(all)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::error::{CoreError, ErrorKind};
    use std::sync::Mutex;

    /// Replies with a fixed value and records what it was asked.
    struct Fake {
        reply: Result<Value>,
        seen: Mutex<Vec<Value>>,
    }

    impl Fake {
        fn ok(v: Value) -> Self {
            Self { reply: Ok(v), seen: Mutex::new(vec![]) }
        }
    }

    impl Transport for Fake {
        async fn query(&self, _q: &str, variables: Value) -> Result<Value> {
            self.seen.lock().unwrap().push(variables);
            self.reply.clone()
        }
    }

    fn page(n: u32) -> Value {
        let media: Vec<Value> = (1..=n).map(|id| json!({ "id": id, "title": { "romaji": "T" } })).collect();
        json!({ "Page": { "media": media } })
    }

    #[tokio::test]
    async fn search_sends_filters_and_sorts_by_match() {
        let api = AniList::with_transport(Fake::ok(page(2)));
        let f = SearchFilters { query: " Black Clover ".into(), year: Some(2018), ..Default::default() };
        assert_eq!(api.search(&f, 1).await.unwrap().len(), 2);
        let v = api.transport.seen.lock().unwrap()[0].clone();
        assert_eq!(v["search"], "Black Clover");
        assert_eq!(v["year"], 2018);
        assert_eq!(v["sort"][0], "SEARCH_MATCH");
        assert!(v.get("season").is_none());
        assert!(v.get("genre").is_none());
    }

    #[tokio::test]
    async fn an_explicit_sort_wins() {
        let api = AniList::with_transport(Fake::ok(page(1)));
        let f = SearchFilters { sort: Some(Sort::Score), ..Default::default() };
        api.search(&f, 1).await.unwrap();
        assert_eq!(api.transport.seen.lock().unwrap()[0]["sort"][0], "SCORE_DESC");
    }

    #[tokio::test]
    async fn home_feed_sends_the_current_season() {
        let empty = json!({ "spotlight": {}, "popular": {}, "season": {}, "updated": {}, "latest": {} });
        let api = AniList::with_transport(Fake::ok(empty));
        let feed = api.home_feed(1_796_860_800).await.unwrap(); // 2026-12-10
        assert_eq!(feed.season_label, "Fall 2026");
        let v = api.transport.seen.lock().unwrap()[0].clone();
        assert_eq!((v["season"].as_str(), v["year"].as_i64()), (Some("FALL"), Some(2026)));
    }

    #[tokio::test]
    async fn latest_episodes_use_a_bucketed_time() {
        let api = AniList::with_transport(Fake::ok(json!({ "Page": { "airingSchedules": [] } })));
        api.latest_episodes(1_805, 2).await.unwrap();
        let v = api.transport.seen.lock().unwrap()[0].clone();
        assert_eq!((v["now"].as_i64(), v["page"].as_i64()), (Some(1_800), Some(2)));
    }

    #[tokio::test]
    async fn random_picks_a_page_and_an_index_from_the_seed() {
        let api = AniList::with_transport(Fake::ok(page(3)));
        // seed 41: page 41 % 40 + 1 = 2, index (41 / 40) % 3 = 1.
        assert_eq!(api.random(41).await.unwrap().id, 2);
        assert_eq!(api.transport.seen.lock().unwrap()[0]["page"], 2);
        let empty = AniList::with_transport(Fake::ok(page(0)));
        assert_eq!(empty.random(5).await.unwrap_err().kind, ErrorKind::NotFound);
    }

    #[tokio::test]
    async fn empty_query_sorts_by_popularity() {
        let api = AniList::with_transport(Fake::ok(page(1)));
        api.popular(0).await.unwrap();
        let v = api.transport.seen.lock().unwrap()[0].clone();
        assert!(v.get("search").is_none());
        assert_eq!(v["sort"][0], "POPULARITY_DESC");
        assert_eq!(v["page"], 1);
    }

    #[tokio::test]
    async fn airing_window_is_seven_days() {
        let api = AniList::with_transport(Fake::ok(json!({ "Page": { "airingSchedules": [] } })));
        assert!(api.airing_this_week(1_000, 1).await.unwrap().is_empty());
        let v = api.transport.seen.lock().unwrap()[0].clone();
        assert_eq!(v["from"], 900);
        assert_eq!(v["to"], 900 + 604_800);
    }

    /// Replies with full pages until the last one.
    struct Paged {
        pages: Vec<usize>,
        seen: Mutex<Vec<u32>>,
    }

    impl Transport for Paged {
        async fn query(&self, _q: &str, v: Value) -> Result<Value> {
            let page = v["page"].as_u64().unwrap() as u32;
            self.seen.lock().unwrap().push(page);
            let n = self.pages.get(page as usize - 1).copied().unwrap_or(0);
            let rows: Vec<Value> = (0..n)
                .map(|i| json!({ "episode": 1, "airingAt": i, "media": { "id": page * 100 + i as u32, "title": { "romaji": "T" } } }))
                .collect();
            Ok(json!({ "Page": { "airingSchedules": rows } }))
        }
    }

    #[tokio::test]
    async fn airing_schedule_reads_pages_until_a_short_one() {
        let api = AniList::with_transport(Paged { pages: vec![50, 50, 3], seen: Mutex::new(vec![]) });
        assert_eq!(api.airing_schedule(0, 7).await.unwrap().len(), 103);
        assert_eq!(*api.transport.seen.lock().unwrap(), vec![1, 2, 3]);
    }

    #[tokio::test]
    async fn airing_schedule_stops_at_the_page_limit() {
        let api = AniList::with_transport(Paged { pages: vec![50; 20], seen: Mutex::new(vec![]) });
        assert_eq!(api.airing_schedule(0, 7).await.unwrap().len(), 300);
        assert_eq!(api.transport.seen.lock().unwrap().len(), 6);
    }

    #[tokio::test]
    async fn a_longer_schedule_reads_more_pages() {
        let api = AniList::with_transport(Paged { pages: vec![50; 40], seen: Mutex::new(vec![]) });
        assert_eq!(api.airing_schedule(0, 14).await.unwrap().len(), 600);
    }

    #[tokio::test]
    async fn details_passes_the_id() {
        let api = AniList::with_transport(Fake::ok(json!({ "Media": { "id": 9, "title": { "romaji": "X" } } })));
        assert_eq!(api.details(9).await.unwrap().summary.id, 9);
        assert_eq!(api.transport.seen.lock().unwrap()[0]["id"], 9);
    }

    #[test]
    fn only_series_count_as_seasons() {
        use crate::model::Related;
        let show = |id, format: &str| AnimeSummary { id, format: Some(format.into()), ..AnimeSummary::default() };
        let links = vec![
            Related { relation: "SEQUEL".into(), anime: show(1, "MOVIE") },
            Related { relation: "SEQUEL".into(), anime: show(2, "TV") },
            Related { relation: "SIDE_STORY".into(), anime: show(3, "TV") },
        ];
        assert_eq!(season_link(&links, "SEQUEL").map(|a| a.id), Some(2));
        assert_eq!(season_link(&links, "PREQUEL"), None);
    }

    #[tokio::test]
    async fn transport_errors_pass_through() {
        let fake = Fake { reply: Err(CoreError::new(ErrorKind::RateLimited, "slow down")), seen: Mutex::new(vec![]) };
        let api = AniList::with_transport(fake);
        assert_eq!(api.popular(1).await.unwrap_err().kind, ErrorKind::RateLimited);
    }
}
