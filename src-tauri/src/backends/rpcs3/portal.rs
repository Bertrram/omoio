//! Figures on RPCS3's Skylanders portal, put there from outside RPCS3.
//!
//! RPCS3 keeps its portal in memory and fills it only from its Skylanders
//! Manager, which opens from the main window's Manage menu. There is no file
//! or command-line option for it, and `--no-gui` leaves the main window out
//! altogether. So a Skylanders game starts with the main window, which is
//! hidden the moment it shows, and the manager is opened once behind it and
//! kept out of sight for the rest of the game.
//!
//! RPCS3 is built with Qt, whose buttons and boxes are not windows of their
//! own, so the window messages that work Cemu's portal can't reach them. Qt
//! answers UI Automation for every widget instead. A button is pressed by
//! focusing it and sending its window the space bar: UI Automation's own
//! press makes Qt hold the button down for a tenth of a second first, three
//! times over for a new figure. Qt is told to use its own file windows rather
//! than Windows' (`dialogs=none`), which open faster and answer UI Automation
//! like the rest. Nothing moves the mouse. How this was proven is in
//! docs/what-we-verified.md, "Skylanders".
//!
//! An RPCS3 from 10 October 2026 on also has a portal server, which puts
//! figures on and takes them off at once, with no window (portal_ipc.rs).
//! When it answers as the game starts, the figures go through it, and the
//! manager opens only to make a figure or list the characters, which the
//! server can't. Anything the server turns down or doesn't answer goes
//! through the manager as before.

use super::portal_ipc::{self, Failed, Server, Slot};
use crate::backends::qt::{
    self, all_windows, arrives, class, gone, hide, key, name, open_menus, out_of_sight, showing, soon,
    title, value, visible, Automation as Qt, WAIT,
};
use crate::backends::qt::process_of;
use crate::backends::Listed;
use crate::core::figures::{self, Character};
use std::path::Path;
use std::sync::{Mutex, MutexGuard, PoisonError, TryLockError};
use std::time::Duration;
#[cfg(test)]
use std::time::Instant;
#[cfg(windows)]
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
#[cfg(windows)]
use windows::Win32::UI::Accessibility::IUIAutomationElement;
#[cfg(windows)]
use windows::Win32::UI::Input::KeyboardAndMouse::{
    SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYBD_EVENT_FLAGS, KEYEVENTF_KEYUP, VK_ESCAPE,
    VK_LMENU, VK_RETURN,
};
#[cfg(windows)]
use windows::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, PostMessageW, SetForegroundWindow, WM_CLOSE};
#[cfg(target_os = "linux")]
use crate::win_types::{HWND, LPARAM, WPARAM, GetForegroundWindow, PostMessageW, WM_CLOSE};
#[cfg(target_os = "linux")]
use crate::backends::qt::{IUIAutomationElement};
#[cfg(target_os = "linux")]
use crate::keys::{VK_ESCAPE, VK_RETURN};

/// How many figures RPCS3's portal window holds (`UI_SKY_NUM`).
pub const SLOTS: usize = 8;

/// What Qt's Windows platform is told, so RPCS3 opens Qt's own file windows.
#[cfg(windows)]
pub const QT_PLATFORM: &str = "windows:dialogs=none";
/// Qt's X11 platform. Its file windows are Qt's own as long as no platform
/// theme asks the desktop for one, which Omoio sees to as it starts (lib.rs).
#[cfg(target_os = "linux")]
pub const QT_PLATFORM: &str = "xcb";

/// The start of RPCS3's main window title, which goes on with the version.
pub const MAIN_TITLE: &str = "RPCS3 ";
/// How the game window's title starts, from the Window Title Format in
/// RPCS3's config.yml ("FPS: %F | %R | %V | %T [%t]"), which Omoio leaves as
/// it comes; the window has it from the moment it opens (`gs_frame.cpp`).
/// RPCS3's other windows without an owner never start so, such as the one
/// that shows progress while a game's code is compiled on its first start.
pub const GAME_TITLE: &str = "FPS:";

/// RPCS3's windows, as `rpcs3qt/skylander_dialog.cpp` titles them.
const MANAGER: &str = "Skylanders Manager";
const CREATOR: &str = "Skylander Creator";
const OPEN_FIGURE: &str = "Select Skylander File";
const SAVE_FIGURE: &str = "Create Skylander File";

/// The way to the manager through the main window's menus (`main_window.ui`).
const MENU: [&str; 3] = ["Manage", "Portals and Gates", "Skylanders Portal"];

/// Qt makes each widget's UI Automation id from where it sits.
const SLOT_NAME: &str = "gui_application.skylanders_manager.QGroupBox.QLineEdit";
const SLOT_BUTTON: &str = "gui_application.skylanders_manager.QGroupBox.QPushButton";
const MAKER_BOX: &str = "gui_application.skylanders_creator.QLineEdit";
const MAKER_BUTTON: &str = "gui_application.skylanders_creator.QPushButton";
const MAKER_LIST: &str = "gui_application.skylanders_creator.QComboBox";
const MAKER_TYPING: &str = "gui_application.skylanders_creator.QComboBox.QLineEdit";
/// Qt's own file windows, the same for every one of RPCS3's managers.
pub(super) const FILE_NAME: &str = "gui_application.QFileDialog.fileNameEdit";
pub(super) const FILE_BUTTON: &str = "gui_application.QFileDialog.buttonBox.QPushButton";

