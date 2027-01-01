//! Pads an emulator reads over the network, played by Omoio: the keyboard and
//! mouse (keyboard_pad.rs), a friend's pad on another PC, one the host and a
//! friend pass between them, or a pad here the emulator can't read itself. Each is in a slot of its own (`start`).
//!
//! Cemu reads pads from servers that speak the "cemuhook" protocol, the
//! one DS4Windows and BetterJoy serve: UDP on this machine, Cemu asking and
//! the server answering with the pad's state. Everything here is written
//! from Cemu's own client, `src/input/api/DSU/` at v2.6 (read 20 October
//! 2026), with the protocol's own description (v1993.github.io/
//! cemuhook-protocol, read the same day) where Cemu leaves something out:
//!
//! - Every packet starts with a 16-byte header: "DSUS" from a server,
//!   "DSUC" from Cemu, the protocol version 1001, the length after the
//!   header, a CRC-32 of the whole packet taken with its own four bytes at
//!   zero, and the sender's id. Then the message type, 0x100000 the
//!   version, 0x100001 a port's information, 0x100002 a pad's data
//!   (DSUMessages.h lines 53 to 85, DSUMessages.cpp lines 4 to 27).
//! - Cemu checks the CRC over the size it expects each answer to be: 24
//!   bytes for the version, 32 for a port, 100 for data (`IsValid`,
//!   DSUMessages.cpp lines 82 to 95; the structs in DSUMessages.h lines
//!   148 to 271). Anything else is dropped.
//! - Cemu takes the slot from the packet and uses it to index its eight
//!   pads with no check (`reader_thread`, DSUControllerProvider.cpp lines
//!   338 to 372), so the slot sent is always one of those.
//! - After every port or data packet it takes, Cemu asks for the next data
//!   (line 378). It asks first as the profile loads (`DSUController::load`
//!   and `connect`, DSUController.cpp lines 31 to 53) and never again on its
//!   own, so the server has to be listening before Cemu starts.
//! - It has no timeout: the last state it got stays (lines 249 to 380). So
//!   the pad at rest is the last thing sent.
//! - The first state Cemu sees once the pad is there is taken as the pad
//!   at rest, sticks centred (`ControllerBase::calibrate`, Controller.cpp
//!   lines 162 to 167). A port answer carries no stick, and one taken first
//!   would leave Cemu thinking the sticks rest at their far corner, so a
//!   data packet at rest goes before the first port answer. For the same
//!   reason, a button held as a pad comes in would be dead for that whole
//!   game (`update_state`, the same file), so each slot is at rest for the
//!   first second after a program first asks for it (`FIRST_AT_REST`).
//!
//! Omoio's own build of Cemu, from v2.6-3, takes a pad on this port that has
//! said nothing for a second as gone, and asks for it again every half second
//! (`renew_silent_requests`). It asks so for every slot it was told about,
//! empty ones as well, so a request never says that a pad is being used.
//!
//! Dolphin asks the same way (`InputCommon/ControllerInterface/
//! DualShockUDPClient/`, tag 2609a, read 23 December 2026), with one socket
//! that asks about the ports each second and one more for each pad, made anew
//! whenever anything is plugged in. So a slot keeps every program that asks
//! for it apart by where it asks from.

pub use crate::core::pad_state::PadState;
use crate::backends::rpcs3::overlay;
use crate::coop::Seating;
use crate::core::coop::pad::FriendPad;
use crate::core::coop::turns::{Turns, Way};
use crate::core::pad_layout::{Pad, Player};
use crate::core::pad_state::LetGo;
use crate::core::tilt::StickTilt;
use crate::keyboard_pad::{self, Aim, Snapshot};
use crate::raw_input;
use std::collections::VecDeque;
use std::io::ErrorKind;
use std::net::{SocketAddr, UdpSocket};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicU8, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};
#[cfg(windows)]
use windows::Win32::Foundation::{CloseHandle, HANDLE, POINT, RECT, WAIT_OBJECT_0};
#[cfg(windows)]
use windows::Win32::System::Threading::{OpenProcess, WaitForSingleObject, PROCESS_SYNCHRONIZE};
#[cfg(not(windows))]
use crate::linux::{POINT, RECT};

const SERVER: &[u8; 4] = b"DSUS";
const CLIENT: &[u8; 4] = b"DSUC";
const VERSION: u16 = 1001;
const VERSION_MESSAGE: u32 = 0x10_0000;
const PORTS_MESSAGE: u32 = 0x10_0001;
const DATA_MESSAGE: u32 = 0x10_0002;

/// Where the server listens. Not 26760, the protocol's own port, which
/// DS4Windows and BetterJoy take by default and Cemu asks at as it starts
/// (`DSUProviderSettings`, DSUControllerProvider.h line 21): a pad of
/// theirs would answer for Omoio's, or Omoio couldn't listen at all. Cemu's
/// profile names the port (`<port>`, DSUController.cpp lines 25 to 39).
pub const PORT: u16 = 26762;

/// The slot of a keyboard player's pad, and of the one two players pass
/// between them.
pub const SLOT: u8 = 0;

/// The slot of a friend who is a player of their own.
pub const FRIEND_SLOT: u8 = 1;

/// The slots there are: Cemu and Dolphin ask about four.
const SLOTS: u8 = 4;

/// How often the pad's state goes to Cemu. Cemu looks at its pads every
/// millisecond (`InputManager::update_thread`, InputManager.cpp lines 932 to
/// 953, v2.6) and a game once a frame, so 250 a second has a press there
/// within 4 ms, a quarter of a frame at 60, for 25 kB a second that never
/// leaves the machine.
const EVERY: Duration = Duration::from_millis(4);

/// Cemu asks again after each packet. When it hasn't for this long it has
/// gone, and nothing more is sent to it, as the protocol asks of servers.
const FORGET_AFTER: Duration = Duration::from_secs(5);

/// How long a slot is at rest for a program that has begun to ask for it, so
/// its first look is at a pad with nothing held. Cemu looks a thousand times
/// a second, so this is ample. The length is Omoio's own guess.
const FIRST_AT_REST: Duration = Duration::from_secs(1);

/// How many programs are kept for each slot, and how many are remembered as
/// having asked about the ports. An emulator needs one or two.
const CLIENTS: usize = 4;
const GREETED: usize = 8;

/// CRC-32 as the protocol and Cemu take it: the common one, polynomial
/// 0xEDB88320, reflected, starting and ending inverted (util/crypto/
/// crc32.cpp lines 281 to 349, v2.6).
pub fn crc32(bytes: &[u8]) -> u32 {
    let mut crc = !0u32;
    for &byte in bytes {
        crc ^= u32::from(byte);
        for _ in 0..8 {
            crc = if crc & 1 != 0 { (crc >> 1) ^ 0xEDB8_8320 } else { crc >> 1 };
        }
    }
    !crc
}

/// Writes the header and message type at the start of `packet`, the length
/// and the CRC last of all.
fn seal(packet: &mut [u8], id: u32, message: u32) {
    packet[0..4].copy_from_slice(SERVER);
    packet[4..6].copy_from_slice(&VERSION.to_le_bytes());
    let length = (packet.len() - 16) as u16;
    packet[6..8].copy_from_slice(&length.to_le_bytes());
    packet[8..12].copy_from_slice(&[0; 4]);
    packet[12..16].copy_from_slice(&id.to_le_bytes());
    packet[16..20].copy_from_slice(&message.to_le_bytes());
    let crc = crc32(packet);
    packet[8..12].copy_from_slice(&crc.to_le_bytes());
}

pub fn version_answer(id: u32) -> [u8; 24] {
    let mut packet = [0u8; 24];
    packet[20..22].copy_from_slice(&VERSION.to_le_bytes());
    seal(&mut packet, id, VERSION_MESSAGE);
    packet
}

/// A port's information, from offset 20: slot, state (2 connected), model
/// (2 a DualShock 4), connection (1 USB), six bytes of address, battery
/// (5 full) and whether it is active (`PortInfoData`, DSUMessages.h lines
/// 160 to 169).
fn port_info(packet: &mut [u8], slot: u8, connected: bool) {
    packet[20] = slot;
    if connected {
        packet[21..24].copy_from_slice(&[2, 2, 1]);
        packet[30] = 5;
        packet[31] = 1;
    }
}

pub fn port_answer(id: u32, slot: u8, connected: bool) -> [u8; 32] {
    let mut packet = [0u8; 32];
    port_info(&mut packet, slot, connected);
    seal(&mut packet, id, PORTS_MESSAGE);
    packet
}

/// The pad's data (`DataResponseData`, DSUMessages.h lines 199 to 232): the
/// port, the packet's number, the buttons, sticks, each button again from 0
/// to 255, two touches left untouched, then the motion with its time in
/// microseconds, which Cemu reads only when it moves on
/// (`integrate_motion`, DSUControllerProvider.cpp lines 418 to 444). The two
/// triggers go as far as they are pulled, which Dolphin gives a GameCube game.
pub fn data_answer(id: u32, slot: u8, number: u32, state: &PadState, micros: u64) -> [u8; 100] {
    let mut packet = [0u8; 100];
    port_info(&mut packet, slot, true);
    packet[32..36].copy_from_slice(&number.to_le_bytes());
    let [first, second] = state.buttons.to_le_bytes();
    packet[36] = first;
    packet[37] = second;
    packet[40..44].copy_from_slice(&state.sticks);
    let full = |held: bool| if held { 255 } else { 0 };
    let bit = |n: u16| state.buttons & 1 << n != 0;
    // D-pad left, down, right, up; Square, Cross, Circle, Triangle; R1, L1,
    // R2, L2.
    let analog = [7, 6, 5, 4, 15, 14, 13, 12, 11, 10, 9, 8].map(|n| full(bit(n)));
    packet[44..56].copy_from_slice(&analog);
    let [left, right] = state.triggers;
    packet[54] = packet[54].max(right);
    packet[55] = packet[55].max(left);
    packet[68..76].copy_from_slice(&micros.to_le_bytes());
    for (at, value) in state.accel.iter().chain(&state.gyro).enumerate() {
        packet[76 + at * 4..80 + at * 4].copy_from_slice(&value.to_le_bytes());
    }
    seal(&mut packet, id, DATA_MESSAGE);
    packet
}

