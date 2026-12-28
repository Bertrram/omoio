//! The Linux half of convert.rs: Cemu making a .wua of a disc image.
//!
//! Cemu's list of titles is a wxWidgets control on GTK that tells the
//! accessibility bus nothing about its rows. So Cemu is given a folder that
//! holds only a link to the disc image, and an empty mlc, which leaves the one
//! row. It is picked with the right button (XTEST), whose menu, and every
//! window after it, is worked over AT-SPI. The pointer is put back where it
//! was, and Cemu's windows are only on the screen for that one click.

use super::portal::{arrives, close, dismiss_message, finish_file_window, main_window, title, until, windows_of};
use crate::backends::qt::{self, role, soon, Automation, UIA_ButtonControlTypeId, UIA_MenuItemControlTypeId};
use crate::win_types::HWND;
use crate::x11;
use std::os::unix::fs::DirBuilderExt;
use std::path::{Path, PathBuf};
use std::process::Child;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// The menu item that opens the Title Manager, and its window's title.
const TITLE_MANAGER: &str = "Title Manager";
/// The windows conversion goes through, as Cemu 2.6 titles them.
const CONVERT: &str = "Convert to compressed Wii U archive (.wua)";
const CONFIRM: &str = "Confirmation";
const SAVE: &str = "Save Wii U game archive file";
const CONVERTING: &str = "Converting to .wua";
const COMPLETE: &str = "Complete";
const FAILED: &str = "Error";

const START_WAIT: Duration = Duration::from_secs(30);
const WAIT: Duration = Duration::from_secs(10);
const LIST_WAIT: Duration = Duration::from_secs(60);
const QUIT_WAIT: Duration = Duration::from_secs(20);

const STOPPED: &str = "Stopped. Nothing was kept.";
const NOT_LISTED: &str = "Cemu didn't list this game's disc. Its key may be missing from the keys file you chose in Settings, under Emulators.";
const LOOKS_DIFFERENT: &str = "Cemu's Title Manager looks different from what Omoio knows.";

/// True while a conversion owns `settings.xml` and its backup file.
static CONVERTING_ACTIVE: AtomicBool = AtomicBool::new(false);

/// Where the original `settings.xml` is kept on disk while conversion runs, so
/// a crash during conversion never leaves Cemu pointing at a temporary folder.
fn backup_path(settings: &Path) -> PathBuf {
    let mut name = settings.as_os_str().to_os_string();
    name.push(".omoio-convert-backup");
    PathBuf::from(name)
}

/// Restores `settings.xml` from an interrupted conversion backup if one exists.
/// Does nothing while a conversion is actively running, and returns an error if
/// a stale backup cannot be restored so callers do not launch or overwrite it.
pub(super) fn restore_interrupted(settings: &Path) -> Result<(), String> {
    if CONVERTING_ACTIVE.load(Ordering::SeqCst) {
        return Ok(());
    }
    let backup = backup_path(settings);
    if !backup.is_file() {
        return Ok(());
    }
    let before = std::fs::read_to_string(&backup)
        .map_err(|_| "Couldn't read Cemu's saved settings backup after an interrupted conversion.".to_string())?;
    crate::core::files::replace(settings, before)
        .map_err(|_| "Couldn't restore Cemu's settings after an interrupted conversion.".to_string())?;
    let _ = std::fs::remove_file(&backup);
    Ok(())
}

struct ConvertingGuard;
impl Drop for ConvertingGuard {
    fn drop(&mut self) {
        CONVERTING_ACTIVE.store(false, Ordering::SeqCst);
    }
}

/// Creates a private, unique temporary folder with exclusive creation (0700).
fn make_private_dir() -> std::io::Result<PathBuf> {
    let base = std::env::temp_dir();
    let pid = std::process::id();
    for attempt in 0..32u32 {
        let nanos = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_nanos());
        let dir = base.join(format!("omoio-convert-{pid}-{nanos}-{attempt}"));
        match std::fs::DirBuilder::new().mode(0o700).create(&dir) {
            Ok(()) => return Ok(dir),
            Err(err) if err.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(err) => return Err(err),
        }
    }
    Err(std::io::Error::new(std::io::ErrorKind::AlreadyExists, "couldn't create unique convert folder"))
}

