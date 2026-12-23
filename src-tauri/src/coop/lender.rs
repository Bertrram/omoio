//! Puts the figures Omoio lends for a duel (core/loan.rs) on the running
//! game's portal, and takes them off and away again. Their files are in a
//! folder of their own (duel_loans.rs) and only on the host's PC.
//!
//! This has a thread of its own, since a portal can take seconds and the
//! session goes on meanwhile. It ends with the session, however that ends,
//! and takes what it lent off first.

use super::host::Told;
use crate::core::figure_data::{self, SIZE};
use crate::core::figures;
use crate::core::portal_slots::{Owner, Placed};
use crate::{duel_loans, portal_lock};
use std::path::PathBuf;
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter};

/// Between the host's figure and the friend's, so the game makes the first
/// one player 1. A guess: no duel has been tried in a real game yet
/// (23 December 2026).
const APART: Duration = Duration::from_millis(1_500);

/// How long after a figure came off the game may still write to it.
const LETS_GO: Duration = Duration::from_millis(200);

/// How often an emulator that didn't let a figure go is asked again, and for
/// how long. After that they go once it has closed (session.rs).
const AGAIN: Duration = Duration::from_millis(500);
const GIVES_UP: Duration = Duration::from_secs(20);

const NOT_ON: &str = "Couldn't put the Skylanders on the portal. Try again.";

pub(super) enum Lend {
    /// Empties the portal, puts these on, each side's, and says how it went
    /// (`Told::Lent`).
    On([Vec<[u8; SIZE]>; 2]),
    /// Takes them off. With `over`, the portal is the players' own again.
    Off { over: bool },
}

pub(super) fn start(app: &AppHandle, friend: String, tell: Sender<Told>) -> Sender<Lend> {
    let (ask, asked) = channel();
    let mut lender = Lender { app: app.clone(), friend, on: Vec::new() };
    std::thread::spawn(move || lender.go_on(&asked, &tell));
    ask
}

struct Lender {
    app: AppHandle,
    friend: String,
    /// What is on the portal, or may be, by slot.
    on: Vec<(usize, PathBuf)>,
}

impl Lender {
    fn go_on(&mut self, asked: &Receiver<Lend>, tell: &Sender<Told>) {
        // Until when what didn't come off is tried again, and what for.
        let mut again: Option<(Instant, bool)> = None;
        loop {
            let ask = match again {
                Some(_) => asked.recv_timeout(AGAIN),
                None => asked.recv().map_err(|_| RecvTimeoutError::Disconnected),
            };
            match ask {
                Ok(Lend::On(files)) => {
                    again = None;
                    let put = self.put_on(&files);
                    if put.is_err() {
                        self.off(false);
                    }
                    crate::portal_menu::take_front(&self.app);
                    let _ = self.app.emit("portal-guests", ());
                    let _ = tell.send(Told::Lent(put));
                }
                Ok(Lend::Off { over }) => {
                    again = (!self.off(over)).then(|| (Instant::now() + GIVES_UP, over));
                }
                Err(RecvTimeoutError::Timeout) => {
                    again = again.filter(|&(until, over)| !self.off(over) && Instant::now() < until);
                }
                Err(RecvTimeoutError::Disconnected) => {
                    let until = Instant::now() + GIVES_UP;
                    while !self.off(true) && Instant::now() < until {
                        std::thread::sleep(AGAIN);
                    }
                    return;
                }
            }
        }
    }

    fn put_on(&mut self, files: &[Vec<[u8; SIZE]>; 2]) -> Result<(), String> {
        let (backend, pid) = crate::commands::running_emulator(&self.app)?;
        let began = Instant::now();
        let done = portal_lock::with(pid, |portal| {
            portal.lent = true;
            portal.friend.clone_from(&self.friend);
            let on = portal.read(|| backend.portal_figures(pid))?;
            for slot in (0..on.len()).filter(|&slot| on.get(slot).is_some_and(|name| !name.is_empty())) {
                portal.clear(slot, || backend.portal_clear(pid, slot))?;
            }
            self.on.clear();
            std::thread::sleep(LETS_GO);
            // Over the last match's, which are off now.
            let paths = duel_loans::write(&self.app, files)?;
            let mut slots = 0..on.len();
            for (owner, (paths, figures)) in [Owner::Host, Owner::Friend].into_iter().zip(paths.into_iter().zip(files)) {
                if owner == Owner::Friend {
                    std::thread::sleep(APART);
                }
                for (file, figure) in paths.into_iter().zip(figures) {
                    let slot = slots.next().ok_or(NOT_ON)?;
                    self.on.push((slot, file.clone()));
                    let id = figure_data::id(figure);
                    let placed = Placed { owner, file: file.clone(), id, variant: figure_data::variant(figure), kind: figures::kind(id) };
                    portal.put(slot, placed, || backend.portal_load(pid, slot, &file))?;
                }
            }
            let there = portal.read(|| backend.portal_figures(pid))?;
            let all = self.on.iter().all(|(slot, _)| there.get(*slot).is_some_and(|name| !name.is_empty()));
            if all { Ok(()) } else { Err(NOT_ON.to_string()) }
        });
        let how = done.as_ref().map_or_else(String::clone, |()| format!("{} lent figures on", self.on.len()));
        crate::omoio_log::line(&format!("duel: {how}, after {} ms", began.elapsed().as_millis()));
        done
    }

    /// Takes every lent figure off and deletes their files. `false` while the
    /// emulator still has one. Once it has closed there is nothing to take
    /// off.
    fn off(&mut self, over: bool) -> bool {
        if let Ok((backend, pid)) = crate::commands::running_emulator(&self.app) {
            let had = !self.on.is_empty();
            portal_lock::with(pid, |portal| {
                self.on.retain(|(slot, file)| {
                    let there = portal.slots.at(*slot).is_some_and(|placed| placed.file == *file);
                    there && portal.clear(*slot, || backend.portal_clear(pid, *slot)).is_err()
                });
                if over {
                    portal.lent = false;
                }
            });
            if !self.on.is_empty() {
                return false;
            }
            if had {
                std::thread::sleep(LETS_GO);
                crate::portal_menu::take_front(&self.app);
                let _ = self.app.emit("portal-guests", ());
                crate::omoio_log::line("duel: the lent figures are off");
            }
        }
        self.on.clear();
        duel_loans::tidy(&self.app);
        true
    }
}
