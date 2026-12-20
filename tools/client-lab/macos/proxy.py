#!/usr/bin/env python3
"""Native macOS laboratory HTTP/TLS proxy with structured observability.

Listens on a lab-only port (published on 127.0.0.1:443 by Docker/OrbStack
when running in the macOS lab); terminates TLS with the laboratory CA
certificate; routes only the client's documented `-devserver localhost`
subdomains to the Nagoya upstream; and writes a redacted JSON-lines trace.

Observability:
- timestamped HTTP requests/responses with correlation IDs and timing
- Bancho packet framing summaries (client/server packet IDs and names)
- sanitized packet fixtures saved per correlation ID on request
- TLS version/cipher diagnostics
- connection failures and timeouts
- redaction of credentials, session tokens and headers by default

Security/lab rules:
- never disables TLS verification (the client validates the lab CA,
  trusted only in the isolated Wine prefix)
- never intercepts unrelated traffic: non-lab hosts are rejected locally
  and never forwarded
- password digests (`POST /` login body) and `osu-token`/`cho-token`/
  cookie/authorization headers are never written to trace/fixture files.

Stdlib only. Laboratory tooling, not a production component.
"""

from __future__ import annotations

import argparse
import base64
import json
import os
import re
import socket
import ssl
import struct
import sys
import threading
import time
import uuid

CLIENT_PACKETS = {
    0: "CHANGE_ACTION",
    1: "SEND_PUBLIC_MESSAGE",
    2: "LOGOUT",
    3: "REQUEST_STATUS_UPDATE",
    4: "PING",
    16: "START_SPECTATING",
    17: "STOP_SPECTATING",
    18: "SPECTATE_FRAMES",
    25: "SEND_PRIVATE_MESSAGE",
    63: "CHANNEL_JOIN",
    68: "BEATMAP_INFO_REQUEST",
    73: "FRIEND_ADD",
    74: "FRIEND_REMOVE",
    78: "CHANNEL_PART",
    79: "RECEIVE_UPDATES",
    82: "SET_AWAY_MESSAGE",
    84: "IRC_ONLY",
    85: "USER_STATS_REQUEST",
    97: "USER_PRESENCE_REQUEST",
    98: "USER_PRESENCE_REQUEST_ALL",
    99: "TOGGLE_BLOCK_NON_FRIEND_DMS",
}

