//! External subtitles for movies and TV shows, from the OpenSubtitles Stremio addon.
//! Releases of films rarely carry subtitles inside the video, so the core fetches SRT files by IMDb id.

use crate::error::{CoreError, ErrorKind, Result};
use crate::subtitles::Cue;
use serde_json::Value;
use std::time::Duration;

const BASE: &str = "https://opensubtitles-v3.strem.io/subtitles";
/// Track ids of external subtitles start here, so they never clash with ids found inside the video.
pub const FIRST_ID: u64 = 1_000_000;

/// One subtitle file on offer, the best one for its language.
#[derive(Debug, Clone, PartialEq)]
pub struct Listing {
    pub language: String,
    pub url: String,
}

fn client() -> reqwest::Client {
    reqwest::Client::builder().timeout(Duration::from_secs(20)).build().expect("http client")
}

fn net(e: reqwest::Error) -> CoreError {
    CoreError::new(ErrorKind::Network, format!("Could not reach the subtitle service: {e}"))
}

/// The subtitles on offer for a movie (`season == 0`) or one episode of a show.
pub async fn list(imdb: &str, season: u32, episode: u32) -> Result<Vec<Listing>> {
    let url = if season == 0 { format!("{BASE}/movie/{imdb}.json") } else { format!("{BASE}/series/{imdb}:{season}:{episode}.json") };
    let json: Value = client().get(url).send().await.map_err(net)?.json().await.map_err(net)?;
    Ok(pick_best(&json))
}

/// Downloads one subtitle file and reads its cues.
pub async fn fetch(url: &str) -> Result<Vec<Cue>> {
    let text = client().get(url).send().await.map_err(net)?.text().await.map_err(net)?;
    Ok(parse_srt(&text))
}

/// Keeps the first entry of each language (the addon lists the best matches first).
/// English comes first, then the rest by language code.
fn pick_best(json: &Value) -> Vec<Listing> {
    let mut found: Vec<Listing> = Vec::new();
    for item in json["subtitles"].as_array().into_iter().flatten() {
        let (Some(lang), Some(url)) = (item["lang"].as_str(), item["url"].as_str()) else { continue };
        if found.iter().any(|l| l.language == lang) {
            continue;
        }
        found.push(Listing { language: lang.to_string(), url: url.to_string() });
    }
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
    fn keeps_one_subtitle_per_language_with_english_first() {
        let json: Value = serde_json::json!({"subtitles": [
            {"lang": "fra", "url": "f1"}, {"lang": "eng", "url": "e1"}, {"lang": "eng", "url": "e2"}, {"lang": "deu", "url": "d1"}
        ]});
        let list = pick_best(&json);
        let langs: Vec<_> = list.iter().map(|l| (l.language.as_str(), l.url.as_str())).collect();
        assert_eq!(langs, vec![("eng", "e1"), ("deu", "d1"), ("fra", "f1")]);
    }
}
