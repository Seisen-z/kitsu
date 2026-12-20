//! Local HTTP server. The player always plays `http://127.0.0.1:<port>/stream/<id>`.

pub mod hls;
mod image;
mod http_source;
mod range;
mod source;
pub mod transcode;

pub use hls::HlsSession;
pub use range::ByteRange;
pub use http_source::{HttpOpen, HttpSource};
pub(crate) use source::content_type_for;
pub use source::{FileSource, OpenFuture, Reader, StreamSource};

use crate::error::{CoreError, ErrorKind, Result};
use axum::body::Body;
use axum::extract::{Path, RawQuery, State};
use axum::http::{header, HeaderMap, HeaderValue, Method, StatusCode};
use axum::response::Response;
use axum::routing::get;
use axum::Router;
use std::collections::HashMap;
use std::hash::{BuildHasher, Hasher};
use std::net::SocketAddr;
use std::sync::{Arc, Mutex};
use tokio::io::AsyncReadExt;
use tokio::net::TcpListener;
use tokio::task::JoinHandle;
use tokio_util::io::ReaderStream;

pub(crate) type Registry = Arc<Mutex<HashMap<String, Arc<dyn StreamSource>>>>;
pub(crate) type SniffRegistry = Arc<Mutex<HashMap<String, tokio::sync::oneshot::Sender<(String, String)>>>>;

#[derive(Clone)]
pub(crate) struct ServerState {
    pub(crate) registry: Registry,
    pub(crate) hls: hls::HlsRegistry,
    pub(crate) sniffs: SniffRegistry,
    pub(crate) port: u16,
    /// Where pictures are kept on disk. None keeps them in memory only for the moment (no caching).
    pub(crate) images: Arc<Mutex<Option<std::path::PathBuf>>>,
    /// Ready-made playlists by stream id, for saved videos that play through an HLS playlist.
    pub(crate) playlists: Arc<Mutex<HashMap<String, String>>>,
}

/// A source the server is serving.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StreamEntry {
    pub id: String,
    pub url: String,
}

/// Serves registered sources on a random local port. Stops when dropped.
pub struct StreamServer {
    addr: SocketAddr,
    registry: Registry,
    hls: hls::HlsRegistry,
    sniffs: SniffRegistry,
    images: Arc<Mutex<Option<std::path::PathBuf>>>,
    playlists: Arc<Mutex<HashMap<String, String>>>,
    task: JoinHandle<()>,
}

impl StreamServer {
    /// Starts listening on 127.0.0.1. Must run inside a tokio runtime.
    pub async fn start() -> Result<Self> {
        let listener = TcpListener::bind("127.0.0.1:0")
            .await
            .map_err(|e| CoreError::new(ErrorKind::Network, format!("Could not start the local server: {e}")))?;
        let addr = listener
            .local_addr()
            .map_err(|e| CoreError::new(ErrorKind::Network, format!("Could not start the local server: {e}")))?;
        let registry = Registry::default();
        let hls = hls::HlsRegistry::default();
        let sniffs = SniffRegistry::default();
        let images: Arc<Mutex<Option<std::path::PathBuf>>> = Arc::default();
        let playlists: Arc<Mutex<HashMap<String, String>>> = Arc::default();
        let state = ServerState { registry: registry.clone(), hls: hls.clone(), sniffs: sniffs.clone(), port: addr.port(), images: images.clone(), playlists: playlists.clone() };
        let app = Router::new()
            .route("/stream/{id}", get(serve))
            .route("/audio/{id}", get(transcode::serve))
            .route("/hls/{id}/master.m3u8", get(hls::serve_master))
            .route("/hls/{id}/seg", get(hls::serve_seg))
            .route("/sniff/{token}", get(serve_sniff))
            .route("/img", get(image::serve))
            .route("/vod/{id}/index.m3u8", get(serve_vod))
            .with_state(state);
        let task = tokio::spawn(async move {
            let _ = axum::serve(listener, app).await;
        });
        Ok(Self { addr, registry, hls, sniffs, images, playlists, task })
    }

