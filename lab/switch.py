"""Puts the portal on Windows' own WinUSB driver, or back on its usual one.
Usage: switch.py list|winusb|usual

What Device Manager does with "Let me pick from a list": the drivers of
winusb.inf, listed by class, and DiInstallDevice for the one called WINUSB.
Structs and values are SetupAPI.h's and newdev.h's."""
import ctypes as c
import ctypes.wintypes as w
import re
import sys
import uuid
import winreg

setup = c.WinDLL("setupapi", use_last_error=True)
newdev = c.WinDLL("newdev", use_last_error=True)
P = c.c_void_p


class Guid(c.Structure):
    _fields_ = [("raw", c.c_ubyte * 16)]


class DevInfo(c.Structure):
    _fields_ = [("size", w.DWORD), ("cls", Guid), ("inst", w.DWORD), ("reserved", c.c_size_t)]


class Params(c.Structure):
    _fields_ = [("size", w.DWORD), ("flags", w.DWORD), ("flags_ex", w.DWORD), ("parent", P), ("handler", P),
                ("context", P), ("queue", P), ("cls_reserved", c.c_size_t), ("reserved", w.DWORD), ("path", c.c_wchar * 260)]


class Driver(c.Structure):
    _fields_ = [("size", w.DWORD), ("type", w.DWORD), ("reserved", c.c_size_t), ("description", c.c_wchar * 256),
                ("maker", c.c_wchar * 256), ("provider", c.c_wchar * 256), ("date", w.FILETIME), ("version", c.c_ulonglong)]


for name, args, back in (
        ("SetupDiGetClassDevsW", [P, c.c_wchar_p, P, w.DWORD], P),
        ("SetupDiEnumDeviceInfo", [P, w.DWORD, P], w.BOOL),
        ("SetupDiGetDeviceInstanceIdW", [P, P, c.c_wchar_p, w.DWORD, P], w.BOOL),
        ("SetupDiGetDeviceInstallParamsW", [P, P, P], w.BOOL),
        ("SetupDiSetDeviceInstallParamsW", [P, P, P], w.BOOL),
        ("SetupDiBuildDriverInfoList", [P, P, w.DWORD], w.BOOL),
        ("SetupDiEnumDriverInfoW", [P, P, w.DWORD, w.DWORD, P], w.BOOL),
        ("SetupDiSetSelectedDriverW", [P, P, P], w.BOOL),
        ("SetupDiSetDeviceRegistryPropertyW", [P, P, w.DWORD, c.c_wchar_p, w.DWORD], w.BOOL),
        ("SetupDiCreateDeviceInfoList", [P, P], P),
        ("SetupDiOpenDeviceInfoW", [P, c.c_wchar_p, P, w.DWORD, P], w.BOOL),
        ("SetupDiOpenDevRegKey", [P, P, w.DWORD, w.DWORD, w.DWORD, w.DWORD], P)):
    getattr(setup, name).argtypes, getattr(setup, name).restype = args, back
newdev.DiInstallDevice.argtypes = [P, P, P, P, w.DWORD, P]


def ok(what, result):
    if not result:
        print(what, "failed", hex(c.get_last_error() & 0xFFFFFFFF))
        sys.exit(1)
    return result


info, name, devices = DevInfo(size=c.sizeof(DevInfo)), c.create_unicode_buffer(300), None
me = c.byref(info)


def find():
    global devices
    devices = setup.SetupDiGetClassDevsW(None, "USB", None, 0x2 | 0x4)  # DIGCF_PRESENT | DIGCF_ALLCLASSES
    index = 0
    while True:
        ok("finding the portal", setup.SetupDiEnumDeviceInfo(devices, index, me))
        ok("its name", setup.SetupDiGetDeviceInstanceIdW(devices, me, name, 300, None))
        if re.match(r"USB\\VID_1430&PID_0150\\", name.value, re.I):
            break
        index += 1
    print("portal", name.value, "class", uuid.UUID(bytes_le=bytes(info.cls.raw)))


def set_class(guid):
    ok("class", setup.SetupDiSetDeviceRegistryPropertyW(devices, me, 8, guid, 2 * len(guid) + 2))  # SPDRP_CLASSGUID
    find()


