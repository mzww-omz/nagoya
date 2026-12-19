//! SignalR hub protocol messages and the JSON handshake.
//!
//! Wire contracts (ASP.NET Core SignalR MessagePack hub protocol, as
//! spoken by the pinned lazer client ppy/osu @ `88a1332`
//! `HubClientConnector.cs` → `AddMessagePackProtocol`):
//!
//! - **Handshake** (first exchange on the transport): the client sends
//!   a JSON object `{"protocol":"messagepack","version":1}` terminated
//!   by the record-separator byte `0x1E`; the server replies `{}` +
//!   `0x1E` on success or `{"error":"..."}` + `0x1E` on failure.
//! - **Messages**: VarInt-framed MessagePack arrays (see
//!   [`crate::framing`]). The first array element is the message type:
//!   1 invocation, 2 stream item, 3 completion, 4 stream invocation,
//!   5 cancel invocation, 6 ping, 7 close.
//!
//! Message layouts (MessagePack arrays):
//!
//! ```text
//! Invocation   [1, headers, invocationId?, target, [args...], [streamIds...]]
//! StreamItem    [2, headers, invocationId, item]
//! Completion   [3, headers, invocationId, resultKind, result?]
//!              resultKind (aspnetcore MessagePackHubProtocolWorker):
//!              1 = error (result is the error string), 2 = void (no
//!              result field), 3 = value
//! Cancel       [5, headers, invocationId?]
//! Ping         [6]
//! Close        [7, error?]
//! ```

use serde_json::json;

use crate::msgpack::{self, CodecError, DecodeLimits, Value};
use thiserror::Error;

/// The record separator terminating handshake messages.
pub const HANDSHAKE_SEPARATOR: u8 = 0x1e;

/// Maximum handshake request size (ASP.NET Core default is 4 KiB... the
/// handshake is a small JSON object; bound it tightly).
pub const MAX_HANDSHAKE_BYTES: usize = 4 * 1024;

/// The result of a completed hub method invocation.
#[derive(Debug, Clone, PartialEq)]
pub enum CompletionResult {
    /// The method returned no value (`Task`-returning hub methods).
    Void,
    /// The method failed; the string is delivered to the client caller.
    Error(String),
    /// The method returned a value.
    Value(Value),
}

/// A parsed hub protocol message.
#[derive(Debug, Clone, PartialEq)]
pub enum HubMessage {
    /// A method invocation. `invocation_id` is `None` for non-blocking
    /// invocations (server-to-client events) where no completion is
    /// expected.
    Invocation {
        invocation_id: Option<String>,
        target: String,
        arguments: Vec<Value>,
    },
    /// A streaming item (not used by the metadata hub; parsed so the
    /// driver can reject it explicitly).
    StreamItem { invocation_id: String },
    /// A completion of a previously-sent invocation.
    Completion {
        invocation_id: String,
        result: CompletionResult,
    },
    /// A stream invocation (not used by the metadata hub).
    StreamInvocation {
        invocation_id: Option<String>,
        target: String,
        arguments: Vec<Value>,
    },
    /// Cancellation of a streaming invocation.
    CancelInvocation { invocation_id: Option<String> },
    /// Keepalive ping.
    Ping,
    /// Close (server-initiated disconnect).
    Close { error: Option<String> },
}

