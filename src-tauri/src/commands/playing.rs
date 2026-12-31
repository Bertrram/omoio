//! Starting a game, what is said before it starts, and the game that runs.

use crate::hardware;
use crate::backends::rpcs3;
use crate::core::console::Console;
use crate::core::library::{Game, Library};
use crate::core::settings::Settings;
use crate::session::{Playing, Session};
use super::{InstallState, Marked, game_and_emulator, library_path, settings_path};
use super::saves::STARTING_OR_MOVING_SAVES;
use tauri::{AppHandle, Emitter, Manager};

/// Whether Big Picture is up, and whether a game is waiting behind it.
#[tauri::command]
pub fn big_picture(app: AppHandle) -> crate::big_picture::State {
    crate::big_picture::state(&app)
}

#[tauri::command]
pub fn set_big_picture(app: AppHandle, on: bool) -> Result<(), String> {
    crate::big_picture::set(&app, on)
}

/// Puts the game waiting behind Big Picture back on the screen.
#[tauri::command]
pub fn resume_game(app: AppHandle) {
    crate::big_picture::resume(&app);
}

/// What to ask before a game starts, with a way to start it anyway.
#[derive(serde::Serialize)]
pub struct LaunchWarning {
    pub title: &'static str,
    pub text: String,
}

/// Why the game would end another one left open, start with part of it gone,
/// with another portal than it is set to, or with nobody answering player 1,
/// asked before Play so the person can put it right, or start it anyway.
/// `None` when all is well. Off the window's thread, since the game may be on
/// a drive that has to wake up.
#[tauri::command(async)]
pub fn launch_warning(app: AppHandle, title_id: String) -> Option<LaunchWarning> {
    let game = Library::load(&library_path(&app).ok()?)
        .games()
        .iter()
        .find(|g| g.title_id == title_id)
        .cloned()?;
    let backend = crate::backends::for_console(game.console)?;
    let left = if left_open(&app, backend) {
        Some(backend)
    } else {
        crate::backends::game_left_open(&app, backend, app.state::<Session>().pid())
    };
    with_left_open(left.map(|left| left.name()), other_warning(&app, backend, &game))
}

/// How long an emulator has to have been open to count as left behind.
/// Longer than RPCS3 gets to say its version, which Omoio asks by starting it.
const LEFT_OPEN: u64 = rpcs3::VERSION_LIMIT.as_secs() + 5;

/// Whether a copy of the emulator runs that this Omoio didn't start a game
/// in: one an Omoio that crashed left behind, or one opened by itself.
fn left_open(app: &AppHandle, backend: &dyn crate::backends::EmulatorBackend) -> bool {
    // At work for Omoio, which `launch` says.
    let busy = app.state::<InstallState>().is_installing(backend) || crate::figure_pictures::copying() == Some(backend.name());
    let ours = app.state::<Session>().pid();
    !busy && backend.exe(app).is_ok_and(|exe| crate::backends::processes::left_open(&exe, ours, LEFT_OPEN))
}

/// The start ends that copy, so what is lost with it is said before anything
/// else.
fn with_left_open(emulator: Option<&str>, other: Option<LaunchWarning>) -> Option<LaunchWarning> {
    let Some(emulator) = emulator else { return other };
    let text = format!(
        "{emulator} is still open, and a game or an install may be running in it. Starting this game closes it. Anything not saved there is lost, and an install stops part way."
    );
    let text = other.map_or_else(|| text.clone(), |other| format!("{text} {}", other.text));
    Some(LaunchWarning { title: "An emulator is still open", text })
}

fn other_warning(app: &AppHandle, backend: &dyn crate::backends::EmulatorBackend, game: &Game) -> Option<LaunchWarning> {
    if let Some(text) = backend.missing_file(game) {
        return Some(LaunchWarning { title: "Part of the game is missing", text });
    }
    // Player 1 is then the one controller Omoio plays for both.
    let pad = if crate::coop::plays_in(app, &game.title_id) == Some(crate::core::coop::turns::Way::Turns) {
        None
    } else {
        let nobody = crate::controllers::launch_warning(app, backend, &game.title_id);
        nobody.map(|text| ("No controller for player 1", text)).or_else(|| {
            let left_out = crate::controllers::left_out_by_friend(app, &game.title_id)?;
            Some(("Your friend takes player 2's place", left_out))
        })
    };
    both_asked(crate::own_portal::start_warning(app, backend, game), pad)
}

