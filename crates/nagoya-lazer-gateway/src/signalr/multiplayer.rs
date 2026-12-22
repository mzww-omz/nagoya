//! The lazer **multiplayer hub** (`/signalr/multiplayer`, v0.7.0).
//!
//! Implements the researched `IMultiplayerServer` room contracts
//! (docs/research/multiplayer/lazer/signalr-contracts.md §2.1) on top of
//! the shared, protocol-independent `nagoya_multiplayer::MultiplayerService`
//! — the same service the stable gateway and the room REST API use
//! (project requirements §8/§11; ADR-0016). No lazer-specific domain
//! model exists: this module only translates SignalR/MessagePack wire
//! types to service operations and service events to hub callbacks.
//!
//! Implemented methods: `CreateRoom`, `JoinRoom`, `JoinRoomWithPassword`,
//! `LeaveRoom`, `InvitePlayer`, `TransferHost`, `KickUser`,
//! `ChangeSettings`, `ChangeState`, `ChangeBeatmapAvailability`,
//! `ChangeUserMods`, `SendMatchRequest` (slot/team/lock/roll/countdown
//! requests), `StartMatch`, `AbortMatch`, `AbortGameplay`,
//! `AddPlaylistItem`, `EditPlaylistItem`, `RemovePlaylistItem`.
//!
//! Explicitly unsupported (honest error completions, never fabricated
//! success): `ChangeUserStyle`, `VoteToSkipIntro`, the `Spectating`
//! user state, all matchmaking and ranked-play methods, and match
//! requests for matchmaking/ranked-play unions.
//!
//! Documented deviations from the upstream contract (v0.7.0):
//! - Error strings are framed `<ExceptionKind>: <message>` so the
//!   pinned client's `GetHubExceptionMessage` (text after the first
//!   colon) displays the human message.
//! - Reconnect keeps the shared Nagoya grace policy (ADR-0016 §5):
//!   disconnect marks the slot disconnected, reconnect within the
//!   grace period restores it, and `JoinRoom` for the room the user
//!   already occupies is an idempotent rejoin returning a fresh
//!   snapshot (upstream removes membership on disconnect instead).
//! - `AbortGameplay` maps to the domain's failed-terminal transition.
//! - Live score hub events do not exist (lazer scores use the REST
//!   score endpoints); room chat is not bridged to a social channel.
//! - Countdown completion is driven by a per-countdown timer task with
//!   the maintenance tick as fallback sweeper.

use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use nagoya_domain::{ModConfiguration, PlayerSession, RoomId, Team, Timestamp, UserId};
use nagoya_multiplayer::{MultiplayerError, MultiplayerEvent, MultiplayerService};
use nagoya_signalr::hub::{ConnectionContext, Hub, HubError, Invocation};
use nagoya_signalr::protocol::CompletionResult;
use nagoya_signalr::Value;
use tokio::sync::Notify;
use tracing::{debug, warn};

use super::multiplayer_codec as codec;
use crate::oauth::LazerGatewayState;

/// Fallback forwarder poll interval (the notify hook is the primary
/// wake-up; this bound guarantees progress if a notification is
/// missed between drain and wait).
const FORWARDER_FALLBACK_INTERVAL: std::time::Duration = std::time::Duration::from_millis(250);

/// The multiplayer hub for one authenticated lazer connection.
pub struct MultiplayerHub {
    session: PlayerSession,
    gateway: Arc<LazerGatewayState>,
    ctx: Mutex<Option<ConnectionContext>>,
    forwarder: Mutex<Option<tokio::task::JoinHandle<()>>>,
}

impl MultiplayerHub {
    /// Create the hub for an authenticated session.
    pub fn new(session: PlayerSession, gateway: Arc<LazerGatewayState>) -> Self {
        Self {
            session,
            gateway,
            ctx: Mutex::new(None),
            forwarder: Mutex::new(None),
        }
    }

    fn user_id(&self) -> UserId {
        self.session.user_id
    }

    fn multiplayer(&self) -> Result<&Arc<MultiplayerService>, CompletionResult> {
        self.gateway.multiplayer.as_ref().ok_or_else(|| {
            CompletionResult::Error(hub_error(
                "InvalidStateException",
                "multiplayer is not enabled on this server",
            ))
        })
    }

    /// The room the user currently occupies, if any.
    fn current_room(&self) -> Result<RoomId, CompletionResult> {
        let multiplayer = self.multiplayer()?;
        multiplayer.user_room(self.user_id()).ok_or_else(|| {
            CompletionResult::Error(hub_error(
                "NotJoinedRoomException",
                "This user has not yet joined a multiplayer room.",
            ))
        })
    }

