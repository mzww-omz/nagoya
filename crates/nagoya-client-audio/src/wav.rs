//! Bounded WAV PCM decoding (PCM 8/16/24/32-bit and IEEE float32).
//!
//! Decodes to interleaved `f32` frames in `[-1, 1]`. The reader is
//! bounded by input size, sample rate, channel count and frame count;
//! malformed/truncated input fails explicitly (never panics or silently
//! produces partial audio).

use std::sync::Arc;

/// Decoded interleaved PCM audio, immutable and cheap to share.
#[derive(Debug, Clone, PartialEq)]
pub struct PcmBuffer {
    /// Source sample rate in Hz.
    pub sample_rate: u32,
    /// Number of interleaved channels (1..=8).
    pub channels: u16,
    /// Interleaved f32 samples in `[-1, 1]`.
    pub samples: Vec<f32>,
}

impl PcmBuffer {
    /// Number of frames in the buffer.
    pub fn frames(&self) -> usize {
        if self.channels == 0 {
            0
        } else {
            self.samples.len() / usize::from(self.channels)
        }
    }

    /// Duration in nanoseconds.
    pub fn duration_ns(&self) -> u64 {
        if self.sample_rate == 0 {
            0
        } else {
            (self.frames() as u128 * 1_000_000_000u128 / u128::from(self.sample_rate))
                .min(u128::from(u64::MAX)) as u64
        }
    }
}

/// WAV decode limits.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WavLimits {
    /// Maximum input bytes.
    pub max_bytes: usize,
    /// Maximum decoded frames.
    pub max_frames: usize,
    /// Maximum channels.
    pub max_channels: u16,
    /// Maximum sample rate.
    pub max_sample_rate: u32,
}

impl Default for WavLimits {
    fn default() -> Self {
        Self {
            max_bytes: 16 * 1024 * 1024,
            max_frames: 32 * 1024 * 1024,
            max_channels: 8,
            max_sample_rate: 192_000,
        }
    }
}

/// WAV decode error.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum WavError {
    /// Input exceeds byte limit.
    #[error("WAV input exceeds {0} byte limit")]
    TooLarge(usize),
    /// Not a RIFF/WAVE file.
    #[error("not a RIFF/WAVE file: {0}")]
    Format(String),
    /// Unsupported compressed/encoded format.
    #[error("unsupported WAV format: {0}")]
    Unsupported(String),
    /// Limit violation or truncated data.
    #[error("invalid WAV data: {0}")]
    Invalid(String),
}

fn le_u16(b: &[u8], off: usize) -> u16 {
    u16::from_le_bytes([b[off], b[off + 1]])
}
fn le_u32(b: &[u8], off: usize) -> u32 {
    u32::from_le_bytes([b[off], b[off + 1], b[off + 2], b[off + 3]])
}

/// Decodes WAV bytes within limits.
pub fn decode_wav(bytes: &[u8], limits: &WavLimits) -> Result<PcmBuffer, WavError> {
    if bytes.len() > limits.max_bytes {
        return Err(WavError::TooLarge(limits.max_bytes));
    }
    if bytes.len() < 12 || &bytes[0..4] != b"RIFF" || &bytes[8..12] != b"WAVE" {
        return Err(WavError::Format("missing RIFF/WAVE magic".into()));
    }
    let declared = u64::from(le_u32(bytes, 4)) + 8;
    if declared > bytes.len() as u64 {
        return Err(WavError::Invalid(format!(
            "declared RIFF size {declared} exceeds input {} bytes",
            bytes.len()
        )));
    }
    let mut pos = 12usize;
    let mut fmt: Option<(u16, u16, u32, u16, u16)> = None; // tag, channels, rate, block_align, bits
    let mut data_range: Option<(usize, usize)> = None;
    while pos + 8 <= bytes.len() {
        let id = &bytes[pos..pos + 4];
        let size = le_u32(bytes, pos + 4) as usize;
        let body_start = pos + 8;
        let body_end = body_start.saturating_add(size);
        if body_end > bytes.len() {
            return Err(WavError::Invalid(format!(
                "chunk {:?} truncated (needs {body_end}, have {})",
                String::from_utf8_lossy(id),
                bytes.len()
            )));
        }
        if id == b"fmt " {
            if size < 16 {
                return Err(WavError::Invalid("fmt chunk shorter than 16 bytes".into()));
            }
            let tag = le_u16(bytes, body_start);
            let channels = le_u16(bytes, body_start + 2);
            let rate = le_u32(bytes, body_start + 4);
            let block_align = le_u16(bytes, body_start + 12);
            let bits = le_u16(bytes, body_start + 14);
            // WAVE_FORMAT_EXTENSIBLE: subformat GUID starts at +24; first 2 bytes tag.
            let effective_tag = if tag == 0xFFFE && size >= 40 {
                le_u16(bytes, body_start + 24)
            } else {
                tag
            };
            fmt = Some((effective_tag, channels, rate, block_align, bits));
        } else if id == b"data" && data_range.is_none() {
            data_range = Some((body_start, body_end));
        }
        pos = body_end + (size & 1);
    }
    let (tag, channels, rate, block_align, bits) =
        fmt.ok_or_else(|| WavError::Invalid("missing fmt chunk".into()))?;
    if channels == 0 || channels > limits.max_channels {
        return Err(WavError::Invalid(format!(
            "invalid channel count {channels} (max {})",
            limits.max_channels
        )));
    }
    if rate == 0 || rate > limits.max_sample_rate {
        return Err(WavError::Invalid(format!(
            "invalid sample rate {rate} (max {})",
            limits.max_sample_rate
        )));
    }
    let bytes_per_sample: u32 = match (tag, bits) {
        (1, 8) | (1, 16) | (1, 24) | (1, 32) => u32::from(bits / 8),
        (3, 32) => 4,
        (other_tag, other_bits) => {
            return Err(WavError::Unsupported(format!(
                "format tag {other_tag}, {other_bits} bits"
            )))
        }
    };
    let expected_align = u32::from(channels) * bytes_per_sample;
    if block_align == 0 || u32::from(block_align) != expected_align {
        return Err(WavError::Invalid(format!(
            "block align {block_align} does not match channels×sample size {expected_align}"
        )));
    }
    let (dstart, dend) =
        data_range.ok_or_else(|| WavError::Invalid("missing data chunk".into()))?;
    let data = &bytes[dstart..dend];
    let frame_bytes = expected_align as usize;
    if data.len() % frame_bytes != 0 {
        return Err(WavError::Invalid("data chunk is not frame-aligned".into()));
    }
    let frames = data.len() / frame_bytes;
    if frames > limits.max_frames {
        return Err(WavError::Invalid(format!(
            "decoded frames {frames} exceed limit {}",
            limits.max_frames
        )));
    }
    let mut samples = Vec::with_capacity(frames * usize::from(channels));
    for frame in data.chunks_exact(frame_bytes) {
        for ch in 0..usize::from(channels) {
            let off = ch * bytes_per_sample as usize;
            let v = match (tag, bits) {
                (1, 8) => (f32::from(frame[off]) - 128.0) / 128.0,
                (1, 16) => f32::from(i16::from_le_bytes([frame[off], frame[off + 1]])) / 32768.0,
                (1, 24) => {
                    let raw = i32::from_le_bytes([
                        frame[off],
                        frame[off + 1],
                        frame[off + 2],
                        if frame[off + 2] & 0x80 != 0 { 0xFF } else { 0 },
                    ]);
                    raw as f32 / 8_388_608.0
                }
                (1, 32) => {
                    i32::from_le_bytes([frame[off], frame[off + 1], frame[off + 2], frame[off + 3]])
                        as f32
                        / 2_147_483_648.0
                }
                (3, 32) => {
                    f32::from_le_bytes([frame[off], frame[off + 1], frame[off + 2], frame[off + 3]])
                }
                _ => unreachable!("validated above"),
            };
            samples.push(if v.is_finite() {
                v.clamp(-1.0, 1.0)
            } else {
                0.0
            });
        }
    }
    Ok(PcmBuffer {
        sample_rate: rate,
        channels,
        samples,
    })
}

