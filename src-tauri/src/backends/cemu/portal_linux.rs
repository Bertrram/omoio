//! The Linux half of portal.rs: Cemu's portal, its input settings window and
//! its messages.
//!
//! The portal server of the build of Cemu made for Omoio is the same as on
//! Windows (portal_server.rs). What portal.rs does with window messages, this
//! does over AT-SPI (backends/qt.rs) to Cemu's GTK windows: menu items, buttons
//! and boxes by their actions and words, with no keys and no pointer. Tried on
//! the official Cemu 2.6 AppImage.

use crate::backends::portal_ipc::{free_port, Failed, Server, Slot};
use crate::backends::qt::{
    self, role, soon, Automation, IUIAutomationElement, UIA_ButtonControlTypeId, UIA_ComboBoxControlTypeId,
    UIA_EditControlTypeId, UIA_MenuItemControlTypeId, UIA_TextControlTypeId,
};
use crate::core::figures::{self, Character};
use crate::win_types::HWND;
use crate::x11;
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU16, AtomicU32, AtomicUsize, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError, TryLockError};
use std::time::{Duration, Instant};

pub const SLOTS: usize = 16;

/// The window, its menu item and its file window, as Cemu 2.6 titles them.
const WINDOW: &str = "Emulated USB Devices";
const OPEN_FIGURE: &str = "Open Skylander dump";
/// Cemu's input settings window and its menu item, both titled this.
const INPUT_SETTINGS: &str = "Input settings";
/// Cemu's figure maker and the save window it opens.
const CREATOR: &str = "Skylander Figure Creator";
const SAVE_FIGURE: &str = "Create Skylander file";

pub(super) const OWN_WINDOWS: [&str; 4] = [WINDOW, OPEN_FIGURE, CREATOR, SAVE_FIGURE];

const WAIT: Duration = Duration::from_secs(5);
const SETTLE: Duration = Duration::from_secs(2);
const SAVE_WAIT: Duration = Duration::from_secs(15);
/// The figure maker fills a list of hundreds before it shows.
const MAKER_WAIT: Duration = Duration::from_secs(60);
/// How long Cemu may take to open one of its windows while a game loads.
const START_WAIT: Duration = Duration::from_secs(20);

// The portal server's half, and what else both systems share.
include!("portal_server.rs");

pub(super) fn title(window: HWND) -> String {
    x11::title(window.id())
}

pub(super) fn close(window: HWND) {
    x11::close(window.id());
}

/// Cemu's windows that are showing.
pub(super) fn windows_of(pid: u32) -> Vec<HWND> {
    x11::windows_of(pid).into_iter().filter(|&window| x11::visible(window)).map(HWND::of).collect()
}

