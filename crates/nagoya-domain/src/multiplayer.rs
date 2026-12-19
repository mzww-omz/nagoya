//! Multiplayer rooms.
//!
//! Only identity and lifecycle state are modeled here in v0.1.0; room
//! mechanics (slots, teams, win conditions) arrive with the multiplayer
//! milestone. Stable and lazer rooms share this domain identity while their
//! wire representations stay distinct at the gateways (§13).

use crate::ids::{RoomId, UserId};
use crate::ruleset::Ruleset;
use crate::time::Timestamp;

/// The lifecycle state of a multiplayer room.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RoomState {
    /// Waiting for players; not yet started.
    Idle,
    /// A play is in progress.
    Playing,
    /// The room has been closed.
    Closed,
}

/// A multiplayer room.
#[derive(Debug, Clone, PartialEq)]
pub struct MultiplayerRoom {
    pub id: RoomId,
    pub name: String,
    pub host: UserId,
    pub ruleset: Ruleset,
    pub state: RoomState,
    /// Participant user IDs (slot mechanics are a later milestone).
    pub participants: Vec<UserId>,
    pub created_at: Timestamp,
}

impl MultiplayerRoom {
    /// Maximum participants per room (bounded resource consumption).
    pub const MAX_PARTICIPANTS: usize = 16;

    pub fn is_full(&self) -> bool {
        self.participants.len() >= Self::MAX_PARTICIPANTS
    }
}
