//! The Linux half of raw_input.rs: the keyboard and mouse while an emulator is
//! in front, and the few pixels the pointer rests on.
//!
//! XInput2's raw events, asked for on the root window, reach a program
//! whichever window has the keyboard, and while another program holds a grab
//! (XInput 2.2). Keys come by the kernel's evdev code, which is the X keycode
//! less 8 and says where a key sits, and are kept as core/keys.rs' set 1 scan
//! codes, so the key chosen on the Controller screen is the one that works on
//! any layout. Under Wayland, XWayland only hears keys while one of its
//! windows has the keyboard, which is the case that matters here: the game.
//!
//! The reader has a connection and a thread of its own. It also keeps an input
//! only window, which can't be seen and has an empty cursor, for the pointer
//! to rest on while the player aims.

use crate::keyboard_pad::Snapshot;
use crate::win_types::POINT;
use std::collections::HashSet;
use std::os::fd::AsRawFd;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use x11rb::connection::Connection;
use x11rb::protocol::xinput::{self, ConnectionExt as _, XIEventMask};
use x11rb::protocol::xproto::{
    ConfigureWindowAux, ConnectionExt as _, CreateWindowAux, StackMode, Window, WindowClass,
};
use x11rb::protocol::Event;
use x11rb::rust_connection::RustConnection;

/// The extended set 1 scan codes, 0xE0 in the high byte, and their evdev
/// codes (input-event-codes.h). Every other key's evdev code is its scan code.
const EXTENDED: [(u16, u16); 17] = [
    (0xE01C, 96),
    (0xE01D, 97),
    (0xE035, 98),
    (0xE037, 99),
    (0xE038, 100),
    (0xE047, 102),
    (0xE048, 103),
    (0xE049, 104),
    (0xE04B, 105),
    (0xE04D, 106),
    (0xE04F, 107),
    (0xE050, 108),
    (0xE051, 109),
    (0xE052, 110),
    (0xE053, 111),
    (0xE05B, 125),
    (0xE05C, 126),
];

/// The scan code of an evdev code, `None` for a key core/keys.rs has no place
/// for.
pub fn scan_of_evdev(code: u16) -> Option<u16> {
    match EXTENDED.iter().find(|(_, evdev)| *evdev == code) {
        Some(&(scan, _)) => Some(scan),
        None => (1..=0x58).contains(&code).then_some(code),
    }
}

/// The evdev code of a scan code.
pub fn evdev_of_scan(scan: u16) -> Option<u16> {
    match EXTENDED.iter().find(|(own, _)| *own == scan) {
        Some(&(_, evdev)) => Some(evdev),
        None => (1..=0x58).contains(&scan).then_some(scan),
    }
}

#[derive(Default)]
struct State {
    keys: HashSet<u16>,
    buttons: u8,
    wheel_up: u32,
    wheel_down: u32,
    dx: f64,
    dy: f64,
    /// The last place of each device that says where it is, such as a tablet
    /// or a virtual machine's mouse, rather than how far it moved.
    at: Vec<(u16, f64, f64)>,
}

static STATE: Mutex<Option<State>> = Mutex::new(None);

fn state() -> std::sync::MutexGuard<'static, Option<State>> {
    STATE.lock().unwrap_or_else(PoisonError::into_inner)
}

/// What is held now, and how far the mouse moved since the last time.
pub fn take() -> Snapshot {
    let mut state = state();
    let Some(state) = state.as_mut() else {
        return Snapshot::default();
    };
    // Whole counts, and what is short of one is kept for the next time.
    let (dx, dy) = (state.dx.trunc(), state.dy.trunc());
    state.dx -= dx;
    state.dy -= dy;
    Snapshot {
        keys: state.keys.clone(),
        buttons: state.buttons,
        wheel_up: state.wheel_up,
        wheel_down: state.wheel_down,
        dx: dx as i32,
        dy: dy as i32,
    }
}

/// The mouse buttons held now, 0 while nothing is read.
pub fn buttons() -> u8 {
    state().as_ref().map_or(0, |state| state.buttons)
}

/// The window the pointer rests on, while the reader runs.
struct Rest {
    conn: Arc<RustConnection>,
    root: Window,
    window: Window,
    shown: bool,
}

