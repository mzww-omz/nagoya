//! Match lifecycle, room chat, connection handling, cleanup and
//! durable result queries — a second `impl MultiplayerService` block
//! (the service struct and room/membership operations live in
//! [`crate::service`]).

use nagoya_domain::{
    MatchPhase, MatchResult, MultiplayerRoom, Readiness, RoomChatMessage, RoomId, SlotScore,
    SlotState, Timestamp, UserId,
};

use crate::events::{NewRoomEvent, RoomEventDetail, RoomEventType};
use crate::ports::{NewMatchResult, NewRoomChatMessage};
use crate::router::MultiplayerEvent;
use crate::service::{BucketKind, MultiplayerError, MultiplayerService};

impl MultiplayerService {
    // --- match lifecycle ------------------------------------------------

    /// Start the match: `Idle → Countdown`. Host only. Requires a
    /// selected beatmap and (per `config.require_all_ready`) all
    /// occupied slots ready with the beatmap. Returns the time play
    /// begins.
    pub async fn start_match(
        &self,
        actor: UserId,
        room_id: RoomId,
        now: Timestamp,
    ) -> Result<Timestamp, MultiplayerError> {
        self.load_user(actor).await?;
        let (participants, starts_at, countdown_id, room_kind, playlist_item_id, detail) = {
            let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            let Some(room) = inner.rooms.get_mut(&room_id) else {
                return Err(MultiplayerError::NotFound);
            };
            if room.host != actor {
                return Err(MultiplayerError::NotHost);
            }
            if room.phase != MatchPhase::Idle {
                return Err(MultiplayerError::InvalidTransition(
                    "the match can only be started from idle",
                ));
            }
            if room.settings.beatmap_id.is_none() {
                return Err(MultiplayerError::NoBeatmapSelected);
            }
            if room.player_count() == 0 {
                return Err(MultiplayerError::InvalidTransition(
                    "cannot start an empty room",
                ));
            }
            if self.config.require_all_ready && !room.all_ready() {
                return Err(MultiplayerError::PlayersNotReady);
            }
            let starts_at = now.add_seconds(self.config.countdown_seconds);
            room.phase = MatchPhase::Countdown;
            let countdown_id = room.next_countdown_id;
            room.next_countdown_id = room.next_countdown_id.wrapping_add(1).max(1);
            room.countdown = Some(nagoya_domain::MatchCountdown {
                id: countdown_id,
                requested_at: now,
                starts_at,
            });
            room.last_activity = now;
            let participants = room.participant_ids();
            let room_kind = room.settings.kind;
            let playlist_item_id = room.current_item_id;
            let detail = Self::match_started_detail(room);
            (
                participants,
                starts_at,
                countdown_id,
                room_kind,
                playlist_item_id,
                detail,
            )
        };
        self.router.deliver(
            &participants,
            MultiplayerEvent::MatchCountdownStarted {
                room_id,
                starts_at,
                countdown_id,
            },
        );
        if room_kind == nagoya_domain::RoomKind::Realtime {
            self.log_room_event(NewRoomEvent {
                room_id,
                event_type: RoomEventType::GameStarted,
                playlist_item_id,
                user_id: None,
                detail: Some(RoomEventDetail::MatchStarted(detail)),
                created_at: now,
            })
            .await;
        }
        Ok(starts_at)
    }

    /// Advance all countdowns whose start time has elapsed (system
    /// operation, called by the maintenance task). Returns the number
    /// of matches that began play. This is the path that enforces the
    /// scheduled countdown deadline (`countdown.starts_at`).
    pub async fn tick_countdowns(&self, now: Timestamp) -> Result<u32, MultiplayerError> {
        let due: Vec<RoomId> = {
            let inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            inner
                .rooms
                .values()
                .filter(|room| {
                    room.phase == MatchPhase::Countdown
                        && room
                            .countdown
                            .is_some_and(|c| now.unix() >= c.starts_at.unix())
                })
                .map(|room| room.id)
                .collect()
        };
        let mut begun = 0;
        for room_id in due {
            if self.begin_play(room_id, now).await? {
                begun += 1;
            }
        }
        Ok(begun)
    }