/// What Cemu asked for.
#[derive(Debug, PartialEq)]
pub enum Request {
    Version,
    /// The slots it wants to know about.
    Ports(Vec<u8>),
    /// The slot whose pad it wants, `None` for every one there is.
    Data(Option<u8>),
}

/// The bits of a data request's first byte: a pad asked for by its slot, and
/// by its address, which Omoio's pads have none of. Neither is every pad
/// (`RegisterFlag`, DSUMessages.h lines 45 to 50, and Dolphin's
/// `RegisterFlags`, DualShockUDPProto.h).
const BY_SLOT: u8 = 1;
const BY_ADDRESS: u8 = 2;

/// A request from Cemu, `None` for anything that isn't one, as Cemu writes
/// them (DSUMessages.cpp lines 41 to 75): the header, the type, and for
/// ports a count and four slots, and for data the way it asks, a slot and an
/// address.
pub fn read_request(packet: &[u8]) -> Option<Request> {
    if packet.len() < 20 || &packet[0..4] != CLIENT {
        return None;
    }
    let length = 16 + usize::from(u16::from_le_bytes([packet[6], packet[7]]));
    let packet = packet.get(..length)?;
    let mut zeroed = packet.to_vec();
    zeroed[8..12].copy_from_slice(&[0; 4]);
    if crc32(&zeroed) != u32::from_le_bytes([packet[8], packet[9], packet[10], packet[11]]) {
        return None;
    }
    match u32::from_le_bytes([packet[16], packet[17], packet[18], packet[19]]) {
        VERSION_MESSAGE => Some(Request::Version),
        PORTS_MESSAGE => {
            let count = i32::from_le_bytes(packet.get(20..24)?.try_into().ok()?).clamp(0, 4) as usize;
            Some(Request::Ports(packet.get(24..24 + count)?.to_vec()))
        }
        DATA_MESSAGE => match *packet.get(20..28)? {
            [asks, slot, ..] if asks & BY_SLOT != 0 => Some(Request::Data(Some(slot))),
            [asks, ..] if asks & BY_ADDRESS != 0 => None,
            _ => Some(Request::Data(None)),
        },
        _ => None,
    }
}

struct Running {
    slots: Vec<u8>,
    /// The device of each `Source::Own` and its slot.
    own: Vec<(String, u8)>,
    /// The slot of `Source::Tilt`, if it is one of them.
    tilt: Option<u8>,
    stop: Arc<AtomicBool>,
    thread: std::thread::JoinHandle<()>,
}

static RUNNING: Mutex<Option<Running>> = Mutex::new(None);

/// The emulator the pad plays to, once it has started, 0 before.
static GAME: AtomicU32 = AtomicU32::new(0);

/// Whether the game's window was in front with no menu of Omoio's over it,
/// and when that was last said (`hear`), in milliseconds since `EPOCH`.
static IN_FRONT: AtomicBool = AtomicBool::new(false);
static HEARD_AT: AtomicU64 = AtomicU64::new(0);
static EPOCH: std::sync::LazyLock<Instant> = std::sync::LazyLock::new(Instant::now);

/// The slots whose pad a program asks for now, a bit for each.
static ASKED: AtomicU8 = AtomicU8::new(0);

/// Longer than this since `hear` was last called, the game is taken as not
/// in front: whatever watches the front has stopped.
const HEARD_WITHIN: Duration = Duration::from_millis(250);

/// Who plays a pad.
pub enum Source {
    Keyboard(keyboard_pad::Pad),
    Friend(Arc<FriendPad>),
    /// The host and a friend, passing one pad between them.
    Turns(Arc<Mutex<Turns>>, HostPad, Arc<FriendPad>),
    /// A pad on this PC the emulator can't read itself (hid_pad.rs).
    Own(Player),
    /// Only the motion of a pad on this PC that has none of its own, leaned
    /// with its right stick. The emulator reads its buttons itself.
    Tilt(Player, StickTilt),
}

/// What the host plays on when their pad goes through Omoio.
pub enum HostPad {
    Keyboard(keyboard_pad::Pad),
    /// A pad on this PC, through the player's own layout (`pads::state`).
    Local(Player),
}

/// The slot the friend's pad is in, or the one passed to them.
pub fn slot_for(way: Way) -> u8 {
    match way {
        Way::Two => FRIEND_SLOT,
        Way::Turns => SLOT,
    }
}

/// The pads to serve for a game about to start with `players`, the host's own
/// as `controllers::before_launch` seats them, and a friend in `seating`.
///
/// `aim` is what the mouse turns, for an emulator Omoio plays the keyboard
/// and mouse to, and `None` for one that reads them itself. The keyboard is
/// then served only where it is passed to a friend.
pub fn seats(players: &[Player], seating: Option<&Seating>, aim: Option<Aim>) -> Vec<(u8, Source)> {
    let keys = |player: &Player| keyboard_pad::Pad::new(player, aim.unwrap_or(Aim::Layout));
    if let Some(Seating { way: Way::Turns, friend, turns }) = seating {
        let host = match players.first() {
            Some(first) if first.pad.is_keyboard() => HostPad::Keyboard(keys(first)),
            Some(first) => HostPad::Local(first.clone()),
            None => HostPad::Local(Player::on(crate::core::pad_layout::Pad::none())),
        };
        return vec![(SLOT, Source::Turns(turns.clone(), host, friend.clone()))];
    }
    // A player whose place the friend has sits out, on the keyboard too.
    let sits_out = seating.map(|_| crate::core::pad_layout::friends_place(Way::Two));
    let typing = players.iter().enumerate().find(|(at, player)| player.pad.is_keyboard() && Some(*at) != sits_out);
    let mut seats: Vec<(u8, Source)> = Vec::new();
    if let (Some((_, player)), Some(_)) = (typing, aim) {
        seats.push((SLOT, Source::Keyboard(keys(player))));
    }
    if let Some(seating) = seating {
        seats.push((FRIEND_SLOT, Source::Friend(seating.friend.clone())));
    }
    seats
}

/// A slot no seat has yet, the friend's and the keyboard's last.
fn free_slot(seats: &[(u8, Source)]) -> Option<u8> {
    [2, 3, 1, 0].into_iter().find(|slot| seats.iter().all(|(taken, _)| taken != slot))
}

/// Adds to `seats` each player's pad that the emulator can't read and Omoio
/// can, as `reads` says. Nobody's but the two who play while they take turns,
/// and not one whose place a friend has.
pub fn add_own(
    seats: &mut Vec<(u8, Source)>,
    players: &[Player],
    seating: Option<&Seating>,
    reads: impl Fn(&Pad) -> bool,
) {
    let sits_out = match seating.map(|seating| seating.way) {
        Some(Way::Turns) => return,
        Some(Way::Two) => Some(crate::core::pad_layout::friends_place(Way::Two)),
        None => None,
    };
    for (at, player) in players.iter().enumerate() {
        if Some(at) == sits_out || !reads(&player.pad) {
            continue;
        }
        if let Some(slot) = free_slot(seats) {
            seats.push((slot, Source::Own(player.clone())));
        }
    }
}

/// Adds to `seats` a pad that leans with player 1's right stick, for a game
/// where only they play, on the GamePad, and some of it is played by tilting
/// that. Only for an Xbox pad or one of `add_own`'s: Cemu reads the motion of a PlayStation or
/// Switch one itself, and the mouse tilts a keyboard player's
/// (`Aim::Tilt`).
pub fn add_tilt(seats: &mut Vec<(u8, Source)>, players: &[Player]) {
    let own = |player: &Player| seats.iter().any(|(_, source)| matches!(source, Source::Own(it) if it == player));
    let first = players.first().filter(|&first| first.pad.handler == "XInput" || own(first));
    if let (Some(first), Some(slot)) = (first, free_slot(seats)) {
        seats.push((slot, Source::Tilt(first.clone(), StickTilt::default())));
    }
}

/// What a `Feed` asks of this PC, so that a test can answer instead.
struct Senses {
    keys: fn() -> Snapshot,
    /// Whether the keyboard is the game's now (`heard`).
    typing: fn() -> bool,
    /// Whether the game has the front, for the host's own pad (`in_game`).
    in_game: fn() -> bool,
    hushed: fn() -> bool,
    local: fn(&Player) -> Option<PadState>,
}

const THIS_PC: Senses = Senses {
    keys: raw_input::take,
    typing: heard,
    in_game,
    hushed: || HUSHED.load(Ordering::Relaxed),
    local: crate::pads::state,
};

/// How long a pad that isn't there is left before it is looked for again:
/// asking Windows after an empty slot takes long enough to hold up the
/// friend's pad (`pads::state`).
const LOOK_AGAIN: Duration = Duration::from_millis(500);

/// One pad played from its source, a state at a time. The server plays each
/// of its seats through one, and so can anything else that gives a game a
/// pad, such as the virtual controller for PS3 games. `follow` and `hush`
/// hold for every one of them.
pub struct Feed {
    source: Source,
    /// Shut by a hush.
    gate: LetGo,
    /// Shut while the host's own pad isn't the game's.
    host_gate: LetGo,
    look_again: Option<Instant>,
    senses: Senses,
    /// While the source has the keyboard in it.
    reader: Option<raw_input::Reader>,
}

