//! A minimal timestamp type keeping the domain crate std-only.

use std::time::{SystemTime, UNIX_EPOCH};

/// Seconds since the Unix epoch.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct Timestamp(pub i64);

impl Timestamp {
    /// The current time.
    pub fn now() -> Self {
        let secs = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs() as i64)
            .unwrap_or(0);
        Self(secs)
    }

    /// Construct from unix seconds.
    pub fn from_unix(secs: i64) -> Self {
        Self(secs)
    }

    pub fn unix(self) -> i64 {
        self.0
    }

    /// `self + seconds`.
    pub fn add_seconds(self, seconds: i64) -> Self {
        Self(self.0.saturating_add(seconds))
    }

    /// The civil (UTC) year of this timestamp.
    ///
    /// std-only civil-from-days conversion (Howard Hinnant's
    /// algorithm, the inverse of the `days_from_civil` used by
    /// [`Timestamp::parse_rfc3339`]); only the year is recovered.
    pub fn year(self) -> i64 {
        let z = self.0.div_euclid(86_400) + 719_468;
        let era = z.div_euclid(146_097);
        let doe = z - era * 146_097;
        let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
        let mut y = yoe + era * 400;
        let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
        let mp = (5 * doy + 2) / 153;
        if mp >= 10 {
            y += 1;
        }
        y
    }
}

impl Timestamp {
    /// Parse an RFC 3339 timestamp ("2026-12-01T00:00:00Z", optionally
    /// with fractional seconds and a numeric offset) into unix seconds.
    ///
    /// Bounded and std-only: fixed-position parsing, no allocation, and
    /// malformed input is rejected rather than guessed. Used for
    /// operator-declared metadata dates (set.json) where adding a date
    /// library dependency is not justified.
    pub fn parse_rfc3339(s: &str) -> Option<Self> {
        let b = s.as_bytes();
        if b.len() < 20 {
            return None;
        }
        let year = parse_digits(&b[0..4])? as i64;
        if b[4] != b'-' {
            return None;
        }
        let month = parse_digits(&b[5..7])? as i64;
        if b[7] != b'-' {
            return None;
        }
        let day = parse_digits(&b[8..10])? as i64;
        if b[10] != b'T' && b[10] != b't' && b[10] != b' ' {
            return None;
        }
        let hour = parse_digits(&b[11..13])? as i64;
        if b[13] != b':' {
            return None;
        }
        let minute = parse_digits(&b[14..16])? as i64;
        if b[16] != b':' {
            return None;
        }
        let second = parse_digits(&b[17..19])? as i64;
        let mut idx = 19;
        if idx < b.len() && b[idx] == b'.' {
            idx += 1;
            let start = idx;
            while idx < b.len() && b[idx].is_ascii_digit() {
                idx += 1;
            }
            if idx == start {
                return None;
            }
        }
        let offset_secs: i64 = if idx < b.len() && (b[idx] == b'Z' || b[idx] == b'z') {
            idx += 1;
            0
        } else if idx + 6 <= b.len() && (b[idx] == b'+' || b[idx] == b'-') {
            let sign: i64 = if b[idx] == b'+' { 1 } else { -1 };
            let oh = parse_digits(&b[idx + 1..idx + 3])? as i64;
            if b[idx + 3] != b':' {
                return None;
            }
            let om = parse_digits(&b[idx + 4..idx + 6])? as i64;
            idx += 6;
            sign * (oh * 3600 + om * 60)
        } else {
            return None;
        };
        if idx != b.len() {
            return None;
        }
        if !(1..=12).contains(&month)
            || !(1..=31).contains(&day)
            || hour > 23
            || minute > 59
            || second > 60
        {
            return None;
        }
        let days = days_from_civil(year, month, day);
        Some(Self::from_unix(
            days * 86_400 + hour * 3600 + minute * 60 + second - offset_secs,
        ))
    }
}

fn parse_digits(b: &[u8]) -> Option<u32> {
    let mut v = 0u32;
    for &c in b {
        if !c.is_ascii_digit() {
            return None;
        }
        v = v.checked_mul(10)?.checked_add((c - b'0') as u32)?;
    }
    Some(v)
}

/// Days since 1970-01-01 for a proleptic Gregorian date
/// (Howard Hinnant's days_from_civil algorithm).
fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn year_recovers_the_civil_year() {
        assert_eq!(Timestamp::from_unix(0).year(), 1970);
        assert_eq!(Timestamp::from_unix(-1).year(), 1969);
        // 2026-12-20T01:15:04Z (round-trips with parse_rfc3339).
        assert_eq!(Timestamp::from_unix(1_797_729_304).year(), 2026);
        // 2000-02-29 (leap day) and 1900-03-01 (non-leap century).
        assert_eq!(Timestamp::from_unix(951_782_400).year(), 2000);
        assert_eq!(Timestamp::from_unix(-2_203_977_600).year(), 1900);
        // Round-trip: parsing then year() agrees with the input year.
        for (text, year) in [
            ("1970-01-01T00:00:00Z", 1970),
            ("2026-12-01T00:00:00Z", 2026),
            ("2000-02-29T12:00:00Z", 2000),
            ("1969-12-31T23:59:59Z", 1969),
        ] {
            assert_eq!(Timestamp::parse_rfc3339(text).unwrap().year(), year);
        }
    }

    #[test]
    fn rfc3339_parses_zulu_and_offsets() {
        assert_eq!(
            Timestamp::parse_rfc3339("1970-01-01T00:00:00Z"),
            Some(Timestamp::from_unix(0))
        );
        assert_eq!(
            Timestamp::parse_rfc3339("2026-12-20T01:15:04Z"),
            Some(Timestamp::from_unix(1_797_729_304))
        );
        assert_eq!(
            Timestamp::parse_rfc3339("2026-12-20T02:15:04+01:00"),
            Some(Timestamp::from_unix(1_797_729_304))
        );
        assert_eq!(
            Timestamp::parse_rfc3339("2026-12-20T01:15:04.500Z"),
            Some(Timestamp::from_unix(1_797_729_304))
        );
    }

    #[test]
    fn rfc3339_rejects_malformed_input() {
        assert_eq!(Timestamp::parse_rfc3339(""), None);
        assert_eq!(Timestamp::parse_rfc3339("2026-12-20"), None);
        assert_eq!(Timestamp::parse_rfc3339("2026-13-20T01:15:04Z"), None);
        assert_eq!(Timestamp::parse_rfc3339("2026-12-20T25:15:04Z"), None);
        assert_eq!(Timestamp::parse_rfc3339("2026-12-20T01:15:04"), None);
        assert_eq!(Timestamp::parse_rfc3339("2026-12-20T01:15:04Zextra"), None);
        assert_eq!(Timestamp::parse_rfc3339("not-a-date-at-all"), None);
    }
}
