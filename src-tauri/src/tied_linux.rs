//! An emulator that ends when Omoio does, for as long as that is wanted.
//!
//! An emulator runs on when Omoio crashes or is killed, and that is right for
//! a game: it goes on. It isn't while the figures Omoio lends for a duel are
//! on its portal. Omoio started again can't be relied on to take them off.
//!
//! The kernel closes a process's pipes however that process ends, SIGKILL
//! included. So a small shell watches each tied emulator: it reads from a
//! pipe only Omoio can write to, and once that pipe closes while the last
//! word it got was "hold", it kills the emulator. The shell is in a process
//! group of its own, so a Ctrl+C meant for Omoio doesn't end it first, and it
//! checks the emulator's start time before killing, since a process id is
//! used again once its process has gone.

use std::io::Write;
use std::os::unix::process::CommandExt;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::Mutex;

pub type Error = std::io::Error;
pub type Result<T> = std::io::Result<T>;

/// `$1` is the process id. The start time is the 22nd field of its stat
/// line, the 20th after the name in brackets, which may itself hold spaces.
const WATCHER: &str = r#"
born() {
    line=
    read -r line 2>/dev/null < "/proc/$1/stat"
    set -- ${line##*) }
    echo "${20}"
}
pid=$1
at=$(born "$pid")
held=0
echo ready
while read -r word; do
    case $word in
        hold) held=1 ;;
        free) held=0 ;;
        leave) exit 0 ;;
    esac
done
if [ "$held" = 1 ] && [ -n "$at" ] && [ "$(born "$pid")" = "$at" ]; then
    kill -KILL "$pid"
fi
"#;

/// A process with a watcher of its own. Dropped, it lets the process be.
pub struct Tied {
    watcher: Child,
    pipe: Mutex<ChildStdin>,
}

impl Tied {
    pub fn to(pid: u32) -> Result<Tied> {
        // SAFETY: signal 0 only asks whether there is such a process.
        if pid == 0 || unsafe { libc::kill(pid as libc::pid_t, 0) } != 0 {
            return Err(Error::from(std::io::ErrorKind::NotFound));
        }
        let mut watcher = crate::spawn::command("/bin/sh")
            .args(["-c", WATCHER, "omoio-tie", &pid.to_string()])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .process_group(0)
            .spawn()?;
        // Waited for, so the start time it holds is this process's.
        let mut ready = [0u8; 6];
        let cleanup = |watcher: &mut Child| {
            let _ = watcher.kill();
            let _ = watcher.wait();
        };
        if let Some(mut out) = watcher.stdout.take() {
            if let Err(err) = std::io::Read::read_exact(&mut out, &mut ready) {
                cleanup(&mut watcher);
                return Err(err);
            }
        }
        let Some(pipe) = watcher.stdin.take() else {
            cleanup(&mut watcher);
            return Err(Error::other("no pipe to the watcher"));
        };
        Ok(Tied { watcher, pipe: Mutex::new(pipe) })
    }

    /// Whether the process ends with Omoio from here on.
    pub fn hold(&self, on: bool) -> Result<()> {
        self.say(if on { "hold" } else { "free" })
    }

    fn say(&self, word: &str) -> Result<()> {
        let mut pipe = self.pipe.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        writeln!(pipe, "{word}")?;
        pipe.flush()
    }
}

impl Drop for Tied {
    fn drop(&mut self) {
        // A watcher that can't be told any more has ended already.
        if self.say("leave").is_err() {
            let _ = self.watcher.kill();
        }
        let _ = self.watcher.wait();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};

    const GAME: &str = "OMOIO_TEST_TIES";

    /// `sleep` stands in for the emulator.
    fn game() -> Child {
        Command::new("sleep").arg("60").spawn().unwrap()
    }

    /// Not a test by itself: the Omoio that is killed in
    /// `a_game_ends_with_an_omoio_that_is_killed_only_while_it_is_held`.
    #[test]
    fn omoio_that_crashes() {
        let Ok(told) = std::env::var(GAME) else { return };
        let (pid, how) = told.split_once(' ').unwrap();
        let tied = Tied::to(pid.parse().unwrap()).unwrap();
        tied.hold(true).unwrap();
        if how == "after" {
            tied.hold(false).unwrap();
        }
        // SAFETY: this test's own process, ended as `kill -9` ends Omoio.
        unsafe { libc::kill(std::process::id() as libc::pid_t, libc::SIGKILL) };
    }

    #[test]
    fn a_game_ends_with_an_omoio_that_is_killed_only_while_it_is_held() {
        for (how, ends) in [("during", true), ("after", false)] {
            let mut game = game();
            let crashed = Command::new(std::env::current_exe().unwrap())
                .args(["--exact", "tied::tests::omoio_that_crashes"])
                .env(GAME, format!("{} {how}", game.id()))
                .stdout(Stdio::null())
                .stderr(Stdio::null())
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
        assert!(Tied::to(0).is_err());
    }
}
