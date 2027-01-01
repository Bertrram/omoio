//! Nintendo's Pro Controller, read from its full reports, and the first
//! Switch's Joy-Cons, a left and a right one as one controller.
//!
//! A Pro Controller sends one of two kinds of report. It starts with a
//! simple one (0x3F), laid out as its HID description says, which is what
//! gilrs reads through Windows.Gaming.Input. Steam, and the SDL in each
//! emulator, switch it to its full report (0x30) instead, and it stays so
//! until it is unplugged or turned off. Its HID description gives 0x30 the
//! simple report's layout, which the full report doesn't have, so read that
//! way its timer and battery come out as buttons that flicker and its motion
//! sensors as sticks. On Omoio's Controller screen nearly every button showed
//! as held, on and off, with nothing pressed (issue #13).
//!
//! So Omoio reads each Pro Controller's reports itself as well, and while one
//! sends full reports, what it holds is taken from them. It only listens: it
//! never switches a pad from one report to the other, which is left to Steam
//! and the emulators. The layout is that of Nintendo's own report
//! (dekuNukem's Nintendo_Switch_Reverse_Engineering, "bluetooth_hid_notes"
//! and "USB-HID-Notes", read 10 October 2026), which SDL reads too
//! (`HIDAPI_DriverSwitch_HandleFullControllerState`).
//!
//! A pad gilrs doesn't list at all is read from its simple reports here too
//! (`reported`), so pads.rs can list it. On a cable a Pro Controller may send
//! nothing until Steam or an emulator has started it.
//!
//! A Joy-Con sends the same two kinds of report, and each half fills in only
//! its own side. SDL plays a left and a right one as one controller
//! (`HIDAPI_CreateCombinedJoyCons`, on unless a program turns it off, which no
//! emulator of Omoio's does), so Omoio does too (`pair`). gilrs has them as
//! two small controllers held sideways, and isn't asked (pads.rs). In its
//! simple reports a Joy-Con's stick goes eight ways, all the way or not at
//! all, until an emulator or Steam switches it over.

use crate::core::pad_state::Pushed;

/// What is held on the `nth` Pro Controller found, counted from zero, while
/// it sends full reports. `None` while it sends only simple ones, which
/// gilrs reads right, or isn't there.
pub fn held(nth: usize) -> Option<Vec<&'static str>> {
    state(nth).map(|(held, _)| held)
}

/// `held`, with how far the sticks are pushed. The triggers of a Pro
/// Controller are buttons, so they are all the way down or not at all.
pub fn state(nth: usize) -> Option<(Vec<&'static str>, Pushed)> {
    imp::state(nth)
}

/// A left Joy-Con, a right one, and the two as one controller, which is SDL's
/// own number (`USB_PRODUCT_NINTENDO_SWITCH_JOYCON_*`, `src/joystick/usb_ids.h`,
/// release-3.4.20): no device on Windows has it.
pub const JOY_CON_LEFT: u16 = 0x2006;
pub const JOY_CON_RIGHT: u16 = 0x2007;
pub const JOY_CON_PAIR: u16 = 0x2008;

/// What SDL calls the pair, in every emulator (`SDL_CreateJoystickName` from
/// "Nintendo" and "Switch Joy-Con (L/R)").
pub const JOY_CON_PAIR_NAME: &str = "Nintendo Switch Joy-Con (L/R)";

/// How many left and right Joy-Cons are being read now.
pub fn joy_cons() -> (usize, usize) {
    (imp::found(JOY_CON_LEFT), imp::found(JOY_CON_RIGHT))
}

/// What is held on the `nth` left and the `nth` right Joy-Con together, and
/// how far their sticks are pushed. `None` while one of them isn't there.
pub fn pair(nth: usize) -> Option<(Vec<&'static str>, Pushed)> {
    Some(together(imp::half(JOY_CON_LEFT, nth)?, imp::half(JOY_CON_RIGHT, nth)?))
}

fn together(left: (Vec<&'static str>, Pushed), right: (Vec<&'static str>, Pushed)) -> (Vec<&'static str>, Pushed) {
    let (mut held, Pushed { sticks: [x, y, ..], triggers: [trigger, _] }) = left;
    held.extend(right.0);
    (held, Pushed { sticks: [x, y, right.1.sticks[2], right.1.sticks[3]], triggers: [trigger, right.1.triggers[1]] })
}

/// How many Pro Controllers are being read now, whether or not gilrs lists
/// them: pads.rs lists the ones it doesn't (`pads::with_unlisted`).
pub fn found() -> usize {
    imp::found(PRO_CONTROLLER)
}

