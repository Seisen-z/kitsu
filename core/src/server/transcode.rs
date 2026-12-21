//! Makes sound playable. Browsers cannot decode Dolby or DTS audio, so for those videos
//! ffmpeg copies the picture and turns the sound into AAC, and the player plays that instead.
//! The output is a live stream (no length), so the player restarts it at the time you seek to.

use super::ServerState;
use axum::body::Body;
use axum::extract::{Path, RawQuery, State};
use axum::http::{header, Method, StatusCode};
use axum::response::Response;
use serde::{Deserialize, Serialize};
use std::process::Stdio;
use std::time::Duration;
use tokio::process::Command;
use tokio_util::io::ReaderStream;

const PROBE_TIMEOUT: Duration = Duration::from_secs(12);
const USER_AGENT: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/124.0.0.0 Safari/537.36";
const PROBE_SIZE: &str = "1M";
const ANALYZE_DURATION: &str = "1000000";

/// Where ffmpeg lives: next to the app first, then on the PATH.
pub(crate) fn program(name: &str) -> String {
    let exe = format!("{name}{}", std::env::consts::EXE_SUFFIX);
    if let Some(dir) = std::env::current_exe().ok().and_then(|p| p.parent().map(|d| d.to_path_buf())) {
        let beside = dir.join(&exe);
        if beside.exists() {
            return beside.to_string_lossy().into_owned();
        }
    }
    exe
}

/// A command for ffmpeg or ffprobe. On Windows it must not open a console window, or one flashes on screen
/// every time a video is read.
pub(crate) fn command(name: &str) -> Command {
    let mut cmd = Command::new(program(name));
    cmd.kill_on_drop(true);
    #[cfg(windows)]
    cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    cmd
}

/// True when ffmpeg can be started.
pub async fn available() -> bool {
    tokio::time::timeout(
        Duration::from_secs(5),
        command("ffmpeg").arg("-version").stdout(Stdio::null()).stderr(Stdio::null()).status(),
    )
    .await
    .ok()
    .and_then(|r| r.ok())
    .map(|s| s.success())
    .unwrap_or(false)
}

/// Combined metadata read in a single ffprobe pass so we don't spawn three sequential probes over the stream.
#[derive(Debug, Clone, Default)]
pub struct StreamProbe {
    pub duration: Option<f64>,
    pub skew_ms: i32,
    pub tracks: Vec<AudioTrack>,
}

/// Reads duration, video/audio start-time skew, and audio tracks in one ffprobe invocation.
pub async fn probe(url: &str) -> StreamProbe {
    let out = tokio::time::timeout(
        PROBE_TIMEOUT,
        command("ffprobe")
            .args([
                "-v", "error",
                "-user_agent", USER_AGENT,
                "-probesize", PROBE_SIZE,
                "-analyzeduration", ANALYZE_DURATION,
                "-show_entries", "format=duration:stream=codec_type,start_time,channels:stream_tags=language,title",
                "-of", "json",
                url,
            ])
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .output(),
    )
    .await;
    let Ok(Ok(output)) = out else { return StreamProbe::default() };
    let Ok(json) = serde_json::from_slice::<serde_json::Value>(&output.stdout) else { return StreamProbe::default() };

    let duration = json["format"]["duration"]
        .as_str()
        .and_then(|s| s.trim().parse::<f64>().ok())
        .filter(|d| d.is_finite() && *d > 0.0);

    let parse_start = |v: &serde_json::Value| -> Option<f64> {
        v["start_time"].as_str().and_then(|s| s.trim().parse::<f64>().ok()).filter(|t| t.is_finite())
    };
    let streams = json["streams"].as_array().map(Vec::as_slice).unwrap_or(&[]);
    let video_start = streams.iter().find(|s| s["codec_type"].as_str() == Some("video")).and_then(parse_start);

    let mut tracks = Vec::new();
    let mut first_audio_start: Option<f64> = None;
    for s in streams.iter().filter(|s| s["codec_type"].as_str() == Some("audio")) {
        let i = tracks.len();
        let audio_start = parse_start(s);
        if first_audio_start.is_none() {
            first_audio_start = audio_start;
        }
        let skew_ms = match (video_start, audio_start) {
            (Some(v), Some(a)) => (((v - a) * 1000.0).round() as i32).clamp(-5000, 5000),
            _ => 0,
        };
        let lang = s["tags"]["language"].as_str().unwrap_or("").trim().to_string();
        let title = s["tags"]["title"].as_str().unwrap_or("").trim();
        let channels = s["channels"].as_u64().unwrap_or(0);
        let base = if let Some(name) = readable_lang(&lang) {
            name.to_string()
        } else if !title.is_empty() {
            title.to_string()
        } else if !lang.is_empty() && !lang.eq_ignore_ascii_case("und") {
            lang.to_uppercase()
        } else {
            format!("Track {}", i + 1)
        };
        let label = match channels {
            6 => format!("{base} · 5.1"),
            8 => format!("{base} · 7.1"),
            _ => base,
        };
        tracks.push(AudioTrack { index: i as u32, language: lang, label, skew_ms });
    }
    let skew_ms = match (video_start, first_audio_start) {
        (Some(v), Some(a)) => (((v - a) * 1000.0).round() as i32).clamp(-5000, 5000),
        _ => 0,
    };
    StreamProbe { duration, skew_ms, tracks }
}