const LOOKS_DIFFERENT: &str = "RPCS3's portal looks different from what Omoio knows.";
const NOT_READY: &str = "RPCS3's portal isn't ready yet. Try again in a moment.";
const LOAD_FAILED: &str = "RPCS3 couldn't put that figure on the portal. It may be on it already.";
const MAKE_FAILED: &str = "RPCS3 couldn't make that figure. Try again.";

/// How long RPCS3 may take to show its main window after it starts.
pub(super) const START_WAIT: Duration = Duration::from_secs(30);

/// How long the portal server may take to answer once RPCS3's main window
/// shows. RPCS3 starts it before that window and again as the game boots
/// (portal_ipc.rs), so this covers only the moment between the two.
const SERVER_WAIT: Duration = Duration::from_secs(5);
/// Between tries at the server while the game starts.
const SERVER_RETRY: Duration = Duration::from_millis(100);

/// One errand on the portal at a time: the manager opening while a game
/// starts and a figure the user picked meanwhile would each open windows the
/// other is waiting for, and one clears away the windows another left open.
/// The server's errands take their turn too, so a figure picked as the game
/// starts waits until it is known which way it goes. The Infinity Base's
/// errands (infinity.rs) take the same turn, as they work the same windows.
static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());

pub(super) fn turn() -> MutexGuard<'static, ()> {
    ONE_AT_A_TIME.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The turn when no errand has it, for something that only gets a manager
/// ready and so never waits behind an errand already at work on it.
pub(super) fn free_turn() -> Option<MutexGuard<'static, ()>> {
    match ONE_AT_A_TIME.try_lock() {
        Ok(turn) => Some(turn),
        Err(TryLockError::Poisoned(poisoned)) => Some(poisoned.into_inner()),
        Err(TryLockError::WouldBlock) => None,
    }
}

/// The RPCS3 whose start `prepare` saw, and whether its portal server
/// answered then.
static ANSWERED: Mutex<Option<(u32, bool)>> = Mutex::new(None);

/// RPCS3's characters with each figure's id and variant, as its figure maker
/// lists them. The server gives only the numbers, and the menu knows a
/// figure by the name RPCS3's manager would show for it.
static NAMES: Mutex<Vec<Character>> = Mutex::new(Vec::new());

/// The portal server of `pid`, when it answered as the game started and the
/// figures it reports can be named. Otherwise the manager does the errand.
///
/// A game booted again inside the same RPCS3, from its own menu, keeps the
/// pid while RPCS3 stops its server and starts it again (portal_ipc.rs), so
/// a server that didn't answer as the game first started is asked again
/// each time rather than left to the manager for the rest of the RPCS3's
/// life (GitHub #38: after a restart the game saw no figure change until
/// Omoio was started again).
fn server(pid: u32) -> Option<Server> {
    if NAMES.lock().unwrap_or_else(PoisonError::into_inner).is_empty() {
        return None;
    }
    let mut answered = ANSWERED.lock().unwrap_or_else(PoisonError::into_inner);
    match *answered {
        Some((seen, true)) if seen == pid => Some(portal_ipc::ours()),
        Some((seen, false)) if seen == pid => {
            let server = portal_ipc::ours();
            server.status().is_ok().then(|| {
                *answered = Some((pid, true));
                server
            })
        }
        _ => None,
    }
}

/// Whether the server fills the portal of `pid`, with no window.
pub fn is_quiet(pid: u32) -> bool {
    server(pid).is_some()
}

/// Which way the portal of `pid` was filled, for the log kept of the game,
/// or `None` when `prepare` never saw it start, as for a game with no
/// portal.
pub fn way_used(pid: u32) -> Option<&'static str> {
    match *ANSWERED.lock().unwrap_or_else(PoisonError::into_inner) {
        Some((seen, true)) if seen == pid => Some("Omoio: the portal menu used RPCS3's portal server."),
        Some((seen, false)) if seen == pid => Some("Omoio: the portal menu used RPCS3's Skylanders Manager."),
        _ => None,
    }
}

fn know_names(characters: Vec<Character>) {
    if !characters.is_empty() {
        *NAMES.lock().unwrap_or_else(PoisonError::into_inner) = characters;
    }
}

/// Takes RPCS3's characters from the list the portal menu keeps of them
/// (`portal_menu::characters`, `{ "version", "characters" }`). A list kept
/// from an older RPCS3 names the figures all the same, and the menu reads
/// the list again from a newer one the first time it opens.
pub fn know_kept_names(file: &Path) {
    #[derive(serde::Deserialize)]
    struct Kept {
        characters: Vec<Character>,
    }
    if let Some(kept) = std::fs::read_to_string(file).ok().and_then(|text| serde_json::from_str::<Kept>(&text).ok()) {
        know_names(kept.characters);
    }
}

/// Each slot's name as the manager would show it: its list's name for the
/// id and variant (`rpcs3qt/skylander_dialog.cpp` lines 779 to 806; the
/// same list the figure maker offers, lines 511 to 523), else its "Unknown"
/// line, which `shown` names where Omoio can.
fn named(slots: &[Slot]) -> Vec<String> {
    let names = NAMES.lock().unwrap_or_else(PoisonError::into_inner);
    slots.iter().map(|slot| slot.map_or_else(String::new, |(id, variant)| name_of(&names, id, variant))).collect()
}

