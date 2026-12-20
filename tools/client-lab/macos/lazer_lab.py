#!/usr/bin/env python3
"""macOS osu!lazer laboratory helper (v0.4.3 verification).

Drives the lab-built osu!lazer development client (pinned ppy/osu source
under the git-ignored lab root) against the same Nagoya lab server used
by the Stable laboratory.  The client is launched with an isolated HOME
(`<root>/lazer-home`) and trusts the lab CA process-locally via
`NAGOYA_LAB_CA_FILE` (the test-only source patch in the git-ignored
lazer-src only adds the lab root to the certificate-chain policy; normal
chain and hostname validation remain enforced).

This module reuses the native GUI probe and screenshot/OCR helpers from
`lab.py`; it never commits binaries, credentials, screenshots or runtime
artifacts (all live under the git-ignored `<root>` directory).
"""

from __future__ import annotations

import argparse
import json
import os
import signal
import struct
import subprocess
import sys
import time
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))

import lab  # noqa: E402

DEFAULT_ROOT = Path(__file__).resolve().parent.parent / "work" / "macos"


def root_path(value: str | None) -> Path:
    return Path(value or os.environ.get("NAGOYA_MACOS_LAB_ROOT") or DEFAULT_ROOT).resolve()


def lazer_root(root: Path) -> Path:
    override = os.environ.get("NAGOYA_LAZER_HOME")
    return Path(override).resolve() if override else root / "lazer-home"


def lazer_binary(root: Path) -> Path:
    return root / "lazer-src" / "osu.Desktop" / "bin" / "Debug" / "net10.0" / "osu!"


def launcher_env(root: Path) -> dict[str, str]:
    env = os.environ.copy()
    home = lazer_root(root)
    home.mkdir(parents=True, exist_ok=True)
    env.update(
        {
            "DOTNET_ROOT": env.get("DOTNET_ROOT", "/usr/local/share/dotnet"),
            "HOME": str(home),
            "CFFIXED_USER_HOME": str(home),
            "NAGOYA_LAB_CA_FILE": str(root / "certs" / "lab-ca.crt"),
        }
    )
    return env


def pid_file(root: Path) -> Path:
    return root / "lazer-pid"


def read_pid(root: Path) -> int | None:
    try:
        pid = int(pid_file(root).read_text().strip())
    except (OSError, ValueError):
        return None
    try:
        os.kill(pid, 0)
    except OSError:
        return None
    return pid


def lazer_windows(root: Path, pid: int) -> list[dict]:
    gui = lab.observe_gui(root)
    return [
        w
        for w in gui.get("windows", [])
        if int(w.get("pid", 0)) == pid and w.get("onscreen")
    ]


def find_window(root: Path, pid: int) -> dict | None:
    windows = lazer_windows(root, pid)
    for w in windows:
        if str(w.get("title", "")).startswith("osu!"):
            return w
    return windows[0] if windows else None


def wait_window(root: Path, pid: int, timeout: float = 45.0) -> dict | None:
    deadline = time.monotonic() + timeout
    while time.monotonic() < deadline:
        if read_pid(root) != pid:
            return None
        win = find_window(root, pid)
        if win and win.get("width", 0) > 200 and win.get("height", 0) > 200:
            return win
        time.sleep(0.5)
    return None


def start(root: Path, args: list[str] | None = None, wait: bool = True) -> dict:
    pid = read_pid(root)
    if pid:
        return {"ok": True, "already_running": True, "pid": pid}
    binary = lazer_binary(root)
    if not binary.is_file():
        raise RuntimeError(
            f"lazer lab binary missing: {binary} (build osu.Desktop Debug from the pinned source)"
        )
    log_path = root / "logs" / "lazer-lab.log"
    log_path.parent.mkdir(parents=True, exist_ok=True)
    log = open(log_path, "ab")
    proc = subprocess.Popen(
        [str(binary), *(args or [])],
        cwd=str(binary.parent),
        env=launcher_env(root),
        stdin=subprocess.DEVNULL,
        stdout=log,
        stderr=subprocess.STDOUT,
        start_new_session=True,
    )
    pid_file(root).write_text(str(proc.pid))
    win = wait_window(root, proc.pid) if wait else None
    return {"ok": win is not None, "pid": proc.pid, "window": win}


