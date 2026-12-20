//! The lazer **spectator hub** replay-upload subset (v0.4.3).
//!
//! Implements the upload half of the official `/spectator` SignalR hub
//! contract (primary evidence: ppy/osu @ `88a1332`
//! `osu.Game/Online/Spectator/ISpectatorServer.cs`,
//! `OnlineSpectatorClient.cs`, `FrameDataBundle.cs`, `FrameHeader.cs`,
//! `SpectatorState.cs`, `LegacyReplayFrame.cs`; ppy/osu-server-spectator
//! @ `69129dd` `Hubs/Spectator/SpectatorHub.cs`, `Hubs/ScoreBuffer.cs`,
//! `Hubs/ScoreUploader.cs`):
//!
//! - `BeginPlaySessionV2(scoreToken, SpectatorState)` — validates token
//!   ownership and starts bounded frame accumulation;
//! - `SendFrameDataV2(scoreToken, FrameDataBundle)` — validates and
//!   accumulates positional MessagePack frames/header;
//! - `EndPlaySessionV2(scoreToken, SpectatedUserState)` — resolves the
//!   consumed score token to its persisted score and attaches a
//!   serialized `.osr` replay through the shared `ReplayService`.
//!
//! Live spectating (`StartWatchingUser` / `EndWatchingUser` and the
//! server-to-client frame broadcast) is intentionally NOT implemented
//! in this milestone: `StartWatchingUser` returns an explicit error and
//! `EndWatchingUser` is an idempotent no-op.
//!
//! MessagePack shapes are positional (`[Key(0)]` = array index):
//! `SpectatorState = [beatmapId?, rulesetId?, APIMod[], state,
//! maximumStatistics]`; `FrameDataBundle = [FrameHeader, frames]`;
//! `FrameHeader` = `[totalScore, accuracy, combo, maxCombo,
//! statistics, ScoreProcessorStatistics, receivedTime?, mods?,
//! totalScoreWithoutMods?, pauses?]`; `LegacyReplayFrame = [time,
//! mouseX?, mouseY?, buttonState]`; `APIMod = [acronym, settings?]`.
//! `FrameHeader.ReceivedTime` is a MessagePack-CSharp `DateTimeOffset`
//! (`[timestamp-ext, offsetMinutes]`) — the SignalR codec preserves the
//! timestamp extension for this reason.

use std::collections::{BTreeMap, HashMap};
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use nagoya_domain::{BeatmapId, ClientKind, ModConfiguration, ReplayFormat, Ruleset, Score};
use nagoya_signalr::hub::{ConnectionContext, Hub, HubError, Invocation};
use nagoya_signalr::protocol::CompletionResult;
use nagoya_signalr::Value;
use tracing::{debug, info, warn};

use crate::oauth::LazerGatewayState;

use super::osr::{encode_osr, OsrRecord, WireReplayFrame};

/// Maximum concurrently buffered play sessions per connection.
pub const MAX_SESSIONS_PER_CONNECTION: usize = 4;
/// Maximum frames accepted in one `SendFrameDataV2` bundle.
pub const MAX_FRAMES_PER_BUNDLE: usize = 1024;
/// Maximum frames accumulated for one play session.
pub const MAX_FRAMES_PER_SESSION: usize = 300_000;
/// Maximum pauses in one frame header.
pub const MAX_PAUSES: usize = 1024;
/// Maximum coordinate magnitude accepted in a frame.
const MAX_COORDINATE: f64 = 1_000_000.0;

/// Parsed `SpectatorState` fields needed for replay metadata.
#[derive(Debug, Clone)]
struct ParsedSpectatorState {
    beatmap_id: Option<u64>,
    ruleset_id: Option<i64>,
    mods: Vec<String>,
    state: i64,
    maximum_statistics: BTreeMap<String, u32>,
}

/// Parsed `FrameHeader` subset stored for the final replay metadata.
#[derive(Debug, Clone)]
struct ParsedFrameHeader {
    statistics: BTreeMap<String, u32>,
    mods: Vec<String>,
    total_score_without_mods: Option<i64>,
    pauses: Vec<i32>,
}

/// Accumulated state of one play session.
#[derive(Debug)]
struct PlaySession {
    token: u64,
    beatmap_id: u64,
    mods: Vec<String>,
    maximum_statistics: BTreeMap<String, u32>,
    last_header: Option<ParsedFrameHeader>,
    frames: Vec<WireReplayFrame>,
}

