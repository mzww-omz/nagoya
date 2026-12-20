#!/usr/bin/env python3
"""Portable operational soak / hardening checks against a running Nagoya server.

Standard library only; intended to be executed on any host (including the
Ubuntu VPS) without adding dependencies. Exercises:

  - concurrent lazer score submissions and concurrent duplicate-token
    idempotency (all callers must receive the same persisted score id);
  - full lazer replay upload over SignalR (negotiate -> WebSocket ->
    MessagePack positional Begin/SendFrameData/End), replay storage growth
    and download retrieval;
  - reconnection recovery: an upload connection dropped mid-session, then
    the same token uploaded on a fresh connection;
  - optional score-token expiry (set NAGOYA_SOAK_TOKEN_TTL_SECS to the
    server's NAGOYA_SCORE_TOKEN_TTL_SECS);
  - process memory (RSS), file descriptors and PostgreSQL connection count
    samples before/after (`NAGOYA_SOAK_PID`, `NAGOYA_SOAK_DATABASE_URL`);
  - replay directory file count/bytes growth (`NAGOYA_SOAK_REPLAY_DIR`).

Configuration via environment variables (no secrets in argv):
  NAGOYA_BASE_URL             default http://127.0.0.1:8080
  NAGOYA_SOAK_USER            lazer account username (required)
  NAGOYA_SOAK_PASSWORD        raw password (required)
  NAGOYA_SOAK_BEATMAP_ID      beatmap id (required)
  NAGOYA_SOAK_BEATMAP_MD5     .osu MD5 (required)
  NAGOYA_SOAK_WORKERS         concurrent submit workers (default 8)
  NAGOYA_SOAK_SUBMISSIONS     total distinct score submissions (default 16)
  NAGOYA_SOAK_DUPLICATE_RACE  concurrent PUTs for one token (default 8)
  NAGOYA_SOAK_REPLAYS         replay upload sessions (default 4)
  NAGOYA_SOAK_REPLAY_FRAMES   frames per replay session (default 12)
  NAGOYA_SOAK_TOKEN_TTL_SECS  optional; enables token-expiry check
  NAGOYA_SOAK_PID             optional server PID for RSS/FD sampling
  NAGOYA_SOAK_DATABASE_URL    optional PostgreSQL URL for connection count
  NAGOYA_SOAK_REPLAY_DIR      optional local replay directory for growth

Usage: python3 tools/client-lab/scripts/soak_test.py
"""
from __future__ import annotations

import base64
import hashlib
import json
import os
import random
import socket
import ssl
import struct
import subprocess
import sys
import threading
import time
import urllib.error
import urllib.parse
import urllib.request
from pathlib import Path

BASE = os.environ.get("NAGOYA_BASE_URL", "http://127.0.0.1:8080").rstrip("/")
USER = os.environ.get("NAGOYA_SOAK_USER", "")
PASSWORD = os.environ.get("NAGOYA_SOAK_PASSWORD", "")
BEATMAP_ID = os.environ.get("NAGOYA_SOAK_BEATMAP_ID", "")
BEATMAP_MD5 = os.environ.get("NAGOYA_SOAK_BEATMAP_MD5", "")
WORKERS = int(os.environ.get("NAGOYA_SOAK_WORKERS", "8"))
SUBMISSIONS = int(os.environ.get("NAGOYA_SOAK_SUBMISSIONS", "16"))
DUPLICATE_RACE = int(os.environ.get("NAGOYA_SOAK_DUPLICATE_RACE", "8"))
REPLAYS = int(os.environ.get("NAGOYA_SOAK_REPLAYS", "4"))
REPLAY_FRAMES = int(os.environ.get("NAGOYA_SOAK_REPLAY_FRAMES", "12"))
TOKEN_TTL = os.environ.get("NAGOYA_SOAK_TOKEN_TTL_SECS")
SERVER_PID = os.environ.get("NAGOYA_SOAK_PID", "")
DATABASE_URL = os.environ.get("NAGOYA_SOAK_DATABASE_URL", "")
REPLAY_DIR = os.environ.get("NAGOYA_SOAK_REPLAY_DIR", "")

