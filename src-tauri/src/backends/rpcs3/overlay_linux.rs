//! The Linux half of overlay.rs. In a window the game sits below Omoio's bar.
//! In fullscreen it is an independent window managed by the desktop.

use crate::win_types::HWND;
use crate::x11;
use std::time::{Duration, Instant};

pub fn find_window(pid: u32, is_game: &dyn Fn(&str) -> bool) -> Option<isize> {
    x11::windows_of(pid)
        .into_iter()
        .find(|&window| {
            // One already over Omoio's window is owned by it, and is still
            // the game's window.
            x11::visible(window) && !crate::backends::qt::owned_by(pid, HWND::of(window)) && is_game(&x11::title(window))
        })
}

pub fn has_game_window(pid: u32, is_game: &dyn Fn(&str) -> bool) -> bool {
    let windows: Vec<(bool, bool)> = x11::windows_of(pid)
        .into_iter()
        .filter(|&window| !crate::backends::qt::owned_by(pid, HWND::of(window)))
        .map(|window| {
            let in_sight = x11::minimised(window) || !off_screen(window);
            (is_game(&x11::title(window)), x11::visible(window) && in_sight)
        })
        .collect();
    super::game_among(&windows)
}

/// Makes the game a borderless window above Omoio's content area.
pub fn attach(game: isize, host: isize) {
    x11::set_decorated(game, false);
    x11::set_owner(game, host);
    x11::set_skip_taskbar(game, true);
}

pub fn exists(game: isize) -> bool {
    x11::exists(game)
}

pub fn put_behind(window: isize, front: isize) {
    x11::put_below(window, front);
}

pub fn can_be_covered(front: isize, game: Option<isize>) -> bool {
    let screen = |window: isize| x11::monitor_of(window).map(|monitor| monitor.area);
    let same_screen = game.is_none_or(|game| screen(game) == screen(front));
    // The desktop and panels are kept above by the window manager itself, and
    // are no program a player put over the game.
    x11::kind(front) != x11::Kind::Desktop && super::covered(x11::is_above(front), &x11::class(front), same_screen)
}

pub fn ours_has_focus(game: isize, host: isize) -> bool {
    let front = x11::active_window();
    front != 0 && (front == game || front == host)
}

pub fn hide(game: isize) {
    let fullscreen = x11::is_fullscreen(game);
    x11::hide(game);
    // The window manager drops the state on withdrawal. Keep the actual
    // fullscreen state for Resume, including a change made by the player.
    if comes_to_be(|| !x11::is_managed(game)) {
        x11::set_fullscreen(game, fullscreen);
    }
}

pub fn show(game: isize) {
    x11::set_skip_taskbar(game, x11::owner(game).is_some());
    x11::show(game);
    // Put into fullscreen while off the screen, mutter 51 shows the window at
    // the screen's size but where it was under Omoio's bar, its bottom cut off
    // (Resume from Big Picture, 28 December 2026). Asking for fullscreen again
    // changed nothing; a frame put on and taken off again moves it into place.
    if x11::is_fullscreen(game) && comes_to_be(|| x11::is_managed(game)) && !fills_its_screen(game) {
        x11::set_decorated(game, true);
        std::thread::sleep(Duration::from_millis(100));
        x11::set_decorated(game, false);
    }
}

fn fills_its_screen(game: isize) -> bool {
    x11::monitor_of(game).is_some_and(|monitor| x11::geometry(game) == Some(monitor.area))
}

/// Asks the window manager to move focus from the window that had it when
/// the player acted.
pub fn bring_to_front(window: isize, from: isize) -> bool {
    x11::request_activation(window, from)
}

pub fn front() -> isize {
    x11::active_window()
}

pub fn process_of(window: isize) -> u32 {
    x11::pid_of(window)
}

pub fn has_owner(window: isize) -> bool {
    x11::owner(window).is_some()
}

/// X11 has no windows turned off. A window a modal dialog is up over is as
/// good as turned off, so that is what is looked for.
pub fn enabled(window: isize) -> bool {
    !x11::all_windows()
        .into_iter()
        .any(|other| x11::owner(other) == Some(window) && x11::visible(other) && x11::is_modal(other))
}

pub fn off_screen(window: isize) -> bool {
    x11::is_unseen(window) || x11::geometry(window).is_some_and(|rect| rect.left <= -30000 && rect.top <= -30000)
}

