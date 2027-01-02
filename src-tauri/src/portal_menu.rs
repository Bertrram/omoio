//! The Skylanders menu: an Omoio window over the running game, opened with
//! the Guide button and used with the pad alone. It shows the figures on the
//! portal, the saved ones, and every character the game reads sorted by
//! element, and puts one on or takes one off through the game's emulator.
//!
//! Figures are the user's own files, copied into Omoio's figures folder from
//! Settings, or new ones of any character, which the emulator's own figure
//! maker makes into the same folder. The menu writes no figure data: what a
//! player asks to have changed is written by figure_change.rs, and files they
//! bring come in through figure_add.rs.
//! The menu reads a Trap Team trap, for the villain it holds, and a file the
//! user brought only as far as its plain first blocks, to tell which figure
//! it is. The Skylanders page reads how far each Skylander has come
//! (`used_skylanders`).
//! Before a figure goes on, a copy of its file is kept aside (`back_up`).

use crate::backends::{self, EmulatorBackend, Listed};
use crate::core::console::Console;
use crate::core::figure_data::{self, Trapped};
use crate::core::figures::{self, Character, Class, Element, Kind, Movement};
use crate::core::files::{change_list, move_without_replacing, read_list, replace};
use crate::core::imaginators::{self, BattleClass, Casing};
use crate::core::settings::Settings;
use crate::core::toys::{self, Toy};
use crate::core::vehicles::{self, Terrain};
use crate::core::villains::{variant_name, Villain, VILLAINS};
use crate::session::Session;
use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsStr;
use std::path::{Path, PathBuf};
#[cfg(not(windows))]
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager, WebviewUrl, WebviewWindow, WebviewWindowBuilder};
#[cfg(windows)]
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, VIRTUAL_KEY, VK_CONTROL, VK_INSERT, VK_LWIN, VK_MENU, VK_RWIN, VK_SHIFT, VK_TAB,
};
#[cfg(not(windows))]
use crate::linux::{
    OwnWindow, VIRTUAL_KEY, VK_CONTROL, VK_INSERT, VK_LWIN, VK_MENU, VK_RWIN, VK_SHIFT, VK_TAB,
};

const LABEL: &str = "portal";

/// What the emulators take as a figure file: Cemu's and RPCS3's own filters.
pub(crate) const EXTENSIONS: [&str; 4] = ["sky", "bin", "dump", "dmp"];

/// How many recently used figures are remembered, to list them first.
const RECENT: usize = 30;

/// The kind of pad that opened the menu, so its buttons are named as printed
/// on that pad, or `BY_KEYBOARD` when Insert, Tab or the Portal button
/// opened it, so the menu names the keys instead (src/portal.ts, `named`).
static FAMILY: Mutex<String> = Mutex::new(String::new());

/// What `FAMILY` holds for a menu no pad opened: the family the keyboard and
/// mouse have as a player's pad (core/pad_layout.rs, `Pad::keyboard`), which
/// no pad plugged in has (pads.rs, `family_of`).
const BY_KEYBOARD: &str = "keyboard";

/// The key that opens and closes the menu as the pad button does, for a
/// player with no pad Omoio can read (a player tried F8 and other keys,
/// reported 8 to 14 October 2026). Insert, since none of the three
/// emulators uses it unless the user binds it:
/// - RPCS3's shortcuts are Ctrl, Alt or Shift with a letter, a number, plus,
///   minus, F5, F10 or F11, and Alt+Return, Esc, F11 and F12, and its
///   keyboard pad uses W A S D, Q E R T F G, Z X C V, the arrows, Return,
///   Space, Backspace, Delete, End, Page Down and Home
///   (`rpcs3qt/shortcut_settings.cpp`, `shortcut_settings::shortcut_settings`,
///   lines 64 to 97; `Input/keyboard_pad_handler.cpp`, `init_config`, lines
///   37 to 61; commit 6d7020d5). Its game window hears no other key
///   (`rpcs3qt/gs_frame.cpp`, `handle_shortcut`).
/// - Cemu 2.6 hears Escape, Alt+Return, F11 and F12 in its game window, and
///   Alt+F4 and Ctrl+Q (`gui/MainWindow.cpp`, `OnKeyUp` and `OnKeyDown`,
///   lines 1426 to 1453, tag v2.6), and gives a pad no key unless the user
///   does: its own layouts are for SDL and XInput pads only
///   (`input/emulated/VPADController.cpp`, `set_default_mapping`, line 509).
/// - Dolphin 2609a's hotkeys are Escape, Tab, F1 to F12 alone or with Shift
///   or Alt, Alt+Return, Alt+A, Ctrl with O, P or I, and for a Game Boy
///   Advance Ctrl+Shift with O, W or R, M, and the numeric keypad's 1 to 4,
///   plus and minus (`Core/HotkeyManager.cpp`, `HotkeyManager::LoadDefaults`,
///   lines 395 to 476). Its Wii Remote uses 1, 2, Q, E, Return and the
///   arrows, and its Nunchuk W A S D, left Ctrl and left Shift
///   (`Core/HW/WiimoteEmu/WiimoteEmu.cpp`, `Wiimote::LoadDefaults`, lines 689
///   to 798; `Extension/Nunchuk.cpp`, `Nunchuk::LoadDefaults`, line 177);
///   its GameCube pad X Z C S D, Return, T F G H, I J K L, 1 2 3, Q W, Ctrl,
///   Shift and the arrows (`Core/HW/GCPadEmu.cpp`, `GCPad::LoadDefaults`,
///   lines 190 to 262; tag 2609a).
/// - The menu itself uses the arrows, Page Up and Down, Q, E, Enter, Delete,
///   Backspace, Escape, F2, F3, P and Y (`src/menu/input.ts`).
/// With Shift or Ctrl held it is left alone, since text boxes paste and copy
/// with those. All read 14 October 2026. The menu and the Portal button's
/// setting name it.
const MENU_KEY: VIRTUAL_KEY = VK_INSERT;

/// Tab opens and closes the menu too, for a keyboard with no Insert key,
/// such as a Surface's (Bertram, 21 October 2026): a keyboard player's
/// mouse is kept inside the game (cursor.rs), so the Portal button can't be
/// reached either. Tab is on every keyboard and is no key a player can be
/// given (core/keys.rs). It counts only with the game's window or the menu
/// in front, so it still moves between buttons in Omoio's own window, and
/// never with Ctrl, Alt or a Windows key held, nor with Alt or a Windows key
/// held at the look before, so Alt+Tab and Windows+Tab still switch
/// programs however quickly they are let go. Shift is let through: a
/// keyboard player holds it for the left stick's press (core/keys.rs).
///
/// The emulators still hear Tab, since Omoio can't keep a key from them.
/// RPCS3 and Cemu give it no job (rpcs3qt/shortcut_settings.cpp lines 73 to
/// 94, build 0.0.43-20344; MainWindow::OnKeyUp, Cemu v2.6), though RPCS3
/// hears it as another key, Backtab, while Shift is held (Qt's
/// qwindowskeymapper.cpp lines 1219 to 1220, Qt 6.12.0), which no layout
/// uses. Dolphin turns its speed limit off while Tab is held
/// (HotkeyManager.cpp line 433, `HK_TOGGLE_THROTTLE`, 2609a), which the
/// Hotkeys.ini Omoio writes leaves out (backends/dolphin/settings.rs,
/// `quiet_hotkeys`) unless the player has set hotkeys up in Dolphin.
const SECOND_MENU_KEY: VIRTUAL_KEY = VK_TAB;

/// Whether the menu key went down since the last look, from whether it was
/// down then (`was`), is down now (`down`), and Windows' note that it went
/// down since the last ask (`tapped`). Looked at every 50 ms, a tap of about
/// a tenth of a second is seen down; one shorter than a look is caught by
/// the note. The note isn't relied on alone, since another program asking
/// can take it (`GetAsyncKeyState`, Microsoft's documentation, Remarks). Once
/// the key has been seen down, nothing counts again until it has been seen
/// up, so holding it never opens and closes the menu over and over. F11 is
/// read the same way (`session::watch`), every 400 ms, where most taps are
/// only in the note.
fn key_went_down(was: bool, down: bool, tapped: bool) -> bool {
    !was && (down || tapped)
}

#[cfg(windows)]
fn key_state(key: VIRTUAL_KEY) -> u16 {
    unsafe { GetAsyncKeyState(i32::from(key.0)) as u16 }
}

/// As Windows says it, without its note of a press between two looks.
#[cfg(not(windows))]
fn key_state(key: VIRTUAL_KEY) -> u16 {
    if crate::linux::x11::key_down(key) { 0x8000 } else { 0 }
}

/// Reads `key`, remembering in `was` whether it was down.
pub(crate) fn menu_key_pressed(key: VIRTUAL_KEY, was: &mut bool) -> bool {
    let state = key_state(key);
    let down = state & 0x8000 != 0;
    let pressed = key_went_down(*was, down, state & 0x0001 != 0);
    *was = down;
    pressed
}

/// Whether one of Omoio's windows or the game's own window is in front, so
/// a key pressed in another program, or typed in one of the emulator's
/// other windows such as its settings, does nothing here. The key is read
/// from anywhere, as F11 is (`session::watch`).
fn omoio_or_game_in_front(game: Option<isize>) -> bool {
    use crate::backends::rpcs3::overlay;
    let front = overlay::front();
    front != 0 && (Some(front) == game || overlay::process_of(front) == std::process::id())
}

fn key_held(key: VIRTUAL_KEY) -> bool {
    let state = key_state(key);
    state & 0x8000 != 0
}

/// Whether Shift or Ctrl is held with the menu key.
fn with_shift_or_ctrl() -> bool {
    key_held(VK_SHIFT) || key_held(VK_CONTROL)
}

/// The two keys as they are read again and again from one place, for the
/// window with a friend's game in it (coop/friend/real.rs).
#[derive(Default)]
pub(crate) struct MenuKeys {
    key_was: bool,
    second_was: bool,
    switching_was: bool,
}

impl MenuKeys {
    /// Whether each of the two went down since the last look, alone. Asked
    /// every time, in front or not, so a press meant for another program is
    /// used up rather than kept for later.
    fn look(&mut self) -> (bool, bool) {
        let key = menu_key_pressed(MENU_KEY, &mut self.key_was);
        let second = menu_key_pressed(SECOND_MENU_KEY, &mut self.second_was);
        // Alt+Tab let go between two looks reads as Tab alone.
        let switching = key_held(VK_MENU) || key_held(VK_LWIN) || key_held(VK_RWIN);
        let switched = std::mem::replace(&mut self.switching_was, switching) || switching;
        (key && !with_shift_or_ctrl(), second && !key_held(VK_CONTROL) && !switched)
    }

    pub(crate) fn pressed(&mut self) -> bool {
        let (key, second) = self.look();
        key || second
    }
}

/// Whether the game's window or the menu is in front, for `SECOND_MENU_KEY`.
fn game_or_menu_in_front(app: &AppHandle, game: Option<isize>) -> bool {
    use crate::backends::rpcs3::overlay;
    let front = overlay::front();
    let menu = app
        .get_webview_window(LABEL)
        .filter(|_| showing(app))
        .and_then(|window| window.hwnd().ok())
        .map(|hwnd| hwnd.0 as isize);
    front != 0 && (Some(front) == game || Some(front) == menu)
}

pub(crate) fn data_dir(app: &AppHandle) -> Result<PathBuf, String> {
    Ok(app.path().data_dir().map_err(|e| e.to_string())?.join("Omoio"))
}

/// Where the user's figure files are kept.
pub fn folder(app: &AppHandle) -> Result<PathBuf, String> {
    Ok(data_dir(app)?.join("figures"))
}

/// Whether a file is one of the player's figures. One Omoio lent for a duel
/// isn't, wherever it was copied to.
pub(crate) fn is_figure(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| EXTENSIONS.iter().any(|known| known.eq_ignore_ascii_case(e)))
        && !crate::duel_loans::is_loan(path)
}

#[derive(serde::Serialize)]
pub struct Figure {
    /// The file's name without its extension.
    pub name: String,
    pub path: String,
    /// The character: noted when Omoio had the emulator make the figure, told
    /// from the file for one the user brought. `None` for a file that isn't a
    /// figure Omoio knows.
    pub id: Option<u16>,
    pub variant: Option<u16>,
    /// The game it was made for (`figures::own_game`), `None` as with `id`.
    pub game: Option<figures::Game>,
    /// A file the user brought. Listed in every game, but for a Creation
    /// Crystal, whether or not the game reads it.
    pub brought: bool,
    /// The character's plain figure (`figures::is_plain`).
    pub plain: bool,
    pub element: Option<Element>,
    pub kind: Option<Kind>,
    pub series: Option<u8>,
    /// How a swapper's bottom half moves.
    pub movement: Option<Movement>,
    pub class: Option<Class>,
    /// A vehicle's terrain, or a trophy's.
    pub terrain: Option<Terrain>,
    /// A vehicle's own SuperCharger, or a SuperCharger's own vehicle.
    pub partner: Option<u16>,
    /// A Sensei's battle class.
    pub battle_class: Option<BattleClass>,
    /// A Creation Crystal's casing.
    pub casing: Option<Casing>,
    /// The villain a trap holds, read from the data the game wrote to it.
    pub holds: Option<Trapped>,
    /// A trap known to hold no villain. `false` for one that can't be read
    /// now, which may hold one.
    pub empty: bool,
    /// Starred by the player.
    pub favourite: bool,
    /// On the running game's portal at some time since the game started.
    pub been_on: bool,
}

/// The villain in a trap file, and whether the trap is known to be empty.
/// Only a trap is opened, and only read. One that is on Dolphin's portal is
/// read as it was when it went on (`as_it_was`), so a villain caught since
/// shows once the trap is off, and until then it doesn't count as empty.
fn held(path: &Path, id: Option<u16>) -> (Option<Trapped>, bool) {
    if !id.is_some_and(figure_data::is_trap) {
        return (None, false);
    }
    let read = std::fs::read(path).map_err(|e| format!("couldn't be read: {e}"));
    let figure = read.and_then(|bytes| {
        <[u8; figure_data::SIZE]>::try_from(bytes.as_slice()).map_err(|_| format!("is {} bytes, not a figure's size", bytes.len()))
    });
    let empty = figure.as_ref().is_ok_and(figure_data::is_empty_trap);
    let (said, figure) = match figure {
        Ok(figure) => (figure_data::trap_in_log(&figure), Some(figure)),
        Err(why) => match as_it_was(path) {
            Some(copy) => (format!("{why}. Its newest copy: {}", figure_data::trap_in_log(&copy)), Some(copy)),
            None => (why, None),
        },
    };
    say_once(path, id, said);
    (figure.and_then(|figure| figure_data::trapped(&figure)), empty)
}

/// Writes in Omoio's log what a trap's file said, once until it says
/// something else: the menu reads every trap twice each time it opens. A
/// player's villain wasn't listed though the game had it in the trap
/// (Discord, 25 December 2026), and nothing told whether it was in the file.
fn say_once(path: &Path, id: Option<u16>, said: String) {
    static SAID: Mutex<BTreeMap<PathBuf, String>> = Mutex::new(BTreeMap::new());
    let mut last = SAID.lock().unwrap_or_else(PoisonError::into_inner);
    if last.get(path) != Some(&said) {
        crate::omoio_log::line(&format!("Trap {}: {said}", id.unwrap_or_default()));
        last.insert(path.to_path_buf(), said);
    }
}

/// The id and variant of the figure in a file the user brought. A file that
/// isn't a figure's size isn't opened, and one Dolphin has on the portal is
/// told by its newest copy (`as_it_was`).
fn brought(path: &Path) -> Option<[u16; 2]> {
    if path.metadata().ok()?.len() != figure_data::SIZE as u64 {
        return None;
    }
    figure_in(&as_it_was(path)?)
}

/// A figure's id and variant, read from its first two blocks, which no game
/// encrypts. Nothing is decrypted. A file whose own number doesn't check
/// out isn't taken for a figure, nor is a character Omoio has no element for.
fn figure_in(bytes: &[u8]) -> Option<[u16; 2]> {
    let figure = <[u8; figure_data::SIZE]>::try_from(bytes).ok()?;
    let id = figure_data::id(&figure);
    let known = figures::kind(id) != Kind::Character || figures::element(id).is_some();
    (known && figure_data::number_ok(&figure)).then(|| [id, figure_data::variant(&figure)])
}

