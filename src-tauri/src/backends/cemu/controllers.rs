//! Cemu's side of the controller layout: one profile file per player.
//!
//! A fresh Cemu has no controller for anyone, so a game starts and nothing
//! answers. Cemu reads one file per player, `controllerProfiles/controller<N>.xml`
//! in its config folder (`InputManager::load` in Cemu v2.6), and Omoio writes
//! them from the layout it keeps (core/pad_layout.rs):
//!
//! - Player 1 is the Wii U GamePad, which most games expect to be there, but a
//!   Pro Controller in the few games that need one (`PRO_FIRST`).
//! - Players 2 to 4 are Wii U Pro Controllers, which multiplayer games take.
//!   The last of them with no pad Cemu can read have none (`seat_in`).
//! - A game can be told in its settings who has the GamePad instead, which
//!   leaves everyone else on Pro Controllers (`GAMEPAD_CHOICES`).
//! - In a game that closes when a Pro Controller is connected, only player 1
//!   has a file (`GAMEPAD_ONLY`).
//!
//! An Xbox-style pad is an XInput one, named by its slot. Cemu's XInput pad is
//! known by the slot number alone, so a file can name a slot before a pad is
//! in it. Cemu reads XInput without the Guide button.
//!
//! A PlayStation pad or a Switch Pro Controller is one of Cemu's SDL pads,
//! named by the GUID SDL gives it (sdl.rs), which is worked out from the pad
//! itself, so it is named only while it is plugged in, and only in a Cemu
//! whose SDL sdl.rs was read against (release.rs). Omoio writes the files again
//! before every game, with the pads plugged in then. Any other pad gets none
//! in Cemu: its GUID would be a guess.
//!
//! Cemu reads these files once, as it starts (`CemuCommonInit` calls
//! `InputManager::load`, v2.6), so what Omoio writes during a game counts from
//! the next one. A pad that goes and comes back during a game is found again
//! by Cemu itself: SDL reports it added, and each player's SDL pad looks again
//! for a joystick of its GUID and number (`SDLControllerProvider::event_thread`,
//! `InputManager::on_device_changed`, `SDLController::connect`). That holds
//! for a pad back the way it went. Back over the other of cable and
//! Bluetooth, it has the same GUID only in a Cemu with SDL 2, and only if
//! Windows gives it the same version there (sdl.rs), and otherwise plays again
//! from the next game.
//!
//! The keyboard and mouse are a pad Omoio serves to Cemu while their game
//! runs (dsu.rs, keyboard_pad.rs), which Cemu reads as one of its DSU pads,
//! so the mouse's buttons press and its moving turns a stick
//! (`Reader::Dsu`). When Omoio can't serve it, the keyboard is Cemu's own
//! keyboard controller, one key for each button (`Keymap`): Cemu reads no
//! mouse for a controller, so then the mouse's buttons are left out and the
//! mouse moving is the arrow keys (`arrow_for`).
//!
//! A friend on another PC, and two players passing one controller, play on a
//! pad Omoio serves the same way (backends/friend.rs). Both kinds of
//! controller are written with it, so the friend is whichever one the game
//! gives that player (`seat`).
//!
//! Player 1 is the one every game answers, so they are never left without a
//! pad while an XInput one is plugged in (`stand_in`), and Play says so before
//! a game starts with nobody to answer it (`missing_first_player`).
//!
//! Cemu keeps one set of files for every game, so a game's own layout goes
//! into the same files: before every game Omoio writes the layout that game
//! plays with, its own when it has one (controllers.rs, `before_launch`),
//! and the next game gets its own again. Up to 0.3.2 only the layout for
//! every game was written, so a Wii U game's own layout did nothing (Discord,
//! v1ad, ticket #5, 10 October 2026: Cross and Circle swapped on a PS5 pad
//! for one game changed nothing in it).

use super::release;
use super::sdl::{self, Sdl};
use crate::backends::friend;
use crate::core::coop::turns::Way;
use crate::core::keys;
use crate::core::pad_layout::{self, Pad, Player, PLAYERS};
use crate::keyboard_pad;
use std::path::{Path, PathBuf};
use tauri::AppHandle;
#[cfg(windows)]
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyboardLayout, MapVirtualKeyExW, MAPVK_VSC_TO_VK_EX, VIRTUAL_KEY, VK_DECIMAL, VK_DOWN, VK_LEFT, VK_LSHIFT,
    VK_NUMPAD0, VK_NUMPAD1, VK_NUMPAD2, VK_NUMPAD3, VK_NUMPAD4, VK_NUMPAD5, VK_NUMPAD6, VK_NUMPAD7, VK_NUMPAD8,
    VK_NUMPAD9, VK_RIGHT, VK_RSHIFT, VK_UP,
};
#[cfg(not(windows))]
use crate::linux::{
    VIRTUAL_KEY, VK_DECIMAL, VK_DOWN, VK_LEFT, VK_LSHIFT, VK_NUMPAD0, VK_NUMPAD1, VK_NUMPAD2, VK_NUMPAD3, VK_NUMPAD4,
    VK_NUMPAD5, VK_NUMPAD6, VK_NUMPAD7, VK_NUMPAD8, VK_NUMPAD9, VK_RIGHT, VK_RSHIFT, VK_UP,
};

/// Games whose first player has to be a Wii U Pro Controller rather than the
/// GamePad, by their title ids. Skylanders Trap Team asks for a language as
/// it starts, every time and not only the first (6 October 2026), and that
/// screen answers the GamePad's touch screen and a Pro Controller's buttons
/// but never the GamePad's buttons, so a pad standing in for the GamePad was
/// stuck on the flags. As a Pro Controller the same pad picked a flag and went
/// on through the logos, the save slots and into the opening film (European
/// disc, 5 October 2026; 000500001017c600 is the American one). Cemu turns
/// the stick into the presses menus move by for the GamePad but not for a
/// Pro Controller (`VPADController.cpp` against `WPADController::KPADRead`,
/// v2.6), so this Pro Controller takes its d-pad from the stick
/// (`dpad_from_stick`). Omoio shows only the TV picture, so nothing of the
/// GamePad's screen is lost.
///
/// Spyro's Adventure, which only Japan got on the Wii U, went deaf to every
/// pad and the keyboard after its title screen, and heard them once nobody
/// had the GamePad (issue 51, a player's own try, 31 December 2026). It
/// hasn't been run here, so whether its d-pad has a job of its own there
/// isn't known.
pub const PRO_FIRST: [&str; 3] = ["0005000010181f00", "000500001017c600", "0005000010142d00"];

/// Games started with player 1's GamePad and no other controller, by their
/// title ids. Cemu connects a controller for every file there is, with a pad
/// behind it or not (`InputManager::load`, and `WPADProbe` and `TickFunction`
/// in padscore.cpp, v2.6-2), so with a file for each player every game starts
/// with three Pro Controllers connected. Three people say Skylanders Giants
/// closes as it starts with any controller but the GamePad set up, and runs
/// with it alone (cemu-project/Cemu issue 1318, read 24 December 2026). Two
/// of Omoio's players had it close half a second in, both at the same place,
/// the game's own code writing where there is no memory (Discord, .thester
/// and support-0058, November and December 2026). Which of Cemu's answers
/// about a Pro Controller leads it there isn't known, so nobody but player 1
/// can play it for now.
const GAMEPAD_ONLY: [&str; 2] = ["000500001010d700", "0005000010116000"];

/// Whether a game is one of `GAMEPAD_ONLY`, by its name as well as its id,
/// as a disc image's id is known only once Cemu has run it.
pub fn gamepad_only(title: &str, title_id: Option<&str>) -> bool {
    use crate::core::figures::{game_from_title, is_skylanders, Game};
    (is_skylanders(title) && game_from_title(title) == Some(Game::Giants))
        || title_id.is_some_and(|id| GAMEPAD_ONLY.contains(&id))
}

/// Who has the GamePad in a game, as its settings sheet shows it: a player
/// by their place, and nobody last. One GamePad at most, as on a Wii U.
pub const GAMEPAD_CHOICES: [&str; PLAYERS + 1] = ["Player 1", "Player 2", "Player 3", "Player 4", "Nobody"];

/// Player 1 as the Pro Controller of a game in `PRO_FIRST`, with its d-pad
/// taken from the stick. Kept beside the others like the files `kept_as`
/// names, so the one a game needs can become `controller0.xml` as it starts.
const FIRST_AS_PRO: &str = "Player 1 Pro Controller, stick as d-pad.xml";

/// Where a player's file as this kind of controller is kept.
fn kept_as(player: usize, kind: Kind) -> String {
    let kind = match kind {
        Kind::GamePad => "GamePad",
        Kind::Pro => "Pro Controller",
    };
    format!("Player {} {kind}.xml", player + 1)
}

/// The Wii U's buttons with the place each sits, in the order of the
/// GamePad's `ButtonId`, which counts from 1. They sit where Nintendo's pads
/// have them, as Cemu's own XInput layout puts them: A on the right, B at the
/// bottom, X at the top, Y on the left. Wii U games are made for those places,
/// so jumping and attacking land on the bottom and left buttons of any pad.
/// Going by the letters instead put Swap Force's jump on Xbox B and its
/// attack on Xbox Y (13 September 2026). The price is that menus confirm with
/// the right-hand button, as they do on a Wii U.
pub const WII_U: [(&str, &str); 24] = [
    ("East", "A"),
    ("South", "B"),
    ("North", "X"),
    ("West", "Y"),
    ("LB", "L"),
    ("RB", "R"),
    ("LT", "ZL"),
    ("RT", "ZR"),
    ("Start", "Plus"),
    ("Back", "Minus"),
    ("Up", "D-pad up"),
    ("Down", "D-pad down"),
    ("Left", "D-pad left"),
    ("Right", "D-pad right"),
    ("LS", "Left stick press"),
    ("RS", "Right stick press"),
    ("LS Y+", "Left stick up"),
    ("LS Y-", "Left stick down"),
    ("LS X-", "Left stick left"),
    ("LS X+", "Left stick right"),
    ("RS Y+", "Right stick up"),
    ("RS Y-", "Right stick down"),
    ("RS X-", "Right stick left"),
    ("RS X+", "Right stick right"),
];

/// Cemu's number for an input on an SDL pad: the `SDL_GameControllerButton`
/// SDL reports it as (`SDLController::raw_state`), and for the sticks and
/// triggers the same `Buttons2` entries as XInput, where SDL counts down as
/// positive, so a stick pushed up is the negative entry (Cemu's own SDL layout
/// in `VPADController::set_default_mapping`). SDL 2.30 reports the face
/// buttons of a Switch pad by their letters (`RemapButton` in its Switch
/// driver, which Cemu leaves as it is), Nintendo's A sitting where an Xbox
/// pad has B, so `by_label` puts those by letter. SDL 3 has the same numbers
/// (`SDL_GamepadButton`) and goes by place for a Switch pad too.
fn sdl_number(input: &str, by_label: bool) -> Option<u64> {
    Some(match (input, by_label) {
        ("South", false) | ("East", true) => 0,
        ("East", false) | ("South", true) => 1,
        ("West", false) | ("North", true) => 2,
        ("North", false) | ("West", true) => 3,
        ("Back", _) => 4,
        ("Guide", _) => 5,
        ("Start", _) => 6,
        ("LS", _) => 7,
        ("RS", _) => 8,
        ("LB", _) => 9,
        ("RB", _) => 10,
        ("Up", _) => 11,
        ("Down", _) => 12,
        ("Left", _) => 13,
        ("Right", _) => 14,
        ("LS X+", _) => 38,
        ("LS Y-", _) => 39,
        ("RS X+", _) => 40,
        ("RS Y-", _) => 41,
        ("LT", _) => 42,
        ("RT", _) => 43,
        ("LS X-", _) => 44,
        ("LS Y+", _) => 45,
        ("RS X-", _) => 46,
        ("RS Y+", _) => 47,
        _ => return None,
    })
}

/// Cemu's number for an input on an XInput pad, its `Buttons2` in
/// `Controller.h`. Buttons are the bits of `XINPUT_GAMEPAD.wButtons`; the
/// sticks and triggers come after Cemu's 32 buttons and its own trigger and
/// d-pad entries, positive directions first. Guide has none, since Cemu never
/// reads it.
fn xinput_number(input: &str) -> Option<u64> {
    Some(match input {
        "Up" => 0,
        "Down" => 1,
        "Left" => 2,
        "Right" => 3,
        "Start" => 4,
        "Back" => 5,
        "LS" => 6,
        "RS" => 7,
        "LB" => 8,
        "RB" => 9,
        "South" => 12,
        "East" => 13,
        "West" => 14,
        "North" => 15,
        "LS X+" => 38,
        "LS Y+" => 39,
        "RS X+" => 40,
        "RS Y+" => 41,
        "LT" => 42,
        "RT" => 43,
        "LS X-" => 44,
        "LS Y-" => 45,
        "RS X-" => 46,
        "RS Y-" => 47,
        _ => return None,
    })
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Kind {
    GamePad,
    Pro,
}

impl Kind {
    fn for_player(player: usize) -> Kind {
        if player == 0 {
            Kind::GamePad
        } else {
            Kind::Pro
        }
    }

    /// As `EmulatedController::type_from_string` reads it.
    fn cemu_name(self) -> &'static str {
        match self {
            Kind::GamePad => "Wii U GamePad",
            Kind::Pro => "Wii U Pro Controller",
        }
    }

    /// The button's number in this controller's `ButtonId`. The two lists
    /// match except that the Pro Controller has Home straight after Minus, so
    /// from Up onwards its numbers are one higher.
    fn button_id(self, at: usize) -> u64 {
        let id = at as u64 + 1;
        match self {
            Kind::Pro if id > 10 => id + 1,
            _ => id,
        }
    }
}

