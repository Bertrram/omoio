//! Which hats, trinkets and Legendary Treasures a player has, read from a
//! Skylanders game's save. Read only: no save is ever written.
//!
//! Three of the six games can be read. Where each keeps its hats was found on
//! 30 December 2026 in the games' own start-up scripts, which lay the save
//! out one value after another, and checked against saves of real play: Trap
//! Team's on the PS3 and the Wii U, where hats worn by figures turn up in the
//! save made after, and Spyro's Adventure's on the Wii, where the one hat
//! collected was the one a figure then wore. Giants' place on the PS3 follows
//! from the script and fits every other value in the saves, but none of those
//! had a hat to see, so what they say isn't used (`GIANTS_SEEN`).
//!
//! SWAP Force, SuperChargers and Imaginators number what is collected in an
//! order that only the game's own files give, and Spyro's Adventure saves in
//! another way on the PS3. Those are not known, and nothing is said of them.
//!
//! The trinkets and treasures lie in the same saves as the hats, and their
//! places were found the same way. Trap Team's were seen in saves of one
//! playthrough on the Wii U, where the marks only grew, in the order of the
//! levels, and a figure wore a trinket its save has. Giants' field was seen by
//! the three ship parts every player starts with, and no found treasure in it
//! yet (`GIANTS_TREASURE_SEEN`). SWAP Force and SuperChargers don't tell
//! which treasures were found.

use super::{figure_data::TRINKETS, figures::Game, hats};
use std::collections::BTreeSet;
use std::ops::RangeInclusive;

/// The largest save read here. Anything longer isn't one of these.
pub const MOST_BYTES: u64 = 1004;

/// The top hats in bronze, silver and gold are given for what a figure has
/// done. Giants keeps no hat of those in its save, so one that isn't marked
/// may still be the player's.
const FOR_FEATS: RangeInclusive<u16> = 94..=96;

/// Whether a hat collected in Giants has been seen to turn up in its save.
/// Until it has, that game's hats aren't known: were their place wrong, every
/// one the player has would be called missing.
const GIANTS_SEEN: bool = false;

/// Whether a treasure found in Giants has been seen in its save. Until it has,
/// those found are told and none is called missing.
const GIANTS_TREASURE_SEEN: bool = false;

/// Where Trap Team keeps its trinkets, with room for seven more than it has.
const TRINKETS_AT: usize = 468;
const TRINKET_PLACES: u16 = 40;

/// Trap Team's treasures as its save has them, each by the number of the
/// level it is in. The first level, Soda Springs, has none.
const TREASURES_AT: usize = 56;
const TREASURES_ON_SHOW_AT: usize = 78;
const LEVELS: [Option<u16>; 22] = [
    None,
    Some(314),
    Some(316),
    Some(300),
    Some(306),
    Some(304),
    Some(311),
    Some(310),
    Some(318),
    Some(309),
    Some(305),
    Some(307),
    Some(326),
    Some(303),
    Some(312),
    Some(302),
    Some(319),
    Some(301),
    // The levels of the expansions, by the game's script alone: none of the
    // saves had one of these.
    Some(308),
    Some(320),
    Some(325),
    Some(327),
];

/// Giants' are parts for the ship. The three after its 16 are the ones every
/// ship starts with.
const SHIP_AT: usize = 40;
const SHIP_FITTED_AT: usize = 59;
const SHIP_PLACES: u16 = 19;
const SHIP_FOUND: u16 = 16;

/// What the saves of a game say of its hats, by the number a figure keeps, of
/// its trinkets or of its treasures, by the reader's numbers. One in neither
/// set is one they say nothing sure about.
#[derive(Debug, Default, Clone, PartialEq, Eq, serde::Serialize)]
pub struct Collected {
    pub has: BTreeSet<u16>,
    pub lacks: BTreeSet<u16>,
}

/// Whether `file` is one of the game's save slots, by its name. Each game has
/// four, `E_SLOT_1` on the PS3 and `Save_Slot_1` on the others.
pub fn is_slot(file: &str) -> bool {
    file.strip_prefix("E_SLOT_").or_else(|| file.strip_prefix("Save_Slot_")).is_some_and(|slot| matches!(slot, "1" | "2" | "3" | "4"))
}

