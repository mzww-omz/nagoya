//! Bounded PNG decode/encode helpers shared by package import, the
//! resolver, the default skin and the fixture generator.
//!
//! All decoding goes through the `png` crate with explicit
//! [`png::Limits`] configured on every decoder ([PROPOSED] skinning.md
//! §10.1: "decompress and decode incrementally with byte limits, never
//! trusting ZIP or image headers alone"; contract §3: "always configure
//! `png::Decoder` limits"). Pixel-count limits are additionally checked
//! from the IHDR *before* any decoder allocation so a lying header is
//! rejected before full allocation/decode (fixture F10f).
//!
//! Documented limitations ([PROPOSED], milestone scope):
//! - interlaced PNGs are rejected as unsupported;
//! - transparency detection only inspects 8-bit `Rgba` and
//!   `GrayscaleAlpha` outputs; palette/tRNS and 16-bit images are
//!   treated as not-transparent (they still resolve as found);
//! - only the first frame of APNG sequences is read.

use std::io::Cursor;

/// The result of a bounded PNG decode.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct DecodedPng {
    /// Image width in pixels.
    pub width: u32,
    /// Image height in pixels.
    pub height: u32,
    /// True when the image has an alpha channel and every alpha value
    /// is zero (deliberate suppression, skinning.md §7.2).
    pub all_alpha_zero: bool,
}

/// Reads the IHDR dimensions directly from the PNG byte stream without
/// involving a decoder. Returns `None` when the signature or IHDR is
/// missing/truncated.
pub(crate) fn png_ihdr_dimensions(bytes: &[u8]) -> Option<(u32, u32)> {
    const SIG: &[u8; 8] = b"\x89PNG\r\n\x1a\n";
    if bytes.len() < 24 {
        return None;
    }
    if &bytes[0..8] != SIG {
        return None;
    }
    // First chunk: length(4) type(4) data(13) crc(4); IHDR data starts
    // with width(4) height(4) big-endian.
    if &bytes[12..16] != b"IHDR" {
        return None;
    }
    let width = u32::from_be_bytes([bytes[16], bytes[17], bytes[18], bytes[19]]);
    let height = u32::from_be_bytes([bytes[20], bytes[21], bytes[22], bytes[23]]);
    Some((width, height))
}

/// Decodes a PNG fully within the given limits.
///
/// `max_pixels` bounds width×height (checked from the header before
/// allocation); `max_decoder_bytes` is handed to `png::Limits` so the
/// decoder's own intermediate allocations are bounded as well.
///
/// Returns `Err(reason)` for any decode failure, limit violation or
/// unsupported feature; the caller applies the invalid-asset policy
/// (warning + treat as missing; never a partial decode).
pub(crate) fn decode_png_bounded(
    bytes: &[u8],
    max_pixels: u32,
    max_decoder_bytes: usize,
) -> Result<DecodedPng, String> {
    // Header check before any decoder allocation (F10f).
    if let Some((w, h)) = png_ihdr_dimensions(bytes) {
        if u64::from(w) * u64::from(h) > u64::from(max_pixels) {
            return Err(format!(
                "image dimensions {w}x{h} exceed the {max_pixels} pixel limit"
            ));
        }
    }

    let limits = png::Limits {
        bytes: max_decoder_bytes,
    };
    let decoder = png::Decoder::new_with_limits(Cursor::new(bytes), limits);
    let mut reader = decoder
        .read_info()
        .map_err(|e| format!("PNG header decode failed: {e}"))?;
    let info = reader.info();
    let (width, height) = (info.width, info.height);
    if u64::from(width) * u64::from(height) > u64::from(max_pixels) {
        return Err(format!(
            "image dimensions {width}x{height} exceed the {max_pixels} pixel limit"
        ));
    }
    if info.interlaced {
        return Err("interlaced PNG is not supported".to_string());
    }
    let buf_size = reader.output_buffer_size();
    if buf_size > max_decoder_bytes {
        return Err(format!(
            "decoded image buffer {buf_size} exceeds the {max_decoder_bytes} byte limit"
        ));
    }
    let mut buf = vec![0u8; buf_size];
    let output = reader
        .next_frame(&mut buf)
        .map_err(|e| format!("PNG pixel decode failed: {e}"))?;
    let data = &buf[..output.buffer_size()];

    // Transparency detection (skinning.md §7.2): only 8-bit outputs with
    // an alpha channel are inspected (documented limitation).
    let all_alpha_zero = match (output.color_type, output.bit_depth) {
        (png::ColorType::Rgba, png::BitDepth::Eight) => data.chunks_exact(4).all(|px| px[3] == 0),
        (png::ColorType::GrayscaleAlpha, png::BitDepth::Eight) => {
            data.chunks_exact(2).all(|px| px[1] == 0)
        }
        _ => false,
    };
    Ok(DecodedPng {
        width,
        height,
        all_alpha_zero,
    })
}

