#!/bin/bash
# Readies GitHub's PC for play.sh and runs it on the desktop $1, with the AppImage
# $2 and the Wii U program $3, and its pictures in $4: on GitHub's own Ubuntu, or
# on Arch, which CachyOS is made from, under KDE's window manager and Wayland.
# Neither has libfuse2, as new systems don't.
set -e
here=$(dirname "$(realpath "$0")")
desktop=$1
app=$(realpath "$2")
pictures=$(realpath -m "$4")
work=$(mktemp -d)
mkdir -p "$pictures"
chmod +x "$here"/*.sh "$here"/../*.sh
"$here/game.sh" "$work/Made up game" "$3"
sudo apt-get update -qq
sudo DEBIAN_FRONTEND=noninteractive apt-get install -y python3-evdev fuse3 > /dev/null
sudo modprobe uinput || { sudo apt-get install -y "linux-modules-extra-$(uname -r)" > /dev/null && sudo modprobe uinput; }
mkfifo "$work/pad"
sudo python3 "$here/../pad.py" "$work/pad" &
sleep 3
sudo chmod a+rw /dev/input/event* "$work/pad" /dev/fuse
if [ "$desktop" = openbox ]; then
  sudo DEBIAN_FRONTEND=noninteractive apt-get install -y --no-install-recommends xvfb openbox xdotool mesa-vulkan-drivers \
    libgl1-mesa-dri imagemagick dbus dbus-x11 libegl1 libgles2 libopengl0 libsm6 pulseaudio tesseract-ocr python3-pil gdb > /dev/null
  export HOME=$work/home OMOIO_PAD=$work/pad
  mkdir -p "$HOME"
  dbus-run-session -- xvfb-run -s "-screen 0 1400x900x24" bash -c "
    openbox & sleep 2
    pulseaudio --start --exit-idle-time=-1 --load=module-null-sink || true
    timeout -k 10 900 '$here/play.sh' '$app' '$work/Made up game' '$pictures'"
else
  docker run --rm --privileged --shm-size=2g -v /dev/input:/dev/input -v /run/udev:/run/udev:ro -v "$here/..:$here/.." \
    -v "$work:$work" -v "$app:$app" -v "$pictures:$pictures" -e HOME="$work/home" -e OMOIO_PAD="$work/pad" archlinux:latest bash -ec "
      pacman -Syu --noconfirm --needed dbus gtk3 mesa vulkan-swrast ttf-dejavu xorg-xwayland xdotool libglvnd libsm pulseaudio fuse3 \
        kwin python-dbus python-pillow tesseract tesseract-data-eng procps-ng which > /dev/null
      dbus-run-session -- '$here/kwin.sh' '$app' '$work/Made up game' '$pictures'"
fi