/// The per-connection spectator hub implementation.
pub struct SpectatorHub {
    user_id: nagoya_domain::UserId,
    gateway: Arc<LazerGatewayState>,
    sessions: Mutex<HashMap<u64, PlaySession>>,
}

impl SpectatorHub {
    /// Create the hub for one authenticated connection.
    pub fn new(user_id: nagoya_domain::UserId, gateway: Arc<LazerGatewayState>) -> Self {
        Self {
            user_id,
            gateway,
            sessions: Mutex::new(HashMap::new()),
        }
    }

    async fn begin(&self, token: Option<u64>, state: ParsedSpectatorState) -> CompletionResult {
        let Some(token) = token else {
            return CompletionResult::Void;
        };
        let Some(services) = self.gateway.score_services.as_ref() else {
            return CompletionResult::Error(
                "spectator replay storage is not configured".to_owned(),
            );
        };
        if self.gateway.replays.is_none() {
            return CompletionResult::Error(
                "spectator replay storage is not configured".to_owned(),
            );
        }
        let token_info = match services.tokens.find_token(token).await {
            Ok(Some(info)) => info,
            Ok(None) => {
                return CompletionResult::Error("Incorrect score token supplied.".to_owned())
            }
            Err(err) => {
                warn!(%err, "spectator token lookup failed");
                return CompletionResult::Error("failed to validate score token".to_owned());
            }
        };
        if token_info.user_id != self.user_id {
            return CompletionResult::Error("Incorrect score token supplied.".to_owned());
        }
        if let Some(beatmap_id) = state.beatmap_id {
            if beatmap_id != token_info.beatmap_id.get() {
                return CompletionResult::Error("Incorrect score token supplied.".to_owned());
            }
        }
        if let Some(ruleset_id) = state.ruleset_id {
            if ruleset_id != i64::from(token_info.ruleset.stable_mode_byte()) {
                return CompletionResult::Error("Incorrect score token supplied.".to_owned());
            }
        }
        // Mirror SpectatorHub: without a beatmap/ruleset the session is
        // acknowledged but not buffered (the client will not submit).
        let (Some(beatmap_id), Some(_ruleset_id)) = (state.beatmap_id, state.ruleset_id) else {
            return CompletionResult::Void;
        };
        let mut sessions = self.sessions.lock().unwrap_or_else(|e| e.into_inner());
        if sessions.contains_key(&token) {
            return CompletionResult::Error("Score token already started.".to_owned());
        }
        if sessions.len() >= MAX_SESSIONS_PER_CONNECTION {
            return CompletionResult::Error("too many active play sessions".to_owned());
        }
        sessions.insert(
            token,
            PlaySession {
                token,
                beatmap_id,
                mods: state.mods,
                maximum_statistics: state.maximum_statistics,
                last_header: None,
                frames: Vec::new(),
            },
        );
        let _ = state.state;
        CompletionResult::Void
    }

    fn send_frames(
        &self,
        token: Option<u64>,
        header: ParsedFrameHeader,
        frames: Vec<WireReplayFrame>,
    ) -> CompletionResult {
        let Some(token) = token else {
            return CompletionResult::Void;
        };
        let mut sessions = self.sessions.lock().unwrap_or_else(|e| e.into_inner());
        let Some(session) = sessions.get_mut(&token) else {
            return CompletionResult::Error("Incorrect score token supplied.".to_owned());
        };
        if session.frames.len().saturating_add(frames.len()) > MAX_FRAMES_PER_SESSION {
            sessions.remove(&token);
            return CompletionResult::Error("replay frame limit exceeded".to_owned());
        }
        session.frames.extend(frames);
        session.last_header = Some(header);
        // Keep the token field meaningful for diagnostics/tests.
        debug!(
            score_token = session.token,
            frames = session.frames.len(),
            "spectator frames buffered"
        );
        CompletionResult::Void
    }

