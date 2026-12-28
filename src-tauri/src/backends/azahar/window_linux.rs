//! The Linux half of window.rs: Azahar's one window, worked from outside
//! through x11.rs. What Azahar does is as window.rs says: the game plays in
//! the main window, titled "Azahar 2127.1.1" until the game is loaded and
//! "Azahar 2127.1.1 | the game" from then on, and started with `-f` it then
//! covers the screen.

use crate::keys;
use crate::win_types::HWND;
use crate::x11;
use std::sync::Mutex;
use std::time::{Duration, Instant};

pub const START_WAIT: Duration = Duration::from_secs(60);

/// The Azahar that should be paused, the one Omoio has paused, the one it has
/// asked to close, and the one whose game it gave a name, by their process,
/// and whether that game's picture has been there.
#[derive(Default)]
struct Told {
    wanted: Option<u32>,
    paused: Option<u32>,
    closing: Option<u32>,
    named: Option<u32>,
    pictured: bool,
}

static TOLD: Mutex<Told> = Mutex::new(Told { wanted: None, paused: None, closing: None, named: None, pictured: false });

fn told() -> std::sync::MutexGuard<'static, Told> {
    TOLD.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn is_main_title(title: &str) -> bool {
    title.starts_with("Azahar ")
}

pub fn is_game_title(title: &str) -> bool {
    is_main_title(title) && title.contains(" | ")
}

/// The main one of Azahar's windows: of its two, the one with less in its
/// title, as window.rs has it.
fn main_window(pid: u32) -> Option<HWND> {
    x11::windows_of(pid)
        .into_iter()
        // Omoio's window owns the game's window while it sits over it
        // (overlay_linux.rs), so only an owner of Azahar's own marks a dialog.
        .filter(|&window| !crate::backends::qt::owned_by(pid, HWND::of(window)))
        .filter(|&window| is_main_title(&x11::title(window)) && !x11::title(window).ends_with("Secondary Window"))
        // The shortest title would pick a hidden helper over a game Azahar
        // names, so one that is on the screen comes first.
        .min_by_key(|&window| (!x11::visible(window), x11::title(window).len()))
        .map(HWND::of)
}

