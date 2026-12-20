#!/usr/bin/env python3
"""Fast X11 frame grabber for the Nagoya lab (python-xlib GetImage).

Usage:
    fastgrab.py burst <out-dir> <start-delay-s> <duration-s> [region x y w h]
    fastgrab.py shot <out.png> [region x y w h]

Burst mode grabs frames as fast as possible for <duration-s> starting
<start-delay-s> from now, writing frame-<i>.png plus a frames.tsv with
monotonic timestamps (ms) for offline timing correlation.
"""
import os
import sys
import time

from Xlib import X, display
from PIL import Image


def grab(d, root, x, y, w, h):
    raw = root.get_image(x, y, w, h, X.ZPixmap, 0xFFFFFFFF)
    img = Image.frombytes("RGB", (w, h), raw.data, "raw", "BGRX")
    return img


def main():
    d = display.Display()
    root = d.screen().root
    args = sys.argv[1:]
    mode = args[0]

    region = None
    if mode == "shot":
        out = args[1]
        rest = args[2:]
    else:
        out_dir = args[1]
        start_delay = float(args[2])
        duration = float(args[3])
        rest = args[4:]

    if len(rest) >= 4:
        region = tuple(int(v) for v in rest[:4])
    else:
        region = (0, 0, 1280, 720)

    x, y, w, h = region

    if mode == "shot":
        img = grab(d, root, x, y, w, h)
        img.save(out)
        print(f"saved {out} region={region}")
        return

    os.makedirs(out_dir, exist_ok=True)
    t0 = time.monotonic()
    deadline = t0 + start_delay + duration
    start_at = t0 + start_delay
    rows = []
    i = 0
    while True:
        now = time.monotonic()
        if now >= deadline:
            break
        if now < start_at:
            time.sleep(min(0.005, start_at - now))
            continue
        grab_start = time.monotonic()
        img = grab(d, root, x, y, w, h)
        grab_end = time.monotonic()
        path = os.path.join(out_dir, f"frame-{i:04d}.png")
        img.save(path)
        rows.append((i, (grab_start - t0) * 1000.0, (grab_end - t0) * 1000.0))
        i += 1
    with open(os.path.join(out_dir, "frames.tsv"), "w") as f:
        f.write("i\tgrab_start_ms\tgrab_end_ms\n")
        for r in rows:
            f.write(f"{r[0]}\t{r[1]:.1f}\t{r[2]:.1f}\n")
    total = rows[-1][2] - rows[0][1] if rows else 0
    print(f"{len(rows)} frames in {total:.0f} ms "
          f"({len(rows) / max(total / 1000.0, 0.001):.1f} fps), region={region}")


if __name__ == "__main__":
    main()