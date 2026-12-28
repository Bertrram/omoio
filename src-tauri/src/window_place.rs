//! Opens Omoio where it was, on the screen it was on.
//!
//! The place is the one Windows keeps for the window when it is neither
//! maximised nor minimised (`GetWindowPlacement`), in real pixels, so a
//! window closed while maximised still knows its size before that. A game's
//! picture follows Omoio's window, so this is the game's screen too.

use crate::core::settings::{Settings, WindowPlace as Place};
use tauri::{AppHandle, Manager, WebviewWindow};
#[cfg(windows)]
use windows::Win32::Foundation::{HWND, RECT};
#[cfg(windows)]
use windows::Win32::Graphics::Gdi::{GetMonitorInfoW, MonitorFromRect, MONITORINFO, MONITOR_DEFAULTTONEAREST};
#[cfg(windows)]
use windows::Win32::UI::WindowsAndMessaging::{
    GetWindowPlacement, SetWindowPos, SWP_NOACTIVATE, SWP_NOSIZE, SWP_NOZORDER, SW_SHOWMAXIMIZED, SW_SHOWMINIMIZED,
    WINDOWPLACEMENT, WPF_RESTORETOMAXIMIZED,
};

/// The part of a screen a window can have, without the taskbar.
#[derive(Debug, Clone, Copy)]
struct Area {
    x: i32,
    y: i32,
    width: i32,
    height: i32,
    scale: f64,
}

/// The smallest Omoio's window goes, before the screen's scale
/// (tauri.conf.json).
const SMALLEST: (f64, f64) = (960.0, 600.0);

/// Where a window saved at `saved` goes on the screens there are now. `None`
/// when its middle is on none of them, as with a TV that is off, and Omoio
/// then stays in the middle of the main one. Screens aren't told by name,
/// since Windows numbers them anew.
fn placed(saved: Place, screens: &[Area]) -> Option<Place> {
    let middle = (saved.x + saved.width / 2, saved.y + saved.height / 2);
    let screen = screens.iter().find(|screen| {
        (screen.x..screen.x + screen.width).contains(&middle.0) && (screen.y..screen.y + screen.height).contains(&middle.1)
    })?;
    let fit = |size: i32, smallest: f64, room: i32| size.max((smallest * screen.scale) as i32).min(room);
    let width = fit(saved.width, SMALLEST.0, screen.width);
    let height = fit(saved.height, SMALLEST.1, screen.height);
    Some(Place {
        x: saved.x.clamp(screen.x, screen.x + screen.width - width),
        y: saved.y.clamp(screen.y, screen.y + screen.height - height),
        width,
        height,
        maximized: saved.maximized,
    })
}

#[cfg(windows)]
/// Windows gives that place counted from the corner of the part without the
/// taskbar, which a taskbar at the top or left moves.
fn from_corner(rect: RECT) -> (i32, i32) {
    let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
    // SAFETY: both only read the rectangle and fill in the struct given.
    let known = unsafe { GetMonitorInfoW(MonitorFromRect(&rect, MONITOR_DEFAULTTONEAREST), &mut info) };
    if !known.as_bool() {
        return (0, 0);
    }
    (info.rcWork.left - info.rcMonitor.left, info.rcWork.top - info.rcMonitor.top)
}

#[cfg(windows)]
/// Tauri brings its own version of the `windows` crate, so its handle is
/// taken over by value.
fn handle(window: &WebviewWindow) -> Option<HWND> {
    window.hwnd().ok().map(|hwnd| HWND(hwnd.0))
}

#[cfg(windows)]
fn now(hwnd: HWND) -> Option<Place> {
    let mut found = WINDOWPLACEMENT { length: size_of::<WINDOWPLACEMENT>() as u32, ..Default::default() };
    // SAFETY: the handle is Omoio's own window's, and the struct has the size
    // it says.
    unsafe { GetWindowPlacement(hwnd, &mut found) }.ok()?;
    let rect = found.rcNormalPosition;
    let (right, down) = from_corner(rect);
    let shown = found.showCmd as i32;
    Some(Place {
        x: rect.left + right,
        y: rect.top + down,
        width: rect.right - rect.left,
        height: rect.bottom - rect.top,
        maximized: shown == SW_SHOWMAXIMIZED.0 || (shown == SW_SHOWMINIMIZED.0 && found.flags.contains(WPF_RESTORETOMAXIMIZED)),
    })
}

/// Keeps where the window is, before anything that ends Omoio or fills the
/// screen with it. A window that fills the screen has no place of its own,
/// so the one kept before stays.
pub fn keep(app: &AppHandle) {
    let Some(window) = app.get_webview_window("main") else {
        return;
    };
    if window.is_fullscreen().unwrap_or(true) {
        return;
    }
    let (Some(place), Ok(file)) = (handle(&window).and_then(now), crate::commands::settings_path(app)) else {
        return;
    };
    if Settings::load(&file).window == Some(place) {
        return;
    }
    if let Err(why) = Settings::edit(&file, |settings| settings.window = Some(place)) {
        crate::omoio_log::line(&format!("couldn't keep the window's place: {why}"));
    }
}

/// Puts the window where it was, before anything is shown in it.
pub fn restore(app: &AppHandle) {
    let Some(window) = app.get_webview_window("main") else {
        return;
    };
    let saved = crate::commands::settings_path(app).ok().and_then(|file| Settings::load(&file).window);
    let screens: Vec<Area> = window
        .available_monitors()
        .unwrap_or_default()
        .iter()
        .map(|screen| {
            let area = screen.work_area();
            Area {
                x: area.position.x,
                y: area.position.y,
                width: area.size.width as i32,
                height: area.size.height as i32,
                scale: screen.scale_factor(),
            }
        })
        .collect();
    let (Some(place), Some(hwnd)) = (saved.and_then(|saved| placed(saved, &screens)), handle(&window)) else {
        return;
    };
    put(hwnd, place);
    if place.maximized {
        let _ = window.maximize();
    }
}

