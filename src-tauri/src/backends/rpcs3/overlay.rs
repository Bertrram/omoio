//! Putting the game picture inside Omoio's window.
//!
//! RPCS3 stays its own process, as it must. What changes is where its window
//! sits: stripped of its frame, owned by Omoio, and parked exactly over the
//! content area, so playing a game looks like part of the app rather than a
//! second program appearing.
//!
//! Reparenting the window into ours was tried first and does not work: Tauri
//! draws through WebView2, which composites over native child windows whatever
//! their z-order, so the game ran but stayed invisible. Owning the window
//! instead keeps it above the webview and out of the taskbar.

#[cfg(any(windows, test))]
use std::sync::Mutex;
#[cfg(any(windows, test))]
use std::time::{Duration, Instant};
#[cfg(windows)]
use windows::core::BOOL;
#[cfg(windows)]
use windows::Win32::Foundation::{HWND, LPARAM};
#[cfg(windows)]
use windows::Win32::Graphics::Gdi::{MonitorFromWindow, MONITOR_DEFAULTTONEAREST};
#[cfg(windows)]
use windows::Win32::UI::Input::KeyboardAndMouse::{
    SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYBD_EVENT_FLAGS, KEYEVENTF_KEYUP, VK_LMENU,
};
#[cfg(windows)]
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetForegroundWindow, GetWindow, GetWindowLongPtrW, GetWindowThreadProcessId, IsHungAppWindow,
    IsIconic, IsWindow, IsWindowVisible, SetForegroundWindow, SetWindowLongPtrW, SetWindowPos, ShowWindow, ShowWindowAsync,
    GWLP_HWNDPARENT, GWL_EXSTYLE, GWL_STYLE, GW_HWNDPREV, GW_OWNER, HWND_TOP, SHOW_WINDOW_CMD, SWP_ASYNCWINDOWPOS, SWP_FRAMECHANGED, SWP_NOACTIVATE,
    SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER, SW_HIDE, SW_SHOW, SW_SHOWNA, WS_CAPTION, WS_EX_TOPMOST, WS_POPUP, WS_SYSMENU,
    WS_THICKFRAME, WS_VISIBLE,
};
#[cfg(target_os = "linux")]
#[path = "overlay_linux.rs"]
mod linux;
#[cfg(target_os = "linux")]
pub use linux::*;

#[cfg(windows)]
struct Search<'a> {
    pid: u32,
    is_game: &'a dyn Fn(&str) -> bool,
    found: Option<HWND>,
}

#[cfg(windows)]
unsafe extern "system" fn visit(window: HWND, state: LPARAM) -> BOOL {
    let search = unsafe { &mut *(state.0 as *mut Search) };
    let mut owner = 0u32;
    unsafe { GetWindowThreadProcessId(window, Some(&mut owner)) };

    if owner == search.pid && unsafe { IsWindowVisible(window) }.as_bool() && is_game_window(window, search.is_game) {
        search.found = Some(window);
        return BOOL(0); // stop at the first one
    }
    BOOL(1)
}

#[cfg(windows)]
/// Whether a window can be the game's. An emulator's dialogs have an owner;
/// `is_game` tells its game window from its other windows without one. With
/// RPCS3's interface showing, as for a Skylanders game's portal, those are
/// its main window, shown for a moment before it is hidden, and on a game's
/// first start a progress window that comes and goes before the game's.
/// Taking that one for the game, Omoio saw it close and quit RPCS3 under the
/// game.
fn is_game_window(window: HWND, is_game: &dyn Fn(&str) -> bool) -> bool {
    let owned = unsafe { GetWindow(window, GW_OWNER) }.is_ok();
    !owned && is_game(&crate::backends::qt::title(window))
}

#[cfg(windows)]
/// The emulator's game window for a given process. Called on a timer while
/// the game boots, because the window only appears once it has something to
/// show.
pub fn find_window(pid: u32, is_game: &dyn Fn(&str) -> bool) -> Option<isize> {
    let mut search = Search { pid, is_game, found: None };
    let _ = unsafe { EnumWindows(Some(visit), LPARAM(&mut search as *mut Search as isize)) };
    search.found.map(|hwnd| hwnd.0 as isize)
}

