//! Scoped local HLS proxy for `StreamServer`.
//! Rewrites `.m3u8` playlists and streams segments with the session's `Referer` and edge-host fallback.
//! Upstream URLs are registered into a per-session token table so this endpoint can never act as an open proxy.

use super::ServerState;
use crate::hls::{fetch_with_edges, resolve_url};
use axum::body::{Body, Bytes};
use axum::extract::{Path, RawQuery, State};
use axum::http::{header, Method, StatusCode};
use axum::response::Response;
use futures_util::TryStreamExt;
use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::sync::Notify;

pub(crate) type HlsRegistry = Arc<Mutex<HashMap<String, Arc<HlsSession>>>>;

pub struct HlsSession {
    m3u8: String,
    referer: String,
    edges: Vec<String>,
    /// Token -> upstream absolute URL (and reverse map so repeated playlists reuse tokens).
    tokens: Mutex<(HashMap<String, String>, HashMap<String, String>)>,
    next_token: AtomicU64,
    /// Segment token -> the token of the segment after it, so the next ones can be fetched ahead of the player.
    following: Mutex<HashMap<String, String>>,
    ahead: Mutex<Ahead>,
    fetching: Mutex<HashSet<String>>,
    /// Told each time something in `fetching` is done.
    fetched: Notify,
    /// The first segment of each quality. The player reads all of these before it plays, to see what each one is.
    first: Mutex<HashSet<String>>,
    /// How many qualities the video has.
    variants: AtomicU64,
}

/// How many segments are fetched ahead of the one the player asks for.
const PREFETCH: usize = 6;
/// Right after a start or a seek the player waits for one segment, so fewer others compete with it.
const PREFETCH_AFTER_JUMP: usize = 2;
/// How long the player waits for a segment that is already on its way before it is asked for again.
const JOIN_WAIT: Duration = Duration::from_secs(20);
/// A download ahead of time that takes longer than this is given up.
const AHEAD_WAIT: Duration = Duration::from_secs(60);
/// More qualities than this are not opened ahead of time.
const WARM_MAX: usize = 8;
/// The most prefetched segments held at once.
const AHEAD_MAX: usize = 24;
/// The most memory they may use. TV sticks have about 1 GB for everything, so Android gets far less.
const AHEAD_BYTES: usize = if cfg!(target_os = "android") { 40 << 20 } else { 160 << 20 };

/// Segments downloaded ahead of the player, oldest first in `order`.
#[derive(Default)]
struct Ahead {
    segments: HashMap<String, (Bytes, String)>,
    order: VecDeque<String>,
}

impl Ahead {
    fn bytes(&self) -> usize {
        self.segments.values().map(|(b, _)| b.len()).sum()
    }

    fn take(&mut self, tok: &str) -> Option<(Bytes, String)> {
        let got = self.segments.remove(tok);
        if got.is_some() {
            self.order.retain(|k| k != tok);
        }
        got
    }

    /// Makes room for `incoming` more bytes by dropping segments that are not about to play (left over from before
    /// a seek). Segments in `soon` are never dropped. False when there is still no room.
    fn make_room(&mut self, incoming: usize, soon: &HashSet<String>, max_bytes: usize) -> bool {
        while self.segments.len() >= AHEAD_MAX || self.bytes() + incoming > max_bytes {
            let Some(at) = self.order.iter().position(|k| !soon.contains(k)) else { return false };
            if let Some(old) = self.order.remove(at) {
                self.segments.remove(&old);
            }
        }
        true
    }

    fn put(&mut self, tok: String, bytes: Bytes, ctype: String) {
        if self.segments.insert(tok.clone(), (bytes, ctype)).is_none() {
            self.order.push_back(tok);
        }
    }
}

