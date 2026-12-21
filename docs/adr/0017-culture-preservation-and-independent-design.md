# ADR-0017: Culture preservation and independent client design

Status: accepted (research-phase decision; binding on client implementation).

## Context

Nagoya interoperates with community-created osu!stable skin packages,
beatmaps, replays and sounds while building an independent open-source
client. Two failure modes must be avoided:

1. breaking existing community content by changing legacy format semantics,
   file naming, fallback behavior or version-gated presentation; and
2. copying a proprietary client's code, screen layouts, default skin,
   audio/graphics assets or distinctive visual identity, which would
   violate the project's open-source and independence principles.

The Phase II skinning/interaction research also established an evidence
hierarchy: readable reverse-engineered binary metadata is the source of
truth for closed-client facts where available; runtime behavior on a
Wine/macOS host can differ from the Windows target and is host-specific;
open-source lazer behavior is REFERENCE, not proof of stable behavior; and
unreadable behavior remains UNKNOWN rather than assumed.

## Decision

1. **Three-category compatibility policy.** Every client behavior
   affecting legacy content is classified as:
   - **Preserve** — publicly supported compatibility contracts required
     for existing community-created content to function as intended
     (package import, `skin.ini` vocabulary/defaults/version gates,
     conventional filenames, SD/HD `@2x`, animation frame discovery and
     timing classes, sample extension order/banks, transparency
     suppression, ruleset element families, mania keycount configuration).
   - **Adapt** — compatibility requirements translated into Nagoya's
     independent architecture (explicit compatibility profiles,
     host-independent case namespace, provider chain, coordinate
     transforms, safe decode limits, generation-based switching,
     structured diagnostics).
   - **Innovate** — independent Nagoya design that improves usability,
     performance, accessibility, maintainability or platform integration
     without damaging content compatibility (original default skin,
     motion system, interaction feedback, perceptual performance budgets,
     independent screen layouts, diagnostics/telemetry).

2. **No proprietary assets or copied implementation.** Nagoya never
   bundles, traces, extracts or redistributes proprietary default skins,
   graphics, sounds, executable resources, decompiled source or copied
   implementation code. The default skin and all diagnostic fixtures are
   independently generated from mathematical/geometric recipes with
   recorded provenance. Legacy packages are imported only at the user's
   direction.

3. **Independent screen integration.** Compatibility assets are mapped
   into Nagoya-original layouts and interaction models. Screen layouts,
   anchors, motion choreography, menu structure and visual identity are
   not reconstructed from another client; only functional resource
   contracts (filenames, formats, fallback, timing semantics) are
   preserved.

4. **Evidence and source-of-truth discipline.**
   - Readable reverse-engineered binary metadata (BINARY-INSPECTED via
     REA or equivalent lawful inspection) is the source of truth for
     stable facts where available.
   - RUNTIME-OBSERVED results record host, client build, fixture hash and
     procedure; Wine/macOS observations are never generalized to the
     Windows target.
   - REFERENCE (lazer) behavior establishes lazer behavior only.
   - DOCUMENTED (public wiki) is format vocabulary, not primary evidence
     about the closed binary.
   - Conflicts are recorded explicitly and retained until resolved;
     unreadable behavior stays UNKNOWN. No assumption may close an OPEN
     item.
   - Lawful inspection must not circumvent access controls, anti-cheat,
     DRM, authentication, integrity checks or protection mechanisms;
     no deobfuscation/decryption/patching.

5. **Explicit profiles, never silent blending.** Compatibility profiles
   (`strict`, `legacy-public`, `lazer-reference`, `stable-compat`) are
   selectable and named in test reports. A profile difference is
   documented and fixture-tested, not hidden in shared code.

6. **Architecture boundaries preserved.** Domain/format logic stays in
   `nagoya-client-skin` and related foundation crates independent of UI,
   transport and renderer; gameplay hit detection never depends on skin
   scaling; render/audio consume resolved handles; the binary owns
   wiring (ADR-0015). Motion/interaction/perceptual-performance systems
   are original Nagoya layers that cannot alter legacy skin element
   timing contracts.

7. **Honest verification.** Every compatibility claim carries an evidence
   level; actual-client results are classified PASS/FAIL/BLOCKED/NOT
   TESTED. Missing test capability is documented with a reproducible
   procedure rather than invented.

## Consequences

- Existing community skin packages have a precise, testable compatibility
  contract (`skinning.md` §16, `skin-resource-catalog.md`,
  `skin-compatibility.md`, screen matrices) while Nagoya's UI, motion,
  default assets and interaction design remain original.
- Binary evidence is indexed with tool/provider versions, artifact
  identity, evidence IDs, coverage and limitations
  (`binary-evidence-index.md`); raw binaries/decompiler output stay
  git-ignored.
- Runtime verification distinguishes host-specific Wine observations from
  Windows-target contracts; unresolved items remain visible in the
  behavioral-test matrix.
- Implementation priorities follow the gap analysis and roadmap; no
  compatibility feature may be claimed without fixtures and applicable
  actual-client evidence.