#[cfg(windows)]
/// Whether the process has a game window with nobody to play in it: one that
/// shows, or one an Omoio that crashed left hidden behind Big Picture. A
/// hidden one counts only when the emulator shows no window by which it could
/// be closed: with one of its own up, Dolphin and Azahar can keep a hidden
/// window called like the game's with no game running.
pub fn has_game_window(pid: u32, is_game: &dyn Fn(&str) -> bool) -> bool {
    use crate::backends::qt::{all_windows, owned_by, title, visible};
    let windows: Vec<(bool, bool)> = all_windows(pid)
        .into_iter()
        .filter(|&window| !owned_by(pid, window))
        .map(|window| {
            // One minimised is far off the screen as well, and can be opened.
            let in_sight = unsafe { IsIconic(window) }.as_bool() || !off_screen(window.0 as isize);
            (is_game(&title(window)), visible(window) && in_sight)
        })
        .collect();
    game_among(&windows)
}

/// `has_game_window` by whether each window is called like the game's, and
/// whether it shows.
fn game_among(windows: &[(bool, bool)]) -> bool {
    let nothing_shows = !windows.iter().any(|&(_, shows)| shows);
    windows.iter().any(|&(game, shows)| game && (shows || nothing_shows))
}

#[cfg(windows)]
/// Takes the frame off the game window and makes Omoio its owner, so it rides
/// above Omoio, minimises with it, and never gets its own taskbar button.
pub fn attach(game: isize, host: isize) {
    let game = HWND(game as *mut _);
    unsafe {
        let style = GetWindowLongPtrW(game, GWL_STYLE);
        let stripped = style
            & !((WS_CAPTION.0 | WS_THICKFRAME.0 | WS_SYSMENU.0) as isize)
            | ((WS_POPUP.0 | WS_VISIBLE.0) as isize);
        SetWindowLongPtrW(game, GWL_STYLE, stripped);
        SetWindowLongPtrW(game, GWLP_HWNDPARENT, host);
    }
}

#[cfg(windows)]
/// Takes the game window back if it slipped out of Omoio's: RPCS3 puts its
/// frame back when the game leaves RPCS3's own fullscreen, and the game then
/// sat in a window of its own over Omoio. Left as it is when it is still in.
pub fn keep(game: isize, host: isize) {
    let window = HWND(game as *mut _);
    let frame = (WS_CAPTION.0 | WS_THICKFRAME.0 | WS_SYSMENU.0) as isize;
    unsafe {
        let style = GetWindowLongPtrW(window, GWL_STYLE);
        if style & frame != 0 {
            SetWindowLongPtrW(window, GWL_STYLE, style & !frame | WS_POPUP.0 as isize);
            let _ = SetWindowPos(
                window,
                None,
                0,
                0,
                0,
                0,
                SWP_FRAMECHANGED | SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
            );
        }
        if GetWindowLongPtrW(window, GWLP_HWNDPARENT) != host {
            SetWindowLongPtrW(window, GWLP_HWNDPARENT, host);
        }
    }
}

/// Puts the game's window back over Omoio's when it lies under it, and says
/// whether it did.
///
/// Windows keeps a window over its owner, but here the owner is given after
/// both windows are up, which doesn't move either. Nor does the front show
/// it: a window can have it and still lie under another. It goes right over
/// Omoio's window and no higher, so a program the player went to stays over
/// both. One of the two minimised is left alone.
#[cfg(windows)]
pub fn keep_over(game: isize, host: isize) -> bool {
    let (window, omoio) = (HWND(game as *mut _), HWND(host as *mut _));
    if unsafe { IsIconic(window).as_bool() || IsIconic(omoio).as_bool() } || !is_under(game, host) {
        return false;
    }
    let mut how = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE;
    // As in `set_shown`: a hung window is never waited for.
    if unsafe { IsHungAppWindow(window) }.as_bool() {
        how |= SWP_ASYNCWINDOWPOS;
    }
    let above = unsafe { GetWindow(omoio, GW_HWNDPREV) }.unwrap_or(HWND_TOP);
    unsafe { SetWindowPos(window, Some(above), 0, 0, 0, 0, how) }.is_ok()
}

#[cfg(windows)]
/// Whether `window` lies under `other`, by the order Windows lists the
/// windows in, from the top down. Not when either isn't listed.
fn is_under(window: isize, other: isize) -> bool {
    unsafe extern "system" fn list(window: HWND, all: LPARAM) -> BOOL {
        unsafe { &mut *(all.0 as *mut Vec<isize>) }.push(window.0 as isize);
        BOOL(1)
    }
    let mut all: Vec<isize> = Vec::new();
    let _ = unsafe { EnumWindows(Some(list), LPARAM(&mut all as *mut Vec<isize> as isize)) };
    let at = |wanted: isize| all.iter().position(|&each| each == wanted);
    matches!((at(window), at(other)), (Some(window), Some(other)) if window > other)
}

#[cfg(windows)]
/// Whether the window is still there.
pub fn exists(game: isize) -> bool {
    unsafe { IsWindow(Some(HWND(game as *mut _))) }.as_bool()
}

