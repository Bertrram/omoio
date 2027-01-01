//! The emulators' Qt windows on Linux: found, minimised and closed through X11
//! (x11.rs). What is in them is read and pressed on Windows only, so here
//! there is never a widget. Each emulator's own code then says that it couldn't
//! reach it.

use crate::linux::{x11, HWND, VIRTUAL_KEY};
use std::time::{Duration, Instant};

pub const WAIT: Duration = Duration::from_secs(5);

/// A widget in a window, of which there is none.
#[derive(Debug, Clone, Copy)]
pub enum IUIAutomationElement {}

/// A kind of widget, by Windows' number ("Control Type Identifiers",
/// Microsoft Learn).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(non_camel_case_types, reason = "Windows' name for it")]
pub struct UIA_CONTROLTYPE_ID(pub i32);

macro_rules! kinds {
    ($($name:ident = $number:literal),*) => {
        $(#[allow(non_upper_case_globals, reason = "Windows' name for it")]
        pub const $name: UIA_CONTROLTYPE_ID = UIA_CONTROLTYPE_ID($number);)*
    };
}

kinds! {
    UIA_ButtonControlTypeId = 50000, UIA_CheckBoxControlTypeId = 50002, UIA_ComboBoxControlTypeId = 50003,
    UIA_EditControlTypeId = 50004, UIA_ListItemControlTypeId = 50007, UIA_ListControlTypeId = 50008,
    UIA_RadioButtonControlTypeId = 50013, UIA_CustomControlTypeId = 50025, UIA_GroupControlTypeId = 50026
}

pub enum Automation {}

impl Automation {
    pub fn new() -> Option<Self> {
        None
    }

    pub fn window(&self, _window: HWND) -> Option<IUIAutomationElement> {
        match *self {}
    }

    pub fn all(&self, _within: &IUIAutomationElement, _id: &str) -> Vec<IUIAutomationElement> {
        match *self {}
    }

    pub fn of_kind(&self, _within: &IUIAutomationElement, _kind: UIA_CONTROLTYPE_ID) -> Vec<IUIAutomationElement> {
        match *self {}
    }

    pub fn first(&self, _within: &IUIAutomationElement, _id: &str) -> Option<IUIAutomationElement> {
        match *self {}
    }

    pub fn child(&self, _within: &IUIAutomationElement, _kind: UIA_CONTROLTYPE_ID, _label: Option<&str>) -> Option<IUIAutomationElement> {
        match *self {}
    }

    pub fn child_names(&self, _within: &IUIAutomationElement, _kind: UIA_CONTROLTYPE_ID) -> Vec<String> {
        match *self {}
    }

    pub fn menu_item(&self, _within: &IUIAutomationElement, _label: &str) -> Option<IUIAutomationElement> {
        match *self {}
    }
}

pub fn enabled(element: &IUIAutomationElement) -> bool {
    match *element {}
}

pub fn name(element: &IUIAutomationElement) -> String {
    match *element {}
}

pub fn id(element: &IUIAutomationElement) -> String {
    match *element {}
}

pub fn value(element: &IUIAutomationElement) -> String {
    match *element {}
}

pub fn set_value(element: &IUIAutomationElement, _text: &str) -> Option<()> {
    match *element {}
}

pub fn invoke(element: &IUIAutomationElement) -> Option<()> {
    match *element {}
}

pub fn expand(element: &IUIAutomationElement) -> Option<()> {
    match *element {}
}

pub fn focus(element: &IUIAutomationElement) -> Option<()> {
    match *element {}
}

pub fn is_selected(element: &IUIAutomationElement) -> bool {
    match *element {}
}

pub fn picked(list: &IUIAutomationElement) -> String {
    match *list {}
}

pub fn press(button: &IUIAutomationElement, _window: HWND) -> Option<()> {
    match *button {}
}

pub fn key(_window: HWND, _key: VIRTUAL_KEY) {}

pub fn key_taken(_window: HWND, _key: VIRTUAL_KEY, _limit: Duration) -> bool {
    false
}

/// Asks `ready` every millisecond until it has an answer or `limit` is up.
pub fn soon<T>(limit: Duration, mut ready: impl FnMut() -> Option<T>) -> Option<T> {
    let until = Instant::now() + limit;
    loop {
        let found = ready();
        if found.is_some() || Instant::now() >= until {
            return found;
        }
        std::thread::sleep(Duration::from_millis(1));
    }
}

pub fn all_windows(pid: u32) -> Vec<HWND> {
    x11::windows(pid).into_iter().map(HWND).collect()
}

pub fn showing(pid: u32) -> Vec<HWND> {
    all_windows(pid).into_iter().filter(|&window| visible(window)).collect()
}

pub fn visible(window: HWND) -> bool {
    x11::visible(window.0)
}

pub fn title(window: HWND) -> String {
    x11::title(window.0)
}

pub fn class(_window: HWND) -> String {
    String::new()
}

pub fn out_of_sight(_window: HWND) {}

pub fn out_of_the_switcher(_window: HWND) {}

/// Minimised, as a window that is only hidden is no longer the window manager's
/// and can't be found again to be closed.
pub fn hide(window: HWND) {
    x11::minimise(window.0);
}

pub fn ask_to_close(window: HWND) -> bool {
    x11::ask_to_close(window.0)
}

pub fn gone(window: HWND) -> bool {
    soon(WAIT, || (!x11::exists(window.0)).then_some(())).is_some()
}

pub fn arrives(_pid: u32, _wanted: &str) -> Option<HWND> {
    None
}

pub fn arrives_over(_pid: u32, _wanted: &str, _owner: HWND) -> Option<HWND> {
    None
}

pub fn open_menus(_pid: u32) -> Vec<HWND> {
    Vec::new()
}

pub fn choose_from_menus(automation: &Automation, _pid: u32, _menus: &IUIAutomationElement, _path: &[&str]) -> bool {
    match *automation {}
}

pub struct Steps<T> {
    pub seen: Vec<T>,
    pub whole: bool,
}

pub fn step_through<T>(_window: HWND, typing: &IUIAutomationElement, _read: impl Fn() -> T) -> Option<Steps<T>> {
    match *typing {}
}

pub fn process_of(window: HWND) -> u32 {
    x11::process_of(window.0)
}

pub fn owned_by(_pid: u32, window: HWND) -> bool {
    x11::has_owner(window.0)
}