    async fn end(
        &self,
        ctx: &ConnectionContext,
        token: Option<u64>,
        final_state: i64,
    ) -> CompletionResult {
        let _ = final_state;
        let Some(token) = token else {
            return CompletionResult::Void;
        };
        let session = {
            let mut sessions = self.sessions.lock().unwrap_or_else(|e| e.into_inner());
            match sessions.remove(&token) {
                Some(session) => session,
                None => {
                    return CompletionResult::Error("Incorrect score token supplied.".to_owned())
                }
            }
        };
        if let Err(err) = self.persist_replay(ctx, session).await {
            warn!(%err, "spectator replay was not stored");
        }
        CompletionResult::Void
    }

    async fn persist_replay(
        &self,
        ctx: &ConnectionContext,
        session: PlaySession,
    ) -> Result<(), String> {
        let Some(services) = self.gateway.score_services.as_ref() else {
            return Err("score services unavailable".to_owned());
        };
        let Some(replays) = self.gateway.replays.as_ref() else {
            return Err("replay storage unavailable".to_owned());
        };
        // Resolve the token to the persisted score. The actual client
        // awaits the HTTP score submission before invoking EndPlaySessionV2;
        // a short bounded wait covers the narrow completion race.
        let mut score_id = None;
        for attempt in 0..5 {
            match services.tokens.find_token(session.token).await {
                Ok(Some(info)) => {
                    if let Some(id) = info.score_id {
                        score_id = Some(id);
                        break;
                    }
                }
                Ok(None) => return Err("score token not found".to_owned()),
                Err(err) => return Err(format!("token lookup failed: {err}")),
            }
            if attempt < 4 {
                tokio::time::sleep(std::time::Duration::from_millis(50)).await;
            }
        }
        let Some(score_id) = score_id else {
            debug!(
                score_token = session.token,
                "replay dropped: score was not submitted for the token"
            );
            return Ok(());
        };
        let Some(score) = services
            .scores
            .find_score(score_id)
            .await
            .map_err(|err| format!("score lookup failed: {err}"))?
        else {
            return Err("score not found".to_owned());
        };
        if score.user_id != self.user_id {
            return Err("score ownership mismatch".to_owned());
        }
        if !score.passed {
            debug!(score_id = score_id.0, "replay dropped: play was not passed");
            return Ok(());
        }
        if score.beatmap_id != BeatmapId::new_trusted(session.beatmap_id) {
            return Err("score beatmap mismatch".to_owned());
        }
        if session.frames.is_empty() {
            debug!(
                score_id = score_id.0,
                "replay dropped: no frames accumulated"
            );
            return Ok(());
        }
        let metadata = services
            .beatmaps
            .beatmap_by_id(score.beatmap_id)
            .await
            .map_err(|err| format!("beatmap lookup failed: {err}"))?;
        if !metadata.status.is_ranked_like() {
            debug!(
                score_id = score_id.0,
                "replay dropped: beatmap is not ranked-like"
            );
            return Ok(());
        }
        let Some(user) = self
            .gateway
            .accounts
            .find_user(score.user_id)
            .await
            .map_err(|err| format!("user lookup failed: {err}"))?
        else {
            return Err("submitting user not found".to_owned());
        };

        let header = session.last_header.as_ref();
        let statistics = header
            .map(|h| h.statistics.clone())
            .filter(|stats| !stats.is_empty())
            .unwrap_or_else(|| statistics_from_score(&score));
        let maximum_statistics = if session.maximum_statistics.is_empty() {
            score
                .judgement_stats
                .as_ref()
                .map(|stats| {
                    stats
                        .maximum_statistics
                        .iter()
                        .filter(|(_, count)| *count > 0)
                        .map(|(result, count)| (result.as_str().to_owned(), count))
                        .collect()
                })
                .unwrap_or_default()
        } else {
            session.maximum_statistics.clone()
        };
        let mods: Vec<String> = header
            .map(|h| h.mods.clone())
            .filter(|mods| !mods.is_empty())
            .unwrap_or_else(|| {
                if session.mods.is_empty() {
                    match &score.mods {
                        ModConfiguration::Lazer { acronyms } => acronyms.clone(),
                        ModConfiguration::Stable { .. } => Vec::new(),
                    }
                } else {
                    session.mods.clone()
                }
            });
        let total_score_without_mods = header.and_then(|h| h.total_score_without_mods);
        let pauses = header.map(|h| h.pauses.clone()).unwrap_or_default();
        let client_version = match &score.client_kind {
            ClientKind::Lazer { version } | ClientKind::Stable { version } => version.clone(),
        };
        let bytes = encode_osr(&OsrRecord {
            score: &score,
            username: user.username.as_str(),
            beatmap_md5: &metadata.md5,
            mods: &mods,
            statistics: &statistics,
            maximum_statistics: &maximum_statistics,
            total_score_without_mods,
            pauses: &pauses,
            client_version: &client_version,
            submitted_at: score.submitted_at,
            frames: &session.frames,
        })
        .map_err(|err| format!("replay encoding failed: {err}"))?;

        replays
            .attach_replay(score.id, ReplayFormat::StableOsr, &bytes)
            .await
            .map_err(|err| format!("replay attach failed: {err}"))?;
        info!(
            score_id = score.id.0,
            bytes = bytes.len(),
            frames = session.frames.len(),
            "lazer replay uploaded and attached"
        );
        // Mirror the official UserScoreProcessed notification after the
        // score is fully processed (the client refreshes statistics).
        let _ = ctx.send_invocation(
            "UserScoreProcessed",
            vec![
                Value::Int(i64::from(self.user_id.get())),
                Value::Int(score.id.0 as i64),
            ],
        );
        Ok(())
    }
}