/// Which character each figure Omoio had made is, by file name.
fn made_file(app: &AppHandle) -> Result<PathBuf, String> {
    Ok(made_in(&data_dir(app)?))
}

pub(crate) fn made_in(data: &Path) -> PathBuf {
    data.join("made-figures.json")
}

/// Figures' ids and variants by file name.
pub(crate) type Numbers = BTreeMap<String, [u16; 2]>;

pub(crate) fn made_list(app: &AppHandle) -> Numbers {
    made_file(app).ok().and_then(|file| read_list(&file).ok()).unwrap_or_default()
}

/// Which character Omoio had `figure` made as, by the list of them. `None`
/// when the file itself says it is another: the player has put a figure of
/// their own there under the name. One that can't be read, as while Dolphin
/// has it on the portal, is what the list says. So is one Omoio made with a
/// wrong variant, put back from a copy taken before `correct`.
pub(crate) fn made_as(made: &Numbers, figure: &Path) -> Option<[u16; 2]> {
    let noted = *made.get(figure.file_name()?.to_string_lossy().as_ref())?;
    let own = std::fs::read(figure).ok().and_then(|bytes| figure_in(&bytes));
    own.is_none_or(|[id, variant]| noted == [id, variant] || noted == [id, figures::right_variant(id, variant).unwrap_or(variant)])
        .then_some(noted)
}

/// Which character a saved figure is, as `list` tells it.
pub(crate) fn character_of(app: &AppHandle, figure: &Path) -> Option<[u16; 2]> {
    made_as(&made_list(app), figure).or_else(|| brought(figure))
}

/// A saved figure as a log names it: by its number, since its file's name
/// may be the player's own words, such as a child's name.
pub(crate) fn in_log(character: Option<[u16; 2]>) -> String {
    character.map_or_else(|| "a figure Omoio doesn't know".to_string(), |[id, variant]| format!("figure {id} {variant:#06x}"))
}

/// Remembers which character a new figure is, so the menu files it under
/// its element and uses it again rather than making another.
pub fn made(app: &AppHandle, figure: &Path, character: &Character) {
    let (Ok(data), Some(name)) = (data_dir(app), figure.file_name()) else {
        return;
    };
    if let Err(why) = note_made(&data, figure, character) {
        crate::omoio_log::line(&format!("Couldn't note which character {} is: {why}", name.to_string_lossy()));
    }
}

/// `made`, in the data folder `data`.
pub(crate) fn note_made(data: &Path, figure: &Path, character: &Character) -> std::io::Result<()> {
    made_new(figure);
    let name = figure.file_name().unwrap_or_default().to_string_lossy().into_owned();
    change_list(&made_in(data), |list: &mut Numbers| {
        list.insert(name, [character.id, character.variant]);
        true
    })
}

/// Figures made since Omoio started that no copy has been taken of yet. A
/// deleted figure's copies stay under its name, and a new one often gets that
/// name, so until it has a copy of its own the copies there aren't its.
static NO_COPY_YET: Mutex<BTreeSet<PathBuf>> = Mutex::new(BTreeSet::new());

fn made_new(figure: &Path) {
    NO_COPY_YET.lock().unwrap_or_else(PoisonError::into_inner).insert(figure.to_path_buf());
}

/// Where a figure's file is copied before its variant is put right, inside
/// the figures folder, which lists files only.
const BEFORE_FIX: &str = "Before the variant fix";

/// Puts the game's own variant on a figure Omoio made before with a wrong
/// one from an emulator's list, as it goes on the portal: SWAP Force left
/// location pieces locked (GitHub issue #40, 7 December 2026), and Trap Team
/// takes some traps for others. The file is copied into `BEFORE_FIX` first.
/// A figure a game has written to is never touched
/// (`figure_data::with_variant`): it keeps its wrong variant and all it has
/// done.
pub fn correct(app: &AppHandle, figure: &Path) {
    let Some(name) = figure.file_name().map(|name| name.to_string_lossy().into_owned()) else {
        return;
    };
    let Some(&[id, variant]) = made_list(app).get(&name) else {
        return;
    };
    let Some(right) = figures::right_variant(id, variant) else {
        return;
    };
    match correct_file(figure, id, variant, right) {
        Ok(true) => {
            if let Ok(file) = made_file(app) {
                let _ = change_list(&file, |list: &mut Numbers| {
                    list.insert(name.clone(), [id, right]);
                    true
                });
            }
            crate::omoio_log::line(&format!("Figure {id}: variant {variant:#06x} put right as {right:#06x}"));
        }
        Ok(false) => crate::omoio_log::line(&format!(
            "Figure {id}: variant {variant:#06x} left as made, the file isn't a new figure of it"
        )),
        Err(e) => crate::omoio_log::line(&format!("Figure {id}: couldn't put its variant right: {e}")),
    }
}

/// Copies `figure` into `BEFORE_FIX` beside it, unless the same copy is
/// there already, and writes it again with `right`. `false` when the file is not a
/// new figure of `id` with `variant`, and nothing is written.
pub(crate) fn correct_file(figure: &Path, id: u16, variant: u16, right: u16) -> std::io::Result<bool> {
    let bytes = std::fs::read(figure)?;
    let Ok(current) = <[u8; figure_data::SIZE]>::try_from(bytes.as_slice()) else {
        return Ok(false);
    };
    if (figure_data::id(&current), figure_data::variant(&current)) != (id, variant) {
        return Ok(false);
    }
    let Some(fixed) = figure_data::with_variant(&current, right) else {
        return Ok(false);
    };
    let (Some(folder), Some(name)) = (figure.parent(), figure.file_name()) else {
        return Ok(false);
    };
    let kept = folder.join(BEFORE_FIX);
    std::fs::create_dir_all(&kept)?;
    // A figure made again under a name already backed up gets a copy of its
    // own beside the first, so no original is ever lost.
    let stem = Path::new(name).file_stem().unwrap_or(name).to_string_lossy().into_owned();
    let extension = Path::new(name).extension().map(|e| format!(".{}", e.to_string_lossy())).unwrap_or_default();
    let mut copy = kept.join(name);
    let mut number = 1;
    while copy.exists() && std::fs::read(&copy)? != bytes {
        number += 1;
        copy = kept.join(format!("{stem} ({number}){extension}"));
    }
    if !copy.exists() {
        replace(&copy, &bytes)?;
    }
    replace(figure, fixed)?;
    Ok(true)
}

/// A figure's file as the menu shows it: which character it is, when Omoio
/// knows, and what a trap holds.
fn described(path: &Path, character: Option<[u16; 2]>) -> Figure {
    let id = character.map(|[id, _]| id);
    let (holds, empty) = held(path, id);
    Figure {
        name: path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default(),
        path: path.to_string_lossy().into_owned(),
        id,
        variant: character.map(|[_, variant]| variant),
        game: character.map(|[id, variant]| figures::own_game(id, variant)),
        brought: false,
        plain: character.is_some_and(|[id, variant]| figures::is_plain(id, variant)),
        element: id.and_then(figures::element),
        kind: id.map(figures::kind),
        series: character.and_then(|[_, variant]| figures::series(variant)),
        movement: id.and_then(figures::movement),
        class: id.and_then(figures::class),
        terrain: id.and_then(vehicles::terrain),
        partner: id.and_then(vehicles::partner),
        battle_class: id.and_then(imaginators::battle_class),
        casing: character.and_then(|[id, variant]| imaginators::crystal(id, variant)).map(|crystal| crystal.casing),
        holds,
        empty,
        favourite: false,
        been_on: false,
    }
}

/// The user's figure files, the ones used lately first, the rest by name.
pub fn list(app: &AppHandle) -> Vec<Figure> {
    let Ok(dir) = folder(app) else {
        return Vec::new();
    };
    let recent = data_dir(app)
        .map(|d| Settings::load(&d.join("settings.json")).recent_figures)
        .unwrap_or_default();
    let made = made_list(app);
    let mut found: Vec<Figure> = std::fs::read_dir(&dir)
        .map(|entries| {
            entries
                .flatten()
                .map(|entry| entry.path())
                .filter(|path| path.is_file() && is_figure(path))
                .map(|path| match made_as(&made, &path) {
                    Some(character) => described(&path, Some(character)),
                    None => Figure { brought: true, ..described(&path, brought(&path)) },
                })
                .collect()
        })
        .unwrap_or_default();
    found.sort_by_cached_key(|figure| {
        let file = Path::new(&figure.path)
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        (
            recent.iter().position(|used| *used == file).unwrap_or(usize::MAX),
            figure.name.to_lowercase(),
        )
    });
    crate::figure_notes::mark(app, &mut found);
    found
}

/// A Skylander the player has used, for the Skylanders page.
#[derive(serde::Serialize)]
pub struct UsedSkylander {
    /// The file's name without its extension.
    pub name: String,
    /// Its file. `progress` has the path it is on under "path".
    pub file: PathBuf,
    pub id: u16,
    pub variant: u16,
    pub element: Option<Element>,
    pub kind: Kind,
    pub class: Option<Class>,
    pub half: Option<figures::Half>,
    /// Its picture and its element's symbol, from the user's own games.
    pub picture: Option<PathBuf>,
    pub symbol: Option<PathBuf>,
    #[serde(flatten)]
    pub progress: figure_data::Progress,
    /// What its hat does, once a game's hats have been read.
    pub hat_does: Option<crate::hat_stats::Does>,
    /// Its hat's picture, from the newest of the user's games that has one.
    pub hat_picture: Option<PathBuf>,
}

/// Every saved Skylander and Creation Crystal a game has written to, read
/// for how far it has come. What each is comes from its own file, so ones
/// the user brought are in it too.
pub fn used_skylanders(app: &AppHandle) -> Vec<UsedSkylander> {
    let Ok(data) = data_dir(app) else {
        return Vec::new();
    };
    let library = crate::core::library::Library::load(&data.join("library.json"));
    let (pictures, symbols) = crate::collection::pictures(&data, library.games());
    let hats = crate::hat_stats::Hats::load(&data, &library);
    let last_used = crate::upgrades::LastUsed::load(&data);
    let files = folder(app).ok().and_then(|dir| std::fs::read_dir(dir).ok());
    files
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| is_figure(path) && path.metadata().is_ok_and(|file| file.is_file() && file.len() == figure_data::SIZE as u64))
        .filter_map(|path| {
            let figure = as_it_was(&path)?;
            let mut progress = figure_data::progress(&figure)?;
            let hat_does = progress.hat_id.and_then(|hat| hats.of(hat, last_used.game(&path)));
            let hat_picture = progress.hat_id.and_then(|hat| hats.picture(hat));
            progress.hat = progress.hat.or_else(|| hats.name(progress.hat_id?).map(str::to_string));
            let (id, variant) = (figure_data::id(&figure), figure_data::variant(&figure));
            let element = figures::element(id);
            Some(UsedSkylander {
                name: path.file_stem()?.to_string_lossy().into_owned(),
                file: path,
                id,
                variant,
                element,
                kind: figures::kind(id),
                class: figures::class(id),
                half: figures::half(id),
                picture: crate::collection::picture(&pictures, id, variant),
                symbol: element.and_then(|element| {
                    let name = serde_json::to_value(element).ok()?;
                    symbols.get(&format!("element-{}", name.as_str()?)).cloned()
                }),
                progress,
                hat_does,
                hat_picture,
            })
        })
        .collect()
}

/// A villain as the menu's villains tab shows it.
#[derive(serde::Serialize)]
pub struct VillainState {
    #[serde(flatten)]
    pub villain: Villain,
    /// Seen in one of the user's traps, now or before.
    pub caught: bool,
    /// The saved trap that holds it now.
    pub trap: Option<HeldIn>,
}

#[derive(serde::Serialize)]
pub struct HeldIn {
    pub name: String,
    pub path: String,
    pub id: u16,
    pub variant: u16,
    /// The trap's own element, `None` for the Kaos trap.
    pub element: Option<Element>,
    /// The villain's variant form, such as Outlaw Brawl and Chain.
    pub variant_form: bool,
    pub evolved: bool,
    /// A trap of the game mode that is on, not one of the player's saved ones.
    pub of_run: bool,
    /// The game has since written the same villain to another saved trap. It
    /// can move one between traps, and the trap left behind says it still
    /// holds the villain until it is on the portal again.
    pub older: bool,
}

/// Which villains Omoio has seen in a trap. Kept, so a villain stays caught
/// once its trap has taken another.
fn caught_file(app: &AppHandle) -> Result<PathBuf, String> {
    Ok(data_dir(app)?.join("caught-villains.json"))
}

/// Every Trap Team villain: which ones the user has caught and which saved
/// trap holds each now. One in several traps is there once for each. A game
/// mode has traps of its own, kept with it (runs.rs): a villain caught in one
/// counts, and its trap shows while that mode is on (a player's Gulper was
/// missing, Discord, 25 December 2026).
pub fn villains(app: &AppHandle) -> Vec<VillainState> {
    let mut traps: Vec<Trap> = list(app).into_iter().map(|figure| Trap { figure, of_run: false }).collect();
    let mut caught = held_in(&traps);
    let (on, off): (Vec<_>, Vec<_>) = crate::runs::figures_of_runs(app).into_iter().partition(|(_, on)| *on);
    let of_runs = |files: Vec<(PathBuf, bool)>| files.iter().map(|(file, _)| trap_of_run(file)).collect::<Vec<Trap>>();
    traps.extend(of_runs(on));
    caught.append(&mut held_in(&traps));
    caught.append(&mut held_in(&of_runs(off)));
    if let Ok(file) = caught_file(app) {
        let _ = change_list(&file, |known: &mut BTreeSet<u16>| {
            let before = known.len();
            known.append(&mut caught);
            caught.clone_from(known);
            caught.len() != before
        });
    }
    VILLAINS.iter().flat_map(|&villain| states(villain, caught.contains(&villain.id), &traps)).collect()
}

struct Trap {
    figure: Figure,
    of_run: bool,
}

/// A game mode's figure, called as the emulator calls it: its file's name
/// begins with its id and variant (`runs::run_put_other`).
fn trap_of_run(file: &Path) -> Trap {
    let mut figure = described(file, brought(file).or_else(|| numbered(file)));
    if let Some(name) = figure.name.splitn(3, ' ').nth(2) {
        figure.name = name.to_string();
    }
    Trap { figure, of_run: true }
}

/// The id and variant in the name of such a file, for one that can't be read
/// now. `None` for a Skylander's, which has none.
fn numbered(file: &Path) -> Option<[u16; 2]> {
    let mut words = file.file_name()?.to_str()?.splitn(3, ' ');
    let (id, variant) = (words.next()?, words.next()?);
    words.next().filter(|_| variant.len() == 4)?;
    Some([id.parse().ok()?, u16::from_str_radix(variant, 16).ok()?])
}

/// The traps of the game mode that is on, for the menu to pick an empty one.
pub fn run_traps(app: &AppHandle) -> Vec<Figure> {
    let files = crate::runs::figures_of_runs(app).into_iter().filter(|(_, on)| *on);
    files.map(|(file, _)| trap_of_run(&file).figure).filter(|figure| figure.id.is_some_and(figure_data::is_trap)).collect()
}

fn held_in(traps: &[Trap]) -> BTreeSet<u16> {
    traps.iter().filter_map(|trap| trap.figure.holds.map(|holds| holds.villain)).collect()
}

/// A villain in each trap that holds it, its variant form under its own
/// name, or once in no trap.
fn states(villain: Villain, caught: bool, traps: &[Trap]) -> Vec<VillainState> {
    let mut found: Vec<VillainState> = traps
        .iter()
        .filter_map(|Trap { figure: trap, of_run }| {
            let holds = trap.holds.filter(|holds| holds.villain == villain.id)?;
            let name = holds.variant.then(|| variant_name(villain.id)).flatten().unwrap_or(villain.name);
            let held = HeldIn {
                name: trap.name.clone(),
                path: trap.path.clone(),
                id: trap.id?,
                variant: trap.variant?,
                element: trap.element,
                variant_form: holds.variant,
                evolved: holds.evolved,
                of_run: *of_run,
                older: false,
            };
            Some(VillainState { villain: Villain { name, ..villain }, caught, trap: Some(held) })
        })
        .collect();
    mark_older(&mut found, |path| std::fs::metadata(path).and_then(|file| file.modified()).ok());
    if found.is_empty() {
        found.push(VillainState { villain, caught, trap: None });
    }
    found
}