    pub fn register_sniff(&self) -> (String, tokio::sync::oneshot::Receiver<(String, String)>) {
        let token = new_id();
        let (tx, rx) = tokio::sync::oneshot::channel();
        self.sniffs.lock().unwrap_or_else(|e| e.into_inner()).insert(token.clone(), tx);
        (token, rx)
    }

    pub fn cancel_sniff(&self, token: &str) {
        self.sniffs.lock().unwrap_or_else(|e| e.into_inner()).remove(token);
    }

    pub fn complete_sniff(&self, token: &str, url: String, referer: String) {
        if let Some(tx) = self.sniffs.lock().unwrap_or_else(|e| e.into_inner()).remove(token) {
            let _ = tx.send((url, referer));
        }
    }

    /// Keeps fetched pictures in this folder.
    pub fn set_image_dir(&self, dir: std::path::PathBuf) {
        *self.images.lock().unwrap_or_else(|e| e.into_inner()) = Some(dir);
    }

    pub fn port(&self) -> u16 {
        self.addr.port()
    }

    pub fn add(&self, source: Arc<dyn StreamSource>) -> StreamEntry {
        let id = new_id();
        self.registry.lock().unwrap_or_else(|e| e.into_inner()).insert(id.clone(), source);
        StreamEntry { url: format!("http://127.0.0.1:{}/stream/{id}", self.addr.port()), id }
    }

    /// Plays a saved video through a playlist of byte ranges into it. `playlist` holds `{URL}` where the file's address goes.
    pub fn add_vod(&self, entry: StreamEntry, playlist: &str) -> StreamEntry {
        let text = playlist.replace("{URL}", &entry.url);
        self.playlists.lock().unwrap_or_else(|e| e.into_inner()).insert(entry.id.clone(), text);
        StreamEntry { url: format!("http://127.0.0.1:{}/vod/{}/index.m3u8", self.addr.port(), entry.id), id: entry.id }
    }

    pub fn add_hls(&self, session: HlsSession) -> StreamEntry {
        let id = new_id();
        self.hls.lock().unwrap_or_else(|e| e.into_inner()).insert(id.clone(), Arc::new(session));
        StreamEntry { url: format!("http://127.0.0.1:{}/hls/{id}/master.m3u8", self.addr.port()), id }
    }

    pub async fn add_file(&self, path: &std::path::Path) -> Result<StreamEntry> {
        Ok(self.add(Arc::new(FileSource::new(path).await?)))
    }

    pub fn get(&self, id: &str) -> Option<Arc<dyn StreamSource>> {
        self.registry.lock().unwrap_or_else(|e| e.into_inner()).get(id).cloned()
    }

    pub fn remove(&self, id: &str) {
        self.registry.lock().unwrap_or_else(|e| e.into_inner()).remove(id);
        self.hls.lock().unwrap_or_else(|e| e.into_inner()).remove(id);
        self.playlists.lock().unwrap_or_else(|e| e.into_inner()).remove(id);
    }
}

impl Drop for StreamServer {
    fn drop(&mut self) {
        self.task.abort();
    }
}

/// Random ids keep other local programs from guessing a stream URL.
fn new_id() -> String {
    format!("{:016x}", std::collections::hash_map::RandomState::new().build_hasher().finish())
}

fn status(code: StatusCode) -> Response {
    Response::builder()
        .status(code)
        .header(header::ACCESS_CONTROL_ALLOW_ORIGIN, "*")
        .body(Body::empty())
        .expect("valid response")
}

fn decode_query_val(raw: &str) -> String {
    let mut bytes = Vec::with_capacity(raw.len());
    let b = raw.as_bytes();
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() {
            if let Some(v) = std::str::from_utf8(&b[i + 1..i + 3]).ok().and_then(|h| u8::from_str_radix(h, 16).ok()) {
                bytes.push(v);
                i += 3;
                continue;
            }
        }
        bytes.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&bytes).into_owned()
}

