//! One change to the running game's portal at a time, whoever asks for it:
//! the menu over the game, a run's timer or a friend's figure on its way in.
//! Which slot is free and whose figure is where is asked and answered with
//! nobody in between, so two figures never go in one slot.

use crate::commands::{came_off, let_the_portal_settle};
use crate::core::coop::words::Why;
use crate::core::figures::{self, Kind};
use crate::core::portal_slots::{Owner, Placed, Slots};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};

/// The running game's portal, as far as Omoio knows.
#[derive(Default)]
pub struct Portal {
    /// The emulator's process, since the next game begins with nothing on.
    pid: u32,
    pub slots: Slots,
    /// What the emulator last said is in each slot.
    pub on: Vec<String>,
    /// What the friend is called whose figures are among them.
    pub friend: String,
    /// The portal is a duel's, for the figures Omoio lends for it (coop/lender.rs),
    /// and nobody else puts any on or takes any off.
    pub lent: bool,
}

static PORTAL: Mutex<Option<Portal>> = Mutex::new(None);

fn lock() -> MutexGuard<'static, Option<Portal>> {
    PORTAL.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Does `what` with the portal of the emulator `pid`, and nobody else does
/// anything with it meanwhile.
pub fn with<T>(pid: u32, what: impl FnOnce(&mut Portal) -> T) -> T {
    let mut kept = lock();
    let portal = kept.get_or_insert_with(Portal::default);
    if portal.pid != pid {
        *portal = Portal { pid, ..Portal::default() };
    }
    what(portal)
}

const LENT: &str = "A duel is on. End it to use your own Skylanders.";

impl Portal {
    fn keep(&mut self, names: &Result<Vec<String>, String>) {
        if let Ok(names) = names {
            self.on.clone_from(names);
        }
    }

    /// Reads the portal with `read`, which asks the emulator.
    pub fn read(&mut self, read: impl FnOnce() -> Result<Vec<String>, String>) -> Result<Vec<String>, String> {
        let names = read();
        self.keep(&names);
        names
    }

    /// Puts a figure in `slot` with `put`, which has the emulator do it.
    pub fn put(&mut self, slot: usize, placed: Placed, put: impl FnOnce() -> Result<Vec<String>, String>) -> Result<Vec<String>, String> {
        let_the_portal_settle();
        let names = put();
        self.keep(&names);
        if names.is_ok() {
            self.slots.put(slot, placed);
        }
        names
    }

    /// Empties `slot` with `clear`.
    pub fn clear(&mut self, slot: usize, clear: impl FnOnce() -> Result<Vec<String>, String>) -> Result<Vec<String>, String> {
        let names = clear();
        came_off();
        self.keep(&names);
        if names.is_ok() {
            self.slots.off(slot);
        }
        names
    }

    fn is_friends(&self, slot: usize) -> bool {
        self.slots.at(slot).is_some_and(|placed| placed.owner == Owner::Friend)
    }

    /// Why the host can't put a figure of `kind` in `slot`, if they can't.
    fn turns_away(&self, slot: usize, kind: Kind) -> Option<String> {
        if self.lent {
            return Some(LENT.to_string());
        }
        let friend = &self.friend;
        if self.is_friends(slot) && self.on.get(slot).is_none_or(|name| !name.is_empty()) {
            return Some(format!("{friend} put a figure there a moment ago. Try again."));
        }
        match self.slots.may(Owner::Host, kind, &self.on) {
            Err(Why::HostsTrap) => Some(format!("{friend}'s trap is on, and a game takes one at a time. Take it off first.")),
            Err(_) => Some(format!("{friend}'s vehicle is on, and a game takes one at a time. Take it off first.")),
            Ok(()) => None,
        }
    }
}