/// Hub protocol parse/encode failures.
#[derive(Debug, Error)]
pub enum ProtocolError {
    #[error("messagepack codec error: {0}")]
    Codec(#[from] CodecError),
    #[error("hub message is not an array")]
    NotAnArray,
    #[error("hub message array is empty")]
    EmptyArray,
    #[error("unknown hub message type {0}")]
    UnknownType(i64),
    #[error("malformed {0} message: {1}")]
    Malformed(&'static str, &'static str),
    #[error("handshake request exceeds {MAX_HANDSHAKE_BYTES} bytes")]
    HandshakeTooLarge,
    #[error("handshake request is not valid JSON: {0}")]
    HandshakeJson(String),
    #[error("unsupported hub protocol '{0}' (this server speaks 'messagepack')")]
    UnsupportedProtocol(String),
    #[error("unsupported handshake version {0}")]
    UnsupportedVersion(i64),
}

fn expect_str(value: &Value, what: &'static str) -> Result<String, ProtocolError> {
    value
        .as_str()
        .map(str::to_owned)
        .ok_or(ProtocolError::Malformed(what, "expected a string"))
}

fn expect_opt_str(value: &Value, what: &'static str) -> Result<Option<String>, ProtocolError> {
    if value.is_nil() {
        Ok(None)
    } else {
        Ok(Some(expect_str(value, what)?))
    }
}

fn expect_headers(value: &Value) -> Result<(), ProtocolError> {
    // Headers are a map; the hubs use none, but accept and ignore any
    // well-formed map so future headers do not break parsing.
    match value {
        Value::Map(_) => Ok(()),
        _ => Err(ProtocolError::Malformed("headers", "expected a map")),
    }
}

impl HubMessage {
    /// Parse one MessagePack payload into a hub message.
    pub fn parse(payload: &[u8], limits: &DecodeLimits) -> Result<Self, ProtocolError> {
        let value = msgpack::decode_exact(payload, limits)?;
        let items = value.as_array().ok_or(ProtocolError::NotAnArray)?;
        let Some(type_value) = items.first() else {
            return Err(ProtocolError::EmptyArray);
        };
        let type_id = type_value
            .as_i64()
            .ok_or(ProtocolError::Malformed("type", "expected an integer"))?;
        let rest = &items[1..];
        match type_id {
            1 => {
                // [1, headers, invocationId?, target, [args], [streamIds]]
                if rest.len() != 5 {
                    return Err(ProtocolError::Malformed(
                        "invocation",
                        "expected 5 fields after the type byte",
                    ));
                }
                expect_headers(&rest[0])?;
                let invocation_id = expect_opt_str(&rest[1], "invocationId")?;
                let target = expect_str(&rest[2], "target")?;
                let arguments = rest[3]
                    .as_array()
                    .ok_or(ProtocolError::Malformed("arguments", "expected an array"))?
                    .to_vec();
                // Stream ids are accepted and ignored (no streaming methods).
                if rest[4].as_array().is_none() {
                    return Err(ProtocolError::Malformed("streamIds", "expected an array"));
                }
                Ok(HubMessage::Invocation {
                    invocation_id,
                    target,
                    arguments,
                })
            }
            2 => {
                if rest.len() < 2 {
                    return Err(ProtocolError::Malformed("streamItem", "too short"));
                }
                expect_headers(&rest[0])?;
                let invocation_id = expect_str(&rest[1], "invocationId")?;
                Ok(HubMessage::StreamItem { invocation_id })
            }
            3 => {
                // [3, headers, invocationId, resultKind, result?]
                if rest.len() < 3 {
                    return Err(ProtocolError::Malformed("completion", "too short"));
                }
                expect_headers(&rest[0])?;
                let invocation_id = expect_str(&rest[1], "invocationId")?;
                let kind = rest[2].as_i64().ok_or(ProtocolError::Malformed(
                    "resultKind",
                    "expected an integer",
                ))?;
                let result = match kind {
                    // Result kinds per aspnetcore MessagePackHubProtocolWorker:
                    // ErrorResult = 1, VoidResult = 2, NonVoidResult = 3.
                    1 => CompletionResult::Error(expect_str(
                        rest.get(3).unwrap_or(&Value::Nil),
                        "error",
                    )?),
                    2 => CompletionResult::Void,
                    3 => CompletionResult::Value(rest.get(3).cloned().unwrap_or(Value::Nil)),
                    other => {
                        return Err(ProtocolError::Malformed(
                            "resultKind",
                            match other {
                                0 => "0 is not a valid result kind",
                                _ => "unknown result kind",
                            },
                        ))
                    }
                };
                Ok(HubMessage::Completion {
                    invocation_id,
                    result,
                })
            }
            4 => {
                if rest.len() != 5 {
                    return Err(ProtocolError::Malformed(
                        "streamInvocation",
                        "expected 5 fields after the type byte",
                    ));
                }
                expect_headers(&rest[0])?;
                let invocation_id = expect_opt_str(&rest[1], "invocationId")?;
                let target = expect_str(&rest[2], "target")?;
                let arguments = rest[3]
                    .as_array()
                    .ok_or(ProtocolError::Malformed("arguments", "expected an array"))?
                    .to_vec();
                Ok(HubMessage::StreamInvocation {
                    invocation_id,
                    target,
                    arguments,
                })
            }
            5 => {
                if rest.len() != 2 {
                    return Err(ProtocolError::Malformed("cancelInvocation", "too short"));
                }
                expect_headers(&rest[0])?;
                let invocation_id = expect_opt_str(&rest[1], "invocationId")?;
                Ok(HubMessage::CancelInvocation { invocation_id })
            }
            6 => Ok(HubMessage::Ping),
            7 => {
                let error = match rest.first() {
                    None => None,
                    Some(value) => expect_opt_str(value, "error")?,
                };
                // Optional allowReconnect boolean (stateful reconnects);
                // accepted and ignored — Nagoya never offers them.
                if let Some(value) = rest.get(2) {
                    if !matches!(value, Value::Bool(_)) {
                        return Err(ProtocolError::Malformed(
                            "close",
                            "allowReconnect must be a boolean",
                        ));
                    }
                }
                Ok(HubMessage::Close { error })
            }
            other => Err(ProtocolError::UnknownType(other)),
        }
    }

