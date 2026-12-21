//! Bounded image decode/encode helpers shared by package import, the
//! resolver, caching, the default skin and the fixture generator.
//!
//! All decoding goes through explicit limits: pixel counts are checked
//! from the PNG IHDR before decoder allocation, `png::Limits` bounds
//! intermediate allocations, and byte limits bound JPEG input. Outputs are
//! normalized to 8-bit RGBA so transparency detection covers every PNG
//! color type (palette+tRNS, grayscale+alpha, 16-bit stripped to 8-bit)
//! and interlaced PNGs decode through the `png` crate's Adam7 support.
//! Documented limit: only the first frame of APNG sequences is read.

use std::io::Cursor;

/// The result of a bounded image decode, normalized to 8-bit RGBA.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DecodedPng {
    /// Image width in pixels.
    pub width: u32,
    /// Image height in pixels.
    pub height: u32,
    /// Normalized 8-bit RGBA pixels (`width * height * 4` bytes).
    pub rgba: Vec<u8>,
    /// True when every pixel has alpha zero (deliberate suppression,
    /// skinning.md §7.2).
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
    if &bytes[12..16] != b"IHDR" {
        return None;
    }
    let width = u32::from_be_bytes([bytes[16], bytes[17], bytes[18], bytes[19]]);
    let height = u32::from_be_bytes([bytes[20], bytes[21], bytes[22], bytes[23]]);
    Some((width, height))
}

/// Whether `bytes` look like a PNG.
pub(crate) fn is_png(bytes: &[u8]) -> bool {
    bytes.starts_with(b"\x89PNG\r\n\x1a\n")
}

/// Whether `bytes` look like a JPEG (SOI marker).
pub(crate) fn is_jpeg(bytes: &[u8]) -> bool {
    bytes.len() >= 2 && bytes[0] == 0xFF && bytes[1] == 0xD8
}

fn to_rgba(data: &[u8], color: png::ColorType, depth: png::BitDepth) -> Result<Vec<u8>, String> {
    let channels = match color {
        png::ColorType::Rgba => 4,
        png::ColorType::Rgb => 3,
        png::ColorType::GrayscaleAlpha => 2,
        png::ColorType::Grayscale => 1,
        png::ColorType::Indexed => return Err("unexpanded palette output".to_string()),
    };
    let bytes_per_channel = match depth {
        png::BitDepth::Eight => 1usize,
        png::BitDepth::Sixteen => 2usize,
        other => return Err(format!("unsupported PNG bit depth {other:?}")),
    };
    let sample = channels;
    let stride = sample * bytes_per_channel;
    if stride == 0 || data.len() % stride != 0 {
        return Err("decoded PNG byte length mismatch".to_string());
    }
    let pixels = data.len() / stride;
    let mut out = Vec::with_capacity(pixels * 4);
    if bytes_per_channel == 1 {
        match color {
            png::ColorType::Rgba => out.extend_from_slice(data),
            png::ColorType::Rgb => {
                for px in data.chunks_exact(3) {
                    out.extend_from_slice(&[px[0], px[1], px[2], 255]);
                }
            }
            png::ColorType::GrayscaleAlpha => {
                for px in data.chunks_exact(2) {
                    out.extend_from_slice(&[px[0], px[0], px[0], px[1]]);
                }
            }
            png::ColorType::Grayscale => {
                for &v in data {
                    out.extend_from_slice(&[v, v, v, 255]);
                }
            }
            png::ColorType::Indexed => unreachable!("rejected above"),
        }
    } else {
        match color {
            png::ColorType::Rgba => {
                for px in data.chunks_exact(8) {
                    out.extend_from_slice(&[px[0], px[2], px[4], px[6]]);
                }
            }
            png::ColorType::Rgb => {
                for px in data.chunks_exact(6) {
                    out.extend_from_slice(&[px[0], px[2], px[4], 255]);
                }
            }
            png::ColorType::GrayscaleAlpha => {
                for px in data.chunks_exact(4) {
                    out.extend_from_slice(&[px[0], px[0], px[0], px[2]]);
                }
            }
            png::ColorType::Grayscale => {
                for px in data.chunks_exact(2) {
                    out.extend_from_slice(&[px[0], px[0], px[0], 255]);
                }
            }
            png::ColorType::Indexed => unreachable!("rejected above"),
        }
    }
    Ok(out)
}

/// Decodes a PNG fully within the given limits, normalized to RGBA8.
///
/// `max_pixels` bounds width×height (checked from the header before
/// allocation); `max_decoder_bytes` is handed to `png::Limits` so the
/// decoder's own intermediate allocations are bounded as well.
pub(crate) fn decode_png_bounded(
    bytes: &[u8],
    max_pixels: u32,
    max_decoder_bytes: usize,
) -> Result<DecodedPng, String> {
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
    let mut decoder = png::Decoder::new_with_limits(Cursor::new(bytes), limits);
    decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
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
    let rgba = to_rgba(data, output.color_type, output.bit_depth)?;
    if rgba.len()
        != (width as usize)
            .saturating_mul(height as usize)
            .saturating_mul(4)
    {
        return Err("decoded RGBA buffer size mismatch".to_string());
    }
    let all_alpha_zero = rgba.chunks_exact(4).all(|px| px[3] == 0);
    Ok(DecodedPng {
        width,
        height,
        rgba,
        all_alpha_zero,
    })
}

