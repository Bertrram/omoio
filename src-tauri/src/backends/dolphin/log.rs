//! Dolphin's log of a session, kept by Omoio after the game like every
//! emulator's.
//!
//! Dolphin writes a log file only when asked to, and then only the kinds of
//! message switched on one by one, at the level asked for: Logger.ini's
//! `[Options]` `WriteToFile` and `Verbosity`, and one line per kind under
//! `[Logs]`, all off as it ships (`LogManager`, Source/Core/Common/Logging/
//! LogManager.cpp, Dolphin 2609a). It adds to `Logs/dolphin.log` without
//! ever starting it afresh (`std::ios::app`), so Omoio empties it before each
//! game, and what Omoio keeps afterwards is that game's alone.

use super::ini;
use crate::core::console::Console;
use crate::core::{ending, files};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

/// Notices, errors and warnings (`LogLevel`, Common/Logging/Log.h: 1 to 3).
const VERBOSITY: &str = "3";

/// The kinds of message that say how a game started and what went wrong in
/// it: booting the disc, Dolphin's core and common code, its picture, the
/// emulated USB devices, which the Skylanders portal is one of, its sound,
/// which says there when it couldn't start, the master
/// log, where Dolphin puts the warnings it no longer shows as boxes
/// (settings.rs; `ShowMessageAlert`, Common/MsgHandler.cpp, writes each one
/// there as a warning), and its controller interface, which notes each pad
/// it finds (`added_devices`), and its reading of disc images, which says
/// what is wrong with one ("DIO", DiscIO/VolumeWii.cpp and
/// CompressedBlob.cpp). Each is the short name Dolphin files it
/// under (`LogManager::LogManager`, the controller interface's "CI").
const KINDS: [&str; 9] = ["BOOT", "CORE", "COMMON", "Video", "IOS_USB", "Audio", "MASTER", "CI", "DIO"];

pub fn path(user: &Path) -> PathBuf {
    user.join("Logs").join("dolphin.log")
}

/// Every device Dolphin found while the log was kept, by the name a layout
/// binds it with, such as `SDL/0/DualSense Wireless Controller`. Dolphin
/// notes each one as it takes it in, "Added device: " and that name, as a
/// notice of its controller interface (`ControllerInterface::AddDevice`,
/// InputCommon/ControllerInterface/ControllerInterface.cpp line 273, the
/// name from `Device::GetQualifiedName`, CoreDevice.cpp line 85; Dolphin
/// 2609a, read 14 October 2026), and the log file gets each line as it is
/// logged (`FileLogListener::Log` flushes it). The pads plugged in as
/// Dolphin starts are taken in before its main window opens, and so before
/// any game (`UICommon::InitControllers`, called from `MainWindow`'s
/// constructor), and those plugged in later as they arrive.
pub fn added_devices(log: &str) -> Vec<&str> {
    log.lines()
        .filter_map(|line| line.split_once("Added device: "))
        .map(|(_, device)| device.trim_end())
        .filter(|device| !device.is_empty())
        .collect()
}

/// Why Dolphin won't start the game, asked while its window hasn't come.
/// Dolphin shows the game's window before it starts the disc
/// (`MainWindow::StartGame`, DolphinQt/MainWindow.cpp line 1218,
/// Dolphin 2609a, read 26 December 2026), so a log that has it starting one
/// with no window there is of a start that failed. Started with its main
/// window, for the portal, Dolphin then stays up, out of sight, and the game
/// would be waited for without end. `since` is when Omoio began to wait, a
/// moment after Dolphin started.
pub fn refusal(user: &Path, console: Console, since: SystemTime) -> Option<&'static str> {
    let path = path(user);
    let written = std::fs::metadata(&path).ok()?.modified().ok()?;
    if written + Duration::from_secs(5) < since {
        return None;
    }
    ending::early_end(console, &files::read_ends(&path, files::LOG_END).ok()?, false, false)
}

