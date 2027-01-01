//! Controllers as Linux itself has them (/dev/input/event*), which gilrs reads
//! and tells too little of: which of them each of its pads is, what the
//! emulators call it, and how a game is kept from hearing it.
//!
//! Every emulator hears pads through SDL. Left to itself SDL reads some of them
//! past Linux, over HID, if the player's system lets it, and then names them
//! otherwise (SDL_hidapijoystick.c). So the emulators are started with that
//! off (`tell`), and every pad is the one in /dev/input to Omoio and to them.
//! Rumble and motion work that way too. They are also given each pad's name and
//! buttons as Omoio has them, so that all of them agree on both.
//!
//! Read in SDL's source for the two versions the emulators have, 2.30.3 and
//! 3.4.20 (src/joystick/linux/SDL_sysjoystick.c), 1 January 2027.

use std::collections::BTreeSet;
use std::io;
use std::os::fd::{AsRawFd, RawFd};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

/// Codes of linux/input-event-codes.h.
const EV_KEY: u32 = 0x01;
const EV_ABS: u32 = 0x03;
const BTN_MISC: u16 = 0x100;
const BTN_MOUSE: u16 = 0x110;
const BTN_JOYSTICK: u16 = 0x120;
const BTN_GAMEPAD: u16 = 0x130;
const ABS_Z: u16 = 0x02;
const ABS_RX: u16 = 0x03;
const ABS_RY: u16 = 0x04;
const ABS_RZ: u16 = 0x05;
const ABS_GAS: u16 = 0x09;
const ABS_BRAKE: u16 = 0x0A;
const ABS_HAT0X: u16 = 0x10;
const ABS_HAT2X: u16 = 0x14;
const ABS_HAT2Y: u16 = 0x15;
const ABS_HAT3Y: u16 = 0x17;
const ABS_MAX: u16 = 0x3F;

const SONY: u16 = 0x054C;
const NINTENDO: u16 = 0x057E;
const MICROSOFT: u16 = 0x045E;
/// The pad Steam makes of a real one (`USB_PRODUCT_STEAM_VIRTUAL_GAMEPAD`, SDL's
/// usb_ids.h).
const STEAMS: (u16, u16) = (0x28DE, 0x11FF);

/// `input_absinfo` of linux/input.h.
#[repr(C)]
#[derive(Debug, Clone, Copy, Default, PartialEq)]
struct Range {
    value: i32,
    min: i32,
    max: i32,
    fuzz: i32,
    flat: i32,
    resolution: i32,
}

/// A device in /dev/input.
#[derive(Debug, Clone, PartialEq)]
struct Device {
    /// The 3 of /dev/input/event3.
    number: u32,
    /// Where the kernel has it, which is the order gilrs finds pads in.
    place: PathBuf,
    name: String,
    bus: u16,
    vendor: u16,
    product: u16,
    version: u16,
    keys: Vec<u16>,
    axes: Vec<(u16, Range)>,
}

/// `_IOC` of asm-generic/ioctl.h, for the letter E: 1 writes and 2 reads.
fn request(way: u32, number: u32, size: usize) -> libc::c_ulong {
    libc::c_ulong::from(way << 30 | (size as u32) << 16 | u32::from(b'E') << 8 | number)
}

/// What the device answers to `EVIOCG...` number `number`, if it does.
fn ask<T: Copy, const N: usize>(device: RawFd, number: u32, empty: T) -> Option<[T; N]> {
    let mut answer = [empty; N];
    // SAFETY: the kernel writes at most the size in the request, which is `answer`'s.
    let done = unsafe { libc::ioctl(device, request(2, number, size_of_val(&answer)) as _, answer.as_mut_ptr()) };
    (done >= 0).then_some(answer)
}

fn set_bits(bytes: &[u8]) -> Vec<u16> {
    (0..bytes.len() as u16 * 8).filter(|bit| bytes[usize::from(bit / 8)] >> (bit % 8) & 1 != 0).collect()
}