/// Has Cemu make `disc` into a .wua at `into`, as convert.rs does.
pub fn make_wua(
    exe: &Path,
    settings: &Path,
    english: &str,
    disc: &Path,
    _title: &str,
    into: &Path,
    progress: &dyn Fn(u32),
    cancel: &AtomicBool,
) -> Result<(), String> {
    const NOT_THERE: &str = "This game isn't where it was. Reconnect the drive it's on.";
    let name = disc.file_name().filter(|_| disc.is_file()).ok_or(NOT_THERE)?;
    restore_interrupted(settings)?;
    if CONVERTING_ACTIVE.swap(true, Ordering::SeqCst) {
        return Err("Cemu is already converting another game.".to_string());
    }
    let _guard = ConvertingGuard;
    let backup = backup_path(settings);
    if backup.exists() {
        return Err("Cemu's previous settings backup couldn't be restored.".to_string());
    }
    let before = std::fs::read_to_string(settings).map_err(|_| "Couldn't read Cemu's settings.".to_string())?;
    if cancel.load(Ordering::Relaxed) {
        return Err(STOPPED.to_string());
    }
    crate::core::files::replace(&backup, &before)
        .map_err(|_| "Couldn't back up Cemu's settings before converting.".to_string())?;
    let alone = make_private_dir().map_err(|_| "Couldn't set up a folder for Cemu to read the game from.".to_string())?;
    let (games, mlc) = (alone.join("games"), alone.join("mlc"));
    let linked = std::fs::create_dir(&games)
        .and_then(|()| std::fs::create_dir(&mlc))
        .and_then(|()| std::os::unix::fs::symlink(disc, games.join(name)));
    if linked.is_err() {
        let _ = std::fs::remove_dir_all(&alone);
        let _ = std::fs::remove_file(&backup);
        return Err("Couldn't set up a folder for Cemu to read the game from.".to_string());
    }
    let ours = format!("<GamePaths>\n        <Entry>{}</Entry>\n    </GamePaths>", escaped(&games.to_string_lossy()));
    let mut text = with_game_paths(&before, &ours);
    text = super::set_setting(&text, &[], "mlc_path", &escaped(&mlc.to_string_lossy()));
    text = super::set_setting(&text, &[], "language", english);
    let result = crate::core::files::replace(settings, text)
        .map_err(|_| "Couldn't change Cemu's settings.".to_string())
        .and_then(|()| super::command(exe).spawn().map_err(|_| "Couldn't start Cemu.".to_string()))
        .and_then(|mut cemu| {
            let made = convert(cemu.id(), into, progress, cancel);
            quit(&mut cemu);
            made
        });
    // Only remove the temporary folder and backup once the original settings
    // are safely restored; otherwise keep the backup so the next start recovers.
    match crate::core::files::replace(settings, &before) {
        Ok(()) => {
            let _ = std::fs::remove_file(&backup);
            let _ = std::fs::remove_dir_all(&alone);
            result
        }
        Err(_) => {
            crate::omoio_log::line("Cemu convert: couldn't restore settings.xml; backup kept for recovery.");
            result.and(Err("Couldn't restore Cemu's settings after converting.".to_string()))
        }
    }
}

