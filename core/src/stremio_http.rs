//! Direct HTTP/HLS movie & TV source via any Stremio-compatible HTTP addon
//! (e.g. self-hosted relays, WebStreamr, Nuvio, Jellyfin/Plex addons, or debrid HTTP addons).
//! Only direct HTTP(S) `url` streams are accepted — torrent `infoHash` entries are ignored.
//! Addon URLs on the same host are one main addon (the first) and its fallbacks, asked only when the
//! one before is rate limited, fails or has nothing. Addons on different hosts are all asked and merged.

use crate::cinema::{imdb_id, split_episode, HttpJson, JsonSource};
use crate::error::{ErrorKind, Result};
use crate::model::AnimeSummary;
use crate::source::{Candidate, SourceProvider};
use futures_util::future::join_all;
use serde_json::Value;
use std::collections::HashSet;
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// An addon that said "too many requests" is asked last for this long.
const COOL_DOWN: Duration = Duration::from_secs(120);
static LIMITED: Mutex<Vec<(String, Instant)>> = Mutex::new(Vec::new());

pub struct StremioHttpProvider<S: JsonSource = HttpJson> {
    bases: Vec<String>,
    source: S,
}

impl StremioHttpProvider<HttpJson> {
    pub fn new(addon_urls: &str) -> Self {
        Self::with_source(addon_urls, HttpJson::new())
    }
}

impl<S: JsonSource> StremioHttpProvider<S> {
    pub fn with_source(addon_urls: &str, source: S) -> Self {
        Self { bases: parse_addon_urls(addon_urls), source }
    }
}

/// Splits comma- or newline-separated addon URLs and normalizes each base URL.
pub fn parse_addon_urls(raw: &str) -> Vec<String> {
    let mut seen = HashSet::new();
    raw.split([',', '\n', '\r'])
        .map(normalize_base)
        .filter(|u| (u.starts_with("http://") || u.starts_with("https://")) && seen.insert(u.clone()))
        .collect()
}

/// Accepts either `https://host/manifest.json` or `https://host` and returns `https://host`.
pub fn normalize_base(raw: &str) -> String {
    let trimmed = raw.trim().trim_end_matches('/');
    trimmed
        .strip_suffix("/manifest.json")
        .unwrap_or(trimmed)
        .trim_end_matches('/')
        .to_string()
}

/// Encodes a direct HLS URL (and optional Referer) into a `hls-direct://` source string.
pub fn encode_hls_direct(url: &str, referer: Option<&str>) -> String {
    match referer.map(str::trim).filter(|r| !r.is_empty()) {
        Some(r) => format!("hls-direct://{url}|ref={}", crate::cinema::encode(r)),
        None => format!("hls-direct://{url}"),
    }
}

/// Decodes a `hls-direct://` source string into `(url, optional_referer)`.
pub fn decode_hls_direct(input: &str) -> Option<(String, Option<String>)> {
    let rest = input.trim().strip_prefix("hls-direct://")?;
    let (url, referer) = match rest.rsplit_once("|ref=") {
        Some((u, r)) => (u.trim(), Some(percent_decode(r))),
        None => (rest.trim(), None),
    };
    if !url.starts_with("http://") && !url.starts_with("https://") {
        return None;
    }
    Some((url.to_string(), referer.filter(|r| !r.is_empty())))
}

