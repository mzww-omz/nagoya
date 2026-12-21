"""Unit tests for the native macOS laboratory helpers (no macOS APIs)."""

import json
import struct
import sys
import tempfile
import unittest
from pathlib import Path

MACOS_DIR = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(MACOS_DIR))

import lab  # noqa: E402
import proxy  # noqa: E402


class UpdaterTests(unittest.TestCase):
    def test_retained_updates_from_previous_launch(self):
        lines = [
            f"2026-12-21T{stamp}: Beginning update thread"
            for stamp in ("08:39:16", "08:39:24", "09:10:26")
        ]
        self.assertFalse(lab.updater_loop_since(lines, "2026-12-21T09:09:55Z"))
        self.assertTrue(lab.updater_loop_since(lines, "2026-12-21T08:39:16Z"))


class RedactionTests(unittest.TestCase):
    def test_redacts_query_json_config_and_headers(self):
        raw = (
            'POST /?password=secret123&user=bob osu-token: abcdef Authorization: Bearer xyz\n'
            '{"password":"hunter2","access_token":"tok123","username":"alice"}'
            "\nPassword = 5f4dcc3b5aa765d61d8327deb882cf99\n"
        )
        red = lab.redact_text(raw)
        for secret in ("secret123", "abcdef", "xyz", "hunter2", "tok123", "5f4dcc3b5aa765d61d8327deb882cf99"):
            self.assertNotIn(secret, red)
        self.assertIn("user=bob", red)
        self.assertIn("alice", red)

    def test_sanitize_record_recurses(self):
        rec = {
            "headers": {"osu-token": "abc", "User-Agent": "osu!"},
            "detail": "password=topsecret",
            "items": [{"cho-token": "zzz"}],
        }
        clean = lab.sanitize_record(rec)
        self.assertEqual(clean["headers"]["osu-token"], "<redacted>")
        self.assertEqual(clean["headers"]["User-Agent"], "osu!")
        self.assertNotIn("topsecret", clean["detail"])
        self.assertEqual(clean["items"][0]["cho-token"], "<redacted>")

    def test_benign_text_preserved(self):
        self.assertEqual(lab.redact_text("hello user=bob"), "hello user=bob")
        self.assertEqual(lab.redact_text("a tokenizer"), "a tokenizer")

    def test_stable_web_credential_params_redacted(self):
        raw = "/web/osu-osz2-getscores.php?us=labstable&ha=a065f4bfb521c317d9767eb4e4e16f98&p=digest"
        red = lab.redact_text(raw)
        self.assertNotIn("labstable", red)
        self.assertNotIn("a065f4bfb521c317d9767eb4e4e16f98", red)
        self.assertNotIn("digest", red)
        self.assertIn("us=<redacted>", red)
        self.assertIn("ha=<redacted>", red)
        self.assertIn("p=<redacted>", red)


class WindowClassificationTests(unittest.TestCase):
    def win(self, pid, title, window_id=1):
        return {
            "window_id": window_id, "pid": pid, "owner": "wine", "title": title,
            "layer": 0, "onscreen": True, "x": 0, "y": 0, "width": 800, "height": 600,
        }

    def test_stale_updater_is_never_ready(self):
        state = lab.classify_osu_windows([self.win(42, "osu! updater"), self.win(99, "osu!")], [42])
        self.assertTrue(state["updater_only"])
        self.assertFalse(state["ready"])
        self.assertEqual(state["phase"], "updater")

    def test_loading_and_main_menu(self):
        loading = lab.classify_osu_windows([self.win(42, "osu! (loading)")], [42])
        self.assertTrue(loading["loading_only"])
        self.assertFalse(loading["ready"])
        mixed = lab.classify_osu_windows([self.win(42, "osu!"), self.win(42, "osu! updater")], [42])
        self.assertFalse(mixed["ready"], "lingering updater blocks readiness")
        ready = lab.classify_osu_windows([self.win(42, "osu!")], [42])
        self.assertTrue(ready["ready"])
        self.assertEqual(ready["phase"], "main_menu")
        self.assertEqual(ready["window_ids"]["main_menu"], [1])

    def test_ignores_unmanaged_windows(self):
        state = lab.classify_osu_windows([self.win(7, "osu!"), self.win(42, "osu!")], [42])
        self.assertTrue(state["ready"])
        self.assertEqual(len(state["main_menu"]), 1)

    def test_unsupported_os_modal_blocks_readiness(self):
        state = lab.classify_osu_windows(
            [
                self.win(42, "osu!"),
                self.win(42, "osu! (loading)"),
                self.win(42, "Unsupported operating system", window_id=9),
            ],
            [42],
        )
        self.assertTrue(state["modal_blocking"])
        self.assertFalse(state["ready"])
        self.assertEqual(state["phase"], "modal_blocked")
        self.assertEqual(state["window_ids"]["modal"], [9])
        dismissed = lab.classify_osu_windows([self.win(42, "osu!")], [42])
        self.assertFalse(dismissed["modal_blocking"])
        self.assertTrue(dismissed["ready"])


