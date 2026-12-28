//! RPCS3's side of the controller layout: its per-player profile file.
//!
//! RPCS3 starts out with no pad for anyone. Its own dialog says a real
//! controller is recommended, but nothing happens until someone opens that
//! dialog and picks a handler, and every button in a fresh profile is empty.
//! So plugging in a pad and pressing Play does nothing at all.
//!
//! Omoio keeps the layout itself (core/pad_layout.rs) and writes it here in
//! RPCS3's form. The device name has to be the one RPCS3 will see: a name it
//! cannot find becomes a placeholder rather than binding to whatever is
//! plugged in.
//!
//! - An Xbox pad, or anything else speaking XInput, goes through RPCS3's
//!   XInput handler. It names pads by slot, "XInput Pad #1" to "#4", so the
//!   name is known the moment Windows says a slot is in use. No guessing.
//! - A DualSense, a DualSense Edge or a DualShock 4 goes through RPCS3's own
//!   handler for it, which also names pads by slot: "DualSense Pad #1", "DS4
//!   Pad #1". See `SONY_PADS`.
//! - Anything else, a Switch Pro or an 8BitDo, goes through SDL, under the
//!   name SDL gives it and a number counted from 1. See `sdl_name`.
//!
//! The saved layout names a pad as gilrs does, "PS5 Controller 0", and is
//! shared with Cemu, so it is turned into RPCS3's names here, as the file is
//! written, from the pads plugged in at that moment. A pad that is not
//! plugged in keeps the name the layout has.
//!
//! An XInput slot can be named before anything is in it (RPCS3's
//! `xinput_pad_handler::get_device` takes any of the four), and RPCS3 notices
//! when a pad arrives, so players can wait on the slots a second, third and
//! fourth pad will take. The Sony handlers' slots are the same.
//!
//! What RPCS3 does with each name was read in its source at commit 222754bf,
//! the build (v0.0.43-20247) its releases page gave as the latest on 8 October
//! 2026, and in the SDL it builds with, SDL 3.4 at commit 829a65d.

use super::keyboard::{self, Layout};
use crate::core::files::replace;
use crate::core::keys;
use crate::core::pad_layout::{self, Pad, Player, PLAYERS};
use crate::core::settings::Settings;
use std::collections::BTreeMap;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use tauri::AppHandle;

const SONY: u16 = 0x054C;

/// Sony's pads by USB product id, with the RPCS3 handler that reads each and
/// the name that handler gives a pad before its slot number.
///
/// RPCS3 makes seven slots per handler before looking for a pad
/// (`hid_pad_handler::Init`) and finds a pad's slot by that name alone
/// (`get_hid_device`), so the name is known in advance, as XInput's is. The
/// ids are the handlers' own (`dualsense_pad_handler.cpp`, `SONY_DUALSENSE_ID_0`
/// and `_1`; `ds4_pad_handler.cpp`, `SONY_DS4_ID_0` to `_2`). Windows lists a
/// pad on Bluetooth by the same ids (hidapi's `hid_enumerate`, which RPCS3
/// uses, compares `HidD_GetAttributes`), and both handlers read it there:
/// `dualsense_pad_handler::get_data` takes the Bluetooth report 0x31 and
/// `ds4_pad_handler::check_add_device` reads the bus type.
///
/// A pad found goes in the first empty slot (`check_add_device`), and pads
/// found together go in the order of their Windows device paths
/// (`hid_pad_handler::update_devices` walks a sorted set). So one pad of a
/// kind is always #1; with two, which is #1 cannot be told from here, and the
/// order gilrs lists them in stands in.
const SONY_PADS: [(u16, &str, &str); 5] = [
    (0x0CE6, "DualSense", "DualSense Pad #"),
    (0x0DF2, "DualSense", "DualSense Pad #"),
    (0x05C4, "DualShock 4", "DS4 Pad #"),
    (0x09CC, "DualShock 4", "DS4 Pad #"),
    (0x0BA0, "DualShock 4", "DS4 Pad #"),
];

fn is_sony(handler: &str) -> bool {
    SONY_PADS.iter().any(|(_, sony, _)| *sony == handler)
}

/// Pads one of SDL's own drivers reads, by USB vendor and product id, with
/// the name SDL gives them: `UpdateDeviceIdentity` in SDL_hidapi_switch.c,
/// which an 8BitDo pad in its Switch mode also meets, as it reports itself
/// as a Pro Controller, and `HIDAPI_Driver8BitDo_InitDevice` in
/// SDL_hidapi_8bitdo.c for 8BitDo pads in their D-input mode. Those drivers
/// are on by default on Windows (`SDL_HIDAPI_DEFAULT`), and RPCS3 turns
/// neither off (`sdl_instance::initialize_impl`).
const SDL_NAMES: [(u16, u16, &str); 8] = [
    (0x057E, 0x2009, "Nintendo Switch Pro Controller"),
    (0x2DC8, 0x6000, "8BitDo SF30 Pro"),
    (0x2DC8, 0x6100, "8BitDo SF30 Pro"),
    (0x2DC8, 0x6001, "8BitDo SN30 Pro"),
    (0x2DC8, 0x6101, "8BitDo SN30 Pro"),
    (0x2DC8, 0x6003, "8BitDo Pro 2"),
    (0x2DC8, 0x6006, "8BitDo Pro 2"),
    (0x2DC8, 0x6009, "8BitDo Pro 3"),
];

/// The name RPCS3's SDL handler gives a pad, before its number.
///
/// RPCS3 names an SDL pad `SDL_GetGamepadName` and a number counting the pads
/// of that name so far, from 1 (`sdl_pad_handler::enumerate_devices`). A name
/// it has no pad for gets an empty stand-in (`get_device`, "Adding empty
/// device"), which only a pad plugged in later takes, so a pad there from the
/// start must be named exactly. For a pad one of SDL's own drivers reads,
/// `SDL_GetGamepadName` gives the driver's name: the controller database
/// RPCS3 ships has no mapping for those drivers' pads (none of its Windows
/// entries carries their mark, an `h` in the GUID, in the copy installed on 8
/// October 2026), so SDL makes one named "*"
/// (`SDL_CreateMappingForHIDAPIGamepad`), which means the pad's own name.
/// Any other pad goes by its mapping's name in that database, which gilrs
/// reads too, so gilrs's name stands in for it. One RPCS3 then can't find
/// is told about after the game starts (`unfound`).
/// On Linux, RPCS3's native HID handlers (`DualShock 4`, `DualSense`) replace
/// their `m_controllers` entry on disconnect (`hid_pad_handler.cpp`), leaving
/// the player binding stuck on the old `/dev/hidrawN` path if the pad returns
/// on another node. RPCS3's `SDL` handler updates the bound device in place and
/// matches by name and serial across path changes, while SDL3's HIDAPI PS4/PS5
/// drivers still provide rumble, LED and motion when hidraw is readable.
#[cfg(target_os = "linux")]
const LINUX_SONY_SDL_NAMES: [(u16, &str); 5] = [
    (0x05C4, "PS4 Controller"),
    (0x09CC, "PS4 Controller"),
    (0x0BA0, "PS4 Controller"),
    (0x0CE6, "DualSense Wireless Controller"),
    (0x0DF2, "DualSense Edge Wireless Controller"),
];

fn sdl_name(pad: &Pad, ids: Option<(u16, u16)>) -> String {
    #[cfg(target_os = "linux")]
    if let Some((vendor, product)) = ids.filter(|(vendor, _)| *vendor == SONY) {
        if let Some((_, name)) = LINUX_SONY_SDL_NAMES.iter().find(|(id, _)| *id == product) {
            return (*name).to_string();
        }
    }
    ids.and_then(|ids| SDL_NAMES.iter().find(|(vendor, product, _)| (*vendor, *product) == ids))
        .map_or_else(|| pad.name.clone(), |(.., name)| name.to_string())
}

/// A pad gilrs reads that is plugged in, with its USB vendor and product ids
/// when gilrs knows them.
struct Plugged {
    pad: Pad,
    ids: Option<(u16, u16)>,
}

fn plugged() -> Vec<Plugged> {
    crate::pads::connected()
        .into_iter()
        .filter(|pad| pad.handler == "SDL")
        .map(|pad| {
            let ids = crate::pads::usb_ids(&pad.device).map(|(vendor, product, _)| (vendor, product));
            // On Linux RPCS3's handlers for Sony's pads, and SDL's own
            // drivers, need the pad's hidraw device. Without it the pad is
            // SDL's under the name gilrs has for it too.
            #[cfg(target_os = "linux")]
            let ids = ids.filter(|&(vendor, product)| crate::pads::hidraw_open(vendor, product));
            Plugged { pad, ids }
        })
        .collect()
}

