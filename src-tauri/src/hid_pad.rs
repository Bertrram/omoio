//! Reads the older pads neither Windows' Xbox interface nor sony_pad.rs and
//! switch_pro.rs read, such as Logitech's Dual Action, while a game is in
//! front.
//!
//! gilrs knows such a pad by its list, but hears it only while a window of
//! Omoio's is in front (pads.rs, `rescan`), and neither Cemu nor Dolphin can
//! be told of it: Omoio knows no name for it in their own readers. So its reports
//! are read here, shared and without sending the pad anything, as the other
//! two do, and Omoio plays it to them through its pad server (dsu.rs).
//!
//! Windows says what is in a report (`HidP_GetValueCaps`, `HidP_GetUsages`,
//! `HidP_GetUsageValue`, hidpi.h), and gilrs' list says which button is which:
//! it numbers a pad's buttons from its HID button 1, and its axes in the order
//! of their HID usages, X, Y, Z, Rx, Ry, Rz, slider, dial, which is how
//! DirectInput lays a pad out and SDL counts it (`EnumDevObjectsCallback` and
//! `SortDevObjects`, src/joystick/windows/SDL_dinputjoystick.c,
//! release-2.30.3). The list is SDL's own.

use crate::core::pad_state::Pushed;
use std::collections::HashMap;
use std::sync::{LazyLock, Mutex};

/// Where on a pad a button or half a trigger is.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Part {
    /// A HID button, counted from 1.
    Button(u16),
    /// An axis, by its place in the order above.
    Axis(usize),
}

impl Part {
    /// From gilrs' code for it, the kind above the number: 0 a button, 1 an
    /// axis (`EvCode::into_u32`, gilrs-core 0.6.8's `windows_wgi/gamepad.rs`).
    /// The d-pad's hat has codes of its own, and is read by its usage.
    fn from_code(code: u32) -> Option<Part> {
        let number = code & 0xFFFF;
        match code >> 16 {
            0 => Some(Part::Button(number as u16 + 1)),
            1 => Some(Part::Axis(number as usize)),
            _ => None,
        }
    }
}

/// Which part of a pad is which place.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Layout {
    places: Vec<(&'static str, Part)>,
    /// The axes of the left stick across and up, and the right one's.
    sticks: [Option<usize>; 4],
}

impl Layout {
    /// From gilrs' codes for each place and for the sticks' axes.
    pub fn new(places: impl IntoIterator<Item = (&'static str, u32)>, sticks: [Option<u32>; 4]) -> Layout {
        Layout {
            places: places.into_iter().filter_map(|(place, code)| Some((place, Part::from_code(code)?))).collect(),
            sticks: sticks.map(|code| match Part::from_code(code?)? {
                Part::Axis(at) => Some(at),
                Part::Button(_) => None,
            }),
        }
    }
}

/// What a pad's last report said.
#[derive(Debug, Clone, Default, PartialEq)]
struct Values {
    buttons: Vec<u16>,
    /// From -1 to 1, as the pad counts: down is positive on a stick.
    axes: Vec<f32>,
    /// The d-pad's hat, up as 0 and round clockwise to 7.
    hat: Option<u8>,
}

/// What is held on the pad, by place, and how far its sticks and triggers
/// are pushed.
fn decode(layout: &Layout, values: &Values) -> (Vec<&'static str>, Pushed) {
    let axis = |at: usize| values.axes.get(at).copied();
    // A trigger rests at one end of its axis.
    let pull = |part: Part| match part {
        Part::Button(number) => f32::from(u8::from(values.buttons.contains(&number))),
        Part::Axis(at) => axis(at).map_or(0.0, |value| (value + 1.0) / 2.0),
    };
    let mut held: Vec<&'static str> = Vec::new();
    let mut triggers = [0.0f32; 2];
    for &(place, part) in &layout.places {
        // An older pad's d-pad may be two axes, resting in the middle. gilrs
        // keeps one way of each and drops which half it is (`AxisMapping`,
        // mapping/mod.rs, gilrs 0.11.2), so both are read from it. Every line
        // in its list has left and up as the lower half.
        let ways = match place {
            "Left" | "Right" => Some(("Left", "Right")),
            "Up" | "Down" => Some(("Up", "Down")),
            _ => None,
        };
        if let (Some((lower, upper)), Part::Axis(at)) = (ways, part) {
            let way = match axis(at) {
                Some(value) if value < -0.5 => lower,
                Some(value) if value > 0.5 => upper,
                _ => continue,
            };
            if !held.contains(&way) {
                held.push(way);
            }
            continue;
        }
        let pulled = pull(part);
        match place {
            "LT" => triggers[0] = triggers[0].max(pulled),
            "RT" => triggers[1] = triggers[1].max(pulled),
            _ => {}
        }
        // A quarter, as for the other pads.
        if pulled > 0.25 && !held.contains(&place) {
            held.push(place);
        }
    }
    if let Some(hat) = values.hat {
        for (on, place) in [
            (matches!(hat, 7 | 0 | 1), "Up"),
            (matches!(hat, 3..=5), "Down"),
            (matches!(hat, 5..=7), "Left"),
            (matches!(hat, 1..=3), "Right"),
        ] {
            if on && !held.contains(&place) {
                held.push(place);
            }
        }
    }
    let stick = |at: Option<usize>| at.and_then(axis).unwrap_or(0.0);
    let [lx, ly, rx, ry] = layout.sticks.map(stick);
    let sticks = [lx, -ly, rx, -ry];
    held.extend(crate::pads::stick_directions(sticks));
    (held, Pushed { sticks, triggers })
}

/// What numbers one value in a report has, as the pad describes it.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Range {
    bits: u16,
    min: i32,
    max: i32,
}