impl HlsSession {
    pub fn new(m3u8: String, referer: String, edges: Vec<String>) -> Self {
        Self {
            m3u8,
            referer,
            edges,
            tokens: Mutex::default(),
            next_token: AtomicU64::new(1),
            following: Mutex::default(),
            ahead: Mutex::default(),
            fetching: Mutex::default(),
            fetched: Notify::new(),
            first: Mutex::default(),
            variants: AtomicU64::new(0),
        }
    }

    fn register_url(&self, url: String) -> String {
        let mut guard = self.tokens.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(existing) = guard.1.get(&url) {
            return existing.clone();
        }
        let tok = format!("{:x}", self.next_token.fetch_add(1, Ordering::Relaxed));
        guard.0.insert(tok.clone(), url.clone());
        guard.1.insert(url, tok.clone());
        tok
    }

    fn lookup(&self, tok: &str) -> Option<String> {
        self.tokens.lock().unwrap_or_else(|e| e.into_inner()).0.get(tok).cloned()
    }

    /// Marks `tok` as being downloaded. False when it already is.
    fn begin(&self, tok: &str) -> bool {
        self.fetching.lock().unwrap_or_else(|e| e.into_inner()).insert(tok.to_string())
    }

    /// Keeps what was downloaded (if anything) and lets a player that waits for it go on.
    fn end(&self, tok: &str, got: Option<(Bytes, String)>, soon: &HashSet<String>) {
        if let Some((bytes, ctype)) = got {
            let mut ahead = self.ahead.lock().unwrap_or_else(|e| e.into_inner());
            if ahead.make_room(bytes.len(), soon, AHEAD_BYTES) {
                ahead.put(tok.to_string(), bytes, ctype);
            }
        }
        self.fetching.lock().unwrap_or_else(|e| e.into_inner()).remove(tok);
        self.fetched.notify_waiters();
    }

    /// What was downloaded ahead for `tok`. When it is still on its way, waits for it instead of downloading it twice.
    async fn ready(&self, tok: &str) -> Option<(Bytes, String)> {
        let until = tokio::time::Instant::now() + JOIN_WAIT;
        loop {
            let done = self.fetched.notified();
            tokio::pin!(done);
            done.as_mut().enable();
            // Looked at before the store: a download is stored first and only then no longer under way.
            let coming = self.fetching.lock().unwrap_or_else(|e| e.into_inner()).contains(tok);
            let got = self.ahead.lock().unwrap_or_else(|e| e.into_inner()).take(tok);
            if got.is_some() || !coming {
                return got;
            }
            if tokio::time::timeout_at(until, done).await.is_err() {
                return None;
            }
        }
    }

    /// True for a segment the player reads only to see what a quality is, before it has chosen one.
    fn only_a_look(&self, tok: &str) -> bool {
        self.variants.load(Ordering::Relaxed) > 1 && self.first.lock().unwrap_or_else(|e| e.into_inner()).contains(tok)
    }
}

fn status(code: StatusCode) -> Response {
    Response::builder()
        .status(code)
        .header(header::ACCESS_CONTROL_ALLOW_ORIGIN, "*")
        .body(Body::empty())
        .expect("valid response")
}

fn rewrite_playlist(text: &str, base_url: &str, stream_id: &str, session: &HlsSession) -> String {
    let make_proxy = |raw: &str| {
        let abs = resolve_url(base_url, raw);
        let tok = session.register_url(abs);
        format!("/hls/{stream_id}/seg?k={tok}")
    };

    // The lines of a master playlist are qualities, not segments that play one after another.
    let master = text.contains("#EXT-X-STREAM-INF");
    let mut out = Vec::new();
    let mut previous: Option<String> = None;
    for line in text.lines() {
        let t = line.trim();
        if t.is_empty() {
            out.push(String::new());
        } else if t.starts_with('#') {
            out.push(rewrite_uri_attrs(line, &make_proxy));
        } else {
            let tok = session.register_url(resolve_url(base_url, t));
            if !master {
                match previous.replace(tok.clone()) {
                    Some(prev) => { session.following.lock().unwrap_or_else(|e| e.into_inner()).insert(prev, tok.clone()); }
                    None => { session.first.lock().unwrap_or_else(|e| e.into_inner()).insert(tok.clone()); }
                }
            }
            out.push(format!("/hls/{stream_id}/seg?k={tok}"));
        }
    }
    out.join("\n")
}

