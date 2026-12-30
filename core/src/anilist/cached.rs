use super::transport::Transport;
use crate::db::SharedDb;
use crate::error::{ErrorKind, Result};
use serde_json::Value;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};
use tokio::sync::Notify;

/// Serves AniList replies from SQLite while they are fresh, deduplicates concurrent identical queries,
/// and falls back to saved data when AniList cannot be reached.
pub struct CachedTransport<T: Transport> {
    inner: T,
    db: SharedDb,
    ttl_s: i64,
    clock: fn() -> i64,
    inflight: Mutex<HashMap<String, Arc<Notify>>>,
}

pub fn unix_now() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64)
}

impl<T: Transport> CachedTransport<T> {
    pub fn new(inner: T, db: SharedDb, ttl_s: i64) -> Self {
        Self { inner, db, ttl_s, clock: unix_now, inflight: Default::default() }
    }

    #[cfg(test)]
    fn with_clock(mut self, clock: fn() -> i64) -> Self {
        self.clock = clock;
        self
    }
}

struct InflightGuard<'a> {
    map: &'a Mutex<HashMap<String, Arc<Notify>>>,
    key: String,
    notify: Arc<Notify>,
}

impl Drop for InflightGuard<'_> {
    fn drop(&mut self) {
        self.map.lock().unwrap_or_else(|e| e.into_inner()).remove(&self.key);
        self.notify.notify_waiters();
    }
}

impl<T: Transport> Transport for CachedTransport<T> {
    async fn query(&self, query: &str, variables: Value) -> Result<Value> {
        let key = format!("{query}\n{variables}");
        let parse = |s: &str| serde_json::from_str::<Value>(s).ok();

        loop {
            let now = (self.clock)();
            let cached = self.db.lock().unwrap_or_else(|e| e.into_inner()).cache_get(&key)?;
            if let Some(c) = &cached {
                if now - c.fetched_at < self.ttl_s {
                    if let Some(v) = parse(&c.value) {
                        return Ok(v);
                    }
                }
            }

            let wait = {
                let mut map = self.inflight.lock().unwrap_or_else(|e| e.into_inner());
                if let Some(existing) = map.get(&key) {
                    Some(existing.clone())
                } else {
                    let n = Arc::new(Notify::new());
                    map.insert(key.clone(), n.clone());
                    None
                }
            };
            if let Some(n) = wait {
                n.notified().await;
                continue;
            }

            let notify = self.inflight.lock().unwrap_or_else(|e| e.into_inner()).get(&key).cloned().unwrap_or_else(|| Arc::new(Notify::new()));
            let _guard = InflightGuard { map: &self.inflight, key: key.clone(), notify };

            return match self.inner.query(query, variables).await {
                Ok(v) => {
                    self.db.lock().unwrap_or_else(|e| e.into_inner()).cache_put(&key, &v.to_string(), now)?;
                    Ok(v)
                }
                // Offline or limited: old data beats an error screen.
                Err(e) if matches!(e.kind, ErrorKind::Network | ErrorKind::RateLimited) => {
                    cached.and_then(|c| parse(&c.value)).ok_or(e)
                }
                Err(e) => Err(e),
            };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::Db;
    use crate::error::CoreError;
    use serde_json::json;
    use std::sync::atomic::{AtomicUsize, Ordering};

    /// Counts calls. Fails with `fail` once `fail_after` calls have been made.
    struct Counting {
        calls: AtomicUsize,
        fail_after: usize,
        fail: ErrorKind,
    }

    impl Transport for Counting {
        async fn query(&self, _q: &str, _v: Value) -> Result<Value> {
            if self.calls.fetch_add(1, Ordering::SeqCst) >= self.fail_after {
                return Err(CoreError::new(self.fail, "down"));
            }
            Ok(json!({ "n": 1 }))
        }
    }

    fn setup(fail_after: usize, fail: ErrorKind) -> CachedTransport<Counting> {
        let inner = Counting { calls: AtomicUsize::new(0), fail_after, fail };
        CachedTransport::new(inner, Db::in_memory().unwrap().shared(), 100)
    }

    fn calls(t: &CachedTransport<Counting>) -> usize {
        t.inner.calls.load(Ordering::SeqCst)
    }

    #[tokio::test]
    async fn fresh_reply_is_served_from_the_cache() {
        let t = setup(usize::MAX, ErrorKind::Network).with_clock(|| 1000);
        t.query("q", json!({})).await.unwrap();
        t.query("q", json!({})).await.unwrap();
        assert_eq!(calls(&t), 1);
        t.query("q", json!({ "other": 1 })).await.unwrap();
        assert_eq!(calls(&t), 2);
    }

    #[tokio::test]
    async fn stale_reply_is_refreshed() {
        let t = setup(usize::MAX, ErrorKind::Network).with_clock(|| 1000);
        t.query("q", json!({})).await.unwrap();
        let t = t.with_clock(|| 1200);
        t.query("q", json!({})).await.unwrap();
        assert_eq!(calls(&t), 2);
    }

    #[tokio::test]
    async fn stale_reply_is_used_when_offline() {
        let t = setup(1, ErrorKind::Network).with_clock(|| 1000);
        t.query("q", json!({})).await.unwrap();
        let t = t.with_clock(|| 5000);
        assert_eq!(t.query("q", json!({})).await.unwrap()["n"], 1);
    }

    #[tokio::test]
    async fn offline_with_nothing_cached_is_an_error() {
        let t = setup(0, ErrorKind::Network).with_clock(|| 1000);
        assert_eq!(t.query("q", json!({})).await.unwrap_err().kind, ErrorKind::Network);
    }

    #[tokio::test]
    async fn not_found_never_falls_back_to_the_cache() {
        let t = setup(1, ErrorKind::NotFound).with_clock(|| 1000);
        t.query("q", json!({})).await.unwrap();
        let t = t.with_clock(|| 5000);
        assert_eq!(t.query("q", json!({})).await.unwrap_err().kind, ErrorKind::NotFound);
    }
}
