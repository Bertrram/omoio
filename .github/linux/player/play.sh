#!/bin/bash
# Omoio's AppImage as a player has it: a home folder with nothing in it but the
# file in Downloads, the real emulators, a mouse and a controller, and only what
# is on the screen to go by. $1 is the AppImage, $2 the folder of a Wii U game and
# $3 where the pictures go. OMOIO_SHOT takes a picture of a desktop X11 can't see.
here=$(dirname "$(realpath "$0")")
pictures=$3
mkdir -p "$pictures" "$HOME/Downloads" "$HOME/bin"
# The player's web browser, which says what it was given to start with.
printf '#!/bin/sh\necho "$@" > "$HOME/link.txt"\nenv > "$HOME/link-env.txt"\n' > "$HOME/bin/xdg-open"
chmod +x "$HOME/bin/xdg-open"
export PATH=$HOME/bin:$PATH
unset APPIMAGE_EXTRACT_AND_RUN
log=$HOME/.local/share/Omoio/logs/omoio.log
step=0

shot() {
  rm -f /tmp/shot.png
  ${OMOIO_SHOT:-import -window root} /tmp/shot.png > /dev/null 2>&1
}
keep() {
  step=$((step + 1))
  shot
  cp /tmp/shot.png "$pictures/$(printf %02d $step)-$1.png"
}
tell_log() {
  echo "Omoio's log:"
  cut -c1-1500 "$log"
}
fail() {
  echo "WRONG $1"
  keep wrong
  python3 "$here/look.py" /tmp/shot.png
  tell_log
  exit 1
}
# Waits up to $2 seconds for the words $1, the one of number $3 if there are more.
find_words() {
  local until=$((SECONDS + $2))
  while [ $SECONDS -lt $until ]; do
    shot
    spot=$(python3 "$here/look.py" /tmp/shot.png "$1" "${3:-0}") && return 0
    sleep 1
  done
  return 1
}
click() {
  find_words "$1" "${2:-20}" "${3:-0}" || fail "no \"$1\" on the screen"
  echo "ok    \"$1\" at $spot"
  xdotool mousemove $spot
  sleep 0.3
  xdotool click 1
  sleep 1.5
}
# Waits up to $2 seconds for what follows to hold.
within() {
  local what=$1 until=$((SECONDS + $2))
  shift 2
  until "$@" > /dev/null 2>&1; do
    [ $SECONDS -lt $until ] || fail "$what"
    sleep 0.5
  done
  echo "ok    $what"
}
press() { echo "$1" > "$OMOIO_PAD"; }
front_is() { xdotool getactivewindow getwindowname | grep -q "$1"; }
cemu() { xdotool getactivewindow getwindowpid; }
# What in the environment a program got, in the file $1, isn't the player's own.
not_the_players() { grep -vxFf <(env) "$1" | grep -v "^_=" | sed "s/=/ is /" | cut -c1-200; }

cp "$1" "$HOME/Downloads/Omoio.AppImage"
chmod +x "$HOME/Downloads/Omoio.AppImage"
echo "FUSE: $(command -v fusermount fusermount3 | tr '\n' ' ')"
"$HOME/Downloads/Omoio.AppImage" > "$pictures/said.txt" 2>&1 &
omoio=$!
within "Omoio opens" 60 grep -q "library is on the screen" "$log"
sleep 2
keep opened

# What Cemu waits for when it doesn't say its version.
( while sleep 2; do
    for pid in $(pgrep -f -- "Cemu.* --version"); do
      [ "$(ps -o etimes= -p $pid)" -gt 15 ] || continue
      echo "Cemu waits: $(tr '\0' ' ' < /proc/$pid/cmdline)"
      sudo gdb -p $pid -batch -ex "thread apply all bt 30" 2> /dev/null | grep -E "^(#|Thread)" | cut -c1-260 | head -150
      exit
    done
  done ) &
. "$here/${OMOIO_STEPS:-steps.sh}"

kill $omoio
