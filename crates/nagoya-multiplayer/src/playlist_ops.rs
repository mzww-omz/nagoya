//! Playlist, countdown, roll and gateway-support operations (v0.7.0).
//!
//! These extend the shared [`MultiplayerService`] with the
//! protocol-independent capabilities the lazer gateway needs (playlist
//! items, queue modes, named countdowns, rolls) without introducing a
//! separate lazer domain model: the stable gateway keeps using the
//! original single-beatmap operations, and both gateways translate into
//! this one service (project requirements §8, §11; ADR-0016).
//!
//! All rules are enforced here, once: host/owner authorization, phase
//! restrictions, bounds and validation. Gateways only map wire types.

use std::sync::atomic::Ordering;

use nagoya_domain::{
    BeatmapId, MatchPhase, MultiplayerRoom, PlaylistError, PlaylistItem, RoomId, RoomSettings,
    RoomState, SlotState, Timestamp, UserId, MAX_SLOTS,
};

use crate::events::{NewRoomEvent, RoomEventType};
use crate::router::MultiplayerEvent;
use crate::service::{BucketKind, MultiplayerError, MultiplayerService};

/// The details an invitee needs to join a room directly (the lazer
/// `Invited` callback carries the room password). Returned only for
/// rooms that actually sent an invite — the router's `Invited` event
/// delivery to the invitee is the authorization for this read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InviteDetails {
    /// The room name.
    pub name: String,
    /// The room password, when the room is private.
    pub password: Option<String>,
}

/// Bounds for player-requested countdowns (project policy).
pub const MAX_COUNTDOWN_SECS: u64 = 3600;
/// Bounds for roll requests (researched upstream range, inclusive).
pub const MIN_ROLL_MAX: u32 = 2;
pub const MAX_ROLL_MAX: u32 = 100;
/// Default roll maximum when the client sends none.
pub const DEFAULT_ROLL_MAX: u32 = 100;

/// Insert a playlist item into a locked room, assigning the
/// server-owned fields (id, order, expiry, played time, owner).
///
/// Shared by [`MultiplayerService::add_playlist_item`] (in-room adds,
/// which notify participants) and
/// [`MultiplayerService::create_room_with_playlist`] (creation-time
/// items, which must not emit per-item events — see there). All
/// host/phase/capacity rules are enforced here, once.
fn insert_playlist_item_locked(
    room: &mut MultiplayerRoom,
    actor: UserId,
    mut item: PlaylistItem,
    now: Timestamp,
) -> Result<PlaylistItem, MultiplayerError> {
    item.validate()?;
    if let Some(attempts) = item.max_attempts {
        if attempts == 0 || attempts > RoomSettings::MAX_ATTEMPTS_LIMIT {
            return Err(PlaylistError::BadMaxAttempts.into());
        }
    }
    if room.host != actor {
        return Err(MultiplayerError::NotHost);
    }
    if room.state != RoomState::Open || room.phase != MatchPhase::Idle {
        return Err(MultiplayerError::InvalidTransition(
            "playlist items can only be added while the room is open and idle",
        ));
    }
    if room.playlist.len() >= PlaylistItem::MAX_ITEMS_PER_ROOM {
        return Err(PlaylistError::TooManyItems {
            max: PlaylistItem::MAX_ITEMS_PER_ROOM,
        }
        .into());
    }
    let id = room.next_playlist_item_id;
    room.next_playlist_item_id = room.next_playlist_item_id.wrapping_add(1).max(1);
    let order = room
        .playlist
        .iter()
        .map(|existing| existing.playlist_order)
        .max()
        .unwrap_or(0)
        .saturating_add(1);
    item.id = id;
    item.owner_id = actor;
    item.created_at = now;
    item.playlist_order = order;
    item.expired = false;
    item.played_at = None;
    if room.current_item_id.is_none() {
        room.current_item_id = Some(id);
        if room.settings.beatmap_id.is_none() {
            room.settings.beatmap_id = Some(item.beatmap_id);
            room.settings.ruleset = item.ruleset;
        }
    }
    room.playlist.push(item.clone());
    room.last_activity = now;
    Ok(item)
}

impl MultiplayerService {
    // --- playlist items -------------------------------------------------

