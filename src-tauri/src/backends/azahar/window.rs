//! Azahar's window, worked from outside: found by its title, kept out of
//! sight until its game is there, paused, and closed. Read in Azahar's
//! source at the release Omoio installs (src/citra_qt/citra_qt.cpp, Azahar
//! 2127.1.1) and tried on it on 22 December 2026.
//!
//! The game plays in Azahar's one main window. It is called "Azahar
//! 2127.1.1" until the game is loaded and "Azahar 2127.1.1 | the game" from
//! then on (`UpdateWindowTitle`), and started with `-f` it then hides its
//! menu and covers the screen (`ShowFullscreen`), after which Omoio places it
//! like any other game's.

use crate::backends::qt::{all_windows, out_of_sight, owned_by, title, visible};
use std::sync::Mutex;
use std::time::{Duration, Instant};
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::UI::Input::KeyboardAndMouse::VK_F24;
use windows::Win32::UI::WindowsAndMessaging::{
    GetForegroundWindow, GetWindowLongPtrW, PostMessageW, SendMessageTimeoutW, SetWindowTextW, GWL_STYLE, SMTO_NORMAL,
    WM_CLOSE, WM_KILLFOCUS, WM_SETFOCUS, WS_CAPTION,
};

/// How long a game may take to load before its window is left alone.
const START_WAIT: Duration = Duration::from_secs(60);

/// How long Azahar has to take a message.
const ANSWER: Duration = Duration::from_secs(2);

/// The Azahar Omoio has paused, and the one it has asked to close, by their
/// process.
#[derive(Default)]
struct Told {
    paused: Option<u32>,
    closing: Option<u32>,
}

static TOLD: Mutex<Told> = Mutex::new(Told { paused: None, closing: None });

fn told() -> std::sync::MutexGuard<'static, Told> {
    TOLD.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn is_main_title(title: &str) -> bool {
    title.starts_with("Azahar ")
}

pub fn is_game_title(title: &str) -> bool {
    is_main_title(title) && title.contains(" | ")
}

fn main_window(pid: u32) -> Option<HWND> {
    all_windows(pid).into_iter().find(|&window| !owned_by(pid, window) && is_main_title(&title(window)))
}

/// Watches a game start. Azahar shows its list of games for the seconds it
/// takes to load one, which is kept out of sight. A game whose name Azahar
/// can't read, as homebrew may be, leaves the title as it was, so its window
/// is given `name`, once it has lost its frame and so has the game in it.
pub fn prepare(pid: u32, name: String) {
    *told() = Told::default();
    std::thread::spawn(move || {
        let mut seen = false;
        let until = Instant::now() + START_WAIT;
        while Instant::now() < until {
            let window = main_window(pid);
            // Azahar has closed again.
            if seen && window.is_none() {
                return;
            }
            if let Some(window) = window.filter(|&window| visible(window)) {
                seen = true;
                if is_game_title(&title(window)) {
                    return;
                }
                let framed = unsafe { GetWindowLongPtrW(window, GWL_STYLE) } as u32 & WS_CAPTION.0 == WS_CAPTION.0;
                if framed {
                    out_of_sight(window);
                } else {
                    let named = windows::core::HSTRING::from(format!("{} | {name}", title(window)));
                    let _ = unsafe { SetWindowTextW(window, &named) };
                }
            }
            std::thread::sleep(Duration::from_millis(10));
        }
    });
}

/// Pauses the game while one of Omoio's menus is over it, or lets it carry
/// on. Azahar reads pads whichever window is in front, so a game is kept
/// from hearing them only by standing still.
///
/// Its pause has one key for both, which Omoio has set to one that nobody
/// else presses (settings.rs), so Omoio knows which it is by what it did
/// last. Qt takes such a key only in a window that has the keyboard
/// (`qWidgetShortcutContextMatcher`, qshortcut_widgets.cpp), and the game is
/// hidden behind Big Picture by then, so its window is told it has the
/// keyboard, given the key, and told it has lost it again. Windows' own idea
/// of who has it never changes, and Omoio stays in front.
pub fn pause(pid: u32, paused: bool) -> Result<(), String> {
    let mut told = told();
    if (told.paused == Some(pid)) == paused {
        return Ok(());
    }
    // Before the game is there, there is nothing to pause.
    let Some(window) = main_window(pid).filter(|&window| is_game_title(&title(window))) else {
        return Ok(());
    };
    let has_front = || unsafe { GetForegroundWindow() } == window;
    let sent = send(window, WM_SETFOCUS)
        && crate::backends::qt::key_taken(window, VK_F24, ANSWER);
    if !has_front() {
        send(window, WM_KILLFOCUS);
        // It came to the front meanwhile, and has the keyboard after all.
        if has_front() {
            send(window, WM_SETFOCUS);
        }
    }
    if !sent {
        return Err("Azahar isn't answering.".to_string());
    }
    told.paused = paused.then_some(pid);
    Ok(())
}

fn send(window: HWND, message: u32) -> bool {
    let limit = ANSWER.as_millis() as u32;
    unsafe { SendMessageTimeoutW(window, message, WPARAM(0), LPARAM(0), SMTO_NORMAL, limit, None) }.0 != 0
}

/// Asks Azahar to stop its game and quit. It is asked once: a second close
/// would have it save and shut down what it has already shut down
/// (`GMainWindow::closeEvent`).
pub fn ask_to_close(pid: u32) -> bool {
    let mut told = told();
    if told.closing == Some(pid) {
        return true;
    }
    let asked = main_window(pid)
        .is_some_and(|window| unsafe { PostMessageW(Some(window), WM_CLOSE, WPARAM(0), LPARAM(0)) }.is_ok());
    if asked {
        told.closing = Some(pid);
    }
    asked
}

/// Closes Azahar once its game has ended by itself, which leaves its list of
/// games where the game was.
pub fn tidy(pid: u32, game: isize) {
    if is_main_title(&title(HWND(game as *mut _))) && !is_game_title(&title(HWND(game as *mut _))) {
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

    /// Starts `AZAHAR_GAME` in the copy of Azahar at `AZAHAR_EXE`, pauses it,
    /// lets it carry on, pauses it again and closes it while it stands still.
    /// Its log then says whether it did each.
    #[test]
    #[ignore = "starts a copy of Azahar"]
    fn a_real_azahar_starts_out_of_sight_pauses_and_closes() {
        let var = |name: &str| std::env::var(name).unwrap_or_else(|_| panic!("{name} isn't set"));
        let mut azahar = std::process::Command::new(var("AZAHAR_EXE")).arg("-f").arg(var("AZAHAR_GAME")).spawn().unwrap();
        let pid = azahar.id();
        let started = Instant::now();
        prepare(pid, "Its name".to_string());
        let game = loop {
            assert!(started.elapsed() < START_WAIT, "no game window");
            let found = main_window(pid).filter(|&window| is_game_title(&title(window)));
            if let Some(window) = found {
                break window;
            }
            std::thread::sleep(Duration::from_millis(5));
        };
        println!("{} after {:?}", title(game), started.elapsed());
        let wait = || std::thread::sleep(Duration::from_secs(3));
        wait();
        for paused in [true, true, false, true] {
            pause(pid, paused).unwrap();
            wait();
        }
        let asked = Instant::now();
        assert!(ask_to_close(pid) && ask_to_close(pid), "asked once, and said so again");
        let ended = azahar.wait().unwrap();
        println!("{ended} {:?} after it was asked", asked.elapsed());
        assert!(ended.success());
    }
}
