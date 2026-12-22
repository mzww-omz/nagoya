//! Stable Bancho multiplayer translation (v0.6.0): wire packets ↔ the
//! shared `nagoya-multiplayer::MultiplayerService`.
//!
//! All packet layouts and handler semantics are **community-verified**
//! against bancho.py @ `f10c03a3` (`app/packets.py` `write_match` /
//! `read_match` / `SCOREFRAME_FMT` / `match_invite`,
//! `app/api/domains/cho.py` match and lobby handlers,
//! `app/objects/match.py` `SlotStatus`/`MatchTeams`/
//! `MatchWinConditions`/`MatchTeamTypes`/`embed`/`url`,
//! `app/objects/player.py` `join_match`/`leave_match`). The osu!stable
//! client and official server are closed-source; nothing here is
//! officially verified.
//!
//! Documented deviations and mappings (docs/protocol/multiplayer.md,
//! ADR-0016):
//! - Nagoya's match countdown has no stable wire equivalent; the
//!   gateway begins play immediately when the host sends MATCH_START
//!   (bancho.py also starts immediately).
//! - `map_name`/`map_md5` are empty and `seed` is 0: Nagoya rooms
//!   store the beatmap ID only.
//! - Match IDs are truncated to the wire u16.
//! - Live score frames are raw-forwarded per sender (bancho.py
//!   behavior) via a bounded gateway-side relay queue keyed by
//!   (room, user) with per-session cursors, so each queued score
//!   event forwards the frame that produced it; the domain score
//!   remains authoritative. The domain accuracy is computed from the
//!   frame's judgement counts with the classic stable formula
//!   (geki/katu ignored — documented approximation; bancho.py
//!   performs no score validation at all).
//! - Failed/skipped slots keep the `playing` status byte (bancho.py
//!   does not change slot status on fail/skip).
//! - Lobby listings show full slot data for public rooms (bancho.py
//!   behavior) with the password hidden; private rooms are listed only
//!   to participants.
//! - Tournament packets (93/108/109) and spectator packets remain
//!   unsupported.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use nagoya_bancho_protocol::packets::{
    match_team_types, match_teams, match_win_conditions, slot_status, ClientPacket, Message,
    ScoreFrame, ServerPacket, WireMatch, WireSlot, MATCH_SLOTS,
};
use nagoya_domain::{
    ModConfiguration, MultiplayerRoom, PlayerSession, Readiness, RoomId, SlotState, Team, TeamMode,
    Timestamp, UserId, WinCondition,
};
use nagoya_multiplayer::{MultiplayerError, MultiplayerEvent, MultiplayerService};

use crate::handler::BanchoGatewayState;

/// The stable wire name of the match chat channel (bancho.py
/// `app/objects/channel.py`: internal `#multi_<id>` is presented to
/// clients as `#multiplayer`).
pub const MATCH_CHAT_CHANNEL: &str = "#multiplayer";

/// Bounded relay of raw score frames, used to raw-forward live score
/// updates like the reference implementation.
///
/// Frames are queued per (room, scorer) in submission order — one
/// entry per *accepted* score submission, so queue index i corresponds
/// to the i-th `ScoreUpdated` event for that scorer. Each draining
/// session keeps its own cursor, so every queued event forwards the
/// frame that produced it. (Previously the cache held only the latest
/// frame per (room, user), so a burst of frames arriving in one poll
/// was forwarded as duplicates of the last frame.)
#[derive(Debug, Default)]
pub struct ScoreFrameCache {
    inner: Mutex<ScoreFrameCacheInner>,
}

#[derive(Debug, Default)]
struct ScoreFrameCacheInner {
    /// (room, scorer) -> frames of accepted submissions, in order.
    queues: HashMap<(u64, i32), Vec<ScoreFrame>>,
    /// (session, room, scorer) -> index of the next event's frame.
    cursors: HashMap<(nagoya_domain::SessionId, u64, i32), usize>,
}

/// Maximum frames queued per (room, scorer) before the queue is
/// dropped (the relay is a performance aid, never authoritative).
const MAX_QUEUED_FRAMES: usize = 256;

impl ScoreFrameCache {
    pub fn new() -> Self {
        Self::default()
    }

