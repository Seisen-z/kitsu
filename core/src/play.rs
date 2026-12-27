//! Turns what the user picked into one local URL the player can open.

use crate::db::SharedDb;
use crate::error::Result;
use crate::link::{parse_link, Link};
use crate::server::{HttpOpen, HttpSource, StreamEntry, StreamServer};
use crate::cinema::{imdb_id, is_cinema, split_episode};
use crate::opensubs::{self, Listing};
use crate::subtitles::{readable_name, Cue, CuePage, Scan, SubTrack};
use std::collections::HashMap;
use std::sync::Mutex;
use crate::torrent::TorrentEngine;
use std::path::PathBuf;
use std::sync::Arc;
use tokio::sync::OnceCell;

/// A subtitle file address that libmpv can load natively via `sub-add`.
#[derive(Debug, Clone, serde::Serialize)]
pub struct ExternalSub {
    pub label: String,
    pub language: String,
    pub url: String,
    pub referer: String,
}

/// What the Player screen needs to start.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct StreamHandle {
    pub url: String,
    pub resume_s: f64,
    /// Pass to `close_stream` when the player is done.
    pub stream_id: String,
}

/// A version of a stream whose sound a browser can play.
#[derive(Debug, Clone, serde::Serialize)]
pub struct AudioFallback {
    /// Add `?start=<seconds>` to begin later in the video.
    pub url: String,
    pub duration: f64,
    /// Milliseconds to add to the sound delay so it matches the picture as the file intends.
    pub skew_ms: i32,
}

pub struct Playback {
    downloads: crate::downloads::Downloads,
    server: StreamServer,
    torrents: OnceCell<TorrentEngine>,
    download_dir: PathBuf,
    db: SharedDb,
    scans: Mutex<HashMap<String, Arc<Scan>>>,
    /// Movie and show streams: the title and episode they play, to look up outside subtitles.
    titles: Mutex<HashMap<String, (u32, u32, Option<String>)>>,
    /// Outside subtitle lists and downloaded cues, by stream and by file address.
    listings: Mutex<HashMap<String, Vec<Listing>>>,
    hls_subs: Mutex<HashMap<String, Vec<crate::hls::HlsSubtitle>>>,
    downloaded: Mutex<HashMap<String, Arc<Vec<Cue>>>>,
    /// Which stored video each open stream uses, and how many streams use it.
    stream_video: Mutex<HashMap<String, usize>>,
    video_users: Arc<Mutex<HashMap<usize, usize>>>,
    /// Cached ffprobe metadata (duration, skew, audio tracks) per stream so audio switches don't re-probe.
    probes: Mutex<HashMap<String, crate::server::transcode::StreamProbe>>,
}

impl Playback {
    pub async fn start(db: SharedDb, download_dir: PathBuf) -> Result<Self> {
        let saved = download_dir.with_file_name("saved");
        let server = StreamServer::start().await?;
        server.set_image_dir(download_dir.with_file_name("images"));
        Ok(Self { downloads: crate::downloads::Downloads::new(db.clone(), saved), server, torrents: OnceCell::new(), download_dir, db, scans: Mutex::default(), titles: Mutex::default(), listings: Mutex::default(), hls_subs: Mutex::default(), downloaded: Mutex::default(), stream_video: Mutex::default(), video_users: Arc::default(), probes: Mutex::default() })
    }

    /// Opens a pasted magnet, HLS embed, or URL for one episode. The torrent engine starts only for magnets.
    pub async fn open_stream(&self, anime_id: u32, episode: u32, input: &str) -> Result<StreamHandle> {
        let opened = self.open_input(anime_id, episode, input).await;
        if opened.is_err() {
            crate::consumet::forget_link(input);
        }
        opened
    }

