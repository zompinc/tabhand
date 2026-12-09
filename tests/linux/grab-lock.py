"""Stands in for a screen locker: grabs the keyboard and pointer, as every X
locker does, drives no screen saver extension, and holds the grabs until
killed. Prints "locked" once both grabs are held."""

import signal
import sys

from Xlib import X, display

d = display.Display()
root = d.screen().root
# On the root window, which is always viewable, so the grab can't fail for a
# window not yet mapped.
keyboard = root.grab_keyboard(False, X.GrabModeAsync, X.GrabModeAsync, X.CurrentTime)
pointer = root.grab_pointer(False, 0, X.GrabModeAsync, X.GrabModeAsync, X.NONE, X.NONE, X.CurrentTime)
if keyboard != X.GrabSuccess or pointer != X.GrabSuccess:
    sys.exit(f"grab failed: keyboard {keyboard}, pointer {pointer}")
print("locked", flush=True)
signal.signal(signal.SIGTERM, lambda *_: sys.exit(0))
while True:
    d.next_event()
