//! Omoio on Linux, where it isn't the same as on Windows.
//!
//! Two kinds of files are in this folder. A file named like one of Omoio's own,
//! such as `tied.rs`, takes that one's place on Linux with the same functions,
//! chosen where the module is declared. This one has what code shared by both
//! systems needs: names Windows gives, and the few things Linux is asked.
//!
//! Much of it says only that something can't be done yet. What is left to do
//! is in docs/linux.md.

pub mod appimage;
pub mod cemu_windows;
pub mod evdev;
pub mod hardware;
#[cfg(test)]
mod pads_proof;
#[cfg(test)]
mod proof;
pub mod x11;

use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use std::ffi::OsStr;
use std::io;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

pub(crate) use crate::coop::NOT_ON_LINUX as NO_FRIENDS;

/// A window of another program, by X11's number for it (x11.rs).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HWND(pub isize);

/// X11's number for one of Omoio's own windows, by the name Windows' has in
/// Tauri. There is none while the window isn't made yet, and never where Omoio
/// is a Wayland program.
pub trait OwnWindow {
    fn hwnd(&self) -> io::Result<HWND>;
}

impl OwnWindow for tauri::WebviewWindow {
    fn hwnd(&self) -> io::Result<HWND> {
        match self.window_handle().map(|handle| handle.as_raw()) {
            Ok(RawWindowHandle::Xlib(window)) => Ok(HWND(window.window as isize)),
            _ => Err(io::ErrorKind::Unsupported.into()),
        }
    }
}

/// Whether Omoio chose X11 for itself (`start_on_x11`).
static CHOSE_X11: AtomicBool = AtomicBool::new(false);

/// Has GTK make Omoio's windows on X11, where the emulators' are. On a Wayland
/// desktop that is XWayland: no Wayland program may see another's window,
/// come over it or hear a key pressed in it. Left alone where no X server
/// answers, or where the player has chosen. Before anything else, as no
/// other thread may read the environment meanwhile.
pub fn start_on_x11() {
    if std::env::var_os(GTK_ON).is_none() && x11::there() {
        // SAFETY: called first, while this is the only thread.
        unsafe { std::env::set_var(GTK_ON, "x11") };
        CHOSE_X11.store(true, Ordering::Relaxed);
    }
}

/// The variable GTK 3 takes what to draw on from ("Running GTK+ Applications",
/// docs.gtk.org).
const GTK_ON: &str = "GDK_BACKEND";

/// Whether this is the Steam Deck's Game Mode, or another gamescope. It shows
/// one window at a time and picks it itself: one that isn't minimised, and of
/// those the one shown last (steamcompmgr.cpp, `is_focus_priority_greater`,
/// master, read 1 January 2027). It sets this for what runs in it (main.cpp).
pub fn in_gamescope() -> bool {
    std::env::var_os("GAMESCOPE_WAYLAND_DISPLAY").is_some()
}

/// Keeps WebKit from handing pictures to the screen through the graphics card's
/// own memory where that is NVIDIA's driver, with which Omoio's window can stay
/// empty (tauri-apps/tauri issue 9394). Left alone where the player has chosen: 0
/// switches it back on (WebKit, UIProcess/gtk/AcceleratedBackingStore.cpp).
/// Called as `start_on_x11` is.
pub fn mind_nvidia() {
    const OFF: &str = "WEBKIT_DISABLE_DMABUF_RENDERER";
    if std::env::var_os(OFF).is_none() && Path::new("/proc/driver/nvidia/version").exists() {
        // SAFETY: as in `start_on_x11`.
        unsafe { std::env::set_var(OFF, "1") };
    }
}

