use crate::archive;
use crate::backends::{rpcs3, EmulatorBackend};
use crate::core::console::Console;
use crate::core::import_warning::{self, Imported, List, Warning};
use crate::core::library::{Game, Kept, Library};
use crate::core::playlog::{self, Session as PlaySession};
use crate::core::settings::Settings;
use crate::core::types::{GameEntry, HardwareInfo, Progress};
use crate::hardware;
use crate::import;
use crate::session::{Playing, Session};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use tauri::{AppHandle, Emitter, Manager, State};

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

#[tauri::command]
pub async fn get_rpcs3_version(app: AppHandle) -> Result<Option<String>, String> {
    off_the_window(move || rpcs3::detect_version(&app)).await
}

#[tauri::command]
pub async fn install_rpcs3(app: AppHandle, state: State<'_, InstallState>) -> Result<String, String> {
    refuse_while_playing(&app, &rpcs3::Rpcs3)?;
    let _installing = state.begin_install(&rpcs3::Rpcs3)?;
    state.cancel.store(false, Ordering::Relaxed);
    let cancel = state.cancel.clone();
    let version = rpcs3::install(app.clone(), cancel).await?;
    hold_rpcs3(&app, false)?;
    Ok(version)
}

/// Whether RPCS3 stays as it is when the emulators are updated by themselves.
fn hold_rpcs3(app: &AppHandle, hold: bool) -> Result<(), String> {
    let file = settings_path(app)?;
    if Settings::load(&file).hold_rpcs3 == hold {
        return Ok(());
    }
    Settings::edit(&file, |settings| settings.hold_rpcs3 = hold)
}

/// The RPCS3 builds Omoio can go back to, the newest first.
#[tauri::command]
pub async fn previous_rpcs3(app: AppHandle) -> Result<Vec<String>, String> {
    off_the_window(move || rpcs3::previous_versions(&app)).await
}

/// Goes back to one of them, and leaves RPCS3 there until the player asks for
/// the newest one. Held first, so an update never undoes a way back that
/// worked, and let go again when it didn't.
#[tauri::command]
pub async fn go_back_rpcs3(app: AppHandle, state: State<'_, InstallState>, version: String) -> Result<String, String> {
    refuse_while_playing(&app, &rpcs3::Rpcs3)?;
    let _installing = state.begin_install(&rpcs3::Rpcs3)?;
    let held = Settings::load(&settings_path(&app)?).hold_rpcs3;
    hold_rpcs3(&app, true)?;
    let going = app.clone();
    let back = tauri::async_runtime::spawn_blocking(move || rpcs3::go_back(&going, &version))
        .await
        .map_err(|e| e.to_string())
        .and_then(|back| back);
    if back.is_err() {
        hold_rpcs3(&app, held)?;
    }
    back
}

#[tauri::command]
pub fn cancel_rpcs3_install(state: State<'_, InstallState>) {
    state.cancel.store(true, Ordering::Relaxed);
}

