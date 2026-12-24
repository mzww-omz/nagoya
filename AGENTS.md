# AGENTS.md — Nagoya engineering and contributor guidelines

These rules bind every coding agent and human contributor working in this
repository. They summarize project policy; the authoritative details live in
the documents referenced below and are **not** duplicated here. When this
file and a referenced document disagree, the referenced document wins for
technical detail and this file wins for conduct.

## Authoritative documents (read before relevant work)

| Topic | Document |
|---|---|
| Architecture, crate boundaries, dependency rules | `docs/architecture.md` |
| ADRs (decisions + rationale) | `docs/adr/` (index in `docs/architecture.md`) |
| Build, test, run, configuration | `docs/development.md` |
| Compatibility matrix + evidence levels | `docs/compatibility.md` (ADR-0006) |
| Protocol contracts (cite repo/commit/file/symbol) | `docs/protocol/` |
| Pinned reference revisions | `docs/references.md` |
| Security model + prohibited practices | `docs/security.md` (ADR-0005) |
| Actual-client verification results | `docs/verification/actual-client-report.md` |
| Manual verification procedures | `docs/manual-verification.md` |
| Milestones and status | `docs/roadmap.md`, `CHANGELOG.md` |
| Contribution workflow | `CONTRIBUTING.md` |
| Test suite map + fixtures policy | `tests/README.md` |
| CI (source of truth for quality gates) | `.github/workflows/ci.yml` |

## 1. Project principles

Nagoya is an independent, fully open-source (AGPL-3.0-only) interoperability
server for osu!stable and osu!lazer and a **backend-only** project: server
infrastructure, multiplayer and social services, protocol compatibility,
APIs, operational tooling, and future web-platform development. Standalone
game-client development is explicitly out of scope for this repository
(ADR-0019); it continues independently in a separate project. Nagoya is a
long-lived, community-maintained project. Prioritize correctness,
maintainability, interoperability, security, performance, and community
continuity — in that order of conflict resolution. Preserve architectural
independence from proprietary services wherever possible. Never sacrifice
long-term maintainability for short-term implementation speed.

## 2. Git discipline

- Inspect the working tree (`git status`, `git diff`) before starting; never
  discard or overwrite unrelated user changes.
- Make frequent, focused, atomic commits; commit each independently verified
  fix or coherent implementation unit. Avoid accumulating large uncommitted
  diffs.
- Use conventional-commit style subjects (`feat(scope): …`, `fix(scope): …`,
  `docs: …`, `test(scope): …`, `lab: …`) that explain the change, matching
  existing history.
- Never knowingly commit broken intermediate states.
- Never force-push or rewrite published history without explicit
  authorization. Do not push without maintainer approval.
- Do not create release tags or publish releases unless the current task
  explicitly authorizes it.

### Codex commit attribution

If you are OpenAI Codex, every Git commit you create MUST include the
following trailer at the end of the commit message:

```
Co-authored-by: Codex <267193182+codex@users.noreply.github.com>
```

- Separate the trailer from the commit message with a blank line.
- Do not add duplicate attribution trailers.
- Preserve any existing co-author trailers.
- Do not add Codex attribution if you are not Codex.
- Do not rewrite existing commit history to add attribution.

## 3. Evidence-driven interoperability

Follow the cycle: **Observe → Collect evidence → Implement → Regression-test
→ Commit → Re-verify.**

- Consult the pinned reference implementations (`references/`, revisions in
  `docs/references.md`) before implementing protocol behavior. Cite
  repository, commit, file and symbol. Never invent protocol contracts;
  "assumed" is not an allowed evidence source for implemented behavior.
- Distinguish synthetic integration tests from actual-client verification.
  Compatibility claims use the evidence levels of ADR-0006
  (`docs/compatibility.md`); actual-client results are recorded in
  `docs/verification/actual-client-report.md` and classified honestly as
  **PASS / FAIL / BLOCKED / NOT TESTED**.
- Never fabricate responses to make a client appear functional; never disable
  validation, encryption, or certificate checks to make a client continue.
- Document assumptions and evidence sources next to the behavior they justify.

### Permitted reverse engineering and interoperability research

- Lawful, authorized reverse engineering is explicitly permitted for
  interoperability, technical investigation, and protocol research.
  This includes black-box behavioral analysis, performance benchmarking,
  format and protocol investigation, and static or dynamic inspection (including
  ILSpy) where permitted by applicable law and applicable licenses or terms.
