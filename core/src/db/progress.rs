use super::{storage, Db};
use crate::error::Result;
use crate::model::{ContinueItem, Progress, WatchStatus};
use rusqlite::{params, Row};
use std::collections::HashSet;

/// Which titles a "last watched" row covers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Scope {
    Anime,
    Movies,
    Shows,
}

/// An episode counts as watched once this share of it has played.
const FINISHED_RATIO: f64 = 0.9;

pub fn is_finished(position_s: f64, duration_s: f64) -> bool {
    duration_s > 0.0 && position_s >= duration_s * FINISHED_RATIO
}

/// The episode after `episode`, if the show has one. An unknown total always has a next.
pub fn next_episode(episode: u32, total: Option<u32>) -> Option<u32> {
    match total {
        Some(t) if episode >= t => None,
        _ => Some(episode + 1),
    }
}

pub(super) const COLUMNS: &str = "anime_id, episode, position_s, duration_s, finished, watched_at";

pub(super) fn from_row(r: &Row) -> rusqlite::Result<Progress> {
    Ok(Progress {
        anime_id: r.get(0)?,
        episode: r.get(1)?,
        position_s: r.get(2)?,
        duration_s: r.get(3)?,
        finished: r.get::<_, i64>(4)? != 0,
        watched_at: r.get(5)?,
    })
}

impl Db {
    /// Saves where the user is in an episode. An episode that was finished stays finished.
    pub fn save_progress(&self, anime_id: u32, episode: u32, position_s: f64, duration_s: f64, now: i64) -> Result<Progress> {
        let p = Progress {
            anime_id,
            episode,
            position_s,
            duration_s,
            finished: is_finished(position_s, duration_s),
            watched_at: now,
        };
        self.upsert_progress(&p)?;
        if p.finished {
            self.after_finish(anime_id, now)?;
        }
        Ok(self.episode_progress(anime_id)?.into_iter().find(|x| x.episode == episode).unwrap_or(p))
    }

    /// Where playback should start: the saved position, or 0 for a new or finished episode.
    pub fn resume_position(&self, anime_id: u32, episode: u32) -> Result<f64> {
        let saved = self.episode_progress(anime_id)?.into_iter().find(|p| p.episode == episode);
        Ok(saved.filter(|p| !p.finished).map_or(0.0, |p| p.position_s))
    }

    /// Marks an episode watched without changing its saved position.
    pub fn finish_episode(&self, anime_id: u32, episode: u32, now: i64) -> Result<()> {
        self.conn
            .execute(
                "INSERT INTO progress (anime_id, episode, position_s, duration_s, finished, watched_at)
                 VALUES (?1, ?2, 0, 0, 1, ?3)
                 ON CONFLICT(anime_id, episode) DO UPDATE SET finished = 1, watched_at = excluded.watched_at",
                params![anime_id, episode, now],
            )
            .map_err(storage)?;
        self.after_finish(anime_id, now)
    }

    /// Progress for every episode of one anime, in episode order.
    pub fn episode_progress(&self, anime_id: u32) -> Result<Vec<Progress>> {
        let sql = format!("SELECT {COLUMNS} FROM progress WHERE anime_id = ?1 ORDER BY episode");
        let mut stmt = self.conn.prepare(&sql).map_err(storage)?;
        let rows = stmt.query_map([anime_id], from_row).map_err(storage)?;
        rows.collect::<std::result::Result<_, _>>().map_err(storage)
    }

    /// Puts a title on the Watching list when playback starts, unless the user already has it as Completed,
    /// On hold or Dropped. This is what makes it appear under "Last watched".
    pub fn start_watching(&self, anime: &crate::model::AnimeSummary, now: i64) -> Result<()> {
        match self.watch_entry(anime.id)?.map(|e| e.status) {
            None | Some(WatchStatus::Planned) => self.set_status(anime, WatchStatus::Watching, now),
            Some(_) => Ok(()),
        }
    }

