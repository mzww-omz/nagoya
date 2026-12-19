//! Cryptographically secure session tokens.
//!
//! Tokens are 256 random bits, encoded URL-safe base64 without padding
//! (43 characters). Only the SHA-256 digest is ever persisted or logged
//! (ADR-0005); the bearer token itself is shown exactly once, at login.

use rand::rngs::OsRng;
use rand::RngCore;
use sha2::{Digest, Sha256};
use subtle::ConstantTimeEq;

/// The URL-safe base64 alphabet (RFC 4648 §5) without padding.
const B64_ALPHABET: &[u8; 64] =
    b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";

/// A bearer session token. Treat as a secret: never log it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionToken(String);

impl SessionToken {
    /// The number of random bytes in a token.
    pub const ENTROPY_BYTES: usize = 32;

    /// Generate a new cryptographically secure random token.
    pub fn generate() -> Self {
        let mut bytes = [0u8; Self::ENTROPY_BYTES];
        OsRng.fill_bytes(&mut bytes);
        Self(encode_base64url(&bytes))
    }

    /// Parse a token presented by a client.
    ///
    /// Validates the exact shape (43 base64url characters decoding to 32
    /// bytes) so malformed input never reaches storage lookups.
    pub fn parse(raw: &str) -> Option<Self> {
        if raw.len() != 43 {
            return None;
        }
        let bytes = decode_base64url(raw)?;
        if bytes.len() != Self::ENTROPY_BYTES {
            return None;
        }
        Some(Self(raw.to_owned()))
    }

    /// The token string, for transmission to the client exactly once.
    pub fn reveal(&self) -> &str {
        &self.0
    }

    /// The SHA-256 digest persisted server-side.
    pub fn digest(&self) -> TokenDigest {
        TokenDigest::of(self.reveal())
    }
}

/// The SHA-256 digest of a session token — the only form persisted.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct TokenDigest(pub [u8; 32]);

impl TokenDigest {
    /// Digest a raw token string.
    pub fn of(token: &str) -> Self {
        let hash = Sha256::digest(token.as_bytes());
        let mut out = [0u8; 32];
        out.copy_from_slice(&hash);
        Self(out)
    }

    /// Constant-time equality check.
    pub fn ct_eq(&self, other: &Self) -> bool {
        self.0.ct_eq(&other.0).into()
    }

    /// Lowercase hex representation, for storage.
    pub fn to_hex(self) -> String {
        let mut s = String::with_capacity(64);
        for b in self.0 {
            s.push_str(&format!("{b:02x}"));
        }
        s
    }

    /// Parse from lowercase hex storage form.
    pub fn from_hex(s: &str) -> Option<Self> {
        if s.len() != 64 {
            return None;
        }
        let mut out = [0u8; 32];
        for (i, byte) in out.iter_mut().enumerate() {
            *byte = u8::from_str_radix(s.get(i * 2..i * 2 + 2)?, 16).ok()?;
        }
        Some(Self(out))
    }
}

fn encode_base64url(bytes: &[u8]) -> String {
    let mut out = String::with_capacity((bytes.len() + 2) / 3 * 4);
    for chunk in bytes.chunks(3) {
        let b0 = u32::from(chunk[0]);
        let b1 = u32::from(*chunk.get(1).unwrap_or(&0));
        let b2 = u32::from(*chunk.get(2).unwrap_or(&0));
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(B64_ALPHABET[(n >> 18) as usize & 0x3F] as char);
        out.push(B64_ALPHABET[(n >> 12) as usize & 0x3F] as char);
        if chunk.len() > 1 {
            out.push(B64_ALPHABET[(n >> 6) as usize & 0x3F] as char);
        }
        if chunk.len() > 2 {
            out.push(B64_ALPHABET[n as usize & 0x3F] as char);
        }
    }
    out
}

fn decode_base64url(s: &str) -> Option<Vec<u8>> {
    let mut vals = Vec::with_capacity(s.len());
    for b in s.bytes() {
        let v = match b {
            b'A'..=b'Z' => b - b'A',
            b'a'..=b'z' => b - b'a' + 26,
            b'0'..=b'9' => b - b'0' + 52,
            b'-' => 62,
            b'_' => 63,
            _ => return None,
        };
        vals.push(v);
    }
    let mut out = Vec::with_capacity(vals.len() * 3 / 4);
    for chunk in vals.chunks(4) {
        let n = chunk.iter().fold(0u32, |acc, &v| (acc << 6) | u32::from(v));
        // Re-align: a chunk of k base64 chars encodes k*6 bits; emit whole
        // bytes from the top.
        let bits = chunk.len() * 6;
        let aligned = n << (32 - bits.min(32));
        let bytes_to_emit = bits / 8;
        for i in 0..bytes_to_emit {
            out.push((aligned >> (24 - i * 8)) as u8);
        }
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generated_tokens_are_unique_and_well_formed() {
        let a = SessionToken::generate();
        let b = SessionToken::generate();
        assert_ne!(a, b);
        assert_eq!(a.reveal().len(), 43);
        assert!(SessionToken::parse(a.reveal()).is_some());
    }

    #[test]
    fn parse_rejects_malformed_tokens() {
        assert!(SessionToken::parse("").is_none());
        assert!(SessionToken::parse("short").is_none());
        assert!(SessionToken::parse(&"A".repeat(43)).is_some());
        // Invalid base64url character.
        assert!(SessionToken::parse(&"!".repeat(43)).is_none());
        // Wrong decoded length (44 chars would decode to 33 bytes).
        assert!(SessionToken::parse(&"A".repeat(44)).is_none());
    }

    #[test]
    fn digest_is_stable_and_hex_round_trips() {
        let token = SessionToken::generate();
        let digest = token.digest();
        assert_eq!(digest, TokenDigest::of(token.reveal()));
        let hex = digest.to_hex();
        assert_eq!(hex.len(), 64);
        assert_eq!(TokenDigest::from_hex(&hex), Some(digest));
        assert!(digest.ct_eq(&TokenDigest::from_hex(&hex).unwrap()));
    }

    #[test]
    fn base64url_round_trip() {
        for len in 0..64usize {
            let bytes: Vec<u8> = (0..len as u8).collect();
            let encoded = encode_base64url(&bytes);
            assert_eq!(decode_base64url(&encoded).unwrap(), bytes);
        }
    }
}
