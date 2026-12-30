//! Picture cache. Covers, banners and episode thumbnails are fetched once, kept on disk, and served from there
//! afterwards, so a screen that is opened again shows its pictures at once and a host a window may not load
//! from (or that is blocked) still works.

use super::ServerState;
use axum::body::Body;
use axum::extract::{Query, State};
use axum::http::{header, StatusCode};
use axum::response::Response;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::time::Duration;
use tokio::sync::Semaphore;

const MAX_BYTES: usize = 12 * 1024 * 1024;
/// Caps simultaneous remote image fetches so pages with many category rows stay responsive on phones and TVs.
const MAX_CONCURRENT_FETCHES: usize = 12;

fn fetch_slots() -> &'static Semaphore {
    static SLOTS: OnceLock<Semaphore> = OnceLock::new();
    SLOTS.get_or_init(|| Semaphore::new(MAX_CONCURRENT_FETCHES))
}

fn client() -> &'static reqwest::Client {
    static CLIENT: OnceLock<reqwest::Client> = OnceLock::new();
    CLIENT.get_or_init(|| {
        reqwest::Client::builder()
            .user_agent("Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/124.0.0.0 Safari/537.36")
            .tcp_nodelay(true)
            .pool_max_idle_per_host(8)
            .connect_timeout(Duration::from_secs(8))
            .timeout(Duration::from_secs(25))
            .build()
            .expect("image http client")
    })
}

/// Stable file name for an address (64-bit FNV-1a).
fn key(url: &str) -> String {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in url.as_bytes() {
        h ^= u64::from(*b);
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    format!("{h:016x}")
}

fn reply(bytes: Vec<u8>, ctype: &str) -> Response {
    Response::builder()
        .status(StatusCode::OK)
        .header(header::ACCESS_CONTROL_ALLOW_ORIGIN, "*")
        .header(header::CONTENT_TYPE, ctype.to_string())
        // The window keeps it too, so a picture it has already shown is not even asked for again.
        .header(header::CACHE_CONTROL, "public, max-age=31536000, immutable")
        .body(Body::from(bytes))
        .expect("valid response")
}

fn fail(code: StatusCode) -> Response {
    Response::builder().status(code).header(header::ACCESS_CONTROL_ALLOW_ORIGIN, "*").body(Body::empty()).expect("valid response")
}

async fn from_disk(dir: &Path, k: &str) -> Option<(Vec<u8>, String)> {
    let bytes = tokio::fs::read(dir.join(k)).await.ok()?;
    let ctype = tokio::fs::read_to_string(dir.join(format!("{k}.ct"))).await.unwrap_or_else(|_| "image/jpeg".into());
    Some((bytes, ctype))
}

pub(super) async fn serve(State(state): State<ServerState>, Query(q): Query<HashMap<String, String>>) -> Response {
    let Some(url) = q.get("u").filter(|u| u.starts_with("http://") || u.starts_with("https://")) else { return fail(StatusCode::BAD_REQUEST) };
    let dir: Option<PathBuf> = state.images.lock().unwrap_or_else(|e| e.into_inner()).clone();
    let k = key(url);
    if let Some(dir) = &dir {
        if let Some((bytes, ctype)) = from_disk(dir, &k).await {
            return reply(bytes, &ctype);
        }
    }
    let Ok(_permit) = fetch_slots().acquire().await else { return fail(StatusCode::SERVICE_UNAVAILABLE) };
    // Another request for the same picture may have written it while we waited for a slot.
    if let Some(dir) = &dir {
        if let Some((bytes, ctype)) = from_disk(dir, &k).await {
            return reply(bytes, &ctype);
        }
    }
    let Ok(res) = crate::net::send(client().get(url)).await else { return fail(StatusCode::BAD_GATEWAY) };
    if !res.status().is_success() {
        return fail(StatusCode::NOT_FOUND);
    }
    let ctype = res.headers().get(header::CONTENT_TYPE).and_then(|v| v.to_str().ok()).unwrap_or("").to_string();
    if !ctype.starts_with("image/") {
        return fail(StatusCode::UNSUPPORTED_MEDIA_TYPE);
    }
    let Ok(bytes) = res.bytes().await else { return fail(StatusCode::BAD_GATEWAY) };
    if bytes.is_empty() || bytes.len() > MAX_BYTES {
        return fail(StatusCode::BAD_GATEWAY);
    }
    if let Some(dir) = &dir {
        if tokio::fs::create_dir_all(dir).await.is_ok() {
            let _ = tokio::fs::write(dir.join(format!("{k}.ct")), &ctype).await;
            // Written under another name first, so a second request never reads half a picture.
            static PART: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
            let part = dir.join(format!("{k}.{}.part", PART.fetch_add(1, std::sync::atomic::Ordering::Relaxed)));
            if tokio::fs::write(&part, &bytes).await.is_err() || tokio::fs::rename(&part, dir.join(&k)).await.is_err() {
                let _ = tokio::fs::remove_file(&part).await;
            }
        }
    }
    reply(bytes.to_vec(), &ctype)
}
