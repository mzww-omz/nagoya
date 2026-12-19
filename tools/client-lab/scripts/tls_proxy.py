#!/usr/bin/env python3
"""Lab TLS reverse proxy for the Nagoya client laboratory (v0.3.1).

Terminates TLS for the lab domain (*.localhost) with a lab-CA
certificate and routes by Host header:

  c.localhost      -> Nagoya (http://127.0.0.1:8080, bancho gateway)
  osu.localhost    -> Nagoya (web/API paths share the same server)
  anything else    -> 404

The actual osu!stable client connects with `-devserver localhost`,
which makes it use https://c.localhost/ (bancho) and
https://osu.localhost/... (web). systemd-resolved resolves *.localhost
to loopback per RFC 6761, so no DNS or hosts-file changes are needed.

The lab CA certificate must be trusted by the client:
- Wine prefix: import work/certs/lab-ca.crt into the prefix root store
  (see scripts/stable-prefix.sh).
- No certificate verification is disabled anywhere; the client
  validates the lab CA like any properly-issued certificate.

Stdlib only. Not a production component; lab tooling only.
"""

import http.client
import http.server
import socket
import ssl
import sys
import threading
import time

UPSTREAM_HOST = "127.0.0.1"
UPSTREAM_PORT = 8080
LISTEN_PORT = 443

ROUTE_SUFFIXES = ("c.localhost", "osu.localhost")

HOP_BY_HOP = {
    "host", "connection", "content-length", "keep-alive",
    "transfer-encoding", "upgrade", "proxy-authorization",
    "proxy-authenticate", "te", "trailer",
}


class ProxyHandler(http.server.BaseHTTPRequestHandler):
    protocol_version = "HTTP/1.1"
    # Unbuffered reads: the WebSocket tunnel takes over the raw socket
    # after the upgrade handshake, and a buffered rfile could have
    # read ahead into early frame bytes.
    rbufsize = 0

    def _proxy(self):
        host = self.headers.get("Host", "").split(":")[0].lower()
        if not any(host == s or host.endswith("." + s) for s in ROUTE_SUFFIXES):
            self._respond(404, b"lab proxy: unknown host\n")
            return

        if self.headers.get("Upgrade", "").lower() == "websocket":
            self._tunnel_websocket(host)
            return

        length = int(self.headers.get("Content-Length", 0) or 0)
        body = self.rfile.read(length) if length else None

        if self.command == "POST":
            # Log content type and body shape only — never body content
            # (credentials must not end up in logs).
            ctype = self.headers.get("Content-Type", "-")
            shape = "empty"
            if body:
                first = body[:1]
                shape = "json" if first in (b"{", b"[") else "form-or-other"
            sys.stderr.write(
                "[proxy %s] POST %s content-type=%s body=%s len=%d\n"
                % (time.strftime("%H:%M:%S", time.gmtime()), self.path, ctype, shape, length)
            )
            sys.stderr.flush()

        headers = {
            k: v for k, v in self.headers.items() if k.lower() not in HOP_BY_HOP
        }
        headers["Host"] = f"{UPSTREAM_HOST}:{UPSTREAM_PORT}"
        headers["X-Lab-Original-Host"] = host

        conn = http.client.HTTPConnection(UPSTREAM_HOST, UPSTREAM_PORT, timeout=30)
        try:
            conn.request(self.command, self.path, body=body, headers=headers)
            resp = conn.getresponse()
            data = resp.read()
            self.send_response(resp.status)
            for k, v in resp.getheaders():
                if k.lower() in HOP_BY_HOP:
                    continue
                self.send_header(k, v)
            self.send_header("Content-Length", str(len(data)))
            self.end_headers()
            if self.command != "HEAD":
                self.wfile.write(data)
        except Exception as exc:  # upstream down etc.
            self._respond(502, f"lab proxy: upstream error: {exc}\n".encode())
        finally:
            conn.close()

    def _tunnel_websocket(self, host):
        """Tunnel a WebSocket upgrade to the upstream and pipe bytes.

        Lab tooling only: terminates TLS, forwards the upgrade request
        verbatim (headers included, so the upstream still sees the
        client's Authorization header), relays the 101 response, then
        pipes the raw stream in both directions. Certificate
        verification on the client side is unaffected.
        """
        length = int(self.headers.get("Content-Length", 0) or 0)
        body = self.rfile.read(length) if length else b""

        try:
            upstream = socket.create_connection((UPSTREAM_HOST, UPSTREAM_PORT), timeout=30)
        except OSError as exc:
            self._respond(502, f"lab proxy: upstream error: {exc}\n".encode())
            return

        try:
            head = f"{self.command} {self.path} HTTP/1.1\r\n".encode("latin-1")
            for k, v in self.headers.items():
                if k.lower() == "host":
                    v = f"{UPSTREAM_HOST}:{UPSTREAM_PORT}"
                head += f"{k}: {v}\r\n".encode("latin-1")
            head += f"X-Lab-Original-Host: {host}\r\n\r\n".encode("latin-1")
            upstream.sendall(head + body)

            # Read the upstream response head without consuming any
            # early frame bytes.
            buf = b""
            while b"\r\n\r\n" not in buf:
                chunk = upstream.recv(4096)
                if not chunk:
                    raise ConnectionError("upstream closed during upgrade")
                buf += chunk
                if len(buf) > 65536:
                    raise ConnectionError("upstream response head too large")
            head_bytes, _, rest = buf.partition(b"\r\n\r\n")
            status = int(head_bytes.split(b"\r\n", 1)[0].split(b" ")[1])

            if status != 101:
                # Plain HTTP response (e.g. 401): relay it and close.
                content_length = 0
                for line in head_bytes.split(b"\r\n")[1:]:
                    if line.lower().startswith(b"content-length:"):
                        content_length = int(line.split(b":")[1].strip())
                while len(rest) < content_length:
                    chunk = upstream.recv(4096)
                    if not chunk:
                        break
                    rest += chunk
                self.connection.sendall(head_bytes + b"\r\n\r\n" + rest)
                self.close_connection = True
                return

            sys.stderr.write(
                "[proxy %s] websocket tunnel open %s\n"
                % (time.strftime("%H:%M:%S", time.gmtime()), self.path)
            )
            sys.stderr.flush()
            self.connection.sendall(head_bytes + b"\r\n\r\n" + rest)
            self.close_connection = True
            self.connection.settimeout(None)
            upstream.settimeout(None)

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

            thread = threading.Thread(
                target=pump, args=(self.connection, upstream), daemon=True
            )
            thread.start()
            pump(upstream, self.connection)
            thread.join(timeout=5)
            sys.stderr.write(
                "[proxy %s] websocket tunnel closed %s\n"
                % (time.strftime("%H:%M:%S", time.gmtime()), self.path)
            )
            sys.stderr.flush()
        except Exception as exc:
            sys.stderr.write("[proxy] websocket tunnel error: %s\n" % exc)
            sys.stderr.flush()
        finally:
            upstream.close()

    def _respond(self, status, body):
        self.send_response(status)
        self.send_header("Content-Type", "text/plain")
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        if self.command != "HEAD":
            self.wfile.write(body)

    do_GET = do_POST = do_PUT = do_DELETE = do_HEAD = do_PATCH = _proxy

    def log_message(self, fmt, *args):
        stamp = time.strftime("%H:%M:%S", time.gmtime())
        sys.stderr.write("[proxy %s] %s - %s\n" % (stamp, self.address_string(), fmt % args))
        sys.stderr.flush()


