//! Every X11 window Omoio finds, moves or asks something of goes through
//! here, over one connection. Omoio and the emulators all run on X11, under
//! XWayland in a Wayland session.
//!
//! A window is its X11 id, as `isize`, and 0 is none. Another program can
//! close its window between any two calls here, so nothing fails loudly: a
//! window that has gone is simply not found, and what is asked of it is not
//! done. Errors of requests with no answer are thrown away for the same
//! reason.
//!
//! A module that needs events (the keyboard and mouse, a window's picture)
//! opens a connection of its own, so this one never has a queue to read.

use crate::win_types::RECT;
use std::sync::{Arc, Mutex, OnceLock, PoisonError};
use x11rb::connection::Connection;
use x11rb::protocol::randr::ConnectionExt as _;
use x11rb::protocol::res::{self, ConnectionExt as _};
use x11rb::protocol::xfixes::ConnectionExt as _;
use x11rb::protocol::xproto::{
    AtomEnum, ClientMessageEvent, ConfigureWindowAux, ConnectionExt as _, EventMask, FocusInEvent, InputFocus,
    KeyButMask, KeyPressEvent, MapState, NotifyDetail, NotifyMode, PropMode, StackMode, UnmapNotifyEvent, Window,
    FOCUS_IN_EVENT, FOCUS_OUT_EVENT, KEY_PRESS_EVENT, KEY_RELEASE_EVENT,
};
use x11rb::protocol::xtest::ConnectionExt as _;
use x11rb::rust_connection::RustConnection;
use x11rb::wrapper::ConnectionExt as _;

x11rb::atom_manager! {
    Atoms: AtomsCookie {
        UTF8_STRING,
        WM_STATE,
        WM_CHANGE_STATE,
        WM_PROTOCOLS,
        WM_DELETE_WINDOW,
        _MOTIF_WM_HINTS,
        _NET_ACTIVE_WINDOW,
        _NET_CLIENT_LIST,
        _NET_CLOSE_WINDOW,
        _NET_WM_NAME,
        _NET_WM_PID,
        _NET_WM_STATE,
        _NET_WM_STATE_ABOVE,
        _NET_WM_STATE_FULLSCREEN,
        _NET_WM_STATE_HIDDEN,
        _NET_WM_STATE_MODAL,
        _NET_WM_STATE_SKIP_PAGER,
        _NET_WM_STATE_SKIP_TASKBAR,
        _NET_WM_WINDOW_TYPE,
        _NET_WM_WINDOW_TYPE_COMBO,
        _NET_WM_WINDOW_TYPE_DESKTOP,
        _NET_WM_WINDOW_TYPE_DOCK,
        _NET_WM_WINDOW_TYPE_DROPDOWN_MENU,
        _NET_WM_WINDOW_TYPE_NORMAL,
        _NET_WM_WINDOW_TYPE_POPUP_MENU,
        _NET_WORKAREA,
        _OMOIO_UNSEEN,
    }
}

struct X {
    conn: RustConnection,
    screen: usize,
    root: Window,
    atoms: Atoms,
}

fn x() -> Option<&'static X> {
    static X11: OnceLock<Option<X>> = OnceLock::new();
    X11.get_or_init(|| {
        let (conn, screen) = x11rb::connect(None).ok()?;
        let root = conn.setup().roots.get(screen)?.root;
        let atoms = Atoms::new(&conn).ok()?.reply().ok()?;
        // Each extension asks for its version before anything else of it.
        let _ = conn.xfixes_query_version(5, 0).ok()?.reply();
        if let Ok(cookie) = conn.randr_query_version(1, 5) {
            let _ = cookie.reply();
        }
        Some(X { conn, screen, root, atoms })
    })
    .as_ref()
}

/// Whether there is an X server to talk to.
pub fn available() -> bool {
    x().is_some()
}

/// Whether a compositing manager draws the screen, which see-through windows
/// need: it holds the selection `_NET_WM_CM_S<screen>`. Without one, what is
/// see-through in a window comes out black or left over from before.
pub fn composited() -> bool {
    let Some(x) = x() else {
        return false;
    };
    let name = format!("_NET_WM_CM_S{}", x.screen);
    let atom = x.conn.intern_atom(false, name.as_bytes()).ok().and_then(|cookie| cookie.reply().ok());
    atom.and_then(|atom| x.conn.get_selection_owner(atom.atom).ok())
        .and_then(|cookie| cookie.reply().ok())
        .is_some_and(|reply| reply.owner != x11rb::NONE)
}

/// The colour a see-through window of Omoio's is given where nothing draws
/// see-through windows, the interface's own dark background, so its words can
/// be read.
pub const OPAQUE: (u8, u8, u8) = (16, 18, 24);

/// Sends what was asked and lets its errors go.
macro_rules! tell {
    ($request:expr) => {
        match $request {
            Ok(cookie) => {
                cookie.ignore_error();
                true
            }
            Err(_) => false,
        }
    };
}

impl X {
    fn flush(&self) -> bool {
        self.conn.flush().is_ok()
    }

    fn words(&self, window: Window, property: u32) -> Option<Vec<u32>> {
        let reply = self.conn.get_property(false, window, property, AtomEnum::ANY, 0, 4096).ok()?.reply().ok()?;
        let words = reply.value32()?.collect();
        Some(words)
    }

    fn bytes(&self, window: Window, property: u32) -> Option<Vec<u8>> {
        let reply = self.conn.get_property(false, window, property, AtomEnum::ANY, 0, 1024).ok()?.reply().ok()?;
        (reply.type_ != x11rb::NONE).then_some(reply.value)
    }

