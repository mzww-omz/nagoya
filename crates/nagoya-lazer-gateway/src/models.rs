//! Shared API v2 JSON builders (v0.5.0).
//!
//! The honored field subsets follow the same evidence discipline as the
//! rest of the gateway: contracts per ppy/osu @ `88a1332` response
//! models (`APIUser`, `UserStatistics`, `SoloScoreInfo`) and ppy/osu-web
//! @ `110e9d0` transformers (`UserCompactTransformer`,
//! `UserStatisticsTransformer`, `ScoreTransformer`). Fields Nagoya
//! cannot honor honestly are **omitted** (the client's Newtonsoft
//! deserializer defaults them) — never fabricated.

use nagoya_domain::{PlayerStatistics, Ruleset, Score, User, UserId};
use serde_json::{json, Value};

use crate::me::unix_to_iso;
use crate::oauth::LazerGatewayState;

/// The lazer ruleset short name (`mode` parameter values).
pub(crate) fn ruleset_short_name(ruleset: Ruleset) -> &'static str {
    match ruleset {
        Ruleset::Osu => "osu",
        Ruleset::Taiko => "taiko",
        Ruleset::Catch => "fruits",
        Ruleset::Mania => "mania",
    }
}

pub(crate) fn ruleset_from_short_name(name: &str) -> Option<Ruleset> {
    Ruleset::from_lazer_short_name(name)
}

/// The compact `APIUser` subset (`UserCompactTransformer` honors plus
/// the identity fields the pinned client reads). `cover`, `team` and
/// `last_visit` are emitted as explicit nulls exactly like
/// the v0.4.0 leaderboard user include (actual-client verified); fields
/// with no honest value are omitted. `country` is emitted when the user
/// has set one (v0.9.0), otherwise null.
pub(crate) fn user_compact_json(state: &LazerGatewayState, user: &User) -> Value {
    let is_online = state.presence.get(user.id).is_some();
    user_compact_json_with_online(state, user, is_online)
}

/// The compact user JSON with an explicit, already-authorized
/// `is_online` value (v0.11.0): callers that resolve viewer context
/// compute presence visibility through [`visible_online`] and pass
/// the result here.
pub(crate) fn user_compact_json_with_online(
    _state: &LazerGatewayState,
    user: &User,
    is_online: bool,
) -> Value {
    let is_supporter = user
        .privileges
        .contains(nagoya_domain::ClientPrivileges::SUPPORTER);
    let country = match user.country_code {
        Some(code) => json!({
            "code": code.as_str(),
            "name": code.as_str(),
        }),
        None => Value::Null,
    };
    let avatar_url = match user.avatar_media_id {
        Some(id) => format!("/api/v2/media/{}/thumb", id.get()),
        None => format!("https://a.ppy.sh/{}", user.id.get()),
    };
    let cover = match user.profile_cover_media_id {
        Some(id) => json!({
            "custom_url": Value::Null,
            "url": format!("/api/v2/media/{}/original", id.get()),
            "id": id.get(),
        }),
        None => json!({ "custom_url": Value::Null, "url": Value::Null, "id": Value::Null }),
    };
    json!({
        "id": user.id.get(),
        "username": user.username.as_str(),
        "join_date": format!("{}+00:00", unix_to_iso(user.created_at.unix())),
        "avatar_url": avatar_url,
        "is_active": true,
        "is_bot": false,
        "is_deleted": false,
        "is_online": is_online,
        "is_supporter": is_supporter,
        "support_level": if is_supporter { 1 } else { 0 },
        "pm_friends_only": false,
        "profile_colour": Value::Null,
        "last_visit": Value::Null,
        "country": country,
        "cover": cover,
        "team": Value::Null,
    })
}

