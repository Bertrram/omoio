//! Big Picture: Omoio across the whole screen, used from the sofa with a pad.
//!
//! It is the same window, filling the screen and drawing the interface made
//! for a controller. A game started from it fills the screen too. Pressing
//! View and Menu together during a game takes the game off the screen and
//! brings Big Picture up, with the game still running behind it, the way
//! Steam's own button brings up Steam. The same two again, or Resume, put the
//! game back.

use crate::backends::rpcs3::overlay;
use crate::core::settings::Settings;
use crate::session::Session;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager};

static ON: AtomicBool = AtomicBool::new(false);

/// View and Menu on an Xbox pad, the two small buttons in the middle of
/// nearly every other pad. Both held on the same pad.
const CHORD: [&str; 2] = ["Back", "Start"];

pub fn is_on() -> bool {
    ON.load(Ordering::Relaxed)
}

#[derive(Clone, serde::Serialize)]
pub struct State {
    pub on: bool,
    /// A game is running with its picture taken off the screen.
    pub suspended: bool,
}

pub fn state(app: &AppHandle) -> State {
    State {
        on: is_on(),
        suspended: app.state::<Session>().is_hidden(),
    }
}

fn tell(app: &AppHandle) {
    let _ = app.emit("big-picture", state(app));
}

/// Switches Big Picture on or off. Coming in with a game on the screen takes
/// the game off it, since whoever asked for Big Picture wants to see it.
/// Going out puts a waiting game back where the desktop keeps it, with the
/// keyboard and the pad: it covers all of Omoio but the bar over it, and most
/// emulators hear the pad only while their game is in front.
pub fn set(app: &AppHandle, on: bool) -> Result<(), String> {
    let window = app.get_webview_window("main").ok_or("Omoio's window isn't there.")?;
    let session = app.state::<Session>();
    if on && session.playing().is_some() {
        // Move focus while the game or its menu still has it. When both
        // disappear first, Mutter can give it to the hidden portal manager,
        // then refuse GTK's focus request after a controller press.
        #[cfg(target_os = "linux")]
        crate::session::raise_omoio_for_game(app);
        session.hide_game();
        crate::portal_menu::close(app);
    }
    if on {
        crate::window_place::keep(app);
    }
    ON.store(on, Ordering::Relaxed);
    window.set_fullscreen(on).map_err(|e| e.to_string())?;
    if on {
        let _ = window.set_focus();
    } else if session.is_hidden() {
        crate::session::place(&window, &session);
        session.show_game(false);
        crate::session::give_game_front(app);
    }
    crate::session::quiet_game(app);
    tell(app);
    Ok(())
}

/// Puts the game waiting behind Big Picture back on the screen, and gives it
/// the keyboard and the pad, making sure it keeps them
/// (`session::give_game_front`).
pub fn resume(app: &AppHandle) {
    let session = app.state::<Session>();
    if session.playing().is_none() {
        return;
    }
    if let Some(window) = app.get_webview_window("main") {
        crate::session::place(&window, &session);
    }
    // Shown without taking the front, which the hand-over then gives the
    // game only from Omoio, the emulator or nobody: a player who went to
    // another program in the moment before keeps it.
    session.show_game(false);
    crate::session::give_game_front(app);
    crate::session::quiet_game(app);
    tell(app);
}

/// Opens in Big Picture when the user asked for that, and starts listening
/// for the two buttons.
pub fn start(app: &AppHandle) {
    let asked = app
        .path()
        .data_dir()
        .map(|dir| Settings::load(&dir.join("Omoio").join("settings.json")).start_in_big_picture)
        .unwrap_or(false);
    if asked {
        let _ = set(app, true);
    }
    watch(app.clone());
}

/// When a page last asked for a press of any button.
static ASKED: Mutex<Option<Instant>> = Mutex::new(None);

/// How long one asking counts. The controller step asks every second for as
/// long as it is on the page, so nothing has to say that it has gone.
const ASKED_FOR: Duration = Duration::from_secs(3);

/// Keeps the two buttons from opening Big Picture over a page that asks for a
/// press of any button. During a game they work as always.
pub fn any_button_asked_for() {
    *ASKED.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(Instant::now());
}

fn asked_lately() -> bool {
    ASKED.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).is_some_and(|at| at.elapsed() < ASKED_FOR)
}

fn is_chord(held: &[&str]) -> bool {
    CHORD.iter().all(|button| held.contains(button))
}

/// What the two buttons do: put back a game waiting behind Big Picture, bring
/// Big Picture up over a game on the screen, or with no game, open it.
fn pressed(app: &AppHandle) {
    let session = app.state::<Session>();
    let playing = session.playing().is_some();
    if playing && session.is_hidden() {
        crate::pads::until_let_go(&CHORD);
        resume(app);
    } else if playing || !(is_on() || asked_lately()) {
        let _ = set(app, true);
    }
}

/// Whether a look at the pads is a new press of the two buttons, and whether
/// they count as held at the next look. Once held they are held until let go,
/// whatever is in front meanwhile: the press itself changes that, and Windows
/// has no window in front for a moment on the way.
fn look(was: bool, in_front: bool, chord: impl FnOnce() -> bool) -> (bool, bool) {
    let held = (was || in_front) && chord();
    (held && !was && in_front, held)
}

/// Reads every pad twenty times a second, since a press lasts about a tenth
/// of one. Only while Omoio or its game is the window in front, so the
/// buttons never reach into another program, and nothing is read at all
/// while Omoio sits in the background.
fn watch(app: AppHandle) {
    std::thread::spawn(move || {
        let mut was = false;
        loop {
            std::thread::sleep(Duration::from_millis(50));
            let mut ours = vec![std::process::id()];
            ours.extend(app.state::<Session>().pid());
            let chord = || {
                crate::pads::connected_lately()
                    .iter()
                    .any(|pad| crate::pads::held(&pad.device).is_some_and(|held| is_chord(&held)))
            };
            let (new, held) = look(was, overlay::front_belongs_to(&ours), chord);
            // Over a friend's game the two open the card there: Big Picture
            // is behind that window, on this PC.
            if new && crate::coop::visit_in_front(&app) {
                // With one of the two as the menu button, it is open already.
                if !CHORD.contains(&crate::portal_menu::button(&app).as_str()) {
                    crate::coop::visit_menu(&app);
                }
            } else if new {
                pressed(&app);
            }
            was = held;
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_press_counts_once_though_the_front_changes_under_it() {
        assert_eq!(look(false, true, || true), (true, true));
        // Nobody in front for a look while Big Picture comes up.
        assert_eq!(look(true, false, || true), (false, true));
        assert_eq!(look(true, true, || true), (false, true));
        assert_eq!(look(true, true, || false), (false, false));
        // In another program the pads aren't read at all.
        assert_eq!(look(false, false, || panic!("read")), (false, false));
    }

    #[test]
    fn both_buttons_have_to_be_held() {
        assert!(is_chord(&["Back", "Start"]));
        assert!(is_chord(&["Start", "South", "Back"]));
        assert!(!is_chord(&["Start"]));
        assert!(!is_chord(&["Back", "Guide"]));
        assert!(!is_chord(&[]));
    }
}