    fn children(&self, window: Window) -> Vec<Window> {
        let tree = self.conn.query_tree(window).ok().and_then(|cookie| cookie.reply().ok());
        tree.map(|tree| tree.children).unwrap_or_default()
    }

    fn parent(&self, window: Window) -> Option<Window> {
        Some(self.conn.query_tree(window).ok()?.reply().ok()?.parent)
    }

    /// Whether a window is a program's own, and not a frame a window manager
    /// put around one.
    fn is_client(&self, window: Window) -> bool {
        [self.atoms.WM_STATE, self.atoms._NET_WM_PID, AtomEnum::WM_CLASS.into()]
            .into_iter()
            .any(|property| {
                self.conn
                    .get_property(false, window, property, AtomEnum::ANY, 0, 0)
                    .ok()
                    .and_then(|cookie| cookie.reply().ok())
                    .is_some_and(|reply| reply.type_ != x11rb::NONE)
            })
    }

    fn clients_under(&self, window: Window, deep: u8, found: &mut Vec<Window>) {
        for child in self.children(window) {
            if self.is_client(child) {
                found.push(child);
            } else if deep > 0 {
                self.clients_under(child, deep - 1, found);
            }
        }
    }

    /// A message to the window manager about a window.
    fn ask_wm(&self, window: Window, message: u32, data: [u32; 5]) -> bool {
        let event = ClientMessageEvent::new(32, window, message, data);
        let mask = EventMask::SUBSTRUCTURE_REDIRECT | EventMask::SUBSTRUCTURE_NOTIFY;
        tell!(self.conn.send_event(false, self.root, mask, event)) && self.flush()
    }

    fn states(&self, window: Window) -> Vec<u32> {
        self.words(window, self.atoms._NET_WM_STATE).unwrap_or_default()
    }

    fn is_managed(&self, window: Window) -> bool {
        self.words(window, self.atoms.WM_STATE).is_some_and(|state| state.first().is_some_and(|&state| state != 0))
    }

    /// Adds or takes away states of a window: by asking the window manager
    /// where the window is on the screen, and by writing the property where
    /// it isn't yet, which the manager reads as it maps the window.
    fn set_states(&self, window: Window, wanted: &[u32], on: bool) -> bool {
        let shown = self
            .conn
            .get_window_attributes(window)
            .ok()
            .and_then(|cookie| cookie.reply().ok())
            .is_some_and(|attributes| attributes.map_state != MapState::UNMAPPED);
        if shown || self.is_managed(window) {
            wanted.chunks(2).all(|pair| {
                let second = pair.get(1).copied().unwrap_or(0);
                self.ask_wm(window, self.atoms._NET_WM_STATE, [u32::from(on), pair[0], second, 2, 0])
            })
        } else {
            let mut states = self.states(window);
            states.retain(|state| !wanted.contains(state));
            if on {
                states.extend_from_slice(wanted);
            }
            tell!(self.conn.change_property32(PropMode::REPLACE, window, self.atoms._NET_WM_STATE, AtomEnum::ATOM, &states))
                && self.flush()
        }
    }

    /// Gives a keycode that types nothing this keysym, for a key no key of
    /// the layout types, such as F24, which X's usual keyboard has under other
    /// names. It stays so for the rest of the X session, as xdotool leaves it.
    fn bind_spare(&self, keysym: u32) -> Option<u8> {
        let setup = self.conn.setup();
        let (first, last) = (setup.min_keycode, setup.max_keycode);
        let map = self.conn.get_keyboard_mapping(first, last - first + 1).ok()?.reply().ok()?;
        let per = usize::from(map.keysyms_per_keycode).max(1);
        let spare = map.keysyms.chunks(per).rposition(|row| row.iter().all(|&own| own == 0))?;
        let code = first + spare as u8;
        self.conn.change_keyboard_mapping(1, code, 2, &[keysym, keysym]).ok()?.check().ok()?;
        // Programs take the new mapping in as they hear of it.
        std::thread::sleep(std::time::Duration::from_millis(100));
        Some(code)
    }

    fn keycode(&self, keysym: u32) -> Option<u8> {
        let setup = self.conn.setup();
        let (first, last) = (setup.min_keycode, setup.max_keycode);
        let map = self.conn.get_keyboard_mapping(first, last - first + 1).ok()?.reply().ok()?;
        let per = usize::from(map.keysyms_per_keycode).max(1);
        // The key as it is first, then the one that gives it with Shift.
        (0..per.min(2)).find_map(|column| {
            map.keysyms
                .chunks(per)
                .position(|row| row.get(column) == Some(&keysym))
                .map(|at| first + at as u8)
        })
    }
}

fn id(window: isize) -> Option<Window> {
    u32::try_from(window).ok().filter(|&window| window != 0)
}

fn both(window: isize) -> Option<(&'static X, Window)> {
    Some((x()?, id(window)?))
}

/// Every program's windows, shown or hidden, lowest first.
pub fn all_windows() -> Vec<isize> {
    let Some(x) = x() else {
        return Vec::new();
    };
    let mut found = Vec::new();
    x.clients_under(x.root, 3, &mut found);
    for window in x.words(x.root, x.atoms._NET_CLIENT_LIST).unwrap_or_default() {
        if !found.contains(&window) {
            found.push(window);
        }
    }
    found.into_iter().map(|window| window as isize).collect()
}

/// The windows of one process.
pub fn windows_of(pid: u32) -> Vec<isize> {
    all_windows().into_iter().filter(|&window| pid_of(window) == pid).collect()
}

