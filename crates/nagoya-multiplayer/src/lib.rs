//! # nagoya-multiplayer
//!
//! The transport-independent multiplayer layer of Nagoya (v0.6.0
//! milestone): room creation and discovery, public and private
//! (password-protected) rooms, joining and leaving, host ownership and
//! deterministic host migration, player slots, ready states, beatmap
//! selection, ruleset and match settings, mod selection, match
//! countdown, the match lifecycle, score collection, persisted match
//! results, disconnect/reconnect handling, room cleanup and room chat.
//!
//! Architecture rules (ADR-0001, ADR-0003, ADR-0016):
//!
//! - This crate depends only on `nagoya-domain` (the room/match model)
//!   and `nagoya-core` (the `UserRepository` port and `StorageError`).
//!   It knows nothing about Bancho packets, Lazer API models, HTTP,
//!   SignalR or database technologies.
//! - The [`MultiplayerRepository`] port is declared here, next to the
//!   service that consumes it; adapters live in `nagoya-storage`.
//! - **Authoritative room state is ephemeral**: rooms live in
//!   [`MultiplayerService`] memory (like presence). Durable data —
//!   match results and room chat history — is persisted through the
//!   repository port. This split is explicit and documented in
//!   `docs/protocol/multiplayer.md`.
//! - All permission rules (host-only operations, moderator override,
//!   password checks, phase restrictions) are enforced in
//!   [`MultiplayerService`], once, shared by every gateway. Gateways
//!   only translate protocol traffic to service calls and service
//!   events to wire formats.
//! - Every state transition is an explicit service operation with an
//!   injected [`Timestamp`]; the model contains no wall-clock reads, so
//!   transitions are deterministic and directly testable. The room and
//!   match state machines are documented in `nagoya-domain`'s
//!   `multiplayer` module and `docs/protocol/multiplayer.md`.
//! - [`MultiplayerRouter`] provides bounded per-session delivery queues
//!   with explicit delivery semantics; it holds no locks across network
//!   or database operations.

mod events;
mod events_ops;
mod match_ops;
mod playlist_ops;
mod ports;
mod router;
mod scoring;
mod service;

pub use events::{
    MatchStartedDetail, NewRoomEvent, RoomEvent, RoomEventDetail, RoomEventPage, RoomEventQuery,
    RoomEventType, RoomEvents,
};
pub use playlist_ops::InviteDetails;
pub use ports::{
    InvitePolicy, MultiplayerRepository, NewMatchResult, NewRoomChatMessage, NewRoomScoreAttempt,
    PlaylistHighScore, RoomScoreLink,
};
pub use router::{
    DeliveryReport, MultiplayerEvent, MultiplayerRouter, NotifyHook, MAX_QUEUED_EVENTS,
};
pub use scoring::{RoomLeaderboard, RoomLeaderboardEntry};
pub use service::{
    CleanupReport, JoinOutcome, LeaveOutcome, MultiplayerConfig, MultiplayerError,
    MultiplayerService, RoomFilter,
};
