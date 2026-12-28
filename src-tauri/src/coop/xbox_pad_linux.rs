//! The Linux half of xbox_pad.rs: the friend's controller in a PS3 game, a
//! uinput gamepad with the buttons and ranges of the kernel's xpad driver.
//! The kernel takes the device away when Omoio ends, however it does, so no
//! pad is left behind. It says it is Omoio's in its `phys`, which is how it is
//! told from the host's own pads (`is_ours`). It goes on through sleep.
//!
//! Every program on this PC hears this pad, so it is at rest unless the game's
//! window is in front.

use super::capture::go_first;
use super::{Running, Seating};
use crate::core::coop::xbox_report::report;
use crate::core::pad_layout::Pad;
use crate::core::pad_state::PadState;
use crate::dsu::{self, Feed, Source};
use crate::omoio_log;
use evdev::{AbsoluteAxisCode as Axis, BusType, EventType, InputEvent, KeyCode};
use std::fs::File;
use std::io::Write;
use std::os::fd::AsRawFd;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tauri::AppHandle;

const NOT_IN: &str =
    "Your friend's controller couldn't be made. Set it up again under Play with a friend, then start the game again.";

/// A name of our own so RPCS3's SDL handler can't bind the friend to a
/// physical Xbox pad. SDL maps the gamepad by its evdev capabilities.
const NAME: &str = "Omoio Friend Controller";
/// Where the pad says it is plugged in, which no real pad says.
const PHYS: &std::ffi::CStr = c"omoio/friend-pad";

/// How often the pad's state is sent, as the pad server does (dsu.rs).
const EVERY: Duration = Duration::from_millis(4);

/// Each button by its bit in an Xbox pad's report and the kernel's key for it,
/// as `xpad` has them: the button printed X is `BTN_X`, which is also
/// `BTN_NORTH`.
const BUTTONS: [(u16, KeyCode); 10] = [
    (0x1000, KeyCode::BTN_SOUTH),
    (0x2000, KeyCode::BTN_EAST),
    (0x4000, KeyCode::BTN_NORTH),
    (0x8000, KeyCode::BTN_WEST),
    (0x0100, KeyCode::BTN_TL),
    (0x0200, KeyCode::BTN_TR),
    (0x0020, KeyCode::BTN_SELECT),
    (0x0010, KeyCode::BTN_START),
    (0x0040, KeyCode::BTN_THUMBL),
    (0x0080, KeyCode::BTN_THUMBR),
];

/// The kernel's sticks: -32768 to 32767, with down and right positive.
const STICK: (i32, i32, i32, i32) = (-32_768, 32_767, 16, 128);
const TRIGGER: (i32, i32, i32, i32) = (0, 255, 0, 0);
const HAT: (i32, i32, i32, i32) = (-1, 1, 0, 0);

/// Each axis with its least, most, fuzz and flat.
const AXES: [(Axis, (i32, i32, i32, i32)); 8] = [
    (Axis::ABS_X, STICK),
    (Axis::ABS_Y, STICK),
    (Axis::ABS_Z, TRIGGER),
    (Axis::ABS_RX, STICK),
    (Axis::ABS_RY, STICK),
    (Axis::ABS_RZ, TRIGGER),
    (Axis::ABS_HAT0X, HAT),
    (Axis::ABS_HAT0Y, HAT),
];

fn keys() -> Vec<KeyCode> {
    let mut keys: Vec<KeyCode> = BUTTONS.iter().map(|(_, key)| *key).collect();
    // The guide button is there and never pressed, as on Windows.
    keys.push(KeyCode::BTN_MODE);
    keys
}

/// Every button and axis as `state` has it. The kernel passes on only what
/// has changed.
fn events(state: &PadState) -> Vec<InputEvent> {
    let [b0, b1, left, right, lx0, lx1, ly0, ly1, rx0, rx1, ry0, ry1] = report(state);
    let buttons = u16::from_le_bytes([b0, b1]);
    let stick = |low, high| i32::from(i16::from_le_bytes([low, high]));
    // XInput counts up as positive, the kernel down.
    let down = |low, high| (-stick(low, high)).min(32_767);
    let pressed = |bit: u16| i32::from(buttons & bit != 0);
    let axes = [
        stick(lx0, lx1),
        down(ly0, ly1),
        i32::from(left),
        stick(rx0, rx1),
        down(ry0, ry1),
        i32::from(right),
        pressed(0x0008) - pressed(0x0004),
        pressed(0x0002) - pressed(0x0001),
    ];
    let keys = BUTTONS.iter().map(|&(bit, key)| InputEvent::new(EventType::KEY.0, key.0, pressed(bit)));
    let axes = AXES.iter().zip(axes).map(|(&(axis, _), value)| InputEvent::new(EventType::ABSOLUTE.0, axis.0, value));
    keys.chain(axes).collect()
}

