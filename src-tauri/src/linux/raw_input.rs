//! Reads the keyboard and mouse while another program, Cemu, is in front, for
//! the pad Omoio plays a keyboard-and-mouse player through (dsu.rs), as the
//! Windows file of this name does.
//!
//! X11 tells anyone who asks of every key and mouse report ("XI_RawKeyPress" and
//! the others, XI2proto.txt in xorgproto). Under Wayland that is XWayland, which
//! hears only while one of the programs on it is in front, as the emulators
//! are (x11.rs). Keys come by where they sit: X11's number for one is Linux's
//! and eight, and Linux's is the scan code of core/keys.rs but for the keys in
//! `EXTENDED`.

use crate::keyboard_pad::Snapshot;
use crate::linux::POINT;
use std::os::raw::c_int;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;
use x11_dl::xinput2::{self as xi, XInput2};
use x11_dl::xlib::{self, Xlib};

/// Linux's codes (input-event-codes.h) of the keys whose scan code is another.
pub const EXTENDED: [(u32, u16); 11] = [
    (96, 0xE01C),
    (98, 0xE035),
    (102, 0xE047),
    (103, 0xE048),
    (104, 0xE049),
    (105, 0xE04B),
    (106, 0xE04D),
    (107, 0xE04F),
    (108, 0xE050),
    (109, 0xE051),
    (111, 0xE053),
];

fn scan_code(x11: c_int) -> Option<u16> {
    let linux = u32::try_from(x11 - 8).ok()?;
    let extended = EXTENDED.iter().find(|(code, _)| *code == linux).map(|(_, scan)| *scan);
    extended.or_else(|| u16::try_from(linux).ok().filter(|scan| (1..=0x58).contains(scan)))
}

static STATE: Mutex<Option<Snapshot>> = Mutex::new(None);

fn with<T>(what: impl FnOnce(&mut Snapshot) -> T) -> Option<T> {
    STATE.lock().unwrap_or_else(PoisonError::into_inner).as_mut().map(what)
}

/// What is held now, and how far the mouse moved since the last time.
pub fn take() -> Snapshot {
    with(|state| {
        let now = Snapshot { keys: state.keys.clone(), ..*state };
        (state.dx, state.dy) = (0, 0);
        now
    })
    .unwrap_or_default()
}

/// The mouse buttons held now, as in `Snapshot`.
pub fn buttons() -> u8 {
    with(|state| state.buttons).unwrap_or(0)
}

fn heard(kind: c_int, detail: c_int, moved: [f64; 2]) {
    with(|state| match kind {
        xi::XI_RawKeyPress => state.keys.extend(scan_code(detail)),
        xi::XI_RawKeyRelease => {
            scan_code(detail).map(|key| state.keys.remove(&key));
        }
        xi::XI_RawButtonPress if detail == 4 => state.wheel_up += 1,
        xi::XI_RawButtonPress if detail == 5 => state.wheel_down += 1,
        xi::XI_RawButtonPress | xi::XI_RawButtonRelease => {
            // X11 counts left, middle, right, and the two at the side from 8.
            let bit = match detail {
                1 => 1,
                3 => 2,
                2 => 4,
                8 => 8,
                9 => 16,
                _ => 0,
            };
            if kind == xi::XI_RawButtonPress { state.buttons |= bit } else { state.buttons &= !bit }
        }
        _ => {
            state.dx += moved[0].round() as i32;
            state.dy += moved[1].round() as i32;
        }
    });
}

/// The reader's thread, to be stopped.
pub struct Reader {
    going: Arc<AtomicBool>,
    thread: std::thread::JoinHandle<()>,
}

impl Reader {
    pub fn stop(self) {
        self.going.store(false, Ordering::Relaxed);
        let _ = self.thread.join();
        *STATE.lock().unwrap_or_else(PoisonError::into_inner) = None;
    }
}

