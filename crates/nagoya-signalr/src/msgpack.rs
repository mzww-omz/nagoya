//! Bounded MessagePack value codec.
//!
//! The MessagePack hub protocol carries hub messages as MessagePack
//! values. This module implements the subset of the format the hubs
//! use — nil, booleans, integers, floats, strings, binary, arrays and
//! maps — with hard bounds on every dimension (message size, nesting
//! depth, collection length, string/binary length) so malformed or
//! hostile input cannot exhaust memory (project requirements §17,
//! §23). MessagePack extension types are rejected: no hub contract in
//! the pinned references uses them.
//!
//! Integer decoding normalizes to [`Value::Int`] when the value fits in
//! an i64 and [`Value::UInt`] otherwise, matching how MessagePack-CSharp
//! (the client's serializer) accepts every integer width.

use thiserror::Error;

/// A decoded MessagePack value.
#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    Nil,
    Bool(bool),
    /// A signed integer that fits in 64 bits.
    Int(i64),
    /// An unsigned integer that does not fit in an i64.
    UInt(u64),
    F32(f32),
    F64(f64),
    Str(String),
    Bin(Vec<u8>),
    Array(Vec<Value>),
    /// Maps preserve insertion order (hub protocol headers are maps).
    Map(Vec<(Value, Value)>),
    /// A MessagePack extension value (type byte + payload). Only the
    /// timestamp extension (`-1`) is accepted by the decoder.
    Ext(i8, Vec<u8>),
}

impl Value {
    /// Borrow as a string, if this value is one.
    pub fn as_str(&self) -> Option<&str> {
        match self {
            Value::Str(s) => Some(s),
            _ => None,
        }
    }

    /// Borrow as an i64, if this value is an integer in range.
    pub fn as_i64(&self) -> Option<i64> {
        match self {
            Value::Int(i) => Some(*i),
            Value::UInt(u) => i64::try_from(*u).ok(),
            _ => None,
        }
    }

    /// Borrow as an array, if this value is one.
    pub fn as_array(&self) -> Option<&[Value]> {
        match self {
            Value::Array(items) => Some(items),
            _ => None,
        }
    }

    /// True for [`Value::Nil`].
    pub fn is_nil(&self) -> bool {
        matches!(self, Value::Nil)
    }
}

/// Decoder bounds. Every limit is enforced while parsing.
#[derive(Debug, Clone, Copy)]
pub struct DecodeLimits {
    /// Maximum encoded message size in bytes.
    pub max_message_bytes: usize,
    /// Maximum nesting depth of arrays/maps.
    pub max_depth: usize,
    /// Maximum elements in a single array or map.
    pub max_container_len: usize,
    /// Maximum byte length of a single string or binary value.
    pub max_str_bytes: usize,
}

impl Default for DecodeLimits {
    fn default() -> Self {
        Self {
            // ASP.NET Core SignalR's default MaximumReceiveMessageSize.
            max_message_bytes: 32 * 1024,
            max_depth: 64,
            max_container_len: 4096,
            max_str_bytes: 16 * 1024,
        }
    }
}

/// MessagePack decode/encode failures.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum CodecError {
    #[error("message exceeds the {0}-byte size bound")]
    MessageTooLarge(usize),
    #[error("unexpected end of input")]
    UnexpectedEof,
    #[error("nesting depth exceeds the {0} bound")]
    DepthExceeded(usize),
    #[error("container length {0} exceeds the {1} bound")]
    ContainerTooLarge(usize, usize),
    #[error("string/binary length {0} exceeds the {1} bound")]
    StrTooLarge(usize, usize),
    #[error("invalid UTF-8 in string value")]
    InvalidUtf8,
    #[error("extension types are not supported (type {0})")]
    ExtUnsupported(i8),
    #[error("unknown type byte {0:#04x}")]
    UnknownTypeByte(u8),
    #[error("trailing bytes after the value")]
    TrailingBytes,
}

