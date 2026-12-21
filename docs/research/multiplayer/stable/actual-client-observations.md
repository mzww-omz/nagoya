# Stable actual-client observations

**BLOCKED before the main menu.** On 2026-12-21 the existing macOS lab reported PostgreSQL, Nagoya HTTP, the loopback TLS proxy, the opener manifest and GUI helper available. Accessibility and screen recording were granted. The Stable40 experiment was requested with login enabled:

```sh
python3 tools/client-lab/macos/lab.py experiment --name stable-multi-baseline --login --duration-secs 15 --launch-timeout-secs 45 --attempts 1
```

The local experiment ID was `20261221-090955-stable-multi-baseline`. All eight records in its `logs/samples.jsonl` had `ready=false`. The opener reported exit status 5 during startup and classified the launch as `startup_crashed`. The main menu was never reached. No lobby input was issued. The manifest, result and process samples remain in the ignored lab experiment directory.

All multiplayer and spectator interactions in this research are **NOT TESTED with Stable**. There is no verified client-authored multiplayer trace from this run. Startup failure supplies no evidence about the server's handling of these packets. Independently, the [compatibility matrix](../../../compatibility.md) records the Stable multiplayer registry as investigated and its handlers as unimplemented.