/// Direct `/dev/uinput` device. We issue the ioctls ourselves because
/// `evdev` 0.13 defines `UI_SET_PHYS` with `sizeof(c_char)` instead of
/// `sizeof(*const c_char)`, causing `EINVAL` on 64-bit kernels.
struct VirtualDevice(File);

const fn ioc(dir: u32, ty: u8, nr: u8, size: usize) -> libc::Ioctl {
    (((dir as u64) << 30) | ((size as u64) << 16) | ((ty as u64) << 8) | (nr as u64)) as libc::Ioctl
}

const UI_DEV_CREATE: libc::Ioctl = ioc(0, b'U', 1, 0);
const UI_DEV_DESTROY: libc::Ioctl = ioc(0, b'U', 2, 0);
const UI_DEV_SETUP: libc::Ioctl = ioc(1, b'U', 3, size_of::<UinputSetup>());
const UI_ABS_SETUP: libc::Ioctl = ioc(1, b'U', 4, size_of::<UinputAbsSetupRaw>());
const UI_SET_EVBIT: libc::Ioctl = ioc(1, b'U', 100, size_of::<libc::c_int>());
const UI_SET_KEYBIT: libc::Ioctl = ioc(1, b'U', 101, size_of::<libc::c_int>());
const UI_SET_ABSBIT: libc::Ioctl = ioc(1, b'U', 103, size_of::<libc::c_int>());
const UI_SET_PHYS: libc::Ioctl = ioc(1, b'U', 108, size_of::<*const libc::c_char>());

#[repr(C)]
struct InputIdRaw {
    bustype: u16,
    vendor: u16,
    product: u16,
    version: u16,
}

#[repr(C)]
struct UinputSetup {
    id: InputIdRaw,
    name: [libc::c_char; 80],
    ff_effects_max: u32,
}

#[repr(C)]
struct InputAbsInfoRaw {
    value: i32,
    minimum: i32,
    maximum: i32,
    fuzz: i32,
    flat: i32,
    resolution: i32,
}

#[repr(C)]
struct UinputAbsSetupRaw {
    code: u16,
    absinfo: InputAbsInfoRaw,
}

fn check_ioctl(ret: libc::c_int) -> std::io::Result<()> {
    if ret < 0 {
        Err(std::io::Error::last_os_error())
    } else {
        Ok(())
    }
}

impl VirtualDevice {
    fn emit(&mut self, events: &[InputEvent]) -> std::io::Result<()> {
        let mut raw = Vec::with_capacity((events.len() + 1) * size_of::<libc::input_event>());
        for event in events {
            let ev = libc::input_event {
                time: libc::timeval { tv_sec: 0, tv_usec: 0 },
                type_: event.event_type().0,
                code: event.code(),
                value: event.value(),
            };
            // SAFETY: `libc::input_event` is plain data with no padding holes
            // containing uninitialized bytes (all fields explicitly initialized).
            let bytes = unsafe {
                std::slice::from_raw_parts(std::ptr::from_ref(&ev).cast::<u8>(), size_of::<libc::input_event>())
            };
            raw.extend_from_slice(bytes);
        }
        let syn = libc::input_event {
            time: libc::timeval { tv_sec: 0, tv_usec: 0 },
            type_: EventType::SYNCHRONIZATION.0,
            code: 0,
            value: 0,
        };
        let bytes = unsafe {
            std::slice::from_raw_parts(std::ptr::from_ref(&syn).cast::<u8>(), size_of::<libc::input_event>())
        };
        raw.extend_from_slice(bytes);
        self.0.write_all(&raw)
    }