#[cfg(windows)]
/// Puts one of Omoio's windows right behind `front`, another program's, where
/// it stays the size it is. On the window's own thread.
pub fn put_behind(window: isize, front: isize) {
    let how = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE;
    let _ = unsafe { SetWindowPos(HWND(window as *mut _), Some(HWND(front as *mut _)), 0, 0, 0, 0, how) };
}

#[cfg(windows)]
/// Whether a menu above everything over the `game` covers `front`, another
/// program's window, and so has to go behind it.
pub fn can_be_covered(front: isize, game: Option<isize>) -> bool {
    let window = HWND(front as *mut _);
    let screen = |window: HWND| unsafe { MonitorFromWindow(window, MONITOR_DEFAULTTONEAREST) };
    let topmost = unsafe { GetWindowLongPtrW(window, GWL_EXSTYLE) } & WS_EX_TOPMOST.0 as isize != 0;
    let same_screen = game.is_none_or(|game| screen(HWND(game as *mut _)) == screen(window));
    covered(topmost, &crate::backends::qt::class(window), same_screen)
}

/// `can_be_covered` by what the window is. One above everything, such as the
/// taskbar, the Start menu or the list Alt and Tab show, comes over the menu
/// by itself, and a window placed behind it is put above everything again.
/// Behind the desktop is behind the game as well: the menu would be gone from
/// sight with the game still deaf.
fn covered(topmost: bool, class: &str, same_screen: bool) -> bool {
    !topmost && same_screen && !["Progman", "WorkerW"].contains(&class)
}

#[cfg(windows)]
/// Whether the game or Omoio is the window being used.
///
/// The key is read globally, because the game holds the keyboard and Omoio
/// never sees a key of its own. Without this check F11 in a browser would drag
/// the game to fullscreen behind it, which is worse than not having the
/// shortcut at all.
pub fn ours_has_focus(game: isize, host: isize) -> bool {
    use windows::Win32::UI::WindowsAndMessaging::{GetAncestor, GetForegroundWindow, GA_ROOT};

    let front = unsafe { GetForegroundWindow() };
    if front.0.is_null() {
        return false;
    }
    let root = unsafe { GetAncestor(front, GA_ROOT) };
    let front = front.0 as isize;
    let root = root.0 as isize;
    front == game || front == host || root == game || root == host
}

#[cfg(windows)]
/// Takes the game picture off the screen without touching the game. Hiding
/// the window in front hands the keyboard on to another window, which
/// Windows picks ("ShowWindow function", SW_HIDE: "Hides the window and
/// activates another window"). Big Picture gives its own window the front
/// straight after.
pub fn hide(game: isize) {
    set_shown(HWND(game as *mut _), SW_HIDE);
}

#[cfg(windows)]
/// ShowWindow waits for the thread the window belongs to, for ever when that
/// has hung, and would take Omoio down with the emulator. One Windows calls
/// hung is asked without waiting ("ShowWindowAsync function", Remarks,
/// Microsoft Learn). Only then, since callers count on the change being made
/// by the time they go on.
fn set_shown(game: HWND, how: SHOW_WINDOW_CMD) {
    unsafe {
        let _ = if IsHungAppWindow(game).as_bool() { ShowWindowAsync(game, how) } else { ShowWindow(game, how) };
    }
}

#[cfg(windows)]
/// Puts the game picture back. With `activate` it takes the keyboard as
/// well, which Omoio may hand over because its own window is the one in
/// front at that moment.
pub fn show(game: isize, activate: bool) {
    set_shown(HWND(game as *mut _), if activate { SW_SHOW } else { SW_SHOWNA });
    if activate {
        focus(game);
    }
}

#[cfg(windows)]
/// Gives the game the keyboard, and with it the pad: RPCS3 reads the pad
/// only while its window is the one in front. Windows allows this only from
/// the program in front, so it is asked for only when that is Omoio.
pub fn focus(game: isize) {
    bring_to_front(game);
}