/// Puts a figure of the host's in `slot`. `character` is its id and variant, when
/// Omoio knows.
pub fn host_puts(
    pid: u32,
    slot: usize,
    file: &Path,
    character: Option<[u16; 2]>,
    put: impl FnOnce() -> Result<Vec<String>, String>,
) -> Result<Vec<String>, String> {
    let [id, variant] = character.unwrap_or_default();
    let kind = character.map_or(Kind::Character, |[id, _]| figures::kind(id));
    with(pid, |portal| {
        if let Some(why) = portal.turns_away(slot, kind) {
            return Err(why);
        }
        portal.put(slot, Placed { owner: Owner::Host, file: PathBuf::from(file), id, variant, kind }, put)
    })
}

/// Puts a friend's figure on wherever there is room, and says where. The
/// three have the emulator read its portal, empty a slot and fill one.
pub fn friend_puts(
    pid: u32,
    friend: &str,
    placed: Placed,
    read: impl FnOnce() -> Result<Vec<String>, String>,
    clear: impl Fn(usize) -> Result<Vec<String>, String>,
    load: impl FnOnce(usize) -> Result<Vec<String>, String>,
) -> Result<usize, Why> {
    with(pid, |portal| {
        if portal.lent {
            return Err(Why::DuelOn);
        }
        portal.friend = friend.to_string();
        let on = portal.read(read).map_err(|_| Why::Failed)?;
        let choice = portal.slots.choose(Owner::Friend, placed.kind, &on)?;
        for slot in choice.off_first {
            portal.clear(slot, || clear(slot)).map_err(|_| Why::Failed)?;
        }
        let names = portal.put(choice.slot, placed, || load(choice.slot)).map_err(|_| Why::Failed)?;
        if names.get(choice.slot).is_none_or(|name| name.is_empty()) {
            portal.slots.off(choice.slot);
            return Err(Why::Failed);
        }
        Ok(choice.slot)
    })
}

pub fn clears(pid: u32, slot: usize, clear: impl FnOnce() -> Result<Vec<String>, String>) -> Result<Vec<String>, String> {
    with(pid, |portal| if portal.lent { Err(LENT.to_string()) } else { portal.clear(slot, clear) })
}

/// What is on the portal as the host's menu says it: a friend's figure under
/// the friend's name, which no figure of the host's own goes by.
pub fn as_shown(names: Vec<String>) -> Vec<String> {
    named(names, |friend, name| format!("{friend}'s {name}"))
}

/// The same for the log, which says nothing of a friend's figures but that
/// they are there.
pub fn as_logged(names: &[String]) -> Vec<String> {
    named(names.to_vec(), |_, _| "a friend's figure".to_string())
}

fn named(mut names: Vec<String>, call: impl Fn(&str, &str) -> String) -> Vec<String> {
    if let Some(portal) = lock().as_ref() {
        for (_, name) in names.iter_mut().enumerate().filter(|(slot, name)| !name.is_empty() && portal.is_friends(*slot)) {
            *name = call(&portal.friend, name);
        }
    }
    names
}

/// A friend's figure on the portal, for its picture.
#[derive(serde::Serialize)]
pub struct Guest {
    slot: usize,
    id: u16,
    variant: u16,
}

