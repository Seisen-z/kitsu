//! Magnet streaming on librqbit. Pieces are fetched in the order the player reads them.

use crate::error::{CoreError, ErrorKind, Result};
use crate::server::{content_type_for, OpenFuture, Reader, StreamSource};
use librqbit::{AddTorrent, AddTorrentOptions, AddTorrentResponse, DhtSessionConfig, ManagedTorrent, Session, SessionOptions};
use std::collections::HashSet;
use std::io::{self, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;
use tokio::io::AsyncSeekExt;

/// How long to wait for a magnet to find peers and send its file list.
/// Public trackers added to every magnet (anime, movies and shows), so more peers are found quickly.
/// One per line in `trackers.txt`.
#[allow(dead_code)]
fn extra_trackers() -> Vec<String> {
    include_str!("trackers.txt").lines().map(str::trim).filter(|l| !l.is_empty()).map(String::from).collect()
}

const METADATA_TIMEOUT: Duration = Duration::from_secs(60);

const VIDEO_EXTENSIONS: [&str; 6] = ["mkv", "mp4", "m4v", "webm", "avi", "mov"];

/// Index of the file to play: the biggest video file.
pub fn pick_video_file(files: &[(PathBuf, u64)]) -> Option<usize> {
    files
        .iter()
        .enumerate()
        .filter(|(_, (path, _))| {
            let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
            VIDEO_EXTENSIONS.contains(&ext.as_str())
        })
        .max_by_key(|(_, (_, len))| *len)
        .map(|(i, _)| i)
}

/// The file a magnet asks for with `so=`, used when a torrent holds a whole season.
fn select_only(magnet: &str) -> Option<usize> {
    magnet.split_once('?')?.1.split('&').find_map(|p| p.strip_prefix("so=")?.parse().ok())
}

/// The episode wanted out of a pack of many (`kep=` added by the anime search).
fn wanted_episode(magnet: &str) -> Option<u32> {
    magnet.split_once('?')?.1.split('&').find_map(|p| p.strip_prefix("kep=")?.parse().ok())
}

/// The video in a pack whose file name carries this episode number. Openings, endings and samples are passed over.
fn pick_episode_file(files: &[(PathBuf, u64)], episode: u32) -> Option<usize> {
    let videos: Vec<usize> = (0..files.len()).filter(|i| pick_video_file(&files[*i..=*i]).is_some()).collect();
    let named = videos.iter().copied().filter(|i| {
        let name = files[*i].0.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let lower = name.to_lowercase();
        !["ncop", "nced", "sample", "menu"].iter().any(|w| lower.contains(w)) && crate::seisen::has_episode(&name, episode)
    });
    named.max_by_key(|i| files[*i].1).or_else(|| (videos.len() == 1).then(|| videos[0]))
}

fn network(message: impl std::fmt::Display) -> CoreError {
    CoreError::new(ErrorKind::Network, message.to_string())
}

/// A key for one video of a magnet (its hash and chosen file), used to remember where it was saved.
pub fn local_key(magnet: &str) -> Option<String> {
    let hash = magnet.split_once('?')?.1.split('&').find_map(|p| p.strip_prefix("xt=urn:btih:"))?.to_lowercase();
    let file = wanted_episode(magnet).map(|e| format!("ep{e}")).or_else(|| select_only(magnet).map(|i| i.to_string()));
    Some(format!("local:{hash}:{}", file.unwrap_or_else(|| "-".into())))
}

#[derive(Clone)]
pub struct TorrentEngine {
    session: Arc<Session>,
    dir: PathBuf,
}

impl TorrentEngine {
    /// Starts a session that saves downloads under `download_dir`.
    pub async fn start(download_dir: &Path) -> Result<Self> {
        // Android has no system folder for the DHT's saved peers, so it starts the DHT without saving them.
        let mut options = SessionOptions::default();
        if cfg!(target_os = "android") {
            options.dht = Some(DhtSessionConfig { persistence: None, ..Default::default() });
        }
        let session = Session::new_with_opts(download_dir.to_path_buf(), options)
            .await
            .map_err(|e| network(format!("Could not start the video engine: {e}")))?;
        Ok(Self { session, dir: download_dir.to_path_buf() })
    }

    /// Joins the torrent and returns its biggest video file, ready to stream.
    pub async fn add_magnet(&self, magnet: &str) -> Result<TorrentSource> {
        self.add_magnet_to(magnet, None).await
    }

    /// Like `add_magnet`, saving under `folder` instead of the streaming folder. Used for downloads to keep.
    pub async fn add_magnet_to(&self, magnet: &str, folder: Option<&Path>) -> Result<TorrentSource> {
        // Files left by an earlier run (a closed app, a failed try) are reused, not an error.
        // When the magnet names its file, only that file is downloaded from the first byte on.
        let options = AddTorrentOptions {
            overwrite: true,
            output_folder: folder.map(|f| f.to_string_lossy().into_owned()),
            only_files: select_only(magnet).map(|i| vec![i]),
            trackers: None, // TEST: extra trackers off to compare start times
            ..Default::default()
        };
        let add = self.session.add_torrent(AddTorrent::from_url(magnet), Some(options));
        let response = tokio::time::timeout(METADATA_TIMEOUT, add)
            .await
            .map_err(|_| network("This source isn't responding right now. Try another one"))?
            .map_err(|e| network(format!("Could not open this source: {e}")))?;
        let already = matches!(response, AddTorrentResponse::AlreadyManaged(..));
        let handle = match response {
            AddTorrentResponse::Added(_, h) | AddTorrentResponse::AlreadyManaged(_, h) => h,
            AddTorrentResponse::ListOnly(_) => return Err(network("This source did not start")),
        };

        let files: Vec<(PathBuf, u64)> = handle
            .with_metadata(|m| m.file_infos.iter().map(|f| (f.relative_filename.clone(), f.len)).collect())
            .map_err(|e| network(e))?;
        let chosen = match wanted_episode(magnet) {
            Some(episode) => pick_episode_file(&files, episode),
            None => select_only(magnet).filter(|i| *i < files.len()).or_else(|| pick_video_file(&files)),
        };
        let Some(file_id) = chosen else {
            // Leave a torrent that something else is using.
            if !already {
                self.remove(handle.id()).await;
            }
            return Err(CoreError::new(ErrorKind::NotFound, if wanted_episode(magnet).is_some() { "This pack does not have that episode. Try another mirror" } else { "This source has no video" }));
        };
        // The file list can only be changed once the torrent has finished checking files on disk.
        let init = tokio::time::timeout(METADATA_TIMEOUT, handle.wait_until_initialized()).await;
        match init {
            Ok(Ok(())) => {}
            Ok(Err(e)) => {
                if !already {
                    self.remove(handle.id()).await;
                }
                return Err(network(format!("Could not start this source: {e}")));
            }
            Err(_) => {
                if !already {
                    self.remove(handle.id()).await;
                }
                return Err(network("This source took too long to start. Try another one"));
            }
        }
        // Only fetch the video, not extras such as samples or subtitles of other episodes.
        let updated = self
            .session
            .update_only_files(&handle, &{
                // Two episodes of one pack can be wanted at once, so what was already chosen stays.
                let mut wanted = HashSet::from([file_id]);
                if already {
                    wanted.extend(handle.only_files().unwrap_or_default());
                }
                wanted
            })
            .await;
        if let Err(e) = updated {
            if !already {
                self.remove(handle.id()).await;
            }
            return Err(network(format!("Could not prepare the video: {e}")));
        }

        let (path, len) = &files[file_id];
        let torrent_id = handle.id();
        Ok(TorrentSource { handle, file_id, len: *len, content_type: content_type_for(path), torrent_id, saved_as: folder.unwrap_or(&self.dir).join(path), key: local_key(magnet) })
    }

    /// Ids of every video the engine holds.
    pub fn ids(&self) -> Vec<usize> {
        self.session.with_torrents(|all| all.map(|(id, _)| id).collect())
    }

    /// Stops the torrent but keeps the files it saved.
    pub async fn forget(&self, torrent_id: usize) {
        let _ = self.session.delete(torrent_id.into(), false).await;
    }

    /// Stops the torrent and deletes its downloaded files.
    pub async fn remove(&self, torrent_id: usize) {
        let _ = self.session.delete(torrent_id.into(), true).await;
    }
}

pub struct TorrentSource {
    handle: Arc<ManagedTorrent>,
    file_id: usize,
    len: u64,
    content_type: &'static str,
    torrent_id: usize,
    saved_as: PathBuf,
    key: Option<String>,
}

impl TorrentSource {
    pub fn torrent_id(&self) -> usize {
        self.torrent_id
    }

    /// Bytes of the video saved so far, and its full size.
    pub fn progress(&self) -> (u64, u64) {
        (self.handle.stats().file_progress.get(self.file_id).copied().unwrap_or(0).min(self.len), self.len)
    }
}

/// How much of the start of the video is needed before playback can begin.
const READY_BYTES: u64 = 24 * 1024 * 1024;

impl StreamSource for TorrentSource {
    fn ready(&self) -> Option<f64> {
        let got = *self.handle.stats().file_progress.get(self.file_id)?;
        let need = self.len.min(READY_BYTES).max(1);
        Some((got as f64 / need as f64).min(1.0))
    }

    fn finished_file(&self) -> Option<(String, PathBuf)> {
        let got = *self.handle.stats().file_progress.get(self.file_id)?;
        (got >= self.len).then(|| self.key.clone().map(|k| (k, self.saved_as.clone()))).flatten()
    }

    fn len(&self) -> u64 {
        self.len
    }

    fn content_type(&self) -> &str {
        self.content_type
    }

    fn open(&self, start: u64) -> OpenFuture<'_> {
        Box::pin(async move {
            let mut stream = self.handle.clone().stream(self.file_id).await.map_err(io::Error::other)?;
            stream.seek(SeekFrom::Start(start)).await?;
            Ok(Box::pin(stream) as Reader)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_saved_video_is_keyed_by_hash_and_chosen_file() {
        assert_eq!(local_key("magnet:?xt=urn:btih:ABCDEF&dn=x&so=3").as_deref(), Some("local:abcdef:3"));
        assert_eq!(local_key("magnet:?dn=x&xt=urn:btih:ABCDEF").as_deref(), Some("local:abcdef:-"));
        assert_eq!(local_key("https://example.com/v.mp4"), None);
    }

    #[test]
    fn the_tracker_list_has_only_announce_urls_without_repeats() {
        let list = extra_trackers();
        assert!(list.len() > 50);
        assert!(list.iter().all(|t| t.starts_with("udp://") || t.starts_with("http://") || t.starts_with("https://")));
        let unique: HashSet<_> = list.iter().collect();
        assert_eq!(unique.len(), list.len());
    }

    /// UIs spawn these futures on a multi-threaded runtime, so they must be Send.
    #[allow(dead_code)]
    fn futures_are_send(engine: &TorrentEngine, dir: &Path) {
        fn send<T: Send>(_: T) {}
        send(TorrentEngine::start(dir));
        send(engine.add_magnet("magnet:?xt=urn:btih:x"));
        send(engine.remove(1));
    }

    fn files(list: &[(&str, u64)]) -> Vec<(PathBuf, u64)> {
        list.iter().map(|(n, l)| (PathBuf::from(n), *l)).collect()
    }

    #[test]
    fn reads_the_requested_file_from_a_magnet() {
        assert_eq!(select_only("magnet:?xt=urn:btih:aa&dn=x&so=3"), Some(3));
        assert_eq!(select_only("magnet:?xt=urn:btih:aa&dn=x"), None);
        assert_eq!(select_only("magnet:?so=nope"), None);
    }

    #[test]
    fn picks_the_wanted_episode_out_of_a_pack() {
        let f = files(&[("P/Show - 01.mkv", 900), ("P/Show - 02.mkv", 800), ("P/NCOP 02.mkv", 999), ("P/Show - 02.ass", 1)]);
        assert_eq!(pick_episode_file(&f, 2), Some(1));
        assert_eq!(pick_episode_file(&f, 5), None);
        assert_ne!(local_key("magnet:?xt=urn:btih:aa&kep=1"), local_key("magnet:?xt=urn:btih:aa&kep=2"));
    }

    #[test]
    fn picks_the_biggest_video() {
        let f = files(&[("Show/readme.txt", 5), ("Show/ep1.mkv", 900), ("Show/sample.mkv", 40), ("Show/ep1.ass", 20)]);
        assert_eq!(pick_video_file(&f), Some(1));
    }

    #[test]
    fn ignores_case_and_returns_none_without_video() {
        assert_eq!(pick_video_file(&files(&[("A.MP4", 10), ("b.srt", 99)])), Some(0));
        assert_eq!(pick_video_file(&files(&[("b.srt", 99), ("c.nfo", 1)])), None);
        assert_eq!(pick_video_file(&[]), None);
    }
}
