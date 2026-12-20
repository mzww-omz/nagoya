#!/usr/bin/env python3
"""Native macOS laboratory orchestrator for actual osu!stable verification.

Unified commands:
  install-helper                 compile the native GUI probe
  up / down / status             manage PostgreSQL, Nagoya, TLS proxy
  experiment                     run one observable isolated experiment
  qualify                        repeat cold-launch experiments and summarize

Artifacts live under the git-ignored laboratory root (default
`tools/client-lab/work/macos`). Passwords are generated into a local
0600 secrets file and are redacted from every log, trace and summary.
"""

from __future__ import annotations

import argparse
import hashlib
import http.client
import json
import os
import re
import shutil
import signal
import socket
import ssl
import struct
import subprocess
import sys
import threading
import time
import urllib.request
import uuid
from pathlib import Path

MACOS_DIR = Path(__file__).resolve().parent
LAB_DIR = MACOS_DIR.parent
REPO_ROOT = LAB_DIR.parent.parent
DEFAULT_ROOT = LAB_DIR / "work" / "macos"
OPENER_NAME = "osu-stable-opener-macos"
PROXY_CONTAINER = "nagoya-macos-lab-proxy"
PROXY_IMAGE = "python:3.13-alpine"
PG_PORT = 55433
GO_HTTP_PORT = 8080

CLIENT_PACKETS = {
    0: "CHANGE_ACTION", 1: "SEND_PUBLIC_MESSAGE", 2: "LOGOUT",
    3: "REQUEST_STATUS_UPDATE", 4: "PING", 16: "START_SPECTATING",
    17: "STOP_SPECTATING", 18: "SPECTATE_FRAMES", 25: "SEND_PRIVATE_MESSAGE",
    63: "CHANNEL_JOIN", 68: "BEATMAP_INFO_REQUEST", 73: "FRIEND_ADD",
    74: "FRIEND_REMOVE", 78: "CHANNEL_PART", 79: "RECEIVE_UPDATES",
    82: "SET_AWAY_MESSAGE", 84: "IRC_ONLY", 85: "USER_STATS_REQUEST",
    97: "USER_PRESENCE_REQUEST", 98: "USER_PRESENCE_REQUEST_ALL",
    99: "TOGGLE_BLOCK_NON_FRIEND_DMS",
}
SERVER_PACKETS = {
    5: "USER_ID", 7: "SEND_MESSAGE", 8: "PONG", 11: "USER_STATS",
    12: "USER_LOGOUT", 19: "VERSION_UPDATE", 24: "NOTIFICATION",
    64: "CHANNEL_JOIN_SUCCESS", 65: "CHANNEL_INFO", 67: "CHANNEL_AUTO_JOIN",
    71: "PRIVILEGES", 72: "FRIENDS_LIST", 75: "PROTOCOL_VERSION",
    76: "MAIN_MENU_ICON", 83: "USER_PRESENCE", 86: "RESTART",
    89: "CHANNEL_INFO_END", 92: "SILENCE_END", 100: "USER_DM_BLOCKED",
    101: "TARGET_SILENCED",
}


def utc_now() -> str:
    return time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime())


def timestamp_slug() -> str:
    return time.strftime("%Y%m%d-%H%M%S", time.gmtime())


def safe_slug(text: str) -> str:
    slug = re.sub(r"[^A-Za-z0-9_.-]+", "-", text.strip()).strip("-")
    return slug[:60] or "experiment"


def root_from_env(explicit: str | None) -> Path:
    if explicit:
        return Path(explicit).expanduser().resolve()
    env = os.environ.get("NAGOYA_MACOS_LAB_ROOT")
    if env:
        return Path(env).expanduser().resolve()
    return DEFAULT_ROOT.resolve()


def opener_binary() -> Path:
    return REPO_ROOT / "target" / "release" / OPENER_NAME


def ensure_opener(root: Path) -> Path:
    binary = opener_binary()
    if not binary.is_file():
        subprocess.run(
            ["cargo", "build", "-p", OPENER_NAME, "--release"],
            cwd=REPO_ROOT,
            check=True,
        )
    return binary


def run_opener(root: Path, *args: str, timeout: float = 900) -> subprocess.CompletedProcess:
    binary = ensure_opener(root)
    return subprocess.run(
        [str(binary), "--root", str(root), *args],
        cwd=REPO_ROOT,
        capture_output=True,
        text=True,
        timeout=timeout,
    )


def git_info() -> dict:
    commit = ""
    dirty = False
    try:
        commit = subprocess.run(
            ["git", "rev-parse", "HEAD"], cwd=REPO_ROOT, capture_output=True, text=True, check=True
        ).stdout.strip()
        dirty = bool(
            subprocess.run(
                ["git", "status", "--porcelain"], cwd=REPO_ROOT, capture_output=True, text=True, check=True
            ).stdout.strip()
        )
    except Exception:
        pass
    return {"commit": commit, "dirty": dirty}


def sha256_file(path: Path) -> str:
    h = hashlib.sha256()
    with open(path, "rb") as f:
        for chunk in iter(lambda: f.read(1024 * 1024), b""):
            h.update(chunk)
    return h.hexdigest()


# ---------------------------------------------------------------------------
# Redaction


_HOST_KEYS = (
    "authorization",
    "set-cookie",
    "cookie",
    "osu-token",
    "cho-token",
)
_KV_KEYS = (
    "authorization",
    "access_token",
    "refresh_token",
    "osu-token",
    "cho-token",
    "password",
    "passwd",
    "secret",
    "credential",
    "token",
    "session",
)
_KEY_ALT = "|".join(re.escape(k) for k in sorted(_KV_KEYS, key=len, reverse=True))
_LINE_KEYS_RE = re.compile(
    r"(?im)(?<![A-Za-z0-9_-])(authorization|set-cookie|osu-token|cho-token|cookie)(\s*[:=]\s*)([^\r\n]+)"
)
_HEADER_RE = re.compile(
    r"(?im)^(\s*(?:" + "|".join(re.escape(k) for k in _HOST_KEYS) + r")\s*[:=]\s*)(.+)$"
)
_QUERY_RE = re.compile(r"(?i)([?&](?:" + _KEY_ALT + r")=)([^&\s]+)")
_JSON_RE = re.compile(r'(?i)("(?:' + _KEY_ALT + r')"\s*:\s*")((?:\\.|[^"\\])*)(")')
_KV_RE = re.compile(
    r"(?i)(\b(?:" + _KEY_ALT + r")\s*[:=]\s*)([^\s,;&\"')]+)"
)


def redact_text(text: str) -> str:
    """Conservatively redact credentials and tokens from log text."""
    out = _LINE_KEYS_RE.sub(lambda m: m.group(1) + m.group(2) + "<redacted>", text)
    out = _HEADER_RE.sub(lambda m: m.group(1) + "<redacted>", out)
    out = _QUERY_RE.sub(lambda m: m.group(1) + "<redacted>", out)
    out = _JSON_RE.sub(lambda m: m.group(1) + "<redacted>" + m.group(3), out)
    out = _KV_RE.sub(lambda m: m.group(1) + "<redacted>", out)
    return out


def sanitize_record(obj):
    if isinstance(obj, dict):
        clean = {}
        for k, v in obj.items():
            if k.lower() in {
                "osu-token", "cho-token", "authorization", "cookie", "set-cookie",
                "password", "passwd", "token", "access_token", "refresh_token", "secret",
            }:
                clean[k] = "<redacted>"
            else:
                clean[k] = sanitize_record(v)
        return clean
    if isinstance(obj, list):
        return [sanitize_record(v) for v in obj]
    if isinstance(obj, str):
        return redact_text(obj)
    return obj


# ---------------------------------------------------------------------------
# Pure classification helpers (unit-tested)


def classify_osu_windows(windows: list[dict], managed_pids: list[int]) -> dict:
    """Classify windows belonging to managed Wine processes.

    A stale updater window or the "Unsupported operating system" modal
    is never treated as a successful launch.
    """
    managed = set(managed_pids)
    state = {
        "updater": [],
        "loading": [],
        "main_menu": [],
        "modal": [],
        "other": [],
        "window_ids": {},
    }
    for w in windows:
        if int(w.get("pid", 0)) not in managed:
            continue
        title = str(w.get("title", ""))
        t = title.strip().lower()
        if not t:
            continue
        if "unsupported operating system" in t:
            state["modal"].append(title)
            state["window_ids"].setdefault("modal", []).append(w.get("window_id"))
        elif "updater" in t:
            state["updater"].append(title)
        elif "(loading)" in t or t.startswith("osu! loading"):
            state["loading"].append(title)
        elif t == "osu!":
            state["main_menu"].append(title)
            state["window_ids"].setdefault("main_menu", []).append(w.get("window_id"))
        else:
            state["other"].append(title)
    state["modal_blocking"] = bool(state["modal"])
    state["ready"] = (
        bool(state["main_menu"])
        and not state["updater"]
        and not state["loading"]
        and not state["modal"]
    )
    state["updater_only"] = bool(state["updater"]) and not state["main_menu"]
    state["loading_only"] = not state["main_menu"] and bool(state["loading"] or state["updater"])
    if state["modal_blocking"]:
        state["phase"] = "modal_blocked"
    elif state["ready"]:
        state["phase"] = "main_menu"
    elif state["updater_only"]:
        state["phase"] = "updater"
    elif state["loading"]:
        state["phase"] = "loading"
    elif state["main_menu"]:
        state["phase"] = "main_menu_with_stale_windows"
    elif state["updater"] or state["loading"]:
        state["phase"] = "unknown"
    else:
        state["phase"] = "starting"
    return state


def summarize_trace(records: list[dict]) -> dict:
    summary = {
        "records": len(records),
        "requests": 0,
        "responses": 0,
        "hosts": {},
        "statuses": {},
        "endpoint_contact": False,
        "client_packets": {},
        "server_packets": {},
        "tls_versions": [],
        "errors": [],
        "correlation_ids": [],
    }
    cids = []
    for r in records:
        rtype = r.get("type")
        if rtype == "http_request":
            summary["requests"] += 1
            host = r.get("host", "")
            summary["hosts"][host] = summary["hosts"].get(host, 0) + 1
            if r.get("correlation_id"):
                cids.append(r["correlation_id"])
            for p in r.get("bancho_client_packets", []) or []:
                name = p.get("name", str(p.get("id")))
                summary["client_packets"][name] = summary["client_packets"].get(name, 0) + 1
        elif rtype == "http_response":
            summary["responses"] += 1
            status = str(r.get("status"))
            summary["statuses"][status] = summary["statuses"].get(status, 0) + 1
            if r.get("host") in {"c.localhost", "osu.localhost"}:
                summary["endpoint_contact"] = True
            if r.get("correlation_id"):
                cids.append(r["correlation_id"])
            for p in r.get("bancho_server_packets", []) or []:
                name = p.get("name", str(p.get("id")))
                summary["server_packets"][name] = summary["server_packets"].get(name, 0) + 1
        elif rtype in {"tls_established"}:
            v = r.get("tls_version")
            if v and v not in summary["tls_versions"]:
                summary["tls_versions"].append(v)
        elif rtype in {
            "tls_error", "upstream_timeout", "upstream_error", "upstream_connect_error",
            "connection_error", "client_request_error", "route_rejected", "websocket_upstream_error",
        }:
            summary["errors"].append({k: r.get(k) for k in ("type", "error", "status", "host") if k in r})
    summary["correlation_ids"] = sorted(set(cids))
    return summary


def encode_uleb128(value: int) -> bytes:
    out = bytearray()
    while True:
        byte = value & 0x7F
        value >>= 7
        if value:
            out.append(byte | 0x80)
        else:
            out.append(byte)
            return bytes(out)


def encode_osu_string(text: str) -> bytes:
    data = text.encode("utf-8")
    if not data:
        return b"\x00"
    return b"\x0b" + encode_uleb128(len(data)) + data


def encode_packet(packet_id: int, payload: bytes = b"") -> bytes:
    return struct.pack("<HBI", packet_id, 0, len(payload)) + payload


def encode_public_message(sender: str, text: str, recipient: str, sender_id: int = 0) -> bytes:
    return (
        encode_osu_string(sender)
        + encode_osu_string(text)
        + encode_osu_string(recipient)
        + struct.pack("<i", sender_id)
    )


