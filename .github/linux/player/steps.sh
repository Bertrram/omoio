# What the player does, read by play.sh.
click "Wii U games"
click "Continue"
keep emulators
click "Install"
sleep 5
keep installing
within "Cemu is installed" 240 test -f "$HOME/.local/share/Omoio/cemu/omoio-version.txt"
sleep 3
keep installed
click "Continue"
keep controller