fn statistics_from_score(score: &Score) -> BTreeMap<String, u32> {
    if let Some(stats) = &score.judgement_stats {
        let mut map = BTreeMap::new();
        for (result, count) in stats.statistics.iter() {
            if count > 0 {
                map.insert(result.as_str().to_owned(), count);
            }
        }
        if !map.is_empty() {
            return map;
        }
    }
    let c = &score.counts;
    let mut map = BTreeMap::new();
    let mut insert = |name: &str, value: u32| {
        if value > 0 {
            map.insert(name.to_owned(), value);
        }
    };
    match score.ruleset {
        Ruleset::Osu => {
            insert("great", c.n300);
            insert("ok", c.n100);
            insert("meh", c.n50);
            insert("miss", c.n_miss);
        }
        Ruleset::Taiko => {
            insert("great", c.n300);
            insert("ok", c.n100);
            insert("miss", c.n_miss);
        }
        Ruleset::Catch => {
            insert("great", c.n300);
            insert("large_tick_hit", c.n100);
            insert("small_tick_hit", c.n50);
            insert("small_tick_miss", c.n_katu);
            insert("miss", c.n_miss);
        }
        Ruleset::Mania => {
            insert("perfect", c.n_geki);
            insert("great", c.n300);
            insert("good", c.n_katu);
            insert("ok", c.n100);
            insert("meh", c.n50);
            insert("miss", c.n_miss);
        }
    }
    map
}

// ---------------------------------------------------------------------------
// Positional MessagePack parsing

fn hit_result_name(value: &Value) -> Option<String> {
    if let Some(value) = value.as_i64() {
        return Some(match value {
            0 => "none".to_owned(),
            1 => "miss".to_owned(),
            2 => "meh".to_owned(),
            3 => "ok".to_owned(),
            4 => "good".to_owned(),
            5 => "great".to_owned(),
            6 => "perfect".to_owned(),
            7 => "small_tick_miss".to_owned(),
            8 => "small_tick_hit".to_owned(),
            9 => "large_tick_miss".to_owned(),
            10 => "large_tick_hit".to_owned(),
            11 => "small_bonus".to_owned(),
            12 => "large_bonus".to_owned(),
            13 => "ignore_miss".to_owned(),
            14 => "ignore_hit".to_owned(),
            15 => "combo_break".to_owned(),
            16 => "slider_tail_hit".to_owned(),
            99 => "legacy_combo_increase".to_owned(),
            _ => return None,
        });
    }
    let name = value.as_str()?;
    const NAMES: &[&str] = &[
        "none",
        "miss",
        "meh",
        "ok",
        "good",
        "great",
        "perfect",
        "small_tick_miss",
        "small_tick_hit",
        "large_tick_miss",
        "large_tick_hit",
        "small_bonus",
        "large_bonus",
        "ignore_miss",
        "ignore_hit",
        "combo_break",
        "slider_tail_hit",
        "legacy_combo_increase",
    ];
    NAMES.contains(&name).then(|| name.to_owned())
}