/// RPCS3's handler and device for each pad plugged in, in the same order.
fn rpcs3_names(plugged: &[Plugged]) -> Vec<(&'static str, String)> {
    let kinds: Vec<(&'static str, String)> = plugged
        .iter()
        .map(|p| {
            #[cfg(windows)]
            let sony = p
                .ids
                .filter(|(vendor, _)| *vendor == SONY)
                .and_then(|(_, product)| SONY_PADS.iter().find(|(id, ..)| *id == product));
            #[cfg(target_os = "linux")]
            let sony: Option<&(u16, &str, &str)> = None;
            match sony {
                Some((_, handler, prefix)) => (*handler, prefix.to_string()),
                None => ("SDL", format!("{} ", sdl_name(&p.pad, p.ids))),
            }
        })
        .collect();
    kinds
        .iter()
        .enumerate()
        .map(|(at, (handler, prefix))| {
            let number = kinds[..at].iter().filter(|(_, other)| other == prefix).count() + 1;
            (*handler, format!("{prefix}{number}"))
        })
        .collect()
}

/// What gilrs 0.11.2 calls Sony's pads on Windows, before their number, with
/// the RPCS3 handler and slot name for each: its controller list names the
/// DualSense and the DualSense Edge "PS5 Controller" and every DualShock 4
/// "PS4 Controller" (`SDL_GameControllerDB/gamecontrollerdb.txt`, read 8
/// October 2026).
const SONY_BY_NAME: [(&str, &str, &str); 2] = [
    ("PS5 Controller", "DualSense", "DualSense Pad #"),
    ("PS4 Controller", "DualShock 4", "DS4 Pad #"),
];

/// The handler and device RPCS3 is told a player's pad is. An XInput slot,
/// or a Sony handler's slot read back from RPCS3's file, is RPCS3's own name
/// already.
///
/// A Sony pad not plugged in as the game starts, such as one switched on a
/// moment later, is named from the name the layout keeps, "PS5 Controller
/// 0": its slot exists whether or not a pad is in it, and RPCS3 fills it
/// when one arrives. Any other pad not plugged in keeps the name it has. A
/// layout kept by an earlier Omoio may hold the second listing of an
/// Xbox-style pad from another maker as a player of its own (pads.rs,
/// `connected`), and named so that RPCS3 could find it, that pad would drive
/// two players.
fn rpcs3_pad(pad: &Pad, plugged: &[Plugged]) -> (String, String) {
    // No controller is RPCS3's handler for no pad, "Null", which reports the
    // player's pad as unplugged (`pad_thread::Init`, pad_thread.cpp lines
    // 160 to 213, and the handler's name in pad_config_types.cpp line 11, at
    // 222754bf, read 14 October 2026).
    if pad.is_none() {
        return ("Null".to_string(), String::new());
    }
    if let Some(at) = plugged
        .iter()
        .position(|p| pad.handler == "SDL" && p.pad.device == pad.device)
    {
        let (handler, device) = rpcs3_names(plugged).swap_remove(at);
        return (handler.to_string(), device);
    }
    #[cfg(windows)]
    let away = sony_slot(pad).unwrap_or_else(|| (pad.handler.clone(), pad.device.clone()));
    #[cfg(target_os = "linux")]
    let away = linux_away(pad);
    away
}

/// A pad that isn't plugged in, on Linux. RPCS3 has no XInput handler there,
/// so an empty XInput slot is no pad. Any other is SDL's, which counts the
/// pads of a name from 1 where Omoio counts from 0; one read back from
/// RPCS3's file keeps the name it has there.
#[cfg(target_os = "linux")]
fn linux_away(pad: &Pad) -> (String, String) {
    if pad.is_automatic() || pad.handler == "XInput" {
        return ("Null".to_string(), String::new());
    }
    let ours = pad
        .device
        .strip_prefix(pad.name.as_str())
        .and_then(|rest| rest.strip_prefix(' '))
        .and_then(|number| number.parse::<u32>().ok());
    match ours {
        Some(number) if pad.handler == "SDL" => ("SDL".to_string(), format!("{} {}", pad.name, number + 1)),
        _ => (pad.handler.clone(), pad.device.clone()),
    }
}

/// RPCS3's own slot for a Sony pad, from the name the layout keeps.
fn sony_slot(pad: &Pad) -> Option<(String, String)> {
    let (name, number) = pad.device.rsplit_once(' ').filter(|_| pad.handler == "SDL")?;
    let (_, handler, prefix) = SONY_BY_NAME.iter().find(|(gilrs, ..)| *gilrs == name)?;
    Some((handler.to_string(), format!("{prefix}{}", number.parse::<u32>().ok()? + 1)))
}

/// The players' pads RPCS3 has a slot for whether or not they are plugged in
/// (`rpcs3_pad`), so one switched on during a game plays.
pub fn heard_later(players: &[Player]) -> Vec<Pad> {
    // On Linux RPCS3 has a slot waiting for no pad: an SDL one it has no pad
    // for is taken by whichever of that name comes.
    let slot = |pad: &Pad| {
        if cfg!(windows) {
            pad.handler == "XInput" || sony_slot(pad).is_some()
        } else {
            pad.handler != "XInput" && !pad.is_keyboard() && !pad.is_none() && !pad.is_automatic()
        }
    };
    players.iter().map(|player| player.pad.clone()).filter(slot).collect()
}

/// Why nobody would play as player 1, worded for the person about to press
/// Play. Any pad chosen for them is one RPCS3 waits for, plugged in or not;
/// on Linux an automatic place has to be assigned before Play.
pub fn missing_first_player(players: &[Player]) -> Option<String> {
    let first = players.first()?;
    if first.pad.is_none() {
        return Some(
            "Player 1 has no controller, so the game won't answer anyone as player 1. Choose one for player 1 in Settings, under Controllers."
                .to_string(),
        );
    }
    if cfg!(target_os = "linux") && (first.pad.is_automatic() || first.pad.handler == "XInput") {
        return Some(
            "Player 1 has no controller plugged in, so the game won't answer one plugged in after it starts. Plug in your controller first, or choose Keyboard and mouse for player 1 in Settings, under Controllers."
                .to_string(),
        );
    }
    None
}

/// The pad a player in RPCS3's file is on, as Omoio names it: the pad plugged
/// in that would be written as this device, else the device itself, waiting
/// for its pad as an XInput slot does.
fn omoio_pad(handler: &str, device: &str, plugged: &[Plugged]) -> Pad {
    if let Some(at) = rpcs3_names(plugged)
        .iter()
        .position(|(h, d)| *h == handler && d == device)
    {
        return plugged[at].pad.clone();
    }
    let family = match handler {
        "XInput" => "xbox",
        sony if is_sony(sony) => "playstation",
        _ => "generic",
    };
    Pad {
        name: display_name(handler, device),
        family: family.to_string(),
        device: device.to_string(),
        handler: handler.to_string(),
    }
}

/// Each PS3 input by RPCS3's name for it, which is also its key in the file,
/// and the place it sits on a pad. In the order RPCS3's own dialog lists them.
const PS3: [(&str, &str); 25] = [
    ("Cross", "South"),
    ("Circle", "East"),
    ("Square", "West"),
    ("Triangle", "North"),
    ("Up", "Up"),
    ("Down", "Down"),
    ("Left", "Left"),
    ("Right", "Right"),
    ("L1", "LB"),
    ("L2", "LT"),
    ("L3", "LS"),
    ("R1", "RB"),
    ("R2", "RT"),
    ("R3", "RS"),
    ("Start", "Start"),
    ("Select", "Back"),
    ("PS Button", "Guide"),
    ("Left Stick Left", "LS X-"),
    ("Left Stick Right", "LS X+"),
    ("Left Stick Up", "LS Y+"),
    ("Left Stick Down", "LS Y-"),
    ("Right Stick Left", "RS X-"),
    ("Right Stick Right", "RS X+"),
    ("Right Stick Up", "RS Y+"),
    ("Right Stick Down", "RS Y-"),
];

/// What the Controller screen calls each place for the PS3.
pub const BUTTON_NAMES: [(&str, &str); 25] = [
    ("South", "Cross"),
    ("East", "Circle"),
    ("West", "Square"),
    ("North", "Triangle"),
    ("LB", "L1"),
    ("RB", "R1"),
    ("LT", "L2"),
    ("RT", "R2"),
    ("LS", "L3"),
    ("RS", "R3"),
    ("Up", "D-pad up"),
    ("Down", "D-pad down"),
    ("Left", "D-pad left"),
    ("Right", "D-pad right"),
    ("Back", "Select"),
    ("Start", "Start"),
    ("Guide", "PS button"),
    ("LS Y+", "Left stick up"),
    ("LS Y-", "Left stick down"),
    ("LS X-", "Left stick left"),
    ("LS X+", "Left stick right"),
    ("RS Y+", "Right stick up"),
    ("RS Y-", "Right stick down"),
    ("RS X-", "Right stick left"),
    ("RS X+", "Right stick right"),
];

/// SDL names the face buttons by where they sit; XInput by what is printed on
/// them. Everything else is spelled the same by both.
const FACE: [(&str, &str); 4] = [("South", "A"), ("East", "B"), ("West", "X"), ("North", "Y")];

/// The DualSense and DualShock 4 handlers name buttons as a PlayStation pad
/// is marked (`button_list` in dualsense_pad_handler.cpp and
/// ds4_pad_handler.cpp). The d-pad and the sticks' directions are spelled as
/// SDL spells them. The DualSense handler's own "LB" and "RB" are the Edge's
/// back buttons, not L1 and R1, so no other place passes through by its SDL
/// name.
const PLAYSTATION: [(&str, &str); 13] = [
    ("South", "Cross"),
    ("East", "Circle"),
    ("West", "Square"),
    ("North", "Triangle"),
    ("LB", "L1"),
    ("RB", "R1"),
    ("LT", "L2"),
    ("RT", "R2"),
    ("LS", "L3"),
    ("RS", "R3"),
    ("Back", "Share"),
    ("Start", "Options"),
    ("Guide", "PS Button"),
];

/// The places a handler names otherwise than SDL does, with its names.
fn renamed(handler: &str) -> &'static [(&'static str, &'static str)] {
    match handler {
        "XInput" => &FACE,
        sony if is_sony(sony) => &PLAYSTATION,
        _ => &[],
    }
}

fn to_handler(input: &str, handler: &str) -> String {
    renamed(handler)
        .iter()
        .find(|(place, _)| *place == input)
        .map_or(input, |(_, name)| name)
        .to_string()
}

/// A handler's own name that is spelled like a place it names otherwise,
/// such as the DualSense handler's "LB", is not that place, and comes back
/// empty.
fn from_handler(input: &str, handler: &str) -> String {
    let renamed = renamed(handler);
    if let Some((place, _)) = renamed.iter().find(|(_, name)| *name == input) {
        return place.to_string();
    }
    if renamed.iter().any(|(place, _)| *place == input) {
        return String::new();
    }
    input.to_string()
}

/// What the interface calls a pad. RPCS3's own names are "XInput Pad #2",
/// "DualSense Pad #1", or an SDL name with an index on the end.
fn display_name(handler: &str, device: &str) -> String {
    match handler {
        "XInput" => {
            let slot = device.rsplit('#').next().unwrap_or("1");
            format!("Controller {slot}")
        }
        sony if is_sony(sony) => sony.to_string(),
        _ => device
            .trim_end_matches(|c: char| c.is_ascii_digit())
            .trim_end()
            .to_string(),
    }
}

/// Where RPCS3 keeps its controller setups, in a folder for every game and
/// one for each game with its own.
fn setups(app: &AppHandle) -> Result<PathBuf, String> {
    Ok(super::config_dir(&super::install_dir(app)?).join("input_configs"))
}

/// The file Omoio writes among them. An empty `title_id` is the profile that
/// applies to every game; a title id is that game's own.
fn profile_path(setups: &Path, title_id: &str) -> PathBuf {
    setups.join(if title_id.is_empty() { "global" } else { title_id }).join("Default.yml")
}

/// An empty file is what RPCS3 itself writes for an untouched profile, so it
/// counts as no profile.
fn is_blank(profile: &Path) -> bool {
    std::fs::read(profile).is_ok_and(|bytes| bytes.trim_ascii().is_empty())
}

fn read_profile(profile: &Path) -> Option<String> {
    std::fs::read_to_string(profile).ok().filter(|text| !text.trim().is_empty())
}

/// The file RPCS3 reads the controllers of `title_id` from: the game's own,
/// else the setup picked in RPCS3 for the game, else the one picked for every
/// game, else `Default` (`pad_thread::Init`, pad_thread.cpp lines 135 to 145,
/// `cfg_input::load`, pad_config.cpp lines 302 to 349, and
/// `cfg_input_configurations`, pad_config.h lines 239 to 250, RPCS3/rpcs3
/// master, read 24 December 2026). An empty one of the game's own would leave
/// it on RPCS3's keyboard player alone, so it goes before a game starts
/// (`free_ps_button`) and is passed over here.
fn played_from(setups: &Path, title_id: &str) -> PathBuf {
    let own = profile_path(setups, title_id);
    if !title_id.is_empty() && own.is_file() && !is_blank(&own) {
        return own;
    }
    let picks = std::fs::read_to_string(setups.join("active_input_configurations.yml")).unwrap_or_default();
    let pick = |scope: &str| read_value(&picks, scope).filter(|name| !name.is_empty());
    pick(title_id)
        .or_else(|| pick("global"))
        .map(|name| setups.join("global").join(format!("{name}.yml")))
        .filter(|picked| picked.is_file())
        .unwrap_or_else(|| profile_path(setups, ""))
}

/// Whether RPCS3 plays this game on a setup made in RPCS3, which Omoio
/// doesn't write. `kept` is whether Omoio keeps a layout of the game's own,
/// which is in the game's own file by the time it starts.
fn made_in_rpcs3(setups: &Path, title_id: &str, kept: bool) -> bool {
    !kept && played_from(setups, title_id) != profile_path(setups, "")
}

