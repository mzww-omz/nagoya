//! Error types for decoding and encoding.

use thiserror::Error;

/// Errors produced while decoding untrusted wire data.
///
/// Every variant is recoverable: decoders never panic on malformed input.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum DecodeError {
    /// Fewer than 7 bytes remained for a packet header.
    #[error("truncated packet header: {remaining} byte(s) remaining, need 7")]
    TruncatedHeader { remaining: usize },

    /// The payload length in the header exceeds the remaining buffer.
    #[error("truncated packet payload: header announces {announced} byte(s), only {remaining} available")]
    TruncatedPayload { announced: usize, remaining: usize },

    /// A packet exceeded the configured maximum payload size.
    #[error("packet payload of {0} byte(s) exceeds the configured limit")]
    PacketTooLarge(usize),

    /// More packets were found in one buffer than the configured limit.
    #[error("buffer contains more than the configured maximum number of packets")]
    TooManyPackets,

    /// A string did not start with the 0x00/0x0B marker byte.
    #[error("invalid string marker byte 0x{0:02X} (expected 0x00 or 0x0B)")]
    InvalidStringMarker(u8),

    /// A ULEB128 value used more bytes than its target type allows.
    #[error("ULEB128 value exceeds {max_bytes} bytes")]
    Uleb128TooLong { max_bytes: usize },

    /// A ULEB128 value overflowed its target integer type.
    #[error("ULEB128 value overflows the target integer type")]
    Uleb128Overflow,

    /// A string exceeded the configured maximum length.
    #[error("string of {0} byte(s) exceeds the configured limit")]
    StringTooLong(usize),

    /// A string's announced length exceeds the remaining buffer.
    #[error("string announces {announced} byte(s), only {remaining} available")]
    StringTruncated { announced: usize, remaining: usize },

    /// A string was not valid UTF-8.
    #[error("string is not valid UTF-8")]
    InvalidUtf8,

    /// A list length exceeded the configured maximum.
    #[error("list of {0} element(s) exceeds the configured limit")]
    ListTooLong(usize),

    /// A list's announced byte length exceeds the remaining buffer.
    #[error("list announces {announced} byte(s), only {remaining} available")]
    ListTruncated { announced: usize, remaining: usize },

    /// A fixed-size structure was truncated.
    #[error("truncated data: needed {needed} byte(s), only {remaining} available")]
    Truncated { needed: usize, remaining: usize },

    /// A value was outside the range the protocol allows for its field.
    #[error("invalid value for {field}: {value}")]
    InvalidValue { field: &'static str, value: String },

    /// Payload bytes remained after a packet structure was fully parsed.
    #[error("{0} trailing byte(s) after packet payload was fully parsed")]
    TrailingBytes(usize),
}

/// Errors produced while encoding outgoing data.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum EncodeError {
    /// A value exceeded the configured encoding limits.
    #[error("{0} exceeds the configured encoding limit")]
    LimitExceeded(&'static str),

    /// A length computation overflowed.
    #[error("length computation overflow")]
    SizeOverflow,

    /// A value was outside the range the protocol allows for its field.
    #[error("invalid value for {field}: {value}")]
    InvalidValue { field: &'static str, value: String },
}
