//! AniList JSON to core models.

use crate::error::{CoreError, ErrorKind, Result};
use crate::model::{
    Airing, AiringItem, AnimeDetails, AnimeSummary, CategoryShelf, EpisodeInfo, ExternalLink, HomeFeed, Related, TitlePage,
};
use serde_json::Value;

fn str_of(v: &Value, key: &str) -> Option<String> {
    v.get(key).and_then(Value::as_str).filter(|s| !s.is_empty()).map(String::from)
}

fn num_of(v: &Value, key: &str) -> Option<u32> {
    v.get(key).and_then(Value::as_u64).and_then(|n| u32::try_from(n).ok())
}

fn list<'a>(v: &'a Value, key: &str) -> &'a [Value] {
    v.get(key).and_then(Value::as_array).map_or(&[], Vec::as_slice)
}

pub fn summary(m: &Value) -> Result<AnimeSummary> {
    let id = num_of(m, "id").ok_or_else(|| CoreError::new(ErrorKind::Network, "AniList sent an anime without an id"))?;
    let titles = m.get("title").unwrap_or(&Value::Null);
    let (english, romaji) = (str_of(titles, "english"), str_of(titles, "romaji"));
    let cover = m.get("coverImage").unwrap_or(&Value::Null);
    Ok(AnimeSummary {
        id,
        title: english.clone().or_else(|| romaji.clone()).unwrap_or_else(|| "Untitled".to_string()),
        // The subtitle is only useful when it differs from the title.
        title_romaji: romaji.filter(|r| Some(r) != english.as_ref()).filter(|_| english.is_some()),
        // The biggest cover AniList has. The small one is about 230 px wide and looks soft on a phone.
        cover_url: str_of(cover, "extraLarge").or_else(|| str_of(cover, "large")),
        cover_color: str_of(cover, "color"),
        format: str_of(m, "format"),
        episodes: num_of(m, "episodes"),
        status: str_of(m, "status"),
        score: num_of(m, "averageScore"),
        season: str_of(m, "season"),
        year: num_of(m, "seasonYear"),
        banner_url: str_of(m, "bannerImage"),
        synopsis: str_of(m, "description").map(|d| clean_html(&d)).filter(|d| !d.is_empty()),
        genres: list(m, "genres").iter().filter_map(|g| g.as_str().map(String::from)).collect(),
    })
}

/// Shows in `{ media: [...] }`.
fn summaries_in(page: &Value) -> Result<Vec<AnimeSummary>> {
    list(page, "media").iter().map(summary).collect()
}

pub fn summaries(data: &Value) -> Result<Vec<AnimeSummary>> {
    summaries_in(&data["Page"])
}

/// Episodes in `{ airingSchedules: [...] }`. Adult titles are skipped.
fn airing_in(page: &Value) -> Result<Vec<AiringItem>> {
    let mut items = Vec::new();
    for s in list(page, "airingSchedules") {
        let media = &s["media"];
        if media.get("isAdult").and_then(Value::as_bool) == Some(true) {
            continue;
        }
        items.push(AiringItem {
            anime: summary(media)?,
            airing: Airing {
                episode: num_of(s, "episode").unwrap_or(0),
                airs_at: s.get("airingAt").and_then(Value::as_i64).unwrap_or(0),
            },
        });
    }
    Ok(items)
}

pub fn airing_items(data: &Value) -> Result<Vec<AiringItem>> {
    airing_in(&data["Page"])
}

pub fn home_feed(data: &Value, season_label: String) -> Result<HomeFeed> {
    Ok(HomeFeed {
        // The carousel needs art. Shows without a banner are left out.
        spotlight: summaries_in(&data["spotlight"])?.into_iter().filter(|a| a.banner_url.is_some()).collect(),
        popular: summaries_in(&data["popular"])?,
        trending: summaries_in(&data["trending"])?,
        top_rated: summaries_in(&data["top_rated"])?,
        movies: summaries_in(&data["movies"])?,
        upcoming: summaries_in(&data["upcoming"])?,
        this_season: summaries_in(&data["season"])?,
        season_label,
        recently_updated: summaries_in(&data["updated"])?,
        latest_episodes: airing_in(&data["latest"])?,
    })
}

pub fn category_shelves(data: &Value) -> Result<Vec<CategoryShelf>> {
    const SPECS: &[(&str, &str, &str, &str)] = &[
        ("action", "Action", "genre", "Action"),
        ("fantasy", "Fantasy", "genre", "Fantasy"),
        ("isekai", "Isekai", "tag", "Isekai"),
        ("romance", "Romance", "genre", "Romance"),
        ("comedy", "Comedy", "genre", "Comedy"),
        ("sci_fi", "Sci-Fi", "genre", "Sci-Fi"),
        ("adventure", "Adventure", "genre", "Adventure"),
        ("thriller", "Thriller", "genre", "Thriller"),
        ("slice_of_life", "Slice of Life", "genre", "Slice of Life"),
        ("shounen", "Shounen", "tag", "Shounen"),
    ];
    let mut shelves = Vec::with_capacity(SPECS.len());
    for &(id, title, kind, value) in SPECS {
        let items = summaries_in(&data[id])?;
        if !items.is_empty() {
            shelves.push(CategoryShelf { id: id.into(), title: title.into(), kind: kind.into(), value: value.into(), items });
        }
    }
    Ok(shelves)
}

