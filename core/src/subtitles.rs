//! Reads text subtitles out of a Matroska (mkv) video while it plays.
//! A browser video element cannot show mkv subtitle tracks, so the core pulls the cues out
//! and the UI draws them. The scan reads the file front to back and keeps adding cues.

use crate::server::StreamSource;
use matroska_demuxer::{Frame, MatroskaFile, TrackType};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::io::{self, BufReader, Read, Seek, SeekFrom};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use tokio::io::AsyncReadExt;
use tokio::runtime::Handle;
use tokio::sync::Notify;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Cue {
    pub start: f64,
    pub end: f64,
    /// May hold `<i>` and `</i>` for italics.
    pub text: String,
    /// Placed at the top of the screen, as signs and second speakers usually are.
    pub top: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SubTrack {
    pub id: u64,
    pub language: String,
    pub name: String,
}

/// Cues from `from` onward, and whether the scan has reached the end of the file.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CuePage {
    pub cues: Vec<Cue>,
    pub done: bool,
}

#[derive(Default)]
struct State {
    /// Stretches of lines styled as the opening (`true`) or the ending (`false`), as (start, end, is_opening).
    marks: Vec<(f64, f64, bool)>,
    tracks: Vec<SubTrack>,
    cues: HashMap<u64, Vec<Cue>>,
    /// Lines already kept, as (track, start, text). A jump makes the scan read a little of the same part twice.
    seen: std::collections::HashSet<(u64, u64, String)>,
    done: bool,
}

/// A background scan of one video. Dropping it stops the scan.
pub struct Scan {
    state: Mutex<State>,
    cancel: Arc<AtomicBool>,
    cancel_notify: Arc<Notify>,
    /// Seconds the player asked to be read next (as f64 bits), or `NO_FOCUS`.
    focus: Arc<AtomicU64>,
}

const NO_FOCUS: u64 = u64::MAX;

impl Drop for Scan {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Release);
        self.cancel_notify.notify_waiters();
    }
}

