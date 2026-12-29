//! The friend's pad in a PS3 game: an Xbox 360 pad that isn't there, plugged
//! in through ViGEmBus (pad_driver.rs) and read by RPCS3 like any other.
//!
//! Everything about the driver is from its makers' source at v1.22.0,
//! `sys/` and `include/ViGEm/` (read 23 December 2026), and holds for
//! 1.17.333 as well:
//!
//! - A pad belongs to the handle it was plugged in through, and goes when
//!   that is closed (`Bus_FileClose`, Driver.cpp). Windows closes it when
//!   Omoio dies, however it does, so no pad is left behind.
//! - A pad has to be ready before it is used or taken out again. Asked to
//!   wait for that, the driver gives up after a second
//!   (`WaitDeviceReadyCompletionWorkerRoutine`, EmulationTargetPDO.cpp).
//! - Which of Windows' four XInput slots a pad got can't be asked. The call
//!   for it never fills it in (`Bus_XusbGetUserIndexHandler`, Queue.cpp), and
//!   the light the driver tells of is only the first one Windows' own driver
//!   gave the pad (`UsbBulkOrInterruptTransfer`, XusbPdo.cpp, keeps commands 2
//!   to 5). XInput gives a pad whose light says a taken slot the lowest free
//!   one, and then sends command 6 to 9, which ViGEmBus passes over
//!   (`ProcessEnumeratedDevice` in OpenXinput, which rebuilds xinput1_4.dll).
//!   With an Xbox pad on Bluetooth in slot 1 the light said 1 too, 33 times
//!   of 33, while the pad came and went in 2 (a player's log, 24 December
//!   2026). So the pad is known by the slot that follows what is sent to it.
//! - A state is refused when Windows hasn't asked the pad for one since the
//!   last, and is lost then (`SubmitReportImpl`, XusbPdo.cpp). One that is
//!   the same as the last does nothing. So each is sent until it is taken.
//!
//! Every program on this PC hears this pad, Steam and Windows' own menus as
//! well, so it is at rest unless the game's window is in front.
//!
//! Waking Windows from sleep with a pad in has crashed it, and nobody will
//! mend that (ViGEmBus issue 160), so the pad is out while Windows sleeps.

use super::capture::go_first;
use super::{Running, Seating};
use crate::core::coop::xbox_report::report;
use crate::core::pad_state::PadState;
use crate::dsu::{self, Feed, Source};
use crate::pad_driver::{self, call};
use crate::{omoio_log, pads};
use std::fs::File;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};
use tauri::AppHandle;
use windows::core::HRESULT;
use windows::Win32::Foundation::ERROR_INVALID_PARAMETER;

const FOUR_IN: &str =
    "Four controllers are plugged in, and Windows takes no more. Unplug one, then start the game again.";
const NO_DRIVER: &str =
    "The driver for your friend's controller doesn't answer. Restart Windows, then start the game again.";
const NOT_IN: &str =
    "Windows didn't get your friend's controller ready. Start the game again. If that doesn't help, restart Windows.";

const PLUG_IN: u32 = call(0x801, 2);
const UNPLUG: u32 = call(0x802, 2);
const WAIT_READY: u32 = call(0x804, 2);
const LIGHTS: u32 = call(0xA01, 3);
const SEND: u32 = call(0xA02, 2);

/// XInput has this many slots.
const SLOTS: usize = 4;

/// How long Windows gets to make the pad. It took well under a second here.
/// The first one ever on a PC may take longer, which is a guess.
const READY_WITHIN: Duration = Duration::from_secs(5);

/// How long the pad's light, a state sent and a pad taken out each get to
/// show.
const SHOWS_WITHIN: Duration = Duration::from_secs(1);

/// How long one call gets that the driver answers at once.
const ANSWERS_WITHIN: Duration = Duration::from_millis(500);

/// After a sleep the pad is plugged in again once the others are back. How
/// often that is looked at, how long is waited after a try that came to
/// nothing, and how long until the host is told that it isn't in yet.
const LOOKS_EVERY: Duration = Duration::from_secs(1);
const TRIES_AGAIN: Duration = Duration::from_secs(5);
const LATE_AFTER: Duration = Duration::from_secs(20);

/// How often the pad's state is sent, as the pad server does (dsu.rs).
const EVERY: Duration = Duration::from_millis(4);

