#!/bin/sh
# Tells udev of Omoio's rule, so no restart is needed. Quiet where there is no
# udev, as in a container.
if command -v udevadm >/dev/null 2>&1 && [ -d /run/udev ]; then
    modprobe uinput >/dev/null 2>&1 || true
    udevadm control --reload-rules >/dev/null 2>&1 || true
    udevadm trigger --action=change --subsystem-match=misc --subsystem-match=hidraw --subsystem-match=usb \
        >/dev/null 2>&1 || true
fi
exit 0