/// What the `nth` holds by its last report of either kind, for a pad gilrs
/// doesn't list. A simple report comes only when something changes, so it
/// counts until the next one.
pub fn reported(nth: usize) -> Vec<&'static str> {
    imp::reported(nth)
}

/// The USB vendor and product ids of every game controller Windows has as a
/// HID device, and of every Switch 2 controller whatever it says it is.
pub fn game_controllers() -> Vec<(u16, u16)> {
    imp::game_controllers()
}

/// Whether these are the ids of a controller made for the Switch 2: the
/// Joy-Cons, right, left and as a pair, the Pro Controller and the GameCube
/// one (`USB_PRODUCT_NINTENDO_SWITCH2_*`, `src/joystick/usb_ids.h`, SDL
/// release-3.4.0). Omoio can't read one: it sends nothing until it is started
/// over a USB interface of its own, which SDL needs libusb for, and SDL has no
/// support for them over Bluetooth (`HIDAPI_DriverSwitch2_InitUSB` and
/// `_InitBluetooth`, `SDL_hidapi_switch2.c`). The SDL 2.30.3 in Cemu has no
/// driver for them.
pub fn is_switch_2(vendor: u16, product: u16) -> bool {
    vendor == 0x057E && matches!(product, 0x2066..=0x2069 | 0x2073)
}

/// The vendor and product ids a HID device's path names. A cable's is
/// `vid_057e&pid_2009`, Bluetooth's `vid&0002057e_pid&2009`, with the kind of
/// vendor id before it.
pub(crate) fn ids_in(path: &str) -> Option<(u16, u16)> {
    let lower = path.to_lowercase();
    let id = |name: &str| {
        let after = lower.get(lower.find(name)? + name.len() + 1..)?;
        let digits = after.find(|c: char| !c.is_ascii_hexdigit()).map_or(after, |end| &after[..end]);
        u16::from_str_radix(digits.get(digits.len().checked_sub(4)?..)?, 16).ok()
    };
    Some((id("vid")?, id("pid")?))
}

const PRO_CONTROLLER: u16 = 0x2009;

/// Starts looking for Pro Controllers and Joy-Cons to read, once.
pub fn watch() {
    imp::watch();
}

/// Report ids whose first bytes are the pad's state as the full report has
/// it: the full report, and a reply to a command, which Steam sends now and
/// then.
const FULL: [u8; 2] = [0x30, 0x21];

/// The middle of a stick's 12-bit range, and how far from it a stick counts
/// as pushed: about half its travel, as for the other pads.
const CENTRE: i32 = 2048;
const PUSHED: i32 = 700;
/// Which puts all the way at twice that. Each pad has its own exact range in
/// its memory, which only a command to the pad would read, and Omoio sends
/// it none.
const FULL_TRAVEL: f32 = 1400.0;

/// What a full report says is held, by place, and how far its sticks are
/// pushed. `None` for any other report.
fn decode(report: &[u8]) -> Option<(Vec<&'static str>, Pushed)> {
    if report.len() < 12 || !FULL.contains(&report[0]) {
        return None;
    }
    // Byte 3 is the right side's buttons, 4 those in the middle and 5 the
    // left side's. B is the bottom face button, A the right one.
    const RIGHT: [(u8, &str); 6] = [
        (0x01, "West"),
        (0x02, "North"),
        (0x04, "South"),
        (0x08, "East"),
        (0x40, "RB"),
        (0x80, "RT"),
    ];
    const MIDDLE: [(u8, &str); 5] = [(0x01, "Back"), (0x02, "Start"), (0x04, "RS"), (0x08, "LS"), (0x10, "Guide")];
    const LEFT: [(u8, &str); 6] = [
        (0x01, "Down"),
        (0x02, "Up"),
        (0x04, "Right"),
        (0x08, "Left"),
        (0x40, "LB"),
        (0x80, "LT"),
    ];
    let mut held: Vec<&'static str> = Vec::new();
    for (byte, buttons) in [(report[3], &RIGHT[..]), (report[4], &MIDDLE[..]), (report[5], &LEFT[..])] {
        held.extend(buttons.iter().filter(|(bit, _)| byte & bit != 0).map(|(_, name)| *name));
    }
    // Each stick is two 12-bit numbers in three bytes, up counting upwards.
    let stick = |b: &[u8]| {
        let x = i32::from(b[0]) | (i32::from(b[1] & 0x0F) << 8);
        let y = i32::from(b[1] >> 4) | (i32::from(b[2]) << 4);
        (x - CENTRE, y - CENTRE)
    };
    let (lx, ly) = stick(&report[6..9]);
    let (rx, ry) = stick(&report[9..12]);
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
    let all_the_way = |place: &str| if held.contains(&place) { 1.0 } else { 0.0 };
    let pushed = Pushed {
        sticks: [lx, ly, rx, ry].map(|value| (value as f32 / FULL_TRAVEL).clamp(-1.0, 1.0)),
        triggers: [all_the_way("LT"), all_the_way("RT")],
    };
    Some((held, pushed))
}

