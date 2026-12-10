//! Opening and ending times for an episode, from AniSkip (keyed by MyAnimeList id).

use crate::error::{CoreError, ErrorKind, Result};
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// A stretch of the episode, in seconds.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Span {
    pub start: f64,
    pub end: f64,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct SkipTimes {
    pub intro: Option<Span>,
    pub outro: Option<Span>,
}

/// An opening shorter than this is a fragment or a cold open, not the theme sequence.
const MIN_OPENING: f64 = 45.0;

/// One AniSkip entry for the opening, with the length of the video it was timed against.
struct Candidate {
    span: Span,
    video_length: f64,
    full: bool,
}

/// Picks the real opening. AniSkip keeps one entry per video cut, so prefer the one timed against a
/// video closest to ours, then a full "op" over a partial "mixed-op", then the longer stretch.
fn pick_opening(mut found: Vec<Candidate>, length: f64) -> Option<Candidate> {
    if found.iter().any(|c| c.span.end - c.span.start >= MIN_OPENING) {
        found.retain(|c| c.span.end - c.span.start >= MIN_OPENING);
    }
    let gap = |c: &Candidate| if length > 0.0 && c.video_length > 0.0 { (c.video_length - length).abs() } else { 0.0 };
    let size = |c: &Candidate| c.span.end - c.span.start;
    found
        .into_iter()
        .min_by(|a, b| {
            gap(a).total_cmp(&gap(b)).then(b.full.cmp(&a.full)).then(size(b).total_cmp(&size(a)))
        })
}

fn parse(body: &Value, length: f64) -> SkipTimes {
    let mut times = SkipTimes::default();
    let mut openings = Vec::new();
    for r in body["results"].as_array().into_iter().flatten() {
        let (Some(start), Some(end)) = (r["interval"]["startTime"].as_f64(), r["interval"]["endTime"].as_f64()) else { continue };
        let span = Span { start, end };
        // A bare 0 to 90 s entry is a placeholder filled in without watching the episode, not a real time.
        if start == 0.0 && end == 90.0 {
            continue;
        }
        let kind = r["skipType"].as_str();
        match kind {
            Some("op") | Some("mixed-op") => {
                openings.push(Candidate { span, video_length: r["episodeLength"].as_f64().unwrap_or(0.0), full: kind == Some("op") })
            }
            Some("ed") | Some("mixed-ed") => times.outro = times.outro.or(Some(span)),
            _ => {}
        }
    }
    let picked = pick_opening(openings, length);
    // Times timed on a shorter cut of the episode sit too early in a longer one.
    let by = picked.as_ref().map_or(0.0, |c| lead_in(c, length));
    times.intro = picked.map(|c| shifted(c.span, by, length));
    times.outro = times.outro.map(|s| shifted(s, by, length));
    times
}

/// Seconds of extra opening scene (a cold open) the playing video has over the cut the times were made for.
/// Only when the times start right at the top of that cut and the difference is the size of a cold open.
fn lead_in(c: &Candidate, length: f64) -> f64 {
    let extra = length - c.video_length;
    if length > 0.0 && c.video_length > 0.0 && c.span.start <= 15.0 && (30.0..=120.0).contains(&extra) {
        extra
    } else {
        0.0
    }
}

fn shifted(s: Span, by: f64, length: f64) -> Span {
    let cap = if length > 0.0 { length } else { f64::MAX };
    Span { start: (s.start + by).min(cap), end: (s.end + by).min(cap) }
}