#[tauri::command]
pub fn get_firmware_version(app: AppHandle) -> Option<String> {
    rpcs3::firmware::detect_version(&app)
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

#[tauri::command]
pub fn get_games_folder(app: AppHandle) -> Result<Option<String>, String> {
    Ok(Settings::load(&settings_path(&app)?)
        .games_folder
        .map(|p| p.to_string_lossy().into_owned()))
}

/// Not a folder inside Omoio's own, which go with it when it is uninstalled.
#[tauri::command]
pub fn set_games_folder(app: AppHandle, path: String) -> Result<(), String> {
    let path = PathBuf::from(path);
    let local = app.path().local_data_dir().map_err(|e| e.to_string())?;
    if is_inside(&path, &local.join("Omoio")) || is_inside(&path, &omoio_data_dir(&app)?) {
        return Err("That's one of Omoio's own folders, which go when it's uninstalled. Choose another one.".to_string());
    }
    Settings::edit(&settings_path(&app)?, |settings| settings.games_folder = Some(path))
}

pub(crate) fn is_inside(folder: &Path, own: &Path) -> bool {
    // As Windows has them: capitals don't matter, and a folder may be a link
    // to another.
    let real = |path: &Path| path.canonicalize().unwrap_or_else(|_| path.to_path_buf());
    let lower = |path: PathBuf| PathBuf::from(path.to_string_lossy().to_lowercase());
    // One that isn't there can't be followed, so its path is compared too.
    lower(real(folder)).starts_with(lower(real(own))) || lower(folder.into()).starts_with(lower(own.into()))
}

#[tauri::command]
pub fn get_settings(app: AppHandle) -> Result<Settings, String> {
    Ok(Settings::load(&settings_path(&app)?))
}

#[tauri::command]
pub fn set_start_fullscreen(app: AppHandle, on: bool) -> Result<(), String> {
    let file = settings_path(&app)?;
    Settings::edit(&file, |settings| settings.start_fullscreen = on)
}

/// Whether Omoio copies a game's saves each time it was played.
#[tauri::command]
pub fn set_copy_saves_after_play(app: AppHandle, on: bool) -> Result<(), String> {
    Settings::edit(&settings_path(&app)?, |settings| settings.copy_saves_after_play = on)
}

/// Whether games show their frames a second, from their next start.
#[tauri::command]
pub fn set_show_fps(app: AppHandle, on: bool) -> Result<(), String> {
    Settings::edit(&settings_path(&app)?, |settings| settings.show_fps = on)
}

#[tauri::command]
pub fn set_big_picture_text(app: AppHandle, size: String) -> Result<(), String> {
    Settings::edit(&settings_path(&app)?, |settings| settings.big_picture_text = size)
}

#[tauri::command]
pub fn set_start_in_big_picture(app: AppHandle, on: bool) -> Result<(), String> {
    let file = settings_path(&app)?;
    Settings::edit(&file, |settings| settings.start_in_big_picture = on)
}

#[tauri::command]
pub fn set_auto_update(app: AppHandle, on: bool) -> Result<(), String> {
    let file = settings_path(&app)?;
    Settings::edit(&file, |settings| settings.auto_update = on)
}

#[tauri::command]
pub fn set_auto_update_emulators(app: AppHandle, on: bool) -> Result<(), String> {
    let file = settings_path(&app)?;
    Settings::edit(&file, |settings| settings.auto_update_emulators = on)
}

/// Which kind of pad every pad's buttons are named as. Empty goes by the pad.
#[tauri::command]
pub fn set_buttons_shown_as(app: AppHandle, kind: String) -> Result<(), String> {
    let file = settings_path(&app)?;
    Settings::edit(&file, |settings| settings.buttons_shown_as = Some(kind).filter(|kind| !kind.is_empty()))
}

#[tauri::command]
pub fn set_place_line(app: AppHandle, on: bool) -> Result<(), String> {
    let file = settings_path(&app)?;
    Settings::edit(&file, |settings| settings.place_line = on)
}

#[tauri::command]
pub fn set_hide_menu_from_capture(app: AppHandle, on: bool) -> Result<(), String> {
    let file = settings_path(&app)?;
    Settings::edit(&file, |settings| settings.hide_menu_from_capture = on)
}

#[tauri::command]
pub fn set_own_figures_only(app: AppHandle, on: bool) -> Result<(), String> {
    let file = settings_path(&app)?;
    Settings::edit(&file, |settings| settings.own_figures_only = on)?;
    crate::portal_menu::note_own_figures(&app, on);
    Ok(())
}

#[tauri::command]
pub fn set_hide_special_editions(app: AppHandle, on: bool) -> Result<(), String> {
    let file = settings_path(&app)?;
    Settings::edit(&file, |settings| settings.hide_special_editions = on)?;
    crate::portal_menu::note_special_editions(&app, on);
    Ok(())
}

/// How long somebody has played in Omoio before they are asked to support it.
const PLAYED_BEFORE_ASKING: u64 = 5 * 60 * 60;

/// Whether to ask the player to support Omoio now. True once, so it is asked
/// for when there is room to show it.
#[tauri::command]
pub fn support_offer(app: AppHandle) -> Result<bool, String> {
    let file = settings_path(&app)?;
    if Settings::load(&file).support_asked {
        return Ok(false);
    }
    let totals = crate::core::playtime::read(&omoio_data_dir(&app)?)?;
    if crate::core::playtime::in_omoio(&totals) < PLAYED_BEFORE_ASKING {
        return Ok(false);
    }
    Settings::edit(&file, |settings| settings.support_asked = true)?;
    Ok(true)
}

/// Keeps that `toy`'s first-time guide has been shown.
#[tauri::command]
pub fn set_toy_guide_seen(app: AppHandle, toy: String) -> Result<(), String> {
    let file = settings_path(&app)?;
    Settings::edit(&file, |settings| {
        if !settings.toy_guides_seen.contains(&toy) {
            settings.toy_guides_seen.push(toy);
        }
    })
}

#[tauri::command]
pub fn set_show_skylanders(app: AppHandle, on: bool) -> Result<(), String> {
    Settings::edit(&settings_path(&app)?, |settings| settings.show_skylanders = on)
}

/// Whether Skylanders is among the places at the top and in Big Picture.
#[tauri::command]
pub fn shows_skylanders(app: AppHandle) -> Result<bool, String> {
    let library = Library::load(&library_path(&app)?);
    let games: Vec<(&str, &str)> =
        library.games().iter().map(|game| (game.title_id.as_str(), game.title.as_str())).collect();
    Ok(crate::core::toys::shows_skylanders(
        Settings::load(&settings_path(&app)?).show_skylanders,
        &games,
        &crate::core::playtime::read(&omoio_data_dir(&app)?)?,
        &list_sessions(app, None)?,
    ))
}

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

/// The pads plugged in, so Big Picture names buttons as printed on them.
#[tauri::command]
pub async fn pads_connected() -> Result<Vec<crate::core::pad_layout::Pad>, String> {
    off_the_window(crate::pads::connected).await
}

/// The pads the controller step listens to. Asking also keeps Big Picture's
/// two buttons from opening it over the step.
#[tauri::command]
pub fn pads_to_press() -> Vec<crate::core::pad_layout::Pad> {
    crate::big_picture::any_button_asked_for();
    crate::pads::to_press()
}

#[tauri::command]
pub fn set_keep_sessions(app: AppHandle, keep: usize) -> Result<(), String> {
    let file = settings_path(&app)?;
    Settings::edit(&file, |settings| settings.keep_sessions = keep.clamp(1, 200))
}

/// Starts a new import, of one thing or of several dropped together, so a
/// Cancel pressed from here on counts, whichever part of it is under way.
#[tauri::command]
pub fn begin_import(state: State<'_, InstallState>) {
    state.cancel_import.store(false, Ordering::Relaxed);
}

#[tauri::command]
pub fn cancel_import(state: State<'_, InstallState>) {
    state.cancel_import.store(true, Ordering::Relaxed);
}

/// Where a game being unpacked is noted, for taking it away if Omoio is
/// closed before it is whole.
pub(crate) fn unpacking_note(app: &AppHandle) -> Result<PathBuf, String> {
    Ok(omoio_data_dir(app)?.join("unpacking.txt"))
}

/// Deletes what an import left half unpacked when Omoio was closed in the
/// middle of it, and adds a game that was whole by then to the library. On a
/// thread of its own, since it can be many gigabytes, and from a list read
/// first, so an import begun meanwhile is never taken for one left behind.
pub fn tidy_unpacking(app: &AppHandle) {
    let Ok(note) = unpacking_note(app) else {
        return;
    };
    let left = left_unpacking(&note);
    let aside = crate::game_extras::any_left_aside(app);
    if !left.is_empty() || aside {
        let app = app.clone();
        std::thread::spawn(move || {
            if aside {
                crate::game_extras::put_back_left_aside(&app);
            }
            for place in &left {
                // Only a folder named the way Omoio names one it unpacks
                // into is ever deleted on the note's word.
                if archive::is_partial(place) {
                    if !place.exists() || archive::clear(place) {
                        crate::leftovers::remove(&note, place);
                    }
                } else if library_path(&app).is_ok_and(|library| add_unpacked(&library, &note, place)) {
                    let _ = app.emit("library-changed", ());
                }
            }
        });
    }
}

/// The folders noted as being unpacked that nobody is importing any more:
/// none while another Omoio runs, since they may be the game it is importing.
fn left_unpacking(note: &Path) -> Vec<PathBuf> {
    let left = crate::leftovers::noted(note);
    if left.is_empty() || crate::backends::processes::only_omoio() { left } else { Vec::new() }
}

/// Adds the game in a folder Omoio unpacked whole, but was closed before it
/// had added, and says whether it did. It stays noted while its drive isn't
/// there or the library can't be saved.
fn add_unpacked(library: &Path, note: &Path, place: &Path) -> bool {
    if !place.exists() {
        if place.ancestors().last().is_some_and(Path::exists) {
            crate::leftovers::forget(note, place);
        }
        return false;
    }
    let Ok(mut game) = crate::backends::identify(place) else {
        crate::leftovers::forget(note, place);
        return false;
    };
    let added = Library::edit(library, |library| {
        crate::backends::keep_known_id(&mut game, library.games());
        let had = library.games().iter().any(|had| had.title_id == game.title_id && had.path.exists());
        if !had {
            library.upsert(game);
        }
        Ok(!had)
    });
    if added.is_ok() {
        crate::leftovers::forget(note, place);
    }
    added.unwrap_or(false)
}

/// `Library::drop_notes_of` for each game that came in, with the names its
/// console's list has for it, which are read only when there is a note.
pub(crate) fn drop_notes(app: &AppHandle, library: &mut Library, came: &[Game]) {
    for backend in crate::backends::all() {
        if !library.has_notes(backend.console()) {
            continue;
        }
        let list = backend.catalogue(app).unwrap_or_default();
        for game in came.iter().filter(|game| game.console == backend.console()) {
            let listed = list.iter().find(|entry| entry.named && entry.title_id == game.title_id);
            library.drop_notes_of(game, listed.map(|entry| entry.name.as_str()));
        }
    }
}

/// Unpacks a compressed dump into the games folder, then imports what came out.
#[tauri::command]
pub async fn import_archive(
    app: AppHandle,
    path: String,
    state: State<'_, InstallState>,
) -> Result<GameImport, String> {
    let _importing = state.begin_importing()?;
    let cancel = state.cancel_import.clone();

    let games_folder = Settings::load(&settings_path(&app)?)
        .games_folder
        .ok_or("Choose a games folder first.")?;
    let note = unpacking_note(&app)?;

    tauri::async_runtime::spawn_blocking(move || {
        let cancelled = || cancel.load(Ordering::Relaxed);
        // Pressed while the archive was being looked at (`import_check`).
        if cancelled() {
            return Err("cancelled".to_string());
        }
        // Fails for one on a drive that isn't there.
        std::fs::create_dir_all(&games_folder).map_err(|_| NO_GAMES_FOLDER.to_string())?;
        if crate::backends::processes::only_omoio() {
            archive::clear_partial(&games_folder);
        }
        crate::game_extras::check_archive(&app, Path::new(&path))?;
        // `ours` once it was unpacked just now. A folder from before is the
        // player's by now, and is never taken away.
        let (mut dest, mut ours) = unpack_archive(&app, Path::new(&path), &games_folder, &cancel)?;
        let mut found = crate::backends::identify(&dest);
        // An archive made of an archive, as sharing a folder twice leaves.
        // One level is opened; the copy in between goes as soon as it is
        // done, or at a later start should Omoio be closed meanwhile.
        if ours && found.is_err() && archive::archives_inside(&dest).len() == 1 {
            let outer = on_its_way_out(&note, &dest);
            let unpacked = match archive::archives_inside(&outer).as_slice() {
                [inner] => unpack_archive(&app, inner, &games_folder, &cancel),
                _ => Err(ARCHIVES_INSIDE.to_string()),
            };
            crate::leftovers::remove(&note, &outer);
            (dest, ours) = unpacked?;
            found = crate::backends::identify(&dest);
        }
        if crate::backends::extra(&dest).is_some() {
            // A part again, so it goes at a later start should Omoio be
            // closed before it is in.
            let folder = if ours { on_its_way_out(&note, &dest) } else { dest };
            let extra = crate::backends::extra(&folder).ok_or(FILES_IN_USE.to_string());
            let added = extra.and_then(|extra| add_extra(&app, extra, ours, &cancel));
            if ours {
                crate::leftovers::remove(&note, &folder);
            }
            return added;
        }
        let take_away = |folder: &Path| {
            if ours {
                crate::leftovers::remove(&note, &on_its_way_out(&note, folder));
            }
        };
        let mut game = match found {
            Ok(game) => game,
            Err(e) => {
                let e = if archive::archives_inside(&dest).is_empty() { e } else { ARCHIVES_INSIDE.to_string() };
                // Nothing importable came out, so don't leave it behind.
                take_away(&dest);
                return Err(for_an_archive(&e));
            }
        };
        if cancelled() {
            take_away(&dest);
            return Err("cancelled".to_string());
        }
        // A disc image in an archive can't be named before it is unpacked
        // (`identify_packed` reads only small files), so a game already in
        // the library is found only now, and the second copy goes.
        let library = Library::load(&library_path(&app)?);
        crate::backends::keep_known_id(&mut game, library.games());
        if library
            .games()
            .iter()
            .any(|had| had.title_id == game.title_id && had.path.exists() && !(ours && had.path.starts_with(&dest)))
        {
            take_away(&dest);
            return Err("That game is already in your library.".to_string());
        }

        // A folder from before isn't noted yet, and `NOT_ADDED` counts on it.
        crate::leftovers::add(&note, &dest);
        Library::edit(&library_path(&app)?, |library| {
            library.upsert(game.clone());
            drop_notes(&app, library, std::slice::from_ref(&game));
            Ok(())
        })
        .map_err(|why| {
            crate::omoio_log::line(&format!("Import: couldn't add the unpacked game: {why}"));
            NOT_ADDED.to_string()
        })?;
        crate::leftovers::forget(&note, &dest);
        Ok(GameImport { game: entry(&app, game), added: None })
    })
    .await
    .map_err(|e| e.to_string())?
}

/// What an import gives: the game that came in, or the one that got the
/// update or add-ons picked, which `added` says.
#[derive(serde::Serialize)]
pub struct GameImport {
    #[serde(flatten)]
    game: GameEntry,
    added: Option<crate::game_extras::Added>,
}

fn add_extra(
    app: &AppHandle,
    (backend, extra): (&dyn EmulatorBackend, crate::backends::Extra),
    ours: bool,
    cancel: &Arc<AtomicBool>,
) -> Result<GameImport, String> {
    let (game, added) = crate::game_extras::add(app, backend, &extra, ours, cancel)?;
    Ok(GameImport { game: entry(app, game), added: Some(added) })
}

/// Makes a whole folder a part again before it is deleted, on disk and in
/// the note, so one deleted only half is never added to the library later.
fn on_its_way_out(note: &Path, folder: &Path) -> PathBuf {
    let part = archive::as_part(folder);
    if part != folder {
        crate::leftovers::add(note, &part);
    }
    crate::leftovers::forget(note, folder);
    part
}

/// It is noted, so the next start adds it (`add_unpacked`).
const NOT_ADDED: &str = "The game is unpacked, but Omoio couldn't save it in your game list. Restart Omoio and it is added, without unpacking it again.";

const ARCHIVES_INSIDE: &str =
    "This archive holds other archives, not a game. Unpack it with another program, then import the game inside.";

const FILES_IN_USE: &str = "Another program, most likely a virus scanner, kept using the files Omoio unpacked, so the import couldn't finish. Import the game again when it is done.";

/// Unpacks one archive into a folder of its own in the games folder, once
/// nothing says it can't be imported, and gives that folder, or the one it
/// was unpacked into before, and whether it was unpacked now.
fn unpack_archive(
    app: &AppHandle,
    source: &Path,
    games_folder: &Path,
    cancel: &std::sync::Arc<AtomicBool>,
) -> Result<(PathBuf, bool), String> {
    // A .zipx starts as a zip does, but holds methods Omoio's zip reader may
    // not know, and a .rar given a .zip's name is still a .rar
    // (core/picked.rs).
    let name = source.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default();
    let head = crate::backends::first_bytes(source, crate::core::picked::HEAD).unwrap_or_default();
    if crate::core::picked::other_archive(&name, &head) {
        return Err(crate::backends::OTHER_ARCHIVE.to_string());
    }
    let kind = archive::detect_kind(source).ok_or("That file isn't a .7z or .zip archive.")?;
    let there = |title_id: &str| -> Result<(), String> {
        let library = Library::load(&library_path(app)?);
        if library.games().iter().any(|had| had.title_id == title_id && had.path.exists()) {
            return Err("That game is already in your library.".to_string());
        }
        Ok(())
    };

    // A package says which game it is, and whether it can be taken, before
    // it is unpacked.
    if kind == archive::Kind::Package {
        there(&crate::backends::azahar::in_package(source)?.title_id)?;
    }

    // Answered from the names inside, before anything is unpacked: a dump
    // that needs a key is refused in seconds rather than after the wait.
    let names = archive::names(source, kind).map_err(unreadable_archive)?;
    if let Some(why) = crate::backends::refuses(app, &names) {
        return Err(why);
    }

    // Unpacking the same archive again would leave a second copy of the
    // whole game behind the replaced library entry.
    let read = |name: &str| archive::read_small(source, kind, name);
    if let Some(game) = crate::backends::identify_packed(&names, &read) {
        there(&game.title_id)?;
    }
    if let Some(why) = crate::import::packed_problem(&names, &read) {
        return Err(why.to_string());
    }
    // The same for a 3DS game, which says it in the start of its one large
    // file.
    if let Some(id) = crate::backends::packed_start(&names, &|name, count| archive::read_start(source, kind, name, count))? {
        there(&id)?;
    }

    let name = source
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .ok_or("That file has no name.")?;
    let needed = archive::unpacked_size(source, kind).map_err(unreadable_archive)?;
    // One event per percent rather than per chunk: 3900 files would
    // otherwise flood the interface with redundant redraws.
    let step = (needed / 100).max(1);
    let mut last_sent = 0u64;
    let before = archive::unpacked_before(source, kind, games_folder, &name, cancel, &mut |done| {
        // It starts over for each folder looked through.
        if done.abs_diff(last_sent) >= step {
            last_sent = done;
            emit_import_progress(app, "checking", done, needed);
        }
    })
    .map_err(|archive::Cancelled| "cancelled".to_string())?;
    if let Some(before) = before.filter(|before| crate::backends::identify(before).is_ok()) {
        return Ok((before, false));
    }

    // For an archive inside another, the outer one's files are on the drive
    // already, so what is free is what is left for the game.
    if let Some(free) = crate::core::files::free_space(games_folder).filter(|free| *free < needed) {
        return Err(no_room(needed, free));
    }

    last_sent = 0;
    let outcome = archive::unpack(source, kind, games_folder, &name, &unpacking_note(app)?, cancel, &mut |done| {
        if done - last_sent >= step || done >= needed {
            last_sent = done;
            // Whole, it may still wait for a virus scanner to get its name.
            let stage = if done >= needed { "identifying" } else { "unpacking" };
            emit_import_progress(app, stage, done, needed);
        }
    });
    match outcome {
        Ok(Ok(dest)) => {
            emit_import_progress(app, "identifying", needed, needed);
            Ok((dest, true))
        }
        Ok(Err(archive::Cancelled)) => Err("cancelled".to_string()),
        Err(archive::Failure::Archive(why)) => Err(unreadable_archive(why)),
        Err(archive::Failure::Drive(why)) => Err(not_written(&why, crate::core::files::free_space(games_folder))),
        Err(archive::Failure::InUse(why)) => {
            crate::omoio_log::line(&format!("Import: couldn't name the unpacked folder: {why}"));
            Err(FILES_IN_USE.to_string())
        }
    }
}

/// What an archive that doesn't fit is told. What it needs is rounded up and
/// what is free down, so the two never look the same.
fn no_room(needed: u64, free: u64) -> String {
    format!(
        "This game needs {} unpacked, and the drive your games folder is on has {} free. Free some room, or choose another folder in Settings.",
        size_text(needed, true),
        size_text(free, false)
    )
}

pub(crate) fn size_text(bytes: u64, up: bool) -> String {
    let (unit, name) = if bytes < 1 << 30 { (1u64 << 20, "MB") } else { (1 << 30, "GB") };
    let tenths = u128::from(bytes) * 10;
    let unit = u128::from(unit);
    let tenths = if up { tenths.div_ceil(unit) } else { tenths / unit };
    match tenths % 10 {
        0 => format!("{} {name}", tenths / 10),
        rest => format!("{}.{rest} {name}", tenths / 10),
    }
}

const NO_GAMES_FOLDER: &str =
    "Your games folder isn't there. Reconnect the drive it's on, or choose another folder in Settings.";

/// What a game that couldn't be written to the games folder is told, so a
/// good archive is never blamed for the drive.
fn not_written(why: &std::io::Error, free: Option<u64>) -> String {
    use std::io::ErrorKind;
    crate::omoio_log::line(&format!("Import: couldn't write to the games folder: {why}"));
    // A drive in the FAT32 format holds no file of 4 GB or more, however
    // much room is left.
    const ROOM: u64 = 1 << 30;
    let too_large = why.kind() == ErrorKind::FileTooLarge
        || (why.kind() == ErrorKind::StorageFull && free.is_some_and(|free| free > ROOM));
    if too_large {
        "A file in this game is too large for the drive your games folder is on. Choose a folder on another drive in Settings."
            .to_string()
    } else if why.kind() == ErrorKind::StorageFull {
        "The drive your games folder is on is full. Free some room, or choose another folder in Settings.".to_string()
    } else if free.is_none() {
        NO_GAMES_FOLDER.to_string()
    } else {
        "Couldn't write to your games folder. Check that the drive is connected and that the folder can be changed, or choose another folder in Settings."
            .to_string()
    }
}

/// What an archive the zip or 7z reader couldn't read is told. The reader's
/// own words, which reached players up to 0.3.6, go to Omoio's log.
fn unreadable_archive(why: String) -> String {
    crate::omoio_log::line(&format!("Import: couldn't read an archive: {why}"));
    "Couldn't read this archive. It may be damaged, not fully downloaded or locked with a password. Unpack it with another program, then import the game's folder."
        .to_string()
}

/// What `identify` said of an archive's unpacked folder, said of the archive
/// the player picked: the folder was Omoio's own, and is gone by now.
pub(crate) fn for_an_archive(said: &str) -> String {
    if said == crate::backends::SEVERAL_GAMES {
        return "This archive holds more than one game, or a game with its update or add-ons. Unpack it, then \
                import the game by itself first and the folder with its update or add-ons after it. For several \
                games, use Scan a folder for games."
            .to_string();
    }
    if said == crate::import::Error::EncryptedImage.to_string() {
        return "This archive holds an encrypted disc image without its key file. Unpack it, keep the key file \
                that came with the dump beside the image, named like it and ending .dkey, and import the image."
            .to_string();
    }
    match said.strip_prefix("This folder holds") {
        Some(rest) => format!("This archive holds{rest}"),
        None => said.to_string(),
    }
}

pub(crate) fn emit_import_progress(app: &AppHandle, stage: &str, bytes: u64, total: u64) {
    let _ = app.emit(
        "import-progress",
        Progress {
            stage: stage.to_string(),
            bytes,
            total,
        },
    );
}

/// The game's own picture, kept under our own folder. A game imported before
/// its picture could be read gets it here, on a later load of the library.
fn cached_cover(app: &AppHandle, game: &Game) -> Option<String> {
    let covers = omoio_data_dir(app).ok()?.join("covers");
    let backend = crate::backends::for_console(game.console)?;
    let kept = crate::covers::keep_own(&covers, &game.title_id, || backend.icon(app, game))?;
    Some(kept.to_string_lossy().into_owned())
}

/// The picture for a game: RAWG's cover when the user has switched that on
/// and one was found, otherwise the dump's own picture.
fn cover_for(app: &AppHandle, settings: &Settings, game: &Game) -> (Option<String>, Option<&'static str>) {
    if settings.covers {
        if let Ok(dir) = omoio_data_dir(app) {
            if let Some(path) = crate::covers::cached(&dir.join("covers"), &game.title_id) {
                return (Some(path.to_string_lossy().into_owned()), Some("rawg"));
            }
        }
    }
    let own = cached_cover(app, game);
    let source = own.as_ref().map(|_| "dump");
    (own, source)
}

fn entry(app: &AppHandle, game: Game) -> GameEntry {
    let played = played_totals(app).get(&game.title_id).copied().unwrap_or_default();
    entry_with(app, &crate::own_portal::kept(app), game, played)
}

/// Adds what was played in an earlier Omoio, before a game can add to the
/// totals here.
pub fn count_missed_sessions(app: &AppHandle) {
    if let Err(why) = omoio_data_dir(app).and_then(|dir| crate::core::playtime::catch_up(&dir)) {
        crate::omoio_log::line(&format!("couldn't add earlier sessions to the play time: {why}"));
    }
}

fn played_totals(app: &AppHandle) -> crate::core::playtime::Totals {
    omoio_data_dir(app).and_then(|dir| crate::core::playtime::read(&dir)).unwrap_or_default()
}

fn entry_with(app: &AppHandle, settings: &Settings, game: Game, played: crate::core::playtime::Played) -> GameEntry {
    let (cover, cover_source) = cover_for(app, settings, &game);
    let backend = crate::backends::for_console(game.console);
    let mut features = backend.map(|backend| backend.features()).unwrap_or_default();
    features.saves &= backend.is_some_and(|backend| backend.knows_saves_of(&game));
    features.actions = game.is_set_up() && backend.is_some_and(|backend| backend.game_actions(app, &game).is_some());
    // Read now, each time the list is asked for, so the page follows an
    // update put in through the emulator's own window too.
    let running_version = match backend {
        Some(backend) => backend.running_version(app, &game),
        None => game.running_version().map(str::to_string),
    };
    let own_portal = has_own_portal(settings, &game);
    let not_on_linux = crate::core::toys::not_on_linux(game.console, &game.title_id, &game.title);
    let portal_menu = !own_portal
        && not_on_linux.is_none()
        && crate::core::figures::offers_portal_menu(features, game.console, &game.title);
    // Asked once: a drive that is slow to answer is slow every time.
    let there = game.is_set_up() && game.path.exists();
    let missing = game.is_set_up() && !there;
    GameEntry {
        running_version,
        played_seconds: played.seconds,
        last_played: played.last,
        set_up: game.is_set_up(),
        // A folder for most games, a single file for a Wii U disc image.
        available: there,
        looked_in: missing.then(|| crate::core::types::where_it_was(&game.path)),
        drive_away: missing && crate::core::types::drive_is_away(&game.path),
        cover,
        cover_source,
        features,
        portal_menu,
        portal_note: if own_portal {
            Some(crate::own_portal::page_note(game.console, &game.title))
        } else if let Some(note) = not_on_linux.filter(|_| crate::core::figures::is_skylanders(&game.title)) {
            Some(note.to_string())
        } else {
            crate::core::figures::portal_menu_note(game.console, &game.title)
        },
        figures_note: crate::core::figures::made_figures_note(game.console, &game.title),
        toy: crate::core::toys::toy_of(game.console, &game.title_id, &game.title),
        toy_menu: !own_portal
            && not_on_linux.is_none()
            && crate::core::toys::offers_menu(features, game.console, &game.title_id, &game.title),
        toy_note: match not_on_linux.filter(|_| !crate::core::figures::is_skylanders(&game.title)) {
            Some(note) => Some(note.to_string()),
            None => crate::core::toys::page_note(game.console, &game.title_id, &game.title),
        },
        figure_pictures: crate::figure_pictures::offered(features, game.console, &game.title_id, &game.title),
        tested: crate::core::tested::played(game.console, &game.title),
        advice: crate::core::which_version::of_owned(game.console, &game.title_id, &game.title, own_portal),
        friend: crate::core::coop::shown::with_friend(game.console, &game.title, portal_menu),
        game,
    }
}

fn has_own_portal(settings: &Settings, game: &Game) -> bool {
    crate::core::figures::is_skylanders(&game.title) && crate::own_portal::picks(settings, &game.title_id)
}

/// Whether Omoio's own portal menu works in this game.
pub(crate) fn has_portal_menu(app: &AppHandle, backend: &dyn crate::backends::EmulatorBackend, game: &Game) -> bool {
    !crate::own_portal::in_use(app, backend.features(), game)
        && crate::core::toys::not_on_linux(game.console, &game.title_id, &game.title).is_none()
        && crate::core::figures::offers_portal_menu(backend.features(), game.console, &game.title)
}

/// Notes down a game the user says they own, without files behind it yet.
///
/// Nothing is downloaded and nothing is looked for. It is a placeholder that
/// says what to do next, which is to import the game's own files.
#[tauri::command]
pub fn add_to_library(
    app: AppHandle,
    console: crate::core::console::Console,
    title_id: String,
    title: String,
) -> Result<(), String> {
    if !crate::core::library::is_plain_id(&title_id) {
        return Err("Couldn't add that game.".to_string());
    }
    Library::edit(&library_path(&app)?, |library| {
        if library.games().iter().any(|g| g.title_id == title_id) {
            return Err("That game is already in your library.".into());
        }
        library.upsert(Game::not_set_up(console, title_id, title));
        Ok(())
    })
}

/// Which version of each toy game to play, for set-up.
#[tauri::command]
pub fn toy_versions() -> Vec<crate::core::which_version::Suggestion> {
    crate::core::which_version::suggestions()
}

#[derive(serde::Serialize)]
pub struct CatalogueConsole {
    pub console: crate::core::console::Console,
    pub name: &'static str,
}

#[derive(serde::Serialize)]
pub struct CatalogueSource {
    pub label: &'static str,
    pub url: &'static str,
}

#[derive(serde::Serialize)]
pub struct CatalogueView {
    /// False until at least one console's list has been downloaded.
    pub have_list: bool,
    /// Every console Omoio runs, to choose between.
    pub consoles: Vec<CatalogueConsole>,
    /// Consoles whose list has not been downloaded yet.
    pub missing: Vec<crate::core::console::Console>,
    pub total: usize,
    pub shown: Vec<crate::core::catalogue::Listing>,
    /// Who published the lists on screen, for the credit under them.
    pub sources: Vec<CatalogueSource>,
}

/// Every console's list, put together and narrowed by the filter.
#[tauri::command]
pub async fn catalogue(app: AppHandle, filter: crate::core::catalogue::Filter) -> Result<CatalogueView, String> {
    off_the_window(move || narrowed(&app, &filter)).await?
}

fn narrowed(app: &AppHandle, filter: &crate::core::catalogue::Filter) -> Result<CatalogueView, String> {
    use crate::core::catalogue::{fold, group, pick};

    let mut entries = Vec::new();
    let mut consoles = Vec::new();
    let mut missing = Vec::new();
    let mut sources = Vec::new();
    // An emulator with no list Omoio may use is left out altogether.
    for backend in crate::backends::all() {
        let Some((label, url)) = backend.catalogue_source() else {
            continue;
        };
        consoles.push(CatalogueConsole {
            console: backend.console(),
            name: backend.console().short(),
        });
        match backend.catalogue(app) {
            Some(found) => {
                entries.extend(found);
                sources.push(CatalogueSource { label, url });
            }
            None => missing.push(backend.console()),
        }
    }

    let (total, mut shown) = pick(group(entries), filter);

    // A game counts as owned through any of its releases, or by its name
    // where the list carries no ids.
    let library = Library::load(&library_path(app)?);
    for listing in &mut shown {
        listing.features = crate::backends::for_console(listing.console)
            .map(|backend| backend.features())
            .unwrap_or_default();
        let name = fold(&listing.name);
        listing.owned = library.games().iter().any(|game| {
            game.console == listing.console
                && (listing.releases.iter().any(|r| r.title_id == game.title_id)
                    || fold(&game.title) == name)
        });
    }

    Ok(CatalogueView {
        have_list: !sources.is_empty(),
        consoles,
        missing,
        total,
        shown,
        sources,
    })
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

#[tauri::command]
pub async fn list_games(app: AppHandle) -> Result<Vec<GameEntry>, String> {
    off_the_window(move || {
        let library = Library::load(&library_path(&app)?);
        // Read once: each file is parsed whole each time, which adds up over
        // a big library.
        let totals = played_totals(&app);
        let settings = crate::own_portal::kept(&app);
        let played = |game: &Game| totals.get(&game.title_id).copied().unwrap_or_default();
        Ok(library.games().iter().map(|game| entry_with(&app, &settings, game.clone(), played(game))).collect())
    })
    .await?
}

/// Said once over the library when loading it had to keep a copy of the file
/// or take one back, so a list that came back short is never a mystery.
#[tauri::command]
pub fn library_notice() -> Option<String> {
    let list = Library::take_notice().map(|kept| match kept {
        Kept::Restored => "Your game list was missing, so Omoio brought it back from the copy it kept.",
        Kept::Partly => "Omoio couldn't read part of your game list, so it kept a copy and loaded what it could.",
        Kept::Whole => "Omoio couldn't read your game list, so it kept a copy and started a new one.",
        Kept::Unopened => "Omoio couldn't open your game list, so none of it shows for now. It's left as it was. Restart Omoio to see your games.",
    });
    let settings = Settings::take_notice().then_some(
        "Part of Omoio's settings couldn't be read. It kept a copy of them, and what it couldn't read is back to how it was at first. \
         Look through Settings.",
    );
    let played = crate::session::take_unkept_play().then_some(
        "Omoio couldn't save how long you just played. Check that the drive with Omoio's data has room. Omoio's log says what went wrong.",
    );
    let said: Vec<&str> = [list, settings, played].into_iter().flatten().collect();
    for words in &said {
        crate::omoio_log::line(&format!("said: {words}"));
    }
    (!said.is_empty()).then(|| said.join(" "))
}

/// Every console's compatibility list, from the copies Omoio keeps. A list
/// never downloaded is empty, so nothing here waits on the network.
pub(crate) fn compat_lists(app: &AppHandle) -> Vec<List> {
    crate::backends::all()
        .iter()
        .filter(|backend| backend.catalogue_source().is_some())
        .map(|backend| List::new(backend.console(), backend.name(), backend.catalogue(app).unwrap_or_default()))
        .collect()
}

/// What to say about a game that is in or about to go in: about the game, and
/// about this copy of it.
fn warning_for(game: &Game, lists: &[List]) -> Option<Warning> {
    let about = Imported::of(game);
    let files = crate::backends::for_console(game.console).and_then(|backend| backend.missing_file(game));
    import_warning::with_files(import_warning::warning(&about, lists), &about, files)
}

#[derive(serde::Serialize)]
pub struct ImportCheck {
    /// False when the game couldn't be told before importing it, as with an
    /// archive whose game files sit deep inside, so the check waits until it
    /// has been unpacked.
    pub checked: bool,
    pub warning: Option<Warning>,
}

/// What to warn about before a game is imported: whether its emulator rates
/// it below playing well, whether another console has a version that plays
/// well, and whether part of this copy is missing, which for an archive only
/// `game_warning` can say, once it is out. Answered before the long
/// part of an import, unpacking an archive, starts.
#[tauri::command]
pub async fn import_check(app: AppHandle, path: String, state: State<'_, InstallState>) -> Result<ImportCheck, String> {
    let cancel = state.cancel_import.clone();
    let checking = tauri::async_runtime::spawn_blocking(move || {
        let path = PathBuf::from(&path);
        let warning = match archive::detect_kind(&path) {
            Some(kind) => {
                let names = archive::names(&path, kind).unwrap_or_default();
                // Refused anyway, so there is nothing to warn about.
                if crate::backends::refuses(&app, &names).is_some() {
                    return ImportCheck { checked: true, warning: None };
                }
                match crate::backends::identify_packed(&names, &|name| archive::read_small(&path, kind, name)) {
                    Some(game) => import_warning::warning(&game, &compat_lists(&app)),
                    None => return ImportCheck { checked: false, warning: None },
                }
            }
            None => {
                let refused = crate::backends::refuses(&app, &crate::backends::names_in(&path)).is_some();
                match crate::backends::identify(&path) {
                    Ok(game) if !refused => warning_for(&game, &compat_lists(&app)),
                    // The import itself says what is wrong.
                    _ => return ImportCheck { checked: true, warning: None },
                }
            }
        };
        ImportCheck { checked: true, warning }
    });
    match crate::net::or_cancelled(&cancel, checking).await {
        Some(checked) => checked.map_err(|e| e.to_string()),
        // The import that follows says it was stopped.
        None => Ok(ImportCheck { checked: true, warning: None }),
    }
}

/// The console a refused file or folder is for (`backends::console_of`).
#[tauri::command(async)]
pub fn import_console(app: AppHandle, path: PathBuf) -> Option<Console> {
    crate::backends::console_of(&app, &path)
}

/// The same warning for a game already in the library, for an archive that
/// could only be told once it was unpacked, and for several imported at once.
#[tauri::command]
pub async fn game_warning(app: AppHandle, title_id: String) -> Result<Option<Warning>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let library = Library::load(&library_path(&app)?);
        Ok(library
            .games()
            .iter()
            .find(|game| game.title_id == title_id)
            .and_then(|game| warning_for(game, &compat_lists(&app))))
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn import_game(app: AppHandle, path: String, state: State<'_, InstallState>) -> Result<GameImport, String> {
    let picked = PathBuf::from(&path);
    let extra = tauri::async_runtime::spawn_blocking(move || crate::backends::extra(&picked)).await.map_err(|e| e.to_string())?;
    if let Some(extra) = extra {
        let _importing = state.begin_importing()?;
        let cancel = state.cancel_import.clone();
        return tauri::async_runtime::spawn_blocking(move || add_extra(&app, extra, false, &cancel))
            .await
            .map_err(|e| e.to_string())?;
    }
    // Measuring a dump means walking every file in it, so this stays off the
    // UI thread, and a Cancel doesn't wait for it: it only reads, so it is
    // left to finish with nobody listening.
    let handle = app.clone();
    let reading = tauri::async_runtime::spawn_blocking(move || {
        match crate::backends::refuses(&handle, &crate::backends::names_in(Path::new(&path))) {
            Some(why) => Err(why),
            None => crate::backends::identify(Path::new(&path)),
        }
    });
    let mut game = crate::net::or_cancelled(&state.cancel_import, reading)
        .await
        .ok_or("cancelled")?
        .map_err(|e| e.to_string())??;
    tauri::async_runtime::spawn_blocking(move || {
        Library::edit(&library_path(&app)?, |library| {
            crate::backends::keep_known_id(&mut game, library.games());
            library.upsert(game.clone());
            drop_notes(&app, library, std::slice::from_ref(&game));
            Ok(())
        })?;
        crate::own_folders::mark(&app);
        Ok(GameImport { game: entry(&app, game), added: None })
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Points Omoio at a game that moved, so it plays from its new place with
/// everything Omoio kept for it, rather than being imported again. Only the
/// same game is taken: another title id would be another game.
#[tauri::command]
pub async fn find_game(app: AppHandle, title_id: String, path: String) -> Result<GameEntry, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let found = crate::backends::identify(Path::new(&path))?;
        let game = Library::edit(&library_path(&app)?, |library| {
            let game = found_again(library.games(), &title_id, found)
                .ok_or("That's another game. Pick this game's folder or file.")?;
            library.upsert(game.clone());
            Ok(game)
        })?;
        crate::own_folders::mark(&app);
        Ok(entry(&app, game))
    })
    .await
    .map_err(|e| e.to_string())?
}

/// The library's game `title_id` in the place it was `found`, under the id it
/// has, since everything Omoio keeps for it is filed by that. `None` when what
/// was found is another game.
fn found_again(library: &[Game], title_id: &str, mut found: Game) -> Option<Game> {
    crate::backends::keep_known_id(&mut found, library);
    let had = library.iter().find(|game| game.title_id == title_id)?;
    let another = library.iter().any(|game| game.title_id == found.title_id && game.title_id != title_id);
    let same = crate::backends::for_console(had.console).is_some_and(|backend| backend.is_same_game(had, &found));
    if another || had.console != found.console || !same {
        return None;
    }
    let title = if had.title_id == found.title_id { found.title } else { had.title.clone() };
    Some(Game { title_id: had.title_id.clone(), title, update_version: had.update_version.clone(), ..found })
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

/// Held while a game is started and while saves are moved. Two starts at once
/// would each start a game, and only one would be known to stop, and a game
/// started while its saves are put back would read half of them.
static STARTING_OR_MOVING_SAVES: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// No game starts until this is dropped.
pub(crate) fn nothing_starts() -> std::sync::MutexGuard<'static, ()> {
    STARTING_OR_MOVING_SAVES.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// Off the window's thread: saves can be large, and moving one waits for a
/// program that has it open.
pub(crate) async fn move_saves<T: Send + 'static>(
    app: AppHandle,
    work: impl FnOnce() -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let _turn = STARTING_OR_MOVING_SAVES.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let state = app.state::<InstallState>();
        let _moving = Marked::begin(&state.moving_saves);
        crate::saves::finish(&app)?;
        work()
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Takes the copies games that ended are owed, in the same turn as anything
/// else that moves saves. Asked from auto_saves.rs's own thread.
pub fn take_owed_saves(app: &AppHandle) {
    let _turn = STARTING_OR_MOVING_SAVES.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    // Taken as the next game started, most likely.
    if !crate::auto_saves::owed() {
        return;
    }
    let state = app.state::<InstallState>();
    let _moving = Marked::begin(&state.moving_saves);
    // A backup half put back is not a save to copy.
    if crate::saves::finish(app).is_ok() {
        crate::auto_saves::take_owed(app, true);
    }
}

/// Finishes a backup's way back that Omoio ended in the middle of, on a
/// thread of its own, since what it replaces can be large.
pub fn finish_moving_saves(app: &AppHandle) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        // Why not is in Omoio's log, and it is tried again before a game
        // starts.
        let saves = app.clone();
        let _ = move_saves(app.clone(), move || {
            crate::saves::tidy(&saves);
            Ok(())
        })
        .await;
        crate::auto_saves::take_missed(&app);
    });
}

