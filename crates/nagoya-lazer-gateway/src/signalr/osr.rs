//! osu!lazer spectator replay serialization to legacy `.osr` (v0.4.3).
//!
//! The official spectator server receives `BeginPlaySessionV2` /
//! `SendFrameDataV2` / `EndPlaySessionV2` frames and persists them as a
//! `.osr` score file using `LegacyScoreEncoder` (primary evidence:
//! ppy/osu-server-spectator @ `69129dd`
//! `Hubs/ScoreUploader.cs`, `Storage/FileScoreStorage.cs`; ppy/osu @
//! `88a1332` `osu.Game/Scoring/Legacy/LegacyScoreEncoder.cs`).
//! `LegacyScoreDecoder` (same repository) reads it back; the format is
//! therefore stable-compatible `.osr` with the lazer extension block
//! (`LegacyReplaySoloScoreInfo`, version >= 30000001).
//!
//! Compression: the `.osr` LZMA blocks are the standard 5-byte LZMA
//! properties + 8-byte uncompressed size header followed by an LZMA
//! stream. `lzma-rs` (pinned `=0.3.0`, MIT) writes exactly that layout.
//! Known limitation: the `LegacyBeatmapDecoder.EARLY_VERSION_TIMING_OFFSET`
//! correction for `.osu` format versions below 5 needs the beatmap file
//! version, which the spectator state does not carry; maps v5+ (all
//! current content) are unaffected.

use std::collections::BTreeMap;
use std::io::Cursor;

use lzma_rs::compress::{Options as LzmaOptions, UnpackedSize};
use md5::{Digest as _, Md5};
use nagoya_domain::{legacy_bits, Ruleset, Score, Timestamp};
use serde_json::{json, Map, Value};

/// `LegacyScoreEncoder.LATEST_VERSION` (ppy/osu @ `88a1332`).
pub const LATEST_OSR_VERSION: i32 = 30_000_019;

/// A replay frame extracted from `FrameDataBundle.Frames`.
#[derive(Debug, Clone, PartialEq)]
pub struct WireReplayFrame {
    pub time: f64,
    pub mouse_x: Option<f32>,
    pub mouse_y: Option<f32>,
    pub button_state: i32,
}

/// OSR encoding failure.
#[derive(Debug, thiserror::Error)]
pub enum OsrError {
    #[error("replay frame count exceeds the supported bound")]
    TooManyFrames,
    #[error("replay payload exceeds the supported bound")]
    TooLarge,
    #[error("LZMA compression failed: {0}")]
    Compression(String),
    #[error("beatmap or score identity is incomplete")]
    InvalidIdentity,
}

/// Inputs for encoding one score's replay.
pub struct OsrRecord<'a> {
    pub score: &'a Score,
    pub username: &'a str,
    pub beatmap_md5: &'a str,
    pub mods: &'a [String],
    pub statistics: &'a BTreeMap<String, u32>,
    pub maximum_statistics: &'a BTreeMap<String, u32>,
    pub total_score_without_mods: Option<i64>,
    pub pauses: &'a [i32],
    pub client_version: &'a str,
    pub submitted_at: Timestamp,
    pub frames: &'a [WireReplayFrame],
}

fn write_osu_string(out: &mut Vec<u8>, text: &str) {
    out.push(0x0b);
    write_uleb128(out, text.len() as u64);
    out.extend_from_slice(text.as_bytes());
}

fn write_uleb128(out: &mut Vec<u8>, mut value: u64) {
    loop {
        let mut byte = (value & 0x7f) as u8;
        value >>= 7;
        if value != 0 {
            byte |= 0x80;
        }
        out.push(byte);
        if value == 0 {
            break;
        }
    }
}

fn write_byte_array(out: &mut Vec<u8>, bytes: &[u8]) -> Result<(), OsrError> {
    let len = i32::try_from(bytes.len()).map_err(|_| OsrError::TooLarge)?;
    out.extend_from_slice(&len.to_le_bytes());
    out.extend_from_slice(bytes);
    Ok(())
}

fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (if m <= 2 { y + 1 } else { y }, m, d)
}

/// Invariant-culture approximation of `DateTimeOffset.ToString()` used
/// by `LegacyScoreEncoder` for the informational score hash string.
fn format_date_hash(ts: Timestamp) -> String {
    let days = ts.unix().div_euclid(86_400);
    let secs = ts.unix().rem_euclid(86_400);
    let (y, m, d) = civil_from_days(days);
    format!(
        "{m:02}/{d:02}/{y:04} {:02}:{:02}:{:02} +00:00",
        secs / 3600,
        (secs % 3600) / 60,
        secs % 60
    )
}