    /// Queue the raw frame of an accepted score submission.
    pub fn push(&self, room_id: RoomId, user_id: UserId, frame: ScoreFrame) {
        let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        let key = (room_id.0, user_id.get());
        let full = inner
            .queues
            .get(&key)
            .is_some_and(|queue| queue.len() >= MAX_QUEUED_FRAMES);
        if full {
            // Bounded: drop the queue and its cursors rather than
            // grow without bound.
            inner.queues.remove(&key);
            inner
                .cursors
                .retain(|(_, rid, uid), _| *rid != key.0 || *uid != key.1);
        }
        inner.queues.entry(key).or_default().push(frame);
    }

    /// The frame produced by this session's next untranslated
    /// `ScoreUpdated` event for the scorer, advancing the per-session
    /// cursor. The cursor advances even when no frame is available
    /// (evicted or not yet queued), so later events stay aligned with
    /// their frames — a missed forward, never a misassociation.
    pub fn next_for(
        &self,
        session_id: nagoya_domain::SessionId,
        room_id: RoomId,
        user_id: UserId,
    ) -> Option<ScoreFrame> {
        let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        let cursor = inner
            .cursors
            .entry((session_id, room_id.0, user_id.get()))
            .or_default();
        let index = *cursor;
        *cursor += 1;
        inner
            .queues
            .get(&(room_id.0, user_id.get()))
            .and_then(|queue| queue.get(index))
            .copied()
    }

    /// Drop the queue and cursors of a scorer (they left the room).
    pub fn remove(&self, room_id: RoomId, user_id: UserId) {
        let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        inner.queues.remove(&(room_id.0, user_id.get()));
        inner
            .cursors
            .retain(|(_, rid, uid), _| *rid != room_id.0 || *uid != user_id.get());
    }

    /// Drop all queues and cursors of a room (it closed).
    pub fn remove_room(&self, room_id: RoomId) {
        let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        inner.queues.retain(|(rid, _), _| *rid != room_id.0);
        inner.cursors.retain(|(_, rid, _), _| *rid != room_id.0);
    }

    /// Drop a session's cursors (it logged out or was pruned).
    pub fn remove_session(&self, session_id: nagoya_domain::SessionId) {
        let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        inner.cursors.retain(|(sid, _, _), _| *sid != session_id);
    }
}

/// Translate common lazer mod acronyms to stable legacy bits for the
/// wire. Unknown acronyms map to 0 (documented; stable clients create
/// rooms with stable bitmasks natively).
pub fn mods_to_stable_bits(mods: &ModConfiguration) -> u32 {
    match mods {
        ModConfiguration::Stable { legacy_bits } => *legacy_bits,
        ModConfiguration::Lazer { acronyms } => {
            let mut bits = 0u32;
            for acronym in acronyms {
                bits |= match acronym.as_str() {
                    "NF" => nagoya_domain::legacy_bits::NOFAIL,
                    "EZ" => nagoya_domain::legacy_bits::EASY,
                    "HD" => nagoya_domain::legacy_bits::HIDDEN,
                    "HR" => nagoya_domain::legacy_bits::HARDROCK,
                    "SD" => nagoya_domain::legacy_bits::SUDDENDEATH,
                    "DT" => nagoya_domain::legacy_bits::DOUBLETIME,
                    "RX" => nagoya_domain::legacy_bits::RELAX,
                    "HT" => nagoya_domain::legacy_bits::HALFTIME,
                    "NC" => nagoya_domain::legacy_bits::NIGHTCORE,
                    "FL" => nagoya_domain::legacy_bits::FLASHLIGHT,
                    "SO" => nagoya_domain::legacy_bits::SPUNOUT,
                    "AP" => nagoya_domain::legacy_bits::AUTOPILOT,
                    "PF" => nagoya_domain::legacy_bits::PERFECT,
                    "FI" => nagoya_domain::legacy_bits::FADEIN,
                    "RD" => nagoya_domain::legacy_bits::RANDOM,
                    "MR" => nagoya_domain::legacy_bits::MIRROR,
                    "V2" => nagoya_domain::legacy_bits::SCOREV2,
                    _ => 0,
                };
            }
            bits
        }
    }
}

fn team_to_wire(team: Team) -> u8 {
    match team {
        Team::Neutral => match_teams::NEUTRAL,
        Team::Blue => match_teams::BLUE,
        Team::Red => match_teams::RED,
    }
}