    /// Add a playlist item to a room. Host only, idle phase. The item
    /// id, order and expiry are server-assigned; client-supplied values
    /// for them are ignored. When the room has no current item and no
    /// selected beatmap, the new item becomes current and selects its
    /// beatmap (keeping the stable single-beatmap invariant intact).
    pub async fn add_playlist_item(
        &self,
        actor: UserId,
        room_id: RoomId,
        item: PlaylistItem,
        now: Timestamp,
    ) -> Result<PlaylistItem, MultiplayerError> {
        self.load_user(actor).await?;
        let (participants, stored, snapshot) = {
            let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            let Some(room) = inner.rooms.get_mut(&room_id) else {
                return Err(MultiplayerError::NotFound);
            };
            let stored = insert_playlist_item_locked(room, actor, item, now)?;
            let participants = room.participant_ids();
            let snapshot = room.snapshot();
            (participants, stored, snapshot)
        };
        self.router.deliver(
            &participants,
            MultiplayerEvent::PlaylistItemAdded {
                room_id,
                item: stored.clone(),
            },
        );
        self.router
            .deliver_lobby(MultiplayerEvent::RoomUpdated { room: snapshot });
        Ok(stored)
    }

    /// Create a room together with its initial playlist items, as one
    /// atomic operation.
    ///
    /// Creation-time items are inserted **without** per-item realtime
    /// events: the creating client receives the full room snapshot as
    /// the operation response, and upstream clients apply `PlaylistItemAdded`
    /// pushes that arrive while the create invocation is in flight on
    /// top of that snapshot once the join completes — delivering both
    /// would duplicate the items client-side. (Observed 2026-12-21
    /// against the actual lazer client: duplicate IDs made
    /// `MultiplayerRoom.CurrentPlaylistItem`'s `Single(...)` throw
    /// "Sequence contains more than one matching element", crashing the
    /// client.) No other participants exist at creation time, so no
    /// realtime notification is lost; the lobby still receives the
    /// single `RoomCreated` event.
    ///
    /// All items are validated before the room is created, so a
    /// rejected item never leaves a partially-initialized room behind.
    pub async fn create_room_with_playlist(
        &self,
        actor: UserId,
        settings: RoomSettings,
        items: Vec<PlaylistItem>,
        now: Timestamp,
    ) -> Result<MultiplayerRoom, MultiplayerError> {
        self.load_user(actor).await?;
        self.check_rate(actor, BucketKind::Create)?;
        settings.validate()?;
        if items.len() > PlaylistItem::MAX_ITEMS_PER_ROOM {
            return Err(PlaylistError::TooManyItems {
                max: PlaylistItem::MAX_ITEMS_PER_ROOM,
            }
            .into());
        }
        // Validate every item up front: insertion below is infallible
        // for a fresh room (host matches, open + idle, capacity OK).
        for item in &items {
            let mut probe = item.clone();
            probe.validate()?;
            if let Some(attempts) = probe.max_attempts {
                if attempts == 0 || attempts > RoomSettings::MAX_ATTEMPTS_LIMIT {
                    return Err(PlaylistError::BadMaxAttempts.into());
                }
            }
        }
        let (room, snapshot) = {
            let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            if inner.rooms.len() >= self.config.max_rooms {
                return Err(MultiplayerError::CapacityReached);
            }
            if let Some(existing) = inner.user_room.get(&actor) {
                return Err(MultiplayerError::AlreadyInRoom(*existing));
            }
            let id = RoomId(self.next_room_id.fetch_add(1, Ordering::Relaxed));
            let mut room = MultiplayerRoom::new(id, actor, settings, now);
            for item in items {
                insert_playlist_item_locked(&mut room, actor, item, now)?;
            }
            let snapshot = room.snapshot();
            inner.user_room.insert(actor, id);
            inner.rooms.insert(id, room.clone());
            (room, snapshot)
        };
        self.router
            .deliver_lobby(MultiplayerEvent::RoomCreated { room: snapshot });
        if room.settings.kind == nagoya_domain::RoomKind::Realtime {
            self.log_room_event(NewRoomEvent {
                room_id: room.id,
                event_type: RoomEventType::RoomCreated,
                playlist_item_id: None,
                user_id: Some(actor),
                detail: None,
                created_at: now,
            })
            .await;
            self.log_room_event(NewRoomEvent {
                room_id: room.id,
                event_type: RoomEventType::PlayerJoined,
                playlist_item_id: None,
                user_id: Some(actor),
                detail: None,
                created_at: now,
            })
            .await;
        }
        Ok(room)
    }