/// The `UserStatistics` subset Nagoya can honor from stored
/// `PlayerStatistics` (`UserStatisticsTransformer`). Hit counts,
/// level, play time, grade counts and combo maxima are **not stored**
/// by Nagoya and are omitted — emitting zeros would fabricate
/// statistics (project requirements §8).
pub(crate) fn statistics_json(stats: &PlayerStatistics) -> Value {
    let accuracy = stats.weighted_accuracy;
    json!({
        "global_rank": stats.global_rank,
        "pp": stats.weighted_pp,
        "ranked_score": stats.ranked_score,
        // osu-web scale: hit_accuracy is 0-100, accuracy is 0-1.
        "hit_accuracy": accuracy,
        "accuracy": accuracy / 100.0,
        "play_count": stats.play_count,
        "total_score": stats.total_score,
        "is_ranked": stats.global_rank.is_some(),
    })
}

/// A ruleset-keyed statistics map (`statistics_rulesets`), honored for
/// the rulesets with stored statistics.
pub(crate) async fn statistics_rulesets_json(
    state: &LazerGatewayState,
    user_id: nagoya_domain::UserId,
) -> Value {
    let Some(ranking) = state.ranking.as_ref() else {
        return json!({});
    };
    let mut map = serde_json::Map::new();
    for ruleset in Ruleset::ALL {
        if let Ok(Some(stats)) = ranking
            .player_statistics(
                user_id,
                ruleset,
                nagoya_domain::RankingCategory::Vanilla,
                nagoya_domain::RankingPartition::Lazer,
            )
            .await
        {
            map.insert(
                ruleset_short_name(ruleset).to_owned(),
                statistics_json(&stats),
            );
        }
    }
    Value::Object(map)
}

/// Options for [`score_json`] (v0.5.0).
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct ScoreJsonOptions {
    /// 1-based leaderboard position, when the score is rendered in a
    /// leaderboard context.
    pub position: Option<u32>,
    /// The authenticated viewer; pin state is honored for the viewer's
    /// own scores (`current_user_attributes.pin`).
    pub viewer: Option<UserId>,
    /// Include the `beatmap` object (profile score listings).
    pub include_beatmap: bool,
    /// Include the `beatmapset` object (profile score listings).
    pub include_beatmapset: bool,
}

/// A score object in the **current** (x-api-version ≥ 20220705)
/// format — the shape the pinned client deserializes
/// (`SoloScoreInfo`/`MultiplayerScore`). Shared by the leaderboard,
/// profile score listings and score details endpoints (v0.5.0).
///
/// Includes the provider cannot resolve are omitted (honest absence),
/// never fabricated.
pub(crate) async fn score_json(
    state: &LazerGatewayState,
    score: &Score,
    options: &ScoreJsonOptions,
) -> Value {
    let mods: Vec<Value> = match &score.mods {
        nagoya_domain::ModConfiguration::Lazer { acronyms } => {
            acronyms.iter().map(|a| json!({ "acronym": a })).collect()
        }
        nagoya_domain::ModConfiguration::Stable { legacy_bits } => {
            vec![json!({ "acronym": format!("legacy:{legacy_bits:#x}") })]
        }
    };
    // Pin state: honored only for the viewer's own scores; anyone else
    // sees null exactly like osu-web's current_user_attributes.
    let pin = match options.viewer {
        Some(viewer) if viewer == score.user_id => match state.ranking.as_ref() {
            Some(ranking) => ranking
                .score_pinned(viewer, score.id)
                .await
                .ok()
                .map(|pinned| json!(pinned))
                .unwrap_or(Value::Null),
            None => Value::Null,
        },
        _ => Value::Null,
    };
    let mut body = json!({
        "id": score.id.0,
        "user_id": score.user_id.get(),
        "beatmap_id": score.beatmap_id.get(),
        "ruleset_id": score.ruleset.stable_mode_byte(),
        "accuracy": score.accuracy_percent / 100.0,
        "max_combo": score.client_max_combo,
        "total_score": score.client_total_score,
        "mods": mods,
        "statistics": crate::scores::statistics_response(score),
        "passed": score.passed,
        "rank": score.grade.as_lazer_str(),
        "ranked": score.competitive,
        "preserve": false,
        "processed": true,
        "type": "solo",
        "has_replay": score.replay.is_some(),
        "replay": score.replay.is_some(),
        "is_perfect_combo": score.perfect,
        "legacy_perfect": score.perfect,
        "started_at": format!("{}+00:00", unix_to_iso(score.submitted_at.unix())),
        "ended_at": format!("{}+00:00", unix_to_iso(score.submitted_at.unix())),
        "current_user_attributes": { "pin": pin },
        "position": options.position,
    });
    if let Some(perf) = &score.performance {
        body["pp"] = json!(perf.pp);
    }
    // The `user` include (leaderboard and profile listings).
    if let Ok(Some(user)) = state.accounts.find_user(score.user_id).await {
        body["user"] = user_compact_json(state, &user);
    }
    // Optional beatmap/beatmapset includes (profile score listings,
    // score details). Provider failures omit the include honestly.
    if options.include_beatmap {
        if let Some(provider) = state.beatmaps.as_ref() {
            if let Ok(metadata) = provider.beatmap_by_id(score.beatmap_id).await {
                body["beatmap"] = crate::beatmaps::beatmap_json(&metadata);
            }
        }
    }
    if options.include_beatmapset {
        if let Ok(metadata) = provider_set_by_beatmap(state, score).await {
            let mut set_json = crate::beatmaps::beatmap_set_json(&metadata);
            crate::media::decorate_beatmapset_cover(
                state,
                metadata.beatmapset_id.get(),
                &mut set_json,
            )
            .await;
            body["beatmapset"] = set_json;
        }
    }
    body
}

