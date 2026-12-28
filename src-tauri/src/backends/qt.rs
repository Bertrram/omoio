//! Working an emulator's Qt windows from outside, for its Skylanders portal,
//! its Infinity Base and its Toy Pad.
//!
//! RPCS3 and Dolphin are both built with Qt, whose buttons and boxes are not
//! windows of their own, so window messages can't reach them. Qt answers UI
//! Automation for every widget instead, and gives each an id made from the
//! object names of the widgets it sits in. A button is pressed by focusing
//! it and sending its window the space bar: UI Automation's own press makes
//! Qt hold the button down for a tenth of a second first. Nothing here moves
//! the mouse. How this was proven is in docs/what-we-verified.md,
//! "Skylanders".

#[cfg(windows)]
use std::mem::ManuallyDrop;
use std::time::{Duration, Instant};
#[cfg(windows)]
use windows::core::{Interface, BOOL, BSTR};
#[cfg(windows)]
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
#[cfg(windows)]
use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED};
#[cfg(windows)]
use windows::Win32::System::Variant::{VariantClear, VARIANT, VT_BSTR, VT_I4};
#[cfg(windows)]
use windows::Win32::UI::Accessibility::{
    CUIAutomation8, IUIAutomation, IUIAutomation2, IUIAutomationCondition, IUIAutomationElement,
    IUIAutomationElementArray, IUIAutomationExpandCollapsePattern, IUIAutomationInvokePattern,
    IUIAutomationSelectionItemPattern, IUIAutomationSelectionPattern, IUIAutomationValuePattern, TreeScope_Children,
    TreeScope_Descendants,
    UIA_AutomationIdPropertyId, UIA_ControlTypePropertyId, UIA_ExpandCollapsePatternId, UIA_InvokePatternId,
    UIA_MenuItemControlTypeId, UIA_NamePropertyId, UIA_SelectionItemPatternId, UIA_SelectionPatternId,
    UIA_ValuePatternId,
    UIA_CONTROLTYPE_ID, UIA_PROPERTY_ID,
};
#[cfg(windows)]
use windows::Win32::UI::Input::KeyboardAndMouse::{
    MapVirtualKeyW, MAPVK_VK_TO_VSC_EX, VIRTUAL_KEY, VK_DOWN, VK_ESCAPE, VK_SPACE, VK_UP,
};
#[cfg(windows)]
use windows::Win32::UI::Shell::{ITaskbarList, TaskbarList};
#[cfg(windows)]
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetClassNameW, GetWindow, GetWindowLongPtrW, GetWindowTextW, GetWindowThreadProcessId, IsWindowVisible,
    PostMessageW, SendMessageTimeoutW, SetWindowLongPtrW, SetWindowPos, ShowWindow, GWL_EXSTYLE, GW_OWNER, SMTO_NORMAL,
    SWP_NOACTIVATE, SWP_NOSIZE, SWP_NOZORDER, SW_HIDE, WM_KEYDOWN, WM_KEYUP, WS_EX_APPWINDOW, WS_EX_TOOLWINDOW,
};
#[cfg(target_os = "linux")]
use crate::keys::{VK_DOWN, VK_ESCAPE, VK_UP};
#[cfg(target_os = "linux")]
use crate::win_types::HWND;
#[cfg(target_os = "linux")]
#[path = "qt_linux.rs"]
mod linux;
#[cfg(target_os = "linux")]
pub use linux::*;

/// How long a window or a widget may take to show.
pub const WAIT: Duration = Duration::from_secs(5);

#[cfg(windows)]
/// UI Automation for the thread that asks. Each thread starts COM for itself;
/// one that already has it keeps the kind it has.
pub struct Automation(IUIAutomation);

