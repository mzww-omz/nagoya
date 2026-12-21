//! Server → client packet structures.
//!
//! Payload layouts verified against bancho.py @ `f10c03a3`
//! `app/packets.py` writer functions. Both encoding (gateway side) and
//! decoding (test-client side) are implemented for every structured
//! packet, so the codec round-trips.

use crate::error::{DecodeError, EncodeError};
use crate::frame::{encode_frame, RawPacket};
use crate::limits::{DecodeLimits, EncodeLimits};
use crate::packet_id::ServerPacketId;
use crate::primitive::{Reader, Writer};

use super::types::{ChannelInfo, LoginReply, Message, ScoreFrame, UserPresence, UserStats, WireMatch};

/// A decoded or to-be-encoded server packet.
#[derive(Debug, Clone, PartialEq)]
pub enum ServerPacket {
    /// 5 — login reply: user ID or negative failure code.
    LoginReply(LoginReply),
    /// 7 — chat message.
    SendMessage(Message),
    /// 8 — keepalive pong.
    Pong,
    /// 11 — user statistics.
    UserStats(UserStats),
    /// 12 — a user logged out (i32 user ID, u8 state).
    UserLogout { user_id: i32, state: u8 },
    /// 19 — client version update notice.
    VersionUpdate,
    /// 24 — notification banner text.
    Notification(String),
    /// 64 — channel join succeeded.
    ChannelJoinSuccess(String),
    /// 65 — channel info.
    ChannelInfo(ChannelInfo),
    /// 66 — kicked from a channel.
    ChannelKick(String),
    /// 67 — channel the client should auto-join.
    ChannelAutoJoin(ChannelInfo),
    /// 71 — bancho privileges.
    Privileges(i32),
    /// 72 — friends list (u16-length-prefixed i32 list).
    FriendsList(Vec<i32>),
    /// 75 — bancho protocol version.
    ProtocolVersion(i32),
    /// 76 — main menu icon; encoded as a single `"<icon_url>|<onclick_url>"`
    /// string per bancho.py `main_menu_icon`.
    MainMenuIcon {
        icon_url: String,
        onclick_url: String,
    },
    /// 83 — user presence.
    UserPresence(UserPresence),
    /// 86 — server restart notice with reconnection delay in ms.
    Restart { ms_until_reconnect: i32 },
    /// 89 — end of channel info block.
    ChannelInfoEnd,
    /// 92 — remaining silence duration in seconds.
    SilenceEnd(i32),
    /// 104 — account is restricted.
    AccountRestricted,
    /// 100 — a PM target has blocked the sender. The payload is
    /// message-shaped with empty sender/text, the target username as
    /// recipient and sender_id 0 (community-verified: bancho.py
    /// `user_dm_blocked`, `app/packets.py`).
    UserDmBlocked(String),
    /// 101 — a PM target is silenced. Same message shape as
    /// [`Self::UserDmBlocked`] (community-verified: bancho.py
    /// `target_silenced`).
    TargetIsSilenced(String),
    // --- multiplayer (v0.6.0; layouts community-verified against
    // bancho.py @ f10c03a3 app/packets.py writers) ---
    /// 26 — match state update (match structure).
    UpdateMatch(WireMatch),
    /// 27 — a new match exists (match structure; sent to lobby
    /// watchers on JOIN_LOBBY and on creation).
    NewMatch(WireMatch),
    /// 28 — a match was disposed (i32 match ID).
    DisposeMatch(i32),
    /// 36 — match join succeeded (match structure).
    MatchJoinSuccess(WireMatch),
    /// 37 — match join failed (empty payload).
    MatchJoinFail,
    /// 45 — all players loaded (enum member only in the reference;
    /// honored as an empty payload).
    AllPlayersLoaded,
    /// 46 — the match started (match structure).
    MatchStart(WireMatch),
    /// 48 — live score update (score frame).
    MatchScoreUpdate(ScoreFrame),
    /// 50 — host transferred to the recipient (empty payload).
    MatchTransferHost,
    /// 53 — all players finished loading (empty payload).
    MatchAllPlayersLoaded,
    /// 57 — a player failed (i32 slot index).
    MatchPlayerFailed(i32),
    /// 58 — the match completed (empty payload).
    MatchComplete,
    /// 61 — skip the intro (empty payload).
    MatchSkip,
    /// 81 — a player skipped (i32 user ID, not slot index).
    MatchPlayerSkipped(i32),
    /// 88 — match invite (message-shaped payload).
    MatchInvite(Message),
    /// 91 — match password changed (osu! string).
    MatchChangePassword(String),
    /// 106 — the match was aborted (empty payload).
    MatchAbort,
    /// A packet ID present in the registry but without an implemented
    /// structure. The raw payload is preserved.
    Unsupported(ServerPacketId, Vec<u8>),
    /// A packet ID not present in the registry. The raw payload is
    /// preserved.
    Unknown(u16, Vec<u8>),
}

