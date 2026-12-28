//! The game's emulator, watched by Omoio from the moment it starts.
//!
//! A pidfd says whether that very process still runs, whatever becomes of its
//! id, and a thread of its own takes down how it ended: the code it exited
//! with, or the signal that ended it. Callers drop the `Child` as they please,
//! so the thread also collects it a little later where nobody else has, and no
//! zombie is left. What the ending means is for core::ending.

use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
use std::process::Child;
use std::sync::{Arc, OnceLock};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// A game's emulator as its backend started it: the id the rest of Omoio
/// knows it by, and the process itself.
pub struct Launched {
    pub pid: u32,
    /// `None` only when the kernel wouldn't give a handle to Omoio's own
    /// child, which leaves the id alone to go by.
    pub process: Option<Watched>,
}

impl Launched {
    /// For a backend's `launch`, before the spawned `child` is dropped or
    /// handed on (see `Watched::from_child`).
    pub fn from_child(child: &Child) -> Launched {
        Launched {
            pid: child.id(),
            process: Watched::from_child(child),
        }
    }
}

/// How a process ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Exit {
    Code(u32),
    Signal { signal: i32, core_dumped: bool },
}

/// One process, held by its pidfd.
pub struct Watched {
    pub pid: u32,
    handle: Arc<OwnedFd>,
    ended: Arc<OnceLock<Option<Exit>>>,
    /// When the process was made, as on Windows: 100-nanosecond steps since
    /// 1 January 1601, UTC.
    pub created: u64,
}

/// 1601 to 1970 in 100-nanosecond steps.
const UNIX_EPOCH_AS_FILETIME: u64 = 116_444_736_000_000_000;

/// How long whoever still holds the `Child` has to collect it before the
/// watching thread does.
const LEFT_FOR_THE_CHILD: Duration = Duration::from_secs(2);

/// A handle to a process, which stays that process's after its id is free.
pub fn pidfd(pid: u32) -> Option<OwnedFd> {
    if pid == 0 {
        return None;
    }
    // SAFETY: the call takes two numbers and returns a descriptor or -1.
    let fd = unsafe { libc::syscall(libc::SYS_pidfd_open, pid as libc::pid_t, 0) };
    // SAFETY: a descriptor nobody else has.
    (fd >= 0).then(|| unsafe { OwnedFd::from_raw_fd(fd as i32) })
}

/// Whether the process behind a pidfd ends within `millis`, -1 for however
/// long it takes. A wait that fails counts as an end.
pub fn ends_within(handle: &OwnedFd, millis: i32) -> bool {
    let mut waited = libc::pollfd { fd: handle.as_raw_fd(), events: libc::POLLIN, revents: 0 };
    loop {
        // SAFETY: one struct, and the count says so.
        match unsafe { libc::poll(&mut waited, 1, millis) } {
            0 => return false,
            -1 if std::io::Error::last_os_error().kind() == std::io::ErrorKind::Interrupted => {}
            _ => return true,
        }
    }
}

fn wait_on(handle: &OwnedFd, options: i32) -> Option<Exit> {
    loop {
        // SAFETY: an all-zero siginfo_t is a valid one to be filled in.
        let mut told: libc::siginfo_t = unsafe { std::mem::zeroed() };
        // SAFETY: the descriptor is open and the struct is the right one.
        let waited = unsafe { libc::waitid(libc::P_PIDFD, handle.as_raw_fd() as libc::id_t, &mut told, options) };
        if waited != 0 {
            if std::io::Error::last_os_error().kind() == std::io::ErrorKind::Interrupted {
                continue;
            }
            return None;
        }
        // SAFETY: waitid filled in the fields of a child's end, or left them zero.
        if unsafe { told.si_pid() } == 0 {
            return None;
        }
        let status = unsafe { told.si_status() };
        return Some(match told.si_code {
            libc::CLD_EXITED => Exit::Code(status as u32),
            code => Exit::Signal { signal: status, core_dumped: code == libc::CLD_DUMPED },
        });
    }
}

/// When the process was made, from the time the PC started and the process's
/// start in clock ticks since then (proc(5), field 22 of its stat line).
/// Read as raw bytes because the process name in parentheses may contain
/// non-UTF-8 bytes.
fn created(pid: u32) -> Option<u64> {
    let stat = std::fs::read(format!("/proc/{pid}/stat")).ok()?;
    let end = stat.windows(2).rposition(|pair| pair == b") ")?;
    let rest = std::str::from_utf8(&stat[end + 2..]).ok()?;
    let ticks: u64 = rest.split(' ').nth(19)?.parse().ok()?;
    let booted: u64 = std::fs::read_to_string("/proc/stat")
        .ok()?
        .lines()
        .find_map(|line| line.strip_prefix("btime "))?
        .trim()
        .parse()
        .ok()?;
    // SAFETY: only reads a setting of the system.
    let per_second = u64::try_from(unsafe { libc::sysconf(libc::_SC_CLK_TCK) }).ok().filter(|&n| n > 0)?;
    Some(UNIX_EPOCH_AS_FILETIME + booted * 10_000_000 + ticks * 10_000_000 / per_second)
}