#[cfg(windows)]
/// Moved first and sized after, since a window that comes to a screen with
/// another scale is sized anew by Windows on the way.
fn put(hwnd: HWND, place: Place) {
    // SAFETY: the handle is Omoio's own window's.
    unsafe {
        let _ = SetWindowPos(hwnd, None, place.x, place.y, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE);
        let _ = SetWindowPos(hwnd, None, place.x, place.y, place.width, place.height, SWP_NOZORDER | SWP_NOACTIVATE);
    }
}

/// On Linux the window itself is what a place is read from and put on: Tauri
/// gives the outer corner and the inner size, and takes them back the same.
#[cfg(target_os = "linux")]
fn handle(window: &WebviewWindow) -> Option<WebviewWindow> {
    Some(window.clone())
}

#[cfg(target_os = "linux")]
fn now(window: WebviewWindow) -> Option<Place> {
    let at = window.outer_position().ok()?;
    let size = window.inner_size().ok()?;
    let current = Place { x: at.x, y: at.y, width: size.width as i32, height: size.height as i32, maximized: false };
    let before = crate::commands::settings_path(window.app_handle()).ok().and_then(|file| Settings::load(&file).window);
    kept(window.is_minimized().unwrap_or(false), window.is_maximized().unwrap_or(false), current, before)
}

/// What is kept of a window. X11 doesn't say where a maximised or minimised
/// window would be otherwise, so the place from before stays.
#[cfg(target_os = "linux")]
fn kept(minimised: bool, maximised: bool, current: Place, before: Option<Place>) -> Option<Place> {
    if minimised {
        return before;
    }
    if maximised {
        return Some(Place { maximized: true, ..before.unwrap_or(current) });
    }
    Some(current)
}

#[cfg(target_os = "linux")]
fn put(window: WebviewWindow, place: Place) {
    let _ = window.set_position(tauri::PhysicalPosition::new(place.x, place.y));
    let _ = window.set_size(tauri::PhysicalSize::new(place.width.max(0) as u32, place.height.max(0) as u32));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn area(x: i32, y: i32, width: i32, height: i32) -> Area {
        Area { x, y, width, height, scale: 1.0 }
    }

    fn place(x: i32, y: i32, width: i32, height: i32) -> Place {
        Place { x, y, width, height, maximized: false }
    }

    #[test]
    fn a_window_goes_back_to_the_screen_its_middle_was_on() {
        let main = area(0, 0, 2560, 1400);
        let left = area(-1920, 0, 1920, 1040);
        let on_the_left = place(-1700, 100, 1280, 820);
        assert_eq!(placed(on_the_left, &[main, left]), Some(on_the_left));
        assert_eq!(placed(on_the_left, &[main]), None, "that screen is off");
        // Half over the edge: pushed onto the screen that has its middle.
        assert_eq!(placed(place(-600, 100, 1280, 820), &[main, left]), Some(place(0, 100, 1280, 820)));
        assert_eq!(placed(on_the_left, &[]), None);
    }

    #[cfg(windows)]
    /// Against Windows itself, with a window nobody sees.
    #[test]
    fn a_window_put_somewhere_is_found_there_and_never_drifts() {
        use windows::core::w;
        use windows::Win32::UI::WindowsAndMessaging::{CreateWindowExW, DestroyWindow, WINDOW_EX_STYLE, WS_POPUP};
        // SAFETY: a plain window of Windows' own class, gone at the end.
        let window =
            unsafe { CreateWindowExW(WINDOW_EX_STYLE(0), w!("STATIC"), None, WS_POPUP, 0, 0, 10, 10, None, None, None, None) }
                .unwrap();
        for wanted in [place(40, 60, 1000, 640), place(0, 0, 960, 600)] {
            put(window, wanted);
            assert_eq!(now(window), Some(wanted));
            put(window, now(window).unwrap());
            assert_eq!(now(window), Some(wanted), "the same after another start");
        }
        unsafe { DestroyWindow(window) }.unwrap();
    }

    #[test]
    fn a_window_fits_a_screen_that_got_smaller() {
        assert_eq!(placed(place(100, 100, 2000, 1300), &[area(0, 0, 1280, 720)]), None, "its middle is off it");
        assert_eq!(placed(place(0, 0, 2000, 1300), &[area(0, 0, 1280, 720)]), Some(place(0, 0, 1280, 720)));
        assert_eq!(placed(place(10, 10, 300, 200), &[area(0, 0, 1920, 1040)]), Some(place(10, 10, 960, 600)));
        let tv = Area { scale: 2.0, ..area(0, 0, 3840, 2100) };
        assert_eq!(placed(place(0, 0, 960, 600), &[tv]), Some(place(0, 0, 1920, 1200)), "at the screen's own scale");
        let filling = Place { maximized: true, ..place(0, 0, 1280, 820) };
        assert!(placed(filling, &[area(0, 0, 1920, 1040)]).unwrap().maximized);
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn a_maximised_or_minimised_window_keeps_the_place_from_before() {
        let (before, current) = (place(10, 20, 1280, 800), place(0, 0, 1920, 1040));
        assert_eq!(kept(false, false, current, Some(before)), Some(current));
        assert_eq!(kept(false, true, current, Some(before)), Some(Place { maximized: true, ..before }));
        assert_eq!(kept(false, true, current, None), Some(Place { maximized: true, ..current }));
        assert_eq!(kept(true, false, current, Some(before)), Some(before));
        assert_eq!(kept(true, false, current, None), None);
    }
}