    /// Begin play: `Countdown → Playing`. System operation — called by
    /// gateways (the stable gateway begins play immediately on
    /// MATCH_START, per the documented wire behavior) or by the
    /// maintenance task via [`MultiplayerService::tick_countdowns`],
    /// which enforces the scheduled countdown deadline.
    ///
    /// `now` is the **actual** transition time and is recorded as the
    /// match's `started_at`; the scheduled deadline stays in the
    /// separate `countdown.starts_at` field. (Previously the stable
    /// gateway passed the future deadline as `now`, so a fast finish
    /// could record `ended_at < started_at`.)
    ///
    /// Occupied slots with the beatmap start playing; slots without it
    /// become `NoMap` (terminal). Returns whether the transition
    /// happened.
    pub async fn begin_play(
        &self,
        room_id: RoomId,
        now: Timestamp,
    ) -> Result<bool, MultiplayerError> {
        let (participants, transitioned) = {
            let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            let Some(room) = inner.rooms.get_mut(&room_id) else {
                return Err(MultiplayerError::NotFound);
            };
            if room.phase != MatchPhase::Countdown {
                return Ok(false);
            }
            if room.countdown.is_none() {
                return Ok(false);
            }
            room.phase = MatchPhase::Playing;
            room.started_at = Some(now);
            room.countdown = None;
            // A new round: the loading barrier has not been released.
            room.loading_released = false;
            // Non-freemod rooms enforce the required mods on every slot.
            let required = room.settings.required_mods.clone();
            let freemod = room.settings.freemod;
            for slot in room.slots.iter_mut() {
                if let SlotState::Occupied(player) = slot {
                    if !freemod {
                        player.mods = required.clone();
                    }
                    player.readiness = if player.has_beatmap {
                        Readiness::Playing
                    } else {
                        Readiness::NoMap
                    };
                    player.loaded = false;
                    player.live_score = None;
                }
            }
            room.last_activity = now;
            let participants = room.participant_ids();
            (participants, true)
        };
        if transitioned {
            self.router.deliver(
                &participants,
                MultiplayerEvent::MatchStarted {
                    room_id,
                    started_at: now,
                },
            );
            // An all-NoMap play is immediately terminal.
            self.try_finalize(room_id, now).await?;
        }
        Ok(transitioned)
    }

    /// Abort the countdown or play: `Countdown/Playing → Idle`. Host
    /// only. No result is persisted.
    pub async fn abort_match(
        &self,
        actor: UserId,
        room_id: RoomId,
        now: Timestamp,
    ) -> Result<(), MultiplayerError> {
        self.load_user(actor).await?;
        let (participants, snapshot, room_kind, playlist_item_id) = {
            let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            let Some(room) = inner.rooms.get_mut(&room_id) else {
                return Err(MultiplayerError::NotFound);
            };
            if room.host != actor {
                return Err(MultiplayerError::NotHost);
            }
            if !matches!(room.phase, MatchPhase::Countdown | MatchPhase::Playing) {
                return Err(MultiplayerError::InvalidTransition(
                    "no match in progress to abort",
                ));
            }
            room.phase = MatchPhase::Idle;
            Self::reset_slots_for_idle(room);
            room.last_activity = now;
            let participants = room.participant_ids();
            let snapshot = room.snapshot();
            let room_kind = room.settings.kind;
            let playlist_item_id = room.current_item_id;
            inner.pending_results.remove(&room_id);
            (participants, snapshot, room_kind, playlist_item_id)
        };
        self.router
            .deliver(&participants, MultiplayerEvent::MatchAborted { room_id });
        self.router.deliver(
            &participants,
            MultiplayerEvent::RoomUpdated {
                room: snapshot.clone(),
            },
        );
        self.router
            .deliver_lobby(MultiplayerEvent::RoomUpdated { room: snapshot });
        if room_kind == nagoya_domain::RoomKind::Realtime {
            self.log_room_event(NewRoomEvent {
                room_id,
                event_type: RoomEventType::GameAborted,
                playlist_item_id,
                user_id: None,
                detail: None,
                created_at: now,
            })
            .await;
        }
        Ok(())
    }