#[cfg(windows)]
impl Automation {
    pub fn new() -> Option<Self> {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            let automation: IUIAutomation = CoCreateInstance(&CUIAutomation8, None, CLSCTX_INPROC_SERVER).ok()?;
            // A window that stops answering is given up on rather than waited for.
            if let Ok(newer) = automation.cast::<IUIAutomation2>() {
                let _ = newer.SetConnectionTimeout(2000);
                let _ = newer.SetTransactionTimeout(5000);
            }
            Some(Self(automation))
        }
    }

    pub fn window(&self, window: HWND) -> Option<IUIAutomationElement> {
        unsafe { self.0.ElementFromHandle(window) }.ok()
    }

    /// The widgets in `within` with this id, in the order Qt made them.
    pub fn all(&self, within: &IUIAutomationElement, id: &str) -> Vec<IUIAutomationElement> {
        self.matching(within, UIA_AutomationIdPropertyId, id)
    }

    /// The widgets in `within` of one kind, such as every radio button, in
    /// the order Qt made them.
    pub fn of_kind(&self, within: &IUIAutomationElement, kind: UIA_CONTROLTYPE_ID) -> Vec<IUIAutomationElement> {
        let found = self
            .number_is(UIA_ControlTypePropertyId, kind.0)
            .and_then(|condition| unsafe { within.FindAll(TreeScope_Descendants, &condition) });
        listed(found)
    }

    fn matching(&self, within: &IUIAutomationElement, property: UIA_PROPERTY_ID, text: &str) -> Vec<IUIAutomationElement> {
        let found = self
            .text_is(property, text)
            .and_then(|condition| unsafe { within.FindAll(TreeScope_Descendants, &condition) });
        listed(found)
    }

    /// The first widget in `within` with this id, waited for: Qt shows a
    /// window a moment before its widgets answer.
    pub fn first(&self, within: &IUIAutomationElement, id: &str) -> Option<IUIAutomationElement> {
        soon(WAIT, || self.all(within, id).into_iter().next())
    }

    /// The first widget of one kind among `within`'s own children, not any
    /// deeper, and with `label` as its name when one is given. Looks at a
    /// handful of widgets, where `of_kind` walks everything inside.
    pub fn child(&self, within: &IUIAutomationElement, kind: UIA_CONTROLTYPE_ID, label: Option<&str>) -> Option<IUIAutomationElement> {
        let by_kind = self.number_is(UIA_ControlTypePropertyId, kind.0).ok()?;
        let condition = match label {
            Some(label) => {
                let by_name = self.text_is(UIA_NamePropertyId, label).ok()?;
                unsafe { self.0.CreateAndCondition(&by_name, &by_kind) }.ok()?
            }
            None => by_kind,
        };
        unsafe { within.FindFirst(TreeScope_Children, &condition) }.ok()
    }

    /// The names of `within`'s own children of one kind, all in one ask. Of
    /// a list's rows Qt gives only those in sight
    /// (`QWindowsUiaMainProvider::Navigate`, qwindowsuiamainprovider.cpp line
    /// 679, and `QAccessibleTableCell::state`, itemviews.cpp lines 1301 to
    /// 1304, Qt 6.8.3).
    pub fn child_names(&self, within: &IUIAutomationElement, kind: UIA_CONTROLTYPE_ID) -> Vec<String> {
        let names = || unsafe {
            let wanted = self.0.CreateCacheRequest()?;
            wanted.AddProperty(UIA_NamePropertyId)?;
            within.FindAllBuildCache(TreeScope_Children, &self.number_is(UIA_ControlTypePropertyId, kind.0)?, &wanted)
        };
        listed(names()).iter().map(|row| unsafe { row.CachedName() }.map(|name| name.to_string()).unwrap_or_default()).collect()
    }

    pub fn menu_item(&self, within: &IUIAutomationElement, label: &str) -> Option<IUIAutomationElement> {
        let by_name = self.text_is(UIA_NamePropertyId, label).ok()?;
        let by_kind = self.number_is(UIA_ControlTypePropertyId, UIA_MenuItemControlTypeId.0).ok()?;
        let both = unsafe { self.0.CreateAndCondition(&by_name, &by_kind) }.ok()?;
        unsafe { within.FindFirst(TreeScope_Descendants, &both) }.ok()
    }

    fn text_is(&self, property: UIA_PROPERTY_ID, text: &str) -> windows::core::Result<IUIAutomationCondition> {
        let mut value = VARIANT::default();
        unsafe {
            let inner = &mut *value.Anonymous.Anonymous;
            inner.vt = VT_BSTR;
            inner.Anonymous.bstrVal = ManuallyDrop::new(BSTR::from(text));
            let condition = self.0.CreatePropertyCondition(property, &value);
            let _ = VariantClear(&mut value);
            condition
        }
    }

    fn number_is(&self, property: UIA_PROPERTY_ID, number: i32) -> windows::core::Result<IUIAutomationCondition> {
        let mut value = VARIANT::default();
        unsafe {
            let inner = &mut *value.Anonymous.Anonymous;
            inner.vt = VT_I4;
            inner.Anonymous.lVal = number;
            self.0.CreatePropertyCondition(property, &value)
        }
    }
}