SERVER_PACKETS = {
    5: "USER_ID",
    7: "SEND_MESSAGE",
    8: "PONG",
    9: "HANDLE_IRC_CHANGE_USERNAME",
    10: "HANDLE_IRC_QUIT",
    11: "USER_STATS",
    12: "USER_LOGOUT",
    13: "SPECTATOR_JOINED",
    14: "SPECTATOR_LEFT",
    15: "SPECTATE_FRAMES",
    19: "VERSION_UPDATE",
    22: "SPECTATOR_CANT_SPECTATE",
    23: "GET_ATTENTION",
    24: "NOTIFICATION",
    29: "PART_LOBBY",
    30: "JOIN_LOBBY",
    31: "CREATE_MATCH",
    32: "JOIN_MATCH",
    33: "PART_MATCH",
    34: "TOGGLE_BLOCK_NON_FRIEND_DMS",
    36: "MATCH_JOIN_SUCCESS",
    37: "MATCH_JOIN_FAIL",
    38: "MATCH_CHANGE_SLOT",
    39: "MATCH_READY",
    40: "MATCH_LOCK",
    41: "MATCH_CHANGE_SETTINGS",
    42: "FELLOW_SPECTATOR_JOINED",
    43: "FELLOW_SPECTATOR_LEFT",
    44: "MATCH_START",
    45: "ALL_PLAYERS_LOADED",
    46: "MATCH_START",
    47: "MATCH_SCORE_UPDATE",
    48: "MATCH_SCORE_UPDATE",
    49: "MATCH_COMPLETE",
    50: "MATCH_TRANSFER_HOST",
    51: "MATCH_CHANGE_MODS",
    52: "MATCH_LOAD_COMPLETE",
    53: "MATCH_ALL_PLAYERS_LOADED",
    54: "MATCH_NO_BEATMAP",
    55: "MATCH_NOT_READY",
    56: "MATCH_FAILED",
    57: "MATCH_PLAYER_FAILED",
    58: "MATCH_COMPLETE",
    59: "MATCH_HAS_BEATMAP",
    60: "MATCH_SKIP_REQUEST",
    61: "MATCH_SKIP",
    62: "UNAUTHORIZED",
    63: "CHANNEL_JOIN",
    64: "CHANNEL_JOIN_SUCCESS",
    65: "CHANNEL_INFO",
    66: "CHANNEL_KICK",
    67: "CHANNEL_AUTO_JOIN",
    68: "CHANNEL_KICK",
    69: "BEATMAP_INFO_REPLY",
    70: "MATCH_TRANSFER_HOST",
    71: "PRIVILEGES",
    72: "FRIENDS_LIST",
    73: "FRIEND_ADD",
    74: "FRIEND_REMOVE",
    75: "PROTOCOL_VERSION",
    76: "MAIN_MENU_ICON",
    77: "MATCH_CHANGE_TEAM",
    78: "CHANNEL_PART",
    79: "RECEIVE_UPDATES",
    80: "MONITOR",
    81: "MATCH_PLAYER_SKIPPED",
    82: "SET_AWAY_MESSAGE",
    83: "USER_PRESENCE",
    84: "IRC_ONLY",
    85: "USER_STATS_REQUEST",
    86: "RESTART",
    87: "MATCH_INVITE",
    88: "MATCH_INVITE",
    89: "CHANNEL_INFO_END",
    90: "MATCH_CHANGE_PASSWORD",
    91: "MATCH_CHANGE_PASSWORD",
    92: "SILENCE_END",
    93: "TOURNAMENT_MATCH_INFO_REQUEST",
    97: "USER_PRESENCE_REQUEST",
    98: "USER_PRESENCE_REQUEST_ALL",
    99: "TOGGLE_BLOCK_NON_FRIEND_DMS",
    100: "USER_DM_BLOCKED",
    101: "TARGET_SILENCED",
    102: "VERSION_UPDATE_FORCED",
    103: "SWITCH_SERVER",
    104: "ACCOUNT_RESTRICTED",
    105: "RTX",
    106: "MATCH_ABORT",
    107: "SWITCH_TOURNAMENT_SERVER",
}

ALLOWED_HOSTS = {
    "localhost",
    "c.localhost",
    "osu.localhost",
    "a.localhost",
    "b.localhost",
    "ce.localhost",
    "assets.localhost",
    "s.localhost",
    "i.localhost",
    "api.localhost",
}
for _n in range(1, 8):
    ALLOWED_HOSTS.add(f"c{_n}.localhost")

REDACTED = "<redacted>"
SENSITIVE_HEADERS = {
    "osu-token",
    "cho-token",
    "authorization",
    "cookie",
    "set-cookie",
    "proxy-authorization",
}
SENSITIVE_QUERY_KEYS = re.compile(
    r"(password|passwd|pwd|pass|token|secret|credential|session|^(?:u|us|h|ha|p|ch)$)",
    re.IGNORECASE,
)
MAX_CAPTURE_BYTES = 64 * 1024
DEFAULT_MAX_TRACE_BYTES = 64 * 1024 * 1024

HOP_BY_HOP = {
    "host",
    "connection",
    "content-length",
    "keep-alive",
    "proxy-authenticate",
    "proxy-authorization",
    "te",
    "trailer",
    "transfer-encoding",
    "upgrade",
}


def utc_now() -> str:
    return time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime())


def redact_query(path: str) -> str:
    if "?" not in path:
        return path
    base, query = path.split("?", 1)
    parts = []
    for piece in query.split("&"):
        if "=" in piece:
            key, _ = piece.split("=", 1)
            if SENSITIVE_QUERY_KEYS.search(key):
                parts.append(f"{key}={REDACTED}")
                continue
        parts.append(piece)
    return base + "?" + "&".join(parts)