    /// Spawn the timer that begins play when a countdown elapses (the
    /// maintenance tick remains the fallback sweeper).
    fn spawn_play_timer(
        multiplayer: Arc<MultiplayerService>,
        room_id: RoomId,
        starts_at: Timestamp,
    ) {
        let delay = (starts_at.unix() - Timestamp::now().unix()).max(0) as u64;
        tokio::spawn(async move {
            tokio::time::sleep(std::time::Duration::from_secs(delay)).await;
            let now = Timestamp::now();
            match multiplayer.begin_play(room_id, now).await {
                Ok(_) => {}
                Err(err) => {
                    debug!(%err, ?room_id, "countdown play timer: begin_play failed")
                }
            }
        });
    }
}

/// Frame an error the way the pinned client's
/// `GetHubExceptionMessage` expects (human message after the first
/// colon).
fn hub_error(kind: &str, message: &str) -> String {
    format!("{kind}: {message}")
}

/// Map a domain error onto the researched upstream error framing.
fn map_error(err: &MultiplayerError) -> CompletionResult {
    use MultiplayerError::*;
    let message = match err {
        NotFound => hub_error("InvalidStateException", "Room not found."),
        Forbidden(detail) => hub_error("InvalidStateException", detail),
        RoomClosed => hub_error("InvalidStateException", "The room is closed."),
        RoomFull => hub_error("InvalidStateException", "The room is full."),
        WrongPassword => hub_error("InvalidPasswordException", "Invalid password"),
        AlreadyInRoom(_) => hub_error(
            "InvalidStateException",
            "Can't join a room when already in another room.",
        ),
        NotInRoom => hub_error(
            "NotJoinedRoomException",
            "This user has not yet joined a multiplayer room.",
        ),
        NotHost => hub_error(
            "NotHostException",
            "User is attempting to perform a host level operation while not the host",
        ),
        ModeratorRequired => hub_error(
            "InvalidStateException",
            "The operation requires a moderator.",
        ),
        InvalidTransition(detail) => hub_error("InvalidStateException", detail),
        NoBeatmapSelected => hub_error("InvalidStateException", "No beatmap is selected."),
        PlayersNotReady => hub_error(
            "InvalidStateException",
            "Can't start match when not all users are ready.",
        ),
        InvalidScore => hub_error("InvalidStateException", "Invalid score report."),
        TooLong { max } => hub_error(
            "InvalidStateException",
            &format!("Message exceeds the {max} character limit."),
        ),
        Empty => hub_error("InvalidStateException", "Message must not be empty."),
        RateLimited(_) => hub_error("InvalidStateException", "Rate limit exceeded; retry later."),
        CapacityReached => hub_error(
            "InvalidStateException",
            "The server has reached its room capacity.",
        ),
        Settings(e) => hub_error("InvalidStateException", &e.to_string()),
        Playlist(e) => hub_error("InvalidStateException", &e.to_string()),
        RoomEnded => hub_error("InvalidStateException", "Room has already ended."),
        MaxAttemptsReached => hub_error(
            "InvalidStateException",
            "You have reached the maximum number of tries allowed.",
        ),
        ScoreSubmissionClosed => hub_error(
            "InvalidStateException",
            "Room is no longer accepting scores.",
        ),
        ScoreSubmissionRejected(message) => hub_error("InvalidStateException", message),
        EventsUnsupported => hub_error(
            "InvalidStateException",
            "retrieving events is only supported for realtime rooms",
        ),
        Storage(_) => hub_error("InvalidStateException", "Internal storage error."),
    };
    CompletionResult::Error(message)
}

fn codec_error(err: codec::CodecError) -> CompletionResult {
    CompletionResult::Error(hub_error("InvalidStateException", &err.0))
}

#[async_trait]
impl Hub for MultiplayerHub {
    async fn on_connected(&self, ctx: &ConnectionContext) -> Result<(), HubError> {
        *self.ctx.lock().unwrap_or_else(|e| e.into_inner()) = Some(ctx.clone());
        let Ok(multiplayer) = self.multiplayer() else {
            return Err(HubError::Closed);
        };
        let router = multiplayer.router().clone();
        let notify = Arc::new(Notify::new());
        let hook_notify = notify.clone();
        router.register_session_with_hook(
            self.session.id,
            self.user_id(),
            Arc::new(move || hook_notify.notify_waiters()),
        );
        // Reconnect within the grace period restores the kept slot.
        if let Err(err) = multiplayer
            .player_reconnected(self.user_id(), Timestamp::now())
            .await
        {
            debug!(%err, "multiplayer hub reconnect restore failed");
        }
        // Forwarder task: drain this session's router outbox and push
        // translated hub callbacks over the connection's bounded
        // outbound queue.
        let forward_ctx = ctx.clone();
        let service = multiplayer.clone();
        let user_id = self.user_id();
        let session_id = self.session.id;
        let handle = tokio::spawn(async move {
            loop {
                let (events, dropped) = service.router().drain(session_id);
                if dropped > 0 {
                    warn!(
                        dropped,
                        ?session_id,
                        "multiplayer hub forwarder: router events were dropped (slow consumer)"
                    );
                }
                for event in events {
                    let callbacks = translate_event(&service, user_id, &event).await;
                    for (target, arguments) in callbacks {
                        if let Err(err) = forward_ctx.send_invocation(&target, arguments) {
                            debug!(%err, %target, "multiplayer hub callback dropped");
                        }
                    }
                }
                tokio::select! {
                    _ = notify.notified() => {}
                    _ = tokio::time::sleep(FORWARDER_FALLBACK_INTERVAL) => {}
                }
            }
        });
        *self.forwarder.lock().unwrap_or_else(|e| e.into_inner()) = Some(handle);
        Ok(())
    }

