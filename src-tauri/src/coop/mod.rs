//! Playing with a friend over the internet: the network, the capture of the
//! game and the session that joins them. The parts with no input or output
//! are in `core::coop`.
//!
//! On the host, the game's window (capture.rs) and sound (sound.rs) are
//! encoded and go to the friend over WebRTC (peer.rs), and the friend's pad
//! comes back the same way. On both PCs one socket carries all of it
//! (path.rs). The friend's picture is a WebView2 page, which talks to its own
//! Omoio over 127.0.0.1 (relay.rs). Before all that, a short code can bring
//! the two PCs together (meeting.rs).
//!
//! The rest of Omoio calls only what is in this file.
//!
//! What is read here comes from another PC, and a panic would close Omoio
//! with the game, so these modules may not unwrap or index either.

#![deny(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

pub mod away;
pub mod capture;
pub mod commands;
pub mod encode;
pub mod meeting;
pub mod path;
pub mod peer;
pub mod relay;
pub mod sound;
pub mod visitors;
pub mod xbox_pad;

use crate::core::console::Console;
use crate::core::coop::pad::FriendPad;
use crate::core::coop::turns::{Turns, Way};
use crate::core::coop::words::{Phase, Why};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use tauri::AppHandle;

/// Why the picture or sound can't be sent.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Trouble {
    NoEncoder,
    EncoderBusy,
    NoCapture,
    /// The window isn't one of the emulator's process.
    NotTheGame,
    /// The window has closed.
    GameClosed,
    NoSound,
}

impl Trouble {
    /// What the player is told, with what to do about it.
    pub fn says(self) -> &'static str {
        match self {
            Trouble::NoEncoder => {
                "This PC couldn't turn the game's picture into video. Update the graphics driver, then try again."
            }
            Trouble::EncoderBusy => {
                "The graphics card's video encoder is taken. Stop any recording or streaming, then try again."
            }
            Trouble::NoCapture => {
                "Windows didn't let Omoio take the game's picture. Update the graphics driver, then start the game again."
            }
            Trouble::NotTheGame => "Omoio didn't find the game's window. Start the game again.",
            Trouble::GameClosed => "The game has closed.",
            Trouble::NoSound => "Omoio couldn't take the game's sound, so your friend plays without it.",
        }
    }
}

/// Work on a thread of its own that goes on until this is dropped, which
/// waits for it to end.
pub struct Running {
    stop: Arc<AtomicBool>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl Running {
    /// Starts `work`, which ends soon after what it is given turns true.
    pub fn start(work: impl FnOnce(&AtomicBool) + Send + 'static) -> Running {
        let stop = Arc::new(AtomicBool::new(false));
        let stopping = stop.clone();
        let thread = std::thread::spawn(move || work(&stopping));
        Running { stop, thread: Some(thread) }
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

/// The host's game as the friend's Omoio knows it.
pub struct Visiting {
    pub console: Console,
    pub title_id: String,
    pub title: String,
    /// The friend's window with the picture in it.
    pub window: isize,
}

/// The friend's place in the game about to start.
pub struct Seating {
    pub way: Way,
    pub friend: Arc<FriendPad>,
    pub turns: Arc<Mutex<Turns>>,
}

/// What a press on the menu button does, or did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pressed {
    /// Opens the game's own menu, as with no session, if it has one.
    OwnMenu,
    /// Opens the card about the session.
    Card,
    /// The host has taken the controller back with it, so nothing opens.
    Taken,
}

/// What is said for anything a session would do, while none can be made.
pub const NOT_YET: &str = "Playing with a friend isn't ready yet.";

// Until a session can be made, these say there is none, which is so.

/// Set while a session is on, for the game about to start.
pub fn seating(_app: &AppHandle) -> Option<Seating> {
    None
}

/// The host pressed the menu button in the game.
pub fn button(_app: &AppHandle) -> Pressed {
    Pressed::OwnMenu
}

/// The game's window is there, so its picture can be sent.
pub fn window_taken(_app: &AppHandle, _window: isize, _pid: u32) {}

/// What the game is doing now, for the friend to see.
pub fn phase(_app: &AppHandle, _now: Phase) {}

/// Ends the session: the friend's pad at rest, their figures off the portal
/// and home, then the picture. Takes three seconds at most, and does nothing
/// when there is no session.
pub fn wind_down(_app: &AppHandle, _why: Why) {}

/// The game this PC's player is visiting on a friend's PC.
pub fn visiting(_app: &AppHandle) -> Option<Visiting> {
    None
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn dropping_what_runs_stops_it_and_waits() {
        let ended = Arc::new(AtomicBool::new(false));
        let end = ended.clone();
        let running = Running::start(move |stop| {
            while !stop.load(Ordering::Relaxed) {
                std::thread::sleep(Duration::from_millis(1));
            }
            end.store(true, Ordering::Relaxed);
        });
        assert!(!ended.load(Ordering::Relaxed));
        drop(running);
        assert!(ended.load(Ordering::Relaxed));
    }
}
