#!/usr/bin/env python3
"""Lab input helper: XTEST keyboard with modifiers and text typing.

Usage:
    xkeys.py key <keysym> [modifier ...]   e.g. xkeys.py key a ctrl
    xkeys.py type <text>                   types a string
    xkeys.py click <x> <y>                 move + click with hold
    xkeys.py clear                         ctrl+a + Delete (clear focused textbox)
"""
import sys
import time

from Xlib import X, XK, display
from Xlib.ext import xtest

MODIFIERS = {
    "ctrl": "Control_L",
    "shift": "Shift_L",
    "alt": "Alt_L",
    "super": "Super_L",
}


def keycode(d, keysym_name):
    return d.keysym_to_keycode(XK.string_to_keysym(keysym_name))


def main() -> int:
    d = display.Display()
    args = sys.argv[1:]
    if not args:
        print(__doc__)
        return 2
    cmd = args[0]

    if cmd == "key" and len(args) >= 2:
        keysym = args[1]
        mods = args[2:]
        codes = [keycode(d, MODIFIERS.get(m, m)) for m in mods]
        for c in codes:
            xtest.fake_input(d, X.KeyPress, c)
        xtest.fake_input(d, X.KeyPress, keycode(d, keysym))
        xtest.fake_input(d, X.KeyRelease, keycode(d, keysym))
        for c in reversed(codes):
            xtest.fake_input(d, X.KeyRelease, c)
        d.sync()
    elif cmd == "type" and len(args) == 2:
        for ch in args[1]:
            if ch == " ":
                keysym = "space"
            else:
                keysym = ch
            code = keycode(d, keysym)
            # Shift for uppercase / symbols.
            need_shift = ch.isupper() or ch in '!@#$%^&*()_+{}|:"<>?~'
            if need_shift:
                shift = keycode(d, "Shift_L")
                xtest.fake_input(d, X.KeyPress, shift)
            xtest.fake_input(d, X.KeyPress, code)
            xtest.fake_input(d, X.KeyRelease, code)
            if need_shift:
                xtest.fake_input(d, X.KeyRelease, keycode(d, "Shift_L"))
            d.sync()
            time.sleep(0.05)
    elif cmd == "click" and len(args) == 3:
        x, y = int(args[1]), int(args[2])
        xtest.fake_input(d, X.MotionNotify, x=x, y=y)
        d.sync()
        time.sleep(0.3)
        xtest.fake_input(d, X.ButtonPress, 1)
        d.sync()
        time.sleep(0.25)
        xtest.fake_input(d, X.ButtonRelease, 1)
        d.sync()
    elif cmd == "clear":
        ctrl = keycode(d, "Control_L")
        a = keycode(d, "a")
        xtest.fake_input(d, X.KeyPress, ctrl)
        xtest.fake_input(d, X.KeyPress, a)
        xtest.fake_input(d, X.KeyRelease, a)
        xtest.fake_input(d, X.KeyRelease, ctrl)
        d.sync()
        time.sleep(0.2)
        delete = keycode(d, "Delete")
        xtest.fake_input(d, X.KeyPress, delete)
        xtest.fake_input(d, X.KeyRelease, delete)
        d.sync()
    else:
        print(__doc__)
        return 2
    return 0


if __name__ == "__main__":
    sys.exit(main())
