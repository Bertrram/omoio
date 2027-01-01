//! What every group of commands shares: the state of an install, where Omoio
//! keeps its files, and doing a job off the window's thread. The commands
//! themselves are in commands/, by subject.

pub mod catalogue;
pub mod controllers;
pub mod emulators;
pub mod game_settings;
pub mod importing;
pub mod library;
pub mod packs;
pub mod playing;
pub mod portal;
pub mod saves;
pub mod scanning;
pub mod sessions;
pub mod settings;
pub mod skylanders;
pub mod toys;
pub mod updates;

use crate::hardware;
use crate::backends::rpcs3;
use crate::core::console::Console;
use crate::core::library::{Game, Library};
use crate::core::types::HardwareInfo;
use crate::session::Session;
use saves::STARTING_OR_MOVING_SAVES;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use tauri::{AppHandle, Manager, State};

#[tauri::command]
pub async fn get_hardware_info() -> Result<HardwareInfo, String> {
    off_the_window(hardware::detect).await
}

/// The library is on the screen for the first time, with its games.
#[tauri::command]
pub fn library_drawn() {
    crate::omoio_log::line("Omoio's library is on the screen");
}

#[derive(Default)]
pub struct InstallState {
    cancel: Arc<AtomicBool>,
    pub(crate) cancel_import: Arc<AtomicBool>,
    cancel_update: Arc<AtomicBool>,
    cancel_compat: Arc<AtomicBool>,
    cancel_cemu: Arc<AtomicBool>,
    cancel_dolphin: Arc<AtomicBool>,
    cancel_azahar: Arc<AtomicBool>,
    cancel_community: Arc<AtomicBool>,
    /// Emulators whose files are being replaced right now, by name: Dolphin
    /// runs two consoles from the same files.
    installing: std::sync::Mutex<Vec<&'static str>>,
    /// Whether an archive is being unpacked or a game's official updates
    /// installed.
    importing: AtomicBool,
    updating: AtomicBool,
    downloading_packs: AtomicBool,
    /// Whether saves are being copied or put back.
    moving_saves: AtomicBool,
}

/// Holds one of `InstallState`'s marks until it is dropped.
pub(crate) struct Marked<'a>(&'a AtomicBool);

impl<'a> Marked<'a> {
    /// `None` when it is held already.
    fn begin(mark: &'a AtomicBool) -> Option<Self> {
        (!mark.swap(true, Ordering::Relaxed)).then(|| Self(mark))
    }
}

impl Drop for Marked<'_> {
    fn drop(&mut self) {
        self.0.store(false, Ordering::Relaxed);
    }
}

/// Marks an emulator as being installed until it is dropped, so a game cannot
/// start on files that are half replaced. Dropping it also covers an install
/// that fails or is stopped part way.
struct Installing<'a> {
    state: &'a InstallState,
    emulator: &'static str,
}

impl Drop for Installing<'_> {
    fn drop(&mut self) {
        self.state.installing.lock().unwrap().retain(|e| *e != self.emulator);
    }
}