fn convert(pid: u32, into: &Path, progress: &dyn Fn(u32), cancel: &AtomicBool) -> Result<(), String> {
    let stopped = || cancel.load(Ordering::Relaxed);
    let ui = Automation::new().ok_or("Couldn't reach Cemu's windows.")?;
    let opened = soon(START_WAIT, || {
        std::thread::sleep(Duration::from_millis(100));
        let main = ui.window(main_window(pid)?)?;
        qt::invoke(&ui.menu_item(&main, TITLE_MANAGER)?)
    });
    opened.ok_or(LOOKS_DIFFERENT)?;
    let manager = soon(START_WAIT, || {
        std::thread::sleep(Duration::from_millis(50));
        windows_of(pid).into_iter().find(|&w| title(w) == TITLE_MANAGER)
    })
    .ok_or(LOOKS_DIFFERENT)?;

    // The row is there once Cemu has read the disc, so it is picked until its
    // menu offers to convert it.
    let end = Instant::now() + LIST_WAIT;
    loop {
        if stopped() {
            return Err(STOPPED.to_string());
        }
        if pick_and_convert(&ui, pid, manager).is_some() {
            break;
        }
        if Instant::now() >= end {
            return Err(NOT_LISTED.to_string());
        }
        std::thread::sleep(Duration::from_secs(1));
    }
    qt::out_of_sight(manager);

    let confirm = arrives(pid, CONFIRM, WAIT).ok_or(LOOKS_DIFFERENT)?;
    ok(&ui, confirm).ok_or(LOOKS_DIFFERENT)?;
    let saver = arrives(pid, SAVE, WAIT).ok_or(LOOKS_DIFFERENT)?;
    finish_file_window(pid, saver, into)?;

    let mut dialog = None;
    let mut asked_to_stop = false;
    let mut cancel_at: Option<Instant> = None;
    let started = Instant::now();
    loop {
        if let Some(done) = windows_of(pid).into_iter().find(|&w| title(w) == COMPLETE) {
            ok(&ui, done);
            progress(100);
            return Ok(());
        }
        if windows_of(pid).into_iter().any(|w| title(w) == FAILED) {
            dismiss_message(pid, &[]);
            return Err("Cemu couldn't make the copy. There may not be room on the drive.".to_string());
        }
        if stopped() {
            let first = *cancel_at.get_or_insert_with(Instant::now);
            if first.elapsed() >= Duration::from_secs(5) {
                return Err(STOPPED.to_string());
            }
        }
        match windows_of(pid).into_iter().find(|&w| title(w) == CONVERTING) {
            Some(window) => {
                if dialog.is_none() {
                    qt::out_of_sight(window);
                    dialog = ui.window(window);
                }
                if let Some(dialog) = &dialog {
                    if stopped() && !asked_to_stop {
                        let cancel = ui.of_kind(dialog, UIA_ButtonControlTypeId).into_iter().next();
                        if cancel.and_then(|cancel| qt::invoke(&cancel)).is_some() {
                            asked_to_stop = true;
                        }
                    } else if let Some(bar) = ui.of_role(dialog, role::PROGRESS_BAR).first() {
                        progress(bar.percent());
                    }
                }
            }
            None if asked_to_stop || cancel_at.is_some() => return Err(STOPPED.to_string()),
            // Gone without a word: the word may still be on its way.
            None if dialog.is_some() || started.elapsed() > WAIT => {
                let said = soon(WAIT, || {
                    windows_of(pid).into_iter().map(title).find(|title| title == COMPLETE || title == FAILED)
                });
                said.ok_or(LOOKS_DIFFERENT)?;
                dialog = None;
                continue;
            }
            None => {}
        }
        std::thread::sleep(Duration::from_millis(200));
    }
}

/// Picks the list's one row with the right button and chooses to convert it.
fn pick_and_convert(ui: &Automation, pid: u32, manager: HWND) -> Option<()> {
    let window = ui.window(manager)?;
    // The list's scroll pane holds panels for the whole of it, for its column
    // headings and for its rows: the rows' is the tall one that starts lowest.
    let pane = ui.of_role(&window, role::SCROLL_PANE).into_iter().next()?;
    let (left, top, _, _) = ui
        .of_role(&pane, role::PANEL)
        .iter()
        .filter_map(|panel| panel.extents())
        .filter(|&(_, _, _, height)| height > 100)
        .max_by_key(|&(_, top, _, _)| top)?;
    let before = x11::pointer()?;
    x11::activate(manager.id());
    x11::move_pointer(left + 40, top + 10);
    x11::fake_right_click();
    let item = soon(Duration::from_secs(1), || {
        std::thread::sleep(Duration::from_millis(50));
        ui.toplevels(pid)
            .iter()
            .flat_map(|top| ui.of_kind(top, UIA_MenuItemControlTypeId))
            .find(|item| qt::name(item) == CONVERT)
    });
    x11::move_pointer(before.x, before.y);
    match item {
        Some(item) => qt::invoke(&item),
        None => {
            // A menu without it, or none: shut what opened.
            for menu in qt::open_menus(pid) {
                qt::key(menu, crate::keys::VK_ESCAPE);
            }
            None
        }
    }
}