#[cfg(windows)]
fn listed(found: windows::core::Result<IUIAutomationElementArray>) -> Vec<IUIAutomationElement> {
    let Ok(found) = found else {
        return Vec::new();
    };
    let count = unsafe { found.Length() }.unwrap_or(0);
    (0..count).filter_map(|at| unsafe { found.GetElement(at) }.ok()).collect()
}

#[cfg(windows)]
/// Whether a widget takes input, as a slot's name box, which shows a
/// figure's name, does not.
pub fn enabled(element: &IUIAutomationElement) -> bool {
    unsafe { element.CurrentIsEnabled() }.is_ok_and(|on| on.as_bool())
}

#[cfg(windows)]
pub fn name(element: &IUIAutomationElement) -> String {
    unsafe { element.CurrentName() }.map(|name| name.to_string()).unwrap_or_default()
}

#[cfg(windows)]
pub fn value(element: &IUIAutomationElement) -> String {
    unsafe { element.GetCurrentPatternAs::<IUIAutomationValuePattern>(UIA_ValuePatternId) }
        .and_then(|pattern| unsafe { pattern.CurrentValue() })
        .map(|value| value.to_string())
        .unwrap_or_default()
}

#[cfg(windows)]
pub fn set_value(element: &IUIAutomationElement, text: &str) -> Option<()> {
    let text = BSTR::from(text);
    unsafe { element.GetCurrentPatternAs::<IUIAutomationValuePattern>(UIA_ValuePatternId) }
        .and_then(|pattern| unsafe { pattern.SetValue(&text) })
        .ok()
}

#[cfg(windows)]
/// UI Automation's own press. For a Qt button it lands a tenth of a second
/// late, but it leaves the keyboard where it is.
pub fn invoke(element: &IUIAutomationElement) -> Option<()> {
    unsafe { element.GetCurrentPatternAs::<IUIAutomationInvokePattern>(UIA_InvokePatternId) }
        .and_then(|pattern| unsafe { pattern.Invoke() })
        .ok()
}

#[cfg(windows)]
/// Opens a menu, or a menu item that holds one.
pub fn expand(element: &IUIAutomationElement) -> Option<()> {
    unsafe { element.GetCurrentPatternAs::<IUIAutomationExpandCollapsePattern>(UIA_ExpandCollapsePatternId) }
        .and_then(|menu| unsafe { menu.Expand() })
        .ok()
}

#[cfg(windows)]
/// Whether a radio button or a list item is the one picked.
pub fn is_selected(element: &IUIAutomationElement) -> bool {
    unsafe { element.GetCurrentPatternAs::<IUIAutomationSelectionItemPattern>(UIA_SelectionItemPatternId) }
        .and_then(|item| unsafe { item.CurrentIsSelected() })
        .is_ok_and(|selected| selected.as_bool())
}

#[cfg(windows)]
/// The name of the row picked in a list, or nothing when none is.
pub fn picked(list: &IUIAutomationElement) -> String {
    let rows = unsafe { list.GetCurrentPatternAs::<IUIAutomationSelectionPattern>(UIA_SelectionPatternId) }
        .and_then(|list| unsafe { list.GetCurrentSelection() });
    listed(rows).first().map(name).unwrap_or_default()
}

