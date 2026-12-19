//! VarInt length-prefixed binary message framing.
//!
//! After the JSON handshake, every SignalR binary-transport message is
//! framed as an unsigned VarInt (7 bits per byte, little-endian groups,
//! the same encoding ASP.NET Core's `BinaryMessageFormatter` uses)
//! giving the byte length of the following MessagePack payload.

use thiserror::Error;

/// Framing failures.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum FramingError {
    #[error("varint exceeds 10 bytes (malformed or hostile input)")]
    VarintTooLong,
    #[error("frame length {0} exceeds the {1}-byte bound")]
    FrameTooLarge(u64, usize),
    #[error("unexpected end of input mid-frame")]
    UnexpectedEof,
}

/// Encode a length prefix.
pub fn encode_len(len: usize, out: &mut Vec<u8>) {
    let mut value = len as u64;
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

/// Frame a payload: VarInt length prefix + payload bytes.
pub fn frame(payload: &[u8], out: &mut Vec<u8>) {
    encode_len(payload.len(), out);
    out.extend_from_slice(payload);
}

/// Decode a VarInt length prefix from the front of `input`.
/// Returns the length and the number of prefix bytes consumed.
pub fn decode_len(input: &[u8]) -> Result<(u64, usize), FramingError> {
    let mut value: u64 = 0;
    for (i, &byte) in input.iter().enumerate() {
        if i >= 10 {
            return Err(FramingError::VarintTooLong);
        }
        value |= ((byte & 0x7f) as u64) << (7 * i);
        if byte & 0x80 == 0 {
            // Canonical form check: a multi-byte varint must not end
            // with a zero group (ASP.NET's writer never emits one).
            if i > 0 && byte == 0 {
                return Err(FramingError::VarintTooLong);
            }
            return Ok((value, i + 1));
        }
    }
    Err(FramingError::UnexpectedEof)
}

/// An incremental frame decoder over a byte stream buffer.
///
/// WebSocket transports deliver whole messages, but long-polling and
/// raw streams do not; this decoder accepts arbitrary chunks and
/// yields complete frames, enforcing the size bound before
/// buffering a payload.
#[derive(Debug, Default)]
pub struct FrameDecoder {
    buffer: Vec<u8>,
}

impl FrameDecoder {
    /// Create a decoder.
    pub fn new() -> Self {
        Self::default()
    }

    /// Push received bytes; returns any complete frames now available.
    ///
    /// `max_frame` bounds each yielded frame; the buffered incomplete
    /// data can never exceed `max_frame` plus the VarInt prefix.
    pub fn push(&mut self, bytes: &[u8], max_frame: usize) -> Result<Vec<Vec<u8>>, FramingError> {
        self.buffer.extend_from_slice(bytes);
        let mut frames = Vec::new();
        loop {
            let (len, prefix) = match decode_len(&self.buffer) {
                Ok(v) => v,
                Err(FramingError::UnexpectedEof) => break,
                Err(e) => return Err(e),
            };
            if len > max_frame as u64 {
                return Err(FramingError::FrameTooLarge(len, max_frame));
            }
            let total = prefix + len as usize;
            if self.buffer.len() < total {
                break;
            }
            frames.push(self.buffer[prefix..total].to_vec());
            self.buffer.drain(..total);
        }
        Ok(frames)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn varint_roundtrip() {
        for len in [0usize, 1, 127, 128, 300, 16_384, 2_097_152, usize::MAX / 2] {
            let mut out = Vec::new();
            encode_len(len, &mut out);
            let (decoded, consumed) = decode_len(&out).unwrap();
            assert_eq!(decoded, len as u64);
            assert_eq!(consumed, out.len());
        }
    }

    #[test]
    fn rejects_overlong_and_noncanonical_varints() {
        assert_eq!(
            decode_len(&[0x80, 0x80, 0x80, 0x80, 0x80, 0x80, 0x80, 0x80, 0x80, 0x80, 0x01]),
            Err(FramingError::VarintTooLong)
        );
        // Multi-byte varint ending in a zero group is non-canonical.
        assert_eq!(decode_len(&[0x81, 0x00]), Err(FramingError::VarintTooLong));
    }

    #[test]
    fn incremental_decoder_handles_split_frames() {
        let mut payload = Vec::new();
        frame(&[1, 2, 3], &mut payload);
        frame(&[4, 5], &mut payload);

        let mut decoder = FrameDecoder::new();
        // Feed byte-by-byte.
        let mut frames = Vec::new();
        for byte in &payload {
            frames.extend(decoder.push(&[*byte], 1024).unwrap());
        }
        assert_eq!(frames, vec![vec![1, 2, 3], vec![4, 5]]);
    }

    #[test]
    fn decoder_enforces_frame_bound() {
        let mut decoder = FrameDecoder::new();
        let mut payload = Vec::new();
        frame(&[0u8; 100], &mut payload);
        assert!(matches!(
            decoder.push(&payload, 10),
            Err(FramingError::FrameTooLarge(100, 10))
        ));
    }
}