impl Device {
    fn read(number: u32) -> Option<Self> {
        use std::os::unix::fs::OpenOptionsExt;
        let path = format!("/dev/input/event{number}");
        let file = std::fs::OpenOptions::new().read(true).custom_flags(libc::O_NONBLOCK).open(path).ok()?;
        let fd = file.as_raw_fd();
        let [bus, vendor, product, version] = ask(fd, 0x02, 0u16)?;
        let name: [u8; 128] = ask(fd, 0x06, 0)?;
        let end = name.iter().position(|&letter| letter == 0).unwrap_or(name.len());
        let axes: [u8; 8] = ask(fd, 0x20 + EV_ABS, 0)?;
        let range = |axis: u16| ask(fd, 0x40 + u32::from(axis), Range::default()).map(|[range]| (axis, range));
        Some(Self {
            number,
            place: std::fs::canonicalize(format!("/sys/class/input/event{number}")).unwrap_or_default(),
            name: String::from_utf8_lossy(&name[..end]).into_owned(),
            bus,
            vendor,
            product,
            version,
            keys: set_bits(&ask::<u8, 96>(fd, 0x20 + EV_KEY, 0)?),
            axes: set_bits(&axes).into_iter().filter_map(range).collect(),
        })
    }

    fn all() -> Vec<Self> {
        let files = std::fs::read_dir("/dev/input").into_iter().flatten().flatten();
        let number = |file: std::fs::DirEntry| number_of(Path::new(&file.file_name()));
        files.filter_map(number).filter_map(Self::read).filter(|device| !device.keys.is_empty() && device.axes.len() > 1).collect()
    }

    /// SDL's id for it (`SDL_CreateJoystickGUID`): the bus, a checksum of its
    /// name, and its own ids. One without a maker has its name in their place.
    fn guid(&self) -> [u8; 16] {
        // Microsoft's first software for the Elite 2 over Bluetooth, which SDL
        // tells by a button (`FixupDeviceInfoForMapping`).
        let old_elite = (self.vendor, self.product, self.version) == (MICROSOFT, 0x0B05, 0x0903) && self.keys.contains(&0x2C0);
        let version = if old_elite { 0x0902 } else { self.version };
        let checksum = crate::backends::cemu::sdl::crc16(self.name.as_bytes());
        let mut guid = [0; 16];
        guid[..2].copy_from_slice(&self.bus.to_le_bytes());
        guid[2..4].copy_from_slice(&checksum.to_le_bytes());
        if self.vendor == 0 {
            let name = &self.name.as_bytes()[..self.name.len().min(11)];
            guid[4..4 + name.len()].copy_from_slice(name);
            return guid;
        }
        for (at, part) in [(4, self.vendor), (8, self.product), (12, version)] {
            guid[at..at + 2].copy_from_slice(&part.to_le_bytes());
        }
        guid
    }

    /// gilrs' id for it, which has no checksum (`create_uuid`, gilrs-core 0.6.8).
    fn uuid(&self) -> [u8; 16] {
        let mut uuid = [0; 16];
        for (at, part) in [(0, self.bus), (4, self.vendor), (8, self.product), (12, self.version)] {
            uuid[at..at + 2].copy_from_slice(&part.to_le_bytes());
        }
        uuid
    }

    fn is_steams(&self) -> bool {
        (self.vendor, self.product) == STEAMS
    }

    fn range(&self, axis: u16) -> Option<&Range> {
        self.axes.iter().find(|(code, _)| *code == axis).map(|(_, range)| range)
    }

    /// Whether SDL takes the axes `first` and the one after for a d-pad
    /// (`GuessIfAxesAreDigitalHat`).
    fn is_hat(&self, first: u16) -> bool {
        let pair: Vec<&Range> = [first, first + 1].into_iter().filter_map(|axis| self.range(axis)).collect();
        !pair.is_empty()
            && (pair.iter().all(|range| (range.min, range.max) == (-1, 1))
                || pair.iter().all(|range| (range.fuzz, range.flat, range.resolution) == (0, 0, 0)))
    }

    /// The axes as SDL numbers them, which leaves the d-pads out.
    fn sdl_axis(&self, axis: u16) -> Option<usize> {
        let in_a_hat = |code: u16| (ABS_HAT0X..=ABS_HAT3Y).contains(&code) && self.is_hat(code & !1);
        self.axes.iter().filter(|(code, _)| !in_a_hat(*code)).position(|(code, _)| *code == axis)
    }

