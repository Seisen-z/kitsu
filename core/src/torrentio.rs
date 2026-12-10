//! Releases for movies and TV series. Torrentio gathers torrents from several sites
//! (1337x among them) and returns the info hash for each.

use crate::cinema::{imdb_id, split_episode, JsonSource, HttpJson};
use crate::error::Result;
use crate::model::AnimeSummary;
use crate::source::{Candidate, SourceProvider};
use serde_json::Value;

/// Most releases kept per title.
const MAX_RELEASES: usize = 60;
const API: &str = "https://torrentio.strem.fun";
/// Added to every magnet so peers can be found even when Torrentio lists no trackers.
const TRACKERS: [&str; 4] = [
    "udp://tracker.opentrackr.org:1337/announce",
    "udp://open.stealth.si:80/announce",
    "udp://tracker.torrent.eu.org:451/announce",
    "udp://exodus.desync.com:6969/announce",
];

pub struct TorrentioProvider<S: JsonSource = HttpJson> {
    source: S,
}

impl TorrentioProvider<HttpJson> {
    pub fn new() -> Self {
        Self { source: HttpJson::new() }
    }
}

impl Default for TorrentioProvider<HttpJson> {
    fn default() -> Self {
        Self::new()
    }
}

impl<S: JsonSource> TorrentioProvider<S> {
    pub fn with_source(source: S) -> Self {
        Self { source }
    }
}

impl<S: JsonSource> SourceProvider for TorrentioProvider<S> {
    fn name(&self) -> &str {
        "Kitsu"
    }

    async fn search(&self, anime: &AnimeSummary, episode: u32) -> Result<Vec<Candidate>> {
        let imdb = imdb_id(anime.id);
        let url = if anime.format.as_deref() == Some("MOVIE") {
            format!("{API}/stream/movie/{imdb}.json")
        } else {
            let (season, number) = split_episode(episode);
            format!("{API}/stream/series/{imdb}:{season}:{number}.json")
        };
        let body = self.source.get(&url).await?;
        let mut list: Vec<Candidate> = body["streams"].as_array().into_iter().flatten().filter_map(candidate).collect();
        list.retain(|c| is_bluray(&c.label));
        // The video player cannot decode Dolby or DTS sound, so releases with other sound come first and, when any exist, alone.
        if list.iter().any(|c| !has_unplayable_audio(&c.label)) {
            list.retain(|c| !has_unplayable_audio(&c.label));
        }
        keep_fast_starters(&mut list);
        // Torrentio can return hundreds. The best seeded are plenty.
        list.sort_by(|a, b| b.seeders.cmp(&a.seeders));
        list.truncate(MAX_RELEASES);
        Ok(list)
    }
}

fn candidate(s: &Value) -> Option<Candidate> {
    let hash = s["infoHash"].as_str()?;
    let title = s["title"].as_str()?;
    let label = title.lines().next()?.trim().to_string();
    let codec = codec_of(s, &label)?.to_string();
    let quality = quality_of(s["name"].as_str().unwrap_or(""), &label);
    let seeders = after(title, "👤").and_then(|t| t.split_whitespace().next()?.parse().ok()).unwrap_or(0);
    let size_bytes = after(title, "💾").and_then(size).unwrap_or(0);
    Some(Candidate { label: label.clone(), quality, size_bytes, seeders, magnet: magnet(hash, &label, s), subtitles: Vec::new(), codec })
}

/// True for video that is heavy to decode: H.265 (x265, HEVC), 10-bit, HDR, Dolby Vision or AV1.
fn is_heavy_video(label: &str) -> bool {
    const HEAVY: [&str; 12] = ["x265", "h265", "hevc", "10bit", "hi10p", "hdr", "hdr10", "hdr10plus", "dv", "dovi", "av1", "uhd"];
    let lower = label.to_lowercase();
    let words: Vec<&str> = lower.split(|c: char| !c.is_ascii_alphanumeric()).filter(|w| !w.is_empty()).collect();
    words.iter().any(|w| HEAVY.contains(w)) || words.windows(2).any(|w| w == ["h", "265"] || w == ["10", "bit"])
}