SUBMIT_BODY = json.dumps({
    "passed": True,
    "total_score": 1_000_000,
    "accuracy": 1.0,
    "max_combo": 40,
    "rank": "X",
    "mods": [],
    "statistics": {"great": 40},
    "maximum_statistics": {"great": 40},
}).encode()


class Ext:
    def __init__(self, type_code: int, payload: bytes):
        self.type_code = type_code
        self.payload = payload


def mp_pack(value) -> bytes:
    if value is None:
        return b"\xc0"
    if value is True:
        return b"\xc3"
    if value is False:
        return b"\xc2"
    if isinstance(value, Ext):
        payload = value.payload
        if len(payload) == 8:
            return b"\xd7" + struct.pack(">b", value.type_code) + payload
        if len(payload) == 4:
            return b"\xd6" + struct.pack(">b", value.type_code) + payload
        if len(payload) == 16:
            return b"\xd8" + struct.pack(">b", value.type_code) + payload
        raise ValueError("unsupported extension length in soak encoder")
    if isinstance(value, bool):
        return b"\xc3" if value else b"\xc2"
    if isinstance(value, int):
        return b"\xd3" + struct.pack(">q", value)
    if isinstance(value, float):
        return b"\xcb" + struct.pack(">d", value)
    if isinstance(value, str):
        raw = value.encode("utf-8")
        if len(raw) <= 255:
            return b"\xd9" + bytes([len(raw)]) + raw
        return b"\xda" + struct.pack(">H", len(raw)) + raw
    if isinstance(value, (bytes, bytearray)):
        raw = bytes(value)
        return b"\xc5" + struct.pack(">H", len(raw)) + raw
    if isinstance(value, (list, tuple)):
        out = b"\xdc" + struct.pack(">H", len(value))
        return out + b"".join(mp_pack(item) for item in value)
    if isinstance(value, dict):
        out = b"\xde" + struct.pack(">H", len(value))
        for key, item in value.items():
            out += mp_pack(key) + mp_pack(item)
        return out
    raise TypeError(f"cannot MessagePack-encode {type(value)!r}")


def varint_frame(payload: bytes) -> bytes:
    length = len(payload)
    prefix = bytearray()
    while True:
        byte = length & 0x7F
        length >>= 7
        if length:
            prefix.append(byte | 0x80)
        else:
            prefix.append(byte)
            break
    return bytes(prefix) + payload


def read_varint(data: bytes, pos: int = 0) -> tuple[int, int]:
    value = 0
    shift = 0
    while True:
        byte = data[pos]
        pos += 1
        value |= (byte & 0x7F) << shift
        if not byte & 0x80:
            return value, pos
        shift += 7