/// `made_in_rpcs3` as things are now.
pub fn plays_on_rpcs3s_own(app: &AppHandle, title_id: &str) -> bool {
    setups(app).is_ok_and(|setups| made_in_rpcs3(&setups, title_id, crate::controllers::keeps(app, title_id)))
}

/// What a copy of a setup made in RPCS3 is called after its own name: the one
/// as it was before the game now on, and the ones Omoio's layout took the
/// place of, which are numbered. RPCS3 lists only names ending in ".yml"
/// (`pad_settings_dialog`, pad_settings_dialog.cpp line 305).
const BEFORE_PLAY: &str = ".before-play";
const BEFORE_OMOIO: &str = ".before-omoio-";

fn beside(profile: &Path, ending: &str) -> PathBuf {
    let mut name = profile.file_name().unwrap_or_default().to_os_string();
    name.push(ending);
    profile.with_file_name(name)
}

/// A setup as the player has it: with the PS button Omoio took off for a game
/// back on, for each player whose handler and PS button are still as Omoio
/// left them. Whatever else was changed in RPCS3 meanwhile stays.
fn as_made(profile: &Path) -> std::io::Result<String> {
    let now = std::fs::read_to_string(profile)?;
    let Ok(before) = std::fs::read_to_string(beside(profile, BEFORE_PLAY)) else {
        return Ok(now);
    };
    let mut made = BTreeMap::new();
    with_ps_buttons(&before, |player, handler, on| {
        made.insert((player.to_string(), handler.to_string()), on.to_string());
        None
    });
    Ok(with_ps_buttons(&now, |player, handler, on| {
        let made = made.get(&(player.to_string(), handler.to_string()))?;
        let left = |wholly| left_on_ps_button(made.trim_matches('"'), handler, wholly);
        [left(false), left(true)].iter().any(|left| left == on.trim_matches('"')).then(|| made.clone())
    }))
}

/// Every setup a game has without its PS button, each with its copy.
fn left_changed(setups: &Path) -> Vec<(PathBuf, PathBuf)> {
    let folders = std::fs::read_dir(setups).into_iter().flatten().flatten();
    folders
        .filter_map(|folder| std::fs::read_dir(folder.path()).ok())
        .flatten()
        .flatten()
        .filter_map(|file| {
            let name = file.file_name();
            let name = name.to_str()?.strip_suffix(BEFORE_PLAY)?;
            Some((file.path().with_file_name(name), file.path()))
        })
        .collect()
}

/// Puts the PS button back on every setup made in RPCS3 that a game had
/// without it. One that can't be written now is left for the next time.
fn give_back(setups: &Path) {
    for (profile, copy) in left_changed(setups) {
        let done = match as_made(&profile) {
            Ok(text) => replace(&profile, text),
            // Removed in RPCS3 meanwhile.
            Err(e) if e.kind() == ErrorKind::NotFound => Ok(()),
            Err(e) => Err(e),
        };
        if done.is_ok() {
            let _ = std::fs::remove_file(copy);
        }
    }
}

/// `give_back` once a game has ended, and as Omoio starts, for one it was
/// ended with. Not under an RPCS3 still running; the next game's start does
/// it then.
pub fn give_back_setups(app: &AppHandle) {
    if let (Ok(setups), Ok(exe)) = (setups(app), super::exe_path(app)) {
        if !left_changed(&setups).is_empty() && !super::running(&exe) {
            give_back(&setups);
        }
    }
}

/// Keeps a copy of a setup beside it, before Omoio's layout takes its place.
fn keep_copy(profile: &Path) -> std::io::Result<()> {
    let text = match as_made(profile) {
        Ok(text) if !text.trim().is_empty() => text,
        Err(e) if e.kind() != ErrorKind::NotFound => return Err(e),
        _ => return Ok(()),
    };
    let mut number = 1;
    loop {
        let copy = beside(profile, &format!("{BEFORE_OMOIO}{number}"));
        match std::fs::read_to_string(&copy) {
            Ok(held) if held == text => return Ok(()),
            Ok(_) => number += 1,
            Err(e) if e.kind() == ErrorKind::NotFound => return replace(&copy, text),
            Err(e) => return Err(e),
        }
    }
}

/// `keep_copy` of the game's own setup, before a first layout of Omoio's for
/// the game is written there.
pub fn keep_setup(app: &AppHandle, title_id: &str) -> Result<(), String> {
    keep_copy(&profile_path(&setups(app)?, title_id)).map_err(|_| "Couldn't save the controller settings.".to_string())
}

/// Reads one `Key: value` out of the profile.
///
/// The file is ours: we write it, RPCS3 rewrites it in the same shape, and the
/// values are short strings. A YAML parser would be a dependency for a few
/// dozen lines of flat key-value.
fn read_value(text: &str, key: &str) -> Option<String> {
    text.lines()
        .map(str::trim)
        .find(|line| line.starts_with(key) && line[key.len()..].starts_with(':'))
        .map(|line| line[key.len() + 1..].trim().trim_matches('"').to_string())
}

/// Each player's part of a profile, by number, empty for a player the file
/// leaves out.
fn sections(text: &str) -> Vec<String> {
    let mut sections = vec![String::new(); PLAYERS];
    let mut current: Option<usize> = None;
    for line in text.lines() {
        if let Some(number) = line
            .strip_prefix("Player ")
            .and_then(|rest| rest.trim_end().strip_suffix(" Input:"))
        {
            current = number
                .trim()
                .parse::<usize>()
                .ok()
                .filter(|n| (1..=PLAYERS).contains(n))
                .map(|n| n - 1);
            continue;
        }
        // Any other line at the left edge starts something that is not a
        // player.
        if !line.starts_with(' ') {
            current = None;
        }
        if let Some(at) = current {
            sections[at].push_str(line);
            sections[at].push('\n');
        }
    }
    sections
}

/// A player's handler and device in a profile, when the file names both.
fn handler_and_device(section: &str) -> Option<(String, String)> {
    let handler = read_value(section, "Handler")?;
    let device = read_value(section, "Device").filter(|d| !d.is_empty())?;
    Some((handler, device))
}

/// The players in a profile, by number, on the pads Omoio knows them by, with
/// `plugged` the pads gilrs reads that are plugged in. A player the file
/// leaves out, or gives a handler Omoio does not write, comes back as `None`.
fn parse_players(text: &str, plugged: &[Plugged]) -> Vec<Option<Player>> {
    sections(text)
        .iter()
        .map(|section| {
            if read_value(section, "Handler").as_deref() == Some("Null") {
                return Some(Player::on(Pad::none()));
            }
            let (handler, device) = handler_and_device(section)?;
            if handler != "XInput" && handler != "SDL" && !is_sony(&handler) {
                return None;
            }
            let buttons: BTreeMap<String, String> = PS3
                .iter()
                .filter_map(|(key, place)| {
                    read_value(section, key).map(|found| (place.to_string(), from_handler(&found, &handler)))
                })
                .collect();
            Some(Player::with_buttons(omoio_pad(&handler, &device, plugged), buttons))
        })
        .collect()
}

/// The file RPCS3 reads, with `plugged` the pads gilrs reads that are plugged
/// in, for naming them as RPCS3 does, and `layout` the keyboard layout a
/// keyboard player's keys are named on. Every button is written, not just the
/// ones that differ, because a fresh profile has them all empty. Leaving one
/// out means leaving it unbound.
fn profile_text(players: &[Player], plugged: &[Plugged], layout: &Layout) -> String {
    let mut out = String::new();
    for (at, player) in players.iter().enumerate().take(PLAYERS) {
        if player.pad.is_keyboard() {
            out.push_str(&keyboard_player(at + 1, player, layout));
            continue;
        }
        let (handler, device) = rpcs3_pad(&player.pad, plugged);
        out.push_str(&format!("Player {} Input:\n", at + 1));
        out.push_str(&format!("  Handler: {handler}\n"));
        out.push_str(&format!("  Device: {}\n", quoted(&device)));
        out.push_str("  Buddy Device: \"\"\n");
        out.push_str("  Config:\n");
        for (key, place) in PS3 {
            out.push_str(&format!(
                "    {key}: {}\n",
                quoted(&to_handler(player.input(place), &handler))
            ));
        }
        // A profile's deadzone defaults to zero rather than to the handler's,
        // and at zero a worn stick drifts. These are the handlers' own
        // numbers: SDL's from its init_config, XInput's the constants in
        // Microsoft's XInput.h, and the DualSense and DualShock 4 handlers'
        // from theirs, 40 on a stick that counts to 255 (`init_config` in
        // dualsense_pad_handler.cpp and ds4_pad_handler.cpp at 222754bf).
        let (left, right) = match handler.as_str() {
            "XInput" => (7849, 8689),
            sony if is_sony(sony) => (40, 40),
            _ => (8000, 8000),
        };
        out.push_str(&format!("    Left Stick Deadzone: {left}\n"));
        out.push_str(&format!("    Right Stick Deadzone: {right}\n"));
    }
    out
}

/// RPCS3's own mouse speed for its keyboard pad, X and Y (`cfg_pad`,
/// pad_config.h lines 147 to 150): how far the stick turns as soon as the
/// mouse moves, out of 255 to its edge, and how much further for each pixel
/// moved, in hundredths (`keyboard_pad_handler::mouseMoveEvent`,
/// keyboard_pad_handler.cpp lines 680 to 734).
const MOUSE_DEADZONE: (u32, u32) = (60, 60);
const MOUSE_ACCELERATION: (u32, u32) = (200, 250);