/// The friend's figures on the running game's portal. They are in what the
/// other commands give too, under the friend's name.
#[tauri::command]
pub async fn portal_guests() -> Vec<Guest> {
    let guests = |portal: &Portal| portal.slots.of(Owner::Friend).into_iter().map(|(slot, placed)| Guest { slot, id: placed.id, variant: placed.variant }).collect();
    tauri::async_runtime::spawn_blocking(move || lock().as_ref().map(guests).unwrap_or_default()).await.unwrap_or_default()
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::sync::{Arc, Barrier};

    /// There is one portal in a process, so its tests take turns.
    pub fn alone() -> MutexGuard<'static, ()> {
        static ONE: Mutex<()> = Mutex::new(());
        ONE.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The host's menu picks a slot it believes is free while a friend's
    /// figure is on its way in, a thousand times at the same moment.
    #[test]
    fn two_who_put_a_figure_on_at_once_never_share_a_slot() {
        let _alone = alone();
        // Omoio's own process number is no emulator's.
        let pid = std::process::id();
        let emulator = Arc::new(Mutex::new(vec![String::new(); 8]));
        let fill = |emulator: &Mutex<Vec<String>>, slot: usize, name: &str| -> Result<Vec<String>, String> {
            let mut on = emulator.lock().unwrap();
            assert_eq!(on[slot], "", "slot {slot} is taken");
            on[slot] = name.to_string();
            Ok(on.clone())
        };
        let empty = |emulator: &Mutex<Vec<String>>, slot: usize| -> Result<Vec<String>, String> {
            let mut on = emulator.lock().unwrap();
            on[slot].clear();
            Ok(on.clone())
        };
        host_puts(pid, 0, Path::new("first"), Some([16, 0]), || fill(&emulator, 0, "Spyro")).unwrap();
        // Without the pause the game gets after a figure came off.
        let off = |slot: usize| {
            let on = empty(&emulator, slot).unwrap();
            with(pid, |portal| {
                portal.slots.off(slot);
                portal.on = on;
            });
        };
        let (mut both, mut turned_away) = (0, 0);
        for _ in 0..1_000 {
            let start = Arc::new(Barrier::new(2));
            let (theirs, their_start) = (emulator.clone(), start.clone());
            let friend = std::thread::spawn(move || {
                let placed = Placed { owner: Owner::Friend, file: "theirs".into(), id: 4, variant: 0, kind: Kind::Character };
                their_start.wait();
                friend_puts(pid, "Mia", placed, || Ok(theirs.lock().unwrap().clone()), |slot| empty(&theirs, slot), |slot| fill(&theirs, slot, "Bash"))
            });
            start.wait();
            let mine = host_puts(pid, 1, Path::new("mine"), Some([5, 0]), || fill(&emulator, 1, "Terrafin"));
            let slot = friend.join().unwrap().unwrap();
            match mine {
                Ok(_) => {
                    assert_ne!(slot, 1);
                    both += 1;
                    off(1);
                }
                Err(why) => {
                    assert_eq!((slot, why.as_str()), (1, "Mia put a figure there a moment ago. Try again."));
                    turned_away += 1;
                }
            }
            off(slot);
        }
        assert_eq!(both + turned_away, 1_000);

        // What each of them is told of it.
        let placed = Placed { owner: Owner::Friend, file: "theirs".into(), id: 210, variant: 0, kind: Kind::Trap };
        let slot = friend_puts(pid, "Mia", placed, || Ok(emulator.lock().unwrap().clone()), |slot| empty(&emulator, slot), |slot| fill(&emulator, slot, "Trap")).unwrap();
        let names = emulator.lock().unwrap().clone();
        assert_eq!(as_shown(names.clone())[..=slot], ["Spyro", "Mia's Trap"]);
        assert_eq!(as_logged(&names)[slot], "a friend's figure");
        let mine = host_puts(pid, 5, Path::new("mine"), Some([211, 0]), || fill(&emulator, 5, "Other trap"));
        assert_eq!(mine.unwrap_err(), "Mia's trap is on, and a game takes one at a time. Take it off first.");
        // The host may take it off on purpose.
        clears(pid, slot, || empty(&emulator, slot)).unwrap();
        assert!(host_puts(pid, 5, Path::new("mine"), Some([211, 0]), || fill(&emulator, 5, "Other trap")).is_ok());

        // Nobody touches the portal while a duel has it.
        with(pid, |portal| portal.lent = true);
        let placed = Placed { owner: Owner::Friend, file: "theirs".into(), id: 4, variant: 0, kind: Kind::Character };
        let theirs = friend_puts(pid, "Mia", placed, || panic!("read"), |_| panic!("cleared"), |_| panic!("filled"));
        assert_eq!(theirs, Err(Why::DuelOn));
        assert_eq!(host_puts(pid, 6, Path::new("mine"), Some([5, 0]), || panic!("filled")).unwrap_err(), LENT);
        assert_eq!(clears(pid, 0, || panic!("cleared")).unwrap_err(), LENT);
        with(pid, |portal| portal.lent = false);
    }
}