/// Watches a game start, keeping Azahar's list of games out of sight until the
/// game is there. A game whose name Azahar can't read leaves the title as it
/// was, so its window is given `name` once it covers the screen, as it then
/// has the game in it.
pub fn prepare(pid: u32, name: String) {
    *told() = Told::default();
    std::thread::spawn(move || {
        let mut seen = false;
        let until = Instant::now() + START_WAIT;
        while Instant::now() < until {
            let window = main_window(pid).map(HWND::id);
            // Azahar has closed again.
            if seen && window.is_none() {
                return;
            }
            if let Some(window) = window.filter(|&window| x11::visible(window)) {
                seen = true;
                if is_game_title(&x11::title(window)) {
                    x11::set_unseen(window, false);
                    return;
                }
                if x11::is_fullscreen(window) {
                    told().named = Some(pid);
                    x11::set_unseen(window, false);
                    x11::set_title(window, &format!("{} | {name}", x11::title(window)));
                } else if !x11::is_unseen(window) {
                    // Not moved off the screen: Azahar covers the screen it
                    // finds its window on.
                    x11::set_unseen(window, true);
                }
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        // No game came: the window may hold a message about why.
        if let Some(window) = main_window(pid) {
            x11::set_unseen(window.id(), false);
        }
    });
}

/// Pauses the game while one of Omoio's menus is over it, or lets it carry on.
/// As window.rs has it, with one key for both, which Omoio set (settings.rs).
pub fn pause(pid: u32, paused: bool) -> Result<(), String> {
    let mut told = told();
    told.wanted = paused.then_some(pid);
    settle(&mut told, pid)
}

/// Pauses the game or lets it carry on, if that is wanted and not yet so.
/// Neither can be done before the game is there, or while a message or the
/// 3DS's keyboard is over it; `tidy` tries again until it is.
fn settle(told: &mut Told, pid: u32) -> Result<(), String> {
    let paused = told.wanted == Some(pid);
    if (told.paused == Some(pid)) == paused || told.closing == Some(pid) {
        return Ok(());
    }
    let Some(window) = main_window(pid)
        .map(HWND::id)
        .filter(|&window| is_game_title(&x11::title(window)) && crate::backends::rpcs3::overlay::enabled(window))
    else {
        return Ok(());
    };
    if !press(window, keys::VK_F24) {
        return Err("Azahar isn't answering.".to_string());
    }
    told.paused = paused.then_some(pid);
    Ok(())
}

/// A shortcut of Azahar's, which Qt takes only in a window that has the
/// keyboard: the window is told it has it, given the key, and told it has
/// lost it again. Who has the keyboard never changes.
fn press(window: isize, key: keys::VIRTUAL_KEY) -> bool {
    let Some(keysym) = keys::keysym(key) else {
        return false;
    };
    let in_front = x11::active_window() == window;
    if !in_front {
        x11::send_focus(window, true);
    }
    let sent = x11::send_key(window, keysym);
    if !in_front {
        x11::send_focus(window, false);
    }
    sent
}

/// Asks Azahar to stop its game and quit. It is asked once: a second close
/// would have it save and shut down what it has already shut down.
pub fn ask_to_close(pid: u32) -> bool {
    let mut told = told();
    if told.closing == Some(pid) {
        return true;
    }
    let asked = main_window(pid).is_some_and(|window| x11::close(window.id()));
    if asked {
        told.closing = Some(pid);
    }
    asked
}

/// Closes Azahar once its game has ended by itself, which leaves its list of
/// games where the game was, and sees to a pause that couldn't be done when it
/// was asked for. A game Omoio named keeps that name in the title after it has
/// ended, so that one has ended when its picture, a window inside Azahar's,
/// has gone.
pub fn tidy(pid: u32, game: isize) {
    let ended = {
        let mut told = told();
        let _ = settle(&mut told, pid);
        if told.named == Some(pid) {
            let picture = x11::has_shown_child(game);
            told.pictured |= picture;
            told.pictured && !picture
        } else {
            let title = x11::title(game);
            is_main_title(&title) && !is_game_title(&title)
        }
    };
    if ended {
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
        assert!(!is_game_title("System Archive Not Found"));
        assert!(!is_game_title("Some | program"));
    }

    /// Needs an Azahar started by hand with its list of games showing, with
    /// Configure's shortcut set to F24, so it runs only by hand:
    /// `OMOIO_AZAHAR_PID=<pid> cargo test a_shortcut_reaches_azahar -- --ignored`
    #[test]
    #[ignore = "needs a running Azahar"]
    fn a_shortcut_reaches_azahar_without_the_keyboard_and_it_is_asked_to_close_once() {
        let pid: u32 = std::env::var("OMOIO_AZAHAR_PID").unwrap().parse().unwrap();
        let main = crate::backends::qt::soon(START_WAIT, || main_window(pid).filter(|w| x11::visible(w.id())))
            .expect("Azahar's window");
        std::thread::sleep(Duration::from_secs(2));
        let before = x11::windows_of(pid).into_iter().filter(|&w| x11::visible(w)).count();
        assert!(press(main.id(), keys::VK_F24));
        std::thread::sleep(Duration::from_secs(2));
        let after: Vec<isize> = x11::windows_of(pid).into_iter().filter(|&w| x11::visible(w)).collect();
        assert!(after.len() > before, "the settings opened");
        for window in after.into_iter().filter(|&w| w != main.id() && x11::owner(w).is_some()) {
            x11::close(window);
        }
        std::thread::sleep(Duration::from_secs(1));
        assert!(ask_to_close(pid) && ask_to_close(pid), "asked once, and said so again");
    }
}
