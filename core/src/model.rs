//! Types shared with both UIs.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct AnimeSummary {
    pub id: u32,
    pub title: String,
    /// The other title (romaji), when `title` is the English one.
    #[serde(default)]
    pub title_romaji: Option<String>,
    pub cover_url: Option<String>,
    pub cover_color: Option<String>,
    pub format: Option<String>,
    pub episodes: Option<u32>,
    pub status: Option<String>,
    pub score: Option<u32>,
    pub season: Option<String>,
    pub year: Option<u32>,
    /// The next three are only filled by queries that ask for them (Home, Schedule, Details).
    #[serde(default)]
    pub banner_url: Option<String>,
    #[serde(default)]
    pub synopsis: Option<String>,
    #[serde(default)]
    pub genres: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Airing {
    pub episode: u32,
    /// Unix seconds.
    pub airs_at: i64,
}

/// An episode airing in the schedule, with its show.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AiringItem {
    pub anime: AnimeSummary,
    pub airing: Airing,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EpisodeInfo {
    pub number: u32,
    pub title: Option<String>,
    pub duration_min: Option<u32>,
    pub thumb_url: Option<String>,
    pub aired: bool,
}

/// Official "where to watch" page.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExternalLink {
    pub site: String,
    pub url: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AnimeDetails {
    pub summary: AnimeSummary,
    pub next_airing: Option<Airing>,
    pub episode_list: Vec<EpisodeInfo>,
    pub external_links: Vec<ExternalLink>,
    pub studios: Vec<String>,
    pub producers: Vec<String>,
    /// Movies and shows only, as are the fields down to `awards`.
    #[serde(default)]
    pub cast: Vec<String>,
    #[serde(default)]
    pub directors: Vec<String>,
    #[serde(default)]
    pub writers: Vec<String>,
    #[serde(default)]
    pub networks: Vec<String>,
    #[serde(default)]
    pub country: Option<String>,
    #[serde(default)]
    pub awards: Option<String>,
    pub trailer_url: Option<String>,
    /// MyAnimeList id, used to look up skip times.
    #[serde(default)]
    pub mal_id: Option<u32>,
    /// ISO date, such as "2026-09-27".
    pub start_date: Option<String>,
    pub relations: Vec<Related>,
    pub recommendations: Vec<AnimeSummary>,
}

/// A related show, such as a sequel or prequel.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Related {
    /// AniList relation, such as SEQUEL or PREQUEL.
    pub relation: String,
    pub anime: AnimeSummary,
}

/// Everything the Home screen shows, in one request.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HomeFeed {
    pub spotlight: Vec<AnimeSummary>,
    pub popular: Vec<AnimeSummary>,
    #[serde(default)]
    pub trending: Vec<AnimeSummary>,
    #[serde(default)]
    pub top_rated: Vec<AnimeSummary>,
    #[serde(default)]
    pub movies: Vec<AnimeSummary>,
    #[serde(default)]
    pub upcoming: Vec<AnimeSummary>,
    pub this_season: Vec<AnimeSummary>,
    pub season_label: String,
    pub recently_updated: Vec<AnimeSummary>,
    pub latest_episodes: Vec<AiringItem>,
}

/// One curated category row (e.g. Action, Isekai, Shounen) with its filter target for "See all".
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CategoryShelf {
    pub id: String,
    pub title: String,
    /// Filter dimension: "genre" or "tag".
    pub kind: String,
    pub value: String,
    pub items: Vec<AnimeSummary>,
}

/// How a list of shows is ordered.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Sort {
    Popularity,
    Trending,
    Score,
    Title,
    Newest,
}

impl Sort {
    /// The AniList `MediaSort` value.
    pub fn anilist(self) -> &'static str {
        match self {
            Self::Popularity => "POPULARITY_DESC",
            Self::Trending => "TRENDING_DESC",
            Self::Score => "SCORE_DESC",
            Self::Title => "TITLE_ROMAJI",
            Self::Newest => "START_DATE_DESC",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum WatchStatus {
    Watching,
    Planned,
    Completed,
    Dropped,
}

impl WatchStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Watching => "watching",
            Self::Planned => "planned",
            Self::Completed => "completed",
            Self::Dropped => "dropped",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "watching" => Some(Self::Watching),
            "planned" => Some(Self::Planned),
            "completed" => Some(Self::Completed),
            "dropped" => Some(Self::Dropped),
            _ => None,
        }
    }
}

/// One entry on the watchlist.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WatchEntry {
    pub anime: AnimeSummary,
    pub status: WatchStatus,
    pub episodes_watched: u32,
    /// Unix seconds.
    pub updated_at: i64,
}

/// Where the user stopped in one episode.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Progress {
    pub anime_id: u32,
    pub episode: u32,
    pub position_s: f64,
    pub duration_s: f64,
    pub finished: bool,
    /// Unix seconds.
    pub watched_at: i64,
}

/// What the Home hero offers to resume.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ContinueItem {
    pub anime: AnimeSummary,
    pub episode: u32,
    pub position_s: f64,
    pub duration_s: f64,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn status_round_trips() {
        for s in [WatchStatus::Watching, WatchStatus::Planned, WatchStatus::Completed, WatchStatus::Dropped] {
            assert_eq!(WatchStatus::parse(s.as_str()), Some(s));
        }
        assert_eq!(WatchStatus::parse("nope"), None);
    }
}

/// One page of the titles a studio, company or person worked on.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct TitlePage {
    pub items: Vec<AnimeSummary>,
    pub more: bool,
}
