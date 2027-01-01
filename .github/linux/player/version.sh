#!/bin/bash
# How often the official Cemu doesn't end when asked for its version, and where it is then.
pulseaudio --start --exit-idle-time=-1 --load=module-null-sink || true
openbox & sleep 2
cd "$(mktemp -d)"
curl -sfLO https://github.com/cemu-project/Cemu/releases/download/v2.6/Cemu-2.6-x86_64.AppImage
chmod +x Cemu*.AppImage
bad=0
for round in $(seq 1 12); do
  rm -rf squashfs-root
  ./Cemu*.AppImage --appimage-extract > /dev/null
  for n in $(seq 1 15); do
    GDK_BACKEND=x11 QT_QPA_PLATFORM=xcb squashfs-root/AppRun --version > out.txt 2> err.txt < /dev/null &
    asked=$!
    for wait in $(seq 1 100); do kill -0 $asked 2> /dev/null || break; sleep 0.1; done
    if kill -0 $asked 2> /dev/null; then
      bad=$((bad + 1))
      echo "round $round try $n hangs, and said: $(cat out.txt) / $(tail -3 err.txt)"
      if [ $bad -le 2 ]; then
        ps -ef | grep -i "appRun\|cemu" | grep -v grep | head
        sudo gdb -p "$asked" -batch -ex "info sharedlibrary" -ex "thread apply all bt 30" 2> gdb.txt | grep -E "^(#|Thread)" | cut -c1-240 | head -120
        tail -3 gdb.txt
      fi
      kill -9 $asked
    fi
    wait $asked
  done
done
echo "hangs: $bad of 180 on $(grep -m1 "model name" /proc/cpuinfo)"
