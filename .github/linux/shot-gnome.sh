#!/bin/bash
# A picture of what GNOME shows, into the file named. It has to be started with
# --unsafe-mode.
gdbus call --session --dest org.gnome.Shell.Screenshot --object-path /org/gnome/Shell/Screenshot \
  --method org.gnome.Shell.Screenshot.Screenshot true false "$1"
