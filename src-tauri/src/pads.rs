//! The pads plugged in, and what is held on them right now.
//!
//! Xbox-style pads are read through XInput by slot, the same slots the
//! emulators use. The Guide button is left out of `XInputGetState`. RPCS3
//! reads it through `XInputGetStateEx`, which xinput1_4.dll exports by
//! ordinal 100 only, with Guide as bit 0x0400, and so does this. Where that
//! export is missing, everything but Guide still works.
//!
//! Every other pad, a DualSense or a Switch Pro or an 8BitDo, is read with
//! gilrs, which names buttons by place the way layouts do. A Pro Controller
//! that Steam or an emulator switched to its full reports is read from those
//! instead, which gilrs can't (switch_pro.rs), and so is a DualSense or a
//! DualShock 4 while gilrs can't hear it (sony_pad.rs, `sony_held`). A left and
//! a right Joy-Con are one pad, which gilrs is never asked about. gilrs
//! keeps its picture of each pad current as events arrive, so one thread owns
//! it for as long as Omoio runs and publishes what it sees, starting it again
//! whenever a pad leaves and before a game starts (`watch`, `rescan`).

use crate::core::pad_layout::{Pad, Player, INPUTS};
use crate::core::pad_state::{PadState, Pushed};
use crate::keyboard_pad::{self, Output};
use crate::switch_pro::{JOY_CON_LEFT, JOY_CON_PAIR, JOY_CON_PAIR_NAME, JOY_CON_RIGHT};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

/// USB vendor ids, which say who made a pad and so how its buttons are
/// marked.
const MICROSOFT: u16 = 0x045E;
const SONY: u16 = 0x054C;
const NINTENDO: u16 = 0x057E;
/// Nintendo's Pro Controller, and an 8BitDo pad in its Switch mode.
const PRO_CONTROLLER: u16 = 0x2009;

/// One of the four XInput slots, counted from zero. What sits in a slot is not
/// known, only that it is laid out like an Xbox pad, which is what XInput
/// describes.
pub fn xinput_slot(slot: usize) -> Pad {
    Pad {
        device: format!("XInput Pad #{}", slot + 1),
        name: format!("Controller {}", slot + 1),
        handler: "XInput".to_string(),
        family: "xbox".to_string(),
    }
}

/// The four XInput slots, which a player can be given before anything is in
/// them.
pub fn xinput_slots() -> Vec<Pad> {
    (0..4).map(xinput_slot).collect()
}

fn family_of(vendor: Option<u16>) -> &'static str {
    match vendor {
        Some(SONY) => "playstation",
        Some(NINTENDO) => "nintendo",
        Some(MICROSOFT) => "xbox",
        // The Steam Deck's own pad, and the one Steam makes of any other.
        #[cfg(not(windows))]
        Some(0x28DE) => "xbox",
        _ => "generic",
    }
}

/// The inputs held in one XInput state, by place. A stick counts once it is
/// pushed about half way and a trigger once it is pulled a quarter, so a pad
/// resting slightly off centre never records.
fn decode(buttons: u16, left_trigger: u8, right_trigger: u8, sticks: [i16; 4]) -> Vec<&'static str> {
    const BUTTONS: [(u16, &str); 15] = [
        (0x0001, "Up"),
        (0x0002, "Down"),
        (0x0004, "Left"),
        (0x0008, "Right"),
        (0x0010, "Start"),
        (0x0020, "Back"),
        (0x0040, "LS"),
        (0x0080, "RS"),
        (0x0100, "LB"),
        (0x0200, "RB"),
        (0x0400, "Guide"),
        (0x1000, "South"),
        (0x2000, "East"),
        (0x4000, "West"),
        (0x8000, "North"),
    ];
    const PUSHED: i16 = 16_000;
    const PULLED: u8 = 64;

    let mut held: Vec<&'static str> = BUTTONS
        .iter()
        .filter(|(bit, _)| buttons & bit != 0)
        .map(|(_, name)| *name)
        .collect();
    if left_trigger > PULLED {
        held.push("LT");
    }
    if right_trigger > PULLED {
        held.push("RT");
    }
    // XInput counts up as positive, which is also what "LS Y+" means.
    let [lx, ly, rx, ry] = sticks;
    for (value, plus, minus) in [
        (lx, "LS X+", "LS X-"),
        (ly, "LS Y+", "LS Y-"),
        (rx, "RS X+", "RS X-"),
        (ry, "RS Y+", "RS Y-"),
    ] {
        if value > PUSHED {
            held.push(plus);
        } else if value < -PUSHED {
            held.push(minus);
        }
    }
    held
}

#[cfg(windows)]
type GetStateEx =
    unsafe extern "system" fn(u32, *mut windows::Win32::UI::Input::XboxController::XINPUT_STATE) -> u32;

/// Looked up once. The library stays loaded for as long as Omoio runs, as it
/// would had XInput been linked the ordinary way.
#[cfg(windows)]
fn get_state_ex() -> Option<GetStateEx> {
    use windows::core::{w, PCSTR};
    use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};

    static FOUND: OnceLock<Option<GetStateEx>> = OnceLock::new();
    *FOUND.get_or_init(|| {
        // Calls into Windows, which Rust cannot check. Asking by ordinal is
        // passing the number where a name would go, as the API allows.
        let library = unsafe { LoadLibraryW(w!("xinput1_4.dll")) }.ok()?;
        let found = unsafe { GetProcAddress(library, PCSTR(100 as *const u8)) }?;
        // The export has XInputGetState's shape, with Guide filled in too.
        Some(unsafe { std::mem::transmute::<unsafe extern "system" fn() -> isize, GetStateEx>(found) })
    })
}

/// What is held on the pad in XInput slot `slot`, counted from zero, and how
/// far its sticks and triggers are pushed. `None` when no pad answers there.
/// It reads the pad Omoio plugged in for a friend too (`keep_apart`).
#[cfg(windows)]
fn xinput_state(slot: u32) -> Option<(Vec<&'static str>, Pushed)> {
    use windows::Win32::UI::Input::XboxController::{XInputGetState, XINPUT_STATE};

    let mut state = XINPUT_STATE::default();
    // Both only fill in the struct handed over. Zero means a pad answered.
    let answered = match get_state_ex() {
        Some(get_state) => unsafe { get_state(slot, &mut state) == 0 },
        None => unsafe { XInputGetState(slot, &mut state) == 0 },
    };
    if !answered {
        return None;
    }
    let pad = state.Gamepad;
    let sticks = [pad.sThumbLX, pad.sThumbLY, pad.sThumbRX, pad.sThumbRY];
    let triggers = [pad.bLeftTrigger, pad.bRightTrigger];
    let pushed = Pushed {
        sticks: sticks.map(|value| (f32::from(value) / f32::from(i16::MAX)).max(-1.0)),
        triggers: triggers.map(|value| f32::from(value) / 255.0),
    };
    Some((decode(pad.wButtons.0, triggers[0], triggers[1], sticks), pushed))
}

#[cfg(not(windows))]
fn xinput_state(_slot: u32) -> Option<(Vec<&'static str>, Pushed)> {
    None
}

/// `xinput_state` for one of this PC's own pads, so `None` for the slot the
/// friend's is in.
fn own_xinput_state(slot: u32) -> Option<(Vec<&'static str>, Pushed)> {
    (apart() != Some(slot as usize)).then(|| xinput_state(slot)).flatten()
}

/// The slot `keep_apart` was given, or `NO_SLOT`.
static APART: AtomicUsize = AtomicUsize::new(NO_SLOT);
const NO_SLOT: usize = usize::MAX;

/// The XInput slot, counted from zero, that holds the pad Omoio plugged in
/// for a friend, or `None` when there is none. That pad is never listed,
/// given to a player or heard as this PC's own. Said before Omoio next looks
/// at the pads, so before `controllers::before_launch`, and taken back once
/// the pad is out.
pub fn keep_apart(slot: Option<usize>) {
    APART.store(slot.unwrap_or(NO_SLOT), Ordering::SeqCst);
}

/// The slot `keep_apart` was last given.
pub fn apart() -> Option<usize> {
    Some(APART.load(Ordering::SeqCst)).filter(|&slot| slot != NO_SLOT)
}

/// Where one axis taken for half a stick rests. gilrs knows a pad's axes by
/// a list of pads, and guesses for one not on it (`Mapping::default`,
/// gilrs 0.11.2), so a trigger can be taken for a stick. A trigger rests at
/// one end, and read as a stick it is pushed all the way for as long as
/// nobody touches it: an 8BitDo Ultimate 2C had the right stick up at all
/// times, and each button someone chose came out as a direction (Discord, 25
/// December 2026).
#[derive(Debug, Default)]
struct Rest {
    /// The value it last moved to, and when.
    at: Option<(f32, Instant)>,
    /// Whether it has stayed near the middle, as a stick nobody touches does.
    middle: bool,
    /// Whether it rests at an end, and so is no stick.
    end: bool,
}

/// Still for this long near the middle, an axis rests there.
const RESTS_IN_MIDDLE: Duration = Duration::from_millis(300);
/// Still for this long at an end, it rests there. One that has rested in the
/// middle needs longer: that is a stick held over, or a trigger someone held
/// half way. So does one on gilrs' list, which is nearly always the stick it
/// says.
const RESTS_AT_END: Duration = Duration::from_secs(2);
const RESTS_AT_END_FOR_A_STICK: Duration = Duration::from_secs(15);
/// Nobody holds a stick this still for this long, so it never rested in the
/// middle after all.
const NEVER_A_STICK: Duration = Duration::from_secs(60);

impl Rest {
    /// Learns from where the axis is, `None` before gilrs has heard it move,
    /// and says how far it counts as pushed: not at all when it rests at an
    /// end. `known` is whether its sticks are nearly always where gilrs has
    /// them (`sticks_known`).
    fn look(&mut self, value: Option<f32>, known: bool, now: Instant) -> f32 {
        let Some(value) = value else { return 0.0 };
        // A stick leaves the middle through values near it. One first heard
        // near an end was resting there. One first heard all the way over may
        // be a stick with nothing between its middle and its ends, as on an
        // arcade stick, so that one is left to time.
        if self.at.is_none() && (0.8..0.999).contains(&value.abs()) {
            self.end = true;
        }
        let since = match self.at {
            Some((at, since)) if (at - value).abs() < 0.05 => since,
            _ => {
                self.at = Some((value, now));
                now
            }
        };
        let still = now.saturating_duration_since(since);
        if value.abs() < 0.25 && still >= RESTS_IN_MIDDLE {
            self.middle = true;
            self.end = false;
        }
        let long = if self.middle || known { RESTS_AT_END_FOR_A_STICK } else { RESTS_AT_END };
        if value.abs() > 0.9 && still >= long {
            self.end = true;
            self.middle &= still < NEVER_A_STICK;
        }
        if self.end { 0.0 } else { value }
    }

    /// Whether this can't be a stick. One that has rested in the middle may
    /// only be held over, as when someone runs across a level.
    fn is_no_stick(&self) -> bool {
        self.end && !self.middle
    }
}

/// Whether an axis gilrs takes for a stick is nearly always one: on a pad on
/// its list, but for 8BitDo's outside their XInput mode, the only ones of
/// theirs asked about here. The list has the Ultimate 2C over Bluetooth
/// (2dc8:301b), and a player's still had the right stick held up, most
/// likely a trigger at rest. Its buttons are trusted all the same (`trusted`).
fn sticks_known(mapped: bool, vendor: Option<u16>) -> bool {
    mapped && vendor != Some(EIGHT_BIT_DO)
}

/// The sticks of one pad: left and right, across and up.
type Rests = [Rest; 4];

/// The directions held on the sticks, `values` in the order of `Rests`.
pub(crate) fn stick_directions(values: [f32; 4]) -> Vec<&'static str> {
    const DIRECTIONS: [(&str, &str); 4] =
        [("LS X+", "LS X-"), ("LS Y+", "LS Y-"), ("RS X+", "RS X-"), ("RS Y+", "RS Y-")];
    let pushed = |(value, (plus, minus)): (f32, (&'static str, &'static str))| match value {
        v if v > 0.5 => Some(plus),
        v if v < -0.5 => Some(minus),
        _ => None,
    };
    values.into_iter().zip(DIRECTIONS).filter_map(pushed).collect()
}

/// What counts as held on a pad gilrs reads. On a pad it has no mapping for
/// (`mapped`), an axis taken for a stick that rests at an end shows the guess
/// is wrong, and then every button may be another one: better none than
/// wrong ones.
fn trusted(held: Vec<&'static str>, pushed: Pushed, mapped: bool, rests: &Rests) -> (Vec<&'static str>, Pushed) {
    if !mapped && rests.iter().any(Rest::is_no_stick) { Default::default() } else { (held, pushed) }
}

