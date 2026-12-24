//! Azahar's window, worked from outside: found by its title, kept out of
//! sight until its game is there, paused, and closed. Read in Azahar's
//! source at the release Omoio installs (src/citra_qt/citra_qt.cpp, Azahar
//! 2127.1.1) and tried on it on 22 December 2026.
//!
//! The game plays in Azahar's one main window. It is called "Azahar
//! 2127.1.1" until the game is loaded and "Azahar 2127.1.1 | the game" from
//! then on (`UpdateWindowTitle`), and started with `-f` it then hides its
//! menu and covers the screen (`ShowFullscreen`), after which Omoio places it
//! like any other game's.

use crate::backends::qt::{all_windows, out_of_sight, owned_by, title, visible};
use std::sync::Mutex;
use std::time::{Duration, Instant};
use windows::core::BOOL;
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::UI::Input::KeyboardAndMouse::{IsWindowEnabled, VK_F24};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumChildWindows, GetForegroundWindow, GetParent, GetWindowLongPtrW, PostMessageW, SendMessageTimeoutW,
    SetWindowTextW, GWL_STYLE, SMTO_NORMAL, WM_CLOSE, WM_KILLFOCUS, WM_SETFOCUS, WS_CAPTION,
};

/// How long a game may take to load before its window is left alone, and it
/// is taken for one that won't start.
pub const START_WAIT: Duration = Duration::from_secs(60);

/// How long Azahar has to take a message.
const ANSWER: Duration = Duration::from_secs(2);

/// The Azahar that should be paused, the one Omoio has paused, the one it
/// has asked to close, and the one whose game it gave a name, by their
/// process, and whether that game's picture has been there.
#[derive(Default)]
struct Told {
    wanted: Option<u32>,
    paused: Option<u32>,
    closing: Option<u32>,
    named: Option<u32>,
    pictured: bool,
}

static TOLD: Mutex<Told> = Mutex::new(Told { wanted: None, paused: None, closing: None, named: None, pictured: false });

fn told() -> std::sync::MutexGuard<'static, Told> {
    TOLD.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn is_main_title(title: &str) -> bool {
    title.starts_with("Azahar ")
}

pub fn is_game_title(title: &str) -> bool {
    is_main_title(title) && title.contains(" | ")
}

/// The main one of Azahar's windows. A second, for the lower screen by
/// itself, is there hidden all along, and is called what the main one is and
/// then "| Secondary Window" in Azahar's language (`UpdateWindowTitle`), so
/// the main one is the one with less in its title. A key or a close given to
/// the other does nothing (seen 22 December 2026).
fn main_window(pid: u32) -> Option<HWND> {
    all_windows(pid)
        .into_iter()
        .filter(|&window| !owned_by(pid, window) && is_main_title(&title(window)))
        .min_by_key(|&window| title(window).len())
}

/// Watches a game start. Azahar shows its list of games for the seconds it
/// takes to load one, which is kept out of sight. A game whose name Azahar
/// can't read, as homebrew may be, leaves the title as it was, so its window
/// is given `name`, once it has lost its frame and so has the game in it.
pub fn prepare(pid: u32, name: String) {
    *told() = Told::default();
    std::thread::spawn(move || {
        let mut seen = false;
        let until = Instant::now() + START_WAIT;
        while Instant::now() < until {
            let window = main_window(pid);
            // Azahar has closed again.
            if seen && window.is_none() {
                return;
            }
            if let Some(window) = window.filter(|&window| visible(window)) {
                seen = true;
                if is_game_title(&title(window)) {
                    return;
                }
                let framed = unsafe { GetWindowLongPtrW(window, GWL_STYLE) } as u32 & WS_CAPTION.0 == WS_CAPTION.0;
                if framed {
                    out_of_sight(window);
                } else {
                    let named = windows::core::HSTRING::from(format!("{} | {name}", title(window)));
                    told().named = Some(pid);
                    let _ = unsafe { SetWindowTextW(window, &named) };
                }
            }
            std::thread::sleep(Duration::from_millis(10));
        }
    });
}

