//! Figures on Dolphin's Skylanders portal, put there from outside Dolphin.
//!
//! Dolphin keeps its portal in memory and fills it only from its Skylanders
//! Manager, a window of its own that opens from the main window's Tools
//! menu, under Emulated USB Devices (`MenuBar.cpp`, Dolphin 2609a). Started
//! with `--batch`, Dolphin never shows its main window and so never that
//! menu, so a Skylanders game starts with the main window, which is hidden
//! the moment it shows, and the manager is opened once behind it and kept
//! out of sight for the rest of the game, as RPCS3's is.
//!
//! The manager (`DolphinQt/SkylanderPortal/SkylanderPortalWindow.cpp`) has
//! sixteen slots, each a radio button and a box with the name of the figure
//! in it ("None" when empty), and buttons below that act on the slot whose
//! radio button is on: Load File asks for a figure's file ("Select Skylander
//! File"), Clear Slot takes the figure off, and Customize opens a small
//! window with ID and Variant boxes whose Create makes a new figure from
//! those two numbers alone, asks where to keep it ("Create Skylander File")
//! and puts it in the slot. Dolphin is Qt, like RPCS3, and is worked the
//! same way (backends/qt.rs).

use crate::backends::qt::{
    self, all_windows, arrives, class, gone, hide, key, name, open_menus, out_of_sight, owned_by, process_of,
    showing, soon, title, value, visible, Automation as Qt, WAIT,
};
use super::figure_list;
use crate::backends::Listed;
use crate::core::figures::{self, Character};
use crate::core::traps;
use std::path::Path;
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::Duration;
#[cfg(windows)]
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
#[cfg(windows)]
use windows::Win32::UI::Accessibility::{
    IUIAutomationElement, UIA_ButtonControlTypeId, UIA_CheckBoxControlTypeId, UIA_CustomControlTypeId, UIA_EditControlTypeId,
    UIA_GroupControlTypeId, UIA_ListControlTypeId, UIA_ListItemControlTypeId, UIA_RadioButtonControlTypeId,
};
#[cfg(windows)]
use windows::Win32::UI::Input::KeyboardAndMouse::{
    SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYBD_EVENT_FLAGS, KEYEVENTF_KEYUP, VK_ESCAPE, VK_HOME,
    VK_LMENU, VK_NEXT, VK_RETURN, VK_TAB,
};
#[cfg(windows)]
use windows::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, PostMessageW, SetForegroundWindow, WM_CLOSE};
#[cfg(not(windows))]
use crate::backends::qt::{IUIAutomationElement, UIA_ButtonControlTypeId, UIA_CheckBoxControlTypeId, UIA_CustomControlTypeId, UIA_EditControlTypeId, UIA_GroupControlTypeId, UIA_ListControlTypeId, UIA_ListItemControlTypeId, UIA_RadioButtonControlTypeId};
#[cfg(not(windows))]
use crate::linux::{HWND, VK_ESCAPE, VK_HOME, VK_NEXT, VK_RETURN, VK_TAB};

/// How many figures Dolphin's portal holds (`MAX_SKYLANDERS` in
/// Core/IOS/USB/Emulated/Skylanders/Skylander.h).
pub const SLOTS: usize = 16;

/// What Qt's Windows platform is told, so Dolphin opens Qt's own file
/// windows, which answer UI Automation like the rest of it, rather than
/// Windows' own. Dolphin asks for its files through Qt's plain
/// `QFileDialog` calls (`QtUtils/DolphinFileDialog.cpp`).
#[cfg(windows)]
pub const QT_PLATFORM: &str = "windows:dialogs=none";
#[cfg(not(windows))]
pub const QT_PLATFORM: &str = "xcb";

/// Dolphin's windows, as `SkylanderPortalWindow.cpp` titles them.
const MANAGER: &str = "Skylanders Manager";
const OPEN_FIGURE: &str = "Select Skylander File";
const SAVE_FIGURE: &str = "Create Skylander File";

/// The way to the manager through the main window's menus (`MenuBar.cpp`),
/// as UI Automation names them, without the `&` that marks a shortcut.
const MENU: [&str; 3] = ["Tools", "Emulated USB Devices", "Skylanders Portal"];

/// The manager's buttons, by their words (`CreateMainWindow`).
const LOAD: &str = "Load File";
const CLEAR: &str = "Clear Slot";
const CUSTOMIZE: &str = "Customize";
/// The Customize window's button that makes the figure, which Dolphin
/// renames from OK.
const CREATE: &str = "Create";

/// Qt makes each widget's UI Automation id from where it sits; a file
/// window's name box and buttons end so.
const FILE_NAME: &str = "QFileDialog.fileNameEdit";

const LOOKS_DIFFERENT: &str = "Dolphin's portal looks different from what Omoio knows.";
const NOT_READY: &str = "Dolphin's portal isn't ready yet. Try again in a moment.";
const LOAD_FAILED: &str = "Dolphin couldn't put that figure on the portal. It may be on it already.";
const NO_LIST: &str = "Couldn't read Dolphin's list of characters. Close this menu and open it again to try once more.";
const MAKE_FAILED: &str = "Dolphin couldn't make that figure. Try again.";

/// How long Dolphin may take to show its main window after it starts.
pub(super) const START_WAIT: Duration = Duration::from_secs(30);

/// One errand in Dolphin's windows at a time: the manager opening while a
/// game starts and a figure the user picked meanwhile would each open
/// windows the other is waiting for. The Infinity Base's errands
/// (infinity.rs) take the same turn, as they work the same main window.
static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());

pub(super) fn turn() -> MutexGuard<'static, ()> {
    ONE_AT_A_TIME.lock().unwrap_or_else(PoisonError::into_inner)
}

/// UI Automation, with Dolphin's words for what goes wrong in its windows.
struct Automation(Qt);

impl Automation {
    fn new() -> Result<Self, String> {
        Qt::new().map(Self).ok_or_else(|| "Couldn't reach Dolphin's windows.".to_string())
    }

    fn window(&self, window: HWND) -> Result<IUIAutomationElement, String> {
        self.0.window(window).ok_or_else(|| LOOKS_DIFFERENT.to_string())
    }