/// The process a window belongs to, 0 when it isn't known. From
/// `_NET_WM_PID`, and from the X server itself for a window without it.
pub fn pid_of(window: isize) -> u32 {
    let Some((x, window)) = both(window) else {
        return 0;
    };
    if let Some(&pid) = x.words(window, x.atoms._NET_WM_PID).as_deref().and_then(<[u32]>::first) {
        return pid;
    }
    // The server answers for a window that has gone by who made it.
    if !exists(window as isize) {
        return 0;
    }
    let spec = res::ClientIdSpec { client: window, mask: res::ClientIdMask::LOCAL_CLIENT_PID };
    x.conn
        .res_query_client_ids(&[spec])
        .ok()
        .and_then(|cookie| cookie.reply().ok())
        .and_then(|reply| reply.ids.first().and_then(|id| id.value.first().copied()))
        .unwrap_or(0)
}

pub fn title(window: isize) -> String {
    let Some((x, window)) = both(window) else {
        return String::new();
    };
    x.bytes(window, x.atoms._NET_WM_NAME)
        .or_else(|| x.bytes(window, AtomEnum::WM_NAME.into()))
        .map(|name| String::from_utf8_lossy(&name).into_owned())
        .unwrap_or_default()
}

/// The window's class, the second name of `WM_CLASS`.
pub fn class(window: isize) -> String {
    let Some((x, window)) = both(window) else {
        return String::new();
    };
    let names = x.bytes(window, AtomEnum::WM_CLASS.into()).unwrap_or_default();
    let mut names = names.split(|&byte| byte == 0).filter(|name| !name.is_empty());
    let first = names.next();
    String::from_utf8_lossy(names.next().or(first).unwrap_or_default()).into_owned()
}

/// What a window says it is (`_NET_WM_WINDOW_TYPE`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// A menu or the list of a combo box, open over another window.
    Popup,
    /// The desktop's own window or a panel.
    Desktop,
    Other,
}

pub fn kind(window: isize) -> Kind {
    let Some((x, window)) = both(window) else {
        return Kind::Other;
    };
    let types = x.words(window, x.atoms._NET_WM_WINDOW_TYPE).unwrap_or_default();
    let is = |atom: u32| types.contains(&atom);
    if is(x.atoms._NET_WM_WINDOW_TYPE_POPUP_MENU)
        || is(x.atoms._NET_WM_WINDOW_TYPE_DROPDOWN_MENU)
        || is(x.atoms._NET_WM_WINDOW_TYPE_COMBO)
    {
        Kind::Popup
    } else if is(x.atoms._NET_WM_WINDOW_TYPE_DESKTOP) || is(x.atoms._NET_WM_WINDOW_TYPE_DOCK) {
        Kind::Desktop
    } else {
        Kind::Other
    }
}

pub fn exists(window: isize) -> bool {
    both(window).is_some_and(|(x, window)| {
        x.conn.get_window_attributes(window).ok().and_then(|cookie| cookie.reply().ok()).is_some()
    })
}

/// Whether the window is on the screen: mapped, with everything around it.
pub fn visible(window: isize) -> bool {
    both(window).is_some_and(|(x, window)| {
        x.conn
            .get_window_attributes(window)
            .ok()
            .and_then(|cookie| cookie.reply().ok())
            .is_some_and(|attributes| attributes.map_state == MapState::VIEWABLE)
    })
}

/// Whether the window manager has the window in hand: ICCCM's `WM_STATE` says
/// other than withdrawn.
pub fn is_managed(window: isize) -> bool {
    both(window).is_some_and(|(x, window)| x.is_managed(window))
}

pub fn minimised(window: isize) -> bool {
    /// ICCCM's `IconicState`.
    const ICONIC: u32 = 3;
    both(window).is_some_and(|(x, window)| {
        x.states(window).contains(&x.atoms._NET_WM_STATE_HIDDEN)
            || x.words(window, x.atoms.WM_STATE).is_some_and(|state| state.first() == Some(&ICONIC))
    })
}

/// The inside of the window, without the window manager's frame, on the
/// screen.
pub fn geometry(window: isize) -> Option<RECT> {
    let (x, window) = both(window)?;
    let size = x.conn.get_geometry(window).ok()?.reply().ok()?;
    let at = x.conn.translate_coordinates(window, x.root, 0, 0).ok()?.reply().ok()?;
    let (left, top) = (i32::from(at.dst_x), i32::from(at.dst_y));
    Some(RECT {
        left,
        top,
        right: left + i32::from(size.width),
        bottom: top + i32::from(size.height),
    })
}

pub fn move_resize(window: isize, left: i32, top: i32, width: i32, height: i32) -> bool {
    let Some((x, window)) = both(window) else {
        return false;
    };
    if width <= 0 || height <= 0 {
        return false;
    }
    let to = ConfigureWindowAux::new().x(left).y(top).width(width as u32).height(height as u32);
    tell!(x.conn.configure_window(window, &to)) && x.flush()
}

/// Puts a hidden window back on the screen, without giving it the keyboard.
pub fn show(window: isize) -> bool {
    both(window).is_some_and(|(x, window)| tell!(x.conn.map_window(window)) && x.flush())
}

/// Takes a window off the screen and out of the window manager's hands, as
/// ICCCM has a program withdraw its window.
pub fn hide(window: isize) -> bool {
    let Some((x, window)) = both(window) else {
        return false;
    };
    let event = UnmapNotifyEvent {
        response_type: x11rb::protocol::xproto::UNMAP_NOTIFY_EVENT,
        sequence: 0,
        event: x.root,
        window,
        from_configure: false,
    };
    let mask = EventMask::SUBSTRUCTURE_REDIRECT | EventMask::SUBSTRUCTURE_NOTIFY;
    tell!(x.conn.unmap_window(window)) && tell!(x.conn.send_event(false, x.root, mask, event)) && x.flush()
}