/// Deterministic local cache key for a downloaded `hls-direct://` stream.
pub fn local_key(input: &str) -> Option<String> {
    let (url, _) = decode_hls_direct(input)?;
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in url.as_bytes() {
        h ^= u64::from(*b);
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    Some(format!("local:hlsd:{h:016x}"))
}

impl<S: JsonSource> SourceProvider for StremioHttpProvider<S> {
    fn name(&self) -> &str {
        "StremioHttp"
    }

    async fn search(&self, anime: &AnimeSummary, episode: u32) -> Result<Vec<Candidate>> {
        if self.bases.is_empty() {
            return Ok(Vec::new());
        }
        let imdb = imdb_id(anime.id);
        let path = if anime.format.as_deref() == Some("MOVIE") {
            format!("stream/movie/{imdb}.json")
        } else {
            let (season, number) = split_episode(episode);
            format!("stream/series/{imdb}:{season}:{number}.json")
        };
        let wanted = (anime.format.as_deref() != Some("MOVIE")).then(|| split_episode(episode));
        let replies = join_all(mirror_groups(&self.bases).into_iter().map(|group| first_answer(&self.source, usable_first(group), &path))).await;
        let mut out = Vec::new();
        let mut seen = HashSet::new();
        let mut last_err = None;
        let mut any_ok = false;
        for reply in replies {
            match reply {
                Ok(body) => {
                    any_ok = true;
                    for (i, s) in body["streams"].as_array().into_iter().flatten().enumerate() {
                        let file = s["behaviorHints"]["filename"].as_str().unwrap_or("");
                        if wanted.is_some_and(|(season, number)| is_other_episode(file, season, number)) {
                            continue;
                        }
                        if let Some(c) = parse_stream(s, out.len() + i) {
                            if seen.insert(c.magnet.clone()) {
                                out.push(c);
                            }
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
        if anime.format.as_deref() == Some("MOVIE") {
            out = only_this_movie(out, anime);
        }
        // Keep only English, Korean, Japanese, Multi/Dual, or unlabeled streams (drop foreign-only dubs like [Hindi]).
        let preferred: Vec<Candidate> = out.iter().filter(|c| !is_other_language_only(&c.label)).cloned().collect();
        if !preferred.is_empty() {
            out = preferred;
        }
        // Transfer.it links frequently wrap videos in compressed .zip archives, so try other mirrors first.
        out.sort_by_key(|c| c.label.to_ascii_lowercase().contains("transfer.it"));
        Ok(out)
    }
}

/// Addon URLs grouped by host.
fn mirror_groups(bases: &[String]) -> Vec<Vec<&str>> {
    let host = |b: &str| b.split('/').nth(2).unwrap_or("").to_ascii_lowercase();
    let mut groups: Vec<Vec<&str>> = Vec::new();
    for base in bases {
        match groups.iter_mut().find(|g| host(g[0]) == host(base)) {
            Some(g) => g.push(base),
            None => groups.push(vec![base]),
        }
    }
    groups
}

/// The order to ask in: as configured, with rate limited ones moved to the back.
fn usable_first(mut group: Vec<&str>) -> Vec<&str> {
    let limited = LIMITED.lock().unwrap_or_else(|e| e.into_inner());
    group.sort_by_key(|b| limited.iter().any(|(l, at)| l == b && at.elapsed() < COOL_DOWN));
    group
}

fn mark_limited(base: &str) {
    let mut limited = LIMITED.lock().unwrap_or_else(|e| e.into_inner());
    limited.retain(|(l, at)| l != base && at.elapsed() < COOL_DOWN);
    limited.push((base.to_string(), Instant::now()));
}

fn has_streams(body: &Value) -> bool {
    body["streams"].as_array().is_some_and(|s| s.iter().any(|x| x["url"].is_string()))
}

/// The first addon that answers with streams wins; the next is only asked when it does not.
/// With none, an empty answer beats an error.
async fn first_answer<S: JsonSource>(source: &S, group: Vec<&str>, path: &str) -> Result<Value> {
    let mut empty = None;
    let mut failed = None;
    for base in group {
        match get_with_retry(source, &format!("{base}/{path}")).await {
            Ok(body) if has_streams(&body) => return Ok(body),
            Ok(body) => empty = Some(body),
            Err(e) => {
                if e.kind == ErrorKind::RateLimited {
                    mark_limited(base);
                }
                failed = Some(e);
            }
        }
    }
    match (empty, failed) {
        (Some(body), _) => Ok(body),
        (None, Some(e)) => Err(e),
        (None, None) => Ok(Value::Null),
    }
}

/// The addon host sometimes drops a connection. A network failure is tried again twice before it is reported.
async fn get_with_retry<S: JsonSource>(source: &S, url: &str) -> Result<Value> {
    let mut last = None;
    for attempt in 0..3u64 {
        match source.get(url).await {
            Ok(v) => return Ok(v),
            Err(e) if e.kind == ErrorKind::Network => {
                last = Some(e);
                tokio::time::sleep(std::time::Duration::from_millis(700 * (attempt + 1))).await;
            }
            Err(e) => return Err(e),
        }
    }
    Err(last.expect("at least one attempt"))
}

/// Releases named after this film: the title is in the name and the year is the film's year (one off is allowed).
/// Other films with the same title (another year), foreign titles and releases with no year are dropped. If no release
/// carries the year at all, the ones that merely have no year are kept so the list is not left empty.
fn only_this_movie(list: Vec<Candidate>, anime: &AnimeSummary) -> Vec<Candidate> {
    let flat = |s: &str| s.chars().filter(char::is_ascii_alphanumeric).map(|c| c.to_ascii_lowercase()).collect::<String>();
    let title = flat(&anime.title);
    let titled: Vec<Candidate> = list.into_iter().filter(|c| title.is_empty() || flat(&c.label).contains(&title)).collect();
    let Some(year) = anime.year else { return titled };
    let (with_year, without): (Vec<_>, Vec<_>) = titled.into_iter().partition(|c| year_in(&c.label).is_some());
    let right: Vec<Candidate> = with_year.into_iter().filter(|c| year_in(&c.label).is_some_and(|y| y.abs_diff(year) <= 1)).collect();
    if right.is_empty() { without } else { right }
}

/// The first four-digit year (1900 to 2099) written in a release name.
fn year_in(label: &str) -> Option<u32> {
    let b = label.as_bytes();
    (0..b.len().saturating_sub(3)).find_map(|i| {
        let w = &b[i..i + 4];
        let edge_ok = (i == 0 || !b[i - 1].is_ascii_digit()) && b.get(i + 4).is_none_or(|n| !n.is_ascii_digit());
        if !edge_ok || !w.iter().all(u8::is_ascii_digit) || !(w[0] == b'1' && w[1] == b'9' || w[0] == b'2' && w[1] == b'0') {
            return None;
        }
        std::str::from_utf8(w).ok()?.parse().ok()
    })
}

/// True when a file name says it is another episode ("S01E04" when episode 1 was asked for). Addons sometimes list
/// one under the wrong number. A name without an episode, or with a range that holds the right one, is fine.
fn is_other_episode(file: &str, season: u32, number: u32) -> bool {
    let b = file.to_ascii_lowercase().into_bytes();
    let digits = |mut i: usize| {
        let from = i;
        while i < b.len() && b[i].is_ascii_digit() {
            i += 1;
        }
        (std::str::from_utf8(&b[from..i]).ok().filter(|t| t.len() <= 4).and_then(|t| t.parse::<u32>().ok()), i)
    };
    for i in 0..b.len() {
        if b[i] != b's' || (i > 0 && b[i - 1].is_ascii_alphanumeric()) {
            continue;
        }
        let (Some(s), at) = digits(i + 1) else { continue };
        if b.get(at) != Some(&b'e') {
            continue;
        }
        let (Some(first), mut at) = digits(at + 1) else { continue };
        let mut last = first;
        // "S01E01-E04", "S01E01-04" and "S01E01E02" hold several episodes.
        loop {
            let next = match (b.get(at), b.get(at + 1)) {
                (Some(b'-'), Some(b'e')) => at + 2,
                (Some(b'-'), Some(d)) if d.is_ascii_digit() => at + 1,
                (Some(b'e'), Some(d)) if d.is_ascii_digit() => at + 1,
                _ => break,
            };
            let (Some(n), after) = digits(next) else { break };
            // "S01E01-1080p" is a resolution, not a range.
            if n < last || n - first > 60 {
                break;
            }
            last = n;
            at = after;
        }
        return s != season || !(first..=last).contains(&number);
    }
    false
}

/// The lines an addon adds about where a file comes from and the languages it has, such as "Source: KissKH" and
/// "Audio: English, Hindi". When the addon writes audio cues in another format (e.g. "English audio", "[Hindi]",
/// or "Korean.AAC2.0" in `behaviorHints.filename`), they are normalized into `Audio:` so PC, Mobile and TV pick
/// original Korean/Japanese audio ahead of dubs.
fn extra_lines(s: &Value) -> String {
    let text = s["description"].as_str().or_else(|| s["title"].as_str()).unwrap_or("");
    let mut out = String::new();
    let mut has_audio = false;
    for key in ["Source:", "Audio:"] {
        if let Some(line) = text.lines().skip(2).find_map(|l| l.find(key).map(|i| l[i..].trim())) {
            if key == "Audio:" {
                has_audio = true;
            }
            out.push_str(" · ");
            out.push_str(line);
        }
    }
    if !has_audio {
        let filename = s["behaviorHints"]["filename"].as_str().unwrap_or("");
        if let Some(audio) = infer_audio(text, filename) {
            out.push_str(" · Audio: ");
            out.push_str(&audio);
        }
    }
    out
}

/// Infers audio languages from Pengu/Stremio descriptions (`English audio`, `[Hindi]`, `MULTI`) and filenames
/// (`English.AAC2.0-Korean.AAC2.0`). Avoids false positives from movie titles by only matching explicit cues.
fn infer_audio(text: &str, filename: &str) -> Option<String> {
    const LANGS: &[&str] = &[
        "English", "Korean", "Japanese", "Chinese", "Hindi", "Spanish", "French", "German",
        "Italian", "Portuguese", "Russian", "Thai", "Turkish", "Tamil", "Telugu",
    ];
    let mut found: Vec<&'static str> = Vec::new();
    let add = |list: &mut Vec<&'static str>, v: &'static str| {
        if !list.contains(&v) {
            list.push(v);
        }
    };

    // 1. Explicit cues in description/title: "<Lang> audio", "[<Lang>]", "• MULTI", "• DUAL", "• ENGLISH |".
    let lower = text.to_ascii_lowercase();
    for &lang in LANGS {
        let l = lang.to_ascii_lowercase();
        let bracket = format!("[{l}]");
        let audio_suffix = format!("{l} audio");
        let pipe = format!("• {l} |");
        let bar = format!("• {l}┃");
        if lower.contains(&bracket) || lower.contains(&audio_suffix) || lower.contains(&pipe) || lower.contains(&bar) {
            add(&mut found, lang);
        }
    }
    if has_token(&lower, "multi") {
        add(&mut found, "Multi");
    }
    if has_token(&lower, "dual") && lower.contains("audio") {
        add(&mut found, "Dual");
    }

    // 2. Release filename cues (only the real filename before any `|^|` padding).
    let file_part = filename.split("|^|").next().unwrap_or("").to_ascii_lowercase();
    if !file_part.is_empty() {
        for &lang in LANGS {
            if has_token(&file_part, &lang.to_ascii_lowercase()) {
                add(&mut found, lang);
            }
        }
        if has_token(&file_part, "multi") {
            add(&mut found, "Multi");
        }
        if has_token(&file_part, "dual") {
            add(&mut found, "Dual");
        }
    }

    // Keep "Original" only when no explicit dub tag (like "[Hindi]") contradicted it.
    if found.is_empty() && lower.contains("original audio") {
        add(&mut found, "Original");
    }

    (!found.is_empty()).then(|| found.join(", "))
}

/// True when a stream's `Audio:` tag explicitly lists only languages outside English, Korean and Japanese
/// (for example `[Hindi]` or `Audio: Spanish`), with no Multi/Dual/English/Korean/Japanese track.
fn is_other_language_only(label: &str) -> bool {
    let lower = label.to_ascii_lowercase();
    let Some(after) = lower.split("audio:").nth(1) else { return false };
    let audio = after.split('·').next().unwrap_or(after).trim();
    if audio.is_empty() {
        return false;
    }
    !["english", "korean", "japanese", "multi", "dual", "original"].iter().any(|ok| audio.contains(ok))
}

fn has_token(haystack: &str, needle: &str) -> bool {
    haystack.split(|c: char| !c.is_ascii_alphanumeric()).any(|w| w == needle)
}

fn parse_stream(s: &Value, index: usize) -> Option<Candidate> {
    let url = s["url"].as_str()?.trim();
    if !url.starts_with("http://") && !url.starts_with("https://") {
        return None;
    }
    let name = s["name"].as_str().unwrap_or("").trim();
    let title = s["title"].as_str().or_else(|| s["description"].as_str()).unwrap_or("").trim();
    let title_lines: Vec<&str> = title.lines().map(str::trim).filter(|l| !l.is_empty()).collect();
    let label = if !title_lines.is_empty() {
        title_lines.iter().take(2).copied().collect::<Vec<_>>().join(" · ")
    } else if !name.is_empty() {
        name.replace('\n', " · ")
    } else {
        format!("Stream {}", index + 1)
    } + &extra_lines(s);
    let quality = quality_of(name, title, url);
    let referer = s["behaviorHints"]["proxyHeaders"]["request"]
        .as_object()
        .and_then(|hdrs| {
            hdrs.iter()
                .find(|(k, _)| k.eq_ignore_ascii_case("referer"))
                .and_then(|(_, v)| v.as_str())
        });
    let lower_path = url.split('?').next().unwrap_or(url).to_ascii_lowercase();
    let is_hls = lower_path.ends_with(".m3u8") || url.to_ascii_lowercase().contains(".m3u8");
    let source_link = if is_hls {
        encode_hls_direct(url, referer)
    } else {
        url.to_string()
    };
    let size_bytes = s["behaviorHints"]["videoSize"].as_u64().unwrap_or(0);
    Some(Candidate {
        label,
        quality,
        size_bytes,
        seeders: 100u32.saturating_sub(index as u32),
        magnet: source_link,
        subtitles: Vec::new(),
        codec: String::new(),
    })
}

/// The release name (title) is the most exact, then the addon's label, then the URL. A bare "4k" counts only as a
/// whole word, so an addon called "4KHDHub" does not turn every 1080p file into 2160p.
fn quality_of(name: &str, title: &str, url: &str) -> String {
    for text in [title, name, url] {
        let text = text.to_ascii_lowercase();
        if let Some(q) = resolution_in(&text) {
            return q.to_string();
        }
    }
    "Auto".to_string()
}

fn resolution_in(text: &str) -> Option<&'static str> {
    for (needle, out) in [("2160p", "2160p"), ("1440p", "1440p"), ("1080p", "1080p"), ("720p", "720p"), ("480p", "480p"), ("360p", "360p")] {
        if text.contains(needle) {
            return Some(out);
        }
    }
    let words: Vec<&str> = text.split(|c: char| !c.is_ascii_alphanumeric()).collect();
    words.iter().any(|w| *w == "4k" || *w == "uhd").then_some("2160p")
}

fn percent_decode(raw: &str) -> String {
    let mut bytes = Vec::with_capacity(raw.len());
    let b = raw.as_bytes();
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() {
            if let Some(v) = std::str::from_utf8(&b[i + 1..i + 3])
                .ok()
                .and_then(|h| u8::from_str_radix(h, 16).ok())
            {
                bytes.push(v);
                i += 3;
                continue;
            }
        }
        bytes.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&bytes).into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    struct Fake(Value);
    impl JsonSource for Fake {
        async fn get(&self, _: &str) -> Result<Value> {
            Ok(self.0.clone())
        }
    }

    /// An address with "limited" in it is rate limited; the rest have one stream.
    struct Mirrors(Mutex<Vec<String>>);
    impl JsonSource for Mirrors {
        async fn get(&self, url: &str) -> Result<Value> {
            self.0.lock().unwrap().push(url.to_string());
            if url.contains("/limited/") {
                return Err(crate::error::CoreError::new(ErrorKind::RateLimited, "busy"));
            }
            Ok(json!({ "streams": [{ "url": "https://cdn.example/a.mp4" }] }))
        }
    }

    #[tokio::test]
    async fn a_rate_limited_addon_falls_back_to_the_next() {
        let source = Mirrors(Default::default());
        let group = vec!["https://a.example/limited", "https://a.example/ok"];
        let body = first_answer(&source, group.clone(), "s.json").await.unwrap();
        assert!(has_streams(&body));
        assert_eq!(*source.0.lock().unwrap(), ["https://a.example/limited/s.json", "https://a.example/ok/s.json"]);
        // It goes last while it cools down.
        assert_eq!(usable_first(group)[0], "https://a.example/ok");
    }

    #[tokio::test]
    async fn a_working_main_addon_is_the_only_one_asked() {
        let source = Mirrors(Default::default());
        first_answer(&source, vec!["https://c.example/ok", "https://c.example/other"], "s.json").await.unwrap();
        assert_eq!(*source.0.lock().unwrap(), ["https://c.example/ok/s.json"]);
    }

    #[test]
    fn mirrors_are_grouped_by_host() {
        let bases = parse_addon_urls("https://a.example/one, https://b.example, https://a.example/two");
        assert_eq!(mirror_groups(&bases), [vec!["https://a.example/one", "https://a.example/two"], vec!["https://b.example"]]);
    }

    #[test]
    fn normalizes_manifest_url() {
        assert_eq!(normalize_base("https://addon.example/manifest.json"), "https://addon.example");
        assert_eq!(normalize_base("https://addon.example/v1/"), "https://addon.example/v1");
        assert_eq!(
            parse_addon_urls("https://a.example/manifest.json, https://b.example/\nhttps://a.example"),
            vec!["https://a.example", "https://b.example"]
        );
    }

    #[test]
    fn round_trips_hls_direct_with_referer() {
        let enc = encode_hls_direct("https://cdn.example/master.m3u8?tok=1", Some("https://embed.example/play"));
        let (url, ref_hdr) = decode_hls_direct(&enc).unwrap();
        assert_eq!(url, "https://cdn.example/master.m3u8?tok=1");
        assert_eq!(ref_hdr.as_deref(), Some("https://embed.example/play"));
    }

    #[tokio::test]
    async fn parses_http_and_hls_streams_and_skips_torrents() {
        let data = json!({
            "streams": [
                { "name": "Torrentio\n1080p", "infoHash": "deadbeef" },
                {
                    "name": "WebStream 1080p",
                    "url": "https://cdn.example/movie/master.m3u8",
                    "behaviorHints": { "proxyHeaders": { "request": { "Referer": "https://ref.example/" } } }
                },
                { "name": "Direct 720p", "title": "Movie 720p MP4", "url": "https://cdn.example/movie.mp4" }
            ]
        });
        let p = StremioHttpProvider::with_source("https://addon.example/manifest.json", Fake(data));
        let movie = AnimeSummary { id: crate::cinema::BASE + 1160419, format: Some("MOVIE".into()), ..Default::default() };
        let list = p.search(&movie, 1).await.unwrap();
        assert_eq!(list.len(), 2);
        assert_eq!(list[0].quality, "1080p");
        assert!(list[0].magnet.starts_with("hls-direct://https://cdn.example/movie/master.m3u8|ref="));
        assert_eq!(list[1].quality, "720p");
        assert_eq!(list[1].magnet, "https://cdn.example/movie.mp4");
    }

    #[test]
    fn addon_name_does_not_set_the_quality() {
        assert_eq!(quality_of("4KHDHub 1080p", "[HubDrive] Movie (2010) 1080p BluRay", ""), "1080p");
        assert_eq!(quality_of("4KHDHub 4K", "[HubDrive] Movie 2160p WEB-DL", ""), "2160p");
        assert_eq!(quality_of("Addon 4K", "", ""), "2160p");
        assert_eq!(quality_of("4KHDHub", "Movie", ""), "Auto");
    }

    #[test]
    fn a_file_named_for_another_episode_is_noticed() {
        assert!(is_other_episode("Squid.Game.S01E04.Stick.to.the.Team.1080p.mkv", 1, 1));
        assert!(is_other_episode("Show.S02E01.mkv", 1, 1));
        for ok in ["Show.S01E01.1080p.mkv", "Show.s01e01-e04.mkv", "Show S01E01E02.mkv", "Show.S01E01-1080p.mkv", "Show.2021.oCRT|^|1080p.pad", "HLShls.pad-KissKH", ""] {
            assert!(!is_other_episode(ok, 1, 1), "{ok}");
        }
        assert!(!is_other_episode("Show.S01E01-E04.mkv", 1, 3));
    }

    #[test]
    fn the_label_keeps_the_source_and_sound_languages() {
        let c = parse_stream(&json!({"url": "https://x.example/a.mkv", "name": "P", "description": "Show (2021)\n1080p\n🛰️ Source: VegaMovies\n2 GB\n🎧 Audio: English, Hindi"}), 0).unwrap();
        assert_eq!(c.label, "Show (2021) · 1080p · Source: VegaMovies · Audio: English, Hindi");
        let hls = parse_stream(&json!({"url": "https://x.example/a.m3u8", "title": "Auto", "description": "Show\nHLS\nSource: KissKH"}), 0).unwrap();
        assert_eq!(hls.label, "Auto · Source: KissKH");
    }

    #[test]
    fn infers_audio_from_description_and_filename_for_kdrama_sources() {
        let dub = parse_stream(&json!({
            "url": "https://x.example/a.m3u8",
            "description": "📡 Doctor X • S01E01\n🎞️ 1080p • HLS • Astra • English audio • ~4.5 Mbps\n🛰️ Source: VidRock"
        }), 0).unwrap();
        assert!(dub.label.contains("Audio: English"), "{}", dub.label);

        let dual_mkv = parse_stream(&json!({
            "url": "https://x.example/a.mkv",
            "description": "📡 Doctor X (2026) • S01E01\n🎞️ 1080p • MKV • HEVC\n🛰️ Source: 4KHDHub · PixelDrain",
            "behaviorHints": { "filename": "Doctor.X.S01E01.1080p.NF.WEB-DL.English.AAC2.0-Korean.AAC2.0.mkv|^|pad" }
        }), 0).unwrap();
        assert!(dual_mkv.label.contains("Audio: English, Korean"), "{}", dual_mkv.label);

        let hindi_box = parse_stream(&json!({
            "url": "https://x.example/b.mpd",
            "description": "📡 When Life Gives You Tangerines [Hindi] • S01E01\n🎞️ 1080p • DASH • Original Audio\n🛰️ Source: MovieBox"
        }), 0).unwrap();
        assert!(hindi_box.label.ends_with("Audio: Hindi"), "{}", hindi_box.label);
        assert!(is_other_language_only(&hindi_box.label));
        assert!(!is_other_language_only(&dual_mkv.label));
        assert!(!is_other_language_only(&dub.label));
    }

    fn rel(label: &str) -> Candidate {
        Candidate { label: label.into(), quality: "1080p".into(), size_bytes: 0, seeders: 0, magnet: label.into(), subtitles: Vec::new(), codec: String::new() }
    }

    fn film(title: &str, year: u32) -> AnimeSummary {
        serde_json::from_value(serde_json::json!({
            "id": 2_000_000_001u32, "title": title, "title_romaji": null, "cover_url": null, "cover_color": null,
            "format": "MOVIE", "episodes": null, "status": null, "score": null, "season": null, "year": year
        })).unwrap()
    }

    #[test]
    fn keeps_only_releases_of_this_film_and_year() {
        let list = vec![rel("🍿 The Odyssey (2026) · 4K"), rel("🍿 The Odyssey (1997) · 720p"), rel("🍿 Odyseja"), rel("🍿 The Odyssey"), rel("🍿 The Odyssey [Hindi]")];
        let kept: Vec<String> = only_this_movie(list, &film("The Odyssey", 2026)).into_iter().map(|c| c.label).collect();
        assert_eq!(kept, ["🍿 The Odyssey (2026) · 4K"]);
    }

    #[test]
    fn keeps_yearless_releases_only_when_no_release_has_the_year() {
        let list = vec![rel("The Film 1080p"), rel("The Film (1999) 720p")];
        let kept: Vec<String> = only_this_movie(list, &film("The Film", 2026)).into_iter().map(|c| c.label).collect();
        assert_eq!(kept, ["The Film 1080p"]);
    }

    #[test]
    fn reads_the_year() {
        assert_eq!(year_in("🍿 The Odyssey (2026) 🎞️ 4K"), Some(2026));
        assert_eq!(year_in("Movie 1080p x264 20260101"), None);
        assert_eq!(year_in("no year"), None);
    }
}
