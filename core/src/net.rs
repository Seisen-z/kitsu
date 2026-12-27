//! Sending requests over weak Wi-Fi.

/// Sends a request, once more if the first try could not connect at all. A TV on weak Wi-Fi often fails to
/// look up a name or to connect the first time. The server never saw that request, so asking again is safe.
pub(crate) async fn send(req: reqwest::RequestBuilder) -> reqwest::Result<reqwest::Response> {
    let again = req.try_clone();
    match req.send().await {
        Err(e) if e.is_connect() => match again {
            Some(req) => {
                tokio::time::sleep(std::time::Duration::from_millis(400)).await;
                req.send().await
            }
            None => Err(e),
        },
        sent => sent,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    #[tokio::test]
    async fn a_failed_connection_is_tried_again() {
        // Nothing listens at first. The server comes up while the request waits for its second try.
        let addr = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap();
        // Windows takes about two seconds to refuse a connection, so the first try is given less than that.
        let client = reqwest::Client::builder().connect_timeout(std::time::Duration::from_millis(150)).build().unwrap();
        let server = tokio::spawn(async move {
            tokio::time::sleep(std::time::Duration::from_millis(300)).await;
            let l = tokio::net::TcpListener::bind(addr).await.unwrap();
            let (mut s, _) = l.accept().await.unwrap();
            let _ = s.read(&mut [0u8; 1024]).await;
            s.write_all(b"HTTP/1.1 200 OK\r\ncontent-length: 2\r\n\r\nok").await.unwrap();
        });
        let res = send(client.get(format!("http://{addr}/"))).await.unwrap();
        assert_eq!(res.text().await.unwrap(), "ok");
        server.await.unwrap();
    }
}
