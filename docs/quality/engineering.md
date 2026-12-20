# Quality engineering and release candidates

The QA baseline is the merge of v0.4.3 (commit `5c74893`). The
application implementation and compatibility evidence remain owned by
the server and client maintainers. This document defines infrastructure
gates and regression coverage. Individual security defects are shared
privately with maintainers under AGENTS.md §8.

## Continuous integration

`.github/workflows/ci.yml` runs on main, pull requests and the QA branch
during rollout. It can also be dispatched manually. Superseded runs cancel;
jobs have bounded timeouts and read-only repository permissions.

| Gate | Purpose |
|---|---|
| Rust format and Clippy | All workspace targets and features; warnings fail the build |
| Rust tests | Workspace, all features, locked dependency graph; continue across test binaries to report failures |
| Legacy provider | .NET 10.0.302 restore with transitive NuGet advisory and resolved package license checks; build helper, verify published-vector self-test and explicitly enable provider integration tests |
| PostgreSQL | Dedicated disposable PostgreSQL 18 database and the storage integration suite |
| Python | Existing macOS laboratory tests plus release archive verification tests |
| Release build | Workspace with all features, locked dependencies |
| Rust dependency policy | cargo-deny checks RustSec advisories, yanked crates, license allowlist and registry sources |
| Credential scan | Gitleaks checks reachable Git history; output redacted, findings fail the job |

Run the same Rust commands locally with `--locked`. For the provider,
follow [development.md](../development.md) and set
`NAGOYA_RIJNDAEL_PROVIDER` to the tested binary path. Running tests without
that setting and without a disposable database covers synthetic memory
paths only. Follow the PostgreSQL command in development.md.

The CI build toolchain is Rust 1.96.0; the Cargo manifests currently
declare 1.85. This is the tested CI toolchain version. The declared
minimum compiler needs independent validation against the lockfile;
a newer dependency may require a newer compiler. No MSRV claim is
inferred from the pinned CI toolchain.

### Dependency review

The allowlist in `deny.toml` applies to all Cargo features and platforms.
It permits permissive licenses already present in the graph and the
project's AGPL-3.0-only license. Mozilla's CA certificate data is a
package-specific CDLA-Permissive-2.0 exception. RustSec and NuGet advisory
data are refreshed during checks. A new license or advisory failure requires
review of the dependency chain and an accountable change to the policy or
dependency. Duplicate versions are a maintenance signal, not an automatic
failure since independent compatible major versions can be necessary.

The provider uses pinned BouncyCastle.Cryptography 2.6.2 (MIT), as
documented in ADR-0013 and security.md. NuGet restore verifies advisory
availability and gates reported vulnerabilities. A small standard-library
checker verifies the resolved NuGet manifest license expressions before and
after publishing the helper (currently MIT packages only). Redistribution review is required whenever the provider or SDK changes.
A pinned direct version does not pin every runtime pack or compiler.

Credentials detected by scanning must be reviewed privately; rotate real
credentials and address history exposure with maintainers. Known test
vectors can be fingerprint-allowlisted after review; never broadly exclude
test directories or dump scanner findings into public issue comments.

