use crate::error::{CoreError, ErrorKind, Result};
use serde_json::{json, Value};

const ENDPOINT: &str = "https://graphql.anilist.co";

/// Sends one GraphQL request and returns the `data` object.
/// A trait so tests can run without the network.
#[allow(async_fn_in_trait)]
pub trait Transport {
    async fn query(&self, query: &str, variables: Value) -> Result<Value>;
}

pub struct HttpTransport {
    client: reqwest::Client,
}

impl HttpTransport {
    pub fn new() -> Self {
        let client = reqwest::Client::builder()
            .connect_timeout(std::time::Duration::from_secs(10))
            .timeout(std::time::Duration::from_secs(20))
            .build()
            .expect("http client");
        Self { client }
    }
}

impl Default for HttpTransport {
    fn default() -> Self {
        Self::new()
    }
}

impl Transport for HttpTransport {
    async fn query(&self, query: &str, variables: Value) -> Result<Value> {
        let res = self
            .client
            .post(ENDPOINT)
            .json(&json!({ "query": query, "variables": variables }))
            .send()
            .await
            .map_err(|e| CoreError::new(ErrorKind::Network, format!("Could not reach AniList: {e}")))?;

        let status = res.status().as_u16();
        let body: Value = res.json().await.unwrap_or(Value::Null);
        read_response(status, body)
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