    async fn invoke(&self, ctx: &ConnectionContext, invocation: &Invocation) -> CompletionResult {
        let _ = ctx;
        let user_id = self.user_id();
        let now = Timestamp::now();
        let Ok(multiplayer) = self.multiplayer() else {
            return self.multiplayer().err().unwrap();
        };
        let multiplayer = multiplayer.clone();
        let args = &invocation.arguments;

        match invocation.target.as_str() {
            "CreateRoom" => {
                let Some(arg) = args.first() else {
                    return codec_error(codec::CodecError("missing room argument".to_owned()));
                };
                let input = match codec::CreateRoomInput::decode(arg) {
                    Ok(input) => input,
                    Err(err) => return codec_error(err),
                };
                let base = nagoya_domain::RoomSettings::new(input.settings.name.clone());
                let mut settings = match input.settings.to_domain(&base) {
                    Ok(settings) => settings,
                    Err(err) => return codec_error(err),
                };
                // The first playlist item selects the beatmap/ruleset
                // (keeps the shared single-beatmap invariant).
                if let Some(first) = input.playlist.first() {
                    settings.ruleset =
                        nagoya_domain::Ruleset::from_stable_mode_byte(first.ruleset_id as u8)
                            .unwrap_or(nagoya_domain::Ruleset::Osu);
                    settings.beatmap_id = nagoya_domain::BeatmapId::new(first.beatmap_id as u64);
                }
                let mut items = Vec::with_capacity(input.playlist.len());
                for item in &input.playlist {
                    match item.to_domain(0, user_id) {
                        Ok(domain_item) => items.push(domain_item),
                        Err(err) => return codec_error(err),
                    }
                }
                // Creation-time items go in without per-item pushes:
                // the response snapshot already carries them, and
                // upstream clients would apply queued pushes on top of
                // it (duplicating the items client-side).
                match multiplayer
                    .create_room_with_playlist(user_id, settings, items, now)
                    .await
                {
                    Ok(room) => CompletionResult::Value(codec::encode_room_snapshot(&room)),
                    Err(err) => map_error(&err),
                }
            }
            "JoinRoom" => {
                let Some(room_id) = args.first().and_then(Value::as_i64) else {
                    return codec_error(codec::CodecError("missing room id".to_owned()));
                };
                self.join_room(multiplayer, room_id, "", now).await
            }
            "JoinRoomWithPassword" => {
                let Some(room_id) = args.first().and_then(Value::as_i64) else {
                    return codec_error(codec::CodecError("missing room id".to_owned()));
                };
                let password = args.get(1).and_then(Value::as_str).unwrap_or("");
                self.join_room(multiplayer, room_id, password, now).await
            }
            "LeaveRoom" => {
                let Some(room_id) = multiplayer.user_room(user_id) else {
                    // Upstream: leaving while not in a room is a no-op
                    // success.
                    return CompletionResult::Void;
                };
                match multiplayer.leave_room(user_id, room_id, now).await {
                    Ok(_) => CompletionResult::Void,
                    Err(err) => map_error(&err),
                }
            }
            "InvitePlayer" => {
                let room_id = match self.current_room() {
                    Ok(room_id) => room_id,
                    Err(result) => return result,
                };
                let Some(target) = args.first().and_then(Value::as_i64) else {
                    return codec_error(codec::CodecError("missing user id".to_owned()));
                };
                let Some(target) = UserId::new(target as i32) else {
                    return codec_error(codec::CodecError("invalid user id".to_owned()));
                };
                match multiplayer
                    .invite_player(user_id, room_id, target, now)
                    .await
                {
                    Ok(_) => CompletionResult::Void,
                    Err(err) => map_error(&err),
                }
            }
            "TransferHost" => {
                let room_id = match self.current_room() {
                    Ok(room_id) => room_id,
                    Err(result) => return result,
                };
                let Some(target) = args.first().and_then(Value::as_i64) else {
                    return codec_error(codec::CodecError("missing user id".to_owned()));
                };
                let Some(target) = UserId::new(target as i32) else {
                    return codec_error(codec::CodecError("invalid user id".to_owned()));
                };
                match multiplayer
                    .transfer_host(user_id, room_id, target, now)
                    .await
                {
                    Ok(_) => CompletionResult::Void,
                    Err(err) => map_error(&err),
                }
            }
            "KickUser" => {
                let room_id = match self.current_room() {
                    Ok(room_id) => room_id,
                    Err(result) => return result,
                };
                let Some(target) = args.first().and_then(Value::as_i64) else {
                    return codec_error(codec::CodecError("missing user id".to_owned()));
                };
                let Some(target) = UserId::new(target as i32) else {
                    return codec_error(codec::CodecError("invalid user id".to_owned()));
                };
                match multiplayer.kick_player(user_id, room_id, target, now).await {
                    Ok(_) => CompletionResult::Void,
                    // Upstream: kicking a user who is not in the room is
                    // a no-op success.
                    Err(MultiplayerError::NotInRoom) => CompletionResult::Void,
                    Err(err) => map_error(&err),
                }
            }
            "ChangeSettings" => {
                let room_id = match self.current_room() {
                    Ok(room_id) => room_id,
                    Err(result) => return result,
                };
                let Some(arg) = args.first() else {
                    return codec_error(codec::CodecError("missing settings".to_owned()));
                };
                let input = match codec::SettingsInput::decode(arg) {
                    Ok(input) => input,
                    Err(err) => return codec_error(err),
                };
                let room = match multiplayer.get_full_room(user_id, room_id).await {
                    Ok(room) => room,
                    Err(err) => return map_error(&err),
                };
                let settings = match input.to_domain(&room.settings) {
                    Ok(settings) => settings,
                    Err(err) => return codec_error(err),
                };
                match multiplayer
                    .update_settings(user_id, room_id, settings, now)
                    .await
                {
                    Ok(_) => CompletionResult::Void,
                    Err(err) => map_error(&err),
                }
            }
            "ChangeState" => {
                let room_id = match self.current_room() {
                    Ok(room_id) => room_id,
                    Err(result) => return result,
                };
                let Some(state) = args.first().and_then(Value::as_i64) else {
                    return codec_error(codec::CodecError("missing state".to_owned()));
                };
                let state = match codec::UserStateWire::from_i64(state) {
                    Ok(state) => state,
                    Err(err) => return codec_error(err),
                };
                use codec::UserStateWire::*;
                let result = match state {
                    Idle => multiplayer.set_ready(user_id, room_id, false, now).await,
                    Ready => multiplayer.set_ready(user_id, room_id, true, now).await,
                    Loaded | ReadyForGameplay => {
                        multiplayer.set_user_loaded(user_id, room_id, now).await
                    }
                    FinishedPlay => multiplayer
                        .player_finished(user_id, room_id, now)
                        .await
                        .map(|_| ()),
                    // Server-driven states: the client cannot request
                    // them (upstream raises InvalidStateChangeException).
                    WaitingForLoad | Playing | Results => {
                        return CompletionResult::Error(hub_error(
                            "InvalidStateChangeException",
                            &format!("Cannot change to {state:?} from the current state"),
                        ))
                    }
                    Spectating => {
                        return CompletionResult::Error(hub_error(
                            "InvalidStateException",
                            "Spectating is not supported by this server.",
                        ))
                    }
                };
                match result {
                    Ok(_) => CompletionResult::Void,
                    Err(err) => map_error(&err),
                }
            }
            "ChangeBeatmapAvailability" => {
                let room_id = match self.current_room() {
                    Ok(room_id) => room_id,
                    Err(result) => return result,
                };
                let Some(arg) = args.first() else {
                    return codec_error(codec::CodecError("missing availability".to_owned()));
                };
                let input = match codec::AvailabilityInput::decode(arg) {
                    Ok(input) => input,
                    Err(err) => return codec_error(err),
                };
                let result = if matches!(
                    multiplayer
                        .get_full_room(user_id, room_id)
                        .await
                        .map(|r| r.phase),
                    Ok(nagoya_domain::MatchPhase::Idle)
                ) {
                    multiplayer
                        .set_beatmap_available(user_id, room_id, input.has_beatmap(), now)
                        .await
                } else {
                    multiplayer
                        .report_beatmap_available(user_id, room_id, input.has_beatmap(), now)
                        .await
                };
                match result {
                    Ok(_) => CompletionResult::Void,
                    Err(err) => map_error(&err),
                }
            }
            "ChangeUserMods" => {
                let room_id = match self.current_room() {
                    Ok(room_id) => room_id,
                    Err(result) => return result,
                };
                let Some(arg) = args.first() else {
                    return codec_error(codec::CodecError("missing mods".to_owned()));
                };
                let acronyms = match codec::decode_mod_acronyms(arg) {
                    Ok(acronyms) => acronyms,
                    Err(err) => return codec_error(err),
                };
                match multiplayer
                    .set_mods(user_id, room_id, ModConfiguration::Lazer { acronyms }, now)
                    .await
                {
                    Ok(_) => CompletionResult::Void,
                    Err(err) => map_error(&err),
                }
            }
            "ChangeUserStyle" => CompletionResult::Error(hub_error(
                "InvalidStateException",
                "Freestyle user style changes are not supported by this server.",
            )),
            "SendMatchRequest" => {
                let room_id = match self.current_room() {
                    Ok(room_id) => room_id,
                    Err(result) => return result,
                };
                let Some(arg) = args.first() else {
                    return codec_error(codec::CodecError("missing request".to_owned()));
                };
                let request = match codec::MatchRequestWire::decode(arg) {
                    Ok(request) => request,
                    Err(err) => return codec_error(err),
                };
                use codec::MatchRequestWire::*;
                let result = match request {
                    ChangeTeam(team_id) => {
                        let team = if team_id == 1 { Team::Blue } else { Team::Red };
                        multiplayer.set_team(user_id, room_id, team, now).await
                    }
                    StartCountdown(ticks) => {
                        match multiplayer
                            .start_match_countdown(
                                user_id,
                                room_id,
                                (ticks / codec::TICKS_PER_SECOND).max(1) as u64,
                                now,
                            )
                            .await
                        {
                            Ok((_id, starts_at)) => {
                                Self::spawn_play_timer(multiplayer.clone(), room_id, starts_at);
                                Ok(())
                            }
                            Err(err) => Err(err),
                        }
                    }
                    StopCountdown(id) => {
                        multiplayer
                            .stop_countdown(user_id, room_id, id.max(0) as u32, now)
                            .await
                    }
                    SetLockState(locked) => {
                        multiplayer
                            .set_all_slots_locked(user_id, room_id, locked, now)
                            .await
                    }
                    Roll(max) => multiplayer
                        .roll(user_id, room_id, max.map(|m| m as u32), now)
                        .await
                        .map(|_| ()),
                    ChangeSlot(slot) => {
                        multiplayer
                            .move_to_slot(user_id, room_id, slot as u8, now)
                            .await
                    }
                    Unsupported(what) => {
                        return CompletionResult::Error(hub_error(
                            "NotSupportedException",
                            &format!("{what} are not supported by this server."),
                        ))
                    }
                };
                match result {
                    Ok(_) => CompletionResult::Void,
                    Err(err) => map_error(&err),
                }
            }
            "StartMatch" => {
                let room_id = match self.current_room() {
                    Ok(room_id) => room_id,
                    Err(result) => return result,
                };
                match multiplayer.start_match(user_id, room_id, now).await {
                    Ok(starts_at) => {
                        Self::spawn_play_timer(multiplayer.clone(), room_id, starts_at);
                        CompletionResult::Void
                    }
                    Err(err) => map_error(&err),
                }
            }
            "AbortMatch" => {
                let room_id = match self.current_room() {
                    Ok(room_id) => room_id,
                    Err(result) => return result,
                };
                match multiplayer.abort_match(user_id, room_id, now).await {
                    Ok(_) => CompletionResult::Void,
                    Err(err) => map_error(&err),
                }
            }
            "AbortGameplay" => {
                let room_id = match self.current_room() {
                    Ok(room_id) => room_id,
                    Err(result) => return result,
                };
                // Documented mapping: upstream sets the user Idle;
                // Nagoya records the failed-terminal transition, which
                // drives match finalization the same way.
                match multiplayer.player_failed(user_id, room_id, now).await {
                    Ok(_) => CompletionResult::Void,
                    Err(err) => map_error(&err),
                }
            }
            "AddPlaylistItem" => {
                let room_id = match self.current_room() {
                    Ok(room_id) => room_id,
                    Err(result) => return result,
                };
                let Some(arg) = args.first() else {
                    return codec_error(codec::CodecError("missing playlist item".to_owned()));
                };
                let input = match codec::PlaylistItemInput::decode(arg) {
                    Ok(input) => input,
                    Err(err) => return codec_error(err),
                };
                let item = match input.to_domain(0, user_id) {
                    Ok(item) => item,
                    Err(err) => return codec_error(err),
                };
                match multiplayer
                    .add_playlist_item(user_id, room_id, item, now)
                    .await
                {
                    Ok(_) => CompletionResult::Void,
                    Err(err) => map_error(&err),
                }
            }
            "EditPlaylistItem" => {
                let room_id = match self.current_room() {
                    Ok(room_id) => room_id,
                    Err(result) => return result,
                };
                let Some(arg) = args.first() else {
                    return codec_error(codec::CodecError("missing playlist item".to_owned()));
                };
                let input = match codec::PlaylistItemInput::decode(arg) {
                    Ok(input) => input,
                    Err(err) => return codec_error(err),
                };
                let item = match input.to_domain(input.id.max(0) as u64, user_id) {
                    Ok(item) => item,
                    Err(err) => return codec_error(err),
                };
                match multiplayer
                    .edit_playlist_item(user_id, room_id, item, now)
                    .await
                {
                    Ok(_) => CompletionResult::Void,
                    Err(err) => map_error(&err),
                }
            }
            "RemovePlaylistItem" => {
                let room_id = match self.current_room() {
                    Ok(room_id) => room_id,
                    Err(result) => return result,
                };
                let Some(item_id) = args.first().and_then(Value::as_i64) else {
                    return codec_error(codec::CodecError("missing playlist item id".to_owned()));
                };
                match multiplayer
                    .remove_playlist_item(user_id, room_id, item_id.max(0) as u64, now)
                    .await
                {
                    Ok(_) => CompletionResult::Void,
                    Err(err) => map_error(&err),
                }
            }
            "VoteToSkipIntro" => CompletionResult::Error(hub_error(
                "NotSupportedException",
                "Skip-intro voting is not supported by this server.",
            )),
            // Matchmaking and ranked play are explicitly unsupported.
            "GetMatchmakingPools"
            | "MatchmakingJoinLobby"
            | "GetMatchmakingPoolsOfType"
            | "MatchmakingJoinLobbyWithParams"
            | "MatchmakingLeaveLobby"
            | "MatchmakingJoinQueue"
            | "MatchmakingLeaveQueue"
            | "MatchmakingAcceptInvitation"
            | "MatchmakingIssueDuel"
            | "MatchmakingAcceptDuel"
            | "MatchmakingDeclineInvitation"
            | "MatchmakingToggleSelection"
            | "MatchmakingSkipToNextStage"
            | "DiscardCards"
            | "PlayCard" => CompletionResult::Error(hub_error(
                "NotSupportedException",
                &format!("'{}' is not supported by this server.", invocation.target),
            )),
            other => CompletionResult::Error(hub_error(
                "InvalidStateException",
                &format!("Unknown multiplayer hub method '{other}'."),
            )),
        }
    }