    /// Encode the message as a MessagePack payload (without framing).
    pub fn encode(&self, max_bytes: usize) -> Result<Vec<u8>, ProtocolError> {
        let value = match self {
            HubMessage::Invocation {
                invocation_id,
                target,
                arguments,
            } => Value::Array(vec![
                Value::Int(1),
                Value::Map(vec![]),
                match invocation_id {
                    Some(id) => Value::Str(id.clone()),
                    None => Value::Nil,
                },
                Value::Str(target.clone()),
                Value::Array(arguments.clone()),
                Value::Array(vec![]),
            ]),
            HubMessage::StreamItem { invocation_id } => Value::Array(vec![
                Value::Int(2),
                Value::Map(vec![]),
                Value::Str(invocation_id.clone()),
                Value::Nil,
            ]),
            HubMessage::Completion {
                invocation_id,
                result,
            } => {
                let (kind, result_value) = match result {
                    // Result kinds per aspnetcore MessagePackHubProtocolWorker:
                    // ErrorResult = 1, VoidResult = 2, NonVoidResult = 3.
                    CompletionResult::Error(message) => (1, Some(Value::Str(message.clone()))),
                    CompletionResult::Void => (2, None),
                    CompletionResult::Value(value) => (3, Some(value.clone())),
                };
                let mut items = vec![
                    Value::Int(3),
                    Value::Map(vec![]),
                    Value::Str(invocation_id.clone()),
                    Value::Int(kind),
                ];
                if let Some(value) = result_value {
                    items.push(value);
                }
                Value::Array(items)
            }
            HubMessage::StreamInvocation {
                invocation_id,
                target,
                arguments,
            } => Value::Array(vec![
                Value::Int(4),
                Value::Map(vec![]),
                match invocation_id {
                    Some(id) => Value::Str(id.clone()),
                    None => Value::Nil,
                },
                Value::Str(target.clone()),
                Value::Array(arguments.clone()),
                Value::Array(vec![]),
            ]),
            HubMessage::CancelInvocation { invocation_id } => Value::Array(vec![
                Value::Int(5),
                Value::Map(vec![]),
                match invocation_id {
                    Some(id) => Value::Str(id.clone()),
                    None => Value::Nil,
                },
            ]),
            HubMessage::Ping => Value::Array(vec![Value::Int(6)]),
            // [7, error, allowReconnect] — aspnetcore WriteCloseMessage
            // always writes three elements; allowReconnect is false
            // (Nagoya does not offer stateful reconnects).
            HubMessage::Close { error } => Value::Array(vec![
                Value::Int(7),
                match error {
                    Some(message) => Value::Str(message.clone()),
                    None => Value::Nil,
                },
                Value::Bool(false),
            ]),
        };
        Ok(msgpack::encode(&value, max_bytes)?)
    }
}

/// A parsed client handshake request.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HandshakeRequest {
    /// The requested hub protocol (`messagepack`).
    pub protocol: String,
    /// The requested protocol version (1).
    pub version: i64,
}

