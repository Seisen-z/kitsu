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

impl HttpSource {
    /// Asks the server for the first byte to learn the size and to check it supports seeking.
    pub async fn new(url: &str) -> Result<Self> {
        let client = reqwest::Client::new();
        let res = client
            .get(url)
            .header(RANGE, "bytes=0-0")
            .send()
            .await
            .map_err(|e| CoreError::new(ErrorKind::Network, format!("Could not reach the link: {e}")))?;

        match res.status() {
            StatusCode::PARTIAL_CONTENT => {}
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

        let sent = res.headers().get(CONTENT_TYPE).and_then(|v| v.to_str().ok()).unwrap_or("");
        let content_type = if sent.starts_with("video/") {
            sent.to_string()
        } else {
            content_type_for(Path::new(url.split(['?', '#']).next().unwrap_or(url))).to_string()
        };
        Ok(Self { client, url: url.to_string(), len, content_type })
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
            let res = self
                .client
                .get(&self.url)
                .header(RANGE, format!("bytes={start}-"))
                .send()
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
    async fn bad_links_give_clear_errors() {
        let remote = StreamServer::start().await.unwrap();
        let missing = format!("http://127.0.0.1:{}/stream/nope", remote.port());
        assert_eq!(HttpSource::new(&missing).await.err().unwrap().kind, ErrorKind::NotFound);
        assert_eq!(HttpSource::new("http://127.0.0.1:1/x").await.err().unwrap().kind, ErrorKind::Network);
    }
}
