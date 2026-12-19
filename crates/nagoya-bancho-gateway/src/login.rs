//! Bancho login body parsing.
//!
//! Format verified against bancho.py @ `f10c03a3`
//! `app/api/domains/cho.py` (`parse_login_data`,
//! `parse_osu_version_string`) and `app/constants/regexes.py`
//! (`OSU_VERSION`). Community-verified evidence; see
//! `docs/protocol/login.md` §2.

use thiserror::Error;

/// The osu!stable client release stream.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OsuStream {
    Stable,
    Beta,
    CuttingEdge,
    Dev,
    Tourney,
}

impl OsuStream {
    fn from_str(s: &str) -> Option<Self> {
        match s {
            "stable" | "" => Some(Self::Stable),
            "beta" => Some(Self::Beta),
            "cuttingedge" => Some(Self::CuttingEdge),
            "dev" => Some(Self::Dev),
            "tourney" => Some(Self::Tourney),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Stable => "stable",
            Self::Beta => "beta",
            Self::CuttingEdge => "cuttingedge",
            Self::Dev => "dev",
            Self::Tourney => "tourney",
        }
    }
}

/// A parsed client version string (e.g. `b20240101.1`, `b20200201.2cuttingedge`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OsuClientVersion {
    /// Build date as YYYYMMDD.
    pub date: String,
    /// Optional single-digit revision.
    pub revision: Option<u32>,
    pub stream: OsuStream,
    /// The original string, preserved for session records.
    pub raw: String,
}

impl OsuClientVersion {
    /// Parse a version string matching the reference regex
    /// `^b(\d{8})(?:\.(\d))?(beta|cuttingedge|dev|tourney)?$`.
    pub fn parse(raw: &str) -> Option<Self> {
        let rest = raw.strip_prefix('b')?;
        // Date: exactly 8 digits.
        if rest.len() < 8 || !rest[..8].bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        let date = &rest[..8];
        // Validate it looks like a real calendar date (YYYYMMDD).
        let year: u32 = date[0..4].parse().ok()?;
        let month: u32 = date[4..6].parse().ok()?;
        let day: u32 = date[6..8].parse().ok()?;
        if !(1..=12).contains(&month) || !(1..=31).contains(&day) || year < 2007 {
            return None;
        }
        let mut rest = &rest[8..];

        let mut revision = None;
        if let Some(after_dot) = rest.strip_prefix('.') {
            let digit = after_dot.chars().next()?;
            if !digit.is_ascii_digit() {
                return None;
            }
            revision = Some(digit.to_digit(10)?);
            rest = &after_dot[1..];
        }

        let stream = OsuStream::from_str(rest)?;
        Some(Self {
            date: date.to_owned(),
            revision,
            stream,
            raw: raw.to_owned(),
        })
    }
}

/// A parsed Bancho login request body.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoginBody {
    pub username: String,
    /// The client-side MD5 hex digest of the password (the stable
    /// credential, ADR-0005).
    pub password_md5: String,
    pub client_version: OsuClientVersion,
    pub utc_offset: i64,
    pub display_city: bool,
    pub pm_private: bool,
    /// The five client hash fields (osu path, adapters, adapters md5,
    /// uninstall md5, disk signature md5). Accepted and recorded by the
    /// gateway but not persisted in v0.1.0 (documented limitation,
    /// `docs/security.md`).
    pub client_hashes: ClientHashes,
}

/// The colon-separated client hash block of the login body.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClientHashes {
    pub osu_path_md5: String,
    pub adapters: String,
    pub adapters_md5: String,
    pub uninstall_md5: String,
    pub disk_signature_md5: String,
}

/// Login body parse failures.
#[derive(Debug, Error, PartialEq, Eq)]
pub enum LoginBodyError {
    #[error("login body is not valid UTF-8")]
    InvalidUtf8,
    #[error("login body must contain exactly three newline-separated lines")]
    BadLineStructure,
    #[error("client data line must contain five pipe-separated fields")]
    BadClientData,
    #[error("client hashes must contain five colon-separated fields")]
    BadClientHashes,
    #[error("unparseable client version string: {0}")]
    BadVersion(String),
    #[error("utc_offset is not an integer")]
    BadUtcOffset,
    #[error("username is empty")]
    EmptyUsername,
    #[error("password digest is empty")]
    EmptyPassword,
}