class WebSocket:
    def __init__(self, url_path: str):
        parsed = urllib.parse.urlparse(BASE)
        secure = parsed.scheme == "https"
        host = parsed.hostname or "127.0.0.1"
        port = parsed.port or (443 if secure else 80)
        raw = socket.create_connection((host, port), timeout=15)
        if secure:
            raw = ssl.create_default_context().wrap_socket(raw, server_hostname=host)
        self.sock = raw
        key = base64.b64encode(os.urandom(16)).decode()
        req = (
            f"GET {url_path} HTTP/1.1\r\n"
            f"Host: {host}:{port}\r\n"
            "Upgrade: websocket\r\n"
            "Connection: Upgrade\r\n"
            f"Sec-WebSocket-Key: {key}\r\n"
            "Sec-WebSocket-Version: 13\r\n\r\n"
        )
        self.sock.sendall(req.encode())
        head = b""
        while b"\r\n\r\n" not in head:
            chunk = self.sock.recv(4096)
            if not chunk:
                raise RuntimeError("websocket handshake closed")
            head += chunk
        header, _, rest = head.partition(b"\r\n\r\n")
        if b" 101 " not in header.split(b"\r\n", 1)[0]:
            raise RuntimeError(f"websocket handshake failed: {header[:120]!r}")
        self.buffer = rest

    def close(self):
        try:
            self.sock.close()
        except OSError:
            pass

    def _recv_exact(self, n: int) -> bytes:
        while len(self.buffer) < n:
            chunk = self.sock.recv(65536)
            if not chunk:
                raise RuntimeError("websocket closed")
            self.buffer += chunk
        data, self.buffer = self.buffer[:n], self.buffer[n:]
        return data

    def send_binary(self, payload: bytes):
        mask = os.urandom(4)
        header = bytearray([0x82])
        length = len(payload)
        if length < 126:
            header.append(0x80 | length)
        elif length < 65536:
            header.append(0x80 | 126)
            header += struct.pack(">H", length)
        else:
            header.append(0x80 | 127)
            header += struct.pack(">Q", length)
        header += mask
        masked = bytes(b ^ mask[i % 4] for i, b in enumerate(payload))
        self.sock.sendall(bytes(header) + masked)

    def recv_binary(self) -> bytes:
        while True:
            first, second = self._recv_exact(2)
            opcode = first & 0x0F
            masked = bool(second & 0x80)
            length = second & 0x7F
            if length == 126:
                length = struct.unpack(">H", self._recv_exact(2))[0]
            elif length == 127:
                length = struct.unpack(">Q", self._recv_exact(8))[0]
            mask = self._recv_exact(4) if masked else b""
            payload = self._recv_exact(length)
            if masked:
                payload = bytes(b ^ mask[i % 4] for i, b in enumerate(payload))
            if opcode == 0x2:
                return payload
            if opcode == 0x8:
                raise RuntimeError("websocket server closed")
            if opcode in (0x9, 0xA):
                continue


class HubSession:
    def __init__(self, access_token: str):
        response = http_json(
            "POST",
            "/signalr/spectator/negotiate?negotiateVersion=1",
            headers={"Authorization": f"Bearer {access_token}"},
        )
        token = response["connectionToken"]
        query = urllib.parse.urlencode({"id": token, "access_token": access_token})
        self.ws = WebSocket(f"/signalr/spectator?{query}")
        self.ws.send_binary(b'{"protocol":"messagepack","version":1}\x1e')
        handshake = self.ws.recv_binary()
        if handshake != b"{}\x1e":
            raise RuntimeError(f"unexpected hub handshake: {handshake!r}")
        self.next_id = 1

    def close(self):
        self.ws.close()

    def invoke(self, target: str, arguments: list):
        invocation_id = str(self.next_id)
        self.next_id += 1
        message = [1, {}, invocation_id, target, arguments, []]
        self.ws.send_binary(varint_frame(mp_pack(message)))
        deadline = time.monotonic() + 10
        while time.monotonic() < deadline:
            payload = self.ws.recv_binary()
            length, pos = read_varint(payload)
            body = payload[pos:pos + length]
            # Minimal MessagePack completion decode for our own messages:
            # we only need to know whether the result kind was an error.
            value = mp_unpack(body)
            if isinstance(value, list) and len(value) >= 4 and value[0] == 3:
                if value[2] != invocation_id:
                    continue
                kind = value[3]
                if kind == 1:
                    return ("error", value[4] if len(value) > 4 else "")
                if kind == 3:
                    return ("value", value[4] if len(value) > 4 else None)
                return ("void", None)
        raise RuntimeError("hub invocation timed out")


def mp_unpack(data: bytes):
    value, pos = _mp_unpack_at(data, 0)
    return value


