//! Which figure is in which slot of the portal, and whose it is, so a second
//! player can never push off a figure that isn't theirs.

use crate::core::coop::words::Why;
use crate::core::figures::Kind;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::PathBuf;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Owner {
    Host,
    Friend,
}

#[derive(Clone, PartialEq, Eq)]
pub struct Placed {
    pub owner: Owner,
    pub file: PathBuf,
    pub id: u16,
    pub variant: u16,
    pub kind: Kind,
}

/// Where a figure goes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Choice {
    pub slot: usize,
    /// The slots to empty first. Only ever the same owner's.
    pub off_first: Vec<usize>,
}

/// What Omoio put on, or tried to, by slot. A figure it didn't put on isn't in here and
/// counts as the host's.
#[derive(Default)]
pub struct Slots(BTreeMap<usize, Placed>);

impl Slots {
    /// Where a figure of `kind` that `owner` puts on goes, with `on` what the
    /// emulator says is on its portal.
    pub fn choose(&self, owner: Owner, kind: Kind, on: &[String]) -> Result<Choice, Why> {
        let held = |slot: usize| on.get(slot).is_some_and(|name| !name.is_empty());
        // The game makes whoever comes first player 1.
        if owner == Owner::Friend && !(0..on.len()).any(|slot| held(slot) && self.plays_for_host(slot)) {
            return Err(Why::HostFirst);
        }
        self.may(owner, kind, on)?;
        let off_first: Vec<usize> = self.alone(kind, on).filter(|(_, placed)| placed.owner == owner).map(|(slot, _)| slot).collect();
        let slot = off_first.first().copied().or_else(|| (0..on.len()).find(|&slot| !held(slot)));
        Ok(Choice { slot: slot.ok_or(Why::PortalFull)?, off_first })
    }

    /// Whether `owner` may put a figure of `kind` on at all. A game takes one
    /// trap and one vehicle, so the other player's stays until they take it
    /// off.
    pub fn may(&self, owner: Owner, kind: Kind, on: &[String]) -> Result<(), Why> {
        let theirs = self.alone(kind, on).any(|(_, placed)| placed.owner != owner);
        match kind {
            Kind::Trap if theirs => Err(Why::HostsTrap),
            Kind::Vehicle if theirs => Err(Why::HostsVehicle),
            _ => Ok(()),
        }
    }

    /// The figures on the portal of a kind it takes one of.
    fn alone<'a>(&'a self, kind: Kind, on: &'a [String]) -> impl Iterator<Item = (usize, &'a Placed)> {
        let one = matches!(kind, Kind::Trap | Kind::Vehicle);
        self.0
            .iter()
            .filter(move |(slot, placed)| one && placed.kind == kind && on.get(**slot).is_some_and(|name| !name.is_empty()))
            .map(|(slot, placed)| (*slot, placed))
    }

    fn plays_for_host(&self, slot: usize) -> bool {
        self.0.get(&slot).is_none_or(|placed| placed.owner == Owner::Host && matches!(placed.kind, Kind::Character | Kind::Crystal))
    }

    pub fn put(&mut self, slot: usize, placed: Placed) {
        self.0.insert(slot, placed);
    }

    pub fn off(&mut self, slot: usize) -> Option<Placed> {
        self.0.remove(&slot)
    }

    pub fn at(&self, slot: usize) -> Option<&Placed> {
        self.0.get(&slot)
    }

    pub fn of(&self, owner: Owner) -> Vec<(usize, Placed)> {
        self.0.iter().filter(|(_, placed)| placed.owner == owner).map(|(slot, placed)| (*slot, placed.clone())).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const EMPTY: &str = "";

    fn on(names: &[&str]) -> Vec<String> {
        names.iter().map(|name| name.to_string()).collect()
    }

    fn placed(owner: Owner, kind: Kind) -> Placed {
        Placed { owner, file: PathBuf::new(), id: 1, variant: 0, kind }
    }

    fn slots(all: &[(usize, Owner, Kind)]) -> Slots {
        let mut slots = Slots::default();
        for &(slot, owner, kind) in all {
            slots.put(slot, placed(owner, kind));
        }
        slots
    }

    #[test]
    fn the_hosts_skylander_goes_on_before_any_of_the_friends() {
        let choose = |slots: &Slots, names: &[&str]| slots.choose(Owner::Friend, Kind::Character, &on(names)).map(|choice| choice.slot);
        assert_eq!(choose(&Slots::default(), &[EMPTY, EMPTY]), Err(Why::HostFirst));
        let trap = slots(&[(0, Owner::Host, Kind::Trap)]);
        assert_eq!(choose(&trap, &["Trap", EMPTY]), Err(Why::HostFirst), "a trap plays nobody");
        let first = slots(&[(0, Owner::Host, Kind::Character)]);
        assert_eq!(choose(&first, &["Spyro", EMPTY]), Ok(1));
        assert_eq!(choose(&first, &[EMPTY, EMPTY]), Err(Why::HostFirst), "it has come off");
        assert_eq!(choose(&Slots::default(), &[EMPTY, "Spyro"]), Ok(0), "one put on by hand is the host's");
        let friends = slots(&[(0, Owner::Friend, Kind::Character)]);
        assert_eq!(choose(&friends, &["Hex", EMPTY]), Err(Why::HostFirst));
        assert_eq!(friends.choose(Owner::Host, Kind::Character, &on(&["Hex", EMPTY])).unwrap().slot, 1);
    }

    #[test]
    fn nobody_pushes_off_the_others_trap_or_vehicle() {
        for (kind, why) in [(Kind::Trap, Why::HostsTrap), (Kind::Vehicle, Why::HostsVehicle)] {
            let names = on(&["Spyro", "One", EMPTY]);
            for (owner, other) in [(Owner::Friend, Owner::Host), (Owner::Host, Owner::Friend)] {
                let taken = slots(&[(0, Owner::Host, Kind::Character), (1, other, kind)]);
                assert_eq!(taken.choose(owner, kind, &names), Err(why));
                let own = slots(&[(0, Owner::Host, Kind::Character), (1, owner, kind)]);
                assert_eq!(own.choose(owner, kind, &names), Ok(Choice { slot: 1, off_first: vec![1] }), "in place of their own");
                assert_eq!(own.choose(owner, Kind::Item, &names), Ok(Choice { slot: 2, off_first: Vec::new() }));
            }
        }
    }

    #[test]
    fn a_full_portal_takes_no_more() {
        let full = slots(&[(0, Owner::Host, Kind::Character), (1, Owner::Friend, Kind::Character)]);
        for owner in [Owner::Host, Owner::Friend] {
            assert_eq!(full.choose(owner, Kind::Character, &on(&["Spyro", "Hex"])), Err(Why::PortalFull));
        }
        assert_eq!(full.of(Owner::Friend).iter().map(|(slot, _)| *slot).collect::<Vec<_>>(), [1]);
    }
}