def parse_login_reply(body: bytes) -> int | None:
    import struct

    i = 0
    while i + 7 <= len(body):
        pid, pad, length = struct.unpack_from("<HBI", body, i)
        if pad != 0 or i + 7 + length > len(body):
            return None
        if pid == 5 and length >= 4:
            return struct.unpack_from("<i", body, i + 7)[0]
        i += 7 + length
    return None


def stable_peer_http(
    ctx: ssl.SSLContext, body: bytes, token: str | None = None
) -> tuple[int, dict, bytes]:
    conn = http.client.HTTPSConnection("c.localhost", 443, context=ctx, timeout=10)
    headers = {
        "User-Agent": "osu!",
        "osu-version": "b20261118.1",
    }
    if token:
        headers["osu-token"] = token
    try:
        conn.request("POST", "/", body=body, headers=headers)
        resp = conn.getresponse()
        data = resp.read()
        resp_headers = {k.lower(): v for k, v in resp.getheaders()}
        return resp.status, resp_headers, data
    finally:
        conn.close()


def peer_stable_login(lab: Lab, username: str, password: str) -> dict:
    """Log in a second real-protocol peer session to Nagoya via the lab
    TLS proxy (used to exercise presence/chat delivery to the actual
    client). Returns non-sensitive session evidence and a client object
    used to send packets."""
    import struct

    ctx = ssl.create_default_context(cafile=str(lab.certs / "lab-ca.crt"))
    md5 = hashlib.md5(password.encode()).hexdigest()
    login_body = (
        f"{username}\n{md5}\nb20261118.1|0|0|"
        "00000000000000000000000000000000:00:00:00:00:00:|0\n"
    ).encode()
    status, headers, data = stable_peer_http(ctx, login_body)
    token = headers.get("cho-token")
    user_id = parse_login_reply(data)
    return {
        "status": status,
        "token": token,
        "user_id": user_id,
        "ctx": ctx,
    }


def peer_send_message(lab: Lab, peer: dict, channel: str, text: str) -> dict:
    token = peer.get("token")
    if not token or not peer.get("user_id") or peer["user_id"] < 0:
        return {"ok": False, "detail": "peer login failed"}
    ctx = peer["ctx"]
    join_status, _, _ = stable_peer_http(
        ctx, encode_packet(63, encode_osu_string(channel)), token=token
    )
    time.sleep(0.2)
    msg = encode_public_message("labpeer", text, channel)
    send_status, _, _ = stable_peer_http(ctx, encode_packet(1, msg), token=token)
    return {"ok": send_status == 200, "join_status": join_status, "send_status": send_status}


def peer_logout(lab: Lab, peer: dict) -> dict:
    token = peer.get("token")
    if not token:
        return {"ok": False, "detail": "no peer token"}
    import struct

    try:
        status, _, _ = stable_peer_http(
            peer["ctx"], encode_packet(2, struct.pack("<i", 0)), token=token
        )
        return {"ok": status == 200, "status": status}
    except Exception as exc:
        return {"ok": False, "detail": redact_text(str(exc))}


def classify_experiment(evidence: dict) -> dict:
    """Turn collected evidence into PASS/FAIL/BLOCKED/NOT TESTED.

    Pure function; never promotes a stale updater or missing endpoint
    contact to success.
    """
    outcome = evidence.get("opener_outcome", "unknown")
    launched = outcome in {"ready", "detached"}
    process_observed = bool(evidence.get("process_observed"))
    phases = evidence.get("phases", [])
    main_menu = bool(evidence.get("main_menu_observed")) or "main_menu" in phases
    updater = bool(evidence.get("updater_observed")) or "updater" in phases
    updater_loop = bool(evidence.get("updater_loop_detected"))
    endpoint_contact = bool(evidence.get("endpoint_contact"))
    proxy_available = bool(evidence.get("proxy_available", True))
    screenshot = evidence.get("screenshot") or {}
    input_evidence = evidence.get("input") or {}
    duration_required = float(evidence.get("duration_required_secs", 0))
    duration_alive = float(evidence.get("duration_alive_secs", 0))
    audio_present = evidence.get("audio_device_present")

    result: dict[str, dict] = {}
    notes: list[str] = []

    detail_lower = str(evidence.get("opener_detail", "")).lower()
    modal_ev_info = evidence.get("modal") or {}
    if outcome == "preflight_failed":
        failure_class = "preflight_failed"
    elif main_menu:
        failure_class = "none"
    elif (
        "modal_blocked=true" in detail_lower
        or "phase=modal_blocked" in detail_lower
        or (bool(modal_ev_info.get("observed")) and modal_ev_info.get("dismissed") is False)
    ):
        failure_class = "modal_blocked"
    elif "client exited" in detail_lower:
        failure_class = "startup_crashed"
    elif "timed out" in detail_lower:
        if "phase=loading" in detail_lower or "loading=1" in detail_lower:
            failure_class = "loading_stalled"
        elif "phase=updater" in detail_lower or "updater=1" in detail_lower:
            failure_class = "updater_stalled"
        else:
            failure_class = "startup_stalled"
    elif updater_loop or (updater and not main_menu):
        failure_class = "updater_stalled"
    elif launched and process_observed:
        failure_class = "none"
    else:
        failure_class = "startup_stalled"

    if outcome == "preflight_failed":
        result["launch"] = {"status": "BLOCKED", "detail": evidence.get("opener_detail", "preflight failed")}
    elif failure_class == "modal_blocked":
        result["launch"] = {
            "status": "BLOCKED",
            "detail": "blocked by client `Unsupported operating system` modal dialog (not a crash)",
        }
    elif launched and process_observed:
        result["launch"] = {"status": "PASS", "detail": f"launcher outcome={outcome}"}
    else:
        result["launch"] = {
            "status": "FAIL",
            "detail": evidence.get("opener_detail", f"outcome={outcome}, process_observed={process_observed}"),
        }

    if updater_loop:
        result["updater"] = {"status": "FAIL", "detail": "re-update loop detected"}
    elif updater and not main_menu:
        result["updater"] = {"status": "FAIL", "detail": "updater window observed without reaching main menu"}
    elif updater and main_menu:
        result["updater"] = {"status": "PASS", "detail": "updater resolved and main menu reached"}
    elif main_menu:
        result["updater"] = {"status": "PASS", "detail": "no updater activity needed (main menu reached)"}
    elif result["launch"]["status"] == "BLOCKED":
        result["updater"] = {"status": "BLOCKED", "detail": "not evaluated before launch"}
    else:
        result["updater"] = {"status": "NOT TESTED", "detail": "main menu not reached"}

    if main_menu:
        result["main_menu"] = {"status": "PASS", "detail": "main window title `osu!` observed"}
    elif result["launch"]["status"] == "BLOCKED":
        result["main_menu"] = {"status": "BLOCKED", "detail": "launch preflight blocked"}
    else:
        result["main_menu"] = {"status": "FAIL", "detail": f"phases observed: {phases}"}

    if not main_menu:
        result["render"] = {"status": "NOT TESTED", "detail": "main menu not reached"}
    elif not screenshot.get("permission", True):
        result["render"] = {"status": "BLOCKED", "detail": "Screen Recording permission unavailable"}
    elif not screenshot.get("captured"):
        result["render"] = {"status": "BLOCKED" if screenshot.get("error") else "NOT TESTED",
                            "detail": screenshot.get("error", "no screenshot captured")}
    else:
        stats = screenshot.get("stats") or {}
        nonblack = float(stats.get("nonblack_fraction", 0))
        std = float(stats.get("std_luma", 0))
        buckets = int(stats.get("color_buckets", 0))
        if nonblack >= 0.05 and std >= 0.01 and buckets >= 4:
            result["render"] = {
                "status": "PASS",
                "detail": f"nonblack={nonblack:.2f} std_luma={std:.3f} color_buckets={buckets}",
            }
        else:
            result["render"] = {
                "status": "FAIL",
                "detail": f"screenshot appears blank/black: nonblack={nonblack:.2f} std_luma={std:.3f} buckets={buckets}",
            }

    for key, label in (("mouse", "mouse_input"), ("keyboard", "keyboard_input")):
        item = input_evidence.get(key)
        if not input_evidence.get("attempted"):
            result[label] = {"status": "NOT TESTED", "detail": "input verification not requested"}
        elif not input_evidence.get("permission", True) or not item:
            result[label] = {"status": "BLOCKED", "detail": "Accessibility permission or input evidence unavailable"}
        elif item.get("accepted") is True:
            result[label] = {"status": "PASS", "detail": item.get("detail", "input accepted")}
        elif item.get("accepted") is False:
            result[label] = {"status": "FAIL", "detail": item.get("detail", "input not accepted")}
        else:
            result[label] = {"status": "NOT TESTED", "detail": item.get("detail", "injected; acceptance unverified")}

    if audio_present is False:
        result["audio"] = {"status": "BLOCKED", "detail": "no audio output device detected"}
    else:
        result["audio"] = {
            "status": "NOT TESTED",
            "detail": "automated audible verification unavailable; output device present; manual check required",
        }
        notes.append("audio requires a manual listening check; device/init evidence recorded")

    if not main_menu:
        result["operational_duration"] = {"status": "NOT TESTED", "detail": "main menu not reached"}
    elif duration_alive >= duration_required:
        result["operational_duration"] = {
            "status": "PASS",
            "detail": f"remained operational {duration_alive:.0f}s >= {duration_required:.0f}s",
        }
    else:
        result["operational_duration"] = {
            "status": "FAIL",
            "detail": f"stayed operational {duration_alive:.0f}s < required {duration_required:.0f}s",
        }

    if not proxy_available:
        result["endpoint_contact"] = {"status": "BLOCKED", "detail": "lab TLS proxy unavailable"}
    elif endpoint_contact:
        result["endpoint_contact"] = {"status": "PASS", "detail": "Nagoya received requests through lab TLS proxy"}
    elif main_menu:
        result["endpoint_contact"] = {"status": "FAIL", "detail": "main menu reached but no upstream exchange observed"}
    else:
        result["endpoint_contact"] = {"status": "NOT TESTED", "detail": "main menu not reached"}

    login_evidence = evidence.get("login") or {}
    if login_evidence.get("expected_failure"):
        if login_evidence.get("login_reply") is not None and login_evidence.get("login_reply") < 0 and not login_evidence.get("success"):
            result["login"] = {
                "status": "PASS",
                "detail": "wrong-password login rejected as expected (USER_ID="
                f"{login_evidence.get('login_reply')}; "
                f"{login_evidence.get('detail', '')})",
            }
        else:
            result["login"] = {
                "status": "FAIL",
                "detail": "expected login rejection was not observed: "
                + str(login_evidence.get("detail", "")),
            }
    elif not login_evidence.get("attempted"):
        result["login"] = {"status": "NOT TESTED", "detail": "login not requested"}
    elif login_evidence.get("success"):
        result["login"] = {
            "status": "PASS",
            "detail": login_evidence.get("detail", "Bancho login reply positive"),
        }
    else:
        result["login"] = {
            "status": "FAIL",
            "detail": login_evidence.get("detail", "login attempt did not succeed"),
        }

    modal_ev = evidence.get("modal") or {}
    modal_observed = bool(modal_ev.get("observed"))
    modal_acknowledged = bool(modal_ev.get("acknowledged"))
    modal_dismissed = bool(modal_ev.get("dismissed"))
    if not modal_observed:
        result["modal_handling"] = {
            "status": "NOT TESTED",
            "detail": "no `Unsupported operating system` warning modal observed",
        }
    elif modal_acknowledged and modal_dismissed:
        readiness = modal_ev.get("readiness_after_dismissal") or {}
        result["modal_handling"] = {
            "status": "PASS",
            "detail": (
                "warning modal detected, acknowledged via normal GUI click on OK, dismissed; "
                f"readiness re-evaluated: phase={readiness.get('phase')}, ready={readiness.get('ready')}"
            ),
        }
    elif not modal_acknowledged:
        result["modal_handling"] = {
            "status": "BLOCKED",
            "detail": "warning modal detected but GUI acknowledgement was not possible (Accessibility/permission or click failure)",
        }
    else:
        result["modal_handling"] = {
            "status": "FAIL",
            "detail": "warning modal acknowledged but did not dismiss",
        }

    peer_ev = evidence.get("peer")
    if not peer_ev or not peer_ev.get("attempted"):
        result["peer_chat"] = {"status": "NOT TESTED", "detail": "peer chat not requested"}
    elif peer_ev.get("message_observed"):
        result["peer_chat"] = {
            "status": "PASS",
            "detail": "actual client polling received SEND_MESSAGE from peer over Bancho",
        }
    else:
        result["peer_chat"] = {
            "status": "FAIL",
            "detail": peer_ev.get("detail", "peer message not observed in client trace"),
        }

    restart_ev = evidence.get("restart")
    if not restart_ev or not restart_ev.get("requested"):
        result["restart_recovery"] = {"status": "NOT TESTED", "detail": "server restart not requested"}
    elif restart_ev.get("recovered"):
        result["restart_recovery"] = {
            "status": "PASS",
            "detail": restart_ev.get("detail", "client remained alive and Bancho traffic resumed after server restart"),
        }
    else:
        result["restart_recovery"] = {
            "status": "FAIL",
            "detail": restart_ev.get("detail", "client did not recover Bancho traffic after server restart"),
        }

    statuses = [v["status"] for v in result.values()]
    core = ["launch", "main_menu", "render", "operational_duration", "endpoint_contact"]
    if "FAIL" in statuses:
        overall = "FAIL"
    elif "BLOCKED" in statuses:
        overall = "BLOCKED"
    elif all(result[k]["status"] == "PASS" for k in core):
        if all(v["status"] in {"PASS", "NOT TESTED"} for v in result.values()):
            overall = "PASS"
        else:
            overall = "FAIL"
    elif result["launch"]["status"] == "BLOCKED":
        overall = "BLOCKED"
    else:
        overall = "NOT TESTED"
    return {
        "overall": overall,
        "failure_class": failure_class,
        "criteria": result,
        "notes": notes,
    }


