#!/usr/bin/env python3
"""Inject genuine XTEST input events into the lab X display.

xdotool's `mousemove` uses XWarpPointer, whose motion events some
toolkits (SDL2 / osu-framework) ignore; XTEST fake motion is processed
like real device input. Usage:

    xinput.py move <x> <y>     # absolute motion via XTEST
    xinput.py click <x> <y>    # move + left click via XTEST
    xinput.py key <keysym>     # e.g. Return
"""
import sys
import time

from Xlib import X, XK, display
from Xlib.ext import xtest


def main() -> int:
    d = display.Display()
    args = sys.argv[1:]
    if not args:
        print(__doc__)
        return 2
    cmd = args[0]
    if cmd == "move" and len(args) == 3:
        x, y = int(args[1]), int(args[2])
        xtest.fake_input(d, X.MotionNotify, x=x, y=y)
        d.sync()
    elif cmd == "click" and len(args) == 3:
        x, y = int(args[1]), int(args[2])
        xtest.fake_input(d, X.MotionNotify, x=x, y=y)
        d.sync()
        time.sleep(0.15)
        xtest.fake_input(d, X.ButtonPress, 1)
        xtest.fake_input(d, X.ButtonRelease, 1)
        d.sync()
    elif cmd == "key" and len(args) == 2:
        keysym = XK.string_to_keysym(args[1])
        code = d.keysym_to_keycode(keysym)
        xtest.fake_input(d, X.KeyPress, code)
        xtest.fake_input(d, X.KeyRelease, code)
        d.sync()
    else:
        print(__doc__)
        return 2
    return 0


if __name__ == "__main__":
    sys.exit(main())