def stop(root: Path, timeout: float = 8.0) -> dict:
    pid = read_pid(root)
    if not pid:
        pid_file(root).unlink(missing_ok=True)
        return {"ok": True, "already_stopped": True}
    try:
        os.killpg(pid, signal.SIGTERM)
    except OSError:
        pass
    deadline = time.monotonic() + timeout
    while time.monotonic() < deadline:
        try:
            os.kill(pid, 0)
        except OSError:
            break
        time.sleep(0.2)
    else:
        try:
            os.killpg(pid, signal.SIGKILL)
        except OSError:
            pass
    pid_file(root).unlink(missing_ok=True)
    return {"ok": True, "pid": pid}


def focus(root: Path, win: dict) -> bool:
    pid = int(win["pid"])
    for _ in range(5):
        lab.call_gui_probe(root, "focus", str(pid))
        time.sleep(0.15)
        gui = lab.observe_gui(root)
        if int(gui.get("frontmost_pid", 0)) == pid:
            return True
    return False


def capture(root: Path, name: str = "lazer.png", settle: float = 0.2) -> dict:
    pid = read_pid(root)
    if not pid:
        return {"ok": False, "error": "lazer not running"}
    win = find_window(root, pid)
    if not win:
        return {"ok": False, "error": "lazer window not found"}
    focus(root, win)
    if settle:
        time.sleep(settle)
    path = root / "logs" / name
    path.parent.mkdir(parents=True, exist_ok=True)
    full = root / "logs" / ("full-" + name)
    rc, out, err = lab.call_gui_probe(root, "screenshot", str(full), timeout=30)
    if rc != 0 or not full.is_file():
        return {"ok": False, "error": err.strip() or f"screenshot exit {rc}", "window": win}
    try:
        from PIL import Image

        with Image.open(full) as im:
            img_w, img_h = im.size
            full_points_w = img_w / 2.0
            full_points_h = img_h / 2.0
            scale_x = img_w / full_points_w
            scale_y = img_h / full_points_h
            box = (
                int(round(win["x"] * scale_x)),
                int(round(win["y"] * scale_y)),
                int(round((win["x"] + win["width"]) * scale_x)),
                int(round((win["y"] + win["height"]) * scale_y)),
            )
            im.crop(box).save(path)
    finally:
        try:
            full.unlink()
        except OSError:
            pass
    ocr = lab.ocr_image(root, path)
    return {
        "ok": True,
        "path": str(path),
        "window": win,
        "ocr": ocr,
        "texts": [str(t) for t in (ocr.get("texts") or [])],
        "lines": ocr.get("lines") or [],
        "image_size": png_size(path),
        "pad": [0.0, 0.0],
    }


def png_size(path: Path) -> tuple[int, int]:
    with open(path, "rb") as fh:
        header = fh.read(24)
    if len(header) < 24 or header[:8] != b"\x89PNG\r\n\x1a\n":
        return 0, 0
    return struct.unpack(">II", header[16:24])


def click_point(
    win: dict,
    bbox: list[float],
    pad: list[float] | tuple[float, float] = (0.0, 0.0),
) -> tuple[float, float]:
    x, y = win["x"], win["y"]
    img_w, img_h = win.get("_image_size", (0, 0))
    if img_w and img_h:
        px = (bbox[0] + bbox[2] / 2) * img_w
        py = (1.0 - (bbox[1] + bbox[3] / 2)) * img_h
        return x + px / 2.0 - pad[0], y + py / 2.0 - pad[1]
    w, h = win["width"], win["height"]
    cx = x + w * (bbox[0] + bbox[2] / 2)
    cy = y + h * (1.0 - (bbox[1] + bbox[3] / 2))
    return cx, cy