def _mp_unpack_at(data: bytes, pos: int):
    b = data[pos]
    pos += 1
    if b <= 0x7F:
        return b, pos
    if 0x80 <= b <= 0x8F:
        count = b & 0x0F
        out = {}
        for _ in range(count):
            k, pos = _mp_unpack_at(data, pos)
            v, pos = _mp_unpack_at(data, pos)
            out[k] = v
        return out, pos
    if 0x90 <= b <= 0x9F:
        count = b & 0x0F
        out = []
        for _ in range(count):
            v, pos = _mp_unpack_at(data, pos)
            out.append(v)
        return out, pos
    if 0xA0 <= b <= 0xBF:
        n = b & 0x1F
        return data[pos:pos + n].decode(), pos + n
    if b == 0xC0:
        return None, pos
    if b == 0xC2:
        return False, pos
    if b == 0xC3:
        return True, pos
    if b == 0xC4:
        n = data[pos]
        return data[pos + 1:pos + 1 + n], pos + 1 + n
    if b == 0xC5:
        n = struct.unpack(">H", data[pos:pos + 2])[0]
        return data[pos + 2:pos + 2 + n], pos + 2 + n
    if b == 0xCA:
        return struct.unpack(">f", data[pos:pos + 4])[0], pos + 4
    if b == 0xCB:
        return struct.unpack(">d", data[pos:pos + 8])[0], pos + 8
    if b == 0xCC:
        return data[pos], pos + 1
    if b == 0xCD:
        return struct.unpack(">H", data[pos:pos + 2])[0], pos + 2
    if b == 0xCE:
        return struct.unpack(">I", data[pos:pos + 4])[0], pos + 4
    if b == 0xCF:
        return struct.unpack(">Q", data[pos:pos + 8])[0], pos + 8
    if b == 0xD0:
        return struct.unpack(">b", data[pos:pos + 1])[0], pos + 1
    if b == 0xD1:
        return struct.unpack(">h", data[pos:pos + 2])[0], pos + 2
    if b == 0xD2:
        return struct.unpack(">i", data[pos:pos + 4])[0], pos + 4
    if b == 0xD3:
        return struct.unpack(">q", data[pos:pos + 8])[0], pos + 8
    if b in (0xD4, 0xD5, 0xD6, 0xD7, 0xD8):
        n = {0xD4: 1, 0xD5: 2, 0xD6: 4, 0xD7: 8, 0xD8: 16}[b]
        return data[pos:pos + 1 + n], pos + 1 + n
    if b == 0xD9:
        n = data[pos]
        return data[pos + 1:pos + 1 + n].decode(), pos + 1 + n
    if b == 0xDA:
        n = struct.unpack(">H", data[pos:pos + 2])[0]
        return data[pos + 2:pos + 2 + n].decode(), pos + 2 + n
    if b == 0xDC:
        n = struct.unpack(">H", data[pos:pos + 2])[0]
        pos += 2
        out = []
        for _ in range(n):
            v, pos = _mp_unpack_at(data, pos)
            out.append(v)
        return out, pos
    if b == 0xDD:
        n = struct.unpack(">I", data[pos:pos + 4])[0]
        pos += 4
        out = []
        for _ in range(n):
            v, pos = _mp_unpack_at(data, pos)
            out.append(v)
        return out, pos
    if b == 0xDE:
        n = struct.unpack(">H", data[pos:pos + 2])[0]
        pos += 2
        out = {}
        for _ in range(n):
            k, pos = _mp_unpack_at(data, pos)
            v, pos = _mp_unpack_at(data, pos)
            out[k] = v
        return out, pos
    if b == 0xDF:
        n = struct.unpack(">I", data[pos:pos + 4])[0]
        pos += 4
        out = {}
        for _ in range(n):
            k, pos = _mp_unpack_at(data, pos)
            v, pos = _mp_unpack_at(data, pos)
            out[k] = v
        return out, pos
    if b >= 0xE0:
        return b - 256, pos
    raise ValueError(f"unsupported msgpack byte {b:#x}")


def http_raw(method: str, path: str, data: bytes | None = None,
             headers: dict | None = None) -> tuple[int, bytes, dict]:
    url = BASE + path
    req = urllib.request.Request(url, data=data, headers=headers or {}, method=method)
    try:
        with urllib.request.urlopen(req, timeout=30) as resp:
            return resp.status, resp.read(), dict(resp.headers)
    except urllib.error.HTTPError as exc:
        return exc.code, exc.read(), dict(exc.headers)


