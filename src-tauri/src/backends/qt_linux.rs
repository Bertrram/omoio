//! The Linux half of qt.rs: the windows through x11.rs, and the widgets, which
//! UI Automation gives on Windows, over AT-SPI, the accessibility bus. Qt and
//! GTK both answer it. Shared code in qt.rs and in the portals keeps the names
//! Windows gives these things.
//!
//! What differs from UI Automation, seen on Dolphin 2612 (Qt 6.4) and RPCS3
//! 0.0.44 (Qt 6.12):
//! - A menu's items are there whether or not the menu is open, and pressing
//!   one does it, so no menu ever shows on the screen.
//! - Qt 6.12 gives each widget the same id UI Automation does. Qt 6.4 gives
//!   none, and the one id shared code needs of it, a file window's name box, is
//!   made up here.
//! - A button is pressed through the widget's own action, which needs neither
//!   the keyboard nor the window in front.

#![allow(non_snake_case, non_camel_case_types, non_upper_case_globals, dead_code)]

use super::{soon, WAIT};
use crate::keys::{self, VIRTUAL_KEY};
use crate::win_types::HWND;
use crate::x11;
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};
use zbus::blocking::{connection, Connection};
use zbus::zvariant::{OwnedObjectPath, OwnedValue};

const ACCESSIBLE: &str = "org.a11y.atspi.Accessible";
const ACTION: &str = "org.a11y.atspi.Action";
const COMPONENT: &str = "org.a11y.atspi.Component";
const TEXT: &str = "org.a11y.atspi.Text";
const EDITABLE: &str = "org.a11y.atspi.EditableText";
const VALUE: &str = "org.a11y.atspi.Value";
const ROOT: &str = "/org/a11y/atspi/accessible/root";
const REGISTRY: &str = "org.a11y.atspi.Registry";

/// AT-SPI's numbers for the roles used here (`AtspiRole`, atspi-constants.h).
pub mod role {
    pub const ALERT: u32 = 2;
    pub const CHECK_BOX: u32 = 7;
    pub const CHECK_MENU_ITEM: u32 = 8;
    pub const COMBO_BOX: u32 = 11;
    pub const DIALOG: u32 = 16;
    pub const FILE_CHOOSER: u32 = 19;
    pub const FILLER: u32 = 20;
    pub const FRAME: u32 = 23;
    pub const LABEL: u32 = 29;
    pub const LIST: u32 = 31;
    pub const LIST_ITEM: u32 = 32;
    pub const MENU: u32 = 33;
    pub const MENU_BAR: u32 = 34;
    pub const MENU_ITEM: u32 = 35;
    pub const PANEL: u32 = 39;
    pub const PASSWORD_TEXT: u32 = 40;
    pub const PROGRESS_BAR: u32 = 42;
    pub const PUSH_BUTTON: u32 = 43;
    pub const RADIO_BUTTON: u32 = 44;
    pub const RADIO_MENU_ITEM: u32 = 45;
    pub const SCROLL_PANE: u32 = 49;
    pub const TABLE: u32 = 55;
    pub const TABLE_CELL: u32 = 56;
    pub const TEXT: u32 = 61;
    pub const TOGGLE_BUTTON: u32 = 62;
    pub const TREE: u32 = 65;
    pub const TREE_TABLE: u32 = 66;
    pub const ENTRY: u32 = 79;
    pub const GROUPING: u32 = 99;
    pub const STATIC: u32 = 116;
}

/// AT-SPI's numbers for the states used here (`AtspiStateType`).
mod state {
    pub const CHECKED: u32 = 4;
    pub const ENABLED: u32 = 8;
    pub const SELECTED: u32 = 23;
    pub const SHOWING: u32 = 25;
}

/// How long one question may take. A program that stops answering is given up
/// on rather than waited for.
const ANSWER: Duration = Duration::from_secs(5);
/// How long an action is waited for before it is taken to have opened a window
/// that now waits for an answer.
const ACTION_WAIT: Duration = Duration::from_millis(700);
/// How often a waiting action checks whether the program has already opened
/// that window, so a modal dialog is returned from as soon as it appears.
const ACTION_POLL: Duration = Duration::from_millis(15);
/// How deep a window's widgets are walked, so a tree that leads back into
/// itself ends.
const DEEPEST: u8 = 40;