/// A full report of one Joy-Con. What it has for the other side is no stick
/// or button of its own.
fn decode_half(report: &[u8], left: bool) -> Option<(Vec<&'static str>, Pushed)> {
    let (mut held, mut pushed) = decode(report)?;
    held.retain(|place| {
        left == (place.starts_with("LS") || ["Back", "Up", "Down", "Left", "Right", "LB", "LT"].contains(place))
    });
    let (stick, trigger) = if left { (2..4, 1) } else { (0..2, 0) };
    pushed.sticks[stick].fill(0.0);
    pushed.triggers[trigger] = 0.0;
    Some((held, pushed))
}

/// A simple report of one Joy-Con, which counts its buttons and its stick's
/// eight ways as it is held sideways, the rail up. Here they are as in the
/// pair, both halves upright: what is up on a left one held sideways is right
/// then, and left on a right one (`HandleCombinedSimpleControllerStateL` and
/// `R`, `SDL_hidapi_switch.c`, release-3.4.20, and "Stick hat data" in
/// dekuNukem's "bluetooth_hid_notes", both read 1 January 2027).
fn decode_simple_half(report: &[u8], left: bool) -> Option<(Vec<&'static str>, Pushed)> {
    const LEFT: [(usize, u8, &str); 8] = [
        (1, 0x01, "Left"),
        (1, 0x02, "Down"),
        (1, 0x04, "Up"),
        (1, 0x08, "Right"),
        (2, 0x01, "Back"),
        (2, 0x04, "LS"),
        (2, 0x40, "LB"),
        (2, 0x80, "LT"),
    ];
    const RIGHT: [(usize, u8, &str); 9] = [
        (1, 0x01, "East"),
        (1, 0x02, "North"),
        (1, 0x04, "South"),
        (1, 0x08, "West"),
        (2, 0x02, "Start"),
        (2, 0x08, "RS"),
        (2, 0x10, "Guide"),
        (2, 0x40, "RB"),
        (2, 0x80, "RT"),
    ];
    if report.len() < 4 || report[0] != 0x3F {
        return None;
    }
    let buttons = if left { &LEFT[..] } else { &RIGHT[..] };
    let mut held: Vec<&'static str> =
        buttons.iter().filter(|(byte, bit, _)| report[*byte] & bit != 0).map(|(.., place)| *place).collect();
    let hat = if report[3] < 8 { (report[3] + if left { 2 } else { 6 }) % 8 } else { report[3] };
    let [up, down, west, east] = ways(hat).map(|on| f32::from(u8::from(on)));
    let (x, y) = (east - west, up - down);
    let pulled = |place: &str| if held.contains(&place) { 1.0 } else { 0.0 };
    let pushed = Pushed {
        sticks: if left { [x, y, 0.0, 0.0] } else { [0.0, 0.0, x, y] },
        triggers: [pulled("LT"), pulled("RT")],
    };
    held.extend(crate::pads::stick_directions(pushed.sticks));
    Some((held, pushed))
}

/// Whether a hat points up, down, left and right.
fn ways(hat: u8) -> [bool; 4] {
    [matches!(hat, 7 | 0 | 1), matches!(hat, 3..=5), matches!(hat, 5..=7), matches!(hat, 1..=3)]
}

/// What a simple report says is held, by place. `None` for any other report.
/// Two bytes of buttons, the d-pad as a hat, 0 for up going round clockwise,
/// and four 16-bit axes with 0x8000 in the middle, counting up as a stick
/// falls (`SwitchSimpleStatePacket_t` and `HandleSimpleControllerState`,
/// `SDL_hidapi_switch.c`, release-3.4.0). SDL starts from sticks that reach
/// half the range, so half of that counts as pushed here.
fn decode_simple(report: &[u8]) -> Option<Vec<&'static str>> {
    const HALF: i32 = 0x2000;
    if report.len() < 12 || report[0] != 0x3F {
        return None;
    }
    const FIRST: [&str; 8] = ["South", "East", "West", "North", "LB", "RB", "LT", "RT"];
    const SECOND: [&str; 5] = ["Back", "Start", "LS", "RS", "Guide"];
    let mut held: Vec<&'static str> = Vec::new();
    for (byte, places) in [(report[1], &FIRST[..]), (report[2], &SECOND[..])] {
        held.extend(places.iter().enumerate().filter(|(bit, _)| byte & (1 << bit) != 0).map(|(_, place)| *place));
    }
    held.extend(ways(report[3]).into_iter().zip(["Up", "Down", "Left", "Right"]).filter(|(on, _)| *on).map(|(_, way)| way));
    let axis = |at: usize| i32::from(u16::from_le_bytes([report[at], report[at + 1]])) - 0x8000;
    for (value, plus, minus) in [
        (axis(4), "LS X+", "LS X-"),
        (-axis(6), "LS Y+", "LS Y-"),
        (axis(8), "RS X+", "RS X-"),
        (-axis(10), "RS Y+", "RS Y-"),
    ] {
        if value > HALF {
            held.push(plus);
        } else if value < -HALF {
            held.push(minus);
        }
    }
    Some(held)
}