def http_json(method: str, path: str, data: bytes | None = None,
              headers: dict | None = None) -> dict:
    code, body, _ = http_raw(method, path, data, headers)
    if code >= 400:
        raise RuntimeError(f"{method} {path} -> HTTP {code}: {body[:200]!r}")
    return json.loads(body)


def login() -> str:
    form = urllib.parse.urlencode({
        "grant_type": "password", "client_id": "5", "client_secret": "x",
        "username": USER, "password": PASSWORD, "scope": "*",
    }).encode()
    return http_json("POST", "/oauth/token", form,
                     {"Content-Type": "application/x-www-form-urlencoded"})["access_token"]


def create_token(access: str) -> int:
    form = urllib.parse.urlencode({
        "version_hash": "soak", "beatmap_hash": BEATMAP_MD5, "ruleset_id": "0",
    }).encode()
    body = http_json("POST", f"/api/v2/beatmaps/{BEATMAP_ID}/solo/scores", form,
                     {"Authorization": f"Bearer {access}",
                      "Content-Type": "application/x-www-form-urlencoded"})
    return int(body["id"])


def submit(access: str, token: int) -> tuple[int, dict | None]:
    code, body, _ = http_raw(
        "PUT", f"/api/v2/beatmaps/{BEATMAP_ID}/solo/scores/{token}", SUBMIT_BODY,
        {"Authorization": f"Bearer {access}", "Content-Type": "application/json"},
    )
    try:
        return code, json.loads(body)
    except Exception:
        return code, None


def frame_header() -> list:
    return [
        1_000_000, 100.0, 40, 40,
        {5: 40},
        [12_000.0, 12_000.0, 40, 0.0, 0.0],
        [Ext(-1, bytes.fromhex("3eec85406b279bb5")), 0],
        [],
        1_000_000,
        [],
    ]


def playing_state() -> list:
    return [int(BEATMAP_ID), 0, [], 1, {5: 40}]


def upload_replay(access: str, frames_count: int, drop_after_frames: bool = False) -> dict:
    token = create_token(access)
    hub = HubSession(access)
    try:
        kind, result = hub.invoke("BeginPlaySessionV2", [token, playing_state()])
        if kind == "error":
            raise RuntimeError(f"BeginPlaySessionV2 failed: {result}")
        frames = []
        for i in range(frames_count):
            x = 64 + i * 4
            y = 192
            frames.append([float(1000 + i * 50), float(x), float(y), 1 if i % 2 == 0 else 0])
            if len(frames) >= 4 or i == frames_count - 1:
                hub.invoke("SendFrameDataV2", [
                    token, [[*frame_header()], frames],
                ])
                frames = []
                if drop_after_frames:
                    hub.close()
                    return {"token": token}
        code, body = submit(access, token)
        if code != 200:
            raise RuntimeError(f"score submit failed HTTP {code}: {body}")
        score_id = int(body["id"])
        kind, result = hub.invoke("EndPlaySessionV2", [token, 3])
        if kind == "error":
            raise RuntimeError(f"EndPlaySessionV2 failed: {result}")
        return {"token": token, "score_id": score_id}
    finally:
        hub.close()


def process_rss_bytes(pid: str) -> int | None:
    if not pid:
        return None
    try:
        status = Path(f"/proc/{pid}/status")
        if status.is_file():
            for line in status.read_text().splitlines():
                if line.startswith("VmRSS:"):
                    return int(line.split()[1]) * 1024
        out = subprocess.run(["ps", "-o", "rss=", "-p", pid],
                             capture_output=True, text=True, timeout=5).stdout.strip()
        return int(out) * 1024 if out else None
    except Exception:
        return None


def process_fds(pid: str) -> int | None:
    if not pid:
        return None
    try:
        fd_dir = Path(f"/proc/{pid}/fd")
        if fd_dir.is_dir():
            return len(list(fd_dir.iterdir()))
        out = subprocess.run(["lsof", "-p", pid], capture_output=True, text=True,
                             timeout=10).stdout.splitlines()
        return max(0, len(out) - 1)
    except Exception:
        return None


