#!/bin/bash
# How often the official Cemu doesn't end well when asked for its version.
cd "$(mktemp -d)"
curl -sfLO https://github.com/cemu-project/Cemu/releases/download/v2.6/Cemu-2.6-x86_64.AppImage
chmod +x Cemu*.AppImage
./Cemu*.AppImage --appimage-extract > /dev/null
declare -A ends
for n in $(seq 1 300); do
  timeout 10 squashfs-root/AppRun --version > out.txt 2>&1 < /dev/null &
  asked=$!
  if [ -z "$traced" ]; then
    ( sleep 6; pid=$(pgrep -n Cemu) && sudo gdb -p "$pid" -batch -ex "thread apply all bt 25" 2>/dev/null | grep -E "^(#|Thread)" | cut -c1-200 > trace.txt ) &
    looks=$!
  fi
  wait $asked; code=$?
  kill $looks 2> /dev/null
  ends[$code]=$((${ends[$code]:-0} + 1))
  if [ $code != 0 ] && [ -z "$traced" ]; then traced=1; echo "try $n ended with $code"; tail -5 out.txt; cat trace.txt 2> /dev/null | head -80; fi
done
for code in "${!ends[@]}"; do echo "ended with $code: ${ends[$code]}"; done