impl Feed {
    /// A feed of `source`, with the keyboard and mouse read from now on when
    /// it needs them. Only one feed at a time may have the keyboard. Said to
    /// play to no game until `follow`.
    pub fn start(source: Source) -> Result<Feed, String> {
        GAME.store(0, Ordering::Relaxed);
        IN_FRONT.store(false, Ordering::Relaxed);
        RESTING.store(false, Ordering::Relaxed);
        HUSHED.store(false, Ordering::Relaxed);
        let mut feed = Feed::new(source, THIS_PC);
        if let Source::Keyboard(pad) | Source::Turns(_, HostPad::Keyboard(pad), _) = &feed.source {
            let clicks = pad.clicks();
            feed.reader = Some(raw_input::start()?);
            CLICKS.store(clicks, Ordering::Relaxed);
        }
        Ok(feed)
    }

    fn new(source: Source, senses: Senses) -> Feed {
        Feed { source, gate: LetGo::default(), host_gate: LetGo::default(), look_again: None, senses, reader: None }
    }

    fn has_keyboard(source: &Source) -> bool {
        matches!(source, Source::Keyboard(_) | Source::Turns(_, HostPad::Keyboard(_), _))
    }

    /// The pad as the game should see it at `now`, `dt` seconds after the
    /// last time.
    pub fn step(&mut self, now: Instant, dt: f32) -> PadState {
        let hushed = (self.senses.hushed)();
        if hushed {
            self.gate.shut();
            self.host_gate.shut();
        }
        let state = match &mut self.source {
            // It has a let-go rule of its own, key by key.
            Source::Keyboard(pad) => return pad.step(&(self.senses.keys)(), dt, (self.senses.typing)() && !hushed),
            Source::Friend(_) | Source::Own(_) if hushed => return PadState::rest(),
            Source::Turns(_, host, _) if hushed => {
                // The keys are still read, so what moved behind the menu
                // doesn't come out after it.
                if let HostPad::Keyboard(pad) = host {
                    pad.step(&(self.senses.keys)(), dt, false);
                }
                return PadState::rest();
            }
            Source::Friend(friend) => friend.state(now),
            Source::Own(player) => {
                return own_pad(player, &self.senses, &mut self.host_gate, &mut self.look_again, now);
            }
            Source::Tilt(_, tilt) if hushed => {
                tilt.level();
                return PadState::rest();
            }
            Source::Tilt(player, tilt) => {
                let [.., across, up] =
                    own_pad(player, &self.senses, &mut self.host_gate, &mut self.look_again, now).sticks;
                let motion = tilt.step(across, up, dt);
                return PadState { accel: motion.accel, gyro: motion.gyro, ..PadState::rest() };
            }
            Source::Turns(turns, host, friend) => {
                let host = match host {
                    HostPad::Keyboard(pad) => pad.step(&(self.senses.keys)(), dt, (self.senses.typing)()),
                    HostPad::Local(player) => {
                        own_pad(player, &self.senses, &mut self.host_gate, &mut self.look_again, now)
                    }
                };
                let mut turns = turns.lock().unwrap_or_else(PoisonError::into_inner);
                turns.play(&host, &friend.state(now))
            }
        };
        self.gate.play(&state)
    }
}

/// The host's own pad while the game has the front, with what is held as it
/// comes to the game out of it until let go, and at rest otherwise.
fn own_pad(
    player: &Player,
    senses: &Senses,
    gate: &mut LetGo,
    look_again: &mut Option<Instant>,
    now: Instant,
) -> PadState {
    let looks = look_again.is_none_or(|at| now >= at);
    let found = (looks && (senses.in_game)()).then(|| (senses.local)(player));
    *look_again = match found {
        Some(None) => Some(now + LOOK_AGAIN),
        _ => look_again.filter(|_| !looks),
    };
    match found.flatten() {
        Some(state) => gate.play(&state),
        None => {
            gate.shut();
            PadState::rest()
        }
    }
}

impl Drop for Feed {
    fn drop(&mut self) {
        if let Some(reader) = self.reader.take() {
            reader.stop();
            CLICKS.store(false, Ordering::Relaxed);
        }
    }
}

/// Whether the window in front is the game's (`follow`), so the host's own
/// pad is meant for it.
pub fn in_game() -> bool {
    let pid = GAME.load(Ordering::Relaxed);
    pid != 0 && overlay::front_belongs_to(&[pid])
}

/// The port an emulator's profile should name for the pad in `slot` while it
/// is being served, `None` when it isn't. A keyboard player then plays on
/// Cemu's own keyboard controller instead.
pub fn port(slot: u8) -> Option<u16> {
    // The thread ends by itself when the game it played to does (`follow`).
    let running = RUNNING.lock().unwrap();
    let served = |running: &Running| running.slots.contains(&slot) && !running.thread.is_finished();
    running.as_ref().is_some_and(served).then_some(PORT)
}

/// Whether the emulator asks for the pad served in `slot`.
pub fn is_asked_for(slot: u8) -> bool {
    is_serving() && ASKED.load(Ordering::Relaxed) & 1 << slot != 0
}

/// The slot a pad of this PC's is served in (`add_own`), by its device.
pub fn own_slot(device: &str) -> Option<u8> {
    let slot = RUNNING.lock().unwrap().as_ref()?.own.iter().find(|(own, _)| own == device)?.1;
    port(slot).map(|_| slot)
}

/// The slot and port of the pad leaned with player 1's right stick
/// (`add_tilt`), while it is served.
pub fn tilt() -> Option<(u8, u16)> {
    let slot = RUNNING.lock().unwrap().as_ref()?.tilt?;
    Some((slot, port(slot)?))
}

/// Whether any pad is served now.
pub fn is_serving() -> bool {
    RUNNING.lock().unwrap().as_ref().is_some_and(|running| !running.thread.is_finished())
}

/// Starts serving `seats`, each a slot and who plays it (`seats`), for the
/// game about to start. Before the emulator does, since Cemu asks only as it
/// starts. Any pads served before stop first, and none are served when it
/// can't be done, which it says why: a keyboard player then plays on Cemu's
/// keyboard controller, as before there was this, and a friend can't play.
pub fn start(seats: Vec<(u8, Source)>) -> Result<(), String> {
    stop();
    let slots: Vec<u8> = seats.iter().map(|&(slot, _)| slot).collect();
    let tilt = seats.iter().find(|(_, source)| matches!(source, Source::Tilt(..))).map(|&(slot, _)| slot);
    let own = seats
        .iter()
        .filter_map(|(slot, source)| match source {
            Source::Own(player) => Some((player.pad.device.clone(), *slot)),
            _ => None,
        })
        .collect();
    let twice = slots.iter().enumerate().any(|(at, slot)| slots[..at].contains(slot));
    let keyboards = seats.iter().filter(|(_, source)| Feed::has_keyboard(source)).count();
    if slots.is_empty() || twice || keyboards > 1 || slots.iter().any(|&slot| slot >= SLOTS) {
        return Err(format!("Omoio can't serve pads in slots {slots:?} with {keyboards} of them on the keyboard."));
    }
    let socket = UdpSocket::bind(("127.0.0.1", PORT))
        .map_err(|err| format!("Couldn't listen on port {PORT} for the emulator's pads: {err}"))?;
    // Read between sends, never waited on: the loop keeps time with sleep.
    socket.set_nonblocking(true).map_err(|err| err.to_string())?;
    let mut seated = Vec::new();
    for (slot, source) in seats {
        seated.push(Seat::new(slot, Feed::start(source)?));
    }
    let stop = Arc::new(AtomicBool::new(false));
    let stopping = stop.clone();
    let thread = std::thread::spawn(move || serve(&socket, seated, &stopping));
    *RUNNING.lock().unwrap() = Some(Running { slots, own, tilt, stop, thread });
    Ok(())
}

/// The game the pads play to has started as `pid`. The server stops when that
/// process ends.
pub fn follow(pid: u32) {
    GAME.store(pid, Ordering::Relaxed);
}

/// Whether the game hears the pad now: its window is on the screen and in
/// front, with no menu of Omoio's over it. Said every few moments by
/// cursor.rs, which keeps the mouse in the game by the same test, so the
/// pad and the cursor always agree. Otherwise the pad is at rest, which
/// keeps the game as deaf as the portal menu and Big Picture need
/// (`Features::quiet_behind`) and leaves another program the player went
/// to with every key their own. It holds for the keyboard alone: a friend
/// plays on whatever window the host has in front, and the host's own pad
/// goes by `in_game`.
pub fn hear(in_front: bool) {
    IN_FRONT.store(in_front, Ordering::Relaxed);
    HEARD_AT.store(EPOCH.elapsed().as_millis() as u64, Ordering::Relaxed);
}

/// Set by `hush`.
static HUSHED: AtomicBool = AtomicBool::new(false);

/// Keeps every pad Omoio plays at rest while `on`, for a menu of Omoio's over
/// the game, and what is held as it ends out of the game until it is let go.
/// It works within `EVERY` and needs no answer from the emulator. Each start
/// begins without it.
pub fn hush(on: bool) {
    HUSHED.store(on, Ordering::Relaxed);
}

/// Whether the cursor rests on Omoio's resting window (`rest`).
static RESTING: AtomicBool = AtomicBool::new(false);

/// Whether the player's left or right mouse button is a button in the
/// game (`keyboard_pad::Pad::clicks`), for `rest`.
static CLICKS: AtomicBool = AtomicBool::new(false);

