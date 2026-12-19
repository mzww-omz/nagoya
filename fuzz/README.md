# Fuzz targets

Dedicated fuzz targets for [`cargo-fuzz`](https://github.com/rust-fuzz/cargo-fuzz)
(nightly toolchain required). These are **not** part of the workspace build.

```sh
rustup toolchain install nightly
cargo install cargo-fuzz
cargo +nightly fuzz run fuzz_decode_frames
cargo +nightly fuzz run fuzz_decode_packets
```

The stable-toolchain deterministic fuzz-style harness lives in
`crates/nagoya-bancho-protocol/tests/properties.rs`
(`fuzz_style_random_and_mutated_inputs_never_panic`) and runs in every
`cargo test` invocation.