fn rewrite_uri_attrs(line: &str, make_proxy: &impl Fn(&str) -> String) -> String {
    let mut out = String::with_capacity(line.len());
    let mut rest = line;
    while let Some(pos) = rest.find("URI=\"") {
        out.push_str(&rest[..pos + 5]);
        let after = &rest[pos + 5..];
        let Some(end) = after.find('"') else {
            out.push_str(after);
            return out;
        };
        out.push_str(&make_proxy(&after[..end]));
        out.push('"');
        rest = &after[end + 1..];
    }
    out.push_str(rest);
    out
}

fn is_playlist_url(url: &str) -> bool {
    url.split('?').next().unwrap_or(url).to_ascii_lowercase().ends_with(".m3u8")
}

/// Downloads one segment in full.
async fn load(session: &HlsSession, tok: &str) -> Option<(Bytes, String)> {
    let url = session.lookup(tok).filter(|u| !is_playlist_url(u))?;
    let work = async {
        let (res, _) = fetch_with_edges(&url, &session.referer, &session.edges).await.ok()?;
        let ctype = res.headers().get(header::CONTENT_TYPE).and_then(|v| v.to_str().ok()).unwrap_or("video/mp2t").to_string();
        Some((res.bytes().await.ok()?, ctype))
    };
    tokio::time::timeout(AHEAD_WAIT, work).await.ok().flatten()
}

/// Starts downloading the `count` segments that follow `tok`, so the player finds them ready.
fn prefetch(session: &Arc<HlsSession>, tok: &str, count: usize) {
    let coming: Vec<String> = {
        let following = session.following.lock().unwrap_or_else(|e| e.into_inner());
        std::iter::successors(following.get(tok), |t| following.get(*t)).take(count).cloned().collect()
    };
    let soon: Arc<HashSet<String>> = Arc::new(coming.iter().cloned().collect());
    for next in coming {
        {
            let mut ahead = session.ahead.lock().unwrap_or_else(|e| e.into_inner());
            if ahead.segments.contains_key(&next) {
                continue;
            }
            // Full of segments that play sooner: the rest wait until some of those are used.
            if !ahead.make_room(1, &soon, AHEAD_BYTES) {
                return;
            }
        }
        if !session.begin(&next) {
            continue;
        }
        let s = session.clone();
        let soon = soon.clone();
        tokio::spawn(async move {
            let got = load(&s, &next).await;
            s.end(&next, got, &soon);
        });
    }
}

/// The player opens every quality one after another before it shows anything: its playlist, then its first segment.
/// Fetching all of those at the same time turns that long wait into about the time of the slowest one.
fn warm(session: &Arc<HlsSession>, stream_id: &str, master: &str) {
    let prefix = format!("/hls/{stream_id}/seg?k=");
    let mut toks: Vec<String> = master.lines().filter_map(|l| l.trim().strip_prefix(prefix.as_str())).map(str::to_string).collect();
    toks.sort();
    toks.dedup();
    session.variants.store(toks.len() as u64, Ordering::Relaxed);
    if toks.len() > WARM_MAX {
        return;
    }
    for tok in toks {
        if session.ahead.lock().unwrap_or_else(|e| e.into_inner()).segments.contains_key(&tok) || !session.begin(&tok) {
            continue;
        }
        let (s, id, prefix) = (session.clone(), stream_id.to_string(), prefix.clone());
        tokio::spawn(async move {
            let none = HashSet::new();
            let work = async {
                let url = s.lookup(&tok)?;
                let (res, at) = fetch_with_edges(&url, &s.referer, &s.edges).await.ok()?;
                // Anything this large is not a playlist.
                if res.content_length().is_some_and(|n| n > 4 << 20) {
                    return None;
                }
                let text = res.text().await.ok()?;
                text.trim_start().starts_with("#EXTM3U").then(|| rewrite_playlist(&text, &at, &id, &s))
            };
            let text = tokio::time::timeout(AHEAD_WAIT, work).await.ok().flatten();
            let first = text
                .as_deref()
                .and_then(|t| t.lines().find_map(|l| l.trim().strip_prefix(prefix.as_str())))
                .map(str::to_string)
                .filter(|t| s.begin(t));
            s.end(&tok, text.map(|t| (Bytes::from(t), "application/vnd.apple.mpegurl".to_string())), &none);
            if let Some(first) = first {
                let got = load(&s, &first).await;
                s.end(&first, got, &none);
            }
        });
    }
}