/// The accessibility bus, turned on first: Qt and GTK only answer once it is
/// there, and only when something on the desktop asked for it.
fn bus() -> Option<Connection> {
    static BUS: Mutex<Option<Connection>> = Mutex::new(None);
    let mut kept = BUS.lock().unwrap_or_else(PoisonError::into_inner);
    if kept.is_none() {
        *kept = connect();
    }
    kept.clone()
}

fn connect() -> Option<Connection> {
    let session = connection::Builder::session().ok()?.method_timeout(ANSWER).build().ok()?;
    let launcher = |method: &str| session.call_method(Some("org.a11y.Bus"), "/org/a11y/bus", Some("org.a11y.Bus"), method, &());
    let address: String = launcher("GetAddress").ok()?.body().deserialize().ok()?;
    // What a screen reader sets, which programs that ask only once look at.
    let _ = session.call_method(
        Some("org.a11y.Bus"),
        "/org/a11y/bus",
        Some("org.freedesktop.DBus.Properties"),
        "Set",
        &("org.a11y.Status", "IsEnabled", zbus::zvariant::Value::from(true)),
    );
    connection::Builder::address(address.as_str()).ok()?.method_timeout(ANSWER).build().ok()
}

/// Turns the accessibility bus on, so that it is there before an emulator
/// starts. Called as Omoio starts.
pub fn turn_on_accessibility() {
    let _ = bus();
}

/// One widget. UI Automation's element on Windows.
#[derive(Clone)]
pub struct IUIAutomationElement {
    bus: Connection,
    owner: String,
    path: String,
}

impl IUIAutomationElement {
    fn call<B>(&self, interface: &str, method: &str, body: &B) -> Option<zbus::Message>
    where
        B: serde::Serialize + zbus::zvariant::DynamicType,
    {
        self.bus.call_method(Some(self.owner.as_str()), self.path.as_str(), Some(interface), method, body).ok()
    }

    fn property<T: TryFrom<OwnedValue>>(&self, interface: &str, name: &str) -> Option<T> {
        let reply = self.call("org.freedesktop.DBus.Properties", "Get", &(interface, name))?;
        let value: OwnedValue = reply.body().deserialize().ok()?;
        T::try_from(value).ok()
    }

    fn at(&self, owner: String, path: OwnedObjectPath) -> IUIAutomationElement {
        IUIAutomationElement { bus: self.bus.clone(), owner, path: path.as_str().to_string() }
    }

    /// The widgets directly inside this one.
    pub fn children(&self) -> Vec<IUIAutomationElement> {
        let children: Option<Vec<(String, OwnedObjectPath)>> =
            self.call(ACCESSIBLE, "GetChildren", &()).and_then(|reply| reply.body().deserialize().ok());
        children.unwrap_or_default().into_iter().map(|(owner, path)| self.at(owner, path)).collect()
    }

    /// The role (`role`), 0 for a widget that has gone.
    pub fn role(&self) -> u32 {
        self.call(ACCESSIBLE, "GetRole", &()).and_then(|reply| reply.body().deserialize().ok()).unwrap_or(0)
    }

    fn has(&self, state: u32) -> bool {
        let states: Option<Vec<u32>> =
            self.call(ACCESSIBLE, "GetState", &()).and_then(|reply| reply.body().deserialize().ok());
        states.is_some_and(|words| {
            words.get((state / 32) as usize).is_some_and(|word| word & (1 << (state % 32)) != 0)
        })
    }

    /// How far a progress bar is, out of 100.
    pub fn percent(&self) -> u32 {
        let now: f64 = self.property(VALUE, "CurrentValue").unwrap_or(0.0);
        let most: f64 = self.property(VALUE, "MaximumValue").unwrap_or(0.0);
        if most > 0.0 {
            (now / most * 100.0).clamp(0.0, 100.0) as u32
        } else {
            0
        }
    }

    /// Where the widget is on the screen: left, top, width and height.
    pub fn extents(&self) -> Option<(i32, i32, i32, i32)> {
        self.call(COMPONENT, "GetExtents", &(0u32,))?.body().deserialize().ok()
    }

    /// Does the widget's action of one of these names, or its first.
    fn act(&self, wanted: &[&str]) -> Option<()> {
        self.act_on(wanted, None)
    }

