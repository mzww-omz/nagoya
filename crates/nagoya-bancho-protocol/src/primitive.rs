//! Primitive type reader/writer over byte slices.
//!
//! Layouts verified against bancho.py @ `f10c03a3` `app/packets.py`
//! (`BanchoPacketReader.read_*`, `write_*` helpers). All reads are bounds
//! checked; nothing here can panic on untrusted input.

use crate::error::{DecodeError, EncodeError};
use crate::limits::{DecodeLimits, EncodeLimits};

/// A bounds-checked cursor over an untrusted byte slice.
#[derive(Debug, Clone, Copy)]
pub struct Reader<'a> {
    buf: &'a [u8],
    pos: usize,
    limits: &'a DecodeLimits,
}

impl<'a> Reader<'a> {
    /// Create a reader over `buf` applying `limits` to all variable-length
    /// reads.
    pub fn new(buf: &'a [u8], limits: &'a DecodeLimits) -> Self {
        Self {
            buf,
            pos: 0,
            limits,
        }
    }

    /// Number of unread bytes remaining.
    pub fn remaining(&self) -> usize {
        self.buf.len() - self.pos
    }

    /// True when the buffer is fully consumed.
    pub fn is_empty(&self) -> bool {
        self.remaining() == 0
    }

    fn take(&mut self, n: usize) -> Result<&'a [u8], DecodeError> {
        let end = self.pos.checked_add(n).ok_or(DecodeError::Truncated {
            needed: n,
            remaining: self.remaining(),
        })?;
        if end > self.buf.len() {
            return Err(DecodeError::Truncated {
                needed: n,
                remaining: self.remaining(),
            });
        }
        let out = &self.buf[self.pos..end];
        self.pos = end;
        Ok(out)
    }

    /// Read a single unsigned byte.
    pub fn read_u8(&mut self) -> Result<u8, DecodeError> {
        Ok(self.take(1)?[0])
    }

    /// Read a single signed byte (two's complement).
    pub fn read_i8(&mut self) -> Result<i8, DecodeError> {
        Ok(self.read_u8()? as i8)
    }

    /// Read a little-endian u16.
    pub fn read_u16(&mut self) -> Result<u16, DecodeError> {
        let b = self.take(2)?;
        Ok(u16::from_le_bytes([b[0], b[1]]))
    }

    /// Read a little-endian i16.
    pub fn read_i16(&mut self) -> Result<i16, DecodeError> {
        let b = self.take(2)?;
        Ok(i16::from_le_bytes([b[0], b[1]]))
    }

    /// Read a little-endian u32.
    pub fn read_u32(&mut self) -> Result<u32, DecodeError> {
        let b = self.take(4)?;
        Ok(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }

    /// Read a little-endian i32.
    pub fn read_i32(&mut self) -> Result<i32, DecodeError> {
        let b = self.take(4)?;
        Ok(i32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }

    /// Read a little-endian u64.
    pub fn read_u64(&mut self) -> Result<u64, DecodeError> {
        let b = self.take(8)?;
        let mut arr = [0u8; 8];
        arr.copy_from_slice(b);
        Ok(u64::from_le_bytes(arr))
    }

    /// Read a little-endian i64.
    pub fn read_i64(&mut self) -> Result<i64, DecodeError> {
        let b = self.take(8)?;
        let mut arr = [0u8; 8];
        arr.copy_from_slice(b);
        Ok(i64::from_le_bytes(arr))
    }

    /// Read a little-endian IEEE-754 f32.
    pub fn read_f32(&mut self) -> Result<f32, DecodeError> {
        Ok(f32::from_bits(self.read_u32()?))
    }

    /// Read a little-endian IEEE-754 f64.
    pub fn read_f64(&mut self) -> Result<f64, DecodeError> {
        Ok(f64::from_bits(self.read_u64()?))
    }

    /// Read an unsigned LEB128 value into a u32.
    ///
    /// Verified against `write_uleb128` / `read_string` in bancho.py
    /// `app/packets.py`. At most 5 bytes are consumed (32 bits / 7);
    /// longer encodings are rejected.
    pub fn read_uleb128_u32(&mut self) -> Result<u32, DecodeError> {
        // Accumulate in u64 so no bits are silently lost, then range-check.
        let mut value: u64 = 0;
        let mut shift: u32 = 0;
        // ceil(32 / 7) = 5 bytes maximum for a u32.
        for _ in 0..5 {
            let byte = self.read_u8()?;
            value |= u64::from(byte & 0x7F) << shift;
            if byte & 0x80 == 0 {
                return u32::try_from(value).map_err(|_| DecodeError::Uleb128Overflow);
            }
            shift += 7;
        }
        Err(DecodeError::Uleb128TooLong { max_bytes: 5 })
    }

    /// Read an osu! string.
    ///
    /// Encoding (bancho.py `read_string`/`write_string`): a single `0x00`
    /// byte for the empty string, otherwise `0x0B`, the byte length as
    /// ULEB128, then that many UTF-8 bytes.
    pub fn read_string(&mut self) -> Result<String, DecodeError> {
        let marker = self.read_u8()?;
        match marker {
            0x00 => Ok(String::new()),
            0x0B => {
                let len = self.read_uleb128_u32()? as usize;
                if len > self.limits.max_string_size {
                    return Err(DecodeError::StringTooLong(len));
                }
                if len > self.remaining() {
                    return Err(DecodeError::StringTruncated {
                        announced: len,
                        remaining: self.remaining(),
                    });
                }
                let bytes = self.take(len)?;
                let s = std::str::from_utf8(bytes).map_err(|_| DecodeError::InvalidUtf8)?;
                Ok(s.to_owned())
            }
            other => Err(DecodeError::InvalidStringMarker(other)),
        }
    }

    /// Read a length-prefixed list of i32 values with a u16 element count
    /// (bancho.py `read_i32_list_i16l` / `write_i32_list`).
    pub fn read_i32_list_i16l(&mut self) -> Result<Vec<i32>, DecodeError> {
        let count = self.read_u16()? as usize;
        self.read_i32_list(count)
    }

    /// Read a length-prefixed list of i32 values with a u32 element count
    /// (bancho.py `read_i32_list_i32l`).
    pub fn read_i32_list_i32l(&mut self) -> Result<Vec<i32>, DecodeError> {
        let count = self.read_u32()? as usize;
        self.read_i32_list(count)
    }

    fn read_i32_list(&mut self, count: usize) -> Result<Vec<i32>, DecodeError> {
        if count > self.limits.max_list_len {
            return Err(DecodeError::ListTooLong(count));
        }
        let byte_len = count.checked_mul(4).ok_or(DecodeError::ListTruncated {
            announced: usize::MAX,
            remaining: self.remaining(),
        })?;
        if byte_len > self.remaining() {
            return Err(DecodeError::ListTruncated {
                announced: byte_len,
                remaining: self.remaining(),
            });
        }
        let mut out = Vec::with_capacity(count);
        for _ in 0..count {
            out.push(self.read_i32()?);
        }
        Ok(out)
    }

    /// Read exactly `n` raw bytes.
    pub fn read_raw(&mut self, n: usize) -> Result<&'a [u8], DecodeError> {
        self.take(n)
    }

    /// Assert the buffer is fully consumed.
    pub fn finish(&self) -> Result<(), DecodeError> {
        if self.is_empty() {
            Ok(())
        } else {
            Err(DecodeError::TrailingBytes(self.remaining()))
        }
    }
}

