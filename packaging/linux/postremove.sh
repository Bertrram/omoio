#!/bin/sh
# rpm leaves the folders a package made. Only empty ones go, so an upgrade
# keeps everything.
rmdir /usr/lib/Omoio/emulators /usr/lib/Omoio/licences /usr/lib/Omoio >/dev/null 2>&1 || true
if command -v udevadm >/dev/null 2>&1 && [ -d /run/udev ]; then
    udevadm control --reload-rules >/dev/null 2>&1 || true
fi
exit 0