fn win_condition_to_wire(condition: WinCondition) -> u8 {
    match condition {
        WinCondition::Score => match_win_conditions::SCORE,
        WinCondition::Accuracy => match_win_conditions::ACCURACY,
        WinCondition::Combo => match_win_conditions::COMBO,
        WinCondition::ScoreV2 => match_win_conditions::SCOREV2,
    }
}

fn readiness_to_wire_status(readiness: Readiness) -> u8 {
    match readiness {
        Readiness::NotReady => slot_status::NOT_READY,
        Readiness::Ready => slot_status::READY,
        Readiness::Playing => slot_status::PLAYING,
        // bancho.py leaves the status unchanged on fail/skip; the slot
        // stays `playing` until the match completes.
        Readiness::Failed | Readiness::Skipped => slot_status::PLAYING,
        Readiness::Finished => slot_status::COMPLETE,
        Readiness::NoMap => slot_status::NO_MAP,
    }
}

/// Translate a domain room into the stable wire match structure.
/// `send_password` controls whether the real password is written
/// (match members) or the hidden marker (lobby watchers) — bancho.py
/// `write_match(m, send_pw)`.
pub fn wire_match_from_room(room: &MultiplayerRoom, send_password: bool) -> WireMatch {
    let mut slots = [WireSlot::EMPTY; MATCH_SLOTS];
    for (index, slot) in room.slots.iter().enumerate() {
        // Defensive: the domain guarantees MAX_SLOTS entries, but never
        // index past the wire array on a malformed room.
        let Some(wire_slot) = slots.get_mut(index) else {
            break;
        };
        *wire_slot = match slot {
            SlotState::Open => WireSlot::EMPTY,
            SlotState::Locked => WireSlot {
                status: slot_status::LOCKED,
                ..WireSlot::EMPTY
            },
            SlotState::Occupied(player) => WireSlot {
                status: readiness_to_wire_status(player.readiness),
                team: team_to_wire(player.team),
                player_id: player.user_id.get(),
                mods: mods_to_stable_bits(&player.mods),
            },
        };
    }
    WireMatch {
        match_id: room.id.0 as u16,
        in_progress: room.phase == nagoya_domain::MatchPhase::Playing,
        mods: mods_to_stable_bits(&room.settings.required_mods),
        name: room.settings.name.clone(),
        password: room.settings.password.clone(),
        hide_password: !send_password,
        // Nagoya rooms store the beatmap ID only (documented).
        map_name: String::new(),
        map_id: room
            .settings
            .beatmap_id
            .map(|id| id.get() as i32)
            .unwrap_or(-1),
        map_md5: String::new(),
        slots,
        host_user_id: room.host.get(),
        mode: room.settings.ruleset.stable_mode_byte(),
        win_condition: win_condition_to_wire(room.settings.win_condition),
        team_type: match room.settings.team_mode {
            TeamMode::HeadToHead => match_team_types::HEAD_TO_HEAD,
            TeamMode::TeamVsTeam => match_team_types::TEAM_VS,
        },
        freemods: room.settings.freemod,
        seed: 0,
    }
}

/// Map a service error to a client-visible notification text.
fn error_notification(err: &MultiplayerError) -> Option<String> {
    match err {
        MultiplayerError::WrongPassword => Some("Incorrect match password.".to_owned()),
        MultiplayerError::RoomFull => Some("The match is full.".to_owned()),
        MultiplayerError::AlreadyInRoom(_) => Some("You are already in a match.".to_owned()),
        MultiplayerError::NotHost => Some("Only the host can do that.".to_owned()),
        MultiplayerError::PlayersNotReady => Some("Not all players are ready.".to_owned()),
        MultiplayerError::NoBeatmapSelected => Some("No beatmap selected.".to_owned()),
        _ => None,
    }
}

/// Compute the domain accuracy from a stable score frame's judgement
/// counts using the classic stable formula
/// `(50·n50 + 100·n100 + 300·n300) / (300·total)` (geki/katu ignored —
/// documented approximation; the stable frame carries no accuracy
/// field and bancho.py performs no validation).
fn accuracy_from_frame(frame: &ScoreFrame) -> f64 {
    let gained = 50.0 * f64::from(frame.num50)
        + 100.0 * f64::from(frame.num100)
        + 300.0 * f64::from(frame.num300);
    let total = 300.0 * f64::from(frame.num50)
        + 300.0 * f64::from(frame.num100)
        + 300.0 * f64::from(frame.num300)
        + 300.0 * f64::from(frame.num_miss);
    if total <= 0.0 {
        1.0
    } else {
        (gained / total).clamp(0.0, 1.0)
    }
}