    /// Submit a live score. Own slot only, playing phase, playing
    /// readiness. Exact duplicate reports are idempotent (no event).
    /// Returns `Ok(true)` when the score was recorded and a
    /// `ScoreUpdated` event was emitted, `Ok(false)` for an exact
    /// duplicate (idempotent, no event) — gateways use this to keep
    /// their raw-frame relay queues aligned with the events.
    pub async fn submit_score(
        &self,
        actor: UserId,
        room_id: RoomId,
        score: SlotScore,
        now: Timestamp,
    ) -> Result<bool, MultiplayerError> {
        self.load_user(actor).await?;
        if !score.validate() {
            return Err(MultiplayerError::InvalidScore);
        }
        let (participants, recorded) = {
            let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            let Some(room) = inner.rooms.get_mut(&room_id) else {
                return Err(MultiplayerError::NotFound);
            };
            // Authorization before state: non-participants get NotInRoom
            // regardless of phase.
            if room.slot_of(actor).is_none() {
                return Err(MultiplayerError::NotInRoom);
            }
            if !room.phase.accepts_scores() {
                return Err(MultiplayerError::InvalidTransition(
                    "scores are only accepted during play",
                ));
            }
            let Some(player) = room.player_mut(actor) else {
                return Err(MultiplayerError::NotInRoom);
            };
            if player.readiness != Readiness::Playing {
                return Err(MultiplayerError::InvalidTransition(
                    "only playing slots can submit scores",
                ));
            }
            if player.live_score == Some(score) {
                (room.participant_ids(), false)
            } else {
                player.live_score = Some(score);
                room.last_activity = now;
                (room.participant_ids(), true)
            }
        };
        if recorded {
            self.router.deliver(
                &participants,
                MultiplayerEvent::ScoreUpdated {
                    room_id,
                    user_id: actor,
                    score,
                },
            );
        }
        Ok(recorded)
    }

    /// Mark the actor's play as finished. Playing phase only. When no
    /// non-terminal players remain, the match finalizes and the result
    /// is persisted.
    pub async fn player_finished(
        &self,
        actor: UserId,
        room_id: RoomId,
        now: Timestamp,
    ) -> Result<Option<MatchResult>, MultiplayerError> {
        self.set_terminal(actor, room_id, Readiness::Finished, now)
            .await
    }

    /// Mark the actor's play as failed (including client-reported
    /// failure). Playing phase only.
    pub async fn player_failed(
        &self,
        actor: UserId,
        room_id: RoomId,
        now: Timestamp,
    ) -> Result<Option<MatchResult>, MultiplayerError> {
        self.set_terminal(actor, room_id, Readiness::Failed, now)
            .await
    }

    /// Mark the actor's play as skipped. Playing phase only.
    pub async fn player_skipped(
        &self,
        actor: UserId,
        room_id: RoomId,
        now: Timestamp,
    ) -> Result<Option<MatchResult>, MultiplayerError> {
        self.set_terminal(actor, room_id, Readiness::Skipped, now)
            .await
    }