def click_text(
    root: Path,
    target: str,
    *,
    exact: bool = False,
    contains: bool = False,
    index: int = 0,
    shot_name: str = "lazer-click-text.png",
    settle: float = 0.8,
) -> dict:
    snap = capture(root, shot_name)
    if not snap.get("ok"):
        return snap
    target_l = target.strip().lower()
    matches = []
    for line in snap["lines"]:
        text = str(line.get("text", "")).strip()
        lowered = text.lower()
        matched = (lowered == target_l) if exact else (
            target_l in lowered if contains else lowered == target_l or target_l in lowered
        )
        if matched:
            matches.append(line)
    if not matches:
        matches = [
            l
            for l in snap["lines"]
            if target_l in str(l.get("text", "")).lower()
        ]
    if len(matches) <= index:
        return {
            "ok": False,
            "error": f"text {target!r} not found in OCR",
            "texts": snap["texts"],
        }
    win = dict(snap["window"])
    win["_image_size"] = snap.get("image_size", [0, 0])
    focus(root, win)
    cx, cy = click_point(win, matches[index]["bbox"], snap.get("pad", [0.0, 0.0]))
    lab.call_gui_probe(root, "input", "click", f"{cx:.0f}", f"{cy:.0f}")
    if settle:
        time.sleep(settle)
    return {"ok": True, "text": matches[index]["text"], "x": cx, "y": cy}


def click_at(root: Path, x: float, y: float, settle: float = 0.5) -> dict:
    pid = read_pid(root)
    if not pid:
        return {"ok": False, "error": "lazer not running"}
    win = find_window(root, pid)
    if win:
        focus(root, win)
    lab.call_gui_probe(root, "input", "click", f"{x:.0f}", f"{y:.0f}")
    if settle:
        time.sleep(settle)
    return {"ok": True, "x": x, "y": y}


def type_text(root: Path, text: str, settle: float = 0.3, clear: int = 0) -> dict:
    pid = read_pid(root)
    if not pid:
        return {"ok": False, "error": "lazer not running"}
    win = find_window(root, pid)
    if win:
        focus(root, win)
    if clear:
        lab.call_gui_probe(root, "input", "clear", str(clear))
        time.sleep(0.1)
    lab.call_gui_probe(root, "input", "type-stdin", stdin_text=text)
    time.sleep(settle)
    return {"ok": True, "characters": len(text)}


def key(root: Path, code: str, *flags: str, settle: float = 0.3) -> dict:
    pid = read_pid(root)
    if not pid:
        return {"ok": False, "error": "lazer not running"}
    win = find_window(root, pid)
    if win:
        focus(root, win)
    result = lab.call_gui_probe(root, "input", "key", code, *flags)
    time.sleep(settle)
    return {"ok": result[0] == 0, "key": code, "flags": list(flags)}


def timeline(root: Path, lines: list[str], settle: float = 0.2) -> dict:
    pid = read_pid(root)
    if not pid:
        return {"ok": False, "error": "lazer not running"}
    win = find_window(root, pid)
    if win:
        focus(root, win)
    result = lab.call_gui_probe(
        root, "input", "timeline", stdin_text="\n".join(lines) + "\n", timeout=60
    )
    time.sleep(settle)
    return {"ok": result[0] == 0, "result": result[1]}


def import_file(root: Path, path: Path) -> dict:
    """Import a beatmap/skin archive through the client's normal file-args path."""
    binary = lazer_binary(root)
    if not binary.is_file():
        return {"ok": False, "error": "lazer lab binary missing"}
    result = subprocess.run(
        [str(binary), str(path.resolve())],
        cwd=str(binary.parent),
        env=launcher_env(root),
        capture_output=True,
        text=True,
        timeout=15,
    )
    return {
        "ok": result.returncode == 0,
        "returncode": result.returncode,
        "stdout": result.stdout[-2000:],
        "stderr": result.stderr[-2000:],
    }