fn name_of(names: &[Character], id: u16, variant: u16) -> String {
    names
        .iter()
        .find(|character| character.id == id && character.variant == variant)
        .map(|character| character.name.clone())
        .unwrap_or_else(|| shown(&format!("Unknown (Id:{id} Var:{variant})")))
}

/// UI Automation, with RPCS3's words for what goes wrong in its windows.
struct Automation(Qt);

impl Automation {
    fn new() -> Result<Self, String> {
        Qt::new().map(Self).ok_or_else(|| "Couldn't reach RPCS3's windows.".to_string())
    }

    fn window(&self, window: HWND) -> Result<IUIAutomationElement, String> {
        self.0.window(window).ok_or_else(|| LOOKS_DIFFERENT.to_string())
    }

    fn all(&self, within: &IUIAutomationElement, id: &str) -> Vec<IUIAutomationElement> {
        self.0.all(within, id)
    }

    fn first(&self, within: &IUIAutomationElement, id: &str) -> Result<IUIAutomationElement, String> {
        self.0.first(within, id).ok_or_else(|| LOOKS_DIFFERENT.to_string())
    }

    fn menu_item(&self, within: &IUIAutomationElement, label: &str) -> Option<IUIAutomationElement> {
        self.0.menu_item(within, label)
    }
}

fn set_value(element: &IUIAutomationElement, text: &str) -> Result<(), String> {
    qt::set_value(element, text).ok_or_else(|| LOOKS_DIFFERENT.to_string())
}

fn invoke(element: &IUIAutomationElement) -> Result<(), String> {
    qt::invoke(element).ok_or_else(|| LOOKS_DIFFERENT.to_string())
}

fn press(button: &IUIAutomationElement, window: HWND) -> Result<(), String> {
    qt::press(button, window).ok_or_else(|| LOOKS_DIFFERENT.to_string())
}

pub(super) fn main_window(pid: u32) -> Option<HWND> {
    all_windows(pid).into_iter().find(|&window| title(window).starts_with(MAIN_TITLE))
}

/// Whether another of RPCS3's windows owns this one, as it owns its dialogs.
/// The game's window has no owner until it sits in Omoio's, which then owns it.
fn owned_by_rpcs3(pid: u32, window: HWND) -> bool {
    qt::owned_by(pid, window)
}

/// A window RPCS3 put up by itself, such as an error: one of its dialogs
/// other than those Omoio opens. Qt's menus, titled "RPCS3" like the
/// program, are windows of their own kind.
pub(super) fn is_message(pid: u32, window: HWND) -> bool {
    let title = title(window);
    owned_by_rpcs3(pid, window)
        && !title.is_empty()
        && !class(window).contains("Popup")
        && !opened_by_omoio(&title)
}

/// Whether one of RPCS3's windows is one Omoio opens, by its title: the
/// Skylanders Manager's here, the Infinity Manager's (infinity.rs) and the
/// Dimensions Manager's (dimensions.rs). The Infinity Manager is owned by
/// RPCS3's main window and titled like any of its messages
/// (`infinity_dialog::get_dlg`, rpcs3qt/main_window.cpp lines 3211 to 3215,
/// and infinity_dialog.cpp line 718, RPCS3/rpcs3 b2e52d6, read 4 November
/// 2026), so without its titles here the game would be left deaf after the
/// base menu, with the keyboard on the manager, and Return would be pressed
/// on its figure maker. The Dimensions Manager is made the same way
/// (main_window.cpp lines 3217 to 3221, dimensions_dialog.cpp line 573),
/// and its Figure Mover would be pressed away with Return the same.
fn opened_by_omoio(title: &str) -> bool {
    [MANAGER, CREATOR, OPEN_FIGURE, SAVE_FIGURE].contains(&title)
        || super::infinity::WINDOWS.contains(&title)
        || super::dimensions::WINDOWS.contains(&title)
}

/// Hands the keyboard back to the game's window when one of RPCS3's own
/// windows took it, as a file window does when it opens: RPCS3's game hears
/// the pad only while its window is in front. Windows lets a program change
/// which window is in front only once it has had the last input, so a press
/// of Alt, which no window acts on alone, goes first, the way Tauri brings
/// its own windows forward.
pub fn give_back_to_game(pid: u32) {
    let front = unsafe { GetForegroundWindow() };
    // A message RPCS3 put up is left in front, where it can be read.
    if process_of(front) != pid || is_message(pid, front) {
        return;
    }
    let game = showing(pid)
        .into_iter()
        .find(|&window| !owned_by_rpcs3(pid, window) && title(window).starts_with(GAME_TITLE));
    let Some(game) = game.filter(|&game| game != front) else {
        return;
    };
    #[cfg(target_os = "linux")]
    crate::x11::request_activation(game.id(), front.id());
    #[cfg(windows)]
    if unsafe { SetForegroundWindow(game) }.as_bool() {
        return;
    }
    #[cfg(windows)]
    {
        let alt = |flags| INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: VK_LMENU, dwFlags: flags, ..Default::default() } },
        };
        let presses = [alt(KEYBD_EVENT_FLAGS(0)), alt(KEYEVENTF_KEYUP)];
        unsafe {
            SendInput(&presses, std::mem::size_of::<INPUT>() as i32);
            let _ = SetForegroundWindow(game);
        }
    }
}

/// Closes a message RPCS3 put up, so it doesn't sit over the game, and says
/// whether there was one.
pub(super) fn dismiss_message(pid: u32) -> bool {
    let Some(message) = showing(pid).into_iter().find(|&w| is_message(pid, w)) else {
        return false;
    };
    out_of_sight(message);
    key(message, VK_RETURN);
    gone(message);
    true
}