/// Marks every saved trap but the one `written` last, among those with the
/// villain in the same form, and puts that one first. A trap whose time isn't
/// known is never marked.
fn mark_older(found: &mut [VillainState], written: impl Fn(&str) -> Option<std::time::SystemTime>) {
    let times: Vec<_> = found
        .iter()
        .filter_map(|state| state.trap.as_ref().filter(|trap| !trap.of_run))
        .filter_map(|trap| Some((trap.variant_form, written(&trap.path)?)))
        .collect();
    for trap in found.iter_mut().filter_map(|state| state.trap.as_mut()).filter(|trap| !trap.of_run) {
        let own = written(&trap.path);
        trap.older = own.is_some_and(|own| times.iter().any(|&(form, time)| form == trap.variant_form && time > own));
    }
    found.sort_by_key(|state| state.trap.as_ref().is_some_and(|trap| trap.older));
}

/// `figure` as a path, when it is a figure file in the figures folder.
pub(crate) fn saved<'a>(app: &AppHandle, figure: &'a str) -> Result<&'a Path, String> {
    let dir = folder(app)?;
    let path = Path::new(figure);
    let in_folder = path.parent().is_some_and(|parent| parent == dir);
    if !in_folder || !is_figure(path) || !path.is_file() {
        return Err("That isn't one of your saved figures.".to_string());
    }
    Ok(path)
}

/// Moves one of the user's saved figures to the Recycle Bin, and forgets
/// what was kept of it (`figure_notes::gone`). Only a figure file in the
/// figures folder is taken. The Recycle Bin rather than gone for good, so a
/// figure deleted by mistake, with everything its game saved on it, can be
/// put back.
pub fn delete(app: &AppHandle, figure: &str) -> Result<(), String> {
    let path = saved(app, figure)?;
    crate::coop::away::is_here(app, path)?;
    delete_in(path, &backups(app)?, ("figure", "the portal"), to_recycle_bin)?;
    let Some(name) = path.file_name().map(|name| name.to_string_lossy().into_owned()) else {
        return Ok(());
    };
    crate::figure_notes::gone(&data_dir(app)?, &name);
    Ok(())
}

/// Has `bin` throw a figure out, once no emulator holds it and the newest of
/// its `backups` is the figure as it is now: a drive can have its Recycle Bin
/// switched off, where Windows deletes for good and says all went well, and
/// the copy taken as the figure went on knows nothing of what it did since.
/// `noun` is what the game calls the figure, and `on` where it goes on.
pub(crate) fn delete_in(
    figure: &Path,
    backups: &Path,
    (noun, on): (&str, &str),
    bin: impl FnOnce(&Path) -> Result<(), String>,
) -> Result<(), String> {
    let _turn = one_at_a_time();
    if !crate::figure_notes::is_free(figure).map_err(|_| format!("Couldn't open that {noun}'s file, so it wasn't deleted."))? {
        return Err(format!("Take it off {on} first, then delete it."));
    }
    if !copy_kept(figure, backups) {
        return Err(format!("Couldn't keep a copy of that {noun}, so it wasn't deleted. Check that the drive has room."));
    }
    bin(figure)
}

/// Keeps a copy of `figure` among `backups`, and says whether the newest
/// one there is now the figure as it is.
pub(crate) fn copy_kept(figure: &Path, backups: &Path) -> bool {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |since| since.as_secs());
    let newest = || copies_in(&backups.join(figure.file_name()?)).pop().and_then(|copy| std::fs::read(copy).ok());
    back_up_into(figure, backups, now).is_ok() && newest().is_some_and(|held| std::fs::read(figure).is_ok_and(|bytes| bytes == held))
}

/// Moves a file to the Recycle Bin as Explorer's Delete does, without
/// asking or showing anything: Windows' own file operation, with undo
/// allowed.
#[cfg(windows)]
pub(crate) fn to_recycle_bin(path: &Path) -> Result<(), String> {
    use std::os::windows::ffi::OsStrExt;
    use windows::Win32::UI::Shell::{
        SHFileOperationW, FOF_ALLOWUNDO, FOF_NOCONFIRMATION, FOF_NOERRORUI, FOF_SILENT, FO_DELETE, SHFILEOPSTRUCTW,
    };
    // The list of files ends with an empty one, so two nulls.
    let from: Vec<u16> = path.as_os_str().encode_wide().chain([0, 0]).collect();
    let mut operation = SHFILEOPSTRUCTW {
        wFunc: FO_DELETE,
        pFrom: windows::core::PCWSTR(from.as_ptr()),
        fFlags: (FOF_ALLOWUNDO | FOF_NOCONFIRMATION | FOF_NOERRORUI | FOF_SILENT).0 as u16,
        ..Default::default()
    };
    let failed = unsafe { SHFileOperationW(&mut operation) } != 0 || operation.fAnyOperationsAborted.as_bool();
    if failed || path.exists() {
        return Err("Couldn't move that figure to the Recycle Bin.".to_string());
    }
    Ok(())
}

#[cfg(not(windows))]
pub(crate) fn to_recycle_bin(path: &Path) -> Result<(), String> {
    use gtk::gio::{prelude::FileExt, Cancellable, File};
    File::for_path(path).trash(Cancellable::NONE).map_err(|_| "Couldn't move that figure to the Recycle Bin.".to_string())
}

/// Copies one figure file into the figures folder in `data`, Omoio's own
/// folder, and a Disney Infinity figure or a LEGO Dimensions tag into its
/// toy's own folder inside it, told by its size (`toy_menu::toy_of_file`), so
/// the Skylanders menu never lists it. There it is called as
/// `toy_menu::name_in` says. The same figure at another level can have the
/// name already, so with `other_levels` one with other bytes gets a free name
/// beside it, and without it only another figure does. `false` when it is there
/// already.
pub(crate) fn add_one(data: &Path, figure: &Path, other_levels: bool) -> Result<bool, String> {
    let _turn = one_at_a_time();
    let toy = crate::toy_menu::toy_of_file(figure).and_then(|toy| Some((toy, toy.folder()?)));
    let figures = data.join("figures");
    let into = toy.map_or_else(|| figures.clone(), |(_, folder)| figures.join(folder));
    std::fs::create_dir_all(&into).map_err(|_| "Couldn't make the figures folder.".to_string())?;
    let held = std::fs::read(figure).map_err(|_| "Couldn't copy that figure file.".to_string())?;
    let part = |part: Option<&OsStr>| part.unwrap_or_default().to_string_lossy().into_owned();
    let first = if toy.is_some() { crate::toy_menu::name_in(&into, figure) } else { part(figure.file_name()) };
    let first = Path::new(&first);
    // Called something else there, a name that is taken is this figure's own,
    // which a game may have written to since.
    if !part(first.extension()).eq_ignore_ascii_case(&part(figure.extension())) && into.join(first).exists() {
        return Ok(false);
    }
    let (name, ending) = (part(first.file_stem()), part(first.extension()));
    let names = (1..).map(|n| if n == 1 { format!("{name}.{ending}") } else { format!("{name} {n}.{ending}") });
    for name in names {
        let to = into.join(&name);
        if !to.exists() {
            replace(&to, &held).map_err(|_| "Couldn't copy that figure file.".to_string())?;
            // What was noted of a file of this name that is gone isn't this one's.
            match toy {
                Some((toy, _)) => crate::toy_menu::forget_in(data, toy, &to),
                None => {
                    let _ = change_list(&made_in(data), |made: &mut Numbers| made.remove(&name).is_some());
                }
            }
            return Ok(true);
        }
        let is_it = |there: Vec<u8>| there == held || (!other_levels && is_same_figure(&there, &held));
        if std::fs::read(&to).is_ok_and(is_it) {
            return Ok(false);
        }
    }
    Ok(false)
}

/// Whether two files are the one figure, at whatever level, by its serial
/// number, as `toy_menu::name_in` knows it.
fn is_same_figure(one: &[u8], other: &[u8]) -> bool {
    one.len() == other.len() && serial(one) == serial(other)
}

/// The files in a folder that are a whole figure by name and size, and with
/// `deeper` those in the folders in it.
pub(crate) fn figure_files(folder: &Path, deeper: bool) -> Vec<PathBuf> {
    let entries = |folder: &Path| std::fs::read_dir(folder).into_iter().flatten().flatten().map(|entry| entry.path()).collect::<Vec<_>>();
    let mut found = entries(folder);
    if deeper {
        let inside: Vec<PathBuf> = found.iter().filter(|path| path.is_dir()).flat_map(|path| entries(path)).collect();
        found.extend(inside);
    }
    found.retain(|path| is_whole_figure(path));
    found.sort();
    found
}

/// Whether a file is a whole figure by name and size.
pub(crate) fn is_whole_figure(path: &Path) -> bool {
    let whole = path.metadata().is_ok_and(|file| file.is_file() && file.len() == figure_data::SIZE as u64);
    is_figure(path) && (whole || crate::toy_menu::toy_of_file(path).is_some())
}

/// How many copies of one figure are kept, the newest. A copy is 1 KB. A
/// folder can hold as many again of figures that had the name before
/// (`move_backups`). Those taken before the player changed the figure
/// (`keep_before_change`) are kept beside them for good.
const BACKUPS_KEPT: usize = 20;

/// What follows the second in the name of a copy taken before the player
/// changed the figure.
const BEFORE_CHANGE: &str = " before a change";

/// Where the copies are kept, inside the figures folder so a player who
/// opens it from Settings finds them: a folder for each figure by its file
/// name, and in it the file as it was each time it went on, when it had
/// changed since, named for the second it was taken, as save backups are
/// (saves.rs).
fn backups(app: &AppHandle) -> Result<PathBuf, String> {
    Ok(folder(app)?.join("Backups"))
}

/// Keeps a copy of a figure's file before it goes on the portal, so a
/// figure the game later calls broken can be put back as it was. While a
/// figure is on, its emulator writes each block the game sends straight into
/// the file (Cemu's `SkylanderUSB::WriteBlock` and `Skylander::Save`,
/// Skylander.cpp lines 919 to 939 and 1001 to 1008, v2.6; RPCS3's
/// `sky_portal::write_block` and `skylander::save`, Emu/Io/Skylander.cpp
/// lines 35 to 47 and 144 to 163, master 599ab4f; read 22 October 2026), so
/// a write cut off by the figure coming off or the emulator closing stays
/// as far as the game got. The copy is the file's bytes as they are; nothing
/// in them is decrypted or changed. A figure that can't be copied still goes
/// on.
pub fn back_up(app: &AppHandle, figure: &Path) {
    let taken = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |since| since.as_secs());
    if let Ok(backups) = backups(app) {
        let _ = back_up_into(figure, &backups, taken);
    }
}

/// Copies `figure` into its folder among `backups`, unless the newest copy
/// there already holds the same bytes, and lets the oldest copies go past
/// `BACKUPS_KEPT`, counting this figure's and any other's apart. Returns the
/// copy made, if one was.
pub(crate) fn back_up_into(figure: &Path, backups: &Path, taken: u64) -> std::io::Result<Option<PathBuf>> {
    let (Some(name), Some(extension)) = (figure.file_name(), figure.extension()) else {
        return Ok(None);
    };
    let bytes = std::fs::read(figure)?;
    let copy = keep_copy(name, extension, &bytes, backups, taken)?;
    NO_COPY_YET.lock().unwrap_or_else(PoisonError::into_inner).remove(figure);
    Ok(copy)
}

/// The second half of `back_up_into`, for bytes already read.
pub(crate) fn keep_copy(name: &OsStr, extension: &OsStr, bytes: &[u8], backups: &Path, taken: u64) -> std::io::Result<Option<PathBuf>> {
    let kept = backups.join(name);
    let copies = copies_in(&kept);
    if copies.last().is_some_and(|newest| std::fs::read(newest).is_ok_and(|held| held == bytes)) {
        return Ok(None);
    }
    std::fs::create_dir_all(&kept)?;
    // Always after the newest one: two in the same second, as a figure put
    // on, taken off and put on again can make, would share a name, and with
    // the PC's clock set back this one would count as the oldest and go.
    let newest = copies.last().and_then(|copy| second_of(copy));
    let second = newest.map_or(taken, |newest| taken.max(newest + 1));
    let copy = kept.join(second.to_string()).with_extension(extension);
    replace(&copy, bytes)?;
    let (own, others): (Vec<_>, Vec<_>) = copies_in(&kept)
        .into_iter()
        .filter(|copy| !is_before_change(copy))
        .partition(|copy| std::fs::read(copy).is_ok_and(|held| serial(&held) == serial(bytes)));
    for copies in [own, others] {
        for old in &copies[..copies.len().saturating_sub(BACKUPS_KEPT)] {
            let _ = std::fs::remove_file(old);
        }
    }
    Ok(Some(copy))
}

/// Keeps the figure as it is before the player changes it, for as long as the
/// figure's copies are there: each time on the portal can add one, and the
/// one to go back to mustn't be let go for those. Gives that copy, read back.
pub(crate) fn keep_before_change(name: &OsStr, extension: &OsStr, bytes: &[u8], backups: &Path, taken: u64) -> std::io::Result<PathBuf> {
    keep_copy(name, extension, bytes, backups, taken)?;
    let mut copy = copies_in(&backups.join(name)).pop().ok_or(std::io::ErrorKind::NotFound)?;
    if !is_before_change(&copy) {
        let mut marked = copy.file_stem().unwrap_or_default().to_os_string();
        marked.push(BEFORE_CHANGE);
        let marked = copy.with_file_name(marked).with_extension(extension);
        move_without_replacing(&copy, &marked)?;
        copy = marked;
    }
    if std::fs::read(&copy)? != bytes {
        return Err(std::io::ErrorKind::InvalidData.into());
    }
    Ok(copy)
}

fn is_before_change(copy: &Path) -> bool {
    copy.file_stem().is_some_and(|stem| stem.to_string_lossy().ends_with(BEFORE_CHANGE))
}

/// What tells a figure from every other: the first 16 bytes of its file,
/// which carry the serial number in all three toys and which no game writes.
pub(crate) fn serial(figure: &[u8]) -> &[u8] {
    &figure[..figure.len().min(16)]
}

/// A copy of a figure that can be put back, and the second it was taken.
#[derive(Debug, PartialEq, serde::Serialize)]
pub struct FigureCopy {
    pub path: PathBuf,
    pub taken: u64,
    /// Taken as the player changed the figure.
    pub before_change: bool,
    /// How far the figure had come, for a Skylander.
    pub level: Option<u8>,
    pub gold: Option<u16>,
    /// How many upgrades it had.
    pub upgrades: Option<usize>,
}

impl FigureCopy {
    fn new(path: PathBuf, bytes: &[u8]) -> Option<Self> {
        let progress = <&[u8; figure_data::SIZE]>::try_from(bytes).ok().and_then(figure_data::progress).unwrap_or_default();
        let bought = |has: figure_data::Upgrades| {
            let more = [has.soul_gem, has.wow_pow];
            [&has.basic[..], &has.path, &has.other_path, &more].concat().into_iter().filter(|&bought| bought).count()
        };
        Some(Self {
            taken: second_of(&path)?,
            before_change: is_before_change(&path),
            level: progress.level,
            gold: progress.gold,
            upgrades: progress.upgrades.map(bought),
            path,
        })
    }
}

/// The kept copies of one of the user's figures that differ from it as it is
/// now, the newest first.
pub fn copies(app: &AppHandle, figure: &str) -> Result<Vec<FigureCopy>, String> {
    let path = saved(app, figure)?;
    let now = std::fs::read(path).map_err(|_| "Couldn't read that figure's file.".to_string())?;
    Ok(copies_of(path, &now, &backups(app)?))
}

fn copies_of(figure: &Path, now: &[u8], backups: &Path) -> Vec<FigureCopy> {
    let Some(name) = figure.file_name() else {
        return Vec::new();
    };
    copies_in(&backups.join(name))
        .into_iter()
        .rev()
        .filter_map(|path| {
            let bytes = std::fs::read(&path).ok().filter(|bytes| bytes != now && can_replace(bytes, now))?;
            FigureCopy::new(path, &bytes)
        })
        .collect()
}

/// Whether a copy is the same figure as the file it would replace: a whole
/// figure with the same two first blocks, its serial, number and variant,
/// which no game changes. A figure deleted and made again under the same
/// name has another serial. A file too broken to say takes any whole copy.
fn can_replace(copy: &[u8], now: &[u8]) -> bool {
    let whole = |bytes: &[u8]| <[u8; figure_data::SIZE]>::try_from(bytes).is_ok_and(|figure| figure_data::number_ok(&figure));
    whole(copy) && (!whole(now) || copy[..0x20] == now[..0x20])
}