/// A bounds-checked writer accumulating encoded bytes.
#[derive(Debug, Clone)]
pub struct Writer {
    buf: Vec<u8>,
    limits: EncodeLimits,
}

impl Writer {
    /// Create a writer applying `limits`.
    pub fn new(limits: EncodeLimits) -> Self {
        Self {
            buf: Vec::new(),
            limits,
        }
    }

    /// Consume the writer and return the accumulated bytes.
    pub fn into_inner(self) -> Vec<u8> {
        self.buf
    }

    /// Current number of bytes written.
    pub fn len(&self) -> usize {
        self.buf.len()
    }

    /// True when nothing has been written.
    pub fn is_empty(&self) -> bool {
        self.buf.is_empty()
    }

    fn push(&mut self, bytes: &[u8]) -> Result<(), EncodeError> {
        let new_len = self
            .buf
            .len()
            .checked_add(bytes.len())
            .ok_or(EncodeError::SizeOverflow)?;
        if new_len > self.limits.max_buffer_size {
            return Err(EncodeError::LimitExceeded("output buffer size"));
        }
        self.buf.extend_from_slice(bytes);
        Ok(())
    }

    /// Write a single unsigned byte.
    pub fn write_u8(&mut self, v: u8) -> Result<(), EncodeError> {
        self.push(&[v])
    }