# ---------------------------------------------------------------------------
# Process and window sampling


def parse_managed_processes(ps_output: str, prefix: Path, cwds: dict[int, Path] | None = None) -> list[dict]:
    marker = f"WINEPREFIX={prefix}"
    cwds = cwds or {}
    prefix_norm = prefix.resolve() if prefix.exists() else prefix
    out = []
    for line in ps_output.splitlines():
        parts = line.split()
        if len(parts) < 5:
            continue
        try:
            pid = int(parts[0])
            ppid = int(parts[1])
            cpu = float(parts[3])
            mem = float(parts[4])
        except ValueError:
            continue
        rest = " ".join(parts[5:])
        tokens = rest.split()
        lower = rest.lower()
        env_owned = marker in tokens
        cwd = cwds.get(pid)
        cwd_owned = bool(
            cwd
            and ("osu!" in lower or "winedbg" in lower)
            and (cwd.resolve() if cwd.exists() else cwd).is_relative_to(prefix_norm)
        )
        if not env_owned and not cwd_owned:
            continue
        if "osu!.exe" in lower:
            kind = "osu"
        elif "wineserver" in lower:
            kind = "wineserver"
        elif "winedbg" in lower:
            kind = "winedbg"
        elif any(s in lower for s in ("services.exe", "svchost.exe", "winedevice.exe", "plugplay.exe", "rpcss.exe", "explorer.exe", "conhost.exe")):
            kind = "wine-service"
        else:
            kind = "wine"
        out.append({"pid": pid, "ppid": ppid, "state": parts[2], "cpu_percent": cpu,
                    "mem_percent": mem, "kind": kind})
    out.sort(key=lambda p: p["pid"])
    return out


def process_cwd_lsof(pid: int) -> Path | None:
    try:
        out = subprocess.run(
            ["lsof", "-a", "-p", str(pid), "-d", "cwd", "-Fn"],
            capture_output=True, text=True, timeout=5,
        )
    except Exception:
        return None
    if out.returncode != 0:
        return None
    for line in out.stdout.splitlines():
        if line.startswith("n") and len(line) > 1:
            return Path(line[1:])
    return None


def snapshot_processes(prefix: Path) -> list[dict]:
    try:
        out = subprocess.run(
            ["ps", "eww", "-axo", "pid=,ppid=,stat=,%cpu=,%mem=,command="],
            capture_output=True,
            text=True,
            timeout=10,
        ).stdout
    except Exception:
        out = ""
    cwds: dict[int, Path] = {}
    marker = f"WINEPREFIX={prefix}"
    for line in out.splitlines():
        parts = line.split()
        if len(parts) < 6 or marker in line.split():
            continue
        rest = " ".join(parts[5:]).lower()
        if "osu!" in rest or "winedbg" in rest:
            try:
                pid = int(parts[0])
            except ValueError:
                continue
            cwd = process_cwd_lsof(pid)
            if cwd:
                cwds[pid] = cwd
    return parse_managed_processes(out, prefix, cwds)


def collect_remote_tcp(osu_pids: list[int]) -> list[str]:
    """Observe (do not intercept) remote TCP endpoints of the client."""
    endpoints: list[str] = []
    for pid in osu_pids:
        try:
            out = subprocess.run(
                ["lsof", "-nP", "-a", "-p", str(pid), "-iTCP"],
                capture_output=True, text=True, timeout=5,
            ).stdout
        except Exception:
            continue
        for line in out.splitlines():
            if "->" not in line:
                continue
            parts = line.split()
            for token in parts:
                if "->" in token:
                    endpoints.append(f"{pid}:{token}")
    return sorted(set(endpoints))


def resolve_lab_hosts(hosts: list[str]) -> dict:
    result = {}
    for host in hosts:
        try:
            infos = socket.getaddrinfo(host, 443, type=socket.SOCK_STREAM)
            result[host] = sorted({info[4][0] for info in infos})
        except OSError as exc:
            result[host] = {"error": str(exc)}
    return result


def build_network_audit(
    launch_args: dict,
    trace_records: list[dict],
    samples: list[dict],
    prefix_hosts: str | None,
    dns: dict,
) -> dict:
    """Summarize launch args, DNS, destinations, routing and Host headers.

    Separates lab-proxy Bancho traffic (Host c.localhost / osu.localhost)
    from un-intercepted external sockets (typically official updater or
    asset checks).
    """
    hosts = {}
    host_headers = []
    login_requests = 0
    login_replies = []
    bancho_requests = 0
    bancho_responses = 0
    rejected = []
    for rec in trace_records:
        rtype = rec.get("type")
        if rtype == "http_request":
            h = rec.get("host", "")
            hosts[h] = hosts.get(h, 0) + 1
            for k, v in (rec.get("headers") or {}).items():
                if k.lower() == "host" and v not in host_headers:
                    host_headers.append(v)
            if h == "c.localhost" and rec.get("path") in ("/", "/?") and rec.get("login_request"):
                login_requests += 1
            if h in {"c.localhost", "osu.localhost"}:
                bancho_requests += 1
        elif rtype == "http_response":
            if rec.get("host") in {"c.localhost", "osu.localhost"}:
                bancho_responses += 1
            for k, v in (rec.get("response_headers") or {}).items():
                if k.lower() == "host" and v not in host_headers:
                    host_headers.append(v)
            if rec.get("host") == "c.localhost":
                for pkt in rec.get("bancho_server_packets", []) or []:
                    if pkt.get("id") == 5 and "user_id" in pkt:
                        login_replies.append(pkt.get("user_id"))
        elif rtype == "route_rejected":
            rejected.append({"host": rec.get("host"), "path": rec.get("path")})
    external = set()
    loopback = set()
    for sample in samples:
        for endpoint in sample.get("remote_tcp", []) or []:
            token = endpoint.split(":", 1)[1] if ":" in endpoint else endpoint
            remote = token.split("->", 1)[1] if "->" in token else token
            ip = remote.rsplit(":", 1)[0].strip("[]")
            if ip in {"127.0.0.1", "::1"}:
                loopback.add(endpoint)
            else:
                external.add(endpoint)
    return {
        "launch_arguments": {
            "devserver": launch_args.get("devserver"),
            "args": launch_args.get("args"),
            "profile": launch_args.get("profile"),
            "wine": launch_args.get("wine"),
            "wine_version": launch_args.get("wine_version"),
        },
        "dns": dns,
        "prefix_hosts_configured": bool(prefix_hosts and "127.0.0.1" in prefix_hosts and "c.localhost" in prefix_hosts),
        "proxy_routed_hosts": hosts,
        "http_host_headers": host_headers,
        "proxy_bancho_requests": bancho_requests,
        "proxy_bancho_responses": bancho_responses,
        "proxy_login_requests": login_requests,
        "proxy_login_replies": login_replies,
        "proxy_rejected_hosts": rejected,
        "external_client_endpoints": sorted(external),
        "loopback_client_endpoints": sorted(loopback),
        "interpretation": {
            "lab_bancho_traffic": "HTTP requests observed by the lab TLS proxy with Host c.localhost/osu.localhost",
            "official_updater_or_asset_traffic": "un-intercepted remote TCP sockets of the client (typically official update/asset checks; never intercepted by the lab proxy)",
            "bancho_login": "POST c.localhost / with login body and USER_ID packet in response",
        },
    }


def gui_probe_bin(root: Path) -> Path:
    return root / "tools" / "gui_probe"


def install_helper(root: Path) -> Path:
    root.mkdir(parents=True, exist_ok=True)
    bin_path = gui_probe_bin(root)
    bin_path.parent.mkdir(parents=True, exist_ok=True)
    source = MACOS_DIR / "gui_probe.swift"
    subprocess.run(["swiftc", "-O", "-o", str(bin_path), str(source)], check=True)
    return bin_path


def call_gui_probe(root: Path, *args: str, timeout: float = 30, stdin_text: str | None = None) -> tuple[int, str, str]:
    binary = gui_probe_bin(root)
    if not binary.is_file():
        install_helper(root)
    proc = subprocess.run(
        [str(binary), *args], capture_output=True, text=True, timeout=timeout,
        input=stdin_text,
    )
    return proc.returncode, proc.stdout, proc.stderr


def observe_gui(root: Path) -> dict:
    rc, out, err = call_gui_probe(root, "observe")
    if rc != 0:
        return {"error": err.strip() or f"gui_probe exited {rc}", "windows": []}
    try:
        data = json.loads(out)
    except json.JSONDecodeError as exc:
        return {"error": f"invalid gui_probe output: {exc}", "windows": []}
    if not isinstance(data, dict):
        return {"error": "invalid gui_probe output", "windows": []}
    data.setdefault("windows", [])
    return data


def find_osu_window(gui: dict, osu_pids: list[int]) -> dict | None:
    windows = [
        w for w in gui.get("windows", [])
        if int(w.get("pid", 0)) in osu_pids
        and w.get("onscreen") and w.get("width", 0) > 50 and w.get("height", 0) > 50
    ]
    if not windows:
        return None
    windows.sort(key=lambda w: w.get("width", 0) * w.get("height", 0), reverse=True)
    return windows[0]


def capture_screenshot(root: Path, path: Path, pid: int, window_id: int | None = None) -> dict:
    path.parent.mkdir(parents=True, exist_ok=True)
    if window_id is not None:
        rc, out, err = call_gui_probe(root, "screenshot", str(path), "--window-id", str(window_id))
    else:
        rc, out, err = call_gui_probe(root, "screenshot", str(path), "--pid", str(pid))
    if rc == 3:
        return {"captured": False, "permission": False, "error": err.strip()}
    if rc != 0 or not path.is_file():
        return {"captured": False, "permission": True, "error": err.strip() or f"exit {rc}"}
    result = {"captured": True, "permission": True, "path": str(path)}
    rc2, out2, err2 = call_gui_probe(root, "image-stats", str(path))
    if rc2 == 0:
        try:
            result["stats"] = json.loads(out2)
        except json.JSONDecodeError:
            pass
    return result


def ocr_image(root: Path, path: Path) -> dict:
    rc, out, err = call_gui_probe(root, "ocr", str(path), timeout=60)
    if rc != 0:
        return {"error": err.strip() or f"ocr exited {rc}", "texts": []}
    try:
        return json.loads(out)
    except json.JSONDecodeError:
        return {"error": "invalid ocr output", "texts": []}


# ---------------------------------------------------------------------------
# Service orchestration