pub(super) async fn serve_master(State(state): State<ServerState>, method: Method, Path(id): Path<String>) -> Response {
    let session = state.hls.lock().unwrap_or_else(|e| e.into_inner()).get(&id).cloned();
    let Some(session) = session else { return status(StatusCode::NOT_FOUND) };
    if method == Method::HEAD {
        return Response::builder()
            .status(StatusCode::OK)
            .header(header::ACCESS_CONTROL_ALLOW_ORIGIN, "*")
            .header(header::CONTENT_TYPE, "application/vnd.apple.mpegurl")
            .body(Body::empty())
            .expect("valid response");
    }
    let Ok((res, final_url)) = fetch_with_edges(&session.m3u8, &session.referer, &session.edges).await else {
        return status(StatusCode::BAD_GATEWAY);
    };
    let Ok(text) = res.text().await else {
        return status(StatusCode::BAD_GATEWAY);
    };
    let rewritten = rewrite_playlist(&text, &final_url, &id, &session);
    if text.contains("#EXT-X-STREAM-INF") {
        warm(&session, &id, &rewritten);
    }
    Response::builder()
        .status(StatusCode::OK)
        .header(header::ACCESS_CONTROL_ALLOW_ORIGIN, "*")
        .header(header::CONTENT_TYPE, "application/vnd.apple.mpegurl")
        .body(Body::from(rewritten))
        .expect("valid response")
}

