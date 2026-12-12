//! Videos saved on purpose: the user picks an episode or movie and it downloads into the app's saved folder.
//! It is kept apart from the streaming cache, so clearing that cache never removes a download.
//! Once a download is complete, playing the same magnet reads the file from disk with no torrent.

use crate::db::SharedDb;
use crate::error::{CoreError, ErrorKind, Result};
use crate::torrent::{local_key, TorrentEngine, TorrentSource};
use crate::server::StreamSource;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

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

#[derive(Default)]
struct Active {
    source: Option<Arc<TorrentSource>>,
    error: Option<String>,
}

pub struct Downloads {
    db: SharedDb,
    folder: PathBuf,
    active: Arc<Mutex<HashMap<String, Active>>>,
}

fn key_of(anime: &Value, episode: u32) -> Option<String> {
    Some(format!("{}:{episode}", anime.get("id")?.as_u64()?))
}

impl Downloads {
    pub fn new(db: SharedDb, folder: PathBuf) -> Self {
        Self { db, folder, active: Arc::default() }
    }

    fn read(&self) -> Vec<Entry> {
        let raw = self.db.lock().unwrap_or_else(|e| e.into_inner()).setting(SETTING).ok().flatten();
        raw.and_then(|r| serde_json::from_str(&r).ok()).unwrap_or_default()
    }

    fn write(&self, list: &[Entry]) {
        let text = serde_json::to_string(list).unwrap_or_else(|_| "[]".into());
        let _ = self.db.lock().unwrap_or_else(|e| e.into_inner()).set_setting(SETTING, &text);
    }

    /// True when some download still needs the torrent engine.
    pub fn unfinished(&self) -> bool {
        self.read().iter().any(|e| !e.done)
    }

    /// Torrents the engine holds for downloads, which must not be removed with the streaming cache.
    pub fn active_ids(&self) -> Vec<usize> {
        self.active.lock().unwrap_or_else(|e| e.into_inner()).values().filter_map(|a| a.source.as_ref().map(|s| s.torrent_id())).collect()
    }

    /// Adds a video to the downloads and starts it. Asking for one that is already there does nothing.
    pub fn start(&self, engine: TorrentEngine, anime: Value, episode: u32, magnet: String) -> Result<()> {
        let key = key_of(&anime, episode).ok_or_else(|| CoreError::new(ErrorKind::Invalid, "This title has no id"))?;
        if local_key(&magnet).is_none() {
            return Err(CoreError::new(ErrorKind::Invalid, "Only magnet sources can be downloaded"));
        }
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
        self.active.lock().unwrap_or_else(|e| e.into_inner()).remove(&key);
        self.spawn(engine, key);
        Ok(())
    }

    /// Starts the job for one entry unless it is already running.
    fn spawn(&self, engine: TorrentEngine, key: String) {
        let Some(entry) = self.read().into_iter().find(|e| key_of(&e.anime, e.episode).as_deref() == Some(&key) && !e.done) else { return };
        {
            let mut active = self.active.lock().unwrap_or_else(|e| e.into_inner());
            if active.contains_key(&key) {
                return;
            }
            active.insert(key.clone(), Active::default());
        }
        let active = self.active.clone();
        let folder = self.folder.clone();
        tokio::spawn(async move {
            let result = engine.add_magnet_to(&entry.magnet, Some(&folder)).await;
            let mut active = active.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(slot) = active.get_mut(&key) {
                match result {
                    Ok(source) => slot.source = Some(Arc::new(source)),
                    Err(e) => slot.error = Some(e.message),
                }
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
            let (state, got, total, message) = if e.done {
                ("done", e.total, e.total, None)
            } else {
                if let Some(engine) = &engine {
                    self.spawn(engine.clone(), key.clone());
                }
                let snapshot = {
                    let active = self.active.lock().unwrap_or_else(|a| a.into_inner());
                    active.get(&key).map(|a| (a.source.clone(), a.error.clone()))
                };
                match snapshot {
                    Some((Some(source), _)) => {
                        let (got, total) = source.progress();
                        if total > 0 && got >= total {
                            // Complete: remember where the file is so it plays from disk, then let the torrent go.
                            if let Some((k, path)) = source.finished_file() {
                                let len = std::fs::metadata(&path).map(|m| m.len()).unwrap_or(total);
                                let _ = self.db.lock().unwrap_or_else(|x| x.into_inner()).set_setting(&k, &format!("{len}|{}", path.display()));
                            }
                            e.done = true;
                            e.total = total;
                            changed = true;
                            if let Some(engine) = &engine {
                                engine.forget(source.torrent_id()).await;
                            }
                            self.active.lock().unwrap_or_else(|a| a.into_inner()).remove(&key);
                            ("done", total, total, None)
                        } else {
                            ("downloading", got, total, None)
                        }
                    }
                    Some((None, Some(error))) => ("failed", 0, 0, Some(error)),
                    _ => ("starting", 0, 0, None),
                }
            };
            let progress = if total > 0 { got as f64 / total as f64 } else { 0.0 };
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
        if let (Some(Active { source: Some(source), .. }), Some(engine)) = (running, &engine) {
            engine.remove(source.torrent_id()).await;
        }
        if let Some(k) = local_key(&entry.magnet) {
            let saved = self.db.lock().unwrap_or_else(|x| x.into_inner()).setting(&k).ok().flatten();
            if let Some((_, path)) = saved.as_deref().and_then(|s| s.split_once('|')) {
                let _ = std::fs::remove_file(path);
            }
            let _ = self.db.lock().unwrap_or_else(|x| x.into_inner()).set_setting(&k, "");
        }
    }

    /// Bytes used by finished and running downloads.
    pub fn bytes(&self) -> u64 {
        fn size(dir: &std::path::Path) -> u64 {
            let Ok(read) = std::fs::read_dir(dir) else { return 0 };
            read.flatten().map(|e| match e.metadata() { Ok(m) if m.is_dir() => size(&e.path()), Ok(m) => m.len(), Err(_) => 0 }).sum()
        }
        size(&self.folder)
    }
}
