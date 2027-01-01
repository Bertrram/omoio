#!/bin/bash
# Omoio's menus over a running game, on one desktop: $1 is its name and $2 the
# folder with omoio-tests in it. The test is linux::proof::menus_come_over_a_game.
here=$(dirname "$(realpath "$0")")
desktop=$1
proof=$2
export HOME=$proof/home-$desktop OMOIO_PICTURES=$proof/pictures-$desktop
export OMOIO_PAD=$proof/pad
rm -rf "$HOME"
mkdir -p "$HOME" "$OMOIO_PICTURES"
size=1280x720

run() {
  pulseaudio --start --exit-idle-time=-1 --load="module-null-sink" || true
  timeout 600 "$proof/omoio-tests" --ignored --exact linux::proof::menus_come_over_a_game --nocapture
  ended=$?
  echo "::group::What Omoio logged"; cat /tmp/omoio-test-logs/*/omoio.log; rm -rf /tmp/omoio-test-logs; echo "::endgroup::"
  echo "::group::The emulator's log"
  head -c 30000 "$HOME"/.local/share/Omoio/cemu/portable/log.txt "$HOME"/.local/share/Omoio/dolphin/User/Logs/dolphin.log
  echo "::endgroup::"
  echo $ended > "$proof/ended-$desktop"
}

if [ "$3" = inside ]; then
  run
  exit
fi
rm -f "$proof/ended-$desktop"

wayland() {
  export XDG_RUNTIME_DIR=/tmp/run-$desktop
  mkdir -p -m 700 "$XDG_RUNTIME_DIR"
  mkdir -p -m 1777 /tmp/.X11-unix
}

case $desktop in
  openbox | kwin_x11)
    export OMOIO_OTHER=xterm
    xvfb-run -s "-screen 0 ${size}x24" bash -c "$desktop > /tmp/$desktop.log 2>&1 & sleep 4; '$0' $desktop '$proof' inside"
    ;;
  kwin)
    wayland
    export KWIN_SCREENSHOT_NO_PERMISSION_CHECKS=1 OMOIO_SHOT="python3 $here/shot-kwin.py" OMOIO_OTHER=foot
    kwin_wayland --virtual --width 1280 --height 720 --xwayland --socket wayland-9 --exit-with-session "$0 $desktop $proof inside" > /tmp/$desktop.out 2>&1
    cat /tmp/$desktop.out
    ;;
  gnome)
    wayland
    export OMOIO_SHOT="$here/shot-gnome.sh" OMOIO_OTHER=foot
    gnome-shell --headless --virtual-monitor $size --unsafe-mode --wayland-display wayland-9 > /tmp/$desktop.log 2>&1 &
    sleep 12
    gdbus call --session --dest org.gnome.Shell --object-path /org/gnome/Shell --method org.gnome.Shell.Eval 'Main.overview.hide()'
    export WAYLAND_DISPLAY=wayland-9
    DISPLAY=$(ls /tmp/.X11-unix | sed 's/X/:/' | sort -V | head -1)
    export DISPLAY
    XAUTHORITY=$(ls "$XDG_RUNTIME_DIR"/.mutter-Xwaylandauth.* 2>/dev/null | head -1)
    export XAUTHORITY
    "$0" $desktop "$proof" inside
    ;;
esac
echo "::group::What $desktop said"; tail -50 /tmp/$desktop.log 2>/dev/null; echo "::endgroup::"
exit "$(cat "$proof/ended-$desktop" || echo 1)"
