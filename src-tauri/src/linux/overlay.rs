//! A game keeps its own window on Linux, where Omoio has it fill the screen.
//! It isn't placed in Omoio's. The functions are those of
//! backends/rpcs3/overlay.rs, asked of X11 (x11.rs).

use crate::linux::x11;
pub use crate::linux::x11::{enabled, exists, front, has_owner, process_of};
use std::time::{Duration, Instant};

pub fn find_window(pid: u32, is_game: &dyn Fn(&str) -> bool) -> Option<isize> {
    x11::windows(pid).into_iter().find(|&window| !has_owner(window) && is_game(&x11::title(window)))
}

pub fn has_game_window(pid: u32, is_game: &dyn Fn(&str) -> bool) -> bool {
    find_window(pid, is_game).is_some()
}

pub fn attach(game: isize, _host: isize) {
    x11::fill_the_screen(game);
}

pub fn keep(_game: isize, _host: isize) {}

pub fn keep_over(_game: isize, _host: isize) -> bool {
    false
}

pub fn put_behind(_window: isize, _front: isize) {}

pub fn can_be_covered(_front: isize, _game: Option<isize>) -> bool {
    false
}

pub fn ours_has_focus(game: isize, _host: isize) -> bool {
    front() == game
}

/// Minimised, so the window manager keeps it and it can still be closed.
pub fn hide(game: isize) {
    x11::minimise(game);
}

/// A minimised window comes back only in front.
pub fn show(game: isize, activate: bool) {
    if activate || !x11::visible(game) {
        bring_to_front(game);
    }
}

pub fn focus(game: isize) {
    bring_to_front(game);
}

/// Says whether the window manager put it in front, which takes it a moment.
pub fn bring_to_front(window: isize) -> bool {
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

pub fn place(_game: isize, _x: i32, _y: i32, _width: i32, _height: i32) {}