/// Decode exactly one MessagePack value from `input`, enforcing
/// `limits`. Returns the value and the number of bytes consumed.
pub fn decode(input: &[u8], limits: &DecodeLimits) -> Result<(Value, usize), CodecError> {
    if input.len() > limits.max_message_bytes {
        return Err(CodecError::MessageTooLarge(limits.max_message_bytes));
    }
    let mut decoder = Decoder {
        input,
        pos: 0,
        limits,
        depth: 0,
    };
    let value = decoder.value()?;
    Ok((value, decoder.pos))
}

/// Decode exactly one value and require the input to be fully consumed.
pub fn decode_exact(input: &[u8], limits: &DecodeLimits) -> Result<Value, CodecError> {
    let (value, consumed) = decode(input, limits)?;
    if consumed != input.len() {
        return Err(CodecError::TrailingBytes);
    }
    Ok(value)
}

struct Decoder<'a> {
    input: &'a [u8],
    pos: usize,
    limits: &'a DecodeLimits,
    depth: usize,
}

impl Decoder<'_> {
    fn byte(&mut self) -> Result<u8, CodecError> {
        let b = *self.input.get(self.pos).ok_or(CodecError::UnexpectedEof)?;
        self.pos += 1;
        Ok(b)
    }

    fn take(&mut self, n: usize) -> Result<&[u8], CodecError> {
        if self.input.len() - self.pos < n {
            return Err(CodecError::UnexpectedEof);
        }
        let slice = &self.input[self.pos..self.pos + n];
        self.pos += n;
        Ok(slice)
    }

    fn be_u16(&mut self) -> Result<u16, CodecError> {
        let b = self.take(2)?;
        Ok(u16::from_be_bytes([b[0], b[1]]))
    }

    fn be_u32(&mut self) -> Result<u32, CodecError> {
        let b = self.take(4)?;
        Ok(u32::from_be_bytes([b[0], b[1], b[2], b[3]]))
    }

    fn be_u64(&mut self) -> Result<u64, CodecError> {
        let b = self.take(8)?;
        Ok(u64::from_be_bytes([
            b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7],
        ]))
    }

    fn enter(&mut self) -> Result<(), CodecError> {
        self.depth += 1;
        if self.depth > self.limits.max_depth {
            return Err(CodecError::DepthExceeded(self.limits.max_depth));
        }
        Ok(())
    }

    fn container_len(&self, len: usize) -> Result<usize, CodecError> {
        if len > self.limits.max_container_len {
            return Err(CodecError::ContainerTooLarge(
                len,
                self.limits.max_container_len,
            ));
        }
        Ok(len)
    }

    fn str_len(&self, len: usize) -> Result<usize, CodecError> {
        if len > self.limits.max_str_bytes {
            return Err(CodecError::StrTooLarge(len, self.limits.max_str_bytes));
        }
        Ok(len)
    }

    fn value(&mut self) -> Result<Value, CodecError> {
        let b = self.byte()?;
        match b {
            0x00..=0x7f => Ok(Value::Int(b as i64)),
            0x80..=0x8f => self.map((b & 0x0f) as usize),
            0x90..=0x9f => self.array((b & 0x0f) as usize),
            0xa0..=0xbf => self.str((b & 0x1f) as usize),
            0xc0 => Ok(Value::Nil),
            0xc2 => Ok(Value::Bool(false)),
            0xc3 => Ok(Value::Bool(true)),
            0xc4 => {
                let n = self.byte()? as usize;
                self.bin(n)
            }
            0xc5 => {
                let n = self.be_u16()? as usize;
                self.bin(n)
            }
            0xc6 => {
                let n = self.be_u32()? as usize;
                self.bin(n)
            }
            0xc7..=0xc9 => {
                // ext8/16/32: length, then type byte, then payload.
                let len = match b {
                    0xc7 => self.byte()? as usize,
                    0xc8 => self.be_u16()? as usize,
                    _ => self.be_u32()? as usize,
                };
                let ty = self.byte()? as i8;
                self.ext(ty, len)
            }
            0xca => {
                let bits = self.be_u32()?;
                Ok(Value::F32(f32::from_bits(bits)))
            }
            0xcb => {
                let bits = self.be_u64()?;
                Ok(Value::F64(f64::from_bits(bits)))
            }
            0xcc => Ok(Value::Int(self.byte()? as i64)),
            0xcd => Ok(Value::Int(self.be_u16()? as i64)),
            0xce => Ok(Value::Int(self.be_u32()? as i64)),
            0xcf => {
                let u = self.be_u64()?;
                Ok(match i64::try_from(u) {
                    Ok(i) => Value::Int(i),
                    Err(_) => Value::UInt(u),
                })
            }
            0xd0 => Ok(Value::Int(self.byte()? as i8 as i64)),
            0xd1 => Ok(Value::Int(self.be_u16()? as i16 as i64)),
            0xd2 => Ok(Value::Int(self.be_u32()? as i32 as i64)),
            0xd3 => Ok(Value::Int(self.be_u64()? as i64)),
            0xd4..=0xd8 => {
                let len = match b {
                    0xd4 => 1,
                    0xd5 => 2,
                    0xd6 => 4,
                    0xd7 => 8,
                    _ => 16,
                };
                let ty = self.byte()? as i8;
                self.ext(ty, len)
            }
            0xd9 => {
                let n = self.byte()? as usize;
                self.str(n)
            }
            0xda => {
                let n = self.be_u16()? as usize;
                self.str(n)
            }
            0xdb => {
                let n = self.be_u32()? as usize;
                self.str(n)
            }
            0xdc => {
                let n = self.be_u16()? as usize;
                self.array(n)
            }
            0xdd => {
                let n = self.be_u32()? as usize;
                self.array(n)
            }
            0xde => {
                let n = self.be_u16()? as usize;
                self.map(n)
            }
            0xdf => {
                let n = self.be_u32()? as usize;
                self.map(n)
            }
            0xe0..=0xff => Ok(Value::Int((b as i8) as i64)),
            other => Err(CodecError::UnknownTypeByte(other)),
        }
    }

    fn str(&mut self, n: usize) -> Result<Value, CodecError> {
        let n = self.str_len(n)?;
        let bytes = self.take(n)?;
        let s = std::str::from_utf8(bytes).map_err(|_| CodecError::InvalidUtf8)?;
        Ok(Value::Str(s.to_owned()))
    }

    fn bin(&mut self, n: usize) -> Result<Value, CodecError> {
        let n = self.str_len(n)?;
        Ok(Value::Bin(self.take(n)?.to_vec()))
    }

    fn ext(&mut self, ty: i8, n: usize) -> Result<Value, CodecError> {
        // Only the timestamp extension is part of the hub contracts
        // (MessagePack-CSharp DateTimeOffset in FrameHeader).
        if ty != -1 {
            return Err(CodecError::ExtUnsupported(ty));
        }
        let n = self.str_len(n)?;
        Ok(Value::Ext(ty, self.take(n)?.to_vec()))
    }

    fn array(&mut self, n: usize) -> Result<Value, CodecError> {
        let n = self.container_len(n)?;
        self.enter()?;
        let mut items = Vec::with_capacity(n.min(1024));
        for _ in 0..n {
            items.push(self.value()?);
        }
        self.depth -= 1;
        Ok(Value::Array(items))
    }

    fn map(&mut self, n: usize) -> Result<Value, CodecError> {
        let n = self.container_len(n)?;
        self.enter()?;
        let mut entries = Vec::with_capacity(n.min(1024));
        for _ in 0..n {
            let key = self.value()?;
            let value = self.value()?;
            entries.push((key, value));
        }
        self.depth -= 1;
        Ok(Value::Map(entries))
    }
}