/// Puts a kept copy of one of the user's figures back in its place, whole
/// and as it was. The figure as it is now becomes a copy first, so this can
/// be undone the same way. `left` is the sum of what a change left, when this
/// undoes it (`figure_change::Changed`).
pub fn restore(app: &AppHandle, figure: &str, copy: &str, left: Option<&str>) -> Result<(), String> {
    let path = saved(app, figure)?;
    crate::coop::away::is_here(app, path)?;
    let taken = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |since| since.as_secs());
    restore_from(path, Path::new(copy), &backups(app)?, taken, left)?;
    crate::omoio_log::line(&format!(
        "Put back {}'s copy {}",
        in_log(character_of(app, path)),
        Path::new(copy).file_name().unwrap_or_default().to_string_lossy()
    ));
    Ok(())
}

pub(crate) use crate::core::files::IN_USE;

/// Held while Omoio changes, adds, renames or deletes a figure. The pages can
/// ask for the next before the last is done, and each looks at what is there
/// before it writes.
pub(crate) fn one_at_a_time() -> MutexGuard<'static, ()> {
    static WRITING: Mutex<()> = Mutex::new(());
    WRITING.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Opens a figure's file so that no other program can write to it until this
/// is let go. Every emulator keeps the file open to write for as long as the
/// figure is on its portal (Cemu's `skyFile`, RPCS3's `skylander::sky_file`,
/// Dolphin's `m_sky_file`), so while one has it this fails with `IN_USE`,
/// whatever the menu believes is on. Another file can still be put in its
/// place meanwhile (`put_in_place`), which Windows counts as a delete.
#[cfg(windows)]
pub(crate) fn hold(figure: &Path) -> std::io::Result<std::fs::File> {
    use std::os::windows::fs::OpenOptionsExt;
    use windows::Win32::Storage::FileSystem::{FILE_SHARE_DELETE, FILE_SHARE_READ};
    std::fs::OpenOptions::new().read(true).share_mode((FILE_SHARE_READ | FILE_SHARE_DELETE).0).open(figure)
}

/// On Linux only that none has it now: nothing keeps one from opening it.
#[cfg(not(windows))]
pub(crate) use crate::linux::open_alone as hold;

/// How putting other data in a figure's file went wrong.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum NotPut {
    /// The figure is as it was.
    AsItWas,
    /// What was read back was something else, and the figure as it was has
    /// been put back.
    PutBack,
    /// As that, but it couldn't be put back.
    Broken,
}

/// Puts `new` in the place of `old` in a figure's file with `write`, which
/// swaps in a file written beside it (`files::replace`), so one stopped at any
/// point leaves the one or the other whole. Then reads it back.
pub(crate) fn put_in_place(figure: &Path, old: &[u8], new: &[u8], write: impl Fn(&Path, &[u8]) -> std::io::Result<()>) -> Result<(), NotPut> {
    let holds = |bytes: &[u8]| std::fs::read(figure).is_ok_and(|held| held == bytes);
    if write(figure, new).is_ok() && holds(new) {
        return Ok(());
    }
    if holds(old) {
        return Err(NotPut::AsItWas);
    }
    let _ = write(figure, old);
    Err(if holds(old) { NotPut::PutBack } else { NotPut::Broken })
}

fn restore_from(figure: &Path, copy: &Path, backups: &Path, taken: u64, left: Option<&str>) -> Result<(), String> {
    use std::io::Read;
    let _turn = one_at_a_time();
    let as_it_was = || "Couldn't put that copy back. The figure is as it was.".to_string();
    let failed = |_| as_it_was();
    let (Some(name), Some(extension)) = (figure.file_name(), figure.extension()) else {
        return Err("That isn't one of your saved figures.".to_string());
    };
    let mut file = hold(figure).map_err(|e| {
        if e.raw_os_error() == Some(IN_USE) {
            "That figure is on the portal. Take it off first, then put the copy back.".to_string()
        } else {
            failed(e)
        }
    })?;
    let mut now = Vec::new();
    file.read_to_end(&mut now).map_err(failed)?;
    if left.is_some_and(|left| crate::figure_change::sum(&now) != left) {
        let name = figure.file_stem().unwrap_or_default().to_string_lossy();
        return Err(format!("{name} has been played since the change, so it stays as it is. The one from before is among its earlier copies."));
    }
    if !copies_of(figure, &now, backups).iter().any(|kept| kept.path == copy) {
        return Err("That copy isn't of this figure, or isn't there any more.".to_string());
    }
    // Read before the figure is kept, which can let the oldest copy go.
    let bytes = std::fs::read(copy).map_err(failed)?;
    keep_copy(name, extension, &now, backups, taken).map_err(failed)?;
    put_in_place(figure, &now, &bytes, |file, bytes| replace(file, bytes)).map_err(|not| match not {
        NotPut::AsItWas | NotPut::PutBack => as_it_was(),
        NotPut::Broken => "Couldn't write the figure's file. The figure as it was is among its earlier copies.".to_string(),
    })
}

/// The second a copy was taken, which its name starts with.
fn second_of(copy: &Path) -> Option<u64> {
    let stem = copy.file_stem()?.to_str()?;
    stem.strip_suffix(BEFORE_CHANGE).unwrap_or(stem).parse().ok()
}

/// A saved figure's bytes, for showing what it has done. Dolphin keeps the
/// file of one on the portal to itself, so that one is read from its newest
/// copy, taken as it went on (`back_up`). `None` for one made there, which has
/// none yet.
pub(crate) fn as_it_was(figure: &Path) -> Option<[u8; figure_data::SIZE]> {
    let bytes = std::fs::read(figure).ok().or_else(|| {
        if NO_COPY_YET.lock().unwrap_or_else(PoisonError::into_inner).contains(figure) {
            return None;
        }
        let copies = copies_in(&figure.parent()?.join("Backups").join(figure.file_name()?));
        std::fs::read(copies.last()?).ok()
    })?;
    bytes.try_into().ok()
}

/// The copies kept of one figure, oldest first, by the second in each name.
pub(crate) fn copies_in(kept: &Path) -> Vec<PathBuf> {
    let mut copies: Vec<(u64, PathBuf)> = std::fs::read_dir(kept)
        .map(|entries| {
            entries
                .flatten()
                .map(|entry| entry.path())
                .filter(|path| path.is_file())
                .filter_map(|path| Some((second_of(&path)?, path)))
                .collect()
        })
        .unwrap_or_default();
    copies.sort();
    copies.into_iter().map(|(_, path)| path).collect()
}

/// A renamed figure's backups (`back_up`) go with it, so putting it back as
/// it was still finds them. Where copies are kept under the new name
/// already, from a figure of that name deleted before, they stay, and these
/// join them under names of their own. Where only the case changes, Windows
/// sees one folder, which is renamed.
pub(crate) fn move_backups(backups: &Path, old: &str, new: &str, same_file: bool) {
    let (from, to) = (backups.join(old), backups.join(new));
    if !from.is_dir() {
        return;
    }
    if same_file || !to.exists() {
        let _ = move_without_replacing(&from, &to);
        return;
    }
    for copy in std::fs::read_dir(&from).into_iter().flatten().flatten() {
        let copy = copy.path();
        let (Some(mut second), Some(extension)) = (second_of(&copy), copy.extension()) else {
            continue;
        };
        let mark = if is_before_change(&copy) { BEFORE_CHANGE } else { "" };
        let named = |second: u64| to.join(format!("{second}{mark}")).with_extension(extension);
        while named(second).exists() {
            second += 1;
        }
        let into = named(second);
        let _ = move_without_replacing(&copy, &into);
    }
    let _ = std::fs::remove_dir(&from);
}

/// The characters an emulator's figure maker offered, kept with the
/// emulator's version so a newer emulator is asked again, and whether the
/// read reached both ends of the maker's list (`backends::kept_or_read`).
/// A list kept by Omoio 0.3.5 or before doesn't say, so it is read once more.
///
/// `all_answered` says the read counted as whole only when every question
/// it asked was answered, as reads have since 0.4.0. Up to 0.3.6 Dolphin's
/// maker was asked about each figure one by one, and its read was kept as
/// whole even when some questions went wrong, so a Dolphin list kept
/// without it is read once more (backends/dolphin/portal.rs, `characters`).
/// The other makers list their figures at once and are read as before.
#[derive(serde::Serialize, serde::Deserialize)]
struct Kept {
    version: String,
    #[serde(default)]
    whole: bool,
    #[serde(default)]
    all_answered: bool,
    characters: Vec<Character>,
}

impl Kept {
    /// Whether this kept list can be offered without reading again, for a
    /// maker that `lists` its figures at once or not.
    fn whole(&self, lists: bool) -> bool {
        self.whole && (lists || self.all_answered)
    }
}

/// Every character the running game's emulator can make a figure of. Read
/// from the emulator the first time and kept, since the list only changes
/// with a new emulator. An emulator whose maker doesn't list them with
/// their numbers gets those Omoio read from the others.
/// The emulator, by process, whose figure list was read during this game.
/// A list that still isn't whole is read again only once a game: where
/// Dolphin's list isn't the one Omoio knows, its read asks about some ninety
/// figures through its windows, and doing that at every opening of the menu,
/// for a figure that never answers, made the menu slow to open every time.
static READ_FOR: Mutex<Option<u32>> = Mutex::new(None);

pub fn characters(
    app: &AppHandle,
    backend: &dyn EmulatorBackend,
    console: Console,
    game: Option<figures::Game>,
    pid: u32,
) -> Result<Vec<Character>, String> {
    let own = figures::characters_file_for(console, game);
    let version = backend.figures_as_of(&backend.detect_version(app).unwrap_or_default());
    let file = data_dir(app)?.join(&own);
    let lists = backend.lists_characters(game);
    let read_already = *READ_FOR.lock().unwrap_or_else(std::sync::PoisonError::into_inner) == Some(pid);
    let kept = std::fs::read_to_string(&file)
        .ok()
        .and_then(|text| serde_json::from_str::<Kept>(&text).ok())
        .map(|kept| {
            let whole = kept.whole(lists) || read_already;
            (backend.figures_as_of(&kept.version), Listed { items: kept.characters, whole })
        });
    let read = || {
        *READ_FOR.lock().unwrap_or_else(std::sync::PoisonError::into_inner) = Some(pid);
        let read = backend.portal_characters(pid, game);
        crate::omoio_log::line(&how_it_read(&own, &read));
        read
    };
    let (listed, keep) = backends::kept_or_read(kept, &version, read, |a, b| a.name == b.name);
    if let Some(keep) = keep.filter(|keep| !keep.items.is_empty()) {
        let kept = Kept { version, whole: keep.whole, all_answered: keep.whole, characters: keep.items };
        if let Ok(text) = serde_json::to_string(&kept) {
            if let Err(why) = replace(&file, text) {
                crate::omoio_log::line(&format!("portal: couldn't keep {own}: {why}"));
            }
        }
    }
    if lists {
        return listed;
    }
    // A maker that names only some of its figures with their numbers, as
    // Dolphin's does (backends/dolphin/portal.rs, `characters`): those, and
    // the ones read from the other emulators' makers beside them.
    let listed = listed.unwrap_or_default();
    match from_the_others(&data_dir(app)?, &own) {
        Ok(others) => Ok(merge([listed, others].into_iter())),
        Err(_) if !listed.is_empty() => Ok(listed),
        Err(why) => Err(why),
    }
}

/// What the log says of a read of a maker's list. One cut short offers only
/// some of the figures, which a player sees as Skylanders missing.
fn how_it_read(file: &str, read: &Result<Listed<Character>, String>) -> String {
    match read {
        Ok(Listed { items, whole: true }) => format!("portal: read {} figures for {file}, the whole list", items.len()),
        Ok(Listed { items, .. }) => format!("portal: read {} figures for {file}, not the whole list", items.len()),
        Err(why) => format!("portal: couldn't read the figures for {file}: {why}"),
    }
}

/// The characters Omoio has read already for a game on this console, without
/// asking the emulator, which may put a window over a game being played.
pub(crate) fn known_characters(app: &AppHandle, console: Console, game: Option<figures::Game>) -> Vec<Character> {
    let Ok(data) = data_dir(app) else { return Vec::new() };
    let own = figures::characters_file_for(console, game);
    let kept = std::fs::read_to_string(data.join(&own)).ok().and_then(|text| serde_json::from_str::<Kept>(&text).ok());
    match kept {
        Some(kept) if !kept.characters.is_empty() => kept.characters,
        _ => from_the_others(&data, &own).unwrap_or_default(),
    }
}

/// The characters kept from every other emulator's maker, each once by its
/// number, in the order of the files' names. Dolphin's whole list counts only
/// where neither Cemu's nor RPCS3's is there: it has the same figures under
/// names of its own, and a few under other numbers, which would show twice.
pub(crate) fn from_the_others(data: &Path, own: &str) -> Result<Vec<Character>, String> {
    let mut files: Vec<PathBuf> = std::fs::read_dir(data)
        .map(|entries| entries.flatten().map(|entry| entry.path()).collect())
        .unwrap_or_default();
    files.retain(|file| {
        file.file_name()
            .and_then(|name| name.to_str())
            .is_some_and(|name| name.starts_with("characters-") && name.ends_with(".json") && name != own)
    });
    let others = [Console::Ps3, Console::WiiU].map(figures::characters_file);
    if files.iter().any(|file| others.iter().any(|other| file.ends_with(other))) {
        files.retain(|file| !file.ends_with(figures::WII_WHOLE_LIST));
    }
    files.sort();
    let lists = files
        .iter()
        .filter_map(|file| std::fs::read_to_string(file).ok())
        .filter_map(|text| serde_json::from_str::<Kept>(&text).ok())
        .map(|kept| kept.characters);
    let merged = merge(lists);
    if merged.is_empty() {
        Err("Omoio learns which figures can be made from Cemu's or RPCS3's figure maker. \
             Make one figure in a Skylanders game there once, and they show here too."
            .to_string())
    } else {
        Ok(merged)
    }
}

fn merge(lists: impl Iterator<Item = Vec<Character>>) -> Vec<Character> {
    let mut merged: Vec<Character> = Vec::new();
    for character in lists.flatten() {
        if !merged.iter().any(|known| known.id == character.id && known.variant == character.variant) {
            merged.push(character);
        }
    }
    merged
}

/// Where a new figure of a character is kept: the figures folder, under the
/// character's name.
pub fn new_figure(app: &AppHandle, name: &str) -> Result<PathBuf, String> {
    let dir = folder(app)?;
    std::fs::create_dir_all(&dir).map_err(|_| "Couldn't make the figures folder.".to_string())?;
    Ok(dir.join(figures::free_name(name, |file| dir.join(file).exists())))
}

/// Remembers a figure as just used, so the menu lists it first, and the game
/// it was used in, whose names its upgrades then have.
pub fn used(app: &AppHandle, figure: &str) {
    let (Ok(dir), Some(name)) = (data_dir(app), Path::new(figure).file_name()) else {
        return;
    };
    let name = name.to_string_lossy().into_owned();
    if let Some(playing) = app.state::<Session>().playing() {
        crate::upgrades::used_in(&dir, &name, &playing.title_id);
    }
    let file = dir.join("settings.json");
    let _ = Settings::edit(&file, |settings| {
        settings.recent_figures.retain(|known| *known != name);
        settings.recent_figures.insert(0, name);
        settings.recent_figures.truncate(RECENT);
    });
}

#[derive(Clone, serde::Serialize)]
struct MenuState {
    open: bool,
    family: String,
}

pub fn family() -> String {
    let family = FAMILY.lock().unwrap().clone();
    if family.is_empty() {
        "generic".to_string()
    } else {
        family
    }
}

fn tell(app: &AppHandle, open: bool) {
    let _ = app.emit_to(LABEL, "portal-menu", MenuState { open, family: family() });
}

/// What the window over the game shows.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Page {
    /// The menu of a toy.
    Toy(Toy),
    /// The card about the friend in the game (src/friend.html), over any
    /// game.
    Friend,
}

impl Page {
    fn file(self) -> &'static str {
        match self {
            Page::Toy(toy) => toy.page(),
            Page::Friend => "friend.html",
        }
    }

    fn title(self) -> &'static str {
        match self {
            Page::Toy(toy) => toy.title(),
            Page::Friend => "Playing with a friend",
        }
    }
}

/// The page the window was last made with or turned to. The
/// window lives for one game, but the watch of the game before closes it up
/// to a look after the next game started (`watch`), and a window still up
/// then, made for another toy, is turned to this game's page rather than
/// shown as it is.
static BUILT_FOR: Mutex<Option<Page>> = Mutex::new(None);