pub fn front_belongs_to(processes: &[u32]) -> bool {
    let front = x11::active_window();
    front != 0 && processes.contains(&x11::pid_of(front))
}

/// Whether the window manager has done what it was asked within a moment.
fn comes_to_be(done: impl Fn() -> bool) -> bool {
    let until = std::time::Instant::now() + std::time::Duration::from_millis(250);
    while !done() && std::time::Instant::now() < until {
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    done()
}

/// The last layout Omoio requested for this game window. The desktop can
/// leave fullscreen or minimise it independently between requests.
#[derive(Default)]
pub struct Placement {
    fullscreen: Option<bool>,
    big_picture_start: Option<Instant>,
}

/// An emulator may put its own size back during a Big Picture launch.
const SETTLES: Duration = Duration::from_secs(20);
const ASK_AGAIN: Duration = Duration::from_millis(400);

impl Placement {
    pub fn place(&mut self, game: isize, host: isize, below_bar: Option<(i32, i32, i32, i32)>, big_picture: bool) {
        let fullscreen = below_bar.is_none();
        if self.fullscreen != Some(fullscreen) {
            self.big_picture_start = (fullscreen && big_picture && self.fullscreen.is_none()).then(Instant::now);
            if fullscreen {
                Self::enter_fullscreen(game, host);
            } else {
                x11::set_fullscreen(game, false);
                attach(game, host);
            }
            self.fullscreen = Some(fullscreen);
        } else if let Some(started) = self.big_picture_start {
            self.finish_big_picture_start(game, host, big_picture, started.elapsed());
        }

        let Some((x, y, width, height)) = below_bar else { return };
        if x11::minimised(game) || x11::is_fullscreen(game) {
            return;
        }
        let wanted = crate::win_types::RECT { left: x, top: y, right: x + width, bottom: y + height };
        if width > 0 && height > 0 && x11::geometry(game) != Some(wanted) {
            x11::move_resize(game, x, y, width, height);
        }
    }

    /// One correction during launch. Leaving for the overview or another
    /// program cancels it, including when the player later returns.
    fn finish_big_picture_start(&mut self, game: isize, host: isize, big_picture: bool, elapsed: Duration) {
        let front = x11::active_window();
        if !big_picture || elapsed >= SETTLES || (front != game && front != host) || x11::minimised(game) {
            self.big_picture_start = None;
        } else if front == game && elapsed >= ASK_AGAIN && !x11::is_fullscreen(game) {
            self.big_picture_start = None;
            Self::enter_fullscreen(game, host);
        }
    }

    fn enter_fullscreen(game: isize, host: isize) {
        x11::set_decorated(game, false);
        x11::set_owner(game, 0);
        // A window manager may still classify a former transient as a
        // dialog, which cannot go fullscreen.
        x11::set_normal_type(game);
        x11::set_skip_taskbar(game, false);
        if !x11::is_fullscreen(game) {
            if let Some(monitor) = x11::monitor_of(host) {
                let area = monitor.area;
                if x11::monitor_of(game).is_some_and(|current| current.area != area) {
                    x11::move_resize(game, area.left, area.top, area.right - area.left, area.bottom - area.top);
                }
            }
            x11::set_fullscreen(game, true);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use x11rb::connection::Connection;
    use x11rb::protocol::xproto::{
        AtomEnum, ChangeWindowAttributesAux, ClientMessageEvent, ConnectionExt as _, CreateWindowAux, EventMask, PropMode,
        Window, WindowClass,
    };
    use x11rb::protocol::Event;
    use x11rb::wrapper::ConnectionExt as _;

    fn pause() {
        std::thread::sleep(Duration::from_millis(700));
    }

    /// A program's own window, as Omoio's main window, its menu or a panel.
    fn window(conn: &impl Connection, root: Window, title: &str, kind: Option<&str>, at: (i16, i16, u16, u16)) -> Window {
        let id = conn.generate_id().unwrap();
        let values = CreateWindowAux::new().background_pixel(0x2040a0);
        conn.create_window(0, id, root, at.0, at.1, at.2, at.3, 0, WindowClass::INPUT_OUTPUT, 0, &values).unwrap();
        conn.change_property8(PropMode::REPLACE, id, AtomEnum::WM_NAME, AtomEnum::STRING, title.as_bytes()).unwrap();
        if let Some(kind) = kind {
            let atom = |name: &str| conn.intern_atom(false, name.as_bytes()).unwrap().reply().unwrap().atom;
            conn.change_property32(PropMode::REPLACE, id, atom("_NET_WM_WINDOW_TYPE"), AtomEnum::ATOM, &[atom(kind)])
                .unwrap();
            // A panel along the bottom that keeps the space to itself.
            conn.change_property32(PropMode::REPLACE, id, atom("_NET_WM_STRUT"), AtomEnum::CARDINAL, &[0, 0, 0, u32::from(at.3)])
                .unwrap();
        }
        conn.map_window(id).unwrap();
        conn.flush().unwrap();
        id
    }

    /// The window managers' own list of windows, the lowest first.
    fn stacking(conn: &impl Connection, root: Window) -> Vec<isize> {
        let list = conn.intern_atom(false, b"_NET_CLIENT_LIST_STACKING").unwrap().reply().unwrap().atom;
        let reply = conn.get_property(false, root, list, AtomEnum::ANY, 0, 4096).unwrap().reply().unwrap();
        reply.value32().into_iter().flatten().map(|id| id as isize).collect()
    }

    fn above(order: &[isize], upper: isize, lower: isize) -> bool {
        let at = |window| order.iter().position(|&own| own == window);
        at(upper) > at(lower) && at(lower).is_some()
    }

    fn frame(conn: &impl Connection, window: isize) -> Vec<u32> {
        let extents = conn.intern_atom(false, b"_NET_FRAME_EXTENTS").unwrap().reply().unwrap().atom;
        let reply = conn.get_property(false, window as u32, extents, AtomEnum::ANY, 0, 4).unwrap().reply().unwrap();
        reply.value32().into_iter().flatten().collect()
    }

    /// Simulates the desktop switching windows. A property change gives the
    /// test client a current X server timestamp for the pager request.
    fn select(conn: &impl Connection, root: Window, window: isize) {
        let window = window as Window;
        let atom = |name: &str| conn.intern_atom(false, name.as_bytes()).unwrap().reply().unwrap().atom;
        let clock = atom("_OMOIO_TEST_CLOCK");
        conn.change_window_attributes(window, &ChangeWindowAttributesAux::new().event_mask(EventMask::PROPERTY_CHANGE))
            .unwrap();
        conn.change_property8(PropMode::REPLACE, window, clock, AtomEnum::STRING, b"").unwrap();
        conn.flush().unwrap();
        let time = loop {
            if let Event::PropertyNotify(event) = conn.wait_for_event().unwrap() {
                if event.atom == clock {
                    break event.time;
                }
            }
        };
        let active = ClientMessageEvent::new(32, window, atom("_NET_ACTIVE_WINDOW"), [2, time, 0, 0, 0]);
        conn.send_event(false, root, EventMask::SUBSTRUCTURE_REDIRECT | EventMask::SUBSTRUCTURE_NOTIFY, active).unwrap();
        conn.flush().unwrap();
        assert!(comes_to_be(|| x11::active_window() == window as isize), "desktop selection of {window:#x}");
    }

    /// Needs a window manager and a running emulator whose window stands for
    /// the game's, so it runs only by hand:
    /// `OMOIO_GAME_PID=<pid> OMOIO_GAME_TITLE=<title> cargo test the_game_sits_in_omoios_window -- --ignored --nocapture`
    #[test]
    #[ignore = "needs a window manager and a running emulator"]
    fn the_game_sits_in_omoios_window_and_follows_it() {
        let pid: u32 = std::env::var("OMOIO_GAME_PID").unwrap().parse().unwrap();
        let wanted = std::env::var("OMOIO_GAME_TITLE").unwrap();
        let (conn, screen) = x11rb::connect(None).unwrap();
        let screen = &conn.setup().roots[screen];
        let (root, wide, tall) = (screen.root, screen.width_in_pixels, screen.height_in_pixels);
        let panel = window(&conn, root, "panel", Some("_NET_WM_WINDOW_TYPE_DOCK"), (0, tall as i16 - 40, wide, 40)) as isize;
        let host = window(&conn, root, "Omoio", None, (100, 80, 900, 600)) as isize;
        pause();
        let game = find_window(pid, &|title| title.starts_with(&wanted)).expect("the game's window");
        let mut placement = Placement::default();
        pause();
        let inside = |placement: &mut Placement, what: &str| {
            let at = x11::geometry(host).unwrap();
            let below_bar = Some((at.left, at.top + 30, at.right - at.left, at.bottom - at.top - 30));
            placement.place(game, host, below_bar, false);
            assert!(comes_to_be(|| !x11::is_fullscreen(game)));
            placement.place(game, host, below_bar, false);
            pause();
            let got = x11::geometry(game).unwrap();
            println!("{what}: host {at:?} game {got:?}");
            assert_eq!((got.left, got.top, got.right, got.bottom), (at.left, at.top + 30, at.right, at.bottom), "{what}");
        };
        inside(&mut placement, "placed");
        assert!(frame(&conn, game).iter().all(|&side| side == 0), "no frame: {:?}", frame(&conn, game));
        assert!(x11::has_state(game, "_NET_WM_STATE_SKIP_TASKBAR"), "not in the taskbar");
        assert!(x11::activate(host));
        pause();
        assert!(above(&stacking(&conn, root), game, host), "over Omoio with Omoio in front");
        x11::move_resize(host, 300, 200, 1000, 650);
        pause();
        inside(&mut placement, "moved and resized");
        x11::minimise(host);
        pause();
        assert!(!x11::visible(game), "gone with Omoio");
        x11::restore(host);
        pause();
        assert!(x11::visible(game), "back with Omoio");
        inside(&mut placement, "restored");

        x11::set_fullscreen(host, true);
        pause();
        placement.place(game, host, None, false);
        assert!(bring_to_front(game, x11::active_window()));
        pause();
        let got = x11::geometry(game).unwrap();
        println!("fullscreen: game {got:?}");
        assert_eq!((got.left, got.top, got.right, got.bottom), (0, 0, wide.into(), tall.into()));
        assert!(above(&stacking(&conn, root), game, panel), "over the panel");

        // Omoio's menu over the game, as portal_menu.rs makes it.
        let menu = window(&conn, root, "menu", None, (0, 0, wide, tall)) as isize;
        x11::set_decorated(menu, false);
        x11::set_skip_taskbar(menu, true);
        x11::set_above(menu, true);
        x11::activate(menu);
        pause();
        let order = stacking(&conn, root);
        assert!(above(&order, menu, game), "the menu is over a game that fills the screen: {order:?}");
        x11::hide(menu);
        assert!(x11::activate(game));

        x11::set_fullscreen(host, false);
        pause();
        inside(&mut placement, "back in a window");
        pause();
        assert_eq!(x11::owner(game), Some(host), "Omoio's again");
        hide(game);
        pause();
        assert!(!x11::visible(game));
        show(game);
        pause();
        assert!(x11::visible(game));
        assert!(x11::has_state(game, "_NET_WM_STATE_SKIP_TASKBAR"), "still not in the taskbar after being hidden");
    }

    #[test]
    #[ignore = "needs an isolated EWMH window manager and X server"]
    fn fullscreen_is_independent_and_leaves_focus_and_minimise_to_the_desktop() {
        let (conn, screen) = x11rb::connect(None).unwrap();
        let root = conn.setup().roots[screen].root;
        let atom = |name: &str| conn.intern_atom(false, name.as_bytes()).unwrap().reply().unwrap().atom;
        let host = window(&conn, root, "Omoio", None, (80, 80, 640, 480)) as isize;
        let game = window(&conn, root, "Game", None, (80, 132, 640, 428)) as isize;
        assert!(comes_to_be(|| x11::is_managed(game)));
        let mut placement = Placement::default();
        let below_bar = Some((80, 132, 640, 428));
        placement.place(game, host, below_bar, false);
        let skips_taskbar = || x11::has_state(game, "_NET_WM_STATE_SKIP_TASKBAR");
        assert_eq!(x11::owner(game), Some(host));
        assert!(comes_to_be(skips_taskbar));

        placement.place(game, host, None, false);
        let independent = || {
            let transient = conn
                .get_property(false, game as Window, AtomEnum::WM_TRANSIENT_FOR, AtomEnum::ANY, 0, 1)
                .unwrap()
                .reply()
                .unwrap();
            x11::is_fullscreen(game) && transient.type_ == x11rb::NONE && !skips_taskbar()
        };
        assert!(
            comes_to_be(independent),
            "entering fullscreen: fullscreen {}, owner {:?}, skip taskbar {}",
            x11::is_fullscreen(game),
            x11::owner(game),
            skips_taskbar()
        );
        select(&conn, root, host);
        assert!(bring_to_front(game, host));
        println!("Fullscreen has no owner and appears in the taskbar");

        let menu = window(&conn, root, "Portal", None, (0, 0, 640, 480)) as isize;
        assert!(comes_to_be(|| x11::is_managed(menu)));
        x11::set_skip_taskbar(menu, true);
        x11::set_above(menu, true);
        select(&conn, root, menu);
        assert!(comes_to_be(|| above(&stacking(&conn, root), menu, game)));
        assert!(bring_to_front(game, menu));
        hide(menu);
        println!("The portal stacks over fullscreen and hands focus back explicitly");

        let other = window(&conn, root, "Other app", None, (40, 40, 640, 480)) as isize;
        assert!(comes_to_be(|| x11::is_managed(other)));
        select(&conn, root, other);
        assert!(!bring_to_front(game, host));
        for _ in 0..5 {
            placement.place(game, host, None, false);
            std::thread::sleep(Duration::from_millis(50));
            assert_eq!(x11::active_window(), other);
            assert!(independent());
        }
        println!("Focus stays with the other app");

        // Model the root property while the overview or a Wayland app has
        // focus. This test must have the X server to itself.
        conn.change_property32(PropMode::REPLACE, root, atom("_NET_ACTIVE_WINDOW"), AtomEnum::WINDOW, &[0])
            .unwrap()
            .check()
            .unwrap();
        assert_eq!(x11::active_window(), 0);
        assert!(!bring_to_front(game, 0));
        assert!(!bring_to_front(game, other));
        placement.place(game, host, None, false);
        pause();
        assert_eq!(x11::active_window(), 0);
        println!("An empty active window stays empty");

        select(&conn, root, host);
        assert!(x11::minimise(game));
        assert!(comes_to_be(|| x11::minimised(game)));
        placement.place(game, host, None, false);
        assert!(x11::minimised(game));
        assert_eq!(x11::active_window(), host);
        select(&conn, root, game);
        assert!(comes_to_be(|| !x11::minimised(game)));
        x11::set_fullscreen(game, false);
        assert!(comes_to_be(|| !x11::is_fullscreen(game)));
        pause();
        placement.place(game, host, None, false);
        pause();
        assert!(!x11::is_fullscreen(game));
        println!("The desktop can minimise the game or leave fullscreen");

        let mut big_picture = Placement::default();
        big_picture.place(game, host, None, true);
        assert!(comes_to_be(independent));
        x11::set_fullscreen(game, false);
        assert!(comes_to_be(|| !x11::is_fullscreen(game)));
        big_picture.finish_big_picture_start(game, host, true, ASK_AGAIN);
        assert!(comes_to_be(independent), "the emulator restored its size during launch");
        assert!(big_picture.big_picture_start.is_none(), "one correction");

        let mut big_picture = Placement::default();
        big_picture.place(game, host, None, true);
        select(&conn, root, other);
        big_picture.place(game, host, None, true);
        assert!(big_picture.big_picture_start.is_none(), "switching away cancels the startup correction");
        select(&conn, root, game);
        println!("Big Picture corrects its startup size once and cancels that correction when focus leaves");

        placement.place(game, host, below_bar, false);
        assert_eq!(x11::owner(game), Some(host));
        assert!(comes_to_be(skips_taskbar));
        hide(game);
        show(game);
        assert!(comes_to_be(|| x11::is_managed(game) && skips_taskbar()));
        placement.place(game, host, None, false);
        assert!(
            comes_to_be(independent),
            "after re-entering fullscreen: fullscreen {}, owner {:?}, skip taskbar {}",
            x11::is_fullscreen(game),
            x11::owner(game),
            skips_taskbar()
        );
        hide(game);
        show(game);
        assert!(comes_to_be(independent));
        println!("Resume keeps the taskbar and fullscreen state for each layout");

        // Another program came over Omoio while the game filled the screen,
        // and the player came back to the game and leaves fullscreen
        // (session::raise_omoio_for_game).
        pause();
        select(&conn, root, other);
        select(&conn, root, game);
        assert!(bring_to_front(host, game));
        placement.place(game, host, below_bar, false);
        assert!(comes_to_be(|| !x11::is_fullscreen(game)));
        assert!(bring_to_front(game, host));
        placement.place(game, host, below_bar, false);
        pause();
        let order = stacking(&conn, root);
        assert!(above(&order, host, other) && above(&order, game, host), "Omoio and its game on top: {order:?}");
        println!("Leaving fullscreen brings Omoio up with the game");
    }
}