/// RPCS3's own mouse speed with a player's, in percent. Only the
/// acceleration is scaled: the deadzone is where the stick starts as soon as
/// the mouse moves at all, there to get past a game's own deadzone, and
/// lowered with the speed it would make small moves do nothing.
fn mouse_speed(percent: u32) -> [(&'static str, u32); 4] {
    let (slowest, fastest) = keys::MOUSE_RANGE;
    let percent = percent.clamp(slowest, fastest);
    let scaled = |own: u32| (own * percent + 50) / 100;
    [
        ("Mouse Deadzone X Axis", MOUSE_DEADZONE.0),
        ("Mouse Deadzone Y Axis", MOUSE_DEADZONE.1),
        ("Mouse Acceleration X Axis", scaled(MOUSE_ACCELERATION.0)),
        ("Mouse Acceleration Y Axis", scaled(MOUSE_ACCELERATION.1)),
    ]
}

/// A keyboard-and-mouse player, `number` counted from 1, as RPCS3's keyboard
/// pad reads one (RPCS3 build 0.0.43-20344, read 20 October 2026).
///
/// The handler takes a player only when the device is "Keyboard"
/// (`keyboard_pad_handler::bindPadToDevice`, keyboard_pad_handler.cpp lines
/// 1043 to 1045; `pad::keyboard_device_name`, pad_config.h line 12). Every
/// button is written, the PS button too, empty as RPCS3 writes a button with
/// nothing on it: a button left out takes the handler's own key
/// (`pad_thread::Init`, pad_thread.cpp lines 142 to 153, reloads the profile
/// over `init_config`'s keys), and its own for the PS button is Backspace,
/// Omoio's Select (`init_config`, keyboard_pad_handler.cpp line 47).
///
/// The mouse turns the stick by how far it moved since its last move
/// (Relative, lines 650 to 661). The handler also reads the lerp factors,
/// which at RPCS3's own 100 move a stick or button the moment its key goes
/// down (pad_config.h lines 152 to 155; keyboard_pad_handler.cpp lines 199
/// to 208, 361 to 367 and 1059 to 1062). Anything else it reads is RPCS3's
/// own default whether written or not. The stick deadzones a pad's profile
/// has are left out: the keyboard pad's `process` (lines 1183 to 1387)
/// never reads them.
fn keyboard_player(number: usize, player: &Player, layout: &Layout) -> String {
    let mut out = format!("Player {number} Input:\n");
    out.push_str("  Handler: Keyboard\n");
    out.push_str("  Device: \"Keyboard\"\n");
    out.push_str("  Buddy Device: \"\"\n");
    out.push_str("  Config:\n");
    for (key, place) in PS3 {
        let names = keyboard::button(player.keys(place), layout);
        out.push_str(&format!("    {key}: {}\n", quoted(&names)));
    }
    out.push_str("    Mouse Movement Mode: Relative\n");
    for (key, value) in mouse_speed(player.mouse) {
        out.push_str(&format!("    {key}: {value}\n"));
    }
    for key in ["Left Stick Lerp Factor", "Right Stick Lerp Factor", "Analog Button Lerp Factor", "Trigger Lerp Factor"] {
        out.push_str(&format!("    {key}: 100\n"));
    }
    out
}

/// A name can hold anything the hardware reports, including a colon, which
/// would end the key early.
fn quoted(value: &str) -> String {
    format!("\"{}\"", value.replace('\\', "\\\\").replace('"', "\\\""))
}

/// Whether RPCS3 can be told of this player. A place that waits for a pad is
/// written as no pad (`rpcs3_pad`), so it never costs the others theirs.
fn usable(player: &Player) -> bool {
    let pad = &player.pad;
    let handler = pad.handler.as_str();
    pad.is_none()
        || pad.is_keyboard()
        || (cfg!(target_os = "linux") && pad.is_automatic())
        || (!pad.device.is_empty() && (handler == "XInput" || handler == "SDL" || is_sony(handler)))
}

/// Writes the players' layout where RPCS3 reads it, for every game or for one.
pub fn write(app: &AppHandle, title_id: &str, players: &[Player]) -> Result<(), String> {
    if !players.iter().all(usable) {
        return Err("Couldn't save the controller settings.".to_string());
    }
    replace(&profile_path(&setups(app)?, title_id), profile_text(players, &plugged(), &keyboard::layout_now()))
        .map_err(|_| "Couldn't save the controller settings.".to_string())
}

/// Takes the PS button off the pads in the profile RPCS3 reads for `title_id`
/// (`cfg_input::load`, pad_config.cpp lines 130 to 158): off Guide, and Start
/// with Back, before every game, and with `wholly` off any button a player
/// gave it, for a game with a toy whose menu opens on Guide and for any game
/// with a friend in it. RPCS3 opens its own Home menu on any press bound to
/// "PS Button" while a game runs (`pad_thread::operator()`,
/// rpcs3/Input/pad_thread.cpp lines 701
/// to 742, RPCS3/rpcs3 10714e5, read 9 December 2026), and opening it tells
/// the game the system menu is open (`send_open_home_menu_cmds`, line 977), so
/// the one press opened Omoio's menu and paused the game under RPCS3's
/// (lunmunman's log, Giants, December 2026).
///
/// Every game, because View and Menu held together, which take any game to
/// Big Picture, opened RPCS3's Home menu too, and the game came back under it
/// (Giants and Trap Team with Omoio's menu on another button, RPCS3
/// 0.0.44-20783, 23 and 24 December 2026). Why isn't known: RPCS3's log had
/// the button on Guide alone, and Windows reported no Guide. With nothing on
/// it, Trap Team came back clear each time.
///
/// RPCS3 has no setting to keep its Home menu shut (`cfg_root`,
/// Emu/system_config.h, has only "Pause Emulation During Home Menu"), so the
/// button is left with nothing on it, as RPCS3 itself writes one. A PS3 game
/// has no use of its own for the PS button: on a PS3 it opens the system's
/// menu. Shift+F10 still opens RPCS3's, and so does another button the player
/// gave it. A keyboard player's keys are left as they are, as Omoio's menu
/// opens on its own key. Before every game Omoio's layout is written afresh
/// (controllers.rs, `before_launch`), so what a player chose is back for the
/// next one. A setup made in RPCS3 gets its button back after the game
/// (`give_back`).
pub fn leave_ps_button_to_omoio(app: &AppHandle, title_id: &str, wholly: bool) {
    let Ok(setups) = setups(app) else {
        return;
    };
    let kept = crate::controllers::keeps(app, title_id);
    if made_in_rpcs3(&setups, title_id, kept) {
        crate::omoio_log::line(&format!("RPCS3: {title_id} plays on a controller setup made in RPCS3, not on Omoio's"));
    }
    free_ps_button(&setups, title_id, kept, wholly);
}

fn free_ps_button(setups: &Path, title_id: &str, kept: bool, wholly: bool) {
    let own = profile_path(setups, title_id);
    if !title_id.is_empty() && is_blank(&own) {
        let _ = std::fs::remove_file(own);
    }
    give_back(setups);
    let played = played_from(setups, title_id);
    let Some(text) = read_profile(&played) else {
        return;
    };
    let updated = without_ps_button(&text, wholly);
    if updated == text {
        return;
    }
    // Omoio writes its own afresh before every game. One made in RPCS3 is
    // changed only with a copy there to put back.
    if played != profile_path(setups, if kept { title_id } else { "" }) {
        let copy = beside(&played, BEFORE_PLAY);
        if copy.exists() || replace(&copy, &text).is_err() {
            return;
        }
    }
    let _ = replace(&played, updated);
}

/// What stays on a player's PS button, `on` as RPCS3 writes it: bindings with
/// a comma between, each one button or several held together with "&"
/// (`cfg_pad::get_combos`, pad_config.cpp). RPCS3's own default is Guide, or
/// Start with Back, spelled as the handler does (`init_config` in
/// xinput_pad_handler.cpp, sdl_pad_handler.cpp and dualsense_pad_handler.cpp,
/// master, read 24 December 2026). Both are Omoio's, and any other stays
/// unless `wholly`.
fn left_on_ps_button(on: &str, handler: &str, wholly: bool) -> String {
    if handler == "Keyboard" {
        return on.to_string();
    }
    if wholly {
        return String::new();
    }
    let omoios = |binding: &str| {
        let mut held: Vec<String> = binding.split('&').map(|button| from_handler(button, handler)).collect();
        held.sort();
        held == ["Guide"] || held == ["Back", "Start"]
    };
    on.split(',').filter(|binding| !omoios(binding)).collect::<Vec<_>>().join(",")
}

/// `profile` with the PS button each player plays with changed to what `put`
/// gives for the player, the handler and what is on it, or left alone. That
/// is the first one after the player's handler: RPCS3 keeps those of the
/// handlers the player isn't on further down, indented deeper, under "Saved
/// Configurations" (`cfg_player`, pad_config.h, master, read 24 December
/// 2026). Every line keeps its own indentation and ending.
fn with_ps_buttons(profile: &str, mut put: impl FnMut(&str, &str, &str) -> Option<String>) -> String {
    let (mut player, mut handler, mut to_come) = ("", "", false);
    let mut changed = String::with_capacity(profile.len());
    for line in profile.split_inclusive('\n') {
        let words = line.trim();
        if words.ends_with(" Input:") {
            player = words;
        } else if let Some(named) = words.strip_prefix("Handler:") {
            handler = named.trim().trim_matches('"');
            to_come = true;
        } else if let Some(on) = words.strip_prefix("PS Button:").filter(|_| to_come) {
            to_come = false;
            if let Some(new) = put(player, handler, on.trim()) {
                let indent = &line[..line.len() - line.trim_start().len()];
                let ending = &line[line.trim_end().len()..];
                changed.push_str(&format!("{indent}PS Button: {new}{ending}"));
                continue;
            }
        }
        changed.push_str(line);
    }
    changed
}

fn without_ps_button(profile: &str, wholly: bool) -> String {
    with_ps_buttons(profile, |_, handler, on| {
        let on = on.trim_matches('"');
        let left = left_on_ps_button(on, handler, wholly);
        (left != on).then(|| quoted(&left))
    })
}

/// `keyboard_plays` for a game that plays on a setup made in RPCS3, and `None`
/// for one that plays on Omoio's.
pub fn keyboard_plays_on_rpcs3s_own(app: &AppHandle, title_id: &str) -> Option<bool> {
    plays_on_rpcs3s_own(app, title_id).then(|| keyboard_plays(app, title_id))
}

/// Whether the profile RPCS3 reads for `title_id` has a keyboard-and-mouse
/// player.
pub fn keyboard_plays(app: &AppHandle, title_id: &str) -> bool {
    setups(app)
        .ok()
        .and_then(|setups| read_profile(&played_from(&setups, title_id)))
        .is_some_and(|text| has_keyboard_player(&text))
}

fn has_keyboard_player(profile: &str) -> bool {
    sections(profile)
        .iter()
        .any(|section| read_value(section, "Handler").as_deref() == Some("Keyboard"))
}

/// Takes a game's own profile away, so it goes back to the one for every game.
pub fn forget(app: &AppHandle, title_id: &str) -> Result<(), String> {
    if title_id.is_empty() || title_id.contains(['/', '\\', ':', '.']) {
        return Err("Couldn't remove that.".to_string());
    }
    let profile = profile_path(&setups(app)?, title_id);
    match std::fs::remove_file(&profile) {
        Err(e) if e.kind() != ErrorKind::NotFound => return Err("Couldn't remove that.".to_string()),
        _ => {}
    }
    // Only an empty folder goes: copies of the player's own setup stay.
    if let Some(folder) = profile.parent() {
        let _ = std::fs::remove_dir(folder);
    }
    Ok(())
}

/// The profiles RPCS3 already has, the one for every game and each game's
/// own, read in the first time Omoio keeps a layout of its own. Omoio writes
/// over them from then on, so a copy of each is kept. A game's own with a
/// player Omoio can't read whole stays RPCS3's, and the game plays on it.
pub fn existing(app: &AppHandle) -> Vec<(String, Vec<Player>)> {
    let Ok(setups) = setups(app) else {
        return Vec::new();
    };
    let mut scopes = vec![String::new()];
    if let Ok(entries) = std::fs::read_dir(&setups) {
        scopes.extend(
            entries
                .flatten()
                .filter(|entry| entry.path().is_dir())
                .map(|entry| entry.file_name().to_string_lossy().into_owned())
                .filter(|name| name != "global"),
        );
    }
    let spare = crate::pads::spare_pads();
    let plugged = plugged();
    scopes
        .into_iter()
        .filter_map(|scope| {
            let profile = profile_path(&setups, &scope);
            let players = taken_over(&read_profile(&profile)?, scope.is_empty(), &plugged)?;
            if keep_copy(&profile).is_err() && !scope.is_empty() {
                return None;
            }
            Some((scope, pad_layout::fill(players, &spare)))
        })
        .collect()
}

/// The players of a profile Omoio takes over, or `None` for a game's own with
/// one it can't read, whose setup would be lost. In the profile for every
/// game a place with no controller waits for a pad, as RPCS3 writes every
/// place nobody set up that way.
fn taken_over(text: &str, every_game: bool, plugged: &[Plugged]) -> Option<Vec<Option<Player>>> {
    let players = parse_players(text, plugged);
    if every_game {
        return Some(players.into_iter().map(|player| player.filter(|player| !player.pad.is_none())).collect());
    }
    let read = |(section, player): (&String, &Option<Player>)| player.is_some() || read_value(section, "Handler").is_none();
    let whole = sections(text).iter().zip(&players).all(read);
    whole.then_some(players)
}

/// Why RPCS3 could not use a player's pad, as its log says it.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Unbound {
    /// No pad by the profile's name was there to take.
    Missing,
    /// A pad of the kind was there, but RPCS3 could not open it, as when
    /// another program holds it.
    Held,
}