#[cfg(windows)]
/// Presses a button the way the keyboard does: focused, then the space bar
/// sent to its window. Posted, so a press that opens a window waiting for an
/// answer doesn't wait here.
pub fn press(button: &IUIAutomationElement, window: HWND) -> Option<()> {
    unsafe { button.SetFocus() }.ok()?;
    key(window, VK_SPACE);
    Some(())
}

#[cfg(windows)]
/// A key going down and up in `window`, for whichever of its widgets has the
/// keyboard.
pub fn key(window: HWND, key: VIRTUAL_KEY) {
    let (down, up) = key_words(key);
    unsafe {
        let _ = PostMessageW(Some(window), WM_KEYDOWN, WPARAM(usize::from(key.0)), LPARAM(down));
        let _ = PostMessageW(Some(window), WM_KEYUP, WPARAM(usize::from(key.0)), LPARAM(up));
    }
}

#[cfg(windows)]
/// The same key, sent rather than posted: Windows hands it to the window
/// and returns once the window has dealt with it, however long its thread
/// is busy first, or gives up after `limit` (SendMessageTimeoutW with
/// SMTO_NORMAL, Microsoft Learn). Says whether the window took the key both
/// going down and coming up in time.
pub fn key_taken(window: HWND, key: VIRTUAL_KEY, limit: Duration) -> bool {
    let (down, up) = key_words(key);
    let limit = u32::try_from(limit.as_millis()).unwrap_or(u32::MAX);
    [(WM_KEYDOWN, down), (WM_KEYUP, up)].into_iter().all(|(message, word)| {
        let taken = unsafe {
            SendMessageTimeoutW(window, message, WPARAM(usize::from(key.0)), LPARAM(word), SMTO_NORMAL, limit, None)
        };
        taken.0 != 0
    })
}

#[cfg(windows)]
/// A key message's lParam going down and coming up. Qt reads the scan code
/// too, so it comes along as Windows gives it.
fn key_words(key: VIRTUAL_KEY) -> (isize, isize) {
    let scan = unsafe { MapVirtualKeyW(u32::from(key.0), MAPVK_VK_TO_VSC_EX) } as isize;
    let extended = isize::from(scan & 0xFF00 == 0xE000) << 24;
    let down = 1 | ((scan & 0xFF) << 16) | extended;
    (down, down | 0xC000_0000)
}

/// Asks `ready` every millisecond until it has an answer or `limit` is up.
pub fn soon<T>(limit: Duration, mut ready: impl FnMut() -> Option<T>) -> Option<T> {
    let until = Instant::now() + limit;
    loop {
        if let Some(found) = ready() {
            return Some(found);
        }
        if Instant::now() >= until {
            return None;
        }
        std::thread::sleep(Duration::from_millis(1));
    }
}

#[cfg(windows)]
unsafe extern "system" fn collect(window: HWND, list: LPARAM) -> BOOL {
    let list = unsafe { &mut *(list.0 as *mut Vec<HWND>) };
    list.push(window);
    BOOL(1)
}

#[cfg(windows)]
/// The process's windows, shown or hidden, in the order Windows keeps them.
pub fn all_windows(pid: u32) -> Vec<HWND> {
    let mut all: Vec<HWND> = Vec::new();
    let _ = unsafe { EnumWindows(Some(collect), LPARAM(&mut all as *mut Vec<HWND> as isize)) };
    all.into_iter().filter(|&window| process_of(window) == pid).collect()
}

#[cfg(windows)]
pub fn showing(pid: u32) -> Vec<HWND> {
    all_windows(pid).into_iter().filter(|&window| visible(window)).collect()
}

#[cfg(windows)]
pub fn visible(window: HWND) -> bool {
    unsafe { IsWindowVisible(window) }.as_bool()
}