/// How long the pad gets to be told from the others.
const FOUND_WITHIN: Duration = Duration::from_secs(3);

/// Pulls on the left trigger to know the pad by. All are less than Windows
/// takes for a pull (`XINPUT_GAMEPAD_TRIGGER_THRESHOLD` is 30), so no program
/// does anything on them. Up and down again, so that a host who pulls their
/// own trigger just then isn't taken for the friend.
const PULLS: [u8; 3] = [11, 23, 17];

/// How far the left trigger is pulled in each slot, `None` with no pad in it.
type Triggers = [Option<u8>; SLOTS];

/// The pad as it is plugged in, out again when this is dropped.
struct Plug {
    bus: File,
    serial: u32,
}

impl Plug {
    /// Plugs a pad in and waits until Windows has made it.
    fn plug_in(bus: File) -> Result<Plug, String> {
        let taken = HRESULT::from_win32(ERROR_INVALID_PARAMETER.0);
        // The first number no other program's pad has, tried from 1 as the
        // makers' own library does (`vigem_target_add`, ViGEmClient.cpp).
        for serial in 1..=64 {
            // `VIGEM_PLUGIN_TARGET`: its size, the number, 0 for an Xbox 360
            // pad, and no ids of our own.
            let question = bytes([16, serial, 0, 0]);
            match pad_driver::ask(&bus, PLUG_IN, &question, &mut [], ANSWERS_WITHIN) {
                Ok(()) => {
                    let plug = Plug { bus, serial };
                    return plug.wait_ready().map(|()| plug);
                }
                Err(error) if error.code() == taken => {}
                Err(error) => return Err(failed("couldn't be plugged in", error)),
            }
        }
        Err(failed("couldn't be plugged in", "every number is taken"))
    }

    fn wait_ready(&self) -> Result<(), String> {
        let until = Instant::now() + READY_WITHIN;
        loop {
            let asked = pad_driver::ask(&self.bus, WAIT_READY, &bytes([8, self.serial]), &mut [], READY_WITHIN);
            match asked {
                Ok(()) => return Ok(()),
                // A driver from before 1.17 has no such call. Its pad is
                // taken once its light is on.
                Err(error) if error.code() == HRESULT::from_win32(ERROR_INVALID_PARAMETER.0) => return Ok(()),
                Err(error) if Instant::now() >= until => return Err(failed("wasn't ready", error)),
                Err(_) => std::thread::sleep(Duration::from_millis(20)),
            }
        }
    }

    /// The slot whose light Windows' driver put on first, which may not be the
    /// one the pad is in. The driver kept what Windows has told the pad since
    /// it was plugged in, and answers with that first.
    fn light(&self) -> Option<usize> {
        let until = Instant::now() + SHOWS_WITHIN;
        while let Some(left) = until.checked_duration_since(Instant::now()).filter(|left| !left.is_zero()) {
            // `XUSB_REQUEST_NOTIFICATION`: its size, the number, then the two
            // motors and the light, a byte each, and one to fill it up.
            let mut answer = [0; 12];
            pad_driver::ask(&self.bus, LIGHTS, &bytes([12, self.serial, 0]), &mut answer, left).ok()?;
            let [.., light, _] = answer;
            // 255 until Windows has given it a slot.
            if usize::from(light) < SLOTS {
                return Some(usize::from(light));
            }
        }
        None
    }

    /// Whether the driver took this state.
    fn send(&self, state: &PadState) -> bool {
        // `XUSB_SUBMIT_REPORT`: its size, the number, then the state.
        let mut question = [0; 20];
        let sent = report(state);
        question.iter_mut().zip(bytes([20, self.serial]).into_iter().chain(sent)).for_each(|(to, from)| *to = from);
        pad_driver::ask(&self.bus, SEND, &question, &mut [], ANSWERS_WITHIN).is_ok()
    }

    fn send_until_taken(&self, state: &PadState) -> bool {
        shows(|| self.send(state))
    }

    /// The slot this pad is in, or what every slot showed if that can't be
    /// told.
    fn find(&self) -> Result<usize, String> {
        let pull = |pull| self.send_until_taken(&PadState { triggers: [pull, 0], ..PadState::rest() });
        let found = following(pull, left_triggers, FOUND_WITHIN);
        if self.send_until_taken(&PadState::rest()) { found } else { Err("it couldn't be put to rest".to_string()) }
    }
}