impl LoginBody {
    /// Parse a raw login request body.
    ///
    /// Mirrors `parse_login_data`: `username\npassword_md5\nclient_data\n`
    /// where client_data is `version|utc_offset|display_city|hashes|pm_private`
    /// and hashes is five colon-separated fields with a trailing colon.
    pub fn parse(body: &[u8]) -> Result<Self, LoginBodyError> {
        let text = std::str::from_utf8(body).map_err(|_| LoginBodyError::InvalidUtf8)?;
        let text = text.strip_suffix('\n').unwrap_or(text);
        let text = text.strip_suffix('\r').unwrap_or(text);

        let mut lines = text.splitn(3, '\n');
        let username = lines.next().unwrap_or("");
        let password_md5 = lines.next().ok_or(LoginBodyError::BadLineStructure)?;
        let remainder = lines.next().ok_or(LoginBodyError::BadLineStructure)?;
        // No further newlines may appear inside the client data line.
        if remainder.contains('\n') {
            return Err(LoginBodyError::BadLineStructure);
        }
        if username.is_empty() {
            return Err(LoginBodyError::EmptyUsername);
        }
        if password_md5.is_empty() {
            return Err(LoginBodyError::EmptyPassword);
        }

        let mut fields = remainder.splitn(5, '|');
        let version_raw = fields.next().unwrap_or("");
        let utc_offset_raw = fields.next().ok_or(LoginBodyError::BadClientData)?;
        let display_city_raw = fields.next().ok_or(LoginBodyError::BadClientData)?;
        let hashes_raw = fields.next().ok_or(LoginBodyError::BadClientData)?;
        let pm_private_raw = fields.next().ok_or(LoginBodyError::BadClientData)?;

        let client_version = OsuClientVersion::parse(version_raw)
            .ok_or_else(|| LoginBodyError::BadVersion(version_raw.to_owned()))?;
        let utc_offset = utc_offset_raw
            .parse::<i64>()
            .map_err(|_| LoginBodyError::BadUtcOffset)?;

        // The reference parser strips one trailing colon
        // (`client_hashes[:-1]`); real clients always send one.
        let hashes_trimmed = hashes_raw.strip_suffix(':').unwrap_or(hashes_raw);
        let mut hash_fields = hashes_trimmed.splitn(5, ':');
        let client_hashes = ClientHashes {
            osu_path_md5: hash_fields.next().unwrap_or("").to_owned(),
            adapters: hash_fields
                .next()
                .ok_or(LoginBodyError::BadClientHashes)?
                .to_owned(),
            adapters_md5: hash_fields
                .next()
                .ok_or(LoginBodyError::BadClientHashes)?
                .to_owned(),
            uninstall_md5: hash_fields
                .next()
                .ok_or(LoginBodyError::BadClientHashes)?
                .to_owned(),
            disk_signature_md5: hash_fields
                .next()
                .ok_or(LoginBodyError::BadClientHashes)?
                .to_owned(),
        };

        Ok(Self {
            username: username.to_owned(),
            password_md5: password_md5.to_owned(),
            client_version,
            utc_offset,
            display_city: display_city_raw == "1",
            pm_private: pm_private_raw == "1",
            client_hashes,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_reference_shaped_login_body() {
        // Shape mirrors docs/protocol/login.md §2; contains no real
        // credentials (MD5 of the string "password", a public test vector).
        let body =
            b"alice\n5f4dcc3b5aa765d61d8327deb882cf99\nb20240101.1|0|1|aaa:bbb:ccc:ddd:eee:|0\n";
        let parsed = LoginBody::parse(body).unwrap();
        assert_eq!(parsed.username, "alice");
        assert_eq!(parsed.password_md5, "5f4dcc3b5aa765d61d8327deb882cf99");
        assert_eq!(parsed.client_version.date, "20240101");
        assert_eq!(parsed.client_version.revision, Some(1));
        assert_eq!(parsed.client_version.stream, OsuStream::Stable);
        assert_eq!(parsed.utc_offset, 0);
        assert!(parsed.display_city);
        assert!(!parsed.pm_private);
        assert_eq!(parsed.client_hashes.osu_path_md5, "aaa");
        assert_eq!(parsed.client_hashes.adapters, "bbb");
        assert_eq!(parsed.client_hashes.disk_signature_md5, "eee");
    }

    #[test]
    fn parses_stream_suffixes() {
        let v = OsuClientVersion::parse("b20200201.2cuttingedge").unwrap();
        assert_eq!(v.stream, OsuStream::CuttingEdge);
        assert_eq!(v.revision, Some(2));
        let v = OsuClientVersion::parse("b20240101beta").unwrap();
        assert_eq!(v.stream, OsuStream::Beta);
        assert_eq!(v.revision, None);
        let v = OsuClientVersion::parse("b20240101").unwrap();
        assert_eq!(v.stream, OsuStream::Stable);
    }

    #[test]
    fn rejects_malformed_versions() {
        for bad in [
            "",
            "b2024010",     // 7-digit date
            "b202413d01",   // month 13
            "b20240101.12", // two-digit revision
            "b20240101foo", // unknown stream
            "20240101",     // missing b prefix
            "b20240101.",   // dot without revision
        ] {
            assert!(OsuClientVersion::parse(bad).is_none(), "accepted {bad:?}");
        }
    }

    #[test]
    fn rejects_malformed_bodies() {
        assert_eq!(
            LoginBody::parse(b"\xff\xfe"),
            Err(LoginBodyError::InvalidUtf8)
        );
        assert_eq!(
            LoginBody::parse(b"alice\n"),
            Err(LoginBodyError::BadLineStructure)
        );
        assert_eq!(
            LoginBody::parse(b"\n5f4dcc3b5aa765d61d8327deb882cf99\nb20240101|0|0|a:b:c:d:e:|0"),
            Err(LoginBodyError::EmptyUsername)
        );
        assert_eq!(
            LoginBody::parse(
                b"alice\n5f4dcc3b5aa765d61d8327deb882cf99\nnot-a-version|0|0|a:b:c:d:e:|0"
            ),
            Err(LoginBodyError::BadVersion("not-a-version".to_owned()))
        );
        assert_eq!(
            LoginBody::parse(
                b"alice\n5f4dcc3b5aa765d61d8327deb882cf99\nb20240101|x|0|a:b:c:d:e:|0"
            ),
            Err(LoginBodyError::BadUtcOffset)
        );
        assert_eq!(
            LoginBody::parse(b"alice\n5f4dcc3b5aa765d61d8327deb882cf99\nb20240101|0|0|a:b:c:d|0"),
            Err(LoginBodyError::BadClientHashes)
        );
    }
}