/// Closes what a try that gave up left open: a message, a file window, the
/// figure maker. Each is modal, and the manager's buttons would open another
/// over it. A message that won't close is left after a few tries.
fn put_away_leftovers(pid: u32) {
    put_away(pid, &[OPEN_FIGURE, SAVE_FIGURE, CREATOR]);
}

/// Closes RPCS3's messages, then the windows titled as in `leftovers`, in
/// that order: a file window before the figure maker it opened over.
pub(super) fn put_away(pid: u32, leftovers: &[&str]) {
    for _ in 0..3 {
        if !dismiss_message(pid) {
            break;
        }
    }
    for &leftover in leftovers {
        for window in showing(pid).into_iter().filter(|&w| title(w) == leftover) {
            key(window, VK_ESCAPE);
            gone(window);
        }
    }
}

/// The manager, opened through the main window's menus if it isn't open,
/// and kept out of sight.
fn manager(automation: &Automation, pid: u32) -> Result<HWND, String> {
    if let Some(window) = showing(pid).into_iter().find(|&w| title(w) == MANAGER) {
        out_of_sight(window);
        qt::out_of_the_switcher(window);
        return Ok(window);
    }
    let main = main_window(pid).ok_or(NOT_READY)?;
    hide(main);
    let menus = automation.window(main)?;
    let opened = open_manager(automation, pid, &menus);
    if opened.is_err() {
        for menu in open_menus(pid) {
            key(menu, VK_ESCAPE);
        }
    }
    opened?;
    let window = arrives(pid, MANAGER).ok_or_else(|| "RPCS3's portal didn't open. Try again.".to_string())?;
    qt::out_of_the_switcher(window);
    Ok(window)
}

/// Manage, then Portals and Gates, then Skylanders Portal. Each menu goes out
/// of sight as soon as it opens, and they all close when the item is chosen.
fn open_manager(automation: &Automation, pid: u32, menus: &IUIAutomationElement) -> Result<(), String> {
    for label in &MENU[..2] {
        let item = find_menu_item(automation, pid, menus, label).ok_or(LOOKS_DIFFERENT)?;
        qt::expand(&item).ok_or(LOOKS_DIFFERENT)?;
        for menu in open_menus(pid) {
            out_of_sight(menu);
        }
    }
    invoke(&find_menu_item(automation, pid, menus, MENU[2]).ok_or(LOOKS_DIFFERENT)?)
}

/// A menu item, in the main window or in one of the menus open over it.
fn find_menu_item(automation: &Automation, pid: u32, menus: &IUIAutomationElement, label: &str) -> Option<IUIAutomationElement> {
    soon(WAIT, || {
        automation.menu_item(menus, label).or_else(|| {
            open_menus(pid)
                .into_iter()
                .find_map(|menu| automation.window(menu).ok().and_then(|menu| automation.menu_item(&menu, label)))
        })
    })
}

/// Gets the portal ready while a Skylanders game starts: RPCS3's main window
/// is hidden the moment it shows. When the portal server answers, that is
/// all. When it doesn't, the manager is opened behind the main window, so
/// the first figure goes on as quickly as any other.
pub fn prepare(pid: u32) {
    std::thread::spawn(move || {
        let Some(main) = soon(START_WAIT, || main_window(pid).filter(|&window| visible(window))) else {
            return;
        };
        hide(main);
        let _turn = turn();
        let answers = answers_soon();
        *ANSWERED.lock().unwrap_or_else(PoisonError::into_inner) = Some((pid, answers));
        if server(pid).is_some() {
            return;
        }
        if let Ok(automation) = Automation::new() {
            if let Ok(window) = manager(&automation, pid) {
                warm_up(&automation, pid, window);
            }
        }
    });
}

fn answers_soon() -> bool {
    let until = std::time::Instant::now() + SERVER_WAIT;
    loop {
        if portal_ipc::ours().status().is_ok() {
            return true;
        }
        if std::time::Instant::now() >= until {
            return false;
        }
        std::thread::sleep(SERVER_RETRY);
    }
}

/// Opens one of Qt's file windows and closes it again, unseen, while the game
/// starts. Qt sets its file windows up the first time one opens, which made a
/// game's first figure take a second against a third of one after. Pressed
/// with UI Automation's own press, which leaves the keyboard alone: the
/// game's window may be up by now.
fn warm_up(automation: &Automation, pid: u32, window: HWND) {
    let Ok(manager) = automation.window(window) else {
        return;
    };
    if slot_button(automation, &manager, "Load", 0).and_then(|load| invoke(&load)).is_err() {
        return;
    }
    let Some(picker) = arrives(pid, OPEN_FIGURE) else {
        return;
    };
    let cancel = automation.window(picker).ok().and_then(|dialog| {
        automation.all(&dialog, FILE_BUTTON).into_iter().find(|button| name(button) == "Cancel")
    });
    if cancel.is_some_and(|cancel| invoke(&cancel).is_ok()) {
        gone(picker);
    }
    give_back_to_game(pid);
}

/// Keeps RPCS3's main window hidden while the game runs.
pub fn tidy(pid: u32) {
    if let Some(main) = main_window(pid).filter(|&main| visible(main)) {
        hide(main);
    }
}

