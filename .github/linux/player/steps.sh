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
of_their_own "$HOME/link-env.txt" || fail "the browser gets nothing of Omoio's"
echo "ok    the browser gets nothing of Omoio's"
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
of_their_own /proc/$pid/environ /proc/$pid/maps || fail "Cemu gets nothing of Omoio's"
echo "ok    Cemu gets nothing of Omoio's"
within "the game is in front" 10 front_is Cemu
press Guide
sleep 6
keep menu
within "the menu is in front" 10 front_is Portal
find_words "Game modes" 10 || fail "the menu is on the screen"
# The first figure shown goes on with A, which takes the Cemu Omoio set up.
press South
find_words "on the portal" 20 || fail "a figure goes on the portal"
echo "ok    a figure goes on the portal"
keep figure
press Guide
sleep 3
keep playing-again
within "the game is in front again" 10 front_is Cemu
find_words "test of controllers" 10 || fail "the game is on the screen again"
press Back+Start
sleep 5
keep big-picture
click "Quit game"
keep quitting
press DPadRight
press South
within "the game has ended" 30 eval '! kill -0 $pid'
sleep 3
keep after
tell_log
