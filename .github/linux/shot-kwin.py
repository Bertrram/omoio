"""A picture of what KWin shows, into the file named. Needs python-dbus and
Pillow, and KWin started with KWIN_SCREENSHOT_NO_PERMISSION_CHECKS=1."""
import os
import sys

import dbus
from PIL import Image

# QImage's numbers for the order of the colours
FORMATS = {4: "BGRA", 5: "BGRA", 6: "BGRA", 16: "RGBA", 17: "RGBA", 18: "RGBA"}

read, write = os.pipe()
screen = dbus.Interface(dbus.SessionBus().get_object("org.kde.KWin", "/org/kde/KWin/ScreenShot2"), "org.kde.KWin.ScreenShot2")
about = screen.CaptureWorkspace(dbus.Dictionary({}, signature="sv"), dbus.types.UnixFd(write))
os.close(write)
size, line = (int(about["width"]), int(about["height"])), int(about["stride"])
with os.fdopen(read, "rb") as pixels:
    Image.frombuffer("RGBA", size, pixels.read(line * size[1]), "raw", FORMATS[int(about["format"])], line, 1).convert("RGB").save(sys.argv[1])
