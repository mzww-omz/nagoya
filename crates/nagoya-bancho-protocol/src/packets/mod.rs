//! Typed packet structures for both directions.

mod client;
mod server;
mod types;

pub use client::{ChangeAction, ClientPacket};
pub use server::{decode_packets, decode_server_packet, encode_packets, ServerPacket};
pub use types::{
    match_team_types, match_teams, match_win_conditions, slot_status, ChannelInfo,
    LoginFailureReason, LoginReply, Message, ScoreFrame, UserPresence, UserStats, WireMatch,
    WireSlot, MATCH_SLOTS,
};
