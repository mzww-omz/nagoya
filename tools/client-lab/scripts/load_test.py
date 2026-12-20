#!/usr/bin/env python3
"""Reproducible synthetic load generator for a running Nagoya server.

Exercises the lazer REST surface concurrently and reports measured
latencies, error rates and throughput. Standard library only.

Configuration is via environment variables (no secrets on the command
line, none hardcoded):

  NAGOYA_BASE_URL          default http://127.0.0.1:8080
  NAGOYA_LOAD_USER         test account username (required)
  NAGOYA_LOAD_PASSWORD     test account password (required)
  NAGOYA_LOAD_BEATMAP_ID   beatmap id for score tokens (required)
  NAGOYA_LOAD_BEATMAP_MD5  beatmap .osu MD5 (required)
  NAGOYA_LOAD_WORKERS      concurrent workers (default 8)
  NAGOYA_LOAD_ITERATIONS   iterations per worker (default 25)
  NAGOYA_LOAD_SUBMIT_EVERY submit a full score every Nth iteration
                           per worker (default 10; 0 disables)

Each iteration: OAuth password grant -> GET /api/v2/me ->
GET /api/v2/chat/channels -> create a solo score token (pending).
Every Nth iteration also submits the score (full scoring + pp path).

Usage: python3 load_test.py
"""
import json
import os
import statistics
import sys
import threading
import time
import urllib.error
import urllib.request

BASE = os.environ.get("NAGOYA_BASE_URL", "http://127.0.0.1:8080").rstrip("/")
USER = os.environ.get("NAGOYA_LOAD_USER", "")
PASSWORD = os.environ.get("NAGOYA_LOAD_PASSWORD", "")
BEATMAP_ID = os.environ.get("NAGOYA_LOAD_BEATMAP_ID", "")
BEATMAP_MD5 = os.environ.get("NAGOYA_LOAD_BEATMAP_MD5", "")
WORKERS = int(os.environ.get("NAGOYA_LOAD_WORKERS", "8"))
ITERATIONS = int(os.environ.get("NAGOYA_LOAD_ITERATIONS", "25"))
SUBMIT_EVERY = int(os.environ.get("NAGOYA_LOAD_SUBMIT_EVERY", "10"))

SUBMIT_BODY = json.dumps({
    "ruleset_id": 0, "passed": True, "total_score": 1000000,
    "accuracy": 1.0, "max_combo": 40, "rank": "X", "mods": [],
    "statistics": {"great": 40}, "maximum_statistics": {"great": 40},
}).encode()


class Result:
    def __init__(self):
        self.lock = threading.Lock()
        self.latencies = {}   # op -> [ms]
        self.statuses = {}    # op -> {code: count}
        self.errors = []      # (op, message)

    def record(self, op, ms, code):
        with self.lock:
            self.latencies.setdefault(op, []).append(ms)
            self.statuses.setdefault(op, {}).setdefault(code, 0)
            self.statuses[op][code] += 1

    def error(self, op, message):
        with self.lock:
            self.errors.append((op, message))


def request(result, op, method, path, data=None, headers=None, token=None):
    url = BASE + path
    hdrs = dict(headers or {})
    if token:
        hdrs["Authorization"] = "Bearer " + token
    req = urllib.request.Request(url, data=data, headers=hdrs, method=method)
    start = time.perf_counter()
    try:
        with urllib.request.urlopen(req, timeout=30) as resp:
            body = resp.read()
            code = resp.status
    except urllib.error.HTTPError as e:
        body = e.read()
        code = e.code
    except Exception as e:  # connection errors etc.
        result.error(op, f"{type(e).__name__}: {e}")
        return None, None
    ms = (time.perf_counter() - start) * 1000.0
    result.record(op, ms, code)
    if code >= 400:
        result.error(op, f"HTTP {code}: {body[:200]!r}")
        return None, code
    try:
        return json.loads(body), code
    except Exception:
        return None, code


def worker(wid, result, barrier):
    barrier.wait()
    for i in range(ITERATIONS):
        # 1. OAuth password grant (new session each iteration)
        form = (f"grant_type=password&client_id=5&username={USER}"
                f"&password={PASSWORD}").encode()
        tok, _ = request(result, "oauth_token", "POST", "/oauth/token",
                         data=form,
                         headers={"Content-Type": "application/x-www-form-urlencoded"})
        if not tok or "access_token" not in tok:
            continue
        access = tok["access_token"]
        # 2. Identity
        request(result, "get_me", "GET", "/api/v2/me", token=access)
        # 3. Chat channels
        request(result, "chat_channels", "GET", "/api/v2/chat/channels",
                token=access)
        # 4. Score token creation (pending)
        form = (f"version_hash=load&beatmap_hash={BEATMAP_MD5}"
                f"&ruleset_id=0").encode()
        created, _ = request(result, "score_token_create", "POST",
                             f"/api/v2/beatmaps/{BEATMAP_ID}/solo/scores",
                             data=form,
                             headers={"Content-Type": "application/x-www-form-urlencoded"},
                             token=access)
        # 5. Occasional full submission (scoring + pp path)
        if created and SUBMIT_EVERY and i % SUBMIT_EVERY == 0:
            request(result, "score_submit", "PUT",
                    f"/api/v2/beatmaps/{BEATMAP_ID}/solo/scores/{created['id']}",
                    data=SUBMIT_BODY,
                    headers={"Content-Type": "application/json"},
                    token=access)


def main():
    if not all([USER, PASSWORD, BEATMAP_ID, BEATMAP_MD5]):
        sys.exit("set NAGOYA_LOAD_USER/PASSWORD/BEATMAP_ID/BEATMAP_MD5")
    result = Result()
    barrier = threading.Barrier(WORKERS)
    threads = [threading.Thread(target=worker, args=(w, result, barrier))
               for w in range(WORKERS)]
    start = time.perf_counter()
    for t in threads:
        t.start()
    for t in threads:
        t.join()
    wall = time.perf_counter() - start

    total = sum(len(v) for v in result.latencies.values())
    print(f"workers={WORKERS} iterations={ITERATIONS} wall={wall:.2f}s "
          f"requests={total} throughput={total / wall:.1f} req/s")
    for op in sorted(result.latencies):
        lat = sorted(result.latencies[op])
        n = len(lat)
        p50 = lat[int(n * 0.50)]
        p95 = lat[min(n - 1, int(n * 0.95))]
        p99 = lat[min(n - 1, int(n * 0.99))]
        codes = result.statuses[op]
        print(f"{op:20s} n={n:4d} p50={p50:8.1f}ms p95={p95:8.1f}ms "
              f"p99={p99:8.1f}ms max={lat[-1]:8.1f}ms codes={codes}")
    print(f"errors={len(result.errors)}")
    for op, msg in result.errors[:10]:
        print(f"  {op}: {msg}")
    return 1 if result.errors else 0


if __name__ == "__main__":
    sys.exit(main())