pub fn minimise(window: isize) -> bool {
    const ICONIC: u32 = 3;
    both(window).is_some_and(|(x, window)| x.ask_wm(window, x.atoms.WM_CHANGE_STATE, [ICONIC, 0, 0, 0, 0]))
}

/// Brings a minimised window back, and in front.
pub fn restore(window: isize) -> bool {
    show(window) && activate(window)
}

/// Above the other windows, without giving it the keyboard.
pub fn raise(window: isize) -> bool {
    let Some((x, window)) = both(window) else {
        return false;
    };
    let above = ConfigureWindowAux::new().stack_mode(StackMode::ABOVE);
    tell!(x.conn.configure_window(window, &above)) && x.flush()
}

/// Right behind another window.
pub fn put_below(window: isize, above: isize) -> bool {
    let (Some((x, window)), Some(above)) = (both(window), id(above)) else {
        return false;
    };
    let below = ConfigureWindowAux::new().sibling(above).stack_mode(StackMode::BELOW);
    tell!(x.conn.configure_window(window, &below)) && x.flush()
}

/// Puts a window in front with the keyboard, and says whether it is in front
/// shortly afterwards. Asked of the window manager as a taskbar does, which
/// it honours where it wouldn't a program's own wish.
pub fn activate(window: isize) -> bool {
    let Some((x, id)) = both(window) else {
        return false;
    };
    if !x.ask_wm(id, x.atoms._NET_ACTIVE_WINDOW, [2, 0, 0, 0, 0]) {
        return false;
    }
    // Without a window manager nobody answers the message.
    let managed = x.words(x.root, x.atoms._NET_ACTIVE_WINDOW).is_some();
    if !managed {
        let above = ConfigureWindowAux::new().stack_mode(StackMode::ABOVE);
        tell!(x.conn.configure_window(id, &above));
        tell!(x.conn.set_input_focus(InputFocus::PARENT, id, x11rb::CURRENT_TIME));
        x.flush();
    }
    activation_arrives(window)
}

/// Hands the front from `from`, one of Omoio's or the emulator's windows
/// that has it now, to `window`, after something the player did.
///
/// Asked as a taskbar asks (`activation_request`). Asked as a program asks
/// for itself, GNOME turns it down once the last key or click went to another
/// window, and a pad is no input to it: the portal menu opened by Guide stayed
/// marked "wants attention" over a game that kept the front, and the game took
/// every press made in the menu (reproduced with mutter 51.2, 28 December
/// 2026). What keeps the front off another program is `from`.
pub fn request_activation(window: isize, from: isize) -> bool {
    let (Some((x, target)), Some(source)) = (both(window), id(from)) else {
        return false;
    };
    active_window() == from
        && x.ask_wm(target, x.atoms._NET_ACTIVE_WINDOW, activation_request(source))
        && activation_arrives(window)
}

/// _NET_ACTIVE_WINDOW's data: from a pager (2), no time of its own, and the
/// window that has the front.
fn activation_request(source: u32) -> [u32; 5] {
    [2, x11rb::CURRENT_TIME, source, 0, 0]
}

fn activation_arrives(window: isize) -> bool {
    for _ in 0..25 {
        if active_window() == window {
            return true;
        }
        std::thread::sleep(std::time::Duration::from_millis(4));
    }
    false
}

/// The window in front, 0 for none. A Wayland program in front reads as none.
pub fn active_window() -> isize {
    let Some(x) = x() else {
        return 0;
    };
    if let Some(active) = x.words(x.root, x.atoms._NET_ACTIVE_WINDOW) {
        return active.first().map_or(0, |&window| window as isize);
    }
    // No window manager: the program's window the keyboard is in.
    let focus = x.conn.get_input_focus().ok().and_then(|cookie| cookie.reply().ok());
    let mut window = focus.map_or(0, |focus| focus.focus);
    // 0 is none and 1 is wherever the pointer is.
    while window > 1 && window != x.root {
        if x.is_client(window) {
            return window as isize;
        }
        window = x.parent(window).unwrap_or(0);
    }
    0
}

/// The window this one is a dialog of, as `WM_TRANSIENT_FOR` says.
pub fn owner(window: isize) -> Option<isize> {
    let (x, window) = both(window)?;
    let owner = *x.words(window, AtomEnum::WM_TRANSIENT_FOR.into())?.first()?;
    (owner != 0 && owner != x.root).then_some(owner as isize)
}

/// Keeps a window above its owner and minimises it with it; 0 takes the owner
/// away.
pub fn set_owner(window: isize, owner: isize) -> bool {
    let Some((x, window)) = both(window) else {
        return false;
    };
    let done = match id(owner) {
        Some(owner) => tell!(x.conn.change_property32(
            PropMode::REPLACE,
            window,
            AtomEnum::WM_TRANSIENT_FOR,
            AtomEnum::WINDOW,
            &[owner]
        )),
        None => tell!(x.conn.delete_property(window, u32::from(AtomEnum::WM_TRANSIENT_FOR))),
    };
    done && x.flush()
}

/// The window manager's frame and title bar, on or off.
pub fn set_decorated(window: isize, on: bool) -> bool {
    let Some((x, window)) = both(window) else {
        return false;
    };
    // Motif's hints: the flag says the third word, the decorations, counts.
    let hints = [2, 0, u32::from(on), 0, 0];
    let property = x.atoms._MOTIF_WM_HINTS;
    tell!(x.conn.change_property32(PropMode::REPLACE, window, property, property, &hints)) && x.flush()
}

