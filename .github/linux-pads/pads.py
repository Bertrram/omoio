"""Makes up the controllers of Omoio's Linux test (src-tauri/src/linux/pads_proof.rs)
with Linux's uinput, each with the name, ids, buttons and axes the kernel's own
driver gives a real one: xpad.c, hid-playstation.c, hid-nintendo.c and hid-steam.c
in drivers/ of Linux 6.12, and for Xbox over Bluetooth hid-input.c.

Reads one order a line, and answers each with a line once it is done:
  plug <kind>            answers with its number
  unplug <number>
  hold <number> <place>  and let <number> <place>"""
import sys

from evdev import AbsInfo, UInput, ecodes as e


def stick(reach=32768, fuzz=16, flat=128):
    return AbsInfo(0, -reach, reach - 1, fuzz, flat, 0)


def byte(rest=0):
    return AbsInfo(rest, 0, 255, 0, 0, 0)


HAT = AbsInfo(0, -1, 1, 0, 0, 0)
DPAD = {"Up": (17, -1), "Down": (17, 1), "Left": (16, -1), "Right": (16, 1)}
KEYS = {"South": 0x130, "East": 0x131, "LB": 0x136, "RB": 0x137, "Back": 0x13A, "Start": 0x13B, "Guide": 0x13C, "LS": 0x13D, "RS": 0x13E}
XBOX = {**KEYS, "West": 0x133, "North": 0x134}
BY_PLACE = {**KEYS, "West": 0x134, "North": 0x133}
STICKS = {code: stick() for code in (0, 1, 3, 4)}


def xbox(name, ids, trigger=255, more=()):
    pull = AbsInfo(0, 0, trigger, 0, 0, 0)
    return name, ids, [*XBOX.values(), *more], {**STICKS, 2: pull, 5: pull, 16: HAT, 17: HAT}, {**XBOX, **DPAD, "LT": (2, trigger), "RT": (5, trigger)}


def dongle():
    """Its d-pad is told twice, as buttons and as axes"""
    name, ids, keys, axes, places = xbox("Xbox 360 Wireless Receiver", (3, 0x045E, 0x0719, 0x0100), more=range(0x2C0, 0x2C4))
    both = {place: [at, 0x2C0 + n] for n, place in enumerate(("Left", "Right", "Up", "Down")) for at in [DPAD[place]]}
    return name, ids, keys, axes, {**places, **both}


def sony(name, ids):
    axes = {**{code: byte(128) for code in (0, 1, 3, 4)}, 2: byte(), 5: byte(), 16: HAT, 17: HAT}
    return name, ids, [*BY_PLACE.values(), 0x138, 0x139], axes, {**BY_PLACE, **DPAD, "LT": (2, 255), "RT": (5, 255)}


def switch_pro(name, ids):
    axes = {**{code: AbsInfo(0, -32767, 32767, 250, 500, 0) for code in (0, 1, 3, 4)}, 16: HAT, 17: HAT}
    places = {**BY_PLACE, "LT": 0x138, "RT": 0x139}
    return name, ids, [*places.values(), 0x135], axes, {**places, **DPAD}


def xbox_bluetooth():
    wide, pull = AbsInfo(32768, 0, 65535, 255, 4095, 0), AbsInfo(0, 0, 1023, 3, 63, 0)
    axes = {0: wide, 1: wide, 2: wide, 5: wide, 9: pull, 10: pull, 16: HAT, 17: HAT}
    places = {**XBOX, **DPAD, "LT": (10, 1023), "RT": (9, 1023)}
    return "Xbox Wireless Controller", (5, 0x045E, 0x0B13, 0x0520), [*range(0x130, 0x13F), 167], axes, places


