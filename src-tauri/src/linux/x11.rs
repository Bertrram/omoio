//! The emulators' windows, through X11, which every one of them is started on
//! (appimage.rs). On a Wayland desktop that is XWayland. There an X11 program
//! sees only other X11 programs, so none of these tell of a Wayland window.
//!
//! What windows there are and which is in front comes from the window manager
//! ("Extended Window Manager Hints", freedesktop.org, 1.5), and so do closing,
//! filling the screen and coming to the front, which it is asked for.

use std::cell::Cell;
use std::ffi::{CStr, CString};
use std::os::raw::{c_int, c_long, c_uchar, c_ulong};
use std::ptr::null_mut;
use std::sync::{Mutex, MutexGuard, OnceLock, PoisonError};
use x11_dl::xlib::{self, Xlib};

/// A connection to the X server, for one errand. None is kept: one to a server
/// that ends takes the whole program down with it (XSetIOErrorHandler(3)).
struct Server {
    x: &'static Xlib,
    display: *mut xlib::Display,
    root: c_ulong,
    _turn: MutexGuard<'static, ()>,
}

static TURN: Mutex<()> = Mutex::new(());
type OnError = Option<unsafe extern "C" fn(*mut xlib::Display, *mut xlib::XErrorEvent) -> c_int>;
static BEFORE: OnceLock<OnError> = OnceLock::new();

thread_local! {
    static OURS: Cell<*mut xlib::Display> = const { Cell::new(null_mut()) };
}

/// A window can go between being listed and being asked something, and X11's own
/// answer to that is to end the program. Errors on GTK's connection go to GTK.
unsafe extern "C" fn pass_over(display: *mut xlib::Display, error: *mut xlib::XErrorEvent) -> c_int {
    if OURS.get() == display {
        return 0;
    }
    // SAFETY: called as X11 called this one.
    BEFORE.get().copied().flatten().map_or(0, |before| unsafe { before(display, error) })
}

/// Whether there is an X server to start an emulator on.
pub fn there() -> bool {
    Server::open().is_some()
}

impl Server {
    fn open() -> Option<Server> {
        static XLIB: OnceLock<Option<Xlib>> = OnceLock::new();
        let turn = TURN.lock().unwrap_or_else(PoisonError::into_inner);
        let x = XLIB.get_or_init(|| Xlib::open().ok()).as_ref()?;
        // SAFETY: a null name is the display DISPLAY names, and null comes back for none.
        unsafe {
            let display = (x.XOpenDisplay)(std::ptr::null());
            if display.is_null() {
                return None;
            }
            BEFORE.get_or_init(|| (x.XSetErrorHandler)(Some(pass_over)));
            OURS.set(display);
            Some(Server { x, display, root: (x.XDefaultRootWindow)(display), _turn: turn })
        }
    }

    fn atom(&self, name: &str) -> c_ulong {
        let name = CString::new(name).unwrap_or_default();
        // SAFETY: the name outlives the call.
        unsafe { (self.x.XInternAtom)(self.display, name.as_ptr(), xlib::False) }
    }

    /// A property's bytes. One of 32 bits comes as one `c_ulong` for each.
    fn property(&self, window: c_ulong, name: &str) -> Option<Vec<u8>> {
        let (mut kind, mut format, mut items, mut left) = (0, 0, 0, 0);
        let mut data: *mut c_uchar = null_mut();
        // SAFETY: every pointer outlives the call, and `data` holds `items` of the size `format` gives.
        unsafe {
            let done = (self.x.XGetWindowProperty)(
                self.display,
                window,
                self.atom(name),
                0,
                0x10000,
                xlib::False,
                xlib::AnyPropertyType as c_ulong,
                &mut kind,
                &mut format,
                &mut items,
                &mut left,
                &mut data,
            );
            if data.is_null() {
                return None;
            }
            let each = if format == 32 { size_of::<c_ulong>() } else { format as usize / 8 };
            let bytes = (done == 0 && kind != 0).then(|| std::slice::from_raw_parts(data, items as usize * each).to_vec());
            (self.x.XFree)(data.cast());
            bytes
        }
    }

    fn numbers(&self, window: c_ulong, name: &str) -> Vec<c_ulong> {
        let bytes = self.property(window, name).unwrap_or_default();
        bytes.chunks_exact(size_of::<c_ulong>()).map(|each| c_ulong::from_ne_bytes(each.try_into().unwrap())).collect()
    }

    fn text(&self, window: c_ulong, name: &str) -> Option<String> {
        self.property(window, name).map(|bytes| String::from_utf8_lossy(&bytes).trim_end_matches('\0').to_string())
    }