/// Each place of a layout by gilrs' name for the button there.
const PLACES: [(gilrs::Button, &str); 17] = [
    (gilrs::Button::South, "South"),
    (gilrs::Button::East, "East"),
    (gilrs::Button::West, "West"),
    (gilrs::Button::North, "North"),
    (gilrs::Button::LeftTrigger, "LB"),
    (gilrs::Button::RightTrigger, "RB"),
    (gilrs::Button::LeftTrigger2, "LT"),
    (gilrs::Button::RightTrigger2, "RT"),
    (gilrs::Button::LeftThumb, "LS"),
    (gilrs::Button::RightThumb, "RS"),
    (gilrs::Button::DPadUp, "Up"),
    (gilrs::Button::DPadDown, "Down"),
    (gilrs::Button::DPadLeft, "Left"),
    (gilrs::Button::DPadRight, "Right"),
    (gilrs::Button::Select, "Back"),
    (gilrs::Button::Start, "Start"),
    (gilrs::Button::Mode, "Guide"),
];

/// What a pad gilrs reads has held, by place, and how far its sticks and
/// triggers are pushed. Triggers are buttons on some pads and axes on
/// others, so both are looked at. `rests` is what is known of where its
/// sticks rest, `None` for a pad whose axes are certain.
fn sdl_held(pad: &gilrs::Gamepad, rests: Option<&mut Rests>) -> (Vec<&'static str>, Pushed) {
    use gilrs::{Axis, Button};
    let mut held: Vec<&'static str> = PLACES
        .iter()
        .filter(|(button, _)| pad.is_pressed(*button))
        .map(|(_, name)| *name)
        .collect();
    for (axis, name) in [(Axis::LeftZ, "LT"), (Axis::RightZ, "RT")] {
        if !held.contains(&name) && pad.value(axis) > 0.25 {
            held.push(name);
        }
    }
    let pulled = |button: Button, axis: Axis| {
        pad.button_data(button).map_or(0.0, |data| data.value()).max(pad.value(axis)).clamp(0.0, 1.0)
    };
    let triggers = [pulled(Button::LeftTrigger2, Axis::LeftZ), pulled(Button::RightTrigger2, Axis::RightZ)];
    let sticks = [Axis::LeftStickX, Axis::LeftStickY, Axis::RightStickX, Axis::RightStickY];
    let Some(rests) = rests else {
        let values = sticks.map(|axis| pad.value(axis));
        held.extend(stick_directions(values));
        return (held, Pushed { sticks: values, triggers });
    };
    let (now, mapped) = (Instant::now(), is_mapped(pad));
    let known = sticks_known(mapped, pad.vendor_id());
    let mut values = [0.0; 4];
    for ((value, axis), rest) in values.iter_mut().zip(sticks).zip(rests.iter_mut()) {
        *value = rest.look(pad.axis_data(axis).map(|data| data.value()), known, now);
    }
    held.extend(stick_directions(values));
    trusted(held, Pushed { sticks: values, triggers }, mapped, rests)
}

/// Whether gilrs has this pad on its list, rather than guessing its buttons.
fn is_mapped(pad: &gilrs::Gamepad) -> bool {
    pad.mapping_source() == gilrs::MappingSource::SdlMappings
}

/// Where a pad on gilrs' list has its buttons and sticks, for hid_pad.rs.
fn hid_layout(pad: &gilrs::Gamepad) -> crate::hid_pad::Layout {
    use gilrs::Axis;
    let axis = |axis: Axis| pad.axis_code(axis).map(|code| code.into_u32());
    let buttons = PLACES.iter().filter_map(|&(button, place)| Some((place, pad.button_code(button)?.into_u32())));
    let triggers = [(Axis::LeftZ, "LT"), (Axis::RightZ, "RT")];
    let triggers = triggers.into_iter().filter_map(|(each, place)| Some((place, axis(each)?)));
    let sticks = [Axis::LeftStickX, Axis::LeftStickY, Axis::RightStickX, Axis::RightStickY];
    crate::hid_pad::Layout::new(buttons.chain(triggers), sticks.map(axis))
}

/// Where a pad gilrs reads has each place, for the emulators: by Linux's code,
/// a stick's two ways as one (linux/evdev.rs).
#[cfg(not(windows))]
fn linux_places(pad: &gilrs::Gamepad) -> Vec<(&'static str, u32)> {
    use gilrs::Axis;
    let buttons = PLACES.iter().filter_map(|&(button, place)| Some((place, pad.button_code(button)?.into_u32())));
    let axes = [
        (Axis::LeftZ, "LT"),
        (Axis::RightZ, "RT"),
        (Axis::LeftStickX, "LS X"),
        (Axis::LeftStickY, "LS Y"),
        (Axis::RightStickX, "RS X"),
        (Axis::RightStickY, "RS Y"),
    ];
    buttons.chain(axes.into_iter().filter_map(|(axis, place)| Some((place, pad.axis_code(axis)?.into_u32())))).collect()
}

/// A pad as gilrs last saw it.
struct Seen {
    pad: Pad,
    vendor: Option<u16>,
    product: Option<u16>,
    /// Whether Windows takes it for a gamepad, and so lays out its buttons
    /// (`answers_through_xinput`).
    gamepad: bool,
    /// A pad Omoio reads over HID itself that gilrs doesn't list
    /// (`with_unlisted`).
    hid_only: bool,
    /// Whether gilrs guesses its buttons, so they may be read as others
    /// (`Doubt`).
    guessed: bool,
    held: Vec<&'static str>,
    /// How far gilrs says its sticks and triggers are pushed.
    pushed: Pushed,
}

impl Seen {
    fn answers_through_xinput(&self) -> bool {
        answers_through_xinput(self.vendor, self.product, self.gamepad)
    }

    fn is_switch_2(&self) -> bool {
        self.vendor.zip(self.product).is_some_and(|(vendor, product)| crate::switch_pro::is_switch_2(vendor, product))
    }

    /// A Joy-Con without its other half, which has too few buttons and one
    /// stick.
    fn is_half(&self) -> bool {
        is_joy_con(self.vendor, self.product)
    }

    /// Shown, but of no use to a player.
    fn is_unusable(&self) -> bool {
        self.is_switch_2() || self.is_half()
    }
}

fn is_joy_con(vendor: Option<u16>, product: Option<u16>) -> bool {
    vendor == Some(NINTENDO) && matches!(product, Some(JOY_CON_LEFT | JOY_CON_RIGHT))
}

/// The name gilrs gives each pad sony_pad.rs and switch_pro.rs read, which a
/// saved layout keeps: its entry in the SDL_GameControllerDB gilrs 0.11.2
/// carries (`SDL_GameControllerDB/gamecontrollerdb.txt`, the Windows lines
/// `030000004c050000e60c000000000000` and `f20d` for "PS5 Controller",
/// `c405`, `cc09` and `a00b` for "PS4 Controller",
/// `030000007e0500000920000000000000` for Nintendo's), found by the GUID
/// gilrs-core 0.6.8 makes from a pad's USB ids (`Gamepad::new`,
/// `windows_wgi/gamepad.rs`) and read through `map_name`. Joy-Cons, which
/// gilrs isn't asked about, have SDL's own names.
fn sdl_name(ids: (u16, u16)) -> &'static str {
    match ids {
        (NINTENDO, JOY_CON_PAIR) => JOY_CON_PAIR_NAME,
        (NINTENDO, JOY_CON_LEFT) => "Nintendo Switch Joy-Con (L)",
        (NINTENDO, JOY_CON_RIGHT) => "Nintendo Switch Joy-Con (R)",
        (NINTENDO, _) => "Nintendo Switch Pro Controller",
        (_, 0x0CE6 | 0x0DF2) => "PS5 Controller",
        _ => "PS4 Controller",
    }
}

/// Adds to `seen` the pads sony_pad.rs and switch_pro.rs read over HID
/// (`found`, by vendor and product id, in the order found) that gilrs doesn't
/// list, each named and numbered as gilrs would have, so a layout saved with
/// it listed still matches, with what its reports hold (`held`, by its ids
/// and how many with the same come before it).
///
/// gilrs lists pads through Windows.Gaming.Input, whose list "is initially
/// empty and will not list raw game controllers even if they are already
/// connected" (Microsoft Learn, `RawGameController.RawGameControllers`);
/// gilrs fills it from the events that follow, which it says need a window
/// of the program in focus (gilrs 0.11.2, `lib.rs`), and one controller
/// whose id Windows won't give stops gilrs starting at all
/// (`Gilrs::new` collects every `Gamepad::new` with `?`, gilrs-core 0.6.8,
/// `windows_wgi/gamepad.rs`). So a DualSense joy.cpl and Cemu's SDL saw was
/// missing from Omoio while a game was in front or from the start (GitHub
/// #37, and 17 reports on Discord, October to December 2026). Its reports
/// were being read all along. A Pro Controller comes through the same list.
///
/// A pad gilrs lists is matched to the reports in the order each finds
/// them, as `watch` matches them, so it isn't listed twice.
fn with_unlisted(seen: &mut Vec<Seen>, found: &[(u16, u16)], held: impl Fn((u16, u16), usize) -> Vec<&'static str>) {
    let mut before: HashMap<(u16, u16), usize> = HashMap::new();
    for &(vendor, product) in found {
        let at = before.entry((vendor, product)).or_insert(0);
        let nth = *at;
        *at += 1;
        let listed = seen
            .iter()
            .filter(|s| !s.hid_only && (s.vendor, s.product) == (Some(vendor), Some(product)))
            .count();
        if nth < listed {
            continue;
        }
        let name = sdl_name((vendor, product));
        let number = seen.iter().filter(|s| s.pad.name == name).count();
        seen.push(Seen {
            pad: Pad {
                device: format!("{name} {number}"),
                name: name.to_string(),
                handler: "SDL".to_string(),
                family: family_of(Some(vendor)).to_string(),
            },
            vendor: Some(vendor),
            product: Some(product),
            gamepad: false,
            hid_only: true,
            guessed: false,
            held: held((vendor, product), nth),
            pushed: Pushed::default(),
        });
    }
}

/// Every pad Omoio reads over HID itself, for `with_unlisted`: of the Joy-Cons,
/// `left` and `right` of them, each pair and then those left over.
fn read_over_hid(sonys: &[crate::sony_pad::Found], pros: usize, (left, right): (usize, usize)) -> Vec<(u16, u16)> {
    let pairs = left.min(right);
    let nintendos = [(PRO_CONTROLLER, pros), (JOY_CON_PAIR, pairs), (JOY_CON_LEFT, left - pairs), (JOY_CON_RIGHT, right - pairs)];
    let nintendos = nintendos.into_iter().flat_map(|(product, count)| std::iter::repeat_n((NINTENDO, product), count));
    sonys.iter().map(|pad| (SONY, pad.product)).chain(nintendos).collect()
}

/// What a pad gilrs doesn't list holds: its last report, which from a Sony
/// pad has to have come recently enough to count (`FRESH`).
fn reported((vendor, product): (u16, u16), nth: usize) -> Vec<&'static str> {
    match (vendor, product) {
        (NINTENDO, JOY_CON_PAIR) => return crate::switch_pro::pair(nth).unwrap_or_default().0,
        (NINTENDO, PRO_CONTROLLER) => return crate::switch_pro::reported(nth),
        (NINTENDO, _) => return Vec::new(),
        _ => {}
    }
    crate::sony_pad::heard(product, nth)
        .filter(|heard| Instant::now().saturating_duration_since(heard.at) < FRESH)
        .map(|heard| heard.held)
        .unwrap_or_default()
}

/// Whether a pad gilrs reads is one XInput also answers for. Microsoft's own
/// are, and so is a pad Windows.Gaming.Input takes for a gamepad, such as a
/// PowerA or PDP Xbox pad: gilrs gives exactly those no uuid
/// (`Gamepad::new`, `Uuid::nil()` when `WgiGamepad::FromGameController`
/// succeeds, gilrs-core 0.6.8's `windows_wgi/gamepad.rs`, read 8 October
/// 2026). Listed twice, the second one took a player of its own.
///
/// The DualSense and the DualShock 4 are never one. Windows 11 takes them for
/// gamepads all the same where its own list of pads has them, which goes by
/// USB ids alone (`HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\GameInput\Devices`,
/// build 26300, read 2 January 2027). Omoio showed their buttons as an Xbox
/// pad's, and hid them beside one.
fn answers_through_xinput(vendor: Option<u16>, product: Option<u16>, gamepad: bool) -> bool {
    vendor == Some(MICROSOFT) || (gamepad && crate::sony_pad::reads(vendor, product).is_none())
}

/// How the buttons of a pad gilrs lists are marked. One XInput answers for is
/// laid out like an Xbox pad, whoever made it.
fn listed_family(vendor: Option<u16>, product: Option<u16>, gamepad: bool) -> &'static str {
    if answers_through_xinput(vendor, product, gamepad) { "xbox" } else { family_of(vendor) }
}

/// vJoy's USB vendor id, and its product ids: 0xBEAD in Shaul Eizikovich's
/// vJoy (shauleiz/vJoy, `inc/public.h` lines 76 and 77) and in njz3's fork
/// with force feedback, 0x0FFB in that fork without it (njz3/vJoy,
/// `inc/public.h` lines 110 to 118, both read 14 October 2026). 0x1FFB is
/// the fork's third, left in its source as a comment (line 116). vJoy is a
/// joystick only a program moves, such as a mapper or a script, and
/// Windows lists it as "vJoy Device" (reported 10 October 2026).
const VJOY: u16 = 0x1234;
const VJOY_PRODUCTS: [u16; 3] = [0xBEAD, 0x0FFB, 0x1FFB];