def sanitize_headers(headers: dict[str, str]) -> dict[str, str]:
    out = {}
    for k, v in headers.items():
        if k.lower() in SENSITIVE_HEADERS:
            out[k] = REDACTED
        else:
            out[k] = v
    return out


def decode_bancho_packets(data: bytes, direction: str) -> tuple[list[dict], bool]:
    """Decode Bancho 7-byte framed packets.

    Returns (packets, complete). `complete` is False when the buffer is
    truncated or malformed; partial packet IDs before the fault are kept.
    """
    table = CLIENT_PACKETS if direction == "client" else SERVER_PACKETS
    packets: list[dict] = []
    i = 0
    n = len(data)
    if n == 0:
        return packets, True
    while i < n:
        if n - i < 7:
            return packets, False
        packet_id, pad, length = struct.unpack_from("<HBI", data, i)
        if pad != 0:
            return packets, False
        start = i + 7
        end = start + length
        if end > n:
            return packets, False
        record = {
            "id": packet_id,
            "name": table.get(packet_id, "UNKNOWN"),
            "payload_len": length,
            "payload_sha256_prefix": _sha_prefix(data[start:end]),
        }
        payload = data[start:end]
        if direction == "server" and packet_id == 5 and length >= 4:
            record["user_id"] = struct.unpack_from("<i", payload, 0)[0]
        elif direction == "server" and packet_id in (71, 75, 86) and length >= 4:
            record["value"] = struct.unpack_from("<i", payload, 0)[0]
        elif direction == "server" and packet_id == 11 and length >= 1:
            # USER_STATS: i32 user_id, u8 action, string info_text, ...
            if length >= 5:
                record["user_id"] = struct.unpack_from("<i", payload, 0)[0]
                record["action"] = payload[4]
                info, off = _read_osu_string(payload, 5)
                if info is not None:
                    record["info_text"] = info[:120]
        elif direction == "server" and packet_id == 83 and length >= 5:
            # USER_PRESENCE: i32 user_id, string username, ...
            record["user_id"] = struct.unpack_from("<i", payload, 0)[0]
            username, _off = _read_osu_string(payload, 4)
            if username is not None:
                record["username"] = username[:64]
        elif direction == "server" and packet_id == 12 and length >= 1:
            record["user_id"] = struct.unpack_from("<i", payload, 0)[0] if length >= 4 else None
        elif direction == "server" and packet_id == 24:
            text = _decode_osu_string(payload)
            if text is not None:
                record["text"] = text[:200]
        elif direction == "server" and packet_id == 7:
            msg = _decode_message(payload)
            if msg is not None:
                record.update(msg)
        packets.append(record)
        i = end
    return packets, True


def _read_osu_string(data: bytes, offset: int) -> tuple[str, int] | None:
    if offset >= len(data):
        return None
    if data[offset] == 0:
        return "", offset + 1
    if data[offset] != 0x0B:
        return None
    length = 0
    shift = 0
    i = offset + 1
    while i < len(data):
        b = data[i]
        length |= (b & 0x7F) << shift
        i += 1
        if not (b & 0x80):
            break
        shift += 7
        if shift > 28:
            return None
    if i + length > len(data):
        return None
    try:
        text = data[i : i + length].decode("utf-8")
    except UnicodeDecodeError:
        return None
    return text, i + length


def _decode_message(payload: bytes) -> dict | None:
    offset = 0
    fields = {}
    for name in ("sender", "text", "recipient"):
        decoded = _read_osu_string(payload, offset)
        if decoded is None:
            return None
        fields[name], offset = decoded
    if offset + 4 <= len(payload):
        fields["sender_id"] = struct.unpack_from("<i", payload, offset)[0]
    return fields


def _decode_osu_string(payload: bytes) -> str | None:
    decoded = _read_osu_string(payload, 0)
    return decoded[0] if decoded is not None and decoded[1] == len(payload) else None