    /// Write a single signed byte (two's complement).
    pub fn write_i8(&mut self, v: i8) -> Result<(), EncodeError> {
        self.write_u8(v as u8)
    }

    /// Write a little-endian u16.
    pub fn write_u16(&mut self, v: u16) -> Result<(), EncodeError> {
        self.push(&v.to_le_bytes())
    }

    /// Write a little-endian i16.
    pub fn write_i16(&mut self, v: i16) -> Result<(), EncodeError> {
        self.push(&v.to_le_bytes())
    }

    /// Write a little-endian u32.
    pub fn write_u32(&mut self, v: u32) -> Result<(), EncodeError> {
        self.push(&v.to_le_bytes())
    }

    /// Write a little-endian i32.
    pub fn write_i32(&mut self, v: i32) -> Result<(), EncodeError> {
        self.push(&v.to_le_bytes())
    }

    /// Write a little-endian u64.
    pub fn write_u64(&mut self, v: u64) -> Result<(), EncodeError> {
        self.push(&v.to_le_bytes())
    }

    /// Write a little-endian i64.
    pub fn write_i64(&mut self, v: i64) -> Result<(), EncodeError> {
        self.push(&v.to_le_bytes())
    }

    /// Write a little-endian IEEE-754 f32.
    pub fn write_f32(&mut self, v: f32) -> Result<(), EncodeError> {
        self.write_u32(v.to_bits())
    }

    /// Write a little-endian IEEE-754 f64.
    pub fn write_f64(&mut self, v: f64) -> Result<(), EncodeError> {
        self.write_u64(v.to_bits())
    }

    /// Write an unsigned LEB128 value (bancho.py `write_uleb128`).
    pub fn write_uleb128_u32(&mut self, mut v: u32) -> Result<(), EncodeError> {
        loop {
            let mut byte = (v & 0x7F) as u8;
            v >>= 7;
            if v != 0 {
                byte |= 0x80;
            }
            self.write_u8(byte)?;
            if v == 0 {
                return Ok(());
            }
        }
    }

    /// Write an osu! string (bancho.py `write_string`): `0x00` for empty,
    /// else `0x0B` + ULEB128 byte length + UTF-8 bytes.
    pub fn write_string(&mut self, s: &str) -> Result<(), EncodeError> {
        if s.is_empty() {
            return self.write_u8(0x00);
        }
        let bytes = s.as_bytes();
        if bytes.len() > self.limits.max_string_size {
            return Err(EncodeError::LimitExceeded("string length"));
        }
        let len = u32::try_from(bytes.len()).map_err(|_| EncodeError::SizeOverflow)?;
        self.write_u8(0x0B)?;
        self.write_uleb128_u32(len)?;
        self.push(bytes)
    }

    /// Write a u16-length-prefixed list of i32 values (bancho.py
    /// `write_i32_list`).
    pub fn write_i32_list_i16l(&mut self, values: &[i32]) -> Result<(), EncodeError> {
        if values.len() > self.limits.max_list_len {
            return Err(EncodeError::LimitExceeded("list length"));
        }
        let count = u16::try_from(values.len()).map_err(|_| EncodeError::SizeOverflow)?;
        self.write_u16(count)?;
        for v in values {
            self.write_i32(*v)?;
        }
        Ok(())
    }

    /// Write raw bytes without any framing.
    pub fn write_raw(&mut self, bytes: &[u8]) -> Result<(), EncodeError> {
        self.push(bytes)
    }
}