/// Handle one multiplayer client packet. Returns true when the packet
/// was a multiplayer packet (handled, or rejected with a
/// notification/failure packet).
pub async fn handle_packet(
    state: &BanchoGatewayState,
    session: &PlayerSession,
    packet: &ClientPacket,
    responses: &mut Vec<ServerPacket>,
) -> bool {
    let Some(multiplayer) = &state.multiplayer else {
        return false;
    };
    let user_id = session.user_id;
    let now = Timestamp::now();
    match packet {
        ClientPacket::JoinLobby => {
            multiplayer.router().watch_lobby(session.id, user_id);
            // NEW_MATCH for every discoverable room (bancho.py
            // `LobbyJoin.handle`), passwords hidden from the lobby.
            if let Ok(rooms) = multiplayer
                .list_rooms(user_id, &nagoya_multiplayer::RoomFilter::default())
                .await
            {
                for snapshot in rooms {
                    if let Ok(room) = multiplayer.get_room_view(user_id, snapshot.id).await {
                        responses.push(ServerPacket::NewMatch(wire_match_from_room(&room, false)));
                    }
                }
            }
            true
        }
        ClientPacket::PartLobby => {
            multiplayer.router().unwatch_lobby(session.id);
            true
        }
        ClientPacket::CreateMatch(wire) => {
            let settings = settings_from_wire(wire);
            match multiplayer.create_room(user_id, settings, now).await {
                Ok(room) => {
                    // The creator occupies slot 0 (service behavior);
                    // bancho.py `Player.join_match` sends join success
                    // then the state update.
                    responses.push(ServerPacket::MatchJoinSuccess(wire_match_from_room(
                        &room, true,
                    )));
                    responses.push(ServerPacket::UpdateMatch(wire_match_from_room(&room, true)));
                }
                Err(err) => {
                    if let Some(text) = error_notification(&err) {
                        responses.push(ServerPacket::Notification(text));
                    }
                }
            }
            true
        }
        ClientPacket::JoinMatch { match_id, password } => {
            let room_id = RoomId(*match_id as u64);
            let password = if password.is_empty() {
                None
            } else {
                Some(password.as_str())
            };
            match multiplayer.join_room(user_id, room_id, password, now).await {
                Ok(outcome) => {
                    responses.push(ServerPacket::MatchJoinSuccess(wire_match_from_room(
                        &outcome.room,
                        true,
                    )));
                    responses.push(ServerPacket::UpdateMatch(wire_match_from_room(
                        &outcome.room,
                        true,
                    )));
                }
                Err(err) => {
                    if matches!(
                        err,
                        MultiplayerError::WrongPassword
                            | MultiplayerError::RoomFull
                            | MultiplayerError::NotFound
                    ) {
                        responses.push(ServerPacket::MatchJoinFail);
                    } else if let Some(text) = error_notification(&err) {
                        responses.push(ServerPacket::Notification(text));
                    }
                }
            }
            true
        }
        ClientPacket::PartMatch => {
            if let Some(room_id) = multiplayer.user_room(user_id) {
                let _ = multiplayer.leave_room(user_id, room_id, now).await;
            }
            true
        }
        ClientPacket::MatchChangeSlot(slot) => {
            if let Some(room_id) = multiplayer.user_room(user_id) {
                if *slot >= 0 && *slot < MATCH_SLOTS as i32 {
                    let _ = multiplayer
                        .move_to_slot(user_id, room_id, *slot as u8, now)
                        .await;
                }
            }
            true
        }
        ClientPacket::MatchReady => {
            if let Some(room_id) = multiplayer.user_room(user_id) {
                let _ = multiplayer.set_ready(user_id, room_id, true, now).await;
            }
            true
        }
        ClientPacket::MatchNotReady => {
            if let Some(room_id) = multiplayer.user_room(user_id) {
                let _ = multiplayer.set_ready(user_id, room_id, false, now).await;
            }
            true
        }
        ClientPacket::MatchLock(slot) => {
            if let Some(room_id) = multiplayer.user_room(user_id) {
                if *slot >= 0 && *slot < MATCH_SLOTS as i32 {
                    // Toggle: locked slots unlock, others lock
                    // (bancho.py `MatchLock.handle`).
                    let locked = multiplayer
                        .get_full_room(user_id, room_id)
                        .await
                        .map(|room| !matches!(room.slots[*slot as usize], SlotState::Locked))
                        .unwrap_or(true);
                    let _ = multiplayer
                        .set_slot_locked(user_id, room_id, *slot as u8, locked, now)
                        .await;
                }
            }
            true
        }
        ClientPacket::MatchChangeSettings(wire) => {
            if let Some(room_id) = multiplayer.user_room(user_id) {
                let settings = settings_from_wire(wire);
                if let Err(err) = multiplayer
                    .update_settings(user_id, room_id, settings, now)
                    .await
                {
                    if let Some(text) = error_notification(&err) {
                        responses.push(ServerPacket::Notification(text));
                    }
                }
            }
            true
        }
        ClientPacket::MatchChangePassword(wire) => {
            if let Some(room_id) = multiplayer.user_room(user_id) {
                let _ = multiplayer
                    .set_password(user_id, room_id, wire.password.clone(), now)
                    .await;
            }
            true
        }
        ClientPacket::MatchStart => {
            if let Some(room_id) = multiplayer.user_room(user_id) {
                match multiplayer.start_match(user_id, room_id, now).await {
                    Ok(_) => {
                        // The stable wire has no countdown; begin play
                        // immediately at the ACTUAL time (bancho.py
                        // starts immediately). The scheduled countdown
                        // deadline remains a separate field for
                        // maintenance-driven flows, and started_at is
                        // never stamped in the future.
                        let _ = multiplayer.begin_play(room_id, now).await;
                    }
                    Err(err) => {
                        if let Some(text) = error_notification(&err) {
                            responses.push(ServerPacket::Notification(text));
                        }
                    }
                }
            }
            true
        }
        ClientPacket::MatchScoreUpdate(frame) => {
            if let Some(room_id) = multiplayer.user_room(user_id) {
                // Submit the domain score derived from the frame, then
                // queue the raw frame for relay only when the submission
                // was accepted: exact duplicates emit no ScoreUpdated
                // event and must not enter the queue, or it would
                // desync from the events.
                let score = nagoya_domain::SlotScore {
                    total_score: frame.total_score.max(0) as u64,
                    accuracy: accuracy_from_frame(frame),
                    max_combo: u32::from(frame.max_combo),
                    combo: u32::from(frame.current_combo),
                    misses: u32::from(frame.num_miss),
                };
                if let Ok(true) = multiplayer.submit_score(user_id, room_id, score, now).await {
                    state
                        .multiplayer_score_frames
                        .push(room_id, user_id, *frame);
                }
            }
            true
        }
        ClientPacket::MatchComplete => {
            if let Some(room_id) = multiplayer.user_room(user_id) {
                let _ = multiplayer.player_finished(user_id, room_id, now).await;
            }
            true
        }
        ClientPacket::MatchFailed => {
            if let Some(room_id) = multiplayer.user_room(user_id) {
                let _ = multiplayer.player_failed(user_id, room_id, now).await;
            }
            true
        }
        ClientPacket::MatchSkipRequest => {
            if let Some(room_id) = multiplayer.user_room(user_id) {
                let _ = multiplayer.player_skipped(user_id, room_id, now).await;
            }
            true
        }
        ClientPacket::MatchNoBeatmap => {
            if let Some(room_id) = multiplayer.user_room(user_id) {
                let _ = multiplayer.player_no_map(user_id, room_id, now).await;
            }
            true
        }
        ClientPacket::MatchHasBeatmap => {
            if let Some(room_id) = multiplayer.user_room(user_id) {
                let _ = multiplayer
                    .set_beatmap_available(user_id, room_id, true, now)
                    .await;
            }
            true
        }
        ClientPacket::MatchLoadComplete => {
            if let Some(room_id) = multiplayer.user_room(user_id) {
                let _ = multiplayer.set_loaded(user_id, room_id, now).await;
            }
            true
        }
        ClientPacket::MatchChangeMods(mods) => {
            if let Some(room_id) = multiplayer.user_room(user_id) {
                let _ = multiplayer
                    .set_mods(
                        user_id,
                        room_id,
                        ModConfiguration::Stable {
                            legacy_bits: *mods as u32,
                        },
                        now,
                    )
                    .await;
            }
            true
        }
        ClientPacket::MatchChangeTeam => {
            if let Some(room_id) = multiplayer.user_room(user_id) {
                // bancho.py toggles blue → red, everything else → blue.
                let next = multiplayer
                    .get_full_room(user_id, room_id)
                    .await
                    .ok()
                    .and_then(|room| room.player(user_id).map(|p| p.team))
                    .map(|team| match team {
                        Team::Blue => Team::Red,
                        _ => Team::Blue,
                    })
                    .unwrap_or(Team::Blue);
                let _ = multiplayer.set_team(user_id, room_id, next, now).await;
            }
            true
        }
        ClientPacket::MatchTransferHost(slot) => {
            if let Some(room_id) = multiplayer.user_room(user_id) {
                if *slot >= 0 && *slot < MATCH_SLOTS as i32 {
                    if let Ok(room) = multiplayer.get_full_room(user_id, room_id).await {
                        if let Some(target) = room.slots[*slot as usize].user_id() {
                            let _ = multiplayer
                                .transfer_host(user_id, room_id, target, now)
                                .await;
                        }
                    }
                }
            }
            true
        }
        ClientPacket::MatchInvite(target) => {
            if let Some(room_id) = multiplayer.user_room(user_id) {
                if let Some(target_id) = UserId::new(*target) {
                    let _ = multiplayer
                        .invite_player(user_id, room_id, target_id, now)
                        .await;
                }
            }
            true
        }
        _ => false,
    }
}