impl InstallState {
    /// Held while something is put in or taken out of the player's games.
    pub(crate) fn begin_importing(&self) -> Result<Marked<'_>, String> {
        Marked::begin(&self.importing).ok_or_else(|| "Omoio is already importing a game. Wait for it to finish.".to_string())
    }

    fn begin_install(&self, emulator: &dyn crate::backends::EmulatorBackend) -> Result<Installing<'_>, String> {
        let emulator = emulator.name();
        let mut busy = self.installing.lock().unwrap();
        if busy.contains(&emulator) {
            return Err("It's already being installed.".to_string());
        }
        busy.push(emulator);
        Ok(Installing { state: self, emulator })
    }

    /// What closing Omoio now would cut off part way, if anything, in words
    /// that follow "Omoio is".
    fn busy(&self, copying: Option<&'static str>) -> Option<String> {
        // Before the installs, since each of its packages is one.
        if self.updating.load(Ordering::Relaxed) {
            return Some("updating a game".to_string());
        }
        // The emulator itself, or something put into it.
        if let Some(emulator) = self.installing.lock().unwrap().first() {
            return Some(format!("busy with an install or update in {emulator}"));
        }
        if copying.is_some() {
            return Some("getting figure pictures".to_string());
        }
        if self.importing.load(Ordering::Relaxed) {
            return Some("importing a game".to_string());
        }
        if self.is_moving_saves() {
            return Some("copying saves".to_string());
        }
        self.downloading_packs.load(Ordering::Relaxed).then(|| "busy with community packs".to_string())
    }

    pub fn is_busy(&self) -> bool {
        self.busy(crate::figure_pictures::copying()).is_some()
    }

    pub fn is_moving_saves(&self) -> bool {
        self.moving_saves.load(Ordering::Relaxed)
    }

    pub(crate) fn is_installing(&self, emulator: &dyn crate::backends::EmulatorBackend) -> bool {
        self.installing.lock().unwrap().contains(&emulator.name())
    }

    /// Whether a game can start on the emulator, or why not: an install
    /// holds its files, or has RPCS3 itself at work without a window.
    fn free(&self, emulator: &dyn crate::backends::EmulatorBackend) -> Result<(), String> {
        if self.is_installing(emulator) {
            return Err(format!("{} is busy with an install or update. Try again when that is done.", emulator.name()));
        }
        Ok(())
    }

    /// `free`, for a game about to start. A run of official updates holds
    /// RPCS3 between its packages too: one that has come down while a game
    /// runs can't go in, and is thrown away.
    fn can_start(&self, emulator: &dyn crate::backends::EmulatorBackend) -> Result<(), String> {
        if emulator.console() == Console::Ps3 && self.updating.load(Ordering::Relaxed) {
            return Err("Omoio is installing an official game update. Try again when that is done, or stop it in Official updates.".to_string());
        }
        self.free(emulator)
    }

    /// Runs `work`, which has RPCS3 install something, marked as an install:
    /// a game starting ends every RPCS3 there is, and one in the middle of a
    /// package leaves half of it. Marked in a start's turn, so a game that
    /// was starting is running by the time `work` looks for one.
    fn in_rpcs3<T>(&self, work: impl FnOnce() -> Result<T, String>) -> Result<T, String> {
        let turn = STARTING_OR_MOVING_SAVES.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        self.free(&rpcs3::Rpcs3)?;
        let _installing = self.begin_install(&rpcs3::Rpcs3)?;
        drop(turn);
        work()
    }
}

/// Whether the emulator is running a game now, for whichever of its
/// consoles.
fn is_playing_on(app: &AppHandle, emulator: &dyn crate::backends::EmulatorBackend) -> bool {
    let running = app.state::<Session>().playing().and_then(|p| crate::backends::for_console(p.console));
    running.is_some_and(|running| running.name() == emulator.name())
}

/// An emulator's files cannot be replaced under a game it is running.
fn refuse_while_playing(app: &AppHandle, emulator: &dyn crate::backends::EmulatorBackend) -> Result<(), String> {
    if is_playing_on(app, emulator) {
        return Err("Close the game first. The emulator can't be replaced while it runs one.".to_string());
    }
    Ok(())
}

/// Saves aren't copied or replaced while the emulator is open, whoever
/// opened it: a game may be in the middle of writing them, or hold them in
/// memory and write them over the backup when it next saves.
pub(crate) fn refuse_while_open(app: &AppHandle, emulator: &dyn crate::backends::EmulatorBackend) -> Result<(), String> {
    let name = emulator.name();
    if is_playing_on(app, emulator) {
        return Err(format!("Close the game first. Saves can't be copied or put back while {name} runs one."));
    }
    if emulator.is_running(app) {
        return Err(format!("Close {name} first. A game in it could save in the middle of this."));
    }
    Ok(())
}