    #[cfg(test)]
    fn dev_node(&self) -> std::io::Result<std::path::PathBuf> {
        let mut buf = [0u8; 256];
        let req = ioc(2, b'U', 44, buf.len());
        // SAFETY: `buf` is writable for `buf.len()` bytes.
        let len = unsafe { libc::ioctl(self.0.as_raw_fd(), req, buf.as_mut_ptr()) };
        if len < 0 {
            return Err(std::io::Error::last_os_error());
        }
        let name = buf.split(|&byte| byte == 0).next().unwrap_or_default();
        let sysname = std::str::from_utf8(name).map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
        let dir = std::path::Path::new("/sys/devices/virtual/input").join(sysname);
        for _ in 0..50 {
            if let Ok(entries) = std::fs::read_dir(&dir) {
                for entry in entries.flatten() {
                    let name = entry.file_name();
                    if name.to_string_lossy().starts_with("event") {
                        return Ok(std::path::Path::new("/dev/input").join(name));
                    }
                }
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        Err(std::io::Error::new(std::io::ErrorKind::NotFound, "event node not found"))
    }
}

impl Drop for VirtualDevice {
    fn drop(&mut self) {
        // SAFETY: destroying the uinput device owned by this file descriptor.
        unsafe {
            libc::ioctl(self.0.as_raw_fd(), UI_DEV_DESTROY);
        }
    }
}

/// Makes the device.
fn make() -> std::io::Result<VirtualDevice> {
    let file = std::fs::OpenOptions::new().read(true).write(true).open("/dev/uinput")?;
    let fd = file.as_raw_fd();
    // SAFETY: all ioctl request numbers and pointer/integer arguments match
    // `<linux/uinput.h>` and outlive each call.
    unsafe {
        check_ioctl(libc::ioctl(fd, UI_SET_PHYS, PHYS.as_ptr()))?;
        check_ioctl(libc::ioctl(fd, UI_SET_EVBIT, libc::c_int::from(EventType::KEY.0)))?;
        for key in keys() {
            check_ioctl(libc::ioctl(fd, UI_SET_KEYBIT, libc::c_int::from(key.0)))?;
        }
        check_ioctl(libc::ioctl(fd, UI_SET_EVBIT, libc::c_int::from(EventType::ABSOLUTE.0)))?;
        for (axis, (least, most, fuzz, flat)) in AXES {
            check_ioctl(libc::ioctl(fd, UI_SET_ABSBIT, libc::c_int::from(axis.0)))?;
            let abs = UinputAbsSetupRaw {
                code: axis.0,
                absinfo: InputAbsInfoRaw { value: 0, minimum: least, maximum: most, fuzz, flat, resolution: 0 },
            };
            check_ioctl(libc::ioctl(fd, UI_ABS_SETUP, std::ptr::from_ref(&abs)))?;
        }
        let mut setup = UinputSetup {
            id: InputIdRaw { bustype: BusType::BUS_VIRTUAL.0, vendor: 0, product: 0, version: 0 },
            name: [0; 80],
            ff_effects_max: 0,
        };
        for (dst, &src) in setup.name.iter_mut().zip(NAME.as_bytes()) {
            *dst = src as libc::c_char;
        }
        check_ioctl(libc::ioctl(fd, UI_DEV_SETUP, std::ptr::from_ref(&setup)))?;
        check_ioctl(libc::ioctl(fd, UI_DEV_CREATE))?;
    }
    Ok(VirtualDevice(file))
}

/// Whether the input device at `node`, "/dev/input/event7" or "js0", is the
/// pad Omoio made for a friend. pads.rs leaves it out of the host's own.
pub fn is_ours(node: &std::path::Path) -> bool {
    node.file_name().is_some_and(|name| is_ours_in_sysfs(&std::path::Path::new("/sys/class/input").join(name)))
}

/// Whether an entry under /sys/class/input belongs to the friend's pad.
pub fn is_ours_in_sysfs(input: &std::path::Path) -> bool {
    std::fs::read_to_string(input.join("device/phys"))
        .is_ok_and(|phys| phys.trim().as_bytes() == PHYS.to_bytes())
}

/// The pad RPCS3 hears the friend on: SDL numbers each name from one.
fn as_rpcs3_names_it() -> Pad {
    Pad {
        device: format!("{NAME} 1"),
        name: "Your friend's controller".to_string(),
        handler: "SDL".to_string(),
        family: "xbox".to_string(),
    }
}

/// The pad a game's empty place 2 waits for (controllers.rs,
/// `keeping_a_place`), plugged in or not.
pub fn waiting() -> Pad {
    as_rpcs3_names_it()
}

/// The friend's pad while one is in.
static IN: Mutex<Option<Pad>> = Mutex::new(None);

/// What an emulator hears the friend on, `None` with no pad in
/// (controllers.rs, `friends_pad`).
pub fn friend() -> Option<Pad> {
    super::hold(&IN).clone()
}

/// The friend's pad for one PS3 game, or the one two players pass between
/// them. In until this is dropped, which takes it out and waits for it.
pub struct XboxPad {
    out: Arc<Mutex<Option<Out>>>,
    #[allow(dead_code, reason = "plays until it is dropped")]
    playing: Running,
}

/// Why the pad isn't in a game it was plugged in for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[allow(dead_code)]
pub enum Out {
    /// Windows alone: the PC slept and the pad waits for its slot.
    NotBack,
    /// The kernel takes nothing for it any more.
    Gone,
}

impl XboxPad {
    /// Plugs the pad in for the game about to start, with `seating` the friend
    /// in it. Before `controllers::before_launch`, which then gives RPCS3 the
    /// friend on this pad. An error is for the host to read, and no pad is in
    /// then.
    pub fn for_game(app: &AppHandle, title_id: &str, seating: &Seating) -> Result<XboxPad, String> {
        let players = crate::controllers::about_to_play(app, title_id);
        // RPCS3 reads the host's own pads and keyboard itself, so there is
        // one seat, the friend's or the one that is passed.
        let seat = dsu::seats(&players, Some(seating), None).pop();
        let (_, source) = seat.ok_or_else(|| failed("has no seat", "nobody plays on it"))?;
        XboxPad::plug_in(source)
    }

    /// Plugs the pad in for the game that runs as `pid`, where its player 2
    /// waits for it. The pad is at rest until it knows which game it is for
    /// (`dsu::in_game`), which a game that starts says itself.
    pub fn for_running(seating: &Seating, _slot: usize, pid: u32) -> Result<XboxPad, String> {
        let seat = dsu::seats(&[], Some(seating), None).pop();
        let (_, source) = seat.ok_or_else(|| failed("has no seat", "nobody plays on it"))?;
        let pad = XboxPad::plug_in(source)?;
        dsu::follow(pid);
        Ok(pad)
    }

    /// Whether a pad plugged in now is the one the running game waits for: it
    /// is, while none is in, since the game asks for it by name.
    pub fn would_land_in(_slot: usize) -> bool {
        super::hold(&IN).is_none()
    }

    fn plug_in(source: Source) -> Result<XboxPad, String> {
        let mut current = super::hold(&IN);
        if current.is_some() {
            return Err(failed("couldn't be plugged in", "the last one is still in"));
        }
        let pad = make().map_err(|why| failed("couldn't be made", why))?;
        let feed = Feed::start(source).map_err(|why| failed("can't be played", why))?;
        *current = Some(as_rpcs3_names_it());
        let out = Arc::new(Mutex::new(None));
        let says = out.clone();
        let playing = Running::start(move |stop| {
            play(pad, feed, stop, || *super::hold(&says) = Some(Out::Gone));
            *super::hold(&IN) = None;
        });
        omoio_log::line("The friend's controller is in");
        Ok(XboxPad { out, playing })
    }

    /// Why the pad isn't in the game now, `None` while it is.
    pub fn out(&self) -> Option<Out> {
        *super::hold(&self.out)
    }
}

/// Plays `feed` on `pad` until `stop`, or until the pad takes nothing more.
fn play(mut pad: VirtualDevice, mut feed: Feed, stop: &AtomicBool, gone: impl Fn()) {
    go_first();
    let mut last = Instant::now();
    while !stop.load(Ordering::Relaxed) {
        let now = Instant::now();
        let state = feed.step(now, now.saturating_duration_since(last).as_secs_f32());
        last = now;
        let state = if dsu::in_game() { state } else { PadState::rest() };
        if let Err(why) = pad.emit(&events(&state)) {
            omoio_log::line(&format!("The friend's controller has gone: {why}"));
            gone();
            return;
        }
        std::thread::sleep(EVERY);
    }
    let _ = pad.emit(&events(&PadState::rest()));
}

/// Keeps why in the log and gives what the host is told.
fn failed(what: &str, why: impl std::fmt::Display) -> String {
    omoio_log::line(&format!("The friend's controller {what}: {why}"));
    NOT_IN.to_string()
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]
mod tests {
    use super::*;

    fn value(state: &PadState, kind: EventType, code: u16) -> i32 {
        events(state).iter().find(|event| event.event_type() == kind && event.code() == code).unwrap().value()
    }

    #[test]
    fn a_pad_at_rest_presses_nothing() {
        assert!(events(&PadState::rest()).iter().all(|event| event.value() == 0));
        assert_eq!(events(&PadState::rest()).len(), 18);
    }

    #[test]
    fn every_button_lands_on_the_key_the_kernels_xbox_driver_uses() {
        use crate::keyboard_pad::{output, Output};
        let places = [
            ("South", KeyCode::BTN_SOUTH), ("East", KeyCode::BTN_EAST), ("West", KeyCode::BTN_NORTH),
            ("North", KeyCode::BTN_WEST), ("LB", KeyCode::BTN_TL), ("RB", KeyCode::BTN_TR),
            ("Back", KeyCode::BTN_SELECT), ("Start", KeyCode::BTN_START), ("LS", KeyCode::BTN_THUMBL),
            ("RS", KeyCode::BTN_THUMBR),
        ];
        for (place, key) in places {
            let Some(Output::Button(bit)) = output(place) else { panic!("{place} is no button") };
            let state = PadState { buttons: 1 << bit, ..PadState::rest() };
            let down: Vec<u16> =
                events(&state).iter().filter(|event| event.value() != 0).map(InputEvent::code).collect();
            assert_eq!(down, [key.0], "{place}");
        }
        for (place, axis, to) in [("Up", Axis::ABS_HAT0Y, -1), ("Down", Axis::ABS_HAT0Y, 1), ("Left", Axis::ABS_HAT0X, -1), ("Right", Axis::ABS_HAT0X, 1)] {
            let Some(Output::Button(bit)) = output(place) else { panic!("{place} is no button") };
            let state = PadState { buttons: 1 << bit, ..PadState::rest() };
            assert_eq!(value(&state, EventType::ABSOLUTE, axis.0), to, "{place}");
        }
    }

    #[test]
    fn sticks_and_triggers_reach_both_ends_with_down_positive() {
        let at = |sticks, triggers| PadState { sticks, triggers, ..PadState::rest() };
        let axis = |state: &PadState, axis: Axis| value(state, EventType::ABSOLUTE, axis.0);
        // A `PadState` counts up as more than 128.
        let up_right = at([255, 255, 0, 0], [255, 90]);
        assert_eq!(axis(&up_right, Axis::ABS_X), 32_767);
        assert_eq!(axis(&up_right, Axis::ABS_Y), -32_767);
        assert_eq!(axis(&up_right, Axis::ABS_RX), -32_768);
        assert_eq!(axis(&up_right, Axis::ABS_RY), 32_767);
        assert_eq!((axis(&up_right, Axis::ABS_Z), axis(&up_right, Axis::ABS_RZ)), (255, 90));
    }

    #[test]
    fn rpcs3_is_told_the_friends_own_sdl_name() {
        assert_eq!(as_rpcs3_names_it().device, "Omoio Friend Controller 1");
        assert_eq!(as_rpcs3_names_it().handler, "SDL");
        assert!(friend().is_none());
        assert!(!is_ours(std::path::Path::new("/dev/input/event-that-is-not-there")));
    }

    /// The whole of it through the kernel: what is sent comes out of the
    /// device as an Xbox pad's, and it is told apart.
    #[test]
    #[ignore = "needs /dev/uinput and the right to read its events"]
    fn the_kernel_makes_an_xbox_pad_that_is_told_apart() {
        let mut pad = make().unwrap();
        let node = pad.dev_node().unwrap();
        std::thread::sleep(Duration::from_millis(500));
        assert!(is_ours(&node));
        let mut seen = evdev::Device::open(&node).unwrap();
        assert_eq!(seen.name(), Some(NAME));
        assert_eq!(seen.input_id().bus_type(), BusType::BUS_VIRTUAL);
        seen.set_nonblocking(true).unwrap();
        pad.emit(&events(&PadState { triggers: [200, 0], ..PadState::rest() })).unwrap();
        std::thread::sleep(Duration::from_millis(100));
        let came: Vec<_> = seen.fetch_events().unwrap().map(|event| (event.code(), event.value())).collect();
        assert!(came.contains(&(Axis::ABS_Z.0, 200)), "{came:?}");
    }
}