- Researchers may document independently phrased functional observations,
  usability principles, input and timing measurements, architecture findings,
  interoperability contracts, and independently derived test fixtures. Keep
  factual observations separate from hypotheses and proposed designs.
- The prohibition on redistribution in section 12 is not a blanket prohibition
  on research. Do not reject an otherwise permitted investigation merely because
  it involves reverse engineering or observation of existing software.
- Research must not circumvent access controls, anti-cheat, DRM, authentication,
  integrity checks, or other security protections. Do not extract proprietary
  code or UI implementations for reproduction, or reproduce a specific existing
  game or its distinctive visual design and assets. Nagoya does not contain or
  develop a standalone game client; research must not reproduce proprietary
  code, artwork, or assets.
- When authorization or legal scope is uncertain, limit the investigation to
  public documentation, appropriately licensed sources, and permitted external
  observations until the uncertainty is resolved.

## 4. Architecture

- Respect existing crate boundaries and the dependency rules in
  `docs/architecture.md` (enforced by review): domain logic independent of
  transport and storage; gateways only translate protocols; business logic is
  never duplicated between gateways; `nagoya-bancho-protocol` stays a pure
  codec; `nagoya-signalr` stays a transport driver.
- Reuse shared services (`nagoya-core`, `nagoya-social`, …) across Stable,
  Lazer, and future clients — this is the crossplay foundation.
- Avoid circular dependencies, duplicated business logic, and unnecessary
  abstractions. Prefer small, composable modules with explicit
  responsibilities; create crates only when they acquire real
  responsibilities (no empty placeholders).
- Use typed errors and explicit state transitions.
- Keep deployment configuration and branding separate from core logic.
- Record significant architectural decisions in `docs/adr/`.

## 5. Rust engineering

- Prefer safe Rust; justify and document every necessary `unsafe`.
- **Rust-first, not Rust-only** (v0.4.3 policy): Nagoya is implemented in
  Rust first, but established non-Rust libraries may be used when no
  sufficient Rust implementation exists. A non-Rust dependency is admitted
  only with: (1) a narrow, documented interface; (2) license compatibility
  with AGPL-3.0-only; (3) a pinned version and reproducible build; (4) a
  recorded security assessment (including algorithm-specific properties —
  library-wide certifications do not automatically cover every algorithm);
  (5) integration tests at the boundary; (6) minimal additional runtime
  requirements, with optional deployment where practical.
- Non-Rust providers run in isolation with the smallest possible privilege
  set: no independent database access, no public network exposure, bounded
  inputs, request timeouts and safe failure behavior (ADR-0005).
- The prohibition against hand-written production cryptographic primitives
  remains absolute in every language.
- Avoid unbounded allocations, queues, and background tasks (existing
  pattern: bounded outboxes, bounded rate-limiter maps, decode limits).
- Avoid blocking operations on async executors; do not hold locks across
  unrelated network or database operations.
- Pin dependencies where reproducibility or compatibility requires it
  (e.g. `rosu-pp = "=4.0.1"`); avoid dependencies that provide little value
  relative to their maintenance cost.
- Do not suppress compiler warnings or Clippy diagnostics without a
  documented reason.

## 6. Testing

- Add regression tests for every bug fix where practical; never delete,
  weaken, or skip existing tests merely to make CI pass.
- Test error paths, malformed inputs, boundary conditions, concurrency, and
  persistence. Use deterministic fixtures; golden fixtures must be
  independently derived, never captured from the encoder under test
  (`tests/README.md`).
- Test through real service boundaries (live HTTP, real PostgreSQL), not
  exclusively mocks. PostgreSQL-gated tests skip cleanly unless
  `NAGOYA_TEST_DATABASE_URL` is set; verify migrations against a real
  database when touching `migrations/`.
- Optimize for meaningful coverage, not test counts.
- Verify actual client behavior (via `tools/client-lab/` for lazer,
  `tools/osu-stable-opener` for stable) whenever making compatibility claims.

## 7. Quality gates

The repository's CI (`.github/workflows/ci.yml`) and `docs/development.md`
are the source of truth. At minimum, run the applicable checks:

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --all-features -- -D warnings
cargo test --workspace --all-features
cargo build --workspace --release

