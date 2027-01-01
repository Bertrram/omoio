//! The game's emulator, followed from the moment it starts (process_watch.rs).
//!
//! It is Omoio's own child, and how it ended is kept for Omoio until it is
//! asked for and taken note of (waitid(2)). It is asked for here without being
//! taken note of, so its id can't pass to another process meanwhile.

use std::process::Child;
use std::time::SystemTime;

pub struct Launched {
    pub pid: u32,
    pub process: Option<Watched>,
}

impl Launched {
    pub fn from_child(child: &Child) -> Launched {
        Launched { pid: child.id(), process: Watched::from_child(child) }
    }
}

pub struct Watched {
    pub pid: u32,
    /// What Windows' reports of a crash know a process by. Linux has none.
    pub created: u64,
    started: SystemTime,
}

/// How a child stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Now {
    Runs,
    /// With the code it gave, or 128 and the number of the signal that ended
    /// it, as a shell has it.
    Ended(u32),
    Unknown,
}

fn look(pid: u32, how: libc::c_int) -> Now {
    // SAFETY: an all zero `siginfo_t` is a valid one, and waitid fills it in
    // for a child that has ended. One that hasn't leaves its pid at 0.
    unsafe {
        let mut said: libc::siginfo_t = std::mem::zeroed();
        if libc::waitid(libc::P_PID, pid, &mut said, libc::WEXITED | libc::WNOHANG | how) != 0 {
            return Now::Unknown;
        }
        match (said.si_pid(), said.si_code) {
            (0, _) => Now::Runs,
            (_, libc::CLD_EXITED) => Now::Ended(said.si_status() as u32),
            _ => Now::Ended(128 + said.si_status() as u32),
        }
    }
}

impl Watched {
    pub fn from_child(child: &Child) -> Option<Watched> {
        Some(Watched { pid: child.id(), created: 0, started: SystemTime::now() })
    }

    pub fn running(&self) -> bool {
        look(self.pid, libc::WNOWAIT) == Now::Runs
    }

    pub fn exit_code(&self) -> Option<u32> {
        match look(self.pid, libc::WNOWAIT) {
            Now::Ended(code) => Some(code),
            Now::Runs | Now::Unknown => None,
        }
    }

    pub fn started(&self) -> SystemTime {
        self.started
    }
}

impl Drop for Watched {
    /// Takes note of its end, without which it stays in the system's list.
    fn drop(&mut self) {
        look(self.pid, 0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::process::Command;
    use std::time::{Duration, Instant};

    fn ended(script: &str) -> Option<u32> {
        // The child is let go of at once, as an emulator's is.
        let watched = Watched::from_child(&Command::new("sh").args(["-c", script]).spawn().unwrap()).unwrap();
        let until = Instant::now() + Duration::from_secs(10);
        while watched.running() && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(watched.exit_code(), watched.exit_code(), "asked twice");
        watched.exit_code()
    }

    #[test]
    fn says_how_an_emulator_ended() {
        assert_eq!(ended("exit 0"), Some(0));
        assert_eq!(ended("exit 3"), Some(3));
        assert_eq!(ended("kill -SEGV $$"), Some(139));
    }

    #[test]
    fn says_that_one_runs() {
        let mut child = Command::new("sleep").arg("60").spawn().unwrap();
        let watched = Watched::from_child(&child).unwrap();
        assert!(watched.running() && watched.exit_code().is_none());
        child.kill().unwrap();
        child.wait().unwrap();
        assert!(!watched.running() && watched.exit_code().is_none(), "somebody else took note of its end");
    }
}