#[cfg(windows)]
mod imp {
    use super::{Pushed, JOY_CON_LEFT, JOY_CON_RIGHT, PRO_CONTROLLER};
    use std::collections::HashMap;
    use std::sync::{Mutex, OnceLock};
    use std::time::{Duration, Instant};

    const NINTENDO: u16 = 0x057E;
    /// A pad sending full reports sends one every few milliseconds, so one
    /// that has sent none for this long sends simple ones again, or is gone.
    const FRESH: Duration = Duration::from_millis(500);
    /// How often new pads are looked for.
    const LOOK_EVERY: Duration = Duration::from_secs(2);

    /// One Pro Controller or Joy-Con being read, by its device path, with what
    /// its last full report said and when, and what its last simple one said
    /// if that came after it.
    struct Reading {
        path: String,
        product: u16,
        last: Option<(Instant, (Vec<&'static str>, Pushed))>,
        simple: Option<(Vec<&'static str>, Pushed)>,
    }

    impl Reading {
        fn full(&self) -> Option<(Vec<&'static str>, Pushed)> {
            let (at, state) = self.last.as_ref()?;
            (at.elapsed() < FRESH).then(|| state.clone())
        }
    }

    /// In the order found.
    fn readings() -> &'static Mutex<Vec<Reading>> {
        static READINGS: OnceLock<Mutex<Vec<Reading>>> = OnceLock::new();
        READINGS.get_or_init(|| Mutex::new(Vec::new()))
    }

    /// What `ask` says of the `nth` of this product, `None` when it isn't
    /// there.
    fn of<T>(product: u16, nth: usize, ask: impl Fn(&Reading) -> T) -> Option<T> {
        watch();
        readings().lock().unwrap().iter().filter(|r| r.product == product).nth(nth).map(ask)
    }

    pub fn state(nth: usize) -> Option<(Vec<&'static str>, Pushed)> {
        of(PRO_CONTROLLER, nth, Reading::full)?
    }

    /// What one Joy-Con last said, in either kind of report.
    pub fn half(product: u16, nth: usize) -> Option<(Vec<&'static str>, Pushed)> {
        of(product, nth, |r| r.simple.clone().or_else(|| r.full()).unwrap_or_default())
    }

    pub fn found(product: u16) -> usize {
        watch();
        readings().lock().unwrap().iter().filter(|r| r.product == product).count()
    }

    pub fn reported(nth: usize) -> Vec<&'static str> {
        half(PRO_CONTROLLER, nth).unwrap_or_default().0
    }

    static GAME_CONTROLLERS: Mutex<Vec<(u16, u16)>> = Mutex::new(Vec::new());

    pub fn game_controllers() -> Vec<(u16, u16)> {
        watch();
        GAME_CONTROLLERS.lock().unwrap().clone()
    }

    /// Whether a HID device says it is a joystick or a gamepad (usage page 1,
    /// usages 4 and 5, USB HID Usage Tables). Opened for neither reading nor
    /// writing, which is enough to ask and disturbs nobody using it.
    fn is_game_controller(path: &str) -> bool {
        use std::os::windows::fs::OpenOptionsExt;
        use windows::Win32::Storage::FileSystem::{FILE_SHARE_READ, FILE_SHARE_WRITE};
        std::fs::OpenOptions::new()
            .access_mode(0)
            .share_mode((FILE_SHARE_READ | FILE_SHARE_WRITE).0)
            .open(path)
            .ok()
            .and_then(|file| caps(&file))
            .is_some_and(|caps| caps.UsagePage == 1 && matches!(caps.Usage, 4 | 5))
    }