/// Whether a game is being started or saves are moved. Until an emulator runs,
/// nothing else knows of a start.
fn starting_or_moving_saves() -> bool {
    matches!(STARTING_OR_MOVING_SAVES.try_lock(), Err(std::sync::TryLockError::WouldBlock))
}

/// Why a portal's driver can't be changed now, if it can't. Windows takes the
/// portal away for a moment, from a game or an emulator that is using it.
pub fn portal_in_use(app: &AppHandle) -> Option<String> {
    if app.state::<Session>().playing().is_some() {
        return Some("Close the game first. It may be using the portal.".to_string());
    }
    if starting_or_moving_saves() {
        return Some("Omoio is starting a game or copying saves. Try again when that is done.".to_string());
    }
    let open = crate::backends::all().iter().find(|backend| backend.is_running(app))?;
    Some(format!("Close {} first. It may be using the portal.", open.name()))
}

/// Whether Omoio may read a game's pictures without being asked: not beside a
/// game or an emulator, whoever opened it, nor while playing with a friend,
/// nor in the middle of an install.
#[tauri::command]
pub async fn may_read_by_itself(app: AppHandle) -> bool {
    app.state::<Session>().playing().is_none()
        && !crate::coop::is_on(&app)
        && !starting_or_moving_saves()
        && !app.state::<InstallState>().is_busy()
        && !crate::backends::all().iter().any(|backend| backend.is_running(&app))
}

/// Why Omoio can't restart to update itself now, if it can't: the installer
/// ends it at once, whatever it is in the middle of, which can leave an
/// emulator half replaced.
#[tauri::command]
pub fn restart_blocked(app: AppHandle, state: State<'_, InstallState>) -> Option<String> {
    if let Some(what) = state.busy(crate::figure_pictures::copying()) {
        return Some(format!("Omoio is {what}. Restart when that is done."));
    }
    if starting_or_moving_saves() {
        return Some("Omoio is starting a game or copying saves. Try again when that is done.".to_string());
    }
    if crate::coop::is_on(&app) {
        return Some("You are playing with a friend. Restart when you are done.".to_string());
    }
    if crate::real_portal::is_changing() {
        return Some("Omoio is changing your portal's driver. Restart when that is done.".to_string());
    }
    // The installer ends Omoio without its window ever being closed.
    crate::window_place::keep(&app);
    None
}

pub(crate) fn omoio_data_dir(app: &AppHandle) -> Result<PathBuf, String> {
    let data = app.path().data_dir().map_err(|e| e.to_string())?;
    Ok(data.join("Omoio"))
}

pub(crate) fn library_path(app: &AppHandle) -> Result<PathBuf, String> {
    Ok(omoio_data_dir(app)?.join("library.json"))
}

pub(crate) fn settings_path(app: &AppHandle) -> Result<PathBuf, String> {
    Ok(omoio_data_dir(app)?.join("settings.json"))
}

/// Does a job that looks at a game's own files where nothing else waits for
/// it. A drive that is asleep can take many seconds to answer, and one on the
/// network that is gone longer, so it is never done on the window's thread,
/// nor on the few threads the running game's watcher shares with the rest.
pub(crate) async fn off_the_window<T: Send + 'static, J: FnOnce() -> T + Send + 'static>(job: J) -> Result<T, String> {
    let timed = move || {
        let begun = std::time::Instant::now();
        let done = job();
        crate::omoio_log::if_slow(job_name::<J>(), begun.elapsed(), false);
        done
    };
    tauri::async_runtime::spawn_blocking(timed).await.map_err(|e| e.to_string())
}

/// What the log calls a job, by where in Omoio's code it is written, such as
/// `commands::list_games`.
fn job_name<J>() -> &'static str {
    let written = std::any::type_name::<J>();
    let function = written.split("::{{closure}}").next().unwrap_or(written);
    function.split_once("::").map_or(function, |(_, within)| within)
}