    /// The windows a player sees as windows: those the window manager keeps.
    /// The Steam Deck's Game Mode and Weston have no list of them (gamescope's
    /// steamcompmgr.cpp and Weston's window-manager.c, both master, read 1
    /// January 2027), but give each its `WM_STATE`, in its frame or without.
    fn all(&self) -> Vec<c_ulong> {
        let listed = self.numbers(self.root, "_NET_CLIENT_LIST");
        if !listed.is_empty() {
            return listed;
        }
        let kept = |window: &c_ulong| self.numbers(*window, "WM_STATE").first().is_some_and(|&state| state != 0);
        let (kept_bare, frames): (Vec<_>, Vec<_>) = self.children(self.root).into_iter().partition(kept);
        kept_bare.into_iter().chain(frames.into_iter().flat_map(|frame| self.children(frame)).filter(kept)).collect()
    }

    fn children(&self, window: c_ulong) -> Vec<c_ulong> {
        let (mut root, mut parent, mut found, mut count) = (0, 0, null_mut(), 0);
        // SAFETY: every pointer outlives the call, and `found` holds `count`.
        unsafe {
            if (self.x.XQueryTree)(self.display, window, &mut root, &mut parent, &mut found, &mut count) == 0 || found.is_null() {
                return Vec::new();
            }
            let children = std::slice::from_raw_parts(found, count as usize).to_vec();
            (self.x.XFree)(found.cast());
            children
        }
    }

    fn pid(&self, window: c_ulong) -> u32 {
        self.numbers(window, "_NET_WM_PID").first().map_or(0, |&pid| pid as u32)
    }

    fn state_has(&self, window: c_ulong, state: &str) -> bool {
        self.numbers(window, "_NET_WM_STATE").contains(&self.atom(state))
    }

    /// The window this one is a dialog of. The root stands for a whole program's
    /// windows (ICCCM, 4.1.2.6).
    fn owner(&self, window: c_ulong) -> Option<c_ulong> {
        self.numbers(window, "WM_TRANSIENT_FOR").first().copied().filter(|&owner| owner != 0 && owner != self.root)
    }

    fn send(&self, to: c_ulong, mask: c_long, about: c_ulong, name: &str, said: [c_long; 3]) -> bool {
        // SAFETY: all zeroes is a valid event, and it outlives the call.
        unsafe {
            let mut event: xlib::XEvent = std::mem::zeroed();
            event.client_message.type_ = xlib::ClientMessage;
            event.client_message.window = about;
            event.client_message.message_type = self.atom(name);
            event.client_message.format = 32;
            for (at, &word) in said.iter().enumerate() {
                event.client_message.data.set_long(at, word);
            }
            (self.x.XSendEvent)(self.display, to, xlib::False, mask, &mut event) != 0
        }
    }

    fn symbol(&self, scan: u16, group: c_int) -> Option<c_ulong> {
        let key = crate::raw_input::x11_code(scan)?;
        // SAFETY: only takes numbers, and one X11 doesn't know gives 0.
        Some(unsafe { (self.x.XkbKeycodeToKeysym)(self.display, key, group, 0) }).filter(|&symbol| symbol != 0)
    }

    /// Asks the window manager.
    fn ask(&self, window: c_ulong, name: &str, said: [c_long; 3]) -> bool {
        self.send(self.root, xlib::SubstructureRedirectMask | xlib::SubstructureNotifyMask, window, name, said)
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        // SAFETY: opened by `open`, and closed once. What was asked is sent first.
        unsafe { (self.x.XCloseDisplay)(self.display) };
        OURS.set(null_mut());
    }
}

fn of<T>(errand: impl FnOnce(&Server) -> T) -> Option<T> {
    Server::open().map(|server| errand(&server))
}

pub fn windows(pid: u32) -> Vec<isize> {
    of(|x| x.all().into_iter().filter(|&window| x.pid(window) == pid).map(|window| window as isize).collect()).unwrap_or_default()
}

pub fn exists(window: isize) -> bool {
    of(|x| x.all().contains(&(window as c_ulong))).unwrap_or(false)
}

pub fn title(window: isize) -> String {
    of(|x| x.text(window as c_ulong, "_NET_WM_NAME").or_else(|| x.text(window as c_ulong, "WM_NAME"))).flatten().unwrap_or_default()
}

pub fn process_of(window: isize) -> u32 {
    of(|x| x.pid(window as c_ulong)).unwrap_or(0)
}

pub fn has_owner(window: isize) -> bool {
    of(|x| x.owner(window as c_ulong).is_some()).unwrap_or(false)
}