    async fn open_input(&self, anime_id: u32, episode: u32, input: &str) -> Result<StreamHandle> {
        let entry = match parse_link(input)? {
            Link::Url(url) => {
                // A video saved to the phone plays from there, with no internet.
                if let Some(source) = self.saved_copy_for_key(crate::downloads::file_key(input)).await {
                    let entry = self.server.add(Arc::new(source));
                    self.attach_saved_subtitles(&entry.id, crate::downloads::file_key(input));
                    entry
                } else {
                    match HttpSource::open_or_hls(&url).await? {
                        HttpOpen::Direct(src) => self.server.add(Arc::new(src)),
                        HttpOpen::Hls(m3u8) => {
                            let session = crate::server::HlsSession::new(m3u8, String::new(), Vec::new());
                            self.server.add_hls(session)
                        }
                    }
                }
            }
            Link::HlsDirect { url, referer } => {
                if let Some(source) = self.saved_copy_for_key(crate::stremio_http::local_key(input)).await {
                    let entry = self.server.add(Arc::new(source));
                    let entry = self.wrap_saved_ts(entry, crate::stremio_http::local_key(input)).await;
                    self.attach_saved_subtitles(&entry.id, crate::stremio_http::local_key(input));
                    entry
                } else {
                    let session = crate::server::HlsSession::new(url, referer.unwrap_or_default(), Vec::new());
                    self.server.add_hls(session)
                }
            }
            Link::Hls(embed_url) => {
                if let Some(source) = self.saved_copy_for_key(crate::hls::local_key(input)).await {
                    let entry = self.server.add(Arc::new(source));
                    let entry = self.wrap_saved_ts(entry, crate::hls::local_key(input)).await;
                    self.attach_saved_subtitles(&entry.id, crate::hls::local_key(input));
                    entry
                } else {
                    let resolved = crate::hls::resolve_embed(&embed_url).await?;
                    let session = crate::server::HlsSession::new(resolved.m3u8, resolved.referer, resolved.edges);
                    let entry = self.server.add_hls(session);
                    if !resolved.subtitles.is_empty() {
                        self.hls_subs.lock().unwrap_or_else(|e| e.into_inner()).insert(entry.id.clone(), resolved.subtitles);
                    }
                    entry
                }
            }
            Link::Magnet(magnet) => {
                if let Some(source) = self.saved_copy(&magnet).await {
                    // Watched and saved before: play the file from disk, with no torrent to start.
                    let entry = self.server.add(Arc::new(source));
                    self.attach_saved_subtitles(&entry.id, crate::torrent::local_key(&magnet));
                    entry
                } else {
                    let engine = self.torrents.get_or_try_init(|| TorrentEngine::start(&self.download_dir)).await?;
                    let source = engine.add_magnet(&magnet).await?;
                    let video = source.torrent_id();
                    let entry = self.server.add(Arc::new(source));
                    self.stream_video.lock().unwrap_or_else(|e| e.into_inner()).insert(entry.id.clone(), video);
                    *self.video_users.lock().unwrap_or_else(|e| e.into_inner()).entry(video).or_insert(0) += 1;
                    entry
                }
            }
        };
        let resume_s = self.db.lock().unwrap_or_else(|e| e.into_inner()).resume_position(anime_id, episode)?;
        let StreamEntry { id, url } = entry;
        if is_cinema(anime_id) {
            self.titles.lock().unwrap_or_else(|e| e.into_inner()).insert(id.clone(), (anime_id, episode, release_name(input)));
        }
        Ok(StreamHandle { url, resume_s, stream_id: id })
    }

    /// The saved file of a video that was downloaded in full earlier, when it is still there.
    async fn saved_copy(&self, magnet: &str) -> Option<crate::server::FileSource> {
        self.saved_copy_for_key(crate::torrent::local_key(magnet)).await
    }

    /// A saved stream download is one long .ts file, which players cannot open as it is. When its playlist was saved
    /// with it, the video plays through that playlist instead.
    async fn wrap_saved_ts(&self, entry: StreamEntry, key: Option<String>) -> StreamEntry {
        let path = key.and_then(|k| self.db.lock().unwrap_or_else(|e| e.into_inner()).setting(&k).ok().flatten()).and_then(|s| s.split_once('|').map(|(_, p)| PathBuf::from(p)));
        let Some(path) = path.filter(|p| p.extension().and_then(|e| e.to_str()) == Some("ts")) else { return entry };
        match tokio::fs::read_to_string(path.with_extension("ts.m3u8")).await {
            Ok(playlist) => self.server.add_vod(entry, &playlist),
            Err(_) => {
                // Saved before playlists were kept: one segment over the whole file, with its length read from the video.
                let len = tokio::fs::metadata(&path).await.map(|m| m.len()).unwrap_or(0);
                if len == 0 {
                    return entry;
                }
                // Split where the original segments began, so the player starts on the first one at once.
                let scan = path.clone();
                let cuts = tokio::task::spawn_blocking(move || crate::downloads::ts_cuts(&scan)).await.unwrap_or_else(|_| vec![0]);
                let lens: Vec<u64> = cuts.iter().enumerate().map(|(i, c)| cuts.get(i + 1).copied().unwrap_or(len) - c).collect();
                // The total length comes from the file when ffprobe is there, otherwise six seconds a segment.
                let secs = match tokio::time::timeout(std::time::Duration::from_secs(4), crate::server::transcode::duration(&entry.url)).await {
                    Ok(Some(d)) => d,
                    _ => lens.len() as f64 * 6.0,
                };
                let durations: Vec<f64> = lens.iter().map(|l| secs * *l as f64 / len as f64).collect();
                let playlist = crate::downloads::vod_playlist(&lens, &durations);
                // Kept, so the next play does not scan again.
                let _ = tokio::fs::write(path.with_extension("ts.m3u8"), &playlist).await;
                self.server.add_vod(entry, &playlist)
            }
        }
    }

