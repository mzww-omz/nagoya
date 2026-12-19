# ADR-0006: Evidence levels for compatibility claims

- Status: accepted
- Date: 2026-12-19

## Context

Private-server projects frequently overclaim compatibility. Nagoya must
distinguish verified behavior from assumption.

## Decision

`docs/compatibility.md` maintains a matrix where every feature is exactly
one of:

1. **Not investigated**
2. **Investigated** (evidence gathered, cited)
3. **Implemented**
4. **Unit-tested**
5. **Integration-tested** (synthetic client against a running server)
6. **Verified with an actual client** (osu!stable / osu!lazer binary)

Additionally, protocol behaviors are labeled by evidence source:
*primary* (ppy repositories), *community-verified* (independent community
implementations, cross-checked), or *assumed* (no evidence — not allowed for
implemented packets).

No packet ID, field layout or response may be implemented without a cited
source. The packet registry (`docs/protocol/packet-registry.md`) tracks each
packet through the states: Uninvestigated → Documented → Implemented →
Tested → Client-verified.

## Consequences

Slower feature claims, honest documentation. Release notes must state the
highest evidence level actually achieved per feature.