fn parse_stats_map(value: &Value) -> Result<BTreeMap<String, u32>, String> {
    match value {
        Value::Nil => Ok(BTreeMap::new()),
        Value::Map(entries) => {
            let mut out = BTreeMap::new();
            for (key, value) in entries {
                let name = hit_result_name(key)
                    .ok_or_else(|| "unknown HitResult key in statistics map".to_owned())?;
                let count = value
                    .as_i64()
                    .filter(|count| (0..=i64::from(i32::MAX)).contains(count))
                    .ok_or_else(|| "invalid HitResult count".to_owned())?;
                if out.insert(name, count as u32).is_some() {
                    return Err("duplicate HitResult key".to_owned());
                }
            }
            Ok(out)
        }
        _ => Err("statistics must be a map".to_owned()),
    }
}

fn parse_api_mods(value: &Value) -> Result<Vec<String>, String> {
    match value {
        Value::Nil => Ok(Vec::new()),
        Value::Array(items) => {
            let mut mods = Vec::with_capacity(items.len());
            for item in items {
                let fields = item
                    .as_array()
                    .ok_or_else(|| "APIMod must be a positional array".to_owned())?;
                let acronym = fields
                    .first()
                    .and_then(Value::as_str)
                    .ok_or_else(|| "APIMod acronym must be a string".to_owned())?;
                if acronym.is_empty()
                    || acronym.len() > 32
                    || !acronym
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b == b'_')
                {
                    return Err("invalid APIMod acronym".to_owned());
                }
                if let Some(settings) = fields.get(1) {
                    if !matches!(settings, Value::Nil | Value::Map(_)) {
                        return Err("APIMod settings must be a map or nil".to_owned());
                    }
                }
                mods.push(acronym.to_owned());
            }
            Ok(mods)
        }
        _ => Err("mods must be an array".to_owned()),
    }
}

fn number_f64(value: &Value) -> Option<f64> {
    match value {
        Value::F64(v) => Some(*v),
        Value::F32(v) => Some(f64::from(*v)),
        Value::Int(v) => Some(*v as f64),
        Value::UInt(v) => Some(*v as f64),
        _ => None,
    }
}

fn parse_token(value: Option<&Value>) -> Result<Option<u64>, String> {
    match value {
        None | Some(Value::Nil) => Ok(None),
        Some(value) => {
            let raw = value
                .as_i64()
                .filter(|v| *v > 0)
                .ok_or_else(|| "invalid score token".to_owned())?;
            Ok(Some(raw as u64))
        }
    }
}

fn parse_user_state(value: Option<&Value>) -> Result<i64, String> {
    let state = value
        .and_then(Value::as_i64)
        .filter(|value| (0..=5).contains(value))
        .ok_or_else(|| "invalid SpectatedUserState".to_owned())?;
    Ok(state)
}

fn parse_spectator_state(value: &Value) -> Result<ParsedSpectatorState, String> {
    let items = value
        .as_array()
        .ok_or_else(|| "SpectatorState must be a positional array".to_owned())?;
    if items.len() < 5 {
        return Err("SpectatorState is too short".to_owned());
    }
    let beatmap_id = match &items[0] {
        Value::Nil => None,
        value => Some(
            value
                .as_i64()
                .filter(|v| *v > 0 && *v <= i64::from(i32::MAX))
                .ok_or_else(|| "invalid SpectatorState.BeatmapID".to_owned())? as u64,
        ),
    };
    let ruleset_id = match &items[1] {
        Value::Nil => None,
        value => Some(
            value
                .as_i64()
                .filter(|v| (0..=3).contains(v))
                .ok_or_else(|| "invalid SpectatorState.RulesetID".to_owned())?,
        ),
    };
    let mods = parse_api_mods(&items[2])?;
    let state = items[3]
        .as_i64()
        .filter(|value| (0..=5).contains(value))
        .ok_or_else(|| "invalid SpectatorState.State".to_owned())?;
    let maximum_statistics = parse_stats_map(&items[4])?;
    Ok(ParsedSpectatorState {
        beatmap_id,
        ruleset_id,
        mods,
        state,
        maximum_statistics,
    })
}