/// Encode a value to MessagePack, using the most compact integer
/// representation (matching MessagePack-CSharp's writer behavior).
///
/// The output is bounded by construction: callers encode values they
/// built themselves; [`encode`] refuses values whose encoded form would
/// exceed `max_bytes`.
pub fn encode(value: &Value, max_bytes: usize) -> Result<Vec<u8>, CodecError> {
    let mut out = Vec::new();
    encode_into(value, &mut out, 0, max_bytes)?;
    Ok(out)
}

fn encode_into(
    value: &Value,
    out: &mut Vec<u8>,
    depth: usize,
    max_bytes: usize,
) -> Result<(), CodecError> {
    if out.len() > max_bytes {
        return Err(CodecError::MessageTooLarge(max_bytes));
    }
    if depth > 64 {
        return Err(CodecError::DepthExceeded(64));
    }
    match value {
        Value::Nil => out.push(0xc0),
        Value::Bool(false) => out.push(0xc2),
        Value::Bool(true) => out.push(0xc3),
        Value::Int(i) => encode_i64(*i, out),
        Value::UInt(u) => encode_u64(*u, out),
        Value::F32(f) => {
            out.push(0xca);
            out.extend_from_slice(&f.to_bits().to_be_bytes());
        }
        Value::F64(f) => {
            out.push(0xcb);
            out.extend_from_slice(&f.to_bits().to_be_bytes());
        }
        Value::Str(s) => {
            let bytes = s.as_bytes();
            encode_str_header(bytes.len(), out)?;
            out.extend_from_slice(bytes);
        }
        Value::Bin(bytes) => {
            encode_bin_header(bytes.len(), out)?;
            out.extend_from_slice(bytes);
        }
        Value::Array(items) => {
            encode_array_header(items.len(), out)?;
            for item in items {
                encode_into(item, out, depth + 1, max_bytes)?;
            }
        }
        Value::Map(entries) => {
            encode_map_header(entries.len(), out)?;
            for (k, v) in entries {
                encode_into(k, out, depth + 1, max_bytes)?;
                encode_into(v, out, depth + 1, max_bytes)?;
            }
        }
        Value::Ext(ty, bytes) => {
            let len = bytes.len();
            match len {
                1 => out.push(0xd4),
                2 => out.push(0xd5),
                4 => out.push(0xd6),
                8 => out.push(0xd7),
                16 => out.push(0xd8),
                0..=0xff => {
                    out.push(0xc7);
                    out.push(len as u8);
                }
                0x100..=0xffff => {
                    out.push(0xc8);
                    out.extend_from_slice(&(len as u16).to_be_bytes());
                }
                _ => {
                    out.push(0xc9);
                    out.extend_from_slice(&(len as u32).to_be_bytes());
                }
            }
            out.push(*ty as u8);
            out.extend_from_slice(bytes);
        }
    }
    if out.len() > max_bytes {
        return Err(CodecError::MessageTooLarge(max_bytes));
    }
    Ok(())
}