    /// Subtitle tracks saved with a download are offered again when it plays from disk, with no internet.
    fn attach_saved_subtitles(&self, stream_id: &str, key: Option<String>) {
        let Some(key) = key else { return };
        let path = self.db.lock().unwrap_or_else(|e| e.into_inner()).setting(&key).ok().flatten().and_then(|s| s.split_once('|').map(|(_, p)| PathBuf::from(p)));
        let mut subs = path.map(|p| crate::downloads::saved_subtitles(&p)).unwrap_or_default();
        if subs.is_empty() {
            subs = self.downloads.saved_lookup_subtitles(&key);
        }
        if !subs.is_empty() {
            self.hls_subs.lock().unwrap_or_else(|e| e.into_inner()).insert(stream_id.to_string(), subs);
        }
    }

    async fn saved_copy_for_key(&self, key: Option<String>) -> Option<crate::server::FileSource> {
        let key = key?;
        let saved = self.db.lock().unwrap_or_else(|e| e.into_inner()).setting(&key).ok().flatten()?;
        let (len, path) = saved.split_once('|')?;
        let source = crate::server::FileSource::new(std::path::Path::new(path)).await.ok()?;
        (crate::server::StreamSource::len(&source) == len.parse::<u64>().ok()?).then_some(source)
    }

    /// The subtitle scan of a stream. It starts the first time the player asks, for mkv or extensionless binary streams (e.g. pengu.uk).
    fn scan(&self, stream_id: &str) -> Option<Arc<Scan>> {
        let mut scans = self.scans.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(scan) = scans.get(stream_id) {
            return Some(scan.clone());
        }
        let source = self.server.get(stream_id).filter(|s| {
            let ct = s.content_type();
            ct.contains("matroska") || ct.contains("octet-stream")
        })?;
        let scan = Scan::start(source);
        scans.insert(stream_id.to_string(), scan.clone());
        Some(scan)
    }

    /// External subtitle URLs for `libmpv` (`sub-add`): HLS VTT tracks, saved `local:` tracks,
    /// or OpenSubtitles v3 fallback when `include_fallback` is true (no embedded tracks found).
    pub async fn subtitle_urls(&self, stream_id: &str, include_fallback: bool) -> Vec<ExternalSub> {
        let hls = self.hls_subs.lock().unwrap_or_else(|e| e.into_inner()).get(stream_id).cloned();
        if let Some(subs) = hls {
            return subs
                .into_iter()
                .map(|s| {
                    let url = s.url.strip_prefix("local:").map(str::to_owned).unwrap_or(s.url);
                    // Some sources tag every subtitle as English, so a name that says otherwise wins.
                    let named = crate::hls::language_named(&s.label);
                    let language = if s.language.to_ascii_lowercase().starts_with("en") { named } else { s.language };
                    ExternalSub { label: s.label, language, url, referer: s.referer }
                })
                .collect();
        }
        if !include_fallback {
            return Vec::new();
        }
        let mut seen: HashMap<String, usize> = HashMap::new();
        let mut out = Vec::new();
        for l in self.outside(stream_id).await {
            let nth = seen.entry(l.language.clone()).or_insert(0);
            *nth += 1;
            let base = readable_name(None, &l.language);
            let label = if *nth == 1 { base } else { format!("{base} {nth}") };
            out.push(ExternalSub { label, language: l.language, url: l.url, referer: String::new() });
        }
        out
    }

    /// Subtitle tracks for a stream: embedded MKV tracks and HLS VTT tracks first.
    /// Only falls back to OpenSubtitles v3 when the stream has no built-in tracks
    /// (for example when PixelDrain returns 403 `max_concurrent_downloads` to the MKV scan).
    pub async fn subtitle_tracks(&self, stream_id: &str) -> Vec<SubTrack> {
        let scan = self.scan(stream_id);
        let mut tracks = scan.as_ref().map(|s| s.tracks()).unwrap_or_default();
        if !tracks.is_empty() {
            return tracks;
        }
        let hls = self.hls_subs.lock().unwrap_or_else(|e| e.into_inner()).get(stream_id).cloned();
        if let Some(subs) = hls {
            for (i, s) in subs.iter().enumerate() {
                tracks.push(SubTrack {
                    id: opensubs::FIRST_ID + i as u64,
                    language: s.language.clone(),
                    name: s.label.clone(),
                });
            }
            return tracks;
        }
        if let Some(s) = scan {
            if !s.cues(0, 0).done {
                return Vec::new();
            }
        }
        let mut seen: HashMap<String, usize> = HashMap::new();
        for (i, l) in self.outside(stream_id).await.iter().enumerate() {
            let nth = seen.entry(l.language.clone()).or_insert(0);
            *nth += 1;
            let base = readable_name(None, &l.language);
            let name = if *nth == 1 { base } else { format!("{base} {nth}") };
            tracks.push(SubTrack { id: opensubs::FIRST_ID + i as u64, language: l.language.clone(), name });
        }
        tracks
    }