def winusb():
    params = Params(size=c.sizeof(Params))
    ok("params", setup.SetupDiGetDeviceInstallParamsW(devices, me, c.byref(params)))
    params.flags |= 0x10000  # DI_ENUMSINGLEINF
    params.flags_ex |= 0x800  # DI_FLAGSEX_ALLOWEXCLUDEDDRVS
    params.path = r"C:\Windows\INF\winusb.inf"
    ok("set params", setup.SetupDiSetDeviceInstallParamsW(devices, me, c.byref(params)))
    ok("list", setup.SetupDiBuildDriverInfoList(devices, me, 1))  # SPDIT_CLASSDRIVER
    found, i = None, 0
    while True:
        driver = Driver(size=c.sizeof(Driver))
        if not setup.SetupDiEnumDriverInfoW(devices, me, 1, i, c.byref(driver)):
            break
        print("offered:", driver.description, "|", driver.maker, "|", driver.provider)
        if driver.description == "WinUsb Device":
            found = driver
        i += 1
    if not found:
        print("winusb.inf offers nothing", hex(c.get_last_error()))
    return found


def parameters():
    key = setup.SetupDiOpenDevRegKey(devices, me, 1, 0, 1, winreg.KEY_ALL_ACCESS)  # DICS_FLAG_GLOBAL, DIREG_DEV
    if key == P(-1).value:
        ok("Device Parameters", 0)
    return key


find()
VALUE = "DeviceInterfaceGUIDs"
what = sys.argv[1]
restart = w.BOOL()
if what == "list":
    # Can the list be had without writing the device's class to the registry?
    info.cls = Guid((c.c_ubyte * 16)(*uuid.UUID("88BAE032-5A81-49f0-BC3D-A4FF138216D6").bytes_le))
    winusb()
elif what == "inherit":
    # The list is built for a set with no class, and the portal opened into it
    # with that list, so nothing of the portal's is written before the install.
    # No DeviceInterfaceGUIDs either.
    portal, me = name.value, None
    devices = setup.SetupDiCreateDeviceInfoList(None, None)
    driver = winusb()
    if not driver:
        sys.exit(1)
    info = DevInfo(size=c.sizeof(DevInfo))
    me = c.byref(info)
    ok("open", setup.SetupDiOpenDeviceInfoW(devices, portal, None, 2, me))  # DIOD_INHERIT_CLASSDRVS
    print("class", uuid.UUID(bytes_le=bytes(info.cls.raw)))
    driver, i = None, 0
    while True:
        each = Driver(size=c.sizeof(Driver))
        if not setup.SetupDiEnumDriverInfoW(devices, me, 1, i, c.byref(each)):
            break
        print("inherited:", each.description)
        driver = each if each.description == "WinUsb Device" else driver
        i += 1
    ok("an inherited driver", driver)
    ok("DiInstallDevice", newdev.DiInstallDevice(None, devices, me, c.byref(driver), 0, c.byref(restart)))
elif what == "winusb":
    driver = winusb()
    if not driver:
        # The list holds only drivers of the device's own class, so the portal
        # moves to winusb.inf's first, as picking a class in Device Manager does.
        old = "{" + str(uuid.UUID(bytes_le=bytes(info.cls.raw))) + "}"
        set_class("{88BAE032-5A81-49f0-BC3D-A4FF138216D6}")
        driver = winusb()
        if not driver:
            set_class(old)
            sys.exit(1)
    ok("select", setup.SetupDiSetSelectedDriverW(devices, me, c.byref(driver)))
    winreg.SetValueEx(parameters(), VALUE, 0, winreg.REG_MULTI_SZ, ["{" + str(uuid.uuid4()) + "}"])
    ok("DiInstallDevice", newdev.DiInstallDevice(None, devices, me, c.byref(driver), 0, c.byref(restart)))
else:
    try:
        winreg.DeleteValue(parameters(), VALUE)
    except FileNotFoundError:
        pass
    ok("DiInstallDevice", newdev.DiInstallDevice(None, devices, me, None, 0, c.byref(restart)))
print(what, "done, restart needed:", bool(restart.value))