fn encode_i64(i: i64, out: &mut Vec<u8>) {
    if i >= 0 {
        encode_u64(i as u64, out);
    } else if i >= -32 {
        out.push(i as i8 as u8);
    } else if i >= i8::MIN as i64 {
        out.push(0xd0);
        out.push(i as i8 as u8);
    } else if i >= i16::MIN as i64 {
        out.push(0xd1);
        out.extend_from_slice(&(i as i16).to_be_bytes());
    } else if i >= i32::MIN as i64 {
        out.push(0xd2);
        out.extend_from_slice(&(i as i32).to_be_bytes());
    } else {
        out.push(0xd3);
        out.extend_from_slice(&i.to_be_bytes());
    }
}

fn encode_u64(u: u64, out: &mut Vec<u8>) {
    match u {
        0..=0x7f => out.push(u as u8),
        0x80..=0xff => {
            out.push(0xcc);
            out.push(u as u8);
        }
        0x100..=0xffff => {
            out.push(0xcd);
            out.extend_from_slice(&(u as u16).to_be_bytes());
        }
        0x1_0000..=0xffff_ffff => {
            out.push(0xce);
            out.extend_from_slice(&(u as u32).to_be_bytes());
        }
        _ => {
            out.push(0xcf);
            out.extend_from_slice(&u.to_be_bytes());
        }
    }
}

