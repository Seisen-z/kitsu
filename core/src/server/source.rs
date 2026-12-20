//! Where the server gets its bytes. Files now; torrents plug in through the same trait.

use crate::error::{CoreError, ErrorKind, Result};
use std::future::Future;
use std::io::{self, SeekFrom};
use std::path::{Path, PathBuf};
use std::pin::Pin;
use tokio::fs::File;
use tokio::io::{AsyncRead, AsyncSeekExt};

pub type Reader = Pin<Box<dyn AsyncRead + Send>>;
pub type OpenFuture<'a> = Pin<Box<dyn Future<Output = io::Result<Reader>> + Send + 'a>>;

/// One playable video of known size.
pub trait StreamSource: Send + Sync {
    fn len(&self) -> u64;
    fn content_type(&self) -> &str;
    /// A reader positioned at byte `start`.
    fn open(&self, start: u64) -> OpenFuture<'_>;
    /// 0 to 1: how much of the start of the video is ready to play. `None` when the source is always ready.
    fn ready(&self) -> Option<f64> {
        None
    }
    /// When the whole video is saved on this PC: a key for it and where the file is, so it can play without the torrent.
    fn finished_file(&self) -> Option<(String, PathBuf)> {
        None
    }
}

pub struct FileSource {
    path: PathBuf,
    len: u64,
    content_type: &'static str,
}

impl FileSource {
    pub async fn new(path: &Path) -> Result<Self> {
        let meta = tokio::fs::metadata(path)
            .await
            .map_err(|_| CoreError::new(ErrorKind::NotFound, "Video file not found"))?;
        if !meta.is_file() {
            return Err(CoreError::new(ErrorKind::NotFound, "Video file not found"));
        }
        Ok(Self { path: path.to_path_buf(), len: meta.len(), content_type: content_type_for(path) })
    }
}

impl StreamSource for FileSource {
    fn len(&self) -> u64 {
        self.len
    }

    fn content_type(&self) -> &str {
        self.content_type
    }

    fn open(&self, start: u64) -> OpenFuture<'_> {
        Box::pin(async move {
            let mut file = File::open(&self.path).await?;
            file.seek(SeekFrom::Start(start)).await?;
            Ok(Box::pin(file) as Reader)
        })
    }
}

pub(crate) fn content_type_for(path: &Path) -> &'static str {
    let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
    match ext.as_str() {
        "mp4" | "m4v" => "video/mp4",
        "mkv" => "video/x-matroska",
        "webm" => "video/webm",
        "mov" => "video/quicktime",
        "ts" => "video/mp2t",
        "avi" => "video/x-msvideo",
        _ => "application/octet-stream",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn picks_a_content_type_from_the_extension() {
        assert_eq!(content_type_for(Path::new("a.MKV")), "video/x-matroska");
        assert_eq!(content_type_for(Path::new("a.mp4")), "video/mp4");
        assert_eq!(content_type_for(Path::new("a")), "application/octet-stream");
    }

    #[tokio::test]
    async fn missing_file_and_folder_are_not_found() {
        let missing = FileSource::new(Path::new("/no/such/video.mkv")).await.err().unwrap();
        assert_eq!(missing.kind, ErrorKind::NotFound);
        let dir = FileSource::new(&std::env::temp_dir()).await.err().unwrap();
        assert_eq!(dir.kind, ErrorKind::NotFound);
    }
}
