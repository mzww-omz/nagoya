//! Translation between domain types and Bancho wire packets.
//!
//! All conversions live here, at the gateway boundary (ADR-0001): the core
//! never sees packet types, and the wire never sees domain services.

use nagoya_bancho_protocol::packets::{ServerPacket, UserPresence, UserStats};
use nagoya_core::StatusCommand;
use nagoya_domain::{GameMode, ModConfiguration, Presence, RankingCategory, Ruleset, UserAction};

use crate::BanchoGatewayConfig;

/// Translate a domain presence into the wire USER_PRESENCE packet (83).
pub fn presence_packet(presence: &Presence) -> ServerPacket {
    let category = presence
        .mods
        .ranking_category()
        .unwrap_or(RankingCategory::Vanilla);
    let mode_byte = GameMode::compose(presence.ruleset, category)
        .unwrap_or_else(|| presence.ruleset.stable_mode_byte());
    ServerPacket::UserPresence(UserPresence {
        user_id: presence.user_id.get(),
        username: presence.username.as_str().to_owned(),
        utc_offset: presence.utc_offset,
        country_code: presence.country_code,
        privileges: presence.privileges.wire_byte(),
        mode: mode_byte,
        longitude: presence.longitude,
        latitude: presence.latitude,
        global_rank: presence.stats.global_rank,
    })
}

/// Translate a domain presence into the wire USER_STATS packet (11).
pub fn stats_packet(presence: &Presence) -> ServerPacket {
    let category = presence
        .mods
        .ranking_category()
        .unwrap_or(RankingCategory::Vanilla);
    let mode_byte = GameMode::compose(presence.ruleset, category)
        .unwrap_or_else(|| presence.ruleset.stable_mode_byte());
    ServerPacket::UserStats(UserStats {
        user_id: presence.user_id.get(),
        action: presence.action.wire_byte(),
        info_text: presence.info_text.clone(),
        map_md5: presence.map_md5.clone(),
        mods: presence.mods.stable_bits().unwrap_or(0) as i32,
        mode: mode_byte,
        map_id: presence.map_id.map(|id| id.get() as i32).unwrap_or(0),
        ranked_score: presence.stats.ranked_score,
        accuracy: presence.stats.accuracy,
        play_count: presence.stats.play_count,
        total_score: presence.stats.total_score,
        global_rank: presence.stats.global_rank,
        pp: presence.stats.pp,
    })
}

/// Translate a client CHANGE_ACTION payload into a domain status command.
///
/// Community-verified semantics (bancho.py `ChangeAction.__init__`): the
/// client sends a vanilla mode byte (0–3) and carries Relax/Autopilot in
/// the mod bits; the server offsets the mode byte when broadcasting.
/// Unsupported combinations (rx!mania, ap!taiko/catch/mania) have the mod
/// bit cleared by the reference; Nagoya rejects the category instead and
/// falls back to Vanilla for that update (documented in
/// `docs/compatibility.md`).
pub fn status_command_from_change_action(
    action: u8,
    info_text: String,
    map_md5: String,
    mods: u32,
    mode: u8,
    map_id: i32,
) -> StatusCommand {
    let mod_config = ModConfiguration::Stable { legacy_bits: mods };

    // Ruleset: prefer the vanilla mode byte; tolerate offset bytes from
    // non-standard clients by decomposing them.
    let (ruleset, mode_category) = match GameMode::decompose(mode) {
        Some((ruleset, category)) => (ruleset, Some(category)),
        None => (Ruleset::Osu, None),
    };

    // Category: mod bits are authoritative (reference behavior); fall back
    // to the mode-byte category for clients that encode it there.
    let mod_category = mod_config.ranking_category();
    let category = match (mod_category, mode_category) {
        (Some(RankingCategory::Vanilla), Some(c)) if c != RankingCategory::Vanilla => c,
        (Some(c), _) => c,
        (None, Some(c)) => c,
        (None, None) => RankingCategory::Vanilla,
    };

    // Reject unsupported ruleset/category combinations explicitly rather
    // than silently approximating gameplay mechanics (project §13).
    let category = match GameMode::compose(ruleset, category) {
        Some(_) => category,
        None => RankingCategory::Vanilla,
    };

    StatusCommand {
        action: UserAction::from_wire_byte(action),
        info_text,
        map_md5,
        mods: mod_config,
        ruleset,
        ranking_category: category,
        map_id: nagoya_domain::BeatmapId::new(map_id.max(0) as u64),
    }
}

/// Encode a list of packets into one response body.
pub fn encode_response(
    packets: &[ServerPacket],
    config: &BanchoGatewayConfig,
) -> Result<Vec<u8>, nagoya_bancho_protocol::EncodeError> {
    nagoya_bancho_protocol::packets::encode_packets(packets, &config.encode_limits)
}