#[cfg(windows)]
pub fn title(window: HWND) -> String {
    let mut buffer = [0u16; 256];
    let length = unsafe { GetWindowTextW(window, &mut buffer) };
    String::from_utf16_lossy(&buffer[..length.max(0) as usize])
}

#[cfg(windows)]
pub fn class(window: HWND) -> String {
    let mut buffer = [0u16; 128];
    let length = unsafe { GetClassNameW(window, &mut buffer) };
    String::from_utf16_lossy(&buffer[..length.max(0) as usize])
}

#[cfg(windows)]
/// Far off the screen, where it still works but nobody sees it.
pub fn out_of_sight(window: HWND) {
    let _ = unsafe { SetWindowPos(window, None, -32000, -32000, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE) };
}

#[cfg(windows)]
/// Keeps a window that stays open out of sight for the whole game, such as
/// Dolphin's figure manager, out of Alt+Tab and the taskbar too. Picked there,
/// it took the front, nothing seemed to happen, and the game heard no pad until the next
/// Alt+Tab. A tool window "does not appear in the taskbar or in the dialog
/// that appears when the user presses ALT+TAB" ("Extended Window Styles",
/// Microsoft Learn). The taskbar keeps the button of a window that was showing
/// already until it is asked to take it off, or the window is hidden and shown
/// again ("The Taskbar", Microsoft Learn). Asked, since hiding a window that
/// has the front hands the front to whatever program is behind it.
pub fn out_of_the_switcher(window: HWND) {
    let style = unsafe { GetWindowLongPtrW(window, GWL_EXSTYLE) };
    let wanted = (style | WS_EX_TOOLWINDOW.0 as isize) & !(WS_EX_APPWINDOW.0 as isize);
    if wanted != style {
        unsafe {
            SetWindowLongPtrW(window, GWL_EXSTYLE, wanted);
            if let Ok(taskbar) = CoCreateInstance::<_, ITaskbarList>(&TaskbarList, None, CLSCTX_INPROC_SERVER) {
                let _ = taskbar.HrInit().and_then(|()| taskbar.DeleteTab(window));
            }
        }
    }
}

#[cfg(windows)]
pub fn hide(window: HWND) {
    let _ = unsafe { ShowWindow(window, SW_HIDE) };
}

#[cfg(windows)]
/// Waits until a window has closed, and says whether it did.
pub fn gone(window: HWND) -> bool {
    soon(WAIT, || (!visible(window)).then_some(())).is_some()
}

#[cfg(windows)]
/// The process's window titled `wanted`, put out of sight as soon as it
/// shows. Looked for every millisecond, so it is gone before it can be seen.
pub fn arrives(pid: u32, wanted: &str) -> Option<HWND> {
    soon(WAIT, || {
        let window = showing(pid).into_iter().find(|&w| title(w) == wanted)?;
        out_of_sight(window);
        Some(window)
    })
}

#[cfg(windows)]
/// As `arrives`, for a window that `owner` owns. A Qt widget that is a
/// window of its own gets its parent's window as its transient parent
/// (`QWidgetPrivate::create`, src/widgets/kernel/qwidget.cpp lines 1280 to
/// 1313), and Qt gives Windows that window as its owner
/// (`WindowCreationData::fromWindow` and
/// `QWindowsWindow::updateTransientParent`,
/// src/plugins/platforms/windows/qwindowswindow.cpp lines 791 to 796 and
/// 1939 to 1963; qt/qtbase v6.12.0, the Qt RPCS3's Windows build is made
/// with, .github/workflows/rpcs3.yml line 288, RPCS3/rpcs3 b2e52d6; read 4
/// November 2026). So of two of an emulator's dialogs with one title, such
/// as RPCS3's two figure makers, this is the one the window `owner` opened.
pub fn arrives_over(pid: u32, wanted: &str, owner: HWND) -> Option<HWND> {
    soon(WAIT, || {
        let window = showing(pid)
            .into_iter()
            .find(|&w| title(w) == wanted && unsafe { GetWindow(w, GW_OWNER) }.is_ok_and(|by| by == owner))?;
        out_of_sight(window);
        Some(window)
    })
}