/// Closes RPCS3 once its game is over: with its main window there, RPCS3
/// would otherwise carry on, out of sight, after the game. Asked once, by the
/// session, only when no game window has been there for a while, so a game
/// window RPCS3 only made again never ends the game.
pub fn close_after_game(pid: u32) -> bool {
    main_window(pid).is_some_and(|main| unsafe { PostMessageW(Some(main), WM_CLOSE, WPARAM(0), LPARAM(0)) }.is_ok())
}

/// The window whose close stops the game and has RPCS3 quit: the main one,
/// hidden or not (`main_window::closeEvent`), and in a game started with
/// --no-gui, which has none, the game's (`gs_frame::event`). With a main
/// window there, closing the game's would only bring RPCS3 back to its list
/// (`Emulator::Quit`, `try_to_quit`; v0.0.44, read 26 December 2026).
fn window_to_close(pid: u32) -> Option<HWND> {
    main_window(pid).or_else(|| {
        all_windows(pid)
            .into_iter()
            .find(|&window| !owned_by_rpcs3(pid, window) && title(window).starts_with(GAME_TITLE))
    })
}

/// Asks RPCS3 to stop the game and quit. Its question about that is off
/// (launch.rs, `with_exit_unasked`).
pub fn ask_to_close(pid: u32) -> bool {
    window_to_close(pid).is_some_and(crate::backends::ask_window)
}

/// Whether one of RPCS3's questions or messages is up: Qt turns off the
/// windows behind one, and drops a close meant for them.
pub fn asks_back(pid: u32) -> bool {
    window_to_close(pid).is_some_and(|window| !crate::backends::rpcs3::overlay::enabled(window.0 as isize))
}

fn check(slot: usize) -> Result<(), String> {
    if slot < SLOTS {
        Ok(())
    } else {
        Err("The portal has no slot there.".to_string())
    }
}

/// A slot's name as the menu knows it: empty for none, and for one of the
/// figures whose variant RPCS3's list has wrong, or one no list has, such
/// as an Imaginators crystal, the figure's name where RPCS3 says "Unknown
/// (Id:212 Var:12302)".
fn shown(name: &str) -> String {
    if name == "None" {
        return String::new();
    }
    unknown(name)
        .and_then(|(id, variant)| figures::unlisted_name(id, variant))
        .unwrap_or_else(|| name.to_string())
}

fn unknown(name: &str) -> Option<(u16, u16)> {
    let (id, variant) = name.strip_prefix("Unknown (Id:")?.strip_suffix(')')?.split_once(" Var:")?;
    Some((id.parse().ok()?, variant.parse().ok()?))
}

/// What each slot holds, empty where it holds nothing. Qt answers on the
/// thread that loads a figure, so a read after a figure went on sees it.
fn read(automation: &Automation, window: HWND) -> Result<Vec<String>, String> {
    let manager = automation.window(window)?;
    let names: Vec<String> = automation.all(&manager, SLOT_NAME).iter().map(|slot| shown(&value(slot))).collect();
    if names.len() == SLOTS {
        Ok(names)
    } else {
        Err(LOOKS_DIFFERENT.to_string())
    }
}

/// What the portal holds once RPCS3 has finished, or `failed` when it put up
/// a message instead. RPCS3's own words name the file's whole path, so they
/// stay behind.
fn settled(automation: &Automation, pid: u32, window: HWND, failed: &str) -> Result<Vec<String>, String> {
    let names = read(automation, window)?;
    if dismiss_message(pid) {
        return Err(failed.to_string());
    }
    Ok(names)
}

fn slot_button(automation: &Automation, manager: &IUIAutomationElement, label: &str, slot: usize) -> Result<IUIAutomationElement, String> {
    automation
        .all(manager, SLOT_BUTTON)
        .into_iter()
        .filter(|button| name(button) == label)
        .nth(slot)
        .ok_or_else(|| LOOKS_DIFFERENT.to_string())
}

/// Puts a figure's file in one of Qt's file windows and presses Enter, which
/// presses its Open or Save button, then waits for it to close.
fn choose_file(automation: &Automation, picker: HWND, file: &Path) -> Result<(), String> {
    let window = automation.window(picker)?;
    let name_box = automation.first(&window, FILE_NAME)?;
    set_value(&name_box, &file.to_string_lossy())?;
    key(picker, VK_RETURN);
    if gone(picker) {
        Ok(())
    } else {
        key(picker, VK_ESCAPE);
        Err("RPCS3 didn't take the figure's file. Try again.".to_string())
    }
}

/// The figures on the portal, by slot.
pub fn figures(pid: u32) -> Result<Vec<String>, String> {
    let _turn = turn();
    on_portal(pid)
}

/// What the portal holds, from the server when it answers, else from the
/// manager. Both count the slots alike: the manager's row `i` shows the
/// portal's slot `i` (`skylander_dialog.cpp` lines 779 to 806), and its
/// buttons in row `i` load and clear that slot (lines 725 to 777).
fn on_portal(pid: u32) -> Result<Vec<String>, String> {
    if let Some(slots) = server(pid).and_then(|server| server.status().ok()) {
        return Ok(named(&slots));
    }
    let automation = Automation::new()?;
    let window = manager(&automation, pid)?;
    read(&automation, window)
}