pub fn details(data: &Value) -> Result<AnimeDetails> {
    let m = &data["Media"];
    if m.is_null() {
        return Err(CoreError::new(ErrorKind::NotFound, "Anime not found"));
    }
    let summary = summary(m)?;
    let next_airing = m.get("nextAiringEpisode").filter(|n| !n.is_null()).and_then(|n| {
        Some(Airing { episode: num_of(n, "episode")?, airs_at: n.get("airingAt")?.as_i64()? })
    });
    let duration = num_of(m, "duration");
    let streaming = list(m, "streamingEpisodes");

    let aired_count = match (&next_airing, summary.episodes) {
        (Some(n), _) => n.episode.saturating_sub(1),
        (None, Some(total)) => total,
        (None, None) => 0,
    };
    let listed = summary.episodes.unwrap_or(aired_count);
    let episode_list = (1..=listed)
        .map(|number| {
            let extra = streaming.iter().find(|e| episode_number(e) == Some(number));
            EpisodeInfo {
                number,
                title: extra.and_then(episode_title),
                duration_min: duration,
                thumb_url: extra.and_then(|e| str_of(e, "thumbnail")),
                aired: number <= aired_count,
            }
        })
        .collect();

    let external_links = list(m, "externalLinks")
        .iter()
        .filter(|l| l.get("type").and_then(Value::as_str) == Some("STREAMING"))
        .filter_map(|l| Some(ExternalLink { site: str_of(l, "site")?, url: str_of(l, "url")? }))
        .collect();

    let (mut studios, mut producers) = (Vec::new(), Vec::new());
    for edge in list(&m["studios"], "edges") {
        let node = &edge["node"];
        let Some(name) = str_of(node, "name") else { continue };
        if node.get("isAnimationStudio").and_then(Value::as_bool) == Some(true) {
            studios.push(name);
        } else {
            producers.push(name);
        }
    }

    let mut relations = Vec::new();
    for edge in list(&m["relations"], "edges") {
        let node = &edge["node"];
        if node.get("type").and_then(Value::as_str) != Some("ANIME") {
            continue;
        }
        relations.push(Related { relation: str_of(edge, "relationType").unwrap_or_default(), anime: summary_of(node)? });
    }

    let mut recommendations = Vec::new();
    for node in list(&m["recommendations"], "nodes") {
        let media = &node["mediaRecommendation"];
        if !media.is_null() {
            recommendations.push(summary_of(media)?);
        }
    }

    Ok(AnimeDetails {
        summary,
        next_airing,
        episode_list,
        external_links,
        studios,
        producers,
        cast: Vec::new(),
        directors: Vec::new(),
        writers: Vec::new(),
        networks: Vec::new(),
        country: None,
        awards: None,
        trailer_url: trailer_url(&m["trailer"]),
        mal_id: m["idMal"].as_u64().map(|n| n as u32),
        start_date: start_date(&m["startDate"]),
        relations,
        recommendations,
    })
}

/// The anime of one studio or producer. Adult titles are left out.
pub fn studio_titles(data: &Value) -> Result<TitlePage> {
    let media = &data["Studio"]["media"];
    let items = list(media, "nodes")
        .iter()
        .filter(|n| n["isAdult"].as_bool() != Some(true) && n["type"].as_str() != Some("MANGA"))
        .map(summary_of)
        .collect::<Result<Vec<_>>>()?;
    Ok(TitlePage { items, more: media["pageInfo"]["hasNextPage"].as_bool() == Some(true) })
}

fn summary_of(node: &Value) -> Result<AnimeSummary> {
    summary(node)
}

fn trailer_url(t: &Value) -> Option<String> {
    let id = str_of(t, "id")?;
    match str_of(t, "site")?.as_str() {
        "youtube" => Some(format!("https://www.youtube.com/watch?v={id}")),
        "dailymotion" => Some(format!("https://www.dailymotion.com/video/{id}")),
        _ => None,
    }
}

/// "2026-09-27", or just "2026" when AniList only knows the year.
fn start_date(d: &Value) -> Option<String> {
    let year = num_of(d, "year")?;
    match (num_of(d, "month"), num_of(d, "day")) {
        (Some(m), Some(day)) => Some(format!("{year:04}-{m:02}-{day:02}")),
        _ => Some(format!("{year:04}")),
    }
}