impl Range {
    /// The value as the pad counts it, and the lowest and highest it has.
    /// Many pads give the highest of a full 8 or 16 bits as -1, having meant
    /// it without a sign.
    fn read(self, raw: u32) -> (i64, i64, i64) {
        let whole = 1i64 << self.bits.min(32);
        let (min, max) = (i64::from(self.min), i64::from(self.max));
        let raw = i64::from(raw) & (whole - 1);
        if max <= min {
            (raw, 0, whole - 1)
        } else if min < 0 && raw >= whole / 2 {
            (raw - whole, min, max)
        } else {
            (raw, min, max)
        }
    }

    /// From -1 at the lowest to 1 at the highest.
    fn part(self, raw: u32) -> f32 {
        let (value, min, max) = self.read(raw);
        (((value - min) as f32 / (max - min).max(1) as f32) * 2.0 - 1.0).clamp(-1.0, 1.0)
    }

    /// A hat's way, up as 0 and round clockwise to 7, or `None` for one let
    /// go, which is a number outside its range. Some hats know only four.
    fn way(self, raw: u32) -> Option<u8> {
        let (value, min, max) = self.read(raw);
        let ways = max - min + 1;
        let at = value - min;
        if !(0..ways).contains(&at) {
            return None;
        }
        match ways {
            8 => u8::try_from(at).ok(),
            4 => u8::try_from(at * 2).ok(),
            _ => None,
        }
    }
}

/// A pad gilrs lists, by the name it has in a layout: its USB vendor and
/// product ids, how many of that model come before it, and its buttons.
struct Known {
    ids: (u16, u16),
    nth: usize,
    layout: Layout,
}

/// The pads with a stick or button on half an axis, or on one turned round, in
/// gilrs' list: a `+a`, `-a` or `~` on anything but the d-pad, in the lines
/// for Windows that aren't 8BitDo's (gilrs 0.11.2, and more_mappings.txt).
/// gilrs drops that and says nothing of it, so such a trigger would count as
/// held at rest, and such a stick go the wrong way. They aren't read here.
const HALVED: [(u16, u16); 32] = [
    (0x00E0, 0x410E), // Technosaurus Magic Gamepad
    (0x03F0, 0x048D), // HyperX Clutch
    (0x044F, 0xB687), // TWCS Throttle
    (0x044F, 0xD003), // Thrustmaster Run N Drive
    (0x044F, 0xD008), // Thrustmaster Run N Drive
    (0x045E, 0x0028), // Microsoft Dual Strike
    (0x045E, 0x028E), // Xbox 360 Controller
    (0x045E, 0x02A1), // Xbox 360 Receiver
    (0x045E, 0x02EA), // Xbox One Controller
    (0x045E, 0x0B0A), // Xbox Adaptive Controller
    (0x046D, 0xC20B), // Logitech WingMan Action Pad
    (0x047D, 0x4003), // Xterminator Digital Gamepad
    (0x054C, 0x0268), // PS3 Controller
    (0x057E, 0x2069), // Nintendo Switch 2 Pro Controller
    (0x057E, 0x2073), // NSO GameCube Controller
    (0x06A3, 0xF622), // Cyborg V.3 Rumble
    (0x0926, 0x8888), // Cyber Gadget GameCube Controller
    (0x0955, 0xB400), // NVIDIA Virtual
    (0x0C12, 0x8810), // Xbox Controller
    (0x0E8F, 0x3013), // Mayflash Adapter
    (0x0F0D, 0x0164), // Hori Fighting Commander Octa
    (0x1209, 0x2F07), // OrangeFox86 DreamPicoPort
    (0x1532, 0x02A6), // Razer Huntsman V3 Pro
    (0x1532, 0x0900), // Razer Serval
    (0x1949, 0x0403), // Ipega PG9087
    (0x1A34, 0x0802), // Speedlink 6555
    (0x20BC, 0x6050), // Xiaomi XMGP01YM
    (0x289B, 0x0032), // Raphnet GC and N64 Adapter
    (0x289B, 0x0060), // Raphnet GC and N64 Adapter
    (0x289B, 0x00D0), // Raphnet Dreamcast Adapter
    (0x28DE, 0x11FF), // Steam Virtual Gamepad
    (0x362C, 0x0001), // Yawman Arrow
];