/// Build room settings from a client-sent wire match (CREATE_MATCH /
/// MATCH_CHANGE_SETTINGS / MATCH_CHANGE_PASSWORD payloads).
fn settings_from_wire(wire: &WireMatch) -> nagoya_domain::RoomSettings {
    let mut settings = nagoya_domain::RoomSettings::new(wire.name.clone());
    settings.password = wire.password.clone();
    settings.ruleset = nagoya_domain::Ruleset::from_stable_mode_byte(wire.mode)
        .unwrap_or(nagoya_domain::Ruleset::Osu);
    settings.beatmap_id = if wire.map_id > 0 {
        nagoya_domain::BeatmapId::new(wire.map_id as u64)
    } else {
        None
    };
    settings.required_mods = ModConfiguration::Stable {
        legacy_bits: wire.mods,
    };
    settings.freemod = wire.freemods;
    settings.team_mode = match wire.team_type {
        match_team_types::TEAM_VS | match_team_types::TAG_TEAM_VS => TeamMode::TeamVsTeam,
        _ => TeamMode::HeadToHead,
    };
    settings.win_condition = match wire.win_condition {
        match_win_conditions::ACCURACY => WinCondition::Accuracy,
        match_win_conditions::COMBO => WinCondition::Combo,
        match_win_conditions::SCOREV2 => WinCondition::ScoreV2,
        _ => WinCondition::Score,
    };
    settings
}