fn parse_score_processor_stats(value: &Value) -> Result<(), String> {
    if value.is_nil() {
        return Ok(());
    }
    let items = value
        .as_array()
        .ok_or_else(|| "ScoreProcessorStatistics must be a positional array".to_owned())?;
    if items.len() < 5 {
        return Err("ScoreProcessorStatistics is too short".to_owned());
    }
    for item in items.iter().take(5) {
        number_f64(item)
            .filter(|v| v.is_finite())
            .ok_or_else(|| "invalid ScoreProcessorStatistics value".to_owned())?;
    }
    Ok(())
}

fn parse_header(value: &Value) -> Result<ParsedFrameHeader, String> {
    let items = value
        .as_array()
        .ok_or_else(|| "FrameHeader must be a positional array".to_owned())?;
    if items.len() < 6 {
        return Err("FrameHeader is too short".to_owned());
    }
    let _total_score = items[0]
        .as_i64()
        .ok_or_else(|| "invalid FrameHeader.TotalScore".to_owned())?;
    let accuracy =
        number_f64(&items[1]).ok_or_else(|| "invalid FrameHeader.Accuracy".to_owned())?;
    if !accuracy.is_finite() {
        return Err("non-finite FrameHeader.Accuracy".to_owned());
    }
    for (index, name) in [(2usize, "Combo"), (3usize, "MaxCombo")] {
        items[index]
            .as_i64()
            .filter(|v| (0..=i64::from(i32::MAX)).contains(v))
            .ok_or_else(|| format!("invalid FrameHeader.{name}"))?;
    }
    let statistics = parse_stats_map(&items[4])?;
    parse_score_processor_stats(&items[5])?;
    // Field 6 is ReceivedTime (MessagePack-CSharp DateTimeOffset). It is
    // informational; the codec already bounds it. Accept its observed
    // shapes: nil, timestamp Ext, or [timestamp/Ext, offset].
    if let Some(received) = items.get(6) {
        if !received.is_nil() {
            match received {
                Value::Ext(..) => {}
                Value::Array(parts) if parts.len() <= 2 => {}
                Value::Int(_) | Value::UInt(_) => {}
                _ => return Err("invalid FrameHeader.ReceivedTime".to_owned()),
            }
        }
    }
    let mods = match items.get(7) {
        Some(value) => parse_api_mods(value)?,
        None => Vec::new(),
    };
    let total_score_without_mods = match items.get(8) {
        None | Some(Value::Nil) => None,
        Some(value) => Some(
            value
                .as_i64()
                .filter(|v| (0..=i64::from(i32::MAX)).contains(v))
                .ok_or_else(|| "invalid FrameHeader.TotalScoreWithoutMods".to_owned())?,
        ),
    };
    let pauses = match items.get(9) {
        None | Some(Value::Nil) => Vec::new(),
        Some(value) => {
            let array = value
                .as_array()
                .ok_or_else(|| "FrameHeader.Pauses must be an array".to_owned())?;
            if array.len() > MAX_PAUSES {
                return Err("too many pauses".to_owned());
            }
            array
                .iter()
                .map(|item| {
                    item.as_i64()
                        .filter(|v| (0..=i64::from(i32::MAX)).contains(v))
                        .map(|v| v as i32)
                        .ok_or_else(|| "invalid pause value".to_owned())
                })
                .collect::<Result<Vec<_>, _>>()?
        }
    };
    Ok(ParsedFrameHeader {
        statistics,
        mods,
        total_score_without_mods,
        pauses,
    })
}

fn parse_frame(value: &Value) -> Result<WireReplayFrame, String> {
    let items = value
        .as_array()
        .ok_or_else(|| "LegacyReplayFrame must be a positional array".to_owned())?;
    if items.is_empty() || items.len() > 4 {
        return Err("LegacyReplayFrame has an unexpected length".to_owned());
    }
    let time = number_f64(&items[0])
        .filter(|v| v.is_finite() && (-1_000_000.0..=60_000_000.0).contains(v))
        .ok_or_else(|| "invalid LegacyReplayFrame.Time".to_owned())?;
    let coordinate = |value: Option<&Value>| -> Result<Option<f32>, String> {
        match value {
            None | Some(Value::Nil) => Ok(None),
            Some(value) => number_f64(value)
                .filter(|v| v.is_finite() && v.abs() <= MAX_COORDINATE)
                .map(|v| Some(v as f32))
                .ok_or_else(|| "invalid LegacyReplayFrame coordinate".to_owned()),
        }
    };
    let mouse_x = coordinate(items.get(1))?;
    let mouse_y = coordinate(items.get(2))?;
    let button_state = match items.get(3) {
        None | Some(Value::Nil) => 0,
        Some(value) => value
            .as_i64()
            .filter(|v| (0..=0x1f).contains(v))
            .ok_or_else(|| "invalid LegacyReplayFrame.ButtonState".to_owned())?
            as i32,
    };
    Ok(WireReplayFrame {
        time,
        mouse_x,
        mouse_y,
        button_state,
    })
}