    fn act_on(&self, wanted: &[&str], watch_pid: Option<u32>) -> Option<()> {
        let count: i32 = self.property(ACTION, "NActions")?;
        let names: Vec<String> = (0..count)
            .map(|at| {
                self.call(ACTION, "GetName", &(at,))
                    .and_then(|reply| reply.body().deserialize::<String>().ok())
                    .unwrap_or_default()
                    .to_ascii_lowercase()
            })
            .collect();
        let at = wanted.iter().find_map(|wanted| names.iter().position(|name| name == wanted))?;
        self.send_action(at as i32, watch_pid)
    }

    /// A connection straight to the widget's program, where it takes one: GTK
    /// does, Qt doesn't.
    fn straight(&self) -> Option<Connection> {
        let reply = self
            .bus
            .call_method(
                Some(self.owner.as_str()),
                ROOT,
                Some("org.a11y.atspi.Application"),
                "GetApplicationBusAddress",
                &(),
            )
            .ok()?;
        let address: String = reply.body().deserialize().ok()?;
        if address.is_empty() {
            return None;
        }
        connection::Builder::address(address.as_str()).ok()?.p2p().build().ok()
    }

    /// Has the program do one of the widget's actions, without waiting for long.
    /// An action that opens a window and waits there for an answer isn't
    /// answered until then, and GTK takes nothing more on the connection it
    /// came in on meanwhile. So it goes on a connection of its own where the
    /// program offers one, which keeps the bus free for the questions about
    /// that window, and no answer in a short while is not a failure.
    fn send_action(&self, at: i32, watch_pid: Option<u32>) -> Option<()> {
        let before = watch_pid.map(showing);
        let straight = self.straight();
        let (element, (said, answer)) = (self.clone(), std::sync::mpsc::channel());
        std::thread::spawn(move || {
            let reply = match &straight {
                Some(own) => own.call_method(None::<&str>, element.path.as_str(), Some(ACTION), "DoAction", &(at,)),
                None => element.bus.call_method(
                    Some(element.owner.as_str()),
                    element.path.as_str(),
                    Some(ACTION),
                    "DoAction",
                    &(at,),
                ),
            };
            let done = reply.ok().and_then(|reply| reply.body().deserialize::<bool>().ok());
            let _ = said.send(done);
        });
        wait_action(&answer, || match (watch_pid, &before) {
            (Some(pid), Some(before)) => showing(pid).into_iter().any(|window| !before.contains(&window)),
            _ => false,
        })
    }

    /// Whether the widget is on the screen, as far as its program knows.
    pub fn is_showing(&self) -> bool {
        self.has(state::SHOWING)
    }

    /// Does the widget's action of this name.
    pub fn run(&self, action: &str) -> Option<()> {
        self.act(&[action])
    }

    /// Gives the widget the keyboard.
    ///
    /// # Safety
    /// Nothing to uphold: unsafe only as UI Automation's is, which shared code
    /// calls.
    pub unsafe fn SetFocus(&self) -> Result<(), ()> {
        let grabbed = self
            .call(COMPONENT, "GrabFocus", &())
            .and_then(|reply| reply.body().deserialize::<bool>().ok())
            .unwrap_or(false);
        if grabbed || self.act(&["setfocus", "set focus"]).is_some() {
            Ok(())
        } else {
            Err(())
        }
    }

    /// The id Qt makes from the object names of the widgets it sits in.
    ///
    /// # Safety
    /// As `SetFocus`.
    pub unsafe fn CurrentAutomationId(&self) -> Result<String, ()> {
        let id: String = self.property(ACCESSIBLE, "AccessibleId").unwrap_or_default();
        if !id.is_empty() {
            return Ok(id);
        }
        // Qt before 6.8 gives no ids. The one needed of it is the name box of
        // Qt's own file window, which is the box labelled "File name:".
        if matches!(self.role(), role::TEXT | role::ENTRY) && name(self) == "File name:" {
            return Ok("QFileDialog.fileNameEdit".to_string());
        }
        Ok(id)
    }
}

/// A kind of widget, by UI Automation's number for it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UIA_CONTROLTYPE_ID(pub i32);