    pub fn watch() {
        static STARTED: OnceLock<()> = OnceLock::new();
        STARTED.get_or_init(|| {
            std::thread::spawn(|| {
                // Each device is asked what it is once, when it first shows.
                let mut asked: HashMap<String, bool> = HashMap::new();
                loop {
                    let paths = hid_paths();
                    for path in &paths {
                        // A device's path names its ids, in a form that
                        // differs between USB and Bluetooth, so this only
                        // spares opening every other device.
                        if !super::ids_in(path).is_some_and(|(vendor, product)| is_read(vendor, product)) {
                            continue;
                        }
                        if readings().lock().unwrap().iter().any(|r| r.path == *path) {
                            continue;
                        }
                        if let Some((file, length, product)) = open(path) {
                            readings().lock().unwrap().push(Reading { path: path.clone(), product, last: None, simple: None });
                            let path = path.clone();
                            std::thread::spawn(move || read(path, file, length, product));
                        }
                    }
                    asked.retain(|path, _| paths.contains(path));
                    let mut controllers = Vec::new();
                    for path in &paths {
                        let is_one = *asked.entry(path.clone()).or_insert_with(|| is_game_controller(path));
                        let ids = super::ids_in(path);
                        controllers.extend(ids.filter(|&(vendor, product)| is_one || super::is_switch_2(vendor, product)));
                    }
                    *GAME_CONTROLLERS.lock().unwrap() = controllers;
                    std::thread::sleep(LOOK_EVERY);
                }
            });
        });
    }

    /// Reads one pad's reports until it goes, then forgets it.
    fn read(path: String, mut file: std::fs::File, length: usize, product: u16) {
        use std::io::Read;
        let mut report = vec![0u8; length];
        while let Ok(read) = file.read(&mut report) {
            if read == 0 {
                break;
            }
            let report = &report[..read];
            let (full, simple) = match product {
                JOY_CON_LEFT | JOY_CON_RIGHT => {
                    let left = product == JOY_CON_LEFT;
                    (super::decode_half(report, left), super::decode_simple_half(report, left))
                }
                _ => (super::decode(report), super::decode_simple(report).map(|held| (held, Pushed::default()))),
            };
            if full.is_none() && simple.is_none() {
                continue;
            }
            if let Some(reading) = readings().lock().unwrap().iter_mut().find(|r| r.path == path) {
                if let Some(state) = full {
                    reading.last = Some((Instant::now(), state));
                }
                reading.simple = simple;
            }
        }
        readings().lock().unwrap().retain(|r| r.path != path);
    }

    fn is_read(vendor: u16, product: u16) -> bool {
        vendor == NINTENDO && matches!(product, PRO_CONTROLLER | JOY_CON_LEFT | JOY_CON_RIGHT)
    }

    /// Opens a HID device for reading, shared, when it is one read here, with
    /// the length of its input reports, which each read has to be, and its
    /// product id.
    fn open(path: &str) -> Option<(std::fs::File, usize, u16)> {
        open_shared(path, is_read).filter(|(_, length, _)| *length >= 12)
    }

    /// Opens a HID device for reading only, shared with every other program
    /// that has it open, when `wanted` takes its USB vendor and product ids,
    /// with the length of its input reports, which each read has to be, and
    /// its product id. Nothing is sent to the device: its ids and report
    /// length are what Windows already knows of it (`HidD_GetAttributes`,
    /// `HidD_GetPreparsedData`, `HidP_GetCaps`), not a report asked of it.
    /// sony_pad.rs opens Sony's pads this way too.
    pub(crate) fn open_shared(path: &str, wanted: impl Fn(u16, u16) -> bool) -> Option<(std::fs::File, usize, u16)> {
        use std::os::windows::fs::OpenOptionsExt;
        use std::os::windows::io::AsRawHandle;
        use windows::Win32::Devices::HumanInterfaceDevice::{HidD_GetAttributes, HIDD_ATTRIBUTES};
        use windows::Win32::Foundation::HANDLE;
        use windows::Win32::Storage::FileSystem::{FILE_SHARE_READ, FILE_SHARE_WRITE};

        let file = std::fs::OpenOptions::new()
            .read(true)
            .share_mode((FILE_SHARE_READ | FILE_SHARE_WRITE).0)
            .open(path)
            .ok()?;
        let handle = HANDLE(file.as_raw_handle());
        let mut attributes = HIDD_ATTRIBUTES {
            Size: std::mem::size_of::<HIDD_ATTRIBUTES>() as u32,
            ..Default::default()
        };
        // The call fills in what it is handed.
        let known = unsafe { HidD_GetAttributes(handle, &mut attributes) };
        if !known || !wanted(attributes.VendorID, attributes.ProductID) {
            return None;
        }
        let length = usize::from(caps(&file)?.InputReportByteLength);
        Some((file, length, attributes.ProductID))
    }