/// How long Dolphin may take to open a game's window before the player is
/// asked whether to wait. Nothing is stopped by it, so it only has to be past
/// what a slow start takes. Before that window comes, Dolphin only starts
/// itself, reads the disc's header and sets up the controllers
/// (`MainWindow::MainWindow`, DolphinQt/MainWindow.cpp lines 215 to 333,
/// Dolphin 2609a); shaders are built and the game is loaded after it, so
/// neither counts here. The longest of those known is Windows' own search for
/// controllers, which "can take a minute even with no controllers"
/// (SDL_dinputjoystick.c line 408, SDL 3.4.12, the one Dolphin is built
/// with). The half minute on top is Omoio's own choice: room for a virus
/// scanner's first look at Dolphin and an external drive that was asleep.
const HELD_UP_AFTER: Duration = Duration::from_secs(90);

/// The log of the start that began at `since`, or nothing when Dolphin hasn't
/// written one: the file there is an earlier game's then.
fn of_this_start(user: &Path, since: SystemTime) -> Option<String> {
    let path = path(user);
    let written = std::fs::metadata(&path).ok()?.modified().ok()?;
    (written + Duration::from_secs(5) >= since).then(|| files::read_ends(&path, files::LOG_END).ok())?
}

/// Whether Dolphin, whose game's window hasn't come after `waited`, is stuck
/// before it got to the game. It opens every controller first and waits for
/// each without a limit (`InputBackend::InputBackend`, InputCommon/
/// ControllerInterface/SDL/SDL.cpp line 237), and one that never answers
/// leaves its main window there with no game (Discord, ticket 78, December
/// 2026: the game started with the controller unplugged).
pub fn held_up(user: &Path, since: SystemTime, waited: Duration) -> bool {
    waited >= HELD_UP_AFTER && !of_this_start(user, since).is_some_and(|log| log.contains(ending::DOLPHIN_BOOTING))
}

/// How far a start without a game's window got, for the log a player sends.
/// The keyboard is the first device Dolphin adds, once SDL and
/// Windows.Gaming.Input have started, then the controllers through
/// DirectInput and XInput (`ControllerInterface::Initialize`,
/// ControllerInterface.cpp lines 48 to 112; Win32/Win32.cpp), so the last one
/// named tells which of them it was in.
pub fn got_to(user: &Path, since: SystemTime) -> String {
    let Some(log) = of_this_start(user, since) else {
        return "Dolphin had written no log".to_string();
    };
    let disc = if log.contains(ending::DOLPHIN_BOOTING) { "had started the disc" } else { "hadn't started the disc" };
    let devices = added_devices(&log);
    if devices.is_empty() {
        return format!("Dolphin {disc} and had added no device, not even the keyboard");
    }
    format!("Dolphin {disc}. The devices it had added, in order: {}", devices.join(", "))
}