fn encode_str_header(len: usize, out: &mut Vec<u8>) -> Result<(), CodecError> {
    match len {
        0..=31 => out.push(0xa0 | len as u8),
        32..=0xff => {
            out.push(0xd9);
            out.push(len as u8);
        }
        0x100..=0xffff => {
            out.push(0xda);
            out.extend_from_slice(&(len as u16).to_be_bytes());
        }
        _ => {
            out.push(0xdb);
            out.extend_from_slice(&(len as u32).to_be_bytes());
        }
    }
    Ok(())
}

fn encode_bin_header(len: usize, out: &mut Vec<u8>) -> Result<(), CodecError> {
    match len {
        0..=0xff => {
            out.push(0xc4);
            out.push(len as u8);
        }
        0x100..=0xffff => {
            out.push(0xc5);
            out.extend_from_slice(&(len as u16).to_be_bytes());
        }
        _ => {
            out.push(0xc6);
            out.extend_from_slice(&(len as u32).to_be_bytes());
        }
    }
    Ok(())
}

fn encode_array_header(len: usize, out: &mut Vec<u8>) -> Result<(), CodecError> {
    match len {
        0..=15 => out.push(0x90 | len as u8),
        16..=0xffff => {
            out.push(0xdc);
            out.extend_from_slice(&(len as u16).to_be_bytes());
        }
        _ => {
            out.push(0xdd);
            out.extend_from_slice(&(len as u32).to_be_bytes());
        }
    }
    Ok(())
}

