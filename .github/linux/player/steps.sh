# What the player does, read by play.sh.
click "Wii U games"
click "Continue"
sleep 1
keep emulators
within "Cemu is installed" 240 test -f "$HOME/.local/share/Omoio/cemu/omoio-version.txt"
sleep 3
keep installed
click "Continue"
sleep 1
press South
sleep 2
keep controller
click "Continue" 5
keep bring-over
click "Skip for now"
keep first-game
click "Import game"
keep import
click "Choose a folder" 20 1
sleep 3
keep folder
xdotool type --delay 60 "$2"
sleep 1
keep folder-typed
click "Open"
sleep 4
keep imported
xdotool key Escape
sleep 2
keep library
click "Skylanders Trap Team"
sleep 2
keep game
click "Play"
keep how-to
click "Watch the guide"
sleep 2
echo "The browser got $(cat "$HOME/link.txt") and of the AppImage: $(grep -E "mount_|APPDIR|APPIMAGE" "$HOME/link-env.txt" | tr '\n' ' ')"
keep guide
click "Play" 20 -1
within "the game runs" 120 eval 'xdotool search --name "FPS: [0-9]"'
sleep 5
keep playing
pid=$(cemu)
echo "Cemu is $pid: $(tr '\0' ' ' < /proc/$pid/cmdline)"
echo "What Omoio's AppImage has to do with it:"
tr '\0' '\n' < /proc/$pid/environ | grep -E "mount_|APPDIR|APPIMAGE|LD_|GTK|GDK|QT_" || true
grep -c "mount_" /proc/$pid/maps || true
press Guide
sleep 5
keep menu
press Guide
sleep 3
keep playing-again
press Back+Start
sleep 4
keep big-picture
