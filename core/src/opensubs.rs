//! External subtitles for movies and TV shows, from the OpenSubtitles Stremio addon.
//! Releases of films rarely carry subtitles inside the video, so the core fetches SRT files by IMDb id.

use crate::error::{CoreError, ErrorKind, Result};
use crate::subtitles::Cue;
use serde_json::Value;
use std::net::IpAddr;
use std::sync::OnceLock;
use std::time::Duration;

const BASE: &str = "https://opensubtitles-v3.strem.io/subtitles";
/// Track ids of external subtitles start here, so they never clash with ids found inside the video.
pub const FIRST_ID: u64 = 1_000_000;

/// One subtitle file on offer, the best one for its language.
#[derive(Debug, Clone, PartialEq)]
pub struct Listing {
    pub language: String,
    pub url: String,
    /// The release this file was made for, such as `Movie.2010.1080p.BluRay.x264-GROUP`. Empty when unknown.
    pub release: String,
}

/// Files kept for each language. The first is the best match for the video; the others are there to try
/// when its timing is off.
pub const PER_LANGUAGE: usize = 4;

fn client() -> &'static reqwest::Client {
    static CLIENT: OnceLock<reqwest::Client> = OnceLock::new();
    CLIENT.get_or_init(|| {
        reqwest::Client::builder()
            .connect_timeout(Duration::from_secs(10))
            .timeout(Duration::from_secs(20))
            .build()
            .expect("http client")
    })
}

fn is_safe_subtitle_url(raw: &str) -> bool {
    let Ok(url) = reqwest::Url::parse(raw) else { return false };
    if !matches!(url.scheme(), "https" | "http") {
        return false;
    }
    let Some(host) = url.host_str() else { return false };
    let lower = host.to_ascii_lowercase();
    if lower == "localhost" || lower.ends_with(".local") {
        return false;
    }
    if let Ok(ip) = host.trim_matches(['[', ']']).parse::<IpAddr>() {
        return match ip {
            IpAddr::V4(v4) => !(v4.is_loopback() || v4.is_private() || v4.is_link_local() || v4.is_unspecified()),
            IpAddr::V6(v6) => !(v6.is_loopback() || v6.is_unspecified() || v6.is_unique_local() || v6.is_unicast_link_local()),
        };
    }
    true
}

fn net(e: reqwest::Error) -> CoreError {
    CoreError::new(ErrorKind::Network, format!("Could not reach the subtitle service: {e}"))
}

/// The subtitles on offer for a movie (`season == 0`) or one episode of a show. `release` is the name of the
/// video being played, used to put the files made for that same release first.
pub async fn list(imdb: &str, season: u32, episode: u32, release: Option<&str>) -> Result<Vec<Listing>> {
    list_at(BASE, imdb, season, episode, release, Duration::from_secs(20)).await
}

/// The same lookup against any Stremio addon's `/subtitles` route, such as the movie addon the app streams from.
pub async fn list_at(base: &str, imdb: &str, season: u32, episode: u32, release: Option<&str>, wait: Duration) -> Result<Vec<Listing>> {
    let url = if season == 0 { format!("{base}/movie/{imdb}.json") } else { format!("{base}/series/{imdb}:{season}:{episode}.json") };
    let json: Value = crate::net::send(client().get(url).timeout(wait)).await.map_err(net)?.json().await.map_err(net)?;
    Ok(pick_best(&json, release))
}

/// Downloads one subtitle file and reads its cues.
pub async fn fetch(url: &str) -> Result<Vec<Cue>> {
    if !is_safe_subtitle_url(url) {
        return Err(CoreError::new(ErrorKind::Invalid, "Subtitle URL is not allowed"));
    }
    let text = crate::net::send(client().get(url)).await.map_err(net)?.text().await.map_err(net)?;
    let mut seen = std::collections::HashSet::new();
    // Some files repeat a line at the same time. It would show twice, so only the first is kept.
    Ok(parse_srt(&text).into_iter().filter(|c| seen.insert((c.start.to_bits(), c.text.clone()))).collect())
}