/// Convenience wrapper returning an `Arc<PcmBuffer>`.
pub fn decode_wav_shared(bytes: &[u8], limits: &WavLimits) -> Result<Arc<PcmBuffer>, WavError> {
    Ok(Arc::new(decode_wav(bytes, limits)?))
}

/// Deterministic WAV encoder for diagnostic content (16-bit PCM mono/stereo).
pub fn encode_wav_i16(sample_rate: u32, channels: u16, samples: &[i16]) -> Vec<u8> {
    let data_len = (samples.len() * 2) as u32;
    let mut out = Vec::with_capacity(44 + data_len as usize);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(36 + data_len).to_le_bytes());
    out.extend_from_slice(b"WAVEfmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&channels.to_le_bytes());
    out.extend_from_slice(&sample_rate.to_le_bytes());
    let byte_rate = sample_rate * u32::from(channels) * 2;
    out.extend_from_slice(&byte_rate.to_le_bytes());
    out.extend_from_slice(&(channels * 2).to_le_bytes());
    out.extend_from_slice(&16u16.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&data_len.to_le_bytes());
    for s in samples {
        out.extend_from_slice(&s.to_le_bytes());
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_16_bit_mono_and_stereo() {
        let mono = encode_wav_i16(8000, 1, &[0, 16384, -16384, 32767]);
        let pcm = decode_wav(&mono, &WavLimits::default()).unwrap();
        assert_eq!(pcm.sample_rate, 8000);
        assert_eq!(pcm.channels, 1);
        assert_eq!(pcm.frames(), 4);
        assert_eq!(pcm.samples[0], 0.0);
        assert!((pcm.samples[1] - 0.5).abs() < 1e-4);
        assert!((pcm.samples[2] + 0.5).abs() < 1e-4);
        assert_eq!(pcm.duration_ns(), 500_000);
        let stereo = encode_wav_i16(48000, 2, &[100, -100, 200, -200]);
        let pcm = decode_wav(&stereo, &WavLimits::default()).unwrap();
        assert_eq!(pcm.frames(), 2);
        assert_eq!(pcm.channels, 2);
    }

    #[test]
    fn rejects_truncated_garbage_and_limits() {
        assert!(matches!(
            decode_wav(b"not a wav", &WavLimits::default()),
            Err(WavError::Format(_)) | Err(WavError::Invalid(_))
        ));
        let bytes = encode_wav_i16(8000, 1, &[1, 2, 3, 4]);
        assert!(decode_wav(&bytes[..bytes.len() - 2], &WavLimits::default()).is_err());
        let tiny = WavLimits {
            max_frames: 2,
            ..WavLimits::default()
        };
        assert!(decode_wav(&bytes, &tiny).is_err());
        let tight = WavLimits {
            max_bytes: 4,
            ..WavLimits::default()
        };
        assert!(matches!(
            decode_wav(&bytes, &tight),
            Err(WavError::TooLarge(_))
        ));
    }
}
