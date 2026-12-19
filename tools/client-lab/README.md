# Client interoperability laboratory (v0.3.1)

Isolated environment for verifying Nagoya against **actual** osu!
clients. Everything downloaded or generated here lives under
`work/` (git-ignored): client binaries, Wine prefixes, credentials,
logs, screenshots. Nothing in `work/` is committed.

- `scripts/` — reproducible lab scripts (tracked).
- `work/` — runtime artifacts (NOT tracked).

See `docs/verification/actual-client-report.md` for results and
`docs/manual-verification.md` for the manual procedures.

Security rules for this lab:
- Test accounts only; never production osu! credentials. Account
  credentials are provided via environment variables
  (`LAB_STABLE_PASSWORD`, `LAB_LAZER_PASSWORD`, `LAB_PG_PASSWORD`)
  and are never stored in tracked files.
- No global DNS/hosts/system security modifications; any redirection
  is contained to the lab (network namespace or per-prefix config).
- No certificate-verification bypasses; no official-domain
  impersonation outside the isolated lab namespace.
- Client binaries come only from authorized sources (ppy.sh,
  Microsoft, Ubuntu archives).

For launching the actual stable client safely, prefer
`tools/osu-stable-opener` (Rust, workspace member) over the raw
`stable-*.sh` scripts: it adds preflight checks, exact-name stale
process cleanup, config backup/recovery, updater monitoring and
structured launch logging.