fn encode_map_header(len: usize, out: &mut Vec<u8>) -> Result<(), CodecError> {
    match len {
        0..=15 => out.push(0x80 | len as u8),
        16..=0xffff => {
            out.push(0xde);
            out.extend_from_slice(&(len as u16).to_be_bytes());
        }
        _ => {
            out.push(0xdf);
            out.extend_from_slice(&(len as u32).to_be_bytes());
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn roundtrip(value: &Value) {
        let bytes = encode(value, 1024 * 1024).unwrap();
        let (decoded, consumed) = decode(&bytes, &DecodeLimits::default()).unwrap();
        assert_eq!(consumed, bytes.len());
        assert_eq!(&decoded, value);
    }

    #[test]
    fn roundtrips_all_value_kinds() {
        roundtrip(&Value::Nil);
        roundtrip(&Value::Bool(true));
        roundtrip(&Value::Bool(false));
        roundtrip(&Value::Int(0));
        roundtrip(&Value::Int(127));
        roundtrip(&Value::Int(128));
        roundtrip(&Value::Int(255));
        roundtrip(&Value::Int(256));
        roundtrip(&Value::Int(65535));
        roundtrip(&Value::Int(65536));
        roundtrip(&Value::Int(u32::MAX as i64));
        roundtrip(&Value::Int(u32::MAX as i64 + 1));
        roundtrip(&Value::Int(-1));
        roundtrip(&Value::Int(-32));
        roundtrip(&Value::Int(-33));
        roundtrip(&Value::Int(-128));
        roundtrip(&Value::Int(-129));
        roundtrip(&Value::Int(-32768));
        roundtrip(&Value::Int(-32769));
        roundtrip(&Value::Int(i32::MIN as i64));
        roundtrip(&Value::Int(i32::MIN as i64 - 1));
        roundtrip(&Value::Int(i64::MIN));
        roundtrip(&Value::UInt(u64::MAX));
        roundtrip(&Value::F32(1.5));
        roundtrip(&Value::F64(-2.25e300));
        roundtrip(&Value::Str(String::new()));
        roundtrip(&Value::Str("hello".to_owned()));
        roundtrip(&Value::Str("x".repeat(300)));
        roundtrip(&Value::Bin(vec![1, 2, 3]));
        roundtrip(&Value::Array(vec![
            Value::Int(1),
            Value::Str("two".to_owned()),
            Value::Nil,
        ]));
        roundtrip(&Value::Map(vec![(
            Value::Str("k".to_owned()),
            Value::Array(vec![]),
        )]));
        roundtrip(&Value::Ext(-1, vec![1, 2, 3, 4, 5, 6, 7, 8]));
        roundtrip(&Value::Ext(-1, vec![0; 4]));
    }

    #[test]
    fn decodes_compact_integer_widths() {
        // MessagePack-CSharp writes positive ints with unsigned widths;
        // every width must decode to the same normalized value.
        let cases: &[(&[u8], i64)] = &[
            (&[0x05], 5),
            (&[0xcc, 0x80], 128),
            (&[0xcd, 0x01, 0x00], 256),
            (&[0xce, 0x00, 0x01, 0x00, 0x00], 65536),
            (&[0xd0, 0x80], -128),
            (&[0xd1, 0xff, 0x7f], -129),
            (&[0xd2, 0xff, 0xff, 0x7f, 0xff], -32769),
            (&[0xe0], -32),
        ];
        for (bytes, expected) in cases {
            let (value, _) = decode(bytes, &DecodeLimits::default()).unwrap();
            assert_eq!(value.as_i64(), Some(*expected), "bytes {bytes:02x?}");
        }
    }

    #[test]
    fn rejects_unknown_extension_types() {
        // fixext1 with type 5 (not the timestamp extension).
        let bytes = [0xd4, 0x05, 0x00];
        assert!(matches!(
            decode(&bytes, &DecodeLimits::default()),
            Err(CodecError::ExtUnsupported(5))
        ));
    }

    #[test]
    fn decodes_timestamp_extension() {
        // fixext8 timestamp (-1), matching MessagePack-CSharp DateTime.
        let bytes = [0xd7, 0xff, 0x3e, 0xec, 0x85, 0x40, 0x6b, 0x27, 0x9b, 0xb5];
        let (value, consumed) = decode(&bytes, &DecodeLimits::default()).unwrap();
        assert_eq!(consumed, bytes.len());
        assert_eq!(value, Value::Ext(-1, bytes[2..].to_vec()));
    }

    #[test]
    fn enforces_depth_bound() {
        let limits = DecodeLimits {
            max_depth: 2,
            ..DecodeLimits::default()
        };
        // [[[]]] — depth 3.
        let bytes = [0x91, 0x91, 0x91, 0xc0];
        assert!(matches!(
            decode(&bytes, &limits),
            Err(CodecError::DepthExceeded(2))
        ));
    }

    #[test]
    fn enforces_container_bound() {
        let limits = DecodeLimits {
            max_container_len: 2,
            ..DecodeLimits::default()
        };
        // array of 3 nils.
        let bytes = [0x93, 0xc0, 0xc0, 0xc0];
        assert!(matches!(
            decode(&bytes, &limits),
            Err(CodecError::ContainerTooLarge(3, 2))
        ));
    }

    #[test]
    fn enforces_message_size_bound() {
        let limits = DecodeLimits {
            max_message_bytes: 4,
            ..DecodeLimits::default()
        };
        let bytes = [0x91, 0xc0, 0xc0, 0xc0, 0xc0];
        assert!(matches!(
            decode(&bytes, &limits),
            Err(CodecError::MessageTooLarge(4))
        ));
    }

    #[test]
    fn enforces_str_bound() {
        let limits = DecodeLimits {
            max_str_bytes: 2,
            ..DecodeLimits::default()
        };
        let bytes = [0xa3, b'a', b'b', b'c'];
        assert!(matches!(
            decode(&bytes, &limits),
            Err(CodecError::StrTooLarge(3, 2))
        ));
    }

    #[test]
    fn rejects_truncated_and_invalid_input() {
        assert_eq!(
            decode(&[0xcd, 0x01], &DecodeLimits::default()),
            Err(CodecError::UnexpectedEof)
        );
        assert_eq!(
            decode(&[0xa2, 0xff, 0xff], &DecodeLimits::default()),
            Err(CodecError::InvalidUtf8)
        );
        assert_eq!(
            decode(&[0xc1], &DecodeLimits::default()),
            Err(CodecError::UnknownTypeByte(0xc1))
        );
    }

    #[test]
    fn rejects_trailing_bytes_on_exact_decode() {
        let bytes = [0xc0, 0xc0];
        assert_eq!(
            decode_exact(&bytes, &DecodeLimits::default()),
            Err(CodecError::TrailingBytes)
        );
    }
}