fn parse_bundle(value: &Value) -> Result<(ParsedFrameHeader, Vec<WireReplayFrame>), String> {
    let items = value
        .as_array()
        .ok_or_else(|| "FrameDataBundle must be a positional array".to_owned())?;
    if items.len() < 2 {
        return Err("FrameDataBundle is too short".to_owned());
    }
    let header = parse_header(&items[0])?;
    let frame_items = items[1]
        .as_array()
        .ok_or_else(|| "FrameDataBundle.Frames must be an array".to_owned())?;
    if frame_items.len() > MAX_FRAMES_PER_BUNDLE {
        return Err("frame bundle exceeds the per-bundle bound".to_owned());
    }
    let frames = frame_items
        .iter()
        .map(parse_frame)
        .collect::<Result<Vec<_>, _>>()?;
    Ok((header, frames))
}

#[async_trait]
impl Hub for SpectatorHub {
    async fn on_connected(&self, _ctx: &ConnectionContext) -> Result<(), HubError> {
        Ok(())
    }

    async fn invoke(&self, ctx: &ConnectionContext, invocation: &Invocation) -> CompletionResult {
        let args = invocation.arguments.as_slice();
        match invocation.target.as_str() {
            "BeginPlaySessionV2" => {
                let token = match parse_token(args.first()) {
                    Ok(token) => token,
                    Err(message) => return CompletionResult::Error(message),
                };
                let Some(state_value) = args.get(1) else {
                    return CompletionResult::Error("missing SpectatorState".to_owned());
                };
                let state = match parse_spectator_state(state_value) {
                    Ok(state) => state,
                    Err(message) => return CompletionResult::Error(message),
                };
                self.begin(token, state).await
            }
            "SendFrameDataV2" => {
                let token = match parse_token(args.first()) {
                    Ok(token) => token,
                    Err(message) => return CompletionResult::Error(message),
                };
                let Some(bundle_value) = args.get(1) else {
                    return CompletionResult::Error("missing FrameDataBundle".to_owned());
                };
                let (header, frames) = match parse_bundle(bundle_value) {
                    Ok(parsed) => parsed,
                    Err(message) => return CompletionResult::Error(message),
                };
                self.send_frames(token, header, frames)
            }
            "EndPlaySessionV2" => {
                let token = match parse_token(args.first()) {
                    Ok(token) => token,
                    Err(message) => return CompletionResult::Error(message),
                };
                let final_state = match parse_user_state(args.get(1)) {
                    Ok(state) => state,
                    Err(message) => return CompletionResult::Error(message),
                };
                self.end(ctx, token, final_state).await
            }
            "StartWatchingUser" => {
                // Live spectating is out of scope for v0.4.3.
                CompletionResult::Error("live spectating is not implemented".to_owned())
            }
            "EndWatchingUser" => CompletionResult::Void,
            other => CompletionResult::Error(format!("unknown hub method '{other}'")),
        }
    }

    async fn on_disconnected(&self, _ctx: &ConnectionContext) {}

