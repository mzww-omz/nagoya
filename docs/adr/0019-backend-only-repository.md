# ADR-0019 — Backend-only repository scope

- Status: Accepted
- Date: 2026-12-24

## Context

Nagoya's public purpose is an interoperability server for osu!stable and
osu!lazer. Earlier development cycles also added a standalone game client to
this repository: an `osujava-rs/` workspace, a `crates/nagoya-client-*`
workspace with rendering, gameplay, audio, input, motion, skin, replay, UI,
and asset code, and client-specific research, ADRs, verification journals,
benchmarks, tests, and laboratory scripts.

The standalone client is discontinued within this repository and continues
independently in a separate project. Keeping client code in this repository
would blur the server's scope, retain client-only dependencies and quality
gates, and leave mixed client/server commit history that does not represent
the maintained backend.

## Decision

Maintain `mzww-omz/nagoya` as a **backend-only repository**:

- Keep the server workspace, protocol gateways and codec, shared domain and
  application services, storage adapters, PostgreSQL migrations, protocol
  documentation, backend compatibility tests, actual-client verification
  tooling and laboratory procedures, deployment/release infrastructure, and
  protocol research needed for server interoperability.
- Remove standalone game-client crates, executables, rendering/gameplay/
  audio/input/skin/UI engines, embedded assets, client-only benchmarks and
  tests, client-specific ADRs/implementation journals/verification reports,
  client-only CI system dependencies, and client-only laboratory skin
  research scripts.
- Do not create a replacement client, integrate another client framework, or
  begin a Lazer fork in this repository.
- Keep future web-platform, API, performance, reliability, and
  maintainability work in scope.
- Remove client-only branches and `mzww-omz/*` branches, and remove
  `refactor/remove-client` after incorporating its intent.
- Rewrite retained Git history with `git-filter-repo` to remove client paths
  from every retained revision, editing mixed workspace manifests and
  lockfiles and pruning commits that become empty, while preserving backend
  changes, authorship, and timestamps from mixed commits.
- Publish rewritten `main` and retained backend branches/tags with
  ref-specific lease-protected updates after explicit owner approval, and
  delete the designated remote client branches.

## Consequences

- Retained branches and tags contain no standalone client implementation
  source; client-only ADRs 0015 and 0017, the client research directory, and
  client-specific laboratory skin tools are absent from retained history.
- Backend functionality, protocol contracts, migrations, tests, and
  actual-client interoperability evidence remain available.
- Earlier client work is recoverable only from the external pre-rewrite
  backup retained outside this repository, not from the cleaned repository.
- Historical documents keep pre-rewrite commit short hashes and verification
  counts as archival evidence; those references describe the original
  verification runs, not commits reachable in the cleaned history.
- GitHub-managed pull-request refs, forks, caches, release assets, and
  third-party clones may retain old Git objects outside this repository's
  control; complete erasure from those external systems is not claimed.

## Related ADRs

- ADR-0015 and ADR-0017 were client-specific and were removed with the client
  history.
- ADR-0006 continues to govern backend compatibility evidence levels.