impl Watched {
    /// Holds the process `child` is. Done while nothing has collected the
    /// child, so its id is still its own, even one that failed the moment it
    /// started.
    pub fn from_child(child: &Child) -> Option<Watched> {
        let pid = child.id();
        let Some(handle) = pidfd(pid) else {
            // Even when pidfd is unavailable, reap the child once callers drop it.
            std::thread::spawn(move || {
                std::thread::sleep(LEFT_FOR_THE_CHILD);
                // SAFETY: reaps only our own child pid if still a zombie.
                unsafe {
                    let mut status: libc::c_int = 0;
                    loop {
                        let r = libc::waitpid(pid as libc::pid_t, &mut status, 0);
                        if r == -1 && std::io::Error::last_os_error().kind() == std::io::ErrorKind::Interrupted {
                            continue;
                        }
                        break;
                    }
                }
            });
            return None;
        };
        let handle = Arc::new(handle);
        let now = SystemTime::now().duration_since(UNIX_EPOCH).ok()?.as_nanos() as u64 / 100;
        let now_filetime = now + UNIX_EPOCH_AS_FILETIME;
        // The kernel gives the boot time in whole seconds, so it may read up
        // to a second early; it is never later than now. If reading /proc
        // fails, fall back to `now` so reaping still happens.
        let made = created(pid).map_or(now_filetime, |made| made.min(now_filetime));
        let ended = Arc::new(OnceLock::new());
        let (held, told) = (handle.clone(), ended.clone());
        std::thread::spawn(move || {
            ends_within(&held, -1);
            // Looked at and left where it is, for whoever holds the `Child`.
            told.get_or_init(|| wait_on(&held, libc::WEXITED | libc::WNOWAIT));
            std::thread::sleep(LEFT_FOR_THE_CHILD);
            wait_on(&held, libc::WEXITED | libc::WNOHANG);
        });
        Some(Watched { pid, handle, ended, created: made })
    }

    /// Whether the process still runs.
    pub fn running(&self) -> bool {
        !ends_within(&self.handle, 0)
    }

    /// How the process ended, once it has. `None` while it runs, and when
    /// somebody else collected it before its end could be read.
    pub fn ended(&self) -> Option<Exit> {
        if self.running() {
            return None;
        }
        *self.ended.get_or_init(|| wait_on(&self.handle, libc::WEXITED | libc::WNOWAIT))
    }

    /// The code the process ended with. One a signal ended reads as a shell
    /// has it, 128 and the signal's number; `ended` tells the two apart.
    pub fn exit_code(&self) -> Option<u32> {
        Some(match self.ended()? {
            Exit::Code(code) => code,
            Exit::Signal { signal, .. } => 128 + signal as u32,
        })
    }

    /// `created` as a time.
    pub fn started(&self) -> SystemTime {
        let since_epoch = self.created.saturating_sub(UNIX_EPOCH_AS_FILETIME);
        UNIX_EPOCH + Duration::from_nanos(since_epoch.saturating_mul(100))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::process::{Command, Stdio};
    use std::time::Instant;

    /// Runs a shell line and reads how it ended through the handle alone, the
    /// child dropped at once, as RPCS3's and Dolphin's are.
    fn ended_with(line: &str) -> Option<Exit> {
        let child = Command::new("/bin/sh").args(["-c", line]).stdout(Stdio::null()).spawn().unwrap();
        let watched = Watched::from_child(&child).expect("a handle to Omoio's own child");
        drop(child);
        let give_up = Instant::now() + Duration::from_secs(10);
        while watched.running() && Instant::now() < give_up {
            std::thread::sleep(Duration::from_millis(20));
        }
        watched.ended()
    }

    #[test]
    fn reads_the_code_a_process_exited_with() {
        assert_eq!(ended_with("exit 7"), Some(Exit::Code(7)));
    }

    #[test]
    fn reads_the_signal_that_ended_a_process() {
        assert_eq!(ended_with("kill -KILL $$"), Some(Exit::Signal { signal: libc::SIGKILL, core_dumped: false }));
    }

    #[test]
    fn gives_no_code_while_the_process_runs_and_leaves_the_child_to_its_holder() {
        let mut child = Command::new("sleep").arg("30").spawn().unwrap();
        let launched = Launched::from_child(&child);
        assert_eq!(launched.pid, child.id());
        let watched = launched.process.expect("a handle to Omoio's own child");
        assert!(watched.running());
        assert_eq!(watched.exit_code(), None);
        let age = SystemTime::now().duration_since(watched.started()).unwrap_or_default();
        assert!(age < Duration::from_secs(60), "{age:?}");
        child.kill().unwrap();
        child.wait().unwrap();
        assert!(!watched.running());
    }

    #[test]
    fn a_dropped_child_is_collected() {
        let child = Command::new("true").spawn().unwrap();
        let pid = child.id();
        let watched = Watched::from_child(&child).unwrap();
        drop(child);
        std::thread::sleep(LEFT_FOR_THE_CHILD + Duration::from_millis(500));
        assert_eq!(watched.exit_code(), Some(0));
        assert!(!std::path::Path::new(&format!("/proc/{pid}")).exists(), "no zombie is left");
    }
}
