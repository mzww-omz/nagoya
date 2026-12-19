# ADR-0003: Hexagonal storage ports with in-memory and PostgreSQL adapters

- Status: accepted
- Date: 2026-12-19

## Context

Application services (accounts, sessions, presence) need persistence that is
testable without a database and deployable on PostgreSQL.

## Decision

Repository traits (ports) are defined in `nagoya-core` alongside the services
that use them. `nagoya-storage` provides adapters:

- `MemoryStorage`: deterministic in-memory implementation used by unit and
  integration tests; no external services required.
- `PostgresStorage`: SQLx-based implementation with versioned migrations in
  `migrations/`.

SQLx is used with runtime-checked queries (no compile-time `DATABASE_URL`
requirement) so the workspace builds anywhere; PostgreSQL integration tests
run against a Docker-provided database when `NAGOYA_TEST_DATABASE_URL` is
set, and are skipped with a clear message otherwise.

## Consequences

Business logic is storage-agnostic and fully testable in memory. PostgreSQL
remains the production default but is not required to build or run tests.
