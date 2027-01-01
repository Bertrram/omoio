//! Omoio's own log, `%APPDATA%\Omoio\logs\omoio.log`: what Omoio saw and did
//! that no emulator's log holds, such as which pads it found and what it did
//! on a portal. The emulators' logs are kept per game on the Logs page; this
//! one sits beside them in the same folder, which Settings opens. Once it
//! passes a megabyte it becomes omoio.old.log and a new one starts, so two
//! are kept at most.

use crate::own_language;
use std::collections::BTreeMap;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const LIMIT: u64 = 1024 * 1024;

/// The log's two files, the older first.
pub const FILES: [&str; 2] = ["omoio.old.log", "omoio.log"];

/// How far Omoio's start has come, for `say_if_start_fails`.
static CAME_TO: AtomicU8 = AtomicU8::new(NO_WINDOW);
const NO_WINDOW: u8 = 0;
/// The window is there, still white: the rest is made ready and the page
/// loads.
const WINDOW: u8 = 1;
const PAGE: u8 = 2;

/// Has a failure before the page shows say so in a Windows message box. A player's
/// Omoio showed a white window that was gone a moment later, even after a
/// reinstall, and left nothing to go on (Discord, December 2026). Tauri
/// makes the window and its WebView2 inside its event loop and turns a
/// failure there into a panic ("Failed to setup app", tauri 2.11.5,
/// app.rs), and a release build then ends at once (`panic = "abort"`,
/// Cargo.toml), so the panic hook is the one place to say it.
pub fn say_if_start_fails() {
    let before = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        line(&format!("Omoio failed: {info}"));
        // Any thread's: a release build ends with it, helper or not.
        couldnt_open();
        before(info);
    }));
}

/// Writes a line as Omoio starts, before its window. Registered after the
/// plugin that ends a second Omoio, so one that only brought the first to
/// the front doesn't read as a restart.
pub fn starting<R: tauri::Runtime>() -> tauri::plugin::TauriPlugin<R> {
    tauri::plugin::Builder::new("starting")
        .setup(|_, _| {
            line(&format!("Omoio {} starting", env!("CARGO_PKG_VERSION")));
            #[cfg(not(windows))]
            line(&crate::linux::system_line());
            Ok(())
        })
        .build()
}

/// Omoio's window is there, with nothing in it yet.
pub fn window_made() {
    CAME_TO.fetch_max(WINDOW, Ordering::Relaxed);
    line("Omoio's window is made");
}

/// The page is in Omoio's window, so the player has something to see.
pub fn opened() {
    if CAME_TO.swap(PAGE, Ordering::Relaxed) != PAGE {
        line("Omoio's window opened");
    }
}

/// What the box says of a start that failed there. Nothing once the page is
/// in the window.
fn failed_at(came_to: u8) -> Option<&'static str> {
    match came_to {
        NO_WINDOW if cfg!(not(windows)) => Some(
            "Omoio couldn't open its window. Omoio draws it with WebKitGTK 4.1, which may be missing: install it with \
             your system's own program for that, then start Omoio again.",
        ),
        NO_WINDOW => Some(
            "Omoio couldn't open its window. Omoio draws it with Microsoft Edge WebView2, which may be missing \
             or damaged: reinstalling Omoio sets it up again.",
        ),
        WINDOW => Some("Omoio couldn't start. Start it again. If that doesn't help, restart the computer."),
        _ => None,
    }
}

const IN_THE_LOG: &str = "What went wrong is in Omoio's log, in the logs folder beside Omoio's settings.";

/// Says that Omoio couldn't start, in a box Windows draws itself, as Omoio's
/// own window is what failed.
pub fn couldnt_open() {
    let Some(what) = failed_at(CAME_TO.load(Ordering::Relaxed)) else {
        return;
    };
    let language = folder().map_or("en", |logs| own_language::current(&logs.with_file_name("settings.json")));
    say_in_a_box(&format!("{}\n\n{}", own_language::say(language, what, &[]), own_language::say(language, IN_THE_LOG, &[])));
}

#[cfg(windows)]
fn say_in_a_box(text: &str) {
    use windows::core::PCWSTR;
    use windows::Win32::UI::WindowsAndMessaging::{MessageBoxW, MB_ICONERROR, MB_OK};
    let wide = |text: &str| text.encode_utf16().chain([0]).collect::<Vec<u16>>();
    let (text, title) = (wide(text), wide("Omoio"));
    unsafe { MessageBoxW(None, PCWSTR(text.as_ptr()), PCWSTR(title.as_ptr()), MB_OK | MB_ICONERROR) };
}

#[cfg(not(windows))]
use crate::linux::say_in_a_box;

#[cfg(not(test))]
fn folder() -> Option<PathBuf> {
    #[cfg(windows)]
    let data = PathBuf::from(std::env::var_os("APPDATA")?);
    #[cfg(not(windows))]
    let data = crate::linux::data_dir()?;
    Some(data.join("Omoio").join("logs"))
}

/// A test's lines go to the temporary folder: the code under test logs as it
/// does in the app, and the player's own log isn't the place for it.
#[cfg(test)]
fn folder() -> Option<PathBuf> {
    Some(std::env::temp_dir().join("omoio-test-logs").join(std::process::id().to_string()))
}

pub fn path() -> Option<PathBuf> {
    Some(folder()?.join(FILES[1]))
}

/// The whole log, the older half first: right after a new one starts, what
/// led up to a fault is in the old one. `None` before anything is written.
pub fn read() -> Option<String> {
    read_in(&folder()?)
}

fn read_in(folder: &Path) -> Option<String> {
    let halves = FILES.map(|name| std::fs::read(folder.join(name)).ok());
    let there: Vec<u8> = halves.into_iter().flatten().flatten().collect();
    (!there.is_empty()).then(|| String::from_utf8_lossy(&there).into_owned())
}

