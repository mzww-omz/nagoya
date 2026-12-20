//! # nagoya-client-resources
//!
//! Resource management foundation for the nagoya! client:
//!
//! - [`hash`]: SHA-256 content hashing and a deterministic
//!   little-endian [`hash::HashEncoder`] used for every canonical hash
//!   in the client (skin packages, playable beatmaps, gameplay event
//!   logs, replays).
//! - [`cache`]: a byte-bounded LRU cache ([PROPOSED] skinning.md §10.3:
//!   caches are byte-bounded and LRU-evicted; stale entries are
//!   unreachable because keys include content hashes).
//! - [`archive`]: a bounded ZIP reader/writer enforcing the import
//!   security requirements of skinning.md §10.1 — path traversal,
//!   absolute paths, symlinks, duplicate/case-colliding names,
//!   compression bombs and oversize entries are rejected *while
//!   parsing*, never trusting archive headers.
//!
//! The ZIP container parsing is implemented in this crate (deflate
//! decompression via `flate2`) rather than delegated to a general ZIP
//! library so that every limit is enforced during the read itself; the
//! `zip` crate is used as a dev-dependency to cross-validate
//! interoperability in tests.
//!
//! Dependency rule: this crate depends only on `std` plus the small
//! pure-Rust crates listed in its Cargo.toml. No async, no unsafe.

pub mod archive;
pub mod cache;
pub mod hash;