static REST: Mutex<Option<Rest>> = Mutex::new(None);

fn rest() -> std::sync::MutexGuard<'static, Option<Rest>> {
    REST.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The reader's thread, to be stopped.
pub struct Reader {
    stop: Arc<AtomicBool>,
    thread: std::thread::JoinHandle<()>,
}

impl Reader {
    /// Stops reading, and takes the resting window away.
    pub fn stop(self) {
        self.stop.store(true, Ordering::SeqCst);
        let _ = self.thread.join();
        *state() = None;
    }
}

/// Starts reading the keyboard and mouse.
pub fn start() -> Result<Reader, String> {
    let (conn, root) = listen().map_err(|err| format!("Couldn't read the keyboard and mouse: {err}"))?;
    let conn = Arc::new(conn);
    *state() = Some(State::default());
    *rest() = make_rest(&conn, root);
    let stop = Arc::new(AtomicBool::new(false));
    let stopped = stop.clone();
    let thread = std::thread::spawn(move || {
        while !stopped.load(Ordering::SeqCst) {
            match conn.poll_for_event() {
                Ok(Some(event)) => read(event),
                Ok(None) => wait(&conn),
                Err(_) => break,
            }
        }
        if let Some(rest) = rest().take() {
            let _ = rest.conn.destroy_window(rest.window);
            let _ = rest.conn.flush();
        }
    });
    Ok(Reader { stop, thread })
}

/// A connection of its own, signed up for raw keys, buttons and movement.
fn listen() -> Result<(RustConnection, Window), Box<dyn std::error::Error>> {
    let (conn, screen) = x11rb::connect(None)?;
    let root = conn.setup().roots.get(screen).ok_or("no screen")?.root;
    let version = conn.xinput_xi_query_version(2, 2)?.reply()?;
    if (version.major_version, version.minor_version) < (2, 1) {
        return Err("XInput 2.1 or later is needed".into());
    }
    let mask = xinput::EventMask {
        deviceid: xinput::Device::ALL_MASTER.into(),
        mask: vec![XIEventMask::RAW_KEY_PRESS
            | XIEventMask::RAW_KEY_RELEASE
            | XIEventMask::RAW_BUTTON_PRESS
            | XIEventMask::RAW_BUTTON_RELEASE
            | XIEventMask::RAW_MOTION],
    };
    conn.xinput_xi_select_events(root, &[mask])?.check()?;
    conn.flush()?;
    Ok((conn, root))
}

/// Sleeps until the server has something, or a little while.
fn wait(conn: &RustConnection) {
    let mut fds = [libc::pollfd { fd: conn.stream().as_raw_fd(), events: libc::POLLIN, revents: 0 }];
    // SAFETY: one descriptor, open for as long as the connection is.
    unsafe { libc::poll(fds.as_mut_ptr(), 1, 50) };
}

fn read(event: Event) {
    let mut state = state();
    let Some(state) = state.as_mut() else {
        return;
    };
    match event {
        Event::XinputRawKeyPress(event) => key(state, event.detail, true),
        Event::XinputRawKeyRelease(event) => key(state, event.detail, false),
        Event::XinputRawButtonPress(event) => button(state, event.detail, true),
        Event::XinputRawButtonRelease(event) => button(state, event.detail, false),
        Event::XinputRawMotion(event) => {
            let mut values = event.axisvalues_raw.iter().map(|value| f64::from(value.integral) + f64::from(value.frac) / 4_294_967_296.0);
            let mut axis = |number: usize| {
                let set = event.valuator_mask.get(number / 32).is_some_and(|word| word & (1 << (number % 32)) != 0);
                set.then(|| values.next()).flatten()
            };
            let (x, y) = (axis(0), axis(1));
            motion(state, event.sourceid, x, y, absolute(event.sourceid));
        }
        _ => {}
    }
}

/// Whether a device says where it is rather than how far it moved, asked once
/// for each device.
fn absolute(device: u16) -> bool {
    static KNOWN: Mutex<Vec<(u16, bool)>> = Mutex::new(Vec::new());
    let mut known = KNOWN.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(&(_, absolute)) = known.iter().find(|(own, _)| *own == device) {
        return absolute;
    }
    let found = rest().as_ref().and_then(|rest| {
        let info = rest.conn.xinput_xi_query_device(device).ok()?.reply().ok()?;
        Some(info.infos.first()?.classes.iter().any(|class| {
            matches!(&class.data, xinput::DeviceClassData::Valuator(axis)
                if axis.number == 0 && axis.mode == xinput::ValuatorMode::ABSOLUTE)
        }))
    });
    let absolute = found.unwrap_or(false);
    known.push((device, absolute));
    absolute
}

