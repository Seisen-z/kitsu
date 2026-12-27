//! Plays a direct http(s) video link by relaying byte ranges from the remote server.

use super::source::{content_type_for, OpenFuture, Reader, StreamSource};
use crate::error::{CoreError, ErrorKind, Result};
use futures_util::TryStreamExt;
use reqwest::header::{CONTENT_RANGE, CONTENT_TYPE, RANGE};
use reqwest::StatusCode;
use std::io;
use std::path::Path;
use tokio_util::io::StreamReader;

pub struct HttpSource {
    client: reqwest::Client,
    url: String,
    len: u64,
    content_type: String,
}

pub enum HttpOpen {
    Direct(HttpSource),
    Hls(String),
}

impl HttpSource {
    /// Asks the server for the first bytes to learn the size and to check it is a video that supports seeking.
    pub async fn new(url: &str) -> Result<Self> {
        match Self::open_or_hls(url).await? {
            HttpOpen::Direct(src) => Ok(src),
            HttpOpen::Hls(_) => Err(CoreError::new(ErrorKind::Invalid, "This link is an HLS playlist")),
        }
    }

    /// Probes an HTTP(S) link, following redirects so subsequent range reads hit the final CDN URL
    /// directly (avoiding rate limits on addon redirectors). Also detects `.m3u8` HLS redirects.
    pub async fn open_or_hls(url: &str) -> Result<HttpOpen> {
        let resolved = crate::hubcloud::resolve(url).await?;
        let url = resolved.as_str();
        let client = reqwest::Client::builder()
            .user_agent("Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/124.0.0.0 Safari/537.36")
            .connect_timeout(std::time::Duration::from_secs(8))
            .read_timeout(std::time::Duration::from_secs(30))
            .build()
            .map_err(|e| CoreError::new(ErrorKind::Network, format!("Could not start HTTP client: {e}")))?;
        let mut res = crate::net::send(client.get(url).header(RANGE, "bytes=0-15"))
            .await
            .map_err(|e| CoreError::new(ErrorKind::Network, format!("Could not reach the link: {e}")))?;

        let final_url = res.url().to_string();
        let sent = res.headers().get(CONTENT_TYPE).and_then(|v| v.to_str().ok()).unwrap_or("").to_string();
        let looks_hls = sent.to_ascii_lowercase().contains("mpegurl")
            || final_url.to_ascii_lowercase().contains(".m3u8");

        match res.status() {
            StatusCode::PARTIAL_CONTENT => {
                if looks_hls {
                    return Ok(HttpOpen::Hls(final_url));
                }
            }
            StatusCode::OK if looks_hls => return Ok(HttpOpen::Hls(final_url)),
            StatusCode::NOT_FOUND => return Err(CoreError::new(ErrorKind::NotFound, "The link was not found")),
            StatusCode::OK => return Err(CoreError::new(ErrorKind::Invalid, "This link does not support seeking")),
            s => return Err(CoreError::new(ErrorKind::Network, format!("The link answered with status {}", s.as_u16()))),
        }
        let len = res
            .headers()
            .get(CONTENT_RANGE)
            .and_then(|v| v.to_str().ok())
            .and_then(total_from_content_range)
            .ok_or_else(|| CoreError::new(ErrorKind::Invalid, "This link does not report its size"))?;
        // Some links hand out an archive or a web page named like a video. The player would spend a long time on it.
        if let Ok(Some(start)) = res.chunk().await {
            if not_a_video(&start) {
                return Err(CoreError::new(ErrorKind::Invalid, "This link is not a video"));
            }
        }

        let content_type = if sent.starts_with("video/") {
            sent
        } else {
            content_type_for(Path::new(final_url.split(['?', '#']).next().unwrap_or(&final_url))).to_string()
        };
        Ok(HttpOpen::Direct(Self { client, url: final_url, len, content_type }))
    }
}

impl StreamSource for HttpSource {
    fn len(&self) -> u64 {
        self.len
    }

    fn content_type(&self) -> &str {
        &self.content_type
    }