class ProcessParsingTests(unittest.TestCase):
    def test_exact_prefix_env_and_multiple_instances(self):
        prefix = Path("/tmp/nagoya-lab/prefix")
        ps = (
            f"10 1 S 0.5 1.2 C:\\osu!\\osu!.exe WINEPREFIX={prefix} HOME=/Users/x\n"
            f"11 1 S 0.0 0.1 wineserver WINEPREFIX={prefix}\n"
            "12 1 S 0.0 0.0 C:\\osu!\\osu!.exe WINEPREFIX=/tmp/other/prefix\n"
            "13 1 S 0.0 0.0 services.exe WINEPREFIX=/tmp/nagoya-lab/prefix-evil\n"
        )
        procs = lab.parse_managed_processes(ps, prefix)
        self.assertEqual([p["pid"] for p in procs], [10, 11])
        self.assertEqual(procs[0]["kind"], "osu")
        self.assertEqual(procs[1]["kind"], "wineserver")

    def test_multiple_osu_detected(self):
        prefix = Path("/tmp/nagoya-lab/prefix")
        ps = "".join(
            f"{pid} 1 S 0.0 0.0 C:\\osu!\\osu!.exe WINEPREFIX={prefix}\n" for pid in (10, 11)
        )
        procs = lab.parse_managed_processes(ps, prefix)
        self.assertEqual(sum(1 for p in procs if p["kind"] == "osu"), 2)

    def test_cwd_attribution_for_envless_osu_process(self):
        import tempfile
        with tempfile.TemporaryDirectory() as tmp:
            prefix = Path(tmp) / "prefix"
            osu_dir = prefix / "drive_c" / "osu!"
            osu_dir.mkdir(parents=True)
            ps = (
                "30 1 SN 1.0 0.4 C:\\osu!\\osu!.exe\n"
                "31 1 SN 0.0 0.1 C:\\osu!\\osu!.exe WINEPREFIX=/tmp/other/prefix\n"
            )
            procs = lab.parse_managed_processes(ps, prefix, {30: osu_dir, 31: Path("/tmp/other/prefix/drive_c/osu!")})
            self.assertEqual([p["pid"] for p in procs], [30])
            self.assertEqual(procs[0]["kind"], "osu")


class TraceSummaryTests(unittest.TestCase):
    def test_endpoint_contact_and_packet_summary(self):
        records = [
            {"type": "tls_established", "tls_version": "TLSv1.3"},
            {
                "type": "http_request", "correlation_id": "c1", "host": "c.localhost",
                "path": "/", "bancho_client_packets": [{"id": 4, "name": "PING"}],
            },
            {
                "type": "http_response", "correlation_id": "c1", "host": "c.localhost",
                "status": 200, "bancho_server_packets": [{"id": 8, "name": "PONG"}],
            },
            {"type": "upstream_timeout", "correlation_id": "c2"},
        ]
        summary = lab.summarize_trace(records)
        self.assertTrue(summary["endpoint_contact"])
        self.assertEqual(summary["requests"], 1)
        self.assertEqual(summary["responses"], 1)
        self.assertEqual(summary["client_packets"], {"PING": 1})
        self.assertEqual(summary["server_packets"], {"PONG": 1})
        self.assertEqual(summary["tls_versions"], ["TLSv1.3"])
        self.assertEqual(len(summary["errors"]), 1)
        self.assertEqual(summary["correlation_ids"], ["c1"])

    def test_proxy_error_is_not_endpoint_contact(self):
        summary = lab.summarize_trace([{"type": "upstream_connect_error", "host": "c.localhost"}])
        self.assertFalse(summary["endpoint_contact"])