async fn serve_vod(State(state): State<ServerState>, Path(id): Path<String>) -> Response {
    let text = state.playlists.lock().unwrap_or_else(|e| e.into_inner()).get(&id).cloned();
    let Some(text) = text else { return status(StatusCode::NOT_FOUND) };
    Response::builder()
        .status(StatusCode::OK)
        .header(header::ACCESS_CONTROL_ALLOW_ORIGIN, "*")
        .header(header::CONTENT_TYPE, "application/vnd.apple.mpegurl")
        .body(Body::from(text))
        .expect("valid response")
}

async fn serve_sniff(State(state): State<ServerState>, Path(token): Path<String>, RawQuery(query): RawQuery) -> Response {
    let q = query.as_deref().unwrap_or("");
    let param = |name: &str| q.split('&').find_map(|p| p.strip_prefix(name)).map(decode_query_val);
    if let Some(url) = param("u=").filter(|u| u.starts_with("http://") || u.starts_with("https://")) {
        let referer = param("r=").unwrap_or_default();
        if let Some(tx) = state.sniffs.lock().unwrap_or_else(|e| e.into_inner()).remove(&token) {
            let _ = tx.send((url, referer));
        }
    }
    Response::builder()
        .status(StatusCode::NO_CONTENT)
        .header(header::ACCESS_CONTROL_ALLOW_ORIGIN, "*")
        .body(Body::empty())
        .expect("valid response")
}