/// Whether the window isn't minimised ("WM_STATE", ICCCM, 4.1.3.1: 1 is
/// `NormalState`).
pub fn visible(window: isize) -> bool {
    of(|x| {
        let window = window as c_ulong;
        x.numbers(window, "WM_STATE").first() == Some(&1) && !x.state_has(window, "_NET_WM_STATE_HIDDEN")
    })
    .unwrap_or(false)
}

/// Whether the window takes a press or a close, which it doesn't while one of
/// its own dialogs waits for an answer.
pub fn enabled(window: isize) -> bool {
    of(|x| {
        let held = |other: &c_ulong| x.owner(*other) == Some(window as c_ulong) && x.state_has(*other, "_NET_WM_STATE_MODAL");
        !x.all().iter().any(held)
    })
    .unwrap_or(false)
}

/// The window in front, or 0 for none and for a Wayland one.
pub fn front() -> isize {
    of(|x| x.numbers(x.root, "_NET_ACTIVE_WINDOW").first().copied()).flatten().unwrap_or(0) as isize
}

/// Asks a window to close, as its own button does, and says whether it was
/// asked (`WM_DELETE_WINDOW`, ICCCM, 4.2.8.1).
pub fn ask_to_close(window: isize) -> bool {
    of(|x| {
        let (window, close) = (window as c_ulong, x.atom("WM_DELETE_WINDOW"));
        x.numbers(window, "WM_PROTOCOLS").contains(&close)
            && x.send(window, xlib::NoEventMask, window, "WM_PROTOCOLS", [close as c_long, xlib::CurrentTime as c_long, 0])
    })
    .unwrap_or(false)
}

/// Takes the window in front. Asked as a taskbar does (2), which a window
/// manager that keeps the front for the program in use still does.
pub fn bring_to_front(window: isize) -> bool {
    of(|x| x.ask(window as c_ulong, "_NET_ACTIVE_WINDOW", [2, xlib::CurrentTime as c_long, 0])).unwrap_or(false)
}

pub fn minimise(window: isize) {
    // SAFETY: only asks the window manager ("WM_CHANGE_STATE", ICCCM, 4.1.4).
    of(|x| unsafe { (x.x.XIconifyWindow)(x.display, window as c_ulong, (x.x.XDefaultScreen)(x.display)) });
}

pub fn fills_the_screen(window: isize) -> bool {
    of(|x| x.state_has(window as c_ulong, "_NET_WM_STATE_FULLSCREEN")).unwrap_or(false)
}

/// Has the window fill the screen, without its frame. 1 is `_NET_WM_STATE_ADD`.
pub fn fill_the_screen(window: isize) {
    of(|x| x.ask(window as c_ulong, "_NET_WM_STATE", [1, x.atom("_NET_WM_STATE_FULLSCREEN") as c_long, 0]));
}

pub fn set_title(window: isize, title: &str) {
    of(|x| {
        let (name, text) = (x.atom("_NET_WM_NAME"), x.atom("UTF8_STRING"));
        // SAFETY: the title outlives the call, which copies it.
        unsafe {
            (x.x.XChangeProperty)(x.display, window as c_ulong, name, text, 8, xlib::PropModeReplace, title.as_ptr(), title.len() as c_int)
        }
    });
}

/// What the key with this scan code types with nothing else held, on the
/// keyboard layout in use now.
pub fn typed(scan: u16) -> Option<char> {
    of(|x| {
        // SAFETY: all zeroes is a valid state, and it outlives the call. 0x100 is
        // `XkbUseCoreKbd` (XKB.h).
        let group = unsafe {
            let mut state: xlib::XkbStateRec = std::mem::zeroed();
            (x.x.XkbGetState)(x.display, 0x100, &mut state);
            c_int::from(state.group)
        };
        gtk::gdk::keys::Key::from(x.symbol(scan, group)? as u32).to_unicode()
    })
    .flatten()
}

/// X11's word for the key with this scan code, as Dolphin names it
/// (`Key::GetNameForKeyCode`, Xlib/XInput2.cpp, Dolphin 2612): by the first
/// layout that has it, with a letter in upper case.
pub fn key_name(scan: u16) -> Option<String> {
    of(|x| {
        let symbol = (0..8).find_map(|group| x.symbol(scan, group))?;
        let symbol = if (0x61..=0x7A).contains(&symbol) { symbol - 0x20 } else { symbol };
        // SAFETY: the word is X11's own and stays.
        unsafe {
            let name = (x.x.XKeysymToString)(symbol);
            (!name.is_null()).then(|| CStr::from_ptr(name).to_string_lossy().into_owned())
        }
    })
    .flatten()
}