    /// The subtitles that are not inside the video file: the ones that came with the stream or a saved download,
    /// or the ones from OpenSubtitles. For players that read the tracks inside the file themselves, so the file is
    /// not read a second time. The ids work with `subtitle_cues`.
    pub async fn outside_tracks(&self, stream_id: &str) -> Vec<SubTrack> {
        let subs = self.subtitle_urls(stream_id, true).await;
        subs.into_iter().enumerate().map(|(i, s)| SubTrack { id: opensubs::FIRST_ID + i as u64, language: s.language, name: s.label }).collect()
    }

    /// Tells the subtitle scan where the player is, so the lines there are read first.
    pub fn subtitle_focus(&self, stream_id: &str, seconds: f64) {
        if let Some(scan) = self.scan(stream_id) {
            scan.focus(seconds);
        }
    }

    /// Cues of one track from index `from`, to show in the player.
    pub async fn subtitle_cues(&self, stream_id: &str, track: u64, from: usize) -> CuePage {
        if track < opensubs::FIRST_ID {
            return self.scan(stream_id).map(|s| s.cues(track, from)).unwrap_or(CuePage { cues: Vec::new(), done: true });
        }
        let idx = (track - opensubs::FIRST_ID) as usize;
        let hls_sub = self.hls_subs.lock().unwrap_or_else(|e| e.into_inner()).get(stream_id).and_then(|v| v.get(idx)).cloned();
        if let Some(sub) = hls_sub {
            let cached = self.downloaded.lock().unwrap_or_else(|e| e.into_inner()).get(&sub.url).cloned();
            let all = match cached {
                Some(all) => all,
                None => {
                    let all = Arc::new(crate::hls::fetch_vtt(&sub.url, &sub.referer).await.unwrap_or_default());
                    // Nothing usually means the download failed, so the next try asks again.
                    if !all.is_empty() {
                        self.downloaded.lock().unwrap_or_else(|e| e.into_inner()).insert(sub.url.clone(), all.clone());
                    }
                    all
                }
            };
            return CuePage { cues: all.iter().skip(from).cloned().collect(), done: true };
        }
        let listing = self.outside(stream_id).await.get(idx).cloned();
        let Some(listing) = listing else { return CuePage { cues: Vec::new(), done: true } };
        let cached = self.downloaded.lock().unwrap_or_else(|e| e.into_inner()).get(&listing.url).cloned();
        let all = match cached {
            Some(all) => all,
            None => {
                let all = Arc::new(opensubs::fetch(&listing.url).await.unwrap_or_default());
                if !all.is_empty() {
                    self.downloaded.lock().unwrap_or_else(|e| e.into_inner()).insert(listing.url.clone(), all.clone());
                }
                all
            }
        };
        CuePage { cues: all.iter().skip(from).cloned().collect(), done: true }
    }

    async fn outside(&self, stream_id: &str) -> Vec<Listing> {
        if let Some(found) = self.listings.lock().unwrap_or_else(|e| e.into_inner()).get(stream_id) {
            return found.clone();
        }
        let title = self.titles.lock().unwrap_or_else(|e| e.into_inner()).get(stream_id).cloned();
        let Some((id, number, release)) = title else { return Vec::new() };
        let found = lookup_outside(id, number, release.as_deref()).await;
        if !found.is_empty() {
            self.listings.lock().unwrap_or_else(|e| e.into_inner()).insert(stream_id.to_string(), found.clone());
        }
        found
    }

    async fn cached_probe(&self, stream_id: &str) -> crate::server::transcode::StreamProbe {
        if let Some(p) = self.probes.lock().unwrap_or_else(|e| e.into_inner()).get(stream_id).cloned() {
            return p;
        }
        let url = format!("http://127.0.0.1:{}/stream/{stream_id}", self.server.port());
        let p = crate::server::transcode::probe(&url).await;
        if p.duration.is_some() || !p.tracks.is_empty() {
            self.probes.lock().unwrap_or_else(|e| e.into_inner()).insert(stream_id.to_string(), p.clone());
        }
        p
    }