/// Map lazer mod acronyms to the legacy bitfield
/// (`Ruleset.ConvertToLegacyMods` in ppy/osu @ `88a1332` + ruleset
/// overrides). Unknown acronyms have no legacy bit and are omitted;
/// the full acronym list remains in the lazer extension JSON.
pub fn acronyms_to_legacy_bits(acronyms: &[String], _ruleset: Ruleset) -> u32 {
    let mut bits = 0u32;
    for acronym in acronyms {
        bits |= match acronym.as_str() {
            "NF" => legacy_bits::NOFAIL,
            "EZ" => legacy_bits::EASY,
            "TD" => legacy_bits::TOUCHSCREEN,
            "HD" => legacy_bits::HIDDEN,
            "HR" => legacy_bits::HARDROCK,
            "SD" => legacy_bits::SUDDENDEATH,
            "DT" => legacy_bits::DOUBLETIME,
            "RX" => legacy_bits::RELAX,
            "HT" => legacy_bits::HALFTIME,
            "NC" => legacy_bits::NIGHTCORE | legacy_bits::DOUBLETIME,
            "FL" => legacy_bits::FLASHLIGHT,
            "AU" => legacy_bits::AUTOPLAY,
            "SO" => legacy_bits::SPUNOUT,
            "AP" => legacy_bits::AUTOPILOT,
            "PF" => legacy_bits::PERFECT | legacy_bits::SUDDENDEATH,
            "SV2" | "V2" => legacy_bits::SCOREV2,
            "FI" => legacy_bits::FADEIN,
            "RN" | "RD" => legacy_bits::RANDOM,
            "CN" => legacy_bits::CINEMA | legacy_bits::AUTOPLAY,
            "TP" => legacy_bits::TARGET,
            "MR" => legacy_bits::MIRROR,
            "4K" => legacy_bits::KEY4,
            "5K" => legacy_bits::KEY5,
            "6K" => legacy_bits::KEY6,
            "7K" => legacy_bits::KEY7,
            "8K" => legacy_bits::KEY8,
            "9K" => legacy_bits::KEY9,
            "1K" => legacy_bits::KEY1,
            "2K" => legacy_bits::KEY2,
            "3K" => legacy_bits::KEY3,
            "COOP" => legacy_bits::KEYCOOP,
            _ => 0,
        };
    }
    bits
}

fn statistics_json(stats: &BTreeMap<String, u32>) -> Value {
    let mut map = Map::new();
    for (name, count) in stats {
        if *count > 0 {
            map.insert(name.clone(), json!(count));
        }
    }
    Value::Object(map)
}

fn build_score_info_json(record: &OsrRecord<'_>) -> String {
    let mods: Vec<Value> = record
        .mods
        .iter()
        .map(|acronym| json!({ "acronym": acronym }))
        .collect();
    let total_without_mods = record
        .total_score_without_mods
        .filter(|v| *v > 0)
        .map(Value::from)
        .unwrap_or(Value::Null);
    let info = json!({
        "online_id": record.score.id.0,
        "mods": mods,
        "statistics": statistics_json(record.statistics),
        "maximum_statistics": statistics_json(record.maximum_statistics),
        "client_version": record.client_version,
        "rank": record.score.grade.as_lazer_str(),
        "user_id": record.score.user_id.get(),
        "total_score_without_mods": total_without_mods,
        "pauses": record.pauses,
    });
    info.to_string()
}

fn replay_string(frames: &[WireReplayFrame]) -> Result<String, OsrError> {
    let mut out = String::new();
    let mut last_time = 0i64;
    for frame in frames {
        let time = frame.time.round();
        if !time.is_finite() || time < i64::MIN as f64 || time > i64::MAX as f64 {
            return Err(OsrError::TooManyFrames);
        }
        let time = time as i64;
        let mouse_x = frame.mouse_x.unwrap_or(0.0);
        let mouse_y = frame.mouse_y.unwrap_or(0.0);
        use std::fmt::Write as _;
        let _ = write!(
            out,
            "{}|{}|{}|{},",
            time - last_time,
            mouse_x,
            mouse_y,
            frame.button_state
        );
        last_time = time;
        if out.len() > 16 * 1024 * 1024 {
            return Err(OsrError::TooLarge);
        }
    }
    out.push_str("-12345|0|0|0");
    Ok(out)
}

pub fn compress_lzma(data: &str) -> Result<Vec<u8>, OsrError> {
    let mut output = Vec::new();
    let options = LzmaOptions {
        unpacked_size: UnpackedSize::WriteToHeader(Some(data.len() as u64)),
    };
    lzma_rs::lzma_compress_with_options(&mut Cursor::new(data.as_bytes()), &mut output, &options)
        .map_err(|err| OsrError::Compression(err.to_string()))?;
    if output.len() > 16 * 1024 * 1024 {
        return Err(OsrError::TooLarge);
    }
    Ok(output)
}