/// True when the release name says the video is H.264 (x264, H.264, AVC).
fn names_h264(label: &str) -> bool {
    let lower = label.to_lowercase();
    let words: Vec<&str> = lower.split(|c: char| !c.is_ascii_alphanumeric()).filter(|w| !w.is_empty()).collect();
    words.iter().any(|w| ["x264", "h264", "avc"].contains(w)) || words.windows(2).any(|w| w == ["h", "264"])
}

/// The video codec: "H.265" for heavy video (x265, HEVC, 10-bit, HDR, Dolby Vision, AV1, UHD), "H.264" for plain
/// H.264, and `None` when nothing says. The release name, file name and Torrentio's own tags are all read,
/// because the codec is often only in one of them.
fn codec_of(s: &Value, label: &str) -> Option<&'static str> {
    let hints = &s["behaviorHints"];
    let all = format!("{label} {} {} {}", hints["filename"].as_str().unwrap_or(""), hints["bingeGroup"].as_str().unwrap_or(""), s["name"].as_str().unwrap_or(""));
    if is_heavy_video(&all) {
        Some("H.265")
    } else {
        names_h264(&all).then_some("H.264")
    }
}

/// Biggest size worth streaming, by quality. Remuxes of 40 GB take minutes to start; a 8 GB encode starts at once.
fn size_cap(quality: &str) -> u64 {
    const GB: u64 = 1 << 30;
    match quality {
        "2160p" => 25 * GB,
        "1080p" => 12 * GB,
        _ => 6 * GB,
    }
}

/// In each quality and codec, keeps the releases that start fast: well seeded and not huge.
/// A rule is skipped when it would leave that quality with nothing.
fn keep_fast_starters(list: &mut Vec<Candidate>) {
    let group = |c: &Candidate| format!("{}|{}", c.quality, c.codec);
    let groups: std::collections::HashSet<String> = list.iter().map(group).collect();
    for g in groups {
        let fits = |c: &Candidate| group(c) != g || c.size_bytes <= size_cap(&c.quality);
        if list.iter().any(|c| group(c) == g && fits(c)) {
            list.retain(fits);
        }
        let seeded = |c: &Candidate| group(c) != g || c.seeders >= 5;
        if list.iter().any(|c| group(c) == g && seeded(c)) {
            list.retain(seeded);
        }
    }
}

/// True for releases taken from a Blu-ray disc: BluRay, BDRip, BRRip, BDRemux and plain remuxes.
fn is_bluray(label: &str) -> bool {
    const OK: [&str; 8] = ["bluray", "bdrip", "brrip", "bdremux", "remux", "bd", "bdmv", "uhdbd"];
    let lower = label.to_lowercase();
    let words: Vec<&str> = lower.split(|c: char| !c.is_ascii_alphanumeric()).filter(|w| !w.is_empty()).collect();
    words.iter().any(|w| OK.contains(w)) || words.windows(2).any(|w| w == ["blu", "ray"])
}

/// True when the release name says the sound is in a format the built-in player cannot decode.
fn has_unplayable_audio(label: &str) -> bool {
    let l = label.to_lowercase().replace(['.', '-', '_', ' '], "");
    ["ddp", "dd5", "dd2", "dd+", "eac3", "ac3", "dts", "truehd", "atmos"].iter().any(|t| l.contains(t))
}

fn after<'a>(s: &'a str, marker: &str) -> Option<&'a str> {
    s.split_once(marker).map(|(_, rest)| rest.trim_start())
}

/// "6.93 GB ⚙️ YTS" gives the size in bytes.
fn size(s: &str) -> Option<u64> {
    let mut parts = s.split_whitespace();
    let n: f64 = parts.next()?.parse().ok()?;
    let unit = match parts.next()? {
        "KB" => 1u64 << 10,
        "MB" => 1 << 20,
        "GB" => 1 << 30,
        "TB" => 1 << 40,
        _ => return None,
    };
    Some((n * unit as f64) as u64)
}