impl Drop for Plug {
    fn drop(&mut self) {
        // Closing the driver, which comes next, takes the pad out as well.
        let _ = pad_driver::ask(&self.bus, UNPLUG, &bytes([8, self.serial]), &mut [], ANSWERS_WITHIN);
    }
}

/// The slot kept apart from this PC's own pads (`pads::keep_apart`), given
/// back when this is dropped, once the pad has left it.
struct Slot(usize);

impl Slot {
    fn keep(slot: usize) -> Slot {
        pads::keep_apart(Some(slot));
        Slot(slot)
    }

    /// The pad turned out to be in `slot`.
    fn correct(&mut self, slot: usize) {
        pads::keep_apart(Some(slot));
        self.0 = slot;
    }
}

impl Drop for Slot {
    fn drop(&mut self) {
        // A pad of the host's may be in it by then, which is as good.
        shows(|| left_triggers().get(self.0).copied().flatten().is_none());
        pads::keep_apart(None);
    }
}

/// A pad that is in, and known to be in this slot. Its parts go in this
/// order, so the pad is out before its slot is given back.
struct Pad {
    plug: Plug,
    slot: Slot,
    /// The slots that had a pad in them when this one was plugged in.
    beside: [bool; SLOTS],
}

impl Pad {
    fn plug_in() -> Result<Pad, String> {
        let beside = in_use();
        if beside.iter().all(|&taken| taken) {
            return Err(FOUR_IN.to_string());
        }
        let bus = pad_driver::open().ok_or_else(|| {
            omoio_log::line("The friend's controller: the driver doesn't answer");
            NO_DRIVER.to_string()
        })?;
        let plug = Plug::plug_in(bus)?;
        let light = plug.light();
        // From here on, before it does anything: it is the friend's.
        let mut pad = Pad { plug, slot: Slot::keep(likely(light, beside)), beside };
        let knew = format!("its light says {}, in use before it came: {}", number(light), numbers(beside));
        let slot = pad.plug.find().map_err(|why| failed("can't be told from the others", format!("{why}; {knew}")))?;
        pad.slot.correct(slot);
        omoio_log::line(&format!("The friend's controller is in, in slot {}; {knew}", slot + 1));
        Ok(pad)
    }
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
pub enum Out {
    /// The PC slept, and the pad waits for its slot to be free again.
    NotBack,
    /// The driver takes nothing for it any more.
    Gone,
}

impl XboxPad {
    /// Plugs the pad in for the game about to start, with `seating` the
    /// friend in it. Before `controllers::before_launch`, which then gives
    /// RPCS3 the friend on this pad, and after the last game has ended. An
    /// error is for the host to read, and no pad is in then. Can take a few
    /// seconds, so never on the window's thread.
    pub fn for_game(app: &AppHandle, title_id: &str, seating: &Seating) -> Result<XboxPad, String> {
        let players = crate::controllers::about_to_play(app, title_id);
        // RPCS3 reads the host's own pads and keyboard itself, so there is
        // one seat, the friend's or the one that is passed.
        let seat = dsu::seats(&players, Some(seating), None).pop();
        let (_, source) = seat.ok_or_else(|| failed("has no seat", "nobody plays on it"))?;
        XboxPad::plug_in(source)
    }

    /// Plugs the pad in for the game that runs as `pid`, where its player 2
    /// waits on `slot`. In any other it would be somebody else, so it is out
    /// again. The pad is at rest until it knows which game it is for
    /// (`dsu::in_game`), which a game that starts says itself.
    pub fn for_running(seating: &Seating, slot: usize, pid: u32) -> Result<XboxPad, String> {
        let seat = dsu::seats(&[], Some(seating), None).pop();
        let (_, source) = seat.ok_or_else(|| failed("has no seat", "nobody plays on it"))?;
        let pad = XboxPad::plug_in(source)?;
        dsu::follow(pid);
        match pads::apart() {
            Some(got) if got == slot => Ok(pad),
            got => Err(failed("isn't where player 2 waits", number(got))),
        }
    }

    /// Whether a pad plugged in now lands in `slot`. Windows seems to choose
    /// from the lowest up.
    pub fn would_land_in(slot: usize) -> bool {
        in_use().iter().position(|&taken| !taken) == Some(slot)
    }