static KNOWN: LazyLock<Mutex<HashMap<String, Known>>> = LazyLock::new(Mutex::default);

/// Has the pad called `device` read from now on. Said at each look at the
/// pads, so its layout is asked for only when it is news. It is kept when
/// gilrs loses the pad, as it can while a game is in front. Not one of
/// `HALVED`, which stays a pad only gilrs hears.
pub fn learn(device: &str, ids: (u16, u16), nth: usize, layout: impl FnOnce() -> Layout) {
    if HALVED.contains(&ids) {
        return;
    }
    let mut known = KNOWN.lock().unwrap();
    if known.get(device).is_some_and(|it| it.ids == ids && it.nth == nth) {
        return;
    }
    known.insert(device.to_string(), Known { ids, nth, layout: layout() });
    drop(known);
    imp::watch();
}

/// Whether the pad is plugged in and read here.
pub fn reads(device: &str) -> bool {
    KNOWN.lock().unwrap().get(device).is_some_and(|it| imp::values(it.ids, it.nth).is_some())
}

/// What the pad has held and how far its sticks and triggers are pushed, or
/// `None` when it isn't there. Such a pad may send a report only when
/// something on it changes, so the last one holds for as long as it is
/// plugged in.
pub fn state(device: &str) -> Option<(Vec<&'static str>, Pushed)> {
    let known = KNOWN.lock().unwrap();
    let it = known.get(device)?;
    Some(imp::values(it.ids, it.nth)?.map_or_else(Default::default, |values| decode(&it.layout, &values)))
}

#[cfg(windows)]
mod imp {
    use super::{Range, Values, KNOWN};
    use std::collections::HashSet;
    use std::os::windows::io::AsRawHandle;
    use std::sync::{Mutex, OnceLock};
    use std::time::Duration;
    use windows::Win32::Devices::HumanInterfaceDevice::{
        HidD_FreePreparsedData, HidD_GetPreparsedData, HidP_GetCaps, HidP_GetUsageValue, HidP_GetUsages,
        HidP_GetValueCaps, HidP_Input, HidP_MaxUsageListLength, HIDP_CAPS, HIDP_STATUS_SUCCESS, HIDP_VALUE_CAPS,
        PHIDP_PREPARSED_DATA,
    };
    use windows::Win32::Foundation::HANDLE;

    /// How often new pads are looked for.
    const LOOK_EVERY: Duration = Duration::from_secs(2);

    /// The HID usage pages and usages read (USB HID Usage Tables): the
    /// desktop page's axes and hat, and the button page.
    const DESKTOP: u16 = 1;
    const BUTTONS: u16 = 9;
    const HAT: u16 = 0x39;
    const JOYSTICK: u16 = 4;
    const GAMEPAD: u16 = 5;

    /// One pad being read, by its device path, with what it last said.
    struct Reading {
        path: String,
        ids: (u16, u16),
        last: Option<Values>,
    }

    /// In the order found.
    static READINGS: Mutex<Vec<Reading>> = Mutex::new(Vec::new());

    /// What the `nth` pad with these ids last said, `Some(None)` before it
    /// has said anything, and `None` when it isn't there.
    pub fn values(ids: (u16, u16), nth: usize) -> Option<Option<Values>> {
        let readings = READINGS.lock().unwrap();
        readings.iter().filter(|r| r.ids == ids).nth(nth).map(|r| r.last.clone())
    }