def db_connections() -> int | None:
    if not DATABASE_URL:
        return None
    try:
        out = subprocess.run(
            ["psql", DATABASE_URL, "-tAc",
             "SELECT count(*) FROM pg_stat_activity WHERE datname = current_database()"],
            capture_output=True, text=True, timeout=10,
        )
        return int(out.stdout.strip()) if out.returncode == 0 else None
    except Exception:
        return None


def replay_dir_stats() -> dict | None:
    if not REPLAY_DIR:
        return None
    root = Path(REPLAY_DIR)
    if not root.is_dir():
        return {"files": 0, "bytes": 0}
    files = [p for p in root.iterdir() if p.is_file() and not p.name.startswith(".")]
    return {"files": len(files), "bytes": sum(p.stat().st_size for p in files)}


def sample() -> dict:
    return {
        "ts": time.time(),
        "rss_bytes": process_rss_bytes(SERVER_PID),
        "fds": process_fds(SERVER_PID),
        "db_connections": db_connections(),
        "replay_dir": replay_dir_stats(),
    }


def main() -> int:
    if not all([USER, PASSWORD, BEATMAP_ID, BEATMAP_MD5]):
        sys.exit("set NAGOYA_SOAK_USER/PASSWORD/BEATMAP_ID/BEATMAP_MD5")
    report = {"config": {
        "workers": WORKERS, "submissions": SUBMISSIONS,
        "duplicate_race": DUPLICATE_RACE, "replays": REPLAYS,
        "replay_frames": REPLAY_FRAMES,
    }, "samples": [], "checks": {}, "errors": []}
    try:
        access = login()
    except Exception as exc:
        sys.exit(f"initial login failed: {exc}")
    report["samples"].append({"phase": "start", **sample()})

    # 1. Concurrent distinct score submissions.
    tokens = [create_token(access) for _ in range(SUBMISSIONS)]
    results = [None] * len(tokens)
    errors = []
    start = time.perf_counter()

    def submit_one(index: int):
        try:
            results[index] = submit(access, tokens[index])
        except Exception as exc:
            errors.append(f"submit {index}: {exc}")

    threads = []
    for i in range(len(tokens)):
        t = threading.Thread(target=submit_one, args=(i,))
        threads.append(t)
        if len(threads) >= WORKERS:
            for th in threads:
                th.start()
            for th in threads:
                th.join()
            threads = []
    for th in threads:
        th.start()
    for th in threads:
        th.join()
    elapsed = time.perf_counter() - start
    ok_ids = [body["id"] for code, body in results if code == 200 and body and "id" in body]
    report["checks"]["concurrent_submissions"] = {
        "workers": WORKERS,
        "submissions": SUBMISSIONS,
        "elapsed_secs": round(elapsed, 3),
        "ok": len(ok_ids),
        "unique_ids": len(set(ok_ids)),
        "errors": errors[:5],
        "pass": len(ok_ids) == SUBMISSIONS and len(set(ok_ids)) == SUBMISSIONS,
    }

    # 2. Concurrent duplicate-token idempotency race.
    race_token = create_token(access)
    race_results = [None] * DUPLICATE_RACE
    race_errors = []

    def submit_race(index: int):
        try:
            race_results[index] = submit(access, race_token)
        except Exception as exc:
            race_errors.append(str(exc))

    race_threads = [threading.Thread(target=submit_race, args=(i,))
                    for i in range(DUPLICATE_RACE)]
    for th in race_threads:
        th.start()
    for th in race_threads:
        th.join()
    race_ids = [body["id"] for code, body in race_results
                if code == 200 and body and "id" in body]
    report["checks"]["concurrent_duplicate_race"] = {
        "concurrent_requests": DUPLICATE_RACE,
        "ok": len(race_ids),
        "unique_ids": len(set(race_ids)),
        "errors": race_errors[:5],
        "pass": len(race_ids) == DUPLICATE_RACE and len(set(race_ids)) == 1,
    }
    report["samples"].append({"phase": "after_scores", **sample()})

    # 3. Replay upload + storage growth + download retrieval.
    replay_results = []
    before_dir = replay_dir_stats()
    for i in range(REPLAYS):
        try:
            uploaded = upload_replay(access, REPLAY_FRAMES)
            code, data, _ = http_raw(
                "GET", f"/api/v2/scores/{uploaded['score_id']}/download",
                headers={"Authorization": f"Bearer {access}"},
            )
            replay_results.append({
                "score_id": uploaded["score_id"],
                "download_status": code,
                "bytes": len(data),
                "osr_magic_ok": len(data) >= 5 and data[0] == 0
                and data[1:5] == struct.pack("<i", 30_000_019),
                "pass": code == 200 and len(data) > 32,
            })
        except Exception as exc:
            replay_results.append({"pass": False, "error": str(exc)})
    after_dir = replay_dir_stats()
    report["checks"]["replay_uploads"] = {
        "attempted": REPLAYS,
        "results": replay_results,
        "replay_dir_before": before_dir,
        "replay_dir_after": after_dir,
        "pass": all(item.get("pass") for item in replay_results)
        if replay_results else False,
    }
    report["samples"].append({"phase": "after_replays", **sample()})

    # 4. Reconnection: drop the WebSocket mid-session; a fresh connection
    # must still upload the same token and persist the replay.
    try:
        token = upload_replay(access, 4, drop_after_frames=True)["token"]
        hub = HubSession(access)
        try:
            kind, _ = hub.invoke("BeginPlaySessionV2", [token, playing_state()])
            if kind == "error":
                raise RuntimeError("reconnect begin failed")
            frames = [[float(1000 + i * 50), 128.0, 128.0, 1] for i in range(4)]
            hub.invoke("SendFrameDataV2", [token, [frame_header(), frames]])
            code, body = submit(access, token)
            score_id = int(body["id"]) if body else -1
            kind, _ = hub.invoke("EndPlaySessionV2", [token, 3])
            code, data, _ = http_raw(
                "GET", f"/api/v2/scores/{score_id}/download",
                headers={"Authorization": f"Bearer {access}"},
            )
            report["checks"]["reconnect_upload"] = {
                "pass": code == 200 and len(data) > 32 and kind != "error",
                "score_id": score_id, "download_status": code, "bytes": len(data),
            }
        finally:
            hub.close()
    except Exception as exc:
        report["checks"]["reconnect_upload"] = {"pass": False, "error": str(exc)}

    # 5. Score token expiration (requires server configured with matching TTL).
    if TOKEN_TTL:
        ttl = float(TOKEN_TTL)
        token = create_token(access)
        time.sleep(ttl + 1.0)
        code, body = submit(access, token)
        report["checks"]["token_expiration"] = {
            "ttl_secs": ttl,
            "submit_status": code,
            "pass": code == 404,
        }
    else:
        report["checks"]["token_expiration"] = {
            "status": "NOT TESTED",
            "detail": "set NAGOYA_SOAK_TOKEN_TTL_SECS to match server TTL",
        }

    # 6. Long-run idle / polling loop (bounded by NAGOYA_SOAK_IDLE_SECS).
    idle_secs = float(os.environ.get("NAGOYA_SOAK_IDLE_SECS", "0"))
    if idle_secs > 0:
        deadline = time.monotonic() + idle_secs
        polls = 0
        while time.monotonic() < deadline:
            code, _, _ = http_raw("GET", "/api/v2/me",
                                  headers={"Authorization": f"Bearer {access}"})
            polls += 1
            if code != 200:
                errors.append(f"idle poll HTTP {code}")
            time.sleep(1.0)
        report["checks"]["idle_polling"] = {"seconds": idle_secs, "polls": polls,
                                            "errors": len(errors)}
    report["samples"].append({"phase": "end", **sample()})
    passed = all(
        check.get("pass") for check in report["checks"].values()
        if isinstance(check, dict) and "pass" in check
    )
    report["pass"] = passed
    print(json.dumps(report, indent=2, sort_keys=True))
    return 0 if passed else 1


if __name__ == "__main__":
    sys.exit(main())