class Lab:
    def __init__(self, root: Path):
        self.root = root
        self.lab_dir = root / "lab"
        self.prefix = root / "prefix"
        self.osu_dir = self.prefix / "drive_c" / "osu!"
        self.certs = root / "certs"
        self.logs = root / "logs"
        self.tools = root / "tools"
        self.proxy_trace = self.logs / "network-trace.jsonl"
        self.fixture_dir = root / "fixtures"
        self.proxy_log = self.logs / "proxy-container.log"

    def ensure_dirs(self) -> None:
        for d in [self.root, self.lab_dir, self.logs, self.fixture_dir, self.lab_dir / "postgres",
                  self.lab_dir / "beatmaps", self.lab_dir / "secrets"]:
            d.mkdir(parents=True, exist_ok=True)

    # -- secrets / config ------------------------------------------------
    def secrets(self) -> dict:
        path = self.lab_dir / "secrets.json"
        if path.is_file():
            return json.loads(path.read_text())
        data = {
            "labstable": os.environ.get("LAB_STABLE_PASSWORD") or uuid.uuid4().hex + "Aa1!",
            "labpeer": os.environ.get("LAB_STABLE_PEER_PASSWORD") or uuid.uuid4().hex + "Bb2!",
            "lablazer": os.environ.get("LAB_LAZER_PASSWORD") or uuid.uuid4().hex + "Cc3!",
        }
        path.write_text(json.dumps(data))
        os.chmod(path, 0o600)
        return data

    def database_url(self) -> str:
        return f"postgres://postgres@127.0.0.1:{PG_PORT}/nagoya_lab"

    # -- port helpers ----------------------------------------------------
    @staticmethod
    def port_open(host: str, port: int, timeout: float = 0.4) -> bool:
        try:
            with socket.create_connection((host, port), timeout=timeout):
                return True
        except OSError:
            return False

    def wait_port(self, host: str, port: int, timeout: float = 30) -> bool:
        deadline = time.monotonic() + timeout
        while time.monotonic() < deadline:
            if self.port_open(host, port):
                return True
            time.sleep(0.2)
        return False

    def pid_alive(self, pid: int) -> bool:
        try:
            os.kill(pid, 0)
            return True
        except OSError:
            return False

    # -- postgres --------------------------------------------------------
    def postgres_running(self) -> bool:
        pg_ctl = shutil.which("pg_ctl")
        data = self.lab_dir / "postgres" / "data"
        if not pg_ctl or not (data / "PG_VERSION").is_file():
            return False
        return subprocess.run([pg_ctl, "status", "-D", str(data)], capture_output=True).returncode == 0

    def start_postgres(self) -> None:
        if self.postgres_running():
            return
        pg_ctl = shutil.which("pg_ctl")
        initdb = shutil.which("initdb")
        createdb = shutil.which("createdb")
        psql = shutil.which("psql")
        if not all([pg_ctl, initdb, createdb, psql]):
            raise RuntimeError("PostgreSQL client tools not found (brew install postgresql)")
        if self.port_open("127.0.0.1", PG_PORT):
            raise RuntimeError(f"port {PG_PORT} already in use by another process")
        pg_dir = self.lab_dir / "postgres"
        data = pg_dir / "data"
        run = pg_dir / "run"
        run.mkdir(parents=True, exist_ok=True)
        if not (data / "PG_VERSION").is_file():
            subprocess.run(
                [initdb, "-D", str(data), "-U", "postgres", "--auth=trust", "--encoding=UTF8"],
                check=True,
                capture_output=True,
                text=True,
            )
        log = pg_dir / "postgres.log"
        subprocess.run(
            [pg_ctl, "-D", str(data), "-l", str(log), "-o", f"-p {PG_PORT} -h 127.0.0.1 -k {run}", "-w", "start"],
            check=True,
            capture_output=True,
            text=True,
        )
        exists = subprocess.run(
            [psql, "-h", "127.0.0.1", "-p", str(PG_PORT), "-U", "postgres", "-tAc",
             "SELECT 1 FROM pg_database WHERE datname='nagoya_lab'"],
            capture_output=True, text=True,
        ).stdout.strip()
        if exists != "1":
            subprocess.run(
                [createdb, "-h", "127.0.0.1", "-p", str(PG_PORT), "-U", "postgres", "nagoya_lab"],
                check=True, capture_output=True, text=True,
            )
            exists = "created"

    def stop_postgres(self) -> None:
        pg_ctl = shutil.which("pg_ctl")
        data = self.lab_dir / "postgres" / "data"
        if pg_ctl and (data / "PG_VERSION").is_file() and self.postgres_running():
            subprocess.run([pg_ctl, "-D", str(data), "-m", "fast", "-w", "stop"], capture_output=True)

    # -- Nagoya server ---------------------------------------------------
    def nagoya_pid_file(self) -> Path:
        return self.lab_dir / "nagoya.pid"

    def nagoya_pid(self) -> int | None:
        path = self.nagoya_pid_file()
        if not path.is_file():
            return None
        try:
            pid = int(path.read_text().strip())
        except ValueError:
            return None
        return pid if self.pid_alive(pid) else None

    def build_nagoya(self) -> Path:
        binary = REPO_ROOT / "target" / "release" / "nagoya"
        if not binary.is_file():
            subprocess.run(["cargo", "build", "-p", "nagoya-server", "--release"], cwd=REPO_ROOT, check=True)
        return binary

    def start_nagoya(self) -> None:
        if self.nagoya_pid():
            return
        if self.port_open("127.0.0.1", GO_HTTP_PORT):
            raise RuntimeError(f"port {GO_HTTP_PORT} already in use by a non-managed process")
        binary = self.build_nagoya()
        beatmaps = self.lab_dir / "beatmaps"
        if not (beatmaps / "9001" / "set.json").is_file():
            subprocess.run(
                [sys.executable, str(REPO_ROOT / "tools" / "make-test-beatmap" / "make-test-beatmap.py"), str(beatmaps)],
                check=True,
                capture_output=True,
                text=True,
            )
        oauth = self.lab_dir / "oauth-clients.json"
        oauth.write_text(json.dumps({"clients": [{"client_id": "5", "confidential": False, "grants": ["password", "refresh_token"]}]}))
        env = os.environ.copy()
        env.update({
            "NAGOYA_BIND": f"127.0.0.1:{GO_HTTP_PORT}",
            "NAGOYA_DATABASE_URL": self.database_url(),
            "NAGOYA_OAUTH_CLIENTS_FILE": str(oauth),
            "NAGOYA_BEATMAP_PROVIDER": "local",
            "NAGOYA_BEATMAPS_DIR": str(beatmaps),
            "NAGOYA_NOTIFICATIONS_WS_URL": "wss://osu.localhost/api/v2/notifications/ws",
            "NAGOYA_LOG": "info",
        })
        log = self.logs / "nagoya.log"
        with open(log, "ab") as out:
            out.write(f"\n=== {utc_now()} starting Nagoya ===\n".encode())
            out.flush()
            proc = subprocess.Popen(
                [str(binary), "run"], cwd=REPO_ROOT, env=env, stdin=subprocess.DEVNULL,
                stdout=out, stderr=subprocess.STDOUT, start_new_session=True,
            )
        self.nagoya_pid_file().write_text(str(proc.pid))
        if not self.wait_port("127.0.0.1", GO_HTTP_PORT, timeout=30):
            raise RuntimeError(f"Nagoya did not start; see {log}")
        self.ensure_accounts(binary, env)

    def stop_nagoya(self) -> None:
        pid = self.nagoya_pid()
        if pid:
            try:
                os.kill(pid, signal.SIGTERM)
                deadline = time.monotonic() + 8
                while time.monotonic() < deadline and self.pid_alive(pid):
                    time.sleep(0.2)
                if self.pid_alive(pid):
                    os.kill(pid, signal.SIGKILL)
            except OSError:
                pass
        try:
            self.nagoya_pid_file().unlink()
        except FileNotFoundError:
            pass

    def ensure_accounts(self, binary: Path, env: dict) -> None:
        secrets = self.secrets()
        specs = [
            ("labstable", "stable", secrets["labstable"]),
            ("labpeer", "stable", secrets["labpeer"]),
            ("lablazer", "lazer", secrets["lablazer"]),
        ]
        account_env = env.copy()
        for username, kind, password in specs:
            account_env["NAGOYA_CREDENTIAL"] = (
                hashlib.md5(password.encode()).hexdigest() if kind == "stable" else password
            )
            cmd = [str(binary), "create-user", "--username", username]
            if kind == "lazer":
                cmd += ["--kind", "raw-password"]
            proc = subprocess.run(
                cmd, cwd=REPO_ROOT, env=account_env, capture_output=True, text=True
            )
            combined = (proc.stdout + proc.stderr).lower()
            if proc.returncode != 0 and "exists" not in combined and "duplicate" not in combined:
                raise RuntimeError(f"failed to provision test account {username}: {redact_text(proc.stderr.strip())}")

    # -- TLS proxy via Docker/OrbStack -----------------------------------
    def proxy_running(self) -> bool:
        if not shutil.which("docker"):
            return False
        proc = subprocess.run(
            ["docker", "inspect", "-f", "{{.State.Running}}", PROXY_CONTAINER],
            capture_output=True, text=True,
        )
        return proc.returncode == 0 and proc.stdout.strip() == "true"

    def start_proxy(self) -> None:
        if not shutil.which("docker"):
            raise RuntimeError("docker CLI unavailable; cannot publish loopback :443 for the lab TLS proxy")
        if not (self.certs / "lab-server.crt").is_file() or not (self.certs / "lab-server.key").is_file():
            raise RuntimeError("lab certificates missing; run osu-stable-opener-macos setup/repair first")
        if self.proxy_running() and self.port_open("127.0.0.1", 443):
            return
        subprocess.run(["docker", "rm", "-f", PROXY_CONTAINER], capture_output=True)
        if self.port_open("127.0.0.1", 443):
            raise RuntimeError("port 443 is already in use by a non-lab process")
        self.logs.mkdir(parents=True, exist_ok=True)
        cmd = [
            "docker", "run", "-d", "--name", PROXY_CONTAINER,
            "--label", "nagoya-lab=macos-stable",
            "--user", f"{os.getuid()}:{os.getgid()}",
            "-p", "127.0.0.1:443:8443",
            "-p", "[::1]:443:8443",
            "-v", f"{MACOS_DIR / 'proxy.py'}:/lab/proxy.py:ro",
            "-v", f"{self.certs}:/certs:ro",
            "-v", f"{self.logs}:/logs",
            "-v", f"{self.fixture_dir}:/fixtures",
            PROXY_IMAGE,
            "python3", "/lab/proxy.py",
            "--cert", "/certs/lab-server.crt",
            "--key", "/certs/lab-server.key",
            "--listen-host", "0.0.0.0",
            "--listen-port", "8443",
            "--upstream-host", "host.docker.internal",
            "--upstream-port", str(GO_HTTP_PORT),
            "--trace", "/logs/network-trace.jsonl",
            "--fixtures", "/fixtures",
        ]
        proc = subprocess.run(cmd, capture_output=True, text=True)
        if proc.returncode != 0:
            raise RuntimeError(f"failed to start TLS proxy container: {redact_text(proc.stderr.strip())}")
        if not self.wait_port("127.0.0.1", 443, timeout=30):
            logs = subprocess.run(["docker", "logs", "--tail", "30", PROXY_CONTAINER], capture_output=True, text=True)
            raise RuntimeError(f"TLS proxy did not listen on 443: {redact_text((logs.stderr or logs.stdout).strip())}")
        self.verify_tls_proxy()

    def verify_tls_proxy(self) -> None:
        ca = self.certs / "lab-ca.crt"
        ctx = ssl.create_default_context(cafile=str(ca))
        last_err = None
        for _ in range(20):
            try:
                with socket.create_connection(("127.0.0.1", 443), timeout=5) as raw:
                    with ctx.wrap_socket(raw, server_hostname="c.localhost") as tls:
                        assert tls.version()
                return
            except Exception as exc:
                last_err = exc
                time.sleep(0.3)
        raise RuntimeError(f"TLS proxy certificate verification failed: {last_err}")

    def stop_proxy(self) -> None:
        if shutil.which("docker"):
            subprocess.run(["docker", "rm", "-f", PROXY_CONTAINER], capture_output=True)

    # -- overall lab up/down/status --------------------------------------
    def up(self) -> None:
        self.ensure_dirs()
        if not (self.root / "manifest.json").is_file():
            raise RuntimeError(
                f"laboratory runtime not set up at {self.root}; run osu-stable-opener-macos setup first"
            )
        install_helper(self.root)
        self.start_postgres()
        self.start_nagoya()
        self.start_proxy()
        repair = run_opener(self.root, "repair", timeout=120)
        if repair.returncode != 0:
            raise RuntimeError(f"opener repair failed: {repair.stderr.strip()}")

    def down(self, stop_client: bool = True) -> None:
        if stop_client and (self.root / "manifest.json").is_file():
            run_opener(self.root, "stop", timeout=60)
        self.stop_nagoya()
        self.stop_proxy()
        self.stop_postgres()

    def status(self) -> dict:
        return {
            "root": str(self.root),
            "postgres": self.postgres_running() and self.port_open("127.0.0.1", PG_PORT),
            "nagoya_pid": self.nagoya_pid(),
            "nagoya_http": self.port_open("127.0.0.1", GO_HTTP_PORT),
            "tls_proxy_443": self.port_open("127.0.0.1", 443),
            "proxy_container_running": self.proxy_running(),
            "opener_manifest": (self.root / "manifest.json").is_file(),
            "gui_helper": gui_probe_bin(self.root).is_file(),
            "trace_bytes": self.proxy_trace.stat().st_size if self.proxy_trace.is_file() else 0,
        }