    fn plug_in(source: Source) -> Result<XboxPad, String> {
        if pads::apart().is_some() {
            return Err(failed("couldn't be plugged in", "the last one is still in"));
        }
        hear_of_sleep();
        let pad = Pad::plug_in()?;
        let feed = Feed::start(source).map_err(|why| failed("can't be played", why))?;
        let out = Arc::new(Mutex::new(None));
        let says = out.clone();
        let playing = Running::start(move |stop| play(pad, feed, stop, |now| *super::hold(&says) = now));
        Ok(XboxPad { out, playing })
    }

    /// Why the pad isn't in the game now, `None` while it is.
    pub fn out(&self) -> Option<Out> {
        *super::hold(&self.out)
    }
}

/// Plays `feed` on `pad` until `stop`, or until the pad has gone for good.
/// `says` hears each time the pad is out for longer than a moment, or back.
fn play(pad: Pad, mut feed: Feed, stop: &AtomicBool, says: impl Fn(Option<Out>)) {
    go_first();
    let (slot, beside) = (pad.slot.0, pad.beside);
    let mut pad = Some(pad);
    let mut comes_back = ComesBack::new(slot, beside, Instant::now());
    let mut last = Instant::now();
    let mut taken_at = last;
    // Whether each is written down, for a report of a friend the game doesn't
    // hear. That the driver took a press doesn't say that RPCS3 read it.
    let mut noted = [false; 2];
    let mut note = |at: usize, what: &str| {
        if noted.get_mut(at).is_some_and(|noted| !std::mem::replace(noted, true)) {
            omoio_log::line(&format!("The friend's controller: {what}"));
        }
    };
    while !stop.load(Ordering::Relaxed) {
        if ASLEEP.load(Ordering::SeqCst) {
            pad = None;
            comes_back = ComesBack::new(slot, beside, Instant::now());
            std::thread::sleep(Duration::from_millis(20));
            continue;
        }
        let Some(plugged) = &pad else {
            if comes_back.may(Instant::now(), in_use) {
                pad = again(slot);
            }
            if pad.is_some() {
                says(None);
            } else {
                if comes_back.is_late(Instant::now()) {
                    says(Some(Out::NotBack));
                }
                std::thread::sleep(Duration::from_millis(20));
            }
            last = Instant::now();
            taken_at = last;
            continue;
        };
        let now = Instant::now();
        let state = feed.step(now, now.saturating_duration_since(last).as_secs_f32());
        last = now;
        let in_game = dsu::in_game();
        if state.is_pressed() && !in_game {
            note(0, "a press on it was held back, since the game isn't in front");
        }
        let state = if in_game { state } else { PadState::rest() };
        if plugged.plug.send(&state) {
            taken_at = now;
            if state.is_pressed() {
                note(1, "a press on it went to the driver");
            }
        } else if now.saturating_duration_since(taken_at) > SHOWS_WITHIN {
            omoio_log::line("The friend's controller has gone: the driver takes nothing for it");
            says(Some(Out::Gone));
            return;
        }
        std::thread::sleep(EVERY);
    }
    if let Some(pad) = &pad {
        pad.plug.send_until_taken(&PadState::rest());
    }
}

/// When the pad is plugged in again after a sleep.
struct ComesBack {
    slot: usize,
    beside: [bool; SLOTS],
    woke: Instant,
    looks: Instant,
}

impl ComesBack {
    fn new(slot: usize, beside: [bool; SLOTS], woke: Instant) -> ComesBack {
        ComesBack { slot, beside, woke, looks: woke }
    }

    /// Whether to try now. Not before the pads that were in then are in
    /// again: a wireless one takes a while to wake, and until it has, its
    /// slot is free for the friend's pad to land in, which Windows seems to
    /// choose from the lowest up.
    fn may(&mut self, now: Instant, in_use: impl Fn() -> [bool; SLOTS]) -> bool {
        if now < self.looks {
            return false;
        }
        let ready = in_use().into_iter().zip(self.beside).enumerate().all(|(at, (taken, before))| {
            if at == self.slot { !taken } else { taken || !before }
        });
        self.looks = now + if ready { TRIES_AGAIN } else { LOOKS_EVERY };
        ready
    }

