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
        .filter(|(_, process)| process.exe().is_some_and(same))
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

#[cfg(test)]
mod tests {
    use super::*;

    /// Windows' own ping, copied under a name of its own and started through
    /// a link to its folder, as an emulator is where Omoio's folder is one.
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
