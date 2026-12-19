//! # nagoya-bancho-protocol
//!
//! A reusable, synchronous, transport-independent codec for the osu!stable
//! Bancho packet protocol.
//!
//! ## Evidence basis
//!
//! The osu!stable client and the official Bancho server are closed-source.
//! Every packet layout implemented here is **community-verified** against
//! bancho.py @ `f10c03a3969c1b48a0cf9a423384653633c52fba` (`app/packets.py`,
//! `app/api/domains/cho.py`; MIT licensed) and documented in
//! `docs/protocol/` of the Nagoya repository. No packet ID, field layout or
//! response is invented; unsupported packets are represented explicitly
//! (see [`ClientPacket::Unsupported`] / [`ClientPacket::Unknown`]).
//!
//! ## Design guarantees
//!
//! - **No panics on untrusted input**: all parsing goes through checked
//!   slice access; malformed or truncated data yields [`DecodeError`].
//! - **Bounded allocation**: every length read from the wire is validated
//!   against [`DecodeLimits`] before any allocation or copy.
//! - **Checked arithmetic**: length computations use checked ops.
//! - **Multiple packets per buffer**: a single transport message may carry
//!   any number of concatenated frames ([`decode_frames`]).
//! - **Streaming support**: [`FrameDecoder`] incrementally decodes frames
//!   from a byte stream (for the raw TCP transport).
//!
//! The crate has no dependency on any async runtime, HTTP framework or
//! database, and can be embedded in any Rust application.

mod error;
mod frame;
mod limits;
mod packet_id;
pub mod packets;
mod primitive;

pub use error::{DecodeError, EncodeError};
pub use frame::{decode_frames, encode_frame, FrameDecoder, RawPacket, HEADER_LEN};
pub use limits::{DecodeLimits, EncodeLimits};
pub use packet_id::{ClientPacketId, ServerPacketId};
pub use primitive::{Reader, Writer};
