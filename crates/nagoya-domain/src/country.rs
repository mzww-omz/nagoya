//! ISO 3166-1 alpha-2 country codes (v0.9.0).
//!
//! Country selection is **optional and user-controlled**: Nagoya never
//! infers nationality from IP addresses (no mandatory geolocation). The
//! code is validated against the ISO 3166-1 alpha-2 list at the domain
//! boundary; storage and wire representations use the uppercase
//! two-letter form.

use std::fmt;

/// A validated ISO 3166-1 alpha-2 country code (uppercase, e.g. "US").
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct CountryCode([u8; 2]);

impl CountryCode {
    /// All valid ISO 3166-1 alpha-2 codes (uppercase).
    ///
    /// Source: ISO 3166-1 alpha-2 official list. Includes the
    /// exceptionally reserved "XK" (Kosovo) commonly used by osu-web.
    pub const ALL: &'static [&'static str] = &[
        "AD", "AE", "AF", "AG", "AI", "AL", "AM", "AO", "AQ", "AR", "AS", "AT", "AU", "AW",
        "AX", "AZ", "BA", "BB", "BD", "BE", "BF", "BG", "BH", "BI", "BJ", "BL", "BM", "BN",
        "BO", "BQ", "BR", "BS", "BT", "BV", "BW", "BY", "BZ", "CA", "CC", "CD", "CF", "CG",
        "CH", "CI", "CK", "CL", "CM", "CN", "CO", "CR", "CU", "CV", "CW", "CX", "CY", "CZ",
        "DE", "DJ", "DK", "DM", "DO", "DZ", "EC", "EE", "EG", "EH", "ER", "ES", "ET", "FI",
        "FJ", "FK", "FM", "FO", "FR", "GA", "GB", "GD", "GE", "GF", "GG", "GH", "GI", "GL",
        "GM", "GN", "GP", "GQ", "GR", "GS", "GT", "GU", "GW", "GY", "HK", "HM", "HN", "HR",
        "HT", "HU", "ID", "IE", "IL", "IM", "IN", "IO", "IQ", "IR", "IS", "IT", "JE", "JM",
        "JO", "JP", "KE", "KG", "KH", "KI", "KM", "KN", "KP", "KR", "KW", "KY", "KZ", "LA",
        "LB", "LC", "LI", "LK", "LR", "LS", "LT", "LU", "LV", "LY", "MA", "MC", "MD", "ME",
        "MF", "MG", "MH", "MK", "ML", "MM", "MN", "MO", "MP", "MQ", "MR", "MS", "MT", "MU",
        "MV", "MW", "MX", "MY", "MZ", "NA", "NC", "NE", "NF", "NG", "NI", "NL", "NO", "NP",
        "NR", "NU", "NZ", "OM", "PA", "PE", "PF", "PG", "PH", "PK", "PL", "PM", "PN", "PR",
        "PS", "PT", "PW", "PY", "QA", "RE", "RO", "RS", "RU", "RW", "SA", "SB", "SC", "SD",
        "SE", "SG", "SH", "SI", "SJ", "SK", "SL", "SM", "SN", "SO", "SR", "SS", "ST", "SV",
        "SX", "SY", "SZ", "TC", "TD", "TF", "TG", "TH", "TJ", "TK", "TL", "TM", "TN", "TO",
        "TR", "TT", "TV", "TW", "TZ", "UA", "UG", "UM", "US", "UY", "UZ", "VA", "VC", "VE",
        "VG", "VI", "VN", "VU", "WF", "WS", "XK", "YE", "YT", "ZA", "ZM", "ZW",
    ];

    /// Parse and validate a country code. Accepts any case; normalizes
    /// to uppercase. Returns `None` for invalid codes.
    pub fn parse(raw: &str) -> Option<Self> {
        let upper = raw.trim().to_ascii_uppercase();
        if upper.len() != 2 || !upper.bytes().all(|b| b.is_ascii_uppercase()) {
            return None;
        }
        if !Self::ALL.contains(&upper.as_str()) {
            return None;
        }
        let bytes = upper.as_bytes();
        Some(Self([bytes[0], bytes[1]]))
    }

    /// The uppercase two-letter code.
    pub fn as_str(&self) -> &str {
        // Safe: constructed only from validated ASCII uppercase bytes.
        std::str::from_utf8(&self.0).expect("country code is valid ASCII")
    }
}

impl fmt::Display for CountryCode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn valid_codes_parse() {
        assert_eq!(CountryCode::parse("US").unwrap().as_str(), "US");
        assert_eq!(CountryCode::parse("us").unwrap().as_str(), "US");
        assert_eq!(CountryCode::parse(" de ").unwrap().as_str(), "DE");
        assert_eq!(CountryCode::parse("JP").unwrap().as_str(), "JP");
        assert_eq!(CountryCode::parse("XK").unwrap().as_str(), "XK");
    }

    #[test]
    fn invalid_codes_rejected() {
        assert!(CountryCode::parse("").is_none());
        assert!(CountryCode::parse("U").is_none());
        assert!(CountryCode::parse("USA").is_none());
        assert!(CountryCode::parse("XX").is_none());
        assert!(CountryCode::parse("12").is_none());
        assert!(CountryCode::parse("u1").is_none());
    }

    #[test]
    fn all_list_entries_are_valid() {
        for code in CountryCode::ALL {
            assert!(CountryCode::parse(code).is_some(), "{code} must parse");
        }
    }
}
