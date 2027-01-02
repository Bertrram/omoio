//! The emulators' windows, through X11, which every one of them is started on
//! (appimage.rs). On a Wayland desktop that is XWayland. There an X11 program
//! sees only other X11 programs, so none of these tell of a Wayland window.
//!
//! What windows there are and which is in front comes from the window manager
//! ("Extended Window Manager Hints", freedesktop.org, 1.5), and so do closing,
//! filling the screen and coming to the front, which it is asked for.

use super::{VIRTUAL_KEY, VK_CONTROL, VK_F11, VK_INSERT, VK_LWIN, VK_MENU, VK_RWIN, VK_SHIFT, VK_TAB};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::ffi::{CStr, CString};
use std::os::raw::{c_char, c_int, c_long, c_uchar, c_ulong};
use std::ptr::null_mut;
use std::sync::atomic::{AtomicPtr, Ordering};
use std::sync::{Mutex, OnceLock, PoisonError};
use std::time::{Duration, Instant};
use x11_dl::keysym;
use x11_dl::xlib::{self, Xlib};

/// Omoio's own connection to the X server, apart from GTK's. It is kept, as the
/// keyboard is looked at fifty times a second while a game runs. A server
/// that ends takes Omoio down with it, as it does through GTK's.
struct Server {
    x: &'static Xlib,
    display: *mut xlib::Display,
    root: c_ulong,
    atoms: RefCell<HashMap<String, c_ulong>>,
    /// Which keys are down, and when that was asked.
    keys: Cell<Option<(Instant, [c_char; 32])>>,
}

// SAFETY: reached only through `KEPT`, so by one thread at a time.
unsafe impl Send for Server {}

static KEPT: Mutex<Option<Server>> = Mutex::new(None);
type OnError = Option<unsafe extern "C" fn(*mut xlib::Display, *mut xlib::XErrorEvent) -> c_int>;
static BEFORE: OnceLock<OnError> = OnceLock::new();
static OURS: AtomicPtr<xlib::Display> = AtomicPtr::new(null_mut());

/// A window can go between being listed and being asked something, and X11's own
/// answer to that is to end the program. Errors on GTK's connection go to GTK.
unsafe extern "C" fn pass_over(display: *mut xlib::Display, error: *mut xlib::XErrorEvent) -> c_int {
    if OURS.load(Ordering::Relaxed) == display {
        return 0;
    }
    // SAFETY: called as X11 called this one.
    BEFORE.get().copied().flatten().map_or(0, |before| unsafe { before(display, error) })
}

/// Whether there is an X server to start an emulator on.
pub fn there() -> bool {
    of(|_| ()).is_some()
}

impl Server {
    fn open() -> Option<Server> {
        static XLIB: OnceLock<Option<Xlib>> = OnceLock::new();
        let x = XLIB.get_or_init(|| Xlib::open().ok()).as_ref()?;
        // SAFETY: a null name is the display DISPLAY names, and null comes back for none.
        // Said first, as more than one thread has a connection (raw_input.rs), which
        // libX11 before 1.8 has to be told (XInitThreads(3)).
        unsafe {
            (x.XInitThreads)();
            let display = (x.XOpenDisplay)(std::ptr::null());
            if display.is_null() {
                return None;
            }
            BEFORE.get_or_init(|| (x.XSetErrorHandler)(Some(pass_over)));
            OURS.store(display, Ordering::Relaxed);
            Some(Server { x, display, root: (x.XDefaultRootWindow)(display), atoms: RefCell::default(), keys: Cell::new(None) })
        }
    }