/// Presses OK on one of Cemu's messages.
fn ok(ui: &Automation, message: HWND) -> Option<()> {
    soon(WAIT, || {
        let element = ui.window(message)?;
        let button = ui.of_kind(&element, UIA_ButtonControlTypeId).into_iter().find(|b| qt::name(b) == "OK")?;
        qt::invoke(&button)
    })
}

fn quit(cemu: &mut Child) {
    let pid = cemu.id();
    for window in windows_of(pid).into_iter().filter(|&w| title(w) == TITLE_MANAGER) {
        close(window);
    }
    if let Some(main) = main_window(pid) {
        close(main);
    }
    until(QUIT_WAIT, || cemu.try_wait().is_ok_and(|status| status.is_some()));
    if cemu.try_wait().is_ok_and(|status| status.is_none()) {
        let _ = cemu.kill();
        let _ = cemu.wait();
    }
}

include!("convert_shared.rs");

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_game_path_is_swapped_in_and_put_back() {
        let empty = "<content>\n    <GamePaths/>\n</content>\n";
        let ours = "<GamePaths>\n        <Entry>/tmp/a</Entry>\n    </GamePaths>";
        let with = with_game_paths(empty, ours);
        assert!(with.contains("<Entry>/tmp/a</Entry>") && !with.contains("<GamePaths/>"));
        assert_eq!(with_game_paths(&with, "<GamePaths/>"), empty);
        assert_eq!(escaped("/games/Tom & Jerry"), "/games/Tom &amp; Jerry");
    }

    #[test]
    fn interrupted_conversion_backup_is_restored() {
        let dir = make_private_dir().unwrap();
        let settings = dir.join("settings.xml");
        let backup = backup_path(&settings);
        std::fs::write(&settings, "<content><mlc_path>/tmp/bad</mlc_path></content>").unwrap();
        std::fs::write(&backup, "<content><mlc_path>/real/mlc01</mlc_path></content>").unwrap();
        restore_interrupted(&settings).unwrap();
        assert_eq!(std::fs::read_to_string(&settings).unwrap(), "<content><mlc_path>/real/mlc01</mlc_path></content>");
        assert!(!backup.exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// With a real Cemu 2.6 and a disc image it can read, with its key.
    #[test]
    #[ignore = "starts Cemu"]
    fn make_a_wua_with_cemu() {
        let var = |name: &str| std::path::PathBuf::from(std::env::var(name).unwrap());
        let (exe, settings, disc, into) = (var("OMOIO_CEMU"), var("OMOIO_SETTINGS"), var("OMOIO_DISC"), var("OMOIO_INTO"));
        let before = std::fs::read_to_string(&settings).unwrap();
        let made = make_wua(&exe, &settings, super::super::ENGLISH, &disc, "", &into, &|pct| println!("{pct}%"), &AtomicBool::new(false));
        assert_eq!(made, Ok(()));
        assert!(into.is_file());
        assert_eq!(std::fs::read_to_string(&settings).unwrap(), before, "Cemu's settings as they were");
    }

    /// The Title Manager's part by itself, with a Cemu 2.6 already running
    /// whose list holds one title, such as an unpacked homebrew one.
    #[test]
    #[ignore = "needs a running Cemu"]
    fn a_running_cemu_converts_the_one_title_it_lists() {
        let pid: u32 = std::env::var("OMOIO_CEMU_PID").unwrap().parse().unwrap();
        let into = std::path::PathBuf::from(std::env::var("OMOIO_INTO").unwrap());
        let seen = std::cell::RefCell::new(Vec::new());
        let made = convert(pid, &into, &|percent| seen.borrow_mut().push(percent), &AtomicBool::new(false));
        assert_eq!(made, Ok(()));
        println!("{} bytes, progress {:?}", std::fs::metadata(&into).unwrap().len(), seen.borrow());
    }
}
