#!/bin/bash
# Readies GitHub's PC for menus.sh and runs it: the controller, and for a
# Wayland desktop an Arch container, as CachyOS is made from Arch.
set -e
here=$(dirname "$(realpath "$0")")
desktop=$1
proof=$2
chmod +x "$proof/omoio-tests" "$here"/*.sh
sudo apt-get update -qq
sudo DEBIAN_FRONTEND=noninteractive apt-get install -y python3-evdev > /dev/null
sudo modprobe uinput || sudo apt-get install -y "linux-modules-extra-$(uname -r)" > /dev/null && sudo modprobe uinput || true
ls -la /dev/uinput
rm -f "$proof/pad"
mkfifo "$proof/pad"
sudo python3 "$here/pad.py" "$proof/pad" &
sleep 3
sudo chmod a+rw /dev/input/event* "$proof/pad"
ls -la /dev/input /dev/dri || true

case $desktop in
  openbox* | kwin_x11)
    wm=$([ "$desktop" = kwin_x11 ] && echo kwin-x11 || echo openbox)
    sudo DEBIAN_FRONTEND=noninteractive apt-get install -y --no-install-recommends libwebkit2gtk-4.1-0 xvfb "$wm" xterm xdotool \
      mesa-vulkan-drivers libgl1-mesa-dri imagemagick dbus dbus-x11 libegl1 libopengl0 pulseaudio xdg-utils > /dev/null
    dbus-run-session -- "$here/menus.sh" "$desktop" "$proof"
    ;;
  *)
    declare -A needs=([kwin]="kwin python-dbus python-pillow" [gnome]="gnome-shell python-dbusmock" [gamescope]=gamescope)
    docker run --rm --privileged --shm-size=2g -v /dev/input:/dev/input -v /run/udev:/run/udev:ro -v "$here:$here" -v "$proof:$proof" \
      archlinux:latest bash -ec "
        pacman -Syu --noconfirm --needed dbus gtk3 webkit2gtk-4.1 mesa vulkan-swrast ttf-dejavu xorg-xwayland xdotool libglvnd \
          libsm pulseaudio xdg-utils foot ${needs[$desktop]} > /dev/null
        dbus-run-session -- '$here/menus.sh' $desktop '$proof'"
    ;;
esac