fn motion(state: &mut State, device: u16, x: Option<f64>, y: Option<f64>, absolute: bool) {
    if !absolute {
        state.dx += x.unwrap_or(0.0);
        state.dy += y.unwrap_or(0.0);
        return;
    }
    let before = state.at.iter().position(|(own, _, _)| *own == device);
    let (old_x, old_y) = before.map_or((x, y), |at| (Some(state.at[at].1), Some(state.at[at].2)));
    let now = (x.or(old_x).unwrap_or(0.0), y.or(old_y).unwrap_or(0.0));
    match before {
        Some(at) => {
            state.dx += now.0 - state.at[at].1;
            state.dy += now.1 - state.at[at].2;
            state.at[at] = (device, now.0, now.1);
        }
        None => state.at.push((device, now.0, now.1)),
    }
}

fn key(state: &mut State, keycode: u32, down: bool) {
    let Some(scan) = u16::try_from(keycode.saturating_sub(8)).ok().and_then(scan_of_evdev) else {
        return;
    };
    if down {
        state.keys.insert(scan);
    } else {
        state.keys.remove(&scan);
    }
}

/// X numbers the buttons left 1, middle 2, right 3, the wheel 4 up and 5 down
/// (6 and 7 sideways), back 8 and forward 9. Kept as Windows' raw input has
/// them: left, right, middle, back and forward from bit 0.
fn button(state: &mut State, number: u32, down: bool) {
    let bit = match number {
        1 => 0,
        3 => 1,
        2 => 2,
        8 => 3,
        9 => 4,
        4 | 5 => {
            if down {
                if number == 4 {
                    state.wheel_up += 1;
                } else {
                    state.wheel_down += 1;
                }
            }
            return;
        }
        _ => return,
    };
    if down {
        state.buttons |= 1 << bit;
    } else {
        state.buttons &= !(1 << bit);
    }
}

/// An input only window of three pixels square, past the window manager, with
/// an empty cursor. It takes the clicks on it, and never the keyboard.
fn make_rest(conn: &Arc<RustConnection>, root: Window) -> Option<Rest> {
    let (pixmap, cursor, window) = (conn.generate_id().ok()?, conn.generate_id().ok()?, conn.generate_id().ok()?);
    conn.create_pixmap(1, pixmap, root, 1, 1).ok()?;
    let graphics = conn.generate_id().ok()?;
    conn.create_gc(graphics, pixmap, &Default::default()).ok()?;
    let dot = x11rb::protocol::xproto::Rectangle { x: 0, y: 0, width: 1, height: 1 };
    conn.change_gc(graphics, &x11rb::protocol::xproto::ChangeGCAux::new().foreground(0)).ok()?;
    conn.poly_fill_rectangle(pixmap, graphics, &[dot]).ok()?;
    conn.create_cursor(cursor, pixmap, pixmap, 0, 0, 0, 0, 0, 0, 0, 0).ok()?.check().ok()?;
    let _ = conn.free_gc(graphics);
    let _ = conn.free_pixmap(pixmap);
    let values = CreateWindowAux::new().override_redirect(1).cursor(cursor);
    conn.create_window(0, window, root, -10, -10, 3, 3, 0, WindowClass::INPUT_ONLY, 0, &values).ok()?.check().ok()?;
    Some(Rest { conn: conn.clone(), root, window, shown: false })
}

