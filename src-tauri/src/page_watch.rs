//! Notices when Omoio's page stops answering, and writes in Omoio's log what
//! was stuck and what it waited for.
//!
//! On 27 December 2026 the page froze a few seconds after a Wii game
//! started, and stayed so after Dolphin had ended. WebView2's own process
//! answered nobody, while Omoio's window and the watch of the game went on,
//! and nothing in the log said more. A player who sends a log of the same
//! says with these lines whose thread it was.

#[cfg(windows)]
use crate::backends::rpcs3::overlay;
use crate::session::Session;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Once};
use std::time::Duration;
use tauri::{AppHandle, Manager};
#[cfg(windows)]
use windows::core::BOOL;
#[cfg(windows)]
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
#[cfg(windows)]
use windows::Win32::System::Diagnostics::Debug::{
    CloseThreadWaitChainSession, GetThreadWaitChain, OpenThreadWaitChainSession, WctAlpcType, WctComActivationType,
    WctComType, WctCriticalSectionType, WctMutexType, WctProcessWaitType, WctSendMessageType, WctStatusBlocked,
    WctThreadType, WctThreadWaitType, OPEN_THREAD_WAIT_CHAIN_SESSION_FLAGS, WAITCHAIN_NODE_INFO, WAIT_CHAIN_THREAD_OPTIONS,
    WCT_OUT_OF_PROC_COM_FLAG, WCT_OUT_OF_PROC_CS_FLAG, WCT_OUT_OF_PROC_FLAG,
};
#[cfg(windows)]
use windows::Win32::UI::WindowsAndMessaging::{
    EnumChildWindows, GetWindowThreadProcessId, SendMessageTimeoutW, SMTO_NORMAL, WM_NULL,
};

const ASK_EVERY: Duration = Duration::from_secs(10);
/// How long an answer may take: the page answers in milliseconds, and a PC
/// busy starting a game gets room.
const LIMIT: Duration = Duration::from_secs(10);
const STEP: Duration = Duration::from_millis(100);

/// Starts the watch, once the page is there to be asked.
pub fn start(app: &AppHandle) {
    static STARTED: Once = Once::new();
    let app = app.clone();
    STARTED.call_once(|| {
        std::thread::spawn(move || watch(&app));
    });
}

fn watch(app: &AppHandle) {
    // Asked for now: later it would wait on the very thread it is about.
    #[cfg(windows)]
    let Some(main) = app.get_webview_window("main").and_then(|main| main.hwnd().ok()).map(|hwnd| hwnd.0 as isize) else {
        return;
    };
    while let Some(window) = app.get_webview_window("main") {
        let (thread, page) = (Arc::new(AtomicBool::new(false)), Arc::new(AtomicBool::new(false)));
        let (heard, answered) = (thread.clone(), page.clone());
        let asked = app.run_on_main_thread(move || heard.store(true, Ordering::Relaxed)).is_ok()
            && window.eval_with_callback("1", move |_| answered.store(true, Ordering::Relaxed)).is_ok();
        if !asked {
            return;
        }
        if !within(LIMIT, || page.load(Ordering::Relaxed)) {
            #[cfg(windows)]
            crate::omoio_log::line(&stuck(app, main, thread.load(Ordering::Relaxed)));
            #[cfg(target_os = "linux")]
            crate::omoio_log::line(&stuck(app, thread.load(Ordering::Relaxed)));
            // The same question is waited on, so none pile up.
            while !page.load(Ordering::Relaxed) {
                if app.get_webview_window("main").is_none() {
                    return;
                }
                std::thread::sleep(STEP);
            }
            crate::omoio_log::line("Omoio's page answers again");
        }
        std::thread::sleep(ASK_EVERY);
    }
}

/// Counted in looks, not by the clock, which runs on while the PC sleeps.
fn within(limit: Duration, done: impl Fn() -> bool) -> bool {
    (0..limit.as_millis() / STEP.as_millis()).any(|_| {
        std::thread::sleep(STEP);
        done()
    })
}

/// What to write down. Linux follows no chain of waits, so only whose end
/// is silent.
#[cfg(target_os = "linux")]
fn stuck(app: &AppHandle, heard: bool) -> String {
    format!(
        "Omoio's page hasn't answered for {} seconds. Omoio's window {} asked. A game runs: {}",
        LIMIT.as_secs(),
        if heard { "does what it is" } else { "doesn't do what it is" },
        if app.state::<Session>().pid().is_some() { "yes" } else { "no" },
    )
}

#[cfg(windows)]
/// What to write down. Every program but Omoio, WebView2 and the emulator is
/// the player's own business and isn't named.
fn stuck(app: &AppHandle, main: isize, heard: bool) -> String {
    let main = HWND(main as *mut _);
    let emulator = app.state::<Session>().pid();
    let view = view_in(main);
    let view_process = view.map(|view| thread_of(view).1);
    let who = |pid: u32| match pid {
        _ if pid == std::process::id() => "Omoio",
        _ if Some(pid) == view_process => "WebView2",
        _ if Some(pid) == emulator => "the emulator",
        _ => "another program",
    };
    let front = match overlay::front() {
        0 => "no window",
        front => who(overlay::process_of(front)),
    };
    let view = view.map_or("WebView2 has no window".to_string(), |view| {
        let takes = if takes_messages(view) { "takes" } else { "doesn't take" };
        format!("WebView2's window {takes} messages: {}", chain(thread_of(view).0, who))
    });
    format!(
        "Omoio's page hasn't answered for {} seconds. Omoio's window {} asked: {}. {view}. In front: {front}. A game runs: {}",
        LIMIT.as_secs(),
        if heard { "does what it is" } else { "doesn't do what it is" },
        chain(thread_of(main).0, who),
        if emulator.is_some() { "yes" } else { "no" },
    )
}