def steam_deck():
    fine = AbsInfo(0, -32767, 32767, 0, 0, 6553)
    pull = AbsInfo(0, 0, 32767, 0, 0, 5461)
    places = {**XBOX, "Up": 0x220, "Down": 0x221, "Left": 0x222, "Right": 0x223}
    axes = {**{code: fine for code in (0, 1, 3, 4, 16, 17, 18, 19)}, 20: pull, 21: pull}
    keys = [*places.values(), 0x121, 0x122, 0x126, 0x138, 0x139, 0x224, 0x225, 0x226, 0x227]
    return "Steam Deck", (3, 0x28DE, 0x1205, 0x0111), keys, axes, {**places, "LT": (21, 32767), "RT": (20, 32767)}


KINDS = {
    "xbox-360": xbox("Microsoft X-Box 360 pad", (3, 0x045E, 0x028E, 0x0114)),
    "xbox-360-dongle": dongle(),
    "xbox-series": xbox("Microsoft Xbox Series S|X Controller", (3, 0x045E, 0x0B12, 0x0520), 1023, [167]),
    "xbox-bluetooth": xbox_bluetooth(),
    "ps4": sony("Sony Interactive Entertainment Wireless Controller", (3, 0x054C, 0x09CC, 0x8111)),
    "ps4-bluetooth": sony("Wireless Controller", (5, 0x054C, 0x09CC, 0x8100)),
    "ps5": sony("Sony Interactive Entertainment DualSense Wireless Controller", (3, 0x054C, 0x0CE6, 0x8111)),
    "ps5-bluetooth": sony("DualSense Wireless Controller", (5, 0x054C, 0x0CE6, 0x8100)),
    "switch-pro": switch_pro("Nintendo Co., Ltd. Pro Controller", (3, 0x057E, 0x2009, 0x8111)),
    "switch-pro-bluetooth": switch_pro("Pro Controller", (5, 0x057E, 0x2009, 0x8001)),
    "steam-deck": steam_deck(),
    "steams-own": xbox("Microsoft X-Box 360 pad 0", (3, 0x28DE, 0x11FF, 0x0001)),
}


def beside(kind, name):
    """What a PlayStation pad has besides its buttons: a touchpad and its motion,
    each a device of its own, which are no pads"""
    _, (bus, vendor, product, version), *_ = KINDS[kind]
    about = {"bustype": bus, "vendor": vendor, "product": product, "version": version}
    wide, high, one, turn = AbsInfo(0, 0, 1919, 0, 0, 0), AbsInfo(0, 0, 1079, 0, 0, 0), AbsInfo(0, 0, 1, 0, 0, 0), AbsInfo(0, -32768, 32767, 16, 0, 8192)
    touch = {e.EV_KEY: [0x110, 0x145, 0x14A, 0x14D], e.EV_ABS: [(0, wide), (1, high), (0x2F, one), (0x35, wide), (0x36, high), (0x39, AbsInfo(0, 0, 65535, 0, 0, 0))]}
    yield UInput(touch, name=f"{name} Touchpad", input_props=[0, 2], **about)
    yield UInput({e.EV_ABS: [(code, turn) for code in range(6)]}, name=f"{name} Motion Sensors", input_props=[6], **about)


plugged = []
for line in sys.stdin:
    what, *about = line.rstrip("\n").split(" ", 2)
    if what == "plug":
        name, (bus, vendor, product, version), keys, axes, places = KINDS[about[0]]
        pad = UInput({e.EV_KEY: sorted(keys), e.EV_ABS: sorted(axes.items())}, name=name, bustype=bus, vendor=vendor, product=product, version=version)
        others = [*beside(about[0], name)] if vendor == 0x054C else []
        plugged.append((pad, places, axes, others))
        print(len(plugged) - 1, flush=True)
        continue
    pad, places, axes, others = plugged[int(about[0])]
    if what == "unplug":
        for one in [pad, *others]:
            one.close()
    else:
        here = places[about[1]]
        for at in here if isinstance(here, list) else [here]:
            if isinstance(at, tuple):
                pad.write(e.EV_ABS, at[0], at[1] if what == "hold" else axes[at[0]].value)
            else:
                pad.write(e.EV_KEY, at, int(what == "hold"))
        pad.syn()
    print("done", flush=True)