#[cfg(windows)]
/// Puts `window` in front, and says whether it is in front afterwards.
///
/// SetForegroundWindow works only for the program in front, or one that
/// had the last keyboard or mouse input, among a few others, and says so
/// when it is refused ("SetForegroundWindow function", Remarks, Microsoft
/// Learn, read 14 October 2026). A game played with a pad alone, as in Big
/// Picture, gives Omoio no such input: Omoio reads the pad itself, and a
/// pad's state is asked for (XInputGetState), not sent to any window. So
/// once something else is in front, a plain call fails, and before
/// 14 October 2026 that went unnoticed. "The system automatically enables
/// calls to SetForegroundWindow if the user presses the ALT key"
/// ("LockSetForegroundWindow function", Remarks), so a press of Alt goes
/// first when the plain call is refused. It goes to the window in front at
/// that moment, which callers allow to be only Omoio's, the emulator's own
/// main window or none; one with a menu bar may mark its menu for that
/// moment (on the test list of 14 October 2026). Tao
/// does the same to bring Tauri's windows forward (`force_window_active`,
/// platform_impl/windows/window.rs, tao 0.35.3), and so do the emulators'
/// own hand-backs. Callers decide first whether the front may be taken at
/// all: never from another program.
pub fn bring_to_front(window: isize) -> bool {
    let hwnd = HWND(window as *mut _);
    if unsafe { SetForegroundWindow(hwnd) }.as_bool() && front() == window {
        return true;
    }
    if !may_press_alt(&mut PRESSED.lock().unwrap_or_else(std::sync::PoisonError::into_inner), Instant::now()) {
        return false;
    }
    let alt = |flags| INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: VK_LMENU, dwFlags: flags, ..Default::default() } },
    };
    let presses = [alt(KEYBD_EVENT_FLAGS(0)), alt(KEYEVENTF_KEYUP)];
    unsafe {
        SendInput(&presses, std::mem::size_of::<INPUT>() as i32);
        let _ = SetForegroundWindow(hwnd);
    }
    front() == window
}

#[cfg(any(windows, test))]
/// At most this many presses of Alt in `PRESS_SPELL`, whoever asks. Each
/// hand-over watches only briefly, but Omoio's window coming to the front
/// starts one too, so something that kept taking the front from the game
/// would otherwise be answered with Alt after Alt for as long as it went on.
const PRESSES: usize = 6;
#[cfg(any(windows, test))]
const PRESS_SPELL: Duration = Duration::from_secs(10);

#[cfg(any(windows, test))]
static PRESSED: Mutex<Vec<Instant>> = Mutex::new(Vec::new());

#[cfg(any(windows, test))]
/// Whether another press of Alt fits in the spell, and if so counts it.
fn may_press_alt(pressed: &mut Vec<Instant>, now: Instant) -> bool {
    pressed.retain(|&at| now.duration_since(at) < PRESS_SPELL);
    if pressed.len() >= PRESSES {
        return false;
    }
    pressed.push(now);
    true
}

#[cfg(windows)]
/// Whether a button of the mouse is down now, whichever hand it is set for.
pub fn mouse_down() -> bool {
    use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_LBUTTON, VK_RBUTTON};
    [VK_LBUTTON, VK_RBUTTON].iter().any(|key| unsafe { GetAsyncKeyState(i32::from(key.0)) } as u16 & 0x8000 != 0)
}

#[cfg(windows)]
/// The window in front, or 0 for none. Windows has none for a moment while
/// one window loses the front to another ("GetForegroundWindow function",
/// Return value, Microsoft Learn).
pub fn front() -> isize {
    unsafe { GetForegroundWindow() }.0 as isize
}

#[cfg(windows)]
/// The process a window belongs to, 0 for none.
pub fn process_of(window: isize) -> u32 {
    let mut pid = 0u32;
    unsafe { GetWindowThreadProcessId(HWND(window as *mut _), Some(&mut pid)) };
    pid
}

#[cfg(windows)]
/// Whether another window owns this one, as a program owns its dialogs and
/// messages.
pub fn has_owner(window: isize) -> bool {
    unsafe { GetWindow(HWND(window as *mut _), GW_OWNER) }.is_ok()
}

#[cfg(windows)]
/// Whether the window can be used, which it can't while a message has to be
/// answered first.
pub fn enabled(window: isize) -> bool {
    unsafe { windows::Win32::UI::Input::KeyboardAndMouse::IsWindowEnabled(HWND(window as *mut _)) }.as_bool()
}

#[cfg(windows)]
/// Whether the window sits where Omoio puts an emulator's windows it works
/// in out of sight, at -32000 (backends/qt.rs, `out_of_sight`), or past it,
/// as Cemu's starts (backends/cemu/mod.rs). Nothing there is for the player
/// to read.
pub fn off_screen(window: isize) -> bool {
    let mut rect = windows::Win32::Foundation::RECT::default();
    unsafe { windows::Win32::UI::WindowsAndMessaging::GetWindowRect(HWND(window as *mut _), &mut rect) }.is_ok()
        && rect.left <= -30000
        && rect.top <= -30000
}