/// Puts the figure in `file` on the portal in `slot`, counted from 0, and
/// returns what the portal holds afterwards.
pub fn load(pid: u32, slot: usize, file: &Path) -> Result<Vec<String>, String> {
    check(slot)?;
    let _turn = turn();
    if server(pid).is_some_and(|server| load_through(&server, slot, file)) {
        return on_portal(pid);
    }
    let automation = Automation::new()?;
    let window = manager(&automation, pid)?;
    put_away_leftovers(pid);
    let buttons = automation.window(window)?;
    press(&slot_button(&automation, &buttons, "Load", slot)?, window)?;
    let picker = arrives(pid, OPEN_FIGURE).ok_or("RPCS3 didn't ask for the figure. Try again.")?;
    choose_file(&automation, picker, file)?;
    settled(&automation, pid, window, LOAD_FAILED)
}

/// Whether the server put the figure on. The manager's Load takes off what
/// the slot held first (`skylander_dialog.cpp` lines 753 to 777), and the
/// server's `load` wants the slot empty, so a full slot is emptied first
/// (`Server::load_over`). A figure turned down for any other reason goes
/// through the manager, which takes some files the server doesn't, such as
/// one longer than a figure (`SkylanderPortalIPC.cpp` lines 74 to 86), and
/// says what went wrong in RPCS3's own message.
fn load_through(server: &Server, slot: usize, file: &Path) -> bool {
    file.to_str().is_some_and(|path| server.load_over(slot, path).is_ok())
}

/// Takes the figure in `slot` off the portal, and returns what is left.
pub fn clear(pid: u32, slot: usize) -> Result<Vec<String>, String> {
    check(slot)?;
    let _turn = turn();
    if let Some(server) = server(pid) {
        let off = match server.remove(slot) {
            Ok(()) => true,
            Err(Failed::Refused(why)) => why == "slot empty",
            Err(_) => false,
        };
        if off {
            return on_portal(pid);
        }
    }
    let automation = Automation::new()?;
    let window = manager(&automation, pid)?;
    let manager = automation.window(window)?;
    let held = automation.all(&manager, SLOT_NAME).into_iter().nth(slot).ok_or(LOOKS_DIFFERENT)?;
    if value(&held) != "None" {
        press(&slot_button(&automation, &manager, "Clear", slot)?, window)?;
        // The press is posted, and RPCS3 may answer a read before it gets to it.
        let _ = soon(WAIT, || (value(&held) == "None").then_some(()));
    }
    read(&automation, window)
}

/// Has RPCS3's figure maker make a figure of `character` into `file`. RPCS3
/// then puts it on the portal in `slot` itself. Returns what the portal
/// holds afterwards.
pub fn create(pid: u32, slot: usize, character: &Character, file: &Path) -> Result<Vec<String>, String> {
    check(slot)?;
    let _turn = turn();
    let automation = Automation::new()?;
    let window = manager(&automation, pid)?;
    put_away_leftovers(pid);
    let buttons = automation.window(window)?;
    press(&slot_button(&automation, &buttons, "Create", slot)?, window)?;
    let maker = arrives(pid, CREATOR).ok_or("RPCS3's figure maker didn't open. Try again.")?;
    if let Err(problem) = make(&automation, pid, maker, character, file) {
        put_away_leftovers(pid);
        return Err(problem);
    }
    if let Some(server) = server(pid) {
        return went_on(slot, character, WAIT, || server.status().ok(), || dismiss_message(pid))
            .unwrap_or_else(|| on_portal(pid));
    }
    settled(&automation, pid, window, MAKE_FAILED)
}

/// Waits until a figure just made is in `slot`, and gives what the portal
/// holds then, or an error once RPCS3 has put up a message instead. The
/// figure maker closes before RPCS3 puts the figure on
/// (`skylander_dialog::create_skylander`, skylander_dialog.cpp lines 731 to
/// 738, RPCS3/rpcs3 master, read 24 December 2026), and the server answers
/// from a thread of its own, so asked at once it says the slot is empty.
/// `None` when neither has happened within `limit`.
fn went_on(
    slot: usize,
    character: &Character,
    limit: Duration,
    status: impl Fn() -> Option<Vec<Slot>>,
    refused: impl Fn() -> bool,
) -> Option<Result<Vec<String>, String>> {
    let made = Some((character.id, character.variant));
    soon(limit, || {
        if let Some(slots) = status().filter(|slots| slots.get(slot) == Some(&made)) {
            return Some(Ok(named(&slots)));
        }
        if refused() {
            return Some(Err(MAKE_FAILED.to_string()));
        }
        // Each look is a connection of its own to the server.
        std::thread::sleep(Duration::from_millis(10));
        None
    })
}

/// Fills in the figure maker and has it save the figure. Its ID and Variant
/// boxes are what it makes the figure from; its list only fills them in.
fn make(automation: &Automation, pid: u32, maker: HWND, character: &Character, file: &Path) -> Result<(), String> {
    let window = automation.window(maker)?;
    let boxes = soon(WAIT, || Some(automation.all(&window, MAKER_BOX)).filter(|found| found.len() == 2))
        .ok_or(LOOKS_DIFFERENT)?;
    set_value(&boxes[0], &character.id.to_string())?;
    set_value(&boxes[1], &character.variant.to_string())?;
    let make = automation
        .all(&window, MAKER_BUTTON)
        .into_iter()
        .find(|button| name(button) == "Create")
        .ok_or(LOOKS_DIFFERENT)?;
    press(&make, maker)?;
    let saver = arrives(pid, SAVE_FIGURE).ok_or("RPCS3 didn't ask where to keep the figure. Try again.")?;
    choose_file(automation, saver, file)?;
    // RPCS3 writes the figure, closes the maker and puts the figure on, or
    // says why it couldn't.
    let done = soon(WAIT, || {
        if !visible(maker) {
            Some(true)
        } else {
            showing(pid).into_iter().any(|window| is_message(pid, window)).then_some(false)
        }
    });
    if done == Some(true) {
        Ok(())
    } else {
        Err(MAKE_FAILED.to_string())
    }
}