    fn is_late(&self, now: Instant) -> bool {
        now.saturating_duration_since(self.woke) >= LATE_AFTER
    }
}

/// The pad plugged in again after a sleep. RPCS3 was told its slot as the
/// game started, so one that lands in another is taken out again.
fn again(slot: usize) -> Option<Pad> {
    let pad = Pad::plug_in().ok()?;
    if pad.slot.0 != slot {
        omoio_log::line(&format!("The friend's controller is out again: it belongs in slot {}", slot + 1));
        return None;
    }
    Some(pad)
}

/// From when Windows says it is about to sleep until it has woken.
static ASLEEP: AtomicBool = AtomicBool::new(false);

/// Has Windows say when it is about to sleep, from now until Omoio ends.
fn hear_of_sleep() {
    use windows::Win32::Foundation::{ERROR_SUCCESS, HANDLE};
    use windows::Win32::System::Power::{PowerRegisterSuspendResumeNotification, DEVICE_NOTIFY_SUBSCRIBE_PARAMETERS};
    use windows::Win32::UI::WindowsAndMessaging::DEVICE_NOTIFY_CALLBACK;

    static ASKED: OnceLock<()> = OnceLock::new();
    ASKED.get_or_init(|| {
        let how = DEVICE_NOTIFY_SUBSCRIBE_PARAMETERS { Callback: Some(on_power), Context: std::ptr::null_mut() };
        let mut registration = std::ptr::null_mut();
        // With DEVICE_NOTIFY_CALLBACK the handle asked for is this struct,
        // read during the call. The function it names is there for good.
        let asked = unsafe {
            let how = HANDLE(std::ptr::from_ref(&how).cast_mut().cast());
            PowerRegisterSuspendResumeNotification(DEVICE_NOTIFY_CALLBACK, how, &mut registration)
        };
        if asked != ERROR_SUCCESS {
            omoio_log::line(&format!("Windows won't say when it goes to sleep: {asked:?}"));
        }
    });
}

unsafe extern "system" fn on_power(
    _context: *const core::ffi::c_void,
    what: u32,
    _setting: *const core::ffi::c_void,
) -> u32 {
    use windows::Win32::UI::WindowsAndMessaging::{PBT_APMRESUMEAUTOMATIC, PBT_APMSUSPEND};
    match what {
        PBT_APMSUSPEND => {
            ASLEEP.store(true, Ordering::SeqCst);
            // Windows waits for this to return, two seconds at most.
            shows(|| pads::apart().is_none());
        }
        // Sent at every waking, whatever woke it.
        PBT_APMRESUMEAUTOMATIC => ASLEEP.store(false, Ordering::SeqCst),
        _ => {}
    }
    0
}

/// How far the left trigger is pulled in each of XInput's slots, `None` for
/// one with no pad in it.
fn left_triggers() -> Triggers {
    use windows::Win32::UI::Input::XboxController::{XInputGetState, XINPUT_STATE};
    [0, 1, 2, 3].map(|slot| {
        let mut state = XINPUT_STATE::default();
        // Fills in the struct handed over. Zero means a pad answered.
        (unsafe { XInputGetState(slot, &mut state) } == 0).then_some(state.Gamepad.bLeftTrigger)
    })
}

/// Which of XInput's slots have a pad in them.
fn in_use() -> [bool; SLOTS] {
    left_triggers().map(|pad| pad.is_some())
}

/// The slot to keep apart until the pad is known: the light's, unless a pad
/// of the host's was there already, and then the lowest free one, as XInput
/// picks. The host's own is never the one kept from them.
fn likely(light: Option<usize>, beside: [bool; SLOTS]) -> usize {
    let free = |slot: &usize| beside.get(*slot) == Some(&false);
    light.filter(free).or_else(|| (0..SLOTS).find(free)).unwrap_or_default()
}

/// Sends `PULLS` until one slot, and no other, has followed them all. An
/// error is what the slots showed the last time.
fn following(send: impl Fn(u8) -> bool, read: impl Fn() -> Triggers, within: Duration) -> Result<usize, String> {
    let until = Instant::now() + within;
    loop {
        let seen = PULLS.map(|pull| {
            let before = read();
            let mut after = before;
            let taken = send(pull);
            if taken {
                shows(|| {
                    after = read();
                    after.iter().zip(before).any(|(now, was)| *now == Some(pull) && was != Some(pull))
                });
            }
            (taken, before, after)
        });
        if let Some(slot) = the_one(&seen.map(|(_, before, after)| (before, after))) {
            return Ok(slot);
        }
        if Instant::now() >= until {
            let round = PULLS.iter().zip(seen).map(|(pull, (taken, _, after))| {
                format!("{pull} {} and showed {after:?}", if taken { "was taken" } else { "wasn't taken" })
            });
            return Err(round.collect::<Vec<_>>().join(", "));
        }
    }
}

/// The only slot that came to show each of `PULLS` as it was sent, from what
/// all showed before and after each.
fn the_one(seen: &[(Triggers, Triggers); PULLS.len()]) -> Option<usize> {
    let followed = |at: usize| {
        seen.iter().zip(PULLS).all(|((before, after), pull)| {
            let shown = |triggers: &Triggers| triggers.get(at).copied().flatten() == Some(pull);
            !shown(before) && shown(after)
        })
    };
    let mut all = (0..SLOTS).filter(|&at| followed(at));
    all.next().filter(|_| all.next().is_none())
}

/// A slot as the log has it, counted from one.
fn number(slot: Option<usize>) -> String {
    slot.map_or("nothing".to_string(), |slot| (slot + 1).to_string())
}

fn numbers(slots: [bool; SLOTS]) -> String {
    let taken: Vec<String> = slots.iter().zip(1..).filter(|(taken, _)| **taken).map(|(_, at): (_, usize)| at.to_string()).collect();
    if taken.is_empty() { "none".to_string() } else { taken.join(", ") }
}

/// Whether `what` comes true within `SHOWS_WITHIN`.
fn shows(mut what: impl FnMut() -> bool) -> bool {
    let until = Instant::now() + SHOWS_WITHIN;
    loop {
        if what() {
            return true;
        }
        if Instant::now() >= until {
            return false;
        }
        std::thread::sleep(Duration::from_millis(2));
    }
}

/// The driver's structs are 32-bit numbers one after another.
fn bytes<const N: usize>(numbers: [u32; N]) -> Vec<u8> {
    numbers.iter().flat_map(|number| number.to_le_bytes()).collect()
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
    use crate::core::coop::pad::{write, FriendPad};
    use std::sync::Arc;
    use std::io::{BufRead, BufReader};
    use std::process::{Child, Command, Stdio};

    /// What the slots show from one pull to the next, starting at rest.
    fn rounds(shown: [Triggers; 4]) -> [(Triggers, Triggers); 3] {
        [(shown[0], shown[1]), (shown[1], shown[2]), (shown[2], shown[3])]
    }

    #[test]
    fn the_friends_pad_is_the_only_one_that_follows_every_pull() {
        let [low, high, mid] = PULLS.map(Some);
        let away = None;
        let rest = Some(0);
        let host_first = [[rest, rest, away, away], [rest, low, away, away], [rest, high, away, away], [rest, mid, away, away]];
        assert_eq!(the_one(&rounds(host_first)), Some(1));
        let no_other = [[rest, away, away, away], [low, away, away, away], [high, away, away, away], [mid, away, away, away]];
        assert_eq!(the_one(&rounds(no_other)), Some(0), "the host's is a PlayStation pad, which XInput hasn't got");
        let worn = [[low, rest, away, away], [low, low, away, away], [low, high, away, away], [low, mid, away, away]];
        assert_eq!(the_one(&rounds(worn)), Some(1), "the host's worn trigger rests there");
        let arrives = [[rest, away, away, away], [rest, away, low, away], [rest, rest, high, away], [rest, rest, mid, away]];
        assert_eq!(the_one(&rounds(arrives)), Some(2), "the host's second came in between");
        let pulled = [[rest, away, away, away], [low, away, away, away], [high, away, away, away], [Some(40), away, away, away]];
        assert_eq!(the_one(&rounds(pulled)), None, "the host pulls their own");
        let two = [[rest, rest, away, away], [low, low, away, away], [high, high, away, away], [mid, mid, away, away]];
        assert_eq!(the_one(&rounds(two)), None, "two follow");
        let leaves = [[rest, rest, away, away], [rest, low, away, away], [rest, away, away, away], [rest, away, away, away]];
        assert_eq!(the_one(&rounds(leaves)), None, "it went away");
    }

    #[test]
    fn a_pad_that_shows_late_is_found_and_a_copied_one_is_not() {
        use std::cell::Cell;
        let host = Some(0);
        let (sent, looks) = (Cell::new(0), Cell::new(0));
        let send = |pull| {
            sent.set(pull);
            true
        };
        let late = || {
            looks.set(looks.get() + 1);
            [host, (looks.get() > 20).then_some(sent.get()), None, None]
        };
        assert_eq!(following(send, late, FOUND_WITHIN), Ok(1));
        let copied = || [host, Some(sent.get()), Some(sent.get()), None];
        let why = following(send, copied, Duration::ZERO).unwrap_err();
        assert!(why.starts_with("11 was taken and showed [Some(0), Some(11), Some(11), None]"), "{why}");
        assert!(following(|_| false, || [host, None, None, None], Duration::ZERO).unwrap_err().contains("wasn't taken"));
    }

    #[test]
    fn the_hosts_slot_is_never_the_one_kept_for_the_friend() {
        let alone = [true, false, false, false];
        assert_eq!(likely(Some(0), alone), 1, "the light says the host's own, as with a pad on Bluetooth");
        assert_eq!(likely(Some(1), alone), 1, "the light is right");
        assert_eq!(likely(Some(0), [false; SLOTS]), 0, "the host's is a PlayStation pad, or none");
        assert_eq!(likely(None, [true, true, false, false]), 2);
        assert_eq!((number(Some(0)), numbers(alone), numbers([false; SLOTS])), ("1".into(), "1".into(), "none".into()));
    }

    #[test]
    fn after_a_sleep_the_pad_waits_for_the_others_and_tries_until_it_is_in() {
        let woke = Instant::now();
        let at = |ms| woke + Duration::from_millis(ms);
        let (host_out, host_in) = ([false; SLOTS], [true, false, false, false]);
        let mut back = ComesBack::new(1, host_in, woke);
        assert!(!back.may(at(0), || host_out), "it would land in the host's slot");
        assert!(!back.may(at(500), || panic!("asking after empty slots takes Windows a while")));
        assert!(!back.may(at(90_000), || host_out), "however long it takes");
        assert!(back.may(at(91_000), || host_in));
        // Plugging it in failed, or it landed elsewhere.
        assert!(!back.may(at(92_000), || host_in));
        assert!(back.may(at(96_000), || host_in));
        assert!(!back.may(at(101_000), || [true, true, false, false]), "another has its slot");
        assert!(back.may(at(102_000), || [true, false, true, false]), "one more is no hindrance");

        assert!(!back.is_late(at(19_999)) && back.is_late(at(20_000)));
        assert!(ComesBack::new(0, host_out, woke).may(at(0), || host_out), "nothing to wait for");
    }

    #[test]
    fn the_calls_are_numbered_as_the_makers_number_them() {
        // `CTL_CODE` in Windows' own header, worked out by hand.
        assert_eq!([PLUG_IN, UNPLUG, WAIT_READY], [0x2A_A004, 0x2A_A008, 0x2A_A010]);
        assert_eq!([LIGHTS, SEND], [0x2A_E804, 0x2A_A808]);
        assert_eq!(bytes([16, 1, 0, 0]).len(), 16);
    }

    /// A pad is heard by every program, so none is plugged in while one that
    /// plays games is open.
    fn nothing_is_playing() {
        let running = Command::new("tasklist").args(["/fo", "csv", "/nh"]).output().unwrap().stdout;
        let running = String::from_utf8_lossy(&running).to_lowercase();
        for name in ["rpcs3", "cemu", "dolphin", "azahar", "omoio.exe"] {
            assert!(!running.contains(&format!("\"{name}")), "{name} is running");
        }
    }

    /// Whether the slots are as they were before within three seconds.
    fn back_to(before: [bool; SLOTS]) -> bool {
        (0..3).any(|_| shows(|| in_use() == before))
    }

    /// Plugs in the friend's pad and another at the same moment, as when the
    /// host switches one on, so it needs two free slots. Nothing is pressed
    /// that another program would act on: clicking a stick, and sticks and
    /// triggers moved less than counts.
    #[test]
    #[ignore = "plugs in two pads for a few seconds, through ViGEmBus"]
    fn the_pad_is_known_from_another_that_comes_at_the_same_moment_and_goes_again() {
        use windows::Win32::UI::Input::XboxController::{XInputGetState, XINPUT_STATE};
        nothing_is_playing();
        let before = in_use();
        let hosts = std::thread::spawn(|| Plug::plug_in(pad_driver::open().unwrap()).unwrap());
        let started = Instant::now();
        let pad = Pad::plug_in().unwrap();
        println!("\nin slot {} after {:?}", pad.slot.0 + 1, started.elapsed());
        let hosts = hosts.join().unwrap();
        let slot = pad.slot.0;
        assert_ne!(hosts.light(), Some(slot));
        assert!(!before[slot]);
        assert_eq!(pads::apart(), Some(slot));
        assert!(!pads::connected().iter().any(|pad| *pad == pads::xinput_slot(slot)));

        let state = PadState { buttons: 1 << 1, sticks: [140, 120, 118, 138], triggers: [9, 17], ..PadState::rest() };
        assert!(pad.plug.send_until_taken(&state));
        assert!(shows(|| left_triggers()[slot] == Some(9)));
        let mut seen = XINPUT_STATE::default();
        assert_eq!(unsafe { XInputGetState(slot as u32, &mut seen) }, 0);
        let seen = seen.Gamepad;
        assert_eq!((seen.wButtons.0, seen.bLeftTrigger, seen.bRightTrigger), (0x0040, 9, 17));
        assert!(seen.sThumbLX > 0 && seen.sThumbLY < 0 && seen.sThumbRX < 0 && seen.sThumbRY > 0, "{seen:?}");
        let leaving = Instant::now();
        drop(pad);
        println!("out after {:?}", leaving.elapsed());
        assert_eq!(pads::apart(), None);
        drop(hosts);
        assert!(back_to(before), "{:?}, and {before:?} before", in_use());

        // Whole, with a friend who holds a button while no game is in front,
        // and through a sleep.
        let friend = Arc::new(FriendPad::default());
        let started = Instant::now();
        let whole = XboxPad::plug_in(Source::Friend(friend.clone())).unwrap();
        println!("in and played after {:?}", started.elapsed());
        let slot = pads::apart().unwrap();
        assert!(XboxPad::plug_in(Source::Friend(friend.clone())).is_err(), "one at a time");
        friend.hear(&write(&PadState { triggers: [25, 0], ..PadState::rest() }, false, 1), Instant::now());
        std::thread::sleep(Duration::from_millis(100));
        assert_eq!(left_triggers()[slot], Some(0));
        let asleep = Instant::now();
        unsafe { on_power(std::ptr::null(), 4, std::ptr::null()) };
        println!("out for a sleep after {:?}", asleep.elapsed());
        assert_eq!(pads::apart(), None);
        assert!(back_to(before));
        unsafe { on_power(std::ptr::null(), 18, std::ptr::null()) };
        let awake = Instant::now();
        assert!((0..3).any(|_| shows(|| pads::apart() == Some(slot))));
        println!("back after {:?}", awake.elapsed());
        assert_eq!(whole.out(), None);
        let leaving = Instant::now();
        drop(whole);
        println!("stopped and out after {:?}", leaving.elapsed());
        assert_eq!(pads::apart(), None);
        assert!(back_to(before));
    }

    const HOLD: &str = "OMOIO_TEST_HOLDS_A_PAD";

    struct Killed(Child);

    impl Drop for Killed {
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }

    #[test]
    #[ignore = "plugs in a pad for a few seconds, through ViGEmBus"]
    fn a_pad_goes_when_omoio_is_killed() {
        if std::env::var_os(HOLD).is_some() {
            let pad = Pad::plug_in().unwrap();
            println!("\nheld in {}", pad.slot.0);
            // Killed long before this. It ends by itself if not.
            std::thread::sleep(Duration::from_secs(10));
            return;
        }
        nothing_is_playing();
        let before = in_use();
        let name = "coop::xbox_pad::tests::a_pad_goes_when_omoio_is_killed";
        let mut child = Killed(
            Command::new(std::env::current_exe().unwrap())
                .args([name, "--exact", "--ignored", "--nocapture"])
                .env(HOLD, "1")
                .stdout(Stdio::piped())
                .spawn()
                .unwrap(),
        );
        let said = BufReader::new(child.0.stdout.take().unwrap()).lines().map_while(Result::ok);
        let slot: usize = said.filter_map(|line| line.strip_prefix("held in ")?.parse().ok()).next().expect("no pad");
        assert!(!before[slot] && in_use()[slot]);
        let killed = Instant::now();
        drop(child);
        assert!(back_to(before), "{:?}, and {before:?} before", in_use());
        println!("slot {} empty {:?} after the kill", slot + 1, killed.elapsed());
    }
}
