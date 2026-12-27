//! Turns a HubCloud share page (`hubcloud.*/drive/<id>`) into a direct video link.
//! The share page names a second page; that page lists the download buttons, one of which is a plain
//! range-capable file URL. Any other link is returned unchanged.

use crate::error::{CoreError, ErrorKind, Result};

const UA: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/124.0.0.0 Safari/537.36";

/// True for HubCloud share pages that need resolving.
pub fn is_share_page(url: &str) -> bool {
    let lower = url.to_ascii_lowercase();
    let Some(rest) = lower.strip_prefix("https://").or_else(|| lower.strip_prefix("http://")) else { return false };
    let (host, path) = rest.split_once('/').unwrap_or((rest, ""));
    host.contains("hubcloud") && path.starts_with("drive/")
}

/// Resolves a HubCloud share page to a direct file URL. Other URLs pass through unchanged.
pub async fn resolve(url: &str) -> Result<String> {
    if !is_share_page(url) {
        return Ok(url.to_string());
    }
    let client = reqwest::Client::builder()
        .user_agent(UA)
        .connect_timeout(std::time::Duration::from_secs(15))
        .timeout(std::time::Duration::from_secs(30))
        .build()
        .map_err(|e| net(format!("Could not start HTTP client: {e}")))?;
    let page = get_text(&client, url, None).await?;
    let next = script_url(&page).ok_or_else(|| net("This HubCloud page has changed, no download step found"))?;
    let buttons = get_text(&client, &next, Some(url)).await?;
    direct_link(&buttons).ok_or_else(|| net("No direct download link on the HubCloud page"))
}

async fn get_text(client: &reqwest::Client, url: &str, referer: Option<&str>) -> Result<String> {
    let mut req = client.get(url);
    if let Some(r) = referer {
        req = req.header(reqwest::header::REFERER, r);
    }
    let res = crate::net::send(req).await.map_err(|e| net(format!("Could not reach HubCloud: {e}")))?;
    if !res.status().is_success() {
        return Err(net(format!("HubCloud answered {}", res.status())));
    }
    res.text().await.map_err(|e| net(format!("Could not read HubCloud: {e}")))
}

/// The `var url = '...'` the share page redirects to.
fn script_url(html: &str) -> Option<String> {
    let at = html.find("var url")?;
    let rest = &html[at..];
    let start = rest.find('\'')? + 1;
    let end = rest[start..].find('\'')?;
    let url = rest[start..start + end].trim();
    url.starts_with("http").then(|| url.replace("&amp;", "&"))
}

/// The first download button that is a plain file: a workers.dev link, or a link that ends in a video extension.
fn direct_link(html: &str) -> Option<String> {
    let mut links = Vec::new();
    let mut rest = html;
    while let Some(at) = rest.find("href=\"") {
        rest = &rest[at + 6..];
        let Some(end) = rest.find('"') else { break };
        let href = rest[..end].trim().replace("&amp;", "&");
        if href.starts_with("http") {
            links.push(href);
        }
        rest = &rest[end..];
    }
    let is_file = |h: &str| {
        let path = h.split('?').next().unwrap_or(h).to_ascii_lowercase();
        path.ends_with(".mkv") || path.ends_with(".mp4") || path.ends_with(".webm")
    };
    links
        .iter()
        .find(|h| h.contains(".workers.dev/") && is_file(h))
        .or_else(|| links.iter().find(|h| is_file(h)))
        .cloned()
}

fn net(message: impl Into<String>) -> CoreError {
    CoreError::new(ErrorKind::Network, message)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spots_share_pages() {
        assert!(is_share_page("https://hubcloud.mov/drive/abc123"));
        assert!(is_share_page("https://hubcloud.fans/drive/abc123"));
        assert!(!is_share_page("https://hubcloud.mov/re/gpdl.php/?id=1"));
        assert!(!is_share_page("https://example.com/drive/abc"));
    }

    #[test]
    fn reads_the_next_page() {
        let html = "<script>var url = 'https://gamerxyt.com/hubcloud.php?host=hubcloud&amp;id=a&token=b';</script>";
        assert_eq!(script_url(html).as_deref(), Some("https://gamerxyt.com/hubcloud.php?host=hubcloud&id=a&token=b"));
        assert_eq!(script_url("<p>nothing</p>"), None);
    }

    #[test]
    fn picks_the_file_button() {
        let html = r#"<a href="https://hubcloud.mov/drive/admin">Login</a>
            <a href="https://workers.x.workers.dev/abc::def/1/Show S01E01 [Hindi + English].mkv" class="btn">Download</a>
            <a href="https://hubcloud.mov/tg/go?id=1">Telegram</a>"#;
        assert_eq!(direct_link(html).as_deref(), Some("https://workers.x.workers.dev/abc::def/1/Show S01E01 [Hindi + English].mkv"));
        assert_eq!(direct_link(r#"<a href="https://example.com/page">x</a>"#), None);
    }
}