/// Every character RPCS3's figure maker offers. The maker is closed again
/// without making anything.
pub fn characters(pid: u32) -> Result<Listed<Character>, String> {
    let _turn = turn();
    let automation = Automation::new()?;
    let window = manager(&automation, pid)?;
    put_away_leftovers(pid);
    let buttons = automation.window(window)?;
    // Any slot's maker will do, since nothing is made.
    press(&slot_button(&automation, &buttons, "Create", SLOTS - 1)?, window)?;
    let maker = arrives(pid, CREATOR).ok_or("RPCS3's figure maker didn't open. Try again.")?;
    let found = list(&automation, maker);
    key(maker, VK_ESCAPE);
    gone(maker);
    match found {
        Ok(found) if !found.items.is_empty() => {
            know_names(found.items.clone());
            Ok(found)
        }
        _ => Err("Couldn't read RPCS3's list of characters.".to_string()),
    }
}

/// The figure maker's list, read one step at a time (qt.rs, `step_through`).
/// Each step fills the ID and Variant boxes for the character it lands on.
/// The list is sorted by name and opens on Whirlwind (skylander_dialog.cpp
/// lines 520 to 523, RPCS3 master eee3f0f, read 6 November 2026).
fn list(automation: &Automation, maker: HWND) -> Result<Listed<Character>, String> {
    let window = automation.window(maker)?;
    let shown = automation.first(&window, MAKER_LIST)?;
    let boxes = automation.all(&window, MAKER_BOX);
    let (Some(id_box), Some(variant_box)) = (boxes.first(), boxes.get(1)) else {
        return Err(LOOKS_DIFFERENT.to_string());
    };
    // The arrows go to the widget with the keyboard, which has to be the
    // list's own typing box rather than one of the others.
    let typing = automation.first(&window, MAKER_TYPING)?;
    let read = || (value(&shown), value(id_box), value(variant_box));
    let steps = qt::step_through(maker, &typing, read).ok_or(LOOKS_DIFFERENT)?;
    let mut found: Vec<Character> = Vec::new();
    for step in &steps.seen {
        keep(&mut found, step);
    }
    Ok(Listed { items: found, whole: steps.whole })
}