/// One question for the portal and the players' controllers, since Start
/// anyway starts the game without another.
fn both_asked(portal: Option<(&'static str, String)>, pad: Option<(&'static str, String)>) -> Option<LaunchWarning> {
    match (portal, pad) {
        (Some((title, text)), Some((_, pad))) => Some(LaunchWarning { title, text: format!("{text} {pad}") }),
        (portal, pad) => portal.or(pad).map(|(title, text)| LaunchWarning { title, text }),
    }
}

/// The game Omoio was started for, by a shortcut or the command line, handed
/// out once.
#[tauri::command]
pub fn asked_game(app: AppHandle) -> Result<Option<String>, String> {
    crate::start_game::asked(&Library::load(&library_path(&app)?))
}

/// Puts a shortcut on the desktop that opens Omoio and starts this game.
#[tauri::command]
pub async fn make_shortcut(app: AppHandle, title_id: String) -> Result<(), String> {
    let (_, game) = game_and_emulator(&app, &title_id)?;
    let desktop = app.path().desktop_dir().map_err(|e| e.to_string())?;
    crate::start_game::make_shortcut(&desktop, &game, crate::own_language::language(app))
}

/// Off the window's thread: the game before may take a few seconds to close
/// (`Session::stop`).
#[tauri::command]
pub async fn launch_game(app: AppHandle, title_id: String) -> Result<(), String> {
    // A game can end with Omoio, or with the PC.
    crate::window_place::keep(&app);
    tauri::async_runtime::spawn_blocking(move || launch(app, &title_id))
        .await
        .map_err(|e| e.to_string())?
}

fn launch(app: AppHandle, title_id: &str) -> Result<(), String> {
    let _turn = STARTING_OR_MOVING_SAVES.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    crate::saves::finish(&app)?;
    let session = app.state::<Session>();
    let starting = session.start();
    let library = Library::load(&library_path(&app)?);
    let game = library
        .games()
        .iter()
        .find(|g| g.title_id == title_id)
        .ok_or("That game isn't in your library any more.")?;

    let backend = crate::backends::for_console(game.console)
        .ok_or("Omoio can't start games for this console yet.")?;
    app.state::<InstallState>().can_start(backend)?;

    if crate::real_portal::is_changing() {
        return Err("Omoio is changing your portal's driver. Try again when that is done.".to_string());
    }

    // The emulator may be busy making a copy of a game to read figure
    // pictures from.
    if crate::figure_pictures::still_copying() == Some(backend.name()) {
        return Err(format!(
            "{} is busy getting figure pictures. Try again when that is done, or stop it.",
            backend.name()
        ));
    }

    // An emulator installed before Omoio put the runtime in first can't start
    // without it.
    if backend.needs_vc_runtime() {
        tauri::async_runtime::block_on(crate::vc_runtime::ensure(&Default::default(), |_, _| {}))?;
    }

    // A Wii U disc image imported before Omoio read its product code goes by
    // its file's name, which may not say which game it is. Read now, as the
    // emulator is about to read the image anyway, and kept, so the game has
    // its portal from this start on.
    let renamed = backend.title_from_image(game).map(|title| Game { title, ..game.clone() });
    if let Some(renamed) = &renamed {
        let _ = Library::edit(&library_path(&app)?, |library| {
            if let Some(kept) = library.get_mut(&renamed.title_id) {
                kept.title = renamed.title.clone();
            }
            Ok(())
        });
    }
    let game = renamed.as_ref().unwrap_or(game);

    starting.go_on()?;
    // One game at a time: starting another ends the one already running, with
    // its play time and its log kept before this one takes its place.
    crate::session::end_game(&app);
    // An install may have begun while this start waited, and this would end it.
    app.state::<InstallState>().can_start(backend)?;
    crate::backends::end_left_open(&app, backend)?;
    if let Some(other) = crate::backends::game_left_open(&app, backend, None) {
        crate::backends::end_left_open(&app, other)?;
    }
    crate::auto_saves::recall(&app);
    // Its saves are copied now, before this game can write to them: the
    // thread that would is waiting for this turn to end.
    if crate::auto_saves::owed() {
        let state = app.state::<InstallState>();
        let _moving = Marked::begin(&state.moving_saves);
        crate::auto_saves::take_owed(&app, false);
    }
    // Any the game before still held open as it ended.
    crate::duel_loans::tidy(&app);
    let mut steps = ToStart { app: &app, backend, game, starting: &starting, unwritten: false };
    let launched = crate::start_game::in_order(&mut steps)?;
    let unwritten = steps.unwritten;
    let pid = launched.pid;
    session.begin(
        launched,
        Playing {
            title_id: game.title_id.clone(),
            title: game.title.clone(),
            console: game.console,
        },
    );
    session.set_fullscreen(Settings::load(&settings_path(&app)?).start_fullscreen);
    crate::session::watch(app.clone(), pid);
    // Called off while the emulator was starting: there is a process now.
    if starting.go_on().is_err() {
        session.stop();
    }
    if backend.features().mouse_aims && crate::controllers::keyboard_plays(&app, backend, &game.title_id) {
        crate::cursor::watch(app.clone(), pid);
    }
    // Said over the game, in the bar the interface puts up when the game's
    // window comes (session::watch sends "game-started" then), so not before
    // that window is there, however long the emulator takes to boot.
    if unwritten {
        let message = format!(
            "Couldn't give {} Omoio's controller layout, so the game may not answer your controller. \
             Check Controllers in Settings, then start the game again.",
            backend.name()
        );
        let app = app.clone();
        std::thread::spawn(move || loop {
            std::thread::sleep(std::time::Duration::from_millis(500));
            let session = app.state::<Session>();
            if session.pid() != Some(pid) {
                return;
            }
            if session.window().is_some() {
                // A moment for the bar to be drawn after "game-started".
                std::thread::sleep(std::time::Duration::from_millis(500));
                let _ = app.emit("pad-not-found", message);
                return;
            }
        });
    }
    crate::portal_menu::watch(app.clone(), pid);
    crate::runs::watch(app.clone(), pid);
    Ok(())
}