pub const UIA_ButtonControlTypeId: UIA_CONTROLTYPE_ID = UIA_CONTROLTYPE_ID(50000);
pub const UIA_CheckBoxControlTypeId: UIA_CONTROLTYPE_ID = UIA_CONTROLTYPE_ID(50002);
pub const UIA_ListItemControlTypeId: UIA_CONTROLTYPE_ID = UIA_CONTROLTYPE_ID(50007);
pub const UIA_ListControlTypeId: UIA_CONTROLTYPE_ID = UIA_CONTROLTYPE_ID(50008);
pub const UIA_ComboBoxControlTypeId: UIA_CONTROLTYPE_ID = UIA_CONTROLTYPE_ID(50003);
pub const UIA_EditControlTypeId: UIA_CONTROLTYPE_ID = UIA_CONTROLTYPE_ID(50004);
pub const UIA_MenuItemControlTypeId: UIA_CONTROLTYPE_ID = UIA_CONTROLTYPE_ID(50011);
pub const UIA_RadioButtonControlTypeId: UIA_CONTROLTYPE_ID = UIA_CONTROLTYPE_ID(50013);
pub const UIA_TextControlTypeId: UIA_CONTROLTYPE_ID = UIA_CONTROLTYPE_ID(50020);
pub const UIA_CustomControlTypeId: UIA_CONTROLTYPE_ID = UIA_CONTROLTYPE_ID(50025);
pub const UIA_GroupControlTypeId: UIA_CONTROLTYPE_ID = UIA_CONTROLTYPE_ID(50026);

/// The roles that UI Automation shows as one kind of widget. A plain frame,
/// which Qt gives the Border role, is Custom there.
fn roles(kind: UIA_CONTROLTYPE_ID) -> &'static [u32] {
    match kind {
        UIA_ButtonControlTypeId => &[role::PUSH_BUTTON, role::TOGGLE_BUTTON],
        UIA_CheckBoxControlTypeId => &[role::CHECK_BOX],
        UIA_ListItemControlTypeId => &[role::LIST_ITEM],
        UIA_ListControlTypeId => &[role::LIST],
        UIA_ComboBoxControlTypeId => &[role::COMBO_BOX],
        UIA_EditControlTypeId => &[role::TEXT, role::ENTRY, role::PASSWORD_TEXT],
        UIA_MenuItemControlTypeId => &[role::MENU_ITEM, role::CHECK_MENU_ITEM, role::RADIO_MENU_ITEM, role::MENU],
        UIA_RadioButtonControlTypeId => &[role::RADIO_BUTTON],
        UIA_TextControlTypeId => &[role::LABEL, role::STATIC],
        UIA_CustomControlTypeId => &[role::FRAME],
        UIA_GroupControlTypeId => &[role::PANEL, role::GROUPING],
        _ => &[],
    }
}

/// Every widget inside `within`, parents before their children, in the order
/// the program made them. `keep` says which to keep; a list's or a table's
/// rows, which can be thousands, are only walked when `rows` asks.
fn walk(within: &IUIAutomationElement, rows: bool, keep: &mut dyn FnMut(&IUIAutomationElement, u32) -> bool) {
    fn down(
        element: &IUIAutomationElement,
        deep: u8,
        rows: bool,
        keep: &mut dyn FnMut(&IUIAutomationElement, u32) -> bool,
    ) -> bool {
        for child in element.children() {
            let kind = child.role();
            if !keep(&child, kind) {
                return false;
            }
            let listed = matches!(kind, role::LIST | role::TABLE | role::TREE | role::TREE_TABLE);
            if deep < DEEPEST && (rows || !listed) && !down(&child, deep + 1, rows, keep) {
                return false;
            }
        }
        true
    }
    down(within, 0, rows, keep);
}

/// The programs on the accessibility bus that run as `pid`.
fn applications(pid: u32) -> Vec<IUIAutomationElement> {
    let Some(bus) = bus() else {
        return Vec::new();
    };
    let desktop = IUIAutomationElement { bus: bus.clone(), owner: REGISTRY.to_string(), path: ROOT.to_string() };
    desktop
        .children()
        .into_iter()
        .filter(|app| {
            let owner: Option<u32> = bus
                .call_method(
                    Some("org.freedesktop.DBus"),
                    "/org/freedesktop/DBus",
                    Some("org.freedesktop.DBus"),
                    "GetConnectionUnixProcessID",
                    &(app.owner.as_str(),),
                )
                .ok()
                .and_then(|reply| reply.body().deserialize().ok());
            owner == Some(pid)
        })
        .collect()
}

/// How far a widget is from where its X11 window is.
fn distance(element: &IUIAutomationElement, at: crate::win_types::RECT) -> i64 {
    element.extents().map_or(i64::MAX, |(left, top, width, height)| {
        [(left - at.left), (top - at.top), (width - (at.right - at.left)), (height - (at.bottom - at.top))]
            .into_iter()
            .map(|by| i64::from(by.abs()))
            .sum()
    })
}