/// A game in the library and the emulator that runs it.
pub(crate) fn game_and_emulator(
    app: &AppHandle,
    title_id: &str,
) -> Result<(&'static dyn crate::backends::EmulatorBackend, Game), String> {
    let game = Library::load(&library_path(app)?).find(title_id)?;
    let backend = crate::backends::for_console(game.console).ok_or("No emulator runs this game.")?;
    Ok((backend, game))
}

/// The emulator running the game right now, and its process.
pub(crate) fn running_emulator(app: &AppHandle) -> Result<(&'static dyn crate::backends::EmulatorBackend, u32), String> {
    let session = app.state::<Session>();
    let (Some(playing), Some(pid)) = (session.playing(), session.pid()) else {
        return Err("Start a game first.".to_string());
    };
    let backend = crate::backends::for_console(playing.console).ok_or("Start a game first.")?;
    Ok((backend, pid))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    #[test]
    fn a_slow_job_is_called_by_the_command_it_is_for() {
        fn name_of<J: FnOnce()>(_: J) -> &'static str {
            job_name::<J>()
        }
        async fn a_command() -> &'static str {
            name_of(|| ())
        }
        assert_eq!(tauri::async_runtime::block_on(a_command()), "commands::tests::a_slow_job_is_called_by_the_command_it_is_for::a_command");
    }

    /// A command that isn't async runs on the window's thread, and these look
    /// at a game's own files, which may be on a drive that is asleep.
    #[test]
    fn no_command_that_looks_at_a_games_drive_holds_the_window() {
        let source = [
            include_str!("commands.rs"),
            include_str!("commands/catalogue.rs"),
            include_str!("commands/controllers.rs"),
            include_str!("commands/emulators.rs"),
            include_str!("commands/game_settings.rs"),
            include_str!("commands/importing.rs"),
            include_str!("commands/library.rs"),
            include_str!("commands/packs.rs"),
            include_str!("commands/playing.rs"),
            include_str!("commands/portal.rs"),
            include_str!("commands/saves.rs"),
            include_str!("commands/scanning.rs"),
            include_str!("commands/sessions.rs"),
            include_str!("commands/settings.rs"),
            include_str!("commands/skylanders.rs"),
            include_str!("commands/toys.rs"),
            include_str!("commands/updates.rs"),
        ]
        .concat()
        .replace('\r', "");
        for name in [
            "list_games",
            "game_settings",
            "reveal_folder",
            "community_packs",
            "set_community_pack",
            "dropped_pack",
            "add_community_pack",
            "remove_community_pack",
            "open_kept_packs",
            "kept_packs_told",
            "game_saves",
            "pending_updates",
            "figure_pictures",
            "read_session_log",
            // These start RPCS3 to ask its version.
            "get_rpcs3_version",
            "previous_rpcs3",
            "emulator_versions",
            // These read long lists, or every figure file the player has.
            "catalogue",
            "game_compatibility",
            "figures",
            "villains",
            "used_skylanders",
            "skylander_hats",
            "collected_hats",
            "skylanders_collection",
        ] {
            assert!(source.contains(&format!("#[tauri::command]\npub async fn {name}(")), "{name}");
        }
    }

    pub(super) fn game(title_id: &str, path: &Path) -> Game {
        Game { path: path.to_path_buf(), ..Game::not_set_up(Console::Ps3, title_id.into(), title_id.into()) }
    }

    #[test]
    fn a_restart_waits_for_what_it_would_cut_off() {
        let state = InstallState::default();
        assert_eq!(state.busy(None), None);
        let importing = Marked::begin(&state.importing).unwrap();
        assert!(Marked::begin(&state.importing).is_none(), "one at a time");
        assert_eq!(state.busy(None).as_deref(), Some("importing a game"));
        assert_eq!(state.busy(Some("Cemu")).as_deref(), Some("getting figure pictures"));
        let installing = state.begin_install(&rpcs3::Rpcs3).unwrap();
        assert_eq!(state.busy(None).as_deref(), Some("busy with an install or update in RPCS3"));
        let updating = Marked::begin(&state.updating).unwrap();
        assert_eq!(state.busy(None).as_deref(), Some("updating a game"));
        drop(updating);
        assert!(state.free(&rpcs3::Rpcs3).is_err() && state.free(&crate::backends::cemu::Cemu).is_ok());
        drop((importing, installing));
        let moving = Marked::begin(&state.moving_saves).unwrap();
        assert_eq!(state.busy(None).as_deref(), Some("copying saves"));
        drop(moving);
        let packs = Marked::begin(&state.downloading_packs).unwrap();
        assert_eq!(state.busy(None).as_deref(), Some("busy with community packs"));
        drop(packs);
        assert_eq!(state.busy(None), None);
    }

    #[test]
    fn no_game_starts_while_rpcs3_installs_something() {
        let state = InstallState::default();
        let during = state.in_rpcs3(|| {
            assert!(state.in_rpcs3(|| Ok(())).is_err(), "one at a time");
            Ok(state.free(&rpcs3::Rpcs3))
        });
        assert!(during.unwrap().unwrap_err().starts_with("RPCS3 is busy with an install"));
        assert!(state.in_rpcs3(|| Err::<(), _>("No room.".to_string())).is_err());
        assert_eq!(state.can_start(&rpcs3::Rpcs3), Ok(()), "and again once it is over, however it went");
        // Between two packages of an official update RPCS3 is at rest.
        let _updating = Marked::begin(&state.updating).unwrap();
        assert!(state.can_start(&rpcs3::Rpcs3).unwrap_err().contains("official game update"));
        assert_eq!(state.can_start(&crate::backends::cemu::Cemu), Ok(()));
        assert_eq!(state.in_rpcs3(|| Ok(())), Ok(()), "the update's own package goes in");
    }

    /// Every page's code in `folder`, with the name of its file.
    fn pages_in(folder: &Path, found: &mut Vec<(String, String)>) {
        for path in std::fs::read_dir(folder).unwrap().map(|entry| entry.unwrap().path()) {
            if path.is_dir() {
                pages_in(&path, found);
            } else if path.extension().is_some_and(|extension| extension == "ts") {
                let name = path.file_name().unwrap().to_string_lossy().into_owned();
                found.push((name, std::fs::read_to_string(&path).unwrap()));
            }
        }
    }

    fn pages() -> Vec<(String, String)> {
        let mut found = Vec::new();
        pages_in(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../src"), &mut found);
        found
    }

    /// A sheet of its own making is one the keyboard can't be used in.
    #[test]
    fn every_sheet_opens_the_way_the_keyboard_can_use() {
        let made: Vec<String> = pages().into_iter().filter(|(_, page)| page.contains(r#""scrim""#)).map(|(name, _)| name).collect();
        assert_eq!(made, ["sheet.ts"]);
    }

    /// Tauri opens only what the capability lists, and says nothing to the
    /// player of one it doesn't.
    #[test]
    fn every_link_in_the_interface_opens() {
        let capability: serde_json::Value = serde_json::from_str(include_str!("../capabilities/default.json")).unwrap();
        let opener = capability["permissions"].as_array().unwrap().iter().find(|one| one["identifier"] == "opener:allow-open-url").unwrap();
        let allowed: Vec<&str> = opener["allow"].as_array().unwrap().iter().map(|one| one["url"].as_str().unwrap()).collect();
        let opens = |url: &str| allowed.iter().any(|one| one.strip_suffix('*').map_or(url == *one, |start| url.starts_with(start)));

        let mut links: Vec<String> = crate::backends::all().iter().filter_map(|backend| backend.catalogue_source()).map(|(_, url)| url.to_string()).collect();
        for (_, page) in pages().iter().filter(|(_, page)| page.contains("openUrl(")) {
            links.extend(page.split('"').filter(|text| text.starts_with("https://")).map(str::to_string));
        }
        assert!(links.iter().any(|link| link.ends_with("/omoio/releases")), "the pages were read: {links:?}");
        for link in links {
            assert!(opens(&link), "{link}");
        }
    }
}