class ThreadingHTTPSServer(http.server.ThreadingHTTPServer):
    daemon_threads = True


def make_server(family, addr, port, handler, ctx):
    srv = ThreadingHTTPSServer((addr, port), handler, bind_and_activate=False)
    srv.socket.close()
    srv.socket = socket.socket(family, socket.SOCK_STREAM)
    srv.socket.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)
    srv.socket.bind((addr, port))
    srv.socket.listen(64)
    srv.socket = ctx.wrap_socket(srv.socket, server_side=True)
    srv.server_address = (addr, port)
    return srv


def main():
    cert = sys.argv[1] if len(sys.argv) > 1 else "work/certs/lab-server.crt"
    key = sys.argv[2] if len(sys.argv) > 2 else "work/certs/lab-server.key"
    port = int(sys.argv[3]) if len(sys.argv) > 3 else LISTEN_PORT

    ctx = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
    ctx.load_cert_chain(cert, key)

    # Listen on both loopback families: systemd-resolved returns ::1
    # first for *.localhost (RFC 6761), then 127.0.0.1.
    servers = []
    for family, addr in ((socket.AF_INET, "127.0.0.1"),
                         (socket.AF_INET6, "::1")):
        try:
            servers.append(make_server(family, addr, port, ProxyHandler, ctx))
        except OSError as exc:
            print(f"lab proxy: cannot bind {addr}:{port}: {exc}", flush=True)

    if not servers:
        sys.exit("lab proxy: no listen sockets available")

    print(f"lab TLS proxy on port {port} (cert {cert})", flush=True)
    threads = [
        threading.Thread(target=srv.serve_forever, daemon=True) for srv in servers
    ]
    for t in threads:
        t.start()
    try:
        while True:
            threading.Event().wait(3600)
    except KeyboardInterrupt:
        pass


if __name__ == "__main__":
    main()