/// Translate queued multiplayer events for one session into server
/// packets (drained on each poll, like presence/social events).
pub async fn drain_events(
    state: &BanchoGatewayState,
    session: &PlayerSession,
    responses: &mut Vec<ServerPacket>,
) {
    let Some(multiplayer) = &state.multiplayer else {
        return;
    };
    let (events, dropped) = multiplayer.router().drain(session.id);
    if dropped > 0 {
        tracing::warn!(%session.user_id, dropped, "multiplayer events dropped (bounded queue)");
    }
    for event in events {
        translate_event(state, multiplayer, session, event, responses).await;
    }
}

async fn translate_event(
    state: &BanchoGatewayState,
    multiplayer: &Arc<MultiplayerService>,
    session: &PlayerSession,
    event: MultiplayerEvent,
    responses: &mut Vec<ServerPacket>,
) {
    let user_id = session.user_id;
    match event {
        MultiplayerEvent::RoomCreated { room } => {
            if let Ok(view) = multiplayer.get_room_view(user_id, room.id).await {
                responses.push(ServerPacket::NewMatch(wire_match_from_room(&view, false)));
            }
        }
        MultiplayerEvent::RoomClosed { room_id, .. } => {
            state.multiplayer_score_frames.remove_room(room_id);
            responses.push(ServerPacket::DisposeMatch(room_id.0 as i32));
        }
        MultiplayerEvent::RoomUpdated { room } => {
            push_update_match(state, multiplayer, user_id, room.id, responses).await;
        }
        MultiplayerEvent::PlayerJoined { room_id, .. }
        | MultiplayerEvent::SlotUpdated { room_id, .. } => {
            push_update_match(state, multiplayer, user_id, room_id, responses).await;
        }
        MultiplayerEvent::PlayerLeft {
            room_id,
            user_id: left,
            ..
        } => {
            state.multiplayer_score_frames.remove(room_id, left);
            push_update_match(state, multiplayer, user_id, room_id, responses).await;
        }
        MultiplayerEvent::HostChanged {
            room_id, new_host, ..
        } => {
            if new_host == user_id {
                responses.push(ServerPacket::MatchTransferHost);
            }
            push_update_match(state, multiplayer, user_id, room_id, responses).await;
        }
        MultiplayerEvent::MatchCountdownStarted { .. } => {
            // No stable wire equivalent; the gateway begins play
            // immediately on MATCH_START.
        }
        MultiplayerEvent::MatchCountdownStopped { room_id, .. } => {
            // No stable wire equivalent; refresh the match state.
            push_update_match(state, multiplayer, user_id, room_id, responses).await;
        }
        MultiplayerEvent::PlaylistItemAdded { room_id, .. }
        | MultiplayerEvent::PlaylistItemChanged { room_id, .. }
        | MultiplayerEvent::PlaylistItemRemoved { room_id, .. } => {
            // The stable wire has no playlist model; refresh the match
            // state so the selected beatmap stays consistent.
            push_update_match(state, multiplayer, user_id, room_id, responses).await;
        }
        MultiplayerEvent::Rolled { .. } => {
            // No stable wire equivalent for rolls.
        }
        MultiplayerEvent::MatchStarted { room_id, .. } => {
            if let Ok(room) = multiplayer.get_full_room(user_id, room_id).await {
                responses.push(ServerPacket::MatchStart(wire_match_from_room(&room, true)));
                responses.push(ServerPacket::UpdateMatch(wire_match_from_room(&room, true)));
            }
        }
        MultiplayerEvent::MatchAborted { room_id } => {
            responses.push(ServerPacket::MatchAbort);
            push_update_match(state, multiplayer, user_id, room_id, responses).await;
        }
        MultiplayerEvent::AllPlayersLoaded { .. } => {
            responses.push(ServerPacket::MatchAllPlayersLoaded);
        }
        MultiplayerEvent::ScoreUpdated {
            room_id,
            user_id: scorer,
            ..
        } => {
            // Raw-forward the frame that produced this event (bancho.py
            // behavior), with the slot byte set server-side. The
            // per-session cursor keeps burst frames distinct.
            if let Some(mut frame) = state
                .multiplayer_score_frames
                .next_for(session.id, room_id, scorer)
            {
                if let Ok(room) = multiplayer.get_full_room(user_id, room_id).await {
                    if let Some(slot) = room.slot_of(scorer) {
                        frame.slot_id = slot;
                        responses.push(ServerPacket::MatchScoreUpdate(frame));
                    }
                }
            }
        }
        MultiplayerEvent::PlayerFinished {
            room_id,
            user_id: finisher,
            readiness,
        } => match readiness {
            Readiness::Failed => {
                if let Ok(room) = multiplayer.get_full_room(user_id, room_id).await {
                    if let Some(slot) = room.slot_of(finisher) {
                        responses.push(ServerPacket::MatchPlayerFailed(i32::from(slot)));
                    }
                }
            }
            Readiness::Skipped => {
                responses.push(ServerPacket::MatchPlayerSkipped(finisher.get()));
            }
            _ => {}
        },
        MultiplayerEvent::MatchCompleted { room_id, .. } => {
            responses.push(ServerPacket::MatchComplete);
            push_update_match(state, multiplayer, user_id, room_id, responses).await;
        }
        MultiplayerEvent::ReturnedToLobby { room_id } => {
            push_update_match(state, multiplayer, user_id, room_id, responses).await;
        }
        MultiplayerEvent::ChatMessage {
            message,
            sender_name,
        } => {
            responses.push(ServerPacket::SendMessage(Message {
                sender: sender_name,
                text: message.content,
                recipient: MATCH_CHAT_CHANNEL.to_owned(),
                sender_id: message.sender_id.get(),
            }));
        }
        MultiplayerEvent::Kicked { name, .. } => {
            responses.push(ServerPacket::Notification(format!(
                "You were kicked from the match \"{name}\"."
            )));
        }
        MultiplayerEvent::Invited {
            room_id,
            name,
            from,
            from_name,
        } => {
            // bancho.py `match_invite`: "Come join my game:
            // [osump://<id>/<password> <name>]." — the password is
            // included so the invitee can join directly; the invite is
            // only delivered to the invited user. The link is built
            // from the INVITER's participant view: the invitee's view
            // of a private room is rejected (and would redact the
            // password), which previously dropped it from the link
            // (docs/research/multiplayer/stable/room-lifecycle.md).
            let password = multiplayer
                .get_room_view(from, room_id)
                .await
                .ok()
                .and_then(|room| room.settings.password.clone())
                .unwrap_or_default();
            let own_name = state
                .accounts
                .find_user(user_id)
                .await
                .ok()
                .flatten()
                .map(|u| u.username.to_string())
                .unwrap_or_default();
            responses.push(ServerPacket::MatchInvite(Message {
                sender: from_name,
                text: format!(
                    "Come join my game: [osump://{}/{password} {name}].",
                    room_id.0
                ),
                recipient: own_name,
                sender_id: from.get(),
            }));
        }
    }
}

