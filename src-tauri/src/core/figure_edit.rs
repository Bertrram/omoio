//! Changing a Skylander the player has: its level, gold, path and upgrades,
//! when they ask for it (Bertram, 31 December 2026). This works on bytes and
//! gives new ones. Keeping a copy and writing the file is figure_change.rs.
//!
//! A change is written as a game writes a save, so a game can't tell it from
//! one. A Skylander's data is in two parts, each kept twice with a counter of
//! its own (`figure_data`): 112 bytes every game writes, and 64 that games
//! after Spyro's Adventure write when something in them changed. The newest of
//! the two is often in different areas, so each is found by itself. The new
//! one goes over the older of its pair with the counter one up. Everything
//! that isn't changed is carried over, and no block but those is touched.
//!
//! How that is done was held against 390 figure files the six games had
//! written: made again from the save before it, each one's last save came out
//! byte for byte (297 of 297 of the first part, 291 of 291 of the later, 31
//! December 2026). No changed figure had been in a game by then.
//!
//! Only what that covers can be changed. SuperChargers' own characters and
//! the Senseis wait until a played one has been tried. Traps, vehicles and
//! Creation Crystals keep their data another way and are never changed.

use super::figure_data::{
    cipher, crc16, decrypted, head_ok, id, newest, newest_later, progress, rest_ok, sector_end, state, Path, Progress, State, AREA_STARTS,
    BLOCK, LATER, LEVELS, PARTS, SIZE,
};
use super::figures::{self, Half};
use aes::cipher::BlockCipherEncrypt;
use serde::{Deserialize, Serialize};

/// The highest level any game goes to. Giants shows one above its own 15 as
/// 15, and Spyro's Adventure as 10 (core/loan.rs).
const MOST_LEVEL: u8 = LEVELS.len() as u8;

/// The most gold a figure holds. SkyReader's notes say the game rounds more
/// down to it, and a script of Trap Team's own tests for it (read 31 December
/// 2026).
const MOST_GOLD: u16 = 65_000;

/// What the player wants changed. What is `None` stays as it is.
#[derive(Debug, Default, Clone, Deserialize)]
pub struct Wanted {
    pub level: Option<u8>,
    pub gold: Option<u16>,
    pub path: Option<Path>,
    pub upgrades: Option<Bought>,
}

/// The upgrades it is to have, all of them, on the path it is to be on.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Bought {
    pub basic: Vec<bool>,
    pub path: Vec<bool>,
    pub soul_gem: bool,
}

/// How far a figure can be changed.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Limits {
    /// `None` for a swapper's bottom half, whose top keeps these.
    pub most_level: Option<u8>,
    pub most_gold: Option<u16>,
    /// `false` for one with upgrades SuperChargers keeps for the path not
    /// taken, or a Wow Pow. How a change of path moves those isn't known.
    pub can_change_path: bool,
}

/// Why a figure isn't changed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum No {
    /// Not a kind that can be changed.
    Kind,
    /// No game has written to it, so there is no save to go on from.
    New,
    /// What a game wrote can't be read whole.
    Unreadable,
    /// More than the figure can have, or upgrades that don't go together.
    Beyond,
}

/// A figure's newest save, read.
struct Save {
    at: usize,
    first: [u8; LATER.start],
    /// Where the newest later part is and its counter, also for one the
    /// first part says isn't there: a game that counts on from it wins over
    /// one that starts again.
    later_at: Option<(usize, u8)>,
    /// All zero when the first part says there is none.
    later: [u8; LATER.end - LATER.start],
    progress: Progress,
}

fn is_changeable(id: u16) -> bool {
    figures::kind(id) == figures::Kind::Character && figures::element(id).is_some() && matches!(id, 0..=599 | 1000..=3199)
}

