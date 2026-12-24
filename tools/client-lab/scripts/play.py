#!/usr/bin/env python3
"""Manual Vanilla play of the lab beatmap in the actual osu!lazer client.

Open-loop player with visual ring-sync:
1. Ensures song select (via client log state), presses Enter.
2. Region-grabs around circle 1 during the lead-in, tracks the approach
   ring's max radius per frame, linear-fits the shrink, and predicts the
   exact ring-completion (= circle 1 hit) time.
3. Clicks circle 1 at the predicted hit time, derives map t0, then warps
   and clicks all remaining circles on the absolute schedule.

Mapping (measured 2026-12-20, ring-fit centers, residual ~2px):
    screen = (255.5 + 1.5*osu_x, 83.7 + 1.5*osu_y)
Circle i (1-based): osu (64+((i-1)%4)*128, 64+((i-1)%3)*128),
hit at 3000+(i-1)*1500 ms.

Usage: play.py <log-prefix> [--enter-already-pressed]
"""
import os
import subprocess
import sys
import time

import numpy as np
from PIL import Image
from Xlib import X, XK, display
from Xlib.ext import xtest

SCRIPTS = os.path.dirname(os.path.abspath(__file__))
WORK = os.path.join(SCRIPTS, "..", "work")
LOG = os.path.join(WORK, "logs/lazer-stdout.log")
sys.path.insert(0, SCRIPTS)
PREFIX = sys.argv[1] if len(sys.argv) > 1 else "logs/play"

OX, OY, SCALE = 255.5, 83.7, 1.5
# Click lead time before the nominal hit time. Run 1 (bias 0.02) landed
# 38 OK + 2 MEH (all late ~70-120ms): ring-fit t_hit1 runs ~25ms late
# (ring merges at the body's outer edge, not the green fill radius) plus
# input processing latency. 0.09 centers the distribution in Great.
BIAS = float(os.environ.get("PLAY_BIAS", "0.09"))
BODY_R = 48.0
C1X, C1Y = OX + SCALE * 64, OY + SCALE * 64  # circle 1 screen pos
HALF = 170

EVENT_LOG = open(PREFIX + "-events.tsv", "w", buffering=1)


def log(event, t=None):
    t = time.monotonic() if t is None else t
    EVENT_LOG.write(f"{t:.4f}\t{event}\n")


def circle_pos(i):
    """Screen position of circle i (1-based)."""
    ox = 64 + ((i - 1) % 4) * 128
    oy = 64 + ((i - 1) % 3) * 128
    return OX + SCALE * ox, OY + SCALE * oy


def hit_time(i, t0):
    """Absolute monotonic time of circle i's hit."""
    return t0 + 3.0 + (i - 1) * 1.5


def key(d, keysym):
    code = d.keysym_to_keycode(XK.string_to_keysym(keysym))
    xtest.fake_input(d, X.KeyPress, code)
    d.sync()
    time.sleep(0.06)
    xtest.fake_input(d, X.KeyRelease, code)
    d.sync()


def warp(d, root, x, y):
    xtest.fake_input(d, X.MotionNotify, x=int(round(x)), y=int(round(y)), root=root)
    d.sync()


def click(d, hold=0.04):
    xtest.fake_input(d, X.ButtonPress, 1)
    d.sync()
    time.sleep(hold)
    xtest.fake_input(d, X.ButtonRelease, 1)
    d.sync()


def sleep_until(t):
    while True:
        now = time.monotonic()
        if now >= t:
            return
        time.sleep(min(0.002, t - now))


def last_screen():
    try:
        with open(LOG, "rb") as f:
            data = f.read().decode("utf-8", "replace")
    except OSError:
        return None
    last = None
    for line in data.splitlines():
        if "OsuScreenStack" in line and " entered " in line:
            last = line.rsplit(" entered ", 1)[1].split("#")[0].strip()
    return last


def wait_screen(name, timeout_s):
    deadline = time.monotonic() + timeout_s
    while time.monotonic() < deadline:
        if last_screen() == name:
            return True
        time.sleep(0.25)
    return False


def grab_region(root, cx, cy, half):
    x0, y0 = int(max(cx - half, 0)), int(max(cy - half, 0))
    x1, y1 = int(min(cx + half, 1280)), int(min(cy + half, 720))
    raw = root.get_image(x0, y0, x1 - x0, y1 - y0, X.ZPixmap, 0xFFFFFFFF)
    img = Image.frombytes("RGB", (x1 - x0, y1 - y0), raw.data, "raw", "BGRX")
    return np.asarray(img, dtype=np.int16), x0, y0


