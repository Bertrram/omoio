//! Puts the figures Omoio lends for a duel (core/loan.rs) on the running
//! game's portal, and takes them off and away again. Their files are in a
//! folder of their own (duel_loans.rs) and only on the host's PC.
//!
//! This has a thread of its own, since a portal can take seconds and the
//! session goes on meanwhile. It ends with the session, however that ends,
//! and takes what it lent off first. Should Omoio itself end in the middle of
//! a fight, the emulator ends with it (tied.rs), since nothing is left then
//! that could take the figures off.

use super::host::Told;
use crate::core::figure_data::{self, SIZE};
use crate::core::figures;
use crate::core::portal_slots::{Owner, Placed};
use crate::tied::Tied;
use crate::{duel_loans, portal_lock};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter};

/// Between the host's figure and the friend's, so the game makes the first
/// one player 1. Long enough in SWAP Force and Imaginators on Cemu, Giants on
/// RPCS3 and Spyro's Adventure on Dolphin (24 to 26 December 2026). Too short
/// in the story of SuperChargers, which shows the vehicle and player 1's
/// Skylander before it hears of another. 9 s did there at times, 25 s always.
const APART: Duration = Duration::from_millis(1_500);

/// How long after a figure came off the game may still write to it.
const LETS_GO: Duration = Duration::from_millis(200);

/// How often an emulator that didn't let a figure go is asked again: this
/// often at first, and then more seldom for as long as the game runs. The
/// portal is the duel's until they are off.
const AGAIN: Duration = Duration::from_millis(500);
const SELDOM: Duration = Duration::from_secs(5);
const AT_FIRST: Duration = Duration::from_secs(20);

const NOT_ON: &str = "Couldn't put the Skylanders on the portal. Try again.";
const STILL_ON: &str = "The Skylanders from the last match are still on the portal. Try again in a moment.";

pub(super) enum Lend {
    /// Empties the portal, puts these on, each side's, and says how it went
    /// (`Told::Lent`).
    On([Vec<[u8; SIZE]>; 2]),
    /// Takes them off. With `over`, the portal is the players' own again.
    Off { over: bool },
}

/// The running game's portal and the folder the lent figures' files are in.
trait Portal: Send {
    /// The emulator's process.
    fn running(&self) -> Result<u32, String>;
    /// These three give what is on after it, by slot.
    fn figures(&self) -> Result<Vec<String>, String>;
    fn load(&self, slot: usize, file: &Path) -> Result<Vec<String>, String>;
    fn clear(&self, slot: usize) -> Result<Vec<String>, String>;
    /// Writes each side's files, over the ones before.
    fn write(&self, files: &[Vec<[u8; SIZE]>; 2]) -> Result<[Vec<PathBuf>; 2], String>;
    fn delete(&self);
    /// Has Windows close the emulator `pid` should Omoio go without having
    /// taken the lent figures off, or not any more (tied.rs).
    fn tie(&mut self, pid: Option<u32>) -> Result<(), String>;
    /// Another figure is on, or none.
    fn changed(&self);
}

pub(super) fn start(app: &AppHandle, friend: String, tell: Sender<Told>) -> Sender<Lend> {
    let (ask, asked) = channel();
    let mut lender = Lender::new(Real { app: app.clone(), tied: None }, friend);
    std::thread::spawn(move || lender.go_on(&asked, &tell));
    ask
}

struct Lender<P> {
    /// This one's own number, for `portal_lock::Portal::lent`.
    me: u64,
    portal: P,
    friend: String,
    /// The emulator the figures are on.
    pid: Option<u32>,
    /// What is on the portal, or may be, by slot.
    on: Vec<(usize, PathBuf)>,
}

impl<P: Portal> Lender<P> {
    fn new(portal: P, friend: String) -> Lender<P> {
        static COUNT: AtomicU64 = AtomicU64::new(1);
        Lender { me: COUNT.fetch_add(1, Ordering::Relaxed), portal, friend, pid: None, on: Vec::new() }
    }

    fn go_on(&mut self, asked: &Receiver<Lend>, tell: &Sender<Told>) {
        // Since when what didn't come off is asked for, and what for.
        let mut again: Option<(Instant, bool)> = None;
        let wait = |since: Instant| if since.elapsed() < AT_FIRST { AGAIN } else { SELDOM };
        loop {
            let ask = match again {
                Some((since, _)) => asked.recv_timeout(wait(since)),
                None => asked.recv().map_err(|_| RecvTimeoutError::Disconnected),
            };
            match ask {
                Ok(Lend::On(files)) => {
                    let put = self.put_on(&files);
                    again = (put.is_err() && !self.off(false)).then(|| (Instant::now(), false));
                    self.portal.changed();
                    let _ = tell.send(Told::Lent(put));
                }
                Ok(Lend::Off { over }) => {
                    again = (!self.off(over)).then(|| (Instant::now(), over));
                }
                Err(RecvTimeoutError::Timeout) => {
                    again = again.filter(|&(_, over)| !self.off(over));
                }
                Err(RecvTimeoutError::Disconnected) => {
                    let since = Instant::now();
                    while !self.off(true) {
                        std::thread::sleep(wait(since));
                    }
                    return;
                }
            }
        }
    }

