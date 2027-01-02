//! A game keeps its own window on Linux, where Omoio has it fill the screen.
//! It isn't placed in Omoio's. The functions are those of
//! backends/rpcs3/overlay.rs, asked of X11 (x11.rs).
//!
//! Omoio's own windows come to the front here too. GTK asks for that without a
//! moment of the player's to go by, and a window manager may then leave the
//! game in front.

use crate::linux::{in_gamescope, x11, OwnWindow};
pub use crate::linux::x11::{enabled, exists, front, has_owner, process_of};
use std::sync::atomic::{AtomicIsize, AtomicU64, Ordering};
use std::time::{Duration, Instant};
use tauri::WebviewWindow;

/// The game's window, once it has been seen to fill the screen.
static FILLED: AtomicIsize = AtomicIsize::new(0);

/// Omoio's own window, which the game was started over.
static OMOIO: AtomicIsize = AtomicIsize::new(0);

/// Which window was to come to the front last, so an older wish doesn't take it
/// from a newer one.
static WISH: AtomicU64 = AtomicU64::new(0);

pub fn find_window(pid: u32, is_game: &dyn Fn(&str) -> bool) -> Option<isize> {
    x11::windows(pid).into_iter().find(|&window| !has_owner(window) && is_game(&x11::title(window)))
}

pub fn has_game_window(pid: u32, is_game: &dyn Fn(&str) -> bool) -> bool {
    find_window(pid, is_game).is_some()
}

pub fn attach(game: isize, host: isize) {
    OMOIO.store(host, Ordering::Relaxed);
    x11::fill_the_screen_of(game, host);
}

/// Has the game fill the screen again once it has left that, as with the
/// emulator's own F11. Only one that did before: not every window
/// manager says so of a window.
pub fn keep(game: isize, _host: isize) {
    if x11::fills_the_screen(game) {
        FILLED.store(game, Ordering::Relaxed);
    } else if FILLED.load(Ordering::Relaxed) == game && x11::visible(game) {
        x11::fill_the_screen(game);
    }
}

pub fn keep_over(_game: isize, _host: isize) -> bool {
    false
}

/// The window that came to the front lies over the menu as soon as that is
/// no longer kept above everything, so there is nothing to move.
pub fn put_behind(_window: isize, _front: isize) {}

/// Any other program can be: the menu stays over the game all the same
/// (`x11::lay_over`), and so never goes behind the desktop.
pub fn can_be_covered(front: isize, _game: Option<isize>) -> bool {
    front != 0
}

pub fn ours_has_focus(game: isize, _host: isize) -> bool {
    front() == game
}

/// Minimised, so the window manager keeps it and it can still be closed.
/// gamescope shows Omoio's window once that is shown anew
/// (`big_picture::set`), and wouldn't bring back a game minimised there.
pub fn hide(game: isize) {
    if !in_gamescope() {
        x11::minimise(game);
    }
}

/// A minimised window comes back only in front. gamescope goes back to the game
/// when Omoio's window makes way.
pub fn show(game: isize, activate: bool) {
    if in_gamescope() {
        x11::minimise(OMOIO.load(Ordering::Relaxed));
    } else if activate || !x11::visible(game) {
        bring_to_front(game);
    }
}

pub fn focus(game: isize) {
    bring_to_front(game);
}

/// Says whether the window manager put it in front, which takes it a moment.
pub fn bring_to_front(window: isize) -> bool {
    WISH.fetch_add(1, Ordering::Relaxed);
    take_front(window)
}

/// Brings one of Omoio's own windows to the front once it is on the screen, and
/// over `game` when that is given. GTK shows it later than it is asked to, so
/// this waits on a thread of its own, and then sees that it stays there: GTK
/// may only now be at the one asked for before, and brings that over it.
pub fn bring_own_to_front(window: &WebviewWindow, game: Option<isize>) {
    const GIVES_UP: Duration = Duration::from_secs(3);
    const STAYS: Duration = Duration::from_millis(500);
    let (window, wish) = (window.clone(), WISH.fetch_add(1, Ordering::Relaxed) + 1);
    std::thread::spawn(move || {
        let until = Instant::now() + GIVES_UP;
        let mut laid = false;
        let mut took: Option<Instant> = None;
        while Instant::now() < until && WISH.load(Ordering::Relaxed) == wish {
            if let Some(shown) = window.hwnd().ok().map(|it| it.0).filter(|&it| x11::visible(it)) {
                if let Some(game) = game.filter(|_| !std::mem::replace(&mut laid, true)) {
                    x11::lay_over(shown, game);
                }
                match took {
                    Some(at) if at.elapsed() > STAYS => return,
                    // Another program may have it.
                    Some(_) if front() == shown || x11::process_of(front()) != std::process::id() => {}
                    _ if take_front(shown) => took = took.or_else(|| Some(Instant::now())),
                    _ => {}
                }
            }
            std::thread::sleep(Duration::from_millis(20));
        }
    });
}

fn take_front(window: isize) -> bool {
    const TAKES: Duration = Duration::from_millis(300);
    if !x11::bring_to_front(window) {
        return false;
    }
    let until = Instant::now() + TAKES;
    while front() != window {
        if Instant::now() >= until {
            return false;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    true
}

pub fn mouse_down() -> bool {
    false
}

pub fn off_screen(_window: isize) -> bool {
    false
}

pub fn front_belongs_to(processes: &[u32]) -> bool {
    let front = front();
    front != 0 && processes.contains(&process_of(front))
}

/// Only asked for the line over a game, which isn't shown on Linux yet
/// (place_line.rs).
pub fn inside(_window: isize) -> Option<(i32, i32, i32, i32)> {
    None
}

pub fn place(_game: isize, _x: i32, _y: i32, _width: i32, _height: i32) {}