# ---------------------------------------------------------------------------
# Experiment execution


def read_client_version(osu_dir: Path) -> dict:
    """Best-effort client version from logs/cfg without exposing secrets."""
    notes = {}
    for log_name in ("runtime.log", "network.log", "update_success.log"):
        path = osu_dir / "Logs" / log_name
        if path.is_file():
            text = path.read_text(errors="replace")
            m = re.search(r"osu! version[:\s]+([^\r\n]+)", text, re.IGNORECASE)
            if m:
                notes.setdefault("osu_version", m.group(1).strip()[:120])
            for line in text.splitlines():
                if "Running b" in line or "running b" in line:
                    notes.setdefault("build_line", line.strip()[:160])
                    break
    cfg = osu_dir / "osu!.cfg"
    if cfg.is_file():
        for line in cfg.read_text(errors="replace").splitlines():
            if line.startswith("_ReleaseStream"):
                notes["release_stream"] = line.split("=", 1)[1].strip()
    return notes


class Observer(threading.Thread):
    def __init__(self, lab: Lab, experiment_dir: Path, stop_event: threading.Event):
        super().__init__(daemon=True)
        self.lab = lab
        self.experiment_dir = experiment_dir
        self.stop_event = stop_event
        self.samples_path = experiment_dir / "logs" / "samples.jsonl"
        self.screenshots_dir = experiment_dir / "screenshots"
        self.screenshots_dir.mkdir(parents=True, exist_ok=True)
        self.modals_dir = experiment_dir / "modals"
        self.modals_dir.mkdir(parents=True, exist_ok=True)
        self.modals: list[dict] = []
        self.modal_attempts: dict[tuple[int, int], int] = {}
        self.modals_log = experiment_dir / "logs" / "modals.jsonl"
        self.phases_seen: list[str] = []
        self.phase_windows: dict[str, str] = {}
        self.screenshots: list[dict] = []
        self.gui_errors: list[str] = []
        self.ocr_records: list[dict] = []
        self.max_osu_processes = 0
        self.managed_pids_seen: set[int] = set()
        self.phase_index = 0

    def sample(self) -> dict:
        procs = snapshot_processes(self.lab.prefix)
        osu_pids = [p["pid"] for p in procs if p["kind"] == "osu"]
        gui = observe_gui(self.lab.root)
        if gui.get("error"):
            self.gui_errors.append(gui["error"])
        windows = gui.get("windows", [])
        state = classify_osu_windows(windows, [p["pid"] for p in procs])
        record = {
            "ts": utc_now(),
            "processes": procs,
            "osu_pids": osu_pids,
            "windows": [
                {k: w.get(k) for k in ("window_id", "pid", "owner", "title", "onscreen", "x", "y", "width", "height")}
                for w in windows
                if int(w.get("pid", 0)) in {p["pid"] for p in procs}
            ],
            "phase": state["phase"],
            "ready": state["ready"],
            "updater_only": state["updater_only"],
            "loading_only": state["loading_only"],
            "modal_blocking": state["modal_blocking"],
            "modal": state["modal"],
            "frontmost_pid": gui.get("frontmost_pid"),
            "frontmost_app": gui.get("frontmost_app"),
            "client_focused": int(gui.get("frontmost_pid", 0) or 0) in osu_pids,
            "total_cpu_percent": round(sum(p["cpu_percent"] for p in procs), 2),
            "total_mem_percent": round(sum(p["mem_percent"] for p in procs), 2),
            "accessibility": gui.get("accessibility"),
            "screen_recording": gui.get("screen_recording"),
            "remote_tcp": collect_remote_tcp(osu_pids),
        }
        return record

    def acknowledge_modal(self, window: dict) -> None:
        """Acknowledge the `Unsupported operating system` warning modal.

        Detection is diagnostic only; acknowledgement uses a normal GUI
        click on the dialog's OK button via CGEvent (Accessibility
        permission required). No client restriction is bypassed or
        disabled. The warning and the post-dismissal readiness state are
        recorded as experiment evidence.
        """
        root = self.lab.root
        started = time.monotonic()
        title = str(window.get("title", "")).strip()
        pid = int(window.get("pid", 0))
        wid = window.get("window_id")
        bounds = {k: window.get(k) for k in ("x", "y", "width", "height")}
        index = len(self.modals) + 1
        shot_path = self.modals_dir / f"modal-{index}-unsupported-os.png"
        shot = capture_screenshot(root, shot_path, pid, wid)
        ocr = ocr_image(root, shot_path) if shot.get("captured") else {"lines": [], "texts": [], "error": shot.get("error")}
        button_line = None
        for line in ocr.get("lines", []):
            txt = str(line.get("text", "")).strip()
            if txt.upper() in {"OK", "O K"} or txt.lower() == "ok":
                button_line = line
                break
        if button_line is None:
            for line in ocr.get("lines", []):
                if "ok" in str(line.get("text", "")).strip().lower():
                    button_line = line
                    break
        x, y, w, h = bounds["x"], bounds["y"], bounds["width"], bounds["height"]
        click_method = "ocr_ok_button"
        if button_line is not None:
            bb = button_line["bbox"]
            cx = x + w * (bb[0] + bb[2] / 2)
            cy = y + h * (1.0 - (bb[1] + bb[3] / 2))
        else:
            # Dialog buttons are horizontally centred in the lower part;
            # used only if OCR cannot read the button label.
            click_method = "geometry_fallback_lower_center"
            cx = x + w * 0.5
            cy = y + h * 0.76

        def modal_still_present() -> bool:
            gui_now = observe_gui(root)
            if gui_now.get("error"):
                # Conservative on transient observation errors: never
                # treat an unreadable window list as dismissal.
                return True
            return any(
                int(ww.get("pid", 0)) == pid
                and (
                    ww.get("window_id") == wid
                    or "unsupported operating system" in str(ww.get("title", "")).lower()
                )
                for ww in gui_now.get("windows", [])
            )

        attempts_log: list[dict] = []
        # Preferred normal GUI interaction: Accessibility press on the
        # dialog's OK button (does not require disabling any restriction).
        rc_ax, out_ax, err_ax = call_gui_probe(
            root, "ax-press", str(pid), "Unsupported operating system", "OK"
        )
        ax_pressed = False
        try:
            ax_info = json.loads(out_ax) if out_ax.strip() else {}
            ax_pressed = bool(ax_info.get("ok"))
        except json.JSONDecodeError:
            ax_info = {"ok": False, "stderr": redact_text(err_ax.strip())}
        attempts_log.append({
            "method": "ax_press_ok_button", "rc": rc_ax,
            "ok": ax_pressed, "result": ax_info,
        })
        accessibility_ok = rc_ax != 3
        acknowledged = rc_ax == 0 and ax_pressed
        dismissed = False
        if acknowledged:
            deadline = time.monotonic() + 3.5
            while time.monotonic() < deadline:
                time.sleep(0.2)
                if not modal_still_present():
                    dismissed = True
                    break
        if not dismissed:
            # Fallback normal GUI interaction: focus window then click
            # the OCR-located OK button via CGEvent (twice, to cover the
            # macOS activation click on an unfocused Wine window).
            for click_try in range(2):
                rc_focus, out_focus, _ = call_gui_probe(root, "focus", str(pid))
                attempts_log.append({
                    "method": f"focus_before_click_{click_try + 1}",
                    "rc": rc_focus,
                    "result": out_focus.strip()[:200],
                })
                time.sleep(0.35)
                rc, out, err = call_gui_probe(root, "input", "click", f"{cx:.0f}", f"{cy:.0f}")
                accessibility_ok = accessibility_ok and rc != 3
                acknowledged = acknowledged or rc == 0
                attempts_log.append({
                    "method": f"{click_method}_{click_try + 1}", "rc": rc, "x": round(cx), "y": round(cy)
                })
                if rc == 0:
                    deadline = time.monotonic() + 1.0
                    while time.monotonic() < deadline:
                        time.sleep(0.2)
                        if not modal_still_present():
                            dismissed = True
                            break
                if dismissed:
                    break
            if not dismissed:
                # Default button keyboard activation (Return) after click.
                call_gui_probe(root, "focus", str(pid))
                time.sleep(0.2)
                rc2, _, _ = call_gui_probe(root, "input", "key", "36")
                attempts_log.append({"method": "return_key_default_button", "rc": rc2})
                if rc2 == 0:
                    deadline = time.monotonic() + 4.0
                    while time.monotonic() < deadline:
                        time.sleep(0.2)
                        if not modal_still_present():
                            dismissed = True
                            break
            click_rc = rc
            click_err = err
        else:
            click_rc = rc_ax
            click_err = err_ax
        readiness_after = {}
        if dismissed:
            post = self.sample()
            readiness_after = {
                "phase": post["phase"],
                "ready": post["ready"],
                "modal_blocking": post["modal_blocking"],
                "main_menu": "main_menu" in post["phase"],
            }
        record = {
            "ts": utc_now(),
            "kind": "unsupported_operating_system_warning",
            "title": title,
            "window_id": wid,
            "pid": pid,
            "bounds": bounds,
            "screenshot": str(shot_path) if shot.get("captured") else None,
            "screenshot_error": shot.get("error"),
            "ocr_texts": ocr.get("texts", [])[:30],
            "button_text": button_line.get("text") if button_line else None,
            "click_coordinates": [round(cx), round(cy)],
            "click_method": click_method,
            "attempts": attempts_log,
            "accessibility_permission": accessibility_ok,
            "click_exit_code": click_rc,
            "click_error": redact_text(click_err.strip()) if click_err else "",
            "acknowledged": acknowledged,
            "dismissed": dismissed,
            "duration_ms": round((time.monotonic() - started) * 1000, 1),
            "readiness_after_dismissal": readiness_after,
            "warning": "client warns that the operating system is unsupported (Wine environment); acknowledged only, restrictions not bypassed",
        }
        self.modals.append(record)
        with open(self.modals_log, "a", encoding="utf-8") as f:
            f.write(json.dumps(sanitize_record(record), sort_keys=True) + "\n")

    def settle_modals(self, rec: dict) -> bool:
        """Mark previously acknowledged modals dismissed only while the
        client is still running and a later observation confirms the
        dialog is gone, updating readiness. Never settle after teardown."""
        if self.stop_event.is_set() or rec.get("modal_blocking") or not self.modals:
            return False
        if not rec.get("osu_pids"):
            return False
        changed = False
        for m in self.modals:
            if m.get("acknowledged") and not m.get("dismissed"):
                m["dismissed"] = True
                m["settled_on_subsequent_observation"] = True
                m["readiness_after_dismissal"] = {
                    "phase": rec["phase"],
                    "ready": rec["ready"],
                    "modal_blocking": rec["modal_blocking"],
                    "main_menu": "main_menu" in rec["phase"],
                }
                changed = True
        if changed:
            with open(self.modals_log, "w", encoding="utf-8") as f:
                for m in self.modals:
                    f.write(json.dumps(sanitize_record(m), sort_keys=True) + "\n")
        return changed

    def run(self) -> None:
        last_phase = None
        while not self.stop_event.is_set():
            rec = self.sample()
            self.max_osu_processes = max(self.max_osu_processes, len(rec["osu_pids"]))
            self.managed_pids_seen.update(p["pid"] for p in rec["processes"])
            with open(self.samples_path, "a", encoding="utf-8") as f:
                f.write(json.dumps(rec, sort_keys=True) + "\n")
            # Detect and acknowledge the blocking warning modal through
            # normal GUI interaction before judging launch readiness.
            for window in rec["windows"]:
                if "unsupported operating system" not in str(window.get("title", "")).lower():
                    continue
                if not window.get("onscreen"):
                    continue
                key = (int(window.get("pid", 0)), int(window.get("window_id", 0) or 0))
                if self.modal_attempts.get(key, 0) >= 2:
                    continue
                self.modal_attempts[key] = self.modal_attempts.get(key, 0) + 1
                self.acknowledge_modal(window)
            self.settle_modals(rec)
            phase = rec["phase"]
            if phase in {"updater", "loading", "main_menu"}:
                if phase not in self.phases_seen:
                    self.phases_seen.append(phase)
                if phase != last_phase:
                    last_phase = phase
                    self.phase_index += 1
                    win = find_osu_window(observe_gui(self.lab.root), rec["osu_pids"])
                    pid = win.get("pid") if win else (rec["osu_pids"][0] if rec["osu_pids"] else None)
                    wid = win.get("window_id") if win else None
                    if pid:
                        name = f"phase-{self.phase_index}-{phase}-{uuid.uuid4().hex[:6]}.png"
                        path = self.screenshots_dir / name
                        shot = capture_screenshot(self.lab.root, path, int(pid), wid)
                        shot["phase"] = phase
                        self.screenshots.append(shot)
                        if shot.get("captured"):
                            self.phase_windows[phase] = str(path)
                            ocr = ocr_image(self.lab.root, path)
                            self.ocr_records.append({"phase": phase, "file": str(path), "ocr": ocr})
            self.stop_event.wait(1.0)