impl Scan {
    /// Starts scanning in the background. Must run inside a tokio runtime.
    pub fn start(source: Arc<dyn StreamSource>) -> Arc<Self> {
        let cancel = Arc::new(AtomicBool::new(false));
        let cancel_notify = Arc::new(Notify::new());
        let focus = Arc::new(AtomicU64::new(NO_FOCUS));
        let scan = Arc::new(Self {
            state: Mutex::new(State::default()),
            cancel: cancel.clone(),
            cancel_notify: cancel_notify.clone(),
            focus: focus.clone(),
        });
        let handle = Handle::current();
        // The worker holds only a weak link to the result, so dropping the scan ends it.
        let weak = Arc::downgrade(&scan);
        tokio::task::spawn_blocking(move || {
            let open = || {
                BufReader::with_capacity(
                    1 << 18,
                    SyncReader {
                        source: source.clone(),
                        handle: handle.clone(),
                        pos: 0,
                        reader: None,
                        cancel: cancel.clone(),
                        cancel_notify: cancel_notify.clone(),
                    },
                )
            };
            if let Err(e) = run(open, &weak, &focus) {
                eprintln!("[subs] scan ended early: {e}");
            }
            if let Some(scan) = weak.upgrade() {
                scan.lock().done = true;
            }
        });
        scan
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Asks the scan to read from `seconds` next, so the lines for where the player is arrive first.
    /// The part it skips is read afterwards.
    pub fn focus(&self, seconds: f64) {
        self.focus.store(seconds.max(0.0).to_bits(), Ordering::Relaxed);
    }

    pub fn tracks(&self) -> Vec<SubTrack> {
        self.lock().tracks.clone()
    }

    /// Opening and ending found from line styles such as "OP" and "ED". Only what the scan has reached so far.
    pub fn marks(&self) -> crate::SkipTimes {
        let s = self.lock();
        let span = |opening: bool| {
            let mut spans = s.marks.iter().filter(|m| m.2 == opening);
            let first = spans.next()?;
            let (start, end) = spans.fold((first.0, first.1), |(a, b), m| (a.min(m.0), b.max(m.1)));
            // The first lyric comes a few seconds after the opening begins.
            Some(crate::Span { start: (start - MARK_LEAD).max(0.0), end: end + MARK_TAIL })
        };
        crate::SkipTimes { intro: span(true), outro: span(false) }
    }

    pub fn cues(&self, track: u64, from: usize) -> CuePage {
        let s = self.lock();
        let cues = s.cues.get(&track).map(|c| c.iter().skip(from).cloned().collect()).unwrap_or_default();
        CuePage { cues, done: s.done }
    }
}

fn run<R: Read + Seek>(open: impl Fn() -> R, scan: &std::sync::Weak<Scan>, focus: &AtomicU64) -> Result<(), matroska_demuxer::DemuxError> {
    let began = std::time::Instant::now();
    let mut file = MatroskaFile::open(open())?;
    eprintln!("[subs] opened in {:.1}s", began.elapsed().as_secs_f32());
    let scale = file.info().timestamp_scale().get() as f64 / 1e9;
    let mut ass = HashMap::new();
    let mut tracks = Vec::new();
    for t in file.tracks().iter().filter(|t| t.track_type() == TrackType::Subtitle) {
        let kind = match t.codec_id() {
            "S_TEXT/ASS" | "S_TEXT/SSA" => Kind::Ass,
            "S_TEXT/UTF8" | "S_TEXT/WEBVTT" => Kind::Plain,
            _ => continue,
        };
        let id = t.track_number().get();
        ass.insert(id, kind);
        let language = t.language().unwrap_or("und").to_string();
        let name = readable_name(t.name(), &language);
        tracks.push(SubTrack { id, language, name });
    }
    let Some(live) = scan.upgrade() else { return Ok(()) };
    live.lock().tracks = tracks;
    drop(live);
    if ass.is_empty() {
        return Ok(());
    }

    let mut frame = Frame::default();
    // Where the last frame was, the stretches jumps skipped (read later, newest first), and where the current backfill must stop.
    let mut last = 0u64;
    let mut gaps: Vec<(u64, u64)> = Vec::new();
    let mut stop_at: Option<u64> = None;
    // Set after a failed jump: the file is reopened and frames up to here were already handled.
    let mut resume_after: Option<u64> = None;
    let mut can_jump = true;
    // Set at a jump: log how long the first frame and the first line take to arrive.
    let mut timing: Option<(std::time::Instant, bool, bool)> = None;
    loop {
        let asked = focus.swap(NO_FOCUS, Ordering::Relaxed);
        if asked != NO_FOCUS && can_jump && stop_at.is_none() {
            let target = (f64::from_bits(asked) / scale) as u64;
            // Only worth it when it is well ahead of what has been read.
            let mut jumped = false;
            if target > last + (10.0 / scale) as u64 {
                match file.seek(target) {
                    Ok(()) => jumped = true,
                    Err(e) => {
                        eprintln!("[subs] jump failed: {e}");
                        // A failed seek leaves the parser in a broken state, so open the file again
                        // and read on from the start, skipping what was already taken. No more jumps.
                        can_jump = false;
                        file = MatroskaFile::open(open())?;
                        resume_after = Some(last);
                    }
                }
            }
            eprintln!("[subs] focus {:.0}s last={:.0}s jumped={jumped}", f64::from_bits(asked), last as f64 * scale);
            if jumped {
                eprintln!("[subs] jump took {:.1}s", began.elapsed().as_secs_f32());
                timing = Some((std::time::Instant::now(), false, false));
                gaps.push((last, target));
            }
        }
        if !file.next_frame(&mut frame)? {
            eprintln!("[subs] reached the end, last={:.0}s gaps={gaps:?}", last as f64 * scale);
            let Some((from, until)) = gaps.pop() else { break };
            if file.seek(from).is_err() {
                break;
            }
            stop_at = Some(until);
            continue;
        }
        if resume_after.is_some_and(|done| frame.timestamp <= done) {
            continue;
        }
        resume_after = None;
        if stop_at.is_some_and(|until| frame.timestamp >= until) {
            // This stretch is done: go on to the next one that a jump left behind.
            let Some((from, until)) = gaps.pop() else { break };
            if file.seek(from).is_err() {
                break;
            }
            stop_at = Some(until);
            continue;
        }
        last = frame.timestamp;
        if let Some((at, got_frame, _)) = timing.as_mut() {
            if !*got_frame {
                *got_frame = true;
                eprintln!("[subs] first frame {:.1}s after the jump, at {:.0}s", at.elapsed().as_secs_f32(), frame.timestamp as f64 * scale);
            }
        }
        let Some(kind) = ass.get(&frame.track) else { continue };
        let start = frame.timestamp as f64 * scale;
        let end = start + frame.duration.unwrap_or(0) as f64 * scale;
        let marked = matches!(kind, Kind::Ass).then(|| style_of(&frame.data).and_then(|s| style_kind(&s))).flatten();
        if let (Some(opening), Some(live)) = (marked, scan.upgrade()) {
            live.lock().marks.push((start, end, opening));
        }
        let Some((text, top)) = cue_text(&frame.data, *kind) else { continue };
        if let Some((at, _, got_cue)) = timing.as_mut() {
            if !*got_cue {
                *got_cue = true;
                eprintln!("[subs] first line {:.1}s after the jump, at {:.0}s", at.elapsed().as_secs_f32(), start);
            }
        }
        let Some(live) = scan.upgrade() else { return Ok(()) };
        let mut state = live.lock();
        if state.seen.insert((frame.track, start.to_bits(), text.clone())) {
            state.cues.entry(frame.track).or_default().push(Cue { start, end, text, top });
        }
    }
    Ok(())
}

/// A track name people can read: "CR_Spanish(Latin_America)" becomes "Spanish (Latin America)".
/// A missing name falls back to the language.
pub(crate) fn readable_name(name: Option<&str>, language: &str) -> String {
    let cleaned = name.map(str::trim).unwrap_or("");
    let cleaned = cleaned.strip_prefix("CR_").or_else(|| cleaned.strip_prefix("CR ")).unwrap_or(cleaned);
    let cleaned = cleaned.replace('_', " ").replace('(', " (").replace("  ", " ");
    let cleaned = cleaned.trim();
    if !cleaned.is_empty() {
        return cleaned.to_string();
    }
    let known = match language {
        "eng" | "en" => "English", "jpn" | "ja" => "Japanese", "por" | "pt" => "Portuguese", "spa" | "es" => "Spanish",
        "fre" | "fra" | "fr" => "French", "ger" | "deu" | "de" => "German", "ita" | "it" => "Italian",
        "rus" | "ru" => "Russian", "ara" | "ar" => "Arabic", "ind" | "id" => "Indonesian", "may" | "msa" | "ms" => "Malay",
        "vie" | "vi" => "Vietnamese", "tha" | "th" => "Thai", "chi" | "zho" | "zh" => "Chinese", "kor" | "ko" => "Korean",
        "tur" | "tr" => "Turkish", "pol" | "pl" => "Polish", "hin" | "hi" => "Hindi", "heb" | "he" => "Hebrew",
        "ell" | "gre" | "el" => "Greek", "nld" | "dut" | "nl" => "Dutch", "swe" | "sv" => "Swedish", "dan" | "da" => "Danish",
        "fin" | "fi" => "Finnish", "nor" | "no" => "Norwegian", "ces" | "cze" | "cs" => "Czech", "hun" | "hu" => "Hungarian",
        "ron" | "rum" | "ro" => "Romanian", "bul" | "bg" => "Bulgarian", "ukr" | "uk" => "Ukrainian", "fas" | "per" | "fa" => "Persian",
        "hrv" | "hr" => "Croatian", "srp" | "sr" => "Serbian", "est" | "et" => "Estonian", "und" | "" => "Subtitles",
        other => return other.to_uppercase(),
    };
    known.to_string()
}

#[derive(Clone, Copy)]
enum Kind {
    Ass,
    Plain,
}

/// Seconds added before the first and after the last styled line of an opening or ending.
const MARK_LEAD: f64 = 3.0;
const MARK_TAIL: f64 = 2.0;

/// Whether an ASS style name belongs to the opening (`Some(true)`) or ending (`Some(false)`) song,
/// such as "OP", "OP-Romaji", "Opening", "ED1" or "Ending".
fn style_kind(style: &str) -> Option<bool> {
    let lower = style.to_lowercase();
    let mut tokens = lower.split(|c: char| !c.is_alphanumeric()).filter(|t| !t.is_empty());
    tokens.find_map(|t| {
        let word = t.trim_end_matches(|c: char| c.is_ascii_digit());
        match word {
            "op" | "opening" => Some(true),
            "ed" | "ending" => Some(false),
            _ => None,
        }
    })
}

/// The style name of one ASS block ("ReadOrder,Layer,Style,...").
fn style_of(data: &[u8]) -> Option<String> {
    String::from_utf8_lossy(data).splitn(4, ',').nth(2).map(|s| s.to_string())
}

/// The line to show for one subtitle block, and whether it goes at the top.
/// `None` for empty or drawing-only lines.
fn cue_text(data: &[u8], kind: Kind) -> Option<(String, bool)> {
    let raw = String::from_utf8_lossy(data);
    let (text, top) = match kind {
        Kind::Plain => (raw.trim().to_string(), false),
        // "ReadOrder,Layer,Style,Name,MarginL,MarginR,MarginV,Effect,Text"
        Kind::Ass => {
            let body = raw.splitn(9, ',').nth(8)?;
            if body.contains("\\p1") {
                return None;
            }
            clean_ass(body)
        }
    };
    (!text.is_empty()).then_some((text, top))
}

/// Turns ASS text into plain text with `<i>` for italics. Other `{\override}` codes are dropped.
/// The second value is true when the line asks for a top position (`\an7`, `\an8`, `\an9`).
fn clean_ass(s: &str) -> (String, bool) {
    let mut out = String::new();
    let (mut top, mut italic) = (false, false);
    let mut rest = s;
    while let Some(open) = rest.find('{') {
        out.push_str(&rest[..open]);
        let Some(close) = rest[open..].find('}') else {
            rest = "";
            break;
        };
        let code = &rest[open + 1..open + close];
        top |= ["\\an7", "\\an8", "\\an9"].iter().any(|t| code.contains(t));
        // The last italic switch in the block wins.
        let on = code.rfind("\\i1");
        let off = code.rfind("\\i0");
        match (on, off) {
            (Some(a), Some(b)) if a > b => italic = switch(&mut out, italic, true),
            (Some(_), None) => italic = switch(&mut out, italic, true),
            (_, Some(_)) => italic = switch(&mut out, italic, false),
            _ => {}
        }
        rest = &rest[open + close + 1..];
    }
    out.push_str(rest);
    if italic {
        out.push_str("</i>");
    }
    let text = out.replace("\\N", "\n").replace("\\n", "\n").replace("\\h", " ");
    (text.trim().to_string(), top)
}

fn switch(out: &mut String, was: bool, now: bool) -> bool {
    if was != now {
        out.push_str(if now { "<i>" } else { "</i>" });
    }
    now
}

/// Lets the blocking demuxer read an async source.
struct SyncReader {
    source: Arc<dyn StreamSource>,
    handle: Handle,
    pos: u64,
    reader: Option<crate::server::Reader>,
    cancel: Arc<AtomicBool>,
    cancel_notify: Arc<Notify>,
}

impl Read for SyncReader {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if self.cancel.load(Ordering::Acquire) {
            return Err(io::Error::new(io::ErrorKind::Interrupted, "scan stopped"));
        }
        if self.pos >= self.source.len() {
            return Ok(0);
        }
        let cancel = &self.cancel;
        let notify = &self.cancel_notify;
        if self.reader.is_none() {
            let opened = self.handle.block_on(async {
                let notified = notify.notified();
                tokio::pin!(notified);
                if cancel.load(Ordering::Acquire) {
                    return Err(io::Error::new(io::ErrorKind::Interrupted, "scan stopped"));
                }
                tokio::select! {
                    biased;
                    _ = &mut notified => Err(io::Error::new(io::ErrorKind::Interrupted, "scan stopped")),
                    res = self.source.open(self.pos) => res,
                }
            })?;
            self.reader = Some(opened);
        }
        let reader = self.reader.as_mut().expect("reader opened above");
        let n = self.handle.block_on(async {
            let notified = notify.notified();
            tokio::pin!(notified);
            if cancel.load(Ordering::Acquire) {
                return Err(io::Error::new(io::ErrorKind::Interrupted, "scan stopped"));
            }
            tokio::select! {
                biased;
                _ = &mut notified => Err(io::Error::new(io::ErrorKind::Interrupted, "scan stopped")),
                res = reader.read(buf) => res,
            }
        })?;
        self.pos += n as u64;
        Ok(n)
    }
}