class ExperimentClassificationTests(unittest.TestCase):
    def base_evidence(self, **overrides):
        evidence = {
            "opener_outcome": "ready",
            "process_observed": True,
            "phases": ["updater", "loading", "main_menu"],
            "main_menu_observed": True,
            "updater_observed": True,
            "updater_loop_detected": False,
            "endpoint_contact": True,
            "proxy_available": True,
            "screenshot": {
                "captured": True, "permission": True,
                "stats": {"nonblack_fraction": 0.7, "std_luma": 0.2, "color_buckets": 30},
            },
            "input": {"attempted": False},
            "duration_required_secs": 20,
            "duration_alive_secs": 20,
            "audio_device_present": True,
        }
        evidence.update(overrides)
        return evidence

    def test_all_core_criteria_pass(self):
        result = lab.classify_experiment(self.base_evidence())
        self.assertEqual(result["overall"], "PASS")
        self.assertEqual(result["criteria"]["launch"]["status"], "PASS")
        self.assertEqual(result["criteria"]["main_menu"]["status"], "PASS")
        self.assertEqual(result["criteria"]["render"]["status"], "PASS")
        self.assertEqual(result["criteria"]["endpoint_contact"]["status"], "PASS")
        self.assertEqual(result["criteria"]["audio"]["status"], "NOT TESTED")

    def test_updater_only_fails(self):
        ev = self.base_evidence(
            phases=["updater"], main_menu_observed=False, endpoint_contact=False,
            duration_alive_secs=0, screenshot={"captured": False, "permission": True},
        )
        result = lab.classify_experiment(ev)
        self.assertEqual(result["criteria"]["updater"]["status"], "FAIL")
        self.assertEqual(result["criteria"]["main_menu"]["status"], "FAIL")
        self.assertEqual(result["overall"], "FAIL")

    def test_update_loop_fails(self):
        result = lab.classify_experiment(self.base_evidence(updater_loop_detected=True))
        self.assertEqual(result["criteria"]["updater"]["status"], "FAIL")
        self.assertEqual(result["overall"], "FAIL")

    def test_render_permission_blocked(self):
        ev = self.base_evidence(screenshot={"captured": False, "permission": False, "error": "permission_denied"})
        result = lab.classify_experiment(ev)
        self.assertEqual(result["criteria"]["render"]["status"], "BLOCKED")
        self.assertEqual(result["overall"], "BLOCKED")

    def test_blank_screenshot_fails_render(self):
        ev = self.base_evidence(screenshot={
            "captured": True, "permission": True,
            "stats": {"nonblack_fraction": 0.0, "std_luma": 0.0, "color_buckets": 1},
        })
        result = lab.classify_experiment(ev)
        self.assertEqual(result["criteria"]["render"]["status"], "FAIL")

    def test_missing_endpoint_contact_fails_when_main_menu_reached(self):
        result = lab.classify_experiment(self.base_evidence(endpoint_contact=False))
        self.assertEqual(result["criteria"]["endpoint_contact"]["status"], "FAIL")
        self.assertEqual(result["overall"], "FAIL")

    def test_proxy_unavailable_blocks_endpoint(self):
        result = lab.classify_experiment(self.base_evidence(proxy_available=False, endpoint_contact=False))
        self.assertEqual(result["criteria"]["endpoint_contact"]["status"], "BLOCKED")
        self.assertEqual(result["overall"], "BLOCKED")

    def test_preflight_failure_is_blocked_not_fail(self):
        ev = self.base_evidence(
            opener_outcome="preflight_failed", opener_detail="runtime missing",
            process_observed=False, phases=[], main_menu_observed=False, updater_observed=False,
            endpoint_contact=False, duration_alive_secs=0,
            screenshot={"captured": False, "permission": True},
        )
        result = lab.classify_experiment(ev)
        self.assertEqual(result["criteria"]["launch"]["status"], "BLOCKED")
        self.assertEqual(result["overall"], "BLOCKED")

    def test_input_blocked_without_accessibility(self):
        ev = self.base_evidence(input={
            "attempted": True, "permission": False, "mouse": None, "keyboard": None,
        })
        result = lab.classify_experiment(ev)
        self.assertEqual(result["criteria"]["mouse_input"]["status"], "BLOCKED")
        self.assertEqual(result["criteria"]["keyboard_input"]["status"], "BLOCKED")
        self.assertEqual(result["overall"], "BLOCKED")

    def test_modal_acknowledged_and_dismissed_passes_diagnostic(self):
        modal = {
            "observed": True, "acknowledged": True, "dismissed": True,
            "readiness_after_dismissal": {"phase": "loading", "ready": False},
        }
        result = lab.classify_experiment(self.base_evidence(modal=modal))
        self.assertEqual(result["criteria"]["modal_handling"]["status"], "PASS")
        self.assertIn("readiness re-evaluated", result["criteria"]["modal_handling"]["detail"])
        self.assertEqual(result["overall"], "PASS")

    def test_modal_blocked_is_distinct_from_crash(self):
        modal = {"observed": True, "acknowledged": False, "dismissed": False}
        blocked = lab.classify_experiment(self.base_evidence(
            opener_outcome="exhausted",
            opener_detail="launch failed after 1 attempt(s): timed out after 5s waiting for main menu (phase=modal_blocked, modal_blocked=true, updater=0, loading=0, main=0)",
            phases=["modal_blocked"], main_menu_observed=False, updater_observed=False,
            process_observed=True, endpoint_contact=False, duration_alive_secs=0,
            screenshot={"captured": False, "permission": True},
            modal=modal,
        ))
        self.assertEqual(blocked["failure_class"], "modal_blocked")
        self.assertEqual(blocked["criteria"]["launch"]["status"], "BLOCKED")
        self.assertEqual(blocked["criteria"]["modal_handling"]["status"], "BLOCKED")
        self.assertEqual(blocked["overall"], "BLOCKED")

        crashed = lab.classify_experiment(self.base_evidence(
            opener_outcome="exhausted",
            opener_detail="launch failed after 2 attempt(s): client exited during startup (exit status: 5)",
            phases=[], main_menu_observed=False, updater_observed=False,
            process_observed=False, endpoint_contact=False, duration_alive_secs=0,
            screenshot={"captured": False, "permission": True},
        ))
        self.assertEqual(crashed["failure_class"], "startup_crashed")
        self.assertEqual(crashed["criteria"]["launch"]["status"], "FAIL")
        self.assertEqual(crashed["overall"], "FAIL")

        stalled = lab.classify_experiment(self.base_evidence(
            opener_outcome="exhausted",
            opener_detail="launch failed after 1 attempt(s): timed out after 5s waiting for main menu (phase=loading, modal_blocked=false, updater=0, loading=1, main=0)",
            phases=["updater", "loading"], main_menu_observed=False, updater_observed=True,
            process_observed=True, endpoint_contact=False, duration_alive_secs=0,
            screenshot={"captured": False, "permission": True},
        ))
        self.assertEqual(stalled["failure_class"], "loading_stalled")
        self.assertEqual(stalled["criteria"]["launch"]["status"], "FAIL")

    def test_modal_acknowledged_but_not_dismissed_fails(self):
        modal = {"observed": True, "acknowledged": True, "dismissed": False}
        result = lab.classify_experiment(self.base_evidence(modal=modal))
        self.assertEqual(result["criteria"]["modal_handling"]["status"], "FAIL")

    def test_login_expected_failure_classification(self):
        ev = self.base_evidence(login={
            "attempted": True, "success": False, "expected_failure": True,
            "login_reply": -1, "detail": "Bancho login rejected (USER_ID=-1)",
        })
        result = lab.classify_experiment(ev)
        self.assertEqual(result["criteria"]["login"]["status"], "PASS")
        self.assertEqual(result["overall"], "PASS")
        ev2 = self.base_evidence(login={
            "attempted": True, "success": True, "expected_failure": True,
            "login_reply": 3, "detail": "unexpected success",
        })
        self.assertEqual(lab.classify_experiment(ev2)["criteria"]["login"]["status"], "FAIL")

    def test_peer_chat_and_restart_criteria(self):
        pass_ev = self.base_evidence(
            peer={"attempted": True, "message_observed": True},
            restart={"requested": True, "recovered": True},
        )
        result = lab.classify_experiment(pass_ev)
        self.assertEqual(result["criteria"]["peer_chat"]["status"], "PASS")
        self.assertEqual(result["criteria"]["restart_recovery"]["status"], "PASS")
        self.assertEqual(result["overall"], "PASS")
        fail_ev = self.base_evidence(
            peer={"attempted": True, "message_observed": False},
            restart={"requested": True, "recovered": False},
        )
        result2 = lab.classify_experiment(fail_ev)
        self.assertEqual(result2["criteria"]["peer_chat"]["status"], "FAIL")
        self.assertEqual(result2["criteria"]["restart_recovery"]["status"], "FAIL")
        self.assertEqual(result2["overall"], "FAIL")

    def test_input_pass_and_fail_evidence(self):
        ev = self.base_evidence(input={
            "attempted": True, "permission": True,
            "mouse": {"accepted": True, "detail": "changed"},
            "keyboard": {"accepted": False, "detail": "no change"},
        })
        result = lab.classify_experiment(ev)
        self.assertEqual(result["criteria"]["mouse_input"]["status"], "PASS")
        self.assertEqual(result["criteria"]["keyboard_input"]["status"], "FAIL")
        self.assertEqual(result["overall"], "FAIL")