# PostgreSQL integration tests (disposable database required):
NAGOYA_TEST_DATABASE_URL=postgres://postgres:postgres@127.0.0.1:55432/nagoya_test \
  cargo test -p nagoya-storage --all-features
```

Run targeted checks during development and the complete applicable suite
before declaring a milestone complete. Protocol conformance work additionally
runs the codec golden/malformed/property suites in
`crates/nagoya-bancho-protocol/tests/`.

## 8. Security and privacy

- Never commit credentials, tokens, private user data, or environment-specific
  secrets; redact sensitive information from logs and verification evidence.
  Test credentials come from environment variables; runtime artifacts stay in
  git-ignored directories.
- Validate authentication and authorization server-side (see
  `docs/security.md`: credential kinds are enforced, never unified; refresh
  tokens rotate with reuse detection; moderator checks live in the service).
- Use established cryptographic implementations (Argon2id via RustCrypto,
  `rand`/OsRng, `subtle`) and the isolated legacy cipher provider described
  in ADR-0005 for Rijndael-256; never implement custom cryptographic
  primitives to bypass dependency limitations. Non-Rust dependencies follow
  the Rust-first-not-Rust-only policy in §5.
- Preserve rate limits, resource bounds, privacy controls, and moderation
  protections. Never weaken security merely to satisfy compatibility.
- Security vulnerabilities: report privately, never via public issues.

## 9. Anti-slop rules

- No placeholder implementations presented as finished features; no empty
  placeholder crates.
- No meaningless wrappers, speculative interfaces, or duplicated
  abstractions; no unnecessary dependencies.
- No fake success responses; no silent error swallowing.
- No hardcoded laboratory-specific paths or credentials.
- No unexplained TODOs in critical execution paths.
- No inflated compatibility claims (evidence levels are per-feature, ADR-0006).
- Delete obsolete code when its replacement is verified.
- Do not reintroduce standalone game-client code into this repository; client
  development is out of scope here (ADR-0019).
- Prefer straightforward code another maintainer can understand.

## 10. Documentation

Keep implementation and documentation synchronized. When behavior changes,
update the relevant protocol specs (`docs/protocol/`), the compatibility
matrix (`docs/compatibility.md`), architecture docs, roadmap entries,
`CHANGELOG.md`, and verification reports. Document **why** a decision was
made, not merely what the code does.

## 11. Laboratory discipline

Actual-client verification happens in the lab tooling (`tools/client-lab/`,
`tools/osu-stable-opener/`); procedures and result format are in
`docs/manual-verification.md` and `docs/verification/actual-client-report.md`.

- Verify the test environment before diagnosing server behavior; isolate one
  variable at a time; avoid uncontrolled retries.
- Clean up stale processes safely; preserve useful diagnostic evidence
  (timestamped logs, screenshots).
- Time-box environmental investigations and document blockers.
- Never confuse a laboratory failure with a server implementation failure —
  classify it BLOCKED with evidence, not FAIL.

## 12. Open-source continuity

- Never redistribute unauthorized proprietary game assets (clients, beatmaps,
  music, skins, branding). `references/` is git-ignored evidence, never
  committed; reference licenses are respected (osu-web is AGPL-3.0, used as
  evidence only, never linked or copied).
- Distinguish research evidence from implementation material: permitted
  reverse-engineering findings, original descriptions, and independently
  produced measurements may be committed under section 3. Do not redistribute
  unauthorized binaries, decompiled proprietary source, private data, or assets.
- Appropriately licensed third-party dependencies may be used with documented
  provenance, license compatibility, and attribution.
- Preserve licensing requirements and attribution (AGPL-3.0-only).
- Keep builds reproducible and deployment instructions usable by independent
  operators (`docs/self-hosting.md`); avoid dependencies on any founder's
  private infrastructure.
- Design software and documentation so future maintainers can continue
  development independently.

## 13. Completion criteria

Before finishing a development session:

1. Review the complete diff (`git status`, `git diff`).
2. Run the applicable quality gates (section 7).
3. Check for sensitive information in the diff and in test evidence.
4. Update documentation (section 10).
5. Commit verified changes (section 2).
6. Report what changed, what was tested (with evidence levels), remaining
   limitations, and the final Git status.

Never claim completion when acceptance criteria remain unmet.
