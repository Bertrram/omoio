//! Azahar's window on Linux, through X11 (x11.rs): known by its title, given
//! one where a game has no name, and closed. What its titles mean, and why, is
//! in backends/azahar/window.rs.

use crate::linux::x11;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant};

pub const START_WAIT: Duration = Duration::from_secs(60);

/// The Azahar that was asked to close. A second close would have it save and
/// shut down what it has already shut down (`GMainWindow::closeEvent`).
static CLOSING: AtomicU32 = AtomicU32::new(0);

fn is_main_title(title: &str) -> bool {
    title.starts_with("Azahar ")
}

pub fn is_game_title(title: &str) -> bool {
    is_main_title(title) && title.contains(" | ")
}

fn main_window(pid: u32) -> Option<isize> {
    x11::windows(pid)
        .into_iter()
        .filter(|&window| !x11::has_owner(window) && is_main_title(&x11::title(window)))
        .min_by_key(|&window| x11::title(window).len())
}

/// Watches a game start, which fills the screen once it is loaded. One whose
/// name Azahar can't read leaves the title as it was, so its window is given
/// `name` then.
pub fn prepare(pid: u32, name: String) {
    CLOSING.store(0, Ordering::Relaxed);
    std::thread::spawn(move || {
        let until = Instant::now() + START_WAIT;
        while Instant::now() < until && crate::linux::runs(pid) {
            if let Some(window) = main_window(pid) {
                let title = x11::title(window);
                if is_game_title(&title) {
                    return;
                }
                if x11::fills_the_screen(window) {
                    // Azahar may still be about to put the name there itself.
                    std::thread::sleep(Duration::from_secs(1));
                    if !is_game_title(&x11::title(window)) {
                        x11::set_title(window, &format!("{title} | {name}"));
                    }
                    return;
                }
            }
            std::thread::sleep(Duration::from_millis(100));
        }
    });
}

/// The game goes on, but hears no pad (evdev.rs) and no key, as its window
/// isn't in front.
pub fn pause(_pid: u32, _paused: bool) -> Result<(), String> {
    Ok(())
}

pub fn ask_to_close(pid: u32) -> bool {
    if CLOSING.load(Ordering::Relaxed) == pid {
        return true;
    }
    let asked = main_window(pid).is_some_and(x11::ask_to_close);
    if asked {
        CLOSING.store(pid, Ordering::Relaxed);
    }
    asked
}

/// Closes Azahar once its game has ended by itself, which leaves its list of
/// games where the game was.
pub fn tidy(pid: u32, game: isize) {
    let title = x11::title(game);
    if is_main_title(&title) && !is_game_title(&title) {
        ask_to_close(pid);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_games_window_is_told_from_azahars_list_and_its_messages() {
        assert!(is_game_title("Azahar 2127.1.1 | Omoio test"));
        assert!(!is_game_title("Azahar 2127.1.1"));
        assert!(!is_game_title("Some | program"));
    }
}
