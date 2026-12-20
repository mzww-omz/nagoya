# ADR-0010: Persistent score token lifecycle

- Status: accepted (v0.4.1)
- Date: 2026-12-20

## Context

v0.4.0 held pending lazer score tokens in a bounded in-memory store
(`ScoreTokenStore` in the lazer gateway). Tokens were lost on restart
and not shared between instances, so a client whose submission
intersected a server restart could not retry: the token was gone and
the play had to be replayed. The mission for v0.4.1 requires a
persistent submission lifecycle with explicit states, atomic
transitions, concurrent-submission protection and idempotent retries.

## Decision

- A `ScoreTokenRepository` port lives in `nagoya-core::ports` next to
  the other storage ports (ADR-0003); adapters live in `nagoya-storage`
  (in-memory for deterministic development/tests, PostgreSQL for
  production).
- Tokens carry explicit lifecycle states (`pending` → `consumed` /
  `expired`), account/beatmap/ruleset binding, `created_at` /
  `expires_at`, and the consuming `score_id`.
- Consumption is an atomic compare-and-swap
  (`UPDATE … WHERE state='pending'`): exactly one concurrent submission
  wins; losers observe `AlreadyConsumed` and return the originally
  stored score.
- The scores `(user_id, submission_key)` unique index remains the
  final idempotency guard (submission_key is the token id); the token
  state machine is bookkeeping plus the idempotent-replay fast path,
  not the only guard.
- Token ids stay within the client's signed 64-bit range (ppy/osu
  `APIScoreToken.ID` is a signed long; larger ids overflow its
  reader — actual-client evidence 2026-12-20).
- Expiry is enforced at read time (correctness never depends on
  cleanup); a periodic maintenance task
  (`NAGOYA_MAINTENANCE_INTERVAL_SECS`, default 300 s) transitions
  expired tokens and purges expired sessions to bound storage growth.
- Consumed tokens keep serving the idempotent replay after expiry; new
  submissions with expired tokens answer 404 like unknown ones
  (mirroring osu-web's token-row lookup).

## Consequences

- Pending submissions survive process restarts; a client retry after a
  restart submits successfully (verified live 2026-12-20: token
  created, server restarted, submission → 200, idempotent retry →
  same score id).
- The gateway no longer owns token storage; `ScoreTokenStore` was
  deleted once the port + adapters were verified.
- Multi-instance deployments share tokens through PostgreSQL.