fn read(figure: &[u8; SIZE]) -> Result<Save, No> {
    if !is_changeable(id(figure)) {
        return Err(No::Kind);
    }
    match state(figure) {
        State::Good => {}
        State::New => return Err(No::New),
        State::Loan => return Err(No::Kind),
        State::Foreign | State::Decrypted | State::Damaged => return Err(No::Unreadable),
    }
    let data = decrypted(figure);
    // A checksum that is off is made right by writing, so what it covers has
    // to be right before.
    let (at, area) = newest(&data, head_ok).filter(|(_, area)| rest_ok(area, false)).ok_or(No::Unreadable)?;
    let expected = area[0x16] & 1 == 1;
    let newest = newest_later(&data);
    let later = if expected { newest.ok_or(No::Unreadable)?.1 } else { [0; LATER.end - LATER.start] };
    let mut first = [0; LATER.start];
    first.copy_from_slice(&area[..LATER.start]);
    Ok(Save { at, first, later_at: newest.map(|(at, half)| (at, half[2])), later, progress: progress(figure).ok_or(No::Unreadable)? })
}

/// How far the figure can be changed, or why it can't.
pub fn limits(figure: &[u8; SIZE]) -> Result<Limits, No> {
    let save = read(figure)?;
    let keeps_level = figures::half(id(figure)) != Some(Half::Bottom);
    Ok(Limits {
        most_level: keeps_level.then_some(MOST_LEVEL),
        most_gold: keeps_level.then_some(MOST_GOLD),
        can_change_path: path_is_free(&save.progress),
    })
}

fn path_is_free(progress: &Progress) -> bool {
    progress.upgrades.as_ref().is_some_and(|bought| !bought.wow_pow && !bought.other_path.contains(&true))
}

/// The figure as a game would have saved it with what is `wanted`. The same
/// bytes when it is so already.
pub fn changed(figure: &[u8; SIZE], wanted: &Wanted) -> Result<[u8; SIZE], No> {
    let Save { at, mut first, later_at, later, progress: before } = read(figure)?;
    let id = id(figure);
    let mut now = before.clone();
    let mut new_later = later;
    let keeps_level = figures::half(id) != Some(Half::Bottom);
    if let Some(level) = wanted.level.filter(|&level| before.level != Some(level)) {
        let start = LEVELS.get(usize::from(level).wrapping_sub(1)).filter(|_| keeps_level).ok_or(No::Beyond)?;
        let (low, middle, high) = pieces(id, *start);
        first[..3].copy_from_slice(&low.to_le_bytes()[..3]);
        new_later[3..5].copy_from_slice(&middle.to_le_bytes());
        new_later[8..12].copy_from_slice(&high.to_le_bytes());
        (now.level, now.experience) = (Some(level), Some(*start));
    }
    if let Some(gold) = wanted.gold.filter(|&gold| before.gold != Some(gold)) {
        if !keeps_level || gold > MOST_GOLD {
            return Err(No::Beyond);
        }
        first[3..5].copy_from_slice(&gold.to_le_bytes());
        now.gold = Some(gold);
    }
    set_upgrades(&mut first, wanted, &before, &mut now)?;
    if now == before {
        return Ok(*figure);
    }

    let mut out = *figure;
    if new_later != later {
        // One that never had the later part gets it where SWAP Force put it:
        // in the second area, counted from 1.
        let (at, counter) = later_at.unwrap_or((0, 0));
        new_later[2] = counter.wrapping_add(1);
        seal_later(&mut new_later);
        put(&mut out, AREA_STARTS[1 - at], LATER.start, &new_later);
        first[0x16] |= 1;
    }
    first[9] = first[9].wrapping_add(1);
    seal_first(&mut first);
    put(&mut out, AREA_STARTS[1 - at], 0, &first);
    if progress(&out) != Some(now) {
        return Err(No::Unreadable);
    }
    Ok(out)
}

/// An experience as the three pieces it is kept in, which fill in order. A
/// full middle piece is 65,535 on the first two games' characters, as on the
/// figures lent for duels.
fn pieces(id: u16, experience: u32) -> (u32, u16, u32) {
    let low = experience.min(PARTS[0]);
    let middle = (experience - low).min(PARTS[1]);
    let high = experience - low - middle;
    let full = middle == PARTS[1] && id < 1000;
    (low, if full { u16::MAX } else { middle as u16 }, high)
}