#[cfg(windows)]
/// Qt's menus each open as a window of their own, over everything else.
pub fn open_menus(pid: u32) -> Vec<HWND> {
    showing(pid).into_iter().filter(|&window| class(window).contains("Popup")).collect()
}

/// Chooses an item through a window's menus, `path` naming each menu on
/// the way and then the item. Qt shows a menu's items only while the menu
/// is open, so each menu is opened with ExpandCollapse and moved out of
/// sight as it opens, and the item is chosen with Invoke, which closes them
/// all (docs/what-we-verified.md, "Driving RPCS3's portal from outside
/// works", 5 October 2026). Says whether the item was chosen; menus a try
/// that gave up left open are closed.
pub fn choose_from_menus(automation: &Automation, pid: u32, menus: &IUIAutomationElement, path: &[&str]) -> bool {
    let chosen = through_menus(automation, pid, menus, path).is_some();
    if !chosen {
        for menu in open_menus(pid) {
            key(menu, VK_ESCAPE);
        }
    }
    chosen
}

fn through_menus(automation: &Automation, pid: u32, menus: &IUIAutomationElement, path: &[&str]) -> Option<()> {
    let (item, on_the_way) = path.split_last()?;
    for label in on_the_way {
        expand(&menu_item_soon(automation, pid, menus, label)?)?;
        for menu in open_menus(pid) {
            out_of_sight(menu);
        }
    }
    invoke(&menu_item_soon(automation, pid, menus, item)?)
}

/// A menu item, in the window or in one of the menus open over it.
fn menu_item_soon(automation: &Automation, pid: u32, menus: &IUIAutomationElement, label: &str) -> Option<IUIAutomationElement> {
    soon(WAIT, || {
        automation.menu_item(menus, label).or_else(|| {
            open_menus(pid)
                .into_iter()
                .find_map(|menu| automation.window(menu).and_then(|menu| automation.menu_item(&menu, label)))
        })
    })
}

/// How long an emulator may take over one step through a list before the
/// read gives up. Generous, since a game starting or a level loading can
/// keep the emulator from answering for seconds on a slower PC.
const STEP_LIMIT: Duration = Duration::from_secs(15);
/// How long a step the emulator has taken may take to show in the list.
const SHOW_WAIT: Duration = Duration::from_secs(1);
/// More steps than any maker's list has (RPCS3's Skylanders list, the
/// longest, has 473), so a read that never meets an end still stops.
const MOST_STEPS: usize = 5000;

/// What reading a list gave, and whether the read reached both of its ends.
pub struct Steps<T> {
    pub seen: Vec<T>,
    pub whole: bool,
}