/// Encode one replay as a legacy `.osr` binary.
pub fn encode_osr(record: &OsrRecord<'_>) -> Result<Vec<u8>, OsrError> {
    if record.beatmap_md5.is_empty() || record.username.is_empty() {
        return Err(OsrError::InvalidIdentity);
    }
    let mut out = Vec::with_capacity(1024);
    // Ruleset online ID (0..3) and score format version (LE int32).
    out.push(record.score.ruleset.stable_mode_byte());
    out.extend_from_slice(&LATEST_OSR_VERSION.to_le_bytes());

    write_osu_string(&mut out, record.beatmap_md5);
    write_osu_string(&mut out, record.username);
    let hash_source = format!(
        "lazer-{}-{}",
        record.username,
        format_date_hash(record.submitted_at)
    );
    let hash = Md5::digest(hash_source.as_bytes());
    let hash_hex: String = hash.iter().map(|b| format!("{b:02x}")).collect();
    write_osu_string(&mut out, &hash_hex);

    let counts = &record.score.counts;
    for count in [
        counts.n300,
        counts.n100,
        counts.n50,
        counts.n_geki,
        counts.n_katu,
        counts.n_miss,
    ] {
        out.extend_from_slice(&(count.min(u16::MAX as u32) as u16).to_le_bytes());
    }
    let total_score = i32::try_from(record.score.client_total_score).unwrap_or(i32::MAX);
    out.extend_from_slice(&total_score.to_le_bytes());
    let max_combo = record.score.client_max_combo.min(u16::MAX as u32) as u16;
    out.extend_from_slice(&max_combo.to_le_bytes());
    let perfect = counts.n_miss == 0 && counts.n100 == 0 && counts.n50 == 0 && counts.n_katu == 0;
    out.push(u8::from(perfect));
    let legacy_mods = acronyms_to_legacy_bits(record.mods, record.score.ruleset);
    out.extend_from_slice(&(legacy_mods as i32).to_le_bytes());
    // Health graph is not streamed by the spectator protocol.
    write_osu_string(&mut out, "");

    // DateTimeOffset.UtcTicks: .NET ticks (100ns) since 0001-01-01.
    let ticks = record
        .submitted_at
        .unix()
        .saturating_mul(10_000_000)
        .saturating_add(621_355_968_000_000_000);
    out.extend_from_slice(&ticks.to_le_bytes());

    let frames_text = replay_string(record.frames)?;
    let compressed_replay = compress_lzma(&frames_text)?;
    write_byte_array(&mut out, &compressed_replay)?;

    // LegacyOnlineID = -1 for lazer solo scores (the online ID lives in
    // the lazer extension block).
    out.extend_from_slice(&(-1i64).to_le_bytes());

    let score_info_json = build_score_info_json(record);
    let compressed_info = compress_lzma(&score_info_json)?;
    write_byte_array(&mut out, &compressed_info)?;

    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use nagoya_domain::{
        AccuracySource, BeatmapId, ClientKind, Grade, HitCounts, ModConfiguration, RankingCategory,
        ScoreId, UserId,
    };

    fn score() -> Score {
        Score {
            id: ScoreId(42),
            user_id: UserId::new_trusted(4),
            beatmap_id: BeatmapId::new_trusted(90011),
            ruleset: Ruleset::Osu,
            mods: ModConfiguration::Lazer {
                acronyms: vec!["HD".to_owned()],
            },
            ranking_category: RankingCategory::Vanilla,
            client_kind: ClientKind::Lazer {
                version: "test".to_owned(),
            },
            submission_key: "token".to_owned(),
            counts: HitCounts {
                n300: 40,
                ..HitCounts::default()
            },
            judgement_stats: None,
            grade: Grade::X,
            passed: true,
            perfect: false,
            client_total_score: 1_000_000,
            client_accuracy: Some(100.0),
            client_max_combo: 40,
            accuracy_percent: 100.0,
            accuracy_source: AccuracySource::ServerComputed,
            competitive: true,
            unranked_reason: None,
            performance: None,
            replay: None,
            submitted_at: Timestamp::from_unix(1_797_729_304),
        }
    }

    #[test]
    fn lzma_matches_standard_alone_header_and_roundtrips() {
        let text = "10|256|192|1,10|256|192|0,-12345|0|0|0";
        let compressed = compress_lzma(text).unwrap();
        // 1 props byte + 4 dict size + 8 uncompressed size + stream.
        assert!(compressed.len() > 13);
        assert_eq!(&compressed[5..13], &(text.len() as u64).to_le_bytes());
        let mut decoded = Vec::new();
        lzma_rs::lzma_decompress(&mut Cursor::new(&compressed), &mut decoded).unwrap();
        assert_eq!(decoded, text.as_bytes());
    }

    #[test]
    fn encodes_legacy_osr_layout_and_lazer_extension() {
        let frames = vec![
            WireReplayFrame {
                time: 10.0,
                mouse_x: Some(256.0),
                mouse_y: Some(192.0),
                button_state: 1,
            },
            WireReplayFrame {
                time: 20.0,
                mouse_x: Some(256.0),
                mouse_y: Some(192.0),
                button_state: 0,
            },
        ];
        let stats = BTreeMap::from([("great".to_owned(), 40u32)]);
        let max_stats = BTreeMap::from([("great".to_owned(), 40u32)]);
        let mods = vec!["HD".to_owned()];
        let record = OsrRecord {
            score: &score(),
            username: "lablazer",
            beatmap_md5: "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
            mods: &mods,
            statistics: &stats,
            maximum_statistics: &max_stats,
            total_score_without_mods: Some(1_000_000),
            pauses: &[],
            client_version: "b20260101",
            submitted_at: Timestamp::from_unix(1_797_729_304),
            frames: &frames,
        };
        let bytes = encode_osr(&record).unwrap();
        assert_eq!(bytes[0], 0); // osu! ruleset
        assert_eq!(&bytes[1..5], &LATEST_OSR_VERSION.to_le_bytes());

        // Parse the header manually to verify the legacy layout.
        let mut pos = 5;
        let read_osu_string = |pos: &mut usize| -> String {
            assert_eq!(bytes[*pos], 0x0b);
            *pos += 1;
            let mut len = 0u64;
            let mut shift = 0;
            loop {
                let b = bytes[*pos];
                *pos += 1;
                len |= ((b & 0x7f) as u64) << shift;
                if b & 0x80 == 0 {
                    break;
                }
                shift += 7;
            }
            let s = String::from_utf8(bytes[*pos..*pos + len as usize].to_vec()).unwrap();
            *pos += len as usize;
            s
        };
        assert_eq!(
            read_osu_string(&mut pos),
            "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"
        );
        assert_eq!(read_osu_string(&mut pos), "lablazer");
        let hash = read_osu_string(&mut pos);
        assert_eq!(hash.len(), 32);
        pos += 12 + 4 + 2 + 1 + 4; // counts, score, combo, perfect, mods
        assert_eq!(read_osu_string(&mut pos), ""); // health graph
        pos += 8; // ticks
        let replay_len = i32::from_le_bytes(bytes[pos..pos + 4].try_into().unwrap()) as usize;
        pos += 4;
        let replay_block = &bytes[pos..pos + replay_len];
        pos += replay_len;
        let mut replay_raw = Vec::new();
        lzma_rs::lzma_decompress(&mut Cursor::new(replay_block), &mut replay_raw).unwrap();
        let replay_text = String::from_utf8(replay_raw).unwrap();
        assert_eq!(replay_text, "10|256|192|1,10|256|192|0,-12345|0|0|0");
        assert_eq!(
            i64::from_le_bytes(bytes[pos..pos + 8].try_into().unwrap()),
            -1
        );
        pos += 8;
        let info_len = i32::from_le_bytes(bytes[pos..pos + 4].try_into().unwrap()) as usize;
        pos += 4;
        let info_block = &bytes[pos..pos + info_len];
        let mut info_raw = Vec::new();
        lzma_rs::lzma_decompress(&mut Cursor::new(info_block), &mut info_raw).unwrap();
        let info_text = String::from_utf8(info_raw).unwrap();
        let info: Value = serde_json::from_str(&info_text).unwrap();
        assert_eq!(info["online_id"], 42);
        assert_eq!(info["user_id"], 4);
        assert_eq!(info["rank"], "X");
        assert_eq!(info["mods"][0]["acronym"], "HD");
        assert_eq!(info["statistics"]["great"], 40);
        assert_eq!(info["maximum_statistics"]["great"], 40);
        assert_eq!(info["pauses"], json!([]));
        assert_eq!(pos + info_len, bytes.len());
    }

    #[test]
    fn mod_acronyms_map_to_legacy_bits() {
        let acronyms = vec!["HD".to_owned(), "DT".to_owned(), "NF".to_owned()];
        let bits = acronyms_to_legacy_bits(&acronyms, Ruleset::Osu);
        assert_eq!(
            bits,
            legacy_bits::HIDDEN | legacy_bits::DOUBLETIME | legacy_bits::NOFAIL
        );
        let nc = acronyms_to_legacy_bits(&["NC".to_owned()], Ruleset::Osu);
        assert_eq!(nc, legacy_bits::NIGHTCORE | legacy_bits::DOUBLETIME);
    }
}