def login_request_metadata(body: bytes) -> dict:
    """Non-sensitive shape of a login body (never the credential digest)."""
    import hashlib

    lines = body.decode("utf-8", errors="replace").splitlines()
    meta = {"present": True, "fields": len(lines)}
    if lines:
        meta["username_len"] = len(lines[0])
        meta["username_sha256_prefix"] = hashlib.sha256(lines[0].encode()).hexdigest()[:12]
    if len(lines) > 1:
        digest = lines[1]
        meta["digest_len"] = len(digest)
        meta["digest_is_lower_hex32"] = bool(re.fullmatch(r"[0-9a-f]{32}", digest))
    if len(lines) > 2:
        client_data = lines[2]
        parts = client_data.split("|")
        meta["client_data_field_count"] = len(parts)
        meta["version_field"] = parts[0][:120]
        if len(parts) > 1:
            meta["utc_offset_field"] = parts[1][:20]
        if len(parts) > 2:
            meta["display_city_field"] = parts[2][:10]
        if len(parts) > 3:
            hashes = parts[3]
            hash_parts = hashes[:-1].split(":") if hashes.endswith(":") else hashes.split(":")
            meta["hash_trailing_colon"] = hashes.endswith(":")
            meta["hash_field_count"] = len(hash_parts)
            meta["hash_field_lengths"] = [len(p) for p in hash_parts]
        if len(parts) > 4:
            meta["pm_private_field"] = parts[4][:10]
            meta["extra_pipe_fields"] = len(parts) - 5
    return meta


def _sha_prefix(payload: bytes) -> str:
    import hashlib

    return hashlib.sha256(payload).hexdigest()[:12]


def looks_like_login_body(body: bytes) -> bool:
    """Stable login bodies are plaintext lines, not framed packets."""
    if not body or body[0] == 0:
        return False
    if not body.endswith(b"\n"):
        return False
    try:
        text = body.decode("utf-8")
    except UnicodeDecodeError:
        return False
    lines = text.splitlines()
    if len(lines) < 3:
        return False
    return all("\x00" not in line for line in lines) and "|" in lines[2]


def sanitize_fixture(
    method: str,
    host: str,
    path: str,
    req_body: bytes,
    resp_body: bytes,
    response_headers: dict[str, str],
) -> dict:
    """Build a fixture descriptor. Login bodies are represented by a
    redacted placeholder, never raw credential material."""
    fixture: dict = {
        "method": method,
        "host": host,
        "path": redact_query(path),
        "response_status": response_headers.get("__status__"),
    }
    if looks_like_login_body(req_body):
        fixture["request_login"] = {
            "redacted": True,
            "fields": len(req_body.splitlines()),
        }
    elif req_body:
        fixture["request_hex"] = req_body[:MAX_CAPTURE_BYTES].hex()
    if resp_body:
        fixture["response_hex"] = resp_body[:MAX_CAPTURE_BYTES].hex()
    return fixture


class TraceWriter:
    def __init__(self, path: str, max_bytes: int = DEFAULT_MAX_TRACE_BYTES):
        self.path = path
        self.max_bytes = max_bytes
        self.lock = threading.Lock()
        os.makedirs(os.path.dirname(path) or ".", exist_ok=True)

    def write(self, record: dict) -> None:
        record = {"ts": utc_now(), **record}
        line = json.dumps(record, sort_keys=True)
        with self.lock:
            try:
                if os.path.exists(self.path) and os.path.getsize(self.path) >= self.max_bytes:
                    rotated = self.path + ".1"
                    try:
                        os.replace(self.path, rotated)
                    except OSError:
                        pass
                with open(self.path, "a", encoding="utf-8") as f:
                    f.write(line + "\n")
            except OSError:
                pass


class FixtureWriter:
    def __init__(self, directory: str):
        self.directory = directory
        if directory:
            os.makedirs(directory, exist_ok=True)
        self.lock = threading.Lock()

    def write(self, correlation_id: str, fixture: dict) -> None:
        if not self.directory:
            return
        with self.lock:
            path = os.path.join(self.directory, f"{correlation_id}.json")
            with open(path, "w", encoding="utf-8") as f:
                json.dump(fixture, f, indent=2, sort_keys=True)


