click "Wii U games"
click "Continue"
sleep 20
tell_log | tail -3
cd "$HOME/.local/share/Omoio/cemu" && ls
bad=0
for n in $(seq 1 150); do
  APPDIR=$PWD/app APPIMAGE=$PWD/emulator.AppImage GDK_BACKEND=x11 QT_QPA_PLATFORM=xcb SDL_JOYSTICK_HIDAPI=0 app/AppRun --version > /tmp/out.txt 2> /tmp/err.txt < /dev/null &
  asked=$!
  for wait in $(seq 1 80); do kill -0 $asked 2> /dev/null || break; sleep 0.1; done
  if kill -0 $asked 2> /dev/null; then
    bad=$((bad + 1))
    echo "try $n hangs, and said: $(cat /tmp/out.txt) / $(tail -3 /tmp/err.txt)"
    if [ $bad -le 2 ]; then
      ps -ef --forest | tail -30 | cut -c1-200
      sudo gdb -p "$asked" -batch -ex "thread apply all bt 30" 2> /tmp/gdb.txt | grep -E "^(#|Thread)" | cut -c1-240 | head -120
    fi
    kill -9 $asked
  fi
  wait $asked
done
echo "hangs: $bad of 150"
