#!/bin/bash
# Opens Omoio's one file in a container of another system, on a screen nobody
# sees, and sees that its library came up: open.sh <system> <folder with the file>
# What is installed first is on each of their desktops already (the .manifest
# beside Ubuntu's, Kubuntu's and Lubuntu's, 22.04 to 26.04, 2 January 2027).
set -euo pipefail
system=$1 made=$2
case $system in
  ubuntu:*)
    export DEBIAN_FRONTEND=noninteractive
    apt-get update -qq
    apt-get install -y -qq xvfb dbus dbus-x11 imagemagick x11-utils libgl1 libegl1 libgles2 libgl1-mesa-dri libgtk-3-0 fonts-dejavu-core > /dev/null 2>&1 \
      || apt-get install -y -qq xvfb dbus dbus-x11 imagemagick x11-utils libgl1 libegl1 libgles2 libgl1-mesa-dri libgtk-3-0t64 fonts-dejavu-core > /dev/null ;;
  fedora:*)
    dnf install -y -q xorg-x11-server-Xvfb dbus-daemon dbus-x11 ImageMagick mesa-libGL mesa-libEGL libglvnd-gles mesa-dri-drivers gtk3 dejavu-sans-fonts > /dev/null ;;
  arch*|manjaro*)
    pacman -Syu --noconfirm --needed xorg-server-xvfb dbus imagemagick gtk3 mesa ttf-dejavu > /dev/null ;;
esac
. /etc/os-release
name=$(echo "$ID-${VERSION_ID:-rolling}" | tr -d '"')
echo "$PRETTY_NAME, $(ldd --version | head -1)" | tee "$made/$name.txt"
Xvfb :7 -screen 0 1400x900x24 &
sleep 3
export DISPLAY=:7 APPIMAGE_EXTRACT_AND_RUN=1
dbus-run-session -- "$made"/Omoio-*.AppImage > /tmp/said 2>&1 & omoio=$!
log=~/.local/share/Omoio/logs/omoio.log
for _ in $(seq 60); do
  grep -qs "library is on the screen" "$log" && break
  sleep 1
done
sleep 5
import -window root "$made/$name.png" || magick import -window root "$made/$name.png" || true
cat "$log" /tmp/said | tee -a "$made/$name.txt"
grep -q "library is on the screen" "$log"
kill -0 $omoio
