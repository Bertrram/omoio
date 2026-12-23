//! What Omoio keeps of the player's Skylanders figures beside the files
//! themselves: which are favourites and which swappers were put together of
//! two. And while a game runs, which figures have been on its portal.
//!
//! A figure goes by its file's name, as in made-figures.json. Windows takes
//! two names that differ only in case for one file, and so does this.

use crate::core::figures::{self, Half, Kind};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// How many mixed swappers are kept, the newest.
const PAIRS: usize = 10;

/// A figure's id and variant.
pub type Number = [u16; 2];

/// A swapper made of two Skylanders' halves. Kept by what they are, not by
/// file, so a half that was deleted is made again.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Pair {
    pub top: Number,
    pub bottom: Number,
}

impl Pair {
    /// Whether these are a top and a bottom of two different Skylanders. A
    /// Skylander's own two halves are no mix.
    fn mixed(&self) -> bool {
        figures::half(self.top[0]) == Some(Half::Top)
            && figures::half(self.bottom[0]) == Some(Half::Bottom)
            && self.top[0] != self.bottom[0] + 1000
    }
}

fn same(a: &str, b: &str) -> bool {
    a.to_lowercase() == b.to_lowercase()
}

/// menu-figures.json. A favourite whose file is away stays, since the drive
/// or the sync it comes from may be.
#[derive(Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Notes {
    favourites: Vec<String>,
    pairs: Vec<Pair>,
}

/// Each of these says whether it changed anything, for `change_list`.
impl Notes {
    pub fn is_favourite(&self, file: &str) -> bool {
        self.favourites.iter().any(|known| same(known, file))
    }

    pub fn favourite(&mut self, file: &str, on: bool) -> bool {
        if on == self.is_favourite(file) {
            return false;
        }
        if on {
            self.favourites.push(file.to_string());
        } else {
            self.favourites.retain(|known| !same(known, file));
        }
        true
    }

    /// A figure's file has another name. One that had the new name before
    /// and is gone leaves no favourite behind for this one.
    pub fn renamed(&mut self, from: &str, to: &str) -> bool {
        let was = self.is_favourite(from);
        let left = self.favourite(from, false);
        let stale = self.favourite(to, false);
        (was && self.favourite(to, true)) || left || stale
    }

    /// The mixed swappers, the one put on last first.
    pub fn pairs(&self) -> &[Pair] {
        &self.pairs
    }

    pub fn note_pair(&mut self, pair: Pair) -> bool {
        if !pair.mixed() || self.pairs.first() == Some(&pair) {
            return false;
        }
        self.pairs.retain(|known| *known != pair);
        self.pairs.insert(0, pair);
        self.pairs.truncate(PAIRS);
        true
    }

    pub fn forget_pair(&mut self, pair: Pair) -> bool {
        let before = self.pairs.len();
        self.pairs.retain(|known| *known != pair);
        self.pairs.len() != before
    }
}

/// How many figures that came off are remembered.
const CAME_OFF: usize = 8;

#[derive(Debug, Clone, PartialEq)]
struct On {
    file: String,
    id: Option<u16>,
    /// What the portal called it then.
    name: String,
}

/// The player's own figures on one running game's portal, as Omoio put them
/// there. Another emulator process starts with nothing.
#[derive(Debug, Default)]
pub struct Portal {
    pid: u32,
    on: BTreeMap<usize, On>,
    /// Every file that has been on, so none of them is started over: the
    /// game may still know the figure it was.
    been: Vec<String>,
    /// The Skylanders that came off, the last one last: one file, or a
    /// swapper's two.
    off: Vec<Vec<(String, u16)>>,
    /// Half a swapper came off, and nothing has gone on since.
    waits: bool,
}

/// Whether a figure is a Skylander to bring back. A trap, a vehicle or an
/// item goes on and off beside one.
fn plays(id: u16) -> bool {
    matches!(figures::kind(id), Kind::Character | Kind::Crystal)
}

impl Portal {
    /// The portal of the emulator `pid`, emptied when it is another one.
    pub fn of(&mut self, pid: u32) -> &mut Self {
        if self.pid != pid {
            *self = Self { pid, ..Self::default() };
        }
        self
    }

    pub fn put_on(&mut self, slot: usize, file: &str, id: Option<u16>, name: &str) {
        self.touched(file);
        self.waits = false;
        for one in &mut self.off {
            one.retain(|(known, _)| !same(known, file));
        }
        self.off.retain(|one| !one.is_empty());
        self.on.insert(slot, On { file: file.to_string(), id, name: name.to_string() });
    }

    /// A figure an emulator was asked to put on, whether or not it did.
    pub fn touched(&mut self, file: &str) {
        if !self.has_been(file) {
            self.been.push(file.to_string());
        }
    }

    pub fn has_been(&self, file: &str) -> bool {
        self.been.iter().any(|known| same(known, file))
    }