    /// A button by its words, waited for. The manager's own buttons sit in
    /// its row of commands, a plain QFrame and the window's only child that
    /// UI Automation shows as Custom (`SkylanderPortalWindow::CreateMainWindow`,
    /// lines 107 to 128 of SkylanderPortalWindow.cpp, Dolphin 2609a; Qt gives
    /// a plain QFrame the Border role, qaccessiblewidgetfactory.cpp lines 149
    /// to 150, and shows that role as Custom, qwindowsuiautils.cpp line 107,
    /// Qt 6.8.3; read 27 October 2026), so they are looked for there first,
    /// which keeps the walk out of the figure list (`slots`). Then the whole
    /// window, as a dialog has no such row.
    fn button(&self, within: &IUIAutomationElement, words: &str) -> Result<IUIAutomationElement, String> {
        let named = |found: Vec<IUIAutomationElement>| found.into_iter().find(|button| name(button) == words);
        soon(WAIT, || {
            self.0
                .child(within, UIA_CustomControlTypeId, None)
                .and_then(|row| named(self.0.of_kind(&row, UIA_ButtonControlTypeId)))
                .or_else(|| named(self.0.of_kind(within, UIA_ButtonControlTypeId)))
        })
        .ok_or_else(|| LOOKS_DIFFERENT.to_string())
    }
}

/// The manager's group of portal slots, by its title (`CreateSlotLayout`,
/// SkylanderPortalWindow.cpp lines 137 to 200, Dolphin 2609a), which Qt gives
/// as its name (simplewidgets.cpp lines 563 to 571, Qt 6.8.3). Dolphin
/// speaks English in Omoio (settings.rs).
const PORTAL_SLOTS: &str = "Portal Slots";

/// The main window's title is Dolphin's name and version, "Dolphin 2609a"
/// (`GetScmRevStr`, Common/Version.cpp). The game's window starts as
/// "Dolphin" and becomes the same name and version followed by what runs
/// it, each part after " | ", with the game's name last (`UpdateTitle` in
/// Core/Core.cpp, `RenderWidget`'s constructor).
pub fn is_game_title(title: &str) -> bool {
    title == "Dolphin" || (title.starts_with("Dolphin ") && title.contains(" | "))
}

fn is_main_title(title: &str) -> bool {
    title.starts_with("Dolphin ") && !title.contains(" | ")
}

pub(super) fn main_window(pid: u32) -> Option<HWND> {
    all_windows(pid)
        .into_iter()
        .find(|&window| !owned_by(pid, window) && is_main_title(&title(window)))
}

/// A window Dolphin put up by itself, such as an error about a figure's
/// file: one of its dialogs other than those Omoio opens. Qt's menus are
/// windows of their own kind.
pub(super) fn is_message(pid: u32, window: HWND) -> bool {
    let title = title(window);
    owned_by(pid, window)
        && !title.is_empty()
        && !class(window).contains("Popup")
        && !opened_by_omoio(&title)
}

/// Whether one of Dolphin's windows is one Omoio opens, by its title: the
/// Skylanders Manager's here, and the Infinity Manager's (infinity.rs). The
/// Infinity Manager's figure maker and file windows are titled like any of
/// Dolphin's messages and owned like them: the maker and the window that
/// opens a figure by the manager, the window that saves a new one by the
/// maker (InfinityBaseWindow.cpp lines 147, 161 and 295, Dolphin 2609a, read
/// 4 November 2026). Without their titles here the game would be left deaf
/// after the base menu, with the keyboard on one of them, and Return would
/// be pressed on the figure maker, which makes a figure.
fn opened_by_omoio(title: &str) -> bool {
    [MANAGER, OPEN_FIGURE, SAVE_FIGURE].contains(&title) || super::infinity::WINDOWS.contains(&title)
}

/// Hands the keyboard back to the game's window when one of Dolphin's own
/// windows took it, as a file window does when it opens. Omoio switches
/// Dolphin's background input off, so its game hears the pad only while its
/// window is in front. Windows lets a program change which window is in
/// front only once it has had the last input, so a press of Alt, which no
/// window acts on alone, goes first, as backends/rpcs3 does.
#[cfg(windows)]
pub fn give_back_to_game(pid: u32) {
    let front = unsafe { GetForegroundWindow() };
    // A message Dolphin put up is left in front, where it can be read.
    if process_of(front) != pid || is_message(pid, front) {
        return;
    }
    let game = showing(pid)
        .into_iter()
        .find(|&window| !owned_by(pid, window) && is_game_title(&title(window)));
    let Some(game) = game.filter(|&game| game != front) else {
        return;
    };
    if unsafe { SetForegroundWindow(game) }.as_bool() {
        return;
    }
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

#[cfg(not(windows))]
pub fn give_back_to_game(_pid: u32) {}

/// Closes a message Dolphin put up, so it doesn't sit over the game, and
/// says whether there was one. Dolphin's own words name the file's whole
/// path, so Omoio says what happened in its own.
pub(super) fn dismiss_message(pid: u32) -> bool {
    let Some(message) = showing(pid).into_iter().find(|&w| is_message(pid, w)) else {
        return false;
    };
    out_of_sight(message);
    key(message, VK_RETURN);
    gone(message);
    true
}

/// The Customize window: a small window of Dolphin's with no title of its
/// own, holding the ID and Variant boxes.
fn maker_window(automation: &Automation, pid: u32) -> Option<HWND> {
    showing(pid).into_iter().find(|&window| {
        title(window) != MANAGER
            && !is_game_title(&title(window))
            && !is_main_title(&title(window))
            && !class(window).contains("Popup")
            && automation
                .window(window)
                .is_ok_and(|found| automation.0.of_kind(&found, UIA_EditControlTypeId).len() == 2)
    })
}

/// Closes what a try that gave up left open: a message, a file window, the
/// Customize window. Each would stand in the way of the next errand.
fn put_away_leftovers(automation: &Automation, pid: u32) {
    put_away(pid, &[OPEN_FIGURE, SAVE_FIGURE]);
    if let Some(maker) = maker_window(automation, pid) {
        key(maker, VK_ESCAPE);
        gone(maker);
    }
}

/// Closes Dolphin's messages, then the windows titled as in `leftovers`, in
/// that order: a file window before the figure maker it opened over. A
/// message that won't close is left after a few tries.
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
    let window = arrives(pid, MANAGER).ok_or_else(|| "Dolphin's portal didn't open. Try again.".to_string())?;
    qt::out_of_the_switcher(window);
    Ok(window)
}

/// Tools, then Emulated USB Devices, then Skylanders Portal. Each menu goes
/// out of sight as soon as it opens, and they all close when the item is
/// chosen.
fn open_manager(automation: &Automation, pid: u32, menus: &IUIAutomationElement) -> Result<(), String> {
    for label in &MENU[..2] {
        let item = find_menu_item(automation, pid, menus, label).ok_or(LOOKS_DIFFERENT)?;
        qt::expand(&item).ok_or(LOOKS_DIFFERENT)?;
        for menu in open_menus(pid) {
            out_of_sight(menu);
        }
    }
    qt::invoke(&find_menu_item(automation, pid, menus, MENU[2]).ok_or(LOOKS_DIFFERENT)?).ok_or_else(|| LOOKS_DIFFERENT.to_string())
}