    /// Report having no beatmap. While idle this clears beatmap
    /// availability and marks the slot `NoMap` so gateways serialize
    /// the no-map status byte (community-verified bancho.py
    /// `MatchNoBeatmap` sets the slot status to no-map); during play
    /// the slot becomes `NoMap` (terminal). Any other phase rejects
    /// the report, and a rejected report never mutates state
    /// (validation happens before mutation).
    pub async fn player_no_map(
        &self,
        actor: UserId,
        room_id: RoomId,
        now: Timestamp,
    ) -> Result<Option<MatchResult>, MultiplayerError> {
        self.load_user(actor).await?;
        let (participants, slot, in_play) = {
            let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            let Some(room) = inner.rooms.get_mut(&room_id) else {
                return Err(MultiplayerError::NotFound);
            };
            let Some(slot) = room.slot_of(actor) else {
                return Err(MultiplayerError::NotInRoom);
            };
            match room.phase {
                MatchPhase::Idle => {
                    let Some(player) = room.player_mut(actor) else {
                        return Err(MultiplayerError::NotInRoom);
                    };
                    player.has_beatmap = false;
                    // No-map readiness while idle: gateways serialize
                    // the no-map status byte (16), matching the
                    // community-verified reference where the no-beatmap
                    // packet sets the slot status to no-map.
                    player.readiness = Readiness::NoMap;
                    room.last_activity = now;
                    (room.participant_ids(), slot, false)
                }
                MatchPhase::Playing => {
                    let Some(player) = room.player_mut(actor) else {
                        return Err(MultiplayerError::NotInRoom);
                    };
                    // Validate before mutating: a rejected report must
                    // leave the slot untouched.
                    if player.readiness != Readiness::Playing {
                        return Err(MultiplayerError::InvalidTransition(
                            "only playing slots can report no beatmap during play",
                        ));
                    }
                    player.has_beatmap = false;
                    player.readiness = Readiness::NoMap;
                    room.last_activity = now;
                    (room.participant_ids(), slot, true)
                }
                _ => {
                    return Err(MultiplayerError::InvalidTransition(
                        "no-beatmap reports are only accepted while idle or during play",
                    ));
                }
            }
        };
        self.router.deliver(
            &participants,
            MultiplayerEvent::SlotUpdated { room_id, slot },
        );
        if in_play {
            self.router.deliver(
                &participants,
                MultiplayerEvent::PlayerFinished {
                    room_id,
                    user_id: actor,
                    readiness: Readiness::NoMap,
                },
            );
            return self.try_finalize(room_id, now).await;
        }
        Ok(None)
    }

    async fn set_terminal(
        &self,
        actor: UserId,
        room_id: RoomId,
        readiness: Readiness,
        now: Timestamp,
    ) -> Result<Option<MatchResult>, MultiplayerError> {
        self.load_user(actor).await?;
        let (participants, already_terminal) = {
            let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            let Some(room) = inner.rooms.get_mut(&room_id) else {
                return Err(MultiplayerError::NotFound);
            };
            // Authorization before state.
            if room.slot_of(actor).is_none() {
                return Err(MultiplayerError::NotInRoom);
            }
            if room.phase != MatchPhase::Playing {
                return Err(MultiplayerError::InvalidTransition(
                    "terminal states are only set during play",
                ));
            }
            let Some(player) = room.player_mut(actor) else {
                return Err(MultiplayerError::NotInRoom);
            };
            if player.readiness != Readiness::Playing {
                // Duplicate terminal reports are idempotent.
                if player.readiness == readiness {
                    (room.participant_ids(), true)
                } else {
                    return Err(MultiplayerError::InvalidTransition(
                        "the slot is already in a different terminal state",
                    ));
                }
            } else {
                player.readiness = readiness;
                room.last_activity = now;
                (room.participant_ids(), false)
            }
        };
        if !already_terminal {
            self.router.deliver(
                &participants,
                MultiplayerEvent::PlayerFinished {
                    room_id,
                    user_id: actor,
                    readiness,
                },
            );
        }
        self.try_finalize(room_id, now).await
    }

