"""Opens the portal through libusb as an emulator does, and asks it to start.
Usage: read.py <libusb-1.0.dll>"""
import ctypes as c
import sys

usb = c.CDLL(sys.argv[1])
P, B, H, I = c.c_void_p, c.c_ubyte, c.c_ushort, c.c_uint
usb.libusb_open_device_with_vid_pid.restype = P
usb.libusb_open_device_with_vid_pid.argtypes = [P, H, H]
usb.libusb_claim_interface.argtypes = [P, c.c_int]
usb.libusb_control_transfer.argtypes = [P, B, B, H, H, P, H, I]
usb.libusb_interrupt_transfer.argtypes = [P, B, P, c.c_int, P, I]
usb.libusb_release_interface.argtypes = [P, c.c_int]
usb.libusb_close.argtypes = [P]
usb.libusb_error_name.restype = c.c_char_p


def check(what, code):
    print(what, code if code >= 0 else usb.libusb_error_name(code).decode())
    if code < 0:
        sys.exit(1)


check("init", usb.libusb_init(None))
portal = usb.libusb_open_device_with_vid_pid(None, 0x1430, 0x0150)
print("opened" if portal else "libusb can't open the portal")
if not portal:
    sys.exit(1)
check("claimed", usb.libusb_claim_interface(portal, 0))
heard = set()
for command, answer in ((b"R", b"R"), (b"A\x01", b"A"), (None, b"S")):
    if command:
        sent = c.create_string_buffer(command.ljust(32, b"\0"), 32)
        check("sent " + chr(command[0]), usb.libusb_control_transfer(portal, 0x21, 9, 0x0200, 0, sent, 32, 1000))
    for _ in range(20):  # what it said before the command can come first
        got, size = c.create_string_buffer(64), c.c_int()
        check("read", usb.libusb_interrupt_transfer(portal, 0x81, got, 32, c.byref(size), 1000))
        print(size.value, got.raw[:32].hex())
        if got.raw[:1] == answer:
            heard.add(answer)
            break
usb.libusb_release_interface(portal, 0)
usb.libusb_close(portal)
sys.exit(0 if heard == {b"R", b"A", b"S"} else 1)
