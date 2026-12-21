# Implementation sequence

1. Extend the pure Bancho codec with typed room, slot, score and spectator records. Preserve absent, concealed and present passwords until the audience is chosen. Validate lengths, occupied-slot count and optional fields before allocating. Exercise the independently specified fixtures through both reader and writer.
2. Introduce shared multiplayer state when it owns real room transitions. Serialize per-room changes, validate membership and authority, then produce recipient-specific immutable events. Keep wire IDs and chat serialization in the gateway. Couple creation/admission and final departure/disposal so partial failures cannot strand rooms.
3. Add lobby subscription, password-safe listing, join failure, room admission, invitations, changes of slot/settings, transfer and election. Integration-test two member sessions and an independent lobby observer over live HTTP with distinct outboxes.
4. Track round participants separately from room occupancy. Implement load, skip and completion barriers, score relaying, resets and disconnect handling. Fence scheduled countdowns and late events by room/round lifetime. Keep transient score frames out of persistent leaderboard submission.
5. Implement spectator routing separately. Exercise bounded queues, polling, expiry and channel permissions. Run actual Stable scenarios before changing any compatibility claim.

At baseline the Stable gateway's handler.rs leaves multiplayer and spectator packets unimplemented. This research changes no gateway behavior. Follow the repository quality gates and ADR-0006 when implementing each slice.