class ServerPacketDecodeTests(unittest.TestCase):
    def test_send_message_and_stats_and_presence(self):
        msg = lab.encode_packet(7, lab.encode_public_message("labpeer", "hi there", "#osu", 4))
        stats_payload = (
            struct.pack("<iB", 4, 2)
            + lab.encode_osu_string("peer playing")
            + lab.encode_osu_string("deadbeef")
        )
        stats = lab.encode_packet(11, stats_payload)
        presence = lab.encode_packet(
            83, struct.pack("<i", 4) + lab.encode_osu_string("labpeer")
        )
        logout = lab.encode_packet(12, struct.pack("<i", 3))
        notice = lab.encode_packet(24, lab.encode_osu_string("Welcome to Nagoya."))
        decoded = lab.decode_server_packets(msg + stats + presence + logout + notice)
        self.assertEqual([p["id"] for p in decoded], [7, 11, 83, 12, 24])
        self.assertEqual(decoded[0]["sender"], "labpeer")
        self.assertEqual(decoded[0]["text"], "hi there")
        self.assertEqual(decoded[0]["recipient"], "#osu")
        self.assertEqual(decoded[0]["sender_id"], 4)
        self.assertEqual(decoded[1]["user_id"], 4)
        self.assertEqual(decoded[1]["action"], 2)
        self.assertEqual(decoded[1]["info_text"], "peer playing")
        self.assertEqual(decoded[1]["map_md5"], "deadbeef")
        self.assertEqual(decoded[2]["user_id"], 4)
        self.assertEqual(decoded[2]["username"], "labpeer")
        self.assertEqual(decoded[3]["user_id"], 3)
        self.assertEqual(decoded[4]["text"], "Welcome to Nagoya.")

    def test_truncated_or_malformed_buffer_stops_cleanly(self):
        valid = lab.encode_packet(5, struct.pack("<i", 3))
        decoded = lab.decode_server_packets(valid + b"\x07\x00\x00\x00\x00\x00\x20tail")
        self.assertEqual(len(decoded), 1)
        self.assertEqual(decoded[0]["user_id"], 3)
        self.assertEqual(lab.decode_server_packets(b"\x01\x00\x01\x00\x00\x00\x00"), [])
        self.assertEqual(lab.decode_server_packets(b"\x05\x00\x00\x00\x00\x00\x04\x01\x02"), [])