def ring_sample(arr, x0, y0, cx, cy):
    """Max distance of green pixels from (cx,cy) and their count."""
    r, g, b = arr[:, :, 0], arr[:, :, 1], arr[:, :, 2]
    mask = (g > r + 25) & (g > b + 25) & (g > 60)
    ys, xs = np.where(mask)
    if len(xs) == 0:
        return None, 0
    xs = xs + x0
    ys = ys + y0
    d = np.sqrt((xs - cx) ** 2 + (ys - cy) ** 2)
    return float(d.max()), int(len(xs))


def main():
    d = display.Display()
    root = d.screen().root

    wid = int(
        subprocess.check_output(
            ["xdotool", "search", "--name", "osu!"], env={**os.environ, "DISPLAY": ":99"}
        ).split()[0]
    )
    subprocess.run(["xdotool", "windowfocus", str(wid)], env={**os.environ, "DISPLAY": ":99"})
    time.sleep(0.3)

    # --- ensure song select ---
    screen = last_screen()
    log(f"state screen={screen}")
    if screen != "SoloSongSelect":
        for _ in range(3):
            if last_screen() == "SoloSongSelect":
                break
            key(d, "Escape")
            time.sleep(1.2)
        if last_screen() != "SoloSongSelect":
            key(d, "Return")
            time.sleep(0.8)
            key(d, "p")
            time.sleep(0.8)
            key(d, "p")
        if not wait_screen("SoloSongSelect", 25):
            print(f"ERROR: no song select (at {last_screen()})")
            sys.exit(1)
    time.sleep(1.0)

    # --- start the map ---
    t_enter = time.monotonic()
    log("enter", t_enter)
    key(d, "Return")

    # v0.9.1 lab note (2026-12-24): wait for the SoloPlayer screen before
    # ring-sync. Circle 1 spawns during the PlayerLoader (preempt ~5s at
    # AR6), and the loader's brightness transition previously fooled the
    # ring fit into locking ~3s early — every click missed and the play
    # failed with "No hits registered".
    if not wait_screen("SoloPlayer", 30):
        print(f"ERROR: no player screen (at {last_screen()})")
        sys.exit(1)
    t_enter = time.monotonic()
    log("player-entered", t_enter)

    # --- sync phase: track circle 1's approach ring ---
    samples = []
    spawned = False
    t_hit1 = None
# v0.9.1 lab note: raised from 9.0 to 25.0 — on a loaded host the
    # PlayerLoader alone can take ~6s, and circle 1 only spawns after
    # audio start + (hit_time - preempt), which could fall outside the
    # old window and fail the ring sync.
    sync_deadline = t_enter + 25.0
    while time.monotonic() < sync_deadline:
        gs = time.monotonic()
        arr, x0, y0 = grab_region(root, C1X, C1Y, HALF)
        ge = time.monotonic()
        t_mid = (gs + ge) / 2
        r, n = ring_sample(arr, x0, y0, C1X, C1Y)
        if r is not None and n > 300:
            if not spawned:
                spawned = True
                warp(d, root, C1X, C1Y)
                log(f"spawn r={r:.0f} n={n}", t_mid)
            samples.append((t_mid, r, n))
            fit = [(t, rr) for t, rr, nn in samples if BODY_R + 15 < rr < 170 and nn > 200]
            if len(fit) >= 4:
                ts = np.array([t for t, _ in fit])
                rs = np.array([rr for _, rr in fit])
                A = np.column_stack([ts, np.ones_like(ts)])
                (slope, intercept), *_ = np.linalg.lstsq(A, rs, rcond=None)
                if slope < -50:
                    pred = (BODY_R - intercept) / slope
                    if pred > time.monotonic() + 0.03:
                        t_hit1 = pred
                        log(f"fit slope={slope:.1f} pred_hit_rel={pred - t_enter:.3f} n={len(fit)}")
        if t_hit1 is not None and time.monotonic() > t_hit1 - 0.6:
            break  # enough lead time; stop grabbing, schedule clicks

    if t_hit1 is None:
        print("ERROR: sync failed (no ring fit)")
        sys.exit(1)

    t0 = t_hit1 - 3.0
    log(f"t0={t0:.4f} t_hit1={t_hit1:.4f}")
    print(f"sync OK: t_hit1 in {t_hit1 - time.monotonic():.2f}s, t0 set")

    # --- circle 1 ---
    sleep_until(t_hit1 - BIAS)
    log("click c1", time.monotonic())
    click(d)

    # --- circles 2..40 ---
    for i in range(2, 41):
        x, y = circle_pos(i)
        t_i = hit_time(i, t0)
        sleep_until(t_i - 0.35)
        warp(d, root, x, y)
        log(f"warp c{i} ({x:.0f},{y:.0f})", time.monotonic())
        sleep_until(t_i - BIAS)
        log(f"click c{i}", time.monotonic())
        click(d)

    log("done")
    print("play schedule complete")


if __name__ == "__main__":
    main()