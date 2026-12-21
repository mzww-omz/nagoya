# Stable actual-client observations

On 2026-12-21 UTC, Stable40 reached the empty lobby and sent a creation request to local Nagoya. Admission failed to progress. No occupied room was available for subsequent testing.

## Launch diagnosis

| Experiment | Attempt sequence |
|---|---|
| 20261221-083646-v050-stable-social | Exit 5, main menu on second attempt |
| 20261221-083907-v050-stable-gameplay | Exit 5, main menu on second attempt |
| 20261221-090955-stable-multi-baseline | Exit 5, only attempt allowed, eight samples without readiness |
| 20261221-091436-multi-retry | First attempt reached menu. Automated username entry failed. A second perform_login on the settled form received a positive USER_ID. |
| 20261221-091744-multi-cold | Exit 5 at 09:17:54, menu on attempt two at 09:18:09, automated login succeeded |

The opener's launch.rs records the Wine child exit status from try_wait. Each failed first attempt above has an unhandled TargetInvocationException wrapping System.AccessViolationException in its corresponding wine.stderr.log. The status alone supplies no Windows error mapping. The underlying memory fault remains unidentified. No matching native macOS crash report or blocking startup dialog was found for the baseline. The same failure already occurred in both successful verification runs.

The earlier suites allowed five attempts at 120 seconds each. The baseline allowed one at 45 seconds. The two recovery runs retained 45 seconds and allowed three attempts. The first kept the client running for manual observation. The second used automatic teardown. Before recovery the lab prefix, profiles, state and manifest were cloned into the ignored backups directory. The harness stops managed clients and restarts Nagoya before experiments.

The first four opener manifest sections matched. Launch records show Whisky 4.8.11, Wine 11.19, nagoya-local and localhost. The opener sets the client directory as working directory and supplies the isolated WINEPREFIX and WINEDEBUG. Historical inherited environments were not captured. The macOS lab and opener source trees matched verify/v0.5.0 before this investigation.

The baseline updater loop flag included entries from 08:39:16 and 08:39:24 in update_success.log plus 09:10:26 in update.log. Only the latter belongs to this run. No updater window was observed. The lab now counts starts from the current experiment onward.

## Authenticated Stable trace

The retained retry client was driven after the experiment's automatic sampling interval. Evidence comes from the local proxy's network-trace.jsonl and the experiment's mp screenshot/OCR directory. The table preserves HTTP batches with decimal packet IDs and selected payload lengths. Times are UTC on the date above.

| Time | Client → server | Server → client | Observation |
|---|---|---|---|
| 09:16:56 | 4, 0 | 8, 11 | Activity transition |
| 09:16:56 | 4, 30 (0 bytes), 63 (8 bytes) | 8 | PASS for lobby navigation. Zero rooms shown. Channel join still pending. |
| 09:17:07 | 31 (140 bytes), 4 | 8 | FAIL for creation. Default eight-player form entered creation wait. |
| 09:17:28 | 4, 29 (0 bytes) | 8 | Returned to menu after cancelling the form and leaving the lobby. |
| 09:17:28 | 0, 4 | 11, 8 | Activity transition |

No 36, 37 or 26 appeared between submission and departure. An empty lobby alone cannot validate listing. The reference predicts 36 then 26 on successful creation. Packet lengths establish neither individual match fields nor the reason for any client-side timeout.

## Independent synthetic probe

At 09:17:36 a separate authenticated labpeer sent 30, 32 with room ID 7 and empty password, 4, 29 and logout 2 as separate requests. All returned HTTP 200. Only ping produced a frame (8). The absent-room case lacked the reference's 37. This probe is synthetic.

At 3e28950 the Stable gateway in crates/nagoya-bancho-gateway/src/handler.rs ignores Unsupported and Unknown packets. There is no room admission handler. The next prerequisite is a stateful lab server supporting creation, listing and admission with recipient-specific snapshots. Populated listing, actual client join, readiness, host actions, rounds, spectator behavior and room recovery remain NOT TESTED. Cold login covers fresh sessions only.
