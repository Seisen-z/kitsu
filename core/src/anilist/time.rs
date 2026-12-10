//! Time math for AniList requests, with no date library.

/// A random number for "pick any show".
pub fn random_seed() -> u64 {
    use std::hash::{BuildHasher, Hasher};
    std::collections::hash_map::RandomState::new().build_hasher().finish()
}

/// Requests that depend on "now" use this so repeated calls share one cache entry.
const BUCKET_SECONDS: i64 = 15 * 60;

pub fn bucket(now: i64) -> i64 {
    now - now.rem_euclid(BUCKET_SECONDS)
}

/// Year and month (1 to 12) of a unix time, in UTC.
fn year_month(now: i64) -> (i64, i64) {
    // Days since 1970-01-01 to a civil date (Howard Hinnant's algorithm).
    let z = now.div_euclid(86_400) + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    (year, month)
}

/// AniList season name and year: Jan to Mar WINTER, Apr to Jun SPRING, Jul to Sep SUMMER, Oct to Dec FALL.
pub fn season_of(now: i64) -> (&'static str, i64) {
    let (year, month) = year_month(now);
    let season = match month {
        1..=3 => "WINTER",
        4..=6 => "SPRING",
        7..=9 => "SUMMER",
        _ => "FALL",
    };
    (season, year)
}

/// "Fall 2026".
pub fn season_label(season: &str, year: i64) -> String {
    let mut name = season.to_ascii_lowercase();
    name[..1].make_ascii_uppercase();
    format!("{name} {year}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn buckets_round_down_to_fifteen_minutes() {
        assert_eq!(bucket(899), 0);
        assert_eq!(bucket(1_000), 900);
        assert_eq!(bucket(1_800), 1_800);
        assert_eq!(bucket(1_800 + 899), 1_800);
        assert_eq!(bucket(1_800 + 900), 2_700);
    }

    #[test]
    fn seasons_follow_the_calendar() {
        // 2026-12-10 00:00 UTC, 2027-01-01, 2026-04-01, 2026-09-30, 1970-01-01.
        assert_eq!(season_of(1_796_860_800), ("FALL", 2026));
        assert_eq!(season_of(1_798_761_600), ("WINTER", 2027));
        assert_eq!(season_of(1_775_001_600), ("SPRING", 2026));
        assert_eq!(season_of(1_790_726_400), ("SUMMER", 2026));
        assert_eq!(season_of(0), ("WINTER", 1970));
    }

    #[test]
    fn labels_are_capitalised() {
        assert_eq!(season_label("FALL", 2026), "Fall 2026");
    }
}