    pub fn watch() {
        static STARTED: OnceLock<()> = OnceLock::new();
        STARTED.get_or_init(|| {
            std::thread::spawn(|| {
                // Devices with a pad's ids that aren't its buttons, such as
                // the keys of one that has a keyboard in it too.
                let mut others: HashSet<String> = HashSet::new();
                loop {
                    let known: HashSet<(u16, u16)> = KNOWN.lock().unwrap().values().map(|it| it.ids).collect();
                    let paths = crate::switch_pro::hid_paths();
                    others.retain(|path| paths.contains(path));
                    for path in paths {
                        let Some(ids) = crate::switch_pro::ids_in(&path).filter(|ids| known.contains(ids)) else {
                            continue;
                        };
                        // Windows names the ones XInput reads so.
                        let xinput = path.to_lowercase().contains("&ig_");
                        if xinput || others.contains(&path) || READINGS.lock().unwrap().iter().any(|r| r.path == path) {
                            continue;
                        }
                        let opened = crate::switch_pro::open_shared(&path, |vendor, product| (vendor, product) == ids);
                        // One that can't be opened now may be later.
                        let Some((file, length, _)) = opened else { continue };
                        let Some(shape) = Shape::of(&file) else {
                            others.insert(path);
                            continue;
                        };
                        crate::omoio_log::line(&format!(
                            "Pads: reads {:04x}:{:04x} over HID, {} axes, {}",
                            ids.0,
                            ids.1,
                            shape.axes.len(),
                            if shape.hat.is_some() { "a hat" } else { "no hat" }
                        ));
                        READINGS.lock().unwrap().push(Reading { path: path.clone(), ids, last: None });
                        std::thread::spawn(move || read(&path, file, length, &shape));
                    }
                    std::thread::sleep(LOOK_EVERY);
                }
            });
        });
    }

    /// Reads one pad's reports until it goes, then forgets it.
    fn read(path: &str, mut file: std::fs::File, length: usize, shape: &Shape) {
        use std::io::Read;
        let mut report = vec![0u8; length];
        let mut values = Values { axes: vec![0.0; shape.axes.len()], ..Values::default() };
        while let Ok(read) = file.read(&mut report) {
            if read == 0 {
                break;
            }
            shape.read(&mut report, &mut values);
            if let Some(reading) = READINGS.lock().unwrap().iter_mut().find(|r| r.path == path) {
                reading.last = Some(values.clone());
            }
        }
        READINGS.lock().unwrap().retain(|r| r.path != path);
    }

    /// A value in a pad's reports.
    #[derive(Clone, Copy)]
    struct Value {
        usage: u16,
        collection: u16,
        range: Range,
    }

    /// What is in a pad's reports, as Windows took it from the pad.
    struct Shape {
        preparsed: PHIDP_PREPARSED_DATA,
        /// In the order gilrs counts them.
        axes: Vec<Value>,
        hat: Option<Value>,
    }

    impl Shape {
        /// `None` for a device that is no joystick or gamepad.
        fn of(file: &std::fs::File) -> Option<Shape> {
            // Each call fills in what it is handed, and `Shape` frees the
            // preparsed data once it goes.
            unsafe {
                let mut preparsed = PHIDP_PREPARSED_DATA::default();
                if !HidD_GetPreparsedData(HANDLE(file.as_raw_handle()), &mut preparsed) {
                    return None;
                }
                let mut shape = Shape { preparsed, axes: Vec::new(), hat: None };
                let mut caps: HIDP_CAPS = std::mem::zeroed();
                if HidP_GetCaps(preparsed, &mut caps) != HIDP_STATUS_SUCCESS
                    || caps.UsagePage != DESKTOP
                    || !matches!(caps.Usage, JOYSTICK | GAMEPAD)
                {
                    return None;
                }
                let mut count = caps.NumberInputValueCaps;
                let mut found = vec![HIDP_VALUE_CAPS::default(); usize::from(count)];
                if count > 0
                    && HidP_GetValueCaps(HidP_Input, found.as_mut_ptr(), &mut count, preparsed) != HIDP_STATUS_SUCCESS
                {
                    return None;
                }
                for caps in found.iter().take(usize::from(count)).filter(|caps| caps.UsagePage == DESKTOP) {
                    // Which of the two is filled in goes by `IsRange`.
                    let usages = if caps.IsRange {
                        caps.Anonymous.Range.UsageMin..=caps.Anonymous.Range.UsageMax
                    } else {
                        caps.Anonymous.NotRange.Usage..=caps.Anonymous.NotRange.Usage
                    };
                    let range = Range { bits: caps.BitSize, min: caps.LogicalMin, max: caps.LogicalMax };
                    for usage in usages {
                        let value = Value { usage, collection: caps.LinkCollection, range };
                        match usage {
                            0x30..=0x37 => shape.axes.push(value),
                            HAT => shape.hat = shape.hat.or(Some(value)),
                            _ => {}
                        }
                    }
                }
                shape.axes.sort_by_key(|axis| axis.usage);
                Some(shape)
            }
        }