def prime_session(root: Path, username: str = "lablazer") -> dict:
    """Write a normal OAuth session token into the isolated dev client config.

    Performs the same OAuth password grant the client performs, but stores
    the token so automated verification starts signed in.  Credentials come
    from the git-ignored lab secrets file and are never logged.
    """
    import urllib.parse
    import urllib.request

    secrets = json.load(open(root / "lab" / "secrets.json"))
    password = secrets[username]
    body = urllib.parse.urlencode(
        {
            "grant_type": "password",
            "client_id": "5",
            "client_secret": "3LP2mhUrV89xxzD1YKNndXHEhWWCRLPNKioZ9ymT",
            "scope": "*",
            "username": username,
            "password": password,
        }
    ).encode()
    request = urllib.request.Request(
        "http://127.0.0.1:8080/oauth/token",
        data=body,
        headers={"Content-Type": "application/x-www-form-urlencoded", "Accept": "application/json"},
        method="POST",
    )
    with urllib.request.urlopen(request, timeout=15) as response:
        token = json.loads(response.read().decode())
    expiry = int(time.time()) + int(token["expires_in"])
    token_string = f"{token['access_token']}|{expiry}|{token['refresh_token']}"
    config = lazer_root(root) / "Library" / "Application Support" / "osu-development" / "game.dev.ini"
    lines = config.read_text().splitlines() if config.is_file() else []
    values = {"Username": username, "Token": token_string, "SaveUsername": "True", "SavePassword": "True"}
    seen: set[str] = set()
    out = []
    for line in lines:
        key = line.split("=", 1)[0].strip()
        if key in values:
            out.append(f"{key} = {values[key]}")
            seen.add(key)
        else:
            out.append(line)
    for key, value in values.items():
        if key not in seen:
            out.append(f"{key} = {value}")
    config.parent.mkdir(parents=True, exist_ok=True)
    config.write_text("\n".join(out) + "\n")
    return {"ok": True, "username": username, "expires_in": token.get("expires_in")}


def main() -> int:
    parser = argparse.ArgumentParser(description="macOS osu!lazer laboratory helper")
    parser.add_argument("--root", default=None)
    sub = parser.add_subparsers(dest="command", required=True)
    sub.add_parser("start")
    sub.add_parser("stop")
    sub.add_parser("status")
    p_prime = sub.add_parser("prime-session")
    p_prime.add_argument("username", nargs="?", default="lablazer")
    p_shot = sub.add_parser("shot")
    p_shot.add_argument("name", nargs="?", default="lazer.png")
    p_click = sub.add_parser("click-text")
    p_click.add_argument("text")
    p_click.add_argument("--exact", action="store_true")
    p_click.add_argument("--index", type=int, default=0)
    p_point = sub.add_parser("click")
    p_point.add_argument("x", type=float)
    p_point.add_argument("y", type=float)
    p_type = sub.add_parser("type")
    p_type.add_argument("text")
    p_key = sub.add_parser("key")
    p_key.add_argument("code")
    p_key.add_argument("flags", nargs="*")
    p_import = sub.add_parser("import")
    p_import.add_argument("path")
    args = parser.parse_args()

    root = root_path(args.root)
    if args.command == "start":
        out = start(root)
    elif args.command == "stop":
        out = stop(root)
    elif args.command == "status":
        pid = read_pid(root)
        out = {"running": bool(pid), "pid": pid, "window": find_window(root, pid) if pid else None}
    elif args.command == "prime-session":
        out = prime_session(root, args.username)
    elif args.command == "shot":
        out = capture(root, args.name)
        out.pop("lines", None)
        out.pop("window", None)
    elif args.command == "click-text":
        out = click_text(root, args.text, exact=args.exact, index=args.index)
    elif args.command == "click":
        out = click_at(root, args.x, args.y)
    elif args.command == "type":
        out = type_text(root, args.text)
    elif args.command == "key":
        out = key(root, args.code, *args.flags)
    elif args.command == "import":
        out = import_file(root, Path(args.path))
    else:
        raise SystemExit(2)
    print(json.dumps(out, indent=2))
    return 0 if out.get("ok", True) else 1


if __name__ == "__main__":
    raise SystemExit(main())