    /// The figure in `slot` came off. A swapper's halves come off one after
    /// the other, so the second joins the first while nothing has come
    /// between them.
    pub fn took_off(&mut self, slot: usize) {
        let Some(On { file, id: Some(id), .. }) = self.on.remove(&slot) else { return };
        if !plays(id) {
            return;
        }
        let half = figures::half(id);
        let waited = std::mem::take(&mut self.waits);
        if let Some(last) = self.off.last_mut().filter(|last| waited && half.is_some() && figures::half(last[0].1) != half) {
            last.push((file, id));
            return;
        }
        self.waits = half.is_some();
        self.off.push(vec![(file, id)]);
        if self.off.len() > CAME_OFF {
            self.off.remove(0);
        }
    }

    /// What the portal says it holds. A slot that is empty or holds another
    /// figure was changed in the emulator's own window.
    pub fn read(&mut self, names: &[String]) {
        self.on.retain(|slot, on| names.get(*slot) == Some(&on.name));
    }

    pub fn renamed(&mut self, from: &str, to: &str) {
        let held = self.on.values_mut().map(|on| &mut on.file);
        let off = self.off.iter_mut().flatten().map(|(file, _)| file);
        for file in held.chain(&mut self.been).chain(off) {
            if same(file, from) {
                *file = to.to_string();
            }
        }
    }

    pub fn gone(&mut self, file: &str) {
        for one in &mut self.off {
            one.retain(|(known, _)| !same(known, file));
        }
        self.off.retain(|one| !one.is_empty());
    }

