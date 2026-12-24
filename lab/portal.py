"""A stand-in for a PlayStation Portal of Power, served over USB/IP on port 3240.

The descriptors are a real PS3 Traptanium Portal's, captured with Wireshark by
github.com/alexander-shaffer/skylanders-portal-emulator (UsbDescriptors.cpp).
The answers to commands are the ones RPCS3's own portal gives (Skylander.cpp).
The wire format is the kernel's docs/usb/usbip_protocol.html.
"""
import collections
import socket
import struct
import threading
import time

BUSID = b"1-1"
DEVICE = bytes.fromhex("12010002000000403014500100010102" "0001")
CONFIG = bytes.fromhex("0902290001010080fa" "090400000203000000" "09211101000122" "1d00" "07058103400001" "07050203400001")
REPORT = bytes.fromhex("0600ff0901a1011901294015002 6ff00750895208100190129ff9100c0".replace(" ", ""))
STRINGS = [b"\x04\x03\x09\x04"] + [bytes([2 + 2 * len(s), 3]) + s.encode("utf-16-le") for s in ("Activision", "Spyro Porta")]
STALL = -32
assert (len(DEVICE), len(CONFIG), len(REPORT)) == (18, 41, 29)


def answer(setup, data):
    """Status and data for one control transfer."""
    kind, request, value, index, length = struct.unpack("<BBHHH", setup)
    if request == 6 and kind in (0x80, 0x81):
        which, number = value >> 8, value & 0xFF
        found = {1: DEVICE, 2: CONFIG, 0x21: CONFIG[18:27], 0x22: REPORT}.get(which)
        if which == 3 and number < len(STRINGS):
            found = STRINGS[number]
        return (0, found[:length]) if found else (STALL, b"")
    if (kind, request) in ((0x80, 0), (0x81, 0), (0x82, 0)):
        return 0, b"\0\0"[:length]
    if (kind, request) == (0x80, 8):
        return 0, b"\1"
    # Address, feature, configuration, interface, and HID's report and idle.
    if (kind, request) in ((0, 9), (1, 11), (0, 1), (0, 3), (1, 1), (2, 1), (0x21, 9), (0x21, 10)):
        return 0, b""
    return STALL, b""


class Portal:
    def __init__(self, link):
        self.link = link
        self.lock = threading.Lock()
        self.waiting = collections.OrderedDict()  # interrupt reads by number
        self.replies = collections.deque()
        self.active = False
        self.count = 0
        self.open = True

    def done(self, seq, status, data=b"", length=None):
        head = struct.pack(">IIIIIiiiii8x", 3, seq, 0, 0, 0, status, len(data) if length is None else length, 0, 0, 0)
        self.link.sendall(head + data)

    def command(self, data):
        print("command", data[:4].hex(), flush=True)
        name = data[:1]
        if name == b"R":
            self.active = False
            self.replies.append(bytes([0x52, 2, 0x18]).ljust(32, b"\0"))
        elif name == b"A":
            self.active = data[1:2] == b"\1"
            self.replies.append(bytes([0x41, data[1], 0xFF, 0x77]).ljust(32, b"\0"))

    def tick(self):
        """A real portal says every 20 ms or so what stands on it."""
        while self.open:
            time.sleep(0.02)
            with self.lock:
                if self.active and not self.replies:
                    self.count = (self.count + 1) & 0xFF
                    self.replies.append(bytes([0x53, 0, 0, 0, 0, self.count, 1]).ljust(32, b"\0"))
                while self.waiting and self.replies:
                    seq, _ = self.waiting.popitem(last=False)
                    self.done(seq, 0, self.replies.popleft())

    def serve(self):
        threading.Thread(target=self.tick, daemon=True).start()
        while True:
            head = read(self.link, 48)
            kind, seq, _, inward, endpoint = struct.unpack(">5I", head[:20])
            if kind == 2:
                victim = struct.unpack(">I", head[20:24])[0]
                with self.lock:
                    gone = self.waiting.pop(victim, None)
                    self.link.sendall(struct.pack(">IIIIIi24x", 4, seq, 0, 0, 0, -104 if gone else 0))
                continue
            length = struct.unpack(">i", head[24:28])[0]
            data = b"" if inward else read(self.link, length)
            with self.lock:
                if endpoint == 0:
                    status, back = answer(head[40:48], data)
                    print("control", head[40:48].hex(), "->", status, back.hex(), flush=True)
                    if head[40:42] == b"\0\x09":  # a new configuration starts it afresh
                        self.active = False
                        self.replies.clear()
                    if head[40:42] == b"\x21\x09":
                        self.command(data)
                    self.done(seq, status, back, None if inward else len(data))
                elif inward:
                    self.waiting[seq] = length
                else:
                    self.done(seq, 0, b"", len(data))


def read(link, count):
    got = b""
    while len(got) < count:
        more = link.recv(count - len(got))
        if not more:
            raise ConnectionError
        got += more
    return got


def about():
    """The device as USB/IP lists it: path, bus id, bus 1, device 1, full speed."""
    return (b"/sys/devices/portal/1-1".ljust(256, b"\0") + BUSID.ljust(32, b"\0")
            + struct.pack(">IIIHHHBBBBBB", 1, 1, 2, 0x1430, 0x0150, 0x0100, 0, 0, 0, 1, 1, 1))


def client(link):
    link.setsockopt(socket.IPPROTO_TCP, socket.TCP_NODELAY, 1)
    portal = None
    try:
        version, code, _ = struct.unpack(">HHI", read(link, 8))
        print("asked", hex(version), hex(code), flush=True)
        if code == 0x8005:
            link.sendall(struct.pack(">HHII", 0x0111, 5, 0, 1) + about() + bytes([3, 0, 0, 0]))
        elif code == 0x8003:
            here = read(link, 32).rstrip(b"\0") == BUSID
            link.sendall(struct.pack(">HHI", 0x0111, 3, 0 if here else 1) + (about() if here else b""))
            if here:
                portal = Portal(link)
                portal.serve()
    except (ConnectionError, OSError):
        print("client gone", flush=True)
    finally:
        if portal:
            portal.open = False
        link.close()


if __name__ == "__main__":
    server = socket.create_server(("127.0.0.1", 3240))
    print("portal ready", flush=True)
    while True:
        threading.Thread(target=client, args=(server.accept()[0],), daemon=True).start()