/// The toy of the game running now, whose page the window shows. The
/// portal's for a game with none, where the menu never opens (`watch`).
fn running_toy(app: &AppHandle) -> Toy {
    app.state::<Session>()
        .playing()
        .and_then(|playing| toys::toy_of(playing.console, &playing.title_id, &playing.title))
        .unwrap_or(Toy::Skylanders)
}

/// Whether the menu is on the screen.
#[cfg(windows)]
pub fn showing(app: &AppHandle) -> bool {
    app.get_webview_window(LABEL)
        .and_then(|window| window.is_visible().ok())
        .unwrap_or(false)
}

/// The same on Linux, where a window is shown and hidden only once the main
/// thread gets to it (tao 0.35.3, platform_impl/linux/event_loop.rs): asked in
/// between, it told of the menu as it was before, and a game stayed deaf after
/// its menu had closed.
#[cfg(not(windows))]
pub fn showing(app: &AppHandle) -> bool {
    SHOWN.load(Ordering::Relaxed) && app.get_webview_window(LABEL).is_some()
}

#[cfg(not(windows))]
static SHOWN: AtomicBool = AtomicBool::new(false);

/// The menu is no window to switch to. gamescope takes one that says so for a
/// drop-down list and leaves the game in front (steamcompmgr.cpp,
/// `win_maybe_a_dropdown`, master, read 1 January 2027).
fn in_no_taskbar() -> bool {
    #[cfg(windows)]
    return true;
    #[cfg(not(windows))]
    !crate::linux::in_gamescope()
}

/// Puts the menu on the screen and in front.
fn put_up(app: &AppHandle, window: &WebviewWindow) -> Result<(), String> {
    window.show().map_err(|e| e.to_string())?;
    #[cfg(not(windows))]
    SHOWN.store(true, Ordering::Relaxed);
    crate::session::to_front(app, window);
    Ok(())
}

/// Whether what is on the screen is the card about a friend, which has no
/// toy to ready.
pub fn card_showing(app: &AppHandle) -> bool {
    // Asked first: off the main thread it waits for that thread, which takes
    // the same lock in `show_page`.
    showing(app) && *BUILT_FOR.lock().unwrap() == Some(Page::Friend)
}

/// Whether the running game has a menu of its own that works in it.
pub fn offered(app: &AppHandle) -> bool {
    app.state::<Session>().playing().is_some_and(|playing| {
        toys::toy_of(playing.console, &playing.title_id, &playing.title).is_some() && note(app).is_none()
    })
}

const CARD_FAILED: &str = "Couldn't open the card over the game.";

/// Opens the card about the friend over the running game, or turns the menu
/// that is up into it. Waits until it is up, so not on the main thread.
pub fn open_card(app: &AppHandle) -> Result<(), String> {
    if !crate::coop::is_seated(app) || app.state::<Session>().playing().is_none() {
        return Err("Start a game with a friend first.".to_string());
    }
    let (done, opened) = std::sync::mpsc::channel();
    let handle = app.clone();
    app.run_on_main_thread(move || {
        // From the button in Omoio's window, or chosen in the menu that is up,
        // as in `open_by_button`.
        if !showing(&handle) {
            *FAMILY.lock().unwrap() = BY_KEYBOARD.to_string();
        }
        let _ = done.send(open_page(&handle, Page::Friend, IN_OMOIO));
    })
    .map_err(|_| CARD_FAILED)?;
    opened.recv_timeout(Duration::from_secs(10)).map_err(|_| CARD_FAILED)?.map_err(|_| CARD_FAILED.to_string())
}

/// Closes whichever menu is up.
pub fn close_any(app: &AppHandle) {
    let handle = app.clone();
    let _ = app.run_on_main_thread(move || {
        if showing(&handle) {
            close(&handle);
        }
    });
}

/// Listens for the menu button in a game that has only now got a friend's
/// place. One with a menu of its own is listened to from its start.
pub fn listen_for_friend(app: &AppHandle, pid: u32) {
    let toy = app.state::<Session>().playing().is_some_and(|playing| {
        toys::toy_of(playing.console, &playing.title_id, &playing.title).is_some()
    });
    if !toy {
        watch(app.clone(), pid);
    }
}

/// Closes the card, and leaves any other menu up.
pub fn close_card(app: &AppHandle) {
    let handle = app.clone();
    let _ = app.run_on_main_thread(move || {
        if card_showing(&handle) {
            close(&handle);
        }
    });
}

/// Puts the menu over the whole screen Omoio is on now, which may have
/// changed, or changed size, since the menu was last up. In the screen's own
/// pixels: a place given in scaled ones is read by the scale of whichever
/// screen tao tries first, and with two scales that can be the wrong screen
/// (`WindowBuilder`'s position, platform_impl/windows/window.rs, `init`, tao
/// 0.35.3).
fn cover_screen(app: &AppHandle, menu: &WebviewWindow) -> Result<(), String> {
    let main = app.get_webview_window("main").ok_or("Omoio's window isn't there.")?;
    let monitor = main
        .current_monitor()
        .map_err(|e| e.to_string())?
        .ok_or("No screen found for the menu.")?;
    // Moved first: arriving on a screen of another scale changes its size.
    menu.set_position(*monitor.position()).map_err(|e| e.to_string())?;
    menu.set_size(*monitor.size()).map_err(|e| e.to_string())
}

/// Shows the menu over the whole screen Omoio is on, with the page of the
/// running game's toy: the portal's, the base's or the Toy Pad's. Made the
/// first time and kept, hidden, after that, so opening it again is instant.
/// The game stops hearing the pad while it is up.
fn open(app: &AppHandle, by: &str) -> Result<(), String> {
    open_page(app, Page::Toy(running_toy(app)), by)
}

/// What opened the menu, in Omoio's log, when it was a button of Omoio's own.
const IN_OMOIO: &str = "a button in Omoio";

/// Writes a line about a toy's menu in the running game's log, beside the
/// emulator's own, and in Omoio's, in the same words.
fn write_down(app: &AppHandle, line: &str) {
    app.state::<Session>().note(line);
    crate::omoio_log::line(line);
}

/// Says in both logs what opened a toy's menu, or why it didn't open. A
/// press that wasn't answered at all is `watch`'s to say.
fn open_page(app: &AppHandle, wanted: Page, by: &str) -> Result<(), String> {
    let opened = show_page(app, wanted);
    if let Page::Toy(toy) = wanted {
        let menu = crate::toy_menu::menu_name(toy);
        write_down(app, &how_it_opened(menu, by, &opened, note(app)));
    }
    opened
}

/// `note` is what the window shows in place of the menu, if it does.
fn how_it_opened(menu: &str, by: &str, opened: &Result<(), String>, note: Option<String>) -> String {
    match (opened, note) {
        (Err(why), _) => format!("The {menu} didn't open, by {by}: {why}"),
        (Ok(()), Some(note)) => format!("Shown in place of the {menu}, by {by}: {note}"),
        (Ok(()), None) => format!("The {menu} opened, by {by}"),
    }
}

/// Opens the window for a key or a pad's button, and says over the game when
/// it couldn't: nobody waits for those as Omoio's own buttons do, so nothing
/// happened at all. Why is in the logs (`open_page`) and not said here, as it
/// can be Windows' own words.
fn open_or_say(app: &AppHandle, wanted: Page, by: &str) {
    if open_page(app, wanted, by).is_err() {
        let said = match wanted {
            Page::Toy(toy) => format!("Couldn't open the {}.", crate::toy_menu::menu_name(toy)),
            Page::Friend => CARD_FAILED.to_string(),
        };
        let _ = app.emit("pad-not-found", said);
    }
}

fn show_page(app: &AppHandle, wanted: Page) -> Result<(), String> {
    // It lies above everything, the menu too.
    crate::place_line::hide(app);
    if let Some(window) = app.get_webview_window(LABEL) {
        // A second window can't be made under the same label while the
        // first is there (`Error::WindowLabelAlreadyExists`, tauri 2.11.5
        // src/error.rs line 38), so the one there goes to the new page, at
        // the address its own page has (`WebviewWindow::navigate` and `url`,
        // src/webview/webview_window.rs lines 2379 to 2386, read 4 November
        // 2026).
        let mut built = BUILT_FOR.lock().unwrap();
        if *built != Some(wanted) {
            let page = window
                .url()
                .map_err(|e| e.to_string())?
                .join(wanted.file())
                .map_err(|e| e.to_string())?;
            window.navigate(page).map_err(|e| e.to_string())?;
            let _ = window.set_title(wanted.title());
            *built = Some(wanted);
        }
        drop(built);
        let _ = window.set_content_protected(hidden_from_capture(app));
        cover_screen(app, &window)?;
        put_up(app, &window)?;
        tell(app, true);
        crate::session::quiet_game(app);
        return Ok(());
    }
    let window = WebviewWindowBuilder::new(app, LABEL, WebviewUrl::App(PathBuf::from(wanted.file())))
        .title(wanted.title())
        .decorations(false)
        .transparent(true)
        .shadow(false)
        .always_on_top(true)
        .skip_taskbar(in_no_taskbar())
        .resizable(false)
        .content_protected(hidden_from_capture(app))
        .focused(true)
        .visible(false)
        .build()
        .map_err(|e| e.to_string())?;
    cover_screen(app, &window)?;
    put_up(app, &window)?;
    *BUILT_FOR.lock().unwrap() = Some(wanted);
    crate::session::quiet_game(app);
    Ok(())
}

/// Whether the player keeps the menu out of streams and recordings. Windows
/// then leaves the window out of what any program captures of the screen
/// (WDA_EXCLUDEFROMCAPTURE, tao's `set_content_protection`), so a PC played
/// over a stream of its own screen shows no menu either.
pub(crate) fn hidden_from_capture(app: &AppHandle) -> bool {
    data_dir(app).is_ok_and(|dir| Settings::load(&dir.join("settings.json")).hide_menu_from_capture)
}

/// Hides the menu. The game underneath carries on, and hears the pad again:
/// an RPCS3 game hears it only while its window is in front. While Cemu's
/// figure maker is at work, the game is let hear only once it is done
/// (`take_front`, which every portal command calls at its end): letting it
/// hear closes a window of Cemu's that the maker's own window sits over,
/// which Cemu can't do then, and the game stayed deaf
/// (`backends::cemu::portal::making`). The figure is made and kept all the
/// same, and is on the portal when the menu opens again.
pub fn close(app: &AppHandle) {
    if let Some(window) = app.get_webview_window(LABEL) {
        if showing(app) && !card_showing(app) {
            write_down(app, "The menu over the game closed");
        }
        // The game takes the front while the menu still has it: hiding the
        // window in front lets Windows choose who gets the front next, and
        // in Big Picture Omoio may then be refused it
        // (session::give_game_front).
        app.state::<Session>().focus_game();
        let _ = window.hide();
        #[cfg(not(windows))]
        SHOWN.store(false, Ordering::Relaxed);
        tell(app, false);
        if !crate::backends::cemu::portal::making() {
            crate::session::quiet_game(app);
        }
        crate::session::give_game_front(app);
    }
}

/// Puts the menu back in front after the emulator's own windows took it for
/// a figure, so the game stays deaf to the pad until the menu closes, and
/// Omoio may hand the game the keyboard then. With the menu closed while
/// the figure went on, the game is let hear again instead: those windows
/// may have taken the keyboard from it after the menu handed it over, and
/// with Cemu's figure maker at work `close` left the game deaf until now.
pub fn take_front(app: &AppHandle) {
    if let Some(window) = app.get_webview_window(LABEL).filter(|_| showing(app)) {
        // An errand can take seconds, and a player who went to another
        // program meanwhile stays there.
        let ours = app.state::<Session>().pid().is_some_and(crate::session::front_is_ours);
        if ours {
            crate::session::to_front(app, &window);
        }
    } else {
        crate::session::quiet_game(app);
    }
}

/// What the menu shows instead of itself over a game whose toy's menu isn't
/// offered in it: the game page's own line (`toys::menu_note`, which is
/// `figures::menu_note` for a Skylanders game). Its key and its pad button
/// open it there too, and it closes as the menu does, but nothing is read
/// from the toy or put on it, and the emulator's own window for it isn't
/// opened (`session::quiet_game`). `None` where the menu works, and while
/// nothing runs.
pub fn note(app: &AppHandle) -> Option<String> {
    let playing = app.state::<Session>().playing()?;
    let backend = crate::backends::for_console(playing.console)?;
    if let Some(note) = crate::own_portal::note_in_this_game() {
        return Some(note.to_string());
    }
    if let Some(note) = toys::not_on_linux(playing.console, &playing.title_id, &playing.title) {
        return Some(note.to_string());
    }
    toys::menu_note(backend.features(), playing.console, &playing.title_id, &playing.title)
}

/// Opens the menu from the Portal button over the running game, for a
/// player whose pad Omoio can't read. Only in a game the menu works in, as
/// the button shows only there. The window is made on the main thread, as
/// the pad's press makes it, and this waits until it is up.
pub fn open_by_button(app: &AppHandle) -> Result<(), String> {
    let playing = app.state::<Session>().playing().ok_or("Start a game first.")?;
    if let Some(note) = crate::own_portal::note_in_this_game() {
        return Err(note.to_string());
    }
    if let Some(note) = toys::not_on_linux(playing.console, &playing.title_id, &playing.title) {
        return Err(note.to_string());
    }
    // "portal menu" for a Skylanders game, as it always said.
    let menu = crate::toy_menu::menu_name(running_toy(app));
    let works = crate::backends::for_console(playing.console).is_some_and(|backend| {
        toys::offers_menu(backend.features(), playing.console, &playing.title_id, &playing.title)
    });
    if !works {
        return Err(format!("The {menu} doesn't work in this game."));
    }
    let (done, opened) = std::sync::mpsc::channel();
    let handle = app.clone();
    app.run_on_main_thread(move || {
        // The card about a friend is turned into the menu, which it offers.
        let _ = done.send(if showing(&handle) && !card_showing(&handle) {
            Ok(())
        } else {
            // The button is clicked, or pressed with Enter or Space, in
            // Omoio's window (src/components/playingBar.ts): no pad opens it.
            // From the card it is chosen with whatever opened that.
            if !card_showing(&handle) {
                *FAMILY.lock().unwrap() = BY_KEYBOARD.to_string();
            }
            open(&handle, IN_OMOIO)
        });
    })
    .map_err(|_| format!("Couldn't open the {menu}."))?;
    opened
        .recv_timeout(Duration::from_secs(10))
        .map_err(|_| format!("Couldn't open the {menu}."))?
        .map_err(|_| format!("Couldn't open the {menu}."))
}

/// Says in Omoio's log and the game's own which figures the tabs show: a
/// player who meets only one game's asks where the others went.
pub fn note_own_figures(app: &AppHandle, on: bool) {
    let said = if on {
        "\"Only the game's own figures\" is on: the portal menu has the earlier games' figures under \"From earlier games\""
    } else {
        "\"Only the game's own figures\" is off: the portal menu has every game's figures in its tabs"
    };
    crate::omoio_log::line(said);
    app.state::<Session>().note(said);
}

/// The same for the special editions, for a player who asks where they are.
pub fn note_special_editions(app: &AppHandle, on: bool) {
    let said = if on {
        "\"Hide special editions\" is on: the portal menu leaves out every special edition the player hasn't saved"
    } else {
        "\"Hide special editions\" is off: the portal menu has the special editions"
    };
    crate::omoio_log::line(said);
    app.state::<Session>().note(said);
}

/// The pad button that opens the menu, as a place on the pad.
pub fn button(app: &AppHandle) -> String {
    data_dir(app)
        .map(|dir| Settings::load(&dir.join("settings.json")).portal_button)
        .unwrap_or_else(|_| "Guide".to_string())
}

/// Makes `place` the button that opens the menu.
pub fn set_button(app: &AppHandle, place: &str) -> Result<(), String> {
    if !crate::core::pad_layout::INPUTS.contains(&place) {
        return Err("That isn't a button Omoio knows.".to_string());
    }
    let file = data_dir(app)?.join("settings.json");
    Settings::edit(&file, |settings| settings.portal_button = place.to_string())
}

/// Whether a page of Omoio's hears the pads. The menu's own hears them only
/// while it is up, and the main window's only while it isn't, so one press
/// never works in both.
pub fn hears(page: &str, menu_up: bool) -> bool {
    match page {
        LABEL => menu_up,
        "main" => !menu_up,
        _ => true,
    }
}