/// Torrentio names the quality on the second line of `name`, such as "4k HDR" or "1080p".
fn quality_of(name: &str, label: &str) -> String {
    let both = format!("{name} {label}").to_lowercase();
    for (needle, out) in [("4k", "2160p"), ("2160p", "2160p"), ("1080p", "1080p"), ("720p", "720p"), ("480p", "480p")] {
        if both.contains(needle) {
            return out.into();
        }
    }
    "Unknown".into()
}

/// A magnet link. `so` picks the file when the torrent holds a whole season.
fn magnet(hash: &str, label: &str, s: &Value) -> String {
    let mut m = format!("magnet:?xt=urn:btih:{hash}&dn={}", crate::cinema::encode(label));
    let listed: Vec<&str> = s["sources"].as_array().into_iter().flatten().filter_map(|x| x.as_str()?.strip_prefix("tracker:")).collect();
    for t in listed.iter().copied().chain(TRACKERS) {
        m.push_str("&tr=");
        m.push_str(&crate::cinema::encode(t));
    }
    if let Some(i) = s["fileIdx"].as_u64() {
        m.push_str(&format!("&so={i}"));
    }
    m
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::source::releases;
    use serde_json::json;
    use std::sync::Mutex;

    struct Fake(Value, Mutex<Vec<String>>);
    impl JsonSource for Fake {
        async fn get(&self, url: &str) -> Result<Value> {
            self.1.lock().unwrap().push(url.into());
            Ok(self.0.clone())
        }
    }

    fn streams() -> Value {
        json!({ "streams": [
            { "name": "Torrentio\n1080p", "title": "Dune 2021 1080p BluRay x264\n👤 120 💾 2.5 GB ⚙️ 1337x", "infoHash": "aaaa", "sources": ["tracker:udp://t.example:1/announce", "dht:aaaa"] },
            { "name": "Torrentio\n4k", "title": "Dune 2021 2160p BDRip x264\n👤 499 💾 6.93 GB ⚙️ YTS", "infoHash": "bbbb", "fileIdx": 3 },
            { "name": "Torrentio\n720p", "title": "no hash here" },
        ]})
    }

    fn movie() -> AnimeSummary {
        AnimeSummary { id: crate::cinema::BASE + 1160419, title: "Dune".into(), format: Some("MOVIE".into()), ..Default::default() }
    }

    #[tokio::test]
    async fn reads_quality_seeders_size_and_magnet() {
        let p = TorrentioProvider::with_source(Fake(streams(), Mutex::default()));
        let list = releases(&p, &movie(), 1).await.unwrap();
        assert_eq!(p.source.1.lock().unwrap()[0], format!("{API}/stream/movie/tt1160419.json"));
        assert_eq!(list.len(), 2);
        assert_eq!((list[0].quality.as_str(), list[0].seeders), ("2160p", 499));
        assert_eq!(list[0].size_bytes, (6.93 * (1u64 << 30) as f64) as u64);
        assert!(list[0].magnet.starts_with("magnet:?xt=urn:btih:bbbb&dn="));
        assert!(list[0].magnet.ends_with("&so=3"));
        assert!(list[1].magnet.contains("t.example"));
        assert!(!list[1].magnet.contains("&so="));
    }

    #[tokio::test]
    async fn a_series_asks_for_the_season_and_episode() {
        let p = TorrentioProvider::with_source(Fake(json!({ "streams": [] }), Mutex::default()));
        let show = AnimeSummary { id: crate::cinema::BASE + 903747, format: Some("TV".into()), ..Default::default() };
        p.search(&show, 2005).await.unwrap();
        assert_eq!(p.source.1.lock().unwrap()[0], format!("{API}/stream/series/tt0903747:2:5.json"));
    }

    #[test]
    fn spots_heavy_video() {
        for heavy in ["Movie 2021 1080p BluRay x265 10bit", "Movie.2021.1080p.BluRay.HEVC", "Movie 2021 1080p BluRay H.265", "Movie.2021.2160p.HDR.DV", "Movie 2021 1080p Hi10P"] {
            assert!(is_heavy_video(heavy), "{heavy}");
        }
        for light in ["Movie.2021.1080p.BluRay.x264.AAC-GRP", "Movie 2021 1080p BluRay", "Movie.2021.720p.BRRip.H264"] {
            assert!(!is_heavy_video(light), "{light}");
        }
    }

    #[test]
    fn codec_comes_from_name_file_or_tag() {
        let check = |v: Value, label: &str| codec_of(&v, label);
        assert_eq!(check(json!({}), "Movie 2021 1080p BluRay x264"), Some("H.264"));
        assert_eq!(check(json!({}), "Movie 2021 1080p BluRay"), None);
        assert_eq!(check(json!({"behaviorHints": {"bingeGroup": "torrentio|1080p|BluRay|x264"}}), "Movie 2021 1080p BluRay"), Some("H.264"));
        assert_eq!(check(json!({"behaviorHints": {"filename": "Movie.2021.1080p.H.264.mkv"}}), "Movie 2021"), Some("H.264"));
        // Heavy video wins over a named H.264.
        assert_eq!(check(json!({"behaviorHints": {"bingeGroup": "torrentio|4k|BluRay|hevc|10bit"}}), "Movie x264"), Some("H.265"));
        assert_eq!(check(json!({"name": "Torrentio\n4k HDR"}), "Movie 2160p x264"), Some("H.265"));
    }

    #[test]
    fn prefers_releases_that_start_fast() {
        let gb = 1u64 << 30;
        let r = |q: &str, size: u64, seeders: u32| Candidate { label: format!("{q}/{size}/{seeders}"), quality: q.into(), size_bytes: size * gb, seeders, magnet: String::new(), subtitles: Vec::new(), codec: String::new() };
        let mut list = vec![r("1080p", 40, 900), r("1080p", 8, 300), r("1080p", 3, 2), r("2160p", 60, 50), r("720p", 20, 1)];
        keep_fast_starters(&mut list);
        let kept: Vec<_> = list.iter().map(|c| c.label.as_str()).collect();
        // The 40 GB and 2-seed 1080p go. The only 2160p and 720p stay, since dropping them would leave nothing.
        assert_eq!(kept, vec!["1080p/8/300", "2160p/60/50", "720p/20/1"]);
    }

    #[test]
    fn keeps_only_blu_ray_releases() {
        for good in ["Movie.2024.1080p.BluRay.x264", "Movie 2024 Blu-Ray 2160p", "Movie.2024.720p.BRRip", "Movie 2024 BDRip", "Movie.2024.UHD.BDRemux", "Movie 2024 2160p REMUX"] {
            assert!(is_bluray(good), "{good}");
        }
        for bad in ["Movie.2024.HDCAM.x264", "Movie.2024.1080p.WEBRip", "Movie 2024 2160p WEB-DL DDP5.1", "Movie.2024.HDTS", "Movie 2024 HDRip"] {
            assert!(!is_bluray(bad), "{bad}");
        }
    }

    #[test]
    fn spots_sound_formats_the_player_cannot_decode() {
        assert!(has_unplayable_audio("Dune.2021.2160p.HMAX.WEB-DL.DDP5.1.Atmos.HEVC-EVO"));
        assert!(has_unplayable_audio("Movie 2021 BluRay DTS-HD MA 7.1"));
        assert!(has_unplayable_audio("Movie ita eng AC3 5.1"));
        assert!(!has_unplayable_audio("Dune (2021) (2160p BluRay x265 10bit HDR AAC 7.1 Tigole)"));
        assert!(!has_unplayable_audio("Dune 2021 2160p WEBRip"));
    }

    #[test]
    fn sizes_and_qualities() {
        assert_eq!(size("1.5 MB ⚙️ x"), Some(1_572_864));
        assert_eq!(size("??"), None);
        assert_eq!(quality_of("Torrentio\n4k", ""), "2160p");
        assert_eq!(quality_of("Torrentio\nunknown", "Movie 720p x264"), "720p");
    }
}