def read_slice(path: Path, offset: int) -> bytes:
    if not path.is_file():
        return b""
    size = path.stat().st_size
    if size < offset:
        offset = 0
    with open(path, "rb") as f:
        f.seek(offset)
        return f.read()


def slice_jsonl(path: Path, offset: int) -> list[dict]:
    records = []
    for line in read_slice(path, offset).decode("utf-8", errors="replace").splitlines():
        line = line.strip()
        if not line:
            continue
        try:
            records.append(json.loads(line))
        except json.JSONDecodeError:
            records.append({"type": "unparsed_line", "raw": redact_text(line)[:500]})
    return records


def copy_sanitized_client_logs(osu_dir: Path, dest: Path) -> list[str]:
    copied = []
    src = osu_dir / "Logs"
    dest.mkdir(parents=True, exist_ok=True)
    if not src.is_dir():
        return copied
    for path in sorted(src.iterdir()):
        if not path.is_file():
            continue
        data = path.read_bytes()
        if b"\x00" in data[:4096]:
            continue  # binary auth log — never archive raw
        text = data.decode("utf-8", errors="replace")
        (dest / path.name).write_text(redact_text(text))
        copied.append(path.name)
    return copied


def write_json(path: Path, data: dict) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(json.dumps(data, indent=2, sort_keys=True))


def has_login_form(ocr: dict) -> bool:
    texts = {str(t).strip() for t in ocr.get("texts", [])}
    return {"Username", "Password", "Sign In"}.issubset(texts)


def find_ocr_line(ocr: dict, exact: str) -> dict | None:
    for line in ocr.get("lines", []):
        if str(line.get("text", "")).strip() == exact:
            return line
    return None


def login_field_point(win: dict, label_line: dict) -> tuple[float, float]:
    """Derive the input-box point under an OCR'd `Username`/`Password`
    label using the observed window geometry and label bounding box."""
    x, y, w, h = win["x"], win["y"], win["width"], win["height"]
    bb = label_line["bbox"]
    label_top = y + h * (1.0 - (bb[1] + bb[3]))
    label_height = h * bb[3]
    cx = x + w * (bb[0] + 0.165)
    cy = label_top + label_height * 2.5
    return cx, cy


def perform_login(lab: Lab, exp_dir: Path, username: str = "labstable", password_override: str | None = None) -> dict:
    """Drive the actual Stable login form with native CGEvent input.

    Uses the test credentials from the git-ignored lab secrets file,
    transmitted to the helper over stdin (never argv/logs). Success is
    determined from the proxied Bancho login reply packet (USER_ID > 0).
    """
    evidence: dict = {"attempted": True, "success": False, "detail": ""}
    root = lab.root
    procs = snapshot_processes(lab.prefix)
    osu_pids = [p["pid"] for p in procs if p["kind"] == "osu"]
    if not osu_pids:
        evidence["detail"] = "osu process not found before login"
        return evidence
    pid = osu_pids[0]
    gui = observe_gui(root)
    win = find_osu_window(gui, osu_pids)
    if not win:
        evidence["detail"] = "osu window not found before login"
        return evidence
    wid = win.get("window_id")
    X, Y, W, H = win["x"], win["y"], win["width"], win["height"]

    def screenshot(name: str) -> tuple[Path, dict, dict]:
        path = exp_dir / "screenshots" / name
        shot = capture_screenshot(root, path, pid, wid)
        ocr = ocr_image(root, path) if shot.get("captured") else {"lines": [], "texts": []}
        return path, shot, ocr

    call_gui_probe(root, "focus", str(pid))
    # Wake the main menu if it already idled into the logo screen.
    call_gui_probe(root, "input", "move", f"{X + W * 0.5:.0f}", f"{Y + H * 0.5:.0f}")
    time.sleep(0.5)
    path, shot, ocr = screenshot("login-start.png")
    if not shot.get("captured"):
        evidence["detail"] = f"login screenshot unavailable: {shot.get('error')}"
        return evidence
    if not has_login_form(ocr):
        signin_hint = find_ocr_line(ocr, "Click to sign in!")
        if signin_hint:
            bb = signin_hint["bbox"]
            cx = X + W * (bb[0] + bb[2] / 2)
            cy = Y + H * (1.0 - (bb[1] + bb[3] / 2))
            call_gui_probe(root, "input", "click", f"{cx:.0f}", f"{cy:.0f}")
            time.sleep(0.8)
            path, shot, ocr = screenshot("login-open.png")
    if not has_login_form(ocr):
        evidence["detail"] = "login form not detected in client window (OCR)"
        return evidence
    username_line = find_ocr_line(ocr, "Username")
    password_line = find_ocr_line(ocr, "Password")
    signin_line = find_ocr_line(ocr, "Sign In")
    if not (username_line and password_line and signin_line):
        evidence["detail"] = "login controls missing from OCR result"
        return evidence
    password = password_override if password_override is not None else lab.secrets()[username]
    ux, uy = login_field_point(win, username_line)
    px, py = login_field_point(win, password_line)
    # Username.
    call_gui_probe(root, "input", "click", f"{ux:.0f}", f"{uy:.0f}")
    time.sleep(0.2)
    call_gui_probe(root, "input", "clear", "80")
    call_gui_probe(root, "input", "type-stdin", stdin_text=username)
    time.sleep(0.25)
    # Password.
    call_gui_probe(root, "input", "click", f"{px:.0f}", f"{py:.0f}")
    time.sleep(0.2)
    call_gui_probe(root, "input", "clear", "80")
    call_gui_probe(root, "input", "type-stdin", stdin_text=password)
    time.sleep(0.25)
    path_filled, _, ocr_filled = screenshot("login-filled.png")
    evidence["form_filled"] = username in (ocr_filled.get("texts") or [])
    bb = signin_line["bbox"]
    sx = X + W * (bb[0] + bb[2] / 2)
    sy = Y + H * (1.0 - (bb[1] + bb[3] / 2))
    trace_offset = lab.proxy_trace.stat().st_size if lab.proxy_trace.is_file() else 0
    call_gui_probe(root, "input", "click", f"{sx:.0f}", f"{sy:.0f}")
    user_id = None
    login_reply = None
    deadline = time.monotonic() + 20.0
    while time.monotonic() < deadline:
        time.sleep(0.5)
        records = slice_jsonl(lab.proxy_trace, trace_offset)
        for rec in records:
            if rec.get("type") == "http_response" and rec.get("host") == "c.localhost":
                for pkt in rec.get("bancho_server_packets", []) or []:
                    if pkt.get("id") == 5 and "user_id" in pkt:
                        user_id = pkt["user_id"]
                        break
            if user_id is not None:
                break
        if user_id is not None:
            break
        # If the client already shows the signed-in user, stop waiting too.
        if time.monotonic() % 2.0 < 0.5:
            _, _, ocr_mid = screenshot("login-waiting.png")
            if username in [str(t).lower() for t in (ocr_mid.get("texts") or [])] and "Guest" not in (ocr_mid.get("texts") or []):
                break
    time.sleep(1.0)
    path_after, shot_after, ocr_after = screenshot("login-after.png")
    after_texts = [str(t) for t in (ocr_after.get("texts") or [])]
    records = slice_jsonl(lab.proxy_trace, trace_offset)
    responses = [r for r in records if r.get("type") == "http_response" and r.get("host") == "c.localhost"]
    errors = [r for r in records if r.get("type") in {"tls_error", "upstream_error", "upstream_timeout", "upstream_connect_error"}]
    notifications = []
    for rec in responses:
        for pkt in rec.get("bancho_server_packets", []) or []:
            if pkt.get("id") == 24 and pkt.get("text"):
                notifications.append(redact_text(str(pkt.get("text"))))
    evidence.update({
        "user_id": user_id,
        "login_reply": user_id,
        "responses": len(responses),
        "errors": errors[:5],
        "notifications": notifications[:5],
        "after_texts": [t for t in after_texts if t in {"Guest", "Username", "Password", "Sign In", username, "Welcome", "Online"}][:20],
    })
    if user_id is not None and user_id > 0:
        evidence["success"] = True
        evidence["detail"] = f"Bancho login reply USER_ID={user_id}"
    elif user_id is not None and user_id < 0:
        evidence["detail"] = f"Bancho login rejected (USER_ID={user_id})"
    elif errors and not responses:
        evidence["detail"] = f"no login response; transport error: {errors[0].get('error') or errors[0].get('type')}"
    elif not responses:
        evidence["detail"] = "no Bancho login response observed through lab proxy"
    else:
        evidence["detail"] = "login response received without positive USER_ID"
    write_json(exp_dir / "logs" / "login.json", sanitize_record(evidence))
    return evidence