    /// Edit a playlist item. The item owner or the room host may edit;
    /// the item must exist and not be expired, and the room must be
    /// idle when the edited item is the current one. Server-owned
    /// fields (id, order, expiry, played time, owner) are preserved
    /// from the stored item.
    pub async fn edit_playlist_item(
        &self,
        actor: UserId,
        room_id: RoomId,
        mut item: PlaylistItem,
        now: Timestamp,
    ) -> Result<PlaylistItem, MultiplayerError> {
        self.load_user(actor).await?;
        item.validate()?;
        let (participants, stored, snapshot) = {
            let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            let Some(room) = inner.rooms.get_mut(&room_id) else {
                return Err(MultiplayerError::NotFound);
            };
            let Some(existing) = room.playlist.iter().find(|i| i.id == item.id).cloned() else {
                return Err(MultiplayerError::NotFound);
            };
            if existing.owner_id != actor && room.host != actor {
                return Err(MultiplayerError::NotHost);
            }
            if existing.expired {
                return Err(MultiplayerError::InvalidTransition(
                    "cannot edit an expired playlist item",
                ));
            }
            if room.current_item_id == Some(item.id) && room.phase != MatchPhase::Idle {
                return Err(MultiplayerError::InvalidTransition(
                    "the current playlist item can only be edited while idle",
                ));
            }
            // Server-owned fields are preserved from the stored item.
            item.owner_id = existing.owner_id;
            item.created_at = existing.created_at;
            item.playlist_order = existing.playlist_order;
            item.expired = existing.expired;
            item.played_at = existing.played_at;
            let slot = room
                .playlist
                .iter_mut()
                .find(|i| i.id == item.id)
                .expect("item existence checked above");
            *slot = item.clone();
            if room.current_item_id == Some(item.id) {
                room.settings.beatmap_id = Some(item.beatmap_id);
                room.settings.ruleset = item.ruleset;
            }
            room.last_activity = now;
            let participants = room.participant_ids();
            let snapshot = room.snapshot();
            (participants, item.clone(), snapshot)
        };
        self.router.deliver(
            &participants,
            MultiplayerEvent::PlaylistItemChanged {
                room_id,
                item: stored.clone(),
            },
        );
        self.router
            .deliver_lobby(MultiplayerEvent::RoomUpdated { room: snapshot });
        Ok(stored)
    }

    /// Remove a playlist item. The item owner or the room host may
    /// remove it. The current item cannot be removed while the room is
    /// not idle, nor when it is the only active item; removing the
    /// current item advances the queue to the next active item (and
    /// updates the selected beatmap, keeping the stable invariant).
    pub async fn remove_playlist_item(
        &self,
        actor: UserId,
        room_id: RoomId,
        item_id: u64,
        now: Timestamp,
    ) -> Result<(), MultiplayerError> {
        self.load_user(actor).await?;
        let (participants, snapshot) = {
            let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            let Some(room) = inner.rooms.get_mut(&room_id) else {
                return Err(MultiplayerError::NotFound);
            };
            let Some(existing) = room.playlist.iter().find(|i| i.id == item_id).cloned() else {
                return Err(MultiplayerError::NotFound);
            };
            if existing.owner_id != actor && room.host != actor {
                return Err(MultiplayerError::NotHost);
            }
            let is_current = room.current_item_id == Some(item_id);
            let active_count = room.playlist.iter().filter(|i| !i.expired).count();
            if is_current && room.phase != MatchPhase::Idle {
                return Err(MultiplayerError::InvalidTransition(
                    "the current playlist item cannot be removed during a match",
                ));
            }
            if is_current && active_count <= 1 {
                return Err(MultiplayerError::InvalidTransition(
                    "cannot remove the only active playlist item",
                ));
            }
            room.playlist.retain(|i| i.id != item_id);
            if is_current {
                let next = room
                    .active_items()
                    .first()
                    .map(|item| (item.id, item.beatmap_id, item.ruleset));
                match next {
                    Some((id, beatmap_id, ruleset)) => {
                        room.current_item_id = Some(id);
                        room.settings.beatmap_id = Some(beatmap_id);
                        room.settings.ruleset = ruleset;
                    }
                    None => {
                        room.current_item_id = None;
                        room.settings.beatmap_id = None;
                    }
                }
                // A changed beatmap resets readiness like a host
                // beatmap change does.
                Self::reset_slots_for_beatmap_change(room);
            }
            room.last_activity = now;
            let participants = room.participant_ids();
            let snapshot = room.snapshot();
            (participants, snapshot)
        };
        self.router.deliver(
            &participants,
            MultiplayerEvent::PlaylistItemRemoved { room_id, item_id },
        );
        self.router
            .deliver_lobby(MultiplayerEvent::RoomUpdated { room: snapshot });
        Ok(())
    }

    // --- countdowns -------------------------------------------------------