Useful references:
- [cargo-deny](https://github.com/EmbarkStudios/cargo-deny)
- [Gitleaks](https://github.com/gitleaks/gitleaks)
- [GitHub runner labels](https://docs.github.com/en/actions/reference/runners/github-hosted-runners)

## Native release candidate builds

`.github/workflows/release-candidate.yml` creates workflow artifacts only.
It is manually dispatched, with a path-filtered push trigger on the QA
branch during rollout to allow rehearsal before merging the workflow. It builds `nagoya-server` with all features and runs the
native `--version` smoke test. The initial matrix is:

| Operating system | Runner | Target |
|---|---|---|
| Linux | ubuntu-24.04 | x86_64-unknown-linux-gnu |
| macOS | macos-15 | aarch64-apple-darwin |
| Windows | windows-2025 | x86_64-pc-windows-msvc |

Build natively to exercise the target's linker, platform APIs, TLS stack
and signal handling. CI for every PR remains Linux-focused; matrix runs
are deliberate release rehearsals. Future Linux ARM64 and Intel macOS
targets require validated operator demand and runner availability.

Archive versions come from the server Cargo manifest; at the QA baseline
this is 0.4.2 despite the v0.4.3 milestone label. Maintainers must align
the version before publication.

The workflow packages the server, project license, operator documentation,
tracked corresponding project source at the exact commit, dependency
license inventory and discovered license files, and build metadata. It
writes a sibling SHA-256 checksum. The optional legacy provider and
laboratory utilities require separate build and redistribution review; the
server runs without the provider with the documented feature limitation.
Packages are candidates pending maintainer review of third-party notices
(including nested native dependencies), corresponding source obligations,
and provider distribution if needed. No signing keys, publication
credentials, release creation, or tag operations are involved.

### Build and verify locally

From a committed checkout, using the same Rust toolchain:

```sh
target=$(rustc -vV | sed -n 's/^host: //p')
cargo build --locked -p nagoya-server --all-features --release --target "$target"
./target/"$target"/release/nagoya --version
python3 tools/quality/package_release.py pack \
  --binary "target/$target/release/nagoya" --target "$target" --output /tmp/nagoya-candidate
python3 tools/quality/package_release.py verify /tmp/nagoya-candidate/*.zip
```

On Windows, use the target `x86_64-pc-windows-msvc` and `nagoya.exe`.
Download the artifact for the desired target from the Actions run, extract
the outer GitHub artifact, then verify its inner ZIP and adjacent
`.sha256`. Compare the commit and target in build-info.json with the
trusted workflow run. Extract into a fresh directory, run `nagoya --version`
and start against a disposable in-memory configuration. For a real release,
also verify database migrations and a representative live gateway request.
The checksum detects corruption; authenticating the source of the package
requires trust in the workflow or a separately reviewed signature.

### Reproducibility limits

Cargo.lock, exact Rust version, feature set, target and source commit are
recorded or fixed. ZIP member timestamps and modes are normalized to make
packaging deterministic for identical inputs. Runner labels, native
compiler/linker, system libraries, Cargo build paths, compression library
versions and NuGet native runtime packs can still change. Linux GNU builds
may depend on the build image's glibc baseline; macOS deployment target
and Windows runtime requirements need clean-host validation.

For stronger reproducibility, build twice from fresh paths at the same
commit with the pinned toolchain, compare executable SHA-256 first, then
archive SHA-256. Record runner image versions, linker/SDK versions and
dependency checksums. Investigate differences (debug paths, build IDs,
timestamps, native libraries, signing) before claiming byte-identical
builds. An immutable Linux builder image and source path remapping are
candidates after measuring actual differences; macOS and Windows need
their own pinned build environment strategy. The current workflow is a
repeatable build recipe, with cross-host bit-for-bit equality unverified.

## Regression strategy

Existing test locations are indexed in [tests/README.md](../../tests/README.md).
Add regressions to their owning crates when fixes land. Use deterministic
barriers, injected clocks/failure ports, and locally generated fixtures
to avoid timing-sensitive assertions.

| Area | Required regression coverage |
|---|---|
| Legacy helper | Known-answer vector, malformed frame and invalid padding, timeout/restart, cancellation at each I/O boundary, bounded concurrent requests, absent helper |
| Stable submission | Multipart limits, invalid fields, credential separation, replay size, duplicate submissions and provider failures; live HTTP against a real helper |
| Lazer score lifecycle | Token ownership and expiry, persistence failures, simultaneous retries, ranking consistency and recovery after restart; repeat on PostgreSQL |
| Replay transport | Negotiation and message framing, reconnect/disconnect, upload bounds, concurrent reads/writes, storage errors, checksum validation and metadata recovery |
| Auth and sessions | Credential kinds, dummy verification, rotation/reuse, revocation, bounded authentication work and latency under concurrency |
| Resource limits | Per-request and aggregate budgets, cancellation, queue pressure, file descriptor and memory recovery, bounded disk usage |
| Future independent client | Pure timing/scoring and input-state tests with synthetic beatmaps; original rendering and audio-clock test harnesses; deterministic replay round trips; controlled reconnect and offline behavior |
| Cross-client | Real shared-service scenarios for identity, chat, scoring and replay format contracts; actual-client lab smoke runs per compatibility evidence level |

Keep a fast deterministic gate on PRs. Run longer fuzzing, saturation,
native OS smoke tests and actual-client verification on demand before
milestones. Record seeds, configuration, commit and bound the duration.
For performance tests capture baseline throughput, p95/p99 latency,
peak memory, descriptors and recovery time with a controlled load and
explicit budget. Define hardware-specific tolerances from repeated
measurements. Do not record real credentials or personal user data.

Synthetic results validate only the exercised boundaries. Record actual
Stable/Lazer results using PASS, FAIL, BLOCKED or NOT TESTED in the
existing verification report, per ADR-0006. Future independent-client
tests must use original assets and deterministic synthetic inputs.