/// Whether a slot that can't be read is one never played. Trap Team on the
/// PS3 writes whatever was in memory to those, which begins with two addresses
/// in the console's memory. The first word of a save is far below any address,
/// so a played one that is damaged isn't taken for one of these.
pub fn is_unused(file: &str, bytes: &[u8]) -> bool {
    let address = |at| (0x1000_0000..0x4000_0000).contains(&number(bytes, at, 32));
    file.starts_with("E_SLOT_") && bytes.len() == 1004 && address(0) && address(32)
}

/// The hats collected in one slot. `None` when it isn't a whole, sound save
/// laid out as the ones that were studied.
pub fn read(game: Game, slot: &[u8]) -> Option<BTreeSet<u16>> {
    let found: BTreeSet<u16> = match game {
        Game::Spyro => {
            sound(slot, 800, 780)?;
            // The last hat is given with every new save.
            (number(slot, 0, 32) == 16 && number(slot, 256 + 44, 20) == 1).then(|| places(slot, 256, 45))?
        }
        Game::Giants => {
            sound(slot, 716, 712)?;
            let made = number(slot, 4193, 32) != 0 && number(slot, 4225, 32) != 0;
            (made && number(slot, 2549, 4) <= 3).then(|| places(slot, 242, 93))?
        }
        Game::TrapTeam => {
            sound(slot, 1004, 1000)?;
            let rank = number(slot, 4623, 6);
            // Place 96 is empty: from there on a place is the hat's number.
            let fits = (1..=40).contains(&rank) && number(slot, 2643, 4) <= 3 && !bit(slot, 204 + 96);
            fits.then(|| places(slot, 204, 254))?
        }
        Game::SwapForce | Game::SuperChargers | Game::Imaginators => return None,
    };
    // One at a place where the games have no hat means the hats aren't there.
    (!found.iter().any(|hat| no_hat(*hat))).then_some(found)
}

/// The trinkets in one slot of Trap Team's, from 0. `None` when it isn't one
/// laid out as those studied, also when its hats are.
pub fn trinkets(game: Game, slot: &[u8]) -> Option<BTreeSet<u16>> {
    if game != Game::TrapTeam {
        return None;
    }
    read(game, slot)?;
    let owned = marked(slot, TRINKETS_AT, TRINKET_PLACES);
    owned.iter().all(|&trinket| trinket < u16::from(TRINKETS)).then_some(owned)
}

/// The Legendary Treasures found in one slot, by level in Trap Team and by
/// place in Giants, as omoio-portraits numbers them.
pub fn treasures(game: Game, slot: &[u8]) -> Option<BTreeSet<u16>> {
    if !matches!(game, Game::TrapTeam | Game::Giants) {
        return None;
    }
    read(game, slot)?;
    if game == Game::Giants {
        let (found, fitted) = (marked(slot, SHIP_AT, SHIP_PLACES), marked(slot, SHIP_FITTED_AT, SHIP_PLACES));
        let started = (SHIP_FOUND..SHIP_PLACES).all(|part| found.contains(&part));
        return (started && fitted.is_subset(&found)).then(|| found.into_iter().filter(|&part| part < SHIP_FOUND).collect());
    }
    let places = LEVELS.len() as u16;
    let (found, shown) = (marked(slot, TREASURES_AT, places), marked(slot, TREASURES_ON_SHOW_AT, places));
    if !shown.is_subset(&found) {
        return None;
    }
    // One where the game has none means the treasures aren't there.
    found.into_iter().map(|place| *LEVELS.get(usize::from(place))?).collect()
}

/// Every trinket the game has, or none where it has no trinkets.
pub fn all_trinkets(game: Game) -> BTreeSet<u16> {
    if game == Game::TrapTeam { (0..u16::from(TRINKETS)).collect() } else { BTreeSet::new() }
}

