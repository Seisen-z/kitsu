//! Videos saved on purpose: the user picks an episode or movie and it downloads into the app's saved folder.
//! It is kept apart from the streaming cache, so clearing that cache never removes a download.
//! Once a download is complete, playing the same magnet reads the file from disk with no torrent.

use crate::db::SharedDb;
use crate::error::{CoreError, ErrorKind, Result};
use crate::hls;
use crate::server::StreamSource;
use crate::torrent::{local_key as torrent_key, TorrentEngine, TorrentSource};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use tokio::io::AsyncWriteExt;

const SETTING: &str = "downloads";

/// One saved or saving video, as kept between runs.
#[derive(Debug, Clone, Serialize, Deserialize)]
struct Entry {
    anime: Value,
    episode: u32,
    magnet: String,
    done: bool,
    /// Size in bytes once known.
    #[serde(default)]
    total: u64,
}

fn storage_key(source: &str) -> Option<String> {
    hls::local_key(source)
        .or_else(|| crate::stremio_http::local_key(source))
        .or_else(|| file_key(source))
        .or_else(|| torrent_key(source))
}

/// The key of a plain video file link (a movie or episode served over HTTP), so a saved copy can be found again.
/// HLS playlists and magnets have their own keys.
pub fn file_key(source: &str) -> Option<String> {
    let s = source.trim();
    let lower = s.to_ascii_lowercase();
    if !(lower.starts_with("http://") || lower.starts_with("https://")) || lower.contains(".m3u8") {
        return None;
    }
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in s.as_bytes() {
        h ^= u64::from(*b);
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    Some(format!("local:file:{h:016x}"))
}

#[derive(Clone)]
struct HlsJob {
    done_bytes: Arc<AtomicU64>,
    done_segs: Arc<AtomicU64>,
    total_segs: Arc<AtomicU64>,
    finished_path: Arc<Mutex<Option<PathBuf>>>,
    cancel: Arc<AtomicBool>,
}

#[derive(Default)]
struct Active {
    generation: u64,
    source: Option<Arc<TorrentSource>>,
    hls: Option<HlsJob>,
    error: Option<String>,
}

/// The setting that holds the folder the user picked for new downloads.
const FOLDER_SETTING: &str = "download_folder";

pub struct Downloads {
    db: SharedDb,
    /// Where new downloads are saved. Videos saved earlier keep playing from where they are.
    folder: Mutex<PathBuf>,
    /// The built-in folder, still looked in for what was saved there.
    default_folder: PathBuf,
    active: Arc<Mutex<HashMap<String, Active>>>,
    next_gen: AtomicU64,
}

fn key_of(anime: &Value, episode: u32) -> Option<String> {
    Some(format!("{}:{episode}", anime.get("id")?.as_u64()?))
}

impl Downloads {
    pub fn new(db: SharedDb, folder: PathBuf) -> Self {
        let chosen = db.lock().unwrap_or_else(|e| e.into_inner()).setting(FOLDER_SETTING).ok().flatten().filter(|p| !p.trim().is_empty()).map(PathBuf::from);
        Self { db, folder: Mutex::new(chosen.unwrap_or_else(|| folder.clone())), default_folder: folder, active: Arc::default(), next_gen: AtomicU64::new(1) }
    }

    /// Where new downloads are saved.
    pub fn folder(&self) -> PathBuf {
        self.folder.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    /// Picks the folder for new downloads. An empty path goes back to the built-in folder.
    /// The folder is made and tried with a small file first, so a bad choice is refused now and not mid-download.
    pub fn set_folder(&self, path: &str) -> Result<PathBuf> {
        let path = path.trim();
        let chosen = if path.is_empty() { self.default_folder.clone() } else { PathBuf::from(path) };
        if !chosen.is_absolute() {
            return Err(CoreError::new(ErrorKind::Invalid, "Pick a full folder path"));
        }
        std::fs::create_dir_all(&chosen).map_err(|e| CoreError::new(ErrorKind::Storage, format!("Could not use that folder: {e}")))?;
        let probe = chosen.join(".kitsu-write-test");
        std::fs::write(&probe, b"ok").map_err(|e| CoreError::new(ErrorKind::Storage, format!("Kitsu cannot save to that folder: {e}")))?;
        let _ = std::fs::remove_file(&probe);
        let stored = if path.is_empty() { String::new() } else { chosen.to_string_lossy().into_owned() };
        self.db.lock().unwrap_or_else(|e| e.into_inner()).set_setting(FOLDER_SETTING, &stored)?;
        *self.folder.lock().unwrap_or_else(|e| e.into_inner()) = chosen.clone();
        Ok(chosen)
    }

    /// The folders a saved file's side files may be in: the current one, then the built-in one.
    fn folders(&self) -> Vec<PathBuf> {
        let now = self.folder();
        if now == self.default_folder { vec![now] } else { vec![now, self.default_folder.clone()] }
    }

    fn read(&self) -> Vec<Entry> {
        let raw = self.db.lock().unwrap_or_else(|e| e.into_inner()).setting(SETTING).ok().flatten();
        raw.and_then(|r| serde_json::from_str(&r).ok()).unwrap_or_default()
    }

    fn write(&self, list: &[Entry]) {
        let text = serde_json::to_string(list).unwrap_or_else(|_| "[]".into());
        let _ = self.db.lock().unwrap_or_else(|e| e.into_inner()).set_setting(SETTING, &text);
    }

    /// True when some torrent download still needs the torrent engine.
    pub fn unfinished_torrents(&self) -> bool {
        self.read()
            .iter()
            .any(|e| !e.done && hls::local_key(&e.magnet).is_none() && crate::stremio_http::local_key(&e.magnet).is_none())
    }

    /// Torrents the engine holds for downloads, which must not be removed with the streaming cache.
    pub fn active_ids(&self) -> Vec<usize> {
        self.active.lock().unwrap_or_else(|e| e.into_inner()).values().filter_map(|a| a.source.as_ref().map(|s| s.torrent_id())).collect()
    }

    /// Adds a video to the downloads and starts it. Asking for one that is already there does nothing.
    pub fn start(&self, engine: Option<TorrentEngine>, anime: Value, episode: u32, magnet: String) -> Result<()> {
        let key = key_of(&anime, episode).ok_or_else(|| CoreError::new(ErrorKind::Invalid, "This title has no id"))?;
        if storage_key(&magnet).is_none() {
            return Err(CoreError::new(ErrorKind::Invalid, "Only magnet or HLS sources can be downloaded"));
        }
        let entry_magnet = magnet.clone();
        let mut list = self.read();
        if let Some(found) = list.iter_mut().find(|e| key_of(&e.anime, e.episode).as_deref() == Some(&key)) {
            // Asking again after a failure or a different mirror starts it over.
            if found.done {
                return Ok(());
            }
            found.magnet = magnet;
        } else {
            list.push(Entry { anime, episode, magnet, done: false, total: 0 });
        }
        self.write(&list);
        let prev = self.active.lock().unwrap_or_else(|e| e.into_inner()).remove(&key);
        if let Some(prev) = prev {
            if let Some(job) = prev.hls {
                job.cancel.store(true, Ordering::Release);
            }
            if let (Some(source), Some(eng)) = (prev.source, engine.clone()) {
                tokio::spawn(async move {
                    eng.remove(source.torrent_id()).await;
                });
            }
        }
        if let Some((id, _)) = key.split_once(':').and_then(|(a, b)| Some((a.parse::<u32>().ok()?, b))) {
            if crate::cinema::is_cinema(id) {
                tokio::spawn(save_cinema_subtitles(id, episode, entry_magnet, self.folder()));
            }
        }
        self.spawn(engine, key);
        Ok(())
    }

    /// Starts the job for one entry unless it is already running.
    fn spawn(&self, engine: Option<TorrentEngine>, key: String) {
        let Some(entry) = self.read().into_iter().find(|e| key_of(&e.anime, e.episode).as_deref() == Some(&key) && !e.done) else { return };
        let mut want_quality: Option<u32> = None;
        let hls_target = if let Some(embed) = entry.magnet.trim().strip_prefix("hls://") {
            // "#q=720" on the end is the picture height the viewer picked. It is not part of the address.
            let (embed, want) = match embed.split_once("#q=") {
                Some((e, q)) => (e, q.parse::<u32>().ok()),
                None => (embed, None),
            };
            want_quality = want;
            Some(HlsDownloadTarget::Embed(embed.to_string()))
        } else if file_key(&entry.magnet).is_some() {
            Some(HlsDownloadTarget::File(entry.magnet.trim().to_string()))
        } else {
            crate::stremio_http::decode_hls_direct(&entry.magnet).map(|(url, referer)| HlsDownloadTarget::Direct { url, referer })
        };
        if let Some(target) = hls_target {
            let gen_id = self.next_gen.fetch_add(1, Ordering::Relaxed);
            let job = HlsJob {
                done_bytes: Arc::new(AtomicU64::new(0)),
                done_segs: Arc::new(AtomicU64::new(0)),
                total_segs: Arc::new(AtomicU64::new(0)),
                finished_path: Arc::new(Mutex::new(None)),
                cancel: Arc::new(AtomicBool::new(false)),
            };
            {
                let mut active = self.active.lock().unwrap_or_else(|e| e.into_inner());
                if active.contains_key(&key) {
                    return;
                }
                active.insert(key.clone(), Active { generation: gen_id, source: None, hls: Some(job.clone()), error: None });
            }
            let active = self.active.clone();
            let folder = self.folder();
            let file_hash = storage_key(&entry.magnet).unwrap_or_else(|| key.replace(':', "_")).replace(':', "_");
            tokio::spawn(async move {
                let res = download_hls_to_disk(target, &folder, &file_hash, &job, want_quality).await;
                let mut active = active.lock().unwrap_or_else(|e| e.into_inner());
                if let Some(slot) = active.get_mut(&key) {
                    if slot.generation == gen_id {
                        match res {
                            Ok(path) => *job.finished_path.lock().unwrap_or_else(|e| e.into_inner()) = Some(path),
                            Err(e) => slot.error = Some(e.message),
                        }
                    }
                }
            });
            return;
        }
        let Some(engine) = engine else { return };
        let gen_id = self.next_gen.fetch_add(1, Ordering::Relaxed);
        {
            let mut active = self.active.lock().unwrap_or_else(|e| e.into_inner());
            if active.contains_key(&key) {
                return;
            }
            active.insert(key.clone(), Active { generation: gen_id, source: None, hls: None, error: None });
        }
        let active = self.active.clone();
        let folder = self.folder();
        tokio::spawn(async move {
            let result = engine.add_magnet_to(&entry.magnet, Some(&folder)).await;
            let stale_torrent = {
                let mut active = active.lock().unwrap_or_else(|e| e.into_inner());
                match active.get_mut(&key) {
                    Some(slot) if slot.generation == gen_id => {
                        match result {
                            Ok(source) => slot.source = Some(Arc::new(source)),
                            Err(e) => slot.error = Some(e.message),
                        }
                        None
                    }
                    _ => result.ok().map(|s| s.torrent_id()),
                }
            };
            if let Some(tid) = stale_torrent {
                engine.remove(tid).await;
            }
        });
    }

    /// Every download with how far it is. Unfinished ones that are not running are resumed. Finished ones are recorded.
    pub async fn list(&self, engine: Option<TorrentEngine>) -> Vec<Value> {
        let mut entries = self.read();
        let mut changed = false;
        let mut out = Vec::new();
        for e in entries.iter_mut() {
            let key = key_of(&e.anime, e.episode).unwrap_or_default();
            let (state, got, total, progress_override, message) = if e.done {
                ("done", e.total, e.total, None, None)
            } else {
                self.spawn(engine.clone(), key.clone());
                let snapshot = {
                    let active = self.active.lock().unwrap_or_else(|a| a.into_inner());
                    active.get(&key).map(|a| (a.source.clone(), a.hls.clone(), a.error.clone()))
                };
                match snapshot {
                    Some((_, Some(job), Some(error))) => {
                        let got = job.done_bytes.load(Ordering::Relaxed);
                        ("failed", got, 0, None, Some(error))
                    }
                    Some((_, Some(job), None)) => {
                        let done_path = job.finished_path.lock().unwrap_or_else(|x| x.into_inner()).clone();
                        let got = job.done_bytes.load(Ordering::Relaxed);
                        if let Some(path) = done_path {
                            let len = tokio::fs::metadata(&path).await.map(|m| m.len()).unwrap_or(got);
                            if let Some(k) = storage_key(&e.magnet) {
                                let _ = self.db.lock().unwrap_or_else(|x| x.into_inner()).set_setting(&k, &format!("{len}|{}", path.display()));
                            }
                            e.done = true;
                            e.total = len;
                            changed = true;
                            self.active.lock().unwrap_or_else(|a| a.into_inner()).remove(&key);
                            ("done", len, len, Some(1.0), None)
                        } else {
                            let segs = job.done_segs.load(Ordering::Relaxed);
                            let total_segs = job.total_segs.load(Ordering::Relaxed);
                            if total_segs > 0 {
                                let frac = (segs as f64 / total_segs as f64).clamp(0.0, 0.99);
                                let est = if segs > 0 { (got as f64 / frac) as u64 } else { 0 };
                                ("downloading", got, est, Some(frac), None)
                            } else {
                                ("starting", 0, 0, Some(0.0), None)
                            }
                        }
                    }
                    Some((Some(source), None, _)) => {
                        let (got, total) = source.progress();
                        if total > 0 && got >= total {
                            // Complete: remember where the file is so it plays from disk, then let the torrent go.
                            if let Some((k, path)) = source.finished_file() {
                                let len = tokio::fs::metadata(&path).await.map(|m| m.len()).unwrap_or(total);
                                let _ = self.db.lock().unwrap_or_else(|x| x.into_inner()).set_setting(&k, &format!("{len}|{}", path.display()));
                            }
                            e.done = true;
                            e.total = total;
                            changed = true;
                            if let Some(engine) = &engine {
                                engine.forget(source.torrent_id()).await;
                            }
                            self.active.lock().unwrap_or_else(|a| a.into_inner()).remove(&key);
                            ("done", total, total, None, None)
                        } else {
                            ("downloading", got, total, None, None)
                        }
                    }
                    Some((None, None, Some(error))) => ("failed", 0, 0, None, Some(error)),
                    _ => ("starting", 0, 0, None, None),
                }
            };
            let progress = progress_override.unwrap_or_else(|| if total > 0 { got as f64 / total as f64 } else { 0.0 });
            out.push(json!({ "anime": e.anime, "episode": e.episode, "magnet": e.magnet, "state": state, "progress": progress, "bytes": got, "total": total, "message": message }));
        }
        if changed {
            self.write(&entries);
        }
        out
    }

    /// Cancels a download, or deletes a finished one, and removes its file.
    pub async fn remove(&self, engine: Option<TorrentEngine>, anime_id: u64, episode: u32) {
        let key = format!("{anime_id}:{episode}");
        let mut list = self.read();
        let Some(i) = list.iter().position(|e| key_of(&e.anime, e.episode).as_deref() == Some(&key)) else { return };
        let entry = list.remove(i);
        self.write(&list);
        let running = self.active.lock().unwrap_or_else(|a| a.into_inner()).remove(&key);
        if let Some(running) = running {
            if let Some(job) = running.hls {
                job.cancel.store(true, Ordering::Release);
            }
            if let (Some(source), Some(engine)) = (running.source, &engine) {
                engine.remove(source.torrent_id()).await;
            }
        }
        if let Some(k) = storage_key(&entry.magnet) {
            let saved = self.db.lock().unwrap_or_else(|x| x.into_inner()).setting(&k).ok().flatten();
            if let Some((_, path)) = saved.as_deref().and_then(|s| s.split_once('|')) {
                let video = PathBuf::from(path);
                let _ = tokio::task::spawn_blocking(move || remove_sidecars(&video)).await;
                let _ = tokio::fs::remove_file(path).await;
            }
            let _ = self.db.lock().unwrap_or_else(|x| x.into_inner()).set_setting(&k, "");
            for dir in self.folders() {
                remove_subtitle_index(&dir.join(format!("{}.subs.json", k.replace(':', "_"))));
            }
        }
    }

    /// The subtitle tracks saved for a movie or show download, by its storage key.
    pub(crate) fn saved_lookup_subtitles(&self, key: &str) -> Vec<hls::HlsSubtitle> {
        self.folders().iter().map(|d| subtitles_in(&d.join(format!("{}.subs.json", key.replace(':', "_"))))).find(|s| !s.is_empty()).unwrap_or_default()
    }

    /// Bytes used by finished and running downloads.
    pub fn bytes(&self) -> u64 {
        fn size(dir: &std::path::Path) -> u64 {
            let Ok(read) = std::fs::read_dir(dir) else { return 0 };
            read.flatten().map(|e| match e.metadata() { Ok(m) if m.is_dir() => size(&e.path()), Ok(m) => m.len(), Err(_) => 0 }).sum()
        }
        self.folders().iter().map(|d| size(d)).sum()
    }
}

enum HlsDownloadTarget {
    /// A plain video file link, saved as it is.
    File(String),
    Embed(String),
    Direct { url: String, referer: Option<String> },
}

/// Saves a video file link to disk. Progress counts bytes in `done_segs` and `total_segs`, so it reads like a playlist.
/// A download that stopped (no signal, the app closed) carries on from the bytes already on disk.
async fn download_file_to_disk(url: &str, folder: &std::path::Path, file_hash: &str, job: &HlsJob) -> Result<PathBuf> {
    let client = reqwest::Client::builder()
        .user_agent("Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/124.0.0.0 Safari/537.36")
        .connect_timeout(std::time::Duration::from_secs(15))
        .read_timeout(std::time::Duration::from_secs(60))
        .build()
        .map_err(|e| CoreError::new(ErrorKind::Network, e.to_string()))?;
    tokio::fs::create_dir_all(folder).await.map_err(|e| CoreError::new(ErrorKind::Storage, e.to_string()))?;
    let part = folder.join(format!("{file_hash}.part"));
    let have = tokio::fs::metadata(&part).await.map(|m| m.len()).unwrap_or(0);
    let mut req = client.get(url);
    if have > 0 {
        req = req.header(reqwest::header::RANGE, format!("bytes={have}-"));
    }
    let mut res = req.send().await.map_err(|e| CoreError::new(ErrorKind::Network, format!("Could not reach the video: {e}")))?;
    // 206 carries on from `have`. Anything else sends the whole file, so the old bytes are thrown away.
    let resumed = have > 0 && res.status() == reqwest::StatusCode::PARTIAL_CONTENT;
    if !res.status().is_success() {
        if have > 0 && res.status() == reqwest::StatusCode::RANGE_NOT_SATISFIABLE {
            // The part already holds the whole file.
            return finish_file(&part, folder, file_hash, "mp4").await;
        }
        return Err(CoreError::new(ErrorKind::Network, format!("The video link answered with status {}", res.status())));
    }
    let kind = res.headers().get(reqwest::header::CONTENT_TYPE).and_then(|v| v.to_str().ok()).unwrap_or("").to_ascii_lowercase();
    let ext = if kind.contains("matroska") || url.split('?').next().unwrap_or("").to_ascii_lowercase().ends_with(".mkv") { "mkv" } else { "mp4" };
    let start = if resumed { have } else { 0 };
    let known = res.content_length().is_some();
    // Without a length the bar cannot move, so it shows as started until the file is complete.
    job.total_segs.store(res.content_length().map_or(1, |n| n + start), Ordering::Relaxed);
    let mut file = if resumed {
        tokio::fs::OpenOptions::new().append(true).open(&part).await
    } else {
        tokio::fs::File::create(&part).await
    }
    .map_err(|e| CoreError::new(ErrorKind::Storage, e.to_string()))?;
    let mut got: u64 = start;
    job.done_bytes.store(got, Ordering::Relaxed);
    if known {
        job.done_segs.store(got, Ordering::Relaxed);
    }
    loop {
        if job.cancel.load(Ordering::Acquire) {
            drop(file);
            let _ = tokio::fs::remove_file(&part).await;
            return Err(CoreError::new(ErrorKind::Invalid, "Download cancelled"));
        }
        let Some(chunk) = res.chunk().await.map_err(|e| CoreError::new(ErrorKind::Network, format!("The download stopped: {e}")))? else { break };
        file.write_all(&chunk).await.map_err(|e| CoreError::new(ErrorKind::Storage, e.to_string()))?;
        got += chunk.len() as u64;
        job.done_bytes.store(got, Ordering::Relaxed);
        if known {
            job.done_segs.store(got, Ordering::Relaxed);
        }
    }
    file.flush().await.map_err(|e| CoreError::new(ErrorKind::Storage, e.to_string()))?;
    drop(file);
    if got == 0 {
        let _ = tokio::fs::remove_file(&part).await;
        return Err(CoreError::new(ErrorKind::NotFound, "The video link sent no data"));
    }
    finish_file(&part, folder, file_hash, ext).await
}

async fn finish_file(part: &std::path::Path, folder: &std::path::Path, file_hash: &str, ext: &str) -> Result<PathBuf> {
    let final_path = folder.join(format!("{file_hash}.{ext}"));
    tokio::fs::rename(part, &final_path).await.map_err(|e| CoreError::new(ErrorKind::Storage, e.to_string()))?;
    Ok(final_path)
}

async fn download_hls_to_disk(target: HlsDownloadTarget, folder: &std::path::Path, file_hash: &str, job: &HlsJob, want: Option<u32>) -> Result<PathBuf> {
    if let HlsDownloadTarget::File(url) = &target {
        return download_file_to_disk(url, folder, file_hash, job).await;
    }
    let mut subtitles: Vec<hls::HlsSubtitle> = Vec::new();
    let (m3u8, referer, edges) = match target {
        HlsDownloadTarget::File(_) => unreachable!("handled above"),
        HlsDownloadTarget::Embed(embed_url) => {
            let resolved = hls::resolve_embed(&embed_url).await?;
            subtitles = resolved.subtitles;
            (resolved.m3u8, resolved.referer, resolved.edges)
        }
        HlsDownloadTarget::Direct { url, referer } => (url, referer.unwrap_or_default(), Vec::new()),
    };
    let (res, master_url) = hls::fetch_with_edges(&m3u8, &referer, &edges).await?;
    let master_text = res.text().await.map_err(|e| CoreError::new(ErrorKind::Network, e.to_string()))?;
    let (playlist_text, playlist_url) = match hls::pick_variant(&master_text, &master_url, want) {
        Some(variant_url) => {
            let (r, final_url) = hls::fetch_with_edges(&variant_url, &referer, &edges).await?;
            let text = r.text().await.map_err(|e| CoreError::new(ErrorKind::Network, e.to_string()))?;
            (text, final_url)
        }
        None => (master_text, master_url),
    };
    let segs = hls::segment_urls(&playlist_text, &playlist_url);
    if segs.is_empty() {
        return Err(CoreError::new(ErrorKind::NotFound, "This stream has no downloadable segments"));
    }
    job.total_segs.store(segs.len() as u64, Ordering::Relaxed);
    tokio::fs::create_dir_all(folder).await.map_err(|e| CoreError::new(ErrorKind::Storage, e.to_string()))?;
    let part = folder.join(format!("{file_hash}.ts.part"));
    let final_path = folder.join(format!("{file_hash}.ts"));
    let mut file = tokio::fs::File::create(&part).await.map_err(|e| CoreError::new(ErrorKind::Storage, e.to_string()))?;
    let durations = hls::segment_durations(&playlist_text);
    let mut lens: Vec<u64> = Vec::with_capacity(segs.len());
    for (i, seg_url) in segs.iter().enumerate() {
        if job.cancel.load(Ordering::Acquire) {
            drop(file);
            let _ = tokio::fs::remove_file(&part).await;
            return Err(CoreError::new(ErrorKind::Invalid, "Download cancelled"));
        }
        let (r, _) = hls::fetch_with_edges(seg_url, &referer, &edges).await?;
        let bytes = r.bytes().await.map_err(|e| CoreError::new(ErrorKind::Network, e.to_string()))?;
        file.write_all(&bytes).await.map_err(|e| CoreError::new(ErrorKind::Storage, e.to_string()))?;
        lens.push(bytes.len() as u64);
        job.done_bytes.fetch_add(bytes.len() as u64, Ordering::Relaxed);
        job.done_segs.store((i + 1) as u64, Ordering::Relaxed);
    }
    file.flush().await.map_err(|e| CoreError::new(ErrorKind::Storage, e.to_string()))?;
    drop(file);
    tokio::fs::rename(&part, &final_path).await.map_err(|e| CoreError::new(ErrorKind::Storage, e.to_string()))?;
    // A playlist that points into the saved file by byte range. Players cannot open a bare .ts file, but they play this.
    let _ = tokio::fs::write(final_path.with_extension("ts.m3u8"), vod_playlist(&lens, &durations)).await;
    save_subtitles(&subtitles, folder, file_hash, &final_path).await;
    Ok(final_path)
}

/// Keeps the stream's subtitle tracks beside the saved video, so they show with no internet. A track that
/// cannot be fetched is skipped, and never fails the download.
async fn save_subtitles(subs: &[hls::HlsSubtitle], folder: &std::path::Path, file_hash: &str, video: &std::path::Path) {
    let mut kept = Vec::new();
    for (i, sub) in subs.iter().enumerate() {
        let Ok(text) = hls::get_text(&sub.url, &sub.referer).await else { continue };
        if hls::parse_vtt(&text).is_empty() {
            continue;
        }
        let name = format!("{file_hash}.sub{i}.vtt");
        if tokio::fs::write(folder.join(&name), text).await.is_ok() {
            kept.push(serde_json::json!({ "label": sub.label, "language": sub.language, "file": name }));
        }
    }
    if !kept.is_empty() {
        let _ = tokio::fs::write(video.with_extension("ts.subs.json"), serde_json::Value::Array(kept).to_string()).await;
    }
}

/// The subtitle tracks saved beside a downloaded video, as tracks that read from disk (`local:` addresses).
pub(crate) fn saved_subtitles(video: &std::path::Path) -> Vec<hls::HlsSubtitle> {
    subtitles_in(&video.with_extension("ts.subs.json"))
}

/// The tracks listed in one subtitle index file. Their files sit in the same folder.
fn subtitles_in(index: &std::path::Path) -> Vec<hls::HlsSubtitle> {
    let Ok(text) = std::fs::read_to_string(index) else { return Vec::new() };
    let Ok(list) = serde_json::from_str::<Vec<serde_json::Value>>(&text) else { return Vec::new() };
    let folder = index.parent().map(|p| p.to_path_buf()).unwrap_or_default();
    list.iter()
        .filter_map(|v| {
            let file = folder.join(v["file"].as_str()?);
            file.exists().then(|| hls::HlsSubtitle {
                label: v["label"].as_str().unwrap_or("Sub").to_string(),
                language: v["language"].as_str().unwrap_or("en").to_string(),
                url: format!("local:{}", file.to_string_lossy()),
                referer: String::new(),
            })
        })
        .collect()
}

/// Removes the playlist and subtitle files kept beside a saved video.
fn remove_sidecars(video: &std::path::Path) {
    remove_subtitle_index(&video.with_extension("ts.subs.json"));
    let _ = std::fs::remove_file(video.with_extension("ts.m3u8"));
}

fn remove_subtitle_index(index: &std::path::Path) {
    for sub in subtitles_in(index) {
        if let Some(path) = sub.url.strip_prefix("local:") {
            let _ = std::fs::remove_file(path);
        }
    }
    let _ = std::fs::remove_file(index);
}

/// Movie and show subtitles come from a lookup online, so they are fetched when the download starts and kept
/// beside it. The saved video then shows them with no internet.
async fn save_cinema_subtitles(id: u32, episode: u32, magnet: String, folder: PathBuf) {
    let Some(hash) = storage_key(&magnet).map(|k| k.replace(':', "_")) else { return };
    let index = folder.join(format!("{hash}.subs.json"));
    if !subtitles_in(&index).is_empty() {
        return;
    }
    let _ = tokio::fs::create_dir_all(&folder).await;
    let found = crate::play::lookup_outside(id, episode, crate::play::release_name(&magnet).as_deref()).await;
    let mut seen: HashMap<String, usize> = HashMap::new();
    let mut kept = Vec::new();
    for (i, l) in found.iter().enumerate() {
        let Ok(cues) = crate::opensubs::fetch(&l.url).await else { continue };
        if cues.is_empty() {
            continue;
        }
        let nth = seen.entry(l.language.clone()).or_insert(0);
        *nth += 1;
        let base = crate::subtitles::readable_name(None, &l.language);
        let label = if *nth == 1 { base } else { format!("{base} {nth}") };
        let name = format!("{hash}.cc{i}.json");
        let Ok(body) = serde_json::to_string(&cues) else { continue };
        if tokio::fs::write(folder.join(&name), body).await.is_ok() {
            kept.push(json!({ "label": label, "language": l.language, "file": name }));
        }
    }
    if !kept.is_empty() {
        let _ = tokio::fs::write(&index, serde_json::Value::Array(kept).to_string()).await;
    }
}

/// A VOD playlist over one saved file: every segment is a byte range of it. `{URL}` is filled in when it is served.
pub(crate) fn vod_playlist(lens: &[u64], durations: &[f64]) -> String {
    let target = durations.iter().cloned().fold(1.0_f64, f64::max).ceil() as u64;
    let mut out = format!("#EXTM3U\n#EXT-X-VERSION:4\n#EXT-X-TARGETDURATION:{target}\n#EXT-X-MEDIA-SEQUENCE:0\n#EXT-X-PLAYLIST-TYPE:VOD\n");
    let mut offset = 0u64;
    for (i, len) in lens.iter().enumerate() {
        let d = durations.get(i).copied().unwrap_or(0.0);
        out.push_str(&format!("#EXTINF:{d:.3},\n#EXT-X-BYTERANGE:{len}@{offset}\n{{URL}}\n"));
        offset += len;
    }
    out.push_str("#EXT-X-ENDLIST\n");
    out
}

/// Where each original segment starts inside a saved .ts file. Every segment of a stream begins with a PAT packet
/// (PID 0, start of payload), so those packets mark the cuts. Always starts with 0.
pub(crate) fn ts_cuts(path: &std::path::Path) -> Vec<u64> {
    use std::io::Read;
    let Ok(file) = std::fs::File::open(path) else { return vec![0] };
    let mut reader = std::io::BufReader::with_capacity(1 << 20, file);
    let mut cuts = vec![0u64];
    let mut packet = [0u8; 188];
    let mut at = 0u64;
    while reader.read_exact(&mut packet).is_ok() {
        if packet[0] != 0x47 {
            return vec![0]; // not a plain 188-byte transport stream: leave it in one piece
        }
        let pid = (u16::from(packet[1] & 0x1f) << 8) | u16::from(packet[2]);
        if pid == 0 && packet[1] & 0x40 != 0 && at > 0 {
            cuts.push(at);
        }
        at += 188;
    }
    cuts
}

#[cfg(test)]
mod vod_tests {
    #[test]
    fn finds_segment_starts_by_their_pat_packets() {
        let mut data = Vec::new();
        for i in 0..6u8 {
            let mut p = [0u8; 188];
            p[0] = 0x47;
            if i % 3 == 0 {
                p[1] = 0x40; // PID 0, start of payload
            } else {
                p[1] = 0x01;
                p[2] = 0x00 + i;
            }
            data.extend_from_slice(&p);
        }
        let path = std::env::temp_dir().join(format!("kitsu_ts_cuts_{}.ts", std::process::id()));
        std::fs::write(&path, &data).unwrap();
        assert_eq!(super::ts_cuts(&path), vec![0, 188 * 3]);
        let _ = std::fs::remove_file(path);
    }
}

#[cfg(test)]
mod vod_playlist_tests {
    use super::*;

    #[test]
    fn playlist_points_into_the_file_by_byte_range() {
        let text = vod_playlist(&[100, 50], &[6.0, 4.5]);
        assert!(text.contains("#EXT-X-TARGETDURATION:6"));
        assert!(text.contains("#EXTINF:6.000,\n#EXT-X-BYTERANGE:100@0\n{URL}"));
        assert!(text.contains("#EXT-X-BYTERANGE:50@100\n{URL}"));
        assert!(text.trim_end().ends_with("#EXT-X-ENDLIST"));
    }
}

#[cfg(test)]
mod file_tests {
    use super::*;
    use crate::server::StreamServer;

    #[test]
    fn plain_links_get_a_key_but_playlists_and_magnets_do_not() {
        assert!(file_key("https://pengu.uk/play/abc").is_some());
        assert_eq!(file_key("https://pengu.uk/play/abc"), file_key("https://pengu.uk/play/abc"));
        assert_ne!(file_key("https://pengu.uk/play/abc"), file_key("https://pengu.uk/play/abd"));
        assert!(file_key("https://cdn.example/master.m3u8").is_none());
        assert!(file_key("magnet:?xt=urn:btih:abc").is_none());
        assert!(file_key("hls-direct://https://cdn.example/a").is_none());
    }

    #[tokio::test]
    async fn saves_a_video_link_to_disk() {
        let src = std::env::temp_dir().join(format!("kitsu_{}_src.mkv", std::process::id()));
        let bytes: Vec<u8> = (0..120_000u32).map(|i| (i % 251) as u8).collect();
        std::fs::write(&src, &bytes).unwrap();
        let server = StreamServer::start().await.unwrap();
        let url = server.add_file(&src).await.unwrap().url;
        let folder = std::env::temp_dir().join(format!("kitsu_{}_saved", std::process::id()));
        let job = HlsJob {
            done_bytes: Arc::new(AtomicU64::new(0)),
            done_segs: Arc::new(AtomicU64::new(0)),
            total_segs: Arc::new(AtomicU64::new(0)),
            finished_path: Arc::new(Mutex::new(None)),
            cancel: Arc::new(AtomicBool::new(false)),
        };
        let saved = download_file_to_disk(&url, &folder, "movie", &job).await.unwrap();
        assert_eq!(std::fs::read(&saved).unwrap(), bytes);
        assert_eq!(saved.extension().and_then(|e| e.to_str()), Some("mkv"));
        assert_eq!(job.done_segs.load(Ordering::Relaxed), 120_000);
        assert_eq!(job.total_segs.load(Ordering::Relaxed), 120_000);
        let _ = std::fs::remove_file(&src);
        let _ = std::fs::remove_dir_all(&folder);
    }

    #[tokio::test]
    async fn carries_on_from_the_bytes_already_saved() {
        let src = std::env::temp_dir().join(format!("kitsu_{}_resume_src.mkv", std::process::id()));
        let bytes: Vec<u8> = (0..120_000u32).map(|i| (i % 251) as u8).collect();
        std::fs::write(&src, &bytes).unwrap();
        let server = StreamServer::start().await.unwrap();
        let url = server.add_file(&src).await.unwrap().url;
        let folder = std::env::temp_dir().join(format!("kitsu_{}_resume", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        // A stopped download left the first 50 000 bytes behind.
        std::fs::write(folder.join("movie.part"), &bytes[..50_000]).unwrap();
        let job = HlsJob {
            done_bytes: Arc::new(AtomicU64::new(0)),
            done_segs: Arc::new(AtomicU64::new(0)),
            total_segs: Arc::new(AtomicU64::new(0)),
            finished_path: Arc::new(Mutex::new(None)),
            cancel: Arc::new(AtomicBool::new(false)),
        };
        let saved = download_file_to_disk(&url, &folder, "movie", &job).await.unwrap();
        assert_eq!(std::fs::read(&saved).unwrap(), bytes);
        assert_eq!(job.total_segs.load(Ordering::Relaxed), 120_000);
        assert_eq!(job.done_segs.load(Ordering::Relaxed), 120_000);
        let _ = std::fs::remove_file(&src);
        let _ = std::fs::remove_dir_all(&folder);
    }
}
