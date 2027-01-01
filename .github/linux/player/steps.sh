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
# "Play with a friend" is beside it, and only the button's place tells them apart.
xdotool mousemove 434 358 sleep 0.3 click 1
sleep 2
keep how-to
click "Watch the guide"
sleep 2
echo "The browser got $(cat "$HOME/link.txt")"
echo "Lines about the AppImage in what it was started with: $(grep -cE "mount_|^APPDIR|^APPIMAGE" "$HOME/link-env.txt")"
keep guide
click "Play" 20 -1
sleep 2
keep starting
find_words "test of controllers" 120 || fail "the game runs"
echo "ok    the game runs"
sleep 5
keep playing
pid=$(cemu)
echo "Cemu is $pid: $(tr '\0' ' ' < /proc/$pid/cmdline)"
echo "Lines about the AppImage in what it was started with: $(tr '\0' '\n' < /proc/$pid/environ | grep -E "mount_" | tee /dev/stderr | wc -l)"
echo "Files it uses from the AppImage: $(grep -c "mount_" /proc/$pid/maps)"
front_is Cemu && echo "ok    the game is in front"
xdotool getactivewindow getwindowname
press South
sleep 2
keep button
press Guide
sleep 6
keep menu
xdotool getactivewindow getwindowname
press South
sleep 2
keep button-in-menu
press Guide
sleep 3
keep playing-again
xdotool getactivewindow getwindowname
press South
sleep 2
keep button-again
press Back+Start
sleep 5
keep big-picture
click "Quit game"
sleep 2
keep quitting
within "the game has ended" 30 eval '! pgrep -f "Omoio/cemu/app/.*Cemu"'
sleep 3
keep after
tell_log