/// Every treasure that can be told to be missing from the game's saves.
pub fn all_treasures(game: Game) -> BTreeSet<u16> {
    match game {
        Game::TrapTeam => LEVELS.into_iter().flatten().collect(),
        Game::Giants if GIANTS_TREASURE_SEEN => (0..SHIP_FOUND).collect(),
        _ => BTreeSet::new(),
    }
}

/// `together` for the trinkets or the treasures, `all` being those that are
/// missing where no slot has them.
pub fn finds_together(all: BTreeSet<u16>, slots: &[BTreeSet<u16>], sure: bool) -> Option<Collected> {
    if slots.is_empty() {
        return None;
    }
    let has: BTreeSet<u16> = slots.iter().flatten().copied().collect();
    let lacks = if sure { all.difference(&has).copied().collect() } else { BTreeSet::new() };
    Some(Collected { has, lacks })
}

/// Every slot of a game taken together. `sure` is whether all of them could
/// be read: with one that couldn't, a hat may be in it, so none is called
/// missing.
pub fn together(game: Game, slots: &[BTreeSet<u16>], sure: bool) -> Option<Collected> {
    if game == Game::Giants && !GIANTS_SEEN {
        return None;
    }
    all_slots(game, slots, sure)
}

fn all_slots(game: Game, slots: &[BTreeSet<u16>], sure: bool) -> Option<Collected> {
    let last = match game {
        Game::Spyro => 45,
        Game::Giants => 93,
        Game::TrapTeam => 253,
        Game::SwapForce | Game::SuperChargers | Game::Imaginators => return None,
    };
    if slots.is_empty() {
        return None;
    }
    let has: BTreeSet<u16> = slots.iter().flatten().copied().collect();
    let told = |hat: &u16| sure && hats::name(*hat).is_some() && !no_hat(*hat) && !FOR_FEATS.contains(hat) && !has.contains(hat);
    let lacks = (1..=last).filter(told).collect();
    Some(Collected { has, lacks })
}

/// The numbers Trap Team and the games before it that are read here have no hat
/// for, among those Trap Team has room for. SWAP Force has 152 to 154.
fn no_hat(hat: u16) -> bool {
    matches!(hat, 47 | 54 | 60 | 63 | 69 | 71 | 76 | 152..=154)
}

/// A slot of the right size whose checksum, right after `checked` bytes, is
/// the FNV-1a of them.
fn sound(slot: &[u8], size: usize, checked: usize) -> Option<()> {
    let kept = slot.get(checked..checked + 4)?;
    (slot.len() == size && checksum(&slot[..checked]).to_be_bytes() == kept).then_some(())
}

fn checksum(bytes: &[u8]) -> u32 {
    bytes.iter().fold(0x811c_9dc5, |sum, byte| (sum ^ u32::from(*byte)).wrapping_mul(0x0100_0193))
}

/// A save is a run of big-endian words of 32 bits, each filled from its
/// lowest bit.
fn bit(slot: &[u8], at: usize) -> bool {
    let byte = at / 32 * 4 + 3 - at % 32 / 8;
    slot.get(byte).is_some_and(|byte| byte >> (at % 8) & 1 == 1)
}

fn number(slot: &[u8], at: usize, bits: usize) -> u32 {
    (0..bits).filter(|&one| bit(slot, at + one)).fold(0, |sum, one| sum | 1 << one)
}

/// Which of the `count` bits from `at` are set.
fn marked(slot: &[u8], at: usize, count: u16) -> BTreeSet<u16> {
    (0..count).filter(|&place| bit(slot, at + usize::from(place))).collect()
}