    /// Start a player-requested match countdown with an explicit
    /// duration. Host only, idle phase, beatmap selected. Returns the
    /// countdown id and its start time.
    pub async fn start_match_countdown(
        &self,
        actor: UserId,
        room_id: RoomId,
        duration_secs: u64,
        now: Timestamp,
    ) -> Result<(u32, Timestamp), MultiplayerError> {
        self.load_user(actor).await?;
        if duration_secs == 0 || duration_secs > MAX_COUNTDOWN_SECS {
            return Err(MultiplayerError::Forbidden(format!(
                "countdown duration must be within 1..={MAX_COUNTDOWN_SECS} seconds"
            )));
        }
        let (participants, countdown_id, starts_at) = {
            let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            let Some(room) = inner.rooms.get_mut(&room_id) else {
                return Err(MultiplayerError::NotFound);
            };
            if room.host != actor {
                return Err(MultiplayerError::NotHost);
            }
            if room.phase != MatchPhase::Idle {
                return Err(MultiplayerError::InvalidTransition(
                    "cannot start a countdown during ongoing play",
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
            let starts_at = now.add_seconds(duration_secs as i64);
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
            (participants, countdown_id, starts_at)
        };
        self.router.deliver(
            &participants,
            MultiplayerEvent::MatchCountdownStarted {
                room_id,
                starts_at,
                countdown_id,
            },
        );
        Ok((countdown_id, starts_at))
    }

    /// Stop a running countdown. Host only. Unknown or already-elapsed
    /// countdowns are a no-op success (idempotent stop).
    pub async fn stop_countdown(
        &self,
        actor: UserId,
        room_id: RoomId,
        countdown_id: u32,
        now: Timestamp,
    ) -> Result<(), MultiplayerError> {
        self.load_user(actor).await?;
        let participants = {
            let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            let Some(room) = inner.rooms.get_mut(&room_id) else {
                return Err(MultiplayerError::NotFound);
            };
            if room.host != actor {
                return Err(MultiplayerError::NotHost);
            }
            let Some(countdown) = room.countdown else {
                return Ok(());
            };
            if countdown.id != countdown_id {
                return Ok(());
            }
            room.phase = MatchPhase::Idle;
            room.countdown = None;
            Self::reset_slots_for_idle(room);
            room.last_activity = now;
            room.participant_ids()
        };
        self.router.deliver(
            &participants,
            MultiplayerEvent::MatchCountdownStopped {
                room_id,
                countdown_id,
            },
        );
        Ok(())
    }

    // --- slots ------------------------------------------------------------

    /// Lock or unlock every non-host slot at once (the lazer
    /// `SetLockStateRequest` semantics). Host only, idle phase.
    pub async fn set_all_slots_locked(
        &self,
        actor: UserId,
        room_id: RoomId,
        locked: bool,
        now: Timestamp,
    ) -> Result<(), MultiplayerError> {
        self.load_user(actor).await?;
        let (participants, changed_slots, snapshot) = {
            let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            let Some(room) = inner.rooms.get_mut(&room_id) else {
                return Err(MultiplayerError::NotFound);
            };
            if room.host != actor {
                return Err(MultiplayerError::NotHost);
            }
            if room.phase != MatchPhase::Idle {
                return Err(MultiplayerError::InvalidTransition(
                    "slot locking is only allowed while idle",
                ));
            }
            let host_slot = room.slot_of(actor);
            let mut changed = Vec::new();
            for index in 0..room.slots.len() {
                if Some(index as u8) == host_slot {
                    continue;
                }
                let new_state = {
                    let slot = &room.slots[index];
                    if locked {
                        match slot {
                            SlotState::Open => SlotState::Locked,
                            other => other.clone(),
                        }
                    } else {
                        match slot {
                            SlotState::Locked => SlotState::Open,
                            other => other.clone(),
                        }
                    }
                };
                if room.slots[index] != new_state {
                    room.slots[index] = new_state;
                    changed.push(index as u8);
                }
            }
            if changed.is_empty() {
                return Ok(());
            }
            room.last_activity = now;
            let participants = room.participant_ids();
            let snapshot = room.snapshot();
            (participants, changed, snapshot)
        };
        for slot in changed_slots {
            self.router.deliver(
                &participants,
                MultiplayerEvent::SlotUpdated { room_id, slot },
            );
        }
        self.router
            .deliver_lobby(MultiplayerEvent::RoomUpdated { room: snapshot });
        Ok(())
    }

    /// Mark the actor's client as having loaded the beatmap outside the
    /// stable playing-phase loading barrier (the lazer load flow during
    /// the countdown). Participant only; accepted while idle, in
    /// countdown or during play.
    pub async fn set_user_loaded(
        &self,
        actor: UserId,
        room_id: RoomId,
        now: Timestamp,
    ) -> Result<(), MultiplayerError> {
        self.load_user(actor).await?;
        let (participants, slot) = {
            let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            let Some(room) = inner.rooms.get_mut(&room_id) else {
                return Err(MultiplayerError::NotFound);
            };
            let Some(slot) = room.slot_of(actor) else {
                return Err(MultiplayerError::NotInRoom);
            };
            let Some(player) = room.player_mut(actor) else {
                return Err(MultiplayerError::NotInRoom);
            };
            if player.loaded {
                return Ok(());
            }
            player.loaded = true;
            room.last_activity = now;
            (room.participant_ids(), slot)
        };
        self.router.deliver(
            &participants,
            MultiplayerEvent::SlotUpdated { room_id, slot },
        );
        Ok(())
    }

    /// Report beatmap availability in any phase (the lazer
    /// `ChangeBeatmapAvailability` flow, which also runs during the
    /// countdown/load flow where the stable idle-only operation does
    /// not apply). Unlike [`MultiplayerService::set_beatmap_available`]
    /// this does not reset readiness. Participant only.
    pub async fn report_beatmap_available(
        &self,
        actor: UserId,
        room_id: RoomId,
        has_beatmap: bool,
        now: Timestamp,
    ) -> Result<(), MultiplayerError> {
        self.load_user(actor).await?;
        let (participants, slot) = {
            let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            let Some(room) = inner.rooms.get_mut(&room_id) else {
                return Err(MultiplayerError::NotFound);
            };
            let Some(slot) = room.slot_of(actor) else {
                return Err(MultiplayerError::NotInRoom);
            };
            let Some(player) = room.player_mut(actor) else {
                return Err(MultiplayerError::NotInRoom);
            };
            if player.has_beatmap == has_beatmap {
                return Ok(());
            }
            player.has_beatmap = has_beatmap;
            room.last_activity = now;
            (room.participant_ids(), slot)
        };
        self.router.deliver(
            &participants,
            MultiplayerEvent::SlotUpdated { room_id, slot },
        );
        Ok(())
    }

    // --- rolls ------------------------------------------------------------

    /// Roll a random number in the room. Any participant may roll; the
    /// maximum defaults to 100 and must be within 2..=100 (the
    /// researched upstream range). Returns the rolled result; a
    /// `Rolled` event is delivered to the participants.
    pub async fn roll(
        &self,
        actor: UserId,
        room_id: RoomId,
        max: Option<u32>,
        now: Timestamp,
    ) -> Result<u32, MultiplayerError> {
        self.load_user(actor).await?;
        let max = max.unwrap_or(DEFAULT_ROLL_MAX);
        if !(MIN_ROLL_MAX..=MAX_ROLL_MAX).contains(&max) {
            return Err(MultiplayerError::Forbidden(format!(
                "invalid roll request; max must be in [{MIN_ROLL_MAX}, {MAX_ROLL_MAX}] range inclusive"
            )));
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
        // A roll is inherently random (unlike the deterministic state
        // machines); the result is bounded to 1..=max.
        use rand::Rng;
        let result = rand::thread_rng().gen_range(1..=max);
        self.router.deliver(
            &participants,
            MultiplayerEvent::Rolled {
                room_id,
                user_id: actor,
                max,
                result,
            },
        );
        Ok(result)
    }

    // --- gateway support ----------------------------------------------------

    /// The invite details (name + password) for a room, for the
    /// invitee-side `Invited` callback. The router only delivers an
    /// `Invited` event to the invited user, which is the authorization
    /// for this read; unknown rooms return `None`.
    pub fn invite_details(&self, room_id: RoomId) -> Option<InviteDetails> {
        let inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        inner.rooms.get(&room_id).map(|room| InviteDetails {
            name: room.settings.name.clone(),
            password: room.settings.password.clone(),
        })
    }

    /// The number of slots in a room (always [`MAX_SLOTS`]; exposed so
    /// gateways do not hard-code the bound).
    pub fn slot_count(&self) -> usize {
        MAX_SLOTS
    }

    /// Helper for gateways: the beatmap id a room would play next
    /// (the current playlist item's beatmap, else the selected one).
    pub fn effective_beatmap(&self, room_id: RoomId) -> Option<BeatmapId> {
        let inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        inner.rooms.get(&room_id).and_then(|room| {
            room.current_item()
                .map(|item| item.beatmap_id)
                .or(room.settings.beatmap_id)
        })
    }
}
