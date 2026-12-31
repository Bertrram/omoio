//! The Skylanders portal: its menu, and putting figures on and taking them off.

use crate::backends::EmulatorBackend;
use crate::session::Session;
use std::path::{Path, PathBuf};
use super::running_emulator;
use tauri::{AppHandle, Manager};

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

/// The traps of the game mode that is on.
#[tauri::command]
pub async fn run_traps(app: AppHandle) -> Vec<crate::portal_menu::Figure> {
    crate::portal_menu::run_traps(&app)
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

pub(super) const FIGURE_NOT_SAVED: &str = "Couldn't save this figure. Check the drive it's on.";
pub(super) const SWAP_NOT_SAVED: &str =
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
