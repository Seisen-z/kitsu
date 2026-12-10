//! HTTP `Range` header parsing (single byte ranges only).

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ByteRange {
    /// No usable range: send the whole body.
    Full,
    /// Inclusive byte positions.
    Partial { start: u64, end: u64 },
    /// The range lies outside the body: answer 416.
    Unsatisfiable,
}

pub fn parse(header: Option<&str>, len: u64) -> ByteRange {
    let Some(spec) = header.and_then(|h| h.trim().strip_prefix("bytes=")) else {
        return ByteRange::Full;
    };
    // Players only ask for one range. Several are answered with the whole body.
    if len == 0 || spec.contains(',') {
        return ByteRange::Full;
    }
    let Some((from, to)) = spec.trim().split_once('-') else {
        return ByteRange::Full;
    };
    let (from, to) = (from.trim(), to.trim());

    if from.is_empty() {
        // "-N": the last N bytes.
        return match to.parse::<u64>() {
            Ok(0) => ByteRange::Unsatisfiable,
            Ok(n) => ByteRange::Partial { start: len.saturating_sub(n), end: len - 1 },
            Err(_) => ByteRange::Full,
        };
    }
    let Ok(start) = from.parse::<u64>() else { return ByteRange::Full };
    if start >= len {
        return ByteRange::Unsatisfiable;
    }
    let end = if to.is_empty() {
        len - 1
    } else {
        match to.parse::<u64>() {
            Ok(e) => e.min(len - 1),
            Err(_) => return ByteRange::Full,
        }
    };
    if end < start {
        return ByteRange::Full;
    }
    ByteRange::Partial { start, end }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(start: u64, end: u64) -> ByteRange {
        ByteRange::Partial { start, end }
    }

    #[test]
    fn closed_open_and_suffix_ranges() {
        assert_eq!(parse(Some("bytes=0-99"), 1000), p(0, 99));
        assert_eq!(parse(Some("bytes=500-"), 1000), p(500, 999));
        assert_eq!(parse(Some("bytes=-100"), 1000), p(900, 999));
        assert_eq!(parse(Some("bytes=-5000"), 1000), p(0, 999));
    }

    #[test]
    fn end_is_clamped_to_the_body() {
        assert_eq!(parse(Some("bytes=990-5000"), 1000), p(990, 999));
    }

    #[test]
    fn out_of_range_is_unsatisfiable() {
        assert_eq!(parse(Some("bytes=1000-"), 1000), ByteRange::Unsatisfiable);
        assert_eq!(parse(Some("bytes=-0"), 1000), ByteRange::Unsatisfiable);
    }

    #[test]
    fn unusable_headers_send_everything() {
        assert_eq!(parse(None, 1000), ByteRange::Full);
        assert_eq!(parse(Some("items=0-5"), 1000), ByteRange::Full);
        assert_eq!(parse(Some("bytes=abc"), 1000), ByteRange::Full);
        assert_eq!(parse(Some("bytes=a-b"), 1000), ByteRange::Full);
        assert_eq!(parse(Some("bytes=9-3"), 1000), ByteRange::Full);
        assert_eq!(parse(Some("bytes=0-1,5-6"), 1000), ByteRange::Full);
        assert_eq!(parse(Some("bytes=0-1"), 0), ByteRange::Full);
    }
}