#[cfg(windows)]
fn thread_of(window: HWND) -> (u32, u32) {
    let mut process = 0;
    let thread = unsafe { GetWindowThreadProcessId(window, Some(&mut process)) };
    (thread, process)
}

#[cfg(windows)]
/// The window WebView2's own process draws the page in: the first inside
/// Omoio's that isn't Omoio's (Chrome_WidgetWin_1, looked at on 27 December
/// 2026). The graphics process has its window inside that one.
fn view_in(main: HWND) -> Option<HWND> {
    unsafe extern "system" fn look(window: HWND, found: LPARAM) -> BOOL {
        let ours = thread_of(window).1 == std::process::id();
        if !ours {
            unsafe { *(found.0 as *mut Option<HWND>) = Some(window) };
        }
        BOOL::from(ours)
    }
    let mut found: Option<HWND> = None;
    let _ = unsafe { EnumChildWindows(Some(main), Some(look), LPARAM(&mut found as *mut _ as isize)) };
    found
}

#[cfg(windows)]
/// Whether the window's thread takes a message that asks nothing of it. One
/// that waits on another window's answer still does; one that waits on
/// anything else doesn't.
fn takes_messages(window: HWND) -> bool {
    unsafe { SendMessageTimeoutW(window, WM_NULL, WPARAM(0), LPARAM(0), SMTO_NORMAL, 2000, None) }.0 != 0
}

#[cfg(windows)]
/// What a thread waits for, as Windows follows it from thread to thread
/// ("Wait Chain Traversal", Microsoft Learn), such as "WebView2 waits > a
/// window's answer > Omoio waits". Windows knows only some kinds of waits: a
/// thread that waits for anything else, or for nothing to do, stands alone.
fn chain(thread: u32, who: impl Fn(u32) -> &'static str) -> String {
    let mut nodes = [WAITCHAIN_NODE_INFO::default(); 16];
    let (mut count, mut circle) = (nodes.len() as u32, BOOL(0));
    let read = unsafe {
        let session = OpenThreadWaitChainSession(OPEN_THREAD_WAIT_CHAIN_SESSION_FLAGS(0), None);
        if session.is_null() {
            return "not known".to_string();
        }
        let how = WAIT_CHAIN_THREAD_OPTIONS(WCT_OUT_OF_PROC_FLAG.0 | WCT_OUT_OF_PROC_COM_FLAG.0 | WCT_OUT_OF_PROC_CS_FLAG.0);
        let read = GetThreadWaitChain(session, None, how, thread, &mut count, nodes.as_mut_ptr(), &mut circle);
        CloseThreadWaitChainSession(session);
        read
    };
    if read.is_err() {
        return "not known".to_string();
    }
    let mut steps: Vec<&str> = Vec::new();
    // Windows says how many there are, even when that is more than it gave.
    for node in nodes.iter().take(count as usize) {
        if node.ObjectType == WctThreadType {
            steps.push(who(unsafe { node.Anonymous.ThreadObject.ProcessId }));
            steps.push(if node.ObjectStatus == WctStatusBlocked { "waits" } else { "runs" });
            continue;
        }
        steps.push(match node.ObjectType {
            kind if kind == WctSendMessageType => "> a window's answer >",
            kind if kind == WctCriticalSectionType || kind == WctMutexType => "> a lock >",
            kind if kind == WctComType || kind == WctComActivationType || kind == WctAlpcType => "> a call's answer >",
            kind if kind == WctThreadWaitType || kind == WctProcessWaitType => "> its end >",
            _ => "> something else >",
        });
    }
    if circle.as_bool() {
        steps.push("(in a circle)");
    }
    steps.join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_answer_is_waited_for_no_longer_than_the_limit() {
        assert!(within(LIMIT, || true));
        assert!(!within(Duration::from_millis(200), || false));
    }

    #[cfg(windows)]
    #[test]
    fn a_thread_stuck_on_anothers_window_says_whose() {
        use std::sync::mpsc::channel;
        use windows::core::w;
        use windows::Win32::System::Threading::GetCurrentThreadId;
        use windows::Win32::UI::WindowsAndMessaging::{
            CreateWindowExW, DestroyWindow, SendMessageW, WINDOW_EX_STYLE, WS_POPUP,
        };
        let (made, window) = channel();
        let (let_go, held) = channel::<()>();
        // Its thread never looks for messages until it is let go.
        let owner = std::thread::spawn(move || unsafe {
            let window =
                CreateWindowExW(WINDOW_EX_STYLE(0), w!("STATIC"), None, WS_POPUP, 0, 0, 1, 1, None, None, None, None).unwrap();
            made.send(window.0 as isize).unwrap();
            held.recv().unwrap();
            let _ = DestroyWindow(window);
        });
        let window = window.recv().unwrap();
        let (asks, asker) = channel();
        let sender = std::thread::spawn(move || unsafe {
            asks.send(GetCurrentThreadId()).unwrap();
            SendMessageW(HWND(window as *mut _), WM_NULL, None, None);
        });
        let asker = asker.recv().unwrap();
        let who = |pid| if pid == std::process::id() { "Omoio" } else { "another program" };
        let wanted = "Omoio waits > a window's answer > Omoio waits";
        let mut said = String::new();
        let seen = (0..50).any(|_| {
            std::thread::sleep(STEP);
            said = chain(asker, who);
            said == wanted
        });
        let takes = takes_messages(HWND(window as *mut _));
        let_go.send(()).unwrap();
        owner.join().unwrap();
        sender.join().unwrap();
        assert!(seen, "{said}");
        assert!(!takes);
    }
}