impl HandshakeRequest {
    /// Parse a handshake request (bytes before the `0x1E` separator).
    pub fn parse(bytes: &[u8]) -> Result<Self, ProtocolError> {
        if bytes.len() > MAX_HANDSHAKE_BYTES {
            return Err(ProtocolError::HandshakeTooLarge);
        }
        let json: serde_json::Value = serde_json::from_slice(bytes)
            .map_err(|e| ProtocolError::HandshakeJson(e.to_string()))?;
        let protocol = json
            .get("protocol")
            .and_then(|v| v.as_str())
            .unwrap_or_default()
            .to_owned();
        let version = json.get("version").and_then(|v| v.as_i64()).unwrap_or(0);
        if protocol != "messagepack" {
            return Err(ProtocolError::UnsupportedProtocol(protocol));
        }
        if version != 1 {
            return Err(ProtocolError::UnsupportedVersion(version));
        }
        Ok(HandshakeRequest { protocol, version })
    }
}

/// Encode a successful handshake response (`{}` + separator).
pub fn handshake_success() -> Vec<u8> {
    let mut out = b"{}".to_vec();
    out.push(HANDSHAKE_SEPARATOR);
    out
}

/// Encode a failed handshake response (`{"error":...}` + separator).
pub fn handshake_error(message: &str) -> Vec<u8> {
    let mut out = json!({ "error": message }).to_string().into_bytes();
    out.push(HANDSHAKE_SEPARATOR);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn limits() -> DecodeLimits {
        DecodeLimits::default()
    }

    #[test]
    fn invocation_roundtrip() {
        let message = HubMessage::Invocation {
            invocation_id: Some("abc".to_owned()),
            target: "UpdateStatus".to_owned(),
            arguments: vec![Value::Int(2)],
        };
        let bytes = message.encode(4096).unwrap();
        let parsed = HubMessage::parse(&bytes, &limits()).unwrap();
        assert_eq!(parsed, message);
    }

    #[test]
    fn nonblocking_invocation_roundtrip() {
        let message = HubMessage::Invocation {
            invocation_id: None,
            target: "UserPresenceUpdated".to_owned(),
            arguments: vec![Value::Int(4), Value::Nil],
        };
        let bytes = message.encode(4096).unwrap();
        assert_eq!(HubMessage::parse(&bytes, &limits()).unwrap(), message);
    }

    #[test]
    fn completion_roundtrips_all_result_kinds() {
        for result in [
            CompletionResult::Void,
            CompletionResult::Error("boom".to_owned()),
            CompletionResult::Value(Value::Array(vec![Value::Int(1)])),
        ] {
            let message = HubMessage::Completion {
                invocation_id: "7".to_owned(),
                result,
            };
            let bytes = message.encode(4096).unwrap();
            assert_eq!(HubMessage::parse(&bytes, &limits()).unwrap(), message);
        }
    }

    #[test]
    fn void_completion_has_no_result_field() {
        // [3, {}, "7", 1] — exactly four elements.
        let message = HubMessage::Completion {
            invocation_id: "7".to_owned(),
            result: CompletionResult::Void,
        };
        let bytes = message.encode(4096).unwrap();
        let (value, _) = msgpack::decode(&bytes, &limits()).unwrap();
        assert_eq!(value.as_array().unwrap().len(), 4);
    }

    #[test]
    fn ping_and_close_roundtrip() {
        for message in [
            HubMessage::Ping,
            HubMessage::Close { error: None },
            HubMessage::Close {
                error: Some("bye".to_owned()),
            },
        ] {
            let bytes = message.encode(4096).unwrap();
            assert_eq!(HubMessage::parse(&bytes, &limits()).unwrap(), message);
        }
    }

    #[test]
    fn rejects_malformed_messages() {
        // Not an array.
        let bytes = msgpack::encode(&Value::Int(1), 4096).unwrap();
        assert!(matches!(
            HubMessage::parse(&bytes, &limits()),
            Err(ProtocolError::NotAnArray)
        ));
        // Unknown type.
        let bytes = msgpack::encode(&Value::Array(vec![Value::Int(99)]), 4096).unwrap();
        assert!(matches!(
            HubMessage::parse(&bytes, &limits()),
            Err(ProtocolError::UnknownType(99))
        ));
        // Invocation with wrong field count.
        let bytes =
            msgpack::encode(&Value::Array(vec![Value::Int(1), Value::Map(vec![])]), 4096).unwrap();
        assert!(matches!(
            HubMessage::parse(&bytes, &limits()),
            Err(ProtocolError::Malformed("invocation", _))
        ));
    }

    /// Golden bytes derived independently from the aspnetcore
    /// MessagePackHubProtocolWorker writer semantics
    /// (dotnet/aspnetcore `WriteCompletionMessage`/`WritePingMessage`/
    /// `WriteCloseMessage`/`WriteInvocationMessage`) — not from this
    /// crate's own encoder — so a convention drift cannot round-trip
    /// unnoticed.
    #[test]
    fn golden_bytes_match_aspnetcore_writer() {
        // Void completion: [3, {}, "1", 2] (VoidResult = 2).
        let message = HubMessage::Completion {
            invocation_id: "1".to_owned(),
            result: CompletionResult::Void,
        };
        assert_eq!(
            message.encode(4096).unwrap(),
            vec![0x94, 0x03, 0x80, 0xa1, 0x31, 0x02]
        );

        // Error completion: [3, {}, "1", 1, "boom"] (ErrorResult = 1).
        let message = HubMessage::Completion {
            invocation_id: "1".to_owned(),
            result: CompletionResult::Error("boom".to_owned()),
        };
        assert_eq!(
            message.encode(4096).unwrap(),
            vec![0x95, 0x03, 0x80, 0xa1, 0x31, 0x01, 0xa4, b'b', b'o', b'o', b'm']
        );

        // Value completion: [3, {}, "1", 3, 42] (NonVoidResult = 3).
        let message = HubMessage::Completion {
            invocation_id: "1".to_owned(),
            result: CompletionResult::Value(Value::Int(42)),
        };
        assert_eq!(
            message.encode(4096).unwrap(),
            vec![0x95, 0x03, 0x80, 0xa1, 0x31, 0x03, 0x2a]
        );

        // Ping: [6].
        assert_eq!(HubMessage::Ping.encode(4096).unwrap(), vec![0x91, 0x06]);

        // Close without error: [7, nil, false] (allowReconnect=false).
        let message = HubMessage::Close { error: None };
        assert_eq!(message.encode(4096).unwrap(), vec![0x93, 0x07, 0xc0, 0xc2]);

        // Non-blocking invocation:
        // [1, {}, nil, "Target", [1], []].
        let message = HubMessage::Invocation {
            invocation_id: None,
            target: "Target".to_owned(),
            arguments: vec![Value::Int(1)],
        };
        assert_eq!(
            message.encode(4096).unwrap(),
            vec![
                0x96, 0x01, 0x80, 0xc0, 0xa6, b'T', b'a', b'r', b'g', b'e', b't', 0x91, 0x01, 0x90
            ]
        );
    }

    #[test]
    fn handshake_parsing() {
        let request =
            HandshakeRequest::parse(br#"{"protocol":"messagepack","version":1}"#).unwrap();
        assert_eq!(request.protocol, "messagepack");
        assert_eq!(request.version, 1);

        assert!(matches!(
            HandshakeRequest::parse(br#"{"protocol":"json","version":1}"#),
            Err(ProtocolError::UnsupportedProtocol(_))
        ));
        assert!(matches!(
            HandshakeRequest::parse(br#"{"protocol":"messagepack","version":2}"#),
            Err(ProtocolError::UnsupportedVersion(2))
        ));
        assert!(matches!(
            HandshakeRequest::parse(b"not json"),
            Err(ProtocolError::HandshakeJson(_))
        ));
        let huge = vec![b'a'; MAX_HANDSHAKE_BYTES + 1];
        assert!(matches!(
            HandshakeRequest::parse(&huge),
            Err(ProtocolError::HandshakeTooLarge)
        ));
    }

    #[test]
    fn handshake_responses_are_separator_terminated() {
        assert_eq!(handshake_success(), b"{}\x1e");
        let error = handshake_error("bad protocol");
        assert_eq!(error.last(), Some(&HANDSHAKE_SEPARATOR));
        assert!(std::str::from_utf8(&error[..error.len() - 1])
            .unwrap()
            .contains("bad protocol"));
    }
}
