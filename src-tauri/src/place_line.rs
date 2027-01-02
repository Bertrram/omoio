//! The line over a game that asks for a figure: which button opens the menu
//! to put one on with (src/place.html). The game itself speaks of a portal a
//! player with Omoio may not have, and says nothing of the menu.
//!
//! Whether the game asks is the emulator's to tell (`asks_for_figure`), never
//! guessed from an empty portal: that is also so on the title, in a film and
//! while a level loads. One that can't tell leaves the line out.
//!
//! It is a window of its own over the game, made the first time it is needed
//! and gone with the game. It can't be clicked and never has the front.

use crate::backends::rpcs3::overlay;
use crate::backends::Asking;
use crate::core::settings::Settings;
#[cfg(not(windows))]
use crate::linux::OwnWindow;
use crate::session::Session;
use std::path::PathBuf;
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager, WebviewUrl, WebviewWindow, WebviewWindowBuilder};

const LABEL: &str = "place";

const LOOK_EVERY: Duration = Duration::from_millis(250);
/// Between looks at an emulator that hasn't answered yet, and how long one is
/// given: the rest of the game goes without the line then.
const NOT_YET: Duration = Duration::from_secs(2);
const ANSWER_WITHIN: Duration = Duration::from_secs(300);
/// The line comes once the game has asked for this many looks, so it doesn't
/// flash up for a figure lifted and put down again. It goes at the first look
/// without.
const LOOKS_FIRST: u32 = 2;
/// How many looks go by before the switch in Settings is read again.
const SWITCH_EVERY: u32 = 8;

/// The signs to press, each a whole SVG file of Omoio's own. Nothing while
/// there is no line.
static SIGNS: Mutex<Vec<String>> = Mutex::new(Vec::new());

/// For the page, which may have loaded after the line was put up.
#[tauri::command]
pub fn place_line() -> Vec<String> {
    SIGNS.lock().unwrap_or_else(PoisonError::into_inner).clone()
}

/// Puts `signs` up, or takes the line down with none. Says whether that is a
/// change.
fn say(app: &AppHandle, signs: Vec<String>) -> bool {
    let changed = {
        let mut up = SIGNS.lock().unwrap_or_else(PoisonError::into_inner);
        let changed = *up != signs;
        up.clone_from(&signs);
        changed
    };
    if changed {
        let _ = app.emit_to(LABEL, "place-line", signs);
    }
    changed
}

fn is_up() -> bool {
    !SIGNS.lock().unwrap_or_else(PoisonError::into_inner).is_empty()
}

fn switched_on(app: &AppHandle) -> bool {
    crate::commands::settings_path(app).is_ok_and(|file| Settings::load(&file).place_line)
}

/// Looks, for as long as the game started as `pid` runs, whether it asks for
/// a figure. On a thread of its own, as an emulator can take two seconds to
/// answer.
///
/// Not on Linux yet: a game fills the screen there, and not every window
/// manager lets a window that never has the front lie over it. gamescope would
/// show the line alone, in place of the game.
pub fn watch(app: AppHandle, pid: u32) {
    if cfg!(not(windows)) {
        return;
    }
    std::thread::spawn(move || {
        look(&app, pid);
        let handle = app.clone();
        let _ = app.run_on_main_thread(move || {
            say(&handle, Vec::new());
            if let Some(window) = handle.get_webview_window(LABEL) {
                let _ = window.destroy();
            }
        });
    });
}

fn look(app: &AppHandle, pid: u32) {
    let session = app.state::<Session>();
    let Some(playing) = session.playing() else { return };
    let Some(backend) = crate::backends::for_console(playing.console) else { return };
    let since = Instant::now();
    let (mut looks, mut asked, mut told, mut on) = (0u32, 0u32, false, false);
    loop {
        std::thread::sleep(LOOK_EVERY);
        if session.pid() != Some(pid) {
            return;
        }
        if looks % SWITCH_EVERY == 0 {
            on = switched_on(app);
        }
        looks = looks.wrapping_add(1);
        let asking = if on && in_place(app, pid) {
            match backend.asks_for_figure(pid, &playing.title) {
                None => return,
                Some(Asking::NotYet) if since.elapsed() >= ANSWER_WITHIN => return,
                Some(Asking::NotYet) => {
                    std::thread::sleep(NOT_YET);
                    None
                }
                Some(Asking::Nobody) => None,
                Some(Asking::Player(number)) => Some(number),
            }
        } else {
            None
        };
        let Some(number) = asking else {
            asked = 0;
            if is_up() {
                hide(app);
            }
            continue;
        };
        asked = asked.saturating_add(1);
        if asked < LOOKS_FIRST {
            continue;
        }
        if !told {
            told = true;
            let line = format!("{} asks for a figure, so the line that names the menu's button is shown", playing.title);
            session.note(&line);
            crate::omoio_log::line(&line);
        }
        show(app, crate::game_buttons::menu_signs(app, &playing.title_id, number));
    }
}