        /// Takes a report into `values`. What isn't in it, for a pad with
        /// more than one kind, stays as it was.
        fn read(&self, report: &mut [u8], values: &mut Values) {
            let raw = |value: &Value, report: &[u8]| {
                let mut raw = 0u32;
                let status = unsafe {
                    HidP_GetUsageValue(
                        HidP_Input,
                        DESKTOP,
                        Some(value.collection),
                        value.usage,
                        &mut raw,
                        self.preparsed,
                        report,
                    )
                };
                (status == HIDP_STATUS_SUCCESS).then_some(raw)
            };
            for (axis, at) in self.axes.iter().zip(&mut values.axes) {
                if let Some(raw) = raw(axis, &*report) {
                    *at = axis.range.part(raw);
                }
            }
            if let Some(hat) = &self.hat {
                if let Some(raw) = raw(hat, &*report) {
                    values.hat = hat.range.way(raw);
                }
            }
            // The list is as long as the pad can ever need.
            let mut count = unsafe { HidP_MaxUsageListLength(HidP_Input, Some(BUTTONS), self.preparsed) };
            let mut held = vec![0u16; count as usize];
            let status = unsafe {
                HidP_GetUsages(HidP_Input, BUTTONS, None, held.as_mut_ptr(), &mut count, self.preparsed, report)
            };
            if status == HIDP_STATUS_SUCCESS {
                held.truncate(count as usize);
                values.buttons = held;
            }
        }
    }

    impl Drop for Shape {
        fn drop(&mut self) {
            let _ = unsafe { HidD_FreePreparsedData(self.preparsed) };
        }
    }
}

#[cfg(not(windows))]
mod imp {
    pub fn values(_ids: (u16, u16), _nth: usize) -> Option<Option<super::Values>> {
        None
    }

    pub fn watch() {}
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Logitech's Dual Action by its line in gilrs' list
    /// (`030000006d04000016c2000000000000`), as gilrs numbers its codes.
    fn dual_action() -> Layout {
        let buttons = [
            ("South", 1),
            ("East", 2),
            ("West", 0),
            ("North", 3),
            ("LB", 4),
            ("RB", 5),
            ("LT", 6),
            ("RT", 7),
            ("Back", 8),
            ("Start", 9),
            ("LS", 10),
            ("RS", 11),
            // The hat's, which gilrs numbers from the far end.
            ("Up", u32::MAX - 3),
        ];
        Layout::new(buttons, [0, 1, 2, 3].map(|axis| Some(1 << 16 | axis)))
    }

    const BYTE: Range = Range { bits: 8, min: 0, max: 255 };

    #[test]
    fn a_dual_actions_buttons_sticks_and_hat_are_in_their_places() {
        let layout = dual_action();
        let at_rest = Values { axes: [128, 127, 128, 127].map(|raw| BYTE.part(raw)).to_vec(), ..Values::default() };
        let (held, pushed) = decode(&layout, &at_rest);
        assert!(held.is_empty(), "{held:?}");
        assert!(pushed.sticks.iter().all(|at| at.abs() < 0.01) && pushed.triggers == [0.0; 2], "{pushed:?}");
        let played = Values {
            buttons: vec![2, 8, 10],
            axes: [255, 0, 128, 255].map(|raw| BYTE.part(raw)).to_vec(),
            hat: Some(1),
        };
        let (held, pushed) = decode(&layout, &played);
        assert_eq!(held, ["South", "RT", "Start", "Up", "Right", "LS X+", "LS Y+", "RS Y-"]);
        assert_eq!((pushed.sticks[0], pushed.sticks[1], pushed.sticks[3]), (1.0, 1.0, -1.0));
        assert_eq!(pushed.triggers, [0.0, 1.0]);
    }