impl Seek for SyncReader {
    fn seek(&mut self, to: SeekFrom) -> io::Result<u64> {
        let target = match to {
            SeekFrom::Start(n) => n as i128,
            SeekFrom::Current(d) => self.pos as i128 + d as i128,
            SeekFrom::End(d) => self.source.len() as i128 + d as i128,
        };
        if target < 0 {
            return Err(io::Error::new(io::ErrorKind::InvalidInput, "seek before start"));
        }
        let target = target as u64;
        if target != self.pos {
            self.reader = None;
            self.pos = target;
        }
        Ok(self.pos)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn track_names_are_plain_language() {
        assert_eq!(readable_name(Some("CR_English"), "und"), "English");
        assert_eq!(readable_name(Some("CR_Spanish(Latin_America)"), "spa"), "Spanish (Latin America)");
        assert_eq!(readable_name(Some("CR_Portuguese(Brazil)"), "por"), "Portuguese (Brazil)");
        assert_eq!(readable_name(None, "fre"), "French");
        assert_eq!(readable_name(Some(" "), "und"), "Subtitles");
        assert_eq!(readable_name(None, "xyz"), "XYZ");
    }

    fn text(data: &[u8]) -> Option<(String, bool)> {
        cue_text(data, Kind::Ass)
    }

    #[test]
    fn reads_the_text_of_an_ass_line() {
        let line = b"3,0,Default,,0,0,0,,{\\fs40}Hello\\Nthere";
        assert_eq!(text(line), Some(("Hello\nthere".into(), false)));
    }

    #[test]
    fn keeps_italics_and_top_position() {
        assert_eq!(text(b"3,0,Default,,0,0,0,,{\\an8\\i1}Far away{\\i0} now"), Some(("<i>Far away</i> now".into(), true)));
        assert_eq!(text(b"3,0,Default,,0,0,0,,{\\i1}Never closed"), Some(("<i>Never closed</i>".into(), false)));
    }

    #[test]
    fn commas_in_the_text_are_kept() {
        let line = b"3,0,Default,,0,0,0,,Well, yes, it is";
        assert_eq!(text(line).map(|t| t.0).as_deref(), Some("Well, yes, it is"));
    }

    #[test]
    fn drawing_and_empty_lines_are_skipped() {
        assert_eq!(text(b"1,0,Default,,0,0,0,,{\\p1}m 0 0 l 10 10"), None);
        assert_eq!(text(b"1,0,Default,,0,0,0,,{\\an8}"), None);
        assert_eq!(cue_text(b"  ", Kind::Plain), None);
    }

    #[test]
    fn plain_text_passes_through() {
        assert_eq!(cue_text(b"Hi there", Kind::Plain), Some(("Hi there".into(), false)));
    }

    #[test]
    fn song_styles_are_told_from_dialogue_styles() {
        assert_eq!(style_kind("OP"), Some(true));
        assert_eq!(style_kind("OP-Romaji"), Some(true));
        assert_eq!(style_kind("Opening 2"), Some(true));
        assert_eq!(style_kind("ED1"), Some(false));
        assert_eq!(style_kind("Ending_kanji"), Some(false));
        assert_eq!(style_kind("Default"), None);
        assert_eq!(style_kind("Operator"), None);
        assert_eq!(style_kind("Edge"), None);
    }

    #[test]
    fn the_style_is_the_third_field() {
        assert_eq!(style_of(b"12,0,OP-Jp,,0,0,0,,{\\k20}la").as_deref(), Some("OP-Jp"));
    }
}