/// Whether the line may be over the game now: the menu works in it, so the
/// game isn't on a real portal, the player is in the game, and nothing of
/// Omoio's is over it. With a friend in the game the button can be theirs
/// (`coop::button`), so there is no line.
fn in_place(app: &AppHandle, pid: u32) -> bool {
    let session = app.state::<Session>();
    session.window().is_some()
        && !session.is_hidden()
        && crate::session::front_is_ours(pid)
        && !crate::coop::is_seated(app)
        && crate::portal_menu::offered(app)
        && !crate::portal_menu::showing(app)
}

/// Takes the line down. On the main thread it is gone when this returns, for
/// the menu as it opens.
pub fn hide(app: &AppHandle) {
    let handle = app.clone();
    let _ = app.run_on_main_thread(move || {
        say(&handle, Vec::new());
        if let Some(window) = handle.get_webview_window(LABEL) {
            let _ = window.hide();
        }
    });
}

fn show(app: &AppHandle, signs: Vec<String>) {
    let handle = app.clone();
    let _ = app.run_on_main_thread(move || {
        // The menu may have opened since the look.
        let area = handle.state::<Session>().window().and_then(overlay::inside);
        let Some(area) = area.filter(|_| !crate::portal_menu::showing(&handle)) else { return };
        let changed = say(&handle, signs);
        let there = handle.get_webview_window(LABEL);
        let is_new = there.is_none();
        let window = match there.map_or_else(|| make(&handle), Ok) {
            Ok(window) => window,
            // Tried again at the next look, and said once.
            Err(err) if changed => return crate::omoio_log::line(&format!("couldn't make the line over a game: {err}")),
            Err(_) => return,
        };
        // Put in its place at every look, as the game's window can move.
        if let Ok(hwnd) = window.hwnd() {
            let (x, y, width, height) = beneath_the_words(area);
            overlay::place(hwnd.0 as isize, x, y, width, height);
        }
        if changed || is_new {
            let _ = window.set_content_protected(crate::portal_menu::hidden_from_capture(&handle));
            let _ = window.show();
        }
    });
}

fn make(app: &AppHandle) -> tauri::Result<WebviewWindow> {
    let window = WebviewWindowBuilder::new(app, LABEL, WebviewUrl::App(PathBuf::from("place.html")))
        .title("Omoio")
        .decorations(false)
        .transparent(true)
        .shadow(false)
        .always_on_top(true)
        .skip_taskbar(true)
        .resizable(false)
        .focused(false)
        .focusable(false)
        .visible(false)
        .build()?;
    window.set_ignore_cursor_events(true)?;
    Ok(window)
}

/// Where the line goes over a game's window, all as left, top, width and
/// height. The picture is 16:9 in the middle of it. The message ends at 60
/// percent of the picture's height, and the game's own "Unjoin Game" for
/// player 2 begins at 84, so the line lies between them. Its page takes its
/// sizes from this height.
fn beneath_the_words((x, y, width, height): (i32, i32, i32, i32)) -> (i32, i32, i32, i32) {
    let (wide, high) = if width * 9 > height * 16 { (height * 16 / 9, height) } else { (width, width * 9 / 16) };
    let (left, top) = (x + (width - wide) / 2, y + (height - high) / 2);
    (left, top + high * 73 / 100, wide, high / 10)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_line_lies_in_the_games_picture_whatever_its_window_is() {
        assert_eq!(beneath_the_words((0, 0, 3840, 2160)), (0, 1576, 3840, 216));
        // A wide screen has black at the sides, and one of 16:10 above and below.
        assert_eq!(beneath_the_words((0, 0, 3440, 1440)), (440, 1051, 2560, 144));
        assert_eq!(beneath_the_words((-1920, 0, 1920, 1200)), (-1920, 848, 1920, 108));
    }
}