pub(super) async fn serve_seg(
    State(state): State<ServerState>,
    method: Method,
    Path(id): Path<String>,
    RawQuery(query): RawQuery,
) -> Response {
    let session = state.hls.lock().unwrap_or_else(|e| e.into_inner()).get(&id).cloned();
    let Some(session) = session else { return status(StatusCode::NOT_FOUND) };
    let tok = query
        .as_deref()
        .unwrap_or("")
        .split('&')
        .find_map(|p| p.strip_prefix("k="));
    let Some(url) = tok.and_then(|t| session.lookup(t)) else {
        return status(StatusCode::NOT_FOUND);
    };
    let is_m3u8 = is_playlist_url(&url);
    if method != Method::HEAD {
        let tok = tok.unwrap_or("");
        let look = is_m3u8 || session.only_a_look(tok);
        if let Some((bytes, ctype)) = session.ready(tok).await {
            if !look {
                prefetch(&session, tok, PREFETCH);
            }
            return Response::builder()
                .status(StatusCode::OK)
                .header(header::ACCESS_CONTROL_ALLOW_ORIGIN, "*")
                .header(header::CONTENT_TYPE, ctype)
                .body(Body::from(bytes))
                .expect("valid response");
        }
        if !look {
            prefetch(&session, tok, PREFETCH_AFTER_JUMP);
        }
    }
    if method == Method::HEAD {
        return Response::builder()
            .status(StatusCode::OK)
            .header(header::ACCESS_CONTROL_ALLOW_ORIGIN, "*")
            .header(header::CONTENT_TYPE, if is_m3u8 { "application/vnd.apple.mpegurl" } else { "video/mp2t" })
            .body(Body::empty())
            .expect("valid response");
    }
    let Ok((res, final_url)) = fetch_with_edges(&url, &session.referer, &session.edges).await else {
        return status(StatusCode::BAD_GATEWAY);
    };
    let ctype_hdr = res
        .headers()
        .get(header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .to_string();
    let ctype_low = ctype_hdr.to_ascii_lowercase();
    let looks_like_playlist = is_m3u8
        || ctype_low.contains("mpegurl")
        || ctype_low.contains("text/plain")
        || res.content_length().is_some_and(|n| n < 512 * 1024 && !ctype_low.starts_with("video/"));
    if looks_like_playlist {
        let Ok(bytes) = res.bytes().await else {
            return status(StatusCode::BAD_GATEWAY);
        };
        if let Ok(text) = std::str::from_utf8(&bytes) {
            if text.trim_start().starts_with("#EXTM3U") {
                let rewritten = rewrite_playlist(text, &final_url, &id, &session);
                return Response::builder()
                    .status(StatusCode::OK)
                    .header(header::ACCESS_CONTROL_ALLOW_ORIGIN, "*")
                    .header(header::CONTENT_TYPE, "application/vnd.apple.mpegurl")
                    .body(Body::from(rewritten))
                    .expect("valid response");
            }
        }
        let ctype = if ctype_hdr.is_empty() { "video/mp2t".to_string() } else { ctype_hdr };
        return Response::builder()
            .status(StatusCode::OK)
            .header(header::ACCESS_CONTROL_ALLOW_ORIGIN, "*")
            .header(header::CONTENT_TYPE, ctype)
            .body(Body::from(bytes))
            .expect("valid response");
    }
    let ctype = if ctype_hdr.is_empty() { "video/mp2t".to_string() } else { ctype_hdr };
    let stream = res.bytes_stream().map_err(std::io::Error::other);
    Response::builder()
        .status(StatusCode::OK)
        .header(header::ACCESS_CONTROL_ALLOW_ORIGIN, "*")
        .header(header::CONTENT_TYPE, ctype)
        .body(Body::from_stream(stream))
        .expect("valid response")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn set(toks: &[&str]) -> HashSet<String> {
        toks.iter().map(|t| t.to_string()).collect()
    }

    #[test]
    fn a_full_store_drops_old_segments_but_never_the_ones_about_to_play() {
        let mut a = Ahead::default();
        for t in ["old1", "old2", "next1", "next2"] {
            a.put(t.into(), Bytes::from(vec![0; 10]), "video/mp2t".into());
        }
        // 40 of 45 bytes used: 10 more need one old segment gone, 20 more need both.
        assert!(a.make_room(10, &set(&["next1", "next2"]), 45));
        assert!(!a.segments.contains_key("old1") && a.segments.contains_key("old2"));
        assert!(a.make_room(25, &set(&["next1", "next2"]), 45));
        assert!(!a.make_room(30, &set(&["next1", "next2"]), 45));
        assert!(a.segments.contains_key("next1") && a.segments.contains_key("next2"));
        assert_eq!(a.order.len(), a.segments.len());
    }

    #[test]
    fn the_number_of_segments_is_limited_and_taking_one_frees_its_place() {
        let mut a = Ahead::default();
        for i in 0..AHEAD_MAX {
            a.put(format!("s{i}"), Bytes::from_static(b"x"), "video/mp2t".into());
        }
        let all: HashSet<String> = a.segments.keys().cloned().collect();
        assert!(!a.make_room(1, &all, AHEAD_BYTES));
        assert!(a.take("s3").is_some());
        assert!(a.make_room(1, &all, AHEAD_BYTES));
        assert!(a.take("s3").is_none());
    }

    #[test]
    fn rewrites_variants_and_key_uris_to_scoped_tokens() {
        let s = HlsSession::new("https://cdn.example/a/master.m3u8".into(), "https://embed.example/".into(), vec![]);
        let input = "#EXTM3U\n#EXT-X-KEY:METHOD=AES-128,URI=\"key.bin\"\n#EXTINF:6.0,\nseg001.ts\n";
        let out = rewrite_playlist(input, "https://cdn.example/a/master.m3u8", "abc123", &s);
        assert!(out.contains("URI=\"/hls/abc123/seg?k=1\""));
        assert!(out.contains("\n/hls/abc123/seg?k=2"));
        assert_eq!(s.lookup("1").as_deref(), Some("https://cdn.example/a/key.bin"));
        assert_eq!(s.lookup("2").as_deref(), Some("https://cdn.example/a/seg001.ts"));
    }

    #[tokio::test]
    async fn opening_all_qualities_fetches_each_thing_once_and_nothing_more() {
        use axum::routing::get;
        let hits: Arc<Mutex<Vec<String>>> = Arc::default();
        let seen = hits.clone();
        let app = axum::Router::new().route(
            "/{*path}",
            get(move |Path(path): Path<String>| {
                let seen = seen.clone();
                async move {
                    seen.lock().unwrap().push(path.clone());
                    tokio::time::sleep(Duration::from_millis(150)).await;
                    let (kind, body) = match path.as_str() {
                        "master.m3u8" => ("application/vnd.apple.mpegurl", "#EXTM3U\n#EXT-X-STREAM-INF:BANDWIDTH=1\nlow.m3u8\n#EXT-X-STREAM-INF:BANDWIDTH=2\nhigh.m3u8\n".to_string()),
                        "low.m3u8" | "high.m3u8" => {
                            let q = path.trim_end_matches(".m3u8");
                            let list: String = (0..12).map(|n| format!("#EXTINF:6,\n{q}{n}.ts\n")).collect();
                            ("application/vnd.apple.mpegurl", format!("#EXTM3U\n{list}"))
                        }
                        _ => ("video/mp2t", format!("data of {path}")),
                    };
                    ([(header::CONTENT_TYPE, kind)], body)
                }
            }),
        );
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let up = format!("http://{}", listener.local_addr().unwrap());
        tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });

        let server = super::super::StreamServer::start().await.unwrap();
        let entry = server.add_hls(HlsSession::new(format!("{up}/master.m3u8"), String::new(), vec![]));
        let base = entry.url.split("/hls/").next().unwrap().to_string();
        let read = |path: String| {
            let base = base.clone();
            async move { reqwest::get(format!("{base}{path}")).await.unwrap().text().await.unwrap() }
        };
        let links = |text: &str| text.lines().filter(|l| l.starts_with("/hls/")).map(str::to_string).collect::<Vec<_>>();
        let count = |name: &str| hits.lock().unwrap().iter().filter(|h| h.as_str() == name).count();

        // The way the player opens a video: every playlist, then the first segment of each.
        let master = read(entry.url[base.len()..].to_string()).await;
        let mut lists = Vec::new();
        for v in links(&master) {
            lists.push(links(&read(v).await));
        }
        assert_eq!(lists.len(), 2);
        assert_eq!(read(lists[0][0].clone()).await, "data of low0.ts");
        assert_eq!(read(lists[1][0].clone()).await, "data of high0.ts");
        tokio::time::sleep(Duration::from_millis(100)).await;
        for once in ["master.m3u8", "low.m3u8", "high.m3u8", "low0.ts", "high0.ts"] {
            assert_eq!(count(once), 1, "{once}");
        }
        assert_eq!(hits.lock().unwrap().len(), 5, "nothing else is downloaded before a quality is chosen");

        // Playing on: each segment is right, comes from one download, and only the chosen quality is fetched.
        for n in 1..8 {
            assert_eq!(read(lists[1][n].clone()).await, format!("data of high{n}.ts"));
            assert_eq!(count(&format!("high{n}.ts")), 1);
        }
        assert_eq!(count("low1.ts"), 0);
    }
}
