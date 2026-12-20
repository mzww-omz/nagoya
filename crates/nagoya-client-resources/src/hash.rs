//! SHA-256 content hashing and deterministic canonical encoding.
//!
//! [PROPOSED] skinning.md §10.1 requires import to "hash **all**
//! resource bytes relevant to rendering so image/audio-only changes
//! cannot reuse a stale cache"; gameplay-engine.md §6.2/§8.4 requires
//! canonical, hashable event logs. All hashing in the client goes
//! through this module so encodings stay consistent.

use sha2::{Digest, Sha256};

/// Computes the SHA-256 digest of `data`.
pub fn sha256(data: &[u8]) -> [u8; 32] {
    let mut hasher = Sha256::new();
    hasher.update(data);
    hasher.finalize().into()
}

/// A deterministic binary encoder for canonical hashes.
///
/// All integers are written little-endian; strings and byte slices are
/// length-prefixed with a `u32` length. No float formatting, no
/// platform endianness, no hash-map iteration order can influence the
/// output, so identical logical inputs produce identical hashes on
/// every host ([PROPOSED] gameplay-engine.md §8.2, §8.4).
#[derive(Debug, Default)]
pub struct HashEncoder {
    hasher: Sha256,
}

impl HashEncoder {
    /// Creates a fresh encoder.
    pub fn new() -> Self {
        Self {
            hasher: Sha256::new(),
        }
    }

    /// Writes a single byte.
    pub fn write_u8(&mut self, v: u8) {
        self.hasher.update([v]);
    }

    /// Writes a `u32` little-endian.
    pub fn write_u32(&mut self, v: u32) {
        self.hasher.update(v.to_le_bytes());
    }

    /// Writes a `u64` little-endian.
    pub fn write_u64(&mut self, v: u64) {
        self.hasher.update(v.to_le_bytes());
    }

    /// Writes an `i64` little-endian.
    pub fn write_i64(&mut self, v: i64) {
        self.hasher.update(v.to_le_bytes());
    }

    /// Writes an `i32` little-endian.
    pub fn write_i32(&mut self, v: i32) {
        self.hasher.update(v.to_le_bytes());
    }

    /// Writes a length-prefixed byte slice.
    pub fn write_bytes(&mut self, b: &[u8]) {
        self.write_u32(b.len() as u32);
        self.hasher.update(b);
    }

    /// Writes a length-prefixed UTF-8 string.
    pub fn write_str(&mut self, s: &str) {
        self.write_bytes(s.as_bytes());
    }

    /// Writes a fixed 32-byte hash.
    pub fn write_hash(&mut self, h: &[u8; 32]) {
        self.hasher.update(h);
    }

    /// Writes a boolean as a single byte (0/1).
    pub fn write_bool(&mut self, v: bool) {
        self.write_u8(v as u8);
    }

    /// Finishes and returns the SHA-256 digest of everything written.
    pub fn finish(self) -> [u8; 32] {
        self.hasher.finalize().into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sha256_known_vector() {
        // FIPS 180-4 example: SHA-256("abc").
        let digest = sha256(b"abc");
        assert_eq!(
            digest,
            [
                0xba, 0x78, 0x16, 0xbf, 0x8f, 0x01, 0xcf, 0xea, 0x41, 0x41, 0x40, 0xde, 0x5d, 0xae,
                0x22, 0x23, 0xb0, 0x03, 0x61, 0xa3, 0x96, 0x17, 0x7a, 0x9c, 0xb4, 0x10, 0xff, 0x61,
                0xf2, 0x00, 0x15, 0xad
            ]
        );
    }

    #[test]
    fn encoder_is_deterministic_and_order_sensitive() {
        let mut a = HashEncoder::new();
        a.write_u32(1);
        a.write_str("x");
        let mut b = HashEncoder::new();
        b.write_u32(1);
        b.write_str("x");
        let hash_a = a.finish();
        let hash_b = b.finish();
        assert_eq!(hash_a, hash_b);

        let mut c = HashEncoder::new();
        c.write_str("x");
        c.write_u32(1);
        assert_ne!(hash_b, c.finish());
    }

    #[test]
    fn encoder_length_prefixes_ambiguous_inputs() {
        // ("ab","c") must differ from ("a","bc").
        let mut a = HashEncoder::new();
        a.write_str("ab");
        a.write_str("c");
        let mut b = HashEncoder::new();
        b.write_str("a");
        b.write_str("bc");
        assert_ne!(a.finish(), b.finish());
    }
}