pub fn set_skip_taskbar(window: isize, on: bool) -> bool {
    both(window).is_some_and(|(x, window)| {
        x.set_states(window, &[x.atoms._NET_WM_STATE_SKIP_TASKBAR, x.atoms._NET_WM_STATE_SKIP_PAGER], on)
    })
}

pub fn set_normal_type(window: isize) -> bool {
    both(window).is_some_and(|(x, window)| {
        tell!(x.conn.change_property32(
            PropMode::REPLACE,
            window,
            x.atoms._NET_WM_WINDOW_TYPE,
            AtomEnum::ATOM,
            &[x.atoms._NET_WM_WINDOW_TYPE_NORMAL],
        )) && x.flush()
    })
}

pub fn set_above(window: isize, on: bool) -> bool {
    both(window).is_some_and(|(x, window)| x.set_states(window, &[x.atoms._NET_WM_STATE_ABOVE], on))
}

pub fn is_above(window: isize) -> bool {
    both(window).is_some_and(|(x, window)| x.states(window).contains(&x.atoms._NET_WM_STATE_ABOVE))
}

pub fn is_modal(window: isize) -> bool {
    both(window).is_some_and(|(x, window)| x.states(window).contains(&x.atoms._NET_WM_STATE_MODAL))
}

pub fn set_fullscreen(window: isize, on: bool) -> bool {
    both(window).is_some_and(|(x, window)| x.set_states(window, &[x.atoms._NET_WM_STATE_FULLSCREEN], on))
}

/// Makes a window that stays open impossible to see or click, or lets it be
/// seen again. Window managers keep a part of a window moved off the screen on
/// it, so the window is also given an empty shape (XFixes), which they carry
/// over to their frames.
pub fn set_unseen(window: isize, on: bool) -> bool {
    use x11rb::protocol::shape::SK;
    let Some((x, window)) = both(window) else {
        return false;
    };
    let Ok(region) = x.conn.generate_id() else {
        return false;
    };
    if on && !tell!(x.conn.xfixes_create_region(region, &[])) {
        return false;
    }
    let shape = if on { region } else { x11rb::NONE };
    let done = [SK::BOUNDING, SK::INPUT]
        .into_iter()
        .all(|kind| tell!(x.conn.xfixes_set_window_shape_region(window, kind, 0, 0, shape)));
    if on {
        tell!(x.conn.xfixes_destroy_region(region));
        tell!(x.conn.change_property32(PropMode::REPLACE, window, x.atoms._OMOIO_UNSEEN, AtomEnum::CARDINAL, &[1]));
    } else {
        tell!(x.conn.delete_property(window, x.atoms._OMOIO_UNSEEN));
    }
    done && x.flush()
}

/// Whether `set_unseen` has the window out of sight.
pub fn is_unseen(window: isize) -> bool {
    both(window).is_some_and(|(x, window)| x.words(window, x.atoms._OMOIO_UNSEEN).is_some_and(|words| !words.is_empty()))
}

/// Asks the window to close, as its close button does. A program that doesn't
/// answer is left as it is.
pub fn close(window: isize) -> bool {
    let Some((x, id)) = both(window) else {
        return false;
    };
    if !exists(window) {
        return false;
    }
    let takes_it = x
        .words(id, x.atoms.WM_PROTOCOLS)
        .is_some_and(|protocols| protocols.contains(&x.atoms.WM_DELETE_WINDOW));
    if takes_it {
        let data = [x.atoms.WM_DELETE_WINDOW, x11rb::CURRENT_TIME, 0, 0, 0];
        let event = ClientMessageEvent::new(32, id, x.atoms.WM_PROTOCOLS, data);
        tell!(x.conn.send_event(false, id, EventMask::NO_EVENT, event)) && x.flush()
    } else {
        x.ask_wm(id, x.atoms._NET_CLOSE_WINDOW, [x11rb::CURRENT_TIME, 2, 0, 0, 0])
    }
}

/// A key going down and up, sent to one window whether or not it is in front.
/// The program can see that it was sent; Qt and GTK take it all the same.
pub fn send_key(window: isize, keysym: u32) -> bool {
    let Some((x, window)) = both(window) else {
        return false;
    };
    let Some(code) = x.keycode(keysym).or_else(|| x.bind_spare(keysym)) else {
        return false;
    };
    [(KEY_PRESS_EVENT, EventMask::KEY_PRESS), (KEY_RELEASE_EVENT, EventMask::KEY_RELEASE)]
        .into_iter()
        .all(|(kind, mask)| {
            let event = KeyPressEvent {
                response_type: kind,
                detail: code,
                sequence: 0,
                time: x11rb::CURRENT_TIME,
                root: x.root,
                event: window,
                child: x11rb::NONE,
                root_x: 0,
                root_y: 0,
                event_x: 0,
                event_y: 0,
                state: KeyButMask::default(),
                same_screen: true,
            };
            tell!(x.conn.send_event(false, window, mask, event))
        })
        && x.flush()
}

/// Tells a window it has the keyboard, or has lost it, without moving the
/// keyboard: the program can then take a key sent to it that it would only
/// take while in front. Qt takes a sent focus event as it takes a real one.
pub fn send_focus(window: isize, on: bool) -> bool {
    let Some((x, window)) = both(window) else {
        return false;
    };
    let event = FocusInEvent {
        response_type: if on { FOCUS_IN_EVENT } else { FOCUS_OUT_EVENT },
        detail: NotifyDetail::NONLINEAR,
        sequence: 0,
        event: window,
        mode: NotifyMode::NORMAL,
    };
    tell!(x.conn.send_event(false, window, EventMask::FOCUS_CHANGE, event)) && x.flush()
}