    /// Return to the lobby: `Results → Idle`. Host only. Slot play
    /// state resets; players keep their slots and beatmap availability.
    pub async fn return_to_lobby(
        &self,
        actor: UserId,
        room_id: RoomId,
        now: Timestamp,
    ) -> Result<(), MultiplayerError> {
        self.load_user(actor).await?;
        let (participants, snapshot) = {
            let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            let Some(room) = inner.rooms.get_mut(&room_id) else {
                return Err(MultiplayerError::NotFound);
            };
            if room.host != actor {
                return Err(MultiplayerError::NotHost);
            }
            if room.phase != MatchPhase::Results {
                return Err(MultiplayerError::InvalidTransition(
                    "can only return to lobby from results",
                ));
            }
            room.phase = MatchPhase::Idle;
            Self::reset_slots_for_idle(room);
            room.last_activity = now;
            let participants = room.participant_ids();
            let snapshot = room.snapshot();
            inner.pending_results.remove(&room_id);
            (participants, snapshot)
        };
        self.router
            .deliver(&participants, MultiplayerEvent::ReturnedToLobby { room_id });
        self.router.deliver(
            &participants,
            MultiplayerEvent::RoomUpdated {
                room: snapshot.clone(),
            },
        );
        self.router
            .deliver_lobby(MultiplayerEvent::RoomUpdated { room: snapshot });
        Ok(())
    }

    /// Finalize a match when every occupied slot is terminal:
    /// `Playing → Results`, persist the result transactionally, and
    /// deliver `MatchCompleted`. Forfeit entries of players removed
    /// mid-play (retained on the room) are included; a room emptied
    /// by a final mid-play departure finalizes from those retained
    /// entries alone. Returns the persisted result when the match
    /// finalized in this call.
    pub(crate) async fn try_finalize(
        &self,
        room_id: RoomId,
        now: Timestamp,
    ) -> Result<Option<MatchResult>, MultiplayerError> {
        let (participants, new_result, room_kind, playlist_item_id) = {
            let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            let Some(room) = inner.rooms.get_mut(&room_id) else {
                return Ok(None);
            };
            // A room emptied by a final mid-play departure has no
            // occupied slots left; its retained forfeit entries still
            // constitute a complete result.
            let all_done = room.all_terminal() || (room.is_empty() && !room.forfeited.is_empty());
            if room.phase != MatchPhase::Playing || !all_done {
                return Ok(None);
            }
            let entries = Self::build_entries(room);
            room.forfeited.clear();
            let new_result = NewMatchResult {
                room_id,
                room_name: room.settings.name.clone(),
                ruleset: room.settings.ruleset,
                beatmap_id: room.settings.beatmap_id,
                team_mode: room.settings.team_mode,
                win_condition: room.settings.win_condition,
                started_at: room.started_at.unwrap_or(now),
                ended_at: now,
                entries,
            };
            room.phase = MatchPhase::Results;
            room.last_activity = now;
            let participants = room.participant_ids();
            let room_kind = room.settings.kind;
            let playlist_item_id = room.current_item_id;
            inner.pending_results.insert(room_id, new_result.clone());
            (participants, new_result, room_kind, playlist_item_id)
        };
        match self.repo.record_match_result(&new_result).await {
            Ok(result) => {
                {
                    let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
                    inner.pending_results.remove(&room_id);
                }
                self.router.deliver(
                    &participants,
                    MultiplayerEvent::MatchCompleted {
                        room_id,
                        result: result.clone(),
                    },
                );
                if room_kind == nagoya_domain::RoomKind::Realtime {
                    self.log_room_event(NewRoomEvent {
                        room_id,
                        event_type: RoomEventType::GameCompleted,
                        playlist_item_id,
                        user_id: None,
                        detail: None,
                        created_at: now,
                    })
                    .await;
                }
                Ok(Some(result))
            }
            Err(err) => {
                // The result is retained as pending and retried by
                // cleanup; the room stays in Results (documented).
                tracing::warn!(
                    ?err,
                    %room_id,
                    "match result persistence failed; retained as pending"
                );
                Err(MultiplayerError::Storage(err))
            }
        }
    }

    // --- chat ------------------------------------------------------------