/// Decodes a JPEG within byte and pixel limits, normalized to RGBA8.
fn decode_jpeg_bounded(
    bytes: &[u8],
    max_pixels: u32,
    max_decoder_bytes: usize,
) -> Result<DecodedPng, String> {
    if bytes.len() > max_decoder_bytes {
        return Err(format!(
            "JPEG input {} bytes exceeds the {max_decoder_bytes} byte limit",
            bytes.len()
        ));
    }
    let img = image::load_from_memory_with_format(bytes, image::ImageFormat::Jpeg)
        .map_err(|e| format!("JPEG decode failed: {e}"))?;
    let (width, height) = (img.width(), img.height());
    if u64::from(width) * u64::from(height) > u64::from(max_pixels) {
        return Err(format!(
            "image dimensions {width}x{height} exceed the {max_pixels} pixel limit"
        ));
    }
    let rgba = img.to_rgba8().into_raw();
    let all_alpha_zero = rgba.chunks_exact(4).all(|px| px[3] == 0);
    Ok(DecodedPng {
        width,
        height,
        rgba,
        all_alpha_zero,
    })
}

/// Decodes PNG or JPEG bytes within limits, normalized to RGBA8.
pub(crate) fn decode_image_bounded(
    bytes: &[u8],
    max_pixels: u32,
    max_decoder_bytes: usize,
) -> Result<DecodedPng, String> {
    if is_png(bytes) {
        decode_png_bounded(bytes, max_pixels, max_decoder_bytes)
    } else if is_jpeg(bytes) {
        decode_jpeg_bounded(bytes, max_pixels, max_decoder_bytes)
    } else {
        Err("unrecognized image format (expected PNG or JPEG)".to_string())
    }
}

/// Encodes an 8-bit RGBA PNG deterministically (used by the default skin
/// and the fixture generator; skinning.md §13.2).
pub fn encode_png_rgba(width: u32, height: u32, pixels: &[u8]) -> Vec<u8> {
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

/// Encodes an 8-bit RGB JPEG deterministically from RGBA input.
pub fn encode_jpeg_rgba(width: u32, height: u32, pixels: &[u8]) -> Vec<u8> {
    assert_eq!(
        pixels.len(),
        width as usize * height as usize * 4,
        "pixel buffer size mismatch"
    );
    let mut rgb = Vec::with_capacity((width * height * 3) as usize);
    for px in pixels.chunks_exact(4) {
        rgb.extend_from_slice(&[px[0], px[1], px[2]]);
    }
    let img = image::RgbImage::from_raw(width, height, rgb).expect("RGB buffer size matches");
    let mut out = Vec::new();
    let mut encoder = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 90);
    encoder
        .encode(&img, width, height, image::ExtendedColorType::Rgb8)
        .expect("writing JPEG pixels to a Vec cannot fail");
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip_and_transparency_detection() {
        let pixels: [u8; 16] = [255, 0, 0, 255, 0, 255, 0, 255, 0, 0, 255, 255, 9, 9, 9, 255];
        let png = encode_png_rgba(2, 2, &pixels);
        let dec = decode_png_bounded(&png, 16, 4096).unwrap();
        assert_eq!((dec.width, dec.height), (2, 2));
        assert_eq!(dec.rgba, pixels);
        assert!(!dec.all_alpha_zero);

        let pixels = [0u8; 16];
        let png = encode_png_rgba(2, 2, &pixels);
        let dec = decode_png_bounded(&png, 16, 4096).unwrap();
        assert!(dec.all_alpha_zero);

        let mut pixels = [0u8; 16];
        pixels[3] = 1;
        let png = encode_png_rgba(2, 2, &pixels);
        let dec = decode_png_bounded(&png, 16, 4096).unwrap();
        assert!(!dec.all_alpha_zero);
    }

    #[test]
    fn pixel_limit_rejected_before_decode() {
        let png = encode_png_rgba(4, 4, &[7u8; 64]);
        assert!(decode_png_bounded(&png, 15, 1 << 20).is_err());
        assert!(decode_png_bounded(&png, 16, 1 << 20).is_ok());
    }

    #[test]
    fn garbage_and_truncated_rejected() {
        assert!(decode_png_bounded(b"not a png", 100, 4096).is_err());
        let png = encode_png_rgba(2, 2, &[1u8; 16]);
        let truncated = &png[..png.len() / 2];
        assert!(decode_png_bounded(truncated, 100, 4096).is_err());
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

    #[test]
    fn jpeg_decodes_and_encodes_bounded() {
        let rgba = [
            255u8, 0, 0, 255, 0, 255, 0, 255, 0, 0, 255, 255, 255, 255, 255, 255,
        ];
        let jpg = encode_jpeg_rgba(2, 2, &rgba);
        let dec = decode_image_bounded(&jpg, 4, 1 << 20).unwrap();
        assert_eq!((dec.width, dec.height), (2, 2));
        assert_eq!(dec.rgba.len(), 16);
        assert!(!dec.all_alpha_zero);
        // Byte and pixel limits.
        assert!(decode_image_bounded(&jpg, 4, 8).is_err());
        assert!(decode_image_bounded(&jpg, 3, 1 << 20).is_err());
    }

    #[test]
    fn palette_and_grayscale_expand_to_rgba() {
        // Build an indexed PNG with a tRNS chunk marking palette entry 0
        // fully transparent; it must be detected as all-alpha-zero.
        let mut png_bytes = Vec::new();
        {
            // Use png encoder with indexed color + trns.
            let mut enc = png::Encoder::new(&mut png_bytes, 1, 1);
            enc.set_color(png::ColorType::Indexed);
            enc.set_depth(png::BitDepth::Eight);
            enc.set_palette(vec![0, 0, 0]);
            enc.set_trns(vec![0]);
            let mut w = enc.write_header().unwrap();
            w.write_image_data(&[0]).unwrap();
        }
        let dec = decode_image_bounded(&png_bytes, 16, 4096).unwrap();
        assert_eq!(dec.rgba, vec![0, 0, 0, 0]);
        assert!(dec.all_alpha_zero);
    }
}