/// Sets the bits of the path and the upgrades, and leaves those above them,
/// which count something else. No figure a game wrote has a path without all
/// its basic upgrades, or an upgrade of a path it isn't on.
fn set_upgrades(first: &mut [u8; LATER.start], wanted: &Wanted, before: &Progress, now: &mut Progress) -> Result<(), No> {
    let has = before.upgrades.as_ref().ok_or(No::Unreadable)?;
    let has = Bought { basic: has.basic.clone(), path: has.path.clone(), soul_gem: has.soul_gem };
    let bought = wanted.upgrades.clone().unwrap_or_else(|| has.clone());
    let path = wanted.path.or(before.path);
    if bought == has && path == before.path {
        return Ok(());
    }
    let fits = bought.basic.len() == has.basic.len() && bought.path.len() == has.path.len();
    let goes_together = if path.is_some() { !bought.basic.contains(&false) } else { !bought.path.contains(&true) };
    if !fits || !goes_together || (path != before.path && !path_is_free(before)) {
        return Err(No::Beyond);
    }
    let on_path = [path.is_some(), path == Some(Path::Right)];
    let all = on_path.iter().chain(&bought.basic).chain(&bought.path).chain([&bought.soul_gem]);
    let (mut bits, mut mask) = (0u16, 0u16);
    for (bit, &on) in all.enumerate() {
        mask |= 1 << bit;
        bits |= u16::from(on) << bit;
    }
    let kept = u16::from_le_bytes([first[0x10], first[0x11]]) & !mask;
    first[0x10..0x12].copy_from_slice(&(kept | bits).to_le_bytes());
    now.path = path;
    if let Some(upgrades) = &mut now.upgrades {
        (upgrades.basic, upgrades.path, upgrades.soul_gem) = (bought.basic, bought.path, bought.soul_gem);
    }
    Ok(())
}

/// Makes the first part's three checksums. The last covers the other two and
/// the counter, and is taken with fixed bytes where it is kept.
pub(super) fn seal_first(first: &mut [u8; LATER.start]) {
    let mut rest = [0u8; 0x30 + 224];
    rest[..0x30].copy_from_slice(&first[0x40..]);
    first[0xA..0xC].copy_from_slice(&crc16(&rest).to_le_bytes());
    let sum = crc16(&first[0x10..0x40]);
    first[0xC..0xE].copy_from_slice(&sum.to_le_bytes());
    first[0xE..0x10].copy_from_slice(&[0x05, 0x00]);
    let sum = crc16(&first[..0x10]);
    first[0xE..0x10].copy_from_slice(&sum.to_le_bytes());
}

/// Makes the later part's own checksum.
pub(super) fn seal_later(later: &mut [u8; LATER.end - LATER.start]) {
    later[..2].copy_from_slice(&[0x06, 0x01]);
    let sum = crc16(later);
    later[..2].copy_from_slice(&sum.to_le_bytes());
}