    /// Send a room chat message. Participants only; rate-limited,
    /// length-bounded, persisted with retention enforcement, and
    /// delivered to all participants' online sessions.
    pub async fn send_chat(
        &self,
        actor: UserId,
        room_id: RoomId,
        content: &str,
        now: Timestamp,
    ) -> Result<RoomChatMessage, MultiplayerError> {
        let user = self.load_user(actor).await?;
        self.check_rate(actor, BucketKind::Chat)?;
        let trimmed = content.trim();
        if trimmed.is_empty() {
            return Err(MultiplayerError::Empty);
        }
        if trimmed.chars().count() > self.config.chat_max_len {
            return Err(MultiplayerError::TooLong {
                max: self.config.chat_max_len,
            });
        }
        let participants = {
            let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            let Some(room) = inner.rooms.get_mut(&room_id) else {
                return Err(MultiplayerError::NotFound);
            };
            if room.slot_of(actor).is_none() {
                return Err(MultiplayerError::NotInRoom);
            }
            room.last_activity = now;
            room.participant_ids()
        };
        let message = self
            .repo
            .add_room_chat_message(&NewRoomChatMessage {
                room_id,
                sender_id: actor,
                content: trimmed.to_owned(),
                sent_at: now,
            })
            .await?;
        let _ = self
            .repo
            .prune_room_chat(room_id, self.config.chat_history_limit)
            .await;
        self.router.deliver(
            &participants,
            MultiplayerEvent::ChatMessage {
                message: message.clone(),
                sender_name: user.username.to_string(),
            },
        );
        Ok(message)
    }

    /// Room chat history. Participants and moderators only.
    pub async fn chat_history(
        &self,
        actor: UserId,
        room_id: RoomId,
        limit: u32,
        since: Option<u64>,
    ) -> Result<Vec<RoomChatMessage>, MultiplayerError> {
        let is_moderator = self.is_moderator(actor).await?;
        {
            let inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            let Some(room) = inner.rooms.get(&room_id) else {
                return Err(MultiplayerError::NotFound);
            };
            if !is_moderator && room.slot_of(actor).is_none() {
                return Err(MultiplayerError::NotInRoom);
            }
        }
        Ok(self
            .repo
            .room_chat_messages(room_id, limit.min(500), since)
            .await?)
    }

    // --- connection lifecycle ---------------------------------------------

    /// Mark a user disconnected in their room (system operation, called
    /// by gateways when the user's last session ends). The slot is kept
    /// for the reconnect grace period. Host ownership migrates
    /// immediately to the lowest-index remaining player; when no other
    /// player remains, ownership is unchanged until cleanup.
    pub async fn player_disconnected(
        &self,
        user_id: UserId,
        now: Timestamp,
    ) -> Result<(), MultiplayerError> {
        let (room_id, participants, new_host, slot, room_kind) = {
            let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            let Some(room_id) = inner.user_room.get(&user_id).copied() else {
                return Ok(());
            };
            let Some(room) = inner.rooms.get_mut(&room_id) else {
                return Ok(());
            };
            let Some(slot) = room.slot_of(user_id) else {
                return Ok(());
            };
            let Some(player) = room.player_mut(user_id) else {
                return Ok(());
            };
            if !player.connected {
                return Ok(());
            }
            player.connected = false;
            player.disconnected_at = Some(now);
            let mut new_host = None;
            if room.host == user_id {
                if let Some(next) = room.next_host(Some(user_id)) {
                    room.host = next;
                    new_host = Some(next);
                }
            }
            let participants = room.participant_ids();
            let room_kind = room.settings.kind;
            (room_id, participants, new_host, slot, room_kind)
        };
        // Host transfer notification before the slot update, so the new
        // host receives the transfer packet (S50) before the updated
        // match snapshot (S26) — same ordering rule as leave_room.
        if let Some(new_host) = new_host {
            self.router.deliver(
                &participants,
                MultiplayerEvent::HostChanged {
                    room_id,
                    old_host: Some(user_id),
                    new_host,
                },
            );
        }
        self.router.deliver(
            &participants,
            MultiplayerEvent::SlotUpdated { room_id, slot },
        );
        if let Some(new_host) = new_host {
            if room_kind == nagoya_domain::RoomKind::Realtime {
                self.log_room_event(NewRoomEvent {
                    room_id,
                    event_type: RoomEventType::HostChanged,
                    playlist_item_id: None,
                    user_id: Some(new_host),
                    detail: None,
                    created_at: now,
                })
                .await;
            }
        }
        Ok(())
    }