/// Resolve the beatmapset of a score through the metadata provider
/// (the set id lives on the beatmap metadata).
async fn provider_set_by_beatmap(
    state: &LazerGatewayState,
    score: &Score,
) -> Result<nagoya_domain::BeatmapSetMetadata, ()> {
    let provider = state.beatmaps.as_ref().ok_or(())?;
    let metadata = provider
        .beatmap_by_id(score.beatmap_id)
        .await
        .map_err(|_| ())?;
    let sets = state.beatmap_sets.as_ref().ok_or(())?;
    sets.set_by_id(metadata.beatmapset_id).await.map_err(|_| ())
}

/// v0.11.0: whether `viewer` may see `target`'s online state.
///
/// Without a preferences service (or on lookup failure) the
/// pre-v0.11.0 behavior applies (presence is public). `viewer` is
/// `None` for anonymous contexts; `viewer_is_friend` must be
/// resolved by the caller (either friendship direction counts).
pub(crate) async fn visible_online(
    state: &LazerGatewayState,
    target: nagoya_domain::UserId,
    viewer: Option<nagoya_domain::UserId>,
    viewer_is_friend: bool,
) -> bool {
    if state.presence.get(target).is_none() {
        return false;
    }
    let Some(preferences) = &state.preferences else {
        return true;
    };
    match preferences.get(target).await {
        Ok(prefs) => prefs.presence_visible_to(viewer, target, viewer_is_friend),
        Err(_) => true,
    }
}

/// v0.11.0: resolve the optional viewer context for privacy
/// enforcement: the viewer's user id (cookie or bearer session),
/// whether the viewer and `target` are friends (either direction),
/// and whether the viewer is a moderator (mandatory moderation
/// access).
pub(crate) async fn viewer_privacy_context(
    state: &LazerGatewayState,
    headers: &axum::http::HeaderMap,
    target: nagoya_domain::UserId,
) -> (Option<nagoya_domain::UserId>, bool, bool) {
    let viewer = crate::web_auth::resolve_optional_session(state, headers)
        .await
        .ok()
        .flatten()
        .map(|session| session.user_id);
    let Some(viewer_id) = viewer else {
        return (None, false, false);
    };
    if viewer_id == target {
        return (Some(viewer_id), false, false);
    }
    let friend = match &state.social {
        Some(social) => {
            let target_friended_viewer = social.is_friend(target, viewer_id).await.unwrap_or(false);
            let viewer_friended_target = social.is_friend(viewer_id, target).await.unwrap_or(false);
            target_friended_viewer || viewer_friended_target
        }
        None => false,
    };
    let moderator = state
        .accounts
        .find_user(viewer_id)
        .await
        .ok()
        .flatten()
        .map(|user| user.privileges.is_moderator())
        .unwrap_or(false);
    (Some(viewer_id), friend, moderator)
}