/// Whether a pad is a joystick no hand holds, which is never given to a
/// player unless someone picks it. Pads that stand in for a real one in
/// someone's hands, such as the Xbox pads DS4Windows makes with ViGEm, are
/// not: they are read through XInput, and people set them up to play on.
fn is_virtual_joystick(vendor: Option<u16>, product: Option<u16>) -> bool {
    vendor == Some(VJOY) && product.is_some_and(|product| VJOY_PRODUCTS.contains(&product))
}

/// The pads among `connected` that a player may be given without anyone
/// choosing them, as pads plugged in are when Play is pressed: all but a
/// joystick no hand holds (`is_virtual_joystick`). That one can still be
/// picked on the Controller screen.
///
/// Nor is a controller made for the Switch 2, which Omoio can't read
/// (`switch_pro::is_switch_2`). One was "connected but wasnt working at all"
/// (Discord, ticket 47, 13 November 2026). Nor is one Joy-Con by itself.
///
/// Nor is a pad only HID shows (`with_unlisted`), or a Sony pad Windows takes
/// for a gamepad, while an XInput pad is plugged in: DS4Windows and the like
/// read such a pad and stand an Xbox pad in for it, and Omoio, which missed
/// the first and hid the second, gave it to nobody before. It can be picked,
/// and plays as player 1 when nothing else is plugged in.
pub fn seatable(connected: &[Pad]) -> Vec<Pad> {
    // Only looks at what has been seen, so asking never starts anything.
    let seen = seen().lock().unwrap();
    let xinput = connected.iter().any(|pad| pad.handler == "XInput");
    let left_out =
        |pad: &Pad| seen.as_ref().is_some_and(|seen| seen.iter().any(|s| s.pad.device == pad.device && !may_seat(s, xinput)));
    connected.iter().filter(|pad| !left_out(pad)).cloned().collect()
}

/// `connected` without Sony's wireless adapters no pad is on, for handing
/// pads out: Windows lists an empty one too, and it would take a player's
/// place from the pad in their hands. With no other pad to give anyone they
/// stay, as the pad may only be switched on once the game has started.
pub fn awake(connected: &[Pad]) -> Vec<Pad> {
    or_all(without_idle(connected), connected, seatable)
}

fn or_all(on: Vec<Pad>, connected: &[Pad], seatable: impl Fn(&[Pad]) -> Vec<Pad>) -> Vec<Pad> {
    if seatable(&on).is_empty() { connected.to_vec() } else { on }
}

/// `connected` without the adapters no pad is on.
fn without_idle(connected: &[Pad]) -> Vec<Pad> {
    let adapters = adapters(seen().lock().unwrap().as_deref().unwrap_or_default());
    if adapters.is_empty() {
        return connected.to_vec();
    }
    let found = crate::sony_pad::found().iter().filter(|pad| pad.product == DS4_ADAPTER).count();
    let idle = idle_adapters(adapters, found, adapter_has_pad);
    connected.iter().filter(|pad| !idle.contains(&pad.device)).cloned().collect()
}

fn adapters(seen: &[Seen]) -> Vec<String> {
    let adapters = seen.iter().filter(|s| (s.vendor, s.product) == (Some(SONY), Some(DS4_ADAPTER)));
    adapters.map(|s| s.pad.device.clone()).collect()
}

/// The `adapters` with no pad on them. Omoio reads the first `found` of
/// them. One it can't open may well have a pad.
fn idle_adapters(adapters: Vec<String>, found: usize, has_pad: impl Fn(usize) -> bool) -> Vec<String> {
    let read = adapters.into_iter().take(found).enumerate();
    read.filter(|&(nth, _)| !has_pad(nth)).map(|(_, device)| device).collect()
}

/// Whether a pad is heard through the `nth` adapter.
fn adapter_has_pad(nth: usize) -> bool {
    crate::sony_pad::heard(DS4_ADAPTER, nth).is_some_and(|heard| heard.at.elapsed() < FRESH)
}

/// The pads among `connected` made for the Switch 2, whose player is waiting
/// for one that works, as Omoio 0.5.0 gave them out, and the Joy-Cons without
/// their other half.
pub fn unusable(connected: &[Pad]) -> Vec<Pad> {
    let seen = seen().lock().unwrap();
    let is_one = |pad: &&Pad| seen.iter().flatten().any(|s| s.pad.device == pad.device && s.is_unusable());
    connected.iter().filter(is_one).cloned().collect()
}

/// 8BitDo's USB vendor id.
const EIGHT_BIT_DO: u16 = 0x2DC8;

/// A pad plugged in whose buttons Omoio may read as others, for the
/// Controller screen to say so and how to put that right.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct Doubt {
    pub name: String,
    /// An 8BitDo pad outside its XInput mode. Cemu and Dolphin can't be told
    /// of one (backends/cemu/sdl.rs, `KNOWN`), so it is one even when its
    /// buttons are known.
    pub eight_bit_do: bool,
}

/// The pads in doubt among those plugged in.
pub fn in_doubt() -> Vec<Doubt> {
    watch();
    let mut doubts = doubts(seen().lock().unwrap().as_deref().unwrap_or_default());
    // On Linux every emulator is told of an 8BitDo pad as of any (linux/evdev.rs).
    doubts.retain(|doubt| cfg!(windows) || !doubt.eight_bit_do);
    doubts
}

fn doubts(seen: &[Seen]) -> Vec<Doubt> {
    seen.iter()
        .filter(|s| !(s.hid_only || s.is_switch_2() || is_virtual_joystick(s.vendor, s.product)))
        .filter(|s| !s.answers_through_xinput())
        .map(|s| (s, s.vendor == Some(EIGHT_BIT_DO)))
        .filter(|(s, eight_bit_do)| s.guessed || *eight_bit_do)
        .map(|(s, eight_bit_do)| Doubt { name: s.pad.name.clone(), eight_bit_do })
        .collect()
}

fn may_seat(pad: &Seen, xinput: bool) -> bool {
    has_a_press(pad) && !(xinput && (pad.hid_only || pad.gamepad))
}

/// The pads plugged in that the player can be asked to press a button on: all
/// but one Omoio can't read and a joystick no hand holds. Wider than
/// `seatable`, since pressing a pad is choosing it.
pub fn to_press() -> Vec<Pad> {
    let mut connected = connected();
    let seen = seen().lock().unwrap();
    connected.retain(|pad| !seen.iter().flatten().any(|s| s.pad.device == pad.device && !has_a_press(s)));
    connected
}

fn has_a_press(pad: &Seen) -> bool {
    !(pad.is_unusable() || is_virtual_joystick(pad.vendor, pad.product))
}

/// Which Joy-Con, "left" or "right", is the only one here, so the Controller
/// screen can say it takes both.
pub fn lone_joy_con() -> Option<&'static str> {
    watch();
    lone_half(crate::switch_pro::joy_cons())
}

fn lone_half(joy_cons: (usize, usize)) -> Option<&'static str> {
    match joy_cons {
        (1.., 0) => Some("left"),
        (0, 1..) => Some("right"),
        _ => None,
    }
}

/// Whether a controller made for the Switch 2 is plugged in, so the
/// Controller screen can say Omoio doesn't support it. Asked of the pad
/// itself, never of an Xbox pad Steam stands in for it.
pub fn has_switch_2() -> bool {
    crate::switch_pro::game_controllers().iter().any(|&(vendor, product)| crate::switch_pro::is_switch_2(vendor, product))
}

/// Whether Linux has a Bluetooth radio, each of which has a folder here.
#[cfg(not(windows))]
pub fn has_bluetooth() -> bool {
    std::fs::read_dir("/sys/class/bluetooth").is_ok_and(|mut radios| radios.next().is_some())
}

/// Whether Windows has a Bluetooth radio to use now, asked the way Dolphin
/// asks before it looks for Wii Remotes (`EnumerateRadios`, Core/HW/
/// WiimoteReal/IOWin.cpp line 196, Dolphin 2609a). Looked up as it is needed,
/// not linked, so a Windows without that DLL still starts Omoio.
#[cfg(windows)]
pub fn has_bluetooth() -> bool {
    use windows::core::{s, w};
    use windows::Win32::Devices::Bluetooth::BLUETOOTH_FIND_RADIO_PARAMS;
    use windows::Win32::Foundation::{CloseHandle, HANDLE};
    use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryExW, LOAD_LIBRARY_SEARCH_SYSTEM32};
    type FindFirst = unsafe extern "system" fn(*const BLUETOOTH_FIND_RADIO_PARAMS, *mut HANDLE) -> HANDLE;
    type FindClose = unsafe extern "system" fn(HANDLE) -> i32;

    // SAFETY: both functions have the shape bluetoothapis.h gives them, the
    // DLL is never unloaded, and what the first opened is closed once.
    unsafe {
        let Ok(dll) = LoadLibraryExW(w!("bluetoothapis.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32) else {
            return false;
        };
        let (Some(first), Some(close)) =
            (GetProcAddress(dll, s!("BluetoothFindFirstRadio")), GetProcAddress(dll, s!("BluetoothFindRadioClose")))
        else {
            return false;
        };
        let first: FindFirst = std::mem::transmute(first);
        let close: FindClose = std::mem::transmute(close);
        let params = BLUETOOTH_FIND_RADIO_PARAMS { dwSize: std::mem::size_of::<BLUETOOTH_FIND_RADIO_PARAMS>() as u32 };
        let mut radio = HANDLE::default();
        let found = first(&params, &mut radio);
        if found.0.is_null() {
            return false;
        }
        let _ = CloseHandle(radio);
        close(found);
        true
    }
}

/// What is kept of a DualSense or DualShock 4 between looks, to tell whether
/// gilrs still hears it.
#[derive(Debug, Clone, PartialEq)]
struct Hearing {
    /// The buttons gilrs has held since it last saw them change
    /// (`sony_pad::buttons`).
    buttons: Vec<&'static str>,
    /// How many times the pad's reports had seen its buttons change by then.
    reported: u64,
    /// Whether gilrs has missed what the reports say, and so is not used
    /// until it sees a change of its own.
    deaf: bool,
}

impl Hearing {
    fn new(gilrs: &[&'static str], heard: Option<&crate::sony_pad::Heard>) -> Self {
        Self {
            buttons: crate::sony_pad::buttons(gilrs),
            reported: heard.map_or(0, |heard| heard.changes),
            deaf: false,
        }
    }
}

/// A report counts only this soon after it came. SDL takes half a second
/// without a report from one of these pads on Bluetooth as a sign it may be
/// gone (`BLUETOOTH_DISCONNECT_TIMEOUT_MS`, `SDL_hidapi_ps5.c` lines 44 and
/// 1560, `SDL_hidapi_ps4.c` lines 45 and 1303, release-3.4.0), so a pad
/// that is there sends more often than that, held buttons or not.
const FRESH: Duration = Duration::from_millis(500);
/// When gilrs hears a pad it sees a change within a few tens of
/// milliseconds of the pad's report: its Windows.Gaming.Input thread looks
/// every 8 ms (`EVENT_THREAD_SLEEP_TIME`, gilrs-core 0.6.8's
/// `windows_wgi/gamepad.rs`) and the thread in `watch` every 16. One that
/// hasn't after this long, or has missed this many changes, is taken not to
/// hear the pad.
const MISSED_FOR: Duration = Duration::from_millis(250);
const MISSED_CHANGES: u64 = 3;

/// What is held on a DualSense or DualShock 4, from what gilrs holds and
/// what the pad's own reports last said (sony_pad.rs).
///
/// - A full report over Bluetooth is one gilrs can't read at all, so it is
///   always what counts.
/// - Otherwise gilrs is read, as it was before Omoio read these reports, but
///   for a pad gilrs doesn't hear: one whose reports show changes to its
///   buttons that gilrs hasn't seen, `MISSED_CHANGES` of them or one
///   `MISSED_FOR` ago that still differs. gilrs says Windows.Gaming.Input
///   needs a window of the program in focus to hear pads (gilrs 0.11.2,
///   `lib.rs`), which a game in front takes. Once gilrs sees a change of its
///   own it is read again.
///
/// Buttons alone are compared: a stick or trigger near the line can count
/// for one and not the other. Where gilrs hears the pad, each change in its
/// reports reaches gilrs too within a look or two, so a pad no game has
/// switched reads as it did through gilrs alone.
fn sony_held(
    gilrs: Vec<&'static str>,
    heard: Option<&crate::sony_pad::Heard>,
    hearing: &mut Hearing,
    now: Instant,
) -> Vec<&'static str> {
    let buttons = crate::sony_pad::buttons(&gilrs);
    if buttons != hearing.buttons {
        *hearing = Hearing::new(&gilrs, heard);
    }
    let Some(heard) = heard.filter(|heard| now.saturating_duration_since(heard.at) < FRESH) else {
        return gilrs;
    };
    if heard.full {
        return heard.held.clone();
    }
    if !hearing.deaf {
        let missed = heard.changes.saturating_sub(hearing.reported);
        let late = now.saturating_duration_since(heard.changed) >= MISSED_FOR
            && crate::sony_pad::buttons(&heard.held) != hearing.buttons;
        hearing.deaf = missed >= MISSED_CHANGES || (missed > 0 && late);
    }
    if hearing.deaf {
        heard.held.clone()
    } else {
        gilrs
    }
}

