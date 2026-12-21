# Reference manifest

All references are shallow-cloned into the git-ignored `references/`
directory by `references/clone-references.sh`. Exact revisions below were
recorded at clone time; re-cloning later may yield newer `master` heads, so
the SHAs here are the **pinned evidence revisions** for this project.

Evidence tiers used throughout Nagoya docs:

- **Primary**: first-party ppy repositories (the lazer client `ppy/osu`, the
  official web/API implementation `ppy/osu-web`, the official realtime server
  `ppy/osu-server-spectator`).
- **Secondary**: community interoperability implementations (`bancho.py`).
  The osu!stable client and the official Bancho server are closed-source, so
  stable-protocol packet layouts can only be evidenced through secondary
  sources and cross-checked between independent implementations. Such
  behaviors are marked *community-verified*, never *officially verified*.

## Primary references

| Repository | URL | Pinned commit | License | Purpose |
|---|---|---|---|---|
| osu (lazer client) | https://github.com/ppy/osu.git | `88a1332373e7a2896d0495dd98c402cdc48ddbe5` | MIT (ppy Pty Ltd, see `LICENCE`) | Lazer client-server contracts: OAuth flow (`osu.Game/Online/API/OAuth.cs`), endpoint configuration (`osu.Game/Online/EndpointConfiguration.cs`), API request shapes (`osu.Game/Online/API/`), SignalR hub clients (`osu.Game/Online/HubClient.cs`). |
| osu-web | https://github.com/ppy/osu-web.git | `110e9d0f66cfa0ae685b3674d9d152dd7174e754` | AGPL-3.0 (see `LICENCE`) | Official REST API v2 routes, OAuth token endpoint semantics, account/score data model. AGPL source: used as interoperability evidence only; no code copied. |
| osu-server-spectator | https://github.com/ppy/osu-server-spectator.git | `69129ddb2fc035730e394430f2c4e1e6f13c5be6` | MIT (ppy Pty Ltd, see `LICENCE`) | Official realtime contracts: SignalR hubs `/spectator`, `/multiplayer`, `/metadata`, `/referee` (`osu.Server.Spectator/Startup.cs`), score submission pipeline, replay storage. |

## Secondary references

| Repository | URL | Pinned commit | License | Purpose |
|---|---|---|---|---|
| bancho.py | https://github.com/osuAkatsuki/bancho.py.git | `f10c03a3969c1b48a0cf9a423384653633c52fba` | MIT (c) 2021 cmyui | Community evidence for the osu!stable Bancho protocol: packet IDs and directions (`app/packets.py`), packet framing and primitive encodings (`app/packets.py` `BanchoPacketReader`/`write*`), login request/response format and session token header (`app/api/domains/cho.py` `handle_osu_login_request`, `parse_login_data`), status update semantics (`ChangeAction`). Treated as interoperability evidence, not as a translation source. |
| rosu-pp | https://github.com/MaxOhn/rosu-pp.git | `27a67242cad155a2767f5a25a423ca4ec3e3c274` | MIT (c) 2021 MaxOhn | Reference for standard performance point calculation algorithms and their versioning. Pinned as a direct dependency (`rosu-pp = "=4.0.1"`) in `nagoya-performance` since v0.2.0; algorithm version reported as `rosu-pp/4.0.1`. |

## Non-Rust dependency evidence (v0.4.3)

| Dependency | Version | License | Purpose / verification |
|---|---|---|---|
| Bouncy Castle C# (`BouncyCastle.Cryptography` NuGet) | `2.6.2` pinned | MIT | Rijndael-256-CBC engine in `tools/legacy-crypto-provider/`; source tag `release-2.6.2` commit `b4f2f6ad76bcd1f11f365ee50cc7447fbce79077` (Rijndael test vectors from Gladman/NIST-derived set used as published KAT); security assessment in `docs/security.md`, ADR-0013 |
| Bouncy Castle Java (`bcprov-jdk18on`) | `1.87` (evaluation only) | MIT | Independent cross-check for the CBC/PKCS#7 KAT; JAR SHA-256 `12d2d3dd82a9ec15e92ec7c7943ee64f6097c6dc12c07e984f1693b77565b9aa` |
| `lzma-rs` (crates.io) | `=0.3.0` pinned | MIT | Pure-Rust LZMA compatibility for `.osr` replay blocks (5-byte properties + 8-byte size + stream layout); verified with independent Python `lzma` decode |

## Research tooling

| Tool | URL | Purpose |
|---|---|---|
| REA | https://github.com/morluto/rea | Primary binary evidence acquisition tool for Phase II (managed PE/CLI static inspection without loading/executing targets). Provider `rea-dotnet-static` v1 / `rea-analysis-view` v1; evidence indexed in `docs/research/client/binary-evidence-index.md`. |

## Additional documentation

| Resource | URL | Purpose |
|---|---|---|
| Official full-stack testing guide | https://github.com/ppy/osu/wiki/Testing-web-server-full-stack-with-osu! | Authorized local development configuration for client compatibility testing. |
| osu!lazer API documentation | https://osu.ppy.sh/docs/index.html | Official REST API v2 reference. |

## Usage rules

1. Reference repositories are evidence, not dependencies. Nagoya code is
   written independently; no reference code is mechanically translated.
2. Every documented protocol behavior cites repository, commit, file and
   symbol (see `docs/protocol/`).
3. Behaviors evidenced only by secondary sources are labeled
   *community-verified* in `docs/compatibility.md`.
4. No copyrighted beatmaps, music, skins or branding are redistributed.
5. Reference licenses are respected; osu-web is AGPL-3.0 and is never linked
   into or copied into Nagoya.
