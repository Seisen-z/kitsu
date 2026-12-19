//! Opening and ending times read from the video file's own chapters. Many releases mark them
//! ("Opening", "Ending"), which is exact for that file, unlike crowd-sourced times.

use crate::skip::{SkipTimes, Span};
use serde_json::Value;
use std::process::Stdio;

struct Chapter {
    start: f64,
    end: f64,
    title: String,
}

/// True when `title` is `word` on its own or followed by a number, space or dash, such as "OP", "OP 2" or "Opening".
fn names(title: &str, words: &[&str]) -> bool {
    let t = title.trim().to_lowercase();
    words.iter().any(|w| t.strip_prefix(w).is_some_and(|rest| rest.chars().next().is_none_or(|c| !c.is_alphabetic())))
}

fn skip_from(chapters: &[Chapter]) -> SkipTimes {
    let span = |words: &[&str]| chapters.iter().find(|c| c.end > c.start && names(&c.title, words)).map(|c| Span { start: c.start, end: c.end });
    SkipTimes { intro: span(&["opening", "intro", "op"]), outro: span(&["ending", "outro", "credits", "ed"]) }
}

fn parse(json: &Value) -> Vec<Chapter> {
    json["chapters"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|c| {
            let time = |k: &str| c[k].as_str().and_then(|s| s.parse::<f64>().ok());
            Some(Chapter { start: time("start_time")?, end: time("end_time")?, title: c["tags"]["title"].as_str().unwrap_or("").to_string() })
        })
        .collect()
}

/// Skip times from the chapters of the video at `url`. Empty when the file has none or ffprobe is missing.
pub async fn from_file(url: &str) -> SkipTimes {
    let out = tokio::time::timeout(
        std::time::Duration::from_secs(20),
        crate::server::transcode::command("ffprobe")
            .args(["-v", "error", "-show_chapters", "-of", "json", url])
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .output(),
    )
    .await;
    out.ok().and_then(|r| r.ok()).and_then(|o| serde_json::from_slice::<Value>(&o.stdout).ok()).map(|j| skip_from(&parse(&j))).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn opening_and_ending_chapters_become_skip_times() {
        let j = json!({ "chapters": [
            { "start_time": "0.0", "end_time": "92.0", "tags": { "title": "Prologue" } },
            { "start_time": "92.0", "end_time": "182.0", "tags": { "title": "Opening" } },
            { "start_time": "182.0", "end_time": "1300.0", "tags": { "title": "Part A" } },
            { "start_time": "1300.0", "end_time": "1390.0", "tags": { "title": "ED" } }
        ] });
        let t = skip_from(&parse(&j));
        assert_eq!(t.intro, Some(Span { start: 92.0, end: 182.0 }));
        assert_eq!(t.outro, Some(Span { start: 1300.0, end: 1390.0 }));
    }

    #[test]
    fn similar_words_do_not_count() {
        assert!(names("OP 2", &["op"]));
        assert!(!names("Opposite", &["op"]));
        assert!(!names("Prologue", &["op", "opening"]));
        assert!(!names("Edge of night", &["ed"]));
    }

    #[test]
    fn no_chapters_gives_nothing() {
        assert_eq!(skip_from(&parse(&json!({ "chapters": [] }))), SkipTimes::default());
    }
}