/// Pauses the game while one of Omoio's menus is over it, or lets it carry
/// on. Azahar reads pads whichever window is in front, so a game is kept
/// from hearing them only by standing still.
///
/// Its pause has one key for both, which Omoio has set to one that nobody
/// else presses (settings.rs), so Omoio knows which it is by what it did
/// last. Qt takes such a key only in a window that has the keyboard
/// (`qWidgetShortcutContextMatcher`, qshortcut_widgets.cpp), and the game is
/// hidden behind Big Picture by then, so its window is told it has the
/// keyboard, given the key, and told it has lost it again. Windows' own idea
/// of who has it never changes, and Omoio stays in front.
pub fn pause(pid: u32, paused: bool) -> Result<(), String> {
    let mut told = told();
    told.wanted = paused.then_some(pid);
    settle(&mut told, pid)
}

/// Pauses the game or lets it carry on, if that is wanted and not yet so.
/// Neither can be done before the game is there, or while a message or the
/// 3DS's keyboard is over it: Azahar's window takes no key then, and the
/// game is waiting for an answer anyway. `tidy` tries again until it is.
fn settle(told: &mut Told, pid: u32) -> Result<(), String> {
    let paused = told.wanted == Some(pid);
    if (told.paused == Some(pid)) == paused || told.closing == Some(pid) {
        return Ok(());
    }
    let Some(window) = main_window(pid)
        .filter(|&window| is_game_title(&title(window)) && unsafe { IsWindowEnabled(window) }.as_bool())
    else {
        return Ok(());
    };
    let has_front = || unsafe { GetForegroundWindow() } == window;
    // Azahar has answered the first message, so the key reaches it even when
    // the answer to that one is late, and is never sent a second time.
    let sent = send(window, WM_SETFOCUS);
    if sent {
        crate::backends::qt::key_taken(window, VK_F24, ANSWER);
        told.paused = paused.then_some(pid);
    }
    if !has_front() {
        send(window, WM_KILLFOCUS);
        // It came to the front meanwhile, and has the keyboard after all.
        if has_front() {
            send(window, WM_SETFOCUS);
        }
    }
    if !sent {
        return Err("Azahar isn't answering.".to_string());
    }
    Ok(())
}

fn send(window: HWND, message: u32) -> bool {
    let limit = ANSWER.as_millis() as u32;
    unsafe { SendMessageTimeoutW(window, message, WPARAM(0), LPARAM(0), SMTO_NORMAL, limit, None) }.0 != 0
}

/// Asks Azahar to stop its game and quit. It is asked once: a second close
/// would have it save and shut down what it has already shut down
/// (`GMainWindow::closeEvent`).
pub fn ask_to_close(pid: u32) -> bool {
    let mut told = told();
    if told.closing == Some(pid) {
        return true;
    }
    let asked = main_window(pid)
        .is_some_and(|window| unsafe { PostMessageW(Some(window), WM_CLOSE, WPARAM(0), LPARAM(0)) }.is_ok());
    if asked {
        told.closing = Some(pid);
    }
    asked
}

/// Whether a game's picture is in the window. It is the only window three
/// levels inside Azahar's main one, there from before the game starts until
/// it has stopped, with OpenGL and Vulkan alike (seen 22 December 2026).
fn has_picture(main: HWND) -> bool {
    unsafe extern "system" fn look(window: HWND, found: LPARAM) -> BOOL {
        let (main, deep) = unsafe { &mut *(found.0 as *mut (HWND, bool)) };
        let above = |window: HWND| unsafe { GetParent(window) }.ok().filter(|above| above != main);
        *deep = above(window).and_then(above).is_some();
        BOOL::from(!*deep)
    }
    let mut found = (main, false);
    let _ = unsafe { EnumChildWindows(Some(main), Some(look), LPARAM(&mut found as *mut _ as isize)) };
    found.1
}