    /// Plays the stream with its sound converted to AAC. Needs ffmpeg.
    pub async fn audio_fallback(&self, stream_id: &str) -> Result<AudioFallback> {
        use crate::error::{CoreError, ErrorKind};
        if self.server.get(stream_id).is_none() {
            return Err(CoreError::new(ErrorKind::NotFound, "Stream not found"));
        }
        if !crate::server::transcode::available().await {
            return Err(CoreError::new(ErrorKind::NotFound, "Sound conversion needs ffmpeg, which was not found"));
        }
        let port = self.server.port();
        let probe = self.cached_probe(stream_id).await;
        let duration = probe.duration.ok_or_else(|| CoreError::new(ErrorKind::Invalid, "Could not read the length of this video"))?;
        Ok(AudioFallback { url: format!("http://127.0.0.1:{port}/audio/{stream_id}"), duration, skew_ms: probe.skew_ms })
    }

    /// Opening and ending times marked inside the video file itself. Empty when the file has no such chapters.
    pub async fn file_skip(&self, stream_id: &str) -> crate::SkipTimes {
        if self.server.get(stream_id).is_none() {
            return crate::SkipTimes::default();
        }
        let chapters = crate::chapters::from_file(&format!("http://127.0.0.1:{}/stream/{stream_id}", self.server.port())).await;
        // Without chapters, the lines styled "OP" and "ED" in the subtitles mark the songs.
        let styled = self.scan(stream_id).map(|s| s.marks()).unwrap_or_default();
        crate::SkipTimes { intro: chapters.intro.or(styled.intro), outro: chapters.outro.or(styled.outro) }
    }

    /// Where the converted stream really starts when asked to begin at `at` seconds.
    pub async fn audio_start(&self, stream_id: &str, at: f64) -> f64 {
        if self.server.get(stream_id).is_none() {
            return at;
        }
        crate::server::transcode::start_near(&format!("http://127.0.0.1:{}/stream/{stream_id}", self.server.port()), at).await
    }

    /// Lists audio tracks in a direct/MKV stream via ffprobe so the player can switch audio languages.
    pub async fn audio_tracks(&self, stream_id: &str) -> Vec<crate::server::transcode::AudioTrack> {
        if self.server.get(stream_id).is_none() {
            return Vec::new();
        }
        self.cached_probe(stream_id).await.tracks
    }

    /// Stops a stream. With `delete_files`, the downloaded video is deleted too once nothing else uses it.
    pub async fn close_stream(&self, stream_id: &str, delete_files: bool) {
        self.scans.lock().unwrap_or_else(|e| e.into_inner()).remove(stream_id);
        self.titles.lock().unwrap_or_else(|e| e.into_inner()).remove(stream_id);
        self.listings.lock().unwrap_or_else(|e| e.into_inner()).remove(stream_id);
        self.hls_subs.lock().unwrap_or_else(|e| e.into_inner()).remove(stream_id);
        self.probes.lock().unwrap_or_else(|e| e.into_inner()).remove(stream_id);
        // A video that finished downloading is remembered (unless we're about to delete it).
        if !delete_files {
            if let Some((key, path)) = self.server.get(stream_id).and_then(|s| s.finished_file()) {
                let len = tokio::fs::metadata(&path).await.map(|m| m.len()).unwrap_or(0);
                if len > 0 {
                    let _ = self.db.lock().unwrap_or_else(|e| e.into_inner()).set_setting(&key, &format!("{len}|{}", path.display()));
                }
            }
        }
        self.server.remove(stream_id);

        let video = self.stream_video.lock().unwrap_or_else(|e| e.into_inner()).remove(stream_id);
        let Some(video) = video else { return };
        let left = {
            let mut users = self.video_users.lock().unwrap_or_else(|e| e.into_inner());
            let left = users.get(&video).copied().unwrap_or(1).saturating_sub(1);
            if left == 0 {
                users.remove(&video);
            } else {
                users.insert(video, left);
            }
            left
        };
        if delete_files && left == 0 {
            if let Some(engine) = self.torrents.get().cloned() {
                let users = self.video_users.clone();
                // Wait a little in the background: the player reopens the same video on retry/mirror switch.
                tokio::spawn(async move {
                    tokio::time::sleep(std::time::Duration::from_secs(30)).await;
                    let still_unused = users.lock().unwrap_or_else(|e| e.into_inner()).get(&video).copied().unwrap_or(0) == 0;
                    if still_unused {
                        engine.remove(video).await;
                    }
                });
            }
        }
    }