async fn serve(State(state): State<ServerState>, method: Method, Path(id): Path<String>, headers: HeaderMap) -> Response {
    let source = state.registry.lock().unwrap_or_else(|e| e.into_inner()).get(&id).cloned();
    let Some(source) = source else { return status(StatusCode::NOT_FOUND) };

    let len = source.len();
    let wanted = headers.get(header::RANGE).and_then(|v| v.to_str().ok());
    let (code, start, end) = match range::parse(wanted, len) {
        ByteRange::Full => (StatusCode::OK, 0, len.saturating_sub(1)),
        ByteRange::Partial { start, end } => (StatusCode::PARTIAL_CONTENT, start, end),
        ByteRange::Unsatisfiable => {
            let mut res = status(StatusCode::RANGE_NOT_SATISFIABLE);
            if let Ok(v) = HeaderValue::from_str(&format!("bytes */{len}")) {
                res.headers_mut().insert(header::CONTENT_RANGE, v);
            }
            return res;
        }
    };
    let count = if len == 0 { 0 } else { end - start + 1 };

    let mut res = Response::builder()
        .status(code)
        .header(header::ACCEPT_RANGES, "bytes")
        // The player reads frames for screenshots and audio boost, which needs CORS.
        .header(header::ACCESS_CONTROL_ALLOW_ORIGIN, "*")
        .header(header::CONTENT_TYPE, source.content_type())
        .header(header::CONTENT_LENGTH, count);
    if code == StatusCode::PARTIAL_CONTENT {
        res = res.header(header::CONTENT_RANGE, format!("bytes {start}-{end}/{len}"));
    }
    if method == Method::HEAD {
        return res.body(Body::empty()).expect("valid response");
    }
    let reader = match source.open(start).await {
        Ok(r) => r,
        Err(_) => return status(StatusCode::INTERNAL_SERVER_ERROR),
    };
    res.body(Body::from_stream(ReaderStream::new(reader.take(count)))).expect("valid response")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 0, 1, 2, ... 250, 0, 1 ... so any slice can be checked by value.
    fn bytes(n: usize) -> Vec<u8> {
        (0..n).map(|i| (i % 251) as u8).collect()
    }

    struct Fixture {
        server: StreamServer,
        url: String,
        data: Vec<u8>,
        path: std::path::PathBuf,
    }

    impl Drop for Fixture {
        fn drop(&mut self) {
            let _ = std::fs::remove_file(&self.path);
        }
    }

    async fn fixture(name: &str) -> Fixture {
        let data = bytes(100_000);
        let path = std::env::temp_dir().join(format!("kitsu_{}_{name}.mp4", std::process::id()));
        std::fs::write(&path, &data).unwrap();
        let server = StreamServer::start().await.unwrap();
        let url = server.add_file(&path).await.unwrap().url;
        Fixture { server, url, data, path }
    }

    async fn get(url: &str, range: Option<&str>) -> reqwest::Response {
        let mut req = reqwest::Client::new().get(url);
        if let Some(r) = range {
            req = req.header("Range", r);
        }
        req.send().await.unwrap()
    }

    #[tokio::test]
    async fn serves_the_whole_file() {
        let f = fixture("full").await;
        assert!(f.url.starts_with(&format!("http://127.0.0.1:{}/stream/", f.server.port())));
        let res = get(&f.url, None).await;
        assert_eq!(res.status(), 200);
        assert_eq!(res.headers()["accept-ranges"], "bytes");
        assert_eq!(res.headers()["content-type"], "video/mp4");
        assert_eq!(res.bytes().await.unwrap().to_vec(), f.data);
    }

    #[tokio::test]
    async fn serves_a_byte_range() {
        let f = fixture("range").await;
        let res = get(&f.url, Some("bytes=1000-1999")).await;
        assert_eq!(res.status(), 206);
        assert_eq!(res.headers()["content-range"], "bytes 1000-1999/100000");
        assert_eq!(res.headers()["content-length"], "1000");
        assert_eq!(res.bytes().await.unwrap().to_vec(), f.data[1000..2000]);
    }

    #[tokio::test]
    async fn serves_open_ended_and_suffix_ranges() {
        let f = fixture("open").await;
        let tail = get(&f.url, Some("bytes=99000-")).await;
        assert_eq!(tail.status(), 206);
        assert_eq!(tail.bytes().await.unwrap().to_vec(), f.data[99_000..]);
        let last = get(&f.url, Some("bytes=-10")).await;
        assert_eq!(last.headers()["content-range"], "bytes 99990-99999/100000");
        assert_eq!(last.bytes().await.unwrap().to_vec(), f.data[99_990..]);
    }

    #[tokio::test]
    async fn range_past_the_end_is_416() {
        let f = fixture("past").await;
        let res = get(&f.url, Some("bytes=100000-")).await;
        assert_eq!(res.status(), 416);
        assert_eq!(res.headers()["content-range"], "bytes */100000");
    }

    #[tokio::test]
    async fn head_returns_headers_without_a_body() {
        let f = fixture("head").await;
        let res = reqwest::Client::new().head(&f.url).send().await.unwrap();
        assert_eq!(res.status(), 200);
        assert_eq!(res.headers()["content-length"], "100000");
        assert!(res.bytes().await.unwrap().is_empty());
    }

    #[tokio::test]
    async fn unknown_and_removed_ids_are_404() {
        let f = fixture("gone").await;
        let other = format!("http://127.0.0.1:{}/stream/nope", f.server.port());
        assert_eq!(get(&other, None).await.status(), 404);
        let id = f.url.rsplit('/').next().unwrap().to_string();
        f.server.remove(&id);
        assert_eq!(get(&f.url, None).await.status(), 404);
    }

    #[tokio::test]
    async fn ids_are_unique_per_source() {
        let f = fixture("ids").await;
        let again = f.server.add_file(&f.path).await.unwrap();
        assert_ne!(again.url, f.url);
    }

    #[tokio::test]
    async fn dropping_the_server_stops_it() {
        let path = std::env::temp_dir().join(format!("kitsu_{}_drop.mp4", std::process::id()));
        std::fs::write(&path, bytes(10)).unwrap();
        let server = StreamServer::start().await.unwrap();
        let (url, port) = (server.add_file(&path).await.unwrap().url, server.port());
        assert_eq!(get(&url, None).await.status(), 200);
        drop(server);
        let _ = std::fs::remove_file(&path);
        let mut stopped = false;
        for _ in 0..50 {
            tokio::task::yield_now().await;
            if tokio::net::TcpStream::connect(("127.0.0.1", port)).await.is_err() {
                stopped = true;
                break;
            }
        }
        assert!(stopped);
    }
}