    /// Mark a user reconnected in their room (system operation). The
    /// slot kept during the grace period becomes active again. A
    /// reconnect after `reconnect_grace_seconds` has elapsed since the
    /// disconnect is rejected (the slot is due for cleanup removal);
    /// previously a late reconnect succeeded whenever cleanup had not
    /// run yet.
    pub async fn player_reconnected(
        &self,
        user_id: UserId,
        now: Timestamp,
    ) -> Result<(), MultiplayerError> {
        let (room_id, participants, slot) = {
            let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            let Some(room_id) = inner.user_room.get(&user_id).copied() else {
                return Ok(());
            };
            let Some(room) = inner.rooms.get_mut(&room_id) else {
                return Ok(());
            };
            let Some(slot) = room.slot_of(user_id) else {
                return Ok(());
            };
            let Some(player) = room.player_mut(user_id) else {
                return Ok(());
            };
            if player.connected {
                return Ok(());
            }
            if player
                .disconnected_at
                .is_some_and(|at| now.unix() - at.unix() >= self.config.reconnect_grace_seconds)
            {
                return Err(MultiplayerError::InvalidTransition(
                    "the reconnect grace period has elapsed",
                ));
            }
            player.connected = true;
            player.disconnected_at = None;
            room.last_activity = now;
            let participants = room.participant_ids();
            (room_id, participants, slot)
        };
        self.router.deliver(
            &participants,
            MultiplayerEvent::SlotUpdated { room_id, slot },
        );
        Ok(())
    }

    // --- cleanup ------------------------------------------------------------