    /// The address pictures are loaded from: `<base>/img?u=<encoded picture address>`. Pictures are kept on disk.
    pub fn image_base(&self) -> String {
        format!("http://127.0.0.1:{}/img", self.server.port())
    }

    /// Registers a one-shot local callback token for hidden WebView stream sniffing.
    pub fn register_sniff(&self) -> (u16, String, tokio::sync::oneshot::Receiver<(String, String)>) {
        let (token, rx) = self.server.register_sniff();
        (self.server.port(), token, rx)
    }

    pub fn cancel_sniff(&self, token: &str) {
        self.server.cancel_sniff(token);
    }

    pub fn complete_sniff(&self, token: &str, url: String, referer: String) {
        self.server.complete_sniff(token, url, referer);
    }

    pub async fn wait_sniff(
        &self,
        rx: tokio::sync::oneshot::Receiver<(String, String)>,
        timeout: std::time::Duration,
    ) -> Option<(String, String)> {
        tokio::time::timeout(timeout, rx).await.ok().and_then(|r| r.ok())
    }

    /// How ready the start of the video is, 0 to 1. `None` when it is always ready.
    pub fn stream_ready(&self, stream_id: &str) -> Option<f64> {
        self.server.get(stream_id)?.ready()
    }

    /// Starts downloading one episode or movie to keep.
    pub async fn download_start(&self, anime: serde_json::Value, episode: u32, magnet: &str) -> Result<()> {
        let engine = if crate::hls::local_key(magnet).is_some() || crate::stremio_http::local_key(magnet).is_some() {
            None
        } else {
            Some(self.torrents.get_or_try_init(|| TorrentEngine::start(&self.download_dir)).await?.clone())
        };
        self.downloads.start(engine, anime, episode, magnet.to_string())
    }

    /// The picture heights a stream can be saved in, tallest first. Empty when the source has one quality only.
    pub async fn download_qualities(&self, input: &str) -> Vec<u32> {
        let Some(embed) = input.trim().strip_prefix("hls://") else { return Vec::new() };
        let embed = embed.split("#q=").next().unwrap_or(embed);
        let Ok(resolved) = crate::hls::resolve_embed(embed).await else { return Vec::new() };
        let Ok((res, _)) = crate::hls::fetch_with_edges(&resolved.m3u8, &resolved.referer, &resolved.edges).await else { return Vec::new() };
        let Ok(text) = res.text().await else { return Vec::new() };
        crate::hls::variant_heights(&text)
    }

    /// All downloads with their progress. Resumes unfinished ones after a restart.
    pub async fn download_list(&self) -> Vec<serde_json::Value> {
        let engine = if self.downloads.unfinished_torrents() { self.torrents.get_or_try_init(|| TorrentEngine::start(&self.download_dir)).await.ok().cloned() } else { self.torrents.get().cloned() };
        self.downloads.list(engine).await
    }

    pub async fn download_remove(&self, anime_id: u64, episode: u32) {
        self.downloads.remove(self.torrents.get().cloned(), anime_id, episode).await;
    }

    /// The folder new downloads are saved in.
    pub fn download_folder(&self) -> String {
        self.downloads.folder().to_string_lossy().into_owned()
    }

    /// Changes the folder new downloads are saved in. Empty goes back to the built-in one. Returns the folder in use.
    pub fn set_download_folder(&self, path: &str) -> Result<String> {
        Ok(self.downloads.set_folder(path)?.to_string_lossy().into_owned())
    }

    /// Bytes used by downloads kept on purpose.
    pub fn download_bytes(&self) -> u64 {
        self.downloads.bytes()
    }

    /// Bytes the app is storing for videos.
    pub async fn storage_bytes(&self) -> u64 {
        let dir = self.download_dir.clone();
        tokio::task::spawn_blocking(move || dir_size(&dir)).await.unwrap_or(0)
    }

    /// Deletes every stored video that is not playing right now. Returns the bytes left.
    pub async fn clear_storage(&self) -> u64 {
        let mut busy: Vec<usize> = self.video_users.lock().unwrap_or_else(|e| e.into_inner()).iter().filter(|(_, n)| **n > 0).map(|(id, _)| *id).collect();
        busy.extend(self.downloads.active_ids());
        if let Some(engine) = self.torrents.get() {
            for id in engine.ids().into_iter().filter(|id| !busy.contains(id)) {
                engine.remove(id).await;
            }
        }
        if busy.is_empty() {
            // Also removes what earlier runs left behind, which the engine does not know about.
            let dir = self.download_dir.clone();
            let _ = tokio::task::spawn_blocking(move || empty_dir(&dir)).await;
        }
        self.storage_bytes().await
    }
}

