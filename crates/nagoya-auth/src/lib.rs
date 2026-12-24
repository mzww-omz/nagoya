//! # nagoya-auth
//!
//! Authentication primitives for Nagoya (ADR-0005):
//!
//! - **Password storage**: Argon2id via the RustCrypto `argon2` crate.
//!   No cryptographic primitives are implemented from scratch.
//! - **Session tokens**: 256-bit cryptographically random bearer tokens
//!   ([`SessionToken`]); only their SHA-256 digests are persisted.
//! - **Rate limiting**: an in-memory, bounded token-bucket limiter
//!   ([`RateLimiter`]) for authentication attempts.
//!
//! Credential *semantics* per client (raw password vs stable client MD5
//! hex) live in `nagoya-domain` ([`CredentialKind`]); this crate hashes and
//! verifies whatever credential string the domain layer hands it.

mod password;
mod rate_limit;
mod token;
mod trusted_proxy;

pub use password::{PasswordHasher, PasswordHasherError};
pub use rate_limit::RateLimiter;
pub use token::{SessionToken, TokenDigest};
pub use trusted_proxy::{TrustedProxies, TrustedProxyConfigError};
