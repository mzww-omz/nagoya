//! JSON encoding/decoding for typed room event details (v0.7.0).
//!
//! Field names follow osu-server-spectator @ `69129dd`
//! `MatchStartedEventDetail` (`room_type`, optional `slots`, optional
//! `teams`); map keys are integer user IDs as JSON object keys.

use std::collections::BTreeMap;

use nagoya_domain::UserId;
use nagoya_multiplayer::{MatchStartedDetail, RoomEventDetail};

pub(crate) fn encode_detail(detail: &RoomEventDetail) -> serde_json::Value {
    match detail {
        RoomEventDetail::MatchStarted(detail) => {
            let mut map = serde_json::Map::new();
            map.insert(
                "room_type".to_owned(),
                serde_json::Value::String(detail.room_type.clone()),
            );
            if let Some(slots) = &detail.slots {
                let mut obj = serde_json::Map::new();
                for (user_id, slot) in slots {
                    obj.insert(user_id.get().to_string(), serde_json::json!(slot));
                }
                map.insert("slots".to_owned(), serde_json::Value::Object(obj));
            }
            if let Some(teams) = &detail.teams {
                let mut obj = serde_json::Map::new();
                for (user_id, team) in teams {
                    obj.insert(
                        user_id.get().to_string(),
                        serde_json::Value::String(team.clone()),
                    );
                }
                map.insert("teams".to_owned(), serde_json::Value::Object(obj));
            }
            serde_json::Value::Object(map)
        }
    }
}

pub(crate) fn decode_detail(raw: &str) -> Result<RoomEventDetail, nagoya_core::StorageError> {
    let invalid =
        |msg: &str| nagoya_core::StorageError::Other(format!("invalid room event detail: {msg}"));
    let value: serde_json::Value =
        serde_json::from_str(raw).map_err(|e| invalid(&e.to_string()))?;
    let object = value
        .as_object()
        .ok_or_else(|| invalid("expected a JSON object"))?;
    let room_type = object
        .get("room_type")
        .and_then(|v| v.as_str())
        .ok_or_else(|| invalid("missing room_type"))?
        .to_owned();
    let slots = match object.get("slots") {
        None | Some(serde_json::Value::Null) => None,
        Some(serde_json::Value::Object(map)) => {
            let mut out = BTreeMap::new();
            for (key, value) in map {
                let user_id: i32 = key.parse().map_err(|_| invalid("invalid slots key"))?;
                let user_id =
                    UserId::new(user_id).ok_or_else(|| invalid("invalid slots user id"))?;
                let slot: u8 = value
                    .as_u64()
                    .and_then(|v| u8::try_from(v).ok())
                    .ok_or_else(|| invalid("invalid slot index"))?;
                out.insert(user_id, slot);
            }
            Some(out)
        }
        Some(_) => return Err(invalid("slots must be an object")),
    };
    let teams = match object.get("teams") {
        None | Some(serde_json::Value::Null) => None,
        Some(serde_json::Value::Object(map)) => {
            let mut out = BTreeMap::new();
            for (key, value) in map {
                let user_id: i32 = key.parse().map_err(|_| invalid("invalid teams key"))?;
                let user_id =
                    UserId::new(user_id).ok_or_else(|| invalid("invalid teams user id"))?;
                let team = value
                    .as_str()
                    .filter(|t| *t == "red" || *t == "blue")
                    .ok_or_else(|| invalid("invalid team value"))?
                    .to_owned();
                out.insert(user_id, team);
            }
            Some(out)
        }
        Some(_) => return Err(invalid("teams must be an object")),
    };
    Ok(RoomEventDetail::MatchStarted(MatchStartedDetail {
        room_type,
        slots,
        teams,
    }))
}
