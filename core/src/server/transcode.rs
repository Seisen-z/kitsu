//! Makes sound playable. Browsers cannot decode Dolby or DTS audio, so for those videos
//! ffmpeg copies the picture and turns the sound into AAC, and the player plays that instead.
//! The output is a live stream (no length), so the player restarts it at the time you seek to.

use super::Registry;
use axum::body::Body;
use axum::extract::{Path, RawQuery, State};
use axum::http::{header, HeaderMap, StatusCode};
use axum::response::Response;
use std::process::Stdio;
use tokio::process::Command;
use tokio_util::io::ReaderStream;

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
    #[cfg(windows)]
    cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    cmd
}

/// True when ffmpeg can be started.
pub async fn available() -> bool {
    command("ffmpeg").arg("-version").stdout(Stdio::null()).stderr(Stdio::null()).status().await.map(|s| s.success()).unwrap_or(false)
}

/// Length of the video in seconds, read from its header.
pub async fn duration(url: &str) -> Option<f64> {
    let out = command("ffprobe")
        .args(["-v", "error", "-show_entries", "format=duration", "-of", "csv=p=0", url])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .await
        .ok()?;
    String::from_utf8_lossy(&out.stdout).trim().parse::<f64>().ok().filter(|d| *d > 0.0)
}

/// How many milliseconds the picture starts after the sound in the file (negative: before). A fragmented mp4
/// starts every track at zero, so without this correction the sound would play that much early.
pub async fn skew_ms(url: &str) -> i32 {
    let out = command("ffprobe")
        .args(["-v", "error", "-show_entries", "stream=codec_type,start_time", "-of", "csv=p=0", url])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .await;
    out.ok().map(|o| skew_from(&String::from_utf8_lossy(&o.stdout))).unwrap_or(0)
}

/// Reads ffprobe lines such as `video,0.600000` and `audio,0.000000`.
fn skew_from(text: &str) -> i32 {
    let start = |kind: &str| text.lines().find_map(|l| l.trim().strip_prefix(kind)?.strip_prefix(',')?.parse::<f64>().ok());
    match (start("video"), start("audio")) {
        (Some(v), Some(a)) => (((v - a) * 1000.0).round() as i32).clamp(-5000, 5000),
        _ => 0,
    }
}

/// The time of the picture frame ffmpeg can start from at or before `at`. Copying the picture can only start on
/// such a frame, so the player must treat this time as where the stream begins.
pub async fn start_near(url: &str, at: f64) -> f64 {
    if at <= 0.5 {
        return 0.0;
    }
    let out = command("ffprobe")
        .args(["-v", "error", "-select_streams", "v:0", "-read_intervals", &format!("{at:.3}%+#1"), "-show_entries", "packet=pts_time", "-of", "csv=p=0", url])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .await;
    out.ok().and_then(|o| String::from_utf8_lossy(&o.stdout).lines().next().and_then(|l| l.trim().parse::<f64>().ok())).filter(|k| *k >= 0.0 && *k <= at).unwrap_or(at)
}

/// Sound timing: a positive delay plays the sound later, a negative one earlier.
fn sound_filter(delay_ms: i32) -> String {
    let shift = match delay_ms {
        0 => String::new(),
        d if d > 0 => format!("adelay={d}|{d},"),
        d => format!("atrim=start={:.3},asetpts=PTS-STARTPTS,", -d as f64 / 1000.0),
    };
    format!("{shift}aresample=async=1:first_pts=0")
}

/// ffmpeg arguments: read `input` from `start` seconds, copy the picture, make the first sound track AAC.
fn args(input: &str, start: f64, delay_ms: i32) -> Vec<String> {
    let mut a: Vec<String> = vec!["-hide_banner".into(), "-loglevel".into(), "error".into(), "-fflags".into(), "+genpts".into()];
    if start > 0.5 {
        a.extend(["-ss".into(), format!("{start:.3}")]);
    }
    a.extend(
        ["-i", input, "-map", "0:v:0", "-map", "0:a:0?", "-c:v", "copy", "-af", &sound_filter(delay_ms), "-c:a", "aac", "-b:a", "192k", "-ac", "2", "-sn", "-movflags", "frag_keyframe+empty_moov+default_base_moof+negative_cts_offsets", "-f", "mp4", "pipe:1"]
            .map(String::from),
    );
    a
}

pub(super) async fn serve(State(registry): State<Registry>, Path(id): Path<String>, RawQuery(query): RawQuery, headers: HeaderMap) -> Response {
    let known = registry.lock().unwrap_or_else(|e| e.into_inner()).contains_key(&id);
    let host = headers.get(header::HOST).and_then(|v| v.to_str().ok());
    let (true, Some(host)) = (known, host) else { return status(StatusCode::NOT_FOUND) };
    let param = |name: &str| query.as_deref().unwrap_or("").split('&').find_map(|p| p.strip_prefix(name)).map(str::to_owned);
    let start = param("start=").and_then(|v| v.parse::<f64>().ok()).unwrap_or(0.0);
    let delay = param("delay=").and_then(|v| v.parse::<i32>().ok()).unwrap_or(0).clamp(-10000, 10000);

    let spawned = command("ffmpeg")
        .args(args(&format!("http://{host}/stream/{id}"), start.max(0.0), delay))
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .kill_on_drop(true)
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
        assert_eq!(sound_filter(0), "aresample=async=1:first_pts=0");
        assert_eq!(sound_filter(150), "adelay=150|150,aresample=async=1:first_pts=0");
        assert_eq!(sound_filter(-250), "atrim=start=0.250,asetpts=PTS-STARTPTS,aresample=async=1:first_pts=0");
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
        assert!(!args("in", 0.0, 0).contains(&"-ss".to_string()));
        let a = args("in", 90.5, 0);
        let i = a.iter().position(|x| x == "-ss").unwrap();
        assert_eq!(a[i + 1], "90.500");
        assert!(i < a.iter().position(|x| x == "-i").unwrap(), "-ss must come before -i to seek fast");
    }
}