/// "Episode 3 - Title" gives 3.
fn episode_number(e: &Value) -> Option<u32> {
    let t = e.get("title")?.as_str()?;
    let rest = t.strip_prefix("Episode ")?;
    rest.split(|c: char| !c.is_ascii_digit()).next()?.parse().ok()
}

/// "Episode 3 - Title" gives "Title".
fn episode_title(e: &Value) -> Option<String> {
    let t = e.get("title")?.as_str()?;
    let (_, title) = t.split_once(" - ")?;
    Some(title.trim().to_string()).filter(|s| !s.is_empty())
}

/// Synopsis text without tags. `<br>` becomes a line break.
pub fn clean_html(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut tag = String::new();
    let mut in_tag = false;
    for c in s.chars() {
        match (in_tag, c) {
            (false, '<') => {
                in_tag = true;
                tag.clear();
            }
            (true, '>') => {
                in_tag = false;
                if tag.trim_start_matches('/').to_ascii_lowercase().starts_with("br") {
                    out.push('\n');
                }
            }
            (true, _) => tag.push(c),
            (false, _) => out.push(c),
        }
    }
    out.replace("&amp;", "&").replace("&quot;", "\"").replace("&#039;", "'").trim().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn media(id: u32) -> Value {
        json!({
            "id": id,
            "title": { "romaji": "Black Clover", "english": null },
            "coverImage": { "large": "http://img/1.jpg", "color": "#e4865d" },
            "format": "TV", "episodes": 12, "status": "RELEASING",
            "averageScore": 82, "season": "WINTER", "seasonYear": 2018
        })
    }

    #[test]
    fn summary_reads_fields_and_falls_back_to_romaji() {
        let s = summary(&media(7)).unwrap();
        assert_eq!(s.id, 7);
        assert_eq!(s.title, "Black Clover");
        assert_eq!(s.title_romaji, None);
        assert_eq!(s.cover_color.as_deref(), Some("#e4865d"));
        assert_eq!(s.episodes, Some(12));
        assert_eq!(s.score, Some(82));
        assert_eq!(s.year, Some(2018));
        assert!(s.genres.is_empty() && s.banner_url.is_none() && s.synopsis.is_none());
    }

    #[test]
    fn summary_keeps_the_romaji_subtitle_only_when_it_differs() {
        let s = summary(&json!({ "id": 1, "title": { "romaji": "Tensei", "english": "Reincarnated" } })).unwrap();
        assert_eq!((s.title.as_str(), s.title_romaji.as_deref()), ("Reincarnated", Some("Tensei")));
        let same = summary(&json!({ "id": 1, "title": { "romaji": "Same", "english": "Same" } })).unwrap();
        assert_eq!(same.title_romaji, None);
        assert!(summary(&json!({ "title": {} })).is_err());
    }

    #[test]
    fn summary_reads_the_rich_fields() {
        let mut m = media(1);
        m["bannerImage"] = json!("http://img/banner.jpg");
        m["description"] = json!("One.<br>Two &amp; three");
        m["genres"] = json!(["Action", "Fantasy"]);
        let s = summary(&m).unwrap();
        assert_eq!(s.banner_url.as_deref(), Some("http://img/banner.jpg"));
        assert_eq!(s.synopsis.as_deref(), Some("One.\nTwo & three"));
        assert_eq!(s.genres, ["Action", "Fantasy"]);
    }

    #[test]
    fn summaries_reads_a_page() {
        let data = json!({ "Page": { "media": [media(1), media(2)] } });
        assert_eq!(summaries(&data).unwrap().len(), 2);
        assert!(summaries(&json!({})).unwrap().is_empty());
    }

    #[test]
    fn airing_items_skip_adult_titles() {
        let mut adult = media(2);
        adult["isAdult"] = json!(true);
        let data = json!({ "Page": { "airingSchedules": [
            { "episode": 5, "airingAt": 1000, "media": media(1) },
            { "episode": 1, "airingAt": 2000, "media": adult }
        ] } });
        let items = airing_items(&data).unwrap();
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].airing, Airing { episode: 5, airs_at: 1000 });
    }

    #[test]
    fn home_feed_reads_every_list_and_drops_spotlight_without_a_banner() {
        let mut with_banner = media(1);
        with_banner["bannerImage"] = json!("http://b");
        let data = json!({
            "spotlight": { "media": [with_banner, media(2)] },
            "popular": { "media": [media(3)] },
            "season": { "media": [media(4), media(5)] },
            "updated": { "media": [] },
            "latest": { "airingSchedules": [{ "episode": 2, "airingAt": 9, "media": media(6) }] },
        });
        let f = home_feed(&data, "Fall 2026".into()).unwrap();
        assert_eq!(f.spotlight.len(), 1);
        assert_eq!((f.popular.len(), f.this_season.len(), f.recently_updated.len()), (1, 2, 0));
        assert_eq!(f.latest_episodes[0].airing.episode, 2);
        assert_eq!(f.season_label, "Fall 2026");
    }

    #[test]
    fn details_builds_episodes_for_an_airing_show() {
        let mut m = media(1);
        m["episodes"] = json!(12);
        m["duration"] = json!(24);
        m["description"] = json!("Line one.<br><br>Line &amp; two.");
        m["genres"] = json!(["Action"]);
        m["nextAiringEpisode"] = json!({ "episode": 4, "airingAt": 5000 });
        m["streamingEpisodes"] = json!([{ "title": "Episode 2 - The Mage", "thumbnail": "http://t/2.jpg" }]);
        m["externalLinks"] = json!([
            { "site": "Crunchyroll", "url": "http://cr", "type": "STREAMING" },
            { "site": "Twitter", "url": "http://tw", "type": "SOCIAL" }
        ]);
        let d = details(&json!({ "Media": m })).unwrap();
        assert_eq!(d.episode_list.len(), 12);
        assert!(d.episode_list[2].aired);
        assert!(!d.episode_list[3].aired);
        assert_eq!(d.episode_list[1].title.as_deref(), Some("The Mage"));
        assert_eq!(d.episode_list[1].thumb_url.as_deref(), Some("http://t/2.jpg"));
        assert_eq!(d.episode_list[0].duration_min, Some(24));
        assert_eq!(d.next_airing, Some(Airing { episode: 4, airs_at: 5000 }));
        assert_eq!(d.external_links, vec![ExternalLink { site: "Crunchyroll".into(), url: "http://cr".into() }]);
        assert_eq!(d.summary.synopsis.as_deref(), Some("Line one.\n\nLine & two."));
        assert_eq!(d.summary.genres, ["Action"]);
    }

    #[test]
    fn details_reads_studios_trailer_date_relations_and_recommendations() {
        let mut m = media(1);
        m["startDate"] = json!({ "year": 2026, "month": 9, "day": 27 });
        m["trailer"] = json!({ "id": "abc", "site": "youtube" });
        m["studios"] = json!({ "edges": [
            { "isMain": true, "node": { "name": "J.C.Staff", "isAnimationStudio": true } },
            { "isMain": false, "node": { "name": "Pony Canyon", "isAnimationStudio": false } }
        ] });
        m["relations"] = json!({ "edges": [
            { "relationType": "SEQUEL", "node": { "id": 2, "title": { "romaji": "S2" }, "type": "ANIME" } },
            { "relationType": "ADAPTATION", "node": { "id": 3, "title": { "romaji": "Manga" }, "type": "MANGA" } }
        ] });
        m["recommendations"] = json!({ "nodes": [
            { "mediaRecommendation": { "id": 4, "title": { "romaji": "Rec" } } },
            { "mediaRecommendation": null }
        ] });
        let d = details(&json!({ "Media": m })).unwrap();
        assert_eq!((d.studios, d.producers), (vec!["J.C.Staff".to_string()], vec!["Pony Canyon".to_string()]));
        assert_eq!(d.trailer_url.as_deref(), Some("https://www.youtube.com/watch?v=abc"));
        assert_eq!(d.start_date.as_deref(), Some("2026-09-27"));
        assert_eq!(d.relations.len(), 1);
        assert_eq!((d.relations[0].relation.as_str(), d.relations[0].anime.id), ("SEQUEL", 2));
        assert_eq!(d.recommendations.len(), 1);
    }

    #[test]
    fn start_date_and_trailer_handle_gaps() {
        assert_eq!(start_date(&json!({ "year": 2020, "month": null, "day": null })).as_deref(), Some("2020"));
        assert_eq!(start_date(&json!({ "year": null })), None);
        assert_eq!(trailer_url(&json!({ "id": "x", "site": "vimeo" })), None);
        assert_eq!(trailer_url(&Value::Null), None);
    }

    #[test]
    fn details_for_a_finished_show_has_every_episode_aired() {
        let d = details(&json!({ "Media": media(1) })).unwrap();
        assert!(d.episode_list.iter().all(|e| e.aired));
    }

    #[test]
    fn details_with_unknown_count_lists_aired_episodes_only() {
        let mut m = media(1);
        m["episodes"] = Value::Null;
        m["nextAiringEpisode"] = json!({ "episode": 3, "airingAt": 5000 });
        let d = details(&json!({ "Media": m })).unwrap();
        assert_eq!(d.episode_list.len(), 2);
    }

    #[test]
    fn missing_media_is_not_found() {
        assert_eq!(details(&json!({ "Media": null })).unwrap_err().kind, ErrorKind::NotFound);
    }
}