/// Waits until no saves are being moved, for closing Omoio. Bringing many
/// over stops after the game it is on.
pub fn wait_for_saves(app: &AppHandle) {
    app.state::<InstallState>().cancel_import.store(true, Ordering::Relaxed);
    while app.state::<InstallState>().is_moving_saves() {
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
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
    crate::place_line::watch(app.clone(), pid);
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
        #[cfg(not(windows))]
        crate::linux::appimage::can_show()?;
        crate::omoio_log::line(&crate::report::start_line(self.app, self.backend, self.game));
        crate::auto_saves::write_down(self.app, self.backend, self.game, "as it starts");
        self.backend.launch(self.app, self.game)
    }

    fn undo(&mut self) {
        crate::coop::put_away(self.app);
    }
}

/// The settings Omoio offers per game, what this game is currently set to, and
/// the reason for any Omoio sets itself.
#[tauri::command]
pub async fn game_settings(app: AppHandle, title_id: String) -> Result<crate::core::game_settings::GameSettings, String> {
    off_the_window(move || {
        let (backend, game) = game_and_emulator(&app, &title_id)?;
        let mut settings = backend.game_settings(&app, &game)?;
        let picture = hardware::screen(&app).and_then(|screen| backend.picture(&app, &game, &screen));
        settings.picture = picture.filter(|picture| picture.choices.len() > 1);
        if let Some(smooth) = &mut settings.smooth {
            smooth.screen = hardware::refresh_rate(&app);
        }
        crate::own_portal::add(&app, backend.features(), &game, &mut settings);
        Ok(settings)
    })
    .await?
}

/// Saves only what was chosen. Clearing everything puts the game back on its
/// emulator's own settings.
#[tauri::command(async)]
pub fn set_game_settings(
    app: AppHandle,
    title_id: String,
    mut chosen: crate::core::game_settings::Chosen,
) -> Result<(), String> {
    let (backend, game) = game_and_emulator(&app, &title_id)?;
    let portal = crate::own_portal::take(&mut chosen);
    backend.set_game_settings(&app, &game, &chosen)?;
    crate::slow::changed_elsewhere(&app, backend, &game);
    crate::own_portal::keep(&app, &title_id, portal)
}

/// Draws a game at one of the sizes offered, where that isn't one of its
/// settings.
#[tauri::command(async)]
pub fn set_picture(app: AppHandle, title_id: String, value: String) -> Result<(), String> {
    let (backend, game) = game_and_emulator(&app, &title_id)?;
    backend.set_picture(&app, &game, &value)?;
    crate::slow::changed_elsewhere(&app, backend, &game);
    Ok(())
}

/// Runs a game at one of the rates offered, or at its own.
#[tauri::command(async)]
pub fn set_smooth(app: AppHandle, title_id: String, rate: Option<u32>) -> Result<(), String> {
    let (backend, game) = game_and_emulator(&app, &title_id)?;
    backend.set_smooth(&app, &game, rate)?;
    crate::slow::changed_elsewhere(&app, backend, &game);
    Ok(())
}

/// How many texture files of the player's own a game has.
#[tauri::command]
pub async fn own_textures(app: AppHandle, title_id: String) -> Result<usize, String> {
    off_the_window(move || {
        let (backend, game) = game_and_emulator(&app, &title_id)?;
        Ok(backend.own_textures(&app, &game).map_or(0, |(_, count)| count))
    })
    .await?
}