/// Length of the video in seconds, read from its header.
pub async fn duration(url: &str) -> Option<f64> {
    probe(url).await.duration
}

/// How many milliseconds the picture starts after the sound in the file (negative: before). A fragmented mp4
/// starts every track at zero, so without this correction the sound would play that much early.
pub async fn skew_ms(url: &str) -> i32 {
    probe(url).await.skew_ms
}

/// Reads ffprobe lines such as `video,0.600000` and `audio,0.000000`.
#[allow(dead_code)]
fn skew_from(text: &str) -> i32 {
    let start = |kind: &str| text.lines().find_map(|l| l.trim().strip_prefix(kind)?.strip_prefix(',')?.parse::<f64>().ok());
    match (start("video"), start("audio")) {
        (Some(v), Some(a)) => (((v - a) * 1000.0).round() as i32).clamp(-5000, 5000),
        _ => 0,
    }
}

/// The time of the picture keyframe ffmpeg can start from at or before `at`. Copying the picture can only start on
/// such a frame, so the player must treat this time as where the stream begins.
pub async fn start_near(url: &str, at: f64) -> f64 {
    if !at.is_finite() || at <= 0.5 {
        return 0.0;
    }
    let out = tokio::time::timeout(
        Duration::from_secs(6),
        command("ffprobe")
            .args([
                "-v", "error",
                "-user_agent", USER_AGENT,
                "-probesize", PROBE_SIZE,
                "-analyzeduration", ANALYZE_DURATION,
                "-select_streams", "v:0",
                "-read_intervals", &format!("{at:.3}%+#60"),
                "-show_entries", "packet=pts_time,flags",
                "-of", "csv=p=0",
                url,
            ])
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .output(),
    )
    .await;
    out.ok()
        .and_then(|r| r.ok())
        .and_then(|o| {
            String::from_utf8_lossy(&o.stdout)
                .lines()
                .filter_map(|l| {
                    let (pts_str, flags) = l.trim().split_once(',')?;
                    if !flags.contains('K') {
                        return None;
                    }
                    pts_str.trim().parse::<f64>().ok()
                })
                .filter(|k| k.is_finite() && *k >= 0.0 && *k <= at)
                .last()
        })
        .unwrap_or(at)
}

/// Sound timing: a positive delay plays the sound later, a negative one earlier.
/// Uses `aresample=async=1` without `first_pts=0` so audio keeps its exact container
/// offset relative to the copied video stream (both are shifted together by `-avoid_negative_ts make_zero`).
fn sound_filter(delay_ms: i32) -> String {
    let shift = match delay_ms {
        0 => String::new(),
        d if d > 0 => format!("adelay={d}|{d},"),
        d => format!("atrim=start={:.3},asetpts=PTS-STARTPTS,", -d as f64 / 1000.0),
    };
    format!("{shift}aresample=async=1")
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AudioTrack {
    pub index: u32,
    pub language: String,
    pub label: String,
    #[serde(default)]
    pub skew_ms: i32,
}

fn readable_lang(code: &str) -> Option<&'static str> {
    match code.trim().to_ascii_lowercase().as_str() {
        "en" | "eng" => Some("English"),
        "ja" | "jpn" => Some("Japanese"),
        "hi" | "hin" => Some("Hindi"),
        "ta" | "tam" => Some("Tamil"),
        "te" | "tel" => Some("Telugu"),
        "es" | "spa" => Some("Spanish"),
        "fr" | "fre" | "fra" => Some("French"),
        "de" | "ger" | "deu" => Some("German"),
        "it" | "ita" => Some("Italian"),
        "pt" | "por" => Some("Portuguese"),
        "ru" | "rus" => Some("Russian"),
        "ko" | "kor" => Some("Korean"),
        "zh" | "chi" | "zho" => Some("Chinese"),
        "ar" | "ara" => Some("Arabic"),
        "tr" | "tur" => Some("Turkish"),
        "pl" | "pol" => Some("Polish"),
        _ => None,
    }
}

/// Lists every audio track in the video so the player can switch languages (e.g. Hindi -> English).
pub async fn audio_tracks(url: &str) -> Vec<AudioTrack> {
    probe(url).await.tracks
}

