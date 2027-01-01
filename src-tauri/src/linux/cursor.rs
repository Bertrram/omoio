//! The mouse isn't kept inside the game on Linux: the game fills the screen, and
//! what the mouse moves is heard at its edge too (raw_input.rs). What the
//! Windows file of this name says as it does is said here.

use crate::linux::x11;
use crate::session::Session;
use std::time::Duration;
use tauri::{AppHandle, Manager};

/// How often the front is looked at.
const LOOK_EVERY: Duration = Duration::from_millis(50);

/// Has the keyboard and mouse heard for the game started as `pid` while its
/// window is in front, until it ends.
pub fn watch(app: AppHandle, pid: u32) {
    std::thread::spawn(move || {
        let session = app.state::<Session>();
        while session.pid() == Some(pid) {
            let front = x11::front();
            let ours = front != 0 && x11::process_of(front) == pid;
            crate::dsu::hear(ours && !crate::portal_menu::showing(&app));
            std::thread::sleep(LOOK_EVERY);
        }
        crate::dsu::hear(false);
    });
}

pub fn let_go_if_omoio_fails() {}