/// Push an UPDATE_MATCH for a room: full data with the password for
/// participants, the redacted lobby view for watchers (bancho.py
/// `Match.enqueue_state`).
async fn push_update_match(
    state: &BanchoGatewayState,
    multiplayer: &Arc<MultiplayerService>,
    user_id: UserId,
    room_id: RoomId,
    responses: &mut Vec<ServerPacket>,
) {
    let _ = state;
    match multiplayer.get_full_room(user_id, room_id).await {
        Ok(room) => {
            responses.push(ServerPacket::UpdateMatch(wire_match_from_room(&room, true)));
        }
        Err(_) => {
            if let Ok(view) = multiplayer.get_room_view(user_id, room_id).await {
                responses.push(ServerPacket::UpdateMatch(wire_match_from_room(
                    &view, false,
                )));
            }
        }
    }
}

/// Whether a public chat message targets the match chat channel.
pub fn is_match_chat(recipient: &str) -> bool {
    recipient == MATCH_CHAT_CHANNEL
}

/// Send a match chat message through the multiplayer service.
pub async fn send_match_chat(
    multiplayer: &Arc<MultiplayerService>,
    user_id: UserId,
    text: &str,
) -> Result<(), MultiplayerError> {
    let Some(room_id) = multiplayer.user_room(user_id) else {
        return Err(MultiplayerError::NotInRoom);
    };
    multiplayer
        .send_chat(user_id, room_id, text, Timestamp::now())
        .await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use nagoya_domain::{PlayerSlot, RoomSettings};

    fn uid(id: i32) -> UserId {
        UserId::new(id).unwrap()
    }

    #[test]
    fn wire_match_from_room_tolerates_malformed_slot_vectors() {
        let mut room = MultiplayerRoom::new(
            RoomId(7),
            uid(1),
            RoomSettings::new("defensive".to_owned()),
            Timestamp::from_unix(1000),
        );
        // Extra slots beyond the wire array are ignored, never panic.
        room.slots
            .push(SlotState::Occupied(PlayerSlot::new(uid(2))));
        let wire = wire_match_from_room(&room, true);
        assert_eq!(wire.slots.len(), MATCH_SLOTS);
        assert_eq!(wire.slots[0].player_id, 1);

        // A short slot vector leaves the remaining wire slots empty.
        room.slots.truncate(1);
        let wire = wire_match_from_room(&room, true);
        assert!(wire.slots[1..].iter().all(|s| *s == WireSlot::EMPTY));
    }
}