impl ServerPacket {
    /// The wire packet ID of this packet.
    pub fn id(&self) -> u16 {
        match self {
            Self::LoginReply(_) => ServerPacketId::UserId.as_u16(),
            Self::SendMessage(_) => ServerPacketId::SendMessage.as_u16(),
            Self::Pong => ServerPacketId::Pong.as_u16(),
            Self::UserStats(_) => ServerPacketId::UserStats.as_u16(),
            Self::UserLogout { .. } => ServerPacketId::UserLogout.as_u16(),
            Self::VersionUpdate => ServerPacketId::VersionUpdate.as_u16(),
            Self::Notification(_) => ServerPacketId::Notification.as_u16(),
            Self::ChannelJoinSuccess(_) => ServerPacketId::ChannelJoinSuccess.as_u16(),
            Self::ChannelInfo(_) => ServerPacketId::ChannelInfo.as_u16(),
            Self::ChannelKick(_) => ServerPacketId::ChannelKick.as_u16(),
            Self::ChannelAutoJoin(_) => ServerPacketId::ChannelAutoJoin.as_u16(),
            Self::Privileges(_) => ServerPacketId::Privileges.as_u16(),
            Self::FriendsList(_) => ServerPacketId::FriendsList.as_u16(),
            Self::ProtocolVersion(_) => ServerPacketId::ProtocolVersion.as_u16(),
            Self::MainMenuIcon { .. } => ServerPacketId::MainMenuIcon.as_u16(),
            Self::UserPresence(_) => ServerPacketId::UserPresence.as_u16(),
            Self::Restart { .. } => ServerPacketId::Restart.as_u16(),
            Self::ChannelInfoEnd => ServerPacketId::ChannelInfoEnd.as_u16(),
            Self::SilenceEnd(_) => ServerPacketId::SilenceEnd.as_u16(),
            Self::AccountRestricted => ServerPacketId::AccountRestricted.as_u16(),
            Self::UserDmBlocked(_) => ServerPacketId::UserDmBlocked.as_u16(),
            Self::TargetIsSilenced(_) => ServerPacketId::TargetIsSilenced.as_u16(),
            Self::UpdateMatch(_) => ServerPacketId::UpdateMatch.as_u16(),
            Self::NewMatch(_) => ServerPacketId::NewMatch.as_u16(),
            Self::DisposeMatch(_) => ServerPacketId::DisposeMatch.as_u16(),
            Self::MatchJoinSuccess(_) => ServerPacketId::MatchJoinSuccess.as_u16(),
            Self::MatchJoinFail => ServerPacketId::MatchJoinFail.as_u16(),
            Self::AllPlayersLoaded => ServerPacketId::AllPlayersLoaded.as_u16(),
            Self::MatchStart(_) => ServerPacketId::MatchStart.as_u16(),
            Self::MatchScoreUpdate(_) => ServerPacketId::MatchScoreUpdate.as_u16(),
            Self::MatchTransferHost => ServerPacketId::MatchTransferHost.as_u16(),
            Self::MatchAllPlayersLoaded => ServerPacketId::MatchAllPlayersLoaded.as_u16(),
            Self::MatchPlayerFailed(_) => ServerPacketId::MatchPlayerFailed.as_u16(),
            Self::MatchComplete => ServerPacketId::MatchComplete.as_u16(),
            Self::MatchSkip => ServerPacketId::MatchSkip.as_u16(),
            Self::MatchPlayerSkipped(_) => ServerPacketId::MatchPlayerSkipped.as_u16(),
            Self::MatchInvite(_) => ServerPacketId::MatchInvite.as_u16(),
            Self::MatchChangePassword(_) => ServerPacketId::MatchChangePassword.as_u16(),
            Self::MatchAbort => ServerPacketId::MatchAbort.as_u16(),
            Self::Unsupported(id, _) => id.as_u16(),
            Self::Unknown(id, _) => *id,
        }
    }