/// The hats marked in the `count` bits from `at`. A hat's place is one below
/// its number up to 95, and its number itself from 97 on.
fn places(slot: &[u8], at: usize, count: u16) -> BTreeSet<u16> {
    marked(slot, at, count).into_iter().map(|place| if place < 96 { place + 1 } else { place }).collect()
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    fn set(slot: &mut [u8], at: usize) {
        slot[at / 32 * 4 + 3 - at % 32 / 8] |= 1 << (at % 8);
    }

    fn sign(slot: &mut [u8], checked: usize) {
        let sum = checksum(&slot[..checked]).to_be_bytes();
        slot[checked..checked + 4].copy_from_slice(&sum);
    }

    /// A made-up save with these places marked as collected.
    pub fn slot(game: Game, places: &[usize]) -> Vec<u8> {
        let (size, checked, hats, new): (usize, usize, usize, &[usize]) = match game {
            Game::Spyro => (800, 780, 256, &[4, 300]),
            Game::Giants => (716, 712, 242, &[2549, 4193, 4225]),
            _ => (1004, 1000, 204, &[2643, 4623]),
        };
        let mut slot = vec![0; size];
        new.iter().copied().chain(places.iter().map(|place| hats + place)).for_each(|at| set(&mut slot, at));
        sign(&mut slot, checked);
        slot
    }

    /// A made-up save of Giants or Trap Team with these bits set, wherever
    /// they are in it.
    pub fn with_bits(game: Game, bits: &[usize]) -> Vec<u8> {
        let mut slot = slot(game, &[]);
        bits.iter().for_each(|&at| set(&mut slot, at));
        let checked = slot.len() - 4;
        sign(&mut slot, checked);
        slot
    }

    fn hats(numbers: &[u16]) -> BTreeSet<u16> {
        numbers.iter().copied().collect()
    }

    #[test]
    fn the_checksum_is_fnv_1a() {
        assert_eq!(checksum(b""), 0x811c_9dc5);
        assert_eq!(checksum(b"a"), 0xe40c_292c);
        assert_eq!(checksum(b"foobar"), 0xbf9c_f968);
    }

    #[test]
    fn a_word_is_filled_from_its_lowest_bit() {
        let bytes = [0, 0, 0, 1, 0x80, 0, 0, 0];
        assert_eq!((0..70).filter(|&at| bit(&bytes, at)).collect::<Vec<_>>(), [0, 63]);
        assert_eq!(number(&[0x40, 0, 0, 0, 0, 0, 0, 0x03], 30, 4), 0b1101, "over the end of a word");
    }

    #[test]
    fn a_new_save_has_no_hats_but_the_one_spyros_adventure_gives() {
        assert_eq!(read(Game::TrapTeam, &slot(Game::TrapTeam, &[])), Some(hats(&[])));
        assert_eq!(read(Game::Giants, &slot(Game::Giants, &[])), Some(hats(&[])));
        assert_eq!(read(Game::Spyro, &slot(Game::Spyro, &[])), Some(hats(&[45])));
    }

    #[test]
    fn a_place_is_one_below_the_number_until_the_empty_one() {
        assert_eq!(read(Game::TrapTeam, &slot(Game::TrapTeam, &[0, 11, 94, 95, 97, 253])), Some(hats(&[1, 12, 95, 96, 97, 253])));
        assert_eq!(read(Game::Giants, &slot(Game::Giants, &[0, 92])), Some(hats(&[1, 93])));
        assert_eq!(read(Game::Spyro, &slot(Game::Spyro, &[11])), Some(hats(&[12, 45])));
    }

    #[test]
    fn a_damaged_save_or_one_laid_out_otherwise_is_not_read() {
        for game in [Game::Spyro, Game::Giants, Game::TrapTeam] {
            let good = slot(game, &[3]);
            assert!(read(game, &good).is_some());
            let mut changed = good.clone();
            changed[40] ^= 1;
            assert_eq!(read(game, &changed), None, "{game:?} with a wrong checksum");
            assert_eq!(read(game, &good[..good.len() - 1]), None);
            assert_eq!(read(game, &[good.clone(), vec![0]].concat()), None);
            assert_eq!(read(game, &[]), None);
            assert_eq!(read(game, &vec![0; good.len()]), None);
        }
        assert_eq!(read(Game::Giants, &slot(Game::TrapTeam, &[])), None, "another game's");
        assert_eq!(read(Game::TrapTeam, &slot(Game::TrapTeam, &[46])), None, "a hat no game has");
        assert_eq!(read(Game::TrapTeam, &slot(Game::TrapTeam, &[96])), None, "at the empty place");

        let mut unranked = vec![0; 1004];
        sign(&mut unranked, 1000);
        assert_eq!(read(Game::TrapTeam, &unranked), None, "a rank no save has");
        let mut older = slot(Game::Spyro, &[]);
        older[3] = 15;
        sign(&mut older, 780);
        assert_eq!(read(Game::Spyro, &older), None, "another version of the save");
    }

    #[test]
    fn giants_says_nothing_until_a_hat_has_been_seen_in_its_save() {
        assert_eq!(together(Game::Giants, &[hats(&[12])], true).is_some(), GIANTS_SEEN);
    }

    #[test]
    fn the_other_games_are_not_known() {
        for game in [Game::SwapForce, Game::SuperChargers, Game::Imaginators] {
            assert_eq!(read(game, &slot(Game::TrapTeam, &[1])), None);
            assert_eq!(together(game, &[hats(&[1])], true), None);
        }
    }

    #[test]
    fn a_hat_in_any_slot_is_had_and_the_rest_are_missing_only_when_all_could_be_read() {
        let slots = [hats(&[1, 12]), hats(&[12, 45])];
        let sure = together(Game::Spyro, &slots, true).unwrap();
        assert_eq!(sure.has, hats(&[1, 12, 45]));
        assert_eq!(sure.lacks.len(), 42);
        assert!(!sure.lacks.contains(&1) && sure.lacks.contains(&2));

        let unsure = together(Game::Spyro, &slots, false).unwrap();
        assert_eq!((unsure.has, unsure.lacks), (sure.has, BTreeSet::new()));
        assert_eq!(together(Game::Spyro, &[], true), None, "never played");
    }

    #[test]
    fn a_hat_the_save_says_nothing_of_is_not_called_missing() {
        let giants = all_slots(Game::Giants, &[hats(&[])], true).unwrap();
        assert!(giants.lacks.contains(&93));
        assert!([47, 94, 95, 96, 97].iter().all(|hat| !giants.lacks.contains(hat)));
        let trap_team = together(Game::TrapTeam, &[hats(&[95])], true).unwrap();
        assert!(trap_team.has.contains(&95) && !trap_team.lacks.contains(&94));
        assert!(!trap_team.lacks.contains(&152), "SWAP Force's own");
        assert!(trap_team.lacks.contains(&230), "Trap Team's second Wizard Hat");
    }

    #[test]
    fn trap_teams_treasures_are_told_by_their_level() {
        let save = with_bits(Game::TrapTeam, &[56 + 1, 56 + 2, 56 + 3, 56 + 5, 56 + 21, 78 + 1]);
        assert_eq!(treasures(Game::TrapTeam, &save), Some(hats(&[314, 316, 300, 304, 327])));
        assert_eq!(all_treasures(Game::TrapTeam).len(), 21, "each level once");
    }

    #[test]
    fn trap_teams_trinkets_are_told_by_their_place() {
        let save = with_bits(Game::TrapTeam, &[468, 468 + 5, 468 + 32]);
        assert_eq!(trinkets(Game::TrapTeam, &save), Some(hats(&[0, 5, 32])));
        assert_eq!(all_trinkets(Game::TrapTeam).len(), 33);
    }

    #[test]
    fn what_lies_beside_the_trinkets_and_treasures_isnt_taken_for_them() {
        let save = with_bits(Game::TrapTeam, &[55, 100, 457, 467, 508]);
        assert_eq!(read(Game::TrapTeam, &save), Some(hats(&[253])));
        assert_eq!((trinkets(Game::TrapTeam, &save), treasures(Game::TrapTeam, &save)), (Some(hats(&[])), Some(hats(&[]))));
        let first_and_last = with_bits(Game::TrapTeam, &[57, 77, 468, 500]);
        assert_eq!(read(Game::TrapTeam, &first_and_last), Some(hats(&[])));
    }

    #[test]
    fn a_mark_where_the_game_has_nothing_takes_only_its_own_kind_away() {
        for (bits, trinket, treasure) in [
            (56, true, false),      // the first level has no treasure
            (78 + 4, true, false),  // on show and never found
            (468 + 33, false, true), // there are 33 trinkets
            (468 + 39, false, true),
        ] {
            let save = with_bits(Game::TrapTeam, &[bits]);
            assert!(read(Game::TrapTeam, &save).is_some(), "{bits}: the hats are still there");
            assert_eq!((trinkets(Game::TrapTeam, &save).is_some(), treasures(Game::TrapTeam, &save).is_some()), (trinket, treasure), "{bits}");
        }
    }

    #[test]
    fn the_parts_a_giants_ship_starts_with_are_not_finds() {
        let start = [40 + 16, 40 + 17, 40 + 18, 59 + 16, 59 + 17, 59 + 18];
        assert_eq!(treasures(Game::Giants, &with_bits(Game::Giants, &start)), Some(hats(&[])));
        let one = [&start[..], &[40 + 8]].concat();
        assert_eq!(treasures(Game::Giants, &with_bits(Game::Giants, &one)), Some(hats(&[8])));
        assert_eq!(treasures(Game::Giants, &with_bits(Game::Giants, &[40 + 8])), None, "without them it is laid out otherwise");
        let fitted = [&start[..], &[59 + 8]].concat();
        assert_eq!(treasures(Game::Giants, &with_bits(Game::Giants, &fitted)), None, "fitted and never found");
        assert_eq!(all_treasures(Game::Giants).is_empty(), !GIANTS_TREASURE_SEEN);
    }

    #[test]
    fn a_damaged_or_cut_off_save_has_no_finds_and_the_other_games_say_nothing() {
        let good = with_bits(Game::TrapTeam, &[57, 468]);
        for length in 0..good.len() {
            assert_eq!((trinkets(Game::TrapTeam, &good[..length]), treasures(Game::TrapTeam, &good[..length])), (None, None), "{length}");
        }
        let mut changed = good.clone();
        changed[60] ^= 1;
        assert_eq!((trinkets(Game::TrapTeam, &changed), treasures(Game::TrapTeam, &changed)), (None, None));
        for game in [Game::Spyro, Game::SwapForce, Game::SuperChargers, Game::Imaginators] {
            assert_eq!((trinkets(game, &good), treasures(game, &good)), (None, None), "{game:?}");
            assert!(all_trinkets(game).is_empty() && all_treasures(game).is_empty());
        }
        assert_eq!(trinkets(Game::Giants, &slot(Game::Giants, &[])), None, "it has none");
    }

    #[test]
    fn a_find_is_missing_only_when_every_slot_could_be_read() {
        let all = || hats(&[0, 1, 2]);
        let slots = [hats(&[1]), hats(&[])];
        assert_eq!(finds_together(all(), &slots, true), Some(Collected { has: hats(&[1]), lacks: hats(&[0, 2]) }));
        assert_eq!(finds_together(all(), &slots, false), Some(Collected { has: hats(&[1]), lacks: hats(&[]) }));
        assert_eq!(finds_together(all(), &[], true), None, "never played");
    }

    #[test]
    fn only_the_slots_are_taken_for_saves() {
        assert!(is_slot("E_SLOT_1") && is_slot("Save_Slot_4"));
        assert!(["E_HEADER", "Save_Header", "Save_Slot_5", "E_SLOT_", "Save_Slot_1.bak", "SAVEGAME.DAT"].iter().all(|file| !is_slot(file)));
    }

    #[test]
    fn a_slot_is_unused_only_when_it_holds_what_was_in_memory() {
        assert!(is_unused("E_SLOT_2", &[0x31; 1004]));
        assert!(!is_unused("Save_Slot_2", &[0x31; 1004]) && !is_unused("E_SLOT_2", &[0x31; 716]));
        let mut damaged = slot(Game::TrapTeam, &[11]);
        damaged[600] ^= 1;
        assert!(!is_unused("E_SLOT_2", &damaged), "played, and cut off while it was saved");
        damaged[..4].copy_from_slice(&[4, 4, 4, 0]);
        damaged[4..8].copy_from_slice(&[0x2E, 0, 2, 0]);
        assert!(!is_unused("E_SLOT_2", &damaged), "one far into the game");
        assert!(!is_unused("E_SLOT_2", &[0; 1004]) && !is_unused("E_SLOT_2", &[0xCD; 1004]));
    }
}