/// Which Linux this is, for a report and Omoio's log: the desktop and the
/// graphics driver decide most of what can go wrong here.
pub fn system_line() -> String {
    let set = |name: &str| std::env::var(name).unwrap_or_else(|_| "not set".into());
    let nvidia = std::fs::read_to_string("/sys/module/nvidia/version").map(|version| format!(", NVIDIA's driver {}", version.trim()));
    format!(
        "Linux: {}, kernel {}, desktop {} on {}{}{}",
        sysinfo::System::long_os_version().unwrap_or_else(|| "unknown".into()),
        sysinfo::System::kernel_version().unwrap_or_else(|| "unknown".into()),
        set("XDG_CURRENT_DESKTOP"),
        set("XDG_SESSION_TYPE"),
        if in_gamescope() { ", in gamescope" } else { "" },
        nvidia.unwrap_or_default()
    )
}

/// Takes that choice out of what another program gets, which has its own.
fn without_own_choice(command: &mut std::process::Command) {
    if CHOSE_X11.load(Ordering::Relaxed) {
        command.env_remove(GTK_ON);
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct POINT {
    pub x: i32,
    pub y: i32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RECT {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

/// A key by Windows' number for it ("Virtual-Key Codes", Microsoft Learn).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(non_camel_case_types, reason = "Windows' name for it")]
pub struct VIRTUAL_KEY(pub u16);

pub const VK_TAB: VIRTUAL_KEY = VIRTUAL_KEY(0x09);
pub const VK_RETURN: VIRTUAL_KEY = VIRTUAL_KEY(0x0D);
pub const VK_SHIFT: VIRTUAL_KEY = VIRTUAL_KEY(0x10);
pub const VK_CONTROL: VIRTUAL_KEY = VIRTUAL_KEY(0x11);
pub const VK_MENU: VIRTUAL_KEY = VIRTUAL_KEY(0x12);
pub const VK_ESCAPE: VIRTUAL_KEY = VIRTUAL_KEY(0x1B);
pub const VK_NEXT: VIRTUAL_KEY = VIRTUAL_KEY(0x22);
pub const VK_HOME: VIRTUAL_KEY = VIRTUAL_KEY(0x24);
pub const VK_LEFT: VIRTUAL_KEY = VIRTUAL_KEY(0x25);
pub const VK_UP: VIRTUAL_KEY = VIRTUAL_KEY(0x26);
pub const VK_RIGHT: VIRTUAL_KEY = VIRTUAL_KEY(0x27);
pub const VK_DOWN: VIRTUAL_KEY = VIRTUAL_KEY(0x28);
pub const VK_INSERT: VIRTUAL_KEY = VIRTUAL_KEY(0x2D);
pub const VK_LWIN: VIRTUAL_KEY = VIRTUAL_KEY(0x5B);
pub const VK_RWIN: VIRTUAL_KEY = VIRTUAL_KEY(0x5C);
pub const VK_NUMPAD0: VIRTUAL_KEY = VIRTUAL_KEY(0x60);
pub const VK_NUMPAD1: VIRTUAL_KEY = VIRTUAL_KEY(0x61);
pub const VK_NUMPAD2: VIRTUAL_KEY = VIRTUAL_KEY(0x62);
pub const VK_NUMPAD3: VIRTUAL_KEY = VIRTUAL_KEY(0x63);
pub const VK_NUMPAD4: VIRTUAL_KEY = VIRTUAL_KEY(0x64);
pub const VK_NUMPAD5: VIRTUAL_KEY = VIRTUAL_KEY(0x65);
pub const VK_NUMPAD6: VIRTUAL_KEY = VIRTUAL_KEY(0x66);
pub const VK_NUMPAD7: VIRTUAL_KEY = VIRTUAL_KEY(0x67);
pub const VK_NUMPAD8: VIRTUAL_KEY = VIRTUAL_KEY(0x68);
pub const VK_NUMPAD9: VIRTUAL_KEY = VIRTUAL_KEY(0x69);
pub const VK_DECIMAL: VIRTUAL_KEY = VIRTUAL_KEY(0x6E);
pub const VK_F11: VIRTUAL_KEY = VIRTUAL_KEY(0x7A);
pub const VK_LSHIFT: VIRTUAL_KEY = VIRTUAL_KEY(0xA0);
pub const VK_RSHIFT: VIRTUAL_KEY = VIRTUAL_KEY(0xA1);

/// Whether the process runs. One that has ended and waits for its parent to
/// take note of it, a zombie, doesn't.
pub fn runs(pid: u32) -> bool {
    std::fs::read_to_string(format!("/proc/{pid}/stat")).is_ok_and(|stat| is_running(&stat))
}

/// The state comes after the program's name, which is in brackets and may
/// hold any character itself (proc_pid_stat(5)).
fn is_running(stat: &str) -> bool {
    stat.rsplit_once(')').is_some_and(|(_, rest)| !matches!(rest.trim_start().chars().next(), None | Some('Z' | 'X')))
}

pub fn kill(pid: u32) {
    if let Ok(pid) = libc::pid_t::try_from(pid) {
        // SAFETY: only takes numbers. 0 and below would mean more than one process.
        unsafe { libc::kill(pid.max(1), libc::SIGKILL) };
    }
}

/// Opens a file to read, unless it is open already. Windows refuses that by
/// itself when it is asked to. Linux doesn't, so the files every program of the
/// player's has open are gone through, Omoio's own too (proc_pid_fd(5)).
/// Nothing keeps one from opening it a moment later.
pub fn open_alone(file: &Path) -> io::Result<std::fs::File> {
    let opened = std::fs::File::open(file)?;
    let about = opened.metadata()?;
    let in_folder = |folder: PathBuf| std::fs::read_dir(folder).into_iter().flatten().flatten();
    let programs = in_folder("/proc".into()).filter(|one| one.file_name().to_string_lossy().bytes().all(|letter| letter.is_ascii_digit()));
    let is_it = |held: PathBuf| held.metadata().is_ok_and(|held| (held.dev(), held.ino()) == (about.dev(), about.ino()));
    // The first is the one opened here.
    if programs.flat_map(|one| in_folder(one.path().join("fd"))).filter(|held| is_it(held.path())).nth(1).is_some() {
        return Err(io::Error::from_raw_os_error(libc::ETXTBSY));
    }
    Ok(opened)
}

/// The folder the player's programs keep their data in, as Tauri has it
/// (`data_dir`): XDG_DATA_HOME, or ~/.local/share (XDG Base Directory
/// Specification).
pub fn data_dir() -> Option<PathBuf> {
    let set = std::env::var_os("XDG_DATA_HOME").map(PathBuf::from).filter(|folder| folder.is_absolute());
    set.or_else(|| Some(std::env::home_dir()?.join(".local/share")))
}

/// What one of Linux's clocks says (clock_gettime(2)).
pub fn clock(which: libc::clockid_t) -> std::time::Duration {
    let mut now = libc::timespec { tv_sec: 0, tv_nsec: 0 };
    // SAFETY: fills in the struct given, which outlives the call.
    unsafe { libc::clock_gettime(which, &mut now) };
    std::time::Duration::new(now.tv_sec as u64, now.tv_nsec as u32)
}

/// How many seconds the player's clock is ahead of UTC at `at`, counted from
/// 1970.
pub fn ahead_of_utc(at: i64) -> i64 {
    // SAFETY: an all zero `tm` is a valid one, and both outlive the call.
    unsafe {
        let mut here: libc::tm = std::mem::zeroed();
        if libc::localtime_r(&at, &mut here).is_null() {
            return 0;
        }
        here.tm_gmtoff
    }
}

/// The program to start for another Omoio. An AppImage runs from a folder that
/// is gone once it ends, and says where its own file is (APPIMAGE,
/// docs.appimage.org, "Environment variables").
pub fn itself() -> io::Result<PathBuf> {
    std::env::var_os("APPIMAGE").map_or_else(std::env::current_exe, |file| Ok(file.into()))
}

/// Opens a folder in the player's file manager.
pub fn open_folder(folder: &Path) -> Result<(), String> {
    open(folder.as_os_str())
}

/// Opens a folder or a link in the player's own program for it.
fn open(what: &OsStr) -> Result<(), String> {
    let mut opener = std::process::Command::new("xdg-open");
    appimage::clean(&mut opener);
    let mut opened = opener.arg(what).spawn().map_err(|why| why.to_string())?;
    // Some file managers keep it until their window is closed.
    std::thread::spawn(move || opened.wait());
    Ok(())
}

/// A link the interface may open, as capabilities/default.json lists them. A *
/// at the end stands for anything.
#[derive(Debug, serde::Deserialize)]
struct Link {
    url: String,
}

impl Link {
    fn allows(&self, url: &str) -> bool {
        self.url.strip_suffix('*').map_or(url == self.url, |start| url.starts_with(start))
    }
}

#[tauri::command]
async fn open_url(links: tauri::ipc::CommandScope<Link>, url: String) -> Result<(), String> {
    if !links.allows().iter().any(|link| link.allows(&url)) {
        return Err(url);
    }
    open(OsStr::new(&url)).inspect_err(|why| crate::omoio_log::line(&format!("couldn't open {url}: {why}")))
}

/// Opens links in place of Tauri's own plugin of this name, which starts the
/// browser with what Omoio's AppImage put in the environment (open 5.4.2,
/// src/unix.rs). The browser would then load Omoio's old libraries.
pub fn opener() -> tauri::plugin::TauriPlugin<tauri::Wry> {
    tauri::plugin::Builder::new("opener").invoke_handler(tauri::generate_handler![open_url]).build()
}

/// Says in a box that Omoio couldn't start. Only the thread that started GTK
/// may, and a panic on another has its words in the log and the terminal.
pub fn say_in_a_box(text: &str) {
    use gtk::prelude::*;
    eprintln!("{text}");
    if gtk::is_initialized_main_thread() || (!gtk::is_initialized() && gtk::init().is_ok()) {
        let none = gtk::Window::NONE;
        let flags = gtk::DialogFlags::empty();
        gtk::MessageDialog::new(none, flags, gtk::MessageType::Error, gtk::ButtonsType::Ok, text).run();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::process::{Command, Stdio};

    #[test]
    fn only_the_links_listed_are_opened() {
        let link = |url: &str| Link { url: url.to_string() };
        assert!(link("https://omoio.app/").allows("https://omoio.app/"));
        assert!(!link("https://omoio.app/").allows("https://omoio.app/other"));
        assert!(link("https://rawg.io/*").allows("https://rawg.io/games"));
        assert!(!link("https://rawg.io/*").allows("file:///etc/passwd"));
    }

    #[test]
    fn a_process_runs_until_it_has_ended() {
        assert!(is_running("7 (a) b) S 1 7 7 0"), "brackets in its name");
        assert!(!is_running("7 (cemu) Z 1 7 7 0") && !is_running("") && !is_running("7 (cemu)"));
        let mut sleeps = Command::new("sleep").arg("60").spawn().unwrap();
        assert!(runs(sleeps.id()));
        kill(sleeps.id());
        let until = std::time::Instant::now() + std::time::Duration::from_secs(5);
        while runs(sleeps.id()) && std::time::Instant::now() < until {
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        assert!(!runs(sleeps.id()), "a zombie by now");
        sleeps.wait().unwrap();
    }

    #[test]
    fn a_file_that_is_open_isnt_opened_again() {
        let file = std::env::temp_dir().join(format!("omoio-open-alone-{}", std::process::id()));
        std::fs::write(&file, b"a figure").unwrap();
        let own = open_alone(&file).unwrap();
        assert!(open_alone(&file).is_err(), "Omoio's own counts, as on Windows");
        drop(own);
        let mut reads = Command::new("sleep").arg("60").stdin(Stdio::from(std::fs::File::open(&file).unwrap())).spawn().unwrap();
        let taken = open_alone(&file);
        reads.kill().unwrap();
        reads.wait().unwrap();
        assert_eq!(taken.unwrap_err().raw_os_error(), Some(libc::ETXTBSY));
        assert!(open_alone(&file).is_ok());
        std::fs::remove_file(&file).unwrap();
        assert_eq!(open_alone(&file).unwrap_err().kind(), io::ErrorKind::NotFound);
    }
}