    /// Between two steps the portal is let go of, since a friend's own figure
    /// that made way has to get home meanwhile. Nobody else puts anything on
    /// it, as it is lent.
    fn put_on(&mut self, files: &[Vec<[u8; SIZE]>; 2]) -> Result<(), String> {
        if !self.on.is_empty() && !self.off(false) {
            return Err(STILL_ON.to_string());
        }
        let pid = self.portal.running()?;
        let began = Instant::now();
        let done = self.put_all(pid, files);
        let how = done.as_ref().map_or_else(String::clone, |()| format!("{} lent figures on", self.on.len()));
        crate::omoio_log::line(&format!("duel: {how}, after {} ms", began.elapsed().as_millis()));
        done
    }

    fn put_all(&mut self, pid: u32, files: &[Vec<[u8; SIZE]>; 2]) -> Result<(), String> {
        self.portal.tie(Some(pid))?;
        self.pid = Some(pid);
        let ours = &self.portal;
        let slots = portal_lock::with(pid, |portal| {
            if portal.lent.is_some_and(|lender| lender != self.me) {
                return Err(STILL_ON.to_string());
            }
            portal.lent = Some(self.me);
            portal.friend.clone_from(&self.friend);
            let slots = portal.read(|| ours.figures())?.len();
            for slot in 0..slots {
                if portal.may_hold(slot) {
                    portal.clear(slot, || ours.clear(slot))?;
                }
            }
            Ok(slots)
        })?;
        std::thread::sleep(LETS_GO);
        // Over the last match's, which are off now.
        let paths = ours.write(files)?;
        let mut slots = 0..slots;
        for (owner, (paths, figures)) in [Owner::Host, Owner::Friend].into_iter().zip(paths.into_iter().zip(files)) {
            if owner == Owner::Friend {
                std::thread::sleep(APART);
            }
            for (file, figure) in paths.into_iter().zip(figures) {
                let slot = slots.next().ok_or(NOT_ON)?;
                self.on.push((slot, file.clone()));
                let id = figure_data::id(figure);
                let placed = Placed { owner, file: file.clone(), id, variant: figure_data::variant(figure), kind: figures::kind(id) };
                portal_lock::with(pid, |portal| portal.put(slot, placed, || ours.load(slot, &file)))?;
            }
        }
        let there = portal_lock::with(pid, |portal| portal.read(|| ours.figures()))?;
        let all = self.on.iter().all(|(slot, _)| there.get(*slot).is_some_and(|name| !name.is_empty()));
        if all { Ok(()) } else { Err(NOT_ON.to_string()) }
    }

    /// Takes every lent figure off and deletes their files. `false` while the
    /// emulator still has one, or hasn't said. Once it has closed there is
    /// nothing to take off.
    fn off(&mut self, over: bool) -> bool {
        if let Ok(pid) = self.portal.running() {
            let had = !self.on.is_empty();
            let ours = &self.portal;
            let same = self.pid == Some(pid);
            portal_lock::with(pid, |portal| {
                self.on.retain(|(slot, file)| {
                    let there = same && portal.slots.at(*slot).is_some_and(|placed| placed.file == *file);
                    there && portal.clear(*slot, || ours.clear(*slot)).is_err()
                });
                if over && self.on.is_empty() && portal.lent == Some(self.me) {
                    portal.lent = None;
                }
            });
            if !self.on.is_empty() {
                return false;
            }
            if had {
                std::thread::sleep(LETS_GO);
                self.portal.changed();
                crate::omoio_log::line("duel: the lent figures are off");
            }
        }
        self.on.clear();
        let _ = self.portal.tie(None);
        self.portal.delete();
        true
    }
}

struct Real {
    app: AppHandle,
    /// The emulator that goes with Omoio while lent figures are on it.
    tied: Option<(u32, Tied)>,
}

impl Portal for Real {
    fn running(&self) -> Result<u32, String> {
        crate::commands::running_emulator(&self.app).map(|(_, pid)| pid)
    }

    fn figures(&self) -> Result<Vec<String>, String> {
        let (backend, pid) = crate::commands::running_emulator(&self.app)?;
        backend.portal_figures(pid)
    }

    fn load(&self, slot: usize, file: &Path) -> Result<Vec<String>, String> {
        let (backend, pid) = crate::commands::running_emulator(&self.app)?;
        backend.portal_load(pid, slot, file)
    }

    fn clear(&self, slot: usize) -> Result<Vec<String>, String> {
        let (backend, pid) = crate::commands::running_emulator(&self.app)?;
        backend.portal_clear(pid, slot)
    }

    fn write(&self, files: &[Vec<[u8; SIZE]>; 2]) -> Result<[Vec<PathBuf>; 2], String> {
        duel_loans::write(&self.app, files)
    }

    fn delete(&self) {
        duel_loans::tidy(&self.app);
    }

    fn tie(&mut self, pid: Option<u32>) -> Result<(), String> {
        self.tied = self.tied.take().filter(|(tied, _)| pid.is_none_or(|pid| pid == *tied));
        let (Some(pid), None) = (pid, &self.tied) else {
            // Kept for the next match, since a process can't leave a job.
            return self.tied.as_ref().map_or(Ok(()), |(_, tied)| tied.hold(pid.is_some())).map_err(not_tied);
        };
        let tied = Tied::to(pid).map_err(not_tied)?;
        tied.hold(true).map_err(not_tied)?;
        self.tied = Some((pid, tied));
        Ok(())
    }

    fn changed(&self) {
        crate::portal_menu::take_front(&self.app);
        let _ = self.app.emit("portal-guests", ());
    }
}

/// Without it the lent figures could outlive the duel, so none go on.
fn not_tied(why: impl std::fmt::Display) -> String {
    crate::omoio_log::line(&format!("duel: the emulator couldn't be tied to Omoio: {why}"));
    NOT_ON.to_string()
}

#[cfg(test)]
mod tests;