    /// What Windows knows of an open HID device: what kind it is and how long
    /// its reports are.
    fn caps(file: &std::fs::File) -> Option<windows::Win32::Devices::HumanInterfaceDevice::HIDP_CAPS> {
        use std::os::windows::io::AsRawHandle;
        use windows::Win32::Devices::HumanInterfaceDevice::{
            HidD_FreePreparsedData, HidD_GetPreparsedData, HidP_GetCaps, HIDP_CAPS, HIDP_STATUS_SUCCESS,
            PHIDP_PREPARSED_DATA,
        };
        use windows::Win32::Foundation::HANDLE;

        // Each call fills in what it is handed, and the preparsed data is
        // freed once read.
        unsafe {
            let mut preparsed = PHIDP_PREPARSED_DATA::default();
            if !HidD_GetPreparsedData(HANDLE(file.as_raw_handle()), &mut preparsed) {
                return None;
            }
            let mut caps: HIDP_CAPS = std::mem::zeroed();
            let status = HidP_GetCaps(preparsed, &mut caps);
            let _ = HidD_FreePreparsedData(preparsed);
            (status == HIDP_STATUS_SUCCESS).then_some(caps)
        }
    }

    /// The paths of the HID devices plugged in. sony_pad.rs looks among them
    /// too.
    pub(crate) fn hid_paths() -> Vec<String> {
        use windows::core::PCWSTR;
        use windows::Win32::Devices::DeviceAndDriverInstallation::{
            SetupDiDestroyDeviceInfoList, SetupDiEnumDeviceInterfaces, SetupDiGetClassDevsW,
            SetupDiGetDeviceInterfaceDetailW, DIGCF_DEVICEINTERFACE, DIGCF_PRESENT, SP_DEVICE_INTERFACE_DATA,
            SP_DEVICE_INTERFACE_DETAIL_DATA_W,
        };
        use windows::Win32::Devices::HumanInterfaceDevice::HidD_GetHidGuid;

        let mut paths = Vec::new();
        // Calls into Windows with every buffer sized as the call asks, and the
        // list freed at the end.
        unsafe {
            let guid = HidD_GetHidGuid();
            let Ok(set) =
                SetupDiGetClassDevsW(Some(&guid as *const _), PCWSTR::null(), None, DIGCF_PRESENT | DIGCF_DEVICEINTERFACE)
            else {
                return paths;
            };
            let mut index = 0u32;
            loop {
                let mut interface = SP_DEVICE_INTERFACE_DATA {
                    cbSize: std::mem::size_of::<SP_DEVICE_INTERFACE_DATA>() as u32,
                    ..Default::default()
                };
                if SetupDiEnumDeviceInterfaces(set, None, &guid, index, &mut interface).is_err() {
                    break;
                }
                index += 1;
                let mut size = 0u32;
                let _ = SetupDiGetDeviceInterfaceDetailW(set, &interface, None, 0, Some(&mut size as *mut u32), None);
                if (size as usize) < std::mem::size_of::<SP_DEVICE_INTERFACE_DETAIL_DATA_W>() {
                    continue;
                }
                // u32s keep the buffer aligned for the struct laid over it.
                let mut buffer = vec![0u32; (size as usize).div_ceil(4)];
                let detail = buffer.as_mut_ptr().cast::<SP_DEVICE_INTERFACE_DETAIL_DATA_W>();
                (*detail).cbSize = std::mem::size_of::<SP_DEVICE_INTERFACE_DETAIL_DATA_W>() as u32;
                if SetupDiGetDeviceInterfaceDetailW(set, &interface, Some(detail), size, None, None).is_err() {
                    continue;
                }
                let path = std::ptr::addr_of!((*detail).DevicePath).cast::<u16>();
                let length = (0..).take_while(|&i| *path.add(i) != 0).count();
                paths.push(String::from_utf16_lossy(std::slice::from_raw_parts(path, length)));
            }
            let _ = SetupDiDestroyDeviceInfoList(set);
        }
        paths
    }
}

/// What sony_pad.rs shares with this reader.
#[cfg(windows)]
pub(crate) use imp::{hid_paths, open_shared};

#[cfg(not(windows))]
mod imp {
    pub fn state(_nth: usize) -> Option<(Vec<&'static str>, super::Pushed)> {
        None
    }

    pub fn found(_product: u16) -> usize {
        0
    }

    pub fn half(_product: u16, _nth: usize) -> Option<(Vec<&'static str>, super::Pushed)> {
        None
    }

    pub fn reported(_nth: usize) -> Vec<&'static str> {
        Vec::new()
    }

    pub fn game_controllers() -> Vec<(u16, u16)> {
        Vec::new()
    }