/// Cemu's number for each key a keyboard player can be given, by its name
/// in core/keys.rs.
///
/// Cemu hears a key in whichever of its windows has the keyboard and keeps it
/// by the virtual-key code Windows sends with it (`CemuApp::FilterEvent`,
/// gui/CemuApp.cpp lines 389 to 409, Cemu v2.6), which wxWidgets passes on as
/// it comes in `WM_KEYDOWN` (`MSWInitAnyKeyEvent`, src/msw/window.cpp line
/// 6342, wxWidgets 3.2.5, the one Cemu 2.6 is built with; both read 20
/// October 2026). A letter's code follows the keyboard layout: the key a US
/// keyboard has Y on is Z on a German one, and Cemu keeps it as Z. Omoio
/// keeps keys by where they sit, so the codes are worked out through the
/// layout Windows has on this PC, each time the files are written before a
/// game.
#[derive(Debug, Clone, PartialEq)]
struct Keymap(Vec<(&'static str, u64)>);

impl Keymap {
    /// With `layout` giving a scan code's virtual-key code, as `layout_vk`.
    fn new(layout: &dyn Fn(u16) -> u32) -> Self {
        let known = keys::KEYS.iter().filter_map(|&(name, scan)| Some((name, cemu_key(name, scan, layout)?)));
        Keymap(known.collect())
    }

    fn number(&self, input: &str) -> Option<u64> {
        if let Some(arrow) = arrow_for(input) {
            return Some(u64::from(arrow.0));
        }
        self.0.iter().find(|(name, _)| *name == input).map(|&(_, number)| number)
    }
}

/// Cemu's number for the key `name`, whose scan code is `scan`, with `layout`
/// giving the virtual-key code a scan code has in the keyboard layout, 0 for
/// none. Some keys are the same in every layout and are not looked up:
///
/// - Shift, which Cemu tells left from right by scan code, 0x2A as 160 and
///   0x36 as 161 (`fix_raw_keycode`, gui/helpers/wxHelpers.cpp lines 38 to
///   66, v2.6, read 20 October 2026).
/// - The numeric keypad's digits and its point. Windows sends them as
///   `VK_NUMPAD0` to `VK_NUMPAD9` and `VK_DECIMAL` while Num Lock is on,
///   which no lookup by scan code gives, and they are written so. With Num
///   Lock off the same keys come as Home, the arrows, Page Up and the like,
///   so Cemu takes them for those keys: keypad 8 then presses what the up
///   arrow does, and a button on keypad 8 doesn't answer.
///
/// Enter on the keypad comes as Enter itself, `VK_RETURN`, which the lookup
/// gives too, so in Cemu it presses what Enter does.
fn cemu_key(name: &str, scan: u16, layout: &dyn Fn(u16) -> u32) -> Option<u64> {
    let fixed = match name {
        "ShiftLeft" => Some(VK_LSHIFT),
        "ShiftRight" => Some(VK_RSHIFT),
        "Numpad0" => Some(VK_NUMPAD0),
        "Numpad1" => Some(VK_NUMPAD1),
        "Numpad2" => Some(VK_NUMPAD2),
        "Numpad3" => Some(VK_NUMPAD3),
        "Numpad4" => Some(VK_NUMPAD4),
        "Numpad5" => Some(VK_NUMPAD5),
        "Numpad6" => Some(VK_NUMPAD6),
        "Numpad7" => Some(VK_NUMPAD7),
        "Numpad8" => Some(VK_NUMPAD8),
        "Numpad9" => Some(VK_NUMPAD9),
        "NumpadDecimal" => Some(VK_DECIMAL),
        _ => None,
    };
    let code = fixed.map_or_else(|| layout(scan), |key| u32::from(key.0));
    (code != 0).then_some(u64::from(code))
}

/// The virtual-key code of a scan code in the keyboard layout Windows has
/// now, 0 for none. An extended key's scan code carries 0xE0 in its high
/// byte, as core/keys.rs keeps it, which `MAPVK_VSC_TO_VK_EX` reads
/// ("MapVirtualKeyExW function", Microsoft Learn, read 20 October 2026).
#[cfg(windows)]
fn layout_vk(scan: u16) -> u32 {
    unsafe { MapVirtualKeyExW(u32::from(scan), MAPVK_VSC_TO_VK_EX, Some(GetKeyboardLayout(0))) }
}

/// Not known on Linux yet.
#[cfg(not(windows))]
fn layout_vk(_scan: u16) -> u32 {
    0
}

/// The arrow key that stands for the mouse moving one way. Cemu 2.6 reads
/// controllers through its keyboard, SDL, XInput, DirectInput, DSU,
/// GameCube adapter, Wii Remote and Windows.Gaming.Input apis, and none of
/// them reads a mouse (`InputAPI::Type`, input/api/InputAPI.h lines 7 to 21,
/// v2.6, read 20 October 2026). So when Omoio can't serve the mouse as a
/// pad (`Reader::Dsu`), the mouse moving is the arrow keys in Cemu, and the
/// right stick, which the mouse moves by default, is on the arrows. The
/// mouse's buttons and wheel have no stand-in, and are left out; the default
/// layout has keys beside them on the face buttons (J, K and E).
fn arrow_for(input: &str) -> Option<VIRTUAL_KEY> {
    Some(match input {
        "MouseMoveLeft" => VK_LEFT,
        "MouseMoveRight" => VK_RIGHT,
        "MouseMoveUp" => VK_UP,
        "MouseMoveDown" => VK_DOWN,
        _ => return None,
    })
}

/// What Cemu writes for its keyboard controller between its names and its
/// mappings: the stick, rotation and trigger settings every controller has,
/// at Cemu's own defaults (`AxisSetting`, input/api/Controller.h line 135),
/// as `InputManager::save` writes them (input/InputManager.cpp lines 487 to
/// 530, v2.6; both read 20 October 2026). Loading them changes nothing, but
/// Cemu saves every player's file again each time its input settings window
/// closes (`InputSettings2::~InputSettings2`, gui/input/InputSettings2.cpp
/// lines 121 to 128, the window `hush` opens and closes for the portal
/// menu), and then the file reads as Cemu would write it. Pad
/// players' files have never had them, and stay as they were.
const KEYBOARD_SETTINGS: &str = "\t\t<axis>\n\t\t\t<deadzone>0.25</deadzone>\n\t\t\t<range>1</range>\n\t\t</axis>\n\
     \t\t<rotation>\n\t\t\t<deadzone>0.25</deadzone>\n\t\t\t<range>1</range>\n\t\t</rotation>\n\
     \t\t<trigger>\n\t\t\t<deadzone>0.25</deadzone>\n\t\t\t<range>1</range>\n\t\t</trigger>\n";

/// What Cemu writes for a DSU pad between its names and its mappings, in
/// the order `InputManager::save` writes it, with the server's address after
/// (`DSUController::save`, input/api/DSU/DSUController.cpp lines 21 to 29,
/// v2.6, read 20 October 2026), `{port}` for the port:
///
/// - `{motion}` on for the keyboard. Cemu then reads the GamePad's tilt from
///   the pad (`EmulatedController::has_motion`), which stays still unless the
///   mouse tilts it, and no longer turns it while the right mouse button drags in
///   its window (`VPADController::update_motion`, VPADController.cpp lines
///   237 to 310), which by default is a face button here.
///   A pad two players pass has it too, for the host may be the one on the
///   mouse. A friend's own sends no turning, so theirs is off and the drag
///   still works.
/// - No `{deadzone}` for either stick on the keyboard. Keys push a stick all
///   the way, and the mouse is given its own least push
///   (`keyboard_pad::LEAST`), which a dead zone would only take away from
///   (`apply_axis_setting`, Controller.cpp lines 74 to 120). A friend's pad
///   has real sticks, which don't rest quite in the middle, so theirs is
///   Cemu's own default, which an XInput player has as well. The triggers
///   travel as buttons and keep the default.
/// - `{motion}` on for a pad leaned with the right stick (`with_tilt`),
///   which is there for nothing else.
const DSU_SETTINGS: &str = "\t\t<motion>{motion}</motion>\n\
     \t\t<axis>\n\t\t\t<deadzone>{deadzone}</deadzone>\n\t\t\t<range>1</range>\n\t\t</axis>\n\
     \t\t<rotation>\n\t\t\t<deadzone>{deadzone}</deadzone>\n\t\t\t<range>1</range>\n\t\t</rotation>\n\
     \t\t<trigger>\n\t\t\t<deadzone>0.25</deadzone>\n\t\t\t<range>1</range>\n\t\t</trigger>\n\
     \t\t<ip>127.0.0.1</ip>\n\t\t<port>{port}</port>\n";

/// Has Cemu read a pad's own motion as the GamePad's (`settings.motion`,
/// `InputManager::load`, InputManager.cpp lines 160 to 175, v2.6-2). It is off
/// unless a file says so, and a pad without motion, such as a DualShock 4 made
/// by someone else, counts as having none all the same
/// (`SDLController::has_motion`, SDLController.h).
const PADS_OWN_MOTION: &str = "\t\t<motion>true</motion>\n";

/// How Cemu reads a player's pad.
#[derive(Debug, Clone, PartialEq)]
enum Reader {
    /// An XInput slot, counted from zero.
    XInput(u32),
    /// One of Cemu's SDL pads.
    Sdl(sdl::Found),
    /// Cemu's keyboard controller (`KeyboardController`, v2.6).
    Keyboard(Keymap),
    /// A pad Omoio serves, in this slot on this port: the keyboard and
    /// mouse, or `friends`, a real pad: one a friend plays, or an older one
    /// here.
    Dsu { slot: u8, port: u16, friends: bool },
}

impl Reader {
    /// Cemu's number for what `player` presses for `place`. Cemu keeps one
    /// button for each of its own (`EmulatedController::set_mapping`, an
    /// `unordered_map`, input/emulated/EmulatedController.cpp lines 325 to
    /// 329, v2.6), so of a keyboard player's inputs for a place, the first
    /// Cemu can read is the one.
    fn number(&self, player: &Player, place: &str) -> Option<u64> {
        match self {
            Reader::XInput(_) => xinput_number(player.input(place)),
            Reader::Sdl(found) => sdl_number(player.input(place), found.by_label),
            Reader::Keyboard(keymap) => player.keys(place).find_map(|input| keymap.number(input)),
            // Each place is one button or stick direction of the pad, and
            // the pad presses it for every input the player has there.
            Reader::Dsu { .. } => player
                .keys(place)
                .next()
                .and_then(|_| keyboard_pad::output(place))
                .map(keyboard_pad::Output::cemu_number),
        }
    }

    /// The `<api>`, `<uuid>` and `<display_name>` a profile gives the pad,
    /// the keyboard's as Cemu names its own (`KeyboardController`'s
    /// constructor, input/api/Keyboard/KeyboardController.cpp line 7, v2.6).
    fn names(&self, player: &Player) -> (&'static str, String, String) {
        match self {
            Reader::XInput(slot) => ("XInput", slot.to_string(), format!("Controller {}", slot + 1)),
            Reader::Sdl(found) => ("SDLController", found.uuid.clone(), escape(&player.pad.name)),
            Reader::Keyboard(_) => ("Keyboard", "keyboard".to_string(), "Keyboard".to_string()),
            // The uuid is the pad's slot, and the name Cemu gives a DSU pad
            // (`ControllerFactory::CreateController`, input/ControllerFactory.cpp
            // lines 79 to 84, and DSUController.cpp lines 5 to 6, v2.6).
            Reader::Dsu { slot, .. } => ("DSUController", slot.to_string(), format!("Controller {}", slot + 1)),
        }
    }

    /// What goes between the names and the mappings, for a player on `kind`.
    fn settings(&self, kind: Kind) -> String {
        match self {
            Reader::Keyboard(_) => KEYBOARD_SETTINGS.to_string(),
            Reader::Dsu { slot, port, friends } => DSU_SETTINGS
                .replace("{motion}", if *friends && *slot != crate::dsu::SLOT { "false" } else { "true" })
                .replace("{deadzone}", if *friends { "0.25" } else { "0" })
                .replace("{port}", &port.to_string()),
            // Only the GamePad: a Pro Controller has no motion.
            Reader::Sdl(_) if kind == Kind::GamePad => PADS_OWN_MOTION.to_string(),
            Reader::XInput(_) | Reader::Sdl(_) => String::new(),
        }
    }
}

/// A pad's USB vendor and product ids, with how many of that model come
/// before it, by its device name, as `pads::usb_ids` gives them.
type UsbIds<'a> = &'a dyn Fn(&str) -> Option<(u16, u16, usize)>;

/// The slot and port a player's pad is served on by Omoio, if it is.
type Served<'a> = &'a dyn Fn(&Pad) -> Option<(u8, u16)>;

/// How Cemu reads this player's pad, with `hid` the HID devices plugged in
/// and `ids` what gilrs knows of the pads it reads. `None` for a pad Cemu
/// cannot be told about: neither the keyboard, nor XInput, nor one sdl.rs
/// finds. The keyboard is always there, so Cemu can always read it.
///
/// A pad gilrs has no ids for may still be plugged in. gilrs keeps what it
/// first learnt of each pad for as long as Omoio runs (`handle_event` in
/// gilrs-core 0.6.8's `windows_wgi/gamepad.rs`), and a pad that went away and
/// came back, by cable or over Bluetooth, has needed Omoio started again
/// before Cemu answered it (reported 8 October 2026). The HID devices are
/// read afresh each time, so such a pad is looked for there, by the name and
/// number it has in the layout.
///
/// The keyboard is the pad Omoio serves while it serves one, and Cemu's own
/// keyboard controller otherwise. `served` says where (`friend::served`).
fn reader_for(player: &Player, hid: &[sdl::HidPad], ids: UsbIds, served: Served) -> Option<Reader> {
    let friends = player.pad.omoio_slot().is_some();
    if let Some((slot, port)) = served(&player.pad) {
        return Some(Reader::Dsu { slot, port, friends });
    }
    if player.pad.is_keyboard() {
        return Some(Reader::Keyboard(Keymap::new(&layout_vk)));
    }
    if let Some(slot) = xinput_slot(&player.pad).filter(|_| cfg!(windows)) {
        return Some(Reader::XInput(slot));
    }
    if player.pad.handler != "SDL" {
        return None;
    }
    #[cfg(not(windows))]
    if let Some(uuid) = crate::linux::evdev::cemu_name(&player.pad.device) {
        return Some(Reader::Sdl(sdl::Found { uuid, by_label: false }));
    }
    let found = match ids(&player.pad.device) {
        Some((vendor, product, ordinal)) => sdl::find(vendor, product, ordinal, hid),
        None => sdl::find_named(&player.pad.name, number(&player.pad)?, hid),
    };
    found.map(Reader::Sdl)
}

/// The number pads.rs puts after a pad's name, the 0 of "PS5 Controller 0".
fn number(pad: &Pad) -> Option<usize> {
    pad.device.strip_prefix(pad.name.as_str())?.strip_prefix(' ')?.parse().ok()
}

/// The HID devices plugged in, as `find` lists them, for naming SDL pads in
/// the Cemu installed, whose SDL is `sdl`. None when that isn't known
/// (`release::sdl`): it may name the pads otherwise, so they are left to stand
/// in for or warn about instead. Looked for only when someone plays on a pad
/// gilrs reads, since SDL's way of finding them opens every HID device.
fn hid_for(players: &[Player], sdl: Option<Sdl>, find: fn(Sdl) -> Vec<sdl::HidPad>) -> Vec<sdl::HidPad> {
    match sdl {
        Some(sdl) if players.iter().any(|p| p.pad.handler == "SDL") => find(sdl),
        _ => Vec::new(),
    }
}

/// A pad's name as text inside an XML element.
fn escape(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

/// The XInput slot a pad is in, counted from zero, or `None` for a pad that
/// is not read through XInput.
fn xinput_slot(pad: &Pad) -> Option<u32> {
    if pad.handler != "XInput" {
        return None;
    }
    pad.device
        .strip_prefix("XInput Pad #")?
        .parse::<u32>()
        .ok()
        .filter(|number| (1..=4).contains(number))
        .map(|number| number - 1)
}

/// The left stick's direction to take a d-pad direction from, for a Pro
/// Controller standing in for the GamePad. Two of Cemu's buttons may share
/// one of the pad's, so the stick still steers as a stick; the pad's own
/// d-pad then does nothing, which costs nothing in Trap Team, where it has no
/// job of its own (darkspyro.net's controls for the Wii U).
pub fn dpad_from_stick(place: &str) -> &str {
    match place {
        "Up" => "LS Y+",
        "Down" => "LS Y-",
        "Left" => "LS X-",
        "Right" => "LS X+",
        other => other,
    }
}

/// A player's file, as the `kind` of controller, with their pad read by
/// `reader` and the d-pad taken from the stick when `stick_dpad`. A player
/// Cemu cannot read the pad of still gets the file, with no pad in it, so one
/// left from before does not keep driving them, and `seat_in` can tell.
fn profile(kind: Kind, player: &Player, reader: Option<&Reader>, stick_dpad: bool) -> String {
    let controller = reader
        .map(|reader| {
            let entries: String = WII_U
                .iter()
                .enumerate()
                .filter_map(|(at, (place, _))| {
                    let place = if stick_dpad { dpad_from_stick(place) } else { place };
                    let number = reader.number(player, place)?;
                    Some(format!(
                        "\t\t\t<entry>\n\t\t\t\t<mapping>{}</mapping>\n\t\t\t\t<button>{number}</button>\n\t\t\t</entry>\n",
                        kind.button_id(at)
                    ))
                })
                .collect();
            let (api, uuid, display_name) = reader.names(player);
            let settings = reader.settings(kind);
            format!(
                "\t<controller>\n\
                 \t\t<api>{api}</api>\n\
                 \t\t<uuid>{uuid}</uuid>\n\
                 \t\t<display_name>{display_name}</display_name>\n\
                 {settings}\
                 \t\t<mappings>\n\
                 {entries}\
                 \t\t</mappings>\n\
                 \t</controller>\n"
            )
        })
        .unwrap_or_default();
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
         <emulated_controller>\n\
         \t<type>{}</type>\n\
         {controller}\
         </emulated_controller>\n",
        kind.cemu_name()
    )
}

/// `profile` with a second pad for its player, served by Omoio in `slot` on
/// `port`, that only leans the GamePad (`dsu::add_tilt`). Cemu takes the
/// buttons of every pad in a file and the motion of the first that has any
/// (`EmulatedController::get_motion_data`, EmulatedController.cpp lines 113
/// to 123, v2.6-2).
fn with_tilt(profile: &str, slot: u8, port: u16) -> String {
    let settings = DSU_SETTINGS
        .replace("{motion}", "true")
        .replace("{deadzone}", "0.25")
        .replace("{port}", &port.to_string());
    let tilt = format!(
        "\t<controller>\n\
         \t\t<api>DSUController</api>\n\
         \t\t<uuid>{slot}</uuid>\n\
         \t\t<display_name>Controller {}</display_name>\n\
         {settings}\
         \t\t<mappings />\n\
         \t</controller>\n\
         </emulated_controller>",
        slot + 1
    );
    profile.replace("</emulated_controller>", &tilt)
}

/// The players as Cemu gets them, with `plugged` the pads plugged in now and
/// `usable` whether Cemu can read a player's pad: the keyboard, an XInput
/// one, or one of the SDL pads sdl.rs finds. Player 1 on a pad Cemu cannot read would leave every game without anyone
/// to answer it, so they play on an XInput pad that is plugged in instead,
/// keeping their own buttons: one no other player has, else another player's,
/// who takes player 1's pad in return, so no pad drives two players. A PS5
/// pad run through DS4Windows is seen twice, by gilrs and as an XInput pad,
/// and a layout made while DS4Windows was off has the PS5 pad as player 1 and
/// its XInput twin, plugged in later, as player 2; this plays it. Only Cemu's
/// files change; the layout Omoio keeps stays as it was chosen, since RPCS3
/// reads the other pads itself.
fn stand_in(players: &[Player], plugged: &[Pad], usable: &dyn Fn(&Player) -> bool) -> Vec<Player> {
    let mut players = players.to_vec();
    let Some(first) = players.first() else {
        return players;
    };
    // No controller is what someone chose for player 1, so it stays.
    if usable(first) || first.pad.is_none() {
        return players;
    }
    let mut xinput = plugged.iter().filter(|pad| xinput_slot(pad).is_some());
    let free = xinput
        .clone()
        .find(|pad| !players.iter().any(|p| p.pad.device == pad.device));
    if let Some(pad) = free.or_else(|| xinput.next()) {
        let (buttons, mouse) = (first.buttons.clone(), first.mouse);
        pad_layout::give(&mut players, 0, Player { pad: pad.clone(), buttons, mouse });
    }
    players
}

/// The players for a game only player 1 can play (`GAMEPAD_ONLY`). With
/// player 1's pad not plugged in, the first of the others whose pad is gives
/// it to them, however many are plugged in: in a game with every player each
/// plays as whoever has it, but here the game would hear nobody. Only Cemu's files change, as in `stand_in`.
pub fn only_player_one(players: &[Player], plugged: &[Pad]) -> Vec<Player> {
    pad_layout::player_one_first(players, plugged, plugged)
}

/// Why player 1 would have no pad in Cemu with these `players`, after
/// `stand_in` has had its go with the pads `connected`, worded for the person
/// about to press Play. `None` when they have one.
pub fn missing_first_player(app: &AppHandle, players: &[Player], connected: &[Pad]) -> Option<String> {
    let hid = hid_for(players, release::sdl(super::detect_version(app).as_deref()), sdl::hid_pads);
    let ids = |device: &str| crate::pads::usb_ids(device);
    let served = friend::served(players);
    // An older pad is played through Omoio once the game starts
    // (`dsu::add_own`).
    missing(players, connected, &|player: &Player| {
        reader_for(player, &hid, &ids, &served).is_some() || crate::pads::plays_older(&player.pad, connected)
    })
}

fn missing(players: &[Player], connected: &[Pad], usable: &dyn Fn(&Player) -> bool) -> Option<String> {
    let first = players.first()?;
    if stand_in(players, connected, usable).first().is_some_and(usable) {
        return None;
    }
    if first.pad.is_none() {
        return Some(
            "Player 1 has no controller, so the game won't answer anyone as player 1. Choose one for player 1 in Settings, under Controllers."
                .to_string(),
        );
    }
    Some(format!(
        "Cemu can't use player 1's controller, {}, so the game won't answer it. \
         Plug in an Xbox controller, or one that works as one, or choose another for player 1 in Settings, under Controllers.",
        first.pad.name
    ))
}

/// One file per player, counted from 0 as Cemu names them, and each again as
/// both kinds of controller. `readers` goes with `players`.
fn write_all(dir: &Path, players: &[Player], readers: &[Option<Reader>]) -> std::io::Result<()> {
    std::fs::create_dir_all(dir)?;
    let reader = |index: usize| readers.get(index).and_then(Option::as_ref);
    for (index, player) in players.iter().enumerate().take(PLAYERS) {
        let text = profile(Kind::for_player(index), player, reader(index), false);
        std::fs::write(dir.join(format!("controller{index}.xml")), text)?;
        for kind in [Kind::GamePad, Kind::Pro] {
            std::fs::write(dir.join(kept_as(index, kind)), profile(kind, player, reader(index), false))?;
        }
    }
    if let Some(first) = players.first() {
        std::fs::write(dir.join(FIRST_AS_PRO), profile(Kind::Pro, first, reader(0), true))?;
    }
    Ok(())
}

/// The player with the GamePad, counted from 0, or none: who was chosen for
/// the game, or else nobody in one that needs player 1 on a Pro Controller
/// (`pro_first`) and player 1 in any other.
pub fn gamepad_player(chosen: Option<&str>, pro_first: bool) -> Option<usize> {
    match chosen.and_then(|chosen| GAMEPAD_CHOICES.iter().position(|&choice| choice == chosen)) {
        Some(player) => (player < PLAYERS).then_some(player),
        None => (!pro_first).then_some(0),
    }
}

/// Makes each player the kind of controller they are in the game about to
/// start: the GamePad for `gamepad`, a Pro Controller for the others,
/// and with `alone` nothing for anyone but player 1. Cemu reads the files as
/// the game starts, and each start sets them again (`write_all`, then this).
/// Returns how many players Cemu connects a controller for, or why they
/// couldn't be seated, for the log.
pub fn seat(app: &AppHandle, gamepad: Option<usize>, pro_first: bool, alone: bool) -> Result<usize, String> {
    seat_in(&profile_dir(app)?, gamepad, pro_first, alone).map_err(|why| why.to_string())
}

/// The last players with no pad in their file get no controller in Cemu, as
/// a Wii U has none connected that nobody turned on: the game would hear
/// nothing from it, plugged in or not, until it starts again. Anyone before a
/// player with a pad keeps theirs, for each WPAD channel is counted from the
/// files before it. An Xbox player's file names their slot whether or not a
/// pad is in it, so one switched on during a game still plays.
fn seat_in(dir: &Path, gamepad: Option<usize>, pro_first: bool, alone: bool) -> std::io::Result<usize> {
    let has_pad = |player: &usize| {
        std::fs::read_to_string(dir.join(kept_as(*player, Kind::Pro))).map_or(true, |file| file.contains("<controller>"))
    };
    let connected = if alone { 1 } else { (1..PLAYERS).rev().find(has_pad).map_or(1, |last| last + 1) };
    for player in 0..PLAYERS {
        let file = dir.join(format!("controller{player}.xml"));
        if player >= connected {
            match std::fs::remove_file(file) {
                Err(why) if why.kind() != std::io::ErrorKind::NotFound => return Err(why),
                _ => continue,
            }
        }
        let from = dir.join(if gamepad == Some(player) {
            kept_as(player, Kind::GamePad)
        } else if player == 0 && pro_first {
            FIRST_AS_PRO.to_string()
        } else {
            kept_as(player, Kind::Pro)
        });
        if from.is_file() {
            std::fs::copy(from, file)?;
        }
    }
    Ok(connected)
}

/// Where the first `connected` players sit, for the log, so a report says
/// which way the game started. Cemu gives each Pro Controller the first WPAD
/// channel free, in the order of its files (`InputManager::set_controller`,
/// src/input/InputManager.cpp, v2.6-2), so player 2 is on channel 1 when
/// player 1 is a Pro Controller and on channel 0 when they have the GamePad.
/// Unless told otherwise it is 1 only in the games of `PRO_FIRST`. In Trap
/// Team player 2 is heard all the same (tried 25 December 2026): their buttons were
/// reported dead because only the Wii U's A answers Join Game. With player 2
/// on the GamePad the game doesn't hear them.
pub fn seats_told(gamepad: Option<usize>, connected: usize) -> String {
    let mut channels = 0..;
    let mut seats: Vec<String> = (0..connected)
        .map(|player| match gamepad {
            Some(it) if it == player => format!("player {} on the GamePad", player + 1),
            _ => format!("player {} on WPAD channel {}", player + 1, channels.next().unwrap_or(0)),
        })
        .collect();
    if !gamepad.is_some_and(|it| it < connected) {
        seats.push("nobody on the GamePad".to_string());
    }
    seats.join(", ")
}

fn profile_dir(app: &AppHandle) -> Result<PathBuf, String> {
    Ok(super::install_dir(app)?.join("portable").join("controllerProfiles"))
}

/// Writes a layout where Cemu reads it: the one for every game, or a game's
/// own, which take the same files (the header). Nothing is written before
/// Cemu is installed. Saving any game's own layout on the Controller screen
/// writes it here too, which lasts only until the next game starts and
/// writes its own.
pub fn write(app: &AppHandle, _title_id: &str, players: &[Player]) -> Result<(), String> {
    if !super::install_dir(app)?.join(super::PROGRAM).is_file() {
        return Ok(());
    }
    let players = &friend::as_served(players)[..];
    friend::is_served(players)?;
    let hid = hid_for(players, release::sdl(super::detect_version(app).as_deref()), sdl::hid_pads);
    let ids = |device: &str| crate::pads::usb_ids(device);
    let served = friend::served(players);
    let usable = |player: &Player| reader_for(player, &hid, &ids, &served).is_some();
    let connected = crate::pads::connected();
    let players = stand_in(players, &connected, &usable);
    let readers: Vec<Option<Reader>> = players.iter().map(|player| reader_for(player, &hid, &ids, &served)).collect();
    let told: Vec<String> = players
        .iter()
        .zip(&readers)
        .enumerate()
        .filter(|(_, (player, _))| !player.pad.is_none())
        .map(|(at, (player, reader))| {
            let read = reader.as_ref().map_or("nothing Cemu can read".to_string(), |r| r.names(player).0.to_string());
            // Which players could press anything at all, for a report that
            // one of them did nothing in the game.
            let away = player.pad.waits_to_be_plugged_in() && !connected.iter().any(|pad| pad.device == player.pad.device);
            format!("player {} {} as {read}{}", at + 1, player.pad.device, if away { ", not plugged in" } else { "" })
        })
        .collect();
    crate::omoio_log::line(&format!("Cemu controllers: {}", told.join("; ")));
    let failed = |_| "Couldn't save the controller settings for Cemu.".to_string();
    let dir = profile_dir(app)?;
    write_all(&dir, &players, &readers).map_err(failed)?;
    if let (Some((slot, port)), Some(Some(_))) = (crate::dsu::tilt(), readers.first()) {
        for file in ["controller0.xml".to_string(), kept_as(0, Kind::GamePad)] {
            let file = dir.join(file);
            let profile = std::fs::read_to_string(&file).map_err(failed)?;
            std::fs::write(&file, with_tilt(&profile, slot, port)).map_err(failed)?;
        }
    }
    Ok(())
}

/// Whether nobody can be playing on the controller Cemu has for `player`,
/// counted from 0: an Xbox slot with no pad in it, as `plugged` lists them.
/// The usual layout gives every player a slot, so most games start with
/// three such controllers. With no file it is one a friend had before.
pub fn is_nobodys(app: &AppHandle, player: usize, plugged: &[usize]) -> bool {
    profile_dir(app).is_ok_and(|dir| is_nobodys_in(&dir, player, plugged))
}

fn is_nobodys_in(dir: &Path, player: usize, plugged: &[usize]) -> bool {
    match std::fs::read_to_string(dir.join(format!("controller{player}.xml"))) {
        Ok(file) => {
            let slot = file.split("<uuid>").nth(1).and_then(|rest| rest.split("</uuid>").next());
            let slot = slot.and_then(|slot| slot.trim().parse::<usize>().ok());
            file.contains("<api>XInput</api>") && slot.is_some_and(|slot| !plugged.contains(&slot))
        }
        Err(why) => why.kind() == std::io::ErrorKind::NotFound,
    }
}

/// Writes the friend's Pro Controller where Cemu reads the one for `player`,
/// counted from 0, for a Cemu that is about to be told to (`portal.rs`,
/// `connect_controller`). The host's own players keep their files.
pub fn write_friend(app: &AppHandle, player: usize) -> Result<PathBuf, String> {
    let friend = Player::on(crate::core::pad_layout::Pad::omoio(crate::dsu::FRIEND_SLOT));
    let players = [friend];
    friend::is_served(&players)?;
    let served = friend::served(&players);
    let reader = reader_for(&players[0], &[], &|_| None, &served);
    let file = profile_dir(app)?.join(format!("controller{player}.xml"));
    std::fs::write(&file, profile(Kind::Pro, &players[0], reader.as_ref(), false))
        .map_err(|_| "Couldn't save the controller settings for Cemu.".to_string())?;
    Ok(file)
}

/// What the friend's place in a game plays with, in words for the host, with
/// `gamepad` the player who has the GamePad there (`gamepad_player`).
pub fn friend_plays_with(way: Way, gamepad: Option<usize>) -> String {
    let place = pad_layout::friends_place(way);
    if gamepad == Some(place) {
        format!("Player {} has the Wii U GamePad, without its touch screen.", place + 1)
    } else {
        format!("Player {} has a Wii U Pro Controller.", place + 1)
    }
}

/// Why the friend can't have their place in the game Cemu keeps settings for
/// under `title_id`: Cemu's own profile for the game names a controller for
/// that player, which wins over the file Omoio writes as long as it is there
/// (`InputManager::apply_game_profile` and `load`, input/InputManager.cpp,
/// v2.6). The other players' choices leave the friend alone.
pub fn taken_in_cemu(app: &AppHandle, title_id: &str, way: Way) -> Result<(), String> {
    let place = pad_layout::friends_place(way);
    if names_a_controller(&super::install_dir(app)?, title_id, place) {
        return Err(format!(
            "Player {} has a controller profile of their own in Cemu for this game, so your friend can't have that place. \
             Take it away in Cemu's game profile, then try again.",
            place + 1
        ));
    }
    Ok(())
}

/// The players Cemu's own profile for the game names a controller for, for
/// the log: it wins over the files Omoio wrote (`taken_in_cemu`).
pub fn named_in_cemu(install: &Path, title_id: &str) -> String {
    (0..PLAYERS)
        .filter(|&player| names_a_controller(install, title_id, player))
        .map(|player| format!(", but player {} on a profile picked in Cemu", player + 1))
        .collect()
}

/// Whether it names one that is there for `player`, counted from 0. Cemu's
/// main branch no longer takes over the old .txt profiles (commit 2c609209),
/// so there such a name leaves Omoio's file in place.
pub(super) fn names_a_controller(install: &Path, title_id: &str, player: usize) -> bool {
    let profiles = install.join("portable").join("controllerProfiles");
    let kinds: &[&str] = if super::release::from_main(super::version_in(install).as_deref()) { &["xml"] } else { &["xml", "txt"] };
    super::game_profile::controller(install, title_id, player)
        .is_some_and(|name| kinds.iter().any(|kind| profiles.join(format!("{name}.{kind}")).is_file()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::pad_layout::Pad;
    use std::collections::BTreeMap;

    /// The keyboard as the pad Omoio serves.
    const KEYS_SERVED: Reader = Reader::Dsu { slot: 0, port: 26762, friends: false };

    fn unserved(_: &Pad) -> Option<(u8, u16)> {
        None
    }

    fn xinput(slot: u32) -> Pad {
        Pad {
            device: format!("XInput Pad #{slot}"),
            name: format!("Controller {slot}"),
            handler: "XInput".to_string(),
            family: "xbox".to_string(),
        }
    }

    fn dualsense() -> Pad {
        Pad {
            device: "PS5 Controller 0".to_string(),
            name: "PS5 Controller".to_string(),
            handler: "SDL".to_string(),
            family: "playstation".to_string(),
        }
    }

    fn switch_pro() -> Pad {
        Pad {
            device: "Nintendo Switch Pro Controller 0".to_string(),
            name: "Nintendo Switch Pro Controller".to_string(),
            handler: "SDL".to_string(),
            family: "nintendo".to_string(),
        }
    }

    /// Cemu's SDL pad as sdl.rs finds a DualSense on USB.
    fn sdl_dualsense() -> Reader {
        Reader::Sdl(sdl::Found {
            uuid: "0_030057564c050000e60c000000016800".to_string(),
            by_label: false,
        })
    }

    fn sdl_switch_pro() -> Reader {
        Reader::Sdl(sdl::Found {
            uuid: "0_0300bb977e0500000920000010026803".to_string(),
            by_label: true,
        })
    }

    /// A player's file with their pad read through XInput, as `write` does.
    fn on_xinput(kind: Kind, player: &Player, stick_dpad: bool) -> String {
        profile(kind, player, xinput_slot(&player.pad).map(Reader::XInput).as_ref(), stick_dpad)
    }

    fn entry(mapping: u64, button: u64) -> String {
        format!("<mapping>{mapping}</mapping>\n\t\t\t\t<button>{button}</button>")
    }

    fn id_of(kind: Kind, name: &str) -> u64 {
        let at = WII_U.iter().position(|(_, n)| *n == name).unwrap();
        kind.button_id(at)
    }

    #[test]
    fn button_numbers_follow_each_controllers_own_list() {
        assert_eq!(id_of(Kind::GamePad, "A"), 1);
        assert_eq!(id_of(Kind::GamePad, "Minus"), 10);
        assert_eq!(id_of(Kind::GamePad, "D-pad up"), 11);
        assert_eq!(id_of(Kind::GamePad, "Right stick right"), 24);
        assert_eq!(id_of(Kind::Pro, "Minus"), 10);
        assert_eq!(id_of(Kind::Pro, "D-pad up"), 12, "Home sits before it");
        assert_eq!(id_of(Kind::Pro, "Right stick right"), 25);
    }

    #[test]
    fn player_one_is_the_gamepad_and_the_rest_are_pro_controllers() {
        let one = on_xinput(Kind::for_player(0), &Player::on(xinput(1)), false);
        assert!(one.contains("<type>Wii U GamePad</type>"));
        assert!(one.contains("<api>XInput</api>"));
        assert!(one.contains("<uuid>0</uuid>"));
        assert!(one.contains("<mapping>1</mapping>\n\t\t\t\t<button>13</button>"), "A is the right button");
        assert!(one.contains("<mapping>2</mapping>\n\t\t\t\t<button>12</button>"), "B, which games jump with, is the bottom one");

        let two = on_xinput(Kind::for_player(1), &Player::on(xinput(2)), false);
        assert!(two.contains("<type>Wii U Pro Controller</type>"));
        assert!(two.contains("<uuid>1</uuid>"));
        assert!(two.contains("<display_name>Controller 2</display_name>"));
        assert_eq!(two.matches("<entry>").count(), 24);
    }

    #[test]
    fn a_pads_own_motion_is_the_gamepads_and_the_right_stick_stands_in_without_one() {
        let gamepad = profile(Kind::GamePad, &Player::on(dualsense()), Some(&sdl_dualsense()), false);
        assert!(gamepad.contains(PADS_OWN_MOTION), "{gamepad}");
        let pro = profile(Kind::Pro, &Player::on(dualsense()), Some(&sdl_dualsense()), false);
        assert!(!pro.contains("<motion>"), "{pro}");

        let alone = on_xinput(Kind::GamePad, &Player::on(xinput(1)), false);
        assert!(!alone.contains("<motion>"));
        let both = with_tilt(&alone, 3, 26762);
        assert_eq!(both.matches("<controller>").count(), 2);
        let (first, second) = both.split_once("</controller>").unwrap();
        assert!(alone.starts_with(first), "the pad is as it was: {both}");
        assert!(second.contains("<api>DSUController</api>\n\t\t<uuid>3</uuid>") && second.contains(PADS_OWN_MOTION));
        assert!(!second.contains("<entry>") && second.ends_with("</controller>\n</emulated_controller>\n"), "{second}");
    }

    #[test]
    fn a_changed_layout_moves_the_button() {
        let buttons = BTreeMap::from([
            ("East".to_string(), "South".to_string()),
            ("South".to_string(), "East".to_string()),
        ]);
        let text = on_xinput(Kind::for_player(0), &Player::with_buttons(xinput(1), buttons), false);
        assert!(text.contains("<mapping>1</mapping>\n\t\t\t\t<button>12</button>"), "A now on the bottom button");
    }

    #[test]
    fn guide_is_never_written_for_xinput_since_cemu_cannot_read_it() {
        let buttons = BTreeMap::from([("Start".to_string(), "Guide".to_string())]);
        let text = on_xinput(Kind::for_player(1), &Player::with_buttons(xinput(2), buttons), false);
        assert_eq!(text.matches("<entry>").count(), 23);
    }

    #[test]
    fn a_pad_cemu_cannot_find_leaves_the_player_without_one() {
        // A pad that is not plugged in, or not one SDL's HID drivers take.
        let text = profile(Kind::for_player(1), &Player::on(dualsense()), None, false);
        assert!(text.contains("<type>Wii U Pro Controller</type>"));
        assert!(!text.contains("<controller>"));
    }

    #[test]
    fn every_player_gets_a_file_and_player_one_a_pro_controller_too() {
        let dir = std::env::temp_dir().join(format!("omoio-cemu-pads-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let players: Vec<Player> = (1..=4).map(|slot| Player::on(xinput(slot))).collect();
        let readers: Vec<Option<Reader>> = players.iter().map(|p| xinput_slot(&p.pad).map(Reader::XInput)).collect();
        write_all(&dir, &players, &readers).unwrap();
        for index in 0..PLAYERS {
            assert!(dir.join(format!("controller{index}.xml")).is_file());
        }
        let pro = std::fs::read_to_string(dir.join(FIRST_AS_PRO)).unwrap();
        assert!(pro.contains("<type>Wii U Pro Controller</type>"));
        assert!(pro.contains("<uuid>0</uuid>"), "player 1's own pad");
        // D-pad up, numbered after Home, is taken from the stick, which still
        // steers as a stick too.
        assert!(pro.contains("<mapping>12</mapping>\n\t\t\t\t<button>39</button>"), "d-pad up from the stick: {pro}");
        assert!(pro.contains("<mapping>18</mapping>\n\t\t\t\t<button>39</button>"), "stick up: {pro}");
        assert!(!pro.contains("<button>0</button>"), "the pad's own d-pad has no button: {pro}");
        let gamepad = std::fs::read_to_string(dir.join(kept_as(0, Kind::GamePad))).unwrap();
        assert_eq!(gamepad, std::fs::read_to_string(dir.join("controller0.xml")).unwrap());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_gamepad_goes_to_who_was_chosen_and_the_rest_are_pro_controllers() {
        assert_eq!(gamepad_player(None, false), Some(0), "as before in most games");
        assert_eq!(gamepad_player(None, true), None, "as before in Trap Team");
        assert_eq!(gamepad_player(Some("Player 1"), true), Some(0));
        assert_eq!(gamepad_player(Some("Player 2"), false), Some(1));
        assert_eq!(gamepad_player(Some("Nobody"), false), None);
        assert_eq!(gamepad_player(Some("Player 9"), false), Some(0), "not a choice");

        let dir = scratch("gamepad");
        let players: Vec<Player> = (1..=4).map(|slot| Player::on(xinput(slot))).collect();
        let readers: Vec<Option<Reader>> = players.iter().map(|p| xinput_slot(&p.pad).map(Reader::XInput)).collect();
        write_all(&dir, &players, &readers).unwrap();
        let seated = |gamepad, pro_first| {
            seat_in(&dir, gamepad, pro_first, false).unwrap();
            (0..PLAYERS)
                .map(|player| std::fs::read_to_string(dir.join(format!("controller{player}.xml"))).unwrap())
                .collect::<Vec<_>>()
        };
        let before: Vec<String> = (0..PLAYERS)
            .map(|player| std::fs::read_to_string(dir.join(format!("controller{player}.xml"))).unwrap())
            .collect();
        assert_eq!(seated(Some(0), false), before, "nothing chosen changes nothing");
        let trap_team = seated(None, true);
        assert_eq!(trap_team[0], std::fs::read_to_string(dir.join(FIRST_AS_PRO)).unwrap());
        assert_eq!(trap_team[1..], before[1..]);

        let second = seated(Some(1), false);
        assert!(second[1].contains("<type>Wii U GamePad</type>"));
        assert!(second[1].contains("<uuid>1</uuid>"), "still player 2's own pad");
        for player in [0, 2, 3] {
            assert!(second[player].contains("<type>Wii U Pro Controller</type>"));
        }
        assert!(second[0].contains("<button>0</button>"), "the pad's own d-pad outside Trap Team");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn giants_starts_with_the_gamepad_alone_and_the_next_game_has_everyone_again() {
        let dir = scratch("alone");
        let players: Vec<Player> = (1..=4).map(|slot| Player::on(xinput(slot))).collect();
        let readers: Vec<Option<Reader>> = players.iter().map(|p| xinput_slot(&p.pad).map(Reader::XInput)).collect();
        let connected = || (0..PLAYERS).filter(|n| dir.join(format!("controller{n}.xml")).is_file()).collect::<Vec<_>>();
        write_all(&dir, &players, &readers).unwrap();
        let before = files_in(&dir);

        assert_eq!(seat_in(&dir, Some(0), false, true).unwrap(), 1);
        assert_eq!(connected(), [0]);
        assert!(files_in(&dir)["controller0.xml"].contains("<type>Wii U GamePad</type>"));
        assert_eq!(seat_in(&dir, Some(0), false, true).unwrap(), 1, "already gone is no error");

        write_all(&dir, &players, &readers).unwrap();
        assert_eq!(seat_in(&dir, Some(0), false, false).unwrap(), PLAYERS);
        assert_eq!(files_in(&dir), before);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn an_xbox_slot_with_no_pad_in_it_is_nobodys() {
        let dir = scratch("nobodys");
        let players = [Player::on(xinput(1)), Player::on(xinput(2)), Player::on(Pad::none())];
        let readers: Vec<Option<Reader>> = players.iter().map(|p| xinput_slot(&p.pad).map(Reader::XInput)).collect();
        write_all(&dir, &players, &readers).unwrap();
        assert!(is_nobodys_in(&dir, 1, &[0]));
        assert!(!is_nobodys_in(&dir, 1, &[0, 1]), "a second pad on this PC");
        assert!(!is_nobodys_in(&dir, 0, &[0]));
        assert!(is_nobodys_in(&dir, 3, &[0]), "no file, so no player of the host's");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_last_players_with_no_pad_have_no_controller_and_the_channels_stay() {
        let dir = scratch("nobody");
        let connected = |pads: [Pad; 4], gamepad, pro_first| {
            let players = pads.map(Player::on);
            let readers: Vec<Option<Reader>> = players.iter().map(|p| xinput_slot(&p.pad).map(Reader::XInput)).collect();
            write_all(&dir, &players, &readers).unwrap();
            let connected = seat_in(&dir, gamepad, pro_first, false).unwrap();
            for player in 0..PLAYERS {
                assert_eq!(dir.join(format!("controller{player}.xml")).is_file(), player < connected);
            }
            connected
        };
        let none = Pad::none;
        assert_eq!(connected([xinput(1), none(), none(), none()], Some(0), false), 1);
        assert_eq!(connected([xinput(1), xinput(2), none(), none()], None, true), 2, "Trap Team");
        assert_eq!(connected([xinput(1), none(), xinput(3), none()], Some(0), false), 3, "player 3 keeps their channel");
        assert_eq!(connected([none(), none(), none(), none()], Some(0), false), 1, "player 1 always has theirs");
        // Nothing asks whether a pad is in the slot, so one can come later.
        assert_eq!(connected([xinput(1), xinput(2), xinput(3), xinput(4)], Some(0), false), 4);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_game_for_player_one_alone_is_played_on_the_pad_that_is_plugged_in() {
        let buttons = BTreeMap::from([("East".to_string(), "South".to_string())]);
        let mut players = vec![Player::with_buttons(xinput(1), buttons.clone())];
        players.extend((2..=4).map(|slot| Player::on(xinput(slot))));
        let given = only_player_one(&players, &[xinput(2)]);
        assert_eq!(devices(&given), ["XInput Pad #2", "XInput Pad #1", "XInput Pad #3", "XInput Pad #4"]);
        assert_eq!(given[0].buttons, buttons, "player 1 keeps their own buttons");

        assert_eq!(only_player_one(&players, &[xinput(1), xinput(2)]), players, "player 1's own is there");
        assert_eq!(only_player_one(&players, &[]), players, "nothing to give, and one can come later");
        for chosen in [Pad::none(), Pad::keyboard(), Pad::omoio(0)] {
            let players = vec![Player::on(chosen), Player::on(xinput(2))];
            assert_eq!(only_player_one(&players, &[xinput(2)]), players, "not waiting for a pad");
        }
    }

    #[test]
    fn giants_is_known_by_its_name_and_by_its_ids() {
        assert!(gamepad_only("Skylanders: Giants", None), "a disc image Cemu has never run");
        assert!(gamepad_only("WUD87E51FD0F7F95", Some("0005000010116000")));
        assert!(gamepad_only("", Some("000500001010d700")));
        assert!(!gamepad_only("Skylanders SWAP Force", Some("0005000010140400")));
        assert!(!gamepad_only("Land of Giants", None));
    }

    #[test]
    fn the_log_says_which_channel_each_player_is_on() {
        assert_eq!(
            seats_told(Some(0), 4),
            "player 1 on the GamePad, player 2 on WPAD channel 0, player 3 on WPAD channel 1, player 4 on WPAD channel 2"
        );
        assert_eq!(seats_told(Some(1), 2), "player 1 on WPAD channel 0, player 2 on the GamePad");
        assert_eq!(
            seats_told(None, 2),
            "player 1 on WPAD channel 0, player 2 on WPAD channel 1, nobody on the GamePad"
        );
        assert_eq!(seats_told(Some(0), 1), "player 1 on the GamePad");
        assert_eq!(seats_told(Some(2), 1), "player 1 on WPAD channel 0, nobody on the GamePad");
    }

    #[test]
    fn a_playstation_pad_is_one_of_cemus_sdl_pads_with_buttons_by_place() {
        let text = profile(Kind::for_player(0), &Player::on(dualsense()), Some(&sdl_dualsense()), false);
        assert!(text.contains("<type>Wii U GamePad</type>"));
        assert!(text.contains("<api>SDLController</api>"));
        assert!(text.contains("<uuid>0_030057564c050000e60c000000016800</uuid>"));
        assert!(text.contains("<display_name>PS5 Controller</display_name>"));
        assert!(text.contains(&entry(1, 1)), "A on the right button, Circle: {text}");
        assert!(text.contains(&entry(2, 0)), "B on the bottom one, Cross: {text}");
        assert!(text.contains(&entry(3, 3)), "X on the top one, Triangle: {text}");
        assert!(text.contains(&entry(4, 2)), "Y on the left one, Square: {text}");
        assert!(text.contains(&entry(9, 6)), "Plus on Options: {text}");
        assert!(text.contains(&entry(11, 11)), "d-pad up: {text}");
        assert!(text.contains(&entry(17, 45)), "left stick up, which SDL counts as negative: {text}");
        assert!(text.contains(&entry(18, 39)), "left stick down: {text}");
        assert!(text.contains(&entry(21, 47)), "right stick up: {text}");
        assert!(text.contains(&entry(7, 42)), "ZL on L2: {text}");
        assert_eq!(text.matches("<entry>").count(), 24);
    }

    #[test]
    fn a_switch_pads_buttons_go_by_place_too() {
        // SDL calls the right button A on a Switch pad, so the Wii U's A, on
        // the right, is SDL's A there, and B, at the bottom, SDL's B.
        let text = profile(Kind::for_player(1), &Player::on(switch_pro()), Some(&sdl_switch_pro()), false);
        assert!(text.contains("<type>Wii U Pro Controller</type>"));
        assert!(text.contains("<uuid>0_0300bb977e0500000920000010026803</uuid>"));
        assert!(text.contains(&entry(1, 0)), "A: {text}");
        assert!(text.contains(&entry(2, 1)), "B: {text}");
        assert!(text.contains(&entry(3, 2)), "X, on top: {text}");
        assert!(text.contains(&entry(4, 3)), "Y, on the left: {text}");
    }

    #[test]
    fn a_changed_layout_moves_the_button_on_an_sdl_pad() {
        let buttons = BTreeMap::from([
            ("East".to_string(), "South".to_string()),
            ("South".to_string(), "East".to_string()),
        ]);
        let player = Player::with_buttons(dualsense(), buttons);
        let text = profile(Kind::for_player(0), &player, Some(&sdl_dualsense()), false);
        assert!(text.contains(&entry(1, 0)), "A now on Cross: {text}");
        assert!(text.contains(&entry(2, 1)), "B now on Circle: {text}");
    }

    #[test]
    fn guide_is_written_for_an_sdl_pad_since_cemu_reads_it() {
        let buttons = BTreeMap::from([("Start".to_string(), "Guide".to_string())]);
        let player = Player::with_buttons(dualsense(), buttons);
        let text = profile(Kind::for_player(1), &player, Some(&sdl_dualsense()), false);
        assert_eq!(text.matches("<entry>").count(), 24);
        assert!(text.contains(&entry(9, 5)), "Plus on the PS button: {text}");
    }

    #[test]
    fn a_pads_name_is_kept_as_text() {
        let mut pad = dualsense();
        pad.name = "Pads & <Co>".to_string();
        let text = profile(Kind::for_player(1), &Player::on(pad), Some(&sdl_dualsense()), false);
        assert!(text.contains("<display_name>Pads &amp; &lt;Co&gt;</display_name>"));
    }

    #[test]
    fn trap_team_on_a_playstation_pad_takes_the_d_pad_from_the_stick() {
        let dir = std::env::temp_dir().join(format!("omoio-cemu-sdl-pads-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let players = vec![Player::on(dualsense()), Player::on(xinput(1))];
        let readers = vec![Some(sdl_dualsense()), Some(Reader::XInput(0))];
        write_all(&dir, &players, &readers).unwrap();
        let pro = std::fs::read_to_string(dir.join(FIRST_AS_PRO)).unwrap();
        assert!(pro.contains("<type>Wii U Pro Controller</type>"));
        assert!(pro.contains("<api>SDLController</api>"));
        // D-pad up, numbered after Home, is the stick pushed up, which SDL
        // counts as negative, and the stick still steers as a stick too.
        assert!(pro.contains(&entry(12, 45)), "d-pad up from the stick: {pro}");
        assert!(pro.contains(&entry(18, 45)), "stick up: {pro}");
        assert!(pro.contains(&entry(13, 39)), "d-pad down from the stick: {pro}");
        assert!(!pro.contains("<button>11</button>"), "the pad's own d-pad has no button: {pro}");
        let gamepad = std::fs::read_to_string(dir.join(kept_as(0, Kind::GamePad))).unwrap();
        assert!(gamepad.contains(&entry(11, 11)), "as the GamePad the d-pad is the d-pad: {gamepad}");
        let two = std::fs::read_to_string(dir.join("controller1.xml")).unwrap();
        assert!(two.contains("<api>XInput</api>"), "an Xbox pad beside it stays XInput: {two}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn scratch(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("omoio-cemu-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    fn devices(players: &[Player]) -> Vec<&str> {
        players.iter().map(|p| p.pad.device.as_str()).collect()
    }

    /// A DualSense on USB, as Windows reports it, for sdl.rs to find.
    fn dualsense_hid() -> sdl::HidPad {
        sdl::HidPad {
            vendor: 0x054C,
            product: 0x0CE6,
            version: 0x0100,
            manufacturer: Some("Sony Interactive Entertainment".to_string()),
            product_name: Some("Wireless Controller".to_string()),
            bluetooth: false,
            sdl: Sdl::Two,
        }
    }

    /// What gilrs knows of `dualsense()` while it is plugged in.
    fn dualsense_ids(device: &str) -> Option<(u16, u16, usize)> {
        (device == "PS5 Controller 0").then_some((0x054C, 0x0CE6, 0))
    }

    /// Whether Cemu can use a player's pad, with `hid` the HID devices
    /// plugged in, as `write` asks it.
    fn usable_with(hid: &[sdl::HidPad]) -> impl Fn(&Player) -> bool + '_ {
        move |player| reader_for(player, hid, &dualsense_ids, &unserved).is_some()
    }

    #[test]
    #[cfg_attr(not(windows), ignore = "what is written on Windows")]
    fn a_ps5_pad_through_ds4windows_plays_player_one_as_its_xinput_twin() {
        // Set up while DS4Windows was off, then played with it on: the PS5
        // pad is player 1 and the XInput pad DS4Windows makes of it player 2.
        // DS4Windows can hide the PS5 pad itself, so SDL finds none here.
        let buttons = BTreeMap::from([
            ("East".to_string(), "South".to_string()),
            ("South".to_string(), "East".to_string()),
        ]);
        let mut players = vec![Player::with_buttons(dualsense(), buttons.clone())];
        players.extend((1..=3).map(|slot| Player::on(xinput(slot))));
        let plugged = [xinput(1), dualsense()];
        let usable = usable_with(&[]);
        let cemu = stand_in(&players, &plugged, &usable);
        assert_eq!(devices(&cemu), ["XInput Pad #1", "PS5 Controller 0", "XInput Pad #2", "XInput Pad #3"]);
        assert_eq!(cemu[0].buttons, buttons, "player 1 keeps their own buttons");
        assert!(cemu[1].buttons.is_empty(), "and player 2 theirs");
        assert_eq!(devices(&players)[0], "PS5 Controller 0", "the layout Omoio keeps is untouched");

        let dir = scratch("ds4windows");
        let readers: Vec<Option<Reader>> = cemu.iter().map(|p| reader_for(p, &[], &dualsense_ids, &unserved)).collect();
        write_all(&dir, &cemu, &readers).unwrap();
        let one = std::fs::read_to_string(dir.join("controller0.xml")).unwrap();
        assert!(one.contains("<api>XInput</api>") && one.contains("<uuid>0</uuid>"), "{one}");
        assert!(one.contains(&entry(1, 12)), "A as player 1 set it: {one}");
        let two = std::fs::read_to_string(dir.join("controller1.xml")).unwrap();
        assert!(!two.contains("<controller>"), "the same pad does not drive player 2 too: {two}");
        let pro = std::fs::read_to_string(dir.join(FIRST_AS_PRO)).unwrap();
        assert!(pro.contains("<uuid>0</uuid>"), "Trap Team's player 1 gets it as well: {pro}");
        assert!(pro.contains(&entry(12, 39)), "d-pad from the stick: {pro}");
        assert_eq!(missing(&players, &plugged, &usable), None, "so Play says nothing");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_ps5_pad_cemu_can_find_keeps_player_one() {
        // With SDL pads in Cemu, the PS5 pad is player 1's in Cemu too, and
        // its XInput twin from DS4Windows is not swapped in for it.
        let mut players = vec![Player::on(dualsense())];
        players.extend((1..=3).map(|slot| Player::on(xinput(slot))));
        let plugged = [xinput(1), dualsense()];
        let hid = [dualsense_hid()];
        let usable = usable_with(&hid);
        assert_eq!(stand_in(&players, &plugged, &usable), players);
        assert_eq!(missing(&players, &plugged, &usable), None, "so Play says nothing");
        let reader = reader_for(&players[0], &hid, &dualsense_ids, &unserved);
        assert_eq!(reader, Some(sdl_dualsense()), "and its file names it as an SDL pad");
    }

    #[test]
    fn an_xinput_pad_no_one_has_is_taken_first() {
        let mut players = vec![Player::on(dualsense())];
        players.extend((1..=3).map(|slot| Player::on(xinput(slot))));
        let cemu = stand_in(&players, &[xinput(1), dualsense(), xinput(4)], &usable_with(&[]));
        assert_eq!(devices(&cemu), ["XInput Pad #4", "XInput Pad #1", "XInput Pad #2", "XInput Pad #3"]);
    }

    #[test]
    #[cfg_attr(not(windows), ignore = "what is written on Windows")]
    fn player_one_on_xinput_is_left_alone() {
        let players = vec![Player::on(xinput(2)), Player::on(dualsense())];
        let cemu = stand_in(&players, &[xinput(1), dualsense()], &usable_with(&[]));
        assert_eq!(cemu, players, "even with their own pad not plugged in");
    }

    #[test]
    fn with_no_pad_cemu_can_use_play_says_why_nothing_will_answer() {
        let mut players = vec![Player::on(dualsense())];
        players.extend((1..=3).map(|slot| Player::on(xinput(slot))));
        let usable = usable_with(&[]);
        assert_eq!(stand_in(&players, &[dualsense()], &usable), players);
        let why = missing(&players, &[dualsense()], &usable).expect("player 1 has no pad in Cemu");
        assert!(why.starts_with("Cemu can't use player 1's controller, PS5 Controller,"), "{why}");
        assert!(why.contains("under Controllers"), "{why}");
    }

    #[test]
    #[cfg_attr(not(windows), ignore = "what is written on Windows")]
    fn player_one_on_xinput_is_never_warned_about() {
        // An XInput slot is named in Cemu's file even with nothing in it, so
        // a pad switched on late still plays.
        let players = vec![Player::on(xinput(1)), Player::on(dualsense())];
        assert_eq!(missing(&players, &[], &usable_with(&[])), None);
    }

    fn plugged_dualsense(_: Sdl) -> Vec<sdl::HidPad> {
        vec![dualsense_hid()]
    }

    fn not_looked_for(_: Sdl) -> Vec<sdl::HidPad> {
        panic!("the HID devices were looked at")
    }

    #[test]
    fn only_the_checked_cemu_has_its_sdl_pads_named() {
        let mut players = vec![Player::on(dualsense())];
        players.extend((1..=3).map(|slot| Player::on(xinput(slot))));
        let plugged = [xinput(1), dualsense()];

        // Cemu v2.6, which sdl.rs was read against, plays the PS5 pad itself.
        let hid = hid_for(&players, release::sdl(Some("2.6")), plugged_dualsense);
        assert_eq!(hid, [dualsense_hid()]);
        assert_eq!(stand_in(&players, &plugged, &usable_with(&hid)), players);

        // A later Cemu, built with another SDL, is not told about it: its
        // XInput twin from DS4Windows stands in, ...
        let hid = hid_for(&players, release::sdl(Some("2.7")), plugged_dualsense);
        assert!(hid.is_empty());
        assert_eq!(devices(&stand_in(&players, &plugged, &usable_with(&hid)))[0], "XInput Pad #1");
        // ... and with no XInput pad plugged in, Play says so.
        let why = missing(&players, &[dualsense()], &usable_with(&hid));
        assert!(why.is_some_and(|why| why.contains("PS5 Controller")));

        assert!(hid_for(&players, None, plugged_dualsense).is_empty(), "nor a Cemu of no known version");
    }

    /// A DualSense and a Switch Pro Controller, both over Bluetooth.
    fn wireless_pads(sdl: Sdl) -> Vec<sdl::HidPad> {
        let pro = sdl::HidPad {
            vendor: 0x057E,
            product: 0x2009,
            version: 0x0210,
            manufacturer: Some("Nintendo Co., Ltd.".to_string()),
            product_name: Some("Pro Controller".to_string()),
            bluetooth: true,
            sdl,
        };
        vec![sdl::HidPad { bluetooth: true, sdl, ..dualsense_hid() }, pro]
    }

    #[test]
    fn a_cemu_with_the_other_sdl_finds_wireless_pads_after_an_update_and_after_going_back() {
        let dir = scratch("other-sdl");
        let players = [Player::on(dualsense()), Player::on(switch_pro())];
        let start = |sdl: Sdl| {
            let hid = hid_for(&players, Some(sdl), wireless_pads);
            let readers: Vec<Option<Reader>> = players.iter().map(|p| reader_for(p, &hid, &no_ids, &unserved)).collect();
            write_all(&dir, &players, &readers).unwrap();
            seat_in(&dir, Some(0), false, false).unwrap();
            [0, 1].map(|player| std::fs::read_to_string(dir.join(format!("controller{player}.xml"))).unwrap())
        };
        let before = start(Sdl::Two);
        assert!(before[0].contains("<uuid>0_030057564c050000e60c000000016800</uuid>"), "{}", before[0]);
        assert!(before[1].contains("<uuid>0_0300bb977e0500000920000010026803</uuid>"), "{}", before[1]);
        assert!(before[1].contains(&entry(1, 0)) && before[1].contains(&entry(3, 2)), "A and X by letter: {}", before[1]);

        let updated = start(Sdl::Three);
        assert_eq!(updated[0], before[0].replace("<uuid>0_0300", "<uuid>0_0500"), "nothing else of a PS5 pad's changes");
        assert!(updated[1].contains("<uuid>0_0500bb977e0500000920000010026803</uuid>"), "{}", updated[1]);
        assert!(updated[1].contains(&entry(1, 1)) && updated[1].contains(&entry(3, 3)), "A and X by place: {}", updated[1]);

        assert_eq!(start(Sdl::Two), before, "gone back to the Cemu before");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// gilrs has lost sight of every pad.
    fn no_ids(_device: &str) -> Option<(u16, u16, usize)> {
        None
    }

    #[test]
    fn a_pad_gilrs_has_no_ids_for_is_found_among_the_hid_devices() {
        let hid = [dualsense_hid()];
        let player = Player::on(dualsense());
        assert_eq!(reader_for(&player, &hid, &no_ids, &unserved), Some(sdl_dualsense()), "the same name as through gilrs");
        let mut second = dualsense();
        second.device = "PS5 Controller 1".to_string();
        assert_eq!(reader_for(&Player::on(second), &hid, &no_ids, &unserved), None, "only one is plugged in");
        assert_eq!(reader_for(&player, &[], &no_ids, &unserved), None, "nor when Windows has none either");

        let mut players = vec![Player::on(dualsense())];
        players.extend((1..=3).map(|slot| Player::on(xinput(slot))));
        let usable = |player: &Player| reader_for(player, &hid, &no_ids, &unserved).is_some();
        assert_eq!(stand_in(&players, &[xinput(1)], &usable), players, "player 1 keeps the pad");
        assert_eq!(missing(&players, &[], &usable), None, "and Play says nothing");
    }

    #[test]
    fn player_one_with_no_controller_keeps_none() {
        let players = vec![Player::on(Pad::none()), Player::on(xinput(2))];
        let usable = usable_with(&[]);
        assert_eq!(stand_in(&players, &[xinput(1)], &usable), players);
        assert!(missing(&players, &[xinput(1)], &usable).unwrap().contains("Player 1 has no controller"));
    }

    #[test]
    fn a_switch_pad_gilrs_has_no_ids_for_keeps_its_buttons_by_letter() {
        let pro = sdl::HidPad {
            vendor: 0x057E,
            product: 0x2009,
            version: 0x0210,
            manufacturer: Some("Nintendo Co., Ltd.".to_string()),
            product_name: Some("Pro Controller".to_string()),
            bluetooth: true,
            sdl: Sdl::Two,
        };
        assert_eq!(reader_for(&Player::on(switch_pro()), &[pro], &no_ids, &unserved), Some(sdl_switch_pro()));
    }

    #[test]
    fn a_pad_named_otherwise_is_not_looked_for_by_its_name() {
        let mut pad = dualsense();
        pad.name = "Wireless Controller".to_string();
        pad.device = "Wireless Controller 0".to_string();
        assert_eq!(reader_for(&Player::on(pad), &[dualsense_hid()], &no_ids, &unserved), None);
    }

    #[test]
    #[cfg_attr(not(windows), ignore = "what is written on Windows")]
    fn an_xinput_players_files_are_what_cemu_has_always_been_given() {
        // Every byte, so nothing done for other pads changes an Xbox pad's.
        fn text(kind: &str, controller: u32, entries: &[(u64, u64)]) -> String {
            let entries: String = entries
                .iter()
                .map(|(mapping, button)| {
                    format!("\t\t\t<entry>\n\t\t\t\t<mapping>{mapping}</mapping>\n\t\t\t\t<button>{button}</button>\n\t\t\t</entry>\n")
                })
                .collect();
            format!(
                "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<emulated_controller>\n\t<type>{kind}</type>\n\t<controller>\n\
                 \t\t<api>XInput</api>\n\t\t<uuid>{controller}</uuid>\n\t\t<display_name>Controller {}</display_name>\n\
                 \t\t<mappings>\n{entries}\t\t</mappings>\n\t</controller>\n</emulated_controller>\n",
                controller + 1
            )
        }
        let gamepad = text(
            "Wii U GamePad",
            0,
            &[
                (1, 13), (2, 12), (3, 15), (4, 14), (5, 8), (6, 9), (7, 42), (8, 43), (9, 4), (10, 5), (11, 0), (12, 1),
                (13, 2), (14, 3), (15, 6), (16, 7), (17, 39), (18, 45), (19, 44), (20, 38), (21, 41), (22, 47), (23, 46),
                (24, 40),
            ],
        );
        let pro = text(
            "Wii U Pro Controller",
            1,
            &[
                (1, 13), (2, 12), (3, 15), (4, 14), (5, 8), (6, 9), (7, 42), (8, 43), (9, 4), (10, 5), (12, 0), (13, 1),
                (14, 2), (15, 3), (16, 6), (17, 7), (18, 39), (19, 45), (20, 44), (21, 38), (22, 41), (23, 47), (24, 46),
                (25, 40),
            ],
        );
        let dir = scratch("xinput-bytes");
        let players: Vec<Player> = (1..=4).map(|slot| Player::on(xinput(slot))).collect();
        let readers: Vec<Option<Reader>> = players.iter().map(|p| reader_for(p, &[dualsense_hid()], &no_ids, &unserved)).collect();
        write_all(&dir, &players, &readers).unwrap();
        assert_eq!(std::fs::read_to_string(dir.join("controller0.xml")).unwrap(), gamepad);
        assert_eq!(std::fs::read_to_string(dir.join(kept_as(0, Kind::GamePad))).unwrap(), gamepad);
        assert_eq!(std::fs::read_to_string(dir.join("controller1.xml")).unwrap(), pro);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A US keyboard's codes by scan code, as `MapVirtualKeyExW` gives them,
    /// for the keys these tests use, with Shift as one key and keypad 8 as
    /// the up arrow, as Windows' own lookup has them.
    fn us(scan: u16) -> u32 {
        let Some(&(name, _)) = keys::KEYS.iter().find(|&&(_, s)| s == scan) else {
            return 0;
        };
        if let Some(letter) = name.strip_prefix("Key").or_else(|| name.strip_prefix("Digit")) {
            return u32::from(letter.as_bytes()[0]);
        }
        match name {
            "Space" => 0x20,
            "Enter" | "NumpadEnter" => 0x0D,
            "Backspace" => 0x08,
            "ShiftLeft" | "ShiftRight" => 0x10,
            "Numpad8" | "ArrowUp" => 0x26,
            "ArrowLeft" => 0x25,
            "ArrowRight" => 0x27,
            "ArrowDown" => 0x28,
            _ => 0,
        }
    }

    /// A German keyboard's, with Y and Z the other way round.
    fn german(scan: u16) -> u32 {
        match scan {
            0x15 => u32::from(b'Z'),
            0x2C => u32::from(b'Y'),
            other => us(other),
        }
    }

    fn keyboard_on(layout: fn(u16) -> u32) -> Reader {
        Reader::Keyboard(Keymap::new(&layout))
    }

    #[test]
    fn a_key_is_kept_as_cemu_keeps_a_press_of_it() {
        let us_keys = Keymap::new(&us);
        assert_eq!(us_keys.number("KeyY"), Some(u64::from(b'Y')));
        assert_eq!(us_keys.number("KeyW"), Some(u64::from(b'W')));
        assert_eq!(us_keys.number("Digit1"), Some(u64::from(b'1')));
        let german_keys = Keymap::new(&german);
        assert_eq!(german_keys.number("KeyY"), Some(u64::from(b'Z')), "the key in the US Y's place is Z there");
        assert_eq!(german_keys.number("KeyZ"), Some(u64::from(b'Y')));
        assert_eq!(german_keys.number("KeyW"), Some(u64::from(b'W')));

        assert_eq!(cemu_key("ShiftLeft", 0x2A, &us), Some(160), "left Shift apart from right");
        assert_eq!(cemu_key("ShiftRight", 0x36, &us), Some(161));
        assert_eq!(cemu_key("Numpad8", 0x48, &us), Some(0x68), "as with Num Lock on, not the up arrow");
        assert_eq!(cemu_key("NumpadDecimal", 0x53, &us), Some(0x6E));
        assert_eq!(cemu_key("NumpadEnter", 0xE01C, &us), Some(0x0D), "the keypad's Enter is Enter");
        assert_eq!(cemu_key("CapsLock", 0x3A, &us), None, "a key the layout has no code for");
        assert_eq!(us_keys.number("CapsLock"), None);

        assert_eq!(us_keys.number("MouseMoveUp"), Some(0x26), "the mouse moving is the arrows");
        assert_eq!(us_keys.number("MouseMoveLeft"), Some(0x25));
        assert_eq!(us_keys.number("MouseLeft"), None, "Cemu reads no mouse button");
        assert_eq!(us_keys.number("WheelUp"), None);
    }

    #[cfg(windows)]
    #[test]
    fn windows_gives_the_codes_cemu_keeps() {
        // The same on every keyboard layout.
        assert_eq!(layout_vk(0x39), 0x20, "Space");
        assert_eq!(layout_vk(0x2A), 160, "left Shift");
        assert_eq!(layout_vk(0xE048), u32::from(VK_UP.0), "the up arrow, an extended key");
        assert_eq!(layout_vk(0xE01C), 0x0D, "the keypad's Enter");
    }

    #[test]
    fn a_keyboard_player_one_is_cemus_keyboard_as_the_gamepad() {
        let entries: String = [
            (1, b'E'), (2, b' '), (3, b'K'), (4, b'J'), (5, b'Q'), (6, b'R'), (7, b'F'), (8, b'G'), (9, 0x0D),
            (10, 0x08), (11, b'1'), (12, b'3'), (13, b'4'), (14, b'2'), (15, 160), (16, b'C'), (17, b'W'), (18, b'S'),
            (19, b'A'), (20, b'D'), (21, 0x26), (22, 0x28), (23, 0x25), (24, 0x27),
        ]
        .iter()
        .map(|(mapping, button)| {
            format!("\t\t\t<entry>\n\t\t\t\t<mapping>{mapping}</mapping>\n\t\t\t\t<button>{button}</button>\n\t\t\t</entry>\n")
        })
        .collect();
        let expected = format!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<emulated_controller>\n\t<type>Wii U GamePad</type>\n\t<controller>\n\
             \t\t<api>Keyboard</api>\n\t\t<uuid>keyboard</uuid>\n\t\t<display_name>Keyboard</display_name>\n\
             \t\t<axis>\n\t\t\t<deadzone>0.25</deadzone>\n\t\t\t<range>1</range>\n\t\t</axis>\n\
             \t\t<rotation>\n\t\t\t<deadzone>0.25</deadzone>\n\t\t\t<range>1</range>\n\t\t</rotation>\n\
             \t\t<trigger>\n\t\t\t<deadzone>0.25</deadzone>\n\t\t\t<range>1</range>\n\t\t</trigger>\n\
             \t\t<mappings>\n{entries}\t\t</mappings>\n\t</controller>\n</emulated_controller>\n"
        );
        // The face buttons take J, K and E, beside the mouse buttons Cemu
        // can't read; the right stick is on the arrows; Guide has no key.
        let text = profile(Kind::for_player(0), &Player::on(Pad::keyboard()), Some(&keyboard_on(us)), false);
        assert_eq!(text, expected);
    }

    #[test]
    fn a_keyboard_player_gets_one_key_per_button_the_first_cemu_can_read() {
        let buttons = BTreeMap::from([
            ("West".to_string(), "MouseRight KeyK KeyJ".to_string()),
            ("East".to_string(), "MouseLeft".to_string()),
            ("RS Y+".to_string(), "KeyI MouseMoveUp".to_string()),
        ]);
        let player = Player::with_buttons(Pad::keyboard(), buttons);
        let text = profile(Kind::for_player(1), &player, Some(&keyboard_on(german)), false);
        assert!(text.contains("<type>Wii U Pro Controller</type>"), "{text}");
        assert!(text.contains(&entry(4, u64::from(b'K'))), "Y on K, its first key: {text}");
        assert_eq!(text.matches("<mapping>4</mapping>").count(), 1, "{text}");
        assert!(!text.contains("<mapping>1</mapping>"), "A, on a mouse button alone, is left out: {text}");
        assert!(text.contains(&entry(22, u64::from(b'I'))), "right stick up on I: {text}");
        assert_eq!(text.matches("<entry>").count(), 23, "{text}");
    }

    #[test]
    fn trap_team_on_the_keyboard_takes_the_d_pad_from_w_a_s_d_and_a_pad_beside_it_stays_as_it_was() {
        let dir = scratch("keyboard");
        let players = vec![Player::on(Pad::keyboard()), Player::on(xinput(1))];
        let readers = vec![Some(keyboard_on(us)), Some(Reader::XInput(0))];
        write_all(&dir, &players, &readers).unwrap();
        let pro = std::fs::read_to_string(dir.join(FIRST_AS_PRO)).unwrap();
        assert!(pro.contains("<type>Wii U Pro Controller</type>") && pro.contains("<api>Keyboard</api>"), "{pro}");
        // D-pad up, numbered after Home, is W, the left stick pushed up, and
        // W still pushes the stick too.
        assert!(pro.contains(&entry(12, u64::from(b'W'))), "d-pad up: {pro}");
        assert!(pro.contains(&entry(13, u64::from(b'S'))), "d-pad down: {pro}");
        assert!(pro.contains(&entry(14, u64::from(b'A'))), "d-pad left: {pro}");
        assert!(pro.contains(&entry(15, u64::from(b'D'))), "d-pad right: {pro}");
        assert!(pro.contains(&entry(18, u64::from(b'W'))), "stick up: {pro}");
        assert!(pro.contains(&entry(22, 0x26)), "right stick up on the up arrow: {pro}");
        assert!(!pro.contains(&format!("<button>{}</button>", b'1')), "1 to 4 have no button here: {pro}");
        let gamepad = std::fs::read_to_string(dir.join(kept_as(0, Kind::GamePad))).unwrap();
        assert!(gamepad.contains(&entry(11, u64::from(b'1'))), "as the GamePad the d-pad is 1 to 4: {gamepad}");
        assert_eq!(gamepad, std::fs::read_to_string(dir.join("controller0.xml")).unwrap());

        let two = std::fs::read_to_string(dir.join("controller1.xml")).unwrap();
        let alone = profile(Kind::Pro, &Player::on(xinput(1)), Some(&Reader::XInput(0)), false);
        assert_eq!(two, alone, "player 2's Xbox pad is written as it always was");
        assert!(!two.contains("<axis>"), "{two}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_keyboard_player_one_is_never_stood_in_for_nor_warned_about() {
        let players = vec![Player::on(Pad::keyboard()), Player::on(xinput(2))];
        let usable = usable_with(&[]);
        assert_eq!(stand_in(&players, &[xinput(1), xinput(2)], &usable), players);
        assert_eq!(missing(&players, &[], &usable), None, "with no pad plugged in at all");
        let reader = reader_for(&players[0], &[], &no_ids, &unserved);
        assert!(matches!(reader, Some(Reader::Keyboard(_))), "{reader:?}");
    }

    #[test]
    fn a_keyboard_player_is_cemus_keyboard_while_omoio_serves_no_pad() {
        assert_eq!(crate::dsu::port(crate::dsu::SLOT), None);
        let reader = reader_for(&Player::on(Pad::keyboard()), &[], &no_ids, &unserved);
        assert!(matches!(reader, Some(Reader::Keyboard(_))), "{reader:?}");
    }

    #[test]
    fn a_keyboard_player_one_is_omoios_pad_as_the_gamepad_while_it_is_served() {
        // Every place on the pad's button or stick direction for it: Cross
        // for B at the bottom, Circle for A on the right, Square for Y and
        // Triangle for X, the shoulders and triggers, Options and Share, the
        // d-pad, and the sticks with up positive.
        let entries: String = [
            (1, 13), (2, 14), (3, 12), (4, 15), (5, 10), (6, 11), (7, 8), (8, 9), (9, 3), (10, 0), (11, 4), (12, 6),
            (13, 7), (14, 5), (15, 1), (16, 2), (17, 39), (18, 45), (19, 44), (20, 38), (21, 41), (22, 47), (23, 46),
            (24, 40),
        ]
        .iter()
        .map(|(mapping, button)| {
            format!("\t\t\t<entry>\n\t\t\t\t<mapping>{mapping}</mapping>\n\t\t\t\t<button>{button}</button>\n\t\t\t</entry>\n")
        })
        .collect();
        let expected = format!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<emulated_controller>\n\t<type>Wii U GamePad</type>\n\t<controller>\n\
             \t\t<api>DSUController</api>\n\t\t<uuid>0</uuid>\n\t\t<display_name>Controller 1</display_name>\n\
             \t\t<motion>true</motion>\n\
             \t\t<axis>\n\t\t\t<deadzone>0</deadzone>\n\t\t\t<range>1</range>\n\t\t</axis>\n\
             \t\t<rotation>\n\t\t\t<deadzone>0</deadzone>\n\t\t\t<range>1</range>\n\t\t</rotation>\n\
             \t\t<trigger>\n\t\t\t<deadzone>0.25</deadzone>\n\t\t\t<range>1</range>\n\t\t</trigger>\n\
             \t\t<ip>127.0.0.1</ip>\n\t\t<port>26762</port>\n\
             \t\t<mappings>\n{entries}\t\t</mappings>\n\t</controller>\n</emulated_controller>\n"
        );
        let text = profile(Kind::for_player(0), &Player::on(Pad::keyboard()), Some(&KEYS_SERVED), false);
        assert_eq!(text, expected);
    }

    #[test]
    fn trap_team_on_omoios_pad_takes_the_d_pad_from_the_left_stick_and_a_pad_beside_it_stays() {
        let dir = scratch("dsu");
        let buttons = BTreeMap::from([("Guide".to_string(), "KeyG".to_string()), ("LB".to_string(), String::new())]);
        let players = vec![Player::with_buttons(Pad::keyboard(), buttons), Player::on(xinput(1))];
        let readers = vec![Some(KEYS_SERVED), Some(Reader::XInput(0))];
        write_all(&dir, &players, &readers).unwrap();
        let pro = std::fs::read_to_string(dir.join(FIRST_AS_PRO)).unwrap();
        assert!(pro.contains("<type>Wii U Pro Controller</type>") && pro.contains("<api>DSUController</api>"), "{pro}");
        assert!(pro.contains(&entry(12, 39)), "d-pad up, after Home, is the left stick up: {pro}");
        assert!(pro.contains(&entry(18, 39)), "and the stick still steers: {pro}");
        assert!(!pro.contains("<mapping>5</mapping>"), "L, with no key on it, has no entry: {pro}");
        assert_eq!(pro.matches("<entry>").count(), 23, "{pro}");
        let two = std::fs::read_to_string(dir.join("controller1.xml")).unwrap();
        assert_eq!(two, profile(Kind::Pro, &Player::on(xinput(1)), Some(&Reader::XInput(0)), false));
        let _ = std::fs::remove_dir_all(&dir);
    }

    const HERS: Reader = Reader::Dsu { slot: 1, port: 26762, friends: true };

    /// A friend's file as Cemu gets it, with the `kind` of controller and
    /// each of its buttons with the pad's.
    fn friends_file(kind: &str, motion: bool, slot: u8, entries: &[(u64, u64)]) -> String {
        let entries: String = entries
            .iter()
            .map(|(mapping, button)| {
                format!("\t\t\t<entry>\n\t\t\t\t<mapping>{mapping}</mapping>\n\t\t\t\t<button>{button}</button>\n\t\t\t</entry>\n")
            })
            .collect();
        format!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<emulated_controller>\n\t<type>{kind}</type>\n\t<controller>\n\
             \t\t<api>DSUController</api>\n\t\t<uuid>{slot}</uuid>\n\t\t<display_name>Controller {}</display_name>\n\
             \t\t<motion>{motion}</motion>\n\
             \t\t<axis>\n\t\t\t<deadzone>0.25</deadzone>\n\t\t\t<range>1</range>\n\t\t</axis>\n\
             \t\t<rotation>\n\t\t\t<deadzone>0.25</deadzone>\n\t\t\t<range>1</range>\n\t\t</rotation>\n\
             \t\t<trigger>\n\t\t\t<deadzone>0.25</deadzone>\n\t\t\t<range>1</range>\n\t\t</trigger>\n\
             \t\t<ip>127.0.0.1</ip>\n\t\t<port>26762</port>\n\
             \t\t<mappings>\n{entries}\t\t</mappings>\n\t</controller>\n</emulated_controller>\n",
            slot + 1
        )
    }

    const AS_GAMEPAD: [(u64, u64); 24] = [
        (1, 13), (2, 14), (3, 12), (4, 15), (5, 10), (6, 11), (7, 8), (8, 9), (9, 3), (10, 0), (11, 4), (12, 6), (13, 7),
        (14, 5), (15, 1), (16, 2), (17, 39), (18, 45), (19, 44), (20, 38), (21, 41), (22, 47), (23, 46), (24, 40),
    ];

    /// Every file in `dir`, by its name.
    fn files_in(dir: &Path) -> BTreeMap<String, String> {
        std::fs::read_dir(dir)
            .unwrap()
            .flatten()
            .map(|file| (file.file_name().to_string_lossy().into_owned(), std::fs::read_to_string(file.path()).unwrap()))
            .collect()
    }

    #[test]
    fn a_friend_is_player_two_as_either_controller_and_everything_is_put_back() {
        use crate::core::pad_layout::with_friend;
        let dir = scratch("friend");
        let host: Vec<Player> = (1..=4).map(|slot| Player::on(xinput(slot))).collect();
        let served = |pad: &Pad| pad.omoio_slot().map(|slot| (slot, 26762));
        let write = |players: &[Player]| {
            let readers: Vec<Option<Reader>> = players.iter().map(|p| reader_for(p, &[], &no_ids, &served)).collect();
            write_all(&dir, players, &readers).unwrap();
        };
        write(&host);
        let before = files_in(&dir);

        write(&with_friend(&host, Way::Two, Pad::omoio(1)));
        let with_her = files_in(&dir);
        let pro: Vec<(u64, u64)> =
            AS_GAMEPAD.iter().map(|&(mapping, button)| (if mapping > 10 { mapping + 1 } else { mapping }, button)).collect();
        assert_eq!(with_her["controller1.xml"], friends_file("Wii U Pro Controller", false, 1, &pro));
        assert_eq!(with_her[&kept_as(1, Kind::Pro)], with_her["controller1.xml"]);
        assert_eq!(with_her[&kept_as(1, Kind::GamePad)], friends_file("Wii U GamePad", false, 1, &AS_GAMEPAD));
        let hers = ["controller1.xml".to_string(), kept_as(1, Kind::Pro), kept_as(1, Kind::GamePad)];
        for (name, text) in &before {
            assert_eq!(with_her[name] == *text, !hers.contains(name), "{name}");
        }
        // The game gives player 2 the GamePad, and she has it.
        seat_in(&dir, Some(1), false, false).unwrap();
        assert_eq!(files_in(&dir)["controller1.xml"], with_her[&kept_as(1, Kind::GamePad)]);

        write(&host);
        assert_eq!(files_in(&dir), before);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    #[cfg_attr(not(windows), ignore = "what is written on Windows")]
    fn two_who_take_turns_are_player_one_in_every_file_of_theirs() {
        let dir = scratch("turns");
        let served = |pad: &Pad| pad.omoio_slot().map(|slot| (slot, 26762));
        let players = [Player::on(Pad::omoio(0)), Player::on(xinput(2))];
        let readers: Vec<Option<Reader>> = players.iter().map(|p| reader_for(p, &[], &no_ids, &served)).collect();
        write_all(&dir, &players, &readers).unwrap();
        let files = files_in(&dir);
        assert_eq!(files["controller0.xml"], friends_file("Wii U GamePad", true, 0, &AS_GAMEPAD));
        // Trap Team's player 1 as well, with the d-pad from the stick.
        let pro = &files[FIRST_AS_PRO];
        assert!(pro.contains("<uuid>0</uuid>") && pro.contains(&entry(12, 39)), "{pro}");
        let two = &files["controller1.xml"];
        assert_eq!(*two, profile(Kind::Pro, &players[1], Some(&Reader::XInput(1)), false));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_friend_nobody_serves_has_no_pad_in_cemu() {
        assert_eq!(reader_for(&Player::on(Pad::omoio(1)), &[dualsense_hid()], &no_ids, &unserved), None);
        assert_eq!(HERS.number(&Player::on(Pad::omoio(1)), "South"), Some(14));
        assert_eq!(HERS.number(&Player::on(Pad::omoio(1)), "Guide"), None);
    }

    #[test]
    fn the_host_is_told_what_the_friend_plays_with() {
        assert_eq!(friend_plays_with(Way::Two, Some(0)), "Player 2 has a Wii U Pro Controller.");
        assert_eq!(friend_plays_with(Way::Two, Some(1)), "Player 2 has the Wii U GamePad, without its touch screen.");
        assert_eq!(friend_plays_with(Way::Turns, Some(0)), "Player 1 has the Wii U GamePad, without its touch screen.");
        assert_eq!(friend_plays_with(Way::Turns, None), "Player 1 has a Wii U Pro Controller.");
    }

    #[test]
    fn only_a_profile_cemu_would_load_for_that_player_keeps_the_friend_out() {
        let install = scratch("taken");
        let (own, shipped) = (install.join("portable").join("gameProfiles"), install.join("gameProfiles").join("default"));
        let pads = install.join("portable").join("controllerProfiles");
        for dir in [&own, &shipped, &pads] {
            std::fs::create_dir_all(dir).unwrap();
        }
        let id = "0005000010181f00";
        let taken = |player| names_a_controller(&install, id, player);
        assert!(!taken(1), "no profile at all");
        std::fs::write(shipped.join(format!("{id}.ini")), "[Controller]\ncontroller2 = mine\n").unwrap();
        assert!(!taken(1), "it isn't there, so Cemu keeps Omoio's");
        assert_eq!(named_in_cemu(&install, id), "");
        std::fs::write(pads.join("mine.xml"), "").unwrap();
        assert!(taken(1));
        assert!(!taken(0), "another player's");
        assert_eq!(named_in_cemu(&install, id), ", but player 2 on a profile picked in Cemu");
        // The game's own takes the shipped one's place whole.
        std::fs::write(own.join(format!("{id}.ini")), "[Controller]\ncontroller1 = mine\ncontroller2 =\n").unwrap();
        assert!(taken(0) && !taken(1));
        let _ = std::fs::remove_dir_all(&install);
    }

    #[test]
    fn an_old_txt_profile_counts_only_in_a_cemu_that_reads_it() {
        let install = scratch("old-profile");
        let (own, pads) = (install.join("portable").join("gameProfiles"), install.join("portable").join("controllerProfiles"));
        for dir in [&own, &pads] {
            std::fs::create_dir_all(dir).unwrap();
        }
        let id = "0005000010181f00";
        let program = install.join(super::super::PROGRAM);
        std::fs::create_dir_all(program.parent().unwrap()).unwrap();
        std::fs::write(program, "").unwrap();
        std::fs::write(own.join(format!("{id}.ini")), "[Controller]\ncontroller1 = mine\n").unwrap();
        std::fs::write(pads.join("mine.txt"), "").unwrap();
        let taken_in = |tag: &str| {
            std::fs::write(install.join(super::super::VERSION_FILE), tag).unwrap();
            names_a_controller(&install, id, 0)
        };
        assert!(taken_in("v2.6") && taken_in("v2.6-4"));
        assert!(!taken_in("v2.6-6") && !taken_in("v2.6-7"));
        std::fs::write(pads.join("mine.xml"), "").unwrap();
        assert!(taken_in("v2.6-4") && taken_in("v2.6-7"));
        let _ = std::fs::remove_dir_all(&install);
    }

    #[test]
    fn hid_devices_are_only_looked_at_for_a_pad_gilrs_reads() {
        let players = vec![Player::on(xinput(1)), Player::on(xinput(2))];
        assert!(hid_for(&players, Some(Sdl::Two), not_looked_for).is_empty());
        let later = vec![Player::on(dualsense())];
        assert!(hid_for(&later, None, not_looked_for).is_empty(), "nor for a Cemu it would not name");
    }
}