    fn open(&self, start: u64) -> OpenFuture<'_> {
        Box::pin(async move {
            let res = crate::net::send(self.client.get(&self.url).header(RANGE, format!("bytes={start}-")))
                .await
                .map_err(io::Error::other)?;
            if res.status() != StatusCode::PARTIAL_CONTENT {
                return Err(io::Error::other(format!("remote answered {}", res.status())));
            }
            let stream = res.bytes_stream().map_err(io::Error::other);
            Ok(Box::pin(StreamReader::new(stream)) as Reader)
        })
    }
}

/// True when a file starts like a ZIP, RAR, 7z or gzip archive, or like a web page.
fn not_a_video(start: &[u8]) -> bool {
    let archive = [&b"PK\x03\x04"[..], b"Rar!\x1a\x07", b"7z\xbc\xaf\x27\x1c", b"\x1f\x8b\x08"];
    let page = start.trim_ascii_start().to_ascii_lowercase();
    archive.iter().any(|m| start.starts_with(m)) || page.starts_with(b"<!doctype") || page.starts_with(b"<html")
}

/// "bytes 0-0/12345" gives 12345. A "*" total gives None.
fn total_from_content_range(v: &str) -> Option<u64> {
    v.rsplit_once('/')?.1.trim().parse().ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::server::StreamServer;
    use std::sync::Arc;

    fn data() -> Vec<u8> {
        (0..50_000).map(|i| (i % 251) as u8).collect()
    }

    #[test]
    fn reads_the_total_from_content_range() {
        assert_eq!(total_from_content_range("bytes 0-0/12345"), Some(12345));
        assert_eq!(total_from_content_range("bytes 0-0/*"), None);
        assert_eq!(total_from_content_range("nonsense"), None);
    }

    /// A remote file served by our own server, relayed through a second one.
    #[tokio::test]
    async fn relays_a_remote_file_with_ranges() {
        let path = std::env::temp_dir().join(format!("kitsu_{}_remote.mkv", std::process::id()));
        std::fs::write(&path, data()).unwrap();
        let remote = StreamServer::start().await.unwrap();
        let remote_url = remote.add_file(&path).await.unwrap().url;

        let source = HttpSource::new(&remote_url).await.unwrap();
        assert_eq!(source.len(), 50_000);
        assert_eq!(source.content_type(), "video/x-matroska");

        let relay = StreamServer::start().await.unwrap();
        let url = relay.add(Arc::new(source)).url;
        let client = reqwest::Client::new();
        let whole = client.get(&url).send().await.unwrap().bytes().await.unwrap();
        assert_eq!(whole.to_vec(), data());
        let part = client.get(&url).header("Range", "bytes=40000-40099").send().await.unwrap();
        assert_eq!(part.status(), 206);
        assert_eq!(part.bytes().await.unwrap().to_vec(), data()[40_000..40_100]);
        let _ = std::fs::remove_file(&path);
    }

    #[tokio::test]
    async fn an_archive_named_like_a_video_is_refused() {
        let path = std::env::temp_dir().join(format!("kitsu_{}_archive.mkv", std::process::id()));
        std::fs::write(&path, [b"PK\x03\x04".to_vec(), data()].concat()).unwrap();
        let remote = StreamServer::start().await.unwrap();
        let url = remote.add_file(&path).await.unwrap().url;
        assert_eq!(HttpSource::new(&url).await.err().unwrap().kind, ErrorKind::Invalid);
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn tells_videos_from_archives_and_pages() {
        assert!(not_a_video(b"\n<!DOCTYPE html>"));
        assert!(not_a_video(b"Rar!\x1a\x07\x01\x00"));
        assert!(!not_a_video(&[0x1a, 0x45, 0xdf, 0xa3]));
        assert!(!not_a_video(b"\x00\x00\x00\x20ftypisom"));
        assert!(!not_a_video(b""));
    }

    #[tokio::test]
    async fn bad_links_give_clear_errors() {
        let remote = StreamServer::start().await.unwrap();
        let missing = format!("http://127.0.0.1:{}/stream/nope", remote.port());
        assert_eq!(HttpSource::new(&missing).await.err().unwrap().kind, ErrorKind::NotFound);
        assert_eq!(HttpSource::new("http://127.0.0.1:1/x").await.err().unwrap().kind, ErrorKind::Network);
    }
}