    /// What to resume, newest first, one per title: an unfinished episode, or the next one after a finished episode.
    /// `scope` picks which kind of title: anime, movies or TV shows.
    pub fn continue_list(&self, limit: usize, scope: Scope) -> Result<Vec<ContinueItem>> {
        let sql = "SELECT p.anime_id, p.episode, p.position_s, p.duration_s, p.finished, p.watched_at
                   FROM progress p JOIN watchlist w ON w.anime_id = p.anime_id
                   WHERE w.status = 'watching' ORDER BY p.watched_at DESC, p.episode DESC";
        let mut stmt = self.conn.prepare(sql).map_err(storage)?;
        let rows: Vec<Progress> =
            stmt.query_map([], from_row).map_err(storage)?.collect::<std::result::Result<_, _>>().map_err(storage)?;

        let mut seen = HashSet::new();
        let mut out = Vec::new();
        for p in rows {
            if out.len() >= limit {
                break;
            }
            if (scope == Scope::Anime) == crate::cinema::is_cinema(p.anime_id) || !seen.insert(p.anime_id) {
                continue;
            }
            let Some(entry) = self.watch_entry(p.anime_id)? else { continue };
            let is_movie = entry.anime.format.as_deref() == Some("MOVIE");
            if (scope == Scope::Movies && !is_movie) || (scope == Scope::Shows && is_movie) {
                continue;
            }
            if !p.finished {
                out.push(ContinueItem { anime: entry.anime, episode: p.episode, position_s: p.position_s, duration_s: p.duration_s });
            } else {
                let next = if crate::cinema::is_cinema(p.anime_id) && !is_movie {
                    // Cinema TV episodes are encoded as season * 1000 + episode, so compare watched count instead.
                    entry.anime.episodes.is_none_or(|t| entry.episodes_watched < t).then_some(p.episode + 1)
                } else {
                    next_episode(p.episode, entry.anime.episodes)
                };
                if let Some(next) = next {
                    out.push(ContinueItem { anime: entry.anime, episode: next, position_s: 0.0, duration_s: 0.0 });
                }
            }
        }
        Ok(out)
    }

    /// Writes one record, replacing the old one. `finished` never goes back to false.
    pub(super) fn upsert_progress(&self, p: &Progress) -> Result<()> {
        self.conn
            .execute(
                "INSERT INTO progress (anime_id, episode, position_s, duration_s, finished, watched_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)
                 ON CONFLICT(anime_id, episode) DO UPDATE SET position_s = excluded.position_s,
                 duration_s = excluded.duration_s, finished = MAX(finished, excluded.finished),
                 watched_at = excluded.watched_at",
                params![p.anime_id, p.episode, p.position_s, p.duration_s, p.finished, p.watched_at],
            )
            .map_err(storage)?;
        Ok(())
    }