/// A menu item, in the main window or in one of the menus open over it.
fn find_menu_item(automation: &Automation, pid: u32, menus: &IUIAutomationElement, label: &str) -> Option<IUIAutomationElement> {
    soon(WAIT, || {
        automation.0.menu_item(menus, label).or_else(|| {
            open_menus(pid)
                .into_iter()
                .find_map(|menu| automation.window(menu).ok().and_then(|menu| automation.0.menu_item(&menu, label)))
        })
    })
}

/// Gets the portal ready while a Skylanders game starts: Dolphin's main
/// window is hidden the moment it shows, and the manager opened behind it,
/// so the first figure goes on as quickly as any other.
pub fn prepare(pid: u32) {
    std::thread::spawn(move || {
        let Some(main) = soon(START_WAIT, || main_window(pid).filter(|&window| visible(window))) else {
            return;
        };
        hide(main);
        let _turn = turn();
        if let Ok(automation) = Automation::new() {
            let _ = manager(&automation, pid);
        }
        give_back_to_game(pid);
    });
}

/// Keeps Dolphin's main window hidden while the game runs.
pub fn tidy(pid: u32) {
    if let Some(main) = main_window(pid).filter(|&main| visible(main)) {
        hide(main);
    }
}

/// Closes Dolphin once its game is over: with its main window there, Dolphin
/// would otherwise carry on, out of sight, after the game. Asked once, by the
/// session, only when no game window has been there for a while. Asked while
/// a Wii game runs, Dolphin takes a close as a press of the console's power
/// button, and a second as a stop (`MainWindow::RequestStop`, see `ASK_AGAIN`
/// in backends/mod.rs), so a close sent when the game's window was only made
/// again would end the game.
pub fn close_after_game(pid: u32) -> bool {
    main_window(pid).is_some_and(qt::ask_to_close)
}

/// Asks Dolphin to stop the game and quit, as closing one of its windows
/// would, and says whether a window was asked. Dolphin takes a close of its
/// main window or of the game's as its Stop (`MainWindow::eventFilter`,
/// which calls `RequestStop`), with no question while `ConfirmStop` is off
/// (settings.rs). After a close of the main window it quits once the game
/// has stopped, and in batch mode it quits after the game whichever window
/// was closed (`MainWindow::OnStopComplete`; DolphinQt/MainWindow.cpp,
/// Dolphin 2609a). So the main window is asked when there is one, hidden or
/// not, and the game's otherwise; never the Skylanders Manager or the
/// Infinity Manager, which would only close themselves.
pub fn ask_to_close(pid: u32) -> bool {
    let window = main_window(pid).or_else(|| {
        all_windows(pid)
            .into_iter()
            .find(|&window| !owned_by(pid, window) && is_game_title(&title(window)))
    });
    window.is_some_and(qt::ask_to_close)
}

fn check(slot: usize) -> Result<(), String> {
    if slot < SLOTS {
        Ok(())
    } else {
        Err("The portal has no slot there.".to_string())
    }
}

/// A slot's name as the menu knows it: empty for none, and for one of the
/// figures whose variant Dolphin's list has wrong, or one no list has, the
/// figure's name where Dolphin says "Unknown (Id:212 Var:12302)"
/// (`UpdateSlotNames`). Cemu and RPCS3 make most plain figures with variant
/// 0, which Dolphin doesn't know either: such a one has Dolphin's own name
/// for the plain figure. A trap has the name on its box, as the menu offers
/// it (`figures::offers`).
fn shown(name: &str) -> String {
    if name == "None" || name.is_empty() {
        return String::new();
    }
    let names = NAMES.lock().unwrap_or_else(PoisonError::into_inner);
    let Some((id, variant)) = unknown(name) else { return on_its_box(&names, name).unwrap_or(name).to_string() };
    plain_name(&names, id, variant).or_else(|| figures::unlisted_name(id, variant).map(as_dolphin_writes)).unwrap_or_else(|| name.to_string())
}

/// Dolphin's own list writes two of Giants' with a hyphen (`list_skylanders`,
/// Skylander.cpp lines 139 and 191, 2609a), and the menu finds a figure by
/// that name. Needed until the list has been read, as `plain_name` comes
/// first.
fn as_dolphin_writes(name: String) -> String {
    match name.as_str() {
        "Jet Vac" => "Jet-Vac".to_string(),
        "Eye Brawl" => "Eye-Brawl".to_string(),
        _ => name,
    }
}

/// The name on the box of the trap Dolphin calls `name`. No other figure in
/// its list has a trap's name (`list_skylanders`, 2609a).
fn on_its_box(names: &[Character], name: &str) -> Option<&'static str> {
    names.iter().find(|figure| figure.name == name).and_then(|figure| traps::box_name(figure.id, figure.variant))
}

/// Dolphin's figures by name, for `shown`.
static NAMES: Mutex<Vec<Character>> = Mutex::new(Vec::new());

fn plain_name(names: &[Character], id: u16, variant: u16) -> Option<String> {
    let plain = figures::plain_variant(id).filter(|_| variant == 0x0000)?;
    names.iter().find(|figure| (figure.id, figure.variant) == (id, plain)).map(|figure| figure.name.clone())
}

fn know_names(read: &Listed<Character>) {
    *NAMES.lock().unwrap_or_else(PoisonError::into_inner) = read.items.clone();
}

/// Takes Dolphin's names from the list the portal menu keeps of them
/// (`portal_menu::characters`), as a game starts: the menu reads the list
/// itself only the first time.
pub fn know_kept_names(file: &Path) {
    #[derive(serde::Deserialize)]
    struct Kept {
        characters: Vec<Character>,
    }
    if let Some(kept) = std::fs::read_to_string(file).ok().and_then(|text| serde_json::from_str::<Kept>(&text).ok()) {
        know_names(&Listed::whole(kept.characters));
    }
}

fn unknown(name: &str) -> Option<(u16, u16)> {
    let (id, variant) = name.strip_prefix("Unknown (Id:")?.strip_suffix(')')?.split_once(" Var:")?;
    Some((id.parse().ok()?, variant.parse().ok()?))
}