/// Has Dolphin write the log, and empties the last game's.
pub fn prepare(user: &Path) -> std::io::Result<()> {
    let mut values: Vec<(&str, &str, &str)> = vec![("Options", "WriteToFile", "True"), ("Options", "Verbosity", VERBOSITY)];
    values.extend(KINDS.iter().map(|kind| ("Logs", *kind, "True")));
    ini::update(&user.join("Config").join("Logger.ini"), &values)?;
    match std::fs::remove_file(path(user)) {
        Err(error) if error.kind() != std::io::ErrorKind::NotFound => Err(error),
        _ => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_log_is_switched_on_and_started_afresh() {
        let user = std::env::temp_dir().join(format!("omoio-dolphin-log-{}", std::process::id()));
        std::fs::create_dir_all(user.join("Logs")).unwrap();
        std::fs::write(path(&user), "the last game\n").unwrap();
        prepare(&user).unwrap();
        assert!(!path(&user).exists());
        let text = std::fs::read_to_string(user.join("Config").join("Logger.ini")).unwrap();
        assert_eq!(ini::get(&text, "Options", "WriteToFile").as_deref(), Some("True"));
        assert_eq!(ini::get(&text, "Logs", "BOOT").as_deref(), Some("True"));
        assert_eq!(ini::get(&text, "Logs", "MASTER").as_deref(), Some("True"), "the warnings Dolphin doesn't show");
        assert_eq!(ini::get(&text, "Logs", "Audio").as_deref(), Some("True"), "sound that couldn't start");
        assert_eq!(ini::get(&text, "Logs", "CI").as_deref(), Some("True"), "the pads Dolphin finds");
        prepare(&user).unwrap();
        let _ = std::fs::remove_dir_all(&user);
    }

    #[test]
    fn a_start_that_failed_is_read_from_this_games_log_only() {
        let user = std::env::temp_dir().join(format!("omoio-dolphin-refusal-{}", std::process::id()));
        std::fs::create_dir_all(user.join("Logs")).unwrap();
        let now = SystemTime::now();
        assert_eq!(refusal(&user, Console::Wii, now), None, "no log yet");
        std::fs::write(path(&user), "00:00:100 a.cpp:1 N[CI]: Added device: XInput/0/Gamepad\n").unwrap();
        assert_eq!(refusal(&user, Console::Wii, now), None, "still starting");
        std::fs::write(path(&user), "00:00:300 Boot.cpp:269 W[MASTER]: Warning: \"D:/a.iso\" is an invalid GCM/ISO file, or is not a GC/Wii ISO.\n").unwrap();
        assert!(refusal(&user, Console::Wii, now).is_some_and(|line| line.contains("disc image")));
        assert_eq!(refusal(&user, Console::Wii, now + Duration::from_secs(60)), None, "an earlier game's");
        let _ = std::fs::remove_dir_all(&user);
    }

    #[test]
    fn a_start_is_held_up_only_after_a_long_wait_and_before_the_disc() {
        let user = std::env::temp_dir().join(format!("omoio-dolphin-held-up-{}", std::process::id()));
        std::fs::create_dir_all(user.join("Logs")).unwrap();
        let now = SystemTime::now();
        let long = HELD_UP_AFTER;
        assert!(held_up(&user, now, long), "no log at all");
        assert_eq!(got_to(&user, now), "Dolphin had written no log");

        std::fs::write(path(&user), "").unwrap();
        assert!(held_up(&user, now, long), "stuck before the first device");
        assert_eq!(got_to(&user, now), "Dolphin hadn't started the disc and had added no device, not even the keyboard");

        let added = |device: &str| format!("00:00:100 a.cpp:273 N[CI]: Added device: {device}\r\n");
        let stuck = added("DInput/0/Keyboard Mouse") + &added("XInput/0/Gamepad");
        std::fs::write(path(&user), &stuck).unwrap();
        assert!(held_up(&user, now, long));
        assert!(!held_up(&user, now, long - Duration::from_secs(1)), "a slow PC gets its time");
        assert_eq!(
            got_to(&user, now),
            "Dolphin hadn't started the disc. The devices it had added, in order: DInput/0/Keyboard Mouse, XInput/0/Gamepad"
        );

        std::fs::write(path(&user), stuck + "00:00:300 Boot.cpp:529 N[BOOT]: Booting from disc: D:/a.iso\r\n").unwrap();
        assert!(!held_up(&user, now, long * 10), "it got to the game");
        assert!(got_to(&user, now).starts_with("Dolphin had started the disc. "));
        let later = now + Duration::from_secs(60);
        assert!(held_up(&user, later, long), "that log is an earlier game's");
        assert_eq!(got_to(&user, later), "Dolphin had written no log");
        let _ = std::fs::remove_dir_all(&user);
    }

    #[test]
    fn the_devices_dolphin_found_are_read_from_its_log() {
        let log = "13:05:002 InputCommon\\ControllerInterface\\ControllerInterface.cpp:273 N[CI]: Added device: DInput/0/Keyboard Mouse\r\n\
                   13:05:004 InputCommon\\ControllerInterface\\ControllerInterface.cpp:273 N[CI]: Added device: XInput/0/Gamepad\r\n\
                   13:05:010 Core\\Boot\\Boot.cpp:500 N[BOOT]: Booting the disc\r\n\
                   13:05:020 InputCommon\\ControllerInterface\\ControllerInterface.cpp:273 N[CI]: Added device: SDL/0/DualSense Wireless Controller\r\n";
        assert_eq!(
            added_devices(log),
            ["DInput/0/Keyboard Mouse", "XInput/0/Gamepad", "SDL/0/DualSense Wireless Controller"]
        );
        assert!(added_devices("").is_empty());
    }
}