/// Whether the window has a child window on the screen, at any depth, as a
/// Qt program's window has once it draws a game into a part of itself.
pub fn has_shown_child(window: isize) -> bool {
    let Some((x, window)) = both(window) else {
        return false;
    };
    x.children(window).into_iter().any(|child| visible(child as isize) || has_shown_child(child as isize))
}

pub fn set_title(window: isize, title: &str) -> bool {
    let Some((x, window)) = both(window) else {
        return false;
    };
    let text = x.atoms.UTF8_STRING;
    tell!(x.conn.change_property8(PropMode::REPLACE, window, x.atoms._NET_WM_NAME, text, title.as_bytes())) && x.flush()
}

/// Whether the window has the state of this name (`_NET_WM_STATE_...`).
pub fn has_state(window: isize, name: &str) -> bool {
    both(window).is_some_and(|(x, window)| {
        let atom = x.conn.intern_atom(false, name.as_bytes()).ok().and_then(|cookie| cookie.reply().ok());
        atom.is_some_and(|atom| x.states(window).contains(&atom.atom))
    })
}

pub fn is_fullscreen(window: isize) -> bool {
    both(window).is_some_and(|(x, window)| x.states(window).contains(&x.atoms._NET_WM_STATE_FULLSCREEN))
}

/// A key going down or up as if pressed on the keyboard (XTEST), for
/// whichever window has the keyboard.
pub fn fake_key(keysym: u32, down: bool) -> bool {
    let Some(x) = x() else {
        return false;
    };
    let Some(code) = x.keycode(keysym) else {
        return false;
    };
    let kind = if down { KEY_PRESS_EVENT } else { KEY_RELEASE_EVENT };
    tell!(x.conn.xtest_fake_input(kind, code, x11rb::CURRENT_TIME, x.root, 0, 0, 0)) && x.flush()
}

/// The right button going down and up where the pointer is (XTEST).
pub fn fake_right_click() -> bool {
    // X's event types 4 and 5 are a button going down and up.
    const BUTTON_PRESS: u8 = 4;
    const BUTTON_RELEASE: u8 = 5;
    const RIGHT: u8 = 3;
    x().is_some_and(|x| {
        [BUTTON_PRESS, BUTTON_RELEASE]
            .into_iter()
            .all(|kind| tell!(x.conn.xtest_fake_input(kind, RIGHT, x11rb::CURRENT_TIME, x.root, 0, 0, 0)))
            && x.flush()
    })
}

/// Whether the key with this keysym is held down now, whichever window has
/// the keyboard, as far as the X server sees it.
pub fn key_down(keysym: u32) -> bool {
    let Some(x) = x() else {
        return false;
    };
    let Some(code) = x.keycode(keysym) else {
        return false;
    };
    x.conn
        .query_keymap()
        .ok()
        .and_then(|cookie| cookie.reply().ok())
        .is_some_and(|map| map.keys[usize::from(code / 8)] & (1 << (code % 8)) != 0)
}

/// The keys pressed since each was last asked about, one bit for each keycode.
/// XInput2's raw events, asked for on the root window on a connection of their
/// own, so a tap that came and went between two looks at the keyboard is not
/// lost. `None` where the server has no XInput 2.1.
static PRESSED: std::sync::OnceLock<Option<Arc<Mutex<[u8; 32]>>>> = std::sync::OnceLock::new();

fn listen_for_presses() -> Option<Arc<Mutex<[u8; 32]>>> {
    use x11rb::protocol::xinput::{self, ConnectionExt as _, XIEventMask};
    let (conn, screen) = x11rb::connect(None).ok()?;
    let root = conn.setup().roots.get(screen)?.root;
    let version = conn.xinput_xi_query_version(2, 2).ok()?.reply().ok()?;
    if (version.major_version, version.minor_version) < (2, 1) {
        return None;
    }
    let mask = xinput::EventMask { deviceid: xinput::Device::ALL_MASTER.into(), mask: vec![XIEventMask::RAW_KEY_PRESS] };
    conn.xinput_xi_select_events(root, &[mask]).ok()?.check().ok()?;
    conn.flush().ok()?;
    let pressed = Arc::new(Mutex::new([0u8; 32]));
    let marks = pressed.clone();
    // It lives as long as Omoio does, and ends if the server goes.
    std::thread::spawn(move || {
        while let Ok(event) = conn.wait_for_event() {
            if let x11rb::protocol::Event::XinputRawKeyPress(event) = event {
                if let Ok(code) = u8::try_from(event.detail) {
                    marks.lock().unwrap_or_else(PoisonError::into_inner)[usize::from(code / 8)] |= 1 << (code % 8);
                }
            }
        }
    });
    Some(pressed)
}

/// Whether the key was pressed since this was last asked of it, as the low bit
/// of Windows' `GetAsyncKeyState` says. The first question starts the
/// listening, so it answers for what comes after it.
pub fn key_pressed_since(keysym: u32) -> bool {
    let Some(marks) = PRESSED.get_or_init(listen_for_presses) else {
        return false;
    };
    let Some(code) = x().and_then(|x| x.keycode(keysym)) else {
        return false;
    };
    let mut marks = marks.lock().unwrap_or_else(PoisonError::into_inner);
    let (byte, bit) = (usize::from(code / 8), 1 << (code % 8));
    let pressed = marks[byte] & bit != 0;
    marks[byte] &= !bit;
    pressed
}