/// ffmpeg arguments: read `input` from `start` seconds, copy the picture, make the chosen sound track AAC.
fn args(input: &str, start: f64, delay_ms: i32, audio_track: u32) -> Vec<String> {
    let mut a: Vec<String> = vec![
        "-hide_banner".into(),
        "-loglevel".into(),
        "error".into(),
        "-fflags".into(),
        "+genpts".into(),
        "-probesize".into(),
        PROBE_SIZE.into(),
        "-analyzeduration".into(),
        ANALYZE_DURATION.into(),
    ];
    if start > 0.5 {
        a.extend(["-ss".into(), format!("{start:.3}"), "-noaccurate_seek".into()]);
    }
    let audio_map = format!("0:a:{audio_track}?");
    a.extend(
        [
            "-i", input,
            "-map", "0:v:0",
            "-map", &audio_map,
            "-c:v", "copy",
            "-af", &sound_filter(delay_ms),
            "-c:a", "aac",
            "-b:a", "192k",
            "-ac", "2",
            "-sn",
            "-avoid_negative_ts", "make_zero",
            "-movflags", "frag_keyframe+empty_moov+default_base_moof+negative_cts_offsets",
            "-f", "mp4",
            "pipe:1",
        ]
        .map(String::from),
    );
    a
}

pub(super) async fn serve(State(state): State<ServerState>, method: Method, Path(id): Path<String>, RawQuery(query): RawQuery) -> Response {
    let known = state.registry.lock().unwrap_or_else(|e| e.into_inner()).contains_key(&id);
    if !known {
        return status(StatusCode::NOT_FOUND);
    }
    if method == Method::HEAD {
        return Response::builder()
            .status(StatusCode::OK)
            .header(header::ACCESS_CONTROL_ALLOW_ORIGIN, "*")
            .header(header::CONTENT_TYPE, "video/mp4")
            .body(Body::empty())
            .expect("valid response");
    }
    let param = |name: &str| query.as_deref().unwrap_or("").split('&').find_map(|p| p.strip_prefix(name)).map(str::to_owned);
    let start = param("start=").and_then(|v| v.parse::<f64>().ok()).filter(|v| v.is_finite() && *v >= 0.0).unwrap_or(0.0);
    let delay = param("delay=").and_then(|v| v.parse::<i32>().ok()).unwrap_or(0).clamp(-10000, 10000);
    let audio = param("audio=").and_then(|v| v.parse::<u32>().ok()).unwrap_or(0);

    let spawned = command("ffmpeg")
        .args(args(&format!("http://127.0.0.1:{}/stream/{id}", state.port), start, delay, audio))
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn();
    let Ok(mut child) = spawned else { return status(StatusCode::SERVICE_UNAVAILABLE) };
    let Some(out) = child.stdout.take() else { return status(StatusCode::INTERNAL_SERVER_ERROR) };
    // Dropping the body drops the stream, which owns the child and so stops ffmpeg.
    let stream = futures_util::stream::unfold((ReaderStream::new(out), child), |(mut s, c)| async move {
        futures_util::StreamExt::next(&mut s).await.map(|chunk| (chunk, (s, c)))
    });
    Response::builder()
        .status(StatusCode::OK)
        .header(header::ACCESS_CONTROL_ALLOW_ORIGIN, "*")
        .header(header::CONTENT_TYPE, "video/mp4")
        .body(Body::from_stream(stream))
        .expect("valid response")
}

fn status(code: StatusCode) -> Response {
    Response::builder().status(code).body(Body::empty()).expect("valid response")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sound_delay_becomes_a_filter() {
        assert_eq!(sound_filter(0), "aresample=async=1");
        assert_eq!(sound_filter(150), "adelay=150|150,aresample=async=1");
        assert_eq!(sound_filter(-250), "atrim=start=0.250,asetpts=PTS-STARTPTS,aresample=async=1");
    }

    #[test]
    fn skew_is_picture_start_minus_sound_start() {
        assert_eq!(skew_from("video,0.600000\naudio,0.000000\n"), 600);
        assert_eq!(skew_from("audio,0.100000\nvideo,0.000000\n"), -100);
        assert_eq!(skew_from("video,N/A\naudio,0.0\n"), 0);
        assert_eq!(skew_from(""), 0);
    }

    #[test]
    fn starts_at_the_asked_time_only_when_seeking() {
        assert!(!args("in", 0.0, 0, 0).contains(&"-ss".to_string()));
        let a = args("in", 90.5, 0, 1);
        let i = a.iter().position(|x| x == "-ss").unwrap();
        assert_eq!(a[i + 1], "90.500");
        assert!(a.contains(&"0:a:1?".to_string()));
        assert!(i < a.iter().position(|x| x == "-i").unwrap(), "-ss must come before -i to seek fast");
    }
}