pub(super) fn until(limit: Duration, mut done: impl FnMut() -> bool) {
    let end = Instant::now() + limit;
    while !done() && Instant::now() < end {
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// Cemu's main window: the one no window of Cemu's owns whose title starts
/// with its name. Over a game it is owned by Omoio's window.
pub(super) fn main_window(pid: u32) -> Option<HWND> {
    x11::windows_of(pid)
        .into_iter()
        .find(|&window| !crate::backends::qt::owned_by(pid, HWND::of(window)) && x11::title(window).starts_with("Cemu"))
        .map(HWND::of)
}

pub fn ask_to_close(pid: u32) -> bool {
    // The input settings window that keeps the game deaf is modal, so it
    // goes first.
    let _ = hush(pid, false);
    main_window(pid).is_some_and(|main| x11::close(main.id()))
}

/// Whether a message is up, which Cemu then can't close under.
pub fn asks_back(pid: u32) -> bool {
    windows_of(pid).into_iter().any(|window| is_message(window, &[]))
}

fn ui() -> Result<Automation, String> {
    Automation::new().ok_or_else(|| "Couldn't reach Cemu's windows.".to_string())
}

fn element(ui: &Automation, window: HWND) -> Result<IUIAutomationElement, String> {
    ui.window(window).ok_or_else(|| LOOKS_DIFFERENT.to_string())
}

/// Presses an item of the main window's menus, which works with the menu shut
/// and with the menu bar hidden.
fn choose(ui: &Automation, pid: u32, label: &str) -> Option<()> {
    let main = ui.window(main_window(pid)?)?;
    qt::invoke(&ui.menu_item(&main, label)?)
}

/// The first button in `within` with these words, or the one `nth` after it.
fn button(ui: &Automation, within: &IUIAutomationElement, words: &str, nth: usize) -> Result<IUIAutomationElement, String> {
    ui.of_kind(within, UIA_ButtonControlTypeId)
        .into_iter()
        .filter(|button| qt::name(button) == words)
        .nth(nth)
        .ok_or_else(|| LOOKS_DIFFERENT.to_string())
}

/// Waits for Cemu's window of this title and puts it out of sight.
pub(super) fn arrives(pid: u32, wanted: &str, limit: Duration) -> Option<HWND> {
    let found = soon(limit, || {
        let window = windows_of(pid).into_iter().find(|&w| title(w) == wanted);
        if window.is_none() {
            std::thread::sleep(Duration::from_millis(10));
        }
        window
    })?;
    qt::out_of_sight(found);
    Some(found)
}

/// The Cemu whose menu bar has been taken off.
static TIDIED: AtomicU32 = AtomicU32::new(0);

/// Takes Cemu's menu bar off the game's picture, as portal.rs does: Cemu's own
/// fullscreen hides it, and the window manager is then told the window isn't
/// fullscreen, so Omoio can place it. Called while the game runs, and done
/// once for each Cemu.
pub fn tidy(pid: u32) {
    if TIDIED.load(Ordering::SeqCst) == pid {
        return;
    }
    let (Some(main), Some(ui)) = (main_window(pid), Automation::new()) else {
        return;
    };
    let showing = ui
        .window(main)
        .is_some_and(|main| ui.of_role(&main, role::MENU_BAR).iter().any(IUIAutomationElement::is_showing));
    if showing && choose(&ui, pid, "Fullscreen").is_some() {
        // Cemu only goes fullscreen once its game has started.
        until(SETTLE, || x11::is_fullscreen(main.id()));
        if x11::is_fullscreen(main.id()) {
            x11::set_fullscreen(main.id(), false);
            TIDIED.store(pid, Ordering::SeqCst);
        }
    }
}

/// What a message of Cemu's says, and how many buttons it has.
pub(super) struct Message {
    pub(super) said: String,
    pub(super) buttons: usize,
}

/// Whether a window is a message Cemu put up, other than the ones Omoio opened
/// on purpose: GTK gives a message box the role of an alert.
pub(super) fn is_message(window: HWND, expected: &[&str]) -> bool {
    let name = title(window);
    name != INPUT_SETTINGS
        && !expected.contains(&name.as_str())
        && Automation::new()
            .and_then(|ui| ui.window(window))
            .is_some_and(|element| element.role() == role::ALERT)
}

pub(super) fn message(window: HWND) -> Option<Message> {
    let ui = Automation::new()?;
    let element = ui.window(window)?;
    let said = ui
        .of_kind(&element, UIA_TextControlTypeId)
        .iter()
        .map(qt::name)
        .filter(|text| !text.trim().is_empty())
        .collect::<Vec<_>>()
        .join("\n\n");
    Some(Message { said, buttons: ui.of_kind(&element, UIA_ButtonControlTypeId).len() })
}

/// Presses a message's button with these words, "&" left out.
pub(super) fn answer(window: HWND, words: &str) -> bool {
    let Some(ui) = Automation::new() else {
        return false;
    };
    ui.window(window).is_some_and(|element| {
        ui.of_kind(&element, UIA_ButtonControlTypeId)
            .iter()
            .find(|button| qt::name(button).replace(['&', '_'], "") == words)
            .and_then(qt::invoke)
            .is_some()
    })
}

/// Clicks OK on a message Cemu put up, so it does not sit over the game, and
/// hands on what it said.
pub(super) fn dismiss_message(pid: u32, expected: &[&str]) -> Option<String> {
    let found = windows_of(pid).into_iter().find(|&w| is_message(w, expected))?;
    let said = message(found).map(|message| message.said).unwrap_or_default();
    if !answer(found, "OK") {
        close(found);
    }
    Some(said)
}

fn message_up(pid: u32, expected: &[&str]) -> bool {
    windows_of(pid).into_iter().any(|w| is_message(w, expected))
}

/// Fills in a file window Cemu opened and presses its Open or Save button, then
/// waits for it to close. An open window has a box for a path only once asked
/// for one; a save window has its name box already.
pub(super) fn finish_file_window(pid: u32, picker: HWND, file: &Path) -> Result<(), String> {
    const DIFFERENT: &str = "Cemu's file window looks different from what Omoio knows.";
    qt::out_of_sight(picker);
    let ui = ui()?;
    // GTK shows a window a moment before it fills it.
    let (window, saving) = soon(WAIT, || {
        let window = ui.window(picker)?;
        if let Ok(save) = button(&ui, &window, "Save", 0) {
            return Some((window, Some(save)));
        }
        // The window itself is the chooser, or holds it.
        ui.of_role(&window, role::FILE_CHOOSER)
            .iter()
            .chain([&window])
            .find_map(|chooser| chooser.run("show_location"))?;
        Some((window, None))
    })
    .ok_or(DIFFERENT)?;
    let name_box = soon(WAIT, || {
        ui.of_kind(&window, UIA_EditControlTypeId).into_iter().find(IUIAutomationElement::is_showing)
    })
    .ok_or(DIFFERENT)?;
    let name = file.to_string_lossy();
    qt::set_value(&name_box, &name).ok_or(DIFFERENT)?;
    until(Duration::from_secs(2), || qt::value(&name_box) == name.as_ref());
    let accept = match saving {
        Some(save) => save,
        None => button(&ui, &window, "Open", 0).map_err(|_| DIFFERENT.to_string())?,
    };
    qt::invoke(&accept).ok_or(DIFFERENT)?;
    until(WAIT, || !windows_of(pid).contains(&picker));
    if windows_of(pid).contains(&picker) {
        close(picker);
        return Err("Cemu didn't take the figure's file. Try again.".to_string());
    }
    Ok(())
}

/// The Emulated USB Devices window, opened if it is not already, and put out of
/// sight.
fn open(pid: u32) -> Result<HWND, String> {
    if let Some(window) = windows_of(pid).into_iter().find(|&w| title(w) == WINDOW) {
        qt::out_of_sight(window);
        return Ok(window);
    }
    if main_window(pid).is_none() {
        return Err("Cemu isn't answering. Try again once the game has started.".to_string());
    }
    let ui = ui()?;
    let chosen = soon(START_WAIT, || {
        choose(&ui, pid, WINDOW).or_else(|| {
            std::thread::sleep(Duration::from_millis(100));
            None
        })
    });
    chosen.ok_or("Cemu's portal isn't ready yet. Try again in a moment.")?;
    arrives(pid, WINDOW, START_WAIT).ok_or_else(|| "Cemu's portal didn't open. Try again.".to_string())
}

pub fn ready(pid: u32) {
    if server(pid).is_some() {
        return;
    }
    let _turn = turn();
    let _ = open(pid);
}

/// What each slot holds, empty where it holds nothing. The Skylanders page is
/// made first, so its sixteen name boxes come before the other toys'.
fn read(window: HWND) -> Result<Vec<String>, String> {
    let ui = ui()?;
    let names: Vec<String> = ui
        .of_kind(&element(&ui, window)?, UIA_EditControlTypeId)
        .iter()
        .take(SLOTS)
        .map(|slot| {
            let name = qt::value(slot);
            if name == "None" {
                String::new()
            } else {
                shown(&name)
            }
        })
        .collect();
    if names.len() == SLOTS {
        Ok(names)
    } else {
        Err(LOOKS_DIFFERENT.to_string())
    }
}

fn slot_now(window: HWND, slot: usize) -> String {
    read(window).map(|names| names[slot].clone()).unwrap_or_default()
}

/// Presses the button with these words in the row of `slot`.
fn press_slot(window: HWND, words: &str, slot: usize) -> Result<(), String> {
    let ui = ui()?;
    let found = button(&ui, &element(&ui, window)?, words, slot)?;
    qt::invoke(&found).ok_or_else(|| LOOKS_DIFFERENT.to_string())
}

/// The figures on the portal, by slot.
pub fn figures(pid: u32) -> Result<Vec<String>, String> {
    let _turn = turn();
    if let Some(server) = server(pid) {
        return on_portal(&server);
    }
    read(open(pid)?)
}

/// Puts the figure in `file` on the portal in `slot`, counted from 0, and
/// returns what the portal holds afterwards.
pub fn load(pid: u32, slot: usize, file: &Path) -> Result<Vec<String>, String> {
    check(slot)?;
    let _turn = turn();
    if let Some(server) = server(pid) {
        load_through(&server, slot, file)?;
        return on_portal(&server);
    }
    let window = open(pid)?;
    press_slot(window, "Load", slot)?;
    let picker = arrives(pid, OPEN_FIGURE, SAVE_WAIT).ok_or("Cemu didn't ask for the figure. Try again.")?;
    finish_file_window(pid, picker, file)?;
    until(SETTLE, || !slot_now(window, slot).is_empty() || message_up(pid, &[OPEN_FIGURE]));
    if let Some(said) = dismiss_message(pid, &[OPEN_FIGURE]) {
        return Err(if said.is_empty() {
            LOAD_FAILED.to_string()
        } else {
            format!("Cemu couldn't put that figure on the portal: {said}")
        });
    }
    read(window)
}

/// Takes the figure in `slot` off the portal, and returns what is left.
pub fn clear(pid: u32, slot: usize) -> Result<Vec<String>, String> {
    check(slot)?;
    let _turn = turn();
    if let Some(server) = server(pid) {
        clear_through(&server, slot)?;
        return on_portal(&server);
    }
    let window = open(pid)?;
    press_slot(window, "Clear", slot)?;
    until(SETTLE, || slot_now(window, slot).is_empty());
    read(window)
}

/// Cemu's figure maker, opened from the Create button of `slot` and put out of
/// sight; one still open from a try that gave up is used again.
fn open_creator(pid: u32, window: HWND, slot: usize) -> Result<HWND, String> {
    if let Some(creator) = windows_of(pid).into_iter().find(|&w| title(w) == CREATOR) {
        qt::out_of_sight(creator);
        return Ok(creator);
    }
    until(SETTLE, || !windows_of(pid).into_iter().any(|w| title(w) == INPUT_SETTINGS) || quiet());
    press_slot(window, "Create", slot)?;
    arrives(pid, CREATOR, MAKER_WAIT).ok_or_else(|| "Cemu's figure maker is still opening. Try again in a minute.".to_string())
}

fn cancel_creator(creator: HWND) {
    let cancel = ui().and_then(|ui| button(&ui, &element(&ui, creator)?, "Cancel", 0));
    if cancel.ok().and_then(|cancel| qt::invoke(&cancel)).is_none() {
        close(creator);
    }
}

/// The figure maker's boxes for the number of the figure and its variant: the
/// last two, after the one inside its list.
fn number_boxes(ui: &Automation, creator: &IUIAutomationElement) -> Result<[IUIAutomationElement; 2], String> {
    let mut boxes = ui.of_kind(creator, UIA_EditControlTypeId);
    match (boxes.pop(), boxes.pop(), boxes.len()) {
        (Some(variant), Some(id), 1) => Ok([id, variant]),
        _ => Err(LOOKS_DIFFERENT.to_string()),
    }
}

/// Every character in an open figure maker's list. An entry says only its name,
/// so each is chosen in turn and its number and variant read from the boxes the
/// maker fills in for it.
fn read_list(creator: HWND) -> Result<Vec<Character>, String> {
    let ui = ui()?;
    let creator = element(&ui, creator)?;
    let list = ui.of_kind(&creator, UIA_ComboBoxControlTypeId).into_iter().next().ok_or(LOOKS_DIFFERENT)?;
    let entries = ui.of_kind(&list, UIA_MenuItemControlTypeId);
    let [id_box, variant_box] = number_boxes(&ui, &creator)?;
    Ok(entries
        .iter()
        .filter_map(|entry| {
            let name = qt::name(entry);
            if name.starts_with("---") {
                return None;
            }
            qt::invoke(entry)?;
            let id = qt::value(&id_box).parse().ok()?;
            let variant = qt::value(&variant_box).parse().ok()?;
            Some(Character { name: name.trim().to_string(), id, variant })
        })
        .collect())
}

/// Every character Cemu's figure maker offers, read from its list, and the
/// maker closed again without making anything.
pub fn characters(pid: u32) -> Result<Vec<Character>, String> {
    let _making = Making::new();
    let _turn = turn();
    let window = open(pid)?;
    let creator = open_creator(pid, window, 0)?;
    let found = read_list(creator);
    cancel_creator(creator);
    let found = found?;
    if found.is_empty() {
        Err("Couldn't read Cemu's list of characters.".to_string())
    } else {
        know_names(found.clone());
        Ok(found)
    }
}

/// Has Cemu's figure maker make a figure of `character` into `file`. Cemu then
/// puts it on the portal in `slot` itself. Returns what the portal holds
/// afterwards.
pub fn create(pid: u32, slot: usize, character: &Character, file: &Path) -> Result<Vec<String>, String> {
    check(slot)?;
    if let Some(server) = server(pid) {
        let _turn = turn();
        create_through(&server, slot, character, file)?;
        return on_portal(&server);
    }
    let _making = Making::new();
    let _turn = turn();
    let window = open(pid)?;
    let creator = open_creator(pid, window, slot)?;
    let made = make_in(pid, creator, character, file);
    if let Err(problem) = made {
        let said = dismiss_message(pid, &[OPEN_FIGURE, SAVE_FIGURE, CREATOR]);
        cancel_creator(creator);
        return Err(match said {
            Some(said) if !said.is_empty() => format!("Cemu couldn't make that figure: {said}"),
            _ => problem,
        });
    }
    until(SETTLE, || !slot_now(window, slot).is_empty() || message_up(pid, &[OPEN_FIGURE, SAVE_FIGURE, CREATOR]));
    if let Some(said) = dismiss_message(pid, &[OPEN_FIGURE, SAVE_FIGURE, CREATOR]) {
        return Err(if said.is_empty() {
            MAKE_FAILED.to_string()
        } else {
            format!("Cemu couldn't make that figure: {said}")
        });
    }
    read(window)
}

fn make_in(pid: u32, creator: HWND, character: &Character, file: &Path) -> Result<(), String> {
    let ui = ui()?;
    let window = element(&ui, creator)?;
    let [id_box, variant_box] = number_boxes(&ui, &window)?;
    qt::set_value(&id_box, &character.id.to_string()).ok_or(LOOKS_DIFFERENT)?;
    qt::set_value(&variant_box, &character.variant.to_string()).ok_or(LOOKS_DIFFERENT)?;
    qt::invoke(&button(&ui, &window, "Create", 0)?).ok_or(LOOKS_DIFFERENT)?;
    let saver = arrives(pid, SAVE_FIGURE, SAVE_WAIT).ok_or("Cemu didn't ask where to keep the figure. Try again.")?;
    finish_file_window(pid, saver, file)?;
    until(WAIT, || !windows_of(pid).contains(&creator));
    Ok(())
}

/// Whether the input settings window showing is the one `hush` keeps.
static DEAF: AtomicBool = AtomicBool::new(false);

fn quiet() -> bool {
    DEAF.load(Ordering::SeqCst)
}

/// Stops the game hearing the pad, or lets it hear again: through the portal
/// server when it does as asked, and otherwise by keeping Cemu's input
/// settings window open out of sight, as portal.rs explains.
pub fn hush(pid: u32, hushed: bool) -> Result<(), String> {
    let gone = move || main_window(pid).is_none();
    let done = answered(pid).map(|server| hush_through(server, hushed, DEAF_AGAIN, gone));
    DEAF.store(hushed && done != Some(true), Ordering::SeqCst);
    let open_ones = || windows_of(pid).into_iter().filter(|&w| title(w) == INPUT_SETTINGS);
    if !hushed {
        open_ones().for_each(close);
        return if done == Some(false) { Err(NOT_ANSWERING.to_string()) } else { Ok(()) };
    }
    if done == Some(true) {
        return Ok(());
    }
    if let Some(window) = open_ones().next() {
        qt::out_of_sight(window);
        return Ok(());
    }
    let ui = ui()?;
    choose(&ui, pid, INPUT_SETTINGS).ok_or("Cemu isn't ready yet.")?;
    let window = arrives(pid, INPUT_SETTINGS, START_WAIT).ok_or("Cemu's input settings didn't open.")?;
    // The menu closed while the window was on its way.
    if !quiet() {
        close(window);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Needs the official Cemu 2.6 running a title, such as a homebrew one with
    /// `-g`, so it runs only by hand:
    /// `OMOIO_CEMU_PID=<pid> OMOIO_FIGURE=<file.sky> cargo test portal_on_a_running_cemu -- --ignored --nocapture`
    #[test]
    #[ignore = "needs a running Cemu"]
    fn portal_on_a_running_cemu() {
        let pid: u32 = std::env::var("OMOIO_CEMU_PID").unwrap().parse().unwrap();
        let figure = std::env::var("OMOIO_FIGURE").unwrap();
        tidy(pid);
        std::thread::sleep(Duration::from_secs(1));
        let main = main_window(pid).unwrap();
        let bars = ui().unwrap().window(main).map(|main| ui().unwrap().of_role(&main, role::MENU_BAR));
        assert!(!bars.unwrap().iter().any(IUIAutomationElement::is_showing), "no menu bar");
        assert!(!x11::is_fullscreen(main.id()));
        let timed = |what: &str, from: Instant| println!("{what} {:?}", from.elapsed());
        let from = Instant::now();
        assert_eq!(figures(pid).unwrap().len(), SLOTS);
        timed("open and read", from);
        let from = Instant::now();
        let loaded = load(pid, 0, Path::new(&figure)).unwrap();
        timed("load", from);
        assert!(!loaded[0].is_empty(), "{loaded:?}");
        assert!(clear(pid, 0).unwrap()[0].is_empty());
        let from = Instant::now();
        let list = characters(pid).unwrap();
        timed("characters", from);
        println!("{} characters, first {:?}", list.len(), list.first());
        let spyro = list.iter().find(|character| character.name == "Spyro").expect("Spyro");
        assert_eq!((spyro.id, spyro.variant), (16, 0));
        let made = Path::new(&figure).with_file_name(format!("omoio-made-{}.sky", std::process::id()));
        let after = create(pid, 1, spyro, &made).unwrap();
        assert_eq!(after[1], "Spyro", "{after:?}");
        assert!(made.is_file());
        clear(pid, 1).unwrap();
        let _ = std::fs::remove_file(made);
        hush(pid, true).unwrap();
        assert!(windows_of(pid).into_iter().any(|w| title(w) == INPUT_SETTINGS));
        hush(pid, false).unwrap();
        until(WAIT, || !windows_of(pid).into_iter().any(|w| title(w) == INPUT_SETTINGS));
        assert!(!windows_of(pid).into_iter().any(|w| title(w) == INPUT_SETTINGS));
    }
}