def run_experiment(
    lab: Lab,
    name: str,
    duration_secs: float = 20.0,
    launch_timeout_secs: int = 150,
    attempts: int = 4,
    input_test: bool = False,
    keep_running: bool = False,
    login_test: bool = False,
    login_wrong_password: bool = False,
    peer_message: str | None = None,
    restart_server_delay: float | None = None,
) -> dict:
    root = lab.root
    lab.up()
    osu_dir = lab.osu_dir
    exp_id = f"{timestamp_slug()}-{safe_slug(name)}"
    exp_dir = root / "experiments" / exp_id
    (exp_dir / "logs").mkdir(parents=True, exist_ok=True)
    (exp_dir / "network" / "fixtures").mkdir(parents=True, exist_ok=True)
    (exp_dir / "screenshots").mkdir(parents=True, exist_ok=True)

    trace_offset = lab.proxy_trace.stat().st_size if lab.proxy_trace.is_file() else 0
    events_path = root / "logs" / "events.jsonl"
    events_offset = events_path.stat().st_size if events_path.is_file() else 0
    nagoya_log = lab.logs / "nagoya.log"
    nagoya_offset = nagoya_log.stat().st_size if nagoya_log.is_file() else 0
    existing_fixtures = {p.name for p in lab.fixture_dir.glob("*.json")}

    manifest_path = root / "manifest.json"
    opener_manifest = json.loads(manifest_path.read_text()) if manifest_path.is_file() else {}
    gui_perm = observe_gui(root)
    gui_perm.pop("windows", None)
    client_version = read_client_version(osu_dir)
    host_manifest = {
        "ts": utc_now(),
        "experiment_id": exp_id,
        "name": name,
        "host": {
            "macos": subprocess.run(["sw_vers", "-productVersion"], capture_output=True, text=True).stdout.strip(),
            "arch": os.uname().machine,
            "kernel": os.uname().release,
            "logical_cpus": os.cpu_count(),
        },
        "opener": {
            "profile": opener_manifest.get("profile"),
            "runtime": opener_manifest.get("runtime"),
            "client": opener_manifest.get("client"),
            "profile_snapshot": opener_manifest.get("profile_snapshot"),
        },
        "client_version": client_version,
        "nagoya": {
            **git_info(),
            "binary_sha256": sha256_file(REPO_ROOT / "target" / "release" / "nagoya")
            if (REPO_ROOT / "target" / "release" / "nagoya").is_file() else None,
        },
        "permissions": gui_perm,
        "accounts": ["labstable", "labpeer", "lablazer"],
        "services": lab.status(),
        "settings": {
            "duration_secs": duration_secs,
            "launch_timeout_secs": launch_timeout_secs,
            "attempts": attempts,
            "input_test": input_test,
            "login_test": login_test,
            "login_wrong_password": login_wrong_password,
        },
    }
    write_json(exp_dir / "manifest.json", host_manifest)

    # Ensure a clean starting state for this isolated prefix.
    run_opener(root, "stop", timeout=60)

    stop_event = threading.Event()
    observer = Observer(lab, exp_dir, stop_event)
    observer.start()
    started_wall = time.monotonic()
    launch_proc = run_opener(
        root, "launch",
        "--attempts", str(attempts),
        "--timeout-secs", str(launch_timeout_secs),
        "--backoff-secs", "2",
        timeout=attempts * (launch_timeout_secs + 15) + 120,
    )
    launch_output = redact_text((launch_proc.stdout or "") + (launch_proc.stderr or ""))
    (exp_dir / "logs" / "opener-launch.log").write_text(launch_output)
    launch_args_audit = {}
    launch_match = re.search(r"launch_dir=(\S+)", launch_proc.stdout or "")
    if launch_match:
        launch_dir = Path(launch_match.group(1))
        try:
            launch_args_audit = json.loads((launch_dir / "launch.json").read_text())
        except (OSError, json.JSONDecodeError):
            launch_args_audit = {}
    outcome = "unknown"
    if "client ready:" in launch_proc.stdout and launch_proc.returncode == 0:
        outcome = "ready"
    elif launch_proc.returncode == 1:
        outcome = "exhausted"
    elif launch_proc.returncode == 2:
        outcome = "preflight_failed"
    ready_at = time.monotonic() if outcome == "ready" else None

    input_evidence = {"attempted": False}
    login_evidence = {"attempted": False}
    peer_evidence = {"attempted": False}
    restart_evidence = {"requested": False}
    peer_session = None
    if outcome == "ready" and ready_at is not None:
        time.sleep(min(duration_secs, 2.0))
        if login_test or login_wrong_password:
            call_gui_probe(root, "input", "move", "735", "100")
            login_evidence = perform_login(
                lab,
                exp_dir,
                password_override="definitely-wrong-password-lab" if login_wrong_password else None,
            )
            if login_wrong_password:
                login_evidence["expected_failure"] = True
        if login_evidence.get("success") and peer_message:
            secrets = lab.secrets()
            peer = peer_stable_login(lab, "labpeer", secrets["labpeer"])
            peer_evidence = {
                "attempted": True,
                "peer_user_id": peer.get("user_id"),
                "peer_login_status": peer.get("status"),
                "message_text": peer_message,
                "channel": "#osu",
            }
            sent = peer_send_message(lab, peer, "#osu", peer_message)
            peer_evidence.update(sent)
            if sent.get("ok"):
                peer_session = peer
        if input_test:
            input_evidence = run_input_test(lab, exp_dir, observer)
        if restart_server_delay is not None and outcome == "ready":
            time.sleep(max(0.0, restart_server_delay))
            restart_started = utc_now()
            old_pid = lab.nagoya_pid()
            lab.stop_nagoya()
            time.sleep(1.0)
            lab.start_nagoya()
            new_pid = lab.nagoya_pid()
            restart_evidence = {
                "requested": True,
                "restarted_at": restart_started,
                "pid_before": old_pid,
                "pid_after": new_pid,
                "recovered": False,
            }
            recovered = False
            deadline = time.monotonic() + 25.0
            while time.monotonic() < deadline:
                time.sleep(0.5)
                records_mid = slice_jsonl(lab.proxy_trace, trace_offset)
                after = [
                    r for r in records_mid
                    if r.get("type") == "http_response"
                    and r.get("host") == "c.localhost"
                    and str(r.get("ts", "")) >= restart_started
                    and r.get("status") == 200
                ]
                procs_mid = snapshot_processes(lab.prefix)
                if after and any(p["kind"] == "osu" for p in procs_mid):
                    recovered = True
                    restart_evidence["bancho_responses_after_restart"] = len(after)
                    restart_evidence["detail"] = (
                        f"client stayed alive and received {len(after)} Bancho response(s) after server restart"
                    )
                    break
            restart_evidence["recovered"] = recovered
            if not recovered:
                restart_evidence["detail"] = "no Bancho responses observed after server restart within 25s"
        remaining = duration_secs - (time.monotonic() - ready_at)
        if remaining > 0:
            time.sleep(remaining)
    if peer_session is not None:
        peer_evidence["logout"] = peer_logout(lab, peer_session)
    # Final screenshot while the client is still up.
    final_shot = None
    final_ocr = None
    if outcome == "ready":
        gui_now = observe_gui(root)
        procs = snapshot_processes(lab.prefix)
        osu_pids = [p["pid"] for p in procs if p["kind"] == "osu"]
        win = find_osu_window(gui_now, osu_pids)
        if win and osu_pids:
            final_path = exp_dir / "screenshots" / "final-main-menu.png"
            final_shot = capture_screenshot(root, final_path, int(win["pid"]), win.get("window_id"))
            if final_shot.get("captured"):
                final_ocr = ocr_image(root, final_path)
                write_json(exp_dir / "gui-ocr.json", {"final": final_ocr, "phases": observer.ocr_records})
                final_shot["phase"] = "final"
        if final_shot:
            observer.screenshots.append(final_shot)
    duration_alive = 0.0
    if outcome == "ready":
        # Measure how long the process stayed alive after ready.
        procs = snapshot_processes(lab.prefix)
        if any(p["kind"] == "osu" for p in procs):
            duration_alive = duration_secs
        else:
            duration_alive = max(0.0, time.monotonic() - (ready_at or time.monotonic()))
    if not keep_running:
        run_opener(root, "stop", timeout=60)
    stop_event.set()
    observer.join(timeout=10)
    final_gui = observe_gui(root)
    final_procs = snapshot_processes(lab.prefix)
    write_json(exp_dir / "logs" / "processes-final.json", {"processes": final_procs, "gui": {k: final_gui.get(k) for k in ("frontmost_pid", "frontmost_app", "accessibility", "screen_recording")}})

    # Network trace slice and fixtures.
    trace_records = slice_jsonl(lab.proxy_trace, trace_offset)
    trace_records = [sanitize_record(r) for r in trace_records]
    (exp_dir / "network" / "trace.jsonl").write_text(
        "".join(json.dumps(r, sort_keys=True) + "\n" for r in trace_records)
    )
    trace_summary = summarize_trace(trace_records)
    write_json(exp_dir / "network" / "summary.json", trace_summary)
    try:
        samples = [
            json.loads(line)
            for line in (exp_dir / "logs" / "samples.jsonl").read_text().splitlines()
            if line.strip()
        ]
    except OSError:
        samples = []
    prefix_hosts_path = lab.prefix / "drive_c/windows/system32/drivers/etc/hosts"
    prefix_hosts_text = prefix_hosts_path.read_text(errors="replace") if prefix_hosts_path.is_file() else None
    dns_audit = resolve_lab_hosts(["c.localhost", "osu.localhost", "a.localhost", "localhost"])
    network_audit = build_network_audit(
        launch_args_audit, trace_records, samples, prefix_hosts_text, dns_audit
    )
    write_json(exp_dir / "network" / "audit.json", sanitize_record(network_audit))
    new_fixture_names = []
    for p in sorted(lab.fixture_dir.glob("*.json")):
        if p.name in existing_fixtures:
            continue
        try:
            fixture = json.loads(p.read_text())
        except json.JSONDecodeError:
            continue
        if fixture.get("correlation_id") in trace_summary["correlation_ids"] or p.stem in trace_summary["correlation_ids"]:
            dest = exp_dir / "network" / "fixtures" / p.name
            write_json(dest, sanitize_record(fixture))
            new_fixture_names.append(p.name)
    # If proxy assigned fixtures by correlation id, names match stem.
    for cid in trace_summary["correlation_ids"]:
        src = lab.fixture_dir / f"{cid}.json"
        dest = exp_dir / "network" / "fixtures" / f"{cid}.json"
        if src.is_file() and not dest.exists():
            try:
                write_json(dest, sanitize_record(json.loads(src.read_text())))
                new_fixture_names.append(dest.name)
            except json.JSONDecodeError:
                pass

    # Sanitized logs.
    logs_copied = copy_sanitized_client_logs(osu_dir, exp_dir / "logs" / "client")
    events_slice = read_slice(events_path, events_offset)
    (exp_dir / "logs" / "opener-events.jsonl").write_text(redact_text(events_slice.decode("utf-8", errors="replace")))
    (exp_dir / "logs" / "nagoya.log").write_text(redact_text(read_slice(nagoya_log, nagoya_offset).decode("utf-8", errors="replace")))
    if shutil.which("docker"):
        logs = subprocess.run(["docker", "logs", "--tail", "200", PROXY_CONTAINER], capture_output=True, text=True)
        (exp_dir / "logs" / "proxy-container.log").write_text(redact_text((logs.stdout or "") + (logs.stderr or "")))

    # Updater summary from sanitized client logs.
    updater_lines = []
    for fname in ("update.log", "update_success.log"):
        p = exp_dir / "logs" / "client" / fname
        if p.is_file():
            updater_lines.extend(p.read_text(errors="replace").splitlines())
    updater_loop = False
    begun_times = []
    for line in updater_lines:
        if "Beginning update thread" in line:
            m = re.match(r"(\d{4}-\d\d-\d\dT\d\d:\d\d:\d\d)", line)
            if m:
                begun_times.append(m.group(1))
    # Proxy trace can indicate update lookup; loop detection mirrors opener.
    if len(begun_times) >= 3:
        updater_loop = True

    screenshots = list(observer.screenshots)
    captured = [s for s in screenshots if s.get("captured")]
    shot_for_render = final_shot if final_shot and final_shot.get("captured") else (captured[-1] if captured else None)
    modal_records = observer.modals
    modal_evidence = {
        "observed": bool(modal_records),
        "acknowledged": any(m.get("acknowledged") for m in modal_records),
        "dismissed": any(m.get("dismissed") for m in modal_records),
        "records": len(modal_records),
        "readiness_after_dismissal": next(
            (m.get("readiness_after_dismissal") for m in reversed(modal_records) if m.get("dismissed")),
            {},
        ),
    }
    if shot_for_render is None:
        last_attempt = screenshots[-1] if screenshots else None
        screenshot_info = {
            "permission": True if last_attempt is None else last_attempt.get("permission", True),
            "captured": False,
            "error": (last_attempt or {}).get("error", "no main-menu screenshot captured"),
        }
    else:
        screenshot_info = shot_for_render

    if peer_evidence.get("attempted"):
        message_text = peer_evidence.get("message_text")
        observed = False
        for rec in trace_records:
            if rec.get("type") != "http_response" or rec.get("host") != "c.localhost":
                continue
            for pkt in rec.get("bancho_server_packets", []) or []:
                if pkt.get("id") == 7 and pkt.get("text") == message_text:
                    observed = True
        peer_evidence["message_observed"] = observed
        if not observed and not peer_evidence.get("detail"):
            peer_evidence["detail"] = (
                f"peer message not observed in actual client polling trace (send_status={peer_evidence.get('send_status')})"
            )
    evidence = {
        "opener_outcome": outcome,
        "opener_detail": launch_output.strip()[-1000:],
        "process_observed": bool(observer.managed_pids_seen),
        "phases": observer.phases_seen,
        "main_menu_observed": "main_menu" in observer.phases_seen,
        "updater_observed": "updater" in observer.phases_seen,
        "updater_loop_detected": updater_loop,
        "endpoint_contact": trace_summary["endpoint_contact"],
        "proxy_available": lab.port_open("127.0.0.1", 443),
        "screenshot": screenshot_info,
        "input": input_evidence,
        "login": login_evidence,
        "modal": modal_evidence,
        "peer": peer_evidence,
        "restart": restart_evidence,
        "duration_required_secs": duration_secs,
        "duration_alive_secs": duration_alive,
        "audio_device_present": "Default Output Device: Yes" in subprocess.run(
            ["system_profiler", "SPAudioDataType"], capture_output=True, text=True
        ).stdout,
    }
    classification = classify_experiment(evidence)

    manifest = {
        **host_manifest,
        "finished_at": utc_now(),
        "launch_outcome": outcome,
        "phases": observer.phases_seen,
        "screenshots": [{k: v for k, v in s.items() if k in ("phase", "captured", "permission", "error", "stats", "path")} for s in screenshots],
        "client_logs": logs_copied,
        "network": {
            "requests": trace_summary["requests"],
            "responses": trace_summary["responses"],
            "hosts": trace_summary["hosts"],
            "statuses": trace_summary["statuses"],
            "endpoint_contact": trace_summary["endpoint_contact"],
            "client_packets": trace_summary["client_packets"],
            "server_packets": trace_summary["server_packets"],
            "tls_versions": trace_summary["tls_versions"],
            "errors": trace_summary["errors"][:20],
            "fixtures": new_fixture_names,
        },
        "network_audit": network_audit,
        "updater": {
            "updater_window_observed": "updater" in observer.phases_seen,
            "loop_detected": updater_loop,
            "log_lines": len(updater_lines),
        },
        "gui": {
            "errors": observer.gui_errors[:10],
            "ocr_available": bool(final_ocr and final_ocr.get("texts")),
            "final_permissions": {k: gui_perm.get(k) for k in ("accessibility", "screen_recording")},
        },
        "input_evidence": input_evidence,
        "login_evidence": login_evidence,
        "peer_evidence": peer_evidence,
        "restart_evidence": restart_evidence,
        "modals": modal_records,
        "diagnostics": {
            "failure_class": classification.get("failure_class"),
            "modal_observed": modal_evidence["observed"],
            "modal_acknowledged": modal_evidence["acknowledged"],
            "modal_dismissed": modal_evidence["dismissed"],
        },
        "result": classification,
    }
    write_json(exp_dir / "manifest.json", manifest)
    write_json(exp_dir / "result.json", classification)
    return {"dir": str(exp_dir), "manifest": manifest, "classification": classification}