/// Writes one line, stamped with the time in UTC. Never fails out loud: a
/// log that can't be written must not stop what it describes.
pub fn line(what: &str) {
    static WRITING: Mutex<()> = Mutex::new(());
    let _one_at_a_time = WRITING.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    let (Some(folder), Some(path)) = (folder(), path()) else {
        return;
    };
    if std::fs::create_dir_all(&folder).is_err() {
        return;
    }
    if std::fs::metadata(&path).is_ok_and(|m| m.len() > LIMIT) {
        let _ = std::fs::rename(&path, folder.join(FILES[0]));
    }
    let Ok(mut file) = std::fs::OpenOptions::new().create(true).append(true).open(&path) else {
        return;
    };
    let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default();
    let _ = writeln!(file, "{} {what}", stamp(now.as_millis() as u64));
}

/// How long a command may take before the log says so. Three frames at 60 a
/// second: less than that nobody feels.
const SLOW: Duration = Duration::from_millis(50);

/// How long the same command then goes unsaid. A menu asks for the pads 20
/// times a second, and on a PC where each took this long the log would hold
/// nothing else within the hour.
const SAID_LATELY: Duration = Duration::from_secs(10);

/// Notes work the page asked for that took long, so what makes Omoio slow on
/// a player's PC is in the log they send. Not each quick one, which would
/// push everything else out of the log.
pub fn if_slow(what: &str, took: Duration, held_the_window: bool) {
    static SAID: Mutex<BTreeMap<String, Instant>> = Mutex::new(BTreeMap::new());
    if took >= SLOW {
        let mut said = SAID.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        if said.get(what).is_some_and(|last| last.elapsed() < SAID_LATELY) {
            return;
        }
        said.insert(what.to_string(), Instant::now());
        drop(said);
        let held = if held_the_window { ", and held the window meanwhile" } else { "" };
        line(&format!("Slow: {what} took {} ms{held}", took.as_millis()));
    }
}

/// `2026-12-09 14:03:07.250`, from milliseconds since 1970 in UTC. The
/// date is Howard Hinnant's `civil_from_days`
/// (howardhinnant.github.io/date_algorithms.html), as no crate in the build
/// formats a date.
pub fn stamp(millis: u64) -> String {
    let secs = millis / 1000;
    let days = (secs / 86_400) as i64;
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    let in_day = secs % 86_400;
    format!(
        "{year:04}-{month:02}-{day:02} {:02}:{:02}:{:02}.{:03}",
        in_day / 3600,
        in_day / 60 % 60,
        in_day % 60,
        millis % 1000
    )
}

#[cfg(test)]
mod tests {
    use super::{failed_at, if_slow, IN_THE_LOG, line, path, read_in, stamp, NO_WINDOW, PAGE, WINDOW};

    #[cfg(windows)]
    #[test]
    fn a_test_never_writes_to_the_players_own_log() {
        let written = path().unwrap();
        assert!(!written.starts_with(std::env::var_os("APPDATA").unwrap()));
        line("written by a test");
        assert!(std::fs::read_to_string(&written).unwrap().contains("written by a test"));
    }

    #[test]
    fn only_a_slow_command_is_noted() {
        let ms = std::time::Duration::from_millis;
        if_slow("a_quick_one", ms(49), true);
        if_slow("a_slow_one", ms(50), false);
        if_slow("a_worse_one", ms(1234), true);
        if_slow("a_worse_one", ms(1235), true);
        let log = std::fs::read_to_string(path().unwrap()).unwrap();
        assert!(!log.contains("a_quick_one"));
        assert!(log.contains("Slow: a_slow_one took 50 ms\n"));
        assert!(log.contains("Slow: a_worse_one took 1234 ms, and held the window meanwhile\n"));
        assert!(!log.contains("1235 ms"), "one asked for many times a second fills the log");
    }

    #[test]
    fn the_older_half_is_read_first() {
        let folder = std::env::temp_dir().join(format!("omoio-log-halves-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        assert_eq!(read_in(&folder), None);
        std::fs::write(folder.join("omoio.log"), "after\n").unwrap();
        assert_eq!(read_in(&folder).as_deref(), Some("after\n"));
        std::fs::write(folder.join("omoio.old.log"), "the fault\n").unwrap();
        assert_eq!(read_in(&folder).as_deref(), Some("the fault\nafter\n"));
        let _ = std::fs::remove_dir_all(&folder);
    }

    #[test]
    fn a_start_that_fails_says_so_in_german_too() {
        for text in [failed_at(NO_WINDOW).unwrap(), failed_at(WINDOW).unwrap(), IN_THE_LOG] {
            assert_ne!(crate::own_language::say("de", text, &[]), text);
            assert_eq!(crate::own_language::say("en", text, &[]), text);
        }
    }

    #[test]
    fn a_start_that_fails_says_so_until_the_page_is_there() {
        let draws_it = if cfg!(windows) { "WebView2" } else { "WebKitGTK" };
        assert!(failed_at(NO_WINDOW).unwrap().contains(draws_it));
        // A white window that would close without a word.
        let half_way = failed_at(WINDOW).unwrap();
        assert!(half_way.starts_with("Omoio couldn't start.") && !half_way.contains(draws_it));
        assert_eq!(failed_at(PAGE), None);
    }

    #[test]
    fn times_are_written_in_utc() {
        assert_eq!(stamp(0), "1970-01-01 00:00:00.000");
        // 9 December 2026, 14:03:07.250 UTC.
        assert_eq!(stamp(1_796_824_987_250), "2026-12-09 14:03:07.250");
        assert_eq!(stamp(951_782_400_000), "2000-02-29 00:00:00.000", "a leap day");
    }
}
