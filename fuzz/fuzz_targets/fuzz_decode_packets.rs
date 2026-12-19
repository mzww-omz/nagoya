#![no_main]

use libfuzzer_sys::fuzz_target;
use nagoya_bancho_protocol::packets::{decode_packets, ClientPacket};
use nagoya_bancho_protocol::{decode_frames, DecodeLimits};

fuzz_target!(|data: &[u8]| {
    let limits = DecodeLimits::default();
    // Full typed decode of both directions must never panic.
    let _ = decode_packets(data, &limits);
    if let Ok(frames) = decode_frames(data, &limits) {
        for frame in &frames {
            let _ = ClientPacket::decode(frame, &limits);
        }
    }
});