/// Deletes everything inside `dir`, keeping `dir` itself. A missing folder is fine.
fn empty_dir(dir: &std::path::Path) {
    let Ok(read) = std::fs::read_dir(dir) else { return };
    for entry in read.flatten() {
        let path = entry.path();
        let _ = match entry.file_type() {
            Ok(t) if t.is_dir() => std::fs::remove_dir_all(&path),
            _ => std::fs::remove_file(&path),
        };
    }
}

fn dir_size(dir: &std::path::Path) -> u64 {
    let Ok(read) = std::fs::read_dir(dir) else { return 0 };
    read.flatten()
        .map(|e| match e.metadata() {
            Ok(m) if m.is_dir() => dir_size(&e.path()),
            Ok(m) => m.len(),
            Err(_) => 0,
        })
        .sum()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::Db;
    use crate::error::ErrorKind;

    /// UIs spawn these futures on a multi-threaded runtime, so they must be Send.
    #[allow(dead_code)]
    fn futures_are_send(p: &Playback) {
        fn send<T: Send>(_: T) {}
        send(HttpSource::new("http://x"));
        send(p.open_stream(1, 1, "x"));
    }

    async fn playback() -> Playback {
        Playback::start(Db::in_memory().unwrap().shared(), std::env::temp_dir()).await.unwrap()
    }

    #[tokio::test]
    async fn a_url_becomes_a_local_stream_with_a_resume_position() {
        let path = std::env::temp_dir().join(format!("kitsu_{}_play.mkv", std::process::id()));
        std::fs::write(&path, vec![7u8; 5000]).unwrap();
        let remote = StreamServer::start().await.unwrap();
        let remote_url = remote.add_file(&path).await.unwrap().url;

        let p = playback().await;
        p.db.lock().unwrap().save_progress(4, 2, 300.0, 1440.0, 10).unwrap();
        let h = p.open_stream(4, 2, &remote_url).await.unwrap();
        assert!(h.url.starts_with("http://127.0.0.1:"));
        assert_eq!(h.resume_s, 300.0);
        let body = reqwest::get(&h.url).await.unwrap().bytes().await.unwrap();
        assert_eq!(body.len(), 5000);

        p.close_stream(&h.stream_id, false).await;
        assert_eq!(reqwest::get(&h.url).await.unwrap().status(), 404);
        let _ = std::fs::remove_file(&path);
    }

    #[tokio::test]
    async fn clearing_storage_removes_leftover_files_and_keeps_the_folder() {
        let dir = std::env::temp_dir().join(format!("kitsu_{}_clear", std::process::id()));
        std::fs::create_dir_all(dir.join("show")).unwrap();
        std::fs::write(dir.join("show").join("a.mkv"), vec![0u8; 2048]).unwrap();
        std::fs::write(dir.join("b.mkv"), vec![0u8; 100]).unwrap();
        let p = Playback::start(Db::in_memory().unwrap().shared(), dir.clone()).await.unwrap();
        assert_eq!(p.storage_bytes().await, 2148);
        assert_eq!(p.clear_storage().await, 0);
        assert!(dir.is_dir() && std::fs::read_dir(&dir).unwrap().next().is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn a_missing_storage_folder_counts_as_empty() {
        let p = Playback::start(Db::in_memory().unwrap().shared(), std::env::temp_dir().join("kitsu_never_made")).await.unwrap();
        assert_eq!(p.storage_bytes().await, 0);
        assert_eq!(p.clear_storage().await, 0);
    }

    /// Opens a small mkv the way the player does, as title `id`.
    async fn open_mkv(p: &Playback, name: &str, id: u32) -> (StreamServer, StreamHandle, PathBuf) {
        let path = std::env::temp_dir().join(format!("kitsu_{}_{name}.mkv", std::process::id()));
        std::fs::write(&path, vec![7u8; 5000]).unwrap();
        let remote = StreamServer::start().await.unwrap();
        let url = remote.add_file(&path).await.unwrap().url;
        let h = p.open_stream(id, 1, &url).await.unwrap();
        (remote, h, path)
    }

    #[tokio::test]
    async fn outside_subtitles_are_listed_and_read_without_scanning_the_video() {
        let p = playback().await;
        let (_remote, h, path) = open_mkv(&p, "outside", 4).await;
        assert!(p.outside_tracks(&h.stream_id).await.is_empty());

        let sub = |label: &str, language: &str| crate::hls::HlsSubtitle { label: label.into(), language: language.into(), url: format!("https://x.example/{language}.vtt"), referer: String::new() };
        p.hls_subs.lock().unwrap().insert(h.stream_id.clone(), vec![sub("English", "en"), sub("Spanish", "es"), sub("Portuguese", "en")]);
        let tracks = p.outside_tracks(&h.stream_id).await;
        assert_eq!(tracks.iter().map(|t| (t.id, t.name.as_str(), t.language.as_str())).collect::<Vec<_>>(), [(opensubs::FIRST_ID, "English", "en"), (opensubs::FIRST_ID + 1, "Spanish", "es"), (opensubs::FIRST_ID + 2, "Portuguese", "pt")]);

        let cue = Cue { start: 1.0, end: 2.0, text: "Hola".into(), top: false };
        p.downloaded.lock().unwrap().insert("https://x.example/es.vtt".into(), Arc::new(vec![cue]));
        assert_eq!(p.subtitle_cues(&h.stream_id, tracks[1].id, 0).await.cues[0].text, "Hola");
        assert!(p.scans.lock().unwrap().is_empty(), "the video must not be read a second time");
        let _ = std::fs::remove_file(&path);
    }

    /// Asks the real subtitle service: `cargo test live_ -- --ignored`.
    #[tokio::test]
    #[ignore = "needs the internet"]
    async fn live_a_movie_in_an_mkv_gets_subtitles_from_the_service() {
        let p = playback().await;
        let (_remote, h, path) = open_mkv(&p, "live", crate::cinema::BASE + 1_160_419).await;
        let tracks = p.outside_tracks(&h.stream_id).await;
        let english = tracks.iter().find(|t| t.language == "eng").expect("English subtitles");
        assert!(p.subtitle_cues(&h.stream_id, english.id, 0).await.cues.len() > 100);
        println!("{} subtitles", tracks.len());
        let _ = std::fs::remove_file(&path);
    }

    #[tokio::test]
    async fn a_new_episode_starts_at_zero() {
        let path = std::env::temp_dir().join(format!("kitsu_{}_play2.mkv", std::process::id()));
        std::fs::write(&path, vec![1u8; 100]).unwrap();
        let remote = StreamServer::start().await.unwrap();
        let url = remote.add_file(&path).await.unwrap().url;
        assert_eq!(playback().await.open_stream(1, 1, &url).await.unwrap().resume_s, 0.0);
        let _ = std::fs::remove_file(&path);
    }

    #[tokio::test]
    async fn bad_input_is_rejected_before_anything_starts() {
        let e = playback().await.open_stream(1, 1, "not a link").await.unwrap_err();
        assert_eq!(e.kind, ErrorKind::Invalid);
    }
}

/// Outside subtitle fallback for a movie or episode: queries OpenSubtitles v3 directly
/// (skipping Pengu's `/subtitles` endpoint which frequently times out).
pub(crate) async fn lookup_outside(id: u32, number: u32, release: Option<&str>) -> Vec<Listing> {
    let (season, episode) = split_episode(number);
    opensubs::list(&imdb_id(id), season, episode, release).await.unwrap_or_default()
}

/// The release name in a magnet link (`dn=`), used to pick subtitles made for the same release.
pub(crate) fn release_name(input: &str) -> Option<String> {
    let query = input.strip_prefix("magnet:?")?;
    let raw = query.split('&').find_map(|p| p.strip_prefix("dn="))?;
    let mut bytes = Vec::with_capacity(raw.len());
    let b = raw.as_bytes();
    let mut i = 0;
    while i < b.len() {
        match b[i] {
            b'+' => bytes.push(b' '),
            b'%' if i + 2 < b.len() => match std::str::from_utf8(&b[i + 1..i + 3]).ok().and_then(|h| u8::from_str_radix(h, 16).ok()) {
                Some(v) => {
                    bytes.push(v);
                    i += 2;
                }
                None => bytes.push(b'%'),
            },
            c => bytes.push(c),
        }
        i += 1;
    }
    Some(String::from_utf8_lossy(&bytes).into_owned()).filter(|n| !n.trim().is_empty())
}

#[cfg(test)]
mod release_name_tests {
    use super::release_name;

    #[test]
    fn reads_the_name_from_a_magnet() {
        let m = "magnet:?xt=urn:btih:abc&dn=Inception%20%282010%29%201080p%20BrRip%20x264%20-%20YIFY&tr=udp%3A%2F%2Fx";
        assert_eq!(release_name(m).as_deref(), Some("Inception (2010) 1080p BrRip x264 - YIFY"));
        assert_eq!(release_name("magnet:?xt=urn:btih:abc"), None);
        assert_eq!(release_name("https://example.com/v.mkv"), None);
        assert_eq!(release_name("magnet:?xt=urn:btih:abc&dn=Show%あ"), Some("Show%あ".to_string()));
    }
}
