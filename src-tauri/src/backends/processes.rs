//! Which running programs are Omoio's own copy of an emulator.

use std::path::Path;
use sysinfo::{Pid, ProcessRefreshKind, ProcessesToUpdate, System, UpdateKind};

/// The processes started from the program at `exe`.
pub fn copies(exe: &Path) -> (System, Vec<Pid>) {
    let mut system = System::new();
    system.refresh_processes_specifics(
        ProcessesToUpdate::All,
        true,
        ProcessRefreshKind::nothing().with_exe(UpdateKind::OnlyIfNotSet),
    );
    // Compared with every link followed: Windows reports a running program
    // by the path it found it at, and a folder on the way may be a link, as
    // Omoio's own data folder is on one PC (seen 20 October 2026: Omoio took
    // a running game's RPCS3 for none, started `rpcs3 --version` beside it to
    // learn its version, and RPCS3 0.0.43-20351 met it with "Another instance
    // of RPCS3 is running", which held the portal menu up).
    let wanted = std::fs::canonicalize(exe).ok();
    let same = |own: &Path| {
        own.as_os_str().eq_ignore_ascii_case(exe.as_os_str())
            || (own.file_name().zip(exe.file_name()).is_some_and(|(own, exe)| own.eq_ignore_ascii_case(exe))
                && wanted.is_some()
                && std::fs::canonicalize(own).ok() == wanted)
    };
    let ours = system
        .processes()
        .iter()
        // Linux lists a program's threads among the processes.
        .filter(|(_, process)| process.thread_kind().is_none() && process.exe().is_some_and(same))
        .map(|(&pid, _)| pid)
        .collect();
    (system, ours)
}

/// Where every running program called `exe` was started from.
pub fn named(exe: &str) -> Vec<std::path::PathBuf> {
    let mut system = System::new();
    let with_exe = ProcessRefreshKind::nothing().with_exe(UpdateKind::OnlyIfNotSet);
    system.refresh_processes_specifics(ProcessesToUpdate::All, true, with_exe);
    let programs = system.processes().values().filter_map(|process| process.exe());
    programs.filter(|own| own.file_name().is_some_and(|name| name.eq_ignore_ascii_case(exe))).map(Path::to_path_buf).collect()
}

/// Whether this is the only Omoio running. A second one, opened by mistake
/// while the first works, must leave the first one's half made folders alone.
pub fn only_omoio() -> bool {
    std::env::current_exe().is_ok_and(|exe| copies(&exe).1 == [Pid::from_u32(std::process::id())])
}

pub fn running(exe: &Path) -> bool {
    !copies(exe).1.is_empty()
}

/// Whether a copy of the program that isn't `known` has run for `seconds`,
/// so one that only starts up or is on its way out isn't one left open.
pub fn left_open(exe: &Path, known: Option<u32>, seconds: u64) -> bool {
    let (system, ours) = copies(exe);
    let others = ours.iter().filter(|pid| Some(pid.as_u32()) != known);
    others.filter_map(|pid| system.process(*pid)).any(|process| process.run_time() >= seconds)
}

/// Ends every copy of the program: `close` asks one to go and says whether it
/// went. Says whether all of them are gone.
pub fn end_all(exe: &Path, close: &dyn Fn(u32) -> bool) -> bool {
    let (system, ours) = copies(exe);
    for pid in &ours {
        if close(pid.as_u32()) {
            continue;
        }
        if let Some(process) = system.process(*pid) {
            process.kill();
        }
    }
    let until = std::time::Instant::now() + std::time::Duration::from_secs(5);
    while !ours.is_empty() && running(exe) {
        if std::time::Instant::now() >= until {
            return false;
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(windows)]
    #[test]
    fn a_copy_left_open_is_told_from_the_known_one_and_ended() {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let dir = std::env::temp_dir().join(format!("omoio-left-open-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let exe = dir.join("omoio-left.exe");
        let windows = std::env::var("SystemRoot").unwrap();
        std::fs::copy(Path::new(&windows).join("System32").join("PING.EXE"), &exe).unwrap();
        assert!(!left_open(&exe, None, 0));
        assert!(end_all(&exe, &|_| panic!("nobody to ask")));
        let mut game = std::process::Command::new(&exe)
            .args(["-n", "60", "127.0.0.1"])
            .stdout(std::process::Stdio::null())
            .creation_flags(CREATE_NO_WINDOW)
            .spawn()
            .unwrap();
        let found = [left_open(&exe, None, 0), left_open(&exe, Some(game.id()), 0), left_open(&exe, None, 3600)];
        let asked = std::cell::Cell::new(0);
        let gone = end_all(&exe, &|pid| {
            asked.set(pid);
            false
        });
        let ended = game.try_wait().unwrap().is_some();
        let _ = game.kill();
        let _ = game.wait();
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(found, [true, false, false]);
        assert_eq!(asked.get(), game.id());
        assert!(gone && ended);
    }

    /// Windows' own ping, copied under a name of its own and started through
    /// a link to its folder, as an emulator is where Omoio's folder is one.
    #[cfg(windows)]
    #[test]
    fn a_program_started_through_a_link_is_known_for_ours() {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let dir = std::env::temp_dir().join(format!("omoio-copies-{}", std::process::id()));
        let (real, link) = (dir.join("real"), dir.join("link"));
        std::fs::create_dir_all(&real).unwrap();
        let windows = std::env::var("SystemRoot").unwrap();
        std::fs::copy(Path::new(&windows).join("System32").join("PING.EXE"), real.join("omoio-ping.exe")).unwrap();
        let made = std::process::Command::new("cmd")
            .args(["/c", "mklink", "/J"])
            .arg(&link)
            .arg(&real)
            .creation_flags(CREATE_NO_WINDOW)
            .output()
            .unwrap();
        assert!(made.status.success());
        let exe = link.join("omoio-ping.exe");
        assert!(!running(&exe));
        let mut child = std::process::Command::new(&exe)
            .args(["-n", "30", "127.0.0.1"])
            .stdout(std::process::Stdio::null())
            .creation_flags(CREATE_NO_WINDOW)
            .spawn()
            .unwrap();
        let found = running(&exe) && running(&real.join("omoio-ping.exe"));
        child.kill().unwrap();
        child.wait().unwrap();
        let _ = std::fs::remove_dir(&link);
        let _ = std::fs::remove_dir_all(&dir);
        assert!(found);
    }
}