/// `None` until gilrs has had its first look.
fn seen() -> &'static Mutex<Option<Vec<Seen>>> {
    static SEEN: OnceLock<Mutex<Option<Vec<Seen>>>> = OnceLock::new();
    SEEN.get_or_init(|| Mutex::new(None))
}

/// Set by `rescan` to have gilrs started again before its next look, and
/// cleared once that look is published.
static LOOK_AGAIN: AtomicBool = AtomicBool::new(false);

/// What the pads look like to Omoio, for its log (omoio_log.rs): whether
/// gilrs started, what it lists, which Sony pads HID shows, every game
/// controller Windows has as a HID device (`others`), and what Omoio shows,
/// which together say why a pad someone has isn't there.
fn describe(
    gilrs: &Result<(), String>,
    seen: &[Seen],
    found: &[crate::sony_pad::Found],
    others: &[(u16, u16)],
    shown: &[Pad],
    apart: Option<usize>,
) -> String {
    let ids = |vendor: Option<u16>, product: Option<u16>| match (vendor, product) {
        (Some(vendor), Some(product)) => format!("{vendor:04x}:{product:04x}"),
        _ => "no ids".to_string(),
    };
    let gilrs = match gilrs {
        Ok(()) => {
            let listed: Vec<String> = seen
                .iter()
                .filter(|s| !s.hid_only)
                .map(|s| {
                    let guessed = if s.guessed { ", buttons guessed" } else { "" };
                    format!("{} ({}{guessed})", s.pad.name, ids(s.vendor, s.product))
                })
                .collect();
            format!("gilrs lists [{}]", listed.join(", "))
        }
        Err(why) => format!("gilrs didn't start ({why})"),
    };
    let found: Vec<String> = found
        .iter()
        .map(|pad| format!("054c:{:04x} {}", pad.product, if pad.bluetooth { "Bluetooth" } else { "cable" }))
        .collect();
    let others: Vec<String> = others.iter().map(|&(vendor, product)| ids(Some(vendor), Some(product))).collect();
    let shown: Vec<&str> = shown.iter().map(|pad| pad.device.as_str()).collect();
    let apart = apart.map(|slot| format!("; the friend's is in slot {}", slot + 1)).unwrap_or_default();
    format!(
        "Pads: {gilrs}; Sony pads over HID [{}]; Windows has [{}]; Omoio shows [{}]{apart}",
        found.join(", "),
        others.join(", "),
        shown.join(", ")
    )
}

/// Pads the controller list in gilrs 0.11.2 came out too early for, such as
/// the 8BitDo Ultimate 2C that is 2dc8:310a. gilrs keeps its own line where it
/// has one (`GilrsBuilder::build` adds its list last).
const MORE_MAPPINGS: &str = include_str!("more_mappings.txt");