/// Adds what one step showed, once. "--Unknown--" leaves the boxes as the
/// character before it had them, so it is left out.
fn keep(found: &mut Vec<Character>, (name, id, variant): &(String, String, String)) {
    let (Ok(id), Ok(variant)) = (id.parse(), variant.parse()) else {
        return;
    };
    if name.is_empty() || name.starts_with("--") || found.iter().any(|known| known.name == *name) {
        return;
    }
    found.push(Character { name: name.clone(), id, variant });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_slot_reads_as_the_menu_names_it() {
        assert_eq!(shown("None"), "");
        assert_eq!(shown("Spyro"), "Spyro");
        // Tempest Timer made with Trap Team's own variant, which RPCS3's
        // list has as 0x300D.
        assert_eq!(shown("Unknown (Id:212 Var:12302)"), "Tempest Timer");
        // A figure RPCS3 doesn't know stays as RPCS3 put it.
        assert_eq!(shown("Unknown (Id:999 Var:0)"), "Unknown (Id:999 Var:0)");
        assert_eq!(unknown("Unknown (Id:16 Var:6145)"), Some((16, 0x1801)));
        assert_eq!(unknown("Unknown Spyro"), None);
    }

    #[test]
    fn a_figure_the_server_reports_is_named_as_the_manager_names_it() {
        // A few lines of RPCS3's list (`skylander_dialog.cpp` lines 68 and 184).
        let list = [("Spyro", 16, 0x0000), ("Series 2 Spyro", 16, 0x1801), ("Tempest Timer", 212, 0x300D)]
            .map(|(name, id, variant)| Character { name: name.to_string(), id, variant });
        assert_eq!(name_of(&list, 16, 0), "Spyro");
        assert_eq!(name_of(&list, 16, 0x1801), "Series 2 Spyro");
        assert_eq!(name_of(&list, 212, 0x300D), "Tempest Timer");
        // The trap as Trap Team makes it, which the manager calls "Unknown
        // (Id:212 Var:12302)" and the menu "Tempest Timer".
        assert_eq!(name_of(&list, 212, 0x300E), "Tempest Timer");
        // A Creation Crystal, which no list has.
        assert_eq!(name_of(&list, 680, 0x5208), "Magic Lantern Crystal");
        assert_eq!(name_of(&list, 999, 0), "Unknown (Id:999 Var:0)");
    }

    #[test]
    fn the_names_come_from_the_list_the_menu_kept() {
        let file = std::env::temp_dir().join(format!("omoio-characters-ps3-{}.json", std::process::id()));
        let kept = r#"{"version":"0.0.43-20275-68e0d602","characters":[{"name":"Spyro","id":16,"variant":0}]}"#;
        std::fs::write(&file, kept).unwrap();
        know_kept_names(&file);
        let _ = std::fs::remove_file(&file);
        assert_eq!(named(&[Some((16, 0)), None, Some((999, 0))]), ["Spyro", "", "Unknown (Id:999 Var:0)"]);
    }

    #[test]
    fn a_figure_just_made_is_waited_for_until_it_is_on() {
        // One no list has, so its name is the same whatever other tests know.
        let made = Character { name: String::new(), id: 998, variant: 2 };
        let looks = std::cell::Cell::new(0);
        let status = || {
            looks.set(looks.get() + 1);
            match looks.get() {
                1 => None,
                2 => Some(vec![None, None]),
                // The figure from before is no sign of the new one.
                3 => Some(vec![None, Some((997, 0))]),
                _ => Some(vec![None, Some((998, 2))]),
            }
        };
        let on = went_on(1, &made, WAIT, status, || false);
        assert_eq!(on, Some(Ok(vec![String::new(), "Unknown (Id:998 Var:2)".to_string()])));
        assert_eq!(looks.get(), 4);

        let empty = || Some(vec![None, None]);
        assert_eq!(went_on(1, &made, WAIT, empty, || true), Some(Err(MAKE_FAILED.to_string())));
        assert_eq!(went_on(1, &made, Duration::ZERO, empty, || false), None);
    }

    #[test]
    fn the_managers_windows_are_omoios_and_rpcs3s_messages_are_not() {
        for title in ["Skylanders Manager", "Skylander Creator", "Select Skylander File", "Create Skylander File"] {
            assert!(opened_by_omoio(title), "{title}");
        }
        for title in ["Infinity Manager", "Figure Creator", "Select Infinity File", "Create Figure File"] {
            assert!(opened_by_omoio(title), "{title}");
        }
        // RPCS3's own messages over the Infinity Manager and its figure
        // maker (infinity_dialog.cpp lines 866, 873 and 589).
        for title in ["Failed to open the figure file!", "Failed to read the figure file!", "Failed to create figure file!"] {
            assert!(!opened_by_omoio(title), "{title}");
        }
        for title in ["Dimensions Manager", "Figure Creator", "Figure Mover", "Select Dimensions File", "Create Figure File"] {
            assert!(opened_by_omoio(title), "{title}");
        }
        // RPCS3's own messages over the Dimensions Manager's figure maker
        // (dimensions_dialog.cpp lines 473 and 451). The manager's own two
        // are titled as the Infinity Manager's above (lines 746 and 753).
        for title in ["Failed to create minifig file!", "Error converting value"] {
            assert!(!opened_by_omoio(title), "{title}");
        }
    }

    #[test]
    fn each_character_is_kept_once_and_the_unknown_line_not_at_all() {
        let mut found = Vec::new();
        let step = |name: &str, id: &str, variant: &str| (name.to_string(), id.to_string(), variant.to_string());
        keep(&mut found, &step("Whirlwind", "0", "0"));
        keep(&mut found, &step("Wildfire", "458", "0"));
        keep(&mut found, &step("Whirlwind", "0", "0"));
        keep(&mut found, &step("--Unknown--", "607", "0"));
        keep(&mut found, &step("Polar Whirlwind", "0", "7170"));
        let names: Vec<&str> = found.iter().map(|c| c.name.as_str()).collect();
        assert_eq!(names, ["Whirlwind", "Wildfire", "Polar Whirlwind"]);
        assert_eq!((found[2].id, found[2].variant), (0, 0x1C02));
    }

    /// Needs an RPCS3 running with its Skylanders Manager reachable and a
    /// figure file, so it runs only by hand:
    /// `OMOIO_RPCS3_PID=<pid> OMOIO_FIGURE=<file> cargo test portal_on_a_running_rpcs3 -- --ignored`
    #[test]
    #[ignore]
    fn portal_on_a_running_rpcs3() {
        let pid: u32 = std::env::var("OMOIO_RPCS3_PID").unwrap().parse().unwrap();
        let figure = std::env::var("OMOIO_FIGURE").unwrap();
        let before = figures(pid).unwrap();
        assert_eq!(before.len(), SLOTS);
        let started = Instant::now();
        let loaded = load(pid, 0, Path::new(&figure)).unwrap();
        println!("load took {:?}: {loaded:?}", started.elapsed());
        assert!(!loaded[0].is_empty(), "slot 1 holds the figure: {loaded:?}");
        let started = Instant::now();
        let cleared = clear(pid, 0).unwrap();
        println!("clear took {:?}", started.elapsed());
        assert!(cleared[0].is_empty(), "slot 1 is empty again: {cleared:?}");
        let started = Instant::now();
        let list = characters(pid).unwrap();
        assert!(list.whole, "the read reached both ends of the list");
        let list = list.items;
        println!("{} characters in {:?}", list.len(), started.elapsed());
        assert!(list.iter().any(|c| c.name == "Spyro" && c.id == 16 && c.variant == 0));
        // Beside the figure, in a small folder like Omoio's own: Qt's save
        // window reads the folder it opens in.
        let made = Path::new(&figure).with_file_name(format!("omoio-made-{}.sky", std::process::id()));
        let started = Instant::now();
        let after = create(pid, 1, &Character { name: "Snap Shot".into(), id: 462, variant: 0 }, &made).unwrap();
        println!("create took {:?}: {after:?}", started.elapsed());
        assert_eq!(after[1], "Snap Shot");
        clear(pid, 1).unwrap();
        let _ = std::fs::remove_file(made);
    }
}
