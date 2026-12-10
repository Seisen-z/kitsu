//! What the user pastes into the play box.

use crate::error::{CoreError, ErrorKind, Result};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Link {
    Magnet(String),
    Url(String),
}

pub fn parse_link(input: &str) -> Result<Link> {
    let s = input.trim();
    let lower = s.to_ascii_lowercase();
    if lower.starts_with("magnet:?") {
        return if lower.contains("xt=urn:btih:") || lower.contains("xt=urn:btmh:") {
            Ok(Link::Magnet(s.to_string()))
        } else {
            Err(invalid("This source is not valid"))
        };
    }
    let host = lower.strip_prefix("http://").or_else(|| lower.strip_prefix("https://"));
    match host {
        Some(rest) if rest.split(['/', '?', '#']).next().is_some_and(|h| !h.is_empty()) => {
            Ok(Link::Url(s.to_string()))
        }
        _ => Err(invalid("This source is not valid")),
    }
}

fn invalid(message: &str) -> CoreError {
    CoreError::new(ErrorKind::Invalid, message)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_magnets_and_trims() {
        let m = " magnet:?xt=urn:btih:abc123&dn=Show ";
        assert_eq!(parse_link(m).unwrap(), Link::Magnet(m.trim().to_string()));
        assert!(matches!(parse_link("MAGNET:?xt=urn:btih:abc"), Ok(Link::Magnet(_))));
    }

    #[test]
    fn accepts_http_and_https_urls() {
        assert_eq!(parse_link("https://example.com/a.mkv").unwrap(), Link::Url("https://example.com/a.mkv".into()));
        assert!(matches!(parse_link("http://127.0.0.1:8080/x"), Ok(Link::Url(_))));
    }

    #[test]
    fn rejects_everything_else() {
        for bad in ["", "hello", "magnet:?dn=NoHash", "ftp://x/y.mkv", "https://", "https:///path", "file:///c/a.mkv"] {
            assert_eq!(parse_link(bad).unwrap_err().kind, ErrorKind::Invalid, "{bad}");
        }
    }
}