pub struct Automation(());

impl Automation {
    pub fn new() -> Option<Self> {
        bus().map(|_| Self(()))
    }

    /// The accessible of an X11 window: the one of its program's windows with
    /// its title, and of two alike, the one where it is on the screen.
    pub fn window(&self, window: HWND) -> Option<IUIAutomationElement> {
        let pid = x11::pid_of(window.id());
        let wanted = x11::title(window.id());
        let at = x11::geometry(window.id())?;
        let all: Vec<IUIAutomationElement> = applications(pid).into_iter().flat_map(|app| app.children()).collect();
        let titled: Vec<&IUIAutomationElement> = all.iter().filter(|found| name(found) == wanted).collect();
        if titled.len() == 1 {
            return Some(titled[0].clone());
        }
        // A window with no title of its own takes its program's name on X11
        // and has none here, so it is found by where it is.
        let candidates: Vec<&IUIAutomationElement> = if titled.is_empty() { all.iter().collect() } else { titled };
        candidates
            .into_iter()
            .filter(|found| found.has(state::SHOWING))
            .min_by_key(|found| distance(found, at))
            .cloned()
    }

    /// The accessibles of all of a program's windows, menus among them.
    pub fn toplevels(&self, pid: u32) -> Vec<IUIAutomationElement> {
        applications(pid).into_iter().flat_map(|app| app.children()).collect()
    }

    /// The widgets in `within` with this id, in the order the program made
    /// them.
    pub fn all(&self, within: &IUIAutomationElement, id: &str) -> Vec<IUIAutomationElement> {
        let mut found = Vec::new();
        walk(within, false, &mut |element, _| {
            // SAFETY: nothing to uphold.
            if unsafe { element.CurrentAutomationId() }.is_ok_and(|own| own == id) {
                found.push(element.clone());
            }
            true
        });
        found
    }

    pub fn of_kind(&self, within: &IUIAutomationElement, kind: UIA_CONTROLTYPE_ID) -> Vec<IUIAutomationElement> {
        let wanted = roles(kind);
        let mut found = Vec::new();
        walk(within, false, &mut |element, role| {
            if wanted.contains(&role) {
                found.push(element.clone());
            }
            true
        });
        found
    }

    /// Every widget in `within` of one of AT-SPI's roles (`role`), for what
    /// UI Automation has no kind of.
    pub fn of_role(&self, within: &IUIAutomationElement, wanted: u32) -> Vec<IUIAutomationElement> {
        let mut found = Vec::new();
        walk(within, false, &mut |element, role| {
            if role == wanted {
                found.push(element.clone());
            }
            true
        });
        found
    }

    pub fn first(&self, within: &IUIAutomationElement, id: &str) -> Option<IUIAutomationElement> {
        soon(WAIT, || self.all(within, id).into_iter().next())
    }

    pub fn child(
        &self,
        within: &IUIAutomationElement,
        kind: UIA_CONTROLTYPE_ID,
        label: Option<&str>,
    ) -> Option<IUIAutomationElement> {
        let wanted = roles(kind);
        within
            .children()
            .into_iter()
            .find(|child| wanted.contains(&child.role()) && label.is_none_or(|label| name(child) == label))
    }

    /// The names of `within`'s own children of one kind.
    pub fn child_names(&self, within: &IUIAutomationElement, kind: UIA_CONTROLTYPE_ID) -> Vec<String> {
        let wanted = roles(kind);
        within.children().iter().filter(|child| wanted.contains(&child.role())).map(name).collect()
    }

    pub fn menu_item(&self, within: &IUIAutomationElement, label: &str) -> Option<IUIAutomationElement> {
        let wanted = roles(UIA_MenuItemControlTypeId);
        let mut found = None;
        walk(within, false, &mut |element, role| {
            if wanted.contains(&role) && name(element).replace('&', "") == label {
                found = Some(element.clone());
                return false;
            }
            true
        });
        found
    }
}

pub fn enabled(element: &IUIAutomationElement) -> bool {
    element.has(state::ENABLED)
}

pub fn name(element: &IUIAutomationElement) -> String {
    element.property(ACCESSIBLE, "Name").unwrap_or_default()
}