/// Skip times for one episode. `length` is the video length in seconds (0 when not known yet), which
/// lets AniSkip match the cut we are playing. A show with no data gives empty times, not an error.
pub async fn skip_times(mal_id: u32, episode: u32, length: f64) -> Result<SkipTimes> {
    let length = if length.is_finite() && length > 0.0 { length.round() } else { 0.0 };
    let url = format!("https://api.aniskip.com/v2/skip-times/{mal_id}/{episode}?types=op&types=mixed-op&types=ed&types=mixed-ed&episodeLength={length}");
    let client = reqwest::Client::builder().timeout(std::time::Duration::from_secs(10)).build().map_err(|e| CoreError::new(ErrorKind::Network, e.to_string()))?;
    // The first try can fail while the connection is busy with the video, so try a few times.
    let mut tries = 0;
    let res = loop {
        match client.get(&url).send().await {
            Ok(res) => break res,
            Err(_) if tries < 2 => {
                tries += 1;
                tokio::time::sleep(std::time::Duration::from_secs(1)).await;
            }
            Err(e) => return Err(CoreError::new(ErrorKind::Network, format!("Could not reach AniSkip: {e:?}"))),
        }
    };
    if res.status().as_u16() == 404 {
        return Ok(SkipTimes::default());
    }
    let body: Value = res.json().await.unwrap_or(Value::Null);
    Ok(parse(&body, length))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn reads_opening_and_ending() {
        let body = json!({ "found": true, "results": [
            { "interval": { "startTime": 3.2, "endTime": 93.2 }, "skipType": "op", "episodeLength": 1420.0 },
            { "interval": { "startTime": 1417.1, "endTime": 1507.1 }, "skipType": "ed", "episodeLength": 1420.0 },
        ]});
        let t = parse(&body, 0.0);
        assert_eq!(t.intro, Some(Span { start: 3.2, end: 93.2 }));
        assert_eq!(t.outro, Some(Span { start: 1417.1, end: 1507.1 }));
    }

    #[test]
    fn prefers_full_opening_over_short_fragment() {
        // Real shape: a short mixed-op near the start (prologue) listed before the theme sequence.
        let body = json!({ "results": [
            { "interval": { "startTime": 0.5, "endTime": 16.8 }, "skipType": "mixed-op", "episodeLength": 1463.5 },
            { "interval": { "startTime": 66.5, "endTime": 156.5 }, "skipType": "op", "episodeLength": 1448.1 },
        ]});
        assert_eq!(parse(&body, 0.0).intro, Some(Span { start: 66.5, end: 156.5 }));
    }

    #[test]
    fn prefers_the_cut_matching_the_video_length() {
        let body = json!({ "results": [
            { "interval": { "startTime": 3.2, "endTime": 93.2 }, "skipType": "op", "episodeLength": 1560.0 },
            { "interval": { "startTime": 58.7, "endTime": 148.7 }, "skipType": "mixed-op", "episodeLength": 1470.0 },
        ]});
        assert_eq!(parse(&body, 1470.0).intro, Some(Span { start: 58.7, end: 148.7 }));
        assert_eq!(parse(&body, 1560.0).intro, Some(Span { start: 3.2, end: 93.2 }));
        assert_eq!(parse(&body, 0.0).intro, Some(Span { start: 3.2, end: 93.2 }));
    }

    #[test]
    fn keeps_a_short_opening_when_it_is_all_there_is() {
        let body = json!({ "results": [{ "interval": { "startTime": 10.0, "endTime": 40.0 }, "skipType": "op", "episodeLength": 1400.0 }] });
        assert_eq!(parse(&body, 0.0).intro, Some(Span { start: 10.0, end: 40.0 }));
    }

    #[test]
    fn missing_data_gives_empty_times() {
        assert_eq!(parse(&json!({ "found": false }), 0.0), SkipTimes::default());
        assert_eq!(parse(&Value::Null, 0.0), SkipTimes::default());
    }

    #[test]
    fn times_from_a_shorter_cut_move_down_by_the_cold_open() {
        // Timed on a 1370 s cut with the opening at the very top; ours is 70 s longer.
        let body = json!({ "results": [
            { "skipType": "op", "interval": { "startTime": 0.0, "endTime": 88.0 }, "episodeLength": 1370.0 }
        ] });
        let t = parse(&body, 1440.0);
        assert_eq!(t.intro, Some(Span { start: 70.0, end: 158.0 }));
        // A video of the same length keeps the times as they are.
        assert_eq!(parse(&body, 1370.0).intro, Some(Span { start: 0.0, end: 88.0 }));
        // A small difference is credits, not a cold open.
        assert_eq!(parse(&body, 1385.0).intro, Some(Span { start: 0.0, end: 88.0 }));
    }
}