/// Where the cursor is kept while the game is in front: one pixel in the
/// middle of the game, on a window of Omoio's, rather than anywhere in the
/// game's window, or `None` to keep it in the window as before.
///
/// Cemu takes a left click in its game window as a finger on the GamePad's
/// screen where the cursor is (`MainWindow::OnMouseLeft`, MainWindow.cpp
/// lines 1372 to 1384, bound to the picture's window at lines 1574 and
/// 1575; `InputManager::get_left_down_mouse_info`, InputManager.cpp lines
/// 838 to 883; all Cemu v2.6, read 21 October 2026). The left button attacks
/// in the keyboard layout, so in a game that uses the GamePad's screen,
/// such as SWAP Force, every attack also tapped it. Nothing the pad sends
/// stops that: Cemu tries the pad's own touch first, but a pad touches the
/// screen whenever its touch pad says it is touched (`has_position`,
/// DSUController.cpp lines 65 to 69, and `VPADController::update_touch`,
/// lines 185 to 235), and a click outside the game's picture still counts,
/// pulled in to its nearest edge (the same lines). And Cemu has no setting
/// for it. So the click must not reach Cemu at all.
///
/// The player's mouse is read through Raw Input, which hears it wherever
/// the cursor is (raw_input.rs), so the game doesn't need the cursor. It
/// rests on a window of Omoio's a few pixels big (`raw_input::rest_at`),
/// which takes the clicks without taking the front from the game and shows
/// no cursor, so the cursor is hidden over the game as well. Only once
/// Windows says that window is the one at that pixel, and only once no
/// button is held, the window isn't even shown before: Cemu never captures
/// the mouse (no `CaptureMouse` in its src/gui at v2.6), so a button's
/// going up goes "to the window beneath the cursor" ("WM_LBUTTONUP
/// message", Microsoft Learn, read 21 October 2026), and one that went down
/// in Cemu's window and up on Omoio's would keep a finger on the screen.
/// The middle, since a pixel at the screen's edge could bring up a taskbar
/// that hides itself.
///
/// Only while a click is a button in the game. A player who has taken the
/// mouse's buttons off their layout has them for the GamePad's screen, as
/// in Cemu, for a game that needs a touch; the cursor then stays in the
/// game's window as for every other player. And only in `pid`, the game the
/// pad plays to (`follow`): a pad still served after a Cemu start that
/// failed must never catch the mouse in a game on another emulator.
pub fn rest(pid: u32, game: Option<RECT>) -> Option<RECT> {
    let game = game
        .filter(|_| CLICKS.load(Ordering::Relaxed))
        .filter(|_| pid != 0 && GAME.load(Ordering::Relaxed) == pid);
    let Some(game) = game else {
        raw_input::rest_at(None);
        RESTING.store(false, Ordering::Relaxed);
        return None;
    };
    if !may_rest(RESTING.load(Ordering::Relaxed), raw_input::buttons(), true) {
        raw_input::rest_at(None);
        RESTING.store(false, Ordering::Relaxed);
        return None;
    }
    let at = middle(&game);
    let resting = raw_input::rest_at(Some(at));
    RESTING.store(resting, Ordering::Relaxed);
    resting.then(|| RECT { left: at.x, top: at.y, right: at.x + 1, bottom: at.y + 1 })
}

/// The left and right buttons, the ones Cemu reads, whichever way round
/// Windows has them (raw input reports the buttons as they are on the
/// mouse).
const CEMUS_BUTTONS: u8 = 0b11;

fn may_rest(resting: bool, buttons: u8, ours: bool) -> bool {
    ours && (resting || buttons & CEMUS_BUTTONS == 0)
}

fn middle(rect: &RECT) -> POINT {
    POINT { x: rect.left + (rect.right - rect.left) / 2, y: rect.top + (rect.bottom - rect.top) / 2 }
}

fn heard() -> bool {
    let since = EPOCH.elapsed().saturating_sub(Duration::from_millis(HEARD_AT.load(Ordering::Relaxed)));
    IN_FRONT.load(Ordering::Relaxed) && since < HEARD_WITHIN
}

/// Stops serving, with every pad left at rest.
pub fn stop() {
    let running = RUNNING.lock().unwrap().take();
    if let Some(running) = running {
        running.stop.store(true, Ordering::Relaxed);
        let _ = running.thread.join();
    }
}

/// A game that hasn't started by then never will: the start failed after
/// the pad was set up.
const START_WITHIN: Duration = Duration::from_secs(60);

/// The emulator's process, watched for its end.
#[cfg(windows)]
struct Game(HANDLE);

#[cfg(not(windows))]
struct Game(u32);

#[cfg(not(windows))]
impl Game {
    fn open(pid: u32) -> Option<Game> {
        crate::linux::runs(pid).then_some(Game(pid))
    }

    fn ended(&self) -> bool {
        !crate::linux::runs(self.0)
    }
}

#[cfg(windows)]
impl Game {
    fn open(pid: u32) -> Option<Game> {
        if pid == 0 {
            return None;
        }
        unsafe { OpenProcess(PROCESS_SYNCHRONIZE, false, pid) }.ok().map(Game)
    }

    fn ended(&self) -> bool {
        let waited = unsafe { WaitForSingleObject(self.0, 0) };
        waited == WAIT_OBJECT_0
    }
}

#[cfg(windows)]
impl Drop for Game {
    fn drop(&mut self) {
        let _ = unsafe { CloseHandle(self.0) };
    }
}

/// A program that asks for a slot.
struct Client {
    at: SocketAddr,
    since: Instant,
    asked: Instant,
    gate: LetGo,
}

impl Client {
    /// `state` as this program should see it: at rest at first, and what is
    /// held as that ends let go once.
    fn sees(&mut self, state: &PadState, now: Instant) -> PadState {
        if now.saturating_duration_since(self.since) < FIRST_AT_REST {
            self.gate.shut();
            return PadState::rest();
        }
        self.gate.play(state)
    }
}

/// One pad being served.
struct Seat {
    slot: u8,
    feed: Feed,
    number: u32,
    clients: Vec<Client>,
    /// Whether it is written down that a program asked for this pad, and
    /// that one was sent a press on it, for a report of a pad the game
    /// doesn't hear.
    noted: [bool; 2],
}

impl Seat {
    fn new(slot: u8, feed: Feed) -> Seat {
        Seat { slot, feed, number: 0, clients: Vec::new(), noted: [false; 2] }
    }

    fn asked(&mut self, from: SocketAddr, now: Instant) {
        self.clients.retain(|client| now.saturating_duration_since(client.asked) < FORGET_AFTER);
        if let Some(client) = self.clients.iter_mut().find(|client| client.at == from) {
            client.asked = now;
            return;
        }
        if self.clients.len() == CLIENTS {
            // The one that has been silent longest is the likeliest to have
            // gone.
            self.clients.sort_by_key(|client| client.asked);
            self.clients.remove(0);
        }
        self.clients.push(Client { at: from, since: now, asked: now, gate: LetGo::default() });
    }

    fn note(&mut self, state: &PadState) {
        let now = [true, state.is_pressed()];
        for (at, what) in ["the emulator asks for it", "a press on it went to the emulator"].into_iter().enumerate() {
            if now[at] && !std::mem::replace(&mut self.noted[at], true) {
                crate::omoio_log::line(&format!("The pad Omoio plays in slot {}: {what}", self.slot + 1));
            }
        }
    }

    fn packet(&mut self, id: u32, state: &PadState, micros: u64) -> [u8; 100] {
        self.number = self.number.wrapping_add(1);
        data_answer(id, self.slot, self.number, state, micros)
    }
}

/// The server's side of the talk, with no socket of its own.
struct Server {
    id: u32,
    started: Instant,
    seats: Vec<Seat>,
    /// Who has asked about the ports, latest first.
    greeted: VecDeque<SocketAddr>,
}

impl Server {
    fn new(id: u32, seats: Vec<Seat>) -> Server {
        Server { id, started: Instant::now(), seats, greeted: VecDeque::new() }
    }

    /// Takes a packet from `from`, and gives `answer` what goes back at once.
    /// A data request is answered by the next packet, not here: Cemu asks
    /// again after each one it gets, and answering each would send as fast as
    /// the two could go.
    fn take(&mut self, packet: &[u8], from: SocketAddr, now: Instant, mut answer: impl FnMut(&[u8])) {
        match read_request(packet) {
            Some(Request::Version) => answer(&version_answer(self.id)),
            Some(Request::Ports(slots)) => {
                // Dolphin asks each second on a socket for this alone, and
                // notes every other packet that comes there in its log.
                let known = self.greeted.contains(&from);
                if !known {
                    self.greeted.truncate(GREETED - 1);
                    self.greeted.push_front(from);
                }
                let micros = self.started.elapsed().as_micros() as u64;
                for slot in slots.into_iter().filter(|&slot| slot < 8) {
                    let seat = self.seats.iter_mut().find(|seat| seat.slot == slot);
                    let connected = seat.is_some();
                    if let Some(seat) = seat.filter(|_| !known) {
                        answer(&seat.packet(self.id, &PadState::rest(), micros));
                    }
                    answer(&port_answer(self.id, slot, connected));
                }
            }
            Some(Request::Data(wanted)) => {
                for seat in self.seats.iter_mut().filter(|seat| wanted.is_none_or(|slot| slot == seat.slot)) {
                    seat.asked(from, now);
                }
            }
            None => {}
        }
    }

    /// The slots whose pad a program asked for lately, for `ASKED`.
    fn asked_for(&self) -> u8 {
        self.seats.iter().filter(|seat| !seat.clients.is_empty()).map(|seat| 1u8 << seat.slot).fold(0, |all, slot| all | slot)
    }