    #[test]
    fn a_trigger_on_an_axis_rests_at_its_end() {
        let layout = Layout::new([("LT", 1 << 16 | 2), ("RT", 1 << 16 | 9)], [None; 4]);
        let at = |raw| decode(&layout, &Values { axes: vec![0.0, 0.0, BYTE.part(raw)], ..Values::default() });
        assert_eq!(at(0), (vec![], Pushed::default()), "the other's axis isn't in the reports");
        let (held, pushed) = at(255);
        assert_eq!((held, pushed.triggers), (vec!["LT"], [1.0, 0.0]));
        assert!(at(40).0.is_empty(), "barely pulled");
    }

    /// By Logitech Precision's line (`030000006d0400001ac2000000000000`):
    /// `dpdown:+a1,dpleft:-a0,dpright:+a0,dpup:-a1`, of which gilrs keeps the
    /// last of each axis.
    #[test]
    fn a_d_pad_on_two_axes_goes_both_ways_and_rests_in_the_middle() {
        let kept = Layout::new([("South", 1), ("Right", 1 << 16), ("Up", 1 << 16 | 1)], [None; 4]);
        let other = Layout::new([("South", 1), ("Left", 1 << 16), ("Down", 1 << 16 | 1)], [None; 4]);
        for layout in [kept, other] {
            let held = |x, y| {
                let axes = [x, y].map(|raw| BYTE.part(raw)).to_vec();
                decode(&layout, &Values { axes, ..Values::default() }).0
            };
            assert!(held(128, 127).is_empty());
            assert_eq!(held(0, 127), ["Left"]);
            assert_eq!(held(255, 127), ["Right"]);
            assert_eq!(held(128, 0), ["Up"]);
            assert_eq!(held(128, 255), ["Down"]);
            assert_eq!(held(0, 255), ["Left", "Down"]);
        }
    }

    #[test]
    fn a_value_is_read_with_and_without_a_sign() {
        assert_eq!((BYTE.part(0), BYTE.part(255)), (-1.0, 1.0));
        let signed = Range { bits: 8, min: -127, max: 127 };
        assert_eq!((signed.part(0x81), signed.part(0), signed.part(0x7F)), (-1.0, 0.0, 1.0));
        let meant_without = Range { bits: 16, min: 0, max: -1 };
        assert_eq!((meant_without.part(0), meant_without.part(0xFFFF)), (-1.0, 1.0));
        assert_eq!(Range { bits: 32, min: 0, max: 100 }.part(50), 0.0);
    }

    #[test]
    fn a_hat_let_go_points_nowhere() {
        let from_zero = Range { bits: 4, min: 0, max: 7 };
        assert_eq!([0, 2, 7, 8, 15].map(|raw| from_zero.way(raw)), [Some(0), Some(2), Some(7), None, None]);
        let from_one = Range { bits: 4, min: 1, max: 8 };
        assert_eq!([0, 1, 8].map(|raw| from_one.way(raw)), [None, Some(0), Some(7)]);
        let four = Range { bits: 4, min: 0, max: 3 };
        assert_eq!([0, 1, 3, 4].map(|raw| four.way(raw)), [Some(0), Some(2), Some(6), None]);
    }

    #[test]
    fn a_pad_nobody_plugged_in_is_not_read() {
        assert!(!reads("Logitech Dual Action 7"));
        assert_eq!(state("Logitech Dual Action 7"), None);
    }

    #[test]
    fn a_pad_with_half_an_axis_for_a_trigger_is_not_learnt() {
        let octa = "Hori Fighting Commander Octa 0";
        learn(octa, (0x0F0D, 0x0164), 0, || panic!("its layout can't be trusted"));
        assert!(!KNOWN.lock().unwrap().contains_key(octa));
    }

    #[test]
    fn the_added_lines_with_half_an_axis_are_in_the_list() {
        for line in include_str!("more_mappings.txt").lines().filter(|line| !line.starts_with('#')) {
            let halved = line.split(',').skip(2).filter_map(|pair| pair.split_once(':')).any(|(place, from)| {
                let turned = from.starts_with('a') && from.ends_with('~');
                !place.starts_with("dp") && (from.starts_with("+a") || from.starts_with("-a") || turned)
            });
            if halved {
                // The ids are bytes 4, 5, 8 and 9 of the first field, each
                // pair with the low one first.
                let id = |at: usize| u16::from_str_radix(&line[at..at + 4], 16).unwrap().swap_bytes();
                assert!(HALVED.contains(&(id(8), id(16))), "{line}");
            }
        }
    }
}