/// The steps of a start as they are done for a game in the library.
struct ToStart<'a> {
    app: &'a AppHandle,
    backend: &'static dyn crate::backends::EmulatorBackend,
    game: &'a Game,
    starting: &'a crate::session::Starting<'a>,
    /// The emulator couldn't be given the players' layout.
    unwritten: bool,
}

impl crate::start_game::Steps for ToStart<'_> {
    type Started = crate::process_watch::Launched;

    fn size(&mut self) {
        tune_picture(self.app, self.backend);
    }

    /// The known fixes for this game go in before it starts, each only once,
    /// so one the user switched off afterwards stays off.
    fn fix(&mut self) {
        let Ok(file) = settings_path(self.app) else {
            return;
        };
        let settings = Settings::load(&file);
        // Without the settings it isn't known which fixes were switched off.
        if settings.unopened {
            return;
        }
        let already = settings.applied_fixes.get(&self.game.title_id).cloned().unwrap_or_default();
        let applied = self.backend.apply_fixes(self.app, self.game, &already);
        if !applied.is_empty() {
            let _ = Settings::edit(&file, |settings| {
                let fixes = settings.applied_fixes.entry(self.game.title_id.clone()).or_default();
                fixes.extend(applied.iter().map(|id| id.to_string()));
            });
        }
    }

    /// A friend who is ready for this game gets a place in it from here on,
    /// which `in_order` takes back if it doesn't start.
    fn welcome(&mut self) -> Result<(), String> {
        crate::coop::starting(self.app, self.game)
    }

    fn prepare(&mut self) -> Result<(), String> {
        crate::own_portal::starting(self.app, self.backend.features(), self.game);
        self.backend.prepare(self.app, self.game, hardware::refresh_rate(self.app))
    }

    fn seat(&mut self) -> Result<(), String> {
        self.unwritten = crate::controllers::before_launch(self.app, self.backend, &self.game.title_id).is_err();
        if self.unwritten && crate::coop::is_seated(self.app) {
            return Err(
                "Couldn't give your friend a controller in this game, so it wasn't started. Check Controllers in Settings, then try again."
                    .to_string(),
            );
        }
        Ok(())
    }

    fn launch(&mut self) -> Result<Self::Started, String> {
        self.starting.go_on()?;
        crate::omoio_log::line(&crate::report::start_line(self.app, self.backend, self.game));
        crate::auto_saves::write_down(self.app, self.backend, self.game, "as it starts");
        self.backend.launch(self.app, self.game)
    }

    fn undo(&mut self) {
        crate::coop::put_away(self.app);
    }
}