/// Encodes an 8-bit RGBA PNG deterministically (used by the default
/// skin and the fixture generator; skinning.md §13.2).
pub(crate) fn encode_png_rgba(width: u32, height: u32, pixels: &[u8]) -> Vec<u8> {
    assert_eq!(
        pixels.len(),
        width as usize * height as usize * 4,
        "pixel buffer size mismatch"
    );
    let mut out = Vec::new();
    {
        let mut encoder = png::Encoder::new(&mut out, width, height);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        let mut writer = encoder
            .write_header()
            .expect("writing a PNG header to a Vec cannot fail");
        writer
            .write_image_data(pixels)
            .expect("writing PNG pixels to a Vec cannot fail");
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip_and_transparency_detection() {
        // Opaque 2x2.
        let pixels: [u8; 16] = [255, 0, 0, 255, 0, 255, 0, 255, 0, 0, 255, 255, 9, 9, 9, 255];
        let png = encode_png_rgba(2, 2, &pixels);
        let dec = decode_png_bounded(&png, 16, 4096).unwrap();
        assert_eq!((dec.width, dec.height), (2, 2));
        assert!(!dec.all_alpha_zero);

        // Fully transparent 2x2.
        let pixels = [0u8; 16];
        let png = encode_png_rgba(2, 2, &pixels);
        let dec = decode_png_bounded(&png, 16, 4096).unwrap();
        assert!(dec.all_alpha_zero);

        // One opaque pixel is enough to not be transparent.
        let mut pixels = [0u8; 16];
        pixels[3] = 1;
        let png = encode_png_rgba(2, 2, &pixels);
        let dec = decode_png_bounded(&png, 16, 4096).unwrap();
        assert!(!dec.all_alpha_zero);
    }

    #[test]
    fn pixel_limit_rejected_before_decode() {
        let png = encode_png_rgba(4, 4, &[7u8; 64]);
        // 16 pixels > limit 15.
        assert!(decode_png_bounded(&png, 15, 1 << 20).is_err());
        assert!(decode_png_bounded(&png, 16, 1 << 20).is_ok());
    }

    #[test]
    fn garbage_and_truncated_rejected() {
        assert!(decode_png_bounded(b"not a png", 100, 4096).is_err());
        let png = encode_png_rgba(2, 2, &[1u8; 16]);
        let truncated = &png[..png.len() / 2];
        assert!(decode_png_bounded(truncated, 100, 4096).is_err());
        // IHDR-only stream: header parses, pixel decode fails.
        let ihdr_only = &png[..33];
        assert!(png_ihdr_dimensions(ihdr_only).is_some());
        assert!(decode_png_bounded(ihdr_only, 100, 4096).is_err());
    }

    #[test]
    fn encoding_is_deterministic() {
        let a = encode_png_rgba(2, 2, &[3u8; 16]);
        let b = encode_png_rgba(2, 2, &[3u8; 16]);
        assert_eq!(a, b);
    }

    #[test]
    fn ihdr_dimensions_parsing() {
        let png = encode_png_rgba(3, 5, &[0u8; 60]);
        assert_eq!(png_ihdr_dimensions(&png), Some((3, 5)));
        assert_eq!(png_ihdr_dimensions(b"short"), None);
        let mut corrupted = png.clone();
        corrupted[12] = b'X';
        assert_eq!(png_ihdr_dimensions(&corrupted), None);
    }
}
