# ADR-0002: Bancho protocol as a standalone, synchronous codec crate

- Status: accepted
- Date: 2026-12-19

## Context

The osu!stable Bancho protocol is a binary packet protocol. It must be
implemented once, correctly, and be testable without a server, database or
async runtime.

## Decision

`nagoya-bancho-protocol` is a reusable, synchronous, transport-independent
codec library:

- Strongly typed packet IDs (separate client/server enums) and packet
  structures.
- Explicit serialization/deserialization with checked arithmetic and bounded
  allocation; configurable size limits.
- No panics on malformed input; truncated and unknown packets handled
  explicitly.
- Multiple framed packets per buffer supported (a single Bancho HTTP request
  may carry many packets).
- Minimal dependencies (std + `thiserror`); property-based tests via
  `proptest` (dev-dependency only); fuzz targets provided for `cargo-fuzz`.

## Consequences

The codec can be fuzzed, golden-tested and embedded in any Rust application.
Gateways become thin translators. Cost: hand-written encode/decode code for
each supported packet, which is deliberate — packet layouts must match
verified evidence exactly.