/// The slots' name boxes and radio buttons, in order. The name boxes are the
/// manager's only boxes that take no typing; its collection path and search
/// boxes do. The slots' radio buttons are its only ones without words: those
/// that sort its list by element and kind have theirs.
fn slots(automation: &Automation, manager: &IUIAutomationElement) -> Result<(Vec<IUIAutomationElement>, Vec<IUIAutomationElement>), String> {
    // Looked for inside the group of slots, one of the window's own
    // children, so the walk never goes through the figure list beside it.
    // That list has a row for each of the 517 figures Dolphin knows
    // (`list_skylanders`, Core/IOS/USB/Emulated/Skylanders/Skylander.cpp
    // lines 18 to 609, Dolphin 2609a). A walk that passes the list tests
    // every row, on Dolphin's own window thread, and Qt makes each row's
    // element the first time it is asked for, and again after every load
    // refills the list (`QAccessibleList::child`, itemviews.cpp lines 1006
    // to 1040; `modelChange`, lines 683 to 694; `Navigate`,
    // qwindowsuiamainprovider.cpp lines 676 to 685, Qt 6.8.3;
    // `RefreshList`, SkylanderPortalWindow.cpp line 704). The whole window
    // only if the group isn't there.
    let group = automation.0.child(manager, UIA_GroupControlTypeId, Some(PORTAL_SLOTS));
    let within = group.as_ref().unwrap_or(manager);
    let names: Vec<IUIAutomationElement> = automation
        .0
        .of_kind(within, UIA_EditControlTypeId)
        .into_iter()
        .filter(|edit| !qt::enabled(edit))
        .collect();
    let radios: Vec<IUIAutomationElement> = automation
        .0
        .of_kind(within, UIA_RadioButtonControlTypeId)
        .into_iter()
        .filter(|radio| name(radio).is_empty())
        .collect();
    if names.len() == SLOTS && radios.len() == SLOTS {
        Ok((names, radios))
    } else {
        Err(LOOKS_DIFFERENT.to_string())
    }
}

/// What each slot holds, empty where it holds nothing.
fn read(automation: &Automation, window: HWND) -> Result<Vec<String>, String> {
    let manager = automation.window(window)?;
    let (names, _) = slots(automation, &manager)?;
    Ok(names.iter().map(|slot| shown(&value(slot))).collect())
}

/// What the portal holds once Dolphin has finished, or `failed` when it put
/// up a message instead.
fn settled(automation: &Automation, pid: u32, window: HWND, failed: &str) -> Result<Vec<String>, String> {
    let names = read(automation, window)?;
    if dismiss_message(pid) {
        return Err(failed.to_string());
    }
    Ok(names)
}

/// Turns on the radio button of `slot`, which the buttons below act on.
fn pick_slot(automation: &Automation, window: HWND, slot: usize) -> Result<IUIAutomationElement, String> {
    let manager = automation.window(window)?;
    let (names, radios) = slots(automation, &manager)?;
    let radio = &radios[slot];
    if !qt::is_selected(radio) {
        qt::press(radio, window).ok_or(LOOKS_DIFFERENT)?;
        soon(WAIT, || qt::is_selected(radio).then_some(())).ok_or(LOOKS_DIFFERENT)?;
    }
    Ok(names[slot].clone())
}

/// Puts a figure's file in one of Qt's file windows and presses Enter, which
/// presses its Open or Save button, then waits for it to close.
/// `looks_different` is what to say when the window isn't as Omoio knows it.
pub(super) fn choose_file(automation: &Qt, picker: HWND, file: &Path, looks_different: &str) -> Result<(), String> {
    let window = automation.window(picker).ok_or(looks_different)?;
    let name_box = soon(WAIT, || {
        automation
            .of_kind(&window, UIA_EditControlTypeId)
            .into_iter()
            .find(|edit| automation_id(edit).ends_with(FILE_NAME))
    })
    .ok_or(looks_different)?;
    qt::set_value(&name_box, &file.to_string_lossy()).ok_or(looks_different)?;
    key(picker, VK_RETURN);
    if gone(picker) {
        Ok(())
    } else {
        key(picker, VK_ESCAPE);
        Err("Dolphin didn't take the figure's file. Try again.".to_string())
    }
}

fn automation_id(element: &IUIAutomationElement) -> String {
    qt::id(element)
}

/// The figures on the portal, by slot.
pub fn figures(pid: u32) -> Result<Vec<String>, String> {
    let _turn = turn();
    let automation = Automation::new()?;
    let window = manager(&automation, pid)?;
    read(&automation, window)
}

/// Gets the manager open, out of sight, without doing anything in it, so
/// the first errand from the portal menu doesn't wait for it.
pub fn ready(pid: u32) {
    let _turn = turn();
    if let Ok(automation) = Automation::new() {
        let _ = manager(&automation, pid);
    }
}

/// Puts the figure in `file` on the portal in `slot`, counted from 0, and
/// returns what the portal holds afterwards.
pub fn load(pid: u32, slot: usize, file: &Path) -> Result<Vec<String>, String> {
    check(slot)?;
    let _turn = turn();
    let automation = Automation::new()?;
    let window = manager(&automation, pid)?;
    put_away_leftovers(&automation, pid);
    pick_slot(&automation, window, slot)?;
    let buttons = automation.window(window)?;
    qt::press(&automation.button(&buttons, LOAD)?, window).ok_or(LOOKS_DIFFERENT)?;
    let picker = arrives(pid, OPEN_FIGURE).ok_or("Dolphin didn't ask for the figure. Try again.")?;
    choose_file(&automation.0, picker, file, LOOKS_DIFFERENT)?;
    settled(&automation, pid, window, LOAD_FAILED)
}

/// Takes the figure in `slot` off the portal, and returns what is left.
pub fn clear(pid: u32, slot: usize) -> Result<Vec<String>, String> {
    check(slot)?;
    let _turn = turn();
    let automation = Automation::new()?;
    let window = manager(&automation, pid)?;
    put_away_leftovers(&automation, pid);
    let held = pick_slot(&automation, window, slot)?;
    if !shown(&value(&held)).is_empty() {
        let buttons = automation.window(window)?;
        qt::press(&automation.button(&buttons, CLEAR)?, window).ok_or(LOOKS_DIFFERENT)?;
        // The press is posted, and Dolphin may answer a read before it gets
        // to it.
        let _ = soon(WAIT, || shown(&value(&held)).is_empty().then_some(()));
    }
    settled(&automation, pid, window, "Dolphin couldn't take that figure off the portal. Try again.")
}

/// Has Dolphin's figure maker make a figure of `character` into `file`.
/// Dolphin then puts it on the portal in `slot` itself. Returns what the
/// portal holds afterwards.
pub fn create(pid: u32, slot: usize, character: &Character, file: &Path) -> Result<Vec<String>, String> {
    check(slot)?;
    let _turn = turn();
    let automation = Automation::new()?;
    let window = manager(&automation, pid)?;
    put_away_leftovers(&automation, pid);
    pick_slot(&automation, window, slot)?;
    let buttons = automation.window(window)?;
    qt::press(&automation.button(&buttons, CUSTOMIZE)?, window).ok_or(LOOKS_DIFFERENT)?;
    let maker = soon(WAIT, || maker_window(&automation, pid)).ok_or("Dolphin's figure maker didn't open. Try again.")?;
    out_of_sight(maker);
    if let Err(problem) = make(&automation, pid, maker, character, file) {
        put_away_leftovers(&automation, pid);
        return Err(problem);
    }
    settled(&automation, pid, window, MAKE_FAILED)
}