/// Starts the thread that owns gilrs the first time a pad is asked about, and
/// waits a moment for its first look so that question gets a real answer.
///
/// gilrs keeps every pad it has seen for as long as it lives. One that leaves
/// stays on its list, unconnected, and when that connection comes back it is
/// matched by the id Windows gives the connection and keeps the controller
/// object it had the first time, which its ids are read from (`handle_event`
/// and `Gamepad::vendor_id` in gilrs-core 0.6.8's `windows_wgi/gamepad.rs`).
/// So once a pad leaves, or `rescan` asks, gilrs is started again, and every
/// pad plugged in is seen as new, as it is when Omoio starts. The old one
/// stops its own thread as it goes (its `Drop`). Rumble is left off: Omoio
/// never rumbles a pad, and gilrs 0.11.2's rumble thread runs on after its
/// gilrs is gone (`ff/server.rs`).
fn watch() {
    static STARTED: OnceLock<()> = OnceLock::new();
    STARTED.get_or_init(|| {
        crate::switch_pro::watch();
        crate::sony_pad::watch();
        std::thread::spawn(|| {
            let start = || {
                #[cfg(windows)]
                let more = MORE_MAPPINGS;
                #[cfg(not(windows))]
                let more = &format!("{MORE_MAPPINGS}\n{}", crate::linux::evdev::look());
                let started = gilrs::GilrsBuilder::new()
                    .with_force_feedback(false)
                    .add_mappings(more)
                    .build()
                    .map_err(|e| e.to_string());
                #[cfg(not(windows))]
                crate::linux::evdev::hand_on_nothing();
                started
            };
            // Without gilrs, XInput pads and the pads read over HID are
            // still listed, and it is tried again whenever `rescan` asks.
            let mut gilrs = start();
            // Each Sony pad's `Hearing`, by device, kept while gilrs is
            // started again, since the pad is the same.
            let mut hearings: HashMap<String, Hearing> = HashMap::new();
            // Where each other pad's sticks rest, by device and ids. Kept
            // once the pad is gone too: gilrs started again hears nothing of
            // an axis until it moves.
            let mut rests: HashMap<(String, Option<u16>, Option<u16>), Rests> = HashMap::new();
            let mut logged = String::new();
            let mut listed = 0;
            let mut looks: u32 = 0;
            loop {
                let asked = LOOK_AGAIN.load(Ordering::SeqCst);
                let mut left = false;
                if let Ok(gilrs) = gilrs.as_mut() {
                    while let Some(event) = gilrs.next_event() {
                        left |= matches!(event.event, gilrs::EventType::Disconnected);
                        // Linux's pads are looked at only as gilrs starts.
                        left |= cfg!(not(windows)) && matches!(event.event, gilrs::EventType::Connected);
                    }
                }
                #[cfg(not(windows))]
                {
                    left |= crate::linux::evdev::changed();
                }
                if left || asked {
                    match start() {
                        Ok(fresh) => gilrs = Ok(fresh),
                        Err(why) if gilrs.is_err() => gilrs = Err(why),
                        Err(_) => {}
                    }
                }
                // Pads of the same name are numbered from zero, which tells
                // two identical controllers apart in the saved layout. RPCS3
                // names them its own way; backends/rpcs3/controllers.rs turns
                // this name into RPCS3's.
                let mut named: HashMap<String, u32> = HashMap::new();
                // Pro Controllers are matched to the ones switch_pro.rs reads
                // in the order each finds them.
                let mut pros = 0;
                // Sony's pads likewise, among those of the same model.
                let mut sonys: HashMap<u16, usize> = HashMap::new();
                // And the ones hid_pad.rs reads.
                let mut others: HashMap<(u16, u16), usize> = HashMap::new();
                let gamepads: Vec<gilrs::Gamepad> = match gilrs.as_ref() {
                    Ok(gilrs) => {
                        let pads = gilrs.gamepads().map(|(_, pad)| pad);
                        pads.filter(|pad| !is_joy_con(pad.vendor_id(), pad.product_id())).collect()
                    }
                    Err(_) => Vec::new(),
                };
                #[cfg(not(windows))]
                let gamepads = crate::linux::evdev::in_order(gamepads);
                let mut now = gamepads
                    .into_iter()
                    .map(|pad| {
                        let name = pad.map_name().unwrap_or(pad.name()).to_string();
                        let at = named.entry(name.clone()).or_insert(0);
                        let device = format!("{name} {at}");
                        *at += 1;
                        #[cfg(not(windows))]
                        crate::linux::evdev::learn(&device, &name, &pad, || linux_places(&pad));
                        let gamepad = pad.uuid() == [0; 16];
                        let ids = (pad.vendor_id(), pad.product_id());
                        // A gamepad comes laid out by Windows, and Omoio
                        // knows Sony's and the Pro Controller.
                        let certain = gamepad
                            || ids == (Some(NINTENDO), Some(PRO_CONTROLLER))
                            || crate::sony_pad::reads(ids.0, ids.1).is_some();
                        let rests = if certain {
                            None
                        } else {
                            Some(rests.entry((device.clone(), ids.0, ids.1)).or_default())
                        };
                        let (mut held, pushed) = sdl_held(&pad, rests);
                        let guessed = !certain && !is_mapped(&pad);
                        // One whose buttons or sticks may be others than
                        // gilrs says stays out of the games.
                        if !certain && sticks_known(!guessed, ids.0) {
                            if let (Some(vendor), Some(product)) = ids {
                                let nth = others.entry((vendor, product)).or_insert(0);
                                crate::hid_pad::learn(&device, (vendor, product), *nth, || hid_layout(&pad));
                                *nth += 1;
                            }
                        }
                        if ids == (Some(NINTENDO), Some(PRO_CONTROLLER)) {
                            if let Some(full) = crate::switch_pro::held(pros) {
                                held = full;
                            }
                            pros += 1;
                        }
                        if let Some(product) = crate::sony_pad::reads(pad.vendor_id(), pad.product_id()) {
                            let nth = sonys.entry(product).or_insert(0);
                            let heard = crate::sony_pad::heard(product, *nth);
                            *nth += 1;
                            let hearing = hearings
                                .entry(device.clone())
                                .or_insert_with(|| Hearing::new(&held, heard.as_ref()));
                            held = sony_held(held, heard.as_ref(), hearing, Instant::now());
                        }
                        Seen {
                            pad: Pad {
                                device,
                                name,
                                handler: "SDL".to_string(),
                                family: listed_family(ids.0, ids.1, gamepad).to_string(),
                            },
                            vendor: pad.vendor_id(),
                            product: pad.product_id(),
                            gamepad,
                            hid_only: false,
                            guessed,
                            held,
                            pushed,
                        }
                    })
                    .collect::<Vec<Seen>>();
                let found = crate::sony_pad::found();
                with_unlisted(&mut now, &read_over_hid(&found, crate::switch_pro::found(), crate::switch_pro::joy_cons()), reported);
                hearings.retain(|device, _| now.iter().any(|s| s.pad.device == *device));
                // As a pad comes or goes, and otherwise every two seconds or
                // so: asking XInput about an empty slot takes a while, and
                // this thread runs all through a game, where a description
                // made at every look would be thrown away 60 times a second.
                if looks % 128 == 0 || left || asked || now.len() != listed {
                    listed = now.len();
                    let slots = xinput_in_use();
                    SLOTS.lock().unwrap().clone_from(&slots);
                    let status = gilrs.as_ref().map(|_| ()).map_err(Clone::clone);
                    let described = describe(
                        &status,
                        &now,
                        &found,
                        &crate::switch_pro::game_controllers(),
                        &shown(&slots, &now, apart()),
                        apart(),
                    );
                    if described != logged {
                        crate::omoio_log::line(&described);
                        logged = described;
                    }
                }
                looks = looks.wrapping_add(1);
                #[cfg(not(windows))]
                crate::linux::evdev::keep(|device| {
                    let pad = now.iter().find(|s| s.pad.device == device)?;
                    let off = pad.pushed.sticks.iter().chain(&pad.pushed.triggers).any(|value| value.abs() > 0.15);
                    (off || !pad.held.is_empty()).then_some(pad.held.is_empty())
                });
                *seen().lock().unwrap() = Some(now);
                if asked {
                    LOOK_AGAIN.store(false, Ordering::SeqCst);
                }
                std::thread::sleep(Duration::from_millis(16));
            }
        });
    });
    for _ in 0..50 {
        if seen().lock().unwrap().is_some() {
            return;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// Has gilrs look at the pads plugged in afresh, as it does when Omoio
/// starts, and waits a moment for that look. Asked before a game starts:
/// gilrs hears of pads coming and going through Windows.Gaming.Input, whose
/// events gilrs notes need a window of Omoio's in focus (gilrs 0.11.2,
/// `lib.rs`, on Windows), so a pad that came or went while a game was in
/// front may not have been heard of.
pub fn rescan() {
    watch();
    LOOK_AGAIN.store(true, Ordering::SeqCst);
    for _ in 0..50 {
        if !LOOK_AGAIN.load(Ordering::SeqCst) {
            return;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// Every program running, by process id and name. It takes a moment, so not
/// on a thread anything waits for.
pub fn processes() -> Vec<(u32, String)> {
    use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, System};
    let mut system = System::new();
    system.refresh_processes_specifics(ProcessesToUpdate::All, true, ProcessRefreshKind::nothing());
    system.processes().iter().map(|(pid, process)| (pid.as_u32(), process.name().to_string_lossy().into_owned())).collect()
}

/// Whether Steam is among the programs running. It can take a pad, or only
/// its Xbox button, for its own use.
pub fn has_steam(running: &[(u32, String)]) -> bool {
    running.iter().any(|(_, name)| name.eq_ignore_ascii_case(if cfg!(windows) { "steam.exe" } else { "steam" }))
}

/// Says in Omoio's log when a game starts with Steam open, so a report of a
/// pad that works only in part shows it (codelotus, Discord, 20 November
/// 2026, whose pad worked again with Steam closed).
pub fn note_steam() {
    std::thread::spawn(|| {
        if has_steam(&processes()) {
            crate::omoio_log::line("Pads: Steam is open as this game starts");
        }
    });
}

/// The pads the last game started with, or hears once they come, by device.
static AT_START: Mutex<Vec<String>> = Mutex::new(Vec::new());

/// Keeps which pads the running game has: the ones plugged in as it starts
/// (controllers.rs, `before_launch`), which its emulator was told about, and
/// the players' pads it hears once they come (`hears_later`). `given` are the
/// players' pads: an adapter with no pad on it is the game's only when one of
/// them has it.
pub fn note_start(connected: &[Pad], given: &[&Pad], later: &[Pad]) {
    *AT_START.lock().unwrap() = at_start(&without_idle(connected), connected, given, later);
    *GIVEN.lock().unwrap() = given.iter().map(|&pad| pad.clone()).collect();
}

/// The players' pads the running game started with, in their order.
static GIVEN: Mutex<Vec<Pad>> = Mutex::new(Vec::new());

/// Whether more than one player has something here to play the running game
/// with. A friend's pad isn't here (`keep_apart`).
pub fn several_play() -> bool {
    let given = GIVEN.lock().unwrap().clone();
    given.len() > 1 && playing(&given, &without_idle(&connected_lately())) > 1
}

/// A pad read through DS4Windows or Steam is here twice, as itself and as the
/// Xbox pad made of it, and each is given to a player. So pads of the two
/// kinds count as the same ones: two people with one of each are missed, which
/// is better than taking everyone who plays alone that way for two.
fn playing(given: &[Pad], here: &[Pad]) -> usize {
    let theirs = |xinput: bool| {
        let of_kind = here.iter().filter(|pad| (pad.handler == "XInput") == xinput);
        of_kind.filter(|pad| given.iter().any(|had| had.device == pad.device)).count()
    };
    usize::from(given.iter().any(Pad::is_keyboard)) + theirs(true).max(theirs(false))
}

fn at_start(on: &[Pad], connected: &[Pad], given: &[&Pad], later: &[Pad]) -> Vec<String> {
    let theirs = connected.iter().filter(|pad| given.iter().any(|had| had.device == pad.device));
    on.iter().chain(theirs).chain(later).map(|pad| pad.device.clone()).collect()
}

/// Whether a pad is plugged in now that the running game doesn't hear.
/// The emulator was given the players' pads as the game started, so one
/// plugged in since plays nothing in it: its Guide or PS button still opens
/// Omoio's menu, which Omoio reads itself, and nothing else does (Discord,
/// seblator, a pad plugged in with player 1 on the keyboard and mouse).
pub fn plugged_since_start() -> bool {
    let at_start = AT_START.lock().unwrap().clone();
    without_idle(&connected()).iter().any(|pad| !at_start.contains(&pad.device))
}

/// Which XInput slots have a pad in them, the friend's as well
/// (`keep_apart`): `shown` leaves it out.
pub fn xinput_in_use() -> Vec<usize> {
    (0..4).filter(|&slot| xinput_state(slot as u32).is_some()).collect()
}

/// The XInput slots that answered at the last look `watch` took at them.
static SLOTS: Mutex<Vec<usize>> = Mutex::new(Vec::new());

/// `connected`, for a caller that looks many times a second: a pad new in an
/// XInput slot shows within two seconds or so, as asking about an empty slot
/// takes Windows a while and would hold up every look.
pub fn connected_lately() -> Vec<Pad> {
    watch();
    let slots = SLOTS.lock().unwrap().clone();
    let seen = seen().lock().unwrap();
    shown(&slots, seen.as_deref().unwrap_or_default(), apart())
}

/// The pads plugged in right now, XInput ones first since that is what most
/// people have.
pub fn connected() -> Vec<Pad> {
    let slots = xinput_in_use();
    watch();
    let seen = seen().lock().unwrap();
    shown(&slots, seen.as_deref().unwrap_or_default(), apart())
}

/// Waits until no pad holds any of `buttons`, for up to a second. A game
/// given the pad while a button is still down takes that button as a press.
pub fn until_let_go(buttons: &[&str]) {
    let until = std::time::Instant::now() + std::time::Duration::from_secs(1);
    while std::time::Instant::now() < until && held_anywhere().iter().any(|held| buttons.contains(held)) {
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
}

/// The pads in XInput slots `slots`, then those in `seen`, but for the ones
/// XInput answers for, which were listed through it already. The pad in slot
/// `apart` is left out, but its slot still counts as one in use: gilrs sees
/// that pad too, and would otherwise bring it back for a host with only a
/// DualSense.
fn shown(slots: &[usize], seen: &[Seen], apart: Option<usize>) -> Vec<Pad> {
    let mut found: Vec<Pad> = slots.iter().filter(|&&slot| Some(slot) != apart).map(|&slot| xinput_slot(slot)).collect();
    found.extend(
        seen.iter()
            .filter(|s| slots.is_empty() || !s.answers_through_xinput())
            .map(|s| s.pad.clone()),
    );
    found
}

/// The game controllers Windows' own joystick functions answer for
/// (`joyGetNumDevs`, `joyGetPosEx`, `joyGetDevCapsW`, Microsoft Learn), by
/// USB vendor and product id, the ones joy.cpl's older list shows. Asked
/// only when Omoio has no pad to show, to tell "nothing is plugged in"
/// from "something is, and Omoio can't read it".
pub fn windows_lists() -> Vec<(u16, u16)> {
    let mut listed = joysticks();
    if apart().is_some() {
        // The friend's pad is an Xbox 360 one. Any other of those here is
        // the same to this count.
        if let Some(at) = listed.iter().position(|&ids| ids == (MICROSOFT, XBOX_360)) {
            listed.remove(at);
        }
    }
    listed
}

/// Microsoft's Xbox 360 controller, which the pad plugged in for a friend
/// says it is (`EmulationTargetXUSB`, ViGEmBus v1.22.0,
/// `sys/XusbPdo.hpp`).
const XBOX_360: u16 = 0x028E;

#[cfg(windows)]
fn joysticks() -> Vec<(u16, u16)> {
    use windows::Win32::Media::Multimedia::{
        joyGetDevCapsW, joyGetNumDevs, joyGetPosEx, JOYCAPSW, JOYINFOEX,
    };
    // Every axis, the hat and the buttons (`JOY_RETURNALL`, joystickapi.h).
    const JOY_RETURNALL: u32 = 0xFF;
    // Each call fills in only the struct it is handed, sized as it asks.
    unsafe {
        (0..joyGetNumDevs())
            .filter_map(|id| {
                let mut info = JOYINFOEX {
                    dwSize: std::mem::size_of::<JOYINFOEX>() as u32,
                    dwFlags: JOY_RETURNALL,
                    ..Default::default()
                };
                if joyGetPosEx(id, &mut info) != 0 {
                    return None;
                }
                let mut caps = JOYCAPSW::default();
                if joyGetDevCapsW(id as usize, &mut caps, std::mem::size_of::<JOYCAPSW>() as u32) != 0 {
                    return Some((0, 0));
                }
                Some((caps.wMid, caps.wPid))
            })
            .collect()
    }
}

#[cfg(not(windows))]
fn joysticks() -> Vec<(u16, u16)> {
    Vec::new()
}

/// What is held on a pad right now, by place. `None` when it does not
/// answer, which is how a pad being switched on or off shows.
pub fn held(device: &str) -> Option<Vec<&'static str>> {
    if let Some(slot) = device
        .strip_prefix("XInput Pad #")
        .and_then(|number| number.parse::<u32>().ok())
        .filter(|number| (1..=4).contains(number))
    {
        return own_xinput_state(slot - 1).map(|(held, _)| held);
    }
    watch();
    let seen = seen().lock().unwrap();
    seen.as_ref()?
        .iter()
        .find(|s| s.pad.device == device && !maybe_the_friends(s, apart()))
        .map(|s| s.held.clone())
}

/// Whether a pad gilrs sees may be the one plugged in for a friend, which
/// can't be told from the host's own there. Those are read through XInput,
/// so nothing is lost by passing over them.
fn maybe_the_friends(pad: &Seen, apart: Option<usize>) -> bool {
    apart.is_some() && pad.answers_through_xinput()
}

/// `player`'s pad as a game should see it, through their own layout and with
/// its sticks and triggers all the way, for a pad Omoio plays into the game
/// itself. `None` for a pad that isn't there or can't be read so
/// (`can_pass`), and for the keyboard, which keyboard_pad.rs plays. Asking
/// after an empty XInput slot takes Windows a while, so not many times a
/// second once this has said `None`.
pub fn state(player: &Player) -> Option<PadState> {
    if cfg!(not(windows)) {
        // gilrs needs no window of Omoio's in front there.
        return state_in_front(player);
    }
    known_state(player).or_else(|| older_state(player))
}

/// `state` for a pad on gilrs' list that only hid_pad.rs hears in a game.
fn older_state(player: &Player) -> Option<PadState> {
    let (held, pushed) = crate::hid_pad::state(&player.pad.device).filter(|_| player.pad.handler == "SDL")?;
    Some(through(player, &held, &pushed))
}

/// `state` for an Xbox pad, one of Sony's, a Pro Controller and two Joy-Cons.
fn known_state(player: &Player) -> Option<PadState> {
    let device = &player.pad.device;
    let (held, pushed) = match player.pad.handler.as_str() {
        "XInput" => {
            let slot = (0..4).find(|&slot| xinput_slot(slot).device == *device)?;
            own_xinput_state(slot as u32)?
        }
        "SDL" => match usb_ids(device)? {
            (NINTENDO, PRO_CONTROLLER, nth) => crate::switch_pro::state(nth)?,
            (NINTENDO, JOY_CON_PAIR, nth) => crate::switch_pro::pair(nth)?,
            (vendor, product, nth) => {
                let product = crate::sony_pad::reads(Some(vendor), Some(product))?;
                let heard = crate::sony_pad::heard(product, nth).filter(|heard| heard.at.elapsed() < FRESH)?;
                (heard.held, heard.pushed)
            }
        },
        _ => return None,
    };
    Some(through(player, &held, &pushed))
}

/// `state` while a window of Omoio's is in front, where a pad only gilrs reads
/// is heard as well: one made for a PlayStation by someone other than Sony,
/// or a Pro Controller nothing has switched to its full reports. A friend's
/// game is played in such a window, and without this their pad worked
/// everywhere in Omoio but in the game, with nothing to say so.
pub fn state_in_front(player: &Player) -> Option<PadState> {
    known_state(player)
        .or_else(|| {
            let seen = seen().lock().unwrap();
            gilrs_state(player, seen.as_deref()?, apart())
        })
        .or_else(|| older_state(player))
}

fn gilrs_state(player: &Player, seen: &[Seen], apart: Option<usize>) -> Option<PadState> {
    let pad = seen.iter().find(|s| s.pad.device == player.pad.device && !maybe_the_friends(s, apart))?;
    Some(through(player, &pad.held, &pad.pushed))
}

/// What `held` and `pushed` on `player`'s pad are in a game, by the layout.
fn through(player: &Player, held: &[&'static str], pushed: &Pushed) -> PadState {
    let [lx, ly, rx, ry] = pushed.sticks;
    let [left, right] = pushed.triggers;
    let amount = |input: &str| match input {
        "LT" => left,
        "RT" => right,
        "LS X+" => lx.max(0.0),
        "LS X-" => (-lx).max(0.0),
        "LS Y+" => ly.max(0.0),
        "LS Y-" => (-ly).max(0.0),
        "RS X+" => rx.max(0.0),
        "RS X-" => (-rx).max(0.0),
        "RS Y+" => ry.max(0.0),
        "RS Y-" => (-ry).max(0.0),
        button if held.contains(&button) => 1.0,
        _ => 0.0,
    };
    let mut state = PadState::rest();
    let mut sticks = [0.0; 4];
    for place in INPUTS {
        let input = player.input(place);
        match keyboard_pad::output(place) {
            Some(Output::Button(bit)) if held.contains(&input) => state.buttons |= 1 << bit,
            Some(Output::Stick { axis, up }) => sticks[axis] += if up { amount(input) } else { -amount(input) },
            _ => {}
        }
    }
    state.sticks = sticks.map(keyboard_pad::stick_byte);
    state.triggers = ["LT", "RT"].map(|place| (amount(player.input(place)) * 255.0).round() as u8);
    state
}

/// Whether Omoio plays this pad, an older one only hid_pad.rs reads, into a
/// game (`dsu::add_own`). Not with an Xbox pad among those `connected`: people
/// run such a pad through x360ce or Steam, which plug one in that does all the
/// old one does, and each would play a player of its own. The Xbox one plays
/// then, as player 1 when the old one was theirs (`stand_in`).
pub fn plays_older(pad: &Pad, connected: &[Pad]) -> bool {
    crate::hid_pad::reads(&pad.device) && !has_xbox(connected)
}

fn has_xbox(connected: &[Pad]) -> bool {
    connected.iter().any(|pad| pad.handler == "XInput")
}

/// Whether this player can pass their pad to a friend and back: Omoio hears
/// it while a game is in front. Not one only gilrs reads, which needs a
/// window of Omoio's in front (`rescan`), unless Omoio plays it into games
/// itself (`plays_older`). A Pro Controller is heard once something has
/// switched it to its full reports, as Steam and the emulators do
/// (switch_pro.rs), and two Joy-Cons always. A player with no controller, or
/// on an Xbox pad that isn't plugged in yet, has nothing that stands in the
/// way.
pub fn can_pass(player: &Player) -> bool {
    match player.pad.handler.as_str() {
        "SDL" if cfg!(not(windows)) => held(&player.pad.device).is_some(),
        "SDL" => {
            let heard = |(vendor, product, nth)| match (vendor, product) {
                (NINTENDO, PRO_CONTROLLER) => crate::switch_pro::state(nth).is_some(),
                (NINTENDO, JOY_CON_PAIR) => crate::switch_pro::pair(nth).is_some(),
                _ => crate::sony_pad::reads(Some(vendor), Some(product))
                    .is_some_and(|product| crate::sony_pad::heard(product, nth).is_some()),
            };
            plays_older(&player.pad, &connected()) || usb_ids(&player.pad.device).is_some_and(heard)
        }
        _ => true,
    }
}

/// A pad's USB vendor and product ids, with how many pads of that same model
/// gilrs lists before it, which Cemu needs to find it among the HID devices.
/// `None` for a pad gilrs does not have plugged in, or one whose ids it does
/// not know.
pub fn usb_ids(device: &str) -> Option<(u16, u16, usize)> {
    watch();
    let seen = seen().lock().unwrap();
    ids_before(&with_ids(seen.as_ref()?), device, |a, b| a == b)
}

fn with_ids(seen: &[Seen]) -> Vec<(&str, Option<(u16, u16)>)> {
    seen.iter().map(|s| (s.pad.device.as_str(), s.vendor.zip(s.product))).collect()
}

/// `usb_ids`, counting the pads before it that `same` takes, by their
/// vendor and product ids, for one of a kind with it. For an emulator that
/// numbers pads by something two models can share, as Dolphin numbers them
/// by the name SDL gives them. Those SDL doesn't have are left out
/// (`without_idle_adapters`).
pub fn usb_ids_counting(device: &str, same: impl Fn((u16, u16), (u16, u16)) -> bool) -> Option<(u16, u16, usize)> {
    watch();
    let seen = seen().lock().unwrap();
    let mut listed = with_ids(seen.as_ref()?);
    without_idle_adapters(&mut listed, device, adapter_has_pad);
    ids_before(&listed, device, same)
}

/// Sony's wireless adapter for the DualShock 4 (`USB_PRODUCT_SONY_DS4_DONGLE`,
/// SDL's src/joystick/usb_ids.h).
const DS4_ADAPTER: u16 = 0x0BA0;

/// Takes the ids off each of Sony's adapters with no pad on it, but for
/// `device` itself, so it isn't counted. Windows and gilrs list the adapter all
/// the same, while SDL has it as a pad only once one is connected through it
/// (`HIDAPI_DriverPS4_InitDevice`, "Not yet connected", and
/// `HIDAPI_DriverPS4_UpdateDevice`, src/joystick/hidapi/SDL_hidapi_ps4.c,
/// release-3.4.0). `has_pad` is asked by how many adapters come before it.
fn without_idle_adapters(listed: &mut [(&str, Option<(u16, u16)>)], device: &str, has_pad: impl Fn(usize) -> bool) {
    let adapters = listed.iter_mut().filter(|(_, ids)| *ids == Some((SONY, DS4_ADAPTER)));
    for (nth, (name, ids)) in adapters.enumerate() {
        if *name != device && !has_pad(nth) {
            *ids = None;
        }
    }
}

/// `usb_ids_counting` among the pads `listed`, with their ids, in the order
/// gilrs lists them.
fn ids_before(
    listed: &[(&str, Option<(u16, u16)>)],
    device: &str,
    same: impl Fn((u16, u16), (u16, u16)) -> bool,
) -> Option<(u16, u16, usize)> {
    let at = listed.iter().position(|(name, _)| *name == device)?;
    let ids = listed[at].1?;
    let before = listed[..at].iter().filter_map(|(_, other)| *other).filter(|other| same(*other, ids)).count();
    Some((ids.0, ids.1, before))
}

/// Everything held on any pad plugged in here, for a menu any player may
/// use. Never what a friend holds. Asked many times a second, so of the XInput
/// slots only those that had a pad at `watch`'s last look: one plugged in since
/// is heard within two seconds or so.
pub fn held_anywhere() -> Vec<&'static str> {
    watch();
    let slots = SLOTS.lock().unwrap().clone();
    let mut all: Vec<&'static str> = slots.into_iter().filter_map(|slot| own_xinput_state(slot as u32)).flat_map(|(held, _)| held).collect();
    if let Some(seen) = seen().lock().unwrap().as_ref() {
        for pad in seen.iter().filter(|pad| !maybe_the_friends(pad, apart())) {
            all.extend(pad.held.iter().copied());
        }
    }
    all.sort_unstable();
    all.dedup();
    all
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn buttons_come_out_by_their_place() {
        assert_eq!(decode(0x1000 | 0x0400, 0, 0, [0; 4]), ["Guide", "South"]);
        assert_eq!(decode(0x0020 | 0x0010, 0, 0, [0; 4]), ["Start", "Back"]);
    }

    /// Looks at an axis every 16 ms, as `watch` does, for `ms`.
    fn stays(rest: &mut Rest, value: f32, clock: &mut Instant, ms: u64) -> f32 {
        stays_on(rest, value, false, clock, ms)
    }

    fn stays_on(rest: &mut Rest, value: f32, mapped: bool, clock: &mut Instant, ms: u64) -> f32 {
        let mut counts = 0.0;
        for _ in 0..=ms / 16 {
            *clock += Duration::from_millis(16);
            counts = rest.look(Some(value), mapped, *clock);
        }
        counts
    }

    #[test]
    fn a_trigger_taken_for_a_stick_never_counts_as_a_push() {
        // The 8BitDo in the video: nothing until the trigger is first pulled,
        // then all the way up for good.
        let (mut rest, mut clock) = (Rest::default(), Instant::now());
        assert_eq!(rest.look(None, false, clock), 0.0);
        for value in [0.97, 0.4, -0.3, -1.0, -0.5, 0.6, 1.0] {
            assert_eq!(stays(&mut rest, value, &mut clock, 32), 0.0, "at {value}");
        }
        assert_eq!(stays(&mut rest, 1.0, &mut clock, 60_000), 0.0);
        assert!(rest.end);
        assert!(stick_directions([0.0, 0.0, 0.0, rest.look(Some(1.0), false, clock)]).is_empty());
    }

    #[test]
    fn a_trigger_first_heard_part_way_is_known_once_it_rests() {
        let (mut rest, mut clock) = (Rest::default(), Instant::now());
        stays(&mut rest, 0.5, &mut clock, 32);
        assert_eq!(stays(&mut rest, 1.0, &mut clock, 1000), 1.0, "too soon to tell");
        assert_eq!(stays(&mut rest, 1.0, &mut clock, 1500), 0.0);
        // Held half way for a moment, it is known again after a while.
        stays(&mut rest, 0.0, &mut clock, 500);
        assert_eq!(stays(&mut rest, 1.0, &mut clock, 16_000), 0.0);
    }

    #[test]
    fn a_stick_is_heard_however_it_is_pushed() {
        let (mut rest, mut clock) = (Rest::default(), Instant::now());
        for value in [0.3, 0.7, 1.0] {
            assert_eq!(stays(&mut rest, value, &mut clock, 32), value);
        }
        assert_eq!(stays(&mut rest, 0.01, &mut clock, 500), 0.01);
        assert_eq!(stays(&mut rest, -1.0, &mut clock, 10_000), -1.0, "held to scroll a long list");
        // Taken for resting at the end after all, it is a stick again once let go.
        assert_eq!(stays(&mut rest, -1.0, &mut clock, 10_000), 0.0);
        stays(&mut rest, 0.0, &mut clock, 500);
        assert_eq!(stays(&mut rest, -0.8, &mut clock, 100), -0.8);
    }

    #[test]
    fn a_stick_with_only_ends_is_heard_from_its_first_push() {
        for mapped in [true, false] {
            let (mut rest, mut clock) = (Rest::default(), Instant::now());
            assert_eq!(stays_on(&mut rest, -1.0, mapped, &mut clock, 500), -1.0);
        }
        // One on the list may be held from the start to scroll.
        let (mut rest, mut clock) = (Rest::default(), Instant::now());
        assert_eq!(stays_on(&mut rest, -1.0, true, &mut clock, 10_000), -1.0);
    }

    #[test]
    fn a_listed_8bitdo_loses_a_stick_held_from_the_start_and_keeps_its_buttons() {
        let known = sticks_known(true, Some(EIGHT_BIT_DO));
        let (mut rests, mut clock) = (Rests::default(), Instant::now());
        assert_eq!(stays_on(&mut rests[3], 1.0, known, &mut clock, 1000), 1.0, "too soon to tell");
        assert_eq!(stays_on(&mut rests[3], 1.0, known, &mut clock, 1500), 0.0);
        let held = trusted(vec!["South", "Guide"], Pushed::default(), true, &rests).0;
        assert_eq!(held, ["South", "Guide"]);
        assert!(sticks_known(true, Some(0x054C)));
    }

    #[test]
    fn an_xbox_pad_plugged_in_keeps_an_older_one_out() {
        let old = Pad { name: "Old".to_string(), handler: "SDL".to_string(), ..Pad::none() };
        assert!(has_xbox(&[old.clone(), xinput_slot(1)]));
        assert!(!has_xbox(&[old]));
    }

    #[test]
    fn running_across_a_level_keeps_a_guessed_pads_buttons() {
        let (mut rests, mut clock) = (Rests::default(), Instant::now());
        stays(&mut rests[1], 0.0, &mut clock, 500);
        stays(&mut rests[1], 1.0, &mut clock, 30_000);
        let held = |rests: &Rests| trusted(vec!["Start", "Back"], Pushed::default(), false, rests).0;
        assert_eq!(held(&rests), ["Start", "Back"]);
        // A trigger once held half way is found out all the same.
        stays(&mut rests[1], 1.0, &mut clock, 31_000);
        assert!(held(&rests).is_empty());
    }

    #[test]
    fn a_guess_proven_wrong_holds_nothing() {
        let mut rests = Rests::default();
        let pushed = Pushed { sticks: [0.0; 4], triggers: [1.0, 0.0] };
        let reads = |mapped, rests: &Rests| trusted(vec!["LS"], pushed, mapped, rests);
        assert_eq!(reads(false, &rests), (vec!["LS"], pushed));
        rests[3].end = true;
        assert_eq!(reads(false, &rests), (Vec::new(), Pushed::default()));
        assert_eq!(reads(true, &rests), (vec!["LS"], pushed), "its buttons are on the list");
    }

    #[test]
    fn the_screen_hears_of_the_pads_in_doubt() {
        let guessed = |vendor, product| Seen { guessed: true, ..gilrs_listed("HID-compliant game controller", 0, vendor, product) };
        let doubt = |name: &str, eight_bit_do| Doubt { name: name.to_string(), eight_bit_do };
        assert_eq!(doubts(&[guessed(0x2DC8, 0x3019)]), [doubt("HID-compliant game controller", true)]);
        assert_eq!(doubts(&[guessed(0x0079, 0x1234)]), [doubt("HID-compliant game controller", false)]);
        assert_eq!(doubts(&[gilrs_listed("8BitDo Ultimate 2C", 0, 0x2DC8, 0x310A)]), [doubt("8BitDo Ultimate 2C", true)]);
        let fine = [
            gilrs_listed("PowerA Nintendo Switch Controller", 0, 0x20D6, 0xA713),
            gilrs_listed("PS5 Controller", 0, SONY, 0x0CE6),
            // In its XInput mode, and in its Switch mode.
            Seen { gamepad: true, ..guessed(0x2DC8, 0x310A) },
            gilrs_listed("Nintendo Switch Pro Controller", 0, NINTENDO, PRO_CONTROLLER),
            guessed(VJOY, VJOY_PRODUCTS[0]),
            guessed(NINTENDO, 0x2069),
        ];
        assert!(doubts(&fine).is_empty());
    }

    #[test]
    fn the_added_mappings_are_whole_and_for_windows() {
        let lines: Vec<&str> = MORE_MAPPINGS.lines().filter(|line| !line.starts_with('#') && !line.is_empty()).collect();
        for line in &lines {
            let id = line.split(',').next().unwrap();
            assert!(id.len() == 32 && id.bytes().all(|c| c.is_ascii_hexdigit()), "{line}");
            assert!(line.ends_with("platform:Windows,"), "{line}");
        }
        // The id gilrs makes for 2dc8:310a (`Gamepad::new`, gilrs-core 0.6.8).
        assert!(lines.iter().any(|line| line.starts_with("03000000c82d00000a31000000000000,8BitDo Ultimate 2C,")));
    }

    #[test]
    #[cfg_attr(not(windows), ignore = "what is written on Windows")]
    fn steam_is_known_by_its_own_program() {
        let running = |names: &[&str]| names.iter().map(|name| (1, name.to_string())).collect::<Vec<_>>();
        assert!(has_steam(&running(&["explorer.exe", "Steam.exe"])));
        assert!(!has_steam(&running(&["explorer.exe", "steamwebhelper.exe"])));
        assert!(!has_steam(&[]));
    }

    #[test]
    fn a_resting_pad_holds_nothing() {
        assert!(decode(0, 20, 30, [3_000, -4_000, 1_200, -900]).is_empty());
    }

    #[test]
    fn sticks_and_triggers_count_once_pushed() {
        assert_eq!(decode(0, 200, 0, [0, 30_000, 0, 0]), ["LT", "LS Y+"]);
        assert_eq!(decode(0, 0, 255, [0, 0, -32_768, 0]), ["RT", "RS X-"]);
    }

    #[test]
    fn who_made_a_pad_says_what_is_printed_on_it() {
        assert_eq!(family_of(Some(0x054C)), "playstation");
        assert_eq!(family_of(Some(0x057E)), "nintendo");
        assert_eq!(family_of(Some(0x045E)), "xbox");
        assert_eq!(family_of(Some(0x2DC8)), "generic");
        assert_eq!(family_of(None), "generic");
    }

    #[test]
    fn a_pad_xinput_answers_for_is_known_whoever_made_it() {
        assert!(answers_through_xinput(Some(MICROSOFT), Some(0x0B13), false));
        assert!(answers_through_xinput(Some(0x20D6), Some(0x2001), true), "a PowerA pad Windows takes for a gamepad");
        assert!(!answers_through_xinput(Some(0x20D6), Some(0xA713), false));
        assert!(!answers_through_xinput(None, None, false));
    }

    #[test]
    fn a_sony_pad_has_its_own_signs_also_where_windows_takes_it_for_a_gamepad() {
        for product in [0x05C4, 0x09CC, 0x0BA0, 0x0CE6, 0x0DF2] {
            for gamepad in [false, true] {
                assert!(!answers_through_xinput(Some(SONY), Some(product), gamepad), "{product:04x}");
                assert_eq!(listed_family(Some(SONY), Some(product), gamepad), "playstation", "{product:04x}");
            }
        }
        // Xbox 360 and Series, PowerA's for the Xbox, Steam's stand-in and
        // 8BitDo's in its XInput mode.
        for (vendor, product) in [(MICROSOFT, XBOX_360), (MICROSOFT, 0x0B13), (0x20D6, 0x2001), (0x28DE, 0x11FF), (EIGHT_BIT_DO, 0x310A)] {
            assert_eq!(listed_family(Some(vendor), Some(product), true), "xbox", "{vendor:04x}:{product:04x}");
        }
        assert_eq!(listed_family(Some(NINTENDO), Some(PRO_CONTROLLER), false), "nintendo");
        assert_eq!(listed_family(Some(EIGHT_BIT_DO), Some(0x6002), false), "generic");
    }

    /// Two people with one each are two players. Someone with DS4Windows has
    /// the same two pads, so nobody is given the second by itself.
    #[test]
    fn a_dualshock_4_windows_takes_for_a_gamepad_is_shown_beside_an_xbox_pad() {
        let sony = Seen { gamepad: true, ..gilrs_listed("Sony DualShock4 Gamepad", 0, SONY, 0x05C4) };
        let seen = [xbox_seen(Vec::new()), sony];
        assert_eq!(devices(&shown(&[0], &seen, None)), ["XInput Pad #1", "Sony DualShock4 Gamepad 0"]);
        assert!(has_a_press(&seen[1]) && !may_seat(&seen[1], true) && may_seat(&seen[1], false));
        assert!(!maybe_the_friends(&seen[1], Some(1)), "a friend's is an Xbox pad");
    }

    #[test]
    fn pads_before_one_are_counted_by_what_makes_them_alike() {
        // Two models of the DualShock 4, then a DualSense.
        let listed = [
            ("PS4 Controller 0", Some((SONY, 0x05C4))),
            ("Mystery Pad 0", None),
            ("PS4 Controller 1", Some((SONY, 0x09CC))),
            ("DualSense Wireless Controller 0", Some((SONY, 0x0CE6))),
        ];
        let model = |a: (u16, u16), b: (u16, u16)| a == b;
        let maker = |a: (u16, u16), b: (u16, u16)| a.0 == b.0;
        assert_eq!(ids_before(&listed, "PS4 Controller 1", model), Some((SONY, 0x09CC, 0)));
        assert_eq!(ids_before(&listed, "PS4 Controller 1", maker), Some((SONY, 0x09CC, 1)));
        assert_eq!(ids_before(&listed, "DualSense Wireless Controller 0", maker), Some((SONY, 0x0CE6, 2)));
        assert_eq!(ids_before(&listed, "Mystery Pad 0", model), None, "no ids");
        assert_eq!(ids_before(&listed, "Unplugged 0", model), None);
    }

    #[test]
    fn an_adapter_with_no_pad_on_it_isnt_counted() {
        let before = |device: &str, has_pad: fn(usize) -> bool| {
            let mut listed = [
                ("PS4 Controller 0", Some((SONY, DS4_ADAPTER))),
                ("PS4 Controller 1", Some((SONY, DS4_ADAPTER))),
                ("PS4 Controller 2", Some((SONY, 0x05C4))),
            ];
            without_idle_adapters(&mut listed, device, has_pad);
            ids_before(&listed, device, |a, b| a.0 == b.0).unwrap().2
        };
        assert_eq!(before("PS4 Controller 2", |_| false), 0, "SDL has only the pad on the cable");
        assert_eq!(before("PS4 Controller 2", |nth| nth == 1), 1);
        assert_eq!(before("PS4 Controller 2", |_| true), 2);
        assert_eq!(before("PS4 Controller 1", |_| false), 0, "a player's own adapter keeps its name");
    }

    #[test]
    fn an_adapter_with_no_pad_on_it_takes_no_players_place() {
        let seen = [
            gilrs_listed("PS4 Controller", 0, SONY, DS4_ADAPTER),
            gilrs_listed("PS5 Controller", 0, SONY, 0x0CE6),
            gilrs_listed("PS4 Controller", 1, SONY, DS4_ADAPTER),
        ];
        assert_eq!(idle_adapters(adapters(&seen), 2, |_| false), ["PS4 Controller 0", "PS4 Controller 1"]);
        assert_eq!(idle_adapters(adapters(&seen), 2, |nth| nth == 0), ["PS4 Controller 1"]);
        assert!(idle_adapters(adapters(&seen), 0, |_| false).is_empty(), "Omoio can't open them, so it doesn't know");
    }

    #[test]
    fn an_adapter_with_no_pad_on_it_is_left_out_only_beside_another_pad() {
        let (adapter, xbox) = (gilrs_listed("PS4 Controller", 0, SONY, DS4_ADAPTER).pad, xinput_slot(0));
        let all = |pads: &[Pad]| pads.to_vec();
        let alone = [adapter.clone()];
        assert_eq!(or_all(vec![], &alone, all), alone, "its pad may only be off");
        let both = [xbox.clone(), adapter];
        assert_eq!(or_all(vec![xbox.clone()], &both, all), [xbox.clone()]);
        assert_eq!(or_all(vec![xbox], &both, |_| vec![]), both, "nobody would be given the other one");
    }

    #[test]
    fn a_pad_that_comes_on_an_adapter_nobody_has_is_late() {
        let (adapter, xbox) = (gilrs_listed("PS4 Controller", 0, SONY, DS4_ADAPTER).pad, xinput_slot(0));
        let (on, connected) = ([xbox.clone()], [xbox.clone(), adapter.clone()]);
        assert!(!at_start(&on, &connected, &[&xbox], &[]).contains(&adapter.device));
        assert!(at_start(&on, &connected, &[&xbox, &adapter], &[]).contains(&adapter.device), "player 2 has it");
    }

    #[test]
    fn a_player_waiting_for_a_pad_does_not_play() {
        let given = xinput_slots();
        assert_eq!(playing(&given, &[xinput_slot(0)]), 1, "three wait on empty slots");
        assert_eq!(playing(&given, &[xinput_slot(0), xinput_slot(1)]), 2);
        assert_eq!(playing(&[Pad::keyboard(), xinput_slot(0)], &[xinput_slot(0)]), 2, "the keyboard is always here");
        assert_eq!(playing(&[xinput_slot(0), Pad::none()], &[xinput_slot(0)]), 1);
    }

    #[test]
    fn a_pad_here_twice_is_one_player() {
        let own = |device: &str| Pad { device: device.to_string(), handler: "SDL".to_string(), ..xinput_slot(0) };
        let twice = [own("DualSense Pad #1"), xinput_slot(0)];
        assert_eq!(playing(&twice, &twice), 1);
        let two = [own("DualSense Pad #1"), own("DualSense Pad #2")];
        assert_eq!(playing(&two, &two), 2);
    }

    #[test]
    fn vjoy_is_known_by_its_ids() {
        assert!(is_virtual_joystick(Some(0x1234), Some(0xBEAD)));
        assert!(is_virtual_joystick(Some(0x1234), Some(0x0FFB)), "njz3's vJoy without force feedback");
        assert!(!is_virtual_joystick(Some(0x1234), Some(0x0001)));
        assert!(!is_virtual_joystick(Some(MICROSOFT), Some(0x028E)), "an Xbox 360 pad, which ViGEm makes too");
        assert!(!is_virtual_joystick(Some(SONY), Some(0x05C4)), "a DualShock 4, which DS4Windows can make");
        assert!(!is_virtual_joystick(None, None));
    }

    use crate::sony_pad::Heard;

    /// What a Sony pad's reports said, `ago` before `now`, with its buttons
    /// last changed `changed_ago` before `now`.
    fn heard(held: Vec<&'static str>, full: bool, changes: u64, now: Instant, ago: u64, changed_ago: u64) -> Heard {
        Heard {
            held,
            pushed: Pushed::default(),
            full,
            at: now - Duration::from_millis(ago),
            changes,
            changed: now - Duration::from_millis(changed_ago),
        }
    }

    #[test]
    fn a_pad_gilrs_hears_is_read_through_gilrs() {
        let now = Instant::now() + Duration::from_secs(10);
        let mut hearing = Hearing::new(&[], Some(&heard(vec![], false, 4, now, 5, 2_000)));
        // The reports see Cross go down a moment before gilrs does.
        let report = heard(vec!["South", "LS X+"], false, 5, now, 5, 10);
        assert_eq!(sony_held(vec![], Some(&report), &mut hearing, now), Vec::<&str>::new());
        let held = sony_held(vec!["South"], Some(&report), &mut hearing, now + Duration::from_millis(16));
        assert_eq!(held, ["South"], "gilrs's own, the stick under the line for it");
        // Long after, held down, still gilrs.
        let held = sony_held(vec!["South"], Some(&report), &mut hearing, now + Duration::from_secs(3));
        assert_eq!(held, ["South"]);
        assert!(!hearing.deaf);
    }

    #[test]
    fn a_bluetooth_full_report_is_read_whatever_gilrs_says() {
        let now = Instant::now() + Duration::from_secs(10);
        let report = heard(vec!["Guide"], true, 0, now, 5, 5);
        let mut hearing = Hearing::new(&[], Some(&report));
        assert_eq!(sony_held(vec![], Some(&report), &mut hearing, now), ["Guide"]);
    }

    #[test]
    fn an_old_report_is_left_for_gilrs() {
        let now = Instant::now() + Duration::from_secs(10);
        let report = heard(vec!["Guide"], true, 0, now, 800, 800);
        let mut hearing = Hearing::new(&[], Some(&report));
        assert_eq!(sony_held(vec![], Some(&report), &mut hearing, now), Vec::<&str>::new());
        assert_eq!(sony_held(vec!["East"], None, &mut hearing, now), ["East"]);
    }

    #[test]
    fn gilrs_missing_a_press_held_a_while_is_taken_as_deaf_until_it_hears_again() {
        let now = Instant::now() + Duration::from_secs(10);
        let mut hearing = Hearing::new(&[], Some(&heard(vec![], false, 7, now, 5, 5_000)));
        let pressed = heard(vec!["Guide"], false, 8, now, 5, 100);
        assert!(sony_held(vec![], Some(&pressed), &mut hearing, now).is_empty(), "too soon to tell");
        let pressed = heard(vec!["Guide"], false, 8, now, 5, 300);
        assert_eq!(sony_held(vec![], Some(&pressed), &mut hearing, now), ["Guide"]);
        // Let go, the reports still count, as gilrs has heard nothing.
        let released = heard(vec![], false, 9, now, 5, 5);
        assert!(sony_held(vec![], Some(&released), &mut hearing, now).is_empty());
        let quick = heard(vec!["North"], false, 10, now, 5, 5);
        assert_eq!(sony_held(vec![], Some(&quick), &mut hearing, now), ["North"], "a quick press counts at once");
        // gilrs hears a change of its own, and is read again.
        assert_eq!(sony_held(vec!["North", "East"], Some(&quick), &mut hearing, now), ["North", "East"]);
        assert!(!hearing.deaf);
    }

    #[test]
    fn gilrs_missing_quick_presses_is_taken_as_deaf() {
        let now = Instant::now() + Duration::from_secs(10);
        let mut hearing = Hearing::new(&[], Some(&heard(vec![], false, 0, now, 5, 5_000)));
        // Pressed and let go twice, quickly, and pressed again.
        for (changes, held) in [(1, vec!["Guide"]), (2, vec![]), (3, vec!["Guide"])] {
            let report = heard(held.clone(), false, changes, now, 5, 5);
            let read = sony_held(vec![], Some(&report), &mut hearing, now);
            if changes < 3 {
                assert!(read.is_empty());
            } else {
                assert_eq!(read, ["Guide"]);
            }
        }
    }

    fn gilrs_listed(name: &str, number: u32, vendor: u16, product: u16) -> Seen {
        Seen {
            pad: Pad {
                device: format!("{name} {number}"),
                name: name.to_string(),
                handler: "SDL".to_string(),
                family: family_of(Some(vendor)).to_string(),
            },
            vendor: Some(vendor),
            product: Some(product),
            gamepad: false,
            hid_only: false,
            guessed: false,
            held: Vec::new(),
            pushed: Pushed::default(),
        }
    }

    const DUALSENSE: (u16, u16) = (SONY, 0x0CE6);
    const PRO: (u16, u16) = (NINTENDO, PRO_CONTROLLER);

    #[test]
    fn a_dualsense_gilrs_misses_is_listed_as_gilrs_names_it() {
        let mut seen = Vec::new();
        with_unlisted(&mut seen, &[DUALSENSE], |_, _| vec!["Guide"]);
        assert_eq!(seen.len(), 1);
        assert_eq!(seen[0].pad.device, "PS5 Controller 0");
        assert_eq!(seen[0].pad.name, "PS5 Controller");
        assert_eq!(seen[0].pad.handler, "SDL");
        assert_eq!(seen[0].pad.family, "playstation");
        assert_eq!((seen[0].vendor, seen[0].product), (Some(SONY), Some(0x0CE6)));
        assert!(seen[0].hid_only);
        let shown = shown(&[], &seen, None);
        assert_eq!(shown.len(), 1, "shown on the Controller page");
    }

    #[test]
    fn a_dualsense_gilrs_lists_is_listed_once() {
        let mut seen = vec![gilrs_listed("PS5 Controller", 0, SONY, 0x0CE6)];
        with_unlisted(&mut seen, &[DUALSENSE], |_, _| Vec::new());
        assert_eq!(seen.len(), 1);
        assert!(!seen[0].hid_only);
    }

    #[test]
    fn two_dualsenses_are_numbered_from_zero() {
        let mut seen = Vec::new();
        with_unlisted(&mut seen, &[DUALSENSE, DUALSENSE], |_, _| Vec::new());
        let devices: Vec<&str> = seen.iter().map(|s| s.pad.device.as_str()).collect();
        assert_eq!(devices, ["PS5 Controller 0", "PS5 Controller 1"]);
        // gilrs lists the first; the second is numbered after it.
        let mut seen = vec![gilrs_listed("PS5 Controller", 0, SONY, 0x0CE6)];
        with_unlisted(&mut seen, &[DUALSENSE, DUALSENSE], |_, _| Vec::new());
        let devices: Vec<&str> = seen.iter().map(|s| s.pad.device.as_str()).collect();
        assert_eq!(devices, ["PS5 Controller 0", "PS5 Controller 1"]);
        assert!(seen[1].hid_only);
    }

    #[test]
    fn a_dualshock_4_is_named_as_gilrs_names_it() {
        let mut seen = Vec::new();
        with_unlisted(&mut seen, &[(SONY, 0x09CC)], |_, _| Vec::new());
        assert_eq!(seen[0].pad.device, "PS4 Controller 0");
    }

    #[test]
    fn a_pro_controller_gilrs_misses_is_listed_as_gilrs_names_it() {
        let mut seen = Vec::new();
        let found = read_over_hid(&[crate::sony_pad::Found { product: 0x0CE6, bluetooth: false }], 1, (0, 0));
        with_unlisted(&mut seen, &found, |ids, nth| if (ids, nth) == (PRO, 0) { vec!["South"] } else { Vec::new() });
        assert_eq!(devices(&shown(&[], &seen, None)), ["PS5 Controller 0", "Nintendo Switch Pro Controller 0"]);
        assert_eq!((seen[1].pad.family.as_str(), seen[1].held.as_slice()), ("nintendo", &["South"][..]));
        assert!(may_seat(&seen[1], false));
        assert!(!may_seat(&seen[1], true), "Steam may stand an Xbox pad in for it");
        let mut seen = vec![gilrs_listed("Nintendo Switch Pro Controller", 0, NINTENDO, PRO_CONTROLLER)];
        with_unlisted(&mut seen, &[PRO], |_, _| Vec::new());
        assert_eq!(seen.len(), 1, "listed once");
    }

    #[test]
    fn two_joy_cons_are_one_pad_and_one_alone_is_none() {
        let listed = |joy_cons| {
            let mut seen = Vec::new();
            with_unlisted(&mut seen, &read_over_hid(&[], 0, joy_cons), |_, _| Vec::new());
            let named = devices(&shown(&[], &seen, None)).join(", ");
            (named, seen.iter().map(has_a_press).collect::<Vec<_>>())
        };
        assert_eq!(listed((0, 0)), (String::new(), vec![]));
        assert_eq!(listed((1, 1)), ("Nintendo Switch Joy-Con (L/R) 0".to_string(), vec![true]));
        assert_eq!(listed((1, 0)), ("Nintendo Switch Joy-Con (L) 0".to_string(), vec![false]));
        assert_eq!([(0, 0), (1, 0), (0, 1), (1, 2)].map(lone_half), [None, Some("left"), Some("right"), None]);
        assert_eq!(
            listed((1, 2)),
            ("Nintendo Switch Joy-Con (L/R) 0, Nintendo Switch Joy-Con (R) 0".to_string(), vec![true, false])
        );
    }

    #[test]
    fn a_switch_2_controller_is_never_seated_by_itself() {
        assert!(!may_seat(&gilrs_listed("Switch 2 Pro Controller", 0, NINTENDO, 0x2069), false));
        assert!(may_seat(&gilrs_listed("Nintendo Switch Pro Controller", 0, NINTENDO, PRO_CONTROLLER), true));
    }

    #[test]
    fn a_press_is_asked_only_of_a_pad_that_can_answer() {
        assert!(!has_a_press(&gilrs_listed("Switch 2 Pro Controller", 0, NINTENDO, 0x2069)));
        assert!(!has_a_press(&gilrs_listed("vJoy Device", 0, 0x1234, 0xBEAD)));
        // Never seated by itself beside an Xbox pad, but it can be pressed.
        let sony = Seen { hid_only: true, ..gilrs_listed("PS5 Controller", 0, SONY, 0x0CE6) };
        assert!(has_a_press(&sony) && !may_seat(&sony, true));
    }

    #[test]
    fn the_ps_button_from_a_report_reaches_the_menu_button() {
        let mut seen = Vec::new();
        with_unlisted(&mut seen, &[DUALSENSE], |ids, nth| {
            assert_eq!((ids, nth), (DUALSENSE, 0));
            vec!["Guide"]
        });
        // As `held` and `held_anywhere` read it, which the portal menu
        // button's check is made with (portal_menu.rs).
        assert!(seen.iter().any(|s| s.pad.device == "PS5 Controller 0" && s.held.contains(&"Guide")));
    }

    #[test]
    fn the_log_says_what_gilrs_and_hid_found() {
        let mut seen = Vec::new();
        with_unlisted(&mut seen, &[DUALSENSE], |_, _| Vec::new());
        let found = [crate::sony_pad::Found { product: 0x0CE6, bluetooth: true }];
        let others = [DUALSENSE, (NINTENDO, 0x2069)];
        let line = |apart| describe(&Err("no WGI".to_string()), &seen, &found, &others, &shown(&[0], &seen, apart), apart);
        assert_eq!(
            line(None),
            "Pads: gilrs didn't start (no WGI); Sony pads over HID [054c:0ce6 Bluetooth]; Windows has [054c:0ce6, 057e:2069]; Omoio shows [XInput Pad #1, PS5 Controller 0]"
        );
        assert_eq!(
            line(Some(0)),
            "Pads: gilrs didn't start (no WGI); Sony pads over HID [054c:0ce6 Bluetooth]; Windows has [054c:0ce6, 057e:2069]; Omoio shows [PS5 Controller 0]; the friend's is in slot 1"
        );
    }

    #[test]
    fn xinput_slots_are_named_plainly() {
        let slot = xinput_slot(2);
        assert_eq!(slot.device, "XInput Pad #3");
        assert_eq!(slot.name, "Controller 3");
        assert_eq!(slot.family, "xbox");
    }

    fn devices(pads: &[Pad]) -> Vec<&str> {
        pads.iter().map(|pad| pad.device.as_str()).collect()
    }

    /// A pad gilrs lists that XInput answers for too.
    fn xbox_seen(held: Vec<&'static str>) -> Seen {
        Seen { gamepad: true, held, ..gilrs_listed("Xbox 360 Controller", 0, MICROSOFT, XBOX_360) }
    }

    #[test]
    fn the_friends_pad_is_never_shown_whichever_slot_it_is_in() {
        let seen = [xbox_seen(vec!["Guide"]), gilrs_listed("PS5 Controller", 0, SONY, 0x0CE6)];
        for apart in 0..4 {
            // Alone with a DualSense, it doesn't come back through gilrs.
            assert_eq!(devices(&shown(&[apart], &seen, Some(apart))), ["PS5 Controller 0"]);
            // The host's own pads keep their slots.
            let host: Vec<String> = (0..4).filter(|&slot| slot != apart).map(|slot| xinput_slot(slot).device).collect();
            let listed = shown(&[0, 1, 2, 3], &seen, Some(apart));
            assert_eq!(devices(&listed)[..3], host.iter().map(String::as_str).collect::<Vec<_>>());
            assert_eq!(listed.len(), 4);
        }
        assert!(maybe_the_friends(&seen[0], Some(2)), "gilrs can't say whose it is");
        assert!(!maybe_the_friends(&seen[1], Some(2)));
        assert!(!maybe_the_friends(&seen[0], None), "with no friend everything is heard as before");
    }

    #[test]
    fn a_pad_untouched_by_its_layout_plays_as_it_is() {
        let player = Player::on(xinput_slot(0));
        assert_eq!(through(&player, &[], &Pushed::default()), PadState::rest());
        let pushed = Pushed { sticks: [1.0, -1.0, 0.5, 0.0], triggers: [0.2, 1.0] };
        let state = through(&player, &["South", "Up", "RT", "LS X+", "LS Y-", "Guide"], &pushed);
        assert_eq!(state.buttons, 1 << 14 | 1 << 4 | 1 << 9, "Guide is left to Omoio");
        assert_eq!(state.sticks, [255, 0, 192, 128]);
        assert_eq!(state.triggers, [51, 255]);
    }

    #[test]
    fn the_layout_moves_sticks_triggers_and_buttons_into_each_other() {
        let buttons = [("South", "East"), ("LT", "South"), ("RB", "RT"), ("LS Y+", "RS Y-"), ("RS X-", "LB")]
            .map(|(place, input)| (place.to_string(), input.to_string()));
        let player = Player::with_buttons(xinput_slot(0), buttons.into());
        let pushed = Pushed { sticks: [0.0, 0.0, 0.0, -1.0], triggers: [0.0, 0.6] };
        let state = through(&player, &["South", "LB", "RT", "RS Y-"], &pushed);
        assert_eq!(state.triggers, [255, 153], "South pulls the left one all the way, the right one is still its own");
        // South is on LT now, RT presses RB and RT, and LB presses LB and
        // pushes the right stick left.
        assert_eq!(state.buttons, 1 << 8 | 1 << 9 | 1 << 10 | 1 << 11);
        assert_eq!(state.sticks, [128, 255, 0, 0]);
    }

    #[test]
    fn a_pad_only_gilrs_reads_plays_in_a_window_of_omoios() {
        // Nacon's pad for the PS4, by its line in gilrs' list.
        let nacon = Seen {
            held: vec!["South", "LS X+", "RT"],
            pushed: Pushed { sticks: [1.0, 0.0, 0.0, 0.0], triggers: [0.0, 1.0] },
            ..gilrs_listed("Revolution Pro Controller", 0, 0x146B, 0x0D01)
        };
        let player = Player::on(nacon.pad.clone());
        let state = gilrs_state(&player, &[nacon], None).unwrap();
        assert_eq!(state.buttons, 1 << 14 | 1 << 9);
        assert_eq!((state.sticks, state.triggers), ([255, 128, 128, 128], [0, 255]));
        assert_eq!(gilrs_state(&player, &[], None), None, "one that isn't there");
        let xbox = xbox_seen(vec!["South"]);
        let player = Player::on(xbox.pad.clone());
        assert_eq!(gilrs_state(&player, &[xbox], Some(0)), None, "it may be the friend's");
    }

    #[test]
    fn a_pad_only_gilrs_reads_cant_be_passed() {
        let pad = |handler: &str| Pad { handler: handler.to_string(), ..gilrs_listed("8BitDo", 0, 0x2DC8, 1).pad };
        assert!(!can_pass(&Player::on(pad("SDL"))));
        assert_eq!(state(&Player::on(pad("SDL"))), None);
        assert!(can_pass(&Player::on(xinput_slot(1))));
        assert!(can_pass(&Player::on(Pad::keyboard())));
        assert!(can_pass(&Player::on(Pad::none())));
        assert_eq!(state(&Player::on(Pad::none())), None);
    }
}