/// Every step of a Qt list, read one at a time as the arrow keys sent to
/// `window` take them while `typing`, the list's own typing box, has the
/// keyboard: as it opens, then down to the end, then up to the top, each
/// as `read` gives it. Proven on RPCS3's Skylander Creator
/// (docs/what-we-verified.md, "Driving RPCS3's portal from outside works",
/// 5 October 2026). `None` when the typing box won't take the keyboard.
///
/// A combo box gives no sign of its ends: the arrow key at the last entry
/// does nothing, and UI Automation shows the entries only while the list is
/// open on screen, and then only the ten in sight (tried on RPCS3
/// 0.0.43-20564 with Qt 6.12.0, 6 November 2026). Nor does a step that
/// hasn't shown yet tell an end from a busy emulator: Qt takes a key in the
/// window's own procedure (qwindowscontext.cpp line 983 at Qt v6.12.0) but
/// queues its event for its own loop to handle later
/// (qwindowsysteminterface.cpp lines 120 to 134). Posted keys and a
/// second's wait used to count a slow step as the end, and a list cut short
/// was kept until RPCS3 updated.
///
/// So a step that shows nothing within `SHOW_WAIT` is checked with one step
/// back. Qt handles the two keys in the order it took them, so the list can
/// land on the entry the last step came from only if that step moved
/// nothing: an end. A step that was only slow brings the list back to where
/// it was, or on to a new entry, and the read stops there, not whole. Each
/// key is sent and waited for rather than posted, so a busy emulator has
/// `STEP_LIMIT` to take it, and a key it doesn't take stops the read too.
/// The read is whole once both ends are proven, which costs one step at
/// each.
pub fn step_through<T: PartialEq + Clone>(window: HWND, typing: &IUIAutomationElement, read: impl Fn() -> T) -> Option<Steps<T>> {
    unsafe { typing.SetFocus() }.ok()?;
    let mut now = read();
    let mut seen = vec![now.clone()];
    // The entry the list was on before the last step, in the direction
    // being read.
    let mut came_from: Option<T> = None;
    let mut ends = vec![(VK_DOWN, VK_UP), (VK_UP, VK_DOWN)];
    let mut bottom_unproven = false;
    let mut pass = 0;
    while pass < ends.len() {
        let (arrow, back) = ends[pass];
        pass += 1;
        loop {
            if seen.len() > MOST_STEPS || !key_taken(window, arrow, STEP_LIMIT) {
                return Some(Steps { seen, whole: false });
            }
            // A read can land half way through a step, between the list and
            // the boxes, so a change counts once two reads agree on it.
            let moved = |now: &T| {
                let first = read();
                (first != *now && read() == first).then_some(first)
            };
            if let Some(next) = soon(SHOW_WAIT, || moved(&now)) {
                seen.push(next.clone());
                came_from = Some(std::mem::replace(&mut now, next));
                continue;
            }
            let Some(before) = came_from.take() else {
                // A list that opens at its last entry has nothing to step
                // back to yet: its top is read first, and its bottom again
                // after.
                if pass == 1 && !bottom_unproven {
                    bottom_unproven = true;
                    ends.push((VK_DOWN, VK_UP));
                    break;
                }
                return Some(Steps { seen, whole: false });
            };
            if !key_taken(window, back, STEP_LIMIT) || soon(STEP_LIMIT, || moved(&now)).as_ref() != Some(&before) {
                return Some(Steps { seen, whole: false });
            }
            // One step into the other direction already.
            came_from = Some(std::mem::replace(&mut now, before));
            break;
        }
    }
    Some(Steps { seen, whole: true })
}

#[cfg(windows)]
pub fn process_of(window: HWND) -> u32 {
    let mut pid = 0u32;
    unsafe { GetWindowThreadProcessId(window, Some(&mut pid)) };
    pid
}

#[cfg(windows)]
/// Whether another of the process's windows owns this one, as it owns its
/// dialogs. The game's window has no owner until it sits in Omoio's, which
/// then owns it.
pub fn owned_by(pid: u32, window: HWND) -> bool {
    unsafe { GetWindow(window, GW_OWNER) }.is_ok_and(|owner| process_of(owner) == pid)
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;
    use windows::core::w;
    use windows::Win32::UI::WindowsAndMessaging::{CreateWindowExW, DestroyWindow, WS_POPUP};

    #[test]
    fn a_window_kept_open_leaves_the_switcher_and_one_only_moved_stays() {
        // SAFETY: a plain window of Windows' own class, gone at the end.
        let window =
            unsafe { CreateWindowExW(WS_EX_APPWINDOW, w!("STATIC"), None, WS_POPUP, 0, 0, 10, 10, None, None, None, None) }
                .unwrap();
        let style = || unsafe { GetWindowLongPtrW(window, GWL_EXSTYLE) } as u32;
        out_of_sight(window);
        assert_eq!(style() & (WS_EX_TOOLWINDOW.0 | WS_EX_APPWINDOW.0), WS_EX_APPWINDOW.0);
        out_of_the_switcher(window);
        assert_eq!(style() & (WS_EX_TOOLWINDOW.0 | WS_EX_APPWINDOW.0), WS_EX_TOOLWINDOW.0);
        unsafe { DestroyWindow(window) }.unwrap();
    }
}
