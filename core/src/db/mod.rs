//! SQLite storage: watchlist, progress, cache and settings. The UIs never see SQL.

mod cache;
mod history;
mod progress;
mod settings;
mod watchlist;

pub use history::ImportReport;
pub use progress::{is_finished, next_episode, Scope};

use crate::error::{CoreError, ErrorKind, Result};
use rusqlite::Connection;
use std::fmt::Display;
use std::path::Path;
use std::sync::{Arc, Mutex};

/// One connection shared by the app. Lock it briefly and never across an await.
pub type SharedDb = Arc<Mutex<Db>>;

const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS watchlist (
    anime_id   INTEGER PRIMARY KEY,
    summary    TEXT NOT NULL,
    status     TEXT NOT NULL,
    updated_at INTEGER NOT NULL
);
CREATE TABLE IF NOT EXISTS progress (
    anime_id   INTEGER NOT NULL,
    episode    INTEGER NOT NULL,
    position_s REAL NOT NULL,
    duration_s REAL NOT NULL,
    finished   INTEGER NOT NULL,
    watched_at INTEGER NOT NULL,
    PRIMARY KEY (anime_id, episode)
);
CREATE TABLE IF NOT EXISTS cache (
    key        TEXT PRIMARY KEY,
    value      TEXT NOT NULL,
    fetched_at INTEGER NOT NULL
);
CREATE TABLE IF NOT EXISTS settings (
    key   TEXT PRIMARY KEY,
    value TEXT NOT NULL
);
";

pub struct Db {
    conn: Connection,
}

pub(crate) fn storage(e: impl Display) -> CoreError {
    CoreError::new(ErrorKind::Storage, format!("Storage error: {e}"))
}

impl Db {
    /// Opens `kitsu.db` at `path`, creating it if needed.
    pub fn open(path: &Path) -> Result<Self> {
        let conn = Connection::open(path).map_err(storage)?;
        // WAL mode keeps concurrent cache writes and UI reads snappy on both SSDs and mobile flash.
        let _ = conn.execute_batch("PRAGMA journal_mode = WAL; PRAGMA synchronous = NORMAL; PRAGMA busy_timeout = 5000;");
        Self::init(conn)
    }

    pub fn in_memory() -> Result<Self> {
        Self::init(Connection::open_in_memory().map_err(storage)?)
    }

    pub fn shared(self) -> SharedDb {
        Arc::new(Mutex::new(self))
    }

    fn init(conn: Connection) -> Result<Self> {
        conn.execute_batch(SCHEMA).map_err(storage)?;
        Ok(Self { conn })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reopening_a_file_keeps_its_data() {
        let path = std::env::temp_dir().join(format!("kitsu_test_{}.db", std::process::id()));
        let _ = std::fs::remove_file(&path);
        Db::open(&path).unwrap().set_setting("theme", "dark").unwrap();
        let again = Db::open(&path).unwrap();
        assert_eq!(again.setting("theme").unwrap().as_deref(), Some("dark"));
        drop(again);
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn open_fails_with_a_storage_error() {
        let e = Db::open(Path::new("/no/such/folder/kitsu.db")).err().unwrap();
        assert_eq!(e.kind, ErrorKind::Storage);
    }
}