/// Off the window's thread, for the same reason as `launch_game`.
#[tauri::command]
pub async fn stop_game(app: AppHandle) {
    let _ = tauri::async_runtime::spawn_blocking(move || {
        let session = app.state::<Session>();
        session.call_off();
        crate::coop::wind_down(&app, crate::core::coop::words::Why::GameEnded);
        session.stop()
    })
    .await;
}

#[tauri::command]
pub fn playing_game(app: AppHandle) -> Option<Playing> {
    app.state::<Session>().playing()
}

/// What to say while the running game is prepared for its first start, and
/// `None` once it has been.
#[tauri::command]
pub fn first_start(app: AppHandle) -> Option<String> {
    let playing = app.state::<Session>().playing()?;
    crate::backends::for_console(playing.console)?.first_start(&app, &playing.title_id)
}

#[tauri::command]
pub fn set_game_fullscreen(app: AppHandle, fullscreen: bool) {
    let session = app.state::<Session>();
    session.set_fullscreen(fullscreen);
    if let Some(window) = app.get_webview_window("main") {
        crate::session::place(&window, &session);
    }
    // The button that asked took the keyboard from the game.
    crate::session::give_game_front(&app);
}

/// Sizes the picture for this machine the first time it can, then never again.
///
/// RPCS3 writes its settings on its own first launch, so on a fresh install
/// this takes effect from the second game started. Until then `apply` reports
/// that there is nothing to change yet and this is tried again next time.
/// Ahead of the fixes, which look at the size (`Steps`).
fn tune_picture(app: &AppHandle, backend: &dyn crate::backends::EmulatorBackend) {
    // Before the machine is looked over, which takes a moment.
    if !backend.sizes_picture() {
        return;
    }
    let Ok(file) = settings_path(app) else {
        return;
    };
    let settings = Settings::load(&file);
    let rpcs3 = backend.console() == Console::Ps3;
    let name = backend.name().to_string();
    if settings.unopened || (rpcs3 && settings.tuned) || settings.tuned_for.contains(&name) {
        return;
    }
    let hw = hardware::detect();
    let (Some(display), Some(gpu)) = (hw.display, hw.gpu) else {
        return;
    };
    if let Ok(scale) = backend.tune_picture(app, display.width, display.height, gpu.dedicated_memory_bytes) {
        let _ = Settings::edit(&file, |settings| {
            if rpcs3 {
                settings.tuned = true;
                settings.tuned_scale = scale;
            } else {
                settings.tuned_for.push(name);
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_game_left_open_is_warned_of_with_whatever_else_there_is() {
        let missing = || Some(LaunchWarning { title: "Part of the game is missing", text: "A file is gone.".to_string() });
        assert!(with_left_open(None, None).is_none());
        assert_eq!(with_left_open(None, missing()).unwrap().text, "A file is gone.");
        let alone = with_left_open(Some("Cemu"), None).unwrap().text;
        assert!(alone.starts_with("Cemu is still open") && alone.contains("not saved there is lost") && alone.contains("an install stops"));
        assert_eq!(with_left_open(Some("Cemu"), missing()).unwrap().text, format!("{alone} A file is gone."));
    }

    #[test]
    fn a_missing_controller_is_said_beside_the_portal() {
        let portal = || Some(("Your own portal is plugged in", "Unplug it.".to_string()));
        let pad = || Some(("No controller for player 1", "Nobody answers.".to_string()));
        let both = both_asked(portal(), pad()).unwrap();
        assert_eq!((both.title, both.text.as_str()), ("Your own portal is plugged in", "Unplug it. Nobody answers."));
        assert_eq!(both_asked(None, pad()).unwrap().title, "No controller for player 1");
        assert_eq!(both_asked(portal(), None).unwrap().text, "Unplug it.");
        assert!(both_asked(None, None).is_none());
    }
}
