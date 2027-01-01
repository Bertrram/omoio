//! Cemu's windows, in which Omoio reads and presses nothing on Linux yet, so
//! these find none. Only its main one is found, to close it (`frame`). What goes through the portal server of Omoio's own
//! Cemu (backends/portal_ipc.rs) needs no window and is the same on both.

use super::{x11, HWND};
use std::path::Path;

/// The thread of Cemu's window, which is hurried on Windows while it opens one.
pub struct Hurried;

impl Hurried {
    pub fn new(_window: HWND) -> Option<Self> {
        None
    }
}

pub fn windows_of(_pid: u32) -> Vec<HWND> {
    Vec::new()
}

pub fn main_window(_pid: u32) -> Option<HWND> {
    None
}

/// Cemu's main window, with a game in it or not.
pub fn frame(pid: u32) -> Option<HWND> {
    let is_it = |&window: &isize| !x11::has_owner(window) && x11::title(window).starts_with("Cemu ");
    x11::windows(pid).into_iter().find(is_it).map(HWND)
}

pub fn children(_window: HWND) -> Vec<HWND> {
    Vec::new()
}

pub fn parent(_window: HWND) -> Option<HWND> {
    None
}

pub fn exists(_window: isize) -> bool {
    false
}

pub fn text(_window: HWND) -> String {
    String::new()
}

pub fn title(_window: HWND) -> String {
    String::new()
}

pub fn class(_window: HWND) -> String {
    String::new()
}

pub fn set_text(_window: HWND, _value: &str) {}

pub fn press(_button: HWND) {}

pub fn close(_window: HWND) {}

pub fn out_of_sight(_window: HWND) {}

pub fn tidy(_pid: u32) {}

pub fn post_command(_main: HWND, _command: u32) -> bool {
    false
}

pub fn send(_window: HWND, _message: u32, _wparam: usize, _lparam: isize) -> usize {
    0
}

pub fn dismiss_message(_pid: u32, _expected: &[&str]) -> Option<String> {
    None
}

pub fn finish_file_window(_pid: u32, _picker: HWND, _file: &Path) -> Result<(), String> {
    Err("Omoio can't work Cemu's windows on Linux yet.".to_string())
}
