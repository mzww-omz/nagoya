# ADR-0004: Bancho HTTP transport for the initial Stable gateway

- Status: accepted
- Date: 2026-12-19

## Context

osu!stable supports two Bancho transports: a raw TCP transport (official
`cho.ppy.sh:13381`) and an HTTP transport where framed packets are POSTed to
the Bancho endpoint. The stable client and official Bancho server are
closed-source.

## Decision

The initial Stable gateway implements the **HTTP transport**, evidenced by
the community-verified bancho.py implementation
(`app/api/domains/cho.py`, commit `f10c03a3`): login is a `POST /` without an
`osu-token` header; the response carries a `cho-token` header; subsequent
requests POST framed packets with `osu-token` and receive queued packets.
This transport is known to work with real osu!stable clients against
bancho.py deployments.

The raw TCP transport is recorded as future work in `docs/compatibility.md`;
it is not claimed as supported.

## Consequences

Nagoya's Stable gateway is compatible with the transport real stable clients
use against community servers, and can sit behind a normal HTTP reverse
proxy. TCP transport support requires a separate listener and is tracked as
a follow-up milestone.