/// The players, counted from zero, whose pad in `profile` RPCS3's `log`
/// says it could not use, and why. RPCS3 says so in three ways (its source
/// at 222754bf, read 8 October 2026):
///
/// - "Failed to bind device '<device>' to handler <handler>." when the
///   handler has no pad by that name at all (`pad_thread::Init`; RPCS3's pad
///   thread for its own menus says it the same way, `gui_pad_thread::init`).
/// - "Adding empty device: <device>" when SDL found no pad by that name and
///   holds an empty place for it (`sdl_pad_handler::get_device`).
/// - "One or more <handler> pads were detected but couldn't be interacted
///   with directly" when a Sony pad is there but could not be opened
///   (`hid_pad_handler::update_devices`). That names no slot, so it counts
///   for every player on that handler.
///
/// A slot handler's slot always exists, so a slot with no pad in it is never
/// in the log: a pad switched off is not found this way.
fn unbound_players(log: &str, profile: &str) -> Vec<(usize, Unbound)> {
    let mut missing: Vec<&str> = Vec::new();
    let mut held: Vec<&str> = Vec::new();
    for line in log.lines().map(str::trim_end) {
        if let Some((_, rest)) = line.split_once("Failed to bind device '") {
            if let Some((device, _)) = rest.split_once("' to handler ") {
                missing.push(device);
            }
        } else if let Some((_, device)) = line.split_once("Adding empty device: ") {
            missing.push(device);
        } else if let Some((_, rest)) = line.split_once("One or more ") {
            if let Some((handler, _)) =
                rest.split_once(" pads were detected but couldn't be interacted with directly")
            {
                held.push(handler);
            }
        }
    }
    sections(profile)
        .iter()
        .enumerate()
        .filter_map(|(at, section)| {
            let (handler, device) = handler_and_device(section)?;
            // Linux's place 2 waits for a friend who may never come
            // (controllers.rs, `keeping_a_place`).
            #[cfg(target_os = "linux")]
            if crate::coop::xbox_pad::friend().is_none() && device == crate::coop::xbox_pad::waiting().device {
                return None;
            }
            if missing.contains(&device.as_str()) {
                Some((at, Unbound::Missing))
            } else if held.contains(&handler.as_str()) {
                Some((at, Unbound::Held))
            } else {
                None
            }
        })
        .collect()
}

/// A program that keeps a pad to itself.
const OTHER_PAD_PROGRAM: &str = if cfg!(windows) { "DS4Windows" } else { "Steam" };

/// What Omoio says about a player whose pad RPCS3 could not use. `player`
/// counts from zero.
fn notice(player: usize, pad_name: &str, why: Unbound) -> String {
    let number = player + 1;
    match why {
        Unbound::Missing => format!(
            "RPCS3 couldn't find player {number}'s controller, {pad_name}, so the game won't answer it. Start the game again. If that doesn't help, the log on the Logs page shows what RPCS3 saw."
        ),
        Unbound::Held => format!(
            "RPCS3 couldn't open player {number}'s controller, {pad_name}. Close any other program using it, such as {OTHER_PAD_PROGRAM}, then start the game again."
        ),
    }
}

/// Why a player's pad, plugged in, isn't reaching the game started for
/// `title_id`, from what RPCS3 logged as it set its pads up, or else that the
/// game plays on a setup made in RPCS3, where Omoio's controls do nothing.
/// `None` when RPCS3 found every pad plugged in, or there is no log to read.
pub fn unfound(app: &AppHandle, title_id: &str) -> Option<String> {
    not_found(app, title_id).or_else(|| {
        if !plays_on_rpcs3s_own(app, title_id) {
            return None;
        }
        made_there_notice(&crate::commands::settings_path(app).ok()?, &setups(app).ok()?, title_id)
    })
}

/// What Omoio says about a setup made in RPCS3 that a game plays on. Once for
/// each setup: a player may well use it on purpose, as for a wheel, which
/// Omoio can't set up.
fn made_there_notice(settings: &Path, setups: &Path, title_id: &str) -> Option<String> {
    let played = played_from(setups, title_id);
    let setup = played.strip_prefix(setups).ok()?.to_string_lossy().into_owned();
    if Settings::load(settings).rpcs3_setups_told.contains(&setup) {
        return None;
    }
    let _ = Settings::edit(settings, |settings| settings.rpcs3_setups_told.push(setup));
    let way_out = if played == profile_path(setups, title_id) {
        "To use Omoio's, open Controls on the game's page and press Reset all players."
    } else {
        "To use Omoio's, choose Default in RPCS3's Pads, or open Controls on the game's page and press Reset all players."
    };
    Some(format!("This game uses a controller setup made in RPCS3, not the one in Omoio. {way_out}"))
}

fn not_found(app: &AppHandle, title_id: &str) -> Option<String> {
    let log = std::fs::read(super::log_path(&super::install_dir(app).ok()?)).ok()?;
    let log = String::from_utf8_lossy(&log);
    let profile = read_profile(&played_from(&setups(app).ok()?, title_id))?;
    let plugged = plugged();
    let players = parse_players(&profile, &plugged);
    unbound_players(&log, &profile).into_iter().find_map(|(at, why)| {
        let pad = &players.get(at)?.as_ref()?.pad;
        plugged
            .iter()
            .any(|p| p.pad.device == pad.device)
            .then(|| notice(at, &pad.name, why))
    })
}

#[cfg(test)]
mod tests {
    use super::keyboard::us;
    use super::*;