    /// The files of the Skylanders to offer to bring back, the best first:
    /// the one that came off last, or when none has in this game, those used
    /// lately, a swapper's halves together. `recent` is every saved figure
    /// used lately, the last one first.
    pub fn last(&self, recent: &[(String, u16)]) -> Vec<Vec<String>> {
        if let Some(last) = self.off.last() {
            return vec![last.iter().map(|(file, _)| file.clone()).collect()];
        }
        let playable: Vec<&(String, u16)> = recent.iter().filter(|(_, id)| plays(*id)).collect();
        let mut found = Vec::new();
        let mut at = 0;
        while let Some((file, id)) = playable.get(at) {
            at += 1;
            let Some(half) = figures::half(*id) else {
                found.push(vec![file.clone()]);
                continue;
            };
            if let Some((other, _)) = playable.get(at).filter(|(_, other)| figures::half(*other).is_some_and(|known| known != half)) {
                found.push(vec![file.clone(), other.clone()]);
                at += 1;
            }
        }
        found
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const BLAST: Number = [2004, 0x2000];
    const BUCKLER: Number = [1015, 0x2000];

    fn pair(top: u16, bottom: u16) -> Pair {
        Pair { top: [top, 0x2000], bottom: [bottom, 0x2000] }
    }

    #[test]
    fn a_favourite_goes_by_its_file_whatever_the_case() {
        let mut notes = Notes::default();
        assert!(notes.favourite("Spyro.sky", true));
        assert!(!notes.favourite("SPYRO.sky", true), "it is one already");
        assert!(notes.is_favourite("spyro.SKY") && !notes.is_favourite("Spyro 2.sky"));
        assert!(notes.renamed("spyro.sky", "Purple.sky"));
        assert!(notes.is_favourite("Purple.sky") && !notes.is_favourite("Spyro.sky"));
        assert!(notes.renamed("Purple.sky", "purple.sky"), "only the case");
        assert_eq!(notes.favourites, ["purple.sky"]);
        assert!(!notes.renamed("Eruptor.sky", "Lava.sky"));
        assert!(notes.renamed("Eruptor.sky", "purple.sky"), "not a favourite for the name it took");
        assert!(!notes.is_favourite("purple.sky"));
        assert!(!notes.favourite("purple.sky", false));
    }

    #[test]
    fn an_older_or_newer_file_still_loads() {
        assert_eq!(serde_json::from_str::<Notes>("{}").unwrap(), Notes::default());
        let newer = r#"{"favourites":["Spyro.sky"],"player":"Mia"}"#;
        assert!(serde_json::from_str::<Notes>(newer).unwrap().is_favourite("Spyro.sky"));
        let mut notes = Notes::default();
        notes.note_pair(Pair { top: BLAST, bottom: BUCKLER });
        assert_eq!(serde_json::to_string(&notes).unwrap(), r#"{"favourites":[],"pairs":[{"top":[2004,8192],"bottom":[1015,8192]}]}"#);
    }

    #[test]
    fn the_newest_ten_mixes_are_kept_once_each() {
        let mut notes = Notes::default();
        for bottom in 1000..1011 {
            assert!(notes.note_pair(pair(2015, bottom)));
        }
        assert_eq!(notes.pairs().len(), 10);
        assert_eq!((notes.pairs()[0], notes.pairs()[9]), (pair(2015, 1010), pair(2015, 1001)));
        assert!(notes.note_pair(pair(2015, 1005)));
        assert_eq!((notes.pairs()[0], notes.pairs().len()), (pair(2015, 1005), 10));
        assert!(!notes.note_pair(pair(2015, 1005)), "on top already");
        assert!(notes.forget_pair(pair(2015, 1005)) && !notes.forget_pair(pair(2015, 1005)));
    }

    #[test]
    fn only_two_halves_of_different_skylanders_are_a_mix() {
        let mut notes = Notes::default();
        assert!(!notes.note_pair(pair(2004, 1004)), "Blast Zone himself");
        assert!(!notes.note_pair(pair(1015, 2004)), "the wrong way round");
        assert!(!notes.note_pair(pair(16, 1004)), "Spyro is no half");
        assert!(notes.note_pair(pair(2004, 1015)));
    }

    /// Puts figures on and takes them off as the menu does.
    fn played(steps: &[(usize, &str, u16)]) -> Portal {
        let mut portal = Portal::default();
        portal.of(7);
        for &(slot, file, id) in steps {
            if file.is_empty() {
                portal.took_off(slot);
            } else {
                portal.put_on(slot, file, Some(id), file);
            }
        }
        portal
    }

    #[test]
    fn the_skylander_that_came_off_last_is_the_one_to_bring_back() {
        let mut portal = played(&[(0, "Spyro", 16), (0, "", 0), (0, "Eruptor", 9)]);
        assert_eq!(portal.last(&[]), [["Spyro"]]);
        // Swapped back: Eruptor comes off, Spyro goes on.
        portal.took_off(0);
        assert_eq!(portal.last(&[]), [["Eruptor"]], "so a load that fails can be undone");
        portal.put_on(0, "Spyro", Some(16), "Spyro");
        assert_eq!(portal.last(&[]), [["Eruptor"]]);
        portal.renamed("Eruptor", "Lava");
        assert_eq!(portal.last(&[]), [["Lava"]]);
        portal.gone("LAVA");
        assert!(portal.last(&[]).is_empty());
        // On again from its own tile: the one before it is the last then.
        let again = played(&[(0, "Spyro", 16), (0, "", 0), (0, "Eruptor", 9), (0, "", 0), (0, "Eruptor", 9)]);
        assert_eq!(again.last(&[]), [["Spyro"]]);
    }

    #[test]
    fn a_trap_a_vehicle_or_an_item_is_never_the_last_figure() {
        let portal = played(&[(0, "Spyro", 16), (1, "Trap", 211), (2, "Jet Stream", 3220), (3, "Treasure", 201), (0, "", 0), (1, "", 0), (2, "", 0), (3, "", 0)]);
        assert_eq!(portal.last(&[]), [["Spyro"]]);
    }

    #[test]
    fn a_swapper_is_one_figure_in_two_places() {
        let both = played(&[(0, "Top", 2004), (1, "Bottom", 1015), (0, "", 0), (1, "", 0)]);
        assert_eq!(both.last(&[]), [["Top", "Bottom"]]);
        // Only the top changed: the old top alone.
        let top = played(&[(0, "Top", 2004), (1, "Bottom", 1015), (0, "", 0), (0, "Other top", 2005)]);
        assert_eq!(top.last(&[]), [["Top"]]);
        let mut bottom = top;
        bottom.took_off(1);
        assert_eq!(bottom.last(&[]), [["Bottom"]], "it stood with the other top by then");
        // One half back on leaves the other to bring back.
        let half = played(&[(0, "Top", 2004), (1, "Bottom", 1015), (0, "", 0), (1, "", 0), (0, "Top", 2004)]);
        assert_eq!(half.last(&[]), [["Bottom"]]);
    }

    #[test]
    fn before_one_comes_off_the_ones_used_lately_stand_in() {
        let recent = [("Trap", 211), ("Top", 2004), ("Bottom", 1015), ("Lone bottom", 1001), ("Spyro", 16)].map(|(file, id)| (file.to_string(), id));
        let found = Portal::default().last(&recent);
        assert_eq!(found, [vec!["Top", "Bottom"], vec!["Spyro"]]);
    }

    #[test]
    fn what_has_been_on_is_known_until_the_game_ends() {
        let mut portal = played(&[(0, "Spyro.sky", 16), (0, "", 0)]);
        assert!(portal.has_been("spyro.sky") && !portal.has_been("Eruptor.sky"));
        portal.renamed("Spyro.sky", "Purple.sky");
        assert!(portal.has_been("Purple.sky"));
        assert!(portal.of(7).has_been("Purple.sky"));
        assert!(!portal.of(8).has_been("Purple.sky") && portal.last(&[]).is_empty());
    }

    #[test]
    fn a_figure_changed_in_the_emulators_own_window_isnt_the_last_one() {
        let mut portal = played(&[(0, "Spyro", 16), (1, "Eruptor", 9)]);
        portal.read(&["Hex".to_string(), "Eruptor".to_string()]);
        portal.took_off(0);
        assert!(portal.last(&[]).is_empty());
        portal.took_off(1);
        assert_eq!(portal.last(&[]), [["Eruptor"]]);
    }
}
