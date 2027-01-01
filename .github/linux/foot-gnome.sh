#!/bin/bash
# A Wayland program, brought to the front as a player does by clicking it: by
# itself GNOME leaves a new window behind and only says it is ready. It has to be
# started with --unsafe-mode.
(
  sleep 2
  gdbus call --session --dest org.gnome.Shell --object-path /org/gnome/Shell --method org.gnome.Shell.Eval \
    'global.get_window_actors().map(actor => actor.meta_window).find(window => window.get_wm_class() === "foot").activate(global.get_current_time())'
) &
exec foot
