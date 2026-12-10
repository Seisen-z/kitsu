use super::{storage, Db};
use crate::error::{CoreError, ErrorKind, Result};
use crate::model::{AnimeSummary, WatchEntry, WatchStatus};
use rusqlite::{params, OptionalExtension};

const ENTRY_SQL: &str = "SELECT w.summary, w.status, w.updated_at,
    (SELECT COUNT(*) FROM progress p WHERE p.anime_id = w.anime_id AND p.finished = 1)
    FROM watchlist w";

type RawEntry = (String, String, i64, i64);

fn build(raw: RawEntry) -> Result<WatchEntry> {
    let (summary, status, updated_at, watched) = raw;
    Ok(WatchEntry {
        anime: serde_json::from_str(&summary).map_err(storage)?,
        status: WatchStatus::parse(&status)
            .ok_or_else(|| CoreError::new(ErrorKind::Storage, "Unknown status in the database"))?,
        episodes_watched: u32::try_from(watched).unwrap_or(0),
        updated_at,
    })
}

impl Db {
    /// Adds the anime to the list, or changes its status.
    pub fn set_status(&self, anime: &AnimeSummary, status: WatchStatus, now: i64) -> Result<()> {
        self.upsert_entry(anime, status, now)
    }

    /// Removes the anime from the list. Its watch history stays.
    pub fn remove_from_list(&self, anime_id: u32) -> Result<()> {
        self.conn.execute("DELETE FROM watchlist WHERE anime_id = ?1", [anime_id]).map_err(storage)?;
        Ok(())
    }

    pub fn watch_entry(&self, anime_id: u32) -> Result<Option<WatchEntry>> {
        let sql = format!("{ENTRY_SQL} WHERE w.anime_id = ?1");
        let raw = self
            .conn
            .query_row(&sql, [anime_id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))
            .optional()
            .map_err(storage)?;
        raw.map(build).transpose()
    }

    /// Entries with this status, most recently changed first.
    pub fn watchlist(&self, status: WatchStatus) -> Result<Vec<WatchEntry>> {
        let sql = format!("{ENTRY_SQL} WHERE w.status = ?1 ORDER BY w.updated_at DESC, w.anime_id");
        let mut stmt = self.conn.prepare(&sql).map_err(storage)?;
        let raws = stmt
            .query_map([status.as_str()], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))
            .map_err(storage)?
            .collect::<std::result::Result<Vec<RawEntry>, _>>()
            .map_err(storage)?;
        raws.into_iter().map(build).collect()
    }

    pub(super) fn upsert_entry(&self, anime: &AnimeSummary, status: WatchStatus, updated_at: i64) -> Result<()> {
        let summary = serde_json::to_string(anime).map_err(storage)?;
        self.conn
            .execute(
                "INSERT INTO watchlist (anime_id, summary, status, updated_at) VALUES (?1, ?2, ?3, ?4)
                 ON CONFLICT(anime_id) DO UPDATE SET summary = excluded.summary,
                 status = excluded.status, updated_at = excluded.updated_at",
                params![anime.id, summary, status.as_str(), updated_at],
            )
            .map_err(storage)?;
        Ok(())
    }
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;

    pub fn anime(id: u32, episodes: Option<u32>) -> AnimeSummary {
        AnimeSummary { id, title: format!("Anime {id}"), episodes, ..Default::default() }
    }

    #[test]
    fn add_change_and_remove() {
        let db = Db::in_memory().unwrap();
        assert!(db.watch_entry(1).unwrap().is_none());
        db.set_status(&anime(1, Some(12)), WatchStatus::Planned, 100).unwrap();
        db.set_status(&anime(1, Some(12)), WatchStatus::Watching, 200).unwrap();
        let e = db.watch_entry(1).unwrap().unwrap();
        assert_eq!((e.status, e.updated_at, e.episodes_watched), (WatchStatus::Watching, 200, 0));
        db.remove_from_list(1).unwrap();
        assert!(db.watch_entry(1).unwrap().is_none());
    }

    #[test]
    fn lists_by_status_newest_first() {
        let db = Db::in_memory().unwrap();
        db.set_status(&anime(1, None), WatchStatus::Watching, 100).unwrap();
        db.set_status(&anime(2, None), WatchStatus::Watching, 300).unwrap();
        db.set_status(&anime(3, None), WatchStatus::Planned, 200).unwrap();
        let ids: Vec<u32> = db.watchlist(WatchStatus::Watching).unwrap().iter().map(|e| e.anime.id).collect();
        assert_eq!(ids, vec![2, 1]);
        assert_eq!(db.watchlist(WatchStatus::Dropped).unwrap().len(), 0);
    }
}