    /// Periodic cleanup (system operation, called by the maintenance
    /// task):
    ///
    /// - removes players disconnected past the reconnect grace period
    ///   (with host migration; mid-play removals forfeit and may
    ///   finalize the match),
    /// - closes rooms idle past `max_room_age_seconds`,
    /// - closes empty rooms past `empty_room_ttl_seconds`,
    /// - retries persistence of pending match results.
    pub async fn cleanup(
        &self,
        now: Timestamp,
    ) -> Result<crate::service::CleanupReport, MultiplayerError> {
        let mut report = crate::service::CleanupReport::default();
        let grace = self.config.reconnect_grace_seconds;
        let max_age = self.config.max_room_age_seconds;
        let empty_ttl = self.config.empty_room_ttl_seconds;

        enum Action {
            RemovePlayer(UserId),
            CloseRoom,
        }

        // Collect room IDs to avoid holding the lock across awaits.
        let room_ids: Vec<RoomId> = {
            let inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            inner.rooms.keys().copied().collect()
        };

        for room_id in room_ids {
            let mut actions: Vec<Action> = Vec::new();
            {
                let inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
                let Some(room) = inner.rooms.get(&room_id) else {
                    continue;
                };
                let expired: Vec<UserId> = room
                    .players()
                    .iter()
                    .filter(|(_, p)| {
                        !p.connected
                            && p.disconnected_at
                                .is_some_and(|at| now.unix() - at.unix() >= grace)
                    })
                    .map(|(_, p)| p.user_id)
                    .collect();
                for user_id in expired {
                    actions.push(Action::RemovePlayer(user_id));
                }
                if now.unix() - room.last_activity.unix() >= max_age {
                    actions.push(Action::CloseRoom);
                }
                if room.is_empty()
                    && room
                        .empty_since
                        .is_some_and(|at| now.unix() - at.unix() >= empty_ttl)
                {
                    actions.push(Action::CloseRoom);
                }
            }

            for action in actions {
                match action {
                    Action::CloseRoom => {
                        let (participants, name, room_kind) = {
                            let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
                            let Some(room) = inner.rooms.get(&room_id) else {
                                continue;
                            };
                            let participants = room.participant_ids();
                            let name = room.settings.name.clone();
                            let room_kind = room.settings.kind;
                            for user_id in &participants {
                                inner.user_room.remove(user_id);
                            }
                            inner.rooms.remove(&room_id);
                            inner.pending_results.remove(&room_id);
                            (participants, name, room_kind)
                        };
                        let _ = self.repo.delete_room_chat(room_id).await;
                        self.router.deliver(
                            &participants,
                            MultiplayerEvent::RoomClosed {
                                room_id,
                                name: name.clone(),
                            },
                        );
                        self.router
                            .deliver_lobby(MultiplayerEvent::RoomClosed { room_id, name });
                        if room_kind == nagoya_domain::RoomKind::Realtime {
                            self.log_room_event(NewRoomEvent {
                                room_id,
                                event_type: RoomEventType::RoomDisbanded,
                                playlist_item_id: None,
                                user_id: None,
                                detail: None,
                                created_at: now,
                            })
                            .await;
                        }
                        report.closed_rooms += 1;
                    }
                    Action::RemovePlayer(user_id) => {
                        // Reuse leave semantics (forfeit + migration +
                        // empty close).
                        match self.leave_room(user_id, room_id, now).await {
                            Ok(_) => report.removed_disconnected += 1,
                            Err(MultiplayerError::NotFound | MultiplayerError::NotInRoom) => {}
                            Err(err) => {
                                tracing::warn!(
                                    ?err,
                                    %room_id,
                                    %user_id,
                                    "cleanup removal failed"
                                );
                            }
                        }
                    }
                }
            }
        }

        // Retry pending result persistence.
        let pending: Vec<(RoomId, NewMatchResult)> = {
            let inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            inner
                .pending_results
                .iter()
                .map(|(id, result)| (*id, result.clone()))
                .collect()
        };
        for (room_id, new_result) in pending {
            match self.repo.record_match_result(&new_result).await {
                Ok(result) => {
                    let (participants, room_kind, playlist_item_id) = {
                        let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
                        inner.pending_results.remove(&room_id);
                        let room = inner.rooms.get(&room_id);
                        (
                            room.map(MultiplayerRoom::participant_ids)
                                .unwrap_or_default(),
                            room.map(|room| room.settings.kind),
                            room.and_then(|room| room.current_item_id),
                        )
                    };
                    self.router.deliver(
                        &participants,
                        MultiplayerEvent::MatchCompleted { room_id, result },
                    );
                    if room_kind == Some(nagoya_domain::RoomKind::Realtime) {
                        self.log_room_event(NewRoomEvent {
                            room_id,
                            event_type: RoomEventType::GameCompleted,
                            playlist_item_id,
                            user_id: None,
                            detail: None,
                            created_at: now,
                        })
                        .await;
                    }
                    report.flushed_results += 1;
                }
                Err(err) => {
                    tracing::warn!(?err, %room_id, "pending match result flush failed");
                    report.failed_result_flushes += 1;
                }
            }
        }
        Ok(report)
    }

    // --- results queries (durable) ------------------------------------------

    /// A persisted match result by ID.
    pub async fn match_result(&self, id: u64) -> Result<Option<MatchResult>, MultiplayerError> {
        Ok(self.repo.find_match_result(id).await?)
    }

    /// The match results played in a room, newest first.
    pub async fn room_match_results(
        &self,
        room_id: RoomId,
        limit: u32,
    ) -> Result<Vec<MatchResult>, MultiplayerError> {
        Ok(self.repo.list_room_match_results(room_id, limit).await?)
    }

    /// The match results a user participated in, newest first.
    pub async fn user_match_results(
        &self,
        user_id: UserId,
        limit: u32,
    ) -> Result<Vec<MatchResult>, MultiplayerError> {
        Ok(self.repo.list_user_match_results(user_id, limit).await?)
    }
}
