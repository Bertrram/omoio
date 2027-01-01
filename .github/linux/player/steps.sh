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
# The line to type in only comes with the first letter, and takes its time.
xdotool type "${2:0:1}"
sleep 1
xdotool type --delay 60 "${2:1}"
sleep 1
keep folder-typed
click "Open"
# The first click may only close the list of folders under what was typed.
sleep 1
find_words "Cancel" 2 && click "Open"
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
echo "New in what it was started with:"
not_the_players "$HOME/link-env.txt"
! grep -v "^PWD=" "$HOME/link-env.txt" | grep -q "\.mount_" || echo "WRONG the browser got Omoio's own libraries"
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
tr '\0' '\n' < /proc/$pid/environ > /tmp/cemu-env.txt
echo "New in what it was started with:"
not_the_players /tmp/cemu-env.txt
echo "Files it uses from the AppImage: $(grep -c "mount_" /proc/$pid/maps)"
[ -n "$pid" ] && ! grep -q "\.mount_" /proc/$pid/maps /tmp/cemu-env.txt || fail "Cemu keeps to its own libraries"
echo "ok    Cemu keeps to its own libraries"
within "the game is in front" 10 front_is Cemu
press South
sleep 2
keep button
press Guide
sleep 6
keep menu
within "the menu is in front" 10 front_is Portal
find_words "Game modes" 10 || fail "the menu is on the screen"
press South
sleep 2
keep button-in-menu
press Guide
sleep 3
keep playing-again
within "the game is in front again" 10 front_is Cemu
find_words "test of controllers" 10 || fail "the game is on the screen again"
press South
sleep 2
keep button-again
press Back+Start
sleep 5
keep big-picture
click "Quit game"
keep quitting
click "Quit game" 10 -1
within "the game has ended" 30 eval '! kill -0 $pid'
sleep 3
keep after
tell_log