/// Encrypts `bytes` into the blocks of the area that starts at block `start`,
/// from the area's byte `from` on. Blocks of zeros too, as the games do: only
/// one that was never written is zero in the file.
pub(super) fn put(figure: &mut [u8; SIZE], start: usize, from: usize, bytes: &[u8]) {
    let blocks = (start..).filter(|&block| !sector_end(block)).skip(from / BLOCK);
    for (block, bytes) in blocks.zip(bytes.chunks_exact(BLOCK)) {
        let mut bytes: aes::Block = bytes.try_into().expect("a block is 16 bytes");
        cipher(figure, block).encrypt_block(&mut bytes);
        figure[block * BLOCK..(block + 1) * BLOCK].copy_from_slice(&bytes);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::figure_data::tests::{encrypted, made, one_played, played, trap, write_skylander};
    use crate::core::figure_data::AREA;
    use crate::core::{duel_draw::Side, loan};

    /// A Skylander as Trap Team leaves one: level 11, no path yet, two basic
    /// upgrades, a hat, a nickname, and the two bits above the upgrades that
    /// count something else.
    fn save() -> ([u8; AREA], [u8; 64]) {
        let (mut area, mut more) = played();
        area[0x10..0x12].copy_from_slice(&0b1100_0000_1100u16.to_le_bytes());
        more[6] = 0b0100_0000;
        (area, more)
    }

    fn saved(id: u16, (area, more): ([u8; AREA], [u8; 64])) -> [u8; SIZE] {
        let mut plain = made(id, 0);
        write_skylander(&mut plain, 8, 3, area, Some(more));
        encrypted(&plain)
    }

    fn all(basic: usize, path: usize) -> Option<Bought> {
        Some(Bought { basic: vec![true; basic], path: vec![true; path], soul_gem: true })
    }

    /// The blocks that differ.
    fn touched(before: &[u8; SIZE], after: &[u8; SIZE]) -> Vec<usize> {
        (0..64).filter(|&index| before[index * BLOCK..][..BLOCK] != after[index * BLOCK..][..BLOCK]).collect()
    }

    const FIRST_OF_FIRST: [usize; 7] = [8, 9, 10, 12, 13, 14, 16];
    const FIRST_OF_SECOND: [usize; 7] = [36, 37, 38, 40, 41, 42, 44];
    const LATER_OF_SECOND: [usize; 4] = [45, 46, 48, 49];

    #[test]
    fn it_is_what_the_game_would_have_saved() {
        let figure = saved(16, save());
        let wanted = Wanted { level: Some(20), gold: Some(65_000), path: Some(Path::Right), upgrades: all(4, 3) };
        let out = changed(&figure, &wanted).unwrap();

        // Written out by hand as a save of the game's, the counters one up.
        let (mut area, mut more) = save();
        area[..5].copy_from_slice(&[0xE8, 0x80, 0x00, 0xE8, 0xFD]);
        area[0x10..0x12].copy_from_slice(&0b1111_1111_1111u16.to_le_bytes());
        more[3..5].copy_from_slice(&[0xFF, 0xFF]);
        more[8..12].copy_from_slice(&101_000u32.to_le_bytes());
        let mut plain = decrypted(&figure);
        write_skylander(&mut plain, 36, 4, area, Some(more));
        assert_eq!(decrypted(&out), plain);

        let (before, after) = (progress(&figure).unwrap(), progress(&out).unwrap());
        assert_eq!((after.level, after.experience, after.gold), (Some(20), Some(197_500), Some(65_000)));
        assert_eq!(after.path, Some(Path::Right));
        assert_eq!((after.nickname, after.hat_id, after.seconds), (before.nickname, before.hat_id, before.seconds));
        assert_eq!((after.last_used, after.hero_points), (before.last_used, before.hero_points));
    }

    #[test]
    fn a_change_and_the_next_one_only_ever_take_the_older_save() {
        let figure = saved(16, save());
        let gold = |figure: &[u8; SIZE], gold| changed(figure, &Wanted { gold: Some(gold), ..Wanted::default() }).unwrap();
        let once = gold(&figure, 5);
        assert_eq!(touched(&figure, &once), FIRST_OF_SECOND, "gold is in the first part alone");
        let twice = gold(&once, 6);
        // A block that says what it said two saves ago comes out the same.
        let within = |blocks: Vec<usize>, all: &[usize]| blocks.contains(&all[0]) && blocks.iter().all(|block| all.contains(block));
        assert!(within(touched(&once, &twice), &FIRST_OF_FIRST));
        // The two parts are in different areas now, each found by its own.
        let level = changed(&once, &Wanted { level: Some(12), ..Wanted::default() }).unwrap();
        assert!(within(touched(&once, &level), &[&FIRST_OF_FIRST[..], &LATER_OF_SECOND].concat()));
        let read = progress(&level).unwrap();
        assert_eq!((read.level, read.gold, read.hat_id), (Some(12), Some(5), Some(12)));
        // Round past 255.
        let mut now = figure;
        for n in 0..300u16 {
            let before = now;
            now = gold(&now, 1000 + n);
            assert_eq!(progress(&now).unwrap().gold, Some(1000 + n));
            let area = if n % 2 == 0 { FIRST_OF_SECOND } else { FIRST_OF_FIRST };
            assert!(within(touched(&before, &now), &area));
        }
        assert_eq!(progress(&now).unwrap().level, Some(11));
    }

    #[test]
    fn a_block_of_zeros_is_encrypted_and_one_never_written_stays_zero() {
        let out = changed(&saved(16, save()), &Wanted { gold: Some(5), ..Wanted::default() }).unwrap();
        // The last block of the first part, zero in this save.
        assert_eq!(decrypted(&out)[44 * BLOCK..][..BLOCK], [0; BLOCK]);
        assert_ne!(out[44 * BLOCK..][..BLOCK], [0; BLOCK]);
        assert!(out[50 * BLOCK..].iter().all(|&byte| byte == 0));
    }

    #[test]
    fn every_level_reads_back_as_itself_and_starts_there() {
        for id in [16, 112, 450, 2004, 3004] {
            for level in 1..=20u8 {
                let out = changed(&saved(id, save()), &Wanted { level: Some(level), ..Wanted::default() }).unwrap();
                let read = progress(&out).unwrap();
                let start = if level == 11 { 51_132 } else { LEVELS[usize::from(level) - 1] };
                assert_eq!((read.level, read.experience), (Some(level), Some(start)), "{id} at {level}");
            }
        }
        assert_eq!(pieces(16, 42_700), (33_000, 9_700, 0));
        assert_eq!(pieces(16, 113_700), (33_000, 65_535, 17_200));
        assert_eq!(pieces(3004, 113_700), (33_000, 63_500, 17_200));
        assert_eq!(pieces(16, 0), (0, 0, 0));
    }

    #[test]
    fn what_isnt_asked_for_stays_to_the_last_point_of_experience() {
        let figure = saved(16, save());
        assert_eq!(changed(&figure, &Wanted::default()), Ok(figure));
        let same = Wanted { level: Some(11), gold: Some(728), ..Wanted::default() };
        assert_eq!(changed(&figure, &same), Ok(figure), "what it is already is no change");
        let richer = changed(&figure, &Wanted { level: Some(11), gold: Some(9), ..Wanted::default() }).unwrap();
        assert_eq!(progress(&richer).unwrap().experience, Some(51_132));
    }

    /// A figure only Spyro's Adventure has saved: no later part.
    #[test]
    fn the_later_part_is_made_only_when_something_goes_in_it() {
        let (mut area, _) = save();
        area[0x16] = 0;
        let mut plain = made(16, 0);
        write_skylander(&mut plain, 8, 3, area, None);
        let figure = encrypted(&plain);
        let low = changed(&figure, &Wanted { level: Some(9), gold: Some(1), ..Wanted::default() }).unwrap();
        assert_eq!(touched(&figure, &low), FIRST_OF_SECOND);
        assert_eq!(decrypted(&low)[37 * BLOCK + 6], 0, "it still says there is none");
        let high = changed(&figure, &Wanted { level: Some(14), ..Wanted::default() }).unwrap();
        assert_eq!(touched(&figure, &high), [&FIRST_OF_SECOND[..], &LATER_OF_SECOND].concat());
        assert_eq!(decrypted(&high)[45 * BLOCK + 2], 1);
        assert_eq!(progress(&high).unwrap().level, Some(14));

        // One left from before the figure was reset counts on, but nothing of
        // it comes back.
        let (_, mut old) = save();
        old[2] = 200;
        seal_later(&mut old);
        let mut reset = figure;
        put(&mut reset, 36, LATER.start, &old);
        assert_eq!(progress(&reset).unwrap().hat_id, None);
        let high = changed(&reset, &Wanted { level: Some(14), ..Wanted::default() }).unwrap();
        assert_eq!(decrypted(&high)[17 * BLOCK + 2], 201);
        let read = progress(&high).unwrap();
        assert_eq!((read.level, read.hat_id), (Some(14), None));
    }

    #[test]
    fn upgrades_go_together_as_the_games_have_them() {
        let figure = saved(16, save());
        let with = |path, basic: [bool; 4], on_path: [bool; 3]| {
            let upgrades = Some(Bought { basic: basic.to_vec(), path: on_path.to_vec(), soul_gem: false });
            changed(&figure, &Wanted { path, upgrades, ..Wanted::default() })
        };
        let bought = progress(&with(None, [false, true, false, true], [false; 3]).unwrap()).unwrap();
        assert_eq!((bought.path, bought.upgrades.unwrap().basic), (None, vec![false, true, false, true]));
        let read = progress(&with(Some(Path::Left), [true; 4], [true, false, true]).unwrap()).unwrap();
        assert_eq!((read.path, read.upgrades.unwrap().path), (Some(Path::Left), vec![true, false, true]));
        assert_eq!(with(Some(Path::Left), [true, true, true, false], [false; 3]), Err(No::Beyond), "a path before the basic ones");
        assert_eq!(with(None, [true; 4], [true, false, false]), Err(No::Beyond), "a path's without the path");
        let path = Some(Path::Left);
        assert_eq!(changed(&figure, &Wanted { path, ..Wanted::default() }), Err(No::Beyond), "it has two of the four");
        for (basic, on_path) in [(3, 2), (4, 2), (5, 3), (0, 0)] {
            assert_eq!(changed(&figure, &Wanted { path, upgrades: all(basic, on_path), ..Wanted::default() }), Err(No::Beyond));
        }
        // The bits above them, here and in the later part, count on.
        let out = with(Some(Path::Right), [true; 4], [false; 3]).unwrap();
        assert_eq!(u16::from_le_bytes([decrypted(&out)[37 * BLOCK], decrypted(&out)[37 * BLOCK + 1]]), 0b1100_0011_1111);
    }

    #[test]
    fn a_path_superchargers_has_more_of_stays() {
        for more_of in [0b0001, 0b0010, 0b1000] {
            let (mut area, mut more) = save();
            area[0x10..0x12].copy_from_slice(&0b0011_1101u16.to_le_bytes());
            more[6] = more_of;
            let figure = saved(16, (area, more));
            assert!(!limits(&figure).unwrap().can_change_path);
            assert_eq!(changed(&figure, &Wanted { path: Some(Path::Right), ..Wanted::default() }), Err(No::Beyond));
            // Its own path can still be bought.
            let out = changed(&figure, &Wanted { path: Some(Path::Left), upgrades: all(4, 3), ..Wanted::default() }).unwrap();
            let (before, after) = (progress(&figure).unwrap().upgrades.unwrap(), progress(&out).unwrap().upgrades.unwrap());
            assert_eq!((after.other_path, after.wow_pow), (before.other_path, before.wow_pow));
        }
    }

    #[test]
    fn a_swappers_bottom_has_upgrades_only() {
        let (mut area, more) = save();
        area[0x10..0x12].copy_from_slice(&0b1000_0001_1100u16.to_le_bytes());
        let bottom = saved(1004, (area, more));
        assert_eq!(limits(&bottom), Ok(Limits { most_level: None, most_gold: None, can_change_path: true }));
        assert_eq!(changed(&bottom, &Wanted { level: Some(5), ..Wanted::default() }), Err(No::Beyond));
        assert_eq!(changed(&bottom, &Wanted { gold: Some(5), ..Wanted::default() }), Err(No::Beyond));
        let out = changed(&bottom, &Wanted { path: Some(Path::Right), upgrades: all(3, 2), ..Wanted::default() }).unwrap();
        assert_eq!(u16::from_le_bytes([decrypted(&out)[37 * BLOCK], decrypted(&out)[37 * BLOCK + 1]]), 0b1000_1111_1111);
        let top = saved(2004, (area, more));
        assert_eq!(limits(&top), Ok(Limits { most_level: Some(20), most_gold: Some(65_000), can_change_path: true }));
    }

    #[test]
    fn nothing_beyond_what_a_figure_holds() {
        let figure = saved(16, save());
        for level in [0, 21, 255] {
            assert_eq!(changed(&figure, &Wanted { level: Some(level), ..Wanted::default() }), Err(No::Beyond));
        }
        assert_eq!(changed(&figure, &Wanted { gold: Some(65_001), ..Wanted::default() }), Err(No::Beyond));
    }

    #[test]
    fn only_the_kinds_that_are_known_are_changed() {
        // SuperChargers' own, a Sensei, a crystal, a vehicle, a trophy, an
        // item, a level piece and one with no element here.
        for id in [3400, 601, 680, 3224, 3500, 200, 300, 28 + 600, 599] {
            assert_eq!(limits(&one_played(id)), Err(No::Kind), "{id}");
            assert_eq!(changed(&one_played(id), &Wanted { gold: Some(1), ..Wanted::default() }), Err(No::Kind), "{id}");
        }
        assert_eq!(limits(&trap(211, 0x3000, 16, false, false)), Err(No::Kind));
        assert_eq!(limits(&made(16, 0)), Err(No::New));
        for file in loan::files(2014, Path::Left, &[7; 32], 1, 0, Side::Host) {
            assert_eq!(limits(&file), Err(No::Kind), "one lent for a duel");
        }
    }

    #[test]
    fn a_damaged_figure_isnt_changed_and_one_good_save_is_enough() {
        let gold = Wanted { gold: Some(5), ..Wanted::default() };
        let figure = saved(16, save());
        // Any block of the only save: its head, its upgrades, its name, the
        // part only the third checksum covers, and the later part.
        for block in [8, 9, 10, 12, 13, 14, 16, 17, 18, 20, 21] {
            let mut off = figure;
            off[block * BLOCK + 3] ^= 0x10;
            assert_eq!(changed(&off, &gold), Err(No::Unreadable), "block {block}");
            assert_eq!(limits(&off), Err(No::Unreadable), "block {block}");
            // With the newest broken, the change goes on from the one before,
            // and over the broken one.
            let twice = changed(&figure, &Wanted { level: Some(3), gold: Some(4), ..Wanted::default() }).unwrap();
            let mut off = twice;
            let newest = if block < 17 { block + 28 } else { continue };
            off[newest * BLOCK + 3] ^= 0x10;
            match changed(&off, &gold) {
                Ok(out) => assert_eq!(progress(&out).unwrap().gold, Some(5), "block {newest}"),
                Err(why) => assert_eq!((why, newest >= 41), (No::Unreadable, true), "block {newest}"),
            }
        }
        assert_eq!(changed(&decrypted(&figure), &gold), Err(No::Unreadable));
        let mut cut = figure;
        cut[SIZE / 4..].fill(0);
        assert_eq!(changed(&cut, &gold), Err(No::Unreadable));
    }

    /// A file anybody made can hold anything under checksums that come out
    /// right. Whatever is in it, a change is what was asked for and no more,
    /// or none.
    #[test]
    fn whatever_a_file_holds_a_change_is_only_what_was_asked_for() {
        let mut seed = 1u64;
        let mut any = move || {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            seed as u8
        };
        let mut made_it = 0;
        for id in [0, 16, 112, 450, 542, 1004, 2004, 3004].repeat(150) {
            let mut figure = made(id, u16::from_le_bytes([any(), any()]));
            for start in AREA_STARTS {
                let mut first = [0u8; LATER.start].map(|_| any());
                let mut later = [0u8; LATER.end - LATER.start].map(|_| any());
                seal_first(&mut first);
                seal_later(&mut later);
                put(&mut figure, start, 0, &first);
                put(&mut figure, start, LATER.start, &later);
            }
            let Some(before) = progress(&figure) else { panic!("its checksums are right") };
            let level = (any() % 3 > 0).then(|| any() % 22);
            let gold = (any() % 3 > 0).then(|| u16::from_le_bytes([any(), any()]));
            let path = [None, Some(Path::Left), Some(Path::Right)][usize::from(any() % 3)];
            let has = before.upgrades.clone().unwrap();
            let upgrades = (any() % 2 > 0).then(|| Bought {
                basic: has.basic.iter().map(|_| any() % 8 > 0).collect(),
                path: has.path.iter().map(|_| any() % 2 > 0).collect(),
                soul_gem: any() % 2 > 0,
            });
            let wanted = Wanted { level, gold, path, upgrades };
            let Ok(out) = changed(&figure, &wanted) else { continue };
            made_it += 1;
            let after = progress(&out).unwrap();
            assert_eq!(after.level, level.or(before.level), "{wanted:?}");
            assert_eq!(after.gold, gold.or(before.gold), "{wanted:?}");
            assert_eq!(after.path, path.or(before.path), "{wanted:?}");
            assert_eq!((after.nickname, after.hat_id, after.seconds), (before.nickname, before.hat_id, before.seconds));
            assert_eq!((after.last_used, after.hero_points), (before.last_used, before.hero_points));
            assert_eq!((state(&out), limits(&out).is_ok()), (State::Good, true));
            let one_save = |blocks: &[usize]| blocks.iter().all(|block| *block < 36) || blocks.iter().all(|block| *block >= 36);
            let (first, later): (Vec<_>, Vec<_>) = touched(&figure, &out).into_iter().partition(|block| [&FIRST_OF_FIRST[..], &FIRST_OF_SECOND].concat().contains(block));
            assert!(one_save(&first) && one_save(&later), "the save before is still there");
            assert!(later.iter().all(|block| [17, 18, 20, 21, 45, 46, 48, 49].contains(block)));
        }
        assert!(made_it > 200, "{made_it}");
    }
}
