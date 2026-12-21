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
    /// Segments already downloaded ahead of time: token -> (bytes, content type), plus FIFO order so we evict oldest first.
    ahead: Mutex<(HashMap<String, (Bytes, String)>, VecDeque<String>)>,
    fetching: Mutex<HashSet<String>>,
}

/// How many segments are fetched ahead of the one the player asks for.
const PREFETCH: usize = 6;
/// The most prefetched segments held at once.
const AHEAD_MAX: usize = 24;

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
            if let Some(prev) = previous.replace(tok.clone()) {
                session.following.lock().unwrap_or_else(|e| e.into_inner()).insert(prev, tok.clone());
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

/// Starts downloading the segments that follow `tok`, so the player finds them ready.
fn prefetch(session: &Arc<HlsSession>, tok: &str) {
    let mut at = tok.to_string();
    for _ in 0..PREFETCH {
        let Some(next) = session.following.lock().unwrap_or_else(|e| e.into_inner()).get(&at).cloned() else { return };
        at = next.clone();
        if session.ahead.lock().unwrap_or_else(|e| e.into_inner()).0.contains_key(&next) {
            continue;
        }
        if !session.fetching.lock().unwrap_or_else(|e| e.into_inner()).insert(next.clone()) {
            continue;
        }
        let s = session.clone();
        tokio::spawn(async move {
            if let Some(url) = s.lookup(&next).filter(|u| !is_playlist_url(u)) {
                if let Ok((res, _)) = fetch_with_edges(&url, &s.referer, &s.edges).await {
                    let ctype = res.headers().get(header::CONTENT_TYPE).and_then(|v| v.to_str().ok()).unwrap_or("video/mp2t").to_string();
                    if let Ok(bytes) = res.bytes().await {
                        let mut ahead = s.ahead.lock().unwrap_or_else(|e| e.into_inner());
                        while ahead.0.len() >= AHEAD_MAX {
                            if let Some(oldest) = ahead.1.pop_front() {
                                ahead.0.remove(&oldest);
                            } else {
                                break;
                            }
                        }
                        ahead.0.insert(next.clone(), (bytes, ctype));
                        ahead.1.push_back(next.clone());
                    }
                }
            }
            s.fetching.lock().unwrap_or_else(|e| e.into_inner()).remove(&next);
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
    if !is_m3u8 && method != Method::HEAD {
        let ready = {
            let mut ahead = session.ahead.lock().unwrap_or_else(|e| e.into_inner());
            let tok_key = tok.unwrap_or("");
            let got = ahead.0.remove(tok_key);
            if got.is_some() {
                ahead.1.retain(|k| k != tok_key);
            }
            got
        };
        if let Some((bytes, ctype)) = ready {
            prefetch(&session, tok.unwrap_or(""));
            return Response::builder()
                .status(StatusCode::OK)
                .header(header::ACCESS_CONTROL_ALLOW_ORIGIN, "*")
                .header(header::CONTENT_TYPE, ctype)
                .body(Body::from(bytes))
                .expect("valid response");
        }
    }
    if !is_m3u8 && method != Method::HEAD {
        prefetch(&session, tok.unwrap_or(""));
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
}