/// What a box says, or the number a slider or spin box is at.
pub fn value(element: &IUIAutomationElement) -> String {
    // A combo box says what it is at in its name, where UI Automation gives it
    // as its value.
    if element.role() == role::COMBO_BOX {
        return name(element);
    }
    let text = element
        .call(TEXT, "GetText", &(0i32, -1i32))
        .and_then(|reply| reply.body().deserialize::<String>().ok());
    text.unwrap_or_else(|| {
        element.property::<f64>(VALUE, "CurrentValue").map(|value| value.to_string()).unwrap_or_default()
    })
}

pub fn set_value(element: &IUIAutomationElement, text: &str) -> Option<()> {
    let done: bool = element.call(EDITABLE, "SetTextContents", &(text,))?.body().deserialize().ok()?;
    done.then_some(())
}

pub fn invoke(element: &IUIAutomationElement) -> Option<()> {
    element.act(&["press", "click", "activate", "toggle"])
}

/// Opens a menu item that holds a menu, or a combo box. A menu's items are
/// there while it is shut and can be pressed as they are, so a menu is left
/// shut and nothing shows.
pub fn expand(element: &IUIAutomationElement) -> Option<()> {
    match element.role() {
        role::MENU_ITEM | role::MENU | role::CHECK_MENU_ITEM => Some(()),
        _ => element.act(&["showmenu", "expand or contract", "press"]),
    }
}

pub fn is_selected(element: &IUIAutomationElement) -> bool {
    element.has(state::CHECKED) || element.has(state::SELECTED)
}

/// The name of the row picked in a list, or nothing when none is.
pub fn picked(list: &IUIAutomationElement) -> String {
    list.children().iter().find(|row| row.has(state::SELECTED)).map(name).unwrap_or_default()
}

/// Presses a button through its own action, which leaves the keyboard where it
/// is and doesn't need the window in front. When the action opens a modal
/// dialog of the same program, it returns as soon as that window shows rather
/// than waiting out `ACTION_WAIT`.
pub fn press(button: &IUIAutomationElement, window: HWND) -> Option<()> {
    let pid = x11::pid_of(window.id());
    button.act_on(&["press", "click", "activate", "toggle"], (pid != 0).then_some(pid))
}

fn wait_action(answer: &std::sync::mpsc::Receiver<Option<bool>>, mut opened: impl FnMut() -> bool) -> Option<()> {
    let until = Instant::now() + ACTION_WAIT;
    loop {
        let left = until.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return Some(());
        }
        match answer.recv_timeout(left.min(ACTION_POLL)) {
            Ok(done) => return done.filter(|&done| done).map(drop),
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => return None,
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {
                if opened() {
                    return Some(());
                }
            }
        }
    }
}

pub fn key(window: HWND, key: VIRTUAL_KEY) {
    if let Some(keysym) = keys::keysym(key) {
        x11::send_key(window.id(), keysym);
    }
}

/// The same key, then a question for the program to answer: Qt takes what the
/// X server and the accessibility bus send it on one thread, so an answer says
/// it has got on. X11 has nothing that says a window dealt with a key, and the
/// caller reads until what it expects shows.
pub fn key_taken(window: HWND, key: VIRTUAL_KEY, limit: Duration) -> bool {
    let Some(keysym) = keys::keysym(key) else {
        return false;
    };
    if !x11::send_key(window.id(), keysym) {
        return false;
    }
    let apps = applications(x11::pid_of(window.id()));
    let Some(app) = apps.first() else {
        return false;
    };
    let until = Instant::now() + limit;
    loop {
        if app.role() != 0 {
            return true;
        }
        if Instant::now() >= until {
            return false;
        }
    }
}

pub fn all_windows(pid: u32) -> Vec<HWND> {
    x11::windows_of(pid).into_iter().map(HWND::of).collect()
}

pub fn showing(pid: u32) -> Vec<HWND> {
    all_windows(pid).into_iter().filter(|&window| visible(window)).collect()
}

pub fn visible(window: HWND) -> bool {
    x11::visible(window.id())
}

pub fn title(window: HWND) -> String {
    x11::title(window.id())
}

/// The window's class. A menu or a combo box's list says "Popup" after it, as
/// Qt's window classes on Windows do, which shared code looks for.
pub fn class(window: HWND) -> String {
    let class = x11::class(window.id());
    if x11::kind(window.id()) == x11::Kind::Popup {
        format!("{class} Popup")
    } else {
        class
    }
}

