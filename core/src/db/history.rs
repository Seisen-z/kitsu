//! Export and import of watch history, to move between devices.

use super::progress::{from_row, COLUMNS};
use super::{storage, Db};
use crate::error::{CoreError, ErrorKind, Result};
use crate::model::{AnimeSummary, Progress, WatchStatus};
use serde::{Deserialize, Serialize};
use std::path::Path;

const VERSION: u32 = 1;

#[derive(Serialize, Deserialize)]
struct HistoryFile {
    version: u32,
    watchlist: Vec<HistoryWatch>,
    progress: Vec<Progress>,
}

#[derive(Serialize, Deserialize)]
struct HistoryWatch {
    anime: AnimeSummary,
    status: WatchStatus,
    updated_at: i64,
}

/// How many records an import added or updated.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize)]
pub struct ImportReport {
    pub watchlist: usize,
    pub progress: usize,
}

impl Db {
    pub fn export_json(&self) -> Result<String> {
        let mut watchlist = Vec::new();
        for status in [WatchStatus::Watching, WatchStatus::Planned, WatchStatus::Completed, WatchStatus::Dropped] {
            for e in self.watchlist(status)? {
                watchlist.push(HistoryWatch { anime: e.anime, status: e.status, updated_at: e.updated_at });
            }
        }
        let file = HistoryFile { version: VERSION, watchlist, progress: self.all_progress()? };
        serde_json::to_string_pretty(&file).map_err(storage)
    }

    /// Merges a history file into this database. The newer record wins; finished episodes stay finished.
    pub fn import_json(&self, json: &str) -> Result<ImportReport> {
        let file: HistoryFile = serde_json::from_str(json)
            .map_err(|_| CoreError::new(ErrorKind::Storage, "This is not a Kitsu history file"))?;
        if file.version != VERSION {
            return Err(CoreError::new(ErrorKind::Storage, "This history file is from a different version"));
        }

        let tx = self.conn.unchecked_transaction().map_err(storage)?;
        let mut report = ImportReport::default();
        for w in &file.watchlist {
            let newer = self.watch_entry(w.anime.id)?.is_none_or(|e| w.updated_at > e.updated_at);
            if newer {
                self.upsert_entry(&w.anime, w.status, w.updated_at)?;
                report.watchlist += 1;
            }
        }
        for p in &file.progress {
            let newer = self
                .episode_progress(p.anime_id)?
                .iter()
                .find(|x| x.episode == p.episode)
                .is_none_or(|x| p.watched_at > x.watched_at);
            if newer {
                self.upsert_progress(p)?;
                report.progress += 1;
            }
        }
        tx.commit().map_err(storage)?;
        Ok(report)
    }

    pub fn export_history(&self, path: &Path) -> Result<()> {
        std::fs::write(path, self.export_json()?).map_err(storage)
    }

    pub fn import_history(&self, path: &Path) -> Result<ImportReport> {
        self.import_json(&std::fs::read_to_string(path).map_err(storage)?)
    }

    fn all_progress(&self) -> Result<Vec<Progress>> {
        let sql = format!("SELECT {COLUMNS} FROM progress ORDER BY anime_id, episode");
        let mut stmt = self.conn.prepare(&sql).map_err(storage)?;
        let rows = stmt.query_map([], from_row).map_err(storage)?;
        rows.collect::<std::result::Result<_, _>>().map_err(storage)
    }
}

#[cfg(test)]
mod tests {
    use super::super::watchlist::tests::anime;
    use super::*;

    fn filled() -> Db {
        let db = Db::in_memory().unwrap();
        db.set_status(&anime(1, Some(12)), WatchStatus::Watching, 100).unwrap();
        db.set_status(&anime(2, Some(24)), WatchStatus::Planned, 200).unwrap();
        db.save_progress(1, 1, 1400.0, 1440.0, 150).unwrap();
        db.save_progress(1, 2, 300.0, 1440.0, 160).unwrap();
        db
    }

    #[test]
    fn export_then_import_moves_everything() {
        let from = filled();
        let to = Db::in_memory().unwrap();
        let report = to.import_json(&from.export_json().unwrap()).unwrap();
        assert_eq!(report, ImportReport { watchlist: 2, progress: 2 });
        assert_eq!(to.watch_entry(1).unwrap(), from.watch_entry(1).unwrap());
        assert_eq!(to.episode_progress(1).unwrap(), from.episode_progress(1).unwrap());
    }

    #[test]
    fn importing_twice_changes_nothing_the_second_time() {
        let json = filled().export_json().unwrap();
        let db = Db::in_memory().unwrap();
        db.import_json(&json).unwrap();
        assert_eq!(db.import_json(&json).unwrap(), ImportReport::default());
    }

    #[test]
    fn newer_local_records_win() {
        let json = filled().export_json().unwrap();
        let db = Db::in_memory().unwrap();
        db.set_status(&anime(1, Some(12)), WatchStatus::Dropped, 999).unwrap();
        db.save_progress(1, 2, 700.0, 1440.0, 999).unwrap();
        db.import_json(&json).unwrap();
        assert_eq!(db.watch_entry(1).unwrap().unwrap().status, WatchStatus::Dropped);
        assert_eq!(db.episode_progress(1).unwrap()[1].position_s, 700.0);
    }

    #[test]
    fn newer_imported_records_win_and_keep_finished() {
        let source = Db::in_memory().unwrap();
        source.save_progress(1, 1, 10.0, 1440.0, 500).unwrap();
        let db = Db::in_memory().unwrap();
        db.save_progress(1, 1, 1400.0, 1440.0, 100).unwrap();
        db.import_json(&source.export_json().unwrap()).unwrap();
        let p = &db.episode_progress(1).unwrap()[0];
        assert_eq!((p.position_s, p.finished), (10.0, true));
    }

    #[test]
    fn rejects_bad_files() {
        let db = Db::in_memory().unwrap();
        assert_eq!(db.import_json("hello").unwrap_err().kind, ErrorKind::Storage);
        let wrong = r#"{"version":99,"watchlist":[],"progress":[]}"#;
        assert!(db.import_json(wrong).unwrap_err().message.contains("different version"));
    }

    #[test]
    fn files_round_trip() {
        let path = std::env::temp_dir().join(format!("kitsu_history_{}.json", std::process::id()));
        filled().export_history(&path).unwrap();
        let db = Db::in_memory().unwrap();
        assert_eq!(db.import_history(&path).unwrap().progress, 2);
        let _ = std::fs::remove_file(&path);
        assert_eq!(db.import_history(&path).unwrap_err().kind, ErrorKind::Storage);
    }
}