    async fn on_disconnected(&self, _ctx: &ConnectionContext) {
        if let Some(handle) = self
            .forwarder
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .take()
        {
            handle.abort();
        }
        if let Ok(multiplayer) = self.multiplayer() {
            multiplayer.router().unregister_session(self.session.id);
            // Start the shared reconnect grace period for the kept slot.
            if let Err(err) = multiplayer
                .player_disconnected(self.user_id(), Timestamp::now())
                .await
            {
                debug!(%err, "multiplayer hub disconnect marking failed");
            }
        }
    }

    async fn on_shutdown(&self, ctx: &ConnectionContext) {
        let _ = ctx.send_invocation("ServerShuttingDown", Vec::new());
    }
}

impl MultiplayerHub {
    /// Join (or idempotently rejoin) a room and return the snapshot
    /// completion.
    async fn join_room(
        &self,
        multiplayer: Arc<MultiplayerService>,
        room_id: i64,
        password: &str,
        now: Timestamp,
    ) -> CompletionResult {
        let user_id = self.user_id();
        let room_id = RoomId(room_id.max(0) as u64);
        // Idempotent rejoin: the shared grace policy keeps the slot
        // across reconnects, so joining the room the user already
        // occupies restores the connection and returns a fresh
        // snapshot (documented deviation from upstream, which removes
        // membership on disconnect).
        if multiplayer.user_room(user_id) == Some(room_id) {
            if let Err(err) = multiplayer.player_reconnected(user_id, now).await {
                return map_error(&err);
            }
            return match multiplayer.get_full_room(user_id, room_id).await {
                Ok(room) => CompletionResult::Value(codec::encode_room_snapshot(&room)),
                Err(err) => map_error(&err),
            };
        }
        match multiplayer
            .join_room(user_id, room_id, Some(password), now)
            .await
        {
            Ok(_) => match multiplayer.get_full_room(user_id, room_id).await {
                Ok(room) => CompletionResult::Value(codec::encode_room_snapshot(&room)),
                Err(err) => map_error(&err),
            },
            Err(err) => map_error(&err),
        }
    }
}