    async fn on_shutdown(&self, ctx: &ConnectionContext) {
        let _ = ctx.send_invocation("ServerShuttingDown", vec![]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use nagoya_signalr::msgpack::{decode_exact, DecodeLimits};

    fn from_bytes(bytes: &[u8]) -> Value {
        decode_exact(bytes, &DecodeLimits::default()).expect("test fixture decodes")
    }

    #[test]
    fn parses_spectator_state_positional_array() {
        let value = from_bytes(&[
            0x95, // array(5)
            0xcd, 0x15, 0xf3, // beatmap id 5619
            0x00, // ruleset 0
            0x91, // mods: array(1)
            0x92, 0xa2, b'H', b'D', 0x80, // APIMod ["HD", {}]
            0x01, // Playing
            0x81, 0x05, 0x28, // map {hitresult 5 (great): 40}
        ]);
        let parsed = parse_spectator_state(&value).unwrap();
        assert_eq!(parsed.beatmap_id, Some(5619));
        assert_eq!(parsed.ruleset_id, Some(0));
        assert_eq!(parsed.mods, vec!["HD".to_owned()]);
        assert_eq!(parsed.state, 1);
        assert_eq!(parsed.maximum_statistics.get("great"), Some(&40));
    }

    #[test]
    fn parses_frame_bundle_with_positional_header_and_frames() {
        let bundle = from_bytes(&[
            0x92, // bundle array(2)
            0x96, // header array(6)
            0x2a, // total score 42
            0xcb, 0x40, 0x59, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, // accuracy 100.0
            0x01, 0x01, // combo, max combo
            0x81, 0x05, 0x01, // statistics {great: 1}
            0xc0, // score processor statistics (nil tolerated)
            0x91, // frames array(1)
            0x94, 0x0a, 0x01, 0x02, 0x01, // [time 10, x 1, y 2, buttons 1]
        ]);
        let (header, frames) = parse_bundle(&bundle).unwrap();
        assert_eq!(header.statistics.get("great"), Some(&1));
        assert_eq!(frames.len(), 1);
        assert_eq!(frames[0].time, 10.0);
        assert_eq!(frames[0].mouse_x, Some(1.0));
        assert_eq!(frames[0].mouse_y, Some(2.0));
        assert_eq!(frames[0].button_state, 1);
    }

    #[test]
    fn accepts_messagepack_csharp_datetime_offset_in_header() {
        // Header with a native timestamp extension and offset, matching
        // the C# MessagePack 3.1.12 formatter output.
        let bundle = from_bytes(&[
            0x92, 0x9a, // bundle, header array(10)
            0x2a, // total score
            0xcb, 0x40, 0x59, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x01, 0x01, 0x81, 0x05, 0x01,
            0xc0, 0x92, 0xd7, 0xff, 0x3e, 0xec, 0x85, 0x40, 0x6b, 0x27, 0x9b, 0xb5, 0x00, 0x91,
            0x92, 0xa2, b'H', b'D', 0x80, // mods [["HD", {}]]
            0x2a, // total_score_without_mods
            0x92, 0x01, 0x02, // pauses [1, 2]
            0x90, // frames []
        ]);
        let (header, frames) = parse_bundle(&bundle).unwrap();
        assert_eq!(header.mods, vec!["HD".to_owned()]);
        assert_eq!(header.total_score_without_mods, Some(42));
        assert_eq!(header.pauses, vec![1, 2]);
        assert!(frames.is_empty());
    }

    #[test]
    fn rejects_out_of_bounds_frames_and_states() {
        let bad_state = from_bytes(&[
            0x95, 0x01, 0x00, 0x90, 0x09, 0x80, // state 9 invalid
        ]);
        assert!(parse_spectator_state(&bad_state).is_err());
        let bad_frame = from_bytes(&[
            0x92, 0x96, 0x01, 0xcb, 0, 0, 0, 0, 0, 0, 0, 0, 0x00, 0x00, 0x80, 0xc0, 0x91, 0x94,
            0x0a, 0xc0, 0xc0, 0x20, // button state 32 invalid
        ]);
        assert!(parse_bundle(&bad_frame).is_err());
        let bad_frames = from_bytes(&[
            0x92, 0x96, 0x01, 0xcb, 0, 0, 0, 0, 0, 0, 0, 0, 0x00, 0x00, 0x80, 0xc0,
            0xc0, // frames not an array
        ]);
        assert!(parse_bundle(&bad_frames).is_err());
    }

    #[test]
    fn hit_result_names_cover_integer_and_string_forms() {
        assert_eq!(hit_result_name(&Value::Int(5)).as_deref(), Some("great"));
        assert_eq!(
            hit_result_name(&Value::Int(99)).as_deref(),
            Some("legacy_combo_increase")
        );
        assert_eq!(
            hit_result_name(&Value::Str("perfect".to_owned())).as_deref(),
            Some("perfect")
        );
        assert!(hit_result_name(&Value::Int(500)).is_none());
        assert!(hit_result_name(&Value::Str("bogus".to_owned())).is_none());
    }
}