class ProxyConfig:
    def __init__(self, args: argparse.Namespace):
        self.listen_host = args.listen_host
        self.listen_port = args.listen_port
        self.upstream_host = args.upstream_host
        self.upstream_port = args.upstream_port
        self.cert = args.cert
        self.key = args.key
        self.trace_path = args.trace
        self.fixture_dir = args.fixtures
        self.timeout = args.timeout
        self.max_trace_bytes = args.max_trace_bytes


class LabProxyServer:
    def __init__(self, config: ProxyConfig):
        self.config = config
        self.trace = TraceWriter(config.trace_path, config.max_trace_bytes)
        self.fixtures = FixtureWriter(config.fixture_dir)
        self.context = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
        self.context.load_cert_chain(config.cert, config.key)
        self.context.minimum_version = ssl.TLSVersion.TLSv1_2
        # Wine 11.19's GnuTLS SslStream implementation fails to decrypt
        # TLS 1.3 handshakes with this proxy; osu!stable itself uses TLS 1.2.
        self.context.maximum_version = ssl.TLSVersion.TLSv1_2
        self.context.set_servername_callback(self._on_sni)
        self.sock = socket.socket(socket.AF_INET, socket.SOCK_STREAM)
        self.sock.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)

    def _on_sni(self, sslobj, server_name, _ctx):
        try:
            peer = sslobj.getpeername()
        except OSError:
            peer = None
        self.trace.write(
            {
                "type": "tls_client_hello",
                "server_name": server_name or "",
                "peer": f"{peer[0]}:{peer[1]}" if peer else None,
            }
        )

    def serve_forever(self) -> None:
        self.sock.bind((self.config.listen_host, self.config.listen_port))
        self.sock.listen(64)
        self.trace.write(
            {
                "type": "proxy_started",
                "listen": f"{self.config.listen_host}:{self.config.listen_port}",
                "upstream": f"{self.config.upstream_host}:{self.config.upstream_port}",
            }
        )
        print(
            f"lab proxy listening on {self.config.listen_host}:{self.config.listen_port} "
            f"-> {self.config.upstream_host}:{self.config.upstream_port}",
            flush=True,
        )
        while True:
            try:
                conn, addr = self.sock.accept()
            except OSError:
                break
            threading.Thread(target=self._handle_conn, args=(conn, addr), daemon=True).start()

    def _handle_conn(self, raw: socket.socket, addr) -> None:
        tls = None
        try:
            raw.settimeout(self.config.timeout)
            try:
                tls = self.context.wrap_socket(raw, server_side=True)
            except ssl.SSLError as exc:
                self.trace.write(
                    {
                        "type": "tls_error",
                        "peer": f"{addr[0]}:{addr[1]}",
                        "error": str(exc),
                        "reason": getattr(exc, "reason", None),
                    }
                )
                return
            version = tls.version()
            cipher = tls.cipher()
            self.trace.write(
                {
                    "type": "tls_established",
                    "peer": f"{addr[0]}:{addr[1]}",
                    "tls_version": version,
                    "cipher": cipher[0] if cipher else None,
                }
            )
            self._serve_http(tls, addr)
        except ssl.SSLError as exc:
            self.trace.write(
                {
                    "type": "tls_error",
                    "peer": f"{addr[0]}:{addr[1]}",
                    "error": str(exc),
                }
            )
        except Exception as exc:  # defensive: never crash server thread silently
            self.trace.write(
                {
                    "type": "connection_error",
                    "peer": f"{addr[0]}:{addr[1]}",
                    "error": f"{type(exc).__name__}: {exc}",
                }
            )
        finally:
            try:
                if tls is not None:
                    tls.close()
                else:
                    raw.close()
            except OSError:
                pass

    def _read_request(self, sock: socket.socket):
        buf = b""
        while b"\r\n\r\n" not in buf:
            chunk = sock.recv(4096)
            if not chunk:
                return None
            buf += chunk
            if len(buf) > 128 * 1024:
                raise ValueError("request header too large")
        head, rest = buf.split(b"\r\n\r\n", 1)
        lines = head.decode("latin-1").split("\r\n")
        request_line = lines[0]
        try:
            method, target, version = request_line.split(" ", 2)
        except ValueError as exc:
            raise ValueError("malformed request line") from exc
        headers: dict[str, str] = {}
        for line in lines[1:]:
            if ":" in line:
                k, v = line.split(":", 1)
                headers[k.strip()] = v.strip()
        length = int(headers.get("Content-Length", "0") or "0")
        if length < 0 or length > 32 * 1024 * 1024:
            raise ValueError("invalid content length")
        body = rest
        while len(body) < length:
            chunk = sock.recv(min(65536, length - len(body)))
            if not chunk:
                break
            body += chunk
        if len(body) > length:
            # Extra bytes belong to a pipelined request; keep them? The
            # client is not expected to pipeline; reject safely.
            raise ValueError("unexpected pipelined request bytes")
        return method, target, version, headers, body[:length]

    def _serve_http(self, tls: ssl.SSLSocket, addr) -> None:
        tls.settimeout(self.config.timeout)
        while True:
            try:
                req = self._read_request(tls)
            except socket.timeout:
                return
            except ConnectionError:
                return
            except ValueError as exc:
                self.trace.write({"type": "client_request_error", "error": str(exc)})
                return
            if req is None:
                return
            method, target, version, headers, body = req
            if not self._handle_request(tls, method, target, version, headers, body):
                return

    def _handle_request(
        self,
        sock: socket.socket,
        method: str,
        target: str,
        version: str,
        headers: dict[str, str],
        body: bytes,
    ) -> bool:
        correlation_id = uuid.uuid4().hex[:12]
        started = time.monotonic()
        host_raw = headers.get("Host", "")
        host = host_raw.split(":")[0].lower()
        safe_path = redact_query(target)
        record = {
            "type": "http_request",
            "correlation_id": correlation_id,
            "method": method,
            "host": host,
            "path": safe_path,
            "request_bytes": len(body),
            "headers": sanitize_headers(headers),
        }
        if not host or host not in ALLOWED_HOSTS:
            self.trace.write({**record, "type": "route_rejected", "status": 421})
            self._send_response(
                sock,
                421,
                b"lab proxy: unknown host\n",
                {"Content-Type": "text/plain"},
            )
            return False
        if headers.get("Upgrade", "").lower() == "websocket":
            self._tunnel_websocket(sock, method, target, host, headers, body, correlation_id)
            return False
        if body and not looks_like_login_body(body):
            packets, complete = decode_bancho_packets(body, "client")
            record["bancho_client_packets"] = packets
            record["bancho_client_framing_complete"] = complete
        elif body:
            record["login_request"] = login_request_metadata(body)
        self.trace.write({**record, "type": "http_request"})
        try:
            upstream = socket.create_connection(
                (self.config.upstream_host, self.config.upstream_port),
                timeout=self.config.timeout,
            )
        except OSError as exc:
            self.trace.write(
                {
                    **record,
                    "type": "upstream_connect_error",
                    "error": str(exc),
                    "duration_ms": round((time.monotonic() - started) * 1000, 2),
                }
            )
            self._send_response(
                sock,
                502,
                b"lab proxy: upstream unavailable\n",
                {"Content-Type": "text/plain"},
            )
            return False
        try:
            upstream.settimeout(self.config.timeout)
            head = f"{method} {target} HTTP/1.1\r\n".encode("latin-1")
            for k, v in headers.items():
                if k.lower() in HOP_BY_HOP:
                    continue
                head += f"{k}: {v}\r\n".encode("latin-1")
            head += f"Host: {host_raw}\r\n".encode("latin-1")
            if body or method.upper() in {"POST", "PUT", "PATCH"} or "content-length" in {
                k.lower() for k in headers
            }:
                head += f"Content-Length: {len(body)}\r\n".encode("latin-1")
            head += f"Connection: close\r\nX-Lab-Correlation-Id: {correlation_id}\r\n\r\n".encode(
                "latin-1"
            )
            upstream.sendall(head + body)
            raw_response = b""
            while True:
                try:
                    chunk = upstream.recv(65536)
                except socket.timeout:
                    self.trace.write(
                        {
                            **record,
                            "type": "upstream_timeout",
                            "duration_ms": round((time.monotonic() - started) * 1000, 2),
                        }
                    )
                    self._send_response(
                        sock,
                        504,
                        b"lab proxy: upstream timeout\n",
                        {"Content-Type": "text/plain"},
                    )
                    return False
                if not chunk:
                    break
                raw_response += chunk
                if len(raw_response) > 32 * 1024 * 1024:
                    raise ValueError("upstream response too large")
            if b"\r\n\r\n" not in raw_response:
                raise ValueError("malformed upstream response")
            resp_head, resp_body = raw_response.split(b"\r\n\r\n", 1)
            resp_lines = resp_head.decode("latin-1").split("\r\n")
            try:
                status = int(resp_lines[0].split(" ", 2)[1])
            except (IndexError, ValueError) as exc:
                raise ValueError("malformed upstream status line") from exc
            resp_headers: dict[str, str] = {}
            for line in resp_lines[1:]:
                if ":" in line:
                    k, v = line.split(":", 1)
                    if k.strip().lower() not in {"transfer-encoding", "connection", "content-length"}:
                        resp_headers[k.strip()] = v.strip()
            # If upstream used chunked encoding, decode it for the client.
            if any(
                line.lower().startswith("transfer-encoding:") and "chunked" in line.lower()
                for line in resp_lines[1:]
            ):
                resp_body = _decode_chunked(resp_body)
            self._send_response(sock, status, resp_body, resp_headers)
            duration_ms = round((time.monotonic() - started) * 1000, 2)
            summary = {
                **record,
                "type": "http_response",
                "status": status,
                "response_bytes": len(resp_body),
                "duration_ms": duration_ms,
                "response_headers": sanitize_headers(resp_headers),
            }
            if resp_body:
                packets, complete = decode_bancho_packets(resp_body, "server")
                if packets:
                    summary["bancho_server_packets"] = packets
                    summary["bancho_server_framing_complete"] = complete
            if method == "POST" and host == "c.localhost" and target.startswith("/"):
                self.fixtures.write(
                    correlation_id,
                    sanitize_fixture(method, host, target, body, resp_body, {**resp_headers, "__status__": status}),
                )
            elif host in {"osu.localhost", "a.localhost"} and (
                target.startswith("/web/")
                or target.startswith("/menu-content.json")
                or host == "a.localhost"
            ):
                # Sanitized evidence for the observed stable web/avatar
                # endpoint contracts (query values redacted above).
                self.fixtures.write(
                    correlation_id,
                    sanitize_fixture(method, host, target, body, resp_body, {**resp_headers, "__status__": status}),
                )
            self.trace.write(summary)
            return headers.get("Connection", "").lower() != "close"
        except Exception as exc:
            self.trace.write(
                {
                    **record,
                    "type": "upstream_error",
                    "error": f"{type(exc).__name__}: {exc}",
                    "duration_ms": round((time.monotonic() - started) * 1000, 2),
                }
            )
            try:
                self._send_response(
                    sock,
                    502,
                    b"lab proxy: upstream error\n",
                    {"Content-Type": "text/plain"},
                )
            except OSError:
                pass
            return False
        finally:
            try:
                upstream.close()
            except OSError:
                pass

    def _send_response(
        self,
        sock: socket.socket,
        status: int,
        body: bytes,
        headers: dict[str, str],
    ) -> None:
        reasons = {
            200: "OK",
            204: "No Content",
            301: "Moved Permanently",
            302: "Found",
            400: "Bad Request",
            401: "Unauthorized",
            403: "Forbidden",
            404: "Not Found",
            421: "Misdirected Request",
            500: "Internal Server Error",
            502: "Bad Gateway",
            504: "Gateway Timeout",
        }
        reason = reasons.get(status, "Status")
        head = f"HTTP/1.1 {status} {reason}\r\n".encode("latin-1")
        for k, v in headers.items():
            if k.lower() in {"content-length", "transfer-encoding", "connection"}:
                continue
            head += f"{k}: {v}\r\n".encode("latin-1")
        head += f"Content-Length: {len(body)}\r\nConnection: keep-alive\r\n\r\n".encode(
            "latin-1"
        )
        sock.sendall(head + body)

    def _tunnel_websocket(
        self,
        sock: socket.socket,
        method: str,
        target: str,
        host: str,
        headers: dict[str, str],
        body: bytes,
        correlation_id: str,
    ) -> None:
        try:
            upstream = socket.create_connection(
                (self.config.upstream_host, self.config.upstream_port),
                timeout=self.config.timeout,
            )
        except OSError as exc:
            self.trace.write(
                {
                    "type": "websocket_upstream_error",
                    "correlation_id": correlation_id,
                    "error": str(exc),
                }
            )
            self._send_response(sock, 502, b"upstream unavailable\n", {})
            return
        try:
            head = f"{method} {target} HTTP/1.1\r\n".encode("latin-1")
            for k, v in headers.items():
                if k.lower() == "host":
                    v = headers["Host"]
                head += f"{k}: {v}\r\n".encode("latin-1")
            head += f"X-Lab-Correlation-Id: {correlation_id}\r\n\r\n".encode("latin-1")
            upstream.sendall(head + body)
            sock.settimeout(None)
            upstream.settimeout(None)
            self.trace.write(
                {
                    "type": "websocket_tunnel_open",
                    "correlation_id": correlation_id,
                    "host": host,
                    "path": redact_query(target),
                }
            )

            def pump(src, dst):
                try:
                    while True:
                        data = src.recv(65536)
                        if not data:
                            break
                        dst.sendall(data)
                except OSError:
                    pass
                finally:
                    try:
                        dst.shutdown(socket.SHUT_WR)
                    except OSError:
                        pass

            t = threading.Thread(target=pump, args=(upstream, sock), daemon=True)
            t.start()
            pump(sock, upstream)
            t.join(timeout=2)
        finally:
            try:
                upstream.close()
            except OSError:
                pass


