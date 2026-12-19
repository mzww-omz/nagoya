//! Packet framing: 7-byte header (u16 LE id, 1 padding byte, u32 LE payload
//! length) followed by the payload.
//!
//! Verified against bancho.py @ `f10c03a3` `app/packets.py`
//! (`BanchoPacketReader._read_header`, struct format `"<HxI"`) and
//! `write()`.

use crate::error::{DecodeError, EncodeError};
use crate::limits::{DecodeLimits, EncodeLimits};

/// Size of the packet header in bytes: 2 (id) + 1 (padding) + 4 (length).
pub const HEADER_LEN: usize = 7;

/// A single decoded frame: a packet ID and its raw payload.
///
/// Payload ownership is explicit and bounded by [`DecodeLimits`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RawPacket {
    /// The raw packet ID as read from the wire.
    pub id: u16,
    /// The packet payload.
    pub payload: Vec<u8>,
}

/// Decode all concatenated frames in `buf`.
///
/// Strict mode: any truncation (partial header or payload) is an error,
/// which is correct for the HTTP transport where each request body must
/// contain complete packets. Unknown packet IDs are returned as-is; the
/// caller decides how to handle them (see [`crate::packets`]).
pub fn decode_frames(buf: &[u8], limits: &DecodeLimits) -> Result<Vec<RawPacket>, DecodeError> {
    let mut packets = Vec::new();
    let mut pos = 0usize;
    while pos < buf.len() {
        if packets.len() >= limits.max_packets_per_buffer {
            return Err(DecodeError::TooManyPackets);
        }
        let (packet, consumed) = decode_one(&buf[pos..], limits)?;
        packets.push(packet);
        pos = pos
            .checked_add(consumed)
            .ok_or(DecodeError::TruncatedHeader { remaining: 0 })?;
    }
    Ok(packets)
}

/// Decode a single frame from the start of `buf`, returning the packet and
/// the total number of bytes consumed (header + payload).
fn decode_one(buf: &[u8], limits: &DecodeLimits) -> Result<(RawPacket, usize), DecodeError> {
    if buf.len() < HEADER_LEN {
        return Err(DecodeError::TruncatedHeader {
            remaining: buf.len(),
        });
    }
    let id = u16::from_le_bytes([buf[0], buf[1]]);
    // buf[2] is the padding byte; bancho.py's "<HxI" ignores its value.
    let len = u32::from_le_bytes([buf[3], buf[4], buf[5], buf[6]]) as usize;
    if len > limits.max_packet_size {
        return Err(DecodeError::PacketTooLarge(len));
    }
    let payload_start = HEADER_LEN;
    let payload_end = payload_start
        .checked_add(len)
        .ok_or(DecodeError::TruncatedPayload {
            announced: len,
            remaining: buf.len().saturating_sub(HEADER_LEN),
        })?;
    if payload_end > buf.len() {
        return Err(DecodeError::TruncatedPayload {
            announced: len,
            remaining: buf.len() - HEADER_LEN,
        });
    }
    Ok((
        RawPacket {
            id,
            payload: buf[payload_start..payload_end].to_vec(),
        },
        payload_end,
    ))
}

/// Encode a single frame with the given packet ID and payload.
pub fn encode_frame(
    id: u16,
    payload: &[u8],
    limits: &EncodeLimits,
) -> Result<Vec<u8>, EncodeError> {
    if payload.len() > limits.max_packet_size {
        return Err(EncodeError::LimitExceeded("packet payload size"));
    }
    let len = u32::try_from(payload.len()).map_err(|_| EncodeError::SizeOverflow)?;
    let mut out = Vec::with_capacity(HEADER_LEN + payload.len());
    out.extend_from_slice(&id.to_le_bytes());
    out.push(0x00); // padding byte
    out.extend_from_slice(&len.to_le_bytes());
    out.extend_from_slice(payload);
    Ok(out)
}

/// An incremental frame decoder for stream transports (e.g. raw TCP).
///
/// Bytes are appended with [`FrameDecoder::push`]; complete frames are
/// retrieved with [`FrameDecoder::next_packet`], which returns `Ok(None)`
/// when more bytes are needed. The internal buffer is bounded by the
/// configured maximum packet size plus one header.
#[derive(Debug, Clone)]
pub struct FrameDecoder {
    buf: Vec<u8>,
    limits: DecodeLimits,
}

impl FrameDecoder {
    /// Create a decoder applying `limits`.
    pub fn new(limits: DecodeLimits) -> Self {
        Self {
            buf: Vec::new(),
            limits,
        }
    }

    /// Append bytes to the internal buffer.
    ///
    /// Returns [`EncodeError::LimitExceeded`] — reused here as a plain
    /// size error — if the buffered data would exceed the maximum frame
    /// size plus header, which indicates a peer sending an oversized or
    /// never-terminating frame.
    pub fn push(&mut self, bytes: &[u8]) -> Result<(), EncodeError> {
        let new_len = self
            .buf
            .len()
            .checked_add(bytes.len())
            .ok_or(EncodeError::SizeOverflow)?;
        let max_buffered = self
            .limits
            .max_packet_size
            .checked_add(HEADER_LEN)
            .ok_or(EncodeError::SizeOverflow)?;
        if new_len > max_buffered {
            return Err(EncodeError::LimitExceeded("stream buffer size"));
        }
        self.buf.extend_from_slice(bytes);
        Ok(())
    }

    /// Try to decode the next complete frame.
    ///
    /// Returns `Ok(None)` if the buffer does not yet hold a complete frame.
    pub fn next_packet(&mut self) -> Result<Option<RawPacket>, DecodeError> {
        if self.buf.len() < HEADER_LEN {
            return Ok(None);
        }
        let len = u32::from_le_bytes([self.buf[3], self.buf[4], self.buf[5], self.buf[6]]) as usize;
        if len > self.limits.max_packet_size {
            return Err(DecodeError::PacketTooLarge(len));
        }
        let total = HEADER_LEN
            .checked_add(len)
            .ok_or(DecodeError::TruncatedPayload {
                announced: len,
                remaining: 0,
            })?;
        if self.buf.len() < total {
            return Ok(None);
        }
        let id = u16::from_le_bytes([self.buf[0], self.buf[1]]);
        let payload = self.buf[HEADER_LEN..total].to_vec();
        self.buf.drain(..total);
        Ok(Some(RawPacket { id, payload }))
    }
}