    fn atom(&self, name: &str) -> c_ulong {
        if let Some(&atom) = self.atoms.borrow().get(name) {
            return atom;
        }
        let text = CString::new(name).unwrap_or_default();
        // SAFETY: the name outlives the call.
        let atom = unsafe { (self.x.XInternAtom)(self.display, text.as_ptr(), xlib::False) };
        self.atoms.borrow_mut().insert(name.to_string(), atom);
        atom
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

    /// Whether the window manager says which window is in front.
    fn tells_the_front(&self) -> bool {
        self.numbers(self.root, "_NET_SUPPORTED").contains(&self.atom("_NET_ACTIVE_WINDOW"))
    }

    /// The window that has the keyboard, for a window manager that doesn't say
    /// what is in front, as Weston and older gamescopes don't. A part of
    /// a window can have it, so its window is looked for around it.
    fn with_the_keyboard(&self) -> Option<c_ulong> {
        let (mut window, mut revert) = (0, 0);
        // SAFETY: both outlive the call.
        unsafe { (self.x.XGetInputFocus)(self.display, &mut window, &mut revert) };
        // 0 and 1 are none and the one under the mouse.
        while window > 1 && window != self.root {
            if !self.numbers(window, "WM_STATE").is_empty() {
                return Some(window);
            }
            window = self.parent(window)?;
        }
        None
    }

    fn parent(&self, window: c_ulong) -> Option<c_ulong> {
        let (mut root, mut parent, mut found, mut count) = (0, 0, null_mut(), 0);
        // SAFETY: every pointer outlives the call, and the list is given back.
        unsafe {
            let known = (self.x.XQueryTree)(self.display, window, &mut root, &mut parent, &mut found, &mut count) != 0;
            if !found.is_null() {
                (self.x.XFree)(found.cast());
            }
            known.then_some(parent)
        }
    }

    /// Where a window is on the screens, and how large.
    fn rect(&self, window: c_ulong) -> Option<Rect> {
        // SAFETY: all zeroes is a valid struct, and every pointer outlives its call.
        unsafe {
            let mut about: xlib::XWindowAttributes = std::mem::zeroed();
            if (self.x.XGetWindowAttributes)(self.display, window, &mut about) == 0 {
                return None;
            }
            let (mut x, mut y, mut child) = (0, 0, 0);
            (self.x.XTranslateCoordinates)(self.display, window, self.root, 0, 0, &mut x, &mut y, &mut child);
            Some(Rect { x, y, width: about.width, height: about.height })
        }
    }

    /// Which keys are down. Asked once for all the keys of one look.
    fn keys(&self) -> [c_char; 32] {
        const ONE_LOOK: Duration = Duration::from_millis(5);
        if let Some((_, keys)) = self.keys.get().filter(|(at, _)| at.elapsed() < ONE_LOOK) {
            return keys;
        }
        let mut keys = [0; 32];
        // SAFETY: fills in the 32 bytes given.
        unsafe { (self.x.XQueryKeymap)(self.display, keys.as_mut_ptr()) };
        self.keys.set(Some((Instant::now(), keys)));
        keys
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

fn of<T>(errand: impl FnOnce(&Server) -> T) -> Option<T> {
    let mut kept = KEPT.lock().unwrap_or_else(PoisonError::into_inner);
    if kept.is_none() {
        *kept = Server::open();
    }
    let server = kept.as_ref()?;
    let done = errand(server);
    // SAFETY: the connection is open for as long as Omoio runs. What was asked is sent.
    unsafe { (server.x.XFlush)(server.display) };
    Some(done)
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
    if window <= 0 {
        return 0;
    }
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

/// What is in front when it is no X11 window and the desktop is a Wayland one:
/// another program, or the desktop's own panel. No window has this number.
const A_WAYLAND_ONE: isize = -1;

/// The window in front, 0 for none, or `A_WAYLAND_ONE`. While one window loses
/// the front to another there is none for a moment, on Wayland too, so that
/// has to last before it means a Wayland window.
pub fn front() -> isize {
    const LASTS: Duration = Duration::from_millis(200);
    static NONE_SINCE: Mutex<Option<Instant>> = Mutex::new(None);
    let (told, window) = of(|x| {
        let told = x.tells_the_front();
        let window = if told { x.numbers(x.root, "_NET_ACTIVE_WINDOW").first().copied() } else { x.with_the_keyboard() };
        (told, window.unwrap_or(0) as isize)
    })
    .unwrap_or((false, 0));
    let mut since = NONE_SINCE.lock().unwrap_or_else(PoisonError::into_inner);
    if window != 0 {
        *since = None;
        return window;
    }
    let lasted = since.get_or_insert_with(Instant::now).elapsed() >= LASTS;
    if told && lasted && std::env::var_os("WAYLAND_DISPLAY").is_some() { A_WAYLAND_ONE } else { 0 }
}

/// Whether a key is down, whichever program it is pressed in. On a Wayland
/// desktop the X server hears only what is pressed in an X11 window.
pub fn key_down(key: VIRTUAL_KEY) -> bool {
    let names: &[u32] = match key {
        VK_INSERT => &[keysym::XK_Insert],
        VK_TAB => &[keysym::XK_Tab],
        VK_F11 => &[keysym::XK_F11],
        VK_SHIFT => &[keysym::XK_Shift_L, keysym::XK_Shift_R],
        VK_CONTROL => &[keysym::XK_Control_L, keysym::XK_Control_R],
        VK_MENU => &[keysym::XK_Alt_L, keysym::XK_Alt_R],
        VK_LWIN => &[keysym::XK_Super_L],
        VK_RWIN => &[keysym::XK_Super_R],
        _ => return false,
    };
    let down = of(|x| {
        let keys = x.keys();
        names.iter().any(|&name| {
            // SAFETY: only takes numbers. 0 is a key this keyboard doesn't have.
            let code = unsafe { (x.x.XKeysymToKeycode)(x.display, c_ulong::from(name)) };
            code != 0 && keys[usize::from(code / 8)] as u8 & (1 << (code % 8)) != 0
        })
    })
    .unwrap_or(false);
    // The keys that open the menu, and so move the front themselves.
    if !matches!(key, VK_INSERT | VK_TAB) {
        return down;
    }
    static SEEN_DOWN: Mutex<[Option<Instant>; 2]> = Mutex::new([None; 2]);
    let mut seen = SEEN_DOWN.lock().unwrap_or_else(PoisonError::into_inner);
    still_down(down, &mut seen[usize::from(key == VK_TAB)], Instant::now())
}

/// Whether a key counts as down at `now`: also for a moment after it was. As the
/// front goes from one window to another, XWayland lets go of a key still held
/// and presses it again, and one press of Insert opened the menu and closed it
/// (KWin, 1 January 2027).
fn still_down(down: bool, seen: &mut Option<Instant>, now: Instant) -> bool {
    const MOMENT: Duration = Duration::from_millis(300);
    if down {
        *seen = Some(now);
    }
    seen.is_some_and(|at| now.duration_since(at) < MOMENT)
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

/// Minimises the window alone. A window manager takes what belongs to it along
/// (Openbox, `client_iconify_recursive`), and Omoio's menu, still over the game
/// as Big Picture comes, could then not be opened again. It is the game's once
/// more when it next lies over it (`lay_over`).
pub fn minimise(window: isize) {
    of(|x| {
        let (window, ours) = (window as c_ulong, std::process::id());
        for menu in x.all().into_iter().filter(|&other| x.owner(other) == Some(window) && x.pid(other) == ours) {
            // SAFETY: only takes numbers.
            unsafe { (x.x.XDeleteProperty)(x.display, menu, x.atom("WM_TRANSIENT_FOR")) };
        }
        // SAFETY: only asks the window manager ("WM_CHANGE_STATE", ICCCM, 4.1.4).
        unsafe { (x.x.XIconifyWindow)(x.display, window, (x.x.XDefaultScreen)(x.display)) }
    });
}

pub fn fills_the_screen(window: isize) -> bool {
    of(|x| x.state_has(window as c_ulong, "_NET_WM_STATE_FULLSCREEN")).unwrap_or(false)
}

/// Has the window fill the screen, without its frame. 1 is `_NET_WM_STATE_ADD`.
pub fn fill_the_screen(window: isize) {
    of(|x| x.ask(window as c_ulong, "_NET_WM_STATE", [1, x.atom("_NET_WM_STATE_FULLSCREEN") as c_long, 0]));
}

#[derive(Debug, Clone, Copy)]
struct Rect {
    x: i32,
    y: i32,
    width: i32,
    height: i32,
}

impl Rect {
    /// Whether the middle of `other` is in it.
    fn has(&self, other: &Rect) -> bool {
        let (x, y) = (other.x + other.width / 2, other.y + other.height / 2);
        (self.x..self.x + self.width).contains(&x) && (self.y..self.y + self.height).contains(&y)
    }
}

/// Has the window fill the screen Omoio's window, `host`, is on. One that
/// fills another screen stays there unless it is moved first, without filling
/// it (0 is `_NET_WM_STATE_REMOVE`).
pub fn fill_the_screen_of(window: isize, host: isize) {
    of(|x| {
        let game = window as c_ulong;
        let (Some(now), Some(omoio)) = (x.rect(game), x.rect(host as c_ulong)) else { return };
        if now.has(&omoio) || omoio.has(&now) {
            return;
        }
        x.ask(game, "_NET_WM_STATE", [0, x.atom("_NET_WM_STATE_FULLSCREEN") as c_long, 0]);
        // SAFETY: only asks the window manager.
        unsafe { (x.x.XMoveWindow)(x.display, game, omoio.x, omoio.y) };
    });
    fill_the_screen(window);
}

/// Keeps `menu` over `game`, as a program's dialog is kept over its window
/// (`WM_TRANSIENT_FOR`, ICCCM, 4.1.2.6), and across its whole screen. Without
/// it a game that fills the screen can come over a window that is only kept
/// above the others.
pub fn lay_over(menu: isize, game: isize) {
    of(|x| {
        let menu = menu as c_ulong;
        // SAFETY: only takes numbers.
        unsafe { (x.x.XSetTransientForHint)(x.display, menu, game as c_ulong) };
    });
    fill_the_screen(menu);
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_key_let_go_and_pressed_again_by_xwayland_is_one_press() {
        let (began, mut seen) = (Instant::now(), None);
        let mut at = |ms: u64, down| still_down(down, &mut seen, began + Duration::from_millis(ms));
        assert!(!at(0, false));
        assert!(at(20, true));
        assert!(at(40, false), "the front goes to the menu");
        assert!(at(200, true));
        assert!(at(480, false));
        assert!(!at(520, false), "let go");
        assert!(at(600, true), "the next press");
    }
}