/// Opens the folder they go in, made first if it isn't there yet.
#[tauri::command]
pub async fn open_own_textures(app: AppHandle, title_id: String) -> Result<(), String> {
    off_the_window(move || {
        let (backend, game) = game_and_emulator(&app, &title_id)?;
        let (folder, _) = backend.own_textures(&app, &game).ok_or("This game takes no textures of your own.")?;
        std::fs::create_dir_all(&folder).map_err(|_| "Couldn't make the folder for your textures.")?;
        rpcs3::open_in_explorer(&folder)
    })
    .await?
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

/// Where Omoio keeps things, so the Settings screen can point at them and open
/// them. Every one of these is somewhere a person might need to go digging
/// when something has gone wrong.
#[derive(serde::Serialize)]
pub struct Places {
    data: String,
    library: String,
    settings: String,
    logs: String,
    covers: String,
    figures: String,
    rpcs3: String,
    games_folder: Option<String>,
}

#[tauri::command]
pub fn get_places(app: AppHandle) -> Result<Places, String> {
    let data = omoio_data_dir(&app)?;
    let text = |p: PathBuf| p.to_string_lossy().into_owned();
    Ok(Places {
        library: text(data.join("library.json")),
        settings: text(data.join("settings.json")),
        logs: text(data.join("logs")),
        covers: text(data.join("covers")),
        figures: text(crate::portal_menu::folder(&app)?),
        rpcs3: text(rpcs3::install_dir(&app)?),
        games_folder: Settings::load(&settings_path(&app)?)
            .games_folder
            .map(|p| p.to_string_lossy().into_owned()),
        data: text(data),
    })
}

/// Opens a folder in Explorer. Creates it first if it isn't there yet, so the
/// button never just does nothing.
#[tauri::command]
pub async fn reveal_folder(path: String) -> Result<(), String> {
    off_the_window(move || {
        let path = PathBuf::from(path);
        let folder = if path.is_dir() {
            path
        } else {
            path.parent().map(Path::to_path_buf).ok_or("No such folder.")?
        };
        std::fs::create_dir_all(&folder).map_err(|e| e.to_string())?;
        rpcs3::open_in_explorer(&folder)
    })
    .await?
}

/// Empties the library list. The games themselves are the user's and are never
/// touched; this only forgets them.
#[tauri::command]
pub fn forget_all_games(app: AppHandle) -> Result<(), String> {
    Library::edit(&library_path(&app)?, |library| {
        library.forget_all();
        Ok(())
    })
}

#[tauri::command]
pub fn clear_session_logs(app: AppHandle) -> Result<(), String> {
    let data = omoio_data_dir(&app)?;
    // Play time starts from these sessions, so it is kept before they go.
    crate::core::playtime::read(&data)
        .map_err(|_| "Couldn't keep your play time, so the logs are still there. Try again in a moment.")?;
    crate::session::forget_kept(&data.join("logs"))
}

fn sessions_index(app: &AppHandle) -> Result<PathBuf, String> {
    Ok(omoio_data_dir(app)?.join("logs").join("sessions.json"))
}

/// Every session we kept, newest first. Optionally just one game's.
#[tauri::command]
pub fn list_sessions(app: AppHandle, title_id: Option<String>) -> Result<Vec<PlaySession>, String> {
    let text = std::fs::read_to_string(sessions_index(&app)?).unwrap_or_default();
    let all: Vec<PlaySession> = serde_json::from_str(&text).unwrap_or_default();
    Ok(match title_id {
        Some(id) => all.into_iter().filter(|s| s.title_id == id).collect(),
        None => all,
    })
}

/// Omoio's own log (omoio_log.rs), for the Logs page to copy.
#[tauri::command(async)]
pub fn read_omoio_log(app: AppHandle) -> Result<String, String> {
    crate::omoio_log::read()
        .map(|log| crate::report::without_whose(&app, &log))
        .ok_or_else(|| "Omoio hasn't written anything in its log yet.".to_string())
}

/// Writes one file to send when asking for help, about a session or about
/// Omoio alone (report.rs).
#[tauri::command]
pub async fn save_report(app: AppHandle, log_file: Option<String>, to: String) -> Result<(), String> {
    let session = match log_file {
        Some(log_file) => Some(
            list_sessions(app.clone(), None)?
                .into_iter()
                .find(|session| session.log_file == log_file)
                .ok_or("That session isn't in the list any more.")?,
        ),
        None => None,
    };
    let title_id = session.as_ref().map(|session| session.title_id.as_str());
    crate::report::write(&app, title_id, session.as_ref(), Path::new(&to))
}

/// Puts a report about one game on the desktop, with the log of the last time
/// it was played, and shows the file. Gives back the file's name.
#[tauri::command]
pub async fn report_game(app: AppHandle, title_id: String) -> Result<String, String> {
    off_the_window(move || {
        let (_, game) = game_and_emulator(&app, &title_id)?;
        let last = list_sessions(app.clone(), Some(title_id.clone()))?.into_iter().next();
        let name = format!("Omoio report, {}.txt", crate::start_game::file_name(&game.title));
        let to = app.path().desktop_dir().map_err(|e| e.to_string())?.join(&name);
        crate::report::write(&app, Some(&title_id), last.as_ref(), &to)
            .map_err(|_| "Couldn't put the report on the desktop. Save it under Logs in Settings.".to_string())?;
        rpcs3::show_in_explorer(&to);
        Ok(name)
    })
    .await?
}

/// The kept log of one session, for when the errors alone are not enough.
/// Only a log in the list of sessions is read, never any other file.
#[tauri::command]
pub async fn read_session_log(app: AppHandle, path: String) -> Result<String, String> {
    off_the_window(move || {
        let logs = omoio_data_dir(&app)?.join("logs");
        list_sessions(app, None)?
            .iter()
            .find(|session| session.log_file == path)
            .and_then(|session| kept_log(&logs, Path::new(&session.log_file)))
            // One kept before logs had a limit can be any size.
            .and_then(|log| crate::core::files::read_ends(&log, crate::core::files::LOG_END).ok())
            .map(|log| crate::report::without_addresses(&log))
            .ok_or_else(|| "That log isn't there any more.".to_string())
    })
    .await?
}

/// `path` with every link in it followed, when that is a file in the `logs`
/// folder. It is looked at as written first: following a path on another PC
/// would already have Windows sign in there.
fn kept_log(logs: &Path, path: &Path) -> Option<PathBuf> {
    if !path.starts_with(logs) {
        return None;
    }
    let file = path.canonicalize().ok()?;
    (file.starts_with(logs.canonicalize().ok()?) && file.is_file()).then_some(file)
}

/// A question about this session, ready to paste wherever it helps.
#[tauri::command]
pub fn session_prompt(app: AppHandle, log_file: String) -> Result<String, String> {
    let text = std::fs::read_to_string(sessions_index(&app)?).unwrap_or_default();
    let all: Vec<PlaySession> = serde_json::from_str(&text).unwrap_or_default();
    let session = all
        .iter()
        .find(|s| s.log_file == log_file)
        .ok_or_else(|| "That session isn't in the list any more.".to_string())?;

    // What is set for this game now, rather than what was set when it ran.
    // Anyone advising needs to know what has already been tried.
    let applied: Vec<(String, String)> = rpcs3::game_config::read(&app, &session.title_id)
        .into_iter()
        .map(|(key, value)| (key.split('\n').collect::<Vec<_>>().join(" / "), value))
        .collect();

    // Omoio sets this one for every game, to fit the screen and the card.
    let scale = rpcs3::game_config::in_use(&app, &session.title_id).remove(rpcs3::game_config::RESOLUTION);

    Ok(crate::report::without_addresses(&playlog::troubleshooting_prompt(session, &applied, scale.as_deref())))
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

#[tauri::command]
pub fn remove_game(app: AppHandle, title_id: String) -> Result<(), String> {
    // Only the entry goes; the user's files are theirs and stay where they are.
    Library::edit(&library_path(&app)?, |library| {
        library.remove(&title_id);
        Ok(())
    })
}

/// Looks once for the firmware the player downloads from Sony's page. Asked
/// again and again while a page waits for it, and never otherwise. The wait
/// is here since the browser's window covers Omoio's, and WebView2
/// can slow the timers of a page nobody sees down to one a minute.
#[tauri::command]
pub async fn look_for_firmware(app: AppHandle, begin: bool) -> Result<rpcs3::firmware_downloads::Found, String> {
    use rpcs3::firmware_downloads::{look, LOOK_EVERY};
    if !begin {
        tokio::time::sleep(LOOK_EVERY).await;
    }
    // The folder can be on a drive that takes a while to answer.
    tauri::async_runtime::spawn_blocking(move || look(&app, begin)).await.map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn install_firmware(app: AppHandle, path: String, state: State<'_, InstallState>) -> Result<String, String> {
    // RPCS3 unpacks it, and can't start without the runtime.
    if !crate::vc_runtime::present() {
        // Its progress and its Stop are those of an RPCS3 install.
        let _installing = state
            .begin_install(&rpcs3::Rpcs3)
            .map_err(|_| "RPCS3 is being installed. Add the firmware when that is done.")?;
        state.cancel.store(false, Ordering::Relaxed);
        rpcs3::emit(&app, "runtime", 0, 0);
        crate::vc_runtime::ensure(&state.cancel, |done, total| rpcs3::emit(&app, "runtime", done, total)).await?;
        rpcs3::emit(&app, "extracting", 0, 0);
    }
    // Unpacking firmware takes long enough to block the UI thread, so it runs
    // on the blocking pool.
    tauri::async_runtime::spawn_blocking(move || {
        app.state::<InstallState>().in_rpcs3(|| rpcs3::firmware::install(&app, std::path::Path::new(&path)))
    })
    .await
    .map_err(|e| e.to_string())?
}

/// What we can say about a game's compatibility, already turned into words.
/// The interface never sees a raw status string it would have to interpret.
#[derive(serde::Serialize)]
pub struct CompatView {
    pub known: bool,
    pub label: String,
    pub tone: String,
    pub explanation: String,
    pub checked: String,
    /// True when we have never downloaded the list, or the copy is old.
    pub stale: bool,
    pub have_list: bool,
}

#[tauri::command]
pub async fn game_compatibility(app: AppHandle, title_id: String) -> Result<CompatView, String> {
    off_the_window(move || compat_view(rpcs3::compat::look_up(&app, &title_id))).await
}

fn compat_view(rpcs3::compat::Found { entry, stale, have_list }: rpcs3::compat::Found) -> CompatView {
    match entry.as_ref().and_then(|e| {
        rpcs3::compat::describe(&e.status).map(|d| (e, d))
    }) {
        Some((entry, (label, tone, explanation))) => CompatView {
            known: true,
            label: label.into(),
            tone: tone.into(),
            explanation: explanation.into(),
            checked: entry.date.clone(),
            stale,
            have_list,
        },
        None => CompatView {
            known: false,
            label: if have_list { "No result".into() } else { "Not checked".into() },
            tone: "mute".into(),
            explanation: if have_list {
                "Nobody has reported on this game yet.".into()
            } else {
                "Get the compatibility list to see how well this game runs.".into()
            },
            checked: String::new(),
            stale,
            have_list,
        },
    }
}

/// Getting RPCS3's list means an export plus a page-at-a-time pass for the
/// names, around 22 seconds, and the Cemu wiki's and the Dolphin wiki's take
/// a few more, so it reports progress and can be stopped. `console` narrows
/// it to one list.
#[tauri::command]
pub async fn refresh_compatibility(
    app: AppHandle,
    state: State<'_, InstallState>,
    console: Option<crate::core::console::Console>,
) -> Result<usize, String> {
    state.cancel_compat.store(false, Ordering::Relaxed);
    let cancel = state.cancel_compat.clone();
    let mut count = 0;
    let mut failed = None;
    for backend in crate::backends::all() {
        if console.is_some_and(|wanted| wanted != backend.console()) || backend.catalogue_source().is_none() {
            continue;
        }
        match backend.refresh_catalogue(&app, &cancel).await {
            Ok(found) => count += found,
            Err(err) if err == "cancelled" => return Err(err),
            // One list failing is no reason to throw away the others.
            Err(err) => {
                failed.get_or_insert(err);
            }
        }
    }
    match failed {
        Some(err) if count == 0 => Err(err),
        _ => Ok(count),
    }
}

#[tauri::command]
pub fn cancel_compatibility(state: State<'_, InstallState>) {
    state.cancel_compat.store(true, Ordering::Relaxed);
}

/// What the community publishes for a game, from the emulator its console
/// uses. A game from the catalogue isn't in the library, so it names its
/// console.
#[tauri::command]
pub async fn community_packs(
    app: AppHandle,
    title_id: String,
    console: Option<Console>,
) -> Result<crate::core::community::Packs, String> {
    off_the_window(move || {
        let game = library_path(&app)
            .ok()
            .and_then(|file| Library::load(&file).games().iter().find(|g| g.title_id == title_id).cloned());
        let Some(backend) = game.as_ref().map(|g| g.console).or(console).and_then(crate::backends::for_console) else {
            return crate::core::community::Packs::default();
        };
        backend.community_packs(&app, &title_id, game.as_ref())
    })
    .await
}

#[tauri::command]
pub async fn set_community_pack(
    app: AppHandle,
    title_id: String,
    change: crate::core::community::PackChange,
) -> Result<(), String> {
    // One at a time: each reads the emulator's list, changes it and writes it
    // back, so two at once would lose one of them.
    static CHANGING: std::sync::Mutex<()> = std::sync::Mutex::new(());
    off_the_window(move || {
        let _turn = CHANGING.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let (backend, game) = game_and_emulator(&app, &title_id)?;
        backend.set_community_pack(&app, &game, &change)?;
        crate::slow::changed_elsewhere(&app, backend, &game);
        Ok(())
    })
    .await?
}

/// Downloads the newest packs for one console's emulator, with progress, and
/// can be stopped.
#[tauri::command]
pub async fn refresh_community(app: AppHandle, state: State<'_, InstallState>, console: Console) -> Result<usize, String> {
    let _downloading = Marked::begin(&state.downloading_packs)
        .ok_or("Omoio is already busy with community packs. Wait for it to finish.")?;
    state.cancel_community.store(false, Ordering::Relaxed);
    let cancel = state.cancel_community.clone();
    let backend = crate::backends::for_console(console).ok_or("There are no community packs for this console.")?;
    backend.refresh_community(&app, &cancel).await
}

/// The library's games one emulator runs.
fn games_of(app: &AppHandle, backend: &dyn crate::backends::EmulatorBackend) -> Result<Vec<Game>, String> {
    let library = Library::load(&library_path(app)?);
    Ok(library.games().iter().filter(|game| game.console == backend.console()).cloned().collect())
}

/// Whether what was dropped on the window is a community pack rather than a
/// game, and for which game.
#[tauri::command]
pub async fn dropped_pack(app: AppHandle, path: PathBuf) -> Result<Option<crate::core::community::DroppedPack>, String> {
    off_the_window(move || {
        for backend in crate::backends::all() {
            if let Some(pack) = backend.dropped_pack(&app, &path, &games_of(&app, *backend)?) {
                return Ok(Some(pack));
            }
        }
        Ok(None)
    })
    .await?
}

/// Adds a pack of the player's own to a game, or, without one, to whichever
/// game in the library it is for. Its progress and its Cancel are the
/// download's.
#[tauri::command]
pub async fn add_community_pack(
    app: AppHandle,
    state: State<'_, InstallState>,
    path: PathBuf,
    title_id: Option<String>,
) -> Result<crate::core::community::AddedPack, String> {
    let _adding = Marked::begin(&state.downloading_packs)
        .ok_or("Omoio is already busy with community packs. Wait for it to finish.")?;
    state.cancel_community.store(false, Ordering::Relaxed);
    let cancel = state.cancel_community.clone();
    off_the_window(move || {
        if let Some(title_id) = title_id {
            let (backend, game) = game_and_emulator(&app, &title_id)?;
            return backend.add_pack(&app, &path, &[game], true, &cancel);
        }
        for backend in crate::backends::all() {
            let games = games_of(&app, *backend)?;
            if backend.dropped_pack(&app, &path, &games).is_some() {
                return backend.add_pack(&app, &path, &games, false, &cancel);
            }
        }
        Err("There is no pack in this that Omoio can add.".to_string())
    })
    .await?
}

/// Opens the folder an update kept the player's old packs in.
#[tauri::command]
pub async fn open_kept_packs(app: AppHandle, console: Console) -> Result<(), String> {
    off_the_window(move || {
        let kept = crate::backends::for_console(console).and_then(|backend| backend.kept_packs(&app));
        rpcs3::open_in_explorer(&kept.ok_or("That folder isn't there any more.")?)
    })
    .await?
}

#[tauri::command]
pub async fn kept_packs_told(app: AppHandle, console: Console) -> Result<(), String> {
    off_the_window(move || {
        if let Some(backend) = crate::backends::for_console(console) {
            backend.kept_packs_told(&app);
        }
    })
    .await
}

#[tauri::command]
pub async fn remove_community_pack(app: AppHandle, state: State<'_, InstallState>, title_id: String, id: String) -> Result<(), String> {
    let _removing = Marked::begin(&state.downloading_packs)
        .ok_or("Omoio is already busy with community packs. Wait for it to finish.")?;
    off_the_window(move || {
        let (backend, _) = game_and_emulator(&app, &title_id)?;
        backend.remove_pack(&app, &id)
    })
    .await?
}

#[tauri::command]
pub fn cancel_community(state: State<'_, InstallState>) {
    state.cancel_community.store(true, Ordering::Relaxed);
}

#[derive(serde::Serialize, Clone)]
pub struct ScanProgress {
    pub stage: String,
    pub done: usize,
    pub total: usize,
    pub title: String,
}

#[derive(serde::Serialize, Default)]
pub struct ScanResult {
    pub added: usize,
    /// Games the library had with their files gone, or only noted from the
    /// catalogue, which play from where the scan found them now.
    pub found_again: usize,
    pub already_there: usize,
    /// What was left out for a reason not counted below, which importing it
    /// by itself says. Not a game's update or add-on, which a drive of games
    /// is full of.
    pub not_games: usize,
    /// PS3 disc images left out because they are encrypted and their key
    /// file isn't beside them, which the player can put right.
    pub encrypted: usize,
    /// Wii U disc images left out for want of the user's keys.
    pub without_keys: usize,
    /// Wii U disc images left out because their file is named as another
    /// game's is, which renaming them puts right.
    pub same_name: usize,
    /// 3DS games left out because they are encrypted, which Omoio doesn't
    /// take, 3DS packages (.cia), each of which has to be unpacked, and 3DS
    /// games in Azahar's compressed form.
    pub encrypted_3ds: usize,
    pub packages: usize,
    pub compressed_3ds: usize,
    /// .zip, .7z and .rar files met on the way, which a scan doesn't open.
    pub archives: usize,
    pub cancelled: bool,
    /// The games added that may not run well, said once at the end rather
    /// than asked about one at a time across a whole drive.
    pub warnings: Vec<Warning>,
}

/// What the library has of a game a scan found.
#[derive(Debug, PartialEq)]
pub(crate) enum Known {
    New,
    /// Its files are gone from where they were or in the Recycle Bin, or it
    /// was only noted from the catalogue and never had any.
    Lost,
    Here,
    /// Another game goes by the same id, as Wii U disc images in files of
    /// the same name do.
    Another,
}

pub(crate) fn known<'a>(mut library: impl Iterator<Item = &'a Game>, found: &Game) -> Known {
    match library.find(|had| had.title_id == found.title_id) {
        None => Known::New,
        Some(had) if !crate::backends::for_console(had.console).is_some_and(|backend| backend.is_same_game(had, found)) => {
            Known::Another
        }
        Some(had) if had.is_set_up() && had.path.exists() && !crate::import::in_recycle_bin(&had.path) => Known::Here,
        Some(_) => Known::Lost,
    }
}

/// Puts games found where they lie in the library, each that is new or whose
/// files were gone, and says how many that were. `tidy` is `drop_notes`.
pub(crate) fn add_found(library_file: &Path, found: Vec<Game>, tidy: impl FnOnce(&mut Library, &[Game])) -> Result<usize, String> {
    Library::edit(library_file, |library| {
        tidy(library, &found);
        let mut added = 0;
        for mut game in found {
            if matches!(known(library.games().iter(), &game), Known::New | Known::Lost) {
                // Omoio's own note, which the game's files don't hold.
                game.update_version = library.get_mut(&game.title_id).and_then(|had| had.update_version.clone());
                library.upsert(game);
                added += 1;
            }
        }
        Ok(added)
    })
}

/// How many of the files a scan left out are written to Omoio's log, so a
/// drive full of another console's games doesn't push out the rest of it.
const LEFT_OUT_LOGGED: usize = 20;

/// Whether `why` says that what couldn't be taken is an update or add-ons,
/// which a folder of games is full of, rather than a game.
pub(crate) fn is_an_extra(why: &str) -> bool {
    // As the emulators word them (import.rs, cemu/mod.rs, core/ctr.rs).
    let not_the_game = ["This is a game update,", "This is add-on content,", " holds a game update,", " holds add-on content,", " for a 3DS game, which"];
    not_the_game.iter().any(|said| why.contains(said))
}

/// Counts a file or folder a scan left out, and logs why by its name alone.
fn left_out(result: &mut ScanResult, dump: &Path, why: &str) {
    if is_an_extra(why) {
        return;
    }
    result.not_games += 1;
    if result.not_games <= LEFT_OUT_LOGGED {
        let name = dump.file_name().unwrap_or_default().to_string_lossy();
        crate::omoio_log::line(&format!("Scan: left out {name}: {why}"));
    }
}

/// Imports every dump under a folder in one pass.
///
/// A game in the library that is where it was is left alone rather than
/// replaced, so a second scan over the same drive is harmless and quick.
#[tauri::command]
pub async fn scan_folder(
    app: AppHandle,
    path: String,
    state: State<'_, InstallState>,
) -> Result<ScanResult, String> {
    state.cancel_import.store(false, Ordering::Relaxed);
    let cancel = state.cancel_import.clone();

    tauri::async_runtime::spawn_blocking(move || {
        let root = PathBuf::from(&path);
        if !root.is_dir() {
            return Err("That folder isn't there.".to_string());
        }

        let mut seen = 0usize;
        let (dumps, archives) = import::find_dumps(&root, import::SCAN_DEPTH, &cancel, &mut |_| {
            seen += 1;
            let _ = app.emit(
                "scan-progress",
                ScanProgress {
                    stage: "looking".into(),
                    done: seen,
                    total: 0,
                    title: String::new(),
                },
            );
        });

        // Read for what is already there, and changed only at the end, in
        // one go, so imports made while a drive is scanned stay.
        let library_file = library_path(&app)?;
        let library = Library::load(&library_file);
        let mut result = ScanResult {
            // Stopped while still looking, perhaps before anything was found.
            cancelled: cancel.load(Ordering::Relaxed),
            archives,
            ..Default::default()
        };
        let mut added = Vec::new();
        let mut found = Vec::new();
        let mut packages = Vec::new();

        let total = dumps.len();
        for (done, dump) in dumps.iter().enumerate() {
            if cancel.load(Ordering::Relaxed) {
                result.cancelled = true;
                break;
            }
            if let Some(why) = crate::backends::refuses(&app, &[dump.to_string_lossy().into_owned()]) {
                if why == crate::backends::cemu::NEEDS_KEYS {
                    result.without_keys += 1;
                } else {
                    left_out(&mut result, dump, &why);
                }
                continue;
            }
            match crate::backends::identify(dump) {
                Ok(mut game) => {
                    crate::backends::keep_known_id(&mut game, library.games());
                    // The scan's own finds first: a second copy of a lost
                    // game isn't lost any more.
                    let known = known(found.iter().chain(library.games()), &game);
                    if known == Known::Here {
                        result.already_there += 1;
                    } else if known == Known::Another {
                        result.same_name += 1;
                    } else {
                        let _ = app.emit(
                            "scan-progress",
                            ScanProgress {
                                stage: "reading".into(),
                                done: done + 1,
                                total,
                                title: game.title.clone(),
                            },
                        );
                        if known == Known::Lost {
                            result.found_again += 1;
                        } else {
                            added.push(game.clone());
                            result.added += 1;
                        }
                        found.push(game);
                    }
                }
                Err(why) if why == crate::import::Error::EncryptedImage.to_string() => result.encrypted += 1,
                Err(why) if why == crate::core::ctr::ENCRYPTED || why == crate::core::ctr::MARKED_ENCRYPTED => {
                    result.encrypted_3ds += 1
                }
                Err(why) if why == crate::backends::azahar::PACKAGE => packages.push(dump),
                Err(why) if why == crate::core::ctr::COMPRESSED => result.compressed_3ds += 1,
                // A folder that is not a game, or is an update rather than a
                // title, is not a failure worth stopping a whole drive for.
                Err(why) => left_out(&mut result, dump, &why),
            }
        }
        // A package whose game is there already has nothing left to import.
        // Asked last, since the game may have come later in the same scan.
        for package in packages {
            match crate::backends::azahar::in_package(package) {
                Ok(game) if known(found.iter().chain(library.games()), &game) == Known::Here => result.already_there += 1,
                _ => result.packages += 1,
            }
        }

        if !found.is_empty() {
            add_found(&library_file, found, |library, came| drop_notes(&app, library, came))?;
            crate::own_folders::mark(&app);
            let lists = compat_lists(&app);
            result.warnings = added.iter().filter_map(|game| warning_for(game, &lists)).collect();
        }
        Ok(result)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn game_updates(title_id: String) -> Result<Vec<rpcs3::updates::Update>, String> {
    rpcs3::updates::available(&title_id).await
}

#[tauri::command]
pub fn cancel_update(state: State<'_, InstallState>) {
    state.cancel_update.store(true, Ordering::Relaxed);
}

/// How far an update run has got, across every package in it.
#[derive(Clone, serde::Serialize)]
pub struct UpdateProgress {
    /// The version being downloaded or installed right now.
    pub version: String,
    /// Which package this is, counted from 1, and how many there are.
    pub step: usize,
    pub steps: usize,
    /// Bytes downloaded across the whole run, and the size of the whole run.
    pub bytes: u64,
    pub total: u64,
    /// True once this package is downloaded and RPCS3 is installing it.
    pub installing: bool,
}

/// Takes a game up to `update`, installing every update before it that is not
/// installed yet, oldest first. RPCS3 refuses a package whose previous one is
/// missing, so asking for the newest means installing them all.
///
/// The version reached is noted against the game after each one, as Omoio's
/// own record of what it installed. A run that stops part way carries on next
/// time from the version RPCS3 then runs.
#[tauri::command]
pub async fn install_update(
    app: AppHandle,
    title_id: String,
    update: rpcs3::updates::Update,
    state: State<'_, InstallState>,
) -> Result<(), String> {
    let _updating = Marked::begin(&state.updating).ok_or("Omoio is already updating a game. Wait for it to finish.")?;
    state.cancel_update.store(false, Ordering::Relaxed);
    let cancel = state.cancel_update.clone();
    // Before anything is fetched: a package that can't be installed goes.
    state.free(&rpcs3::Rpcs3)?;
    rpcs3::refuse_while_running(&app)?;
    rpcs3::updates::clear_downloads(&app);

    let file = library_path(&app)?;
    // The chain starts from what RPCS3 runs, read from its own files, or the
    // dump's own version when it runs no update, since each package expects
    // the one before it to be the one installed. The library's note of what
    // Omoio installed can fall behind, or outlive an update RPCS3 no longer
    // has.
    let installed = game_and_emulator(&app, &title_id)
        .ok()
        .and_then(|(backend, game)| backend.running_version(&app, &game))
        .unwrap_or_default();
    // Already there, so only the library's note needs catching up.
    if installed == update.version {
        return note_update(&file, &title_id, installed);
    }
    // Stop is heard here too: Sony's server can take half a minute to be
    // given up on.
    let asking = rpcs3::updates::available(&title_id);
    let published = crate::net::or_cancelled(&cancel, asking).await.ok_or("cancelled")??;
    let steps = rpcs3::updates::steps(&published, &installed, &update.version)?;

    // Updating is the moment saves are worth keeping: a save written by the
    // newer version may not load on the older one, should the player go back
    // to it. Told to back up and given no way to, people would not.
    // A failure here is not a reason to refuse the update; the updates sheet
    // says so and the update goes ahead.
    if let Err(e) = back_up_saves(app.clone(), title_id.clone()).await {
        crate::omoio_log::line(&format!("couldn't back up the saves of {title_id} before its update: {e}"));
        let _ = app.emit("saves-backup-failed", ());
    }

    let whole: u64 = steps.iter().map(|s| s.size).sum();
    let count = steps.len();
    let mut before = 0u64;
    for (at, step) in steps.iter().enumerate() {
        rpcs3::refuse_while_running(&app)?;
        let emitter = app.clone();
        let version = step.version.clone();
        let mut last = 0u64;
        let package = rpcs3::updates::download(&app, step, &cancel, move |done, total| {
            // One event per percent of this package, not per chunk.
            let every = (total / 100).max(1);
            if done - last >= every || done >= total {
                last = done;
                let _ = emitter.emit(
                    "update-progress",
                    UpdateProgress {
                        version: version.clone(),
                        step: at + 1,
                        steps: count,
                        bytes: before + done,
                        total: whole,
                        installing: done >= total,
                    },
                );
            }
        })
        .await?;
        let with = app.clone();
        off_the_window(move || with.state::<InstallState>().in_rpcs3(|| rpcs3::launch::install_package(&with, &package.0))).await??;
        before += step.size;
        note_update(&file, &title_id, step.version.clone())?;
    }
    Ok(())
}

/// Notes in the library the update Omoio installed.
fn note_update(file: &Path, title_id: &str, version: String) -> Result<(), String> {
    Library::edit(file, |library| {
        if let Some(game) = library.get_mut(title_id) {
            game.update_version = Some(version);
        }
        Ok(())
    })
}

/// Whether the game has saved anything, the copies kept of its saves, and
/// why Omoio didn't take one after it was last played, if it couldn't. Fails
/// rather than say there is nothing when that couldn't be found out.
#[tauri::command]
pub async fn game_saves(
    app: AppHandle,
    title_id: String,
) -> Result<crate::saves::Told, String> {
    off_the_window(move || {
        let copies = crate::saves::list(&app, &title_id)?;
        let has_saves = game_and_emulator(&app, &title_id)
            .map(|(backend, game)| crate::saves::has_saves(&app, backend, &game));
        crate::saves::told(has_saves, copies, crate::auto_saves::why_not(&title_id))
    })
    .await?
}

/// The game's trophies, for its page. Off the window's thread, since a disc
/// image may be on a slow drive.
#[tauri::command]
pub async fn game_trophies(app: AppHandle, title_id: String) -> Result<crate::core::trophies::Trophies, String> {
    let (backend, game) = game_and_emulator(&app, &title_id)?;
    tauri::async_runtime::spawn_blocking(move || backend.trophies(&app, &game)).await.map_err(|e| e.to_string())
}

/// The picture a `trophy:` address names: "BLES01689.NPWR03657_00.12", the
/// game, the set and the trophy.
pub fn trophy_picture(app: &AppHandle, address: &str) -> Option<Vec<u8>> {
    let mut parts = address.split('.');
    let (title_id, set, trophy) = (parts.next()?, parts.next()?, parts.next()?.parse().ok()?);
    let (backend, game) = game_and_emulator(app, title_id).ok()?;
    backend.trophy_picture(app, &game, set, trophy)
}

#[tauri::command]
pub async fn back_up_saves(app: AppHandle, title_id: String) -> Result<Option<crate::saves::Backup>, String> {
    move_saves(app.clone(), move || {
        let (backend, game) = game_and_emulator(&app, &title_id)?;
        refuse_while_open(&app, backend)?;
        crate::saves::back_up(&app, backend, &game)
    })
    .await
}

/// Copies a backup into a folder the user picked, and says what the folder
/// made there is called.
#[tauri::command]
pub async fn take_out_backup(app: AppHandle, title_id: String, made: u64, folder: String) -> Result<String, String> {
    let (backend, game) = game_and_emulator(&app, &title_id)?;
    crate::saves::take_out(&app, backend, &game, made, Path::new(&folder))
}

/// Brings in a folder `take_out_backup` made, as one more backup.
#[tauri::command]
pub async fn bring_in_backup(app: AppHandle, title_id: String, folder: String) -> Result<crate::saves::Backup, String> {
    let (backend, game) = game_and_emulator(&app, &title_id)?;
    crate::saves::bring_in(&app, backend, &game, Path::new(&folder))
}

#[tauri::command]
pub async fn restore_saves(app: AppHandle, title_id: String, made: u64) -> Result<(), String> {
    move_saves(app.clone(), move || {
        let (backend, game) = game_and_emulator(&app, &title_id)?;
        refuse_while_open(&app, backend)?;
        crate::saves::restore(&app, backend, &game, made)
    })
    .await
}

/// Clears what the game has saved, once it is copied, so it begins as new.
#[tauri::command]
pub async fn start_saves_over(app: AppHandle, title_id: String) -> Result<Option<crate::saves::Backup>, String> {
    move_saves(app.clone(), move || {
        let (backend, game) = game_and_emulator(&app, &title_id)?;
        refuse_while_open(&app, backend)?;
        crate::saves::start_over(&app, backend, &game, Library::load(&library_path(&app)?).games())
    })
    .await
}

/// How much of the graphics a game's emulator prepared for it can be
/// cleared, 0 for none.
#[tauri::command(async)]
pub fn prepared_graphics(app: AppHandle, title_id: String) -> u64 {
    game_and_emulator(&app, &title_id).map(|(backend, game)| backend.prepared_graphics(&app, &game).size()).unwrap_or(0)
}

/// Clears them, and says how much that was. No game starts meanwhile.
#[tauri::command(async)]
pub fn clear_prepared_graphics(app: AppHandle, title_id: String) -> Result<u64, String> {
    let _turn = STARTING_OR_MOVING_SAVES.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let (backend, game) = game_and_emulator(&app, &title_id)?;
    let name = backend.name();
    if is_playing_on(&app, backend) || backend.is_running(&app) {
        return Err(format!("Close {name} first. It is using these files."));
    }
    backend.prepared_graphics(&app, &game).clear().map_err(|in_use| match in_use {
        true => format!("Some files are in use. Close {name} and try again."),
        false => "Couldn't clear all of them. Restart the PC, then try again.".to_string(),
    })
}

/// Makes a copy Omoio took after playing the player's own. In the same turn
/// as the copies are taken, since that is when Omoio removes its oldest.
#[tauri::command]
pub async fn keep_backup(app: AppHandle, title_id: String, made: u64) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        let _turn = STARTING_OR_MOVING_SAVES.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        crate::saves::keep(&app, &title_id, made)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub fn forget_backup(app: AppHandle, title_id: String, made: u64) -> Result<(), String> {
    crate::saves::forget(&app, &title_id, made)
}

#[tauri::command]
pub fn get_account(app: AppHandle) -> rpcs3::account::Account {
    rpcs3::account::read(&app)
}

#[tauri::command]
pub fn list_regions() -> Vec<rpcs3::account::RegionChoice> {
    rpcs3::account::regions()
}

#[tauri::command]
pub fn set_username(app: AppHandle, name: String) -> Result<String, String> {
    rpcs3::account::set_username(&app, &name)
}

/// Remembered as well as written to RPCS3, since a game language changes
/// RPCS3's Language at every start and the pair no longer names the region
/// (account.rs, `read`). Only once RPCS3 took it, so a region it refused is
/// never shown as picked.
#[tauri::command]
pub fn set_region(app: AppHandle, id: String) -> Result<(), String> {
    rpcs3::account::set_region(&app, &id)?;
    let file = settings_path(&app)?;
    Settings::edit(&file, |settings| {
        if let Some(spoken) = rpcs3::account::language_of_region(&id) {
            crate::core::language::follow_region(settings, spoken);
        }
        settings.region = Some(id);
    })
}

#[tauri::command]
pub fn list_languages() -> Vec<crate::core::language::Choice> {
    crate::core::language::choices()
}

/// The language games start in, or `None` for each emulator's own. Each
/// backend reads it as a game starts, so it applies from the next game.
#[tauri::command]
pub fn set_game_language(app: AppHandle, id: Option<String>) -> Result<(), String> {
    if id.as_deref().is_some_and(|id| crate::core::language::find(id).is_none()) {
        return Err("That isn't a language Omoio knows.".to_string());
    }
    let file = settings_path(&app)?;
    Settings::edit(&file, |settings| settings.game_language = id)
}

/// Whether the first-run questions still need asking.
#[tauri::command]
pub fn needs_setup(app: AppHandle) -> Result<bool, String> {
    let settings = Settings::load(&settings_path(&app)?);
    Ok(!settings.set_up && !settings.unopened)
}

#[tauri::command]
pub fn finish_setup(app: AppHandle) -> Result<(), String> {
    let file = settings_path(&app)?;
    // What is new in the version someone starts with is all of it.
    Settings::edit(&file, |settings| {
        crate::own_language::first_set_up(settings);
        settings.set_up = true;
        settings.seen_version = Some(crate::whats_new::RUNNING.to_string());
    })
}

#[derive(serde::Serialize)]
pub struct PendingUpdate {
    pub title_id: String,
    pub title: String,
    pub installed: String,
    pub newest: String,
}

/// Which games in the library have a newer version published.
///
/// Answered from the compatibility list we already keep, which carries the
/// newest version for every title. No request is made per game, so this is
/// instant and works with the network off.
#[tauri::command]
pub async fn pending_updates(app: AppHandle) -> Result<(bool, Vec<PendingUpdate>), String> {
    off_the_window(move || updates_waiting(&app)).await?
}

fn updates_waiting(app: &AppHandle) -> Result<(bool, Vec<PendingUpdate>), String> {
    let newest = rpcs3::compat::newest_versions(app);
    let have_list = rpcs3::compat::have_list(app);
    let library = Library::load(&library_path(app)?);

    let mut waiting: Vec<PendingUpdate> = library
        .games()
        .iter()
        .filter_map(|game| {
            let published = newest.get(&game.title_id)?;
            // What the emulator runs, so an update put in through RPCS3's
            // own window isn't offered again.
            let installed = crate::backends::for_console(game.console)?.running_version(app, game)?;
            rpcs3::compat::is_newer(published, &installed).then(|| PendingUpdate {
                title_id: game.title_id.clone(),
                title: game.title.clone(),
                installed,
                newest: published.clone(),
            })
        })
        .collect();
    waiting.sort_by(|a, b| a.title.cmp(&b.title));

    Ok((have_list, waiting))
}

#[tauri::command]
pub fn installed_packages(app: AppHandle) -> Result<Vec<rpcs3::packages::Installed>, String> {
    rpcs3::packages::installed(&app)
}

/// Runs off the interface thread: RPCS3 is started to do the work and takes a
/// few seconds over it, and a frozen window during that is worse than the wait.
#[tauri::command]
pub async fn install_package(app: AppHandle, path: String) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        app.state::<InstallState>().in_rpcs3(|| rpcs3::packages::install(&app, std::path::Path::new(&path)))
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub fn remove_package(app: AppHandle, folder: String) -> Result<(), String> {
    rpcs3::packages::remove(&app, &folder)
}

/// What a path dropped on the window is, so the interface can send it the right
/// way without guessing from a file extension.
///
/// An archive is recognised by its first bytes rather than its name, the same
/// way importing one does, so a .zip renamed to .bin is still an archive and a
/// text file called game.zip is not.
#[tauri::command]
pub fn dropped_kind(path: String) -> &'static str {
    let path = Path::new(&path);
    if path.is_dir() {
        "folder"
    } else if archive::detect_kind(path).is_some() {
        "archive"
    } else {
        "unknown"
    }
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

#[derive(serde::Serialize)]
pub struct PlayerView {
    pub pad: crate::core::pad_layout::Pad,
    /// Whether that pad is plugged in right now.
    pub connected: bool,
    /// Every place on a pad and the input standing for it. On the keyboard,
    /// the keys and mouse inputs, separated by spaces.
    pub buttons: std::collections::BTreeMap<String, String>,
    /// How fast the mouse turns a stick, in percent.
    pub mouse: u32,
}

/// What a keyboard-and-mouse player can be given, from core/keys.rs.
#[derive(serde::Serialize)]
pub struct KeyboardView {
    /// The pad a player is given to play on the keyboard and mouse.
    pub pad: crate::core::pad_layout::Pad,
    /// Every key, by its `KeyboardEvent.code` name.
    pub keys: Vec<&'static str>,
    pub mouse_buttons: Vec<&'static str>,
    pub mouse_moves: Vec<&'static str>,
    /// Keys that can't be given, with why.
    pub refused: Vec<(&'static str, &'static str)>,
    /// The slowest and fastest the mouse can go, in percent.
    pub mouse_range: (u32, u32),
    /// What each place starts with on the keyboard, for showing Reset only
    /// when it would change something.
    pub defaults: std::collections::BTreeMap<&'static str, &'static str>,
}

/// What one console calls each place on a pad.
#[derive(serde::Serialize)]
pub struct ConsoleButtons {
    pub console: Console,
    pub name: &'static str,
    pub buttons: std::collections::BTreeMap<&'static str, &'static str>,
}

#[derive(serde::Serialize)]
pub struct ControllerView {
    /// Pads plugged in right now.
    pub connected: Vec<crate::core::pad_layout::Pad>,
    /// Players one to four, in order.
    pub players: Vec<PlayerView>,
    /// Every pad a player can be given.
    pub pads: Vec<crate::core::pad_layout::Pad>,
    /// Whether the layout has been kept. Until then the players shown are the
    /// ones pressing Play will set up.
    pub saved: bool,
    /// Whether this game has a layout of its own. For a game, false means it
    /// is using the layout for every game.
    pub own: bool,
    /// Every game with a layout of its own, by title id.
    pub own_layouts: Vec<String>,
    /// The emulator this game plays on a layout made in, in place of the
    /// players here.
    pub made_in: Option<&'static str>,
    /// Every place a layout covers.
    pub inputs: Vec<&'static str>,
    pub consoles: Vec<ConsoleButtons>,
    pub keyboard: KeyboardView,
    /// How many game controllers Windows lists while Omoio shows none, so
    /// the screen can say one is there that Omoio can't read rather than
    /// that nothing is plugged in.
    pub unread: usize,
    /// Whether a Switch 2 controller is plugged in, which Omoio can't read.
    pub switch_2: bool,
    /// Which Joy-Con is the only one here (`pads::lone_joy_con`).
    pub lone_joy_con: Option<&'static str>,
    /// The pads plugged in whose buttons Omoio may read as others.
    pub in_doubt: Vec<crate::pads::Doubt>,
    /// Whether a controller keeps leaving Windows and coming back.
    pub dropping: bool,
    /// Which players use their own Wii Remote in Wii games. Nothing while
    /// there is no emulator to use one in.
    pub own_remotes: Option<Vec<bool>>,
    /// Whether Windows has a Bluetooth radio for those remotes.
    pub bluetooth: bool,
}

/// The game controllers Windows lists that Omoio can't read, noted in
/// Omoio's log when that changes so a report says which they are.
fn unread_controllers() -> usize {
    static LOGGED: std::sync::Mutex<Option<Vec<(u16, u16)>>> = std::sync::Mutex::new(None);
    let listed = crate::pads::windows_lists();
    let mut logged = LOGGED.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    if logged.as_ref() != Some(&listed) {
        let ids: Vec<String> = listed.iter().map(|(vendor, product)| format!("{vendor:04x}:{product:04x}")).collect();
        crate::omoio_log::line(&format!(
            "Pads: Omoio shows none; Windows' joystick list has [{}]",
            ids.join(", ")
        ));
        *logged = Some(listed.clone());
    }
    listed.len()
}

/// `title_id` empty is the layout for every game.
#[tauri::command]
pub fn controller_view(app: AppHandle, title_id: String) -> ControllerView {
    let connected = crate::pads::connected();
    let current = crate::controllers::current(&app, &title_id, &connected);
    // Every pad a player can be given: the four XInput slots, which can be
    // chosen before anything is in them, whatever else is plugged in, and any
    // pad a player already has that is not plugged in right now.
    let unread = if connected.is_empty() { unread_controllers() } else { 0 };
    // The slot a friend's own pad has in a PS3 game is nobody else's.
    // Linux has no slots.
    let mut pads = if cfg!(windows) { crate::pads::xinput_slots() } else { Vec::new() };
    if let Some(friends) = crate::pads::apart() {
        pads.retain(|pad| *pad != crate::pads::xinput_slot(friends));
    }
    for pad in connected.iter().chain(current.players.iter().map(|p| &p.pad)) {
        if !pads.iter().any(|known| known.device == pad.device) {
            pads.push(pad.clone());
        }
    }
    let made_in = library_path(&app).ok().and_then(|path| {
        let console = Library::load(&path).games().iter().find(|game| game.title_id == title_id)?.console;
        let backend = crate::backends::for_console(console)?;
        backend.made_layout_types(&app, &title_id).map(|_| backend.name())
    });
    ControllerView {
        players: current
            .players
            .iter()
            .map(|player| PlayerView {
                // The keyboard is always there.
                connected: player.pad.is_keyboard() || connected.iter().any(|pad| pad.device == player.pad.device),
                pad: player.pad.clone(),
                buttons: player.all_buttons(),
                mouse: player.mouse,
            })
            .collect(),
        pads,
        saved: current.saved,
        own: current.own,
        own_layouts: current.own_layouts,
        made_in,
        connected,
        unread,
        switch_2: crate::pads::has_switch_2(),
        lone_joy_con: crate::pads::lone_joy_con(),
        in_doubt: crate::pads::in_doubt(),
        dropping: crate::sony_pad::keeps_going(),
        own_remotes: crate::backends::for_console(Console::Wii).and_then(|backend| backend.own_remotes(&app)),
        bluetooth: crate::pads::has_bluetooth(),
        inputs: crate::core::pad_layout::INPUTS.to_vec(),
        consoles: crate::backends::all()
            .iter()
            .map(|backend| ConsoleButtons {
                console: backend.console(),
                name: backend.console().short(),
                buttons: backend.game_button_names(&app, &title_id).into_iter().collect(),
            })
            .collect(),
        keyboard: {
            use crate::core::keys;
            KeyboardView {
                pad: crate::core::pad_layout::Pad::keyboard(),
                keys: keys::KEYS.iter().map(|(name, _)| *name).collect(),
                mouse_buttons: keys::MOUSE_BUTTONS.to_vec(),
                mouse_moves: keys::MOUSE_MOVES.to_vec(),
                refused: keys::REFUSED.to_vec(),
                mouse_range: keys::MOUSE_RANGE,
                defaults: crate::core::pad_layout::INPUTS.iter().map(|place| (*place, keys::default_input(place))).collect(),
            }
        },
    }
}

#[tauri::command]
pub fn set_up_controller(app: AppHandle, title_id: String) -> Result<(), String> {
    crate::controllers::restore_defaults(&app, &title_id)
}

/// `number` is the player, counted from 1. Not while the emulator is open,
/// which writes its own file over this as it closes.
#[tauri::command]
pub fn set_own_remote(app: AppHandle, number: usize, own: bool) -> Result<(), String> {
    const FAILED: &str = "Couldn't save the controller settings.";
    let backend = crate::backends::for_console(Console::Wii).ok_or(FAILED)?;
    let at = number.checked_sub(1).filter(|at| *at < crate::core::pad_layout::PLAYERS).ok_or(FAILED)?;
    if backend.is_running(&app) {
        return Err(format!("Close {} first. It would write over this as it closes.", backend.name()));
    }
    backend.set_own_remote(&app, at, own)
}

/// `number` is the player, counted from 1.
#[tauri::command]
pub fn save_controller(
    app: AppHandle,
    title_id: String,
    number: usize,
    pad: crate::core::pad_layout::Pad,
    buttons: std::collections::BTreeMap<String, String>,
    mouse: Option<u32>,
) -> Result<(), String> {
    crate::controllers::save_player(
        &app,
        &title_id,
        number,
        crate::core::pad_layout::Player::with_buttons(pad, buttons),
        mouse,
    )
}

/// Every game's four players, back as `controller_view` showed them.
#[tauri::command]
pub fn undo_controllers(app: AppHandle, players: Vec<crate::core::pad_layout::Player>) -> Result<(), String> {
    crate::controllers::undo(&app, players)
}

#[tauri::command]
pub fn forget_controller(app: AppHandle, title_id: String) -> Result<(), String> {
    crate::controllers::forget(&app, &title_id)
}

#[tauri::command]
pub fn set_covers(app: AppHandle, on: bool) -> Result<(), String> {
    let file = settings_path(&app)?;
    Settings::edit(&file, |settings| settings.covers = on)
}

#[tauri::command]
pub fn set_rawg_key(app: AppHandle, key: String) -> Result<(), String> {
    let file = settings_path(&app)?;
    let key = key.trim().to_string();
    Settings::edit(&file, |settings| settings.rawg_key = (!key.is_empty()).then_some(key))
}

/// Looks up a cover for every game in the library. Each is asked about once,
/// found or not, so calling this again only asks about new games. The
/// library calls it whenever a game appears, so nothing is asked while
/// covers are off. One look-up at a time: a second waits for the first and
/// then finds its answers.
#[tauri::command]
pub async fn fetch_covers(app: AppHandle) -> Result<usize, String> {
    static LOOKING: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
    let _turn = LOOKING.lock().await;
    let settings = Settings::load(&settings_path(&app)?);
    if !settings.covers {
        return Ok(0);
    }
    let key = settings
        .rawg_key
        .filter(|key| !key.is_empty())
        .ok_or("Add a RAWG key first.")?;
    let covers = omoio_data_dir(&app)?.join("covers");
    let games: Vec<(String, String, crate::core::console::Console)> = Library::load(&library_path(&app)?)
        .games()
        .iter()
        .map(|game| (game.title_id.clone(), game.title.clone(), game.console))
        .collect();

    let client = crate::net::client();
    let (client, key, covers) = (&client, &key, &covers);
    crate::covers::each(
        games,
        |(title_id, ..)| crate::covers::known(covers, title_id),
        |(title_id, title, console)| async move { crate::covers::fetch(client, key, covers, &title_id, &title, console).await },
        || {
            let _ = app.emit("library-changed", ());
        },
    )
    .await
}

/// A cover for one catalogue game, fetched if it has not been asked about
/// before. Nothing when covers are off, there is no key, or RAWG had none.
#[tauri::command]
pub async fn catalogue_cover(
    app: AppHandle,
    key: String,
    name: String,
    console: crate::core::console::Console,
) -> Option<String> {
    let settings = Settings::load(&settings_path(&app).ok()?);
    if !settings.covers {
        return None;
    }
    let rawg_key = settings.rawg_key.filter(|k| !k.is_empty())?;
    let covers = omoio_data_dir(&app).ok()?.join("covers");
    let client = crate::net::client();
    // One already here shows though RAWG couldn't be asked about it again.
    let _ = crate::covers::fetch(&client, &rawg_key, &covers, &key, &name, console).await;
    Some(crate::covers::cached(&covers, &key)?.to_string_lossy().into_owned())
}

#[derive(serde::Serialize)]
pub struct EmulatorVersion {
    pub console: crate::core::console::Console,
    /// `None` when it is not installed.
    pub version: Option<String>,
    /// The player chose this release, and updates leave it alone.
    pub chosen: bool,
    /// Whether it is the emulator's own release, where Omoio has its own build too.
    /// `None` where there is only the one.
    pub official: Option<bool>,
    /// Whether it is a faster build of Omoio's own that is still being tested.
    /// `None` where it isn't and there is none to switch to.
    pub faster: Option<bool>,
    /// Whether the player went back to Omoio's earlier build. `None` where
    /// there is none to go back to.
    pub earlier: Option<bool>,
}

/// What each emulator Omoio runs has installed, for the Emulators screen.
#[tauri::command]
pub async fn emulator_versions(app: AppHandle) -> Result<Vec<EmulatorVersion>, String> {
    off_the_window(move || {
        crate::backends::all()
            .iter()
            .map(|backend| EmulatorVersion {
                console: backend.console(),
                version: backend.detect_version(&app),
                chosen: backend.stays_as_it_is(&app),
                official: backend.on_official(&app),
                faster: backend.on_faster(&app),
                earlier: backend.on_earlier(&app),
            })
            .collect()
    })
    .await
}

#[derive(serde::Serialize)]
pub struct EmulatorUpdate {
    pub console: Console,
    pub name: &'static str,
    pub installed: String,
    pub newest: String,
}

/// Every installed emulator that has a newer official release. Looked for at
/// start, when an RPCS3 the player went back to is left out, and when `asked`
/// for. One whose release page could not be read is left out rather than
/// holding up the rest.
#[tauri::command]
pub async fn emulator_updates(app: AppHandle, asked: bool) -> Vec<EmulatorUpdate> {
    let mut behind: Vec<EmulatorUpdate> = Vec::new();
    let settings = settings_path(&app).map(|file| Settings::load(&file)).unwrap_or_default();
    // Nothing is replaced unasked while the player's word on it can't be read.
    if !asked && settings.unopened {
        return behind;
    }
    let held = !asked && settings.hold_rpcs3;
    for backend in crate::backends::all() {
        // Dolphin is listed once for each of its consoles.
        if behind.iter().any(|update| update.name == backend.name()) || (held && backend.console() == Console::Ps3) {
            continue;
        }
        if backend.stays_as_it_is(&app) {
            continue;
        }
        let Some(installed) = backend.detect_version(&app) else {
            continue;
        };
        // It may be the newest, only slow to say so.
        if !asked && installed == rpcs3::UNKNOWN_VERSION {
            continue;
        }
        let Ok(newest) = backend.newest_version(&app).await else {
            continue;
        };
        if crate::core::versions::is_newer_release(&newest, &installed) {
            behind.push(EmulatorUpdate {
                console: backend.console(),
                name: backend.name(),
                installed,
                newest,
            });
        }
    }
    behind
}

/// Installs Cemu: the one `build` names, and otherwise whichever was chosen
/// last.
#[tauri::command]
pub async fn install_cemu(app: AppHandle, state: State<'_, InstallState>, build: Option<crate::backends::cemu::release::Build>) -> Result<String, String> {
    refuse_while_playing(&app, &crate::backends::cemu::Cemu)?;
    let _installing = state.begin_install(&crate::backends::cemu::Cemu)?;
    // Asked once marked as installing, as for Dolphin below.
    if crate::figure_pictures::copying() == Some(crate::backends::cemu::Cemu.name()) {
        return Err("Cemu is busy getting figure pictures. Try again when that is done, or stop it.".to_string());
    }
    state.cancel_cemu.store(false, Ordering::Relaxed);
    let cancel = state.cancel_cemu.clone();
    crate::backends::cemu::install(app, build, cancel).await
}

/// Puts a Wii U game on OpenGL, offered after Vulkan failed for it.
#[tauri::command]
pub fn use_opengl(app: AppHandle, title_id: String) -> Result<(), String> {
    crate::backends::cemu::use_opengl(&app, &title_id)
}

/// How many of the user's own keys Cemu has for disc images.
#[tauri::command]
pub fn cemu_keys(app: AppHandle) -> usize {
    crate::backends::cemu::keys::count(&app)
}

/// Adds the keys in a file the user picked to Cemu's. Resolves to how many
/// were new.
#[tauri::command]
pub fn add_cemu_keys(app: AppHandle, path: String) -> Result<usize, String> {
    crate::backends::cemu::keys::add(&app, Path::new(&path))
}

#[tauri::command]
pub fn cancel_cemu_install(state: State<'_, InstallState>) {
    state.cancel_cemu.store(true, Ordering::Relaxed);
}

#[tauri::command]
pub async fn install_dolphin(app: AppHandle, state: State<'_, InstallState>) -> Result<String, String> {
    refuse_while_playing(&app, &crate::backends::dolphin::WII)?;
    let _installing = state.begin_install(&crate::backends::dolphin::WII)?;
    // Asked only once marked as installing, as a copy is marked before it
    // asks about an install, so the two never both go ahead.
    if crate::figure_pictures::copying() == Some(crate::backends::dolphin::WII.name()) {
        return Err("Dolphin is busy getting figure pictures. Try again when that is done, or stop it.".to_string());
    }
    state.cancel_dolphin.store(false, Ordering::Relaxed);
    let cancel = state.cancel_dolphin.clone();
    crate::backends::dolphin::install(app, cancel).await
}

#[tauri::command]
pub fn retro_achievements(app: AppHandle) -> Result<crate::backends::dolphin::achievements::State, String> {
    crate::backends::dolphin::achievements::state(&app)
}

#[tauri::command]
pub fn set_retro_achievements(app: AppHandle, on: bool) -> Result<(), String> {
    crate::backends::dolphin::achievements::set(&app, on)
}

/// Off the window's thread, since it lasts until Dolphin is closed.
#[tauri::command]
pub async fn open_retro_achievements(app: AppHandle) -> Result<(), String> {
    if app.state::<InstallState>().is_moving_saves() {
        return Err("Omoio is copying saves. Open Dolphin when that is done.".to_string());
    }
    tauri::async_runtime::spawn_blocking(move || crate::backends::dolphin::achievements::open(&app))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
pub fn cancel_dolphin_install(state: State<'_, InstallState>) {
    state.cancel_dolphin.store(true, Ordering::Relaxed);
}

#[tauri::command]
pub async fn install_azahar(app: AppHandle, state: State<'_, InstallState>) -> Result<String, String> {
    refuse_while_playing(&app, &crate::backends::azahar::Azahar)?;
    let _installing = state.begin_install(&crate::backends::azahar::Azahar)?;
    state.cancel_azahar.store(false, Ordering::Relaxed);
    let cancel = state.cancel_azahar.clone();
    crate::backends::azahar::install(app, cancel).await
}

#[tauri::command]
pub fn cancel_azahar_install(state: State<'_, InstallState>) {
    state.cancel_azahar.store(true, Ordering::Relaxed);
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

/// The figures on the running game's toy portal, by slot, empty where there
/// is none. Each of these takes a moment, since the emulator's own window does
/// the work, so they run off the interface thread. That window may take the
/// front from the menu, which takes it back after.
#[tauri::command]
pub async fn portal_figures(app: AppHandle) -> Result<Vec<String>, String> {
    let (backend, pid) = running_emulator(&app)?;
    let asked = std::time::Instant::now();
    let read = move || crate::portal_lock::with(pid, |portal| portal.read(|| backend.portal_figures(pid)));
    let names = tauri::async_runtime::spawn_blocking(read).await;
    // A slow read is a menu that lags as it opens, so the log a player sends
    // says how long it took (players saw the menu lag on Dolphin, October
    // 2026).
    let took = asked.elapsed();
    if took >= SLOW_READ {
        let line = format!("read the portal in {} ms", took.as_millis());
        app.state::<Session>().note(&line);
        crate::omoio_log::line(&format!("portal: {line}"));
    }
    // Even when the errand panicked, so the game is let hear again.
    crate::portal_menu::take_front(&app);
    let names = names.map_err(|e| e.to_string())?;
    if let Ok(names) = &names {
        crate::figure_notes::read(pid, names);
    }
    names.map(crate::portal_lock::as_shown)
}

/// When a figure last came off the portal.
static CAME_OFF: std::sync::Mutex<Option<std::time::Instant>> = std::sync::Mutex::new(None);

pub(crate) fn came_off() {
    *CAME_OFF.lock().unwrap_or_else(std::sync::PoisonError::into_inner) = Some(std::time::Instant::now());
}

pub(crate) fn let_the_portal_settle() {
    let left = *CAME_OFF.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    if let Some(wait) = left.and_then(|left| crate::backends::portal_ipc::SETTLE.checked_sub(left.elapsed())) {
        std::thread::sleep(wait);
    }
}

/// How long a read of the portal may take before the session's log says so.
const SLOW_READ: std::time::Duration = std::time::Duration::from_millis(500);

/// `slot` counts from 0. A copy of the figure is kept first, before the
/// emulator opens it. A figure that went on is remembered as used, so the
/// menu lists it first next time.
#[tauri::command]
pub async fn portal_load(app: AppHandle, slot: usize, figure: String) -> Result<Vec<String>, String> {
    let (backend, pid) = running_emulator(&app)?;
    crate::coop::away::is_here(&app, Path::new(&figure))?;
    crate::duel_loans::turn_away(Path::new(&figure))?;
    crate::portal_menu::back_up(&app, Path::new(&figure));
    crate::portal_menu::correct(&app, Path::new(&figure));
    crate::figure_notes::putting_on(pid, Path::new(&figure));
    // Before it goes on: Dolphin keeps the file to itself while it is.
    let character = crate::portal_menu::character_of(&app, Path::new(&figure));
    let path = figure.clone();
    let asked = std::time::Instant::now();
    let names = tauri::async_runtime::spawn_blocking(move || {
        let file = Path::new(&path);
        crate::portal_lock::host_puts(pid, slot, file, character, || backend.portal_load(pid, slot, file))
    })
    .await;
    // Even when the errand panicked, so the game is let hear again.
    crate::portal_menu::take_front(&app);
    let names = names.map_err(|e| e.to_string())?;
    let which = crate::portal_menu::in_log(character);
    note_portal(&app, &format!("put {which} on slot {slot}"), asked, &names);
    let names = names?;
    crate::figure_notes::put_on(pid, slot, Path::new(&figure), character.map(|[id, _]| id), &names);
    crate::portal_menu::used(&app, &figure);
    Ok(crate::portal_lock::as_shown(names))
}

/// `portal_load` for both halves of a swapper, each with its slot. All that
/// takes time is done before the first goes on, since SWAP Force takes only
/// halves that reach it at once for one Skylander. After an error the first
/// may be on.
#[tauri::command]
pub async fn portal_load_halves(app: AppHandle, halves: [(usize, String); 2]) -> Result<Vec<String>, String> {
    let (backend, pid) = running_emulator(&app)?;
    for (_, figure) in &halves {
        crate::coop::away::is_here(&app, Path::new(figure))?;
        crate::duel_loans::turn_away(Path::new(figure))?;
    }
    let halves = halves.map(|(slot, figure)| {
        let file = PathBuf::from(figure);
        crate::portal_menu::back_up(&app, &file);
        crate::portal_menu::correct(&app, &file);
        crate::figure_notes::putting_on(pid, &file);
        let character = crate::portal_menu::character_of(&app, &file);
        crate::portal_lock::HostsHalf { slot, file, character }
    });
    let asked = std::time::Instant::now();
    let put = tauri::async_runtime::spawn_blocking(move || {
        let quick = backend.portal_is_quiet(pid);
        let names = crate::portal_lock::host_puts_halves(pid, &halves, quick, |slot, file| backend.portal_load(pid, slot, file));
        (halves, names)
    })
    .await;
    // Even when the errand panicked, so the game is let hear again.
    crate::portal_menu::take_front(&app);
    let (halves, names) = put.map_err(|e| e.to_string())?;
    let which = halves.each_ref().map(|half| format!("{} on slot {}", crate::portal_menu::in_log(half.character), half.slot));
    note_portal(&app, &format!("put a swapper's {}", which.join(" and ")), asked, &names);
    let names = names?;
    for half in &halves {
        crate::figure_notes::put_on(pid, half.slot, &half.file, half.character.map(|[id, _]| id), &names);
        crate::portal_menu::used(&app, &half.file.to_string_lossy());
    }
    Ok(crate::portal_lock::as_shown(names))
}

/// The user's figure files, the ones used lately first. With `playable`, only
/// those the running game reads, for the portal menu: a figure from a later
/// game does nothing in an earlier one, and Nintendo's SuperChargers figures
/// do nothing away from the Wii U and the Wii. A file the user brought is kept whatever
/// it is, so none of their own go missing, except a Creation Crystal, which
/// only Imaginators has a place for.
#[tauri::command]
pub async fn figures(app: AppHandle, playable: Option<bool>) -> Result<Vec<crate::portal_menu::Figure>, String> {
    off_the_window(move || read_figures(&app, playable.unwrap_or(false))).await
}

fn read_figures(app: &AppHandle, playable: bool) -> Vec<crate::portal_menu::Figure> {
    use crate::core::figures::{game_from_title, reads};
    use crate::core::vehicles::plays_on;
    let playing = playable.then(|| app.state::<Session>().playing()).flatten();
    let game = playing.as_ref().and_then(|playing| game_from_title(&playing.title));
    let console = playing.map(|playing| playing.console);
    crate::portal_menu::list(app)
        .into_iter()
        .filter(|figure| {
            if figure.brought && figure.kind != Some(crate::core::figures::Kind::Crystal) {
                return true;
            }
            let character = figure.id.zip(figure.variant);
            game.is_none_or(|game| character.is_none_or(|(id, variant)| reads(game, id, variant)))
                && console.is_none_or(|console| figure.id.is_none_or(|id| plays_on(console, id)))
        })
        .collect()
}

/// Trap Team's villains: which the user has caught, and the trap holding each.
#[tauri::command]
pub async fn villains(app: AppHandle) -> Result<Vec<crate::portal_menu::VillainState>, String> {
    off_the_window(move || crate::portal_menu::villains(&app)).await
}

/// The traps of the game mode that is on.
#[tauri::command]
pub async fn run_traps(app: AppHandle) -> Vec<crate::portal_menu::Figure> {
    crate::portal_menu::run_traps(&app)
}

/// Moves one of the user's saved figures to the Recycle Bin.
#[tauri::command]
pub fn delete_figure(app: AppHandle, path: String) -> Result<(), String> {
    crate::portal_menu::delete(&app, &path)
}

/// The earlier copies of one of the user's saved figures, the newest first.
#[tauri::command]
pub fn figure_copies(app: AppHandle, path: String) -> Result<Vec<crate::portal_menu::FigureCopy>, String> {
    crate::portal_menu::copies(&app, &path)
}

/// Puts an earlier copy of a saved figure back in its place. `left` is for one
/// that undoes a change.
#[tauri::command]
pub fn restore_figure(app: AppHandle, path: String, copy: String, left: Option<String>) -> Result<(), String> {
    crate::portal_menu::restore(&app, &path, &copy, left.as_deref())
}

#[tauri::command]
pub async fn close_portal_menu(app: AppHandle) {
    // The game takes a button still held down as a press of its own.
    let _ = tauri::async_runtime::spawn_blocking(|| crate::pads::until_let_go(&["South", "East"])).await;
    let handle = app.clone();
    let _ = app.run_on_main_thread(move || {
        if crate::portal_menu::showing(&handle) {
            crate::portal_menu::close(&handle);
        }
    });
}

/// Opens the portal menu over the running game, from the Portal button in
/// the bar over it, for a player whose pad Omoio can't read. Off the main
/// thread and async: making a window from a synchronous command deadlocks
/// on Windows (`WebviewWindowBuilder::new`, "Known issues", tauri 2.11.5).
#[tauri::command]
pub async fn open_portal_menu(app: AppHandle) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || crate::portal_menu::open_by_button(&app))
        .await
        .map_err(|e| e.to_string())?
}

/// The kind of pad that opened the menu, to name its buttons as printed.
#[tauri::command]
pub fn portal_menu_family() -> String {
    crate::portal_menu::family()
}

/// What the menu shows instead of itself over a Skylanders game it isn't
/// offered in. `None` where it works.
#[tauri::command]
pub fn portal_menu_note(app: AppHandle) -> Option<String> {
    crate::portal_menu::note(&app)
}

/// The line the menu shows when a pad was plugged in after the running game
/// started, which plays nothing in it until the next start (pads.rs,
/// `plugged_since_start`). `None` otherwise.
#[tauri::command]
pub fn late_pad_note(app: AppHandle) -> Option<String> {
    app.state::<crate::session::Session>().playing()?;
    crate::pads::plugged_since_start().then(|| {
        "A controller Omoio found after the game started plays from the game's next start.".to_string()
    })
}

/// The Skylanders game running now, so the menu lays itself out for it.
/// `None` when nothing runs or the title doesn't say which game it is.
#[tauri::command]
pub fn portal_game(app: AppHandle) -> Option<crate::core::figures::Game> {
    let playing = app.state::<Session>().playing()?;
    crate::core::figures::game_from_title(&playing.title)
}

/// Whether the running game takes the figures its emulator makes, so the
/// menu can say why before making one the game would turn away. Off the
/// interface thread: the first ask after a download reads every pack.
#[tauri::command]
pub async fn portal_made_figures(app: AppHandle) -> crate::core::community::MadeFigures {
    let Some(playing) = app.state::<Session>().playing() else {
        return crate::core::community::MadeFigures::default();
    };
    let Some(backend) = crate::backends::for_console(playing.console) else {
        return crate::core::community::MadeFigures::default();
    };
    tauri::async_runtime::spawn_blocking(move || backend.made_figures(&app, &playing.title))
        .await
        .unwrap_or_default()
}

/// Everything held on any pad, for a menu any player may use. Nothing while
/// another program is in front, so Omoio's menus never act on presses meant
/// for it. Asked of Windows rather than of the page's focus: the page loses
/// focus to the web view inside it the moment the window gains it (tao sends
/// `Focused(false)` on `WM_KILLFOCUS` when wry moves focus into WebView2),
/// so the page almost never believes it is in front. The running game's
/// windows count as Omoio's, since the one that keeps Cemu from hearing the
/// pad can be in front for a moment.
#[tauri::command]
pub fn pads_held(app: AppHandle, window: tauri::Window) -> Vec<&'static str> {
    // The portal menu's page lives on hidden between opens, and one hidden
    // before it heard so would otherwise act on presses made in the game.
    if !crate::portal_menu::hears(window.label(), crate::portal_menu::showing(&app)) {
        return Vec::new();
    }
    // A friend's game is in front, in a window of Omoio's.
    if crate::coop::visit_in_front(&app) {
        return Vec::new();
    }
    let mut ours = vec![std::process::id()];
    ours.extend(app.state::<Session>().pid());
    if !crate::backends::rpcs3::overlay::front_belongs_to(&ours) {
        return Vec::new();
    }
    crate::pads::held_anywhere()
}

/// Whether Steam is open. It can take a pad for its own use, or some of its
/// buttons, so the Controller screen names it. Async, since looking through
/// every process takes a moment and a plain command would hold the window up.
#[tauri::command]
pub async fn steam_running() -> bool {
    crate::pads::has_steam(&crate::pads::processes())
}

/// Every character the running game's emulator can make a figure of that
/// the game reads on its console, each with its element and kind.
#[tauri::command]
pub async fn figure_characters(app: AppHandle) -> Result<Vec<crate::core::figures::Offer>, String> {
    let (backend, pid) = running_emulator(&app)?;
    let playing = app.state::<Session>().playing().ok_or("Start a game first.")?;
    let game = crate::core::figures::game_from_title(&playing.title);
    let handle = app.clone();
    let asked = std::time::Instant::now();
    let characters = tauri::async_runtime::spawn_blocking(move || {
        crate::portal_menu::characters(&handle, backend, playing.console, game, pid)
    })
    .await;
    // Dolphin's list is read by asking about each figure through its
    // windows, which players saw as a menu slow to open (December 2026).
    let took = asked.elapsed();
    if took >= SLOW_READ {
        let line = format!("read the figure list in {} ms", took.as_millis());
        app.state::<Session>().note(&line);
        crate::omoio_log::line(&format!("portal: {line}"));
    }
    // Even when the errand panicked, so the game is let hear again.
    crate::portal_menu::take_front(&app);
    let characters = characters.map_err(|e| e.to_string())?;
    let characters = crate::core::editions::completed(characters?, game);
    Ok(crate::core::figures::offers(characters, game, playing.console))
}

/// A new figure on the portal: what the portal holds now, and the figure's
/// file.
#[derive(serde::Serialize)]
pub struct Made {
    names: Vec<String>,
    path: String,
}

/// Has the emulator make a new figure of a character, kept in the figures
/// folder, and put it on the portal in `slot`, counted from 0.
#[tauri::command]
pub async fn portal_create(
    app: AppHandle,
    slot: usize,
    character: crate::core::figures::Character,
) -> Result<Made, String> {
    let (backend, pid) = running_emulator(&app)?;
    let file = crate::portal_menu::new_figure(&app, &character.name)?;
    let path = file.clone();
    let made = character.clone();
    let asked = std::time::Instant::now();
    let names = tauri::async_runtime::spawn_blocking(move || {
        let numbers = Some([character.id, character.variant]);
        crate::portal_lock::host_puts(pid, slot, &path, numbers, || backend.portal_create(pid, slot, &character, &path))
    })
    .await;
    // Even when the errand panicked, so the game is let hear again.
    crate::portal_menu::take_front(&app);
    let names = names.map_err(|e| e.to_string())?;
    let what = format!("made {} ({} {:#06x}) on slot {slot}", made.name, made.id, made.variant);
    note_portal(&app, &what, asked, &names);
    // The emulator can write the figure and only then run into a problem, so
    // a file it wrote is recorded as its character either way.
    if file.is_file() {
        crate::portal_menu::made(&app, &file, &made);
        crate::figure_notes::putting_on(pid, &file);
    }
    let names = names?;
    crate::figure_notes::put_on(pid, slot, &file, Some(made.id), &names);
    let path = file.to_string_lossy().into_owned();
    crate::portal_menu::used(&app, &path);
    Ok(Made { names: crate::portal_lock::as_shown(names), path })
}

/// `portal_create`, with the figure off the portal afterwards. `slot` has to be
/// free, since one made by the emulator's own figure maker is on there for a
/// moment. `None` where windows do all the work: the halves of a swapper, which
/// this is for, never go on together there, and it would only take longer.
#[tauri::command]
pub async fn portal_make(app: AppHandle, slot: usize, character: crate::core::figures::Character) -> Result<Option<Made>, String> {
    let (backend, pid) = running_emulator(&app)?;
    let file = crate::portal_menu::new_figure(&app, &character.name)?;
    let (path, made) = (file.clone(), character.clone());
    let asked = std::time::Instant::now();
    let names = tauri::async_runtime::spawn_blocking(move || {
        backend.portal_is_quiet(pid).then(|| make_aside(backend, pid, slot, &character, &path))
    })
    .await;
    // Even when the errand panicked, so the game is let hear again.
    crate::portal_menu::take_front(&app);
    let Some(names) = names.map_err(|e| e.to_string())? else { return Ok(None) };
    let what = format!("made {} ({} {:#06x}) through slot {slot} and left it off", made.name, made.id, made.variant);
    note_portal(&app, &what, asked, &names);
    // As in `portal_create`, also after a problem.
    if file.is_file() {
        crate::portal_menu::made(&app, &file, &made);
        crate::figure_notes::putting_on(pid, &file);
    }
    Ok(Some(Made { names: crate::portal_lock::as_shown(names?), path: file.to_string_lossy().into_owned() }))
}

/// Has the emulator make a figure of `character` into `file`, off the portal
/// afterwards. One that can only make it by putting it on does so in `slot`.
/// Gives what the portal holds.
pub(crate) fn make_aside(
    backend: &dyn EmulatorBackend,
    pid: u32,
    slot: usize,
    character: &crate::core::figures::Character,
    file: &Path,
) -> Result<Vec<String>, String> {
    if backend.portal_make(pid, character, file)? {
        return Ok(crate::portal_lock::with(pid, |portal| portal.on.clone()));
    }
    let numbers = Some([character.id, character.variant]);
    crate::portal_lock::host_puts(pid, slot, file, numbers, || backend.portal_create(pid, slot, character, file))?;
    // Long enough for the game to have seen it, so it is told of the figure
    // leaving too (portal_ipc.rs, `SETTLE`).
    std::thread::sleep(std::time::Duration::from_millis(300));
    crate::portal_lock::clears(pid, slot, || backend.portal_clear(pid, slot))
}

/// The pad button that opens the portal menu, as a place on the pad.
#[tauri::command]
pub fn portal_button(app: AppHandle) -> String {
    crate::portal_menu::button(&app)
}

#[tauri::command]
pub fn set_portal_button(app: AppHandle, button: String) -> Result<(), String> {
    crate::portal_menu::set_button(&app, &button)
}

const FIGURE_NOT_SAVED: &str = "Couldn't save this figure. Check the drive it's on.";
const SWAP_NOT_SAVED: &str =
    "Couldn't save the figure that came off, and the new one didn't go on. Check the drive they're on.";

/// Takes the figure in `slot` off, and says whether its file was saved too.
pub(crate) fn take_off(backend: &dyn EmulatorBackend, pid: u32, slot: usize) -> (Result<Vec<String>, String>, bool) {
    let mut saved = true;
    let names = crate::portal_lock::clears(pid, slot, || {
        let names;
        (names, saved) = crate::backends::portal_ipc::noting_saved(|| backend.portal_clear(pid, slot));
        names
    });
    (names, saved)
}

#[tauri::command]
pub async fn portal_clear(app: AppHandle, slot: usize) -> Result<Vec<String>, String> {
    let (backend, pid) = running_emulator(&app)?;
    let asked = std::time::Instant::now();
    let cleared = tauri::async_runtime::spawn_blocking(move || take_off(backend, pid, slot)).await;
    // Even when the errand panicked, so the game is let hear again.
    crate::portal_menu::take_front(&app);
    let (names, saved) = cleared.map_err(|e| e.to_string())?;
    note_portal(&app, &format!("took slot {slot} off{}", if saved { "" } else { ", not saved" }), asked, &names);
    if names.is_ok() {
        crate::figure_notes::took_off(pid, slot);
    }
    if !saved {
        // The menu reads the portal again after this, and finds the slot empty.
        return Err(FIGURE_NOT_SAVED.to_string());
    }
    names.map(crate::portal_lock::as_shown)
}

/// Writes down a change on the portal, with how long it took and what the
/// portal held after, in the running game's log and in Omoio's own. A game
/// stuck at a figure change left no trace of what was done before it (21
/// reports of Giants on the PS3, October to December 2026), so the next one
/// does.
pub(crate) fn note_portal(app: &AppHandle, what: &str, asked: std::time::Instant, names: &Result<Vec<String>, String>) {
    let answer = match names {
        Ok(names) => {
            let held: Vec<String> = crate::portal_lock::as_logged(names)
                .iter()
                .enumerate()
                .filter(|(_, name)| !name.is_empty())
                .map(|(slot, name)| format!("{slot} {name}"))
                .collect();
            format!("portal holds [{}]", held.join(", "))
        }
        Err(why) => format!("failed: {why}"),
    };
    let line = format!("portal: {what} in {} ms, {answer}", asked.elapsed().as_millis());
    app.state::<Session>().note(&line);
    crate::omoio_log::line(&line);
}

/// The running game's toy, and for Disney Infinity which game it is, so the
/// toy's menu lays itself out for it. `None` while nothing runs and for a
/// game played without a toy.
#[tauri::command]
pub fn toy_game(app: AppHandle) -> Option<crate::toy_menu::ToyGame> {
    crate::toy_menu::game(&app)
}

/// What each place of the running game's toy holds, by place, empty where
/// nothing is. Like the portal's errands, each of these takes a moment, as
/// the emulator's own window may do the work, so they run off the interface
/// thread, and the menu takes the front back after.
#[tauri::command]
pub async fn toy_places(app: AppHandle) -> Result<Vec<String>, String> {
    let crate::toy_menu::Running { backend, pid, game } = crate::toy_menu::running(&app)?;
    let toy = game.toy;
    let places = tauri::async_runtime::spawn_blocking(move || backend.toy_places(pid, toy)).await;
    // Even when the errand panicked, so the game is let hear again.
    crate::portal_menu::take_front(&app);
    let places = places.map_err(|e| e.to_string())??;
    crate::toy_menu::after_read(&app, &game, pid, &places);
    Ok(places)
}

/// Puts one of the player's figures in `place`, counted from 0. A copy of
/// it is kept first, before the emulator opens it. A figure that went on is
/// remembered as used, so the menu lists it first next time.
#[tauri::command]
pub async fn toy_load(app: AppHandle, place: usize, path: String) -> Result<crate::toy_menu::ToyMade, String> {
    let running = crate::toy_menu::running(&app)?;
    let (backend, pid, game) = (running.backend, running.pid, running.game.clone());
    crate::toy_menu::before_load(&app, &game, place, Path::new(&path))?;
    let (toy, file, handle) = (game.toy, PathBuf::from(&path), app.clone());
    let loaded = tauri::async_runtime::spawn_blocking(move || {
        crate::backends::portal_ipc::noting_saved(|| {
            crate::toy_menu::put_on(&handle, &running, place, || backend.toy_load(pid, toy, place, &file))
        })
    })
    .await;
    // Even when the errand panicked, so the game is let hear again.
    crate::portal_menu::take_front(&app);
    let (places, saved) = loaded.map_err(|e| e.to_string())?;
    let places = put_over(places, saved)?;
    crate::toy_menu::after_load(&app, &game, pid, Path::new(&path), place, &places);
    Ok(crate::toy_menu::ToyMade { path, places, saved })
}

/// What went wrong as a figure was put on its toy, which is more than its
/// own trouble when the figure it was put over came off unsaved.
fn put_over(places: Result<Vec<String>, String>, saved: bool) -> Result<Vec<String>, String> {
    places.map_err(|why| if saved { why } else { SWAP_NOT_SAVED.to_string() })
}

/// Takes the figure in `place` off the running game's toy.
#[tauri::command]
pub async fn toy_remove(app: AppHandle, place: usize) -> Result<Vec<String>, String> {
    let crate::toy_menu::Running { backend, pid, game } = crate::toy_menu::running(&app)?;
    let toy = game.toy;
    let removed = tauri::async_runtime::spawn_blocking(move || {
        let removed = crate::backends::portal_ipc::noting_saved(|| backend.toy_remove(pid, toy, place));
        came_off();
        removed
    })
    .await;
    // Even when the errand panicked, so the game is let hear again.
    crate::portal_menu::take_front(&app);
    let (places, saved) = removed.map_err(|e| e.to_string())?;
    if let Ok(places) = &places {
        crate::toy_menu::after_remove(&app, &game, pid, place, places);
    }
    if !saved {
        // The figure is off all the same, and the menu reads the places
        // again after this.
        return Err(FIGURE_NOT_SAVED.to_string());
    }
    places
}

/// Every figure the running game's emulator can make that the game takes,
/// each with the places it may go in.
#[tauri::command]
pub async fn toy_offers(app: AppHandle) -> Result<Vec<crate::toy_menu::ToyOffer>, String> {
    let crate::toy_menu::Running { backend, pid, game } = crate::toy_menu::running(&app)?;
    let handle = app.clone();
    let offers =
        tauri::async_runtime::spawn_blocking(move || crate::toy_menu::offers(&handle, backend, pid, &game)).await;
    // Even when the errand panicked, so the game is let hear again.
    crate::portal_menu::take_front(&app);
    offers.map_err(|e| e.to_string())?
}

/// Has the emulator make a new figure, kept in its toy's folder, and put it
/// in `place`, counted from 0. `number` and `series` are one of the figures
/// `toy_offers` gave.
#[tauri::command]
pub async fn toy_create(
    app: AppHandle,
    place: usize,
    number: u32,
    series: Option<u8>,
) -> Result<crate::toy_menu::ToyMade, String> {
    let running = crate::toy_menu::running(&app)?;
    let (backend, pid, game) = (running.backend, running.pid, running.game.clone());
    let (figure, file) = crate::toy_menu::before_create(&app, &game, place, number, series)?;
    let (toy, made, path, handle) = (game.toy, figure.clone(), file.clone(), app.clone());
    let created = tauri::async_runtime::spawn_blocking(move || {
        crate::backends::portal_ipc::noting_saved(|| {
            crate::toy_menu::put_on(&handle, &running, place, || backend.toy_create(pid, toy, place, &made, &path))
        })
    })
    .await;
    // Even when the errand panicked, so the game is let hear again.
    crate::portal_menu::take_front(&app);
    let (places, saved) = created.map_err(|e| e.to_string())?;
    // The emulator can write the figure and only then run into a problem, so
    // a file it wrote is recorded as its figure either way.
    if file.is_file() {
        crate::toy_menu::made(&app, toy, &file, &figure);
    }
    let places = put_over(places, saved)?;
    crate::toy_menu::after_create(&app, &game, pid, &file, place, &places);
    Ok(crate::toy_menu::ToyMade { path: file.to_string_lossy().into_owned(), places, saved })
}

/// Moves the figure in `from` of the running game's Toy Pad to `to`, both
/// counted from 0, as a player lifts a figure and puts it down on another
/// place when the game asks. `to` may be `from`: the figure is lifted and
/// put back.
#[tauri::command]
pub async fn toypad_move(app: AppHandle, from: usize, to: usize) -> Result<Vec<String>, String> {
    let crate::toy_menu::Running { backend, pid, game } = crate::toy_menu::running(&app)?;
    crate::toy_menu::before_move(&game, from, to)?;
    let places = tauri::async_runtime::spawn_blocking(move || backend.toypad_move(pid, from, to)).await;
    // Even when the errand panicked, so the game is let hear again.
    crate::portal_menu::take_front(&app);
    let places = places.map_err(|e| e.to_string())??;
    crate::toy_menu::after_move(&app, &game, pid, from, to, &places);
    Ok(places)
}

/// The light the game last asked of each of the running game's Toy Pad's
/// three pads, centre, left and right, so the menu lights its pads as the
/// game lit them. `None` where the emulator can't say. The menu asks this
/// over and over while it is open, so it leaves the front where it is,
/// unlike the errands above. Off the interface thread all the same, since
/// an emulator that doesn't answer is waited for.
#[tauri::command]
pub async fn toypad_lights(app: AppHandle) -> Option<Vec<crate::core::dimensions::PadLight>> {
    let crate::toy_menu::Running { backend, pid, game } = crate::toy_menu::running(&app).ok()?;
    if game.toy != crate::core::toys::Toy::ToyPad {
        return None;
    }
    let lights = tauri::async_runtime::spawn_blocking(move || backend.toypad_lights(pid)).await.ok()??;
    Some(lights.into())
}

/// The player's figure files for the running game's toy that the game
/// takes, the ones used lately first.
#[tauri::command]
pub fn toy_files(app: AppHandle) -> Vec<crate::toy_menu::ToyFile> {
    crate::toy_menu::files(&app)
}

/// Gives one of the player's toy figures the name they typed, and resolves
/// to its new path.
#[tauri::command]
pub fn rename_toy_figure(app: AppHandle, path: String, name: String) -> Result<String, String> {
    crate::toy_menu::rename(&app, &path, &name)
}

/// Moves one of the player's toy figures to the Recycle Bin.
#[tauri::command]
pub fn delete_toy_figure(app: AppHandle, path: String) -> Result<(), String> {
    crate::toy_menu::delete(&app, &path)
}

/// The figures' pictures a game has so far: the running game's when no
/// title id is given, which is how the portal menu asks, and the base and
/// Toy Pad menus.
#[tauri::command]
pub async fn figure_pictures(
    app: AppHandle,
    title_id: Option<String>,
) -> Result<crate::figure_pictures::Pictures, String> {
    off_the_window(move || {
        let title_id = match title_id {
            Some(id) => id,
            None => app.state::<Session>().playing().ok_or("Start a game first.")?.title_id,
        };
        let library = Library::load(&library_path(&app)?);
        let game = library.games().iter().find(|game| game.title_id == title_id);
        crate::figure_pictures::pictures(&app, &title_id, game)
    })
    .await?
}

/// Reads the figures' pictures out of the user's own copy of the game.
/// Resolves to how many were kept, or, for a copy that can't be read as it
/// is, to what a temporary copy would take until `copy` says to make one.
#[tauri::command]
pub async fn get_figure_pictures(
    app: AppHandle,
    title_id: String,
    copy: Option<bool>,
) -> Result<crate::figure_pictures::Got, String> {
    let (backend, game) = game_and_emulator(&app, &title_id)?;
    crate::figure_pictures::get(app, backend, game, copy.unwrap_or(false)).await
}

/// The Skylanders the user has played, for their overview.
#[tauri::command]
pub async fn used_skylanders(app: AppHandle) -> Result<Vec<crate::portal_menu::UsedSkylander>, String> {
    off_the_window(move || crate::portal_menu::used_skylanders(&app)).await
}

/// One saved Skylander's upgrades by name, with their icons, each bought or
/// not. By its file, as `used_skylanders` gives it. `None` for one with no upgrades to show.
#[tauri::command]
pub async fn skylander_upgrades(app: AppHandle, path: String) -> Result<Option<crate::upgrades::SkylanderUpgrades>, String> {
    Ok(crate::upgrades::of(&omoio_data_dir(&app)?, Path::new(&path), crate::figure_pictures::READS_UPGRADES, crate::figure_pictures::READS_ALL_ICONS))
}

/// What every hat read from the user's games does, for the Skylanders page.
#[tauri::command]
pub async fn skylander_hats(app: AppHandle) -> Result<crate::hat_stats::Overview, String> {
    off_the_window(move || Ok(crate::hat_stats::overview(&omoio_data_dir(&app)?, crate::figure_pictures::READS_HATS))).await?
}

/// Which hats, trinkets and Legendary Treasures the player has in each of
/// their Skylanders games, from the games' own saves. `null` for a game whose
/// saves can't tell. `worn` is what their figures wear, which the page has
/// from `used_skylanders`: going through every figure file again for it took
/// as long as that did.
#[tauri::command]
pub async fn collected_hats(app: AppHandle, worn: crate::collected_hats::Worn) -> Result<Vec<crate::collected_hats::InGame>, String> {
    off_the_window(move || Ok(crate::collected_hats::of_library(&app, &Library::load(&library_path(&app)?), &worn))).await?
}

#[tauri::command]
pub fn stop_figure_pictures() {
    crate::figure_pictures::stop();
}

/// Every Skylanders figure and which of them are saved, for the Skylanders
/// page.
#[tauri::command]
pub async fn skylanders_collection(app: AppHandle) -> Result<crate::collection::Collection, String> {
    off_the_window(move || Ok(crate::collection::collect(&omoio_data_dir(&app)?))).await?
}

/// What is held on a pad right now, for lighting the drawing and recording a
/// button. `None` when the pad does not answer, which is how it being
/// switched on or off shows.
#[tauri::command]
pub fn pad_input(device: String) -> Option<Vec<&'static str>> {
    crate::pads::held(&device)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_swap_that_fails_also_says_the_figure_that_came_off_wasnt_saved() {
        let failed = || Err("Cemu couldn't put that figure on the Toy Pad.".to_string());
        assert_eq!(put_over(failed(), true), failed());
        assert_eq!(put_over(failed(), false), Err(SWAP_NOT_SAVED.to_string()));
        // One that went on is on, whatever became of the other.
        assert_eq!(put_over(Ok(vec!["Batman".into()]), false), Ok(vec!["Batman".to_string()]));
    }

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
        let source = include_str!("commands.rs").replace('\r', "");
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

    #[test]
    fn a_scan_counts_what_it_left_out_but_not_updates() {
        use crate::import::Error;
        let mut result = ScanResult::default();
        let mut leave = |why: &str| {
            left_out(&mut result, Path::new("D:\\Games\\Giants"), why);
            result.not_games
        };
        assert_eq!(leave(&Error::NoProgram.to_string()), 1);
        assert_eq!(leave(&Error::EncryptedBy3k3y.to_string()), 2);
        assert_eq!(leave(&Error::IsAnUpdate.to_string()), 2);
        assert_eq!(leave("This is add-on content, not a game. Import the game itself first."), 2);
        assert_eq!(leave("This .wua holds a game update, not the game. Omoio can add an update that is a folder with code, content and meta in it."), 2);
        assert_eq!(leave("This is an add-on for a 3DS game, which Omoio doesn't install yet. Import the game itself."), 2);
    }

    #[test]
    fn a_game_that_does_not_fit_is_told_both_sizes() {
        const MB: u64 = 1 << 20;
        let said = no_room(700 * MB, 600 * MB + 1);
        assert!(said.contains("needs 700 MB unpacked") && said.contains("has 600 MB free"), "{said}");
        let (needed, free) = ((7.84 * 1024.0) as u64 * MB, (7.83 * 1024.0) as u64 * MB);
        let said = no_room(needed, free);
        assert!(said.contains("needs 7.9 GB unpacked") && said.contains("has 7.8 GB free"), "{said}");
    }

    #[test]
    fn the_games_folder_is_never_one_that_goes_with_omoio() {
        let dir = std::env::temp_dir().join(format!("omoio-own-folder-{}", std::process::id()));
        let own = dir.join("Omoio");
        std::fs::create_dir_all(own.join("Games")).unwrap();
        std::fs::create_dir_all(dir.join("Omoio games")).unwrap();
        assert!(is_inside(&own, &own));
        assert!(is_inside(&own.join("Games"), &own));
        assert!(is_inside(&dir.join("OMOIO").join("games"), &own));
        assert!(!is_inside(&dir.join("Omoio games"), &own));
        assert!(!is_inside(&dir, &own));
        assert!(is_inside(&own.join("cemu").join("Not made yet"), &own));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[cfg(windows)]
    #[test]
    fn a_game_unpacked_but_not_added_is_added_later() {
        use crate::core::ctr::tests::{program, TITLE};
        let dir = std::env::temp_dir().join(format!("omoio-unpacked-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let (library, note, place) = (dir.join("library.json"), dir.join("unpacking.txt"), dir.join("Game"));
        std::fs::create_dir_all(&place).unwrap();
        std::fs::write(place.join("Game.cxi"), program(TITLE)).unwrap();
        std::fs::write(&library, "{}").unwrap();
        crate::leftovers::add(&note, &place);

        let locked = std::os::windows::fs::OpenOptionsExt::share_mode(std::fs::OpenOptions::new().read(true), 0)
            .open(&library)
            .unwrap();
        assert!(!add_unpacked(&library, &note, &place));
        assert_eq!(crate::leftovers::noted(&note), [place.clone()], "tried again at the next start");
        drop(locked);
        assert!(add_unpacked(&library, &note, &place));
        assert_eq!(Library::load(&library).games()[0].path, place.join("Game.cxi"));
        assert!(!note.exists());

        // One that couldn't be used is never added, however little of it
        // could be deleted.
        crate::leftovers::add(&note, &place);
        let part = on_its_way_out(&note, &place);
        assert!(archive::is_partial(&part) && part.exists());
        assert_eq!(crate::leftovers::noted(&note), [part.clone()]);
        std::fs::rename(&part, &place).unwrap();
        crate::leftovers::forget(&note, &part);

        // A second copy of it, or a folder with no game in it, is only
        // forgotten.
        let (second, empty) = (dir.join("Game (2)"), dir.join("Empty"));
        std::fs::create_dir_all(&second).unwrap();
        std::fs::create_dir_all(&empty).unwrap();
        std::fs::write(second.join("Game.cxi"), program(TITLE)).unwrap();
        for folder in [&second, &empty, &dir.join("Gone")] {
            crate::leftovers::add(&note, folder);
            assert!(!add_unpacked(&library, &note, folder));
            assert!(!note.exists());
        }
        assert!(second.exists());
        assert_eq!(Library::load(&library).games().len(), 1);
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn game(title_id: &str, path: &Path) -> Game {
        Game { path: path.to_path_buf(), ..Game::not_set_up(Console::Ps3, title_id.into(), title_id.into()) }
    }

    #[test]
    fn a_scan_leaves_alone_only_a_game_that_is_where_it_was() {
        let there = std::env::temp_dir();
        let gone = there.join("omoio-never-here");
        let library = [game("BLES00001", &there), game("BLES00002", &gone), game("BLES00003", Path::new(""))];
        let known = |id| known(library.iter(), &game(id, &there));
        assert_eq!(known("BLES00001"), Known::Here);
        assert_eq!(known("BLES00002"), Known::Lost, "its drive has another letter now");
        assert_eq!(known("BLES00003"), Known::Lost, "noted from the catalogue");
        assert_eq!(known("BLES00004"), Known::New);

        let dir = there.join(format!("omoio-deleted-{}", std::process::id()));
        let deleted = dir.join("$Recycle.Bin").join("$RABC");
        std::fs::create_dir_all(&deleted).unwrap();
        let had = [game("BLES00001", &deleted)];
        assert_eq!(super::known(had.iter(), &game("BLES00001", &there)), Known::Lost, "an older scan took the deleted copy");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Disc dumpers call every image game.wux, and its id is made of its name.
    #[test]
    fn a_scan_never_turns_a_lost_disc_image_into_another_game() {
        let image = |title: &str, size_bytes: u64, path: &str| Game {
            console: Console::WiiU,
            title: title.into(),
            size_bytes,
            ..game("WUD0000000000001", Path::new(path))
        };
        let known = |had: Game, found: Game| known([had].iter(), &found);
        let trap_team = || image("Skylanders Trap Team", 7, "Q:/gone/Trap Team/game.wux");
        assert_eq!(known(trap_team(), image("Skylanders SWAP Force", 7, "Q:/new/game.wux")), Known::Another);
        assert_eq!(known(trap_team(), image("game", 7, "Q:/new/game.wux")), Known::Another);
        assert_eq!(known(trap_team(), image("Skylanders Trap Team", 7, "Q:/new/game.wux")), Known::Lost);
        let unnamed = || image("game", 7, "Q:/gone/game.wux");
        assert_eq!(known(unnamed(), image("game", 8, "Q:/new/game.wux")), Known::Another, "another size");
        assert_eq!(known(unnamed(), image("Skylanders SWAP Force", 8, "Q:/new/game.wux")), Known::Another);
        assert_eq!(known(unnamed(), image("game", 7, "Q:/new/game.wux")), Known::Lost);
        let whole = |path| image("game", 7, path);
        assert_eq!(known(whole("Q:/Zelda/game.wud"), whole("Q:/Mario/game.wud")), Known::Another);
        assert_eq!(known(whole("Q:/Zelda/game.wud"), whole("R:/new/Zelda/game.wud")), Known::Lost);
    }

    #[test]
    fn a_second_copy_of_a_lost_game_is_already_there() {
        let there = std::env::temp_dir();
        let library = [game("BLES00001", Path::new("Q:/gone"))];
        let found = [game("BLES00001", &there)];
        assert_eq!(known(found.iter().chain(&library), &game("BLES00001", &there)), Known::Here);
    }

    /// The second Omoio here is this test's own program, started once more to
    /// run only this test, which then waits.
    #[test]
    fn a_second_omoio_leaves_the_game_the_first_one_unpacks() {
        const SECOND: &str = "OMOIO_TEST_SECOND";
        if std::env::var_os(SECOND).is_some() {
            std::thread::sleep(std::time::Duration::from_secs(30));
            return;
        }
        let dir = std::env::temp_dir().join(format!("omoio-second-{}", std::process::id()));
        let (note, part) = (dir.join("unpacking.txt"), dir.join("Game.omoio-part"));
        crate::leftovers::add(&note, &part);
        assert_eq!(left_unpacking(&note), [part.clone()], "left behind by an Omoio that is gone");
        let mut second = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "commands::tests::a_second_omoio_leaves_the_game_the_first_one_unpacks"])
            .env(SECOND, "1")
            .stdout(std::process::Stdio::null())
            .spawn()
            .unwrap();
        let left = left_unpacking(&note);
        second.kill().unwrap();
        second.wait().unwrap();
        let _ = std::fs::remove_dir_all(&dir);
        assert!(left.is_empty());
    }

    #[test]
    fn a_game_found_again_keeps_the_id_everything_is_kept_under() {
        let image = |title_id: &str, title: &str, path: &str| Game {
            console: Console::WiiU,
            title: title.into(),
            ..game(title_id, Path::new(path))
        };
        let had = image("WUD0000000000001", "Skylanders Trap Team", "Q:\\gone\\Trap Team (Europe).wux");
        let other = image("WUD0000000000002", "Other", "Q:\\gone\\Other.wux");
        let library = [Game { update_version: Some("01.02".into()), ..had.clone() }, other.clone()];
        let renamed = image("WUD0000000000003", "Skylanders Trap Team", "Q:\\new\\tt.wux");
        let again = found_again(&library, &had.title_id, renamed.clone()).unwrap();
        assert_eq!((again.title_id.as_str(), again.path.as_path()), ("WUD0000000000001", renamed.path.as_path()));
        assert_eq!(again.update_version.as_deref(), Some("01.02"));
        assert_eq!(found_again(&library, &had.title_id, other), None, "another game of the library's");
        let swap_force = image("WUD0000000000004", "Skylanders SWAP Force", "Q:\\new\\sf.wux");
        assert_eq!(found_again(&library, &had.title_id, swap_force), None);
        assert_eq!(found_again(&[game("BLES00001", Path::new("Q:\\a"))], "BLES00001", game("BLES00002", Path::new("Q:\\b"))), None);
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

    #[test]
    fn a_drives_own_trouble_is_never_called_a_damaged_archive() {
        use std::io::{Error, ErrorKind};
        let full = Error::from(ErrorKind::StorageFull);
        assert!(not_written(&full, Some(4096)).contains("is full"));
        assert!(not_written(&full, Some(50 << 30)).contains("too large"), "a FAT32 drive with room left");
        assert_eq!(not_written(&Error::from(ErrorKind::NotFound), None), NO_GAMES_FOLDER);
        assert!(not_written(&Error::from(ErrorKind::PermissionDenied), Some(1)).contains("Couldn't write"));
    }

    #[test]
    fn only_a_folder_omoio_was_unpacking_into_is_tidied_away() {
        assert!(archive::is_partial(Path::new("D:\\Games\\Game (2).omoio-part")));
        assert!(!archive::is_partial(Path::new("D:\\Games\\Game")));
        assert!(!archive::is_partial(Path::new("D:\\")));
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

    #[test]
    fn only_a_file_in_the_logs_folder_is_read_as_a_log() {
        let root = std::env::temp_dir().join(format!("omoio-kept-log-{}", std::process::id()));
        let (logs, beside) = (root.join("logs"), root.join("logs-too"));
        std::fs::create_dir_all(&logs).unwrap();
        std::fs::create_dir_all(&beside).unwrap();
        std::fs::write(logs.join("BCES00850-1.log"), "kept").unwrap();
        std::fs::write(root.join("settings.json"), "secret").unwrap();
        std::fs::write(beside.join("secret.log"), "secret").unwrap();
        // A link to a folder, which anyone may make, unlike one to a file.
        let link = logs.join("out");
        crate::core::files::link_folder(&link, &beside);
        assert!(link.join("secret.log").is_file(), "the link is there to be refused");

        let log = kept_log(&logs, &logs.join("BCES00850-1.log")).unwrap();
        assert_eq!(std::fs::read_to_string(log).unwrap(), "kept");
        for refused in [
            logs.join("..").join("settings.json"),
            logs.join("..\\logs-too\\secret.log"),
            link.join("secret.log"),
            root.join("settings.json"),
            beside.join("secret.log"),
            PathBuf::from("C:\\Windows\\win.ini"),
            PathBuf::from("..\\settings.json"),
            PathBuf::from("BCES00850-1.log"),
            PathBuf::from("\\\\127.0.0.1\\nothing\\x.log"),
            logs.clone(),
            logs.join("gone.log"),
        ] {
            assert_eq!(kept_log(&logs, &refused), None, "{}", refused.display());
        }
        // The logs folder may itself be reached through a link.
        let through = root.join("moved");
        crate::core::files::link_folder(&through, &logs);
        assert!(kept_log(&through, &through.join("BCES00850-1.log")).is_some());

        let _ = std::fs::remove_dir(&link);
        let _ = std::fs::remove_dir(&through);
        let _ = std::fs::remove_dir_all(&root);
    }
}