/// Whether the menu's button does anything. It closes a menu that is up from
/// anywhere. It opens one only over the game: while the game waits behind Big
/// Picture there is none to put a figure in, and the presses would go to Big
/// Picture's own page, with Quit game on it, too.
fn answers(menu_up: bool, waiting: bool, in_front: bool) -> bool {
    menu_up || (!waiting && in_front)
}

/// How lately Omoio or the game must have been in front for the menu's button
/// to open the menu, and how long a press still down waits for that. Steam
/// and Windows' Game Bar use the same button, so another window can be in
/// front for a moment around the press. Short, so a press meant for a program
/// the player went to stays there.
const JUST_IN_FRONT: Duration = Duration::from_millis(300);

/// How long no window at all has had the front before that counts as the
/// game's, as `session::front_is_ours` has it: Windows gives the front to
/// nobody for a moment on the way to another program too.
const STILL_NOBODY: Duration = Duration::from_millis(50);

/// Whose window is in front.
#[derive(Clone, Copy, PartialEq)]
enum Front {
    /// Omoio's or the game's.
    Ours,
    Nobody,
    Other,
}

/// How long another program has the front before the menu makes room for it.
/// Game Bar and the like have it for a moment only.
const MAKE_ROOM: Duration = Duration::from_millis(500);

/// Whether the menu is behind another program the player went to, from look
/// to look. It covers the whole screen, and above everything it would cover
/// that program too.
#[derive(Default)]
struct Beneath {
    other_since: Option<Instant>,
    beneath: bool,
}

impl Beneath {
    /// Whether the menu is to go beneath the window in front now (true) or
    /// back above everything (false), when that changes.
    fn look(&mut self, now: Instant, front: Front) -> Option<bool> {
        self.other_since = (front == Front::Other).then(|| self.other_since.unwrap_or(now));
        let goes = match front {
            Front::Ours => false,
            Front::Nobody => self.beneath,
            Front::Other => self.beneath || self.other_since.is_some_and(|since| now.duration_since(since) >= MAKE_ROOM),
        };
        (std::mem::replace(&mut self.beneath, goes) != goes).then_some(goes)
    }
}

/// Puts the menu behind `front`, or back above everything. It stays open,
/// and the game stays deaf.
fn stack(app: &AppHandle, beneath: bool, front: isize) {
    let handle = app.clone();
    let _ = app.run_on_main_thread(move || {
        let Some(menu) = handle.get_webview_window(LABEL) else { return };
        let _ = menu.set_always_on_top(!beneath);
        if let (true, Ok(window)) = (beneath, menu.hwnd()) {
            crate::backends::rpcs3::overlay::put_behind(window.0 as isize, front);
        }
    });
}

/// The menu's button on the pads, from look to look.
#[derive(Default)]
struct PadButton {
    /// When the press now down was first seen.
    since: Option<Instant>,
    /// That press has been answered or left alone. One press counts once.
    settled: bool,
    /// When Omoio or the game was last seen in front.
    in_front_at: Option<Instant>,
    /// Since when no window has had the front.
    nobody_since: Option<Instant>,
    /// A press was left alone since the game last had the front. A player in
    /// another game presses the same button all evening, and one line in the
    /// log says it.
    said: bool,
}

#[derive(Debug, PartialEq)]
enum Press {
    Nothing,
    Answer,
    /// Heard, but the game didn't have the front. Said once until it does.
    LeftAlone,
}

impl PadButton {
    /// `menu_up` answers a press from anywhere, as `answers` has it. It waits
    /// for the main thread, so it is asked only when the answer matters.
    fn look(&mut self, now: Instant, down: bool, front: Front, menu_up: impl FnOnce() -> bool) -> Press {
        self.nobody_since = (front == Front::Nobody).then(|| self.nobody_since.unwrap_or(now));
        let still_nobody = self.nobody_since.is_some_and(|since| now.duration_since(since) >= STILL_NOBODY);
        if front == Front::Ours || still_nobody {
            self.in_front_at = Some(now);
            self.said = false;
        }
        if !down {
            let missed = self.since.take().is_some() && !self.settled;
            self.settled = false;
            return if missed { self.left_alone() } else { Press::Nothing };
        }
        let since = *self.since.get_or_insert(now);
        if self.settled {
            return Press::Nothing;
        }
        let lately = self.in_front_at.is_some_and(|at| now.duration_since(at) <= JUST_IN_FRONT);
        if lately || menu_up() {
            self.settled = true;
            return Press::Answer;
        }
        if now.duration_since(since) >= JUST_IN_FRONT {
            self.settled = true;
            return self.left_alone();
        }
        Press::Nothing
    }

    fn left_alone(&mut self) -> Press {
        if std::mem::replace(&mut self.said, true) {
            Press::Nothing
        } else {
            Press::LeftAlone
        }
    }
}

/// The menu's keys that did nothing, from look to look. Said once until the
/// game has the front again, as `PadButton` does: Tab is pressed all day in
/// other programs.
#[derive(Default)]
struct KeyAlone {
    said: bool,
}

impl KeyAlone {
    /// Whether to say so in the log. `heard` is that one went down.
    fn look(&mut self, heard: bool, answered: bool, game_in_front: bool) -> bool {
        self.said &= !game_in_front;
        heard && !answered && !std::mem::replace(&mut self.said, true)
    }
}

/// Why a menu key did nothing, unless it was for the window in front, which
/// `note_left_alone` tells of. `waits` is that the game waits behind Big
/// Picture, `window` that it has one.
fn key_unanswered(waits: bool, window: bool, front: Front) -> Option<&'static str> {
    if waits {
        Some("the game waits behind Big Picture")
    } else if !window {
        Some("the game has no window yet")
    } else {
        (front == Front::Ours).then_some("another window of Omoio's or the emulator's was in front")
    }
}

/// The programs known to use the same button, or to hold Game Bar's window.
/// Any other in front is the player's own business and isn't named in the
/// log.
const USES_THE_BUTTON: [&str; 6] = [
    "steam.exe",
    "steamwebhelper.exe",
    "gameoverlayui.exe",
    "gameoverlayui64.exe",
    "GameBar.exe",
    "ApplicationFrameHost.exe",
];

/// Says in Omoio's log that the menu's button was heard and why it did
/// nothing, as "only works sometimes" was all a player could tell (dodatra,
/// Discord, 22 December 2026). Off this thread, as looking through every
/// process takes a moment. `front` is the window in front, 0 for none, and
/// `pressed` what was pressed.
fn note_left_alone(front: isize, pressed: &'static str) {
    let owner = crate::backends::rpcs3::overlay::process_of(front);
    std::thread::spawn(move || {
        let running = crate::pads::processes();
        let named = running.iter().find(|(pid, _)| *pid == owner).and_then(|(_, name)| {
            USES_THE_BUTTON.iter().find(|known| name.eq_ignore_ascii_case(known))
        });
        let who = if front == 0 { "no window" } else { named.copied().unwrap_or("another program") };
        let steam = if crate::pads::has_steam(&running) { "open" } else { "not open" };
        crate::omoio_log::line(&format!(
            "portal: {pressed} was pressed but {who} was in front; Steam is {steam}"
        ));
    });
}

