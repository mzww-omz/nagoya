//! Argon2id password hashing (RustCrypto `argon2` crate).

use argon2::password_hash::rand_core::OsRng;
use argon2::password_hash::{PasswordHash, PasswordHasher as _, PasswordVerifier, SaltString};
use argon2::Argon2;
use thiserror::Error;

/// Hashes and verifies credential strings with Argon2id.
///
/// The hashed input is the credential string exactly as the domain layer
/// defines it for the account's [`CredentialKind`](nagoya_domain::CredentialKind):
/// the raw password for lazer-style accounts, the client MD5 hex digest for
/// stable-style accounts. Nagoya never stores raw passwords or unsalted
/// digests.
#[derive(Debug, Clone, Default)]
pub struct PasswordHasher;

/// Errors from hashing or verification.
#[derive(Debug, Error)]
pub enum PasswordHasherError {
    #[error("password hashing failed: {0}")]
    Hash(String),
    #[error("stored password hash is malformed: {0}")]
    MalformedStoredHash(String),
}

impl PasswordHasher {
    /// Hash a credential string into PHC format (includes algorithm
    /// parameters and a random salt).
    pub fn hash(&self, credential: &str) -> Result<String, PasswordHasherError> {
        let salt = SaltString::generate(&mut OsRng);
        Argon2::default()
            .hash_password(credential.as_bytes(), &salt)
            .map(|h| h.to_string())
            .map_err(|e| PasswordHasherError::Hash(e.to_string()))
    }

    /// Verify a credential string against a stored PHC-format hash.
    ///
    /// Returns `Ok(false)` on mismatch; `Err` only when the stored hash
    /// itself is malformed.
    pub fn verify(&self, credential: &str, stored_phc: &str) -> Result<bool, PasswordHasherError> {
        let parsed = PasswordHash::new(stored_phc)
            .map_err(|e| PasswordHasherError::MalformedStoredHash(e.to_string()))?;
        Ok(Argon2::default()
            .verify_password(credential.as_bytes(), &parsed)
            .is_ok())
    }

    /// True when a string is a well-formed PHC-format hash string.
    ///
    /// Used to validate stored hashes at configuration load time so broken
    /// configurations fail fast instead of at request time.
    pub fn is_well_formed_phc(stored_phc: &str) -> bool {
        PasswordHash::new(stored_phc).is_ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hash_verify_round_trip() {
        let hasher = PasswordHasher;
        let hash = hasher.hash("correct horse battery staple").unwrap();
        assert!(hasher
            .verify("correct horse battery staple", &hash)
            .unwrap());
        assert!(!hasher.verify("wrong", &hash).unwrap());
    }

    #[test]
    fn hashes_are_salted() {
        let hasher = PasswordHasher;
        let a = hasher.hash("same-input").unwrap();
        let b = hasher.hash("same-input").unwrap();
        assert_ne!(a, b);
        assert!(hasher.verify("same-input", &a).unwrap());
        assert!(hasher.verify("same-input", &b).unwrap());
    }

    #[test]
    fn stable_md5_hex_credentials_verify() {
        // MD5("password") — a well-known public test vector, not a real
        // credential.
        let hasher = PasswordHasher;
        let md5_hex = "5f4dcc3b5aa765d61d8327deb882cf99";
        let hash = hasher.hash(md5_hex).unwrap();
        assert!(hasher.verify(md5_hex, &hash).unwrap());
        assert!(!hasher.verify("password", &hash).unwrap());
    }

    #[test]
    fn malformed_stored_hash_is_an_error() {
        let hasher = PasswordHasher;
        assert!(hasher.verify("x", "not-a-phc-string").is_err());
    }
}
