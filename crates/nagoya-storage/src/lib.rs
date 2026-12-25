//! # nagoya-storage
//!
//! Storage adapters implementing the `nagoya-core` and `nagoya-social`
//! ports (ADR-0003):
//!
//! - [`MemoryStorage`]: deterministic in-memory adapter used by tests and
//!   by local development without a database. No external requirements.
//! - [`PostgresStorage`] (feature `postgres`): SQLx/PostgreSQL adapter with
//!   versioned migrations from the workspace `migrations/` directory.
//!   Uses runtime-checked queries so the workspace builds without a
//!   compile-time `DATABASE_URL`.

#[cfg(feature = "postgres")]
mod beatmap_cache;
#[cfg(feature = "postgres")]
mod event_detail;
mod media_blobs;
mod memory;
mod multiplayer;
#[cfg(feature = "postgres")]
mod postgres;
#[cfg(feature = "postgres")]
mod postgres_media;
#[cfg(feature = "postgres")]
mod postgres_multiplayer;
#[cfg(feature = "postgres")]
mod postgres_news;
#[cfg(feature = "postgres")]
mod postgres_preferences;
#[cfg(feature = "postgres")]
mod postgres_rank_history;
#[cfg(feature = "postgres")]
mod postgres_social;
mod replay_blobs;
#[cfg(feature = "postgres")]
mod scores;
mod social;
#[cfg(feature = "postgres")]
mod tokens;

pub use media_blobs::{FileMediaBlobStore, MemoryMediaBlobStore};
pub use memory::MemoryStorage;
#[cfg(feature = "postgres")]
pub use postgres::{PostgresStorage, PostgresStorageError};
pub use replay_blobs::{FileReplayBlobStore, MemoryReplayBlobStore};