#[cfg(windows)]
/// Whether the window in front belongs to one of these processes. Asked by
/// process rather than by window, so the portal menu and the emulator's own
/// dialogs count as Omoio's too.
pub fn front_belongs_to(processes: &[u32]) -> bool {
    let front = unsafe { GetForegroundWindow() };
    if front.0.is_null() {
        return false;
    }
    let mut owner = 0u32;
    unsafe { GetWindowThreadProcessId(front, Some(&mut owner)) };
    processes.contains(&owner)
}

#[cfg(windows)]
pub fn place(game: isize, x: i32, y: i32, width: i32, height: i32) {
    if width <= 0 || height <= 0 {
        return;
    }
    // Asked every 400 ms while a game runs (session.rs, `watch`). A window
    // already where it belongs isn't sent the move again: each one is a
    // message the emulator's window thread has to answer, which Dolphin's
    // also runs its interface on, and players reported "constant periodical
    // lags" on the Wii (Discord, ShadowMasterHDX, December 2026). That these
    // moves caused it is not shown.
    let mut rect = windows::Win32::Foundation::RECT::default();
    let read = unsafe { windows::Win32::UI::WindowsAndMessaging::GetWindowRect(HWND(game as *mut _), &mut rect) }.is_ok();
    if read && (rect.left, rect.top, rect.right - rect.left, rect.bottom - rect.top) == (x, y, width, height) {
        return;
    }
    let window = HWND(game as *mut _);
    // Not activated and not reordered: moving the picture should never
    // steal focus from whatever the user is doing.
    let mut how = SWP_NOACTIVATE | SWP_NOZORDER;
    // As in `set_shown`: a hung window is never waited for.
    if unsafe { IsHungAppWindow(window) }.as_bool() {
        how |= SWP_ASYNCWINDOWPOS;
    }
    let _ = unsafe { SetWindowPos(window, None, x, y, width, height, how) };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_an_ordinary_window_over_the_game_can_be_covered() {
        assert!(covered(false, "Chrome_WidgetWin_1", true));
        assert!(!covered(true, "Shell_TrayWnd", true), "above everything already");
        assert!(!covered(false, "Chrome_WidgetWin_1", false), "on the other screen");
        assert!(!covered(false, "Progman", true) && !covered(false, "WorkerW", true), "the desktop");
    }

    #[test]
    fn a_hidden_game_counts_only_with_nothing_else_showing() {
        assert!(game_among(&[(true, true), (false, false)]));
        assert!(game_among(&[(false, false), (true, false)]), "left behind Big Picture");
        assert!(!game_among(&[(false, true), (true, false)]), "the emulator is open with no game in it");
        assert!(!game_among(&[(false, true)]) && !game_among(&[]));
    }

    #[cfg(windows)]
    #[test]
    fn a_game_under_omoio_is_put_right_over_it_and_no_higher() {
        use windows::core::w;
        use windows::Win32::UI::WindowsAndMessaging::{CreateWindowExW, DestroyWindow, WINDOW_EX_STYLE};
        // Never shown, which leaves their order as it is for shown ones.
        let make = || unsafe {
            CreateWindowExW(WINDOW_EX_STYLE(0), w!("Static"), w!("Omoio test"), WS_POPUP, 0, 0, 10, 10, None, None, None, None)
        };
        let (game, omoio, other) = (make().unwrap(), make().unwrap(), make().unwrap());
        let at = |window: HWND| window.0 as isize;
        let how = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE;
        // Another program on top, then Omoio, then the game.
        unsafe {
            SetWindowPos(omoio, Some(other), 0, 0, 0, 0, how).unwrap();
            SetWindowPos(game, Some(omoio), 0, 0, 0, 0, how).unwrap();
            SetWindowLongPtrW(game, GWLP_HWNDPARENT, at(omoio));
        }
        assert!(is_under(at(game), at(omoio)), "being given an owner moves neither");

        assert!(keep_over(at(game), at(omoio)));
        assert!(is_under(at(omoio), at(game)));
        assert!(is_under(at(game), at(other)), "the other program stays over both");
        assert!(!keep_over(at(game), at(omoio)), "nothing to do");
        for window in [game, omoio, other] {
            let _ = unsafe { DestroyWindow(window) };
        }
    }

    #[test]
    fn alt_is_pressed_at_most_six_times_in_ten_seconds() {
        let start = Instant::now();
        let mut pressed = Vec::new();
        for _ in 0..PRESSES {
            assert!(may_press_alt(&mut pressed, start));
        }
        assert!(!may_press_alt(&mut pressed, start + Duration::from_secs(9)));
        // Once the first ones are ten seconds old there is room again.
        assert!(may_press_alt(&mut pressed, start + PRESS_SPELL));
        assert_eq!(pressed.len(), 1);
    }
}
