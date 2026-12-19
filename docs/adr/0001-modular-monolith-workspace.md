# ADR-0001: Modular monolith Cargo workspace

- Status: accepted
- Date: 2026-12-19

## Context

Nagoya must serve both osu!stable (Bancho protocol) and osu!lazer (REST +
SignalR) clients from shared accounts, presence and scoring services, while
remaining simple to self-host.

## Decision

A single deployable server binary (`nagoya-server`) built from a Cargo
workspace of focused library crates. No microservices, no mandatory Redis or
external workers. Crates are created incrementally as they acquire real
responsibilities — no empty placeholder crates.

Dependency rules (enforced by review and crate layout):

- `nagoya-domain` is transport-independent (std only).
- `nagoya-core` (application services) does not depend on Bancho packet types.
- `nagoya-bancho-protocol` is a pure codec: no Axum, no SQLx, no services.
- Gateways translate protocol requests into core operations; business logic
  is never duplicated between gateways.
- Storage access lives outside protocol implementations; the server
  executable owns dependency wiring.

## Consequences

One binary to build and run; protocol codec reusable outside the server;
clear review boundaries. Refactoring to distributed deployment remains
possible later because gateways only talk to core ports.
