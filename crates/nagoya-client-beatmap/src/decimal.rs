//! Exact decimal-millisecond → nanosecond conversion.
//!
//! [PROPOSED] Binding client-foundation contract §2: `.osu` decimal
//! millisecond values (e.g. `1234.567`) are parsed EXACTLY into
//! nanoseconds by decimal-string arithmetic — never via a float
//! round-trip — so that gameplay time is deterministic and identical
//! across platforms. Gameplay consumes already-parsed `i64` ns.

/// Number of fractional millisecond digits that map exactly onto whole
/// nanoseconds (1 ms = 1_000_000 ns, so six fractional digits = 1 ns).
const EXACT_FRAC_DIGITS: usize = 6;

/// Parses a decimal millisecond value into nanoseconds using decimal
/// string arithmetic only.
///
/// Grammar (no whitespace, no exponents, ASCII digits only):
///
/// ```text
/// value := ('-' | '+')? (digits ('.' digits?)? | '.' digits)
/// ```
///
/// - Values with at most six fractional digits are converted EXACTLY:
///   `"1234.567"` ms → `Some(1_234_567_000)` ns.
/// - Values with more than six fractional digits are not representable
///   in whole nanoseconds; the magnitude is rounded half up at the
///   nanosecond boundary using integer arithmetic only, which yields
///   half-away-from-zero on the final signed value ([PROPOSED] rounding
///   rule: `"0.0000005"` → `Some(1)`, `"-0.0000005"` → `Some(-1)`).
/// - Returns `None` for malformed or empty input and for values outside
///   the `i64` nanosecond range.
///
/// [PROPOSED] client contracts §2 — shared helper reused by other client
/// crates (gameplay receives already-parsed `i64` ns).
pub fn parse_decimal_ms_to_ns(s: &str) -> Option<i64> {
    let (negative, digits) = match s.as_bytes().first().copied() {
        Some(b'-') => (true, &s[1..]),
        Some(b'+') => (false, &s[1..]),
        Some(_) => (false, s),
        None => return None,
    };
    if digits.is_empty() {
        return None;
    }
    let (int_part, frac_part) = match digits.find('.') {
        Some(i) => (&digits[..i], &digits[i + 1..]),
        None => (digits, ""),
    };
    if !int_part.bytes().all(|b| b.is_ascii_digit())
        || !frac_part.bytes().all(|b| b.is_ascii_digit())
        || (int_part.is_empty() && frac_part.is_empty())
    {
        return None;
    }
    let int_ms: i128 = if int_part.is_empty() {
        0
    } else {
        int_part.parse().ok()?
    };
    let mut magnitude = int_ms.checked_mul(1_000_000)?;
    if !frac_part.is_empty() {
        let frac = frac_part.as_bytes();
        let take = frac.len().min(EXACT_FRAC_DIGITS);
        let mut frac_ns: i128 = 0;
        for &b in &frac[..take] {
            frac_ns = frac_ns * 10 + i128::from(b - b'0');
        }
        for _ in take..EXACT_FRAC_DIGITS {
            frac_ns *= 10;
        }
        magnitude = magnitude.checked_add(frac_ns)?;
        if frac.len() > EXACT_FRAC_DIGITS && frac[EXACT_FRAC_DIGITS] >= b'5' {
            // Round the magnitude half up; applying the sign afterwards
            // yields half-away-from-zero on the final value.
            magnitude = magnitude.checked_add(1)?;
        }
    }
    let value = if negative { -magnitude } else { magnitude };
    if value < i128::from(i64::MIN) || value > i128::from(i64::MAX) {
        return None;
    }
    Some(value as i64)
}

#[cfg(test)]
mod tests {
    use super::parse_decimal_ms_to_ns as p;

    #[test]
    fn exact_values() {
        // Expected values derived by hand from 1 ms = 1_000_000 ns.
        assert_eq!(p("1234.567"), Some(1_234_567_000));
        assert_eq!(p("0"), Some(0));
        assert_eq!(p("1000"), Some(1_000_000_000));
        assert_eq!(p("0.000001"), Some(1));
        assert_eq!(p("1234.567891"), Some(1_234_567_891));
        assert_eq!(p(".5"), Some(500_000));
        assert_eq!(p("5."), Some(5_000_000));
        assert_eq!(p("+5"), Some(5_000_000));
        assert_eq!(p("007"), Some(7_000_000));
        assert_eq!(p("0.1"), Some(100_000));
    }

    #[test]
    fn negative_values() {
        assert_eq!(p("-1234.567"), Some(-1_234_567_000));
        assert_eq!(p("-0.5"), Some(-500_000));
        assert_eq!(p("-0"), Some(0));
        assert_eq!(p("-1000"), Some(-1_000_000_000));
        assert_eq!(p("-0.000001"), Some(-1));
    }

    #[test]
    fn sub_nanosecond_rounding_is_half_away_from_zero() {
        assert_eq!(p("0.0000004"), Some(0));
        assert_eq!(p("0.0000005"), Some(1));
        assert_eq!(p("0.00000049999"), Some(0));
        assert_eq!(p("0.0000005000001"), Some(1));
        assert_eq!(p("-0.0000005"), Some(-1));
        assert_eq!(p("-0.0000004"), Some(0));
        assert_eq!(p("1.0000005"), Some(1_000_001));
        assert_eq!(p("1234.5678915"), Some(1_234_567_892));
        assert_eq!(p("1234.5678914"), Some(1_234_567_891));
    }

    #[test]
    fn range_boundaries() {
        assert_eq!(p("9223372036854.775807"), Some(i64::MAX));
        assert_eq!(p("9223372036854.775808"), None);
        assert_eq!(p("-9223372036854.775808"), Some(i64::MIN));
        assert_eq!(p("-9223372036854.775809"), None);
        assert_eq!(p("99999999999999999999"), None);
        assert_eq!(p("-99999999999999999999"), None);
    }

    #[test]
    fn invalid_input_is_rejected() {
        for bad in [
            "",
            "-",
            "+",
            ".",
            "-.",
            "abc",
            "1.2.3",
            "1,5",
            " 1234",
            "1234 ",
            "1e3",
            "--5",
            "+-5",
            "0x10",
            "１２３",
            "1.5.",
            ".5.5",
        ] {
            assert_eq!(p(bad), None, "input {bad:?} must be rejected");
        }
    }
}