/// Starts reading the keyboard and mouse.
pub fn start() -> Result<Reader, String> {
    *STATE.lock().unwrap_or_else(PoisonError::into_inner) = Some(Snapshot::default());
    let going = Arc::new(AtomicBool::new(true));
    let (ready, started) = std::sync::mpsc::channel();
    let go_on = going.clone();
    let thread = std::thread::spawn(move || {
        read(&go_on, ready);
    });
    // Without a word the thread has ended, as no X server tells it anything.
    started.recv().map_err(|_| "Omoio can't read the keyboard and mouse here. Choose a controller.".to_string())?;
    Ok(Reader { going, thread })
}

/// Listens until told to stop, and says when it is `ready`.
fn read(go_on: &AtomicBool, ready: Sender<()>) -> Option<()> {
    let (x, input) = (Xlib::open().ok()?, XInput2::open().ok()?);
    // SAFETY: the connection is this thread's own, and every pointer given
    // outlives its call. An event's data is there from XGetEventData to
    // XFreeEventData, with one value for each bit set in its mask.
    unsafe {
        let display = (x.XOpenDisplay)(std::ptr::null());
        if display.is_null() {
            return None;
        }
        // From 2.1 a game that keeps the mouse to itself doesn't keep this from
        // hearing it, and from 2.2 on touches are no longer told as clicks.
        let (mut major, mut minor) = (2, 1);
        let mut mask = [0u8; 4];
        let kinds = [xi::XI_RawKeyPress, xi::XI_RawKeyRelease, xi::XI_RawButtonPress, xi::XI_RawButtonRelease, xi::XI_RawMotion];
        for kind in kinds {
            xi::XISetMask(&mut mask, kind);
        }
        let mut wanted = xi::XIEventMask { deviceid: xi::XIAllMasterDevices, mask_len: mask.len() as c_int, mask: mask.as_mut_ptr() };
        if (input.XIQueryVersion)(display, &mut major, &mut minor) != 0
            || (input.XISelectEvents)(display, (x.XDefaultRootWindow)(display), &mut wanted, 1) != 0
        {
            (x.XCloseDisplay)(display);
            return None;
        }
        (x.XFlush)(display);
        let _ = ready.send(());
        while go_on.load(Ordering::Relaxed) {
            if (x.XPending)(display) == 0 {
                std::thread::sleep(Duration::from_millis(2));
                continue;
            }
            let mut event: xlib::XEvent = std::mem::zeroed();
            (x.XNextEvent)(display, &mut event);
            if event.get_type() != xlib::GenericEvent || (x.XGetEventData)(display, &mut event.generic_event_cookie) == 0 {
                continue;
            }
            let cookie = event.generic_event_cookie;
            if kinds.contains(&cookie.evtype) {
                let raw = &*cookie.data.cast::<xi::XIRawEvent>();
                let (mut moved, mut next) = ([0.0; 2], raw.raw_values);
                for (at, one) in moved.iter_mut().enumerate() {
                    if raw.valuators.mask_len > 0 && *raw.valuators.mask >> at & 1 != 0 {
                        *one = *next;
                        next = next.add(1);
                    }
                }
                heard(cookie.evtype, raw.detail, moved);
            }
            (x.XFreeEventData)(display, &mut event.generic_event_cookie);
        }
        (x.XCloseDisplay)(display);
    }
    Some(())
}

/// The mouse isn't kept anywhere on Linux (cursor.rs).
pub fn rest_at(_at: Option<POINT>) -> bool {
    false
}

/// Only a friend's game asks, and there are none on Linux yet.
pub fn held<'a>(_keys: impl Iterator<Item = &'a str>) -> u64 {
    0
}

/// X11's number for the key with this scan code.
pub fn x11_code(scan: u16) -> Option<u8> {
    let extended = EXTENDED.iter().find(|(_, code)| *code == scan).map(|(linux, _)| *linux);
    u8::try_from(extended.unwrap_or(u32::from(scan)) + 8).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_key_comes_back_from_x11s_number_for_it() {
        for (key, scan) in crate::core::keys::KEYS {
            assert_eq!(x11_code(scan).and_then(|code| scan_code(c_int::from(code))), Some(scan), "{key}");
        }
        assert_eq!(x11_code(0x11), Some(25), "W, as xev says");
        assert_eq!(x11_code(0xE048), Some(111), "Up, as xev says");
    }
}