/// While a game played with a toy runs, a Skylanders game or another, the
/// chosen button on any pad opens or closes its menu, and so does the menu
/// key while Omoio or the game is in front. In one the menu isn't offered
/// in, the same window shows only why (`note`). Read fifty times a second,
/// as a quick press can last less than a tenth of one, and the choice is read
/// again every two seconds so one made while playing counts. It ends with the
/// game and takes the menu with it. In a game played with a friend the same button
/// is theirs too (`coop::button`), so there it is listened for whatever the
/// game is.
pub fn watch(app: AppHandle, pid: u32) {
    use crate::backends::rpcs3::overlay;
    std::thread::spawn(move || {
        let mut pad_button = PadButton::default();
        let mut key_alone = KeyAlone::default();
        let mut beneath = Beneath::default();
        let mut wanted = button(&app);
        let mut ticks = 0u32;
        // What the log was last told, so it isn't told the same fifty times
        // a second.
        let mut told = String::new();
        let mut told_waiting = false;
        // Windows keeps its note of a press until asked, so one from before
        // the game started is cleared rather than taken for a press now.
        let mut keys = MenuKeys::default();
        keys.look();
        loop {
            std::thread::sleep(Duration::from_millis(20));
            ticks = ticks.wrapping_add(1);
            if ticks % 100 == 0 {
                wanted = button(&app);
            }
            let (key, second) = keys.look();
            let session = app.state::<Session>();
            if session.pid() != Some(pid) {
                let handle = app.clone();
                let _ = app.run_on_main_thread(move || {
                    if let Some(window) = handle.get_webview_window(LABEL) {
                        let _ = window.close();
                    }
                });
                return;
            }
            let Some(playing) = session.playing() else {
                continue;
            };
            // Every Skylanders game, as `figures::is_skylanders` says, and a
            // game played with another toy.
            let toy = toys::toy_of(playing.console, &playing.title_id, &playing.title).is_some();
            if !toy && !crate::coop::is_seated(&app) {
                // A Skylanders game Omoio doesn't know as one ends here too.
                crate::omoio_log::line(&format!("No menu in this game: {:?} {}", playing.console, playing.title_id));
                return;
            }
            // A player who presses another button than this one sees no menu.
            if toy && told != wanted {
                let menu = crate::toy_menu::menu_name(running_toy(&app));
                crate::omoio_log::line(&format!("The {menu}'s button on a controller is {wanted}"));
                if told.is_empty() && running_toy(&app) == Toy::Skylanders {
                    if let Ok(dir) = data_dir(&app) {
                        let settings = Settings::load(&dir.join("settings.json"));
                        note_own_figures(&app, settings.own_figures_only);
                        note_special_editions(&app, settings.hide_special_editions);
                    }
                }
                told.clone_from(&wanted);
            }
            // Asked for from the game's page before the game was up. It opens
            // where the button would open it, so a player who went to another
            // program or to Big Picture meanwhile meets it once they are back
            // in the game.
            let may_open = || answers(false, session.is_hidden(), crate::session::front_is_ours(pid));
            if toy && session.window().is_some() && crate::runs::asked_for(&playing.title_id) && !showing(&app) && may_open() {
                // A look after the window comes, so it has the front first.
                std::thread::sleep(Duration::from_secs(1));
                if !may_open() {
                    continue;
                }
                crate::runs::opened_for();
                *FAMILY.lock().unwrap() =
                    crate::pads::connected().into_iter().next().map_or_else(|| BY_KEYBOARD.to_string(), |pad| pad.family);
                let handle = app.clone();
                let _ = app.run_on_main_thread(move || {
                    open_or_say(&handle, Page::Toy(running_toy(&handle)), "the game's page");
                });
                continue;
            }
            let pressing = crate::pads::connected_lately()
                .into_iter()
                .find(|pad| crate::pads::held(&pad.device).is_some_and(|held| held.iter().any(|h| *h == wanted)));
            // A pad is read wherever the player is, so it opens the menu only
            // over Omoio or the game, never over a program the player went
            // to. It closes the menu from anywhere.
            let window = overlay::front();
            let front = match overlay::process_of(window) {
                _ if window == 0 => Front::Nobody,
                owner if owner == pid || owner == std::process::id() => Front::Ours,
                _ => Front::Other,
            };
            // One the menu isn't in the way of leaves it where it is.
            let in_the_way = front != Front::Other || overlay::can_be_covered(window, session.window());
            if let Some(goes) = beneath.look(Instant::now(), if in_the_way { front } else { Front::Nobody }) {
                stack(&app, goes, window);
            }
            let press = pad_button.look(Instant::now(), pressing.is_some(), front, || showing(&app));
            if press == Press::LeftAlone {
                note_left_alone(window, "the menu button");
            }
            let by_pad = press == Press::Answer && answers(showing(&app), session.is_hidden(), true);
            let by_key = ((key && omoio_or_game_in_front(session.window()))
                || (second && game_or_menu_in_front(&app, session.window())))
                && answers(showing(&app), session.is_hidden(), true);
            let game = session.window();
            if key_alone.look(key || second, by_key, game == Some(window)) {
                let name = if key { "Insert" } else { "Tab" };
                match key_unanswered(session.is_hidden(), game.is_some(), front) {
                    Some(why) => crate::omoio_log::line(&format!("{name} opened nothing: {why}")),
                    None => note_left_alone(window, name),
                }
            }
            // Said once until the game is shown again.
            let waiting = press == Press::Answer && !by_pad;
            if waiting && !told_waiting {
                crate::omoio_log::line(&format!("{wanted} on a controller opened nothing: the game waits behind Big Picture"));
            }
            told_waiting = session.is_hidden() && (told_waiting || waiting);
            // A menu that is up closes. Otherwise a friend in the game comes
            // first, and taking the controller back waits for no window.
            let opens = if !(by_pad || by_key) {
                None
            } else if showing(&app) {
                Some(None)
            } else {
                match crate::coop::button(&app) {
                    crate::coop::Pressed::Card => Some(Some(Page::Friend)),
                    crate::coop::Pressed::OwnMenu if toy => Some(Some(Page::Toy(running_toy(&app)))),
                    crate::coop::Pressed::OwnMenu | crate::coop::Pressed::Taken => None,
                }
            };
            if let Some(page) = opens {
                let by = if by_pad { format!("{wanted} on a controller") } else { "the keyboard".to_string() };
                *FAMILY.lock().unwrap() = match pressing.filter(|_| by_pad) {
                    Some(pad) => pad.family,
                    None => BY_KEYBOARD.to_string(),
                };
                let handle = app.clone();
                // Windows are made and shown on the main thread.
                let _ = app.run_on_main_thread(move || {
                    match page {
                        // Closed or opened meanwhile by something else.
                        _ if showing(&handle) => close(&handle),
                        Some(page) => open_or_say(&handle, page, &by),
                        None => {}
                    }
                });
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::Front::{Nobody, Other, Ours};
    use super::*;

    /// As Dolphin has a figure on the portal: nobody else opens its file.
    #[cfg(windows)]
    #[test]
    fn a_figure_held_by_the_game_is_read_from_its_newest_copy() {
        use std::os::windows::fs::OpenOptionsExt;
        let root = std::env::temp_dir().join(format!("omoio-held-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        let figure = root.join("Spyro.sky");
        for level in [1u8, 2] {
            std::fs::write(&figure, [level; figure_data::SIZE]).unwrap();
            back_up_into(&figure, &root.join("Backups"), u64::from(level)).unwrap();
        }
        std::fs::write(&figure, [3u8; figure_data::SIZE]).unwrap();
        assert_eq!(as_it_was(&figure).unwrap()[0], 3);
        let held = std::fs::OpenOptions::new().read(true).share_mode(0).open(&figure).unwrap();
        assert_eq!(as_it_was(&figure).unwrap()[0], 2);
        drop(held);
        // So one the player brought keeps its picture while it is on.
        std::fs::write(&figure, made_figure(16, 0)).unwrap();
        back_up_into(&figure, &root.join("Backups"), 3).unwrap();
        let held = std::fs::OpenOptions::new().read(true).share_mode(0).open(&figure).unwrap();
        assert_eq!(brought(&figure), Some([16, 0]));
        drop(held);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[cfg(windows)]
    #[test]
    fn a_trap_on_dolphins_portal_shows_what_it_held_when_it_went_on() {
        use std::os::windows::fs::OpenOptionsExt;
        let folder = scratch("held-trap");
        let file = folder.join("Aqua Axe.sky");
        std::fs::write(&file, figure_data::tests::trap(211, 0x300B, 9, false, false)).unwrap();
        let on = || std::fs::OpenOptions::new().read(true).share_mode(0).open(&file).unwrap();
        let villain = || held(&file, Some(211)).0.map(|holds| holds.villain);
        let before = villain();
        assert!(before.is_some());
        let dolphin = on();
        assert_eq!(villain(), None, "a trap made new has no copy yet");
        drop(dolphin);
        back_up_into(&file, &folder.join("Backups"), 1).unwrap();
        let dolphin = on();
        assert_eq!(villain(), before);
        drop(dolphin);

        // Deleted, its copies stay, and a new trap gets its name.
        std::fs::write(&file, figure_data::tests::trap(211, 0x300B, 0, false, false)).unwrap();
        made_new(&file);
        let dolphin = on();
        assert_eq!(villain(), None, "the deleted trap's villain isn't in the new one");
        assert!(!held(&file, Some(211)).1, "a villain may have gone in since");
        drop(dolphin);
        assert!(held(&file, Some(211)).1, "empty now that it reads");
        std::fs::write(&file, figure_data::tests::trap(211, 0x300B, 9, false, false)).unwrap();
        back_up_into(&file, &folder.join("Backups"), 2).unwrap();
        let dolphin = on();
        assert_eq!(villain(), before, "put on again, it has a copy of its own");
        drop(dolphin);
        let _ = std::fs::remove_dir_all(&folder);
    }

    #[test]
    fn a_villain_in_two_traps_is_shown_in_each_and_a_variant_by_its_name() {
        let trap = |file: &str, villain, variant| Trap {
            figure: Figure {
                holds: Some(Trapped { villain, variant, evolved: false }),
                ..described(Path::new(file), Some([211, 0x3002]))
            },
            of_run: false,
        };
        let traps = [trap("One.sky", 1016, false), trap("Two.sky", 1016, true), trap("Three.sky", 1009, false)];
        let brawl = states(VILLAINS[15], true, &traps);
        let shown: Vec<_> = brawl.iter().map(|s| (s.villain.name, s.trap.as_ref().unwrap().name.as_str())).collect();
        assert_eq!(shown, [("Brawl and Chain", "One"), ("Outlaw Brawl and Chain", "Two")]);

        // The game moved one from the first trap to the last, whose file it
        // wrote later. A variant is another, and an unknown time tells nothing.
        let traps = [trap("Left.sky", 1016, false), trap("Two.sky", 1016, true), trap("Now.sky", 1016, false), trap("Gone.sky", 1016, false)];
        let mut moved = states(VILLAINS[15], true, &traps);
        mark_older(&mut moved, |path| {
            let at = [("Left.sky", 5), ("Two.sky", 1), ("Now.sky", 9)].into_iter().find(|(name, _)| *name == path)?.1;
            Some(std::time::UNIX_EPOCH + std::time::Duration::from_secs(at))
        });
        let shown: Vec<_> = moved.iter().map(|s| s.trap.as_ref().unwrap()).map(|t| (t.name.as_str(), t.older)).collect();
        assert_eq!(shown, [("Two", false), ("Now", false), ("Gone", false), ("Left", true)]);

        let loose = states(VILLAINS[0], true, &traps);
        assert_eq!((loose.len(), loose[0].trap.is_none(), loose[0].caught), (1, true, true));
    }

    #[test]
    fn a_villain_in_a_game_modes_trap_is_caught() {
        let folder = scratch("run-trap");
        let file = folder.join("211 300b Aqua Axe.sky");
        std::fs::write(&file, figure_data::tests::trap(211, 0x300B, 9, false, false)).unwrap();
        let traps = [trap_of_run(&file)];
        assert_eq!(held_in(&traps), BTreeSet::from([1009]));
        let gulper = states(VILLAINS[8], true, &traps);
        let held = gulper[0].trap.as_ref().unwrap();
        assert_eq!((gulper[0].villain.name, held.name.as_str(), held.of_run), ("The Gulper", "Aqua Axe", true));
        assert_eq!((held.id, held.variant), (211, 0x300B));
        // One that doesn't read is still known by its name, and never as empty.
        std::fs::write(&file, b"broken").unwrap();
        let broken = trap_of_run(&file).figure;
        assert_eq!((broken.id, broken.variant, broken.empty), (Some(211), Some(0x300B), false));
        assert_eq!(numbered(Path::new("462.sky")), None);
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn the_log_tells_the_menu_from_the_note_in_its_place() {
        let says = |opened: Result<(), String>, note: Option<&str>| {
            how_it_opened("portal menu", "Guide on a controller", &opened, note.map(str::to_string))
        };
        assert_eq!(says(Ok(()), None), "The portal menu opened, by Guide on a controller");
        assert_eq!(says(Ok(()), Some("Not here.")), "Shown in place of the portal menu, by Guide on a controller: Not here.");
        assert_eq!(says(Err("no".into()), Some("Not here.")), "The portal menu didn't open, by Guide on a controller: no");
    }

    #[test]
    fn the_menu_never_opens_over_big_picture_or_shares_its_presses() {
        assert!(answers(false, false, true), "over the game");
        assert!(!answers(false, false, false), "not over another program");
        assert!(!answers(false, true, true), "not while the game waits behind Big Picture");
        assert!(answers(true, true, false), "one that is up always closes");
        for up in [true, false] {
            assert_ne!(hears(LABEL, up), hears("main", up));
        }
        assert!(hears(LABEL, true));
    }

    /// The presses a run of looks makes, each `(ms, down, in front)`.
    fn presses(looks: &[(u64, bool, Front)]) -> Vec<Press> {
        let start = Instant::now();
        let mut button = PadButton::default();
        looks
            .iter()
            .map(|&(ms, down, front)| button.look(start + Duration::from_millis(ms), down, front, || false))
            .filter(|press| *press != Press::Nothing)
            .collect()
    }

    #[test]
    fn a_press_counts_though_another_window_took_the_front_with_it() {
        // The front lost just before the press is seen.
        assert_eq!(presses(&[(0, false, Ours), (20, false, Other), (50, true, Other), (70, false, Other)]), [Press::Answer]);
        // Back in front while it is held.
        assert_eq!(presses(&[(0, true, Other), (100, true, Other), (200, true, Ours)]), [Press::Answer]);
    }

    #[test]
    fn a_press_counts_while_no_window_has_the_front() {
        assert_eq!(presses(&[(0, false, Ours), (20, false, Nobody), (2_000, true, Nobody), (2_020, false, Nobody)]), [Press::Answer]);
        // Nobody for a moment on the way from one other program to the next.
        assert_eq!(presses(&[(0, false, Other), (20, true, Nobody), (40, false, Other)]), [Press::LeftAlone]);
    }

    #[test]
    fn a_press_in_another_program_is_left_alone_and_said_once() {
        let held = [(0, false, Ours), (2_000, true, Other), (2_200, true, Other), (2_400, true, Other), (2_500, true, Ours)];
        assert_eq!(presses(&held), [Press::LeftAlone]);
        let mut away = vec![(0, false, Ours), (2_000, true, Other), (2_050, false, Other)];
        assert_eq!(presses(&away), [Press::LeftAlone]);
        // Playing something else with the same button.
        away.extend([(3_000, true, Other), (3_050, false, Other), (4_000, true, Other), (4_400, true, Other), (4_420, false, Other)]);
        assert_eq!(presses(&away), [Press::LeftAlone]);
        // Back in the game and away again.
        away.extend([(5_000, false, Ours), (7_000, true, Other), (7_050, false, Other)]);
        assert_eq!(presses(&away), [Press::LeftAlone, Press::LeftAlone]);
    }

    #[test]
    fn a_menu_key_left_alone_is_said_once_until_the_game_is_back_in_front() {
        let mut key = KeyAlone::default();
        assert!(!key.look(false, false, true));
        assert!(!key.look(true, true, true), "it opened the menu");
        assert!(key.look(true, false, false));
        assert!(!key.look(true, false, false), "typing in another program");
        assert!(!key.look(false, false, true));
        assert!(key.look(true, false, false));
    }

    #[test]
    fn the_log_says_why_a_menu_key_did_nothing() {
        assert_eq!(key_unanswered(true, true, Ours), Some("the game waits behind Big Picture"));
        assert_eq!(key_unanswered(false, false, Other), Some("the game has no window yet"));
        assert!(key_unanswered(false, true, Ours).is_some());
        assert_eq!(key_unanswered(false, true, Other), None, "the window in front says it");
    }

    #[test]
    fn one_held_press_answers_once_and_the_next_answers_again() {
        let looks = [(0, true, Ours), (20, true, Ours), (900, true, Ours), (920, false, Ours), (940, true, Ours)];
        assert_eq!(presses(&looks), [Press::Answer, Press::Answer]);
    }

    #[test]
    fn a_menu_that_is_up_hears_its_button_from_anywhere() {
        assert_eq!(PadButton::default().look(Instant::now(), true, Other, || true), Press::Answer);
    }

    #[test]
    fn the_menu_is_asked_about_only_for_a_press_not_answered_yet() {
        let mut button = PadButton::default();
        let now = Instant::now();
        let unasked = || -> bool { panic!("waits for the main thread") };
        assert_eq!(button.look(now, false, Other, unasked), Press::Nothing);
        assert_eq!(button.look(now, true, Ours, unasked), Press::Answer);
        assert_eq!(button.look(now, true, Other, unasked), Press::Nothing);
    }

    #[test]
    fn a_dolphin_list_kept_before_every_answer_counted_is_read_again() {
        let kept = |text: &str| serde_json::from_str::<Kept>(text).unwrap();
        let old = kept(r#"{"version":"2609a","whole":true,"characters":[]}"#);
        assert!(!old.whole(false), "Dolphin's, from 0.3.6");
        assert!(old.whole(true), "a maker that lists its figures at once");
        let new = kept(r#"{"version":"2609a","whole":true,"all_answered":true,"characters":[]}"#);
        assert!(new.whole(false));
        let gaps = kept(r#"{"version":"2609a","whole":false,"all_answered":false,"characters":[]}"#);
        assert!(!gaps.whole(false) && !gaps.whole(true));
    }

    #[test]
    fn the_menu_key_counts_once_for_each_press() {
        // Seen down at a look: a press.
        assert!(key_went_down(false, true, true));
        assert!(key_went_down(false, true, false), "Windows' note was taken by another program");
        // Down and up between two looks: only the note says so.
        assert!(key_went_down(false, false, true));
        // Held: not again, whatever the note says.
        assert!(!key_went_down(true, true, true));
        assert!(!key_went_down(true, true, false));
        // Let go: nothing, even with a note still there.
        assert!(!key_went_down(true, false, true));
        assert!(!key_went_down(false, false, false));
    }

    #[test]
    fn the_log_tells_a_whole_figure_list_from_one_cut_short() {
        let read = |whole| Ok(Listed { items: vec![Character { name: "Wash Buckler".into(), id: 1015, variant: 0 }], whole });
        assert_eq!(how_it_read("characters-ps3.json", &read(true)), "portal: read 1 figures for characters-ps3.json, the whole list");
        assert!(how_it_read("characters-ps3.json", &read(false)).contains("1 figures for characters-ps3.json, not the whole"));
        assert!(how_it_read("characters-ps3.json", &Err("No answer.".into())).ends_with(": No answer."));
    }

    #[test]
    fn dolphins_whole_list_counts_only_where_no_other_is() {
        let data = std::env::temp_dir().join(format!("omoio-whole-list-{}", std::process::id()));
        std::fs::create_dir_all(&data).unwrap();
        let list = |file: &str, name: &str| {
            let text = format!(r#"{{"version":"1","characters":[{{"name":"{name}","id":212,"variant":12302}}]}}"#);
            std::fs::write(data.join(file), text).unwrap();
        };
        let names = || -> Vec<String> { from_the_others(&data, "").unwrap().into_iter().map(|c| c.name).collect() };
        list(figures::WII_WHOLE_LIST, "Air Hourglass");
        assert_eq!(names(), ["Air Hourglass"]);
        list("characters-wiiu.json", "Tempest Timer");
        assert_eq!(names(), ["Tempest Timer"]);
        let _ = std::fs::remove_dir_all(&data);
    }

    #[test]
    fn the_menu_makes_room_for_another_program_and_comes_back() {
        let start = Instant::now();
        let mut beneath = Beneath::default();
        let mut look = |ms: u64, front| beneath.look(start + Duration::from_millis(ms), front);
        assert_eq!(look(0, Ours), None);
        // Game Bar for a moment.
        assert_eq!(look(100, Other), None);
        assert_eq!(look(400, Other), None);
        assert_eq!(look(450, Ours), None);
        // A browser.
        assert_eq!(look(1_000, Other), None);
        assert_eq!(look(1_480, Other), None);
        assert_eq!(look(1_500, Other), Some(true));
        assert_eq!(look(1_520, Other), None, "once");
        // On the way back, and back.
        assert_eq!(look(5_000, Nobody), None);
        assert_eq!(look(5_020, Ours), Some(false));
        assert_eq!(look(5_040, Ours), None);
        // A browser from the Start menu, which counts as nobody.
        assert_eq!(look(6_000, Nobody), None);
        assert_eq!(look(8_000, Nobody), None);
        assert_eq!(look(8_020, Other), None);
        assert_eq!(look(8_520, Other), Some(true));
    }

    /// Windows notes a key held down as pressed again and again.
    #[test]
    fn f11_held_changes_the_picture_once() {
        let mut was = false;
        let looks = [(true, true), (true, true), (true, true), (false, true), (false, false), (false, true)];
        let pressed = looks.map(|(down, tapped)| key_went_down(std::mem::replace(&mut was, down), down, tapped));
        assert_eq!(pressed, [true, false, false, false, false, true], "and a new tap counts again");
    }

    #[test]
    fn figure_files_are_told_by_the_emulators_own_extensions() {
        assert!(is_figure(Path::new("Whirlwind.sky")));
        assert!(is_figure(Path::new("Spyro.BIN")));
        assert!(is_figure(Path::new("x.dump")));
        assert!(!is_figure(Path::new("notes.txt")));
        assert!(!is_figure(Path::new("no extension")));
        // A loan copied in among them is in no list.
        let file = std::env::temp_dir().join(format!("omoio-loan-copied-{}.sky", std::process::id()));
        std::fs::write(&file, [0u8; 16]).unwrap();
        assert!(is_figure(&file));
        std::fs::write(&file, b"\0\0\0\0\0\0\0\0OmoioLn1").unwrap();
        assert!(!is_figure(&file));
        std::fs::remove_file(&file).unwrap();
    }

    /// A figure as an emulator's figure maker makes it, with its number and
    /// checksum, as figure_data's own tests make one.
    fn made_figure(id: u16, variant: u16) -> Vec<u8> {
        let mut figure = vec![0u8; figure_data::SIZE];
        figure[..4].copy_from_slice(&[0x12, 0x34, 0x56, 0x78]);
        figure[0x10..0x12].copy_from_slice(&id.to_le_bytes());
        figure[0x1C..0x1E].copy_from_slice(&variant.to_le_bytes());
        let crc = figure_data::crc16(&figure[..0x1E]);
        figure[0x1E..0x20].copy_from_slice(&crc.to_le_bytes());
        figure
    }

    #[cfg(windows)]
    #[test]
    fn a_file_put_under_a_made_figures_name_is_what_it_says_it_is() {
        use std::os::windows::fs::OpenOptionsExt;
        let root = scratch("made-as");
        let figure = root.join("Spyro.sky");
        let made = Numbers::from([("Spyro.sky".to_string(), [16, 0x0000])]);
        std::fs::write(&figure, made_figure(16, 0x0000)).unwrap();
        assert_eq!(made_as(&made, &figure), Some([16, 0x0000]));
        // While Dolphin has it on the portal.
        let held = std::fs::OpenOptions::new().read(true).share_mode(0).open(&figure).unwrap();
        assert_eq!(made_as(&made, &figure), Some([16, 0x0000]));
        drop(held);
        // Another variant and another character under the name.
        for (id, variant) in [(16, 0x1801), (18, 0x0000)] {
            std::fs::write(&figure, made_figure(id, variant)).unwrap();
            assert_eq!(made_as(&made, &figure), None);
            assert_eq!(brought(&figure), Some([id, variant]));
        }
        // One whose number doesn't check out says nothing.
        std::fs::write(&figure, [7u8; figure_data::SIZE]).unwrap();
        assert_eq!(made_as(&made, &figure), Some([16, 0x0000]));
        assert_eq!(made_as(&made, &root.join("Eruptor.sky")), None);
        // A trap put back from the copy taken before its variant was put right.
        let made = Numbers::from([("Tech Totem.sky".to_string(), [214, 0x3001])]);
        let trap = root.join("Tech Totem.sky");
        std::fs::write(&trap, made_figure(214, 0x3000)).unwrap();
        assert_eq!(made_as(&made, &trap), Some([214, 0x3001]));
        std::fs::write(&trap, made_figure(214, 0x3002)).unwrap();
        assert_eq!(made_as(&made, &trap), None);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_figure_the_user_brought_is_told_by_its_plain_first_blocks() {
        assert_eq!(figure_in(&made_figure(680, 0x5208)), Some([680, 0x5208]));
        // One whose design Omoio has no name for is still a crystal.
        assert_eq!(figure_in(&made_figure(682, 0x5212)), Some([682, 0x5212]));
        assert_eq!(figure_in(&made_figure(217, 0x3003)), Some([217, 0x3003])); // a trap
        assert_eq!(figure_in(&made_figure(601, 0x5000)), Some([601, 0x5000])); // King Pen
        assert_eq!(figure_in(&made_figure(16, 0x0000)), Some([16, 0x0000])); // Spyro
        // A number no Skylander has.
        assert_eq!(figure_in(&made_figure(9999, 0x0000)), None);
        // A file whose number doesn't check out, or isn't a figure's size.
        let mut broken = made_figure(680, 0x5208);
        broken[0x1E] ^= 0xFF;
        assert_eq!(figure_in(&broken), None);
        assert_eq!(figure_in(&made_figure(680, 0x5208)[..512]), None);
        assert_eq!(figure_in(&[made_figure(680, 0x5208), vec![0]].concat()), None);
    }

    /// A folder of its own for one test, emptied first.
    fn scratch(name: &str) -> PathBuf {
        let root = std::env::temp_dir().join(format!("omoio-figure-backups-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        root
    }

    #[test]
    fn a_location_piece_made_with_0x0000_is_put_right_and_kept_beside() {
        let root = scratch("variant-fix");
        let forge = root.join("Fiery Forge.sky");
        std::fs::write(&forge, made_figure(3302, 0x0000)).unwrap();
        assert!(correct_file(&forge, 3302, 0x0000, 0x2206).unwrap());
        assert_eq!(std::fs::read(&forge).unwrap(), made_figure(3302, 0x2206));
        let kept = root.join(BEFORE_FIX).join("Fiery Forge.sky");
        assert_eq!(std::fs::read(&kept).unwrap(), made_figure(3302, 0x0000));
        assert!(!correct_file(&forge, 3302, 0x0000, 0x2206).unwrap(), "already right");
        assert_eq!(std::fs::read(&kept).unwrap(), made_figure(3302, 0x0000), "the first copy stays");
        // Another figure made later under the same name keeps its own copy.
        std::fs::write(&forge, made_figure(3303, 0x0000)).unwrap();
        assert!(correct_file(&forge, 3303, 0x0000, 0x2206).unwrap());
        assert_eq!(std::fs::read(&kept).unwrap(), made_figure(3302, 0x0000));
        let second = root.join(BEFORE_FIX).join("Fiery Forge (2).sky");
        assert_eq!(std::fs::read(&second).unwrap(), made_figure(3303, 0x0000));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_piece_a_game_wrote_to_is_not_put_right() {
        let root = scratch("variant-played");
        let hammer = root.join("Battle Hammer.sky");
        let mut figure = made_figure(3200, 0x0000);
        figure[0x80] = 0x2A;
        std::fs::write(&hammer, &figure).unwrap();
        assert!(!correct_file(&hammer, 3200, 0x0000, 0x2000).unwrap());
        assert_eq!(std::fs::read(&hammer).unwrap(), figure);
        assert!(!root.join(BEFORE_FIX).exists());
        let _ = std::fs::remove_dir_all(&root);
    }

    /// King Pen as the game might have left him, `mark` standing in for
    /// what it wrote.
    fn played(mark: u8) -> Vec<u8> {
        let mut figure = made_figure(601, 0x5000);
        figure[0x80] = mark;
        figure
    }

    #[test]
    fn a_figure_is_copied_as_it_is_before_it_goes_on() {
        let root = scratch("copied");
        let figure = root.join("King Pen.sky");
        let backups = root.join("Backups");
        std::fs::write(&figure, played(1)).unwrap();
        let copy = back_up_into(&figure, &backups, 1_000).unwrap().unwrap();
        assert_eq!(copy, backups.join("King Pen.sky").join("1000.sky"));
        assert_eq!(std::fs::read(&copy).unwrap(), played(1));
        assert_eq!(std::fs::read(&figure).unwrap(), played(1), "the figure itself is left as it was");
        // On again, unchanged: nothing new.
        assert_eq!(back_up_into(&figure, &backups, 2_000).unwrap(), None);
        // Changed by the game since: a new copy beside the old one.
        std::fs::write(&figure, played(2)).unwrap();
        let newer = back_up_into(&figure, &backups, 3_000).unwrap().unwrap();
        assert_eq!(std::fs::read(&newer).unwrap(), played(2));
        assert_eq!(copies_in(&backups.join("King Pen.sky")), [copy, newer]);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_figure_is_deleted_only_with_a_copy_of_it_as_it_is_now() {
        let root = scratch("deleted");
        let (figure, backups) = (root.join("King Pen.sky"), root.join("Backups"));
        std::fs::write(&figure, played(1)).unwrap();
        back_up_into(&figure, &backups, 1_000).unwrap();
        std::fs::write(&figure, played(2)).unwrap();
        // On the portal, and with nowhere for the copy to go: it stays.
        let never = |_: &Path| -> Result<(), String> { panic!("not without a copy") };
        let on = std::fs::OpenOptions::new().read(true).write(true).open(&figure).unwrap();
        let tag = ("tag", "the Toy Pad");
        assert_eq!(delete_in(&figure, &backups, tag, never).unwrap_err(), "Take it off the Toy Pad first, then delete it.");
        drop(on);
        assert!(delete_in(&figure, &figure, tag, never).unwrap_err().contains("a copy of that tag"));
        // Windows, with the Recycle Bin switched off.
        let for_good = |file: &Path| std::fs::remove_file(file).map_err(|e| e.to_string());
        delete_in(&figure, &backups, tag, for_good).unwrap();
        assert!(!figure.exists());
        let newest = copies_in(&backups.join("King Pen.sky")).pop().unwrap();
        assert_eq!(std::fs::read(newest).unwrap(), played(2));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn copies_taken_in_the_same_second_each_keep_their_own() {
        let root = scratch("second");
        let figure = root.join("King Pen.sky");
        let backups = root.join("Backups");
        std::fs::write(&figure, played(1)).unwrap();
        back_up_into(&figure, &backups, 500).unwrap();
        std::fs::write(&figure, played(2)).unwrap();
        let second = back_up_into(&figure, &backups, 500).unwrap().unwrap();
        assert_eq!(second, backups.join("King Pen.sky").join("501.sky"));
        assert_eq!(std::fs::read(backups.join("King Pen.sky").join("500.sky")).unwrap(), played(1));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn only_the_newest_copies_are_kept() {
        let root = scratch("newest");
        let figure = root.join("King Pen.sky");
        let backups = root.join("Backups");
        let made = BACKUPS_KEPT as u64 + 3;
        // From 90, so the names go from two digits to three and are told
        // apart by number rather than as text.
        for n in 0..made {
            std::fs::write(&figure, played(n as u8)).unwrap();
            back_up_into(&figure, &backups, 90 + n).unwrap();
        }
        let copies = copies_in(&backups.join("King Pen.sky"));
        assert_eq!(copies.len(), BACKUPS_KEPT);
        assert_eq!(copies[0], backups.join("King Pen.sky").join("93.sky"));
        assert_eq!(std::fs::read(&copies[BACKUPS_KEPT - 1]).unwrap(), played(made as u8 - 1));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_figure_given_a_deleted_ones_name_keeps_its_own_copies() {
        let root = scratch("merged");
        let backups = root.join("Backups");
        let deleted = |n: u8| {
            let mut figure = played(n);
            figure[0] ^= 1;
            figure
        };
        let figure = root.join("Mine.sky");
        for n in 0..BACKUPS_KEPT as u8 {
            std::fs::write(&figure, played(n)).unwrap();
            back_up_into(&figure, &backups, 100 + u64::from(n)).unwrap();
            let other = root.join("King Pen.sky");
            std::fs::write(&other, deleted(n)).unwrap();
            back_up_into(&other, &backups, 200 + u64::from(n)).unwrap();
        }
        move_backups(&backups, "Mine.sky", "King Pen.sky", false);
        let figure = root.join("King Pen.sky");
        let now = played(77);
        std::fs::write(&figure, &now).unwrap();
        back_up_into(&figure, &backups, 300).unwrap().unwrap();

        let held: Vec<Vec<u8>> = copies_in(&backups.join("King Pen.sky")).iter().map(|copy| std::fs::read(copy).unwrap()).collect();
        let own: Vec<&Vec<u8>> = held.iter().filter(|copy| copy[0] == now[0]).collect();
        assert_eq!(own.len(), BACKUPS_KEPT);
        assert_eq!(*own[0], played(1), "only its oldest went");
        assert_eq!(*own[BACKUPS_KEPT - 1], now);
        assert_eq!(held.len() - own.len(), BACKUPS_KEPT, "the deleted one's are still there, and no more of them");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn an_earlier_copy_goes_back_whole_and_can_be_undone() {
        let root = scratch("put-back");
        let figure = root.join("King Pen.sky");
        let backups = root.join("Backups");
        std::fs::write(&figure, played(9)).unwrap();
        let rich = back_up_into(&figure, &backups, 100).unwrap().unwrap();
        std::fs::write(&figure, played(1)).unwrap();
        back_up_into(&figure, &backups, 200).unwrap();
        // The one it already is isn't offered.
        let offered = copies_of(&figure, &played(1), &backups);
        assert_eq!(offered, [FigureCopy::new(rich.clone(), &played(9)).unwrap()]);
        assert_eq!((offered[0].taken, offered[0].before_change), (100, false));

        // As it is while the figure is on the portal: refused, and unchanged.
        let on = std::fs::OpenOptions::new().read(true).write(true).open(&figure).unwrap();
        assert!(restore_from(&figure, &rich, &backups, 300, None).unwrap_err().contains("on the portal"));
        drop(on);
        assert_eq!(std::fs::read(&figure).unwrap(), played(1));

        std::fs::write(&figure, played(2)).unwrap();
        let left = crate::figure_change::sum(&played(1));
        assert!(restore_from(&figure, &rich, &backups, 300, Some(&left)).unwrap_err().contains("played since"));
        assert_eq!(std::fs::read(&figure).unwrap(), played(2), "what was played since a change isn't undone with it");
        restore_from(&figure, &rich, &backups, 300, None).unwrap();
        assert_eq!(std::fs::read(&figure).unwrap(), played(9));
        let undo = backups.join("King Pen.sky").join("300.sky");
        assert_eq!(std::fs::read(&undo).unwrap(), played(2), "what it was is kept");
        restore_from(&figure, &undo, &backups, 400, Some(&crate::figure_change::sum(&played(9)))).unwrap();
        assert_eq!(std::fs::read(&figure).unwrap(), played(2));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn the_oldest_copy_can_go_back_when_keeping_the_figure_lets_it_go() {
        let root = scratch("put-back-oldest");
        let figure = root.join("King Pen.sky");
        let backups = root.join("Backups");
        for n in 0..BACKUPS_KEPT as u8 {
            std::fs::write(&figure, played(n)).unwrap();
            back_up_into(&figure, &backups, 100 + u64::from(n)).unwrap();
        }
        std::fs::write(&figure, played(77)).unwrap();
        restore_from(&figure, &backups.join("King Pen.sky").join("100.sky"), &backups, 900, None).unwrap();
        assert_eq!(std::fs::read(&figure).unwrap(), played(0));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_copy_made_with_the_clock_set_back_is_kept_as_the_newest() {
        let root = scratch("clock");
        let figure = root.join("King Pen.sky");
        let backups = root.join("Backups");
        for n in 0..BACKUPS_KEPT as u8 {
            std::fs::write(&figure, played(n)).unwrap();
            back_up_into(&figure, &backups, 1000 + u64::from(n)).unwrap();
        }
        std::fs::write(&figure, played(77)).unwrap();
        let folder = backups.join("King Pen.sky");
        restore_from(&figure, &folder.join("1005.sky"), &backups, 5, None).unwrap();
        assert_eq!(std::fs::read(&figure).unwrap(), played(5));
        let copies = copies_in(&folder);
        assert_eq!(copies.len(), BACKUPS_KEPT);
        assert_eq!(std::fs::read(copies.last().unwrap()).unwrap(), played(77), "so it can be undone");
        assert!(!folder.join("1000.sky").exists(), "the oldest went");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn only_a_copy_of_the_same_figure_goes_back() {
        assert!(can_replace(&played(1), &played(2)));
        let mut another = played(1);
        another[0] ^= 1;
        assert!(!can_replace(&another, &played(2)), "another figure that had the name before");
        assert!(!can_replace(&made_figure(601, 0x5001), &played(2)));
        assert!(!can_replace(&played(1)[..512], &played(2)), "a copy cut short");
        assert!(can_replace(&played(1), &played(2)[..512]), "a broken figure takes a whole copy");

        let root = scratch("put-back-elsewhere");
        let figure = root.join("King Pen.sky");
        let outside = root.join("100.sky");
        std::fs::write(&figure, played(1)).unwrap();
        std::fs::write(&outside, played(2)).unwrap();
        assert!(restore_from(&figure, &outside, &root.join("Backups"), 100, None).is_err());
        assert_eq!(std::fs::read(&figure).unwrap(), played(1));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn the_copy_from_before_a_change_outlives_the_others_and_follows_a_rename() {
        let root = scratch("before-change");
        let figure = root.join("King Pen.sky");
        let backups = root.join("Backups");
        let keep = |bytes: &[u8], taken| keep_before_change("King Pen.sky".as_ref(), "sky".as_ref(), bytes, &backups, taken).unwrap();
        // The newest copy is the figure already, as after it was on the portal.
        std::fs::write(&figure, played(1)).unwrap();
        back_up_into(&figure, &backups, 100).unwrap().unwrap();
        let first = keep(&played(1), 200);
        assert_eq!(first, backups.join("King Pen.sky").join("100 before a change.sky"));
        assert_eq!(keep(&played(1), 300), first, "and once is enough");
        let second = keep(&played(2), 100);
        assert_eq!(second, backups.join("King Pen.sky").join("101 before a change.sky"), "it is still the newest");
        for n in 3..3 + 2 * BACKUPS_KEPT as u8 {
            std::fs::write(&figure, played(n)).unwrap();
            back_up_into(&figure, &backups, 1000 + u64::from(n)).unwrap().unwrap();
        }
        let copies = copies_in(&backups.join("King Pen.sky"));
        assert_eq!(copies.len(), BACKUPS_KEPT + 2);
        assert_eq!(copies[..2], [first, second]);

        // Another figure of the new name was deleted, and changed before that.
        let there = backups.join("Pen.sky");
        std::fs::create_dir_all(&there).unwrap();
        std::fs::write(there.join("100 before a change.sky"), [0; 8]).unwrap();
        move_backups(&backups, "King Pen.sky", "Pen.sky", false);
        assert!(!backups.join("King Pen.sky").exists(), "nothing is left behind");
        let renamed = root.join("Pen.sky");
        std::fs::rename(&figure, &renamed).unwrap();
        let offered = copies_of(&renamed, &std::fs::read(&renamed).unwrap(), &backups);
        assert_eq!(offered.iter().filter(|copy| copy.before_change).count(), 2);
        let oldest = offered.last().unwrap();
        restore_from(&renamed, &oldest.path, &backups, 5000, None).unwrap();
        assert_eq!(std::fs::read(&renamed).unwrap(), played(1));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_copy_tells_what_is_in_it() {
        let copy = FigureCopy::new("100 before a change.sky".into(), &figure_data::tests::one_played(16)).unwrap();
        assert_eq!((copy.taken, copy.before_change), (100, true));
        assert_eq!((copy.level, copy.gold, copy.upgrades), (Some(11), Some(728), Some(4)));
        let new = FigureCopy::new("7.sky".into(), &made_figure(16, 0)).unwrap();
        assert_eq!((new.taken, new.before_change, new.level, new.gold, new.upgrades), (7, false, None, None, None));
        assert!(FigureCopy::new("notes.sky".into(), &[]).is_none());
    }

    #[test]
    fn each_figure_file_has_copies_of_its_own() {
        let root = scratch("own");
        let backups = root.join("Backups");
        for name in ["King Pen.sky", "King Pen.bin", "King Pen 2.sky"] {
            std::fs::write(root.join(name), played(7)).unwrap();
            assert!(back_up_into(&root.join(name), &backups, 10).unwrap().is_some(), "{name}");
        }
        assert_eq!(copies_in(&backups.join("King Pen.bin")), [backups.join("King Pen.bin").join("10.bin")]);
        // A figure that isn't there anymore is left to the emulator to report.
        assert!(back_up_into(&root.join("Gone.sky"), &backups, 10).is_err());
        assert!(!backups.join("Gone.sky").exists());
        let _ = std::fs::remove_dir_all(&root);
    }
}