    fn pad(handler: &str, device: &str) -> Pad {
        Pad {
            device: device.to_string(),
            name: display_name(handler, device),
            handler: handler.to_string(),
            family: if handler == "XInput" { "xbox" } else { "generic" }.to_string(),
        }
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn places_that_wait_for_a_pad_dont_keep_the_first_player_from_theirs() {
        let ps4 = Pad { device: "PS4 Controller 0".to_string(), handler: "SDL".to_string(), ..Pad::none() };
        let players = [Player::on(ps4), Player::on(Pad::automatic(0)), Player::on(Pad::automatic(1)), Player::on(Pad::automatic(2))];
        assert!(players.iter().all(usable));
        assert!(!usable(&Player::on(Pad { handler: "Unheard of".to_string(), device: "x".to_string(), ..Pad::none() })));
    }

    #[test]
    fn the_ps_button_is_left_to_omoio_on_pads_only() {
        let profile = "Player 1 Input:\n  Handler: XInput\n  Device: \"XInput Pad #1\"\n  Config:\n    Start: \"Start\"\n    PS Button: \"Guide\"\n\
                       Player 2 Input:\n  Handler: Keyboard\n  Device: \"Keyboard\"\n  Config:\n    PS Button: \"Y\"\n";
        let freed = without_ps_button(profile, true);
        assert!(freed.contains("    Start: \"Start\"\n    PS Button: \"\"\nPlayer 2"), "{freed}");
        assert!(freed.contains("    PS Button: \"Y\"\n"), "the keyboard player's key stays: {freed}");
        assert_eq!(without_ps_button(&freed, true), freed);
        let windows = profile.replace('\n', "\r\n");
        assert_eq!(without_ps_button(&windows, true), freed.replace('\n', "\r\n"));
    }

    /// Whatever kind of pad, and however its handler spells Guide.
    #[test]
    fn guide_never_opens_rpcs3s_own_menu_but_a_button_picked_for_it_does() {
        let on = |button: &str| BTreeMap::from([("Guide".to_string(), button.to_string())]);
        let ps = |player: Player, wholly: bool| {
            let text = without_ps_button(&profile_text(&[player], &[dualsense()], &us), wholly);
            read_value(&sections(&text)[0], "PS Button").unwrap()
        };
        let pads = [pad("XInput", "XInput Pad #1"), pad("SDL", "Some Pad 1"), dualsense().pad];
        for each in pads {
            assert_eq!(ps(Player::on(each.clone()), false), "", "{}", each.handler);
            let picked = Player::with_buttons(each.clone(), on("RS"));
            assert_ne!(ps(picked.clone(), false), "", "{}", each.handler);
            assert_eq!(ps(picked, true), "", "{}", each.handler);
        }
    }

    #[cfg(windows)]
    #[test]
    fn an_xbox_or_sony_pad_switched_on_during_a_game_plays() {
        let sdl = |device: &str| Pad { device: device.to_string(), handler: "SDL".to_string(), ..Pad::none() };
        let (xbox, sony) = (crate::pads::xinput_slot(1), sdl("PS5 Controller 0"));
        let players = [xbox.clone(), sony.clone(), sdl("Nintendo Switch Pro Controller 0"), Pad::none()].map(Player::on);
        assert_eq!(heard_later(&players), [xbox, sony]);
    }

    #[test]
    fn a_player_1_with_no_controller_is_told_of() {
        let second = Player::on(crate::pads::xinput_slot(0));
        assert!(missing_first_player(&[Player::on(Pad::none()), second.clone()]).is_some());
        if cfg!(target_os = "linux") {
            assert!(missing_first_player(&[second, Player::on(Pad::none())]).is_some());
            let sdl = Player::on(Pad { device: "PS4 Controller 0".to_string(), handler: "SDL".to_string(), ..Pad::none() });
            assert_eq!(missing_first_player(&[sdl, Player::on(Pad::none())]), None);
        } else {
            assert_eq!(missing_first_player(&[second, Player::on(Pad::none())]), None);
        }
        #[cfg(target_os = "linux")]
        assert!(missing_first_player(&[Player::on(Pad::automatic(0))]).is_some());
        assert_eq!(missing_first_player(&[Player::on(Pad::keyboard())]), None);
    }

    /// The players one start is given with a friend on the XInput slot
    /// Windows gave their pad (controllers.rs, `for_this_start`).
    #[cfg(windows)]
    #[test]
    fn a_friend_on_a_plugged_in_pad_is_a_player_like_any_other() {
        use crate::core::coop::turns::Way;
        let friends = crate::pads::xinput_slot(2);
        let host = [dualsense().pad, pad("XInput", "XInput Pad #1"), Pad::none(), Pad::none()].map(Player::on);
        let devices = |players: &[Player]| -> Vec<(String, String)> {
            let text = profile_text(players, &[dualsense()], &us);
            sections(&without_ps_button(&text, true))
                .iter()
                .map(|section| {
                    assert_eq!(read_value(section, "PS Button").as_deref(), Some(""));
                    (read_value(section, "Handler").unwrap(), read_value(section, "Device").unwrap())
                })
                .collect()
        };
        let named = |handler: &str, device: &str| (handler.to_string(), device.to_string());
        let nobody = named("Null", "");
        let two = pad_layout::with_friend(&host, Way::Two, friends.clone());
        assert_eq!(
            devices(&two),
            [named("DualSense", "DualSense Pad #1"), named("XInput", "XInput Pad #3"), nobody.clone(), nobody.clone()]
        );
        let turns = pad_layout::with_friend(&host, Way::Turns, friends);
        assert_eq!(devices(&turns)[0], named("XInput", "XInput Pad #3"));
        // The friend's own layout was applied on their PC.
        let text = profile_text(&turns, &[dualsense()], &us);
        assert!(text.contains("    Cross: \"A\"\n"));
    }

    /// RPCS3's folder of setups, new for each test, with these files in it.
    fn setups_with(test: &str, files: &[(&str, &str)]) -> PathBuf {
        let setups = std::env::temp_dir().join(format!("omoio-setups-{test}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&setups);
        for (file, text) in files {
            replace(&setups.join(file), text).unwrap();
        }
        setups
    }

    const MADE: &str = "Player 1 Input:\r\n  Handler: XInput\r\n  Device: XInput Pad #1\r\n  Config:\r\n    PS Button: Guide\r\n    Left Stick Deadzone: 1234\r\n";

    #[test]
    fn a_setup_made_in_rpcs3_is_noticed() {
        let picks = "Active Configurations:\n  global: Sofa\n  BLES01689: Default\n  BLES00001: \"\"\n  BLES00002: Gone\n";
        let setups = setups_with(
            "noticed",
            &[
                ("active_input_configurations.yml", picks),
                ("global/Default.yml", "Omoio's"),
                ("global/Sofa.yml", MADE),
                ("BLES00003/Default.yml", MADE),
                ("BLES01689/Default.yml", "\n"),
            ],
        );
        let made = |title_id| made_in_rpcs3(&setups, title_id, false);
        assert!(!made("BLES01689"), "RPCS3's empty file for the game is no setup");
        assert!(made("BLES00001"), "with none for the game, the one for every game");
        assert!(made("BLES99999"));
        assert!(!made("BLES00002"), "one picked and since removed");
        assert!(made("BLES00003"), "the game's own");
        assert!(!made_in_rpcs3(&setups, "BLES00003", true), "the game's own, which Omoio writes");
        assert!(!made_in_rpcs3(&setups, "BLES99999", true));
        std::fs::remove_file(setups.join("active_input_configurations.yml")).unwrap();
        assert!(!made("BLES99999"));
        assert!(made("BLES00003"));
        let _ = std::fs::remove_dir_all(setups);
    }

    #[test]
    fn a_setup_made_in_rpcs3_is_the_same_after_the_game() {
        let game = "BLES00003";
        for file in ["BLES00003/Default.yml", "global/Sofa.yml"] {
            let picks = "Active Configurations:\n  global: Sofa\n";
            let setups = setups_with("after", &[("active_input_configurations.yml", picks), (file, MADE)]);
            let profile = setups.join(file);
            let text = || std::fs::read_to_string(&profile).unwrap();
            free_ps_button(&setups, game, false, false);
            assert_eq!(text(), without_ps_button(MADE, false));
            assert_ne!(text(), MADE);
            // Omoio was ended in the middle, and the game started again.
            free_ps_button(&setups, game, false, true);
            assert_eq!(text(), without_ps_button(MADE, true));
            give_back(&setups);
            assert_eq!(text(), MADE, "{file}");
            assert!(!beside(&profile, BEFORE_PLAY).exists());

            // Changed in RPCS3 while the game ran.
            free_ps_button(&setups, game, false, false);
            replace(&profile, text().replace("1234", "4321")).unwrap();
            give_back(&setups);
            assert_eq!(text(), MADE.replace("1234", "4321"), "what was changed stays, and the PS button is back");
            assert!(!beside(&profile, BEFORE_PLAY).exists());
            let _ = std::fs::remove_dir_all(setups);
        }
    }

    /// As RPCS3 writes a player who was set up on XInput, then switched to
    /// SDL (`cfg_player`, pad_config.h).
    const SWITCHED: &str = "Player 1 Input:\n  Handler: SDL\n  Device: Xbox 360 Controller 1\n  Config:\n    PS Button: Back&Start,Guide\n    Pressure Intensity Percent: 50\n  Buddy Device: \"\"\n  Saved Configurations:\n    XInput:\n      Device: \"XInput Pad #1\"\n      Config:\n        PS Button: Guide\n        Pressure Intensity Percent: 50\n      Buddy Device: \"\"\nPlayer 2 Input:\n  Handler: Keyboard\n  Device: Keyboard\n  Config:\n    PS Button: Backspace\n  Buddy Device: \"\"\n  Saved Configurations:\n    XInput:\n      Device: \"XInput Pad #2\"\n      Config:\n        PS Button: Guide\n      Buddy Device: \"\"\n";

    #[test]
    fn only_the_ps_button_a_player_plays_with_is_taken_off() {
        for wholly in [false, true] {
            assert_eq!(
                without_ps_button(SWITCHED, wholly),
                SWITCHED.replace("PS Button: Back&Start,Guide", "PS Button: \"\""),
            );
        }
    }

    /// The defaults are the ones each handler's `init_config` makes.
    #[test]
    fn rpcs3s_own_default_ps_button_is_taken_off_and_a_button_added_to_it_stays() {
        let left = |on, handler| left_on_ps_button(on, handler, false);
        for handler in ["XInput", "SDL"] {
            assert_eq!(left("Back&Start,Guide", handler), "");
            assert_eq!(left("Guide,Start&Back,RS", handler), "RS");
            assert_eq!(left("Start&RS", handler), "Start&RS");
        }
        for handler in ["DualSense", "DualShock 4"] {
            assert_eq!(left("Options&Share,PS Button", handler), "");
        }
        assert_eq!(left_on_ps_button("Back&Start,Guide,RS", "XInput", true), "");
    }

    #[test]
    fn a_setup_made_in_rpcs3_is_told_of_once() {
        let picks = "Active Configurations:\n  global: Wheel\n";
        let files = [("active_input_configurations.yml", picks), ("global/Wheel.yml", MADE), ("BLES00003/Default.yml", MADE)];
        let setups = setups_with("told", &files);
        let settings = setups.join("settings.json");
        let told = |title_id| made_there_notice(&settings, &setups, title_id);
        assert!(told("BLES00001").unwrap().contains("choose Default in RPCS3's Pads"));
        assert_eq!(told("BLES00001"), None);
        assert_eq!(told("BLES00002"), None, "the same setup in another game");
        assert!(!told("BLES00003").unwrap().contains("Pads"), "the game's own, which no pick changes");
        assert_eq!(told("BLES00003"), None);
        let _ = std::fs::remove_dir_all(setups);
    }

    #[test]
    fn omoios_own_layout_leaves_no_copy_and_an_empty_one_goes() {
        let setups = setups_with(
            "own",
            &[("global/Default.yml", MADE), ("BLES00001/Default.yml", MADE), ("BLES00002/Default.yml", "")],
        );
        free_ps_button(&setups, "BLES00001", true, false);
        free_ps_button(&setups, "BLES00002", false, false);
        assert!(!setups.join("BLES00002/Default.yml").exists(), "RPCS3 would play it on the keyboard alone");
        for folder in ["global", "BLES00001"] {
            let profile = profile_path(&setups, if folder == "global" { "" } else { folder });
            assert_eq!(std::fs::read_to_string(&profile).unwrap(), without_ps_button(MADE, false), "{folder}");
            assert!(!beside(&profile, BEFORE_PLAY).exists(), "{folder}");
        }
        let _ = std::fs::remove_dir_all(setups);
    }

    #[test]
    fn a_setup_omoio_takes_the_place_of_is_kept_as_it_was_made() {
        let setups = setups_with("kept", &[("BLES00003/Default.yml", MADE)]);
        let profile = profile_path(&setups, "BLES00003");
        let copy = |number: u32| std::fs::read_to_string(beside(&profile, &format!("{BEFORE_OMOIO}{number}")));
        // Taken over while the game runs, with the PS button off.
        free_ps_button(&setups, "BLES00003", false, false);
        keep_copy(&profile).unwrap();
        keep_copy(&profile).unwrap();
        assert_eq!(copy(1).unwrap(), MADE);
        assert!(copy(2).is_err(), "the same one is kept once");
        // Omoio's layout is there by the time the game ends.
        replace(&profile, "Omoio's").unwrap();
        give_back(&setups);
        assert_eq!(std::fs::read_to_string(&profile).unwrap(), "Omoio's");
        keep_copy(&profile).unwrap();
        assert_eq!((copy(1).unwrap().as_str(), copy(2).unwrap().as_str()), (MADE, "Omoio's"));
        keep_copy(&profile_path(&setups, "BLES00004")).unwrap();
        let _ = std::fs::remove_dir_all(setups);
    }

    #[test]
    fn a_games_own_setup_is_taken_over_only_when_every_player_is_understood() {
        let nobody = "Player 2 Input:\n  Handler: \"Null\"\n  Device: \"\"\n";
        let understood = format!("{MADE}{nobody}");
        let players = taken_over(&understood, false, &[]).unwrap();
        assert_eq!(players[0].as_ref().unwrap().pad.device, "XInput Pad #1");
        assert!(players[1].as_ref().unwrap().pad.is_none(), "no controller stays no controller");
        assert!(players[2].is_none(), "one the file leaves out");
        let another = "Player 2 Input:\n  Handler: MMJoystick\n  Device: \"Joystick #1\"\n";
        assert_eq!(taken_over(&format!("{MADE}{another}"), false, &[]), None);
        assert_eq!(taken_over(another, true, &[]).unwrap().len(), PLAYERS);
        assert!(taken_over(&understood, true, &[]).unwrap()[1].is_none(), "waits for a pad");
    }

    #[test]
    fn every_ps3_input_has_a_place_of_its_own() {
        let mut places: Vec<&str> = PS3.iter().map(|(_, place)| *place).collect();
        assert!(places.iter().all(|place| pad_layout::INPUTS.contains(place)));
        places.sort();
        places.dedup();
        assert_eq!(places.len(), 25);
        assert_eq!(BUTTON_NAMES.len(), 25);
    }

    #[test]
    fn a_player_with_no_controller_gets_rpcs3s_null_handler() {
        let players = [Player::on(pad("XInput", "XInput Pad #1")), Player::on(Pad::none())];
        let text = profile_text(&players, &[], &us);
        assert!(text.contains("Player 2 Input:\n  Handler: Null\n  Device: \"\"\n"), "{text}");
    }

    #[cfg(windows)]
    #[test]
    fn xinput_profiles_use_its_names_for_the_face_buttons() {
        let text = profile_text(&[Player::on(pad("XInput", "XInput Pad #1"))], &[], &us);
        assert!(text.starts_with("Player 1 Input:\n"));
        assert!(text.contains("  Handler: XInput\n"));
        assert!(text.contains("  Device: \"XInput Pad #1\"\n"));
        assert!(text.contains("    Cross: \"A\"\n"));
        assert!(text.contains("    Triangle: \"Y\"\n"));
        assert!(text.contains("    L1: \"LB\"\n"));
        assert!(text.contains("    PS Button: \"Guide\"\n"));
        assert!(text.contains("    Left Stick Deadzone: 7849\n"));
    }

    /// An Xbox pad's profile, whole, as Omoio wrote it before Sony pads got
    /// RPCS3's own handlers. Nothing about it may change.
    #[cfg(windows)]
    #[test]
    fn an_xinput_player_is_written_exactly_as_before() {
        let text = profile_text(&[Player::on(pad("XInput", "XInput Pad #1"))], &[], &us);
        assert_eq!(
            text,
            "Player 1 Input:\n  Handler: XInput\n  Device: \"XInput Pad #1\"\n  Buddy Device: \"\"\n  Config:\n    \
             Cross: \"A\"\n    Circle: \"B\"\n    Square: \"X\"\n    Triangle: \"Y\"\n    \
             Up: \"Up\"\n    Down: \"Down\"\n    Left: \"Left\"\n    Right: \"Right\"\n    \
             L1: \"LB\"\n    L2: \"LT\"\n    L3: \"LS\"\n    R1: \"RB\"\n    R2: \"RT\"\n    R3: \"RS\"\n    \
             Start: \"Start\"\n    Select: \"Back\"\n    PS Button: \"Guide\"\n    \
             Left Stick Left: \"LS X-\"\n    Left Stick Right: \"LS X+\"\n    \
             Left Stick Up: \"LS Y+\"\n    Left Stick Down: \"LS Y-\"\n    \
             Right Stick Left: \"RS X-\"\n    Right Stick Right: \"RS X+\"\n    \
             Right Stick Up: \"RS Y+\"\n    Right Stick Down: \"RS Y-\"\n    \
             Left Stick Deadzone: 7849\n    Right Stick Deadzone: 8689\n"
        );
    }

    #[test]
    fn sdl_profiles_keep_sdl_names() {
        let text = profile_text(&[Player::on(pad("SDL", "DualSense Wireless Controller 0"))], &[], &us);
        assert!(text.contains("  Handler: SDL\n"));
        assert!(text.contains("    Cross: \"South\"\n"));
        assert!(text.contains("    Left Stick Deadzone: 8000\n"));
    }

    #[cfg(windows)]
    #[test]
    fn a_changed_button_lands_on_the_ps3_input_in_that_place() {
        let buttons = BTreeMap::from([("South".to_string(), "East".to_string())]);
        let text = profile_text(&[Player::with_buttons(pad("XInput", "XInput Pad #1"), buttons)], &[], &us);
        assert!(text.contains("    Cross: \"B\"\n"));
        assert!(text.contains("    Circle: \"B\"\n"), "the other place keeps its own");
    }

    #[cfg(windows)]
    #[test]
    fn four_players_written_read_back_the_same() {
        let buttons = BTreeMap::from([("North".to_string(), "West".to_string())]);
        let mut players = pad_layout::default_players(
            &[pad("SDL", "DualSense Wireless Controller 0")],
            &crate::pads::xinput_slots(),
        );
        players[1] = Player::with_buttons(players[1].pad.clone(), buttons);
        let text = profile_text(&players, &[], &us);
        for number in 1..=4 {
            assert!(text.contains(&format!("Player {number} Input:\n")));
        }
        let back: Vec<Player> = parse_players(&text, &[]).into_iter().map(Option::unwrap).collect();
        assert_eq!(back, players);
    }

    #[test]
    fn a_buddy_device_is_not_read_as_the_device() {
        let text = "Player 2 Input:\n  Handler: XInput\n  Buddy Device: \"\"\n  Device: \"XInput Pad #2\"\n  Config:\n    Cross: \"B\"\n";
        let players = parse_players(text, &[]);
        assert!(players[0].is_none());
        let second = players[1].as_ref().unwrap();
        assert_eq!(second.pad.device, "XInput Pad #2");
        assert_eq!(second.input("South"), "East", "B is read back as its place");
    }

    #[test]
    fn pads_have_names_worth_reading() {
        assert_eq!(display_name("XInput", "XInput Pad #3"), "Controller 3");
        assert_eq!(display_name("SDL", "DualSense Wireless Controller 0"), "DualSense Wireless Controller");
        assert_eq!(display_name("SDL", "8BitDo Pro 2 1"), "8BitDo Pro 2");
        assert_eq!(display_name("DualSense", "DualSense Pad #2"), "DualSense");
        assert_eq!(display_name("DualShock 4", "DS4 Pad #1"), "DualShock 4");
    }

    /// A pad gilrs reads, plugged in, as pads.rs names it.
    fn on_usb(device: &str, ids: Option<(u16, u16)>) -> Plugged {
        let family = match ids.map(|(vendor, _)| vendor) {
            Some(SONY) => "playstation",
            Some(0x057E) => "nintendo",
            _ => "generic",
        };
        Plugged {
            pad: Pad {
                device: device.to_string(),
                name: display_name("SDL", device),
                handler: "SDL".to_string(),
                family: family.to_string(),
            },
            ids,
        }
    }

    fn dualsense() -> Plugged {
        on_usb("PS5 Controller 0", Some((SONY, 0x0CE6)))
    }

    #[cfg(windows)]
    #[test]
    fn a_dualsense_goes_through_rpcs3s_own_handler_by_slot() {
        let buttons = BTreeMap::from([("South".to_string(), "East".to_string())]);
        let player = Player::with_buttons(dualsense().pad, buttons);
        let text = profile_text(&[player], &[dualsense()], &us);
        for line in [
            "  Handler: DualSense\n",
            "  Device: \"DualSense Pad #1\"\n",
            "    Cross: \"Circle\"\n",
            "    Circle: \"Circle\"\n",
            "    Square: \"Square\"\n",
            "    Triangle: \"Triangle\"\n",
            "    L1: \"L1\"\n",
            "    R2: \"R2\"\n",
            "    L3: \"L3\"\n",
            "    Select: \"Share\"\n",
            "    Start: \"Options\"\n",
            "    PS Button: \"PS Button\"\n",
            "    Up: \"Up\"\n",
            "    Left Stick Up: \"LS Y+\"\n",
            "    Left Stick Deadzone: 40\n",
            "    Right Stick Deadzone: 40\n",
        ] {
            assert!(text.contains(line), "{line:?} missing from\n{text}");
        }
        // The DualSense handler's "LB" is the Edge's back button.
        assert!(!text.contains("\"LB\""));
    }

    #[test]
    fn a_dualsense_player_reads_back_as_the_pad_plugged_in() {
        let buttons = BTreeMap::from([("South".to_string(), "East".to_string())]);
        let player = Player::with_buttons(dualsense().pad, buttons);
        let text = profile_text(&[player.clone()], &[dualsense()], &us);
        assert_eq!(parse_players(&text, &[dualsense()])[0], Some(player));
    }

    /// Unplugged, the player waits on the slot RPCS3 knows, as one on an
    /// XInput slot does, and keeps their buttons.
    #[cfg(windows)]
    #[test]
    fn a_dualsense_player_waits_on_its_slot_while_unplugged() {
        let buttons = BTreeMap::from([("South".to_string(), "East".to_string())]);
        let text = profile_text(&[Player::with_buttons(dualsense().pad, buttons)], &[dualsense()], &us);
        let back = parse_players(&text, &[])[0].clone().unwrap();
        assert_eq!(back.pad.device, "DualSense Pad #1");
        assert_eq!(back.pad.handler, "DualSense");
        assert_eq!(back.pad.family, "playstation");
        assert_eq!(back.pad.name, "DualSense");
        assert_eq!(back.input("South"), "East");
        assert_eq!(profile_text(&[back], &[], &us), text, "written again as it was");
    }

    #[cfg(windows)]
    #[test]
    fn sony_pads_are_numbered_by_handler() {
        let plugged = [
            dualsense(),
            on_usb("PS4 Controller 0", Some((SONY, 0x09CC))),
            on_usb("DualSense Edge 0", Some((SONY, 0x0DF2))),
            on_usb("PS4 Controller 1", Some((SONY, 0x0BA0))),
        ];
        assert_eq!(
            rpcs3_names(&plugged),
            [
                ("DualSense", "DualSense Pad #1".to_string()),
                ("DualShock 4", "DS4 Pad #1".to_string()),
                ("DualSense", "DualSense Pad #2".to_string()),
                ("DualShock 4", "DS4 Pad #2".to_string()),
            ]
        );
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn sony_pads_use_sdl_on_linux_so_reconnect_survives_hidraw_changes() {
        let plugged = [
            dualsense(),
            on_usb("PS4 Controller 0", Some((SONY, 0x09CC))),
            on_usb("DualSense Edge 0", Some((SONY, 0x0DF2))),
            on_usb("PS4 Controller 1", Some((SONY, 0x0BA0))),
        ];
        assert_eq!(
            rpcs3_names(&plugged),
            [
                ("SDL", "DualSense Wireless Controller 1".to_string()),
                ("SDL", "PS4 Controller 1".to_string()),
                ("SDL", "DualSense Edge Wireless Controller 1".to_string()),
                ("SDL", "PS4 Controller 2".to_string()),
            ]
        );
        let text = profile_text(&[Player::on(plugged[1].pad.clone())], &plugged, &us);
        assert!(text.contains("  Handler: SDL\n  Device: \"PS4 Controller 1\"\n"), "{text}");
        assert!(text.contains("    Cross: \"South\"\n"), "{text}");
        assert_eq!(parse_players(&text, &plugged)[0].as_ref().unwrap().pad, plugged[1].pad);
    }

    /// RPCS3 counts SDL pads of one name from 1, and a pad SDL's own drivers
    /// read goes by the driver's name whatever gilrs calls it.
    #[test]
    fn sdl_pads_are_named_as_sdl_names_them_and_counted_from_one() {
        let plugged = [
            on_usb("Pro Controller 0", Some((0x057E, 0x2009))),
            on_usb("8BitDo Pro 2 0", Some((0x2DC8, 0x6003))),
            on_usb("HORIPAD S 0", Some((0x0F0D, 0x00C1))),
            on_usb("HORIPAD S 1", Some((0x0F0D, 0x00C1))),
            on_usb("Unknown Pad 0", None),
        ];
        assert_eq!(
            rpcs3_names(&plugged),
            [
                ("SDL", "Nintendo Switch Pro Controller 1".to_string()),
                ("SDL", "8BitDo Pro 2 1".to_string()),
                ("SDL", "HORIPAD S 1".to_string()),
                ("SDL", "HORIPAD S 2".to_string()),
                ("SDL", "Unknown Pad 1".to_string()),
            ]
        );
        let text = profile_text(&[Player::on(plugged[0].pad.clone())], &plugged, &us);
        assert!(text.contains("  Handler: SDL\n  Device: \"Nintendo Switch Pro Controller 1\"\n"));
        assert!(text.contains("    Cross: \"South\"\n"));
        assert_eq!(parse_players(&text, &plugged)[0].as_ref().unwrap().pad, plugged[0].pad);
    }

    /// Switched on after Play, a Sony pad still lands in the slot waiting for
    /// it. Any other pad keeps the name it has.
    #[cfg(windows)]
    #[test]
    fn a_sony_pad_not_plugged_in_is_named_where_rpcs3_will_find_it() {
        let away = on_usb("PS5 Controller 1", Some((SONY, 0x0CE6))).pad;
        let text = profile_text(&[Player::on(away)], &[dualsense()], &us);
        assert!(text.contains("  Handler: DualSense\n  Device: \"DualSense Pad #2\"\n"), "{text}");
        assert!(text.contains("    Cross: \"Cross\"\n"));
        let ds4 = on_usb("PS4 Controller 0", Some((SONY, 0x09CC))).pad;
        assert!(profile_text(&[Player::on(ds4)], &[], &us).contains("  Handler: DualShock 4\n  Device: \"DS4 Pad #1\"\n"));
        let pro = on_usb("Nintendo Switch Pro Controller 0", Some((0x057E, 0x2009))).pad;
        assert!(profile_text(&[Player::on(pro)], &[], &us)
            .contains("  Handler: SDL\n  Device: \"Nintendo Switch Pro Controller 0\"\n"));
    }

    #[test]
    fn sony_pads_plugged_in_change_nothing_for_an_xbox_pad() {
        let player = Player::on(pad("XInput", "XInput Pad #1"));
        assert_eq!(
            profile_text(&[player.clone()], &[dualsense()], &us),
            profile_text(&[player], &[], &us)
        );
    }

    #[test]
    fn a_handlers_own_name_spelled_like_a_place_is_not_read_as_it() {
        let text = "Player 1 Input:\n  Handler: DualSense\n  Device: \"DualSense Pad #1\"\n  Config:\n    R1: \"LB\"\n    Cross: \"Circle\"\n";
        let player = parse_players(text, &[])[0].clone().unwrap();
        assert_eq!(player.input("RB"), "RB", "the Edge's back button is no place of Omoio's");
        assert_eq!(player.input("South"), "East");
    }

    /// How RPCS3's log reads as it sets the pads up, in its own words, with
    /// lines around them that must not count.
    const SETUP_LOG: &str = "\u{b7}! 0:00:01.684565 {Pad Thread} Input: Using input configuration: '' (override='')\n\
        \u{b7}W 0:00:01.689000 {Pad Thread} SDL: Adding empty device: Nintendo Switch Pro Controller 1\n\
        \u{b7}! 0:00:01.689388 {Pad Thread} Input: Pad 0: device='Nintendo Switch Pro Controller 1', handler=SDL, VID=0x0, PID=0x0, class_type=0x0, class_profile=0x0\n\
        \u{b7}! 0:00:01.689699 {Pad Thread} Input: Pad 0: config=\n\
        Handler: SDL\n\
        Device: \"Nintendo Switch Pro Controller 1\"\n\
        \u{b7}E 0:00:01.690100 {Pad Thread} HID: DualShock 4 hid_open_path failed! error='Access is denied.', path='\\\\?\\hid#vid_054c&pid_09cc&mi_03'\n\
        \u{b7}E 0:00:01.690200 {Pad Thread} HID: One or more DualShock 4 pads were detected but couldn't be interacted with directly\r\n\
        \u{b7}E 0:00:01.690300 {Pad Thread} HID: Check https://wiki.rpcs3.net/index.php?title=Help:Controller_Configuration for instructions on how to solve this issue\n\
        \u{b7}E 0:00:01.690400 {Pad Thread} Input: PadHandlerBase::bindPadToDevice: no PadDevice found for device 'DualSense Pad #8'\n\
        \u{b7}E 0:00:01.690500 {Pad Thread} Input: Failed to bind device 'DualSense Pad #8' to handler DualSense. Falling back to NullPadHandler.\n\
        \u{b7}S 0:00:02.435919 {Pad Thread} Input: XInput device 0 connected\n";

    #[test]
    fn the_players_rpcs3_could_not_use_are_read_from_its_log() {
        let profile = "Player 1 Input:\n  Handler: SDL\n  Device: \"Nintendo Switch Pro Controller 1\"\n\
             Player 2 Input:\n  Handler: DualShock 4\n  Device: \"DS4 Pad #1\"\n\
             Player 3 Input:\n  Handler: XInput\n  Device: \"XInput Pad #1\"\n\
             Player 4 Input:\n  Handler: DualSense\n  Device: \"DualSense Pad #8\"\n";
        assert_eq!(
            unbound_players(SETUP_LOG, profile),
            [(0, Unbound::Missing), (1, Unbound::Held), (3, Unbound::Missing)]
        );
    }

    #[test]
    fn a_log_with_every_pad_found_names_nobody() {
        let profile = "Player 1 Input:\n  Handler: XInput\n  Device: \"XInput Pad #1\"\n\
             Player 2 Input:\n  Handler: DualSense\n  Device: \"DualSense Pad #1\"\n";
        assert!(unbound_players(SETUP_LOG, profile).is_empty());
    }

    #[test]
    fn the_notice_says_who_and_what_to_do() {
        assert_eq!(
            notice(0, "PS5 Controller", Unbound::Missing),
            "RPCS3 couldn't find player 1's controller, PS5 Controller, so the game won't answer it. Start the game again. If that doesn't help, the log on the Logs page shows what RPCS3 saw."
        );
        assert_eq!(
            notice(1, "PS4 Controller", Unbound::Held),
            format!("RPCS3 couldn't open player 2's controller, PS4 Controller. Close any other program using it, such as {OTHER_PAD_PROGRAM}, then start the game again.")
        );
    }

    #[test]
    fn a_name_with_punctuation_survives_being_written() {
        assert_eq!(quoted("Pad: v2"), "\"Pad: v2\"");
        assert_eq!(quoted("say \"hi\""), "\"say \\\"hi\\\"\"");
    }

    /// "Left Stick Left" starts with "Left", so a looser match would answer
    /// one with the other's value.
    #[test]
    fn a_key_is_not_matched_by_a_longer_one_starting_the_same_way() {
        let text = "    Left Stick Left: \"LS X-\"\n    Left: \"Left\"\n";
        assert_eq!(read_value(text, "Left").as_deref(), Some("Left"));
        assert_eq!(read_value(text, "Left Stick Left").as_deref(), Some("LS X-"));
    }

    /// The layout a keyboard player starts with, whole, on a US keyboard.
    #[test]
    fn a_keyboard_player_gets_rpcs3s_keyboard_pad() {
        let text = profile_text(&[Player::on(Pad::keyboard())], &[], &us);
        assert_eq!(
            text,
            "Player 1 Input:\n  Handler: Keyboard\n  Device: \"Keyboard\"\n  Buddy Device: \"\"\n  Config:\n    \
             Cross: \"Space\"\n    Circle: \"E,Mouse Middle\"\n    Square: \"Mouse Left,J\"\n    \
             Triangle: \"Mouse Right,K\"\n    \
             Up: \"1\"\n    Down: \"3\"\n    Left: \"4\"\n    Right: \"2\"\n    \
             L1: \"Q\"\n    L2: \"F\"\n    L3: \"Shift Left\"\n    R1: \"R\"\n    R2: \"G\"\n    R3: \"C\"\n    \
             Start: \"Return\"\n    Select: \"Backspace\"\n    PS Button: \"\"\n    \
             Left Stick Left: \"A\"\n    Left Stick Right: \"D\"\n    \
             Left Stick Up: \"W\"\n    Left Stick Down: \"S\"\n    \
             Right Stick Left: \"Mouse MLeft\"\n    Right Stick Right: \"Mouse MRight\"\n    \
             Right Stick Up: \"Mouse MUp\"\n    Right Stick Down: \"Mouse MDown\"\n    \
             Mouse Movement Mode: Relative\n    \
             Mouse Deadzone X Axis: 60\n    Mouse Deadzone Y Axis: 60\n    \
             Mouse Acceleration X Axis: 200\n    Mouse Acceleration Y Axis: 250\n    \
             Left Stick Lerp Factor: 100\n    Right Stick Lerp Factor: 100\n    \
             Analog Button Lerp Factor: 100\n    Trigger Lerp Factor: 100\n"
        );
        assert!(!text.contains("Stick Deadzone"), "the keyboard pad has no stick deadzone");
    }

    #[test]
    fn the_mouse_speed_scales_rpcs3s_own() {
        let text = profile_text(&[Player::on(Pad::keyboard()).with_mouse(50)], &[], &us);
        for line in [
            "    Mouse Deadzone X Axis: 60\n",
            "    Mouse Deadzone Y Axis: 60\n",
            "    Mouse Acceleration X Axis: 100\n",
            "    Mouse Acceleration Y Axis: 125\n",
        ] {
            assert!(text.contains(line), "{line:?} missing from\n{text}");
        }
        assert_eq!(mouse_speed(1000), mouse_speed(keys::MOUSE_RANGE.1), "kept within Omoio's range");
        assert!(mouse_speed(keys::MOUSE_RANGE.1).iter().all(|(key, value)| !key.contains("Deadzone") || *value <= 255));
    }

    /// Keys are named on the layout given, and a place can have several,
    /// mouse and keys together.
    #[test]
    fn a_keyboard_players_keys_follow_the_keyboard_layout() {
        let german = |scan: u16| -> Option<(u16, char)> {
            match scan {
                0x15 => Some((0x5A, 'z')),
                0x2C => Some((0x59, 'y')),
                _ => us(scan),
            }
        };
        let buttons = BTreeMap::from([
            ("North".to_string(), "KeyY MouseRight NumpadEnter".to_string()),
            ("Guide".to_string(), "KeyZ".to_string()),
        ]);
        let text = profile_text(&[Player::with_buttons(Pad::keyboard(), buttons)], &[], &german);
        assert!(text.contains("    Triangle: \"Z,Mouse Right,Num+Enter\"\n"), "{text}");
        assert!(text.contains("    PS Button: \"Y\"\n"), "{text}");
    }

    /// A pad player's part of the file is the same with a keyboard player
    /// beside them, and RPCS3's file read back finds the keyboard player.
    #[cfg(windows)]
    #[test]
    fn a_pad_player_beside_a_keyboard_player_is_written_as_before() {
        let xbox = Player::on(pad("XInput", "XInput Pad #1"));
        let alone = profile_text(&[xbox.clone()], &[], &us);
        let both = profile_text(&[xbox, Player::on(Pad::keyboard())], &[], &us);
        assert!(both.starts_with(&alone), "{both}");
        assert!(both[alone.len()..].starts_with("Player 2 Input:\n  Handler: Keyboard\n  Device: \"Keyboard\"\n"));
        assert!(has_keyboard_player(&both));
        assert!(!has_keyboard_player(&alone));
        let back = parse_players(&both, &[]);
        assert_eq!(back[0].as_ref().map(|p| p.pad.device.as_str()), Some("XInput Pad #1"));
        assert!(back[1].is_none(), "a keyboard player is never read back as a pad");
    }

    /// RPCS3 on Linux has no XInput handler, and its SDL handler counts the
    /// pads of a name from 1.
    #[cfg(target_os = "linux")]
    #[test]
    fn a_linux_profile_names_no_xinput_and_numbers_sdl_pads_from_one() {
        let pad = |handler: &str, device: &str, name: &str| Pad {
            device: device.to_string(),
            name: name.to_string(),
            handler: handler.to_string(),
            family: "xbox".to_string(),
        };
        let slot = crate::pads::xinput_slot(1);
        assert_eq!(rpcs3_pad(&slot, &[]), ("Null".to_string(), String::new()));
        let away = pad("SDL", "Xbox One Controller 1", "Xbox One Controller");
        assert_eq!(rpcs3_pad(&away, &[]), ("SDL".to_string(), "Xbox One Controller 2".to_string()));
        let here = [Plugged { pad: away.clone(), ids: None }];
        assert_eq!(rpcs3_pad(&away, &here), ("SDL".to_string(), "Xbox One Controller 1".to_string()));
        let players = [slot, away].map(Player::on);
        assert_eq!(heard_later(&players).len(), 1);
        let layout = |_: u16| None;
        let written = profile_text(&players, &here, &layout);
        assert!(!written.contains("XInput"), "{written}");
        assert!(written.contains("Handler: Null") && written.contains("Device: \"Xbox One Controller 1\""), "{written}");
    }
}