    /// Encode the payload (without frame header) into `w`.
    fn encode_payload(&self, w: &mut Writer) -> Result<(), EncodeError> {
        match self {
            Self::LoginReply(p) => p.encode(w),
            Self::SendMessage(m) => m.encode(w),
            Self::Pong | Self::VersionUpdate | Self::ChannelInfoEnd | Self::AccountRestricted => {
                Ok(())
            }
            Self::UserStats(p) => p.encode(w),
            Self::UserLogout { user_id, state } => {
                w.write_i32(*user_id)?;
                w.write_u8(*state)
            }
            Self::Notification(text) => w.write_string(text),
            Self::ChannelJoinSuccess(name) | Self::ChannelKick(name) => w.write_string(name),
            Self::ChannelInfo(c) | Self::ChannelAutoJoin(c) => c.encode(w),
            Self::Privileges(p) => w.write_i32(*p),
            Self::FriendsList(ids) => w.write_i32_list_i16l(ids),
            Self::ProtocolVersion(v) => w.write_i32(*v),
            Self::MainMenuIcon {
                icon_url,
                onclick_url,
            } => w.write_string(&format!("{icon_url}|{onclick_url}")),
            Self::UserPresence(p) => p.encode(w),
            Self::Restart { ms_until_reconnect } => w.write_i32(*ms_until_reconnect),
            Self::SilenceEnd(secs) => w.write_i32(*secs),
            Self::UserDmBlocked(target) | Self::TargetIsSilenced(target) => Message {
                sender: String::new(),
                text: String::new(),
                recipient: target.clone(),
                sender_id: 0,
            }
            .encode(w),
            Self::UpdateMatch(m)
            | Self::NewMatch(m)
            | Self::MatchJoinSuccess(m)
            | Self::MatchStart(m) => m.encode(w),
            Self::DisposeMatch(id) => w.write_i32(*id),
            Self::MatchJoinFail
            | Self::AllPlayersLoaded
            | Self::MatchTransferHost
            | Self::MatchAllPlayersLoaded
            | Self::MatchComplete
            | Self::MatchSkip
            | Self::MatchAbort => Ok(()),
            Self::MatchScoreUpdate(frame) => frame.encode(w),
            Self::MatchPlayerFailed(slot) | Self::MatchPlayerSkipped(slot) => w.write_i32(*slot),
            Self::MatchInvite(message) => message.encode(w),
            Self::MatchChangePassword(password) => w.write_string(password),
            Self::Unsupported(_, payload) | Self::Unknown(_, payload) => w.write_raw(payload),
        }
    }

    /// Encode this packet as a complete frame (header + payload).
    pub fn encode(&self, limits: &EncodeLimits) -> Result<Vec<u8>, EncodeError> {
        let mut w = Writer::new(*limits);
        self.encode_payload(&mut w)?;
        encode_frame(self.id(), &w.into_inner(), limits)
    }
}

/// Encode a sequence of server packets into a single concatenated buffer,
/// as sent in one Bancho HTTP response body.
pub fn encode_packets(
    packets: &[ServerPacket],
    limits: &EncodeLimits,
) -> Result<Vec<u8>, EncodeError> {
    let mut out = Writer::new(*limits);
    for packet in packets {
        let frame = packet.encode(limits)?;
        out.write_raw(&frame)?;
    }
    Ok(out.into_inner())
}