/// Where the pointer is, and which of the mouse's buttons are down.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Pointer {
    pub x: i32,
    pub y: i32,
    pub left: bool,
    pub right: bool,
}

pub fn pointer() -> Option<Pointer> {
    let x = x()?;
    let at = x.conn.query_pointer(x.root).ok()?.reply().ok()?;
    let down = u16::from(at.mask);
    Some(Pointer {
        x: i32::from(at.root_x),
        y: i32::from(at.root_y),
        left: down & u16::from(KeyButMask::BUTTON1) != 0,
        right: down & u16::from(KeyButMask::BUTTON3) != 0,
    })
}

pub fn move_pointer(left: i32, top: i32) -> bool {
    x().is_some_and(|x| {
        tell!(x.conn.warp_pointer(x11rb::NONE, x.root, 0, 0, 0, 0, left as i16, top as i16)) && x.flush()
    })
}

/// Four XFixes pointer barriers around a part of the screen, which keep the
/// pointer inside it until this is dropped. The X server takes them down by
/// itself if Omoio ends.
pub struct Confined {
    pub to: RECT,
    barriers: Vec<u32>,
}

impl Drop for Confined {
    fn drop(&mut self) {
        if let Some(x) = x() {
            for &barrier in &self.barriers {
                tell!(x.conn.xfixes_delete_pointer_barrier(barrier));
            }
            x.flush();
        }
    }
}

/// Keeps the pointer inside `rect`, taking it there first when it is outside.
pub fn confine_pointer(rect: RECT) -> Option<Confined> {
    let x = x()?;
    let (left, top) = (rect.left.max(0), rect.top.max(0));
    let (right, bottom) = (rect.right.max(0), rect.bottom.max(0));
    if right <= left || bottom <= top {
        return None;
    }
    let at = pointer()?;
    let (inside_x, inside_y) = (at.x.clamp(left, right - 1), at.y.clamp(top, bottom - 1));
    if (inside_x, inside_y) != (at.x, at.y) {
        move_pointer(inside_x, inside_y);
    }
    let (left, top, right, bottom) = (left as u16, top as u16, right as u16, bottom as u16);
    let sides = [
        (left, top, left, bottom),
        (right, top, right, bottom),
        (left, top, right, top),
        (left, bottom, right, bottom),
    ];
    let mut confined = Confined { to: rect, barriers: Vec::new() };
    for (x1, y1, x2, y2) in sides {
        let barrier = x.conn.generate_id().ok()?;
        x.conn
            .xfixes_create_pointer_barrier(barrier, x.root, x1, y1, x2, y2, 0u32.into(), &[])
            .ok()?
            .check()
            .ok()?;
        confined.barriers.push(barrier);
    }
    Some(confined)
}

/// One screen, in the real pixels of the X screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Monitor {
    pub area: RECT,
    pub primary: bool,
    /// 0 when the server doesn't say.
    pub refresh_hz: u32,
}

/// The screens there are, the primary one first.
pub fn monitors() -> Vec<Monitor> {
    let Some(x) = x() else {
        return Vec::new();
    };
    let listed = x.conn.randr_get_monitors(x.root, true).ok().and_then(|cookie| cookie.reply().ok());
    let resources = x.conn.randr_get_screen_resources_current(x.root).ok().and_then(|cookie| cookie.reply().ok());
    let mut all: Vec<Monitor> = listed
        .map(|reply| reply.monitors)
        .unwrap_or_default()
        .into_iter()
        .map(|monitor| {
            let refresh = || {
                let resources = resources.as_ref()?;
                let output = *monitor.outputs.first()?;
                let output = x.conn.randr_get_output_info(output, resources.config_timestamp).ok()?.reply().ok()?;
                let crtc = x.conn.randr_get_crtc_info(output.crtc, resources.config_timestamp).ok()?.reply().ok()?;
                let mode = resources.modes.iter().find(|mode| mode.id == crtc.mode)?;
                let total = u64::from(mode.htotal) * u64::from(mode.vtotal);
                (total > 0).then(|| ((u64::from(mode.dot_clock) + total / 2) / total) as u32)
            };
            let (left, top) = (i32::from(monitor.x), i32::from(monitor.y));
            Monitor {
                area: RECT {
                    left,
                    top,
                    right: left + i32::from(monitor.width),
                    bottom: top + i32::from(monitor.height),
                },
                primary: monitor.primary,
                refresh_hz: refresh().unwrap_or(0),
            }
        })
        .collect();
    all.sort_by_key(|monitor| !monitor.primary);
    all
}

/// The screen most of the window is on.
pub fn monitor_of(window: isize) -> Option<Monitor> {
    let rect = geometry(window)?;
    let shared = |monitor: &Monitor| {
        let across = (rect.right.min(monitor.area.right) - rect.left.max(monitor.area.left)).max(0);
        let down = (rect.bottom.min(monitor.area.bottom) - rect.top.max(monitor.area.top)).max(0);
        i64::from(across) * i64::from(down)
    };
    monitors().into_iter().max_by_key(shared)
}

/// The X11 id of one of Omoio's own windows.
pub fn id_of(window: &impl raw_window_handle::HasWindowHandle) -> Option<isize> {
    use raw_window_handle::RawWindowHandle;
    match window.window_handle().ok()?.as_raw() {
        RawWindowHandle::Xlib(handle) => Some(handle.window as isize),
        RawWindowHandle::Xcb(handle) => Some(handle.window.get() as isize),
        _ => None,
    }
}