    /// Every pad's next state, `dt` seconds after the last, given to `send`
    /// for each program that asked for it, or every pad at rest when `over`.
    fn play(&mut self, now: Instant, dt: f32, over: bool, mut send: impl FnMut(&[u8], SocketAddr)) {
        let micros = self.started.elapsed().as_micros() as u64;
        for seat in &mut self.seats {
            let state = if over { PadState::rest() } else { seat.feed.step(now, dt) };
            let mut clients = std::mem::take(&mut seat.clients);
            clients.retain(|client| now.saturating_duration_since(client.asked) < FORGET_AFTER);
            for client in &mut clients {
                let seen = client.sees(&state, now);
                seat.note(&seen);
                send(&seat.packet(self.id, &seen, micros), client.at);
            }
            seat.clients = clients;
        }
    }
}

/// How many packets are read between two sends. More than any emulator asks
/// with, and few enough that a program sending without end can't hold the
/// pads up.
const READ_AT_ONCE: usize = 256;

fn serve(socket: &UdpSocket, seats: Vec<Seat>, stopping: &AtomicBool) {
    let id = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |since| since.subsec_nanos() ^ since.as_secs() as u32);
    let mut server = Server::new(id, seats);
    let started = Instant::now();
    let mut game: Option<Game> = None;
    let mut last = Instant::now();
    let mut buffer = [0u8; 100];
    loop {
        for _ in 0..READ_AT_ONCE {
            match socket.recv_from(&mut buffer) {
                Ok((length, from)) => server.take(&buffer[..length], from, Instant::now(), |answer| {
                    let _ = socket.send_to(answer, from);
                }),
                Err(err) if err.kind() == ErrorKind::WouldBlock => break,
                // A packet too long to be a request, or word that a program
                // sent to has gone. The next may be a good one.
                Err(_) => {}
            }
        }
        std::thread::sleep(EVERY.saturating_sub(last.elapsed()));
        let dt = last.elapsed().as_secs_f32();
        last = Instant::now();
        if game.is_none() {
            game = Game::open(GAME.load(Ordering::Relaxed));
        }
        let over = stopping.load(Ordering::Relaxed)
            || game.as_ref().map_or(started.elapsed() > START_WITHIN, Game::ended);
        server.play(last, dt, over, |packet, to| {
            let _ = socket.send_to(packet, to);
        });
        ASKED.store(server.asked_for(), Ordering::Relaxed);
        if over {
            return;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crc_is_the_one_cemu_checks_with() {
        // Cemu's own check of its CRC-32: bytes 0 to 88 (`CRCTest`,
        // util/crypto/crc32.cpp lines 352 to 359, v2.6).
        let bytes: Vec<u8> = (0..89).collect();
        assert_eq!(crc32(&bytes), 0x3fc6_1683);
        assert_eq!(crc32(b"123456789"), 0xCBF4_3926, "the common check value");
    }

    /// Whether Cemu would take `packet` as a server's answer of `size`
    /// bytes: its magic, version, length and CRC.
    fn cemu_takes(packet: &[u8], size: usize, message: u32) {
        assert_eq!(packet.len(), size);
        assert_eq!(&packet[0..4], b"DSUS");
        assert_eq!(u16::from_le_bytes([packet[4], packet[5]]), 1001);
        assert_eq!(usize::from(u16::from_le_bytes([packet[6], packet[7]])), size - 16);
        let mut zeroed = packet.to_vec();
        zeroed[8..12].copy_from_slice(&[0; 4]);
        assert_eq!(crc32(&zeroed).to_le_bytes(), packet[8..12]);
        assert_eq!(u32::from_le_bytes(packet[16..20].try_into().unwrap()), message);
    }

    #[test]
    fn answers_are_the_sizes_cemu_checks() {
        cemu_takes(&version_answer(7), 24, 0x100000);
        let port = port_answer(7, 0, true);
        cemu_takes(&port, 32, 0x100001);
        assert_eq!(port[20..24], [0, 2, 2, 1], "slot 0, connected");
        assert_eq!(port_answer(7, 3, false)[20..22], [3, 0], "another slot is not connected");
        cemu_takes(&data_answer(7, 0, 1, &PadState::rest(), 0), 100, 0x100002);
    }

    #[test]
    fn data_sits_where_cemu_reads_it() {
        let state = PadState {
            buttons: 1 << 14 | 1 << 4,
            sticks: [255, 0, 128, 200],
            triggers: [0; 2],
            accel: [0.5, -0.75, 0.25],
            gyro: [1.5, -2.0, 0.0],
        };
        let packet = data_answer(9, 0, 42, &state, 123_456);
        assert_eq!(packet[20..22], [0, 2], "slot 0, connected");
        assert_eq!(u32::from_le_bytes(packet[32..36].try_into().unwrap()), 42);
        assert_eq!(packet[36], 1 << 4, "d-pad up in the first byte");
        assert_eq!(packet[37], 1 << 6, "Cross in the second");
        assert_eq!(packet[40..44], [255, 0, 128, 200], "the sticks at 0x28");
        assert_eq!(packet[47], 255, "d-pad up again, from 0 to 255");
        assert_eq!(packet[49], 255, "and Cross");
        assert_eq!(u64::from_le_bytes(packet[68..76].try_into().unwrap()), 123_456, "time at 0x44");
        let float = |at: usize| f32::from_le_bytes(packet[at..at + 4].try_into().unwrap());
        assert_eq!([float(76), float(80), float(84)], [0.5, -0.75, 0.25], "gravity at 0x4C");
        assert_eq!([float(88), float(92), float(96)], [1.5, -2.0, 0.0], "turning at 0x58");
    }

    /// A request as Cemu builds one (DSUMessages.cpp lines 41 to 75).
    fn cemu_asks(message: u32, body: &[u8]) -> Vec<u8> {
        let mut packet = b"DSUC".to_vec();
        packet.extend(1001u16.to_le_bytes());
        packet.extend(((4 + body.len()) as u16).to_le_bytes());
        packet.extend([0; 4]);
        packet.extend(1234u32.to_le_bytes());
        packet.extend(message.to_le_bytes());
        packet.extend(body);
        let crc = crc32(&packet);
        packet[8..12].copy_from_slice(&crc.to_le_bytes());
        packet
    }

    /// Serves on the real port and reads the keyboard and mouse, so it is
    /// run by hand, not with the rest: `cargo test --lib dsu -- --ignored`.
    #[test]
    #[ignore]
    fn a_client_asking_as_cemu_does_gets_the_pad_at_its_pace() {
        let player = crate::core::pad_layout::Player::on(crate::core::pad_layout::Pad::keyboard());
        let pad = keyboard_pad::Pad::new(&player, keyboard_pad::Aim::Layout);
        start(vec![(SLOT, Source::Keyboard(pad))]).unwrap();
        assert_eq!((port(SLOT), port(1)), (Some(PORT), None));
        let cemu = UdpSocket::bind("127.0.0.1:0").unwrap();
        cemu.set_read_timeout(Some(Duration::from_secs(1))).unwrap();
        let server = ("127.0.0.1", PORT);
        cemu.send_to(&cemu_asks(0x100001, &[4, 0, 0, 0, 0, 1, 2, 3]), server).unwrap();
        let mut buffer = [0u8; 200];
        let got = |buffer: &mut [u8; 200]| cemu.recv(buffer).unwrap();
        assert_eq!(got(&mut buffer), 100, "a data packet at rest before the ports");
        assert_eq!(buffer[40..44], [128; 4]);
        for slot in 0..4 {
            assert_eq!(got(&mut buffer), 32);
            cemu_takes(&buffer[..32], 32, 0x100001);
            assert_eq!(buffer[20..22], [slot, if slot == 0 { 2 } else { 0 }]);
        }
        cemu.send_to(&cemu_asks(0x100002, &[1, 0, 0, 0, 0, 0, 0, 0]), server).unwrap();
        let begun = Instant::now();
        let mut numbers = Vec::new();
        while numbers.len() < 50 {
            assert_eq!(got(&mut buffer), 100);
            cemu_takes(&buffer[..100], 100, 0x100002);
            numbers.push(u32::from_le_bytes(buffer[32..36].try_into().unwrap()));
            assert_eq!(buffer[36..38], [0, 0], "at rest: nothing says the game is in front");
            // Cemu asks again after each packet it takes.
            cemu.send_to(&cemu_asks(0x100002, &[1, 0, 0, 0, 0, 0, 0, 0]), server).unwrap();
        }
        let took = begun.elapsed();
        assert!(numbers.windows(2).all(|pair| pair[1] == pair[0] + 1), "{numbers:?}");
        assert!(took > Duration::from_millis(150) && took < Duration::from_millis(400), "50 packets in {took:?}");
        stop();
        assert_eq!(port(SLOT), None);
    }

    use crate::core::coop::pad as wire;
    use crate::core::coop::turns::Turn;
    use std::cell::{Cell, RefCell};
    use std::collections::HashMap;

    // What this PC says, for feeds stepped on the test's own thread.
    thread_local! {
        static KEYS: RefCell<Snapshot> = RefCell::default();
        static TYPING: Cell<bool> = const { Cell::new(true) };
        static IN_GAME: Cell<bool> = const { Cell::new(true) };
        static MENU: Cell<bool> = const { Cell::new(false) };
        static LOCAL: Cell<Option<PadState>> = const { Cell::new(None) };
        static LOOKS: Cell<u32> = const { Cell::new(0) };
    }

    const PRETEND: Senses = Senses {
        keys: || KEYS.with_borrow(Clone::clone),
        typing: || TYPING.get(),
        in_game: || IN_GAME.get(),
        hushed: || MENU.get(),
        local: |_| {
            LOOKS.set(LOOKS.get() + 1);
            LOCAL.get()
        },
    };

    fn holding(buttons: u16) -> PadState {
        PadState { buttons, ..PadState::rest() }
    }

    fn keyboard() -> keyboard_pad::Pad {
        keyboard_pad::Pad::new(&Player::on(Pad::keyboard()), Aim::Layout)
    }

    fn hold_keys(keys: &[&str]) {
        KEYS.set(Snapshot {
            keys: keys.iter().map(|key| crate::core::keys::scan_code(key).unwrap()).collect(),
            ..Snapshot::default()
        });
    }

    fn seat(slot: u8, source: Source) -> Seat {
        Seat::new(slot, Feed::new(source, PRETEND))
    }

    fn says(friend: &FriendPad, state: &PadState, number: u32, now: Instant) {
        assert!(friend.hear(&wire::write(state, false, number), now));
    }

    fn at(port: u16) -> SocketAddr {
        SocketAddr::from(([127, 0, 0, 1], port))
    }

    fn ask(slot: u8) -> Vec<u8> {
        cemu_asks(DATA_MESSAGE, &[1, slot, 0, 0, 0, 0, 0, 0])
    }

    fn slot_of(packet: &[u8]) -> u8 {
        packet[20]
    }

    fn buttons_of(packet: &[u8]) -> u16 {
        u16::from_le_bytes([packet[36], packet[37]])
    }

    /// The next state of every pad: who it went to, its slot and buttons.
    fn sent(server: &mut Server, now: Instant) -> Vec<(u16, u8, u16)> {
        let mut out = Vec::new();
        server.play(now, 0.004, false, |packet, to| {
            cemu_takes(packet, 100, DATA_MESSAGE);
            out.push((to.port(), slot_of(packet), buttons_of(packet)));
        });
        out
    }

    #[test]
    fn a_fake_cemu_on_one_socket_gets_each_slot_its_own_pad() {
        let socket = UdpSocket::bind("127.0.0.1:0").unwrap();
        let server = socket.local_addr().unwrap();
        socket.set_nonblocking(true).unwrap();
        let friends = [Arc::new(FriendPad::default()), Arc::new(FriendPad::default())];
        // Another thread serves, which the pretended PC above doesn't reach.
        let quiet = Senses { hushed: || false, ..PRETEND };
        let seats: Vec<Seat> = (0u8..2)
            .zip(&friends)
            .map(|(slot, friend)| {
                let senses = Senses { ..quiet };
                Seat::new(slot, Feed::new(Source::Friend(friend.clone()), senses))
            })
            .collect();
        let stop = Arc::new(AtomicBool::new(false));
        let stopping = stop.clone();
        let serving = std::thread::spawn(move || serve(&socket, seats, &stopping));

        let cemu = UdpSocket::bind("127.0.0.1:0").unwrap();
        cemu.set_read_timeout(Some(Duration::from_secs(1))).unwrap();
        cemu.send_to(&[0; 300], server).unwrap(); // too long to be read whole
        cemu.send_to(&ask(0), server).unwrap();
        cemu.send_to(&ask(1), server).unwrap();
        let mut buffer = [0u8; 200];
        let begun = Instant::now();
        let mut last: HashMap<u8, (u32, u16)> = HashMap::new();
        let mut number = 0;
        while begun.elapsed() < Duration::from_millis(1_400) {
            number += 1;
            says(&friends[0], &holding(if number / 10 % 2 == 0 { 1 } else { 0 }), number, Instant::now());
            says(&friends[1], &holding(if number / 10 % 2 == 0 { 2 } else { 0 }), number, Instant::now());
            assert_eq!(cemu.recv(&mut buffer).unwrap(), 100);
            let count = u32::from_le_bytes(buffer[32..36].try_into().unwrap());
            let slot = slot_of(&buffer);
            let held = buttons_of(&buffer);
            assert!(held == 0 || held == u16::from(slot) + 1, "slot {slot} held {held}");
            if begun.elapsed() < Duration::from_millis(900) {
                assert_eq!(held, 0, "at rest first");
            }
            let (before, ever) = last.insert(slot, (count, held)).unwrap_or((0, 0));
            assert_eq!(count, before + 1, "each slot counts by itself");
            last.insert(slot, (count, held | ever));
            cemu.send_to(&ask(slot), server).unwrap();
        }
        assert_eq!(last.get(&0).map(|&(_, held)| held), Some(1));
        assert_eq!(last.get(&1).map(|&(_, held)| held), Some(2));
        stop.store(true, Ordering::Relaxed);
        serving.join().unwrap();
        // The last thing each slot said is a pad at rest.
        let mut ends = HashMap::new();
        cemu.set_read_timeout(Some(Duration::from_millis(100))).unwrap();
        while cemu.recv(&mut buffer).is_ok() {
            ends.insert(slot_of(&buffer), buttons_of(&buffer));
        }
        assert!(ends.values().all(|&held| held == 0), "{ends:?}");
    }

    #[test]
    fn a_fake_dolphin_keeps_its_pad_when_it_makes_it_anew() {
        let friend = Arc::new(FriendPad::default());
        let mut server = Server::new(1, vec![seat(1, Source::Friend(friend.clone()))]);
        let start = Instant::now();
        // One socket for the ports, each second.
        let ports = cemu_asks(PORTS_MESSAGE, &[4, 0, 0, 0, 0, 1, 2, 3]);
        let mut first = Vec::new();
        server.take(&ports, at(100), start, |answer| first.push(answer.to_vec()));
        assert_eq!(first.iter().map(Vec::len).collect::<Vec<_>>(), [32, 100, 32, 32, 32]);
        assert_eq!(first.iter().filter(|a| a.len() == 32).map(|a| a[21]).collect::<Vec<_>>(), [0, 2, 0, 0]);
        let mut again = Vec::new();
        server.take(&ports, at(100), start + Duration::from_secs(1), |answer| again.push(answer.to_vec()));
        first.remove(1);
        assert_eq!(first, again, "the same each time, or Dolphin makes every pad anew");
        assert!(sent(&mut server, start).is_empty(), "asking about the ports asks for no pad");

        // And one for the pad.
        server.take(&ask(1), at(101), start, |_| panic!("answered by the next state"));
        says(&friend, &holding(4), 1, start);
        assert_eq!(sent(&mut server, start), [(101, 1, 0)]);
        // Made anew on another socket: the new one is played to as well, and
        // the old one is forgotten.
        let later = start + Duration::from_secs(2);
        server.take(&ask(1), at(102), later, |_| {});
        says(&friend, &PadState::rest(), 2, later);
        sent(&mut server, later);
        says(&friend, &holding(4), 3, later);
        assert_eq!(sent(&mut server, later), [(101, 1, 4), (102, 1, 0)]);
        let much = start + FORGET_AFTER;
        server.take(&ask(1), at(102), much, |_| {});
        assert_eq!(sent(&mut server, much).iter().map(|sent| sent.0).collect::<Vec<_>>(), [102]);
    }

    #[test]
    fn a_slot_is_at_rest_first_and_a_held_button_waits() {
        let friend = Arc::new(FriendPad::default());
        let mut server = Server::new(1, vec![seat(1, Source::Friend(friend.clone()))]);
        let start = Instant::now();
        server.take(&ask(1), at(1), start, |_| {});
        let mut number = 0;
        let mut next = |server: &mut Server, buttons: u16, ms: u64| {
            number += 1;
            let now = start + Duration::from_millis(ms);
            says(&friend, &holding(buttons), number, now);
            sent(server, now)[0].2
        };
        for ms in [0, 500, 999] {
            assert_eq!(next(&mut server, 1 << 14, ms), 0);
        }
        assert_eq!(next(&mut server, 1 << 14, 1_000), 0, "Cross has been held all along");
        assert_eq!(next(&mut server, 1 << 14 | 1 << 13, 1_004), 1 << 13, "Circle hasn't");
        assert_eq!(next(&mut server, 0, 1_008), 0);
        assert_eq!(next(&mut server, 1 << 14, 1_012), 1 << 14);
    }

    #[test]
    fn a_trigger_goes_as_far_as_it_is_pulled() {
        let state = PadState { triggers: [100, 7], ..PadState::rest() };
        let packet = data_answer(1, 1, 1, &state, 0);
        assert_eq!((packet[54], packet[55]), (7, 100), "right at 54, left at 55");
        // The keyboard's are buttons, and as they were before triggers went.
        let packet = data_answer(1, 0, 1, &holding(1 << 8), 0);
        assert_eq!((packet[54], packet[55]), (0, 255));
    }

    #[test]
    fn a_keyboard_players_packet_is_what_it_has_always_been() {
        // Written out by hand from where each thing sat before there were seats.
        let state = PadState { gyro: [1.5, -2.0, 0.0], ..holding(1 << 14 | 1 << 9 | 1) };
        let mut plain = [0u8; 100];
        plain[..8].copy_from_slice(&[b'D', b'S', b'U', b'S', 0xE9, 3, 84, 0]);
        plain[12] = 9;
        plain[16..20].copy_from_slice(&[2, 0, 0x10, 0]);
        plain[20..24].copy_from_slice(&[0, 2, 2, 1]);
        plain[30..33].copy_from_slice(&[5, 1, 42]);
        plain[36..44].copy_from_slice(&[1, 0b0100_0010, 0, 0, 128, 128, 128, 128]);
        plain[49] = 255;
        plain[54] = 255;
        plain[68] = 77;
        plain[80..84].copy_from_slice(&(-1.0f32).to_le_bytes());
        plain[88..92].copy_from_slice(&1.5f32.to_le_bytes());
        plain[92..96].copy_from_slice(&(-2.0f32).to_le_bytes());
        let crc = crc32(&plain);
        plain[8..12].copy_from_slice(&crc.to_le_bytes());
        assert_eq!(data_answer(9, SLOT, 42, &state, 77), plain);
    }

    #[test]
    fn a_keyboard_player_plays_as_before() {
        hold_keys(&[]);
        let mut feed = Feed::new(Source::Keyboard(keyboard()), PRETEND);
        let mut alone = keyboard();
        let now = Instant::now();
        for (keys, typing) in [(&[][..], true), (&["Space"], true), (&["Space", "KeyW"], true), (&["KeyW"], false), (&["KeyW"], true), (&[], true)] {
            hold_keys(keys);
            TYPING.set(typing);
            let expected = alone.step(&KEYS.with_borrow(Clone::clone), 0.004, typing);
            assert_eq!(feed.step(now, 0.004), expected, "{keys:?}");
        }
    }

    #[test]
    fn a_slot_that_isnt_there_and_a_wrong_checksum_are_not_kept() {
        let mut server = Server::new(1, vec![seat(1, Source::Friend(Arc::default()))]);
        let now = Instant::now();
        let mut answered = 0;
        for slot in [0, 2, 3, 200] {
            server.take(&ask(slot), at(1), now, |_| answered += 1);
        }
        let mut wrong = ask(1);
        wrong[8] ^= 1;
        server.take(&wrong, at(1), now, |_| answered += 1);
        assert_eq!((answered, sent(&mut server, now).len()), (0, 0));
        // A new Cemu asks again every half second for each slot it was told
        // of. That seats nobody.
        for ms in (0..3_000).step_by(500) {
            server.take(&ask(3), at(1), now + Duration::from_millis(ms), |_| answered += 1);
        }
        assert_eq!((answered, server.seats[0].clients.len(), server.asked_for()), (0, 0, 0));
        // Every slot there is, for one that names none.
        server.take(&cemu_asks(DATA_MESSAGE, &[0; 8]), at(2), now, |_| {});
        assert_eq!(sent(&mut server, now), [(2, 1, 0)]);
        assert_eq!(server.asked_for(), 1 << 1);
        sent(&mut server, now + FORGET_AFTER);
        assert_eq!(server.asked_for(), 0, "it doesn't ask any more");
    }

    #[test]
    fn programs_that_come_and_go_are_not_kept_without_end() {
        let mut server = Server::new(1, vec![seat(1, Source::Friend(Arc::default()))]);
        let now = Instant::now();
        let ports = cemu_asks(PORTS_MESSAGE, &[1, 0, 0, 0, 1, 0, 0, 0]);
        for port in 1..100u16 {
            let now = now + Duration::from_millis(port.into());
            server.take(&ask(1), at(port), now, |_| {});
            server.take(&ports, at(port), now, |_| {});
        }
        assert_eq!((server.seats[0].clients.len(), server.greeted.len()), (CLIENTS, GREETED));
        assert_eq!(server.seats[0].clients.last().unwrap().at, at(99), "the newest is kept");
    }

    /// Numbers with no pattern to speak of, the same each run (xorshift64).
    fn random(state: &mut u64) -> u64 {
        *state ^= *state << 13;
        *state ^= *state >> 7;
        *state ^= *state << 17;
        *state
    }

    #[test]
    fn a_million_random_packets_never_move_another_slot() {
        let mut seed = 0x9E37_79B9_7F4A_7C15;
        let [host, friend] = [(); 2].map(|()| Arc::new(FriendPad::default()));
        let mut server =
            Server::new(1, vec![seat(0, Source::Friend(host.clone())), seat(1, Source::Friend(friend.clone()))]);
        let start = Instant::now();
        server.take(&ask(0), at(1), start, |_| {});
        server.take(&ask(1), at(1), start, |_| {});
        says(&host, &PadState::rest(), 1, start);
        sent(&mut server, start);
        let now = start + Duration::from_millis(1_500);
        says(&host, &PadState::rest(), 2, now);
        sent(&mut server, now);
        says(&host, &holding(1 << 5), 3, now);
        let mut heard = 0;
        for round in 0..1_000_000u32 {
            let bytes = u128::from(random(&mut seed)) << 64 | u128::from(random(&mut seed));
            let mut packet = bytes.to_le_bytes();
            // Most are near enough to right to be read.
            if round % 4 != 0 {
                packet[0] = 1;
                packet[1] &= 1;
                packet[14..].fill(0);
            }
            let length = if round % 8 == 1 { round as usize / 8 % 17 } else { 16 };
            heard += u32::from(friend.hear(&packet[..length], now));
            if round % 50 == 0 {
                // To the server as well, sealed as a program would.
                let kind = [VERSION_MESSAGE, PORTS_MESSAGE, DATA_MESSAGE][round as usize / 50 % 3];
                server.take(&cemu_asks(kind, &packet[..length]), at(7), now, |_| {});
                server.take(&packet, at(8), now, |_| {});
                let moved: Vec<_> = sent(&mut server, now).into_iter().filter(|&(to, slot, _)| (to, slot) == (1, 0)).collect();
                assert_eq!(moved, [(1, 0, 1 << 5)]);
            }
        }
        assert!(heard > 0);
    }

    #[test]
    fn a_menu_rests_every_pad_and_what_closes_it_stays_out_of_the_game() {
        let friend = Arc::new(FriendPad::default());
        let turns = Arc::new(Mutex::new(Turns::default()));
        let now = Instant::now();
        hold_keys(&[]);
        let mut feeds = [
            Feed::new(Source::Keyboard(keyboard()), PRETEND),
            Feed::new(Source::Friend(friend.clone()), PRETEND),
            Feed::new(Source::Turns(turns, HostPad::Local(Player::on(Pad::none())), friend.clone()), PRETEND),
        ];
        let mut number = 0;
        let mut all = |keys: &[&str], state: PadState| {
            number += 1;
            hold_keys(keys);
            LOCAL.set(Some(state));
            says(&friend, &state, number, now);
            feeds.each_mut().map(|feed| feed.step(now, 0.004).buttons)
        };
        let cross = 1 << 14;
        all(&[], PadState::rest());
        assert_eq!(all(&["Space"], holding(cross)), [cross; 3]);
        MENU.set(true);
        assert_eq!(all(&["Space"], holding(cross)), [0; 3]);
        MENU.set(false);
        assert_eq!(all(&["Space"], holding(cross)), [0; 3], "held since the menu");
        assert_eq!(all(&[], PadState::rest()), [0; 3]);
        assert_eq!(all(&["Space"], holding(cross)), [cross; 3]);
    }

    #[test]
    fn the_host_in_another_window_rests_their_own_pad_and_not_the_friends() {
        let friend = Arc::new(FriendPad::default());
        let turns = Arc::new(Mutex::new(Turns::default()));
        let now = Instant::now();
        hold_keys(&[]);
        let mut passed =
            Feed::new(Source::Turns(turns.clone(), HostPad::Local(Player::on(Pad::none())), friend.clone()), PRETEND);
        let mut own = Feed::new(Source::Friend(friend.clone()), PRETEND);
        says(&friend, &holding(2), 1, now);
        LOCAL.set(Some(holding(1)));
        assert_eq!(passed.step(now, 0.004), holding(1));
        IN_GAME.set(false);
        TYPING.set(false);
        assert_eq!(passed.step(now, 0.004), PadState::rest());
        assert_eq!(own.step(now, 0.004), holding(2));
        turns.lock().unwrap().pass(Turn::Friend);
        assert_eq!(passed.step(now, 0.004), PadState::rest(), "one between the two");
        assert_eq!(passed.step(now, 0.004), PadState::rest(), "held since before it was hers");
        says(&friend, &PadState::rest(), 2, now);
        passed.step(now, 0.004);
        says(&friend, &holding(2), 3, now);
        assert_eq!(passed.step(now, 0.004), holding(2), "and she plays on");
        // Back in the game on the host's turn, what is held waits.
        turns.lock().unwrap().pass(Turn::Host);
        IN_GAME.set(true);
        for _ in 0..3 {
            assert_eq!(passed.step(now, 0.004), PadState::rest());
        }
        LOCAL.set(Some(PadState::rest()));
        passed.step(now, 0.004);
        LOCAL.set(Some(holding(1)));
        assert_eq!(passed.step(now, 0.004), holding(1));
    }

    #[test]
    fn a_host_pad_that_is_out_is_looked_for_twice_a_second() {
        let turns = Arc::new(Mutex::new(Turns::default()));
        let host = HostPad::Local(Player::on(Pad::none()));
        let mut feed = Feed::new(Source::Turns(turns, host, Arc::default()), PRETEND);
        let start = Instant::now();
        let mut step = |ms: u64| feed.step(start + Duration::from_millis(ms), 0.004);
        for ms in 0..1_000 {
            assert_eq!(step(ms), PadState::rest());
        }
        assert_eq!(LOOKS.get(), 2);
        // Back, and what is held as it comes in waits.
        LOCAL.set(Some(holding(1)));
        assert_eq!(step(1_001), PadState::rest());
        LOCAL.set(Some(PadState::rest()));
        step(1_002);
        LOCAL.set(Some(holding(1)));
        assert_eq!(step(1_003), holding(1));
        assert_eq!(LOOKS.get(), 5, "and then at every step");
    }

    #[test]
    fn a_hundred_changes_of_turn_and_no_press_crosses_to_the_game() {
        let friend = Arc::new(FriendPad::default());
        let turns = Arc::new(Mutex::new(Turns::default()));
        hold_keys(&[]);
        let mut feed = Feed::new(Source::Turns(turns.clone(), HostPad::Keyboard(keyboard()), friend.clone()), PRETEND);
        let now = Instant::now();
        let (cross, circle) = (1 << 14, 1 << 13);
        feed.step(now, 0.004);
        let mut number = 0;
        for change in 0..100 {
            let hers = change % 2 == 0;
            hold_keys(&["Space"]);
            number += 1;
            says(&friend, &holding(circle), number, now);
            feed.step(now, 0.004);
            turns.lock().unwrap().pass(if hers { Turn::Friend } else { Turn::Host });
            for _ in 0..3 {
                assert_eq!(feed.step(now, 0.004), PadState::rest(), "change {change}");
            }
            hold_keys(&[]);
            number += 1;
            says(&friend, &PadState::rest(), number, now);
            assert_eq!(feed.step(now, 0.004), PadState::rest());
            hold_keys(&["Space"]);
            number += 1;
            says(&friend, &holding(circle), number, now);
            assert_eq!(feed.step(now, 0.004).buttons, if hers { circle } else { cross }, "change {change}");
        }
    }

    #[test]
    fn an_older_pad_plays_only_while_the_game_is_in_front_and_no_menu_is_over_it() {
        let mut feed = Feed::new(Source::Own(Player::on(Pad::none())), PRETEND);
        let now = Instant::now();
        LOCAL.set(Some(holding(1)));
        assert_eq!(feed.step(now, 0.004), holding(1));
        MENU.set(true);
        assert_eq!(feed.step(now, 0.004), PadState::rest());
        MENU.set(false);
        assert_eq!(feed.step(now, 0.004), PadState::rest(), "held since the menu");
        LOCAL.set(Some(PadState::rest()));
        feed.step(now, 0.004);
        LOCAL.set(Some(holding(1)));
        assert_eq!(feed.step(now, 0.004), holding(1));
        IN_GAME.set(false);
        assert_eq!(feed.step(now, 0.004), PadState::rest());
    }

    #[test]
    fn the_right_stick_leans_the_gamepad_and_nothing_else_of_the_pad_is_sent() {
        let mut feed = Feed::new(Source::Tilt(Player::on(crate::pads::xinput_slot(0)), StickTilt::default()), PRETEND);
        let mut now = Instant::now();
        let mut play = |feed: &mut Feed| {
            let steps = (0..100).map(|_| {
                now += EVERY;
                feed.step(now, 0.004)
            });
            steps.last().unwrap()
        };
        LOCAL.set(Some(holding(1 << 14)));
        assert_eq!(play(&mut feed), PadState::rest(), "Cemu reads the buttons itself");
        LOCAL.set(Some(PadState { sticks: [0, 0, 255, 128], ..holding(1) }));
        let leaned = play(&mut feed);
        assert!(leaned.accel[0] > 0.6, "right side down: {leaned:?}");
        assert_eq!((leaned.buttons, leaned.sticks), (0, [128; 4]));
        MENU.set(true);
        assert_eq!(play(&mut feed), PadState::rest(), "level behind a menu");
        MENU.set(false);
        assert_eq!(play(&mut feed), PadState::rest(), "and until the stick is let go");
        LOCAL.set(Some(PadState::rest()));
        play(&mut feed);
        LOCAL.set(Some(PadState { sticks: [128, 128, 0, 128], ..PadState::rest() }));
        assert!(play(&mut feed).accel[0] < -0.6);
        IN_GAME.set(false);
        assert_eq!(play(&mut feed), PadState::rest(), "level once the game is left");
    }

    #[test]
    fn who_is_served_goes_by_the_way_they_play() {
        let named = |seats: Vec<(u8, Source)>| -> Vec<(u8, &'static str)> {
            seats
                .iter()
                .map(|(slot, source)| {
                    let what = match source {
                        Source::Keyboard(_) => "keyboard",
                        Source::Friend(_) => "friend",
                        Source::Turns(_, HostPad::Keyboard(_), _) => "turns on the keyboard",
                        Source::Turns(_, HostPad::Local(_), _) => "turns on a pad",
                        Source::Tilt(..) => "tilt",
                        Source::Own(_) => "own",
                    };
                    (*slot, what)
                })
                .collect()
        };
        let seating = |way| Seating { way, friend: Arc::default(), turns: Arc::default() };
        let pad = || Player::on(crate::pads::xinput_slot(0));
        let keys = || Player::on(Pad::keyboard());
        let aim = Some(Aim::Layout);
        let (two, turns) = (seating(Way::Two), seating(Way::Turns));
        assert_eq!(named(seats(&[pad(), pad()], None, aim)), []);
        assert_eq!(named(seats(&[pad(), keys()], None, aim)), [(0, "keyboard")]);
        assert_eq!(named(seats(&[pad(), pad()], Some(&two), aim)), [(1, "friend")]);
        assert_eq!(named(seats(&[keys(), pad()], Some(&two), aim)), [(0, "keyboard"), (1, "friend")]);
        assert_eq!(named(seats(&[pad(), keys()], Some(&two), aim)), [(1, "friend")], "the friend has that place");
        assert_eq!(named(seats(&[keys(), pad()], Some(&two), None)), [(1, "friend")], "Dolphin reads keys itself");
        assert_eq!(named(seats(&[pad(), keys()], Some(&turns), aim)), [(0, "turns on a pad")]);
        assert_eq!(named(seats(&[keys(), pad()], Some(&turns), None)), [(0, "turns on the keyboard")]);
        assert_eq!(named(seats(&[], Some(&turns), aim)), [(0, "turns on a pad")]);
        let tilting = |players: &[Player]| {
            let mut all = seats(players, None, aim);
            add_own(&mut all, players, None, |pad| pad.name == "Old");
            add_tilt(&mut all, players);
            named(all)
        };
        let old = || Player::on(Pad { name: "Old".to_string(), handler: "SDL".to_string(), ..Pad::none() });
        assert_eq!(tilting(&[pad(), pad()]), [(2, "tilt")]);
        assert_eq!(tilting(&[pad(), keys()]), [(0, "keyboard"), (2, "tilt")]);
        assert_eq!(tilting(&[old(), pad()]), [(2, "own"), (3, "tilt")]);
        let owning = |players: &[Player], seating| {
            let mut all = seats(players, seating, aim);
            add_own(&mut all, players, seating, |pad| pad.name == "Old");
            named(all)
        };
        assert_eq!(owning(&[old(), old(), old()], Some(&two)), [(1, "friend"), (2, "own"), (3, "own")]);
        assert_eq!(owning(&[keys(), old(), old(), old()], None), [(0, "keyboard"), (2, "own"), (3, "own"), (1, "own")]);
        assert_eq!(owning(&[pad(), old()], Some(&turns)), [(0, "turns on a pad")]);
        assert_eq!(tilting(&[keys(), pad()]), [(0, "keyboard")], "the mouse tilts for the keyboard");
        for (seating, slot) in [(&two, FRIEND_SLOT), (&turns, SLOT)] {
            assert_eq!(slot_for(seating.way), slot);
        }
    }

    #[test]
    fn seats_that_cant_be_served_are_refused() {
        let friend = || Source::Friend(Arc::default());
        assert!(start(Vec::new()).is_err());
        assert!(start(vec![(1, friend()), (1, friend())]).is_err());
        assert!(start(vec![(4, friend())]).is_err());
        assert!(start(vec![(0, Source::Keyboard(keyboard())), (1, Source::Keyboard(keyboard()))]).is_err());
        assert_eq!((port(0), port(1)), (None, None));
    }

    #[test]
    fn the_cursor_rests_only_on_omoios_window_and_never_mid_click() {
        assert!(may_rest(false, 0, true));
        assert!(!may_rest(false, 0, false), "Windows doesn't show Omoio's window there yet");
        assert!(!may_rest(false, 0b01, true), "the left button went down in Cemu's window");
        assert!(!may_rest(false, 0b10, true), "and the right one");
        assert!(may_rest(false, 0b100, true), "Cemu doesn't read the middle button");
        assert!(may_rest(true, 0b01, true), "already resting, a click lands on Omoio's window");
        assert!(!may_rest(true, 0, false));
    }

    #[test]
    fn the_cursor_rests_in_the_middle_of_the_game() {
        let game = RECT { left: 212, top: 40, right: 1912, bottom: 1000 };
        assert_eq!(middle(&game), POINT { x: 1062, y: 520 });
        let tiny = RECT { left: 5, top: 5, right: 6, bottom: 6 };
        assert_eq!(middle(&tiny), POINT { x: 5, y: 5 }, "still inside");
    }

    #[test]
    fn cemus_requests_are_read() {
        assert_eq!(read_request(&cemu_asks(0x100000, &[])), Some(Request::Version));
        let ports = cemu_asks(0x100001, &[4, 0, 0, 0, 0, 1, 2, 3]);
        assert_eq!(read_request(&ports), Some(Request::Ports(vec![0, 1, 2, 3])));
        let data = cemu_asks(0x100002, &[1, 0, 0, 0, 0, 0, 0, 0]);
        assert_eq!(read_request(&data), Some(Request::Data(Some(0))));
        let one = cemu_asks(0x100002, &[1, 3, 0, 0, 0, 0, 0, 0]);
        assert_eq!(read_request(&one), Some(Request::Data(Some(3))));
        let every = cemu_asks(0x100002, &[0, 3, 0, 0, 0, 0, 0, 0]);
        assert_eq!(read_request(&every), Some(Request::Data(None)));
        let by_address = cemu_asks(0x100002, &[2, 0, 1, 2, 3, 4, 5, 6]);
        assert_eq!(read_request(&by_address), None, "Omoio's pads have no address");
        assert_eq!(read_request(&cemu_asks(0x100002, &[1, 0])), None, "cut short");
        let mut broken = data.clone();
        broken[22] ^= 1;
        assert_eq!(read_request(&broken), None, "a wrong CRC");
        assert_eq!(read_request(&data_answer(1, 0, 1, &PadState::rest(), 0)), None, "a server's packet");
        assert_eq!(read_request(&data[..10]), None);
    }
}