    /// The buttons as SDL numbers them, a joystick's before a keyboard's.
    fn sdl_button(&self, key: u16) -> Option<usize> {
        let (late, early): (Vec<u16>, Vec<u16>) = self.keys.iter().partition(|&&key| key < BTN_JOYSTICK);
        early.into_iter().chain(late).position(|one| one == key)
    }

    /// A line for SDL with this pad's `name` and where its `places` are, by
    /// gilrs' code for each. SDL's own list would do for the buttons of most, but
    /// not for a name Omoio can know before the emulator says it.
    fn sdl_line(&self, name: &str, places: &[(&'static str, u32)]) -> String {
        let id: String = self.guid().iter().map(|byte| format!("{byte:02x}")).collect();
        let mut line = format!("{id},{},", name.replace(',', " "));
        for (place, field) in SDL_FIELDS {
            let code = places.iter().find(|(one, _)| *one == place).map(|(_, code)| (code >> 16, *code as u16));
            // A d-pad of axes that SDL doesn't take for one is half an axis
            // each way, up and left the lower half.
            let half = match place {
                "Up" | "Left" => "-",
                "Down" | "Right" => "+",
                _ => "",
            };
            let number = match code {
                Some((EV_KEY, key)) => self.sdl_button(key).map(|at| format!("b{at}")),
                Some((EV_ABS, axis)) => self.sdl_axis(axis).map(|at| format!("{half}a{at}")),
                _ => None,
            };
            if let Some(number) = number {
                line.push_str(&format!("{field}:{number},"));
            }
        }
        // gilrs has such a d-pad as axes, where SDL has a hat of its own.
        if !line.contains(",dpup:") && self.is_hat(ABS_HAT0X) {
            line.push_str("dpup:h0.1,dpright:h0.2,dpdown:h0.4,dpleft:h0.8,");
        }
        line
    }

    /// A line for gilrs with the buttons Linux says a game controller has them
    /// at (Documentation/input/gamepad.rst), or `None` for a device that isn't
    /// one. gilrs has a list of its own, but it goes by the version of the
    /// pad's software as well, and what it guesses for one that isn't on it has
    /// an Xbox pad's X and Y the wrong way round: Linux's drivers for those
    /// call the left button X, whose code is the one for the button at the top.
    fn gilrs_line(&self) -> Option<String> {
        if !self.keys.contains(&BTN_GAMEPAD) {
            return None;
        }
        let button = |key: u16| {
            let counts = |one: &&u16| (BTN_MISC..BTN_MOUSE).contains(*one) || **one >= BTN_JOYSTICK;
            self.keys.iter().filter(counts).position(|one| *one == key).map(|at| format!("b{at}"))
        };
        let axis = |code: u16| self.axes.iter().position(|(one, _)| *one == code).map(|at| format!("a{at}"));
        let by_place = [SONY, NINTENDO].contains(&self.vendor);
        let (x, y) = if by_place { (0x134, 0x133) } else { (0x133, 0x134) };
        let right_stick = if self.range(ABS_RX).is_some() { (ABS_RX, ABS_RY) } else { (ABS_Z, ABS_RZ) };
        let pulled = [(ABS_HAT2Y, ABS_HAT2X), (ABS_BRAKE, ABS_GAS), (ABS_Z, ABS_RZ)];
        let triggers = pulled.into_iter().find(|&pair| pair != right_stick && self.range(pair.0).is_some() && self.range(pair.1).is_some());
        let (left, right) = triggers.map_or((button(0x138), button(0x139)), |(left, right)| (axis(left), axis(right)));
        let fields = [
            ("a", button(BTN_GAMEPAD)),
            ("b", button(0x131)),
            ("x", button(x)),
            ("y", button(y)),
            ("leftshoulder", button(0x136)),
            ("rightshoulder", button(0x137)),
            ("back", button(0x13A)),
            ("start", button(0x13B)),
            ("guide", button(0x13C)),
            ("leftstick", button(0x13D)),
            ("rightstick", button(0x13E)),
            ("dpup", button(0x220)),
            ("dpdown", button(0x221)),
            ("dpleft", button(0x222)),
            ("dpright", button(0x223)),
            ("lefttrigger", left),
            ("righttrigger", right),
            ("leftx", axis(0)),
            ("lefty", axis(1)),
            ("rightx", axis(right_stick.0)),
            ("righty", axis(right_stick.1)),
        ];
        let id: String = self.uuid().iter().map(|byte| format!("{byte:02x}")).collect();
        let mut line = format!("{id},{},", self.name.replace(',', " "));
        for (field, number) in fields {
            if let Some(number) = number {
                line.push_str(&format!("{field}:{number},"));
            }
        }
        if !self.keys.contains(&0x220) && self.range(ABS_HAT0X).is_some() {
            line.push_str("dpup:h0.1,dpright:h0.2,dpdown:h0.4,dpleft:h0.8,");
        }
        Some(line + "platform:Linux,")
    }
}

/// Each place of a layout, a stick's two ways as one, by SDL's word for it.
const SDL_FIELDS: [(&str, &str); 21] = [
    ("South", "a"),
    ("East", "b"),
    ("West", "x"),
    ("North", "y"),
    ("LB", "leftshoulder"),
    ("RB", "rightshoulder"),
    ("LT", "lefttrigger"),
    ("RT", "righttrigger"),
    ("LS", "leftstick"),
    ("RS", "rightstick"),
    ("Back", "back"),
    ("Start", "start"),
    ("Guide", "guide"),
    ("Up", "dpup"),
    ("Down", "dpdown"),
    ("Left", "dpleft"),
    ("Right", "dpright"),
    ("LS X", "leftx"),
    ("LS Y", "lefty"),
    ("RS X", "rightx"),
    ("RS Y", "righty"),
];

fn number_of(file: &Path) -> Option<u32> {
    file.file_name()?.to_str()?.strip_prefix("event")?.parse().ok()
}

/// A pad gilrs has, and what Omoio knows it as.
struct Pad {
    device: Device,
    /// "PS5 Controller 0", once pads.rs has named it.
    omoios: String,
    line: String,
    /// Whether only Omoio hears it now.
    kept: bool,
    /// Since when nothing but a stick a little off its middle is held on it.
    let_go: Option<Instant>,
}

static PADS: Mutex<Vec<Pad>> = Mutex::new(Vec::new());

fn pads() -> MutexGuard<'static, Vec<Pad>> {
    PADS.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Looks at what is plugged in, just before gilrs is started and does, and gives
/// the lines it is to know them by.
pub fn look() -> String {
    *LOOK_AFTER.lock().unwrap_or_else(PoisonError::into_inner) = Some(Instant::now() + Duration::from_secs(1));
    let mut devices = Device::all();
    let lines: Vec<String> = devices.iter().filter_map(Device::gilrs_line).collect();
    // SDL has Steam's first, and the others as they came.
    devices.sort_by_key(|device| (!device.is_steams(), device.number));
    *pads() = devices
        .into_iter()
        .map(|device| Pad { device, omoios: String::new(), line: String::new(), kept: false, let_go: None })
        .collect();
    lines.join("\n")
}

/// When what is plugged in is to be looked at again, if it is.
static LOOK_AFTER: Mutex<Option<Instant>> = Mutex::new(None);

/// Whether other pads are plugged in now than when gilrs was started, looked at
/// once, a second after. It misses one plugged in just as it starts, as it
/// listens for new ones only once it has listed those there (gilrs-core 0.6.8).
pub fn changed() -> bool {
    let mut after = LOOK_AFTER.lock().unwrap_or_else(PoisonError::into_inner);
    if after.is_none_or(|at| Instant::now() < at) {
        return false;
    }
    *after = None;
    let now: BTreeSet<u32> = Device::all().iter().map(|device| device.number).collect();
    now != pads().iter().map(|pad| pad.device.number).collect()
}

/// gilrs' pads in the order the emulators count them, without those that Steam
/// tells programs to leave to it, as it does for one it makes its own pad of
/// (`SDL_ShouldIgnoreGameController`).
pub fn in_order(found: Vec<gilrs::Gamepad>) -> Vec<gilrs::Gamepad> {
    let (pads, left_to_steam) = (pads(), LeftToSteam::now());
    let devices: Vec<&Device> = pads.iter().map(|pad| &pad.device).collect();
    let ids: Vec<([u8; 16], &str)> = found.iter().map(|pad| (pad.uuid(), pad.os_name())).collect();
    let mut placed: Vec<(usize, gilrs::Gamepad)> = which(&ids, &devices)
        .into_iter()
        .zip(found)
        .map(|(at, pad)| (at.unwrap_or(usize::MAX), pad))
        .filter(|(at, _)| devices.get(*at).is_none_or(|device| !left_to_steam.has(device)))
        .collect();
    placed.sort_by_key(|(at, _)| *at);
    placed.into_iter().map(|(_, pad)| pad).collect()
}

/// Which of `devices` each of gilrs' pads is, by its id and Linux's name for it.
/// Of those with the same, gilrs found the one the kernel has first before the
/// others (libudev sorts what it lists).
fn which(found: &[([u8; 16], &str)], devices: &[&Device]) -> Vec<Option<usize>> {
    let same = |(uuid, name): &([u8; 16], &str)| {
        let mut same: Vec<usize> =
            (0..devices.len()).filter(|&at| devices[at].uuid() == *uuid && devices[at].name == *name).collect();
        // By letter, as libudev does, and not folder by folder as paths are.
        same.sort_by_key(|&at| devices[at].place.as_os_str());
        same
    };
    let before = |at: usize| found[..at].iter().filter(|other| **other == found[at]).count();
    (0..found.len()).map(|at| same(&found[at]).get(before(at)).copied()).collect()
}

/// Keeps what pads.rs calls `pad`, and where its buttons are.
pub fn learn(omoios: &str, name: &str, pad: &gilrs::Gamepad, places: impl FnOnce() -> Vec<(&'static str, u32)>) {
    let mut pads = pads();
    if pads.iter().any(|one| one.omoios == omoios) {
        return;
    }
    let is_it = |one: &&mut Pad| one.omoios.is_empty() && one.device.uuid() == pad.uuid() && one.device.name == pad.os_name();
    if let Some(one) = pads.iter_mut().find(is_it) {
        one.omoios = omoios.to_string();
        one.line = one.device.sdl_line(name, &places());
    }
}

/// Cemu's name for the pad Omoio calls `omoios`: SDL's id for it, after how many
/// with the same come before it (backends/cemu/sdl.rs).
pub fn cemu_name(omoios: &str) -> Option<String> {
    let (pads, left_to_steam) = (pads(), LeftToSteam::now());
    let at = pads.iter().position(|pad| pad.omoios == omoios)?;
    let guid = pads[at].device.guid();
    let before = pads[..at].iter().filter(|pad| pad.device.guid() == guid && !left_to_steam.has(&pad.device)).count();
    Some(format!("{before}_{}", guid.iter().map(|byte| format!("{byte:02x}")).collect::<String>()))
}

/// The pads Steam tells the programs it starts to leave alone.
struct LeftToSteam {
    these: Vec<(u16, u16)>,
    all_but: Vec<(u16, u16)>,
}

impl LeftToSteam {
    fn now() -> Self {
        let list = |name: &str| ids(&std::env::var(name).unwrap_or_default());
        Self { these: list("SDL_GAMECONTROLLER_IGNORE_DEVICES"), all_but: list("SDL_GAMECONTROLLER_IGNORE_DEVICES_EXCEPT") }
    }

    fn has(&self, device: &Device) -> bool {
        let ids = (device.vendor, device.product);
        if device.is_steams() {
            return false;
        }
        if self.all_but.is_empty() { self.these.contains(&ids) } else { !self.all_but.contains(&ids) }
    }
}

/// A list such as "0x054c/0x0ce6,0x28de/0x1205" (`SDL_LoadVIDPIDListFromHint`).
fn ids(list: &str) -> Vec<(u16, u16)> {
    let number = |text: &str| u16::from_str_radix(text.trim().trim_start_matches("0x"), 16).ok();
    list.split(',').filter_map(|pair| pair.split_once('/')).filter_map(|(vendor, product)| number(vendor).zip(number(product))).collect()
}

/// SDL's drivers that read a pad past Linux, by the end of the setting for each
/// ("SDL_JOYSTICK_HIDAPI_PS5", SDL_hints.h in both versions). A program that
/// switches one on itself, as Cemu does, is overruled by the environment only if
/// that one is named. Not the GameCube adapter's: Linux has no driver for it, so
/// it is nowhere else.
const PAST_LINUX: [&str; 23] = [
    "8BITDO", "FLYDIGI", "GIP", "JOY_CONS", "LG4FF", "LUNA", "NINTENDO_CLASSIC", "PS3", "PS4", "PS5", "SHIELD", "SINPUT", "STADIA",
    "STEAM", "STEAMDECK", "STEAM_HORI", "SWITCH", "SWITCH2", "WII", "XBOX", "XBOX_360", "XBOX_360_WIRELESS", "XBOX_ONE",
];

/// Has an emulator about to start hear the pads as Omoio does.
pub fn tell(command: &mut Command) {
    command.env("SDL_JOYSTICK_HIDAPI", "0");
    for driver in PAST_LINUX {
        command.env(format!("SDL_JOYSTICK_HIDAPI_{driver}"), "0");
    }
    // Steam's own pad is a pad like any other, and SDL 2 is to go by where a
    // button sits on a Nintendo pad too, as SDL 3 does.
    command.env("SDL_GAMECONTROLLER_ALLOW_STEAM_VIRTUAL_GAMEPAD", "1").env("SDL_GAMECONTROLLER_USE_BUTTON_LABELS", "0");
    let steams = std::env::var("SDL_GAMECONTROLLERCONFIG").unwrap_or_default();
    let pads = pads();
    let lines = pads.iter().map(|pad| pad.line.as_str());
    let all: Vec<&str> = std::iter::once(steams.trim()).chain(lines).filter(|line| !line.is_empty()).collect();
    if !all.is_empty() {
        command.env("SDL_GAMECONTROLLERCONFIG", all.join("\n"));
    }
}

/// The game that isn't to hear the pads, 0 for none.
static DEAF: AtomicU32 = AtomicU32::new(0);

/// Keeps every pad from the game that runs as `pid`, for a menu of Omoio's
/// over it, or lets it hear them again.
pub fn hush(pid: u32, hushed: bool) {
    DEAF.store(if hushed { pid } else { 0 }, Ordering::Relaxed);
}

/// How long a stick may be a little off its middle before it is taken to rest
/// there.
const RESTS: Duration = Duration::from_secs(1);

/// Takes each pad for Omoio alone (`EVIOCGRAB`, linux/input.h) while a game is to
/// be deaf, and gives it back. A pad with something held is waited for: the
/// game wouldn't hear it let go, and would go on as if it were held. `held` says
/// that of a pad by Omoio's name for it: `None` for nothing, and else
/// whether it is only a stick a little off its middle.
///
/// Called by the thread gilrs is on, over and over. gilrs opened the pads, and
/// only the one who opened a pad can take it, so its own are used.
pub fn keep(held: impl Fn(&str) -> Option<bool>) {
    let pid = DEAF.load(Ordering::Relaxed);
    let deaf = pid != 0 && super::runs(pid);
    let mut pads = pads();
    let mut open = None;
    for pad in pads.iter_mut().filter(|pad| !pad.omoios.is_empty() && (pad.kept || deaf)) {
        let quiet = match held(&pad.omoios) {
            None => true,
            Some(true) => pad.let_go.get_or_insert_with(Instant::now).elapsed() >= RESTS,
            Some(false) => {
                pad.let_go = None;
                false
            }
        };
        if pad.kept == deaf || (deaf && !quiet) {
            continue;
        }
        let number = pad.device.number;
        let fd = open.get_or_insert_with(opened).iter().find(|(one, _)| *one == number).map(|(_, fd)| *fd);
        match fd.map(|fd| take(fd, deaf)) {
            Some(Ok(())) => pad.kept = deaf,
            // One that is gone is nobody's any more, and gilrs says so soon.
            Some(Err(why)) if why.raw_os_error() == Some(libc::ENODEV) => {}
            why => {
                crate::omoio_log::line(&format!("Pads: {} couldn't be kept from the game: {why:?}", pad.omoios));
                pad.kept = deaf;
            }
        }
        pad.let_go = None;
    }
}

fn take(pad: RawFd, take: bool) -> io::Result<()> {
    // SAFETY: takes a number, and the pad is open for as long as gilrs has it.
    let done = unsafe { libc::ioctl(pad, request(1, 0x90, size_of::<libc::c_int>()) as _, libc::c_int::from(take)) };
    if done < 0 { Err(io::Error::last_os_error()) } else { Ok(()) }
}

/// Keeps the pads gilrs has open from the programs Omoio starts. One that got
/// them along held a pad with Omoio, which was then Omoio's alone until that
/// program ended, even after Omoio had closed it (`man 2 fork`).
pub fn hand_on_nothing() {
    for (_, fd) in opened() {
        // SAFETY: takes numbers, and sets the one flag there is (`man 2 fcntl`).
        unsafe { libc::fcntl(fd, libc::F_SETFD, libc::FD_CLOEXEC) };
    }
}

/// The devices in /dev/input this program has open, by their numbers.
fn opened() -> Vec<(u32, RawFd)> {
    let all = std::fs::read_dir("/proc/self/fd").into_iter().flatten().flatten();
    all.filter_map(|fd| {
        let to = std::fs::read_link(fd.path()).ok()?;
        Some((number_of(&to).filter(|_| to.starts_with("/dev/input"))?, fd.file_name().to_str()?.parse().ok()?))
    })
    .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn device(name: &str, ids: [u16; 4], keys: &[u16], axes: &[(u16, Range)]) -> Device {
        let [bus, vendor, product, version] = ids;
        Device { number: 0, place: PathBuf::new(), name: name.into(), bus, vendor, product, version, keys: keys.to_vec(), axes: axes.to_vec() }
    }

    const STICK: Range = Range { value: 0, min: -32768, max: 32767, fuzz: 16, flat: 128, resolution: 0 };
    const TRIGGER: Range = Range { value: 0, min: 0, max: 255, fuzz: 0, flat: 0, resolution: 0 };
    const HAT: Range = Range { value: 0, min: -1, max: 1, fuzz: 0, flat: 0, resolution: 0 };
    const XBOX_KEYS: [u16; 11] = [0x130, 0x131, 0x133, 0x134, 0x136, 0x137, 0x13A, 0x13B, 0x13C, 0x13D, 0x13E];
    const XBOX_AXES: [(u16, Range); 8] =
        [(0, STICK), (1, STICK), (2, TRIGGER), (3, STICK), (4, STICK), (5, TRIGGER), (16, HAT), (17, HAT)];

    /// The line SDL's own list has for it, but for its name and the order
    /// (SDL_gamecontrollerdb.h, release-2.30.3).
    #[test]
    fn an_xbox_pad_is_told_as_sdls_own_list_has_it() {
        let pad = device("Microsoft X-Box 360 pad", [3, MICROSOFT, 0x028E, 0x0114], &XBOX_KEYS, &XBOX_AXES);
        let line = pad.gilrs_line().unwrap();
        for field in "a:b0,b:b1,back:b6,guide:b8,leftshoulder:b4,leftstick:b9,lefttrigger:a2,leftx:a0,lefty:a1,rightshoulder:b5,\
                      rightstick:b10,righttrigger:a5,rightx:a3,righty:a4,start:b7,x:b2,y:b3,dpup:h0.1,dpdown:h0.4"
            .split(',')
        {
            assert!(line.contains(&format!(",{field},")), "{field} in {line}");
        }
        assert!(line.starts_with("030000005e0400008e02000014010000,Microsoft X-Box 360 pad,"));
        let places = [
            ("South", EV_KEY << 16 | 0x130),
            ("West", EV_KEY << 16 | 0x133),
            ("LT", EV_ABS << 16 | 2),
            ("RS Y", EV_ABS << 16 | 4),
            ("Up", EV_ABS << 16 | 0x11),
        ];
        let told = pad.sdl_line("Xbox, mine", &places);
        let checksum = crate::backends::cemu::sdl::crc16(b"Microsoft X-Box 360 pad").to_le_bytes();
        let id = format!("0300{:02x}{:02x}5e0400008e02000014010000", checksum[0], checksum[1]);
        assert_eq!(told, format!("{id},Xbox  mine,a:b0,x:b2,lefttrigger:a2,righty:a4,dpup:h0.1,dpright:h0.2,dpdown:h0.4,dpleft:h0.8,"));
    }

    #[test]
    fn a_playstation_or_switch_pad_has_its_buttons_by_place() {
        let keys = [0x130, 0x131, 0x133, 0x134, 0x136, 0x137, 0x138, 0x139, 0x13A, 0x13B, 0x13C, 0x13D, 0x13E];
        for vendor in [SONY, NINTENDO] {
            let line = device("One", [5, vendor, 1, 2], &keys, &XBOX_AXES).gilrs_line().unwrap();
            assert!(line.contains(",x:b3,") && line.contains(",y:b2,"), "{line}");
        }
        let without_triggers: Vec<(u16, Range)> = XBOX_AXES.into_iter().filter(|(code, _)| ![2, 5].contains(code)).collect();
        let line = device("Pro", [5, NINTENDO, 0x2009, 0x8001], &keys, &without_triggers).gilrs_line().unwrap();
        assert!(line.contains(",lefttrigger:b6,") && line.contains(",rightx:a2,"), "{line}");
    }

    /// Axes with a resolution aren't a d-pad, as the Steam Deck's pads and
    /// triggers, where SDL's list has the triggers as a9 and a8.
    #[test]
    fn the_steam_decks_triggers_are_axes() {
        let fine = Range { resolution: 5461, max: 32767, ..Range::default() };
        let axes: Vec<(u16, Range)> = [0, 1, 3, 4, 16, 17, 18, 19, 20, 21].map(|code| (code, fine)).to_vec();
        let deck = device("Steam Deck", [3, 0x28DE, 0x1205, 0x0111], &[0x121, 0x122, 0x130, 0x131], &axes);
        assert_eq!((deck.sdl_axis(ABS_HAT2Y), deck.sdl_axis(ABS_HAT2X)), (Some(9), Some(8)));
        assert_eq!(deck.sdl_button(0x130), Some(2));
        assert!(deck.gilrs_line().unwrap().contains(",lefttrigger:a9,righttrigger:a8,"));
    }

    #[test]
    fn two_pads_alike_are_told_apart_by_where_the_kernel_has_them() {
        let at = |number: u32, place: &str| Device { number, place: place.into(), ..device("Pad", [3, 1, 2, 3], &[], &[]) };
        let (first, second, other) = (at(7, "/sys/b"), at(5, "/sys/c"), Device { name: "Other".into(), ..at(6, "/sys/a") });
        let devices = [&second, &other, &first];
        let id = first.uuid();
        assert_eq!(which(&[(id, "Pad"), (id, "Other"), (id, "Pad"), (id, "Pad")], &devices), [Some(2), Some(1), Some(0), None]);
    }

    #[test]
    fn what_steam_keeps_to_itself_is_left_to_it() {
        let deck = device("Steam Deck", [3, 0x28DE, 0x1205, 0], &[], &[]);
        let steams = device("Microsoft X-Box 360 pad 0", [3, STEAMS.0, STEAMS.1, 1], &[], &[]);
        let lists = LeftToSteam { these: ids("0x28de/0x1205,0x054c/0x0ce6"), all_but: Vec::new() };
        assert!(lists.has(&deck) && !lists.has(&steams));
        let lists = LeftToSteam { these: Vec::new(), all_but: ids("0x28de/0x11ff") };
        assert!(lists.has(&deck) && !lists.has(&steams));
        assert!(!LeftToSteam { these: Vec::new(), all_but: Vec::new() }.has(&deck));
    }
}