/// Words that say where a video came from. A subtitle made for a camera recording is never in time with a Blu-ray.
const LOW_SOURCE: [&str; 11] = ["cam", "hdcam", "ts", "hdts", "telesync", "tc", "telecine", "scr", "screener", "dvdscr", "r5"];
/// Words worth matching between two release names: source, picture size and codec.
const KEY_WORDS: [&str; 22] = [
    "bluray", "brrip", "bdrip", "remux", "webrip", "web", "dl", "webdl", "hdtv", "dvdrip", "720p", "1080p", "2160p", "4k", "x264", "x265", "h264", "h265", "hevc", "avc", "xvid", "amzn",
];

fn words(s: &str) -> Vec<String> {
    s.to_lowercase().split(|c: char| !c.is_ascii_alphanumeric()).filter(|w| !w.is_empty()).map(str::to_owned).collect()
}

/// The release group: the word after the last dash of the name ("Movie.2010.1080p.BluRay.x264-GROUP").
fn group(name: &str) -> Option<String> {
    let tail = name.trim().rsplit_once('-')?.1;
    words(tail).into_iter().next().filter(|g| g.len() >= 3)
}

/// How well a subtitle file made for `theirs` fits the video named `hint`. Higher is better.
fn score(theirs: &str, hint: Option<&str>) -> i32 {
    let their_words = words(theirs);
    let low = |w: &[String]| w.iter().any(|x| LOW_SOURCE.contains(&x.as_str()));
    let Some(hint) = hint.filter(|h| !h.trim().is_empty()) else {
        return if low(&their_words) { -10 } else { 0 };
    };
    let mine = words(hint);
    let mut n = 0;
    if low(&their_words) && !low(&mine) {
        n -= 10;
    }
    if let (Some(a), Some(b)) = (group(theirs), group(hint)) {
        if a == b {
            n += 6;
        }
    }
    n += KEY_WORDS.iter().filter(|k| their_words.iter().any(|w| w == *k) && mine.iter().any(|w| w == *k)).count() as i32;
    if their_words == mine {
        n += 10;
    }
    n
}

/// Keeps the best few files of each language: the ones made for the same release as the video come first, and the
/// addon's own order (best first) breaks ties. English comes first, then the rest by language code.
fn pick_best(json: &Value, release: Option<&str>) -> Vec<Listing> {
    let mut by_language: Vec<(String, Vec<Listing>)> = Vec::new();
    for item in json["subtitles"].as_array().into_iter().flatten() {
        let (Some(lang), Some(url)) = (item["lang"].as_str(), item["url"].as_str()) else { continue };
        let made_for = item["movieReleaseName"].as_str().or_else(|| item["subtitleFileName"].as_str()).unwrap_or("");
        let listing = Listing { language: lang.to_string(), url: url.to_string(), release: made_for.to_string() };
        match by_language.iter_mut().find(|(l, _)| l == lang) {
            Some((_, files)) => files.push(listing),
            None => by_language.push((lang.to_string(), vec![listing])),
        }
    }
    let mut found: Vec<Listing> = Vec::new();
    for (_, mut files) in by_language {
        files.sort_by_key(|f| std::cmp::Reverse(score(&f.release, release)));
        found.extend(files.into_iter().take(PER_LANGUAGE));
    }
    // A stable sort, so each language keeps its best file first.
    found.sort_by(|a, b| (a.language != "eng", &a.language).cmp(&(b.language != "eng", &b.language)));
    found
}

/// Reads SRT text. Italics stay as `<i>`; every other tag and `{\an8}` code is dropped.
pub fn parse_srt(text: &str) -> Vec<Cue> {
    let text = text.trim_start_matches('\u{feff}').replace("\r\n", "\n").replace('\r', "\n");
    let mut cues = Vec::new();
    for block in text.split("\n\n") {
        let mut lines = block.lines().skip_while(|l| !l.contains("-->"));
        let Some(timing) = lines.next() else { continue };
        let Some((from, to)) = timing.split_once("-->") else { continue };
        let (Some(start), Some(end)) = (timestamp(from), timestamp(to.split_whitespace().next().unwrap_or(""))) else { continue };
        let body = lines.collect::<Vec<_>>().join("\n");
        let top = body.contains("{\\an7}") || body.contains("{\\an8}") || body.contains("{\\an9}");
        let cleaned = clean_tags(&body);
        if cleaned.trim().is_empty() {
            continue;
        }
        cues.push(Cue { start, end, text: cleaned.trim().to_string(), top });
    }
    cues
}

