#!/bin/bash
# Omoio's menus over a running game, on one desktop: $1 is its name and $2 the
# folder with omoio-tests in it. The test is linux::proof::menus_come_over_a_game.
here=$(dirname "$(realpath "$0")")
desktop=$1
proof=$2
export HOME=$proof/home-$desktop OMOIO_PICTURES=$proof/pictures-$desktop
export OMOIO_PAD=$proof/pad
size=1280x720
# Omoio's own Cemu and a Wii U program that uses the portal, where the workflow
# has brought them. Without them the game is one made up for Dolphin.
if [ -f "$proof/cemu.AppImage" ]; then
  export OMOIO_CEMU=$proof/cemu.AppImage OMOIO_WIIU_PROGRAM=$proof/title.rpx
fi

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
rm -rf "$HOME" "$proof/ended-$desktop"
mkdir -p "$HOME" "$OMOIO_PICTURES"

wayland() {
  export XDG_RUNTIME_DIR=/tmp/run-$desktop
  mkdir -p -m 700 "$XDG_RUNTIME_DIR"
  mkdir -p -m 1777 /tmp/.X11-unix
}

case $desktop in
  openbox | openbox-nvidia | kwin_x11)
    # As Omoio does for NVIDIA's driver (linux::mind_nvidia).
    [ $desktop = openbox-nvidia ] && export WEBKIT_DISABLE_DMABUF_RENDERER=1
    export OMOIO_OTHER=xterm
    xvfb-run -s "-screen 0 ${size}x24" bash -c "dbus-update-activation-environment DISPLAY XAUTHORITY; ${desktop%-nvidia} > /tmp/$desktop.log 2>&1 & sleep 4; '$0' $desktop '$proof' inside"
    ;;
  kwin)
    wayland
    export KWIN_SCREENSHOT_NO_PERMISSION_CHECKS=1 OMOIO_SHOT="python3 $here/shot-kwin.py" OMOIO_OTHER=foot
    # So xdotool's keys are let in, as a keyboard's are
    mkdir -p "$HOME/.config"
    printf '[Xwayland]\nXwaylandEisNoPrompt=true\n' > "$HOME/.config/kwinrc"
    kwin_wayland --virtual --width 1280 --height 720 --xwayland --socket wayland-9 --exit-with-session "$0 $desktop $proof inside" > /tmp/$desktop.out 2>&1
    cat /tmp/$desktop.out
    ;;
  gnome)
    wayland
    export OMOIO_SHOT="$here/shot-gnome.sh" OMOIO_OTHER="$here/foot-gnome.sh"
    mkdir -p /run/dbus
    dbus-uuidgen --ensure
    dbus-daemon --system --fork
    # GNOME doesn't start without a login service, and a container has none
    python3 -m dbusmock --system --template logind > /dev/null &
    sleep 2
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
  gamescope)
    wayland
    export OMOIO_SHOT="$here/shot-gamescope.sh"
    gamescope --backend headless -W 1280 -H 720 -w 1280 -h 720 -- "$0" $desktop "$proof" inside > /tmp/$desktop.out 2>&1
    cat /tmp/$desktop.out
    ;;
esac
echo "::group::What $desktop said"; tail -50 /tmp/$desktop.log 2>/dev/null; echo "::endgroup::"
exit "$(cat "$proof/ended-$desktop" || echo 1)"
