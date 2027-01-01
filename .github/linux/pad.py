"""An Xbox 360 controller that isn't there, for the tests of Omoio on Linux.

Reads from a pipe which buttons to press, a line at a time: "Guide", or
"Back+Start" for two at once. Needs /dev/uinput and python3-evdev."""
import sys
import time

from evdev import AbsInfo, UInput, ecodes as e

BUTTONS = {
    "South": e.BTN_SOUTH, "East": e.BTN_EAST, "North": e.BTN_NORTH, "West": e.BTN_WEST,
    "LeftTrigger": e.BTN_TL, "RightTrigger": e.BTN_TR,
    "Back": e.BTN_SELECT, "Start": e.BTN_START, "Guide": e.BTN_MODE,
    "LeftThumb": e.BTN_THUMBL, "RightThumb": e.BTN_THUMBR,
}
HAT = {"DPadLeft": (e.ABS_HAT0X, -1), "DPadRight": (e.ABS_HAT0X, 1), "DPadUp": (e.ABS_HAT0Y, -1), "DPadDown": (e.ABS_HAT0Y, 1)}

stick = AbsInfo(0, -32768, 32767, 16, 128, 0)
trigger = AbsInfo(0, 0, 255, 0, 0, 0)
hat = AbsInfo(0, -1, 1, 0, 0, 0)
axes = [(axis, stick) for axis in (e.ABS_X, e.ABS_Y, e.ABS_RX, e.ABS_RY)]
axes += [(axis, trigger) for axis in (e.ABS_Z, e.ABS_RZ)] + [(axis, hat) for axis in (e.ABS_HAT0X, e.ABS_HAT0Y)]
pad = UInput({e.EV_KEY: list(BUTTONS.values()), e.EV_ABS: axes}, name="Microsoft X-Box 360 pad",
             vendor=0x045E, product=0x028E, version=0x0110, bustype=e.BUS_USB)
print(pad.device, flush=True)


def put(names, down):
    for name in names:
        if name in HAT:
            axis, way = HAT[name]
            pad.write(e.EV_ABS, axis, way if down else 0)
        else:
            pad.write(e.EV_KEY, BUTTONS[name], int(down))
    pad.syn()


while True:
    with open(sys.argv[1]) as asked:
        for line in asked:
            names = line.split("+") if (line := line.strip()) else []
            put(names, True)
            time.sleep(0.12)
            put(names, False)
            time.sleep(0.12)
