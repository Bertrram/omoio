//! The few Windows types shared code passes around, and on Linux their
//! stand-ins of the same shape, so the code that only carries them needs no
//! cfg. A window on Linux is its X11 id kept where Windows keeps the handle;
//! everything done with it goes through x11.rs.

#[cfg(windows)]
#[allow(unused_imports)]
pub use windows::Win32::Foundation::{HWND, LPARAM, POINT, RECT, WPARAM};

#[cfg(target_os = "linux")]
pub use linux::*;

#[cfg(target_os = "linux")]
#[allow(dead_code, non_snake_case, clippy::upper_case_acronyms)]
mod linux {
    use crate::x11;

    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub struct HWND(pub *mut std::ffi::c_void);

    impl Default for HWND {
        fn default() -> Self {
            Self(std::ptr::null_mut())
        }
    }

    impl HWND {
        pub fn of(window: isize) -> Self {
            Self(window as *mut _)
        }
        pub fn id(self) -> isize {
            self.0 as isize
        }
    }

    #[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
    pub struct RECT {
        pub left: i32,
        pub top: i32,
        pub right: i32,
        pub bottom: i32,
    }

    #[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
    pub struct POINT {
        pub x: i32,
        pub y: i32,
    }

    #[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
    pub struct WPARAM(pub usize);

    #[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
    pub struct LPARAM(pub isize);

    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub struct BOOL(pub i32);

    impl BOOL {
        pub fn as_bool(self) -> bool {
            self.0 != 0
        }
    }

    pub const WM_CLOSE: u32 = 0x0010;

    /// Only a close can be asked of a window from outside on Linux, so any
    /// other message is refused.
    pub fn PostMessageW(window: Option<HWND>, message: u32, _: WPARAM, _: LPARAM) -> Result<(), ()> {
        match window {
            Some(window) if message == WM_CLOSE && x11::close(window.id()) => Ok(()),
            _ => Err(()),
        }
    }

    /// X11 keeps no word on whether a program answers.
    pub fn IsHungAppWindow(_: HWND) -> BOOL {
        BOOL(0)
    }

    pub fn GetForegroundWindow() -> HWND {
        HWND::of(x11::active_window())
    }

    pub fn SetForegroundWindow(window: HWND) -> BOOL {
        BOOL(i32::from(x11::activate(window.id())))
    }

    /// Whether a key or a button of the mouse is down now, in the top bit as
    /// on Windows. Windows' other bit, pressed since last asked, is never set.
    ///
    /// # Safety
    /// Nothing to uphold: unsafe only as Windows' is, which shared code calls.
    pub unsafe fn GetAsyncKeyState(key: i32) -> i16 {
        use crate::keys::{self, VIRTUAL_KEY};
        let key = VIRTUAL_KEY(key as u16);
        let held = |key| keys::keysym(key).is_some_and(x11::key_down);
        // The low bit: pressed since it was last asked about, which is how a
        // tap shorter than the time between two looks is heard.
        let tapped = |key| keys::keysym(key).is_some_and(x11::key_pressed_since);
        // Windows' numbers without a side stand for either side.
        let down = match key {
            keys::VK_LBUTTON => x11::pointer().is_some_and(|at| at.left),
            keys::VK_RBUTTON => x11::pointer().is_some_and(|at| at.right),
            keys::VK_SHIFT => held(keys::VK_LSHIFT) || held(keys::VK_RSHIFT),
            keys::VK_CONTROL => held(keys::VK_LCONTROL) || held(keys::VK_RCONTROL),
            keys::VK_MENU => held(keys::VK_LMENU) || held(keys::VK_RMENU),
            key => held(key),
        };
        let since = match key {
            keys::VK_LBUTTON | keys::VK_RBUTTON => false,
            keys::VK_SHIFT => tapped(keys::VK_LSHIFT) | tapped(keys::VK_RSHIFT),
            keys::VK_CONTROL => tapped(keys::VK_LCONTROL) | tapped(keys::VK_RCONTROL),
            keys::VK_MENU => tapped(keys::VK_LMENU) | tapped(keys::VK_RMENU),
            key => tapped(key),
        };
        (if down { i16::MIN } else { 0 }) | i16::from(since)
    }

    /// Gives Tauri's windows the `hwnd` they have on Windows: the X11 id.
    pub trait HwndExt {
        fn hwnd(&self) -> Result<HWND, ()>;
    }

    impl<R: tauri::Runtime> HwndExt for tauri::WebviewWindow<R> {
        fn hwnd(&self) -> Result<HWND, ()> {
            x11::id_of(self).map(HWND::of).ok_or(())
        }
    }
}