/// A minimal wire user for events whose room can no longer be fetched
/// (the user already left).
fn minimal_user(user_id: UserId) -> Value {
    Value::Array(vec![
        Value::Int(i64::from(user_id.get())),
        Value::Int(codec::UserStateWire::Idle.as_i64()),
        Value::Array(vec![Value::Int(1), Value::Nil]),
        Value::Array(Vec::new()),
        Value::Nil,
        Value::Nil,
        Value::Nil,
        Value::Bool(false),
        Value::Int(0),
    ])
}

/// Translate one router event into the hub callbacks this connection
/// should receive. Every participant's forwarder translates the same
/// event, so group-style callbacks reach every room member's client.
async fn translate_event(
    service: &Arc<MultiplayerService>,
    user_id: UserId,
    event: &MultiplayerEvent,
) -> Vec<(String, Vec<Value>)> {
    let mut out: Vec<(String, Vec<Value>)> = Vec::new();
    let mut push = |target: &str, arguments: Vec<Value>| {
        out.push((target.to_owned(), arguments));
    };
    match event {
        MultiplayerEvent::PlayerJoined {
            room_id,
            user_id: joined,
            ..
        } => {
            if let Ok(room) = service.get_full_room(user_id, *room_id).await {
                if let Some(player) = room.player(*joined) {
                    push("UserJoined", vec![codec::encode_user(&room, player)]);
                }
            }
        }
        MultiplayerEvent::PlayerLeft { user_id: left, .. } => {
            push("UserLeft", vec![minimal_user(*left)]);
        }
        MultiplayerEvent::Kicked { .. } => {
            push("UserKicked", vec![minimal_user(user_id)]);
        }
        MultiplayerEvent::HostChanged { new_host, .. } => {
            push("HostChanged", vec![Value::Int(i64::from(new_host.get()))]);
        }
        MultiplayerEvent::RoomUpdated { room: snapshot } => {
            if let Ok(room) = service.get_full_room(user_id, snapshot.id).await {
                push(
                    "SettingsChanged",
                    vec![codec::encode_settings(&room.settings, room.current_item_id)],
                );
                push(
                    "MatchRoomStateChanged",
                    vec![codec::encode_match_room_state(&room)],
                );
                for (_, player) in room.players() {
                    push(
                        "UserStateChanged",
                        vec![
                            Value::Int(i64::from(player.user_id.get())),
                            Value::Int(codec::wire_user_state(&room, player).as_i64()),
                        ],
                    );
                }
            }
        }
        MultiplayerEvent::SlotUpdated { room_id, .. } => {
            if let Ok(room) = service.get_full_room(user_id, *room_id).await {
                push(
                    "MatchRoomStateChanged",
                    vec![codec::encode_match_room_state(&room)],
                );
                for (_, player) in room.players() {
                    let id = Value::Int(i64::from(player.user_id.get()));
                    push(
                        "UserStateChanged",
                        vec![
                            id.clone(),
                            Value::Int(codec::wire_user_state(&room, player).as_i64()),
                        ],
                    );
                    push(
                        "UserModsChanged",
                        vec![
                            id.clone(),
                            codec::encode_mod_acronyms(&codec::mod_acronyms(&player.mods)),
                        ],
                    );
                    let match_state = if room.settings.team_mode
                        == nagoya_domain::TeamMode::TeamVsTeam
                    {
                        let team_id = match player.team {
                            Team::Blue => 1,
                            _ => 0,
                        };
                        Value::Array(vec![Value::Int(0), Value::Array(vec![Value::Int(team_id)])])
                    } else {
                        Value::Nil
                    };
                    push("MatchUserStateChanged", vec![id, match_state]);
                }
            }
        }
        MultiplayerEvent::MatchCountdownStarted {
            room_id,
            starts_at,
            countdown_id,
        } => {
            if let Ok(room) = service.get_full_room(user_id, *room_id).await {
                for (_, player) in room.players() {
                    push(
                        "UserStateChanged",
                        vec![
                            Value::Int(i64::from(player.user_id.get())),
                            Value::Int(codec::UserStateWire::WaitingForLoad.as_i64()),
                        ],
                    );
                }
                push("RoomStateChanged", vec![Value::Int(1)]);
                push("LoadRequested", Vec::new());
                let remaining_ticks =
                    (starts_at.unix() - Timestamp::now().unix()).max(0) * codec::TICKS_PER_SECOND;
                let event = codec::MatchEventWire::CountdownStarted(codec::encode_countdown(
                    *countdown_id,
                    remaining_ticks,
                ));
                push("MatchEvent", vec![event.encode()]);
            }
        }
        MultiplayerEvent::MatchCountdownStopped {
            room_id,
            countdown_id,
        } => {
            let event = codec::MatchEventWire::CountdownStopped(i64::from(*countdown_id));
            push("MatchEvent", vec![event.encode()]);
            if let Ok(room) = service.get_full_room(user_id, *room_id).await {
                push(
                    "RoomStateChanged",
                    vec![Value::Int(codec::wire_room_state(&room))],
                );
                for (_, player) in room.players() {
                    push(
                        "UserStateChanged",
                        vec![
                            Value::Int(i64::from(player.user_id.get())),
                            Value::Int(codec::wire_user_state(&room, player).as_i64()),
                        ],
                    );
                }
            }
        }
        MultiplayerEvent::MatchStarted { room_id, .. } => {
            if let Ok(room) = service.get_full_room(user_id, *room_id).await {
                let mut self_playing = false;
                for (_, player) in room.players() {
                    if player.readiness == nagoya_domain::Readiness::Playing {
                        if player.user_id == user_id {
                            self_playing = true;
                        }
                        push(
                            "UserStateChanged",
                            vec![
                                Value::Int(i64::from(player.user_id.get())),
                                Value::Int(codec::UserStateWire::Playing.as_i64()),
                            ],
                        );
                    }
                }
                push("RoomStateChanged", vec![Value::Int(2)]);
                if self_playing {
                    push("GameplayStarted", Vec::new());
                }
            }
        }
        MultiplayerEvent::MatchAborted { room_id } => {
            if let Ok(room) = service.get_full_room(user_id, *room_id).await {
                for (_, player) in room.players() {
                    push(
                        "UserStateChanged",
                        vec![
                            Value::Int(i64::from(player.user_id.get())),
                            Value::Int(codec::wire_user_state(&room, player).as_i64()),
                        ],
                    );
                }
            }
            push("RoomStateChanged", vec![Value::Int(0)]);
            // GameplayAbortReason: HostAbortedTheMatch = 1.
            push("GameplayAborted", vec![Value::Int(1)]);
        }
        MultiplayerEvent::PlayerFinished {
            user_id: finisher, ..
        } => {
            push(
                "UserStateChanged",
                vec![
                    Value::Int(i64::from(finisher.get())),
                    Value::Int(codec::UserStateWire::FinishedPlay.as_i64()),
                ],
            );
        }
        MultiplayerEvent::MatchCompleted { room_id, .. } => {
            if let Ok(room) = service.get_full_room(user_id, *room_id).await {
                for (_, player) in room.players() {
                    push(
                        "UserStateChanged",
                        vec![
                            Value::Int(i64::from(player.user_id.get())),
                            Value::Int(codec::UserStateWire::Results.as_i64()),
                        ],
                    );
                }
            }
            push("RoomStateChanged", vec![Value::Int(0)]);
            push("ResultsReady", Vec::new());
        }
        MultiplayerEvent::ReturnedToLobby { room_id } => {
            if let Ok(room) = service.get_full_room(user_id, *room_id).await {
                for (_, player) in room.players() {
                    push(
                        "UserStateChanged",
                        vec![
                            Value::Int(i64::from(player.user_id.get())),
                            Value::Int(codec::wire_user_state(&room, player).as_i64()),
                        ],
                    );
                }
            }
            push("RoomStateChanged", vec![Value::Int(0)]);
        }
        MultiplayerEvent::Invited { room_id, from, .. } => {
            let password = service
                .invite_details(*room_id)
                .and_then(|details| details.password)
                .unwrap_or_default();
            push(
                "Invited",
                vec![
                    Value::Int(i64::from(from.get())),
                    Value::Int(room_id.0 as i64),
                    Value::Str(password),
                ],
            );
        }
        MultiplayerEvent::PlaylistItemAdded { item, .. } => {
            push("PlaylistItemAdded", vec![codec::encode_playlist_item(item)]);
        }
        MultiplayerEvent::PlaylistItemChanged { item, .. } => {
            push(
                "PlaylistItemChanged",
                vec![codec::encode_playlist_item(item)],
            );
        }
        MultiplayerEvent::PlaylistItemRemoved { item_id, .. } => {
            push("PlaylistItemRemoved", vec![Value::Int(*item_id as i64)]);
        }
        MultiplayerEvent::Rolled {
            user_id: roller,
            max,
            result,
            ..
        } => {
            let event = codec::MatchEventWire::Roll {
                user_id: roller.get(),
                max: *max,
                result: *result,
            };
            push("MatchEvent", vec![event.encode()]);
        }
        // No lazer hub equivalent (documented): lobby discovery events
        // (the lounge polls REST), live score frames (scores use the
        // REST score endpoints), room chat (not bridged to a social
        // channel) and the stable loading barrier.
        MultiplayerEvent::RoomCreated { .. }
        | MultiplayerEvent::RoomClosed { .. }
        | MultiplayerEvent::ScoreUpdated { .. }
        | MultiplayerEvent::ChatMessage { .. }
        | MultiplayerEvent::AllPlayersLoaded { .. } => {}
    }
    out
}