    pub fn watch() {}
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A full report with these buttons and sticks, the rest as a pad at rest
    /// sends it: a timer, the battery, and motion data after the sticks.
    fn report(id: u8, right: u8, middle: u8, left: u8, sticks: [(i32, i32); 2]) -> Vec<u8> {
        let mut report = vec![id, 0x5A, 0x8E, right, middle, left];
        for (x, y) in sticks {
            let (x, y) = ((x + CENTRE) as u16, (y + CENTRE) as u16);
            report.extend([(x & 0xFF) as u8, ((x >> 8) as u8 & 0x0F) | ((y & 0x0F) << 4) as u8, (y >> 4) as u8]);
        }
        report.extend([0x0B; 52]);
        report
    }

    fn held_in(report: &[u8]) -> Option<Vec<&'static str>> {
        decode(report).map(|(held, _)| held)
    }

    #[test]
    fn sticks_are_read_all_the_way_and_triggers_are_on_or_off() {
        let (_, pushed) = decode(&report(0x30, 0x80, 0, 0, [(700, -1400), (1900, 0)])).unwrap();
        assert_eq!(pushed, Pushed { sticks: [0.5, -1.0, 1.0, 0.0], triggers: [0.0, 1.0] });
    }

    #[test]
    fn a_pad_at_rest_holds_nothing_whatever_its_timer_and_motion_say() {
        assert_eq!(held_in(&report(0x30, 0, 0, 0, [(0, 0), (0, 0)])), Some(vec![]));
        assert_eq!(held_in(&report(0x30, 0, 0, 0, [(150, -200), (-90, 60)])), Some(vec![]));
    }

    #[test]
    fn face_buttons_go_by_where_they_sit() {
        let held = |right| held_in(&report(0x30, right, 0, 0, [(0, 0), (0, 0)])).unwrap();
        assert_eq!(held(0x04), ["South"]);
        assert_eq!(held(0x08), ["East"]);
        assert_eq!(held(0x01), ["West"]);
        assert_eq!(held(0x02), ["North"]);
        assert_eq!(held(0x40 | 0x80), ["RB", "RT"]);
    }

    #[test]
    fn the_middle_and_left_buttons_are_read() {
        let held = held_in(&report(0x30, 0, 0x01 | 0x02 | 0x10, 0x02 | 0x40 | 0x80, [(0, 0), (0, 0)])).unwrap();
        assert_eq!(held, ["Back", "Start", "Guide", "Up", "LB", "LT"]);
        let held = held_in(&report(0x30, 0, 0x04 | 0x08, 0x01 | 0x04 | 0x08, [(0, 0), (0, 0)])).unwrap();
        assert_eq!(held, ["RS", "LS", "Down", "Right", "Left"]);
    }

    #[test]
    fn the_capture_button_and_the_rail_buttons_are_left_out() {
        assert_eq!(held_in(&report(0x30, 0x10 | 0x20, 0x20, 0x10 | 0x20, [(0, 0), (0, 0)])), Some(vec![]));
    }

    #[test]
    fn a_stick_counts_once_pushed_about_half_way() {
        let held = held_in(&report(0x30, 0, 0, 0, [(1200, 900), (-1100, -1300)])).unwrap();
        assert_eq!(held, ["LS X+", "LS Y+", "RS X-", "RS Y-"]);
        let held = held_in(&report(0x30, 0, 0, 0, [(-800, -50), (20, 750)])).unwrap();
        assert_eq!(held, ["LS X-", "RS Y+"]);
    }

    #[test]
    fn a_reply_to_a_command_is_read_like_a_full_report() {
        assert_eq!(held_in(&report(0x21, 0x04, 0, 0, [(0, 0), (0, 0)])), Some(vec!["South"]));
    }

    /// A simple report with these buttons, hat and axes.
    fn simple(first: u8, second: u8, hat: u8, axes: [u16; 4]) -> Vec<u8> {
        let mut report = vec![0x3F, first, second, hat];
        report.extend(axes.iter().flat_map(|axis| axis.to_le_bytes()));
        report.resize(64, 0);
        report
    }

    #[test]
    fn a_simple_report_gives_the_same_places() {
        const REST: [u16; 4] = [0x8000; 4];
        assert_eq!(decode_simple(&simple(0, 0, 8, REST)), Some(vec![]));
        assert_eq!(decode_simple(&simple(0x01 | 0x08 | 0x80, 0x10, 1, REST)).unwrap(), ["South", "North", "RT", "Guide", "Up", "Right"]);
        assert_eq!(decode_simple(&simple(0, 0x01 | 0x02 | 0x20, 5, REST)).unwrap(), ["Back", "Start", "Down", "Left"]);
        let pushed = simple(0, 0, 8, [0xC000, 0x4000, 0x8400, 0xC000]);
        assert_eq!(decode_simple(&pushed).unwrap(), ["LS X+", "LS Y+", "RS Y-"], "up counts down in this one");
        assert_eq!(decode_simple(&report(0x30, 0x04, 0, 0, [(0, 0), (0, 0)])), None);
        assert_eq!(decode_simple(&[0x3F, 0x01]), None);
    }

    #[test]
    fn two_halves_in_full_reports_are_one_controller() {
        // The side a half hasn't got reads as its sticks' far corner.
        const NONE: (i32, i32) = (-CENTRE, -CENTRE);
        let left = decode_half(&report(0x30, 0, 0x01 | 0x08, 0x02 | 0x40, [(1400, 0), NONE]), true).unwrap();
        assert_eq!(left.0, ["Back", "LS", "Up", "LB", "LS X+"]);
        let right = decode_half(&report(0x30, 0x04 | 0x80, 0x02 | 0x10, 0, [NONE, (0, -1400)]), false).unwrap();
        assert_eq!(right.0, ["South", "RT", "Start", "Guide", "RS Y-"]);
        let (held, pushed) = together(left, right);
        assert_eq!(held, ["Back", "LS", "Up", "LB", "LS X+", "South", "RT", "Start", "Guide", "RS Y-"]);
        assert_eq!(pushed, Pushed { sticks: [1.0, 0.0, 0.0, -1.0], triggers: [0.0, 1.0] });
    }

    #[test]
    fn two_halves_in_simple_reports_are_held_upright() {
        // The axes are only filling, 0x8000 in each.
        let half = |first, second, hat, left| decode_simple_half(&simple(first, second, hat, [0x8000; 4]), left).unwrap();
        for left in [true, false] {
            assert_eq!(half(0, 0, 8, left), (vec![], Pushed::default()));
        }
        assert_eq!(half(0x01 | 0x04, 0x01 | 0x80, 8, true).0, ["Left", "Up", "Back", "LT"]);
        assert_eq!(half(0x02 | 0x08, 0x04 | 0x40, 8, true).0, ["Down", "Right", "LS", "LB"]);
        assert_eq!(half(0x01 | 0x04, 0x02 | 0x80, 8, false).0, ["East", "South", "Start", "RT"]);
        assert_eq!(half(0x02 | 0x08, 0x08 | 0x10 | 0x40, 8, false).0, ["North", "West", "RS", "Guide", "RB"]);
        // SL, SR and the capture button have no place.
        assert!(half(0x30, 0x20, 8, true).0.is_empty() && half(0x30, 0, 8, false).0.is_empty());

        let stick = |hat, left| half(0, 0, hat, left).1.sticks;
        assert_eq!([0, 2, 4, 6].map(|hat| stick(hat, true)[..2].to_vec()), [[1.0, 0.0], [0.0, -1.0], [-1.0, 0.0], [0.0, 1.0]]);
        assert_eq!([0, 2, 4, 6].map(|hat| stick(hat, false)[2..].to_vec()), [[-1.0, 0.0], [0.0, 1.0], [1.0, 0.0], [0.0, -1.0]]);
        assert_eq!(half(0, 0, 7, true).0, ["LS X+", "LS Y+"]);
        assert_eq!(half(0, 0, 7, false).0, ["RS X-", "RS Y-"]);
        assert_eq!(decode_simple_half(&report(0x30, 0, 0, 0, [(0, 0); 2]), true), None);
    }

    #[test]
    fn a_path_names_its_ids_on_a_cable_and_over_bluetooth() {
        // The last part of a path is Windows' own and may hold any digits.
        let cable = r"\\?\hid#vid_057e&pid_2069&mi_00#8&2009abc&0&0000#{4d1e55b2-f16f-11cf-88cb-001111000030}";
        assert_eq!(ids_in(cable), Some((0x057E, 0x2069)));
        let bluetooth = r"\\?\HID#{00001124-0000-1000-8000-00805f9b34fb}_VID&0002057e_PID&2009#8&1&0&0000#{4d1e55b2}";
        assert_eq!(ids_in(bluetooth), Some((0x057E, 0x2009)));
        assert_eq!(ids_in(r"\\?\hid#elan0001&col01#5&1"), None);
    }

    #[test]
    fn a_switch_2_controller_is_told_from_the_first_switchs() {
        assert!([0x2066, 0x2067, 0x2068, 0x2069, 0x2073].iter().all(|&product| is_switch_2(0x057E, product)));
        assert!(!is_switch_2(0x057E, 0x2009));
        assert!(!is_switch_2(0x045E, 0x2069), "someone else's");
    }

    #[test]
    fn a_simple_report_is_left_to_gilrs() {
        assert_eq!(held_in(&[0x3F, 0x01, 0x00, 0x08, 0x00, 0x80, 0x00, 0x80, 0x00, 0x80, 0x00, 0x80]), None);
        assert_eq!(held_in(&[0x30, 0x00, 0x8E]), None);
    }
}