/// Decode a raw frame into a typed server packet.
///
/// Known packets with malformed payloads yield [`DecodeError`]; known but
/// unimplemented and unknown IDs are returned explicitly.
pub fn decode_server_packet(
    raw: &RawPacket,
    limits: &DecodeLimits,
) -> Result<ServerPacket, DecodeError> {
    let mut r = Reader::new(&raw.payload, limits);
    let packet = match ServerPacketId::from_u16(raw.id) {
        Some(ServerPacketId::UserId) => ServerPacket::LoginReply(LoginReply::decode(&mut r)?),
        Some(ServerPacketId::SendMessage) => ServerPacket::SendMessage(Message::decode(&mut r)?),
        Some(ServerPacketId::Pong) => ServerPacket::Pong,
        Some(ServerPacketId::UserStats) => ServerPacket::UserStats(UserStats::decode(&mut r)?),
        Some(ServerPacketId::UserLogout) => ServerPacket::UserLogout {
            user_id: r.read_i32()?,
            state: r.read_u8()?,
        },
        Some(ServerPacketId::VersionUpdate) => ServerPacket::VersionUpdate,
        Some(ServerPacketId::Notification) => ServerPacket::Notification(r.read_string()?),
        Some(ServerPacketId::ChannelJoinSuccess) => {
            ServerPacket::ChannelJoinSuccess(r.read_string()?)
        }
        Some(ServerPacketId::ChannelInfo) => {
            ServerPacket::ChannelInfo(ChannelInfo::decode(&mut r)?)
        }
        Some(ServerPacketId::ChannelKick) => ServerPacket::ChannelKick(r.read_string()?),
        Some(ServerPacketId::ChannelAutoJoin) => {
            ServerPacket::ChannelAutoJoin(ChannelInfo::decode(&mut r)?)
        }
        Some(ServerPacketId::Privileges) => ServerPacket::Privileges(r.read_i32()?),
        Some(ServerPacketId::FriendsList) => ServerPacket::FriendsList(r.read_i32_list_i16l()?),
        Some(ServerPacketId::ProtocolVersion) => ServerPacket::ProtocolVersion(r.read_i32()?),
        Some(ServerPacketId::MainMenuIcon) => {
            let raw_string = r.read_string()?;
            // bancho.py writes "icon_url|onclick_url"; decode leniently so
            // a missing separator does not fail the whole buffer.
            let (icon_url, onclick_url) = match raw_string.split_once('|') {
                Some((icon, onclick)) => (icon.to_owned(), onclick.to_owned()),
                None => (raw_string, String::new()),
            };
            ServerPacket::MainMenuIcon {
                icon_url,
                onclick_url,
            }
        }
        Some(ServerPacketId::UserPresence) => {
            ServerPacket::UserPresence(UserPresence::decode(&mut r)?)
        }
        Some(ServerPacketId::Restart) => ServerPacket::Restart {
            ms_until_reconnect: r.read_i32()?,
        },
        Some(ServerPacketId::ChannelInfoEnd) => ServerPacket::ChannelInfoEnd,
        Some(ServerPacketId::SilenceEnd) => ServerPacket::SilenceEnd(r.read_i32()?),
        Some(ServerPacketId::AccountRestricted) => ServerPacket::AccountRestricted,
        Some(ServerPacketId::UserDmBlocked) => {
            let message = Message::decode(&mut r)?;
            ServerPacket::UserDmBlocked(message.recipient)
        }
        Some(ServerPacketId::TargetIsSilenced) => {
            let message = Message::decode(&mut r)?;
            ServerPacket::TargetIsSilenced(message.recipient)
        }
        Some(ServerPacketId::UpdateMatch) => {
            ServerPacket::UpdateMatch(WireMatch::decode(&mut r)?)
        }
        Some(ServerPacketId::NewMatch) => ServerPacket::NewMatch(WireMatch::decode(&mut r)?),
        Some(ServerPacketId::DisposeMatch) => ServerPacket::DisposeMatch(r.read_i32()?),
        Some(ServerPacketId::MatchJoinSuccess) => {
            ServerPacket::MatchJoinSuccess(WireMatch::decode(&mut r)?)
        }
        Some(ServerPacketId::MatchJoinFail) => ServerPacket::MatchJoinFail,
        Some(ServerPacketId::AllPlayersLoaded) => ServerPacket::AllPlayersLoaded,
        Some(ServerPacketId::MatchStart) => {
            ServerPacket::MatchStart(WireMatch::decode(&mut r)?)
        }
        Some(ServerPacketId::MatchScoreUpdate) => {
            ServerPacket::MatchScoreUpdate(ScoreFrame::decode(&mut r)?)
        }
        Some(ServerPacketId::MatchTransferHost) => ServerPacket::MatchTransferHost,
        Some(ServerPacketId::MatchAllPlayersLoaded) => ServerPacket::MatchAllPlayersLoaded,
        Some(ServerPacketId::MatchPlayerFailed) => ServerPacket::MatchPlayerFailed(r.read_i32()?),
        Some(ServerPacketId::MatchComplete) => ServerPacket::MatchComplete,
        Some(ServerPacketId::MatchSkip) => ServerPacket::MatchSkip,
        Some(ServerPacketId::MatchPlayerSkipped) => {
            ServerPacket::MatchPlayerSkipped(r.read_i32()?)
        }
        Some(ServerPacketId::MatchInvite) => {
            ServerPacket::MatchInvite(Message::decode(&mut r)?)
        }
        Some(ServerPacketId::MatchChangePassword) => {
            ServerPacket::MatchChangePassword(r.read_string()?)
        }
        Some(ServerPacketId::MatchAbort) => ServerPacket::MatchAbort,
        Some(other) => return Ok(ServerPacket::Unsupported(other, raw.payload.clone())),
        None => return Ok(ServerPacket::Unknown(raw.id, raw.payload.clone())),
    };
    r.finish()?;
    Ok(packet)
}

/// Decode a concatenated buffer of server frames (one Bancho HTTP response
/// body) into typed packets.
pub fn decode_packets(buf: &[u8], limits: &DecodeLimits) -> Result<Vec<ServerPacket>, DecodeError> {
    let raws = crate::frame::decode_frames(buf, limits)?;
    raws.iter()
        .map(|raw| decode_server_packet(raw, limits))
        .collect()
}
