# Reference repositories

This directory holds **read-only reference sources** used to verify protocol
behavior. They are **never committed** to the Nagoya repository (see the root
`.gitignore`) and must remain independent checkouts.

Re-create them with:

```sh
./clone-references.sh
```

The pinned revisions, licenses and purposes of each repository are recorded in
[`../docs/references.md`](../docs/references.md). Protocol documentation in
`../docs/protocol/` cites these repositories by URL, commit SHA, file path and
symbol so that every implemented behavior can be traced back to evidence.

Licenses of the reference repositories apply to those repositories only;
Nagoya does not redistribute their code, and no copyrighted game assets
(beatmaps, music, skins, branding) may be copied from them into Nagoya.
