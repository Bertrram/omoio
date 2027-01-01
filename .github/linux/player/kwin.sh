#!/bin/bash
# play.sh under KWin and Wayland, on a screen nobody sees.
here=$(dirname "$(realpath "$0")")
export XDG_RUNTIME_DIR=/tmp/run KWIN_SCREENSHOT_NO_PERMISSION_CHECKS=1 OMOIO_SHOT="python3 $here/../shot-kwin.py"
mkdir -p -m 700 $XDG_RUNTIME_DIR
mkdir -p -m 1777 /tmp/.X11-unix
mkdir -p "$HOME/.config"
# So xdotool's keys and mouse are let in, as real ones are.
printf '[Xwayland]\nXwaylandEisNoPrompt=true\n' > "$HOME/.config/kwinrc"
pulseaudio --start --exit-idle-time=-1 --load=module-null-sink || true
cat > /tmp/inside.sh <<X
timeout -k 10 900 "$here/play.sh" "$1" "$2" "$3"
echo \$? > /tmp/ended
X
chmod +x /tmp/inside.sh
kwin_wayland --virtual --width 1400 --height 900 --xwayland --socket wayland-9 --exit-with-session "bash /tmp/inside.sh" > /tmp/kwin.out 2>&1
cat /tmp/kwin.out
exit "$(cat /tmp/ended || echo 1)"