class GameplayResultTests(unittest.TestCase):
    def test_score_label_and_standalone_score_ocr(self):
        mouse = lab.parse_gameplay_results([
            "Nagoya Lab - Nagoya Lab Gameplay [Clockwork]",
            "Played by labstable on 12/20/2026 5:01:17 PM.",
            "Score 46432378",
            "Results", "Ranking", "Retry", "Online Ranking",
            "Score submission is disabled.",
        ])
        self.assertEqual(mouse["score"], 46432378)
        self.assertTrue(mouse["passed_results_screen"])
        self.assertEqual(mouse["counts"], {})
        # OCR occasionally drops the "Score" label during fade-in.
        keyboard = lab.parse_gameplay_results([
            "Nagoya Lab - Nagoya Lab Gameplay [Clockwork]",
            "Played by labstable on 12/20/2026 5:01:41 PM.",
            "70156507", "Ranking", "Retry", "performance",
        ])
        self.assertEqual(keyboard["score"], 70156507)
        self.assertTrue(keyboard["passed_results_screen"])
        # OCR splits long stylized results digits into groups.
        split = lab.parse_gameplay_results(
            ["Nagoya Lab - Nagoya Lab Gameplay [Clockwork]", "Score 737 12345",
             "Results", "Ranking", "Retry"]
        )
        self.assertEqual(split["score"], 73712345)
        self.assertTrue(split["passed_results_screen"])
        # OCR misreads the stylized "Score" label as "Scorc"; trailing
        # "30057x" must not be treated as the score.
        misread = lab.parse_gameplay_results(
            ["Scorc 00002640", "30057x", "Ox", "Ranking", "Retry"]
        )
        self.assertEqual(misread["score"], 2640)
        self.assertTrue(misread["passed_results_screen"])

    def test_failed_screen_is_not_results_even_with_retry_ocr(self):
        failed = lab.parse_gameplay_results([
            "Press F1 to view replay", "Press F2 to save replay",
            "10000", "00.00%", "Retry", "Back to Menu", "Visual", "Settings",
        ])
        self.assertFalse(failed["passed_results_screen"])

    def test_counts_parsed_when_visible(self):
        parsed = lab.parse_gameplay_results(
            ["Score 1000000", "300 8x", "100 0x", "50 0x", "X 0x", "Ranking"]
        )
        self.assertEqual(parsed["score"], 1000000)
        self.assertEqual(parsed["counts"], {"300": 8, "100": 0, "50": 0, "X": 0})

    def test_skip_intro_is_not_results_and_dates_are_not_score(self):
        intro = lab.parse_gameplay_results([
            "Nagoya Lab - Nagoya Lab Gameplay [Clockwork]", "Skip",
            "12/20/2026 5:01:17 PM",
        ])
        self.assertIsNone(intro["score"])
        self.assertFalse(intro["passed_results_screen"])

    def test_gameplay_classifier_requires_score_for_input_and_results(self):
        base = {
            "import": {"attempted": True, "ok": True, "detail": "imported"},
            "metadata": {"attempted": True, "ok": True, "detail": "fields"},
            "leaderboard": {"attempted": True, "ok": True, "detail": "rows"},
            "rendering": {"attempted": True, "ok": True, "detail": "circle"},
            "mouse": {"attempted": True, "ok": True, "detail": "mode=mouse score=42"},
            "keyboard": {"attempted": True, "ok": True, "detail": "mode=keyboard score=43"},
            "keyboard_results": {"attempted": True, "ok": True, "detail": "results"},
            "completion": {"attempted": True, "ok": True, "detail": "done"},
            "results": {"attempted": True, "ok": True, "detail": "results"},
            "audio": {"device_present": True},
            "score_submission": {"observed_404": True},
        }
        result = lab.classify_gameplay_suite(base)
        self.assertEqual(result["overall"], "PASS")
        self.assertEqual(result["criteria"]["audio_playback"]["status"], "NOT TESTED")
        self.assertEqual(result["criteria"]["score_submission"]["status"], "BLOCKED")
        failing = dict(base)
        failing["keyboard"] = {"attempted": True, "ok": False, "detail": "score=None"}
        self.assertEqual(lab.classify_gameplay_suite(failing)["overall"], "FAIL")

    def test_social_classifier_blocks_unattempted(self):
        result = lab.classify_social_suite({
            "client_public_message": {"attempted": True, "ok": True, "detail": "ok"},
        })
        self.assertEqual(result["overall"], "FAIL")
        self.assertEqual(result["criteria"]["explicit_logout"]["status"], "NOT TESTED")
        all_keys = [
            "client_public_message", "peer_copy_of_public", "client_private_message",
            "peer_copy_of_private", "channel_join_part", "friend_add_remove",
            "friends_list_retrieval", "peer_status_to_client", "client_presence_peer",
            "explicit_logout", "relogin_after_logout", "restart_recovery",
        ]
        passed = lab.classify_social_suite({
            k: {"attempted": True, "ok": True, "detail": "ok"} for k in all_keys
        })
        self.assertEqual(passed["overall"], "PASS")