def _decode_chunked(body: bytes) -> bytes:
    out = b""
    i = 0
    while i < len(body):
        j = body.find(b"\r\n", i)
        if j == -1:
            break
        size_line = body[i:j].split(b";", 1)[0].strip()
        try:
            size = int(size_line, 16)
        except ValueError:
            break
        i = j + 2
        if size == 0:
            break
        out += body[i : i + size]
        i += size + 2
    return out


def parse_args(argv=None) -> argparse.Namespace:
    parser = argparse.ArgumentParser(description="Nagoya macOS lab TLS proxy")
    parser.add_argument("--listen-host", default="0.0.0.0")
    parser.add_argument("--listen-port", type=int, default=8443)
    parser.add_argument("--upstream-host", default="host.docker.internal")
    parser.add_argument("--upstream-port", type=int, default=8080)
    parser.add_argument("--cert", required=True)
    parser.add_argument("--key", required=True)
    parser.add_argument("--trace", required=True)
    parser.add_argument("--fixtures", default="")
    parser.add_argument("--timeout", type=float, default=30.0)
    parser.add_argument("--max-trace-bytes", type=int, default=DEFAULT_MAX_TRACE_BYTES)
    return parser.parse_args(argv)


def main(argv=None) -> int:
    args = parse_args(argv)
    server = LabProxyServer(ProxyConfig(args))
    try:
        server.serve_forever()
    except KeyboardInterrupt:
        return 0
    return 0


if __name__ == "__main__":
    sys.exit(main())