    /// Planned becomes Watching on the first finished episode; all episodes finished completes the show.
    fn after_finish(&self, anime_id: u32, now: i64) -> Result<()> {
        let Some(mut entry) = self.watch_entry(anime_id)? else { return Ok(()) };
        if entry.status == WatchStatus::Planned {
            self.set_status(&entry.anime, WatchStatus::Watching, now)?;
            entry.status = WatchStatus::Watching;
        }
        let all_done = entry.anime.episodes.is_some_and(|t| t > 0 && entry.episodes_watched >= t);
        if entry.status == WatchStatus::Watching && all_done {
            self.set_status(&entry.anime, WatchStatus::Completed, now)?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::super::watchlist::tests::anime;
    use super::*;

    #[test]
    fn finished_at_ninety_percent() {
        assert!(!is_finished(100.0, 0.0));
        assert!(!is_finished(1200.0, 1440.0));
        assert!(is_finished(1296.0, 1440.0));
    }

    #[test]
    fn next_episode_stops_at_the_last() {
        assert_eq!(next_episode(1, Some(12)), Some(2));
        assert_eq!(next_episode(12, Some(12)), None);
        assert_eq!(next_episode(30, None), Some(31));
    }

    #[test]
    fn saves_and_updates_position() {
        let db = Db::in_memory().unwrap();
        db.save_progress(1, 1, 100.0, 1440.0, 10).unwrap();
        let p = db.save_progress(1, 1, 200.0, 1440.0, 20).unwrap();
        assert_eq!((p.position_s, p.finished, p.watched_at), (200.0, false, 20));
        assert_eq!(db.episode_progress(1).unwrap().len(), 1);
    }

    #[test]
    fn finished_stays_finished_when_rewatching() {
        let db = Db::in_memory().unwrap();
        db.save_progress(1, 1, 1400.0, 1440.0, 10).unwrap();
        let p = db.save_progress(1, 1, 30.0, 1440.0, 20).unwrap();
        assert!(p.finished);
        assert_eq!(p.position_s, 30.0);
    }

    #[test]
    fn finishing_moves_planned_to_watching_then_completed() {
        let db = Db::in_memory().unwrap();
        db.set_status(&anime(1, Some(2)), WatchStatus::Planned, 1).unwrap();
        db.finish_episode(1, 1, 10).unwrap();
        let e = db.watch_entry(1).unwrap().unwrap();
        assert_eq!((e.status, e.episodes_watched), (WatchStatus::Watching, 1));
        db.save_progress(1, 2, 1400.0, 1440.0, 20).unwrap();
        let e = db.watch_entry(1).unwrap().unwrap();
        assert_eq!((e.status, e.episodes_watched), (WatchStatus::Completed, 2));
    }

    #[test]
    fn resume_position_is_zero_for_new_and_finished_episodes() {
        let db = Db::in_memory().unwrap();
        assert_eq!(db.resume_position(1, 1).unwrap(), 0.0);
        db.save_progress(1, 1, 300.0, 1440.0, 10).unwrap();
        assert_eq!(db.resume_position(1, 1).unwrap(), 300.0);
        db.save_progress(1, 1, 1400.0, 1440.0, 20).unwrap();
        assert_eq!(db.resume_position(1, 1).unwrap(), 0.0);
    }

    #[test]
    fn progress_for_an_unlisted_anime_is_kept_without_touching_the_list() {
        let db = Db::in_memory().unwrap();
        db.finish_episode(9, 1, 10).unwrap();
        assert_eq!(db.episode_progress(9).unwrap().len(), 1);
        assert!(db.watch_entry(9).unwrap().is_none());
    }

    #[test]
    fn dropped_shows_stay_dropped() {
        let db = Db::in_memory().unwrap();
        db.set_status(&anime(1, Some(12)), WatchStatus::Dropped, 1).unwrap();
        db.finish_episode(1, 1, 10).unwrap();
        assert_eq!(db.watch_entry(1).unwrap().unwrap().status, WatchStatus::Dropped);
    }

    #[test]
    fn continue_watching_picks_the_latest_watching_show() {
        let db = Db::in_memory().unwrap();
        assert!(db.continue_list(1, Scope::Anime).unwrap().is_empty());
        db.set_status(&anime(1, Some(12)), WatchStatus::Watching, 1).unwrap();
        db.set_status(&anime(2, Some(12)), WatchStatus::Watching, 1).unwrap();
        db.set_status(&anime(3, Some(12)), WatchStatus::Planned, 1).unwrap();
        db.save_progress(1, 1, 100.0, 1440.0, 10).unwrap();
        db.save_progress(2, 4, 300.0, 1440.0, 20).unwrap();
        db.save_progress(3, 1, 300.0, 1440.0, 30).unwrap();
        let c = db.continue_list(1, Scope::Anime).unwrap().remove(0);
        assert_eq!((c.anime.id, c.episode, c.position_s), (2, 4, 300.0));
    }

    #[test]
    fn continue_watching_offers_the_next_episode_after_a_finished_one() {
        let db = Db::in_memory().unwrap();
        db.set_status(&anime(1, Some(12)), WatchStatus::Watching, 1).unwrap();
        db.save_progress(1, 3, 1400.0, 1440.0, 10).unwrap();
        let c = db.continue_list(1, Scope::Anime).unwrap().remove(0);
        assert_eq!((c.episode, c.position_s), (4, 0.0));
    }

    #[test]
    fn continue_list_skips_a_show_with_no_next_episode() {
        let db = Db::in_memory().unwrap();
        db.set_status(&anime(1, Some(12)), WatchStatus::Watching, 1).unwrap();
        db.set_status(&anime(2, Some(12)), WatchStatus::Watching, 1).unwrap();
        db.save_progress(2, 5, 100.0, 1440.0, 10).unwrap();
        // Last episode of show 1, finished but with the show left on Watching.
        db.upsert_progress(&Progress { anime_id: 1, episode: 12, position_s: 1400.0, duration_s: 1440.0, finished: true, watched_at: 20 })
            .unwrap();
        let c = db.continue_list(1, Scope::Anime).unwrap().remove(0);
        assert_eq!((c.anime.id, c.episode), (2, 5));
    }

    #[test]
    fn continue_list_keeps_one_per_title_newest_first_and_splits_cinema() {
        let db = Db::in_memory().unwrap();
        let movie = crate::cinema::BASE + 5;
        let show = crate::cinema::BASE + 6;
        for id in [1, 2, 3] {
            db.start_watching(&anime(id, Some(12)), 1).unwrap();
        }
        db.start_watching(&crate::model::AnimeSummary { format: Some("MOVIE".into()), ..anime(movie, Some(1)) }, 1).unwrap();
        db.start_watching(&crate::model::AnimeSummary { format: Some("TV".into()), ..anime(show, Some(8)) }, 1).unwrap();
        db.save_progress(1, 1, 100.0, 1440.0, 10).unwrap();
        db.save_progress(1, 2, 100.0, 1440.0, 40).unwrap();
        db.save_progress(2, 1, 100.0, 1440.0, 30).unwrap();
        db.save_progress(3, 1, 100.0, 1440.0, 20).unwrap();
        db.save_progress(movie, 1, 100.0, 7200.0, 50).unwrap();
        db.save_progress(show, 1001, 100.0, 2400.0, 60).unwrap();
        let ids: Vec<u32> = db.continue_list(2, Scope::Anime).unwrap().iter().map(|c| c.anime.id).collect();
        assert_eq!(ids, vec![1, 2]);
        let movies: Vec<u32> = db.continue_list(8, Scope::Movies).unwrap().iter().map(|c| c.anime.id).collect();
        assert_eq!(movies, vec![movie]);
        let shows: Vec<u32> = db.continue_list(8, Scope::Shows).unwrap().iter().map(|c| c.anime.id).collect();
        assert_eq!(shows, vec![show]);
    }

    #[test]
    fn continue_watching_advances_cinema_tv_shows() {
        let db = Db::in_memory().unwrap();
        let show = crate::cinema::BASE + 42;
        db.start_watching(&crate::model::AnimeSummary { format: Some("TV".into()), ..anime(show, Some(20)) }, 1).unwrap();
        db.save_progress(show, 1001, 2300.0, 2400.0, 10).unwrap();
        let c = db.continue_list(8, Scope::Shows).unwrap().remove(0);
        assert_eq!((c.anime.id, c.episode, c.position_s), (show, 1002, 0.0));
    }

    #[test]
    fn starting_playback_adds_a_title_but_respects_the_users_choice() {
        let db = Db::in_memory().unwrap();
        db.start_watching(&anime(1, Some(12)), 1).unwrap();
        assert_eq!(db.watch_entry(1).unwrap().unwrap().status, WatchStatus::Watching);
        db.set_status(&anime(2, Some(12)), WatchStatus::Dropped, 1).unwrap();
        db.start_watching(&anime(2, Some(12)), 2).unwrap();
        assert_eq!(db.watch_entry(2).unwrap().unwrap().status, WatchStatus::Dropped);
    }
}