fn timestamp(s: &str) -> Option<f64> {
    let s = s.trim().replace(',', ".");
    let mut parts = s.split(':');
    let (h, m, sec) = (parts.next()?, parts.next()?, parts.next()?);
    Some(h.parse::<f64>().ok()? * 3600.0 + m.parse::<f64>().ok()? * 60.0 + sec.parse::<f64>().ok()?)
}

fn clean_tags(s: &str) -> String {
    let mut out = String::new();
    let mut rest = s;
    while let Some(i) = rest.find(['<', '{']) {
        out.push_str(&rest[..i]);
        let close = if rest[i..].starts_with('<') { '>' } else { '}' };
        match rest[i..].find(close) {
            Some(j) => {
                let tag = rest[i..i + j + 1].to_ascii_lowercase();
                if tag == "<i>" || tag == "</i>" {
                    out.push_str(&tag);
                }
                rest = &rest[i + j + 1..];
            }
            None => {
                out.push_str(&rest[i..]);
                rest = "";
            }
        }
    }
    out.push_str(rest);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_srt_with_italics_and_drops_other_tags() {
        let srt = "\u{feff}1\r\n00:00:45,354 --> 00:00:50,150\r\n<font color=\"#ffff00\">Provided by me</font>\r\n\r\n2\r\n00:00:52,312 --> 00:00:54,512\r\n<i>My planet\r\nArrakis</i>\r\n";
        let cues = parse_srt(srt);
        assert_eq!(cues.len(), 2);
        assert_eq!(cues[0].text, "Provided by me");
        assert!((cues[0].start - 45.354).abs() < 1e-6);
        assert_eq!(cues[1].text, "<i>My planet\nArrakis</i>");
        assert!((cues[1].end - 54.512).abs() < 1e-6);
    }

    #[test]
    fn top_position_codes_move_the_cue_up() {
        let cues = parse_srt("1\n00:00:01,000 --> 00:00:02,000\n{\\an8}Sign\n");
        assert_eq!(cues[0].text, "Sign");
        assert!(cues[0].top);
    }

    #[test]
    fn keeps_a_few_per_language_with_english_first() {
        let json: Value = serde_json::json!({"subtitles": [
            {"lang": "fra", "url": "f1"}, {"lang": "eng", "url": "e1"}, {"lang": "eng", "url": "e2"}, {"lang": "deu", "url": "d1"}
        ]});
        let list = pick_best(&json, None);
        let langs: Vec<_> = list.iter().map(|l| (l.language.as_str(), l.url.as_str())).collect();
        assert_eq!(langs, vec![("eng", "e1"), ("eng", "e2"), ("deu", "d1"), ("fra", "f1")]);
    }

    #[test]
    fn puts_the_file_made_for_this_release_first_and_camera_copies_last() {
        let json: Value = serde_json::json!({"subtitles": [
            {"lang": "eng", "url": "cam", "movieReleaseName": "Inception.2010.CAM.Xvid-LKRG"},
            {"lang": "eng", "url": "other", "movieReleaseName": "Inception.2010.720p.WEB-DL.x264-FOO"},
            {"lang": "eng", "url": "same", "movieReleaseName": "Inception.2010.1080p.BluRay.x264-YIFY"},
        ]});
        let list = pick_best(&json, Some("Inception (2010) 1080p BluRay x264 - YIFY"));
        let urls: Vec<_> = list.iter().map(|l| l.url.as_str()).collect();
        assert_eq!(urls, vec!["same", "other", "cam"]);
        // With no name to compare, a camera copy still goes last.
        let urls: Vec<_> = pick_best(&json, None).iter().map(|l| l.url.clone()).collect();
        assert_eq!(urls, vec!["other", "same", "cam"]);
    }
}