/// Out of sight, where it still works: without a frame or a place in the
/// taskbar, unseen and behind the others, and off the screen as far as the
/// window manager lets it go.
pub fn out_of_sight(window: HWND) {
    let id = window.id();
    x11::set_unseen(id, true);
    x11::set_decorated(id, false);
    x11::set_skip_taskbar(id, true);
    if let Some(at) = x11::geometry(id) {
        x11::move_resize(id, -32000, -32000, at.right - at.left, at.bottom - at.top);
    }
}

pub fn out_of_the_switcher(window: HWND) {
    x11::set_skip_taskbar(window.id(), true);
}

pub fn hide(window: HWND) {
    x11::hide(window.id());
}

pub fn gone(window: HWND) -> bool {
    soon(WAIT, || (!visible(window)).then_some(())).is_some()
}

pub fn arrives(pid: u32, wanted: &str) -> Option<HWND> {
    soon(WAIT, || {
        let window = showing(pid).into_iter().find(|&w| title(w) == wanted)?;
        out_of_sight(window);
        Some(window)
    })
}

pub fn arrives_over(pid: u32, wanted: &str, owner: HWND) -> Option<HWND> {
    soon(WAIT, || {
        let window = showing(pid)
            .into_iter()
            .find(|&w| title(w) == wanted && x11::owner(w.id()) == Some(owner.id()))?;
        out_of_sight(window);
        Some(window)
    })
}

pub fn open_menus(pid: u32) -> Vec<HWND> {
    showing(pid).into_iter().filter(|&window| x11::kind(window.id()) == x11::Kind::Popup).collect()
}

pub fn process_of(window: HWND) -> u32 {
    x11::pid_of(window.id())
}

pub fn owned_by(pid: u32, window: HWND) -> bool {
    x11::owner(window.id()).is_some_and(|owner| x11::pid_of(owner) == pid)
}

#[cfg(test)]
mod tests {
    use super::*;
    use x11rb::connection::Connection;
    use x11rb::protocol::xproto::{ConnectionExt as _, CreateWindowAux, WindowClass};

    #[test]
    fn a_window_kept_open_leaves_the_switcher_and_one_only_moved_stays() {
        if !x11::available() {
            eprintln!("no X display, nothing tried");
            return;
        }
        let (conn, screen) = x11rb::connect(None).unwrap();
        let root = conn.setup().roots[screen].root;
        let id = conn.generate_id().unwrap();
        conn.create_window(0, id, root, 10, 10, 10, 10, 0, WindowClass::INPUT_OUTPUT, 0, &CreateWindowAux::new()).unwrap();
        conn.flush().unwrap();
        let window = HWND::of(id as isize);
        let listed = |window: HWND| !x11::has_state(window.id(), "_NET_WM_STATE_SKIP_TASKBAR");
        assert!(listed(window) && !x11::is_unseen(window.id()));
        out_of_the_switcher(window);
        assert!(soon(WAIT, || (!listed(window)).then_some(())).is_some());
        assert!(!x11::is_unseen(window.id()), "out of the switcher is not out of sight");
        out_of_sight(window);
        assert!(soon(WAIT, || x11::is_unseen(window.id()).then_some(())).is_some());
        x11::set_unseen(window.id(), false);
        assert!(!x11::is_unseen(window.id()));
    }

    #[test]
    fn a_control_type_is_every_role_ui_automation_shows_as_it() {
        assert!(roles(UIA_ButtonControlTypeId).contains(&role::PUSH_BUTTON));
        assert!(roles(UIA_EditControlTypeId).contains(&role::TEXT));
        assert!(roles(UIA_UnknownForTest).is_empty());
    }

    #[test]
    fn an_action_that_opens_a_window_returns_without_waiting_out_the_timeout() {
        let (_said, answer) = std::sync::mpsc::channel();
        let started = Instant::now();
        let mut checks = 0;
        let result = wait_action(&answer, || {
            checks += 1;
            checks >= 2
        });
        assert_eq!(result, Some(()));
        assert!(started.elapsed() < Duration::from_millis(250), "elapsed {:?}", started.elapsed());

        let (said, answer) = std::sync::mpsc::channel();
        said.send(Some(false)).unwrap();
        assert_eq!(wait_action(&answer, || false), None);
    }

    const UIA_UnknownForTest: UIA_CONTROLTYPE_ID = UIA_CONTROLTYPE_ID(1);
}