/// Fills in the Customize window and has it save the figure. Dolphin makes
/// the figure from its ID and Variant boxes alone (`CreateSkylanderAdvanced`).
fn make(automation: &Automation, pid: u32, maker: HWND, character: &Character, file: &Path) -> Result<(), String> {
    let window = automation.window(maker)?;
    let boxes = automation.0.of_kind(&window, UIA_EditControlTypeId);
    let [id_box, variant_box] = boxes.as_slice() else {
        return Err(LOOKS_DIFFERENT.to_string());
    };
    qt::set_value(id_box, &character.id.to_string()).ok_or(LOOKS_DIFFERENT)?;
    qt::set_value(variant_box, &character.variant.to_string()).ok_or(LOOKS_DIFFERENT)?;
    qt::press(&automation.button(&window, CREATE)?, maker).ok_or(LOOKS_DIFFERENT)?;
    let saver = arrives(pid, SAVE_FIGURE).ok_or("Dolphin didn't ask where to keep the figure. Try again.")?;
    choose_file(&automation.0, saver, file, LOOKS_DIFFERENT)?;
    // Dolphin writes the figure, puts it on the portal and closes the
    // Customize window, or says why it couldn't.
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

/// The first game's figures that Dolphin's list has, each under the name
/// the list gives it, read without making any.
///
/// Dolphin's list of characters shows names alone: each entry keeps its ID
/// and Variant as item data that only Dolphin reads (`RefreshList`,
/// SkylanderPortalWindow.cpp lines 745 to 765, Dolphin 2609a, read 14
/// October 2026), and UI Automation gives a list entry its text and no
/// more. The Customize window says the rest. Given an ID and a Variant, its
/// Create looks them up in that list and offers to save the figure under
/// the entry's name, or under "Unknown(...)" for numbers the list doesn't
/// have, before anything is made; when that file window is closed without a
/// file, nothing is made, nothing goes on the portal, and the Customize
/// window stays open for the next (`CreateSkylanderAdvanced`, lines 594 to
/// 633). So Omoio asks it about each of the first game's figures and keeps
/// the names it gives. Which numbers to ask about is Omoio's own knowledge:
/// a figure of the first game, Spyro's Adventure, carries variant 0x0000
/// (core/figures.rs, `variant_game`), and its ids are those Omoio knows
/// the element or the kind of (`first_game_figures`). Later games' figures
/// carry a variant for each release, which nothing in Dolphin's windows
/// shows without making the figure, so for Giants Omoio asks about the
/// numbers in Dolphin's own list (figure_list.rs), and the rest come from
/// the other emulators' makers (portal_menu.rs, `characters`).
///
/// All of that is the way round: the list itself is read first
/// (`whole_list`), with its numbers from figure_list.rs, and takes a quarter
/// of a second where asking about fifty figures took fifteen (25 December
/// 2026). Asking is left for a list Omoio doesn't know, and never for the
/// games after Giants, which have too many figures to ask about.
///
/// The menu waits for this while it says it is getting the characters, so
/// it is done once for each Dolphin version (portal_menu.rs keeps the list).
/// A question that goes wrong is asked again, a few times with a wait
/// between, as a file window that comes late or a name box read too early
/// answers the next time. One that still goes wrong costs that figure, and
/// the read then isn't whole, so the next opening of the menu reads again:
/// up to 0.3.6 a figure lost once stayed lost, as the read was always kept
/// as whole (Discord, Deadly_Pheonix, 9 December 2026: Drill Sergeant
/// missing from Spyro's Adventure on the Wii, "a common complaint"). A few
/// figures going wrong in a row means Dolphin's windows aren't as expected,
/// and asking on would only add waits.
pub fn characters(pid: u32, game: Option<figures::Game>) -> Result<Listed<Character>, String> {
    let read = match whole_list(pid) {
        Err(_) if !figures::read_whole_on_wii(game) => asked_about(pid, game),
        Ok(list) if !figures::read_whole_on_wii(game) => Ok(those_read_by(game.unwrap_or(figures::Game::Spyro), list)),
        list => list,
    }?;
    know_names(&read);
    Ok(read)
}

/// The first two games' lists hold their own figures alone, as when they were
/// asked about: Omoio puts them together with the other emulators' lists
/// (`portal_menu::characters`), which have the later games' under names of
/// their own.
fn those_read_by(game: figures::Game, mut list: Listed<Character>) -> Listed<Character> {
    list.items.retain(|figure| figures::reads(game, figure.id, figure.variant));
    list
}

/// Every figure in the manager's list, which shows all of them until one of
/// its filters is used, and Omoio uses none. Qt tells only of the rows in
/// sight, so the list is gone through a page at a time.
fn whole_list(pid: u32) -> Result<Listed<Character>, String> {
    let _turn = turn();
    let automation = Automation::new()?;
    let window = manager(&automation, pid)?;
    put_away_leftovers(&automation, pid);
    let widgets = automation.window(window)?;
    let list = automation.0.child(&widgets, UIA_ListControlTypeId, None).ok_or(LOOKS_DIFFERENT)?;
    let before = automation
        .0
        .child(&widgets, UIA_GroupControlTypeId, Some(BEFORE_THE_LIST))
        .and_then(|group| automation.0.of_kind(&group, UIA_CheckBoxControlTypeId).into_iter().next())
        .ok_or(LOOKS_DIFFERENT)?;
    // The list takes no focus from UI Automation, as Qt gives it no actions
    // (`QWindowsUiaMainProvider::SetFocus`, qwindowsuiamainprovider.cpp lines
    // 749 to 763, Qt 6.8.3), but Tab does go on to it.
    qt::focus(&before).ok_or(LOOKS_DIFFERENT)?;
    key(window, VK_TAB);
    let names = page_through(&automation, window, &list);
    figure_list::paired(&names).map(Listed::whole).ok_or_else(|| {
        crate::omoio_log::line(&format!("Dolphin's figure list: {} names, not the list Omoio knows", names.len()));
        NO_LIST.to_string()
    })
}

/// The group whose one box, "Only Show Collection", comes right before the
/// list as Tab goes round the manager (`CreateFinderLayout`; tried on
/// Dolphin 2609a, 25 December 2026).
const BEFORE_THE_LIST: &str = "Other";

/// The names in the list, which has the keyboard, from its first row to its
/// last, each once: no two figures there have the same. Stops where a page
/// doesn't come, and the names are then too few to be taken for the list
/// (figure_list.rs, `paired`). A page moves the picked row down by at most
/// the height of the list and brings it into sight, so no row is passed
/// over.
fn page_through(automation: &Automation, window: HWND, list: &IUIAutomationElement) -> Vec<String> {
    let mut names: Vec<String> = Vec::new();
    key(window, VK_HOME);
    if soon(WAIT, || (qt::picked(list) == figure_list::FIRST).then_some(())).is_none() {
        return names;
    }
    loop {
        for name in automation.0.child_names(list, UIA_ListItemControlTypeId) {
            if !names.contains(&name) {
                names.push(name);
            }
        }
        let was = qt::picked(list);
        if was == figure_list::LAST {
            return names;
        }
        key(window, VK_NEXT);
        if soon(WAIT, || (qt::picked(list) != was).then_some(())).is_none() {
            return names;
        }
    }
}

fn asked_about(pid: u32, game: Option<figures::Game>) -> Result<Listed<Character>, String> {
    let mut asked = first_game_figures();
    if game == Some(figures::Game::Giants) {
        asked.extend(figure_list::of_giants());
    }
    let read = read_all(asked, |id, variant| name_for(pid, id, variant), || {
        std::thread::sleep(ASK_AGAIN_AFTER)
    });
    {
        let _turn = turn();
        let automation = Automation::new()?;
        if let Some(maker) = maker_window(&automation, pid) {
            key(maker, VK_ESCAPE);
            gone(maker);
        }
    }
    if !read.missed.is_empty() || read.stopped {
        let missed: Vec<String> = read.missed.iter().map(|(id, variant)| format!("{id} {variant:#06x}")).collect();
        crate::omoio_log::line(&format!(
            "Dolphin's figure list: no answer for [{}]{}",
            missed.join(", "),
            if read.stopped { ", and stopped asking after that" } else { "" }
        ));
    }
    if read.found.is_empty() {
        Err(NO_LIST.to_string())
    } else {
        Ok(Listed { whole: read.missed.is_empty() && !read.stopped, items: read.found })
    }
}

/// How many times a figure is asked about before it counts as missed, and
/// the wait between: Omoio's own choice, long enough for a file window
/// that came late, not measured on a player's PC.
const TRIES: usize = 3;
const ASK_AGAIN_AFTER: Duration = Duration::from_millis(400);
/// Figures missed one after another before the rest aren't asked about.
const GIVE_UP_AFTER: usize = 3;

/// What asking about each figure got: the names given, the figures that got
/// no answer, and whether asking stopped before the end.
#[derive(Debug, PartialEq)]
struct Read {
    found: Vec<Character>,
    missed: Vec<(u16, u16)>,
    stopped: bool,
}

/// Asks `name_for` about each of `figures`, each up to `TRIES` times with
/// `wait` between, and stops after `GIVE_UP_AFTER` figures in a row got no
/// answer. At most `TRIES` questions a figure, so it always ends.
fn read_all(
    figures: Vec<(u16, u16)>,
    mut name_for: impl FnMut(u16, u16) -> Result<String, String>,
    wait: impl Fn(),
) -> Read {
    let mut read = Read { found: Vec::new(), missed: Vec::new(), stopped: false };
    let mut missed_in_a_row = 0;
    for (id, variant) in figures {
        let mut answer = name_for(id, variant);
        for _ in 1..TRIES {
            if answer.is_ok() {
                break;
            }
            wait();
            answer = name_for(id, variant);
        }
        match answer {
            Ok(answer) => {
                missed_in_a_row = 0;
                if let Some(name) = listed_name(&answer) {
                    read.found.push(Character { name, id, variant });
                }
            }
            Err(_) => {
                read.missed.push((id, variant));
                missed_in_a_row += 1;
                if missed_in_a_row == GIVE_UP_AFTER {
                    read.stopped = true;
                    break;
                }
            }
        }
    }
    read
}

/// The ids and variant Omoio asks Dolphin about: every id of the first game
/// that Omoio knows the element of, or that is an item or an adventure
/// rather than a character (core/figures.rs, `reads`, `element`, `kind`),
/// with the first game's variant.
fn first_game_figures() -> Vec<(u16, u16)> {
    (0..1000u16)
        .filter(|&id| figures::reads(figures::Game::Spyro, id, 0))
        .filter(|&id| figures::element(id).is_some() || figures::kind(id) != figures::Kind::Character)
        .map(|id| (id, 0))
        .collect()
}

/// The name a file window offered for a figure, as its name box holds it:
/// the list's name, or `None` for numbers the list doesn't have. Dolphin
/// offers the entry's name with ".sky" after it, and for numbers not in its
/// list a name beginning "Unknown(" (`CreateSkylanderAdvanced`). The box may
/// hold the whole path.
fn listed_name(offered: &str) -> Option<String> {
    let file = offered.rsplit(['/', '\\']).next().unwrap_or(offered).trim();
    let name = file.strip_suffix(".sky").unwrap_or(file).trim();
    (!name.is_empty() && !name.starts_with("Unknown(")).then(|| name.to_string())
}

/// What the Customize window offers to save a figure of `id` and `variant`
/// as, the file window closed again without saving. The Customize window is
/// opened if it isn't, and left open for the next question.
fn name_for(pid: u32, id: u16, variant: u16) -> Result<String, String> {
    let _turn = turn();
    let automation = Automation::new()?;
    let window = manager(&automation, pid)?;
    let maker = match maker_window(&automation, pid) {
        Some(maker) => maker,
        None => {
            put_away_leftovers(&automation, pid);
            let buttons = automation.window(window)?;
            qt::press(&automation.button(&buttons, CUSTOMIZE)?, window).ok_or(LOOKS_DIFFERENT)?;
            soon(WAIT, || maker_window(&automation, pid)).ok_or("Dolphin's figure maker didn't open. Try again.")?
        }
    };
    out_of_sight(maker);
    let asked = ask(&automation, pid, maker, id, variant);
    if asked.is_err() {
        put_away_leftovers(&automation, pid);
    }
    asked
}

fn ask(automation: &Automation, pid: u32, maker: HWND, id: u16, variant: u16) -> Result<String, String> {
    let window = automation.window(maker)?;
    let boxes = automation.0.of_kind(&window, UIA_EditControlTypeId);
    let [id_box, variant_box] = boxes.as_slice() else {
        return Err(LOOKS_DIFFERENT.to_string());
    };
    qt::set_value(id_box, &id.to_string()).ok_or(LOOKS_DIFFERENT)?;
    qt::set_value(variant_box, &variant.to_string()).ok_or(LOOKS_DIFFERENT)?;
    qt::press(&automation.button(&window, CREATE)?, maker).ok_or(LOOKS_DIFFERENT)?;
    let saver = arrives(pid, SAVE_FIGURE).ok_or("Dolphin's figure maker didn't answer. Try again.")?;
    let saver_window = automation.window(saver)?;
    let offered = soon(WAIT, || {
        automation
            .0
            .of_kind(&saver_window, UIA_EditControlTypeId)
            .into_iter()
            .find(|edit| automation_id(edit).ends_with(FILE_NAME))
            .map(|edit| value(&edit))
            .filter(|offered| !offered.is_empty())
    })
    .ok_or(LOOKS_DIFFERENT);
    // Closed without a file, Dolphin makes nothing.
    key(saver, VK_ESCAPE);
    if !gone(saver) {
        return Err(LOOKS_DIFFERENT.to_string());
    }
    Ok(offered?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_figure_is_asked_about_twice() {
        let first = first_game_figures();
        assert!(!figure_list::of_giants().any(|figure| first.contains(&figure)));
    }

    #[test]
    fn the_first_games_get_the_figures_they_were_asked_about() {
        let all = |game| {
            let named = |(id, variant)| Character { name: format!("{id} {variant}"), id, variant };
            let list = Listed::whole(figure_list::offered().map(named).collect());
            let own = those_read_by(game, list);
            assert!(own.whole);
            own.items.iter().map(|c| (c.id, c.variant)).collect::<std::collections::BTreeSet<_>>()
        };
        let first: std::collections::BTreeSet<_> = first_game_figures().into_iter().collect();
        assert_eq!(all(figures::Game::Spyro), first);
        assert_eq!(all(figures::Game::Giants), first.into_iter().chain(figure_list::of_giants()).collect());
    }

    #[test]
    fn a_plain_figure_another_emulator_made_has_dolphins_name() {
        let named = |name: &str, id, variant| Character { name: name.into(), id, variant };
        let names = [named("Jet-Vac", 100, 0x1000), named("Boom Jet (Top)", 2000, 0x2000), named("Whirlwind", 0, 0)];
        assert_eq!(plain_name(&names, 100, 0x0000).as_deref(), Some("Jet-Vac"));
        assert_eq!(plain_name(&names, 2000, 0x0000).as_deref(), Some("Boom Jet (Top)"));
        assert_eq!(plain_name(&names, 100, 0x1602), None, "another look, which isn't the plain one");
        assert_eq!(plain_name(&names, 450, 0x0000), None, "not in the list read so far");
        assert_eq!(plain_name(&names, 3302, 0x0000), None, "a piece does nothing with 0, so it isn't called the right one");
    }

    #[test]
    fn a_name_is_taken_from_what_dolphin_offers_to_save() {
        assert_eq!(listed_name("Whirlwind.sky").as_deref(), Some("Whirlwind"));
        assert_eq!(listed_name("C:\\Users\\me\\Omoio\\Figures\\Stealth Elf.sky").as_deref(), Some("Stealth Elf"));
        assert_eq!(listed_name("Unknown(9 %2).sky"), None, "numbers the list doesn't have");
        assert_eq!(listed_name("Unknown(9 0).sky"), None);
        assert_eq!(listed_name(".sky"), None);
        assert_eq!(listed_name(""), None);
    }

    #[test]
    fn only_the_first_games_figures_are_asked_about() {
        let asked = first_game_figures();
        assert!(asked.iter().all(|&(id, variant)| variant == 0 && figures::reads(figures::Game::Spyro, id, 0)));
        assert!(asked.contains(&(0, 0)), "the first game's first character");
        assert!(!asked.iter().any(|&(id, _)| id == 100), "a figure of Giants");
        assert!(asked.len() < 100, "a question each, so few: {}", asked.len());
    }

    #[test]
    fn the_game_window_is_told_from_the_main_window_by_its_title() {
        assert!(is_game_title("Dolphin"), "as the window opens");
        assert!(is_game_title("Dolphin 2609a | JIT64 DC | Direct3D 11 | HLE | Skylanders Spyro's Adventure"));
        assert!(!is_game_title("Dolphin 2609a"), "the main window");
        assert!(!is_game_title("Skylanders Manager"));
        assert!(is_main_title("Dolphin 2609a"));
        assert!(!is_main_title("Dolphin 2609a | JIT64 DC | Direct3D 11 | HLE"));
    }

    #[test]
    fn the_managers_windows_are_omoios_and_dolphins_messages_are_not() {
        for title in ["Skylanders Manager", "Select Skylander File", "Create Skylander File"] {
            assert!(opened_by_omoio(title), "{title}");
        }
        for title in ["Infinity Manager", "Infinity Figure Creator", "Select Figure File", "Create Infinity File"] {
            assert!(opened_by_omoio(title), "{title}");
        }
        // Dolphin's own messages over the Infinity Manager and its figure
        // maker (InfinityBaseWindow.cpp lines 174, 184, 275 and 305).
        for title in [
            "Failed to open the Infinity file!",
            "Failed to read the Infinity file!",
            "Error converting value",
            "Failed to create Infinity file",
        ] {
            assert!(!opened_by_omoio(title), "{title}");
        }
    }

    /// Asks as `read_all` does, with Dolphin's answers by id: `fails` times
    /// wrong before the right one, `None` for an id never answered.
    fn read_with(answers: &[(u16, Option<usize>)]) -> (Read, usize) {
        let figures = answers.iter().map(|&(id, _)| (id, 0)).collect();
        let mut asked: std::collections::HashMap<u16, usize> = std::collections::HashMap::new();
        let mut questions = 0;
        let read = read_all(
            figures,
            |id, _| {
                questions += 1;
                let times = asked.entry(id).or_insert(0);
                *times += 1;
                match answers.iter().find(|(own, _)| *own == id).and_then(|(_, fails)| *fails) {
                    Some(fails) if *times > fails => Ok(format!("Figure {id}.sky")),
                    _ => Err("no answer".to_string()),
                }
            },
            || {},
        );
        (read, questions)
    }

    #[test]
    fn a_read_with_every_answer_is_whole() {
        let (read, questions) = read_with(&[(16, Some(0)), (21, Some(0)), (404, Some(0))]);
        assert_eq!(read.found.len(), 3);
        assert!(read.missed.is_empty() && !read.stopped);
        assert_eq!(questions, 3);
    }

    #[test]
    fn a_question_that_goes_wrong_is_asked_again() {
        let (read, questions) = read_with(&[(16, Some(0)), (21, Some(2)), (404, Some(0))]);
        assert_eq!(read.found.iter().map(|c| c.id).collect::<Vec<_>>(), [16, 21, 404], "Drill Sergeant on the third try");
        assert!(read.missed.is_empty());
        assert_eq!(questions, 5);
    }

    #[test]
    fn a_figure_never_answered_is_missed_and_the_rest_are_still_asked() {
        let (read, questions) = read_with(&[(16, Some(0)), (21, None), (404, Some(0))]);
        assert_eq!(read.missed, [(21, 0)]);
        assert!(!read.stopped);
        assert_eq!(read.found.len(), 2);
        assert_eq!(questions, 1 + TRIES + 1, "each figure is asked at most TRIES times");
    }

    #[test]
    fn three_missed_in_a_row_stop_the_read() {
        let (read, questions) = read_with(&[(0, None), (1, None), (2, None), (3, Some(0))]);
        assert!(read.stopped);
        assert_eq!(read.missed.len(), GIVE_UP_AFTER);
        assert!(read.found.is_empty());
        assert_eq!(questions, GIVE_UP_AFTER * TRIES);
    }

    #[test]
    fn a_slot_reads_as_the_menu_names_it() {
        assert_eq!(shown("None"), "");
        assert_eq!(shown("Spyro"), "Spyro");
        assert_eq!(shown("Unknown (Id:212 Var:12302)"), "Tempest Timer");
        assert_eq!(shown("Unknown (Id:999 Var:0)"), "Unknown (Id:999 Var:0)");
        // Giants made on RPCS3 or Cemu, by the names Dolphin's list has.
        assert_eq!(shown("Unknown (Id:112 Var:0)"), "Tree Rex");
        assert_eq!(shown("Unknown (Id:100 Var:0)"), "Jet-Vac");
        assert_eq!(shown("Unknown (Id:114 Var:0)"), "Eye-Brawl");
        assert_eq!(unknown("Unknown (Id:16 Var:6145)"), Some((16, 0x1801)));
    }

    #[test]
    fn a_trap_on_the_portal_has_the_name_the_menu_offers_it_by() {
        let list = vec![
            Character { name: "Air Hourglass".into(), id: 212, variant: 0x300E },
            Character { name: "Water Jughead (Legendary)".into(), id: 211, variant: 0x3406 },
            Character { name: "Spyro".into(), id: 16, variant: 0 },
        ];
        assert_eq!(on_its_box(&list, "Spyro"), None);
        assert_eq!(on_its_box(&list, "Air Snake"), None, "not in the list yet");
        let on = |name: &str| on_its_box(&list, name).unwrap_or(name).to_string();
        let portal: Vec<String> = list.iter().map(|figure| on(&figure.name)).collect();
        assert_eq!(portal, ["Tempest Timer", "Legendary Flood Flask", "Spyro"]);
        let offered = figures::offers(list, Some(figures::Game::TrapTeam), crate::core::console::Console::Wii);
        assert_eq!(offered.into_iter().map(|each| each.character.name).collect::<Vec<_>>(), portal);
    }

    /// Reads the whole list and makes a swapper's halves, a trap, a vehicle
    /// and a plain figure numbered as Cemu numbers it. Needs a Dolphin
    /// running as the test below does, but no figure and no game, with its
    /// portal switched on in Dolphin.ini, so it runs only by hand:
    /// `OMOIO_DOLPHIN_PID=<pid> cargo test whole_list_of_a_running_dolphin -- --ignored --nocapture`
    #[test]
    #[ignore = "needs a running Dolphin"]
    fn whole_list_of_a_running_dolphin() {
        use std::time::Instant;
        let pid: u32 = std::env::var("OMOIO_DOLPHIN_PID").unwrap().parse().unwrap();
        ready(pid);
        // The second time from wherever the first one left the list.
        for _ in 0..2 {
            let started = Instant::now();
            let read = characters(pid, Some(figures::Game::TrapTeam)).unwrap();
            println!("{} figures in {:?}", read.items.len(), started.elapsed());
        }
        assert_eq!(characters(pid, Some(figures::Game::Spyro)).unwrap().items.len(), first_game_figures().len());
        let list = characters(pid, Some(figures::Game::SwapForce)).unwrap().items;
        let folder = std::env::temp_dir().join(format!("omoio-dolphin-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let wanted = [
            (2015, 0x2000, "Wash Buckler (Top)"),
            (1015, 0x2402, "Wash Buckler (Dark) (Bottom)"),
            (212, 0x300E, "Air Hourglass"),
            (3233, 0x4000, "Clown Cruiser"),
            (485, 0x3000, "Blackout"),
        ];
        for (slot, (id, variant, name)) in wanted.into_iter().enumerate() {
            let listed = list.iter().find(|c| (c.id, c.variant) == (id, variant)).unwrap();
            assert_eq!(listed.name, name);
            let started = Instant::now();
            let after = create(pid, slot, listed, &folder.join(format!("{slot}.sky"))).unwrap();
            println!("{name} took {:?}", started.elapsed());
            assert_eq!(after[slot], shown(name));
        }
        let plain = Character { name: "Jet-Vac".into(), id: 100, variant: 0x0000 };
        assert_eq!(create(pid, 5, &plain, &folder.join("plain.sky")).unwrap()[5], "Jet-Vac");
        assert!(clear(pid, 0).unwrap()[0].is_empty());
        let _ = std::fs::remove_dir_all(folder);
    }

    /// Needs a Dolphin running with its main window there, started with
    /// `QT_QPA_PLATFORM` set as `launch` sets it, and a figure file, so it
    /// runs only by hand:
    /// `OMOIO_DOLPHIN_PID=<pid> OMOIO_FIGURE=<file> cargo test portal_on_a_running_dolphin -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn portal_on_a_running_dolphin() {
        use std::time::Instant;
        let pid: u32 = std::env::var("OMOIO_DOLPHIN_PID").unwrap().parse().unwrap();
        let figure = std::env::var("OMOIO_FIGURE").unwrap();
        let started = Instant::now();
        let before = figures(pid).unwrap();
        println!("opened and read in {:?}: {before:?}", started.elapsed());
        assert_eq!(before.len(), SLOTS);
        let started = Instant::now();
        let loaded = load(pid, 0, Path::new(&figure)).unwrap();
        println!("load took {:?}: {loaded:?}", started.elapsed());
        assert!(!loaded[0].is_empty(), "slot 1 holds the figure: {loaded:?}");
        let started = Instant::now();
        let cleared = clear(pid, 0).unwrap();
        println!("clear took {:?}", started.elapsed());
        assert!(cleared[0].is_empty(), "slot 1 is empty again: {cleared:?}");
        let made = Path::new(&figure).with_file_name(format!("omoio-made-{}.sky", std::process::id()));
        let started = Instant::now();
        let after = create(pid, 1, &Character { name: "Spyro".into(), id: 16, variant: 0 }, &made).unwrap();
        println!("create took {:?}: {after:?}", started.elapsed());
        assert_eq!(after[1], "Spyro");
        clear(pid, 1).unwrap();
        let _ = std::fs::remove_file(made);
    }
}
