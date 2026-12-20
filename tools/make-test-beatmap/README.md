# make-test-beatmap

Generates an **original synthetic test beatmap** as a Nagoya local
content set (the `NAGOYA_BEATMAPS_DIR` layout served by
`nagoya-beatmaps`' `LocalDirectoryProvider`).

```sh
python3 tools/make-test-beatmap/make-test-beatmap.py /path/to/beatmaps
# → /path/to/beatmaps/9001/{set.json, 90011.osu, audio.wav}
```

All content is produced by the script itself — a synthesized sine-wave
audio track and a circles-only osu! map — so no third-party or
proprietary game assets are used or redistributed. Circles-only maps
keep lazer judgement statistics free of slider-tick keys, which keeps
Nagoya's server-side accuracy recomputation cross-checkable (scores
can be competitive; see `docs/adr/0007-score-lifecycle-and-ranking-partitions.md`).

Options: `--set-id`, `--diff-id`, `--objects`, `--interval-ms`,
`--start-ms` (first object timestamp, default 3000), `--pattern`
`zigzag|center` (center stacks every circle at 256,192 for deterministic
input verification), `--countdown` (`0` disables the in-game countdown),
`--bpm`, `--title`, `--artist`, `--creator`, `--version`, `--status`.

The client laboratory's gameplay set is generated deterministically as
`9101`/`91011` with `--objects 8 --interval-ms 2000 --start-ms 8000
--pattern center --countdown 0 --bpm 120 --title "Nagoya Lab Gameplay"
--version Clockwork --creator-user-id 3 --status ranked`.

Run the server against the generated content:

```sh
NAGOYA_BEATMAP_PROVIDER=local NAGOYA_BEATMAPS_DIR=/path/to/beatmaps \
  ./target/release/nagoya run
```

The client-lab uses this tool for actual-client verification; see
`tools/client-lab/README.md` and
`docs/verification/actual-client-report.md`.