/// Shows the resting window around the pixel at `at` and says whether it is
/// the window there now, or hides it for `None`. False while the reader isn't
/// running.
pub fn rest_at(at: Option<POINT>) -> bool {
    let mut rest = rest();
    let Some(rest) = rest.as_mut() else {
        return false;
    };
    match at {
        Some(at) => {
            // Again at every call: the game moves with Omoio's window, and
            // another window may have come over this one.
            let place = ConfigureWindowAux::new().x(at.x - 1).y(at.y - 1).stack_mode(StackMode::ABOVE);
            let asked = rest.conn.configure_window(rest.window, &place).is_ok() && rest.conn.map_window(rest.window).is_ok();
            rest.shown = true;
            asked
                && rest
                    .conn
                    .translate_coordinates(rest.root, rest.root, at.x as i16, at.y as i16)
                    .ok()
                    .and_then(|cookie| cookie.reply().ok())
                    .is_some_and(|there| there.child == rest.window)
        }
        None => {
            if std::mem::take(&mut rest.shown) {
                let _ = rest.conn.unmap_window(rest.window);
                let _ = rest.conn.flush();
            }
            false
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_are_kept_as_core_keeps_them() {
        for (evdev, name) in [(17, "KeyW"), (103, "ArrowUp"), (72, "Numpad8"), (96, "NumpadEnter"), (98, "NumpadDivide")] {
            assert_eq!(scan_of_evdev(evdev), crate::core::keys::scan_code(name), "{name}");
        }
        for (name, scan) in crate::core::keys::KEYS {
            assert_eq!(evdev_of_scan(scan).and_then(scan_of_evdev), Some(scan), "{name}");
        }
        assert_eq!(scan_of_evdev(0), None);
    }

    #[test]
    fn the_mouse_buttons_wheel_and_movement_are_kept() {
        let mut state = State::default();
        button(&mut state, 1, true);
        button(&mut state, 8, true);
        motion(&mut state, 2, Some(3.0), Some(-2.0), false);
        motion(&mut state, 2, Some(4.0), Some(1.0), false);
        assert_eq!(state.buttons, 0b1001, "left and back");
        assert_eq!((state.dx, state.dy), (7.0, -1.0));
        button(&mut state, 1, false);
        button(&mut state, 3, true);
        assert_eq!(state.buttons, 0b1010, "back and right");
        for number in [4, 5, 5] {
            button(&mut state, number, true);
            button(&mut state, number, false);
        }
        assert_eq!((state.wheel_up, state.wheel_down), (1, 2));
    }

    #[test]
    fn a_device_that_says_where_it_is_moves_by_the_difference() {
        let mut state = State::default();
        motion(&mut state, 9, Some(100.0), Some(100.0), true);
        assert_eq!((state.dx, state.dy), (0.0, 0.0), "the first place is no movement");
        motion(&mut state, 9, Some(110.0), None, true);
        assert_eq!((state.dx, state.dy), (10.0, 0.0));
    }

    /// Against a real X server: keys, buttons and movement made with XTEST
    /// come back as raw events, and the resting window takes the pixel.
    #[test]
    fn keys_and_clicks_made_on_the_server_are_read_and_the_pointer_has_somewhere_to_rest() {
        use x11rb::protocol::xtest::ConnectionExt as _;
        if !crate::x11::available() {
            eprintln!("no X display, nothing tried");
            return;
        }
        let reader = start().unwrap();
        let (conn, screen) = x11rb::connect(None).unwrap();
        let root = conn.setup().roots[screen].root;
        let fake = |kind: u8, detail: u8, x: i16, y: i16| {
            conn.xtest_fake_input(kind, detail, 0, root, x, y, 0).unwrap().check().unwrap();
        };
        let until = |ready: &dyn Fn(&Snapshot) -> bool| {
            let end = std::time::Instant::now() + std::time::Duration::from_secs(3);
            loop {
                let now = take();
                if ready(&now) || std::time::Instant::now() >= end {
                    return ready(&now);
                }
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
        };
        let w = crate::core::keys::scan_code("KeyW").unwrap();
        fake(2, 17 + 8, 0, 0);
        assert!(until(&|now| now.keys.contains(&w)));
        fake(3, 17 + 8, 0, 0);
        assert!(until(&|now| now.keys.is_empty()));
        fake(4, 3, 0, 0);
        assert!(until(&|now| now.buttons == 0b10));
        fake(5, 3, 0, 0);
        assert!(until(&|now| now.buttons == 0));
        assert!(rest_at(Some(POINT { x: 300, y: 200 })));
        rest_at(None);
        reader.stop();
        assert!(!rest_at(Some(POINT { x: 300, y: 200 })));
        assert_eq!(take().keys.len(), 0);
    }
}