def run_input_test(lab: Lab, exp_dir: Path, observer: Observer) -> dict:
    """Optional input verification using CGEvent injection.

    Verifies Accessibility permission, locates the osu window, injects
    a benign mouse move/click and a keyboard event (F8 chat toggle),
    then checks for observable GUI change (OCR text change or window
    phase change). Never bypasses macOS permissions.
    """
    result = {"attempted": True, "permission": True, "mouse": None, "keyboard": None}
    gui = observe_gui(lab.root)
    if not gui.get("accessibility"):
        result["permission"] = False
        return result
    procs = snapshot_processes(lab.prefix)
    osu_pids = [p["pid"] for p in procs if p["kind"] == "osu"]
    win = find_osu_window(gui, osu_pids)
    if not win or not osu_pids:
        result["permission"] = False
        result["mouse"] = {"accepted": False, "detail": "osu window not found"}
        result["keyboard"] = {"accepted": False, "detail": "osu window not found"}
        return result
    pid = int(win["pid"])
    wid = win.get("window_id")
    before_path = exp_dir / "screenshots" / "input-before.png"
    before = capture_screenshot(lab.root, before_path, pid, wid)
    before_ocr = ocr_image(lab.root, before_path) if before.get("captured") else {"texts": []}
    # Focus the client and click inside the window, then send F8.
    focus_rc, _, _ = call_gui_probe(lab.root, "focus", str(pid))
    cx = win["x"] + win["width"] * 0.5
    cy = win["y"] + win["height"] * 0.5
    rc_move, _, err_move = call_gui_probe(lab.root, "input", "move", f"{cx:.0f}", f"{cy:.0f}")
    time.sleep(0.3)
    rc_click, _, err_click = call_gui_probe(lab.root, "input", "click", f"{cx:.0f}", f"{cy:.0f}")
    time.sleep(0.5)
    after_mouse_path = exp_dir / "screenshots" / "input-after-mouse.png"
    after_mouse = capture_screenshot(lab.root, after_mouse_path, pid, wid)
    mouse_injected = rc_move == 0 and rc_click == 0
    after_mouse_ocr = ocr_image(lab.root, after_mouse_path) if after_mouse.get("captured") else {"texts": []}
    mouse_changed = bool(after_mouse.get("captured")) and after_mouse_path.read_bytes() != before_path.read_bytes()
    result["mouse"] = {
        "injected": mouse_injected,
        "focused_before": bool(gui.get("frontmost_pid") == pid),
        "focus_rc": focus_rc,
        "accepted": bool(mouse_injected and (mouse_changed or before_ocr.get("texts") != after_mouse_ocr.get("texts"))),
        "detail": f"move_rc={rc_move} click_rc={rc_click} image_changed={mouse_changed} err={redact_text(err_move + err_click).strip()}",
    }
    # Keyboard: F8 (mac virtual keycode 100) toggles the chat overlay.
    rc_key, _, err_key = call_gui_probe(lab.root, "input", "key", "100")
    time.sleep(0.8)
    after_key_path = exp_dir / "screenshots" / "input-after-key.png"
    after_key = capture_screenshot(lab.root, after_key_path, pid, wid)
    key_injected = rc_key == 0
    after_key_ocr = ocr_image(lab.root, after_key_path) if after_key.get("captured") else {"texts": []}
    key_changed = bool(after_key.get("captured")) and after_key_path.read_bytes() != after_mouse_path.read_bytes()
    ocr_changed = before_ocr.get("texts") != after_key_ocr.get("texts")
    result["keyboard"] = {
        "injected": key_injected,
        "accepted": bool(key_injected and (key_changed or ocr_changed)),
        "detail": f"key_rc={rc_key} image_changed={key_changed} ocr_changed={ocr_changed} err={redact_text(err_key).strip()}",
    }
    write_json(exp_dir / "logs" / "input-test.json", result)
    return result


def print_classification(result: dict, exp_dir: str) -> None:
    print(f"experiment: {exp_dir}")
    print(f"overall: {result['overall']} (failure_class={result.get('failure_class', 'unknown')})")
    for name, item in result["criteria"].items():
        print(f"  {name:22s} {item['status']:12s} {item.get('detail', '')}")
    for note in result.get("notes", []):
        print(f"  note: {note}")


# ---------------------------------------------------------------------------
# CLI


def main(argv=None) -> int:
    parser = argparse.ArgumentParser(description="Nagoya macOS Stable laboratory")
    parser.add_argument("--root", help="laboratory root (default tools/client-lab/work/macos)")
    sub = parser.add_subparsers(dest="command", required=True)

    sub.add_parser("install-helper", help="compile the native GUI probe helper")
    sub.add_parser("up", help="start PostgreSQL, Nagoya, and the TLS lab proxy")
    sub.add_parser("down", help="stop lab services and managed client")
    sub.add_parser("status", help="show laboratory service state")

    exp = sub.add_parser("experiment", help="run one observable launch experiment")
    exp.add_argument("--name", default="experiment")
    exp.add_argument("--duration-secs", type=float, default=20.0)
    exp.add_argument("--launch-timeout-secs", type=int, default=150)
    exp.add_argument("--attempts", type=int, default=4)
    exp.add_argument("--input-test", action="store_true")
    exp.add_argument("--login", action="store_true")
    exp.add_argument("--login-wrong-password", action="store_true")
    exp.add_argument("--peer-message", help="send a test chat message from labpeer to the actual client")
    exp.add_argument("--restart-server-delay", type=float, default=None,
                     help="restart Nagoya N seconds after login and verify client recovery")
    exp.add_argument("--keep-running", action="store_true")
    exp.add_argument("--json", action="store_true")

    qual = sub.add_parser("qualify", help="run repeated cold-launch experiments")
    qual.add_argument("--runs", type=int, default=3)
    qual.add_argument("--duration-secs", type=float, default=20.0)
    qual.add_argument("--launch-timeout-secs", type=int, default=150)
    qual.add_argument("--attempts", type=int, default=4)
    qual.add_argument("--input-test", action="store_true")
    qual.add_argument("--login", action="store_true")
    qual.add_argument("--peer-message", default=None)
    qual.add_argument("--restart-server-delay", type=float, default=None)

    args = parser.parse_args(argv)
    root = root_from_env(args.root)
    lab = Lab(root)

    if args.command == "install-helper":
        path = install_helper(root)
        print(f"compiled {path}")
        return 0
    if args.command == "up":
        try:
            lab.up()
        except Exception as exc:
            print(f"lab up failed: {redact_text(str(exc))}", file=sys.stderr)
            return 1
        print(json.dumps(lab.status(), indent=2))
        print(f"test accounts: labstable, labpeer, lablazer (passwords in {lab.lab_dir / 'secrets.json'}, not logged)")
        return 0
    if args.command == "down":
        lab.down()
        print("lab services stopped")
        return 0
    if args.command == "status":
        print(json.dumps(lab.status(), indent=2))
        return 0
    if args.command == "experiment":
        try:
            out = run_experiment(
                lab,
                name=args.name,
                duration_secs=args.duration_secs,
                launch_timeout_secs=args.launch_timeout_secs,
                attempts=args.attempts,
                input_test=args.input_test,
                keep_running=args.keep_running,
                login_test=args.login or args.login_wrong_password,
                login_wrong_password=args.login_wrong_password,
                peer_message=args.peer_message,
                restart_server_delay=args.restart_server_delay,
            )
        except Exception as exc:
            print(f"experiment failed: {redact_text(str(exc))}", file=sys.stderr)
            return 1
        if args.json:
            print(json.dumps(out["manifest"], indent=2, sort_keys=True))
        else:
            print_classification(out["classification"], out["dir"])
        return 0 if out["classification"]["overall"] == "PASS" else 2
    if args.command == "qualify":
        sum_dir = root / "qualification" / timestamp_slug()
        sum_dir.mkdir(parents=True, exist_ok=True)
        runs = []
        for i in range(1, args.runs + 1):
            try:
                out = run_experiment(
                    lab, name=f"cold-{i}", duration_secs=args.duration_secs,
                    launch_timeout_secs=args.launch_timeout_secs,
                    attempts=args.attempts, input_test=args.input_test, login_test=args.login,
                    peer_message=args.peer_message, restart_server_delay=args.restart_server_delay,
                )
                runs.append({
                    "run": i,
                    "dir": out["dir"],
                    "overall": out["classification"]["overall"],
                    "criteria": {k: v["status"] for k, v in out["classification"]["criteria"].items()},
                    "phases": out["manifest"]["phases"],
                })
            except Exception as exc:
                runs.append({"run": i, "overall": "FAIL", "error": redact_text(str(exc))})
            print(f"run {i}/{args.runs}: {runs[-1].get('overall')}", flush=True)
        summary = {
            "ts": utc_now(),
            "runs": runs,
            "git": git_info(),
            "counts": {s: sum(1 for r in runs if r.get("overall") == s) for s in ("PASS", "FAIL", "BLOCKED", "NOT TESTED")},
        }
        write_json(sum_dir / "summary.json", summary)
        print(json.dumps(summary, indent=2))
        print(f"summary: {sum_dir / 'summary.json'}")
        return 0 if summary["counts"].get("PASS", 0) == args.runs else 2
    parser.error("unknown command")
    return 2


if __name__ == "__main__":
    sys.exit(main())