/// Closes Azahar once its game has ended by itself, which leaves its list of
/// games where the game was, and sees to a pause that couldn't be done when
/// it was asked for.
///
/// A game Omoio named keeps that name in the title after it has ended, since
/// Azahar's own title hasn't changed and Qt leaves the window's alone (seen
/// 22 December 2026), so that one has ended when its picture has gone.
pub fn tidy(pid: u32, game: isize) {
    let window = HWND(game as *mut _);
    let ended = {
        let mut told = told();
        let _ = settle(&mut told, pid);
        if told.named == Some(pid) {
            let picture = has_picture(window);
            told.pictured |= picture;
            told.pictured && !picture
        } else {
            is_main_title(&title(window)) && !is_game_title(&title(window))
        }
    };
    if ended {
        ask_to_close(pid);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::archive;
    use crate::backends::EmulatorBackend;

    #[test]
    fn the_games_window_is_told_from_azahars_list_and_its_messages() {
        assert!(is_game_title("Azahar 2127.1.1 | Omoio test"));
        assert!(!is_game_title("Azahar 2127.1.1"));
        assert!(!is_game_title("System Archive Not Found"));
        assert!(!is_game_title("Some | program"));
    }

    /// A game that ends while Omoio is minimised was never in Omoio's window,
    /// so `tidy` has nothing to see it by.
    #[test]
    fn azahar_back_on_its_list_of_games_is_asked_to_close() {
        use windows::core::w;
        use windows::Win32::UI::WindowsAndMessaging::{
            CreateWindowExW, DestroyWindow, PeekMessageW, MSG, PM_REMOVE, WINDOW_EX_STYLE, WS_POPUP,
        };
        let title = w!("Azahar 2127.1.1");
        let list = unsafe { CreateWindowExW(WINDOW_EX_STYLE(0), w!("STATIC"), title, WS_POPUP, 0, 0, 9, 9, None, None, None, None) };
        let list = list.unwrap();
        let backend = super::super::Azahar;
        let asked = backend.close_after_game(std::process::id());
        let mut message = MSG::default();
        let told = unsafe { PeekMessageW(&mut message, Some(list), WM_CLOSE, WM_CLOSE, PM_REMOVE) }.as_bool();
        let _ = unsafe { DestroyWindow(list) };
        *super::told() = Told::default();
        assert!(asked && told);
    }

    /// Reads `AZAHAR_GAME` as an import does, unpacking a .cia first, starts
    /// it in the copy of Azahar at `AZAHAR_EXE`, pauses it, lets it carry on,
    /// pauses it again and closes it while it stands still. Azahar's log then
    /// says whether it did each. Says which saves it left, too.
    #[test]
    #[ignore = "starts a copy of Azahar"]
    fn a_real_azahar_starts_out_of_sight_pauses_and_closes() {
        let var = |name: &str| std::env::var(name).unwrap_or_else(|_| panic!("{name} isn't set"));
        let exe = std::path::PathBuf::from(var("AZAHAR_EXE"));
        let mut file = std::path::PathBuf::from(var("AZAHAR_GAME"));
        let unpacked = std::env::temp_dir().join(format!("omoio-azahar-real-{}", std::process::id()));
        if archive::detect_kind(&file) == Some(archive::Kind::Package) {
            archive::extract(&file, archive::Kind::Package, &unpacked, &Default::default(), &mut |_| {}).unwrap().unwrap();
            file = unpacked.clone();
        }
        let read = super::super::Azahar.identify(&file).unwrap();
        println!("{} {} {}", read.title_id, read.title, read.path.display());
        let mut azahar = std::process::Command::new(&exe).arg("-f").arg(&read.path).spawn().unwrap();
        let pid = azahar.id();
        let started = Instant::now();
        prepare(pid, read.title.clone());
        let game = loop {
            assert!(started.elapsed() < START_WAIT, "no game window");
            let found = main_window(pid).filter(|&window| is_game_title(&title(window)));
            if let Some(window) = found {
                break window;
            }
            std::thread::sleep(Duration::from_millis(5));
        };
        println!("{} after {:?}", title(game), started.elapsed());
        assert_eq!(title(game).matches(" | ").count(), 1, "the main window, not the second one");
        let wait = || std::thread::sleep(Duration::from_secs(3));
        wait();
        for paused in [true, true, false, true] {
            pause(pid, paused).unwrap();
            wait();
        }
        let asked = Instant::now();
        assert!(ask_to_close(pid) && ask_to_close(pid), "asked once, and said so again");
        let ended = azahar.wait().unwrap();
        println!("{ended} {:?} after it was asked", asked.elapsed());
        println!("{:?}", super::super::saves::folders(&exe.with_file_name("user"), &read.title_id, &read.path));
        let _ = std::fs::remove_dir_all(&unpacked);
        assert!(ended.success());
    }

    /// Starts `AZAHAR_GAME`, homebrew without a name, in the copy of Azahar at
    /// `AZAHAR_EXE`, and asks for a pause while Azahar's settings are open
    /// over it. The pause is made once they have closed, and Azahar closes
    /// once its game has stopped. Its log says how often it paused.
    #[test]
    #[ignore = "starts a copy of Azahar"]
    fn a_real_azahar_pauses_after_a_dialog_and_closes_after_unnamed_homebrew() {
        use windows::Win32::UI::Input::KeyboardAndMouse::{VK_F21, VK_F22};
        let var = |name: &str| std::env::var(name).unwrap_or_else(|_| panic!("{name} isn't set"));
        let exe = std::path::PathBuf::from(var("AZAHAR_EXE"));
        let user = exe.with_file_name("user");
        super::super::settings::prepare(&user).unwrap();
        let key = |name: &str, key: &str| ("UI", format!("Shortcuts\\Main%20Window\\{name}\\KeySeq"), key.to_string());
        super::super::settings::set(&user, &[key("Stop%20Emulation", "F21"), key("Configure", "F22")]).unwrap();
        let mut azahar = std::process::Command::new(&exe).arg("-f").arg(var("AZAHAR_GAME")).spawn().unwrap();
        let pid = azahar.id();
        prepare(pid, "Unnamed".to_string());
        let wait = || std::thread::sleep(Duration::from_secs(3));
        let game = crate::backends::qt::soon(START_WAIT, || main_window(pid).filter(|&window| is_game_title(&title(window))))
            .expect("a game window");
        let look = || tidy(pid, game.0 as isize);
        wait();
        look();
        assert!(told().pictured);
        let press = |key| assert!(send(game, WM_SETFOCUS) && crate::backends::qt::key_taken(game, key, ANSWER));
        press(VK_F22);
        wait();
        assert!(!unsafe { IsWindowEnabled(game) }.as_bool(), "the settings are open");
        pause(pid, true).unwrap();
        look();
        assert_eq!(told().paused, None, "nothing was sent");
        let settings = all_windows(pid).into_iter().find(|&window| owned_by(pid, window) && visible(window)).unwrap();
        unsafe { PostMessageW(Some(settings), WM_CLOSE, WPARAM(0), LPARAM(0)) }.unwrap();
        wait();
        look();
        assert_eq!(told().paused, Some(pid));
        wait();
        pause(pid, false).unwrap();
        wait();
        look();
        assert_eq!(told().closing, None, "the game is still there");
        press(VK_F21);
        wait();
        assert!(is_game_title(&title(game)), "Azahar left the name Omoio gave it");
        look();
        assert!(azahar.wait().unwrap().success());
        let log = std::fs::read_to_string(user.join("log").join("azahar_log.txt")).unwrap();
        assert_eq!((log.matches("Pausing all cameras").count(), log.matches("Resuming all cameras").count()), (1, 2));
    }
}