class NetworkAuditTests(unittest.TestCase):
    def test_distinguishes_lab_bancho_from_external_updater_traffic(self):
        launch = {"devserver": "localhost", "args": ["-devserver", "localhost"], "profile": "nagoya-local"}
        trace = [
            {"type": "http_request", "host": "c.localhost", "path": "/",
             "headers": {"Host": "c.localhost"}, "login_request": {"present": True, "fields": 4}},
            {"type": "http_response", "host": "c.localhost", "status": 200,
             "response_headers": {}, "bancho_server_packets": [{"id": 5, "user_id": 3}]},
            {"type": "route_rejected", "host": "evil.example", "path": "/"},
        ]
        samples = [
            {"remote_tcp": ["42:192.168.1.5:55000->172.66.172.180:443"]},
            {"remote_tcp": ["42:127.0.0.1:55001->127.0.0.1:443"]},
        ]
        audit = lab.build_network_audit(launch, trace, samples, "127.0.0.1 c.localhost osu.localhost", {"c.localhost": ["127.0.0.1"]})
        self.assertEqual(audit["proxy_login_requests"], 1)
        self.assertEqual(audit["proxy_login_replies"], [3])
        self.assertEqual(audit["http_host_headers"], ["c.localhost"])
        self.assertEqual(len(audit["proxy_rejected_hosts"]), 1)
        self.assertTrue(any("172.66.172.180" in e for e in audit["external_client_endpoints"]))
        self.assertTrue(any("127.0.0.1:443" in e for e in audit["loopback_client_endpoints"]))
        self.assertTrue(audit["prefix_hosts_configured"])


