use super::{storage, Db};
use crate::error::Result;
use rusqlite::{params, OptionalExtension};

pub struct CacheEntry {
    pub value: String,
    /// Unix seconds.
    pub fetched_at: i64,
}

impl Db {
    pub fn cache_get(&self, key: &str) -> Result<Option<CacheEntry>> {
        self.conn
            .query_row("SELECT value, fetched_at FROM cache WHERE key = ?1", [key], |r| {
                Ok(CacheEntry { value: r.get(0)?, fetched_at: r.get(1)? })
            })
            .optional()
            .map_err(storage)
    }

    pub fn cache_put(&self, key: &str, value: &str, now: i64) -> Result<()> {
        self.conn
            .execute(
                "INSERT INTO cache (key, value, fetched_at) VALUES (?1, ?2, ?3)
                 ON CONFLICT(key) DO UPDATE SET value = excluded.value, fetched_at = excluded.fetched_at",
                params![key, value, now],
            )
            .map_err(storage)?;
        Ok(())
    }

    /// Removes cache rows fetched before `cutoff` (unix seconds) so the database stays lean.
    pub fn cache_prune(&self, cutoff: i64) -> Result<usize> {
        self.conn
            .execute("DELETE FROM cache WHERE fetched_at < ?1", params![cutoff])
            .map_err(storage)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn put_then_get_then_replace() {
        let db = Db::in_memory().unwrap();
        assert!(db.cache_get("k").unwrap().is_none());
        db.cache_put("k", "one", 10).unwrap();
        db.cache_put("k", "two", 20).unwrap();
        let e = db.cache_get("k").unwrap().unwrap();
        assert_eq!((e.value.as_str(), e.fetched_at), ("two", 20));
    }
}
