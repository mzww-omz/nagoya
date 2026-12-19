#![no_main]

use libfuzzer_sys::fuzz_target;
use nagoya_bancho_protocol::{decode_frames, DecodeLimits};

fuzz_target!(|data: &[u8]| {
    let limits = DecodeLimits::default();
    // Must never panic; allocation is bounded by the limits.
    let _ = decode_frames(data, &limits);
});
