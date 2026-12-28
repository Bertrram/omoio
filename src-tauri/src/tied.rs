//! An emulator that Windows ends when Omoio does, for as long as that is
//! wanted.
//!
//! An emulator runs on when Omoio crashes or is ended in Task Manager, and
//! that is right for a game: it goes on. It isn't while the figures Omoio
//! lends for a duel are on its portal. Omoio started again can't be relied on
//! to take them off: it may be started much later or not at all, and it
//! doesn't know the port the emulator's portal server was given.
//!
//! A job with JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE ends all its processes when
//! the last handle to it closes, and Windows closes a process's handles
//! however that process ends ("JOBOBJECT_BASIC_LIMIT_INFORMATION structure"
//! and "Terminating a Process", Microsoft Learn). A process never leaves its
//! job, but the limit can be taken away again, and then closing it does
//! nothing.

use std::os::windows::io::{AsRawHandle, FromRawHandle, IntoRawHandle, OwnedHandle};
pub use windows::core::{Error, Result};
use windows::core::PCWSTR;
use windows::Win32::Foundation::HANDLE;
use windows::Win32::System::JobObjects::{
    AssignProcessToJobObject, CreateJobObjectW, JobObjectExtendedLimitInformation, SetInformationJobObject, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
    JOB_OBJECT_LIMIT, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
};
use windows::Win32::System::Threading::{OpenProcess, PROCESS_SET_QUOTA, PROCESS_TERMINATE};

/// A process in a job of its own. Dropped, it lets the process be.
pub struct Tied(Option<OwnedHandle>);

impl Tied {
    pub fn to(pid: u32) -> Result<Tied> {
        // Neither handle is inherited, so no other program keeps the job open.
        let job = unsafe { CreateJobObjectW(None, PCWSTR::null()) }?;
        let job = unsafe { OwnedHandle::from_raw_handle(job.0) };
        let process = unsafe { OpenProcess(PROCESS_SET_QUOTA | PROCESS_TERMINATE, false, pid) }?;
        let process = unsafe { OwnedHandle::from_raw_handle(process.0) };
        unsafe { AssignProcessToJobObject(HANDLE(job.as_raw_handle()), HANDLE(process.as_raw_handle())) }?;
        Ok(Tied(Some(job)))
    }

    /// Whether the process ends with Omoio from here on.
    pub fn hold(&self, on: bool) -> Result<()> {
        let Some(job) = &self.0 else { return Ok(()) };
        let mut limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
        limits.BasicLimitInformation.LimitFlags = if on { JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE } else { JOB_OBJECT_LIMIT(0) };
        let size = std::mem::size_of_val(&limits) as u32;
        unsafe { SetInformationJobObject(HANDLE(job.as_raw_handle()), JobObjectExtendedLimitInformation, (&raw const limits).cast(), size) }
    }
}

impl Drop for Tied {
    fn drop(&mut self) {
        // Left open for as long as Omoio runs when the limit won't go, since
        // closing it would end the game.
        if self.hold(false).is_err() {
            if let Some(job) = self.0.take() {
                let _ = job.into_raw_handle();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::windows::process::CommandExt;
    use std::process::{Child, Command, Stdio};
    use std::time::{Duration, Instant};

    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    const GAME: &str = "OMOIO_TEST_TIES";

    /// Windows' own ping stands in for the emulator.
    fn game() -> Child {
        Command::new("ping").args(["-n", "60", "127.0.0.1"]).stdout(Stdio::null()).creation_flags(CREATE_NO_WINDOW).spawn().unwrap()
    }

    /// Not a test by itself: the Omoio that crashes in
    /// `a_game_ends_with_an_omoio_that_crashes_only_while_it_is_held`.
    #[test]
    fn omoio_that_crashes() {
        let Ok(told) = std::env::var(GAME) else { return };
        let (pid, how) = told.split_once(' ').unwrap();
        let tied = Tied::to(pid.parse().unwrap()).unwrap();
        tied.hold(true).unwrap();
        if how == "after" {
            tied.hold(false).unwrap();
        }
        std::process::abort();
    }

    #[test]
    fn a_game_ends_with_an_omoio_that_crashes_only_while_it_is_held() {
        for (how, ends) in [("during", true), ("after", false)] {
            let mut game = game();
            let crashed = Command::new(std::env::current_exe().unwrap())
                .args(["--exact", "tied::tests::omoio_that_crashes"])
                .env(GAME, format!("{} {how}", game.id()))
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .creation_flags(CREATE_NO_WINDOW)
                .status()
                .unwrap();
            assert!(!crashed.success());
            let until = Instant::now() + Duration::from_secs(if ends { 10 } else { 1 });
            while game.try_wait().unwrap().is_none() && Instant::now() < until {
                std::thread::sleep(Duration::from_millis(20));
            }
            let ended = game.try_wait().unwrap().is_some();
            let _ = game.kill();
            let _ = game.wait();
            assert_eq!(ended, ends, "{how} the duel");
        }
    }

    #[test]
    fn a_game_goes_on_once_it_is_let_be_and_can_be_held_again() {
        let mut game = game();
        for _ in 0..2 {
            let tied = Tied::to(game.id()).unwrap();
            tied.hold(true).unwrap();
            drop(tied);
        }
        std::thread::sleep(Duration::from_millis(200));
        let goes_on = game.try_wait().unwrap().is_none();
        let _ = game.kill();
        let _ = game.wait();
        assert!(goes_on);
    }
}
