use crate::error::{CoreError, ErrorKind, Result};
use serde_json::{json, Value};
use std::time::{Duration, Instant};
use tokio::sync::Mutex;

const ENDPOINT: &str = "https://graphql.anilist.co";
const MAX_RATE_LIMIT_RETRIES: usize = 3;

/// Sends one GraphQL request and returns the `data` object.
/// A trait so tests can run without the network.
#[allow(async_fn_in_trait)]
pub trait Transport {
    async fn query(&self, query: &str, variables: Value) -> Result<Value>;
}

pub struct HttpTransport {
    client: reqwest::Client,
    /// Earliest instant the next request may fire, paced from AniList's rate-limit headers.
    gate: Mutex<Instant>,
}

impl HttpTransport {
    pub fn new() -> Self {
        let client = reqwest::Client::builder()
            .connect_timeout(Duration::from_secs(10))
            .timeout(Duration::from_secs(20))
            .build()
            .expect("http client");
        Self { client, gate: Mutex::new(Instant::now()) }
    }

    async fn wait_turn(&self) {
        let wait = {
            let mut next = self.gate.lock().await;
            let now = Instant::now();
            let d = next.saturating_duration_since(now);
            // Small minimum gap keeps bursts from tripping AniList's 30 req/min limiter.
            let base = if *next > now { *next } else { now };
            *next = base + Duration::from_millis(250);
            d
        };
        if !wait.is_zero() {
            tokio::time::sleep(wait).await;
        }
    }

    async fn backoff(&self, delay: Duration) {
        let mut next = self.gate.lock().await;
        let target = Instant::now() + delay;
        if target > *next {
            *next = target;
        }
    }
}

impl Default for HttpTransport {
    fn default() -> Self {
        Self::new()
    }
}

impl Transport for HttpTransport {
    async fn query(&self, query: &str, variables: Value) -> Result<Value> {
        let payload = json!({ "query": query, "variables": variables });
        for attempt in 0..=MAX_RATE_LIMIT_RETRIES {
            self.wait_turn().await;
            let res = crate::net::send(self.client.post(ENDPOINT).json(&payload))
                .await
                .map_err(|e| CoreError::new(ErrorKind::Network, format!("Could not reach AniList: {e}")))?;

            let status = res.status().as_u16();
            let retry_after = res
                .headers()
                .get("retry-after")
                .and_then(|v| v.to_str().ok())
                .and_then(|s| s.trim().parse::<u64>().ok());
            let remaining = res
                .headers()
                .get("x-ratelimit-remaining")
                .and_then(|v| v.to_str().ok())
                .and_then(|s| s.trim().parse::<u32>().ok());

            if let Some(rem) = remaining {
                if rem <= 5 {
                    self.backoff(Duration::from_millis(1200)).await;
                }
            }

            if status == 429 && attempt < MAX_RATE_LIMIT_RETRIES {
                let wait_secs = retry_after.unwrap_or((attempt as u64 + 1) * 2).clamp(1, 6);
                let delay = Duration::from_secs(wait_secs);
                self.backoff(delay).await;
                tokio::time::sleep(delay).await;
                continue;
            }

            let body: Value = res.json().await.unwrap_or(Value::Null);
            return read_response(status, body);
        }
        Err(CoreError::new(ErrorKind::RateLimited, "AniList rate limit reached. Try again soon"))
    }
}

/// Turns an HTTP status and body into `data` or a `CoreError`.
pub(crate) fn read_response(status: u16, mut body: Value) -> Result<Value> {
    if status == 429 {
        return Err(CoreError::new(ErrorKind::RateLimited, "AniList rate limit reached. Try again soon"));
    }
    if let Some(err) = body.get("errors").and_then(|e| e.get(0)) {
        let message = err.get("message").and_then(Value::as_str).unwrap_or("AniList error");
        let kind = if err.get("status").and_then(Value::as_u64) == Some(404) || status == 404 {
            ErrorKind::NotFound
        } else {
            ErrorKind::Network
        };
        return Err(CoreError::new(kind, message));
    }
    if !(200..300).contains(&status) {
        return Err(CoreError::new(ErrorKind::Network, format!("AniList returned status {status}")));
    }
    match body.get_mut("data") {
        Some(data) if !data.is_null() => Ok(data.take()),
        _ => Err(CoreError::new(ErrorKind::Network, "AniList sent an empty reply")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn returns_data_on_success() {
        let data = read_response(200, json!({ "data": { "a": 1 } })).unwrap();
        assert_eq!(data["a"], 1);
    }

    #[test]
    fn maps_429_to_rate_limited() {
        let e = read_response(429, Value::Null).unwrap_err();
        assert_eq!(e.kind, ErrorKind::RateLimited);
    }

    #[test]
    fn maps_graphql_404_to_not_found() {
        let body = json!({ "errors": [{ "message": "Not Found.", "status": 404 }], "data": { "Media": null } });
        let e = read_response(404, body).unwrap_err();
        assert_eq!(e.kind, ErrorKind::NotFound);
        assert_eq!(e.message, "Not Found.");
    }

    #[test]
    fn other_failures_are_network() {
        assert_eq!(read_response(500, Value::Null).unwrap_err().kind, ErrorKind::Network);
        assert_eq!(read_response(200, json!({ "data": null })).unwrap_err().kind, ErrorKind::Network);
    }
}