class ProxyHelperTests(unittest.TestCase):
    def test_packet_decoding_valid_and_truncated(self):
        packet = b"\x04\x00\x00\x00\x00\x00\x00" + b"\x08\x00\x00\x00\x00\x00\x00"
        decoded, complete = proxy.decode_bancho_packets(packet, "client")
        self.assertTrue(complete)
        self.assertEqual(decoded[0]["id"], 4)
        self.assertEqual(decoded[0]["name"], "PING")
        # A response Pong belongs to the server direction table.
        decoded_srv, complete_srv = proxy.decode_bancho_packets(b"\x08\x00\x00\x00\x00\x00\x00", "server")
        self.assertTrue(complete_srv)
        self.assertEqual(decoded_srv[0]["name"], "PONG")
        # Truncated payload is flagged incomplete, never crashes.
        bad, ok = proxy.decode_bancho_packets(b"\x04\x00\x00\x00\x05\x00\x00\x00", "client")
        self.assertFalse(ok)
        self.assertEqual(bad, [])
        # Non-zero padding is malformed per protocol.
        _, ok2 = proxy.decode_bancho_packets(b"\x04\x00\x01\x00\x00\x00\x00", "client")
        self.assertFalse(ok2)

    def test_login_detection_and_fixture_redaction(self):
        login = b"labstable\n5f4dcc3b5aa765d61d8327deb882cf99\nb20261118.1|0|0|aaaa|\n"
        self.assertTrue(proxy.looks_like_login_body(login))
        fixture = proxy.sanitize_fixture("POST", "c.localhost", "/?token=abc", login, b"resp", {"__status__": 200})
        self.assertTrue(fixture["request_login"]["redacted"])
        dumped = json.dumps(fixture)
        self.assertNotIn("labstable", dumped)
        self.assertNotIn("5f4dcc3b5aa765d61d8327deb882cf99", dumped)
        self.assertNotIn("token=abc", json.dumps(fixture))
        self.assertEqual(fixture["response_hex"], b"resp".hex())

    def test_peer_packet_encoding_and_login_reply_parse(self):
        msg_payload = lab.encode_public_message("labpeer", "hello from peer", "#osu", 0)
        decoded = proxy._decode_message(msg_payload)
        self.assertEqual(decoded["sender"], "labpeer")
        self.assertEqual(decoded["text"], "hello from peer")
        self.assertEqual(decoded["recipient"], "#osu")
        self.assertEqual(decoded["sender_id"], 0)
        packet = lab.encode_packet(63, lab.encode_osu_string("#osu"))
        self.assertEqual(len(packet), 7 + len(lab.encode_osu_string("#osu")))
        reply = lab.encode_packet(75, b"\x13\x00\x00\x00") + lab.encode_packet(5, b"\x03\x00\x00\x00")
        self.assertEqual(lab.parse_login_reply(reply), 3)

    def test_query_redaction_and_header_sanitization(self):
        self.assertEqual(
            proxy.redact_query("/web/osu-getseasonal.php?x=1"), "/web/osu-getseasonal.php?x=1"
        )
        self.assertEqual(
            proxy.redact_query("/web/bancho_connect.php?v=1&u=bob&h=abc&ch=def&retry=0"),
            "/web/bancho_connect.php?v=1&u=<redacted>&h=<redacted>&ch=<redacted>&retry=0",
        )
        self.assertEqual(proxy.redact_query("/x?password=abc&user=bob"), "/x?password=<redacted>&user=bob")
        self.assertEqual(
            proxy.redact_query("/web/osu-osz2-getscores.php?c=md5&f=90011.osu&us=labstable&ha=abc&ha=def&p=pw"),
            "/web/osu-osz2-getscores.php?c=md5&f=90011.osu&us=<redacted>&ha=<redacted>&ha=<redacted>&p=<redacted>",
        )
        self.assertEqual(
            proxy.redact_query("/x?u=bob&h=digest&us=bob&ha=digest&p=digest&ch=hash&c=md5&f=map.osu"),
            "/x?u=<redacted>&h=<redacted>&us=<redacted>&ha=<redacted>&p=<redacted>&ch=<redacted>&c=md5&f=map.osu",
        )
        headers = proxy.sanitize_headers({"osu-token": "secret", "User-Agent": "osu!"})
        self.assertEqual(headers["osu-token"], "<redacted>")
        self.assertEqual(headers["User-Agent"], "osu!")


class ClientVersionTests(unittest.TestCase):
    def test_version_notes_do_not_include_credentials(self):
        with tempfile.TemporaryDirectory() as tmp:
            osu_dir = Path(tmp) / "osu!"
            (osu_dir / "Logs").mkdir(parents=True)
            (osu_dir / "Logs" / "runtime.log").write_text(
                "Runtime Log\nRunning b20261118.1\nosu! version: 20261118\n"
            )
            (osu_dir / "osu!.cfg").write_text("_ReleaseStream = Stable40\n")
            notes = lab.read_client_version(osu_dir)
            self.assertEqual(notes["release_stream"], "Stable40")
            self.assertIn("build_line", notes)


if __name__ == "__main__":
    unittest.main()
