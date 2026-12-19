use crate::error::Result;
use crate::model::AnimeSummary;
use serde::{Deserialize, Serialize};

/// A release a user can pick for an episode.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Candidate {
    pub label: String,
    pub quality: String,
    pub size_bytes: u64,
    pub seeders: u32,
    pub magnet: String,
    /// Subtitle kinds the release name states, such as "SRT" or "Multi-sub".
    #[serde(default)]
    pub subtitles: Vec<String>,
    /// "H.264" or "H.265" for movies and shows. Empty when unknown, as for anime.
    #[serde(default)]
    pub codec: String,
}

/// Anything that can find releases for an anime episode.
#[allow(async_fn_in_trait)]
pub trait SourceProvider {
    fn name(&self) -> &str;
    async fn search(&self, anime: &AnimeSummary, episode: u32) -> Result<Vec<Candidate>>;
}

/// Resolution in lines, from labels like "1080p" or "2160P". Unknown gives 0.
fn quality_rank(quality: &str) -> u32 {
    let digits: String = quality.chars().skip_while(|c| !c.is_ascii_digit()).take_while(char::is_ascii_digit).collect();
    digits.parse().unwrap_or(0)
}

/// Most releases kept for each quality.
pub const MIRRORS_PER_QUALITY: usize = 5;

/// Releases for an episode: highest quality first, and within a quality the smallest file first (it loads fastest).
/// Only the best seeded few of each quality are kept, so the smallest is never a dead one.
pub async fn releases<P: SourceProvider>(provider: &P, anime: &AnimeSummary, episode: u32) -> Result<Vec<Candidate>> {
    let mut list = provider.search(anime, episode).await?;
    list.sort_by(|a, b| {
        quality_rank(&b.quality).cmp(&quality_rank(&a.quality)).then(b.seeders.cmp(&a.seeders))
    });
    // Only the best seeded few of each quality are worth showing.
    let mut shown: std::collections::HashMap<String, usize> = std::collections::HashMap::new();
    // Anime and HTTP/HLS providers keep every release found. Torrentio keeps the best seeded few.
    let is_direct_provider = matches!(provider.name(), "Seisen" | "Hls" | "StremioHttp" | "Consumet");
    let cap = if is_direct_provider { usize::MAX } else { MIRRORS_PER_QUALITY };
    list.retain(|c| {
        let n = shown.entry(format!("{}|{}", c.quality, c.codec)).or_insert(0);
        *n += 1;
        *n <= cap
    });
    // A size of 0 means unknown, which goes last.
    let size = |c: &Candidate| if c.size_bytes == 0 { u64::MAX } else { c.size_bytes };
    // Raws, packs and nearly dead ones go last, so the first pick is always a normal release.
    // A movie or show release that does not name its codec is also a second choice.
    let unnamed_counts = !is_direct_provider;
    let weak = |c: &Candidate| c.seeders < 3 || c.subtitles.iter().any(|t| t == "Raw" || t == "Batch") || (unnamed_counts && c.codec.is_empty());
    list.sort_by(|a, b| weak(a).cmp(&weak(b)).then(quality_rank(&b.quality).cmp(&quality_rank(&a.quality))).then(size(a).cmp(&size(b))).then(b.seeders.cmp(&a.seeders)));
    Ok(list)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn c(quality: &str, seeders: u32) -> Candidate {
        sized(quality, seeders, 1)
    }

    fn sized(quality: &str, seeders: u32, size: u64) -> Candidate {
        Candidate { label: format!("{quality}/{seeders}"), quality: quality.into(), size_bytes: size, seeders, magnet: String::new(), subtitles: Vec::new(), codec: String::new() }
    }

    struct Fixed(Vec<Candidate>);

    impl SourceProvider for Fixed {
        fn name(&self) -> &str {
            "fixed"
        }
        async fn search(&self, _: &AnimeSummary, _: u32) -> Result<Vec<Candidate>> {
            Ok(self.0.clone())
        }
    }

    fn anime() -> AnimeSummary {
        AnimeSummary { id: 1, title: "T".into(), ..Default::default() }
    }

    #[test]
    fn ranks_quality_labels() {
        assert_eq!(quality_rank("1080p"), 1080);
        assert_eq!(quality_rank("WEB 720P"), 720);
        assert_eq!(quality_rank("unknown"), 0);
    }

    #[tokio::test]
    async fn keeps_the_five_best_seeded_of_each_quality() {
        let mut all: Vec<Candidate> = (1..=8).map(|n| c("1080p", n)).collect();
        all.extend((1..=2).map(|n| c("720p", n)));
        let list = releases(&Fixed(all), &anime(), 1).await.unwrap();
        let seeds = |q: &str| list.iter().filter(|x| x.quality == q).map(|x| x.seeders).collect::<Vec<_>>();
        assert_eq!(seeds("1080p").len(), 5);
        assert!(seeds("1080p").iter().all(|n| *n >= 4));
        assert_eq!(seeds("720p").len(), 2);
    }

    #[tokio::test]
    async fn sorts_by_quality_then_smallest_size() {
        let provider = Fixed(vec![sized("720p", 50, 300), sized("1080p", 3, 900), sized("1080p", 20, 1400), sized("1080p", 9, 700), c("480p", 99), c("?", 500)]);
        let labels: Vec<String> = releases(&provider, &anime(), 1).await.unwrap().into_iter().map(|x| x.label).collect();
        assert_eq!(labels, ["1080p/9", "1080p/3", "1080p/20", "720p/50", "480p/99", "?/500"]);
    }

    #[tokio::test]
    async fn a_dead_small_file_is_not_put_first() {
        // Ten files: the tiny one has the fewest seeders, so it is cut before sorting by size.
        let mut all: Vec<Candidate> = (1..=9).map(|n| sized("1080p", n * 10, 1000 + n as u64)).collect();
        all.push(sized("1080p", 0, 10));
        let list = releases(&Fixed(all), &anime(), 1).await.unwrap();
        assert!(list.iter().all(|x| x.seeders > 0));
    }
}