/// Tests against a real X server, run under xvfb-run. Without a display they
/// say so and pass.
#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};
    use x11rb::protocol::xproto::{CreateWindowAux, WindowClass};

    /// A window of this test's own, on the shared connection.
    struct Scratch(isize);

    impl Scratch {
        fn new(title: &str) -> Scratch {
            let x = x().unwrap();
            let window = x.conn.generate_id().unwrap();
            x.conn
                .create_window(0, window, x.root, 10, 20, 300, 200, 0, WindowClass::INPUT_OUTPUT, 0, &CreateWindowAux::new())
                .unwrap()
                .check()
                .unwrap();
            let text = x.atoms.UTF8_STRING;
            tell!(x.conn.change_property8(PropMode::REPLACE, window, x.atoms._NET_WM_NAME, text, title.as_bytes()));
            tell!(x.conn.change_property8(PropMode::REPLACE, window, AtomEnum::WM_CLASS, AtomEnum::STRING, b"a\0Omoio-test\0"));
            let pid = [std::process::id()];
            tell!(x.conn.change_property32(PropMode::REPLACE, window, x.atoms._NET_WM_PID, AtomEnum::CARDINAL, &pid));
            x.flush();
            Scratch(window as isize)
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let x = x().unwrap();
            tell!(x.conn.destroy_window(self.0 as u32));
            x.flush();
        }
    }

    fn display() -> bool {
        let there = available();
        if !there {
            eprintln!("no X display, nothing tried");
        }
        there
    }

    fn until(ready: impl Fn() -> bool) -> bool {
        let end = Instant::now() + Duration::from_secs(3);
        while !ready() && Instant::now() < end {
            std::thread::sleep(Duration::from_millis(10));
        }
        ready()
    }

    #[test]
    fn a_hand_over_is_asked_as_a_taskbar_asks_so_a_pads_press_counts() {
        assert_eq!(activation_request(7), [2, 0, 7, 0, 0]);
    }

    #[test]
    fn a_window_is_found_by_its_process_with_its_title_class_and_place() {
        if !display() {
            return;
        }
        let window = Scratch::new("Omoio window \u{e6}");
        assert!(windows_of(std::process::id()).contains(&window.0));
        assert_eq!(pid_of(window.0), std::process::id());
        assert_eq!(title(window.0), "Omoio window \u{e6}");
        assert_eq!(class(window.0), "Omoio-test");
        assert!(exists(window.0) && !visible(window.0));
        assert!(show(window.0));
        assert!(until(|| visible(window.0)));
        assert!(move_resize(window.0, 40, 60, 640, 480));
        let wanted = |rect: RECT| (rect.right - rect.left, rect.bottom - rect.top) == (640, 480);
        assert!(until(|| geometry(window.0).is_some_and(wanted)));
        assert!(hide(window.0));
        assert!(until(|| !visible(window.0)));
    }

    #[test]
    fn a_dialog_names_its_owner_and_can_lose_it_again() {
        if !display() {
            return;
        }
        let (main, dialog) = (Scratch::new("main"), Scratch::new("dialog"));
        assert_eq!(owner(dialog.0), None);
        assert!(set_owner(dialog.0, main.0));
        assert_eq!(owner(dialog.0), Some(main.0));
        assert!(set_owner(dialog.0, 0));
        assert_eq!(owner(dialog.0), None);
        assert!(set_decorated(dialog.0, false) && set_skip_taskbar(dialog.0, true) && set_above(dialog.0, true));
        assert!(until(|| is_above(dialog.0)));
    }

    #[test]
    fn a_window_that_has_gone_is_not_found_and_nothing_fails_loudly() {
        if !display() {
            return;
        }
        let gone = Scratch::new("gone").0;
        assert!(until(|| !exists(gone)));
        assert_eq!((title(gone), class(gone), pid_of(gone)), (String::new(), String::new(), 0));
        assert!(!visible(gone) && !minimised(gone) && geometry(gone).is_none() && owner(gone).is_none());
        assert!(!close(gone));
        // Asked all the same; the server's errors are let go.
        move_resize(gone, 0, 0, 10, 10);
        show(gone);
        hide(gone);
        activate(gone);
        send_key(gone, 0xff1b);
        set_owner(gone, gone);
        assert!(available());
        for none in [0, -1] {
            assert!(!exists(none) && !show(none));
        }
    }

    #[test]
    fn there_is_a_screen_and_the_pointer_stays_where_it_is_confined() {
        if !display() {
            return;
        }
        let screens = monitors();
        assert!(!screens.is_empty() && screens[0].area.right > screens[0].area.left);
        let held = confine_pointer(RECT { left: 100, top: 100, right: 200, bottom: 200 }).expect("XFixes barriers");
        let at = pointer().unwrap();
        assert!((100..200).contains(&at.x) && (100..200).contains(&at.y), "{at:?}");
        drop(held);
        assert!(move_pointer(5, 5));
        assert!(until(|| pointer().is_some_and(|at| (at.x, at.y) == (5, 5))));
    }

    #[test]
    fn a_tap_between_two_looks_is_heard_once() {
        if !available() {
            eprintln!("no X display, nothing tried");
            return;
        }
        // A key nothing else in these tests presses.
        const F8: u32 = 0xffc5;
        key_pressed_since(F8);
        assert!(fake_key(F8, true) && fake_key(F8, false));
        let end = std::time::Instant::now() + std::time::Duration::from_secs(3);
        let mut heard = false;
        while !heard && std::time::Instant::now() < end {
            std::thread::sleep(std::time::Duration::from_millis(10));
            heard = key_pressed_since(F8);
        }
        assert!(heard);
        assert!(!key_pressed_since(F8), "only once");
    }
}
