//! What a figure's own data says, read from the file the game wrote to it.
//! A figure is 64 blocks of 16 bytes. The first eight blocks and the last
//! block of each sector of four are plain; every other block the game has
//! written is encrypted with AES-128, under a key made with MD5 from the
//! figure's first two blocks, the block's number and a fixed sentence of
//! Activision's. Omoio decrypts only a copy in memory: a trap, for the
//! villain it holds, and a Skylander or Creation Crystal, for how far it has
//! come (`progress`; Bertram allowed reading every figure on 22 December
//! 2026). Nothing here writes data to a figure a game has written to: what a
//! player asks to have changed is written in core/figure_edit.rs (Bertram,
//! 31 December 2026). `with_variant` puts the game's own variant on a figure
//! no game has written to yet. A duel's loan figures, files of Omoio's own,
//! are made in core/loan.rs.
//!
//! The game keeps its data twice, in two areas it writes in turn, so a
//! figure is never left half written. An area is the 21 data blocks of seven
//! sectors (blocks 8 to 35, and 36 to 63): 336 bytes once each sector's last
//! block is left out. Its first 16 bytes carry a counter and checksums: one
//! over those 16 bytes and one over the next 48, on every kind of figure. A
//! checksum only comes out right when the blocks were decrypted with the
//! right key, which is how a decryption is known to be correct.
//!
//! A trap keeps the villain it holds in its area, as the Modified_SkyEditGUI
//! trap editor documents it: byte 16 is the villain's number (0 when it is
//! empty), byte 17 whether it is evolved, and bytes 0 and 7 whether it is
//! the villain's variant form. A third checksum covers the rest of a trap's
//! area, where it keeps the villains it held before; a character's covers
//! less. The villain itself sits under the second, so it is read from the
//! area the game wrote last whether or not the third comes out right.
//!
//! What a Skylander keeps is described by several independent readers, which
//! agree on what is used here: NefariousTechSupport's Runes, SkyReader,
//! Dolphin's SkylanderFigure.cpp, the SkylanderEditor, SkanderNET and
//! Arkeyan-Launcher (all read 22 December 2026, for the facts only). Later
//! games added a second pair of areas for what the first had no room for:
//! the experience past level 10, more upgrades and the hats since Giants.
//! It has a counter and a checksum of its own, so its newest half is chosen
//! on its own. It sits where a first area's bytes 112 to 175 would be, past
//! what a Skylander's third checksum covers.

use super::figures::{self, Half, Kind};
use super::hats;
use super::loan;
use aes::cipher::{BlockCipherDecrypt, KeyInit};
use aes::Aes128;
use md5::{Digest, Md5};
use serde::Serialize;

pub const SIZE: usize = 1024;
pub(super) const BLOCK: usize = 16;
pub(super) const AREA: usize = 21 * BLOCK;

/// The sentence every key is made with, with a space before and after.
const SENTENCE: &[u8; 0x35] = b" Copyright (C) 2010 Activision. All Rights Reserved. ";

/// The block each area starts at.
pub(super) const AREA_STARTS: [usize; 2] = [8, 36];

/// The figure's id, which says what it is, and its variant.
pub fn id(figure: &[u8; SIZE]) -> u16 {
    u16::from_le_bytes([figure[0x10], figure[0x11]])
}

pub fn variant(figure: &[u8; SIZE]) -> u16 {
    u16::from_le_bytes([figure[0x1C], figure[0x1D]])
}

/// Whether block `index` is a sector's last, which holds the tag's keys.
pub(super) fn sector_end(index: usize) -> bool {
    index % 4 == 3
}

/// Whether `now` is `before` as a game has written to it since: what a game
/// never writes, the first two blocks and the last of each sector, is the
/// same.
pub fn is_version_of(now: &[u8; SIZE], before: &[u8; SIZE]) -> bool {
    let blocks = now.chunks_exact(BLOCK).zip(before.chunks_exact(BLOCK)).enumerate();
    blocks.filter(|(index, _)| *index < 2 || sector_end(*index)).all(|(_, (now, before))| now == before)
}

/// The cipher of block `index`, under the key its figure's first two blocks
/// make.
pub(super) fn cipher(figure: &[u8; SIZE], index: usize) -> Aes128 {
    let mut seed = [0u8; 0x56];
    seed[..0x20].copy_from_slice(&figure[..0x20]);
    seed[0x20] = index as u8;
    seed[0x21..].copy_from_slice(SENTENCE);
    Aes128::new(&Md5::digest(seed))
}

/// A copy of the figure with every encrypted block decrypted. Blocks no game
/// has written are all zero and stay so.
pub fn decrypted(figure: &[u8; SIZE]) -> [u8; SIZE] {
    let mut out = *figure;
    for (index, block) in out.chunks_exact_mut(BLOCK).enumerate() {
        if index < 8 || sector_end(index) || block.iter().all(|&byte| byte == 0) {
            continue;
        }
        let block: &mut aes::Block = block.try_into().expect("a block is 16 bytes");
        cipher(figure, index).decrypt_block(block);
    }
    out
}

/// CRC-16 as the game checks its data: CCITT's, starting from 0xFFFF.
pub fn crc16(data: &[u8]) -> u16 {
    let mut crc = 0xFFFFu16;
    for &byte in data {
        crc ^= u16::from(byte) << 8;
        for _ in 0..8 {
            crc = if crc & 0x8000 != 0 { (crc << 1) ^ 0x1021 } else { crc << 1 };
        }
    }
    crc
}

/// Whether the figure's own number checks out: a checksum over its first 30
/// bytes, kept in the next two. The emulator writes it when it makes the
/// figure, so this holds for every figure, written to or not.
pub fn number_ok(figure: &[u8; SIZE]) -> bool {
    crc16(&figure[..0x1E]) == u16::from_le_bytes([figure[0x1E], figure[0x1F]])
}

/// Whether no game has written to the figure: every data block is still zero.
pub fn is_new(figure: &[u8; SIZE]) -> bool {
    figure
        .chunks_exact(BLOCK)
        .enumerate()
        .filter(|&(index, _)| index >= 8 && !sector_end(index))
        .all(|(_, block)| block.iter().all(|&byte| byte == 0))
}

/// The figure with `variant` in place of its own, and the checksum after it
/// made again: bytes 0x1C to 0x1F, nothing else. Only for a figure no game
/// has written to, every data block still zero. Each data block's key is
/// made from the first two blocks, the variant among them, so a block the
/// game wrote would no longer read; `None` then, and for a file whose own
/// number doesn't check out. Nothing is decrypted.
pub fn with_variant(figure: &[u8; SIZE], variant: u16) -> Option<[u8; SIZE]> {
    if !is_new(figure) || !number_ok(figure) {
        return None;
    }
    let mut out = *figure;
    out[0x1C..0x1E].copy_from_slice(&variant.to_le_bytes());
    let crc = crc16(&out[..0x1E]);
    out[0x1E..0x20].copy_from_slice(&crc.to_le_bytes());
    Some(out)
}

/// An area's 336 bytes: its blocks in order, each sector's last left out.
fn area(data: &[u8; SIZE], first: usize) -> [u8; AREA] {
    let mut out = [0u8; AREA];
    for (n, block) in (first..).filter(|&b| !sector_end(b)).take(AREA / BLOCK).enumerate() {
        out[n * BLOCK..(n + 1) * BLOCK].copy_from_slice(&data[block * BLOCK..(block + 1) * BLOCK]);
    }
    out
}

fn kept(area: &[u8; AREA], at: usize) -> u16 {
    u16::from_le_bytes([area[at], area[at + 1]])
}

/// Whether each checksum of a trap's area comes out right: over its first 16
/// bytes, taken with 05 00 where it is kept, over the next 48, and over the
/// villains it held before.
fn checks(area: &[u8; AREA]) -> [bool; 3] {
    let mut head = [0u8; BLOCK];
    head.copy_from_slice(&area[..BLOCK]);
    head[0xE..].copy_from_slice(&[0x05, 0x00]);
    [
        kept(area, 0xE) == crc16(&head),
        kept(area, 0xC) == crc16(&area[16..64]),
        kept(area, 0xA) == crc16(&area[64..]),
    ]
}

/// Whether an area's first 64 bytes are as the game wrote them, which every
/// kind of figure checks.
pub(super) fn head_ok(area: &[u8; AREA]) -> bool {
    let [head, next, _] = checks(area);
    area[..BLOCK].iter().any(|&byte| byte != 0) && head && next
}

/// The area the game wrote last, of those that pass `ok`. `None` for a
/// figure no game has written to, or one that doesn't decrypt.
fn current(data: &[u8; SIZE], ok: fn(&[u8; AREA]) -> bool) -> Option<[u8; AREA]> {
    newest(data, ok).map(|(_, area)| area)
}

/// `current`, with which of the two areas it is.
pub(super) fn newest(data: &[u8; SIZE], ok: fn(&[u8; AREA]) -> bool) -> Option<(usize, [u8; AREA])> {
    let [first, second] = AREA_STARTS.map(|start| area(data, start));
    match (ok(&first), ok(&second)) {
        // Each write takes the other area's counter plus one.
        (true, true) if second[9] == first[9].wrapping_add(1) => Some((1, second)),
        (true, _) => Some((0, first)),
        (false, true) => Some((1, second)),
        (false, false) => None,
    }
}

/// Whether anything a game wrote to the figure can be read, which holds for
/// every kind once a game has.
pub fn is_written(figure: &[u8; SIZE]) -> bool {
    current(&decrypted(figure), head_ok).is_some()
}

/// What a whole file of a figure's size is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    /// No Skylanders figure, or its first two blocks are damaged. The keys are
    /// made from them, so the rest can't be read either.
    Foreign,
    /// Lent for a duel (core/loan.rs).
    Loan,
    /// No game has written to it.
    New,
    /// What a game wrote last can be read. One good area of the two is
    /// enough, as it is for the games.
    Good,
    /// A copy some other program has decrypted, which no game reads.
    Decrypted,
    Damaged,
}

/// The blocks Imaginators' real figures carry a signature in, which is there
/// from the factory and not encrypted.
const SIGNATURE: [usize; 2] = [34, 62];

/// Tells what a file is from what it holds. The serial number's own check
/// byte isn't asked for: an older Cemu made figures without it.
pub fn state(figure: &[u8; SIZE]) -> State {
    // The byte after the id is set on Activision's other toys only.
    if !number_ok(figure) || figure[0x13] != 0 {
        return State::Foreign;
    }
    if loan::is_loan(figure) {
        return State::Loan;
    }
    let data = |index: usize| index >= 8 && !sector_end(index) && !SIGNATURE.contains(&index);
    let mut blocks = figure.chunks_exact(BLOCK).enumerate().filter(|&(index, _)| data(index));
    if blocks.all(|(_, block)| block.iter().all(|&byte| byte == 0)) {
        State::New
    } else if is_written(figure) {
        State::Good
    } else if current(figure, head_ok).is_some() {
        State::Decrypted
    } else {
        State::Damaged
    }
}

/// Trap Team's traps: one id to an element, and 220 for Kaos's own.
pub fn is_trap(id: u16) -> bool {
    (210..=220).contains(&id)
}

/// What a trap holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Trapped {
    /// The villain's number in the game's own files, 1001 to 1046.
    pub villain: u16,
    /// Its variant form, such as Outlaw Brawl and Chain.
    pub variant: bool,
    pub evolved: bool,
}

/// The villain a trap holds, from the data the game wrote to it. `None`
/// when it holds none, has never been played, or isn't a trap.
pub fn trapped(figure: &[u8; SIZE]) -> Option<Trapped> {
    if !is_trap(id(figure)) {
        return None;
    }
    let data = decrypted(figure);
    let area = current(&data, head_ok)?;
    (area[16] != 0).then(|| Trapped {
        villain: 1000 + u16::from(area[16]),
        variant: area[0] == 1 && area[7] == area[16],
        evolved: area[17] == 1,
    })
}

/// Whether a trap is known to hold no villain: no game has written to it, or
/// everything a game wrote reads and names none. Stricter than `trapped`
/// giving `None`, which one that doesn't read does too: a write a game never
/// finished may be the one with the villain.
pub fn is_empty_trap(figure: &[u8; SIZE]) -> bool {
    let data = decrypted(figure);
    let empty = |start| {
        let area = area(&data, start);
        area.iter().all(|&byte| byte == 0) || (head_ok(&area) && area[16] == 0)
    };
    is_trap(id(figure)) && number_ok(figure) && AREA_STARTS.into_iter().all(empty)
}

/// What each area of a trap says, for the log: its counter, its three
/// checksums and its villain's number, whether or not they come out right. A
/// villain in an area that fails is a save the game never finished.
pub fn trap_in_log(figure: &[u8; SIZE]) -> String {
    let data = decrypted(figure);
    AREA_STARTS
        .map(|start| {
            let area = area(&data, start);
            if area.iter().all(|&byte| byte == 0) {
                return "never written".to_string();
            }
            let sums = checks(&area).map(|ok| if ok { "ok" } else { "wrong" }).join(" ");
            format!("counter {}, checksums {sums}, villain {}", area[9], area[16])
        })
        .join("; ")
}

/// How far a Skylander has come, from the data the game wrote to it. Each
/// value is there only when the checksum over it passed.
#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize)]
pub struct Progress {
    /// The time it has been played in all, as the game counts it. Checked
    /// against a file kept from an earlier session: it had grown by the
    /// time the figure was on the portal.
    pub seconds: Option<u32>,
    pub level: Option<u8>,
    pub experience: Option<u32>,
    pub gold: Option<u16>,
    pub path: Option<Path>,
    pub upgrades: Option<Upgrades>,
    pub nickname: Option<String>,
    pub hat: Option<String>,
    /// The hat's number, also for one with no name here.
    pub hat_id: Option<u16>,
    /// The trinket it wears, by Trap Team's own number, from 0.
    pub trinket_id: Option<u8>,
    pub hero_points: Option<u16>,
    /// The day it was last put on a portal, as year, month and day.
    pub last_used: Option<[u16; 3]>,
}

/// Which of its two upgrade paths it took. No public source ties a path's
/// name to this bit, so it goes by the side it is shown on in the game.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Path {
    Left,
    Right,
}

/// The upgrades it can buy, each bought or not. A swapper's halves have
/// three and two where any other Skylander has four and three.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Upgrades {
    pub basic: Vec<bool>,
    pub path: Vec<bool>,
    pub soul_gem: bool,
    /// Bought since SuperChargers, which keeps the path not taken as well.
    pub other_path: Vec<bool>,
    /// The Wow Pow, or a Sensei's Sky-Chi.
    pub wow_pow: bool,
}

/// The experience each level starts at, from level 1. Spyro's Adventure
/// stops at level 10, Giants at 15 and SWAP Force and those after it at 20.
pub(super) const LEVELS: [u32; 20] = [
    0, 1000, 2200, 3800, 6000, 9000, 13000, 18200, 24800, 33000, 42700, 53900, 66600, 80800, 96500, 113700, 132400,
    152600, 174300, 197500,
];

/// The most each of the experience's three parts counts for: levels 1 to
/// 10, 11 to 15 and 16 to 20.
pub(super) const PARTS: [u32; 3] = [33000, 63500, 101000];

/// Where the second pair's areas sit in the first's, and their size.
pub(super) const LATER: std::ops::Range<usize> = 0x70..0xB0;

/// How many trinkets Trap Team has. No other game has any.
pub const TRINKETS: u8 = 33;

/// Whether bytes 64 to 111 are as the game wrote them: the checksum over
/// them goes on over 224 zero bytes. A crystal's covers 256 real ones.
pub(super) fn rest_ok(area: &[u8; AREA], crystal: bool) -> bool {
    let sum = if crystal {
        crc16(&area[64..64 + 0x100])
    } else {
        let mut rest = [0u8; 0x30 + 224];
        rest[..0x30].copy_from_slice(&area[64..64 + 0x30]);
        crc16(&rest)
    };
    kept(area, 0xA) == sum
}

/// The newest of the second pair that passes its checksum, which is taken
/// with 06 01 where it is kept.
fn later(data: &[u8; SIZE]) -> Option<[u8; 64]> {
    newest_later(data).map(|(_, half)| half)
}

/// `later`, with which of the two areas it is in.
pub(super) fn newest_later(data: &[u8; SIZE]) -> Option<(usize, [u8; 64])> {
    let [first, second] = AREA_STARTS.map(|start| {
        let mut half = [0u8; 64];
        half.copy_from_slice(&area(data, start)[LATER]);
        let mut checked = half;
        checked[..2].copy_from_slice(&[0x06, 0x01]);
        (u16::from_le_bytes([half[0], half[1]]) == crc16(&checked)).then_some(half)
    });
    match (first, second) {
        (Some(first), Some(second)) if second[2] == first[2].wrapping_add(1) => Some((1, second)),
        (Some(first), _) => Some((0, first)),
        (None, second) => second.map(|second| (1, second)),
    }
}

/// A name's characters up to the first zero, if it is one that can be shown.
fn name(characters: impl Iterator<Item = u16>) -> Option<String> {
    let units: Vec<u16> = characters.take_while(|&unit| unit != 0).collect();
    let name = String::from_utf16(&units).ok()?.trim().to_string();
    (!name.is_empty() && !name.chars().any(char::is_control)).then_some(name)
}

/// How far a Skylander has come, or an Imaginator in its Creation Crystal.
/// `None` for one no game has written to, one that doesn't decrypt, and any
/// other kind of figure.
///
/// A crystal says less: its experience and upgrades are kept another way,
/// which only one source describes, and there was no crystal to prove it on.
pub fn progress(figure: &[u8; SIZE]) -> Option<Progress> {
    let kind = figures::kind(id(figure));
    if !matches!(kind, Kind::Character | Kind::Crystal) || !number_ok(figure) {
        return None;
    }
    let data = decrypted(figure);
    let area = current(&data, head_ok)?;
    let crystal = kind == Kind::Crystal;
    let half = figures::half(id(figure));
    let mut found = Progress::default();
    // The games write a bottom's gold, time and day only now and then, so
    // they are left to its top.
    if half != Some(Half::Bottom) {
        found.seconds = Some(u32::from_le_bytes([area[5], area[6], area[7], area[8]]));
        found.gold = Some(kept(&area, 3));
    }
    if half != Some(Half::Bottom) && rest_ok(&area, crystal) {
        let [day, month] = [area[0x42], area[0x43]].map(u16::from);
        let year = kept(&area, 0x44);
        // Never set, or set by a console whose clock was not.
        if (2011..2100).contains(&year) && (1..=12).contains(&month) && (1..=31).contains(&day) {
            found.last_used = Some([year, month, day]);
        }
    }
    if crystal {
        found.nickname = name(area[0x20..0x40].iter().map(|&byte| u16::from(byte)));
        return Some(found);
    }
    found.nickname = name(area[0x20..0x40].chunks_exact(2).map(|pair| u16::from_le_bytes([pair[0], pair[1]])));
    if rest_ok(&area, false) {
        found.hero_points = Some(kept(&area, 0x4A)).filter(|&points| points > 0);
    }

    // Whether a later game has written the second pair, and it, when it
    // passes. One that should be there and doesn't pass hides what it has a
    // part in, rather than showing it short.
    let expected = area[0x16] & 1 == 1;
    let second = if expected { later(&data) } else { None };
    let whole = !expected || second.is_some();
    let second = second.unwrap_or([0; 64]);

    if half != Some(Half::Bottom) {
        let parts = [
            u32::from_le_bytes([area[0], area[1], area[2], 0]),
            u32::from(u16::from_le_bytes([second[3], second[4]])),
            u32::from_le_bytes([second[8], second[9], second[10], second[11]]),
        ];
        // The later parts only fill once the first is full.
        if whole || parts[0] < PARTS[0] {
            let experience = parts.iter().zip(PARTS).map(|(&part, most)| part.min(most)).sum();
            found.experience = Some(experience);
            found.level = Some(LEVELS.iter().filter(|&&start| start <= experience).count() as u8);
        }
    }

    // Each game's hats have a place of their own and the games read them in
    // different orders, so only a figure with one hat has one to show.
    let worn = [kept(&area, 0x14), u16::from(second[5]), u16::from(second[12]), match second[14] {
        0 => 0,
        hat => 256 + u16::from(hat),
    }];
    if whole {
        let mut worn = worn.into_iter().filter(|&hat| hat != 0);
        found.hat_id = worn.next().filter(|_| worn.next().is_none());
        found.hat = found.hat_id.and_then(hats::name).map(str::to_string);
        // Kept as the number plus one, with 0 for none.
        found.trinket_id = second[13].checked_sub(1).filter(|&trinket| trinket < TRINKETS);
    }

    let bits = kept(&area, 0x10);
    let more = second[6];
    let bought = |bits: u16, from: usize, count: usize| (from..from + count).map(|bit| bits >> bit & 1 == 1).collect();
    found.path = (bits & 1 == 1).then_some(if bits & 2 == 0 { Path::Left } else { Path::Right });
    found.upgrades = Some(match half {
        Some(_) => Upgrades {
            basic: bought(bits, 2, 3),
            path: bought(bits, 5, 2),
            soul_gem: bits >> 7 & 1 == 1,
            other_path: Vec::new(),
            wow_pow: false,
        },
        None => Upgrades {
            basic: bought(bits, 2, 4),
            path: bought(bits, 6, 3),
            soul_gem: bits >> 9 & 1 == 1,
            other_path: bought(more.into(), 1, 3),
            wow_pow: more & 1 == 1,
        },
    });
    Some(found)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use aes::cipher::BlockCipherEncrypt;

    /// The game's side, for the tests only: encrypts what the game would
    /// have written. A block of zeros stays so here, which it doesn't in a
    /// save (core/figure_edit.rs, `put`).
    pub(crate) fn encrypted(plain: &[u8; SIZE]) -> [u8; SIZE] {
        let mut seed = [0u8; 0x56];
        seed[..0x20].copy_from_slice(&plain[..0x20]);
        seed[0x21..].copy_from_slice(SENTENCE);
        let mut out = *plain;
        for (index, block) in out.chunks_exact_mut(BLOCK).enumerate() {
            if index < 8 || sector_end(index) || block.iter().all(|&byte| byte == 0) {
                continue;
            }
            seed[0x20] = index as u8;
            let cipher = Aes128::new(&Md5::digest(seed));
            cipher.encrypt_block(block.try_into().unwrap());
        }
        out
    }

    /// A new figure, as the emulator makes it: its number and checksum.
    pub(crate) fn made(id: u16, variant: u16) -> [u8; SIZE] {
        let mut figure = [0u8; SIZE];
        figure[..4].copy_from_slice(&[0x12, 0x34, 0x56, 0x78]);
        figure[0x10..0x12].copy_from_slice(&id.to_le_bytes());
        figure[0x1C..0x1E].copy_from_slice(&variant.to_le_bytes());
        let crc = crc16(&figure[..0x1E]);
        figure[0x1E..0x20].copy_from_slice(&crc.to_le_bytes());
        figure
    }

    /// Writes an area as the game would: its counter, its three checksums,
    /// and its bytes into the blocks from `first`, skipping each sector's
    /// last.
    pub(crate) fn write(figure: &mut [u8; SIZE], first: usize, counter: u8, mut area: [u8; AREA]) {
        area[9] = counter;
        let crc = crc16(&area[64..]);
        area[0xA..0xC].copy_from_slice(&crc.to_le_bytes());
        let crc = crc16(&area[16..64]);
        area[0xC..0xE].copy_from_slice(&crc.to_le_bytes());
        area[0xE..0x10].copy_from_slice(&[0x05, 0x00]);
        let crc = crc16(&area[..BLOCK]);
        area[0xE..0x10].copy_from_slice(&crc.to_le_bytes());
        for (n, block) in (first..).filter(|&b| !sector_end(b)).take(AREA / BLOCK).enumerate() {
            figure[block * BLOCK..(block + 1) * BLOCK].copy_from_slice(&area[n * BLOCK..(n + 1) * BLOCK]);
        }
    }

    fn some_data(fill: u8) -> [u8; AREA] {
        let mut area = [0u8; AREA];
        area[3] = 0x2A;
        area[20..24].copy_from_slice(&[1, 2, 3, fill]);
        area[200] = fill;
        area
    }

    #[test]
    fn the_checksum_is_ccitts() {
        assert_eq!(crc16(b"123456789"), 0x29B1);
    }

    #[test]
    fn a_new_figure_gets_the_variant_and_a_checksum_that_checks_out() {
        let figure = made(3302, 0x0000);
        let fixed = with_variant(&figure, 0x2206).expect("a new figure");
        assert_eq!((id(&fixed), variant(&fixed)), (3302, 0x2206));
        assert!(number_ok(&fixed));
        assert_eq!(fixed, made(3302, 0x2206), "as the emulator makes it with the right variant");
        assert_eq!(fixed[0x20..], figure[0x20..], "nothing after the checksum changes");
    }

    #[test]
    fn what_a_file_is_is_told_from_what_it_holds() {
        let new = made(16, 0);
        assert_eq!(state(&new), State::New);
        let good = one_played(16);
        assert_eq!(state(&good), State::Good);
        assert_eq!(state(&decrypted(&good)), State::Decrypted);
        assert_eq!(state(&loan::vehicle(3224, &[7; 32], 1, 0)), State::Loan);
        // One bit wrong anywhere in the first two blocks.
        for bit in 0..256 {
            let mut off = good;
            off[bit / 8] ^= 1 << (bit % 8);
            assert_eq!(state(&off), State::Foreign, "bit {bit}");
        }
        let mut other_toy = new;
        other_toy[0x13] = 1;
        let sum = crc16(&other_toy[..0x1E]);
        other_toy[0x1E..0x20].copy_from_slice(&sum.to_le_bytes());
        assert_eq!(state(&other_toy), State::Foreign);
        // The save is in the first area only here, so nothing is left of it.
        let mut damaged = good;
        damaged[8 * BLOCK] ^= 1;
        assert_eq!(state(&damaged), State::Damaged);
        let mut noise = good;
        noise[0x80..].fill(0x5A);
        assert_eq!(state(&noise), State::Damaged);
        // The same save whole in the other area is enough.
        let (area, more) = played();
        let mut plain = made(16, 0);
        write_skylander(&mut plain, 8, 3, area, Some(more));
        write_skylander(&mut plain, 36, 4, area, Some(more));
        let mut one_left = encrypted(&plain);
        one_left[36 * BLOCK] ^= 1;
        assert_eq!(state(&one_left), State::Good);
    }

    #[test]
    fn a_real_figure_nobody_has_played_with_is_new_with_its_keys_and_signature() {
        let mut figure = made(601, 0x5001);
        for index in (0..64).filter(|&index| sector_end(index) || SIGNATURE.contains(&index)) {
            figure[index * BLOCK..(index + 1) * BLOCK].fill(0xA5);
        }
        assert_eq!(state(&figure), State::New);
    }

    #[test]
    fn a_figure_a_game_wrote_to_is_left_alone() {
        let mut plain = made(3302, 0x0000);
        write(&mut plain, 8, 1, some_data(7));
        assert_eq!(with_variant(&encrypted(&plain), 0x2206), None);
    }

    #[test]
    fn a_file_whose_number_is_off_is_left_alone() {
        let mut figure = made(3302, 0x0000);
        figure[0x1E] ^= 1;
        assert_eq!(with_variant(&figure, 0x2206), None);
    }

    #[test]
    fn a_written_figure_decrypts_to_what_the_game_wrote() {
        let mut plain = made(3000, 0x2000);
        write(&mut plain, 8, 7, some_data(9));
        let figure = encrypted(&plain);
        assert_ne!(figure[0x80..0x90], plain[0x80..0x90]);
        assert_eq!(decrypted(&figure), plain);
        assert!(number_ok(&figure));
        assert_eq!((id(&figure), variant(&figure)), (3000, 0x2000));
        assert_eq!(current(&decrypted(&figure), head_ok).map(|a| a[200]), Some(9));
    }

    #[test]
    fn the_newer_area_is_the_one_written_last() {
        let mut plain = made(3000, 0x2000);
        write(&mut plain, 8, 7, some_data(1));
        write(&mut plain, 36, 8, some_data(2));
        assert_eq!(current(&decrypted(&encrypted(&plain)), head_ok).map(|a| a[200]), Some(2));
        write(&mut plain, 8, 9, some_data(3));
        assert_eq!(current(&decrypted(&encrypted(&plain)), head_ok).map(|a| a[200]), Some(3));
        // The counter wraps round after 255.
        write(&mut plain, 8, 255, some_data(4));
        write(&mut plain, 36, 0, some_data(5));
        assert_eq!(current(&decrypted(&encrypted(&plain)), head_ok).map(|a| a[200]), Some(5));
    }

    #[test]
    fn a_broken_or_unwritten_area_is_passed_over() {
        let mut plain = made(3000, 0x2000);
        write(&mut plain, 8, 7, some_data(1));
        write(&mut plain, 36, 8, some_data(2));
        // A newer area that was cut off half way loses to the older one.
        plain[36 * BLOCK + 40] ^= 0xFF;
        assert_eq!(current(&decrypted(&encrypted(&plain)), head_ok).map(|a| a[200]), Some(1));
        assert_eq!(current(&decrypted(&made(3000, 0x2000)), head_ok), None);
        // Decrypted with the wrong key, nothing checks out.
        let mut wrong = encrypted(&plain);
        wrong[0] ^= 1;
        assert_eq!(current(&decrypted(&wrong), head_ok), None);
    }

    pub(crate) fn trap(id: u16, variant: u16, villain: u8, variant_form: bool, evolved: bool) -> [u8; SIZE] {
        let mut area = [0u8; AREA];
        area[0] = u8::from(variant_form);
        area[1] = 1;
        area[7] = if variant_form { villain } else { 0 };
        area[16] = villain;
        area[17] = u8::from(evolved);
        let mut plain = made(id, variant);
        write(&mut plain, 8, 1, area);
        encrypted(&plain)
    }

    #[test]
    fn a_trap_tells_the_villain_it_holds() {
        let oak_eagle = trap(217, 0x3003, 11, false, false);
        assert_eq!(trapped(&oak_eagle), Some(Trapped { villain: 1011, variant: false, evolved: false }));
        let outlaw = trap(211, 0x3000, 16, true, true);
        assert_eq!(trapped(&outlaw), Some(Trapped { villain: 1016, variant: true, evolved: true }));
        assert_eq!(trapped(&trap(217, 0x3003, 0, false, false)), None);
        assert_eq!(trapped(&made(217, 0x3003)), None);
        // Only a trap is read.
        assert_eq!(trapped(&trap(3000, 0x2000, 11, false, false)), None);
    }

    #[test]
    fn only_a_trap_that_reads_and_holds_nothing_is_empty() {
        assert!(is_empty_trap(&made(217, 0x3003)), "one no game has written to");
        assert!(is_empty_trap(&trap(217, 0x3003, 0, false, false)));
        assert!(!is_empty_trap(&trap(217, 0x3003, 11, false, false)));
        assert!(!is_empty_trap(&made(3000, 0x2000)), "no trap");
        // The villain went into the other area, and that write was cut off.
        let mut plain = made(217, 0x3003);
        let mut area = [0u8; AREA];
        area[1] = 1;
        write(&mut plain, 8, 1, area);
        area[16] = 11;
        write(&mut plain, 36, 2, area);
        assert!(!is_empty_trap(&encrypted(&plain)));
        plain[36 * BLOCK + 20] ^= 0xFF;
        assert_eq!(trapped(&encrypted(&plain)), None);
        assert!(!is_empty_trap(&encrypted(&plain)), "it may hold the villain");
        let mut other = trap(217, 0x3003, 0, false, false);
        other[0] ^= 1;
        assert!(!is_empty_trap(&other), "one whose number is off");
    }

    #[test]
    fn a_trap_tells_its_villain_though_the_ones_before_dont_check_out() {
        let mut area = [0u8; AREA];
        area[1] = 1;
        area[16] = 11;
        let mut plain = made(217, 0x3003);
        write(&mut plain, 8, 1, area);
        // Where byte `n` of the area sits in the figure.
        let at = |n: usize| (8..).filter(|&b| !sector_end(b)).nth(n / BLOCK).unwrap() * BLOCK + n % BLOCK;
        // A byte among the villains it held before, under the third checksum only.
        plain[at(200)] ^= 0xFF;
        assert_eq!(trapped(&encrypted(&plain)), Some(Trapped { villain: 1011, variant: false, evolved: false }));
        // Nor does the empty trap it was before the catch, whole in the other
        // area, count for more than what the game wrote last.
        let mut before = [0u8; AREA];
        before[1] = 1;
        write(&mut plain, 36, 0, before);
        assert_eq!(trapped(&encrypted(&plain)), Some(Trapped { villain: 1011, variant: false, evolved: false }));
        assert_eq!(
            trap_in_log(&encrypted(&plain)),
            "counter 1, checksums ok ok wrong, villain 11; counter 0, checksums ok ok ok, villain 0"
        );
        // The part with the villain broken too, nothing is read.
        plain[at(20)] ^= 0xFF;
        assert_eq!(trapped(&encrypted(&plain)), None);
        assert_eq!(trap_in_log(&made(217, 0x3003)), "never written; never written");
    }

    /// Writes a Skylander's area as a game does, its second area with it
    /// when `more` holds one: the checksums as `progress` checks them.
    pub(crate) fn write_skylander(figure: &mut [u8; SIZE], first: usize, counter: u8, mut area: [u8; AREA], more: Option<[u8; 64]>) {
        let mut rest = [0u8; 0x110];
        rest[..0x30].copy_from_slice(&area[0x40..0x70]);
        let rest = crc16(&rest);
        if let Some(mut more) = more {
            more[2] = counter;
            more[..2].copy_from_slice(&[0x06, 0x01]);
            let crc = crc16(&more);
            more[..2].copy_from_slice(&crc.to_le_bytes());
            area[LATER].copy_from_slice(&more);
        }
        write(figure, first, counter, area);
        // `write` checks all of the area, as a trap does.
        let head = first * BLOCK;
        figure[head + 0xA..head + 0xC].copy_from_slice(&rest.to_le_bytes());
        figure[head + 0xE..head + 0x10].copy_from_slice(&[0x05, 0x00]);
        let crc = crc16(&figure[head..head + BLOCK]);
        figure[head + 0xE..head + 0x10].copy_from_slice(&crc.to_le_bytes());
    }

    /// A Skylander at level 11 with 728 gold, 4138 seconds, the right path,
    /// two basic upgrades, one of its path's and the soul gem.
    pub(crate) fn played() -> ([u8; AREA], [u8; 64]) {
        let mut area = [0u8; AREA];
        area[..3].copy_from_slice(&33000u32.to_le_bytes()[..3]);
        area[3..5].copy_from_slice(&728u16.to_le_bytes());
        area[5..9].copy_from_slice(&4138u32.to_le_bytes());
        area[0x10..0x12].copy_from_slice(&0b10_0100_1011u16.to_le_bytes());
        area[0x16] = 1;
        for (n, unit) in "Flash".encode_utf16().enumerate() {
            area[0x20 + n * 2..0x22 + n * 2].copy_from_slice(&unit.to_le_bytes());
        }
        area[0x42..0x46].copy_from_slice(&[22, 10, 0xEA, 0x07]);
        area[0x4A] = 40;
        let mut more = [0u8; 64];
        more[3..5].copy_from_slice(&18132u16.to_le_bytes());
        more[5] = 12;
        more[6] = 1;
        (area, more)
    }

    /// A figure of `id` that a game has written that to.
    pub(crate) fn one_played(id: u16) -> [u8; SIZE] {
        let (area, more) = played();
        let mut plain = made(id, 0);
        write_skylander(&mut plain, 8, 3, area, Some(more));
        encrypted(&plain)
    }

    #[test]
    fn a_skylander_tells_how_far_it_has_come() {
        let (area, more) = played();
        let mut plain = made(16, 0);
        write_skylander(&mut plain, 8, 3, area, Some(more));
        let found = progress(&encrypted(&plain)).expect("a played Skylander");
        assert_eq!((found.level, found.experience), (Some(11), Some(51132)));
        assert_eq!((found.gold, found.seconds), (Some(728), Some(4138)));
        assert_eq!(found.path, Some(Path::Right));
        let upgrades = found.upgrades.unwrap();
        assert_eq!(upgrades.basic, [false, true, false, false]);
        assert_eq!(upgrades.path, [true, false, false]);
        assert!(upgrades.soul_gem && upgrades.wow_pow);
        assert_eq!(upgrades.other_path, [false; 3]);
        assert_eq!(found.nickname.as_deref(), Some("Flash"));
        assert_eq!((found.hat.as_deref(), found.hat_id), (Some("Viking Helmet"), Some(12)));
        assert_eq!(found.hero_points, Some(40));
        assert_eq!(found.last_used, Some([2026, 10, 22]));
        // The same data is no Skylander on a trap, and a new figure has none.
        let mut trap = made(210, 0);
        write_skylander(&mut trap, 8, 3, area, Some(more));
        assert_eq!(progress(&encrypted(&trap)), None);
        assert_eq!(progress(&made(16, 0)), None);
    }

    #[test]
    fn the_newest_of_each_pair_is_read_and_a_broken_one_shows_nothing() {
        let (mut area, mut more) = played();
        let mut plain = made(16, 0);
        write_skylander(&mut plain, 8, 255, area, Some(more));
        area[3] += 1;
        more[3] += 1;
        write_skylander(&mut plain, 36, 0, area, Some(more));
        let found = progress(&encrypted(&plain)).unwrap();
        assert_eq!((found.gold, found.experience), (Some(729), Some(51133)));

        // The newer second area cut off: the older one is read.
        plain[45 * BLOCK + 4] ^= 0xFF;
        let found = progress(&encrypted(&plain)).unwrap();
        assert_eq!((found.gold, found.experience), (Some(729), Some(51132)));
        // Both gone: the level isn't known, and neither is the hat.
        plain[17 * BLOCK + 4] ^= 0xFF;
        let found = progress(&encrypted(&plain)).unwrap();
        assert_eq!((found.gold, found.level, found.experience, found.hat_id), (Some(729), None, None, None));

        // The day and hero points are under the third checksum alone.
        let day = (36..).filter(|&b| !sector_end(b)).nth(4).unwrap() * BLOCK + 2;
        plain[day] ^= 1;
        let found = progress(&encrypted(&plain)).unwrap();
        assert_eq!((found.gold, found.last_used, found.hero_points), (Some(729), None, None));
    }

    #[test]
    fn a_skylander_tells_which_trinket_it_wears() {
        let read = |trinket: u8, before: Option<u8>| {
            let (area, mut more) = played();
            let mut plain = made(16, 0);
            if let Some(before) = before {
                more[13] = before;
                write_skylander(&mut plain, 36, 2, area, Some(more));
            }
            more[13] = trinket;
            write_skylander(&mut plain, 8, 3, area, Some(more));
            plain
        };
        let told = |plain: &[u8; SIZE]| progress(&encrypted(plain)).unwrap().trinket_id;
        assert_eq!([0, 1, 6, 33, 34, 255].map(|kept| told(&read(kept, None))), [None, Some(0), Some(5), Some(32), None, None]);
        let whole = progress(&encrypted(&read(6, None))).unwrap();
        assert_eq!((whole.hat_id, whole.level), (Some(12), Some(11)), "beside the hat and the level");

        // The newest of the two, and the one before when that is cut off.
        let mut both = read(6, Some(3));
        assert_eq!(told(&both), Some(5));
        both[17 * BLOCK + 4] ^= 0xFF;
        assert_eq!(told(&both), Some(2));
        both[45 * BLOCK + 4] ^= 0xFF;
        assert_eq!(told(&both), None);
    }

    #[test]
    fn a_swappers_halves_keep_their_own() {
        let (mut area, more) = played();
        area[0x10..0x12].copy_from_slice(&0b1011_1101u16.to_le_bytes());
        let read = |id: u16| {
            let mut plain = made(id, 0);
            write_skylander(&mut plain, 8, 1, area, Some(more));
            progress(&encrypted(&plain)).unwrap()
        };
        let upgrades = Upgrades {
            basic: vec![true; 3],
            path: vec![true, false],
            soul_gem: true,
            other_path: Vec::new(),
            wow_pow: false,
        };
        let top = read(2004);
        assert_eq!((top.level, top.path, top.upgrades.as_ref()), (Some(11), Some(Path::Left), Some(&upgrades)));
        let bottom = read(1004);
        assert_eq!((bottom.level, bottom.gold, bottom.seconds, bottom.last_used), (None, None, None, None));
        assert_eq!(bottom.upgrades, Some(upgrades));
    }

    #[test]
    fn a_crystal_tells_its_name_and_time() {
        let mut area = [0u8; AREA];
        area[5] = 90;
        area[0x20..0x24].copy_from_slice(b"Kala");
        area[0x42..0x46].copy_from_slice(&[1, 2, 0xE1, 0x07]);
        let mut plain = made(680, 0);
        // A crystal's third checksum covers 256 bytes, all but the last 16.
        write(&mut plain, 8, 1, area);
        let crc = crc16(&area[64..64 + 0x100]);
        let head = 8 * BLOCK;
        plain[head + 0xA..head + 0xC].copy_from_slice(&crc.to_le_bytes());
        plain[head + 0xE..head + 0x10].copy_from_slice(&[0x05, 0x00]);
        let crc = crc16(&plain[head..head + BLOCK]);
        plain[head + 0xE..head + 0x10].copy_from_slice(&crc.to_le_bytes());
        let found = progress(&encrypted(&plain)).unwrap();
        assert_eq!((found.nickname.as_deref(), found.seconds), (Some("Kala"), Some(90)));
        assert_eq!(found.last_used, Some([2017, 2, 1]));
        assert_eq!((found.level, found.upgrades), (None, None));
    }

    /// The figures the user's own games wrote on this machine, read only, to
    /// prove the decryption and the checksums against the real thing.
    /// Skipped where there are none; the files never leave this machine.
    #[test]
    fn the_figures_the_game_wrote_here_decrypt_and_check_out() {
        let Some(folder) = std::env::var_os("APPDATA").map(|a| std::path::PathBuf::from(a).join("Omoio").join("figures")) else {
            return;
        };
        let Ok(entries) = std::fs::read_dir(&folder) else {
            return;
        };
        let (mut read, mut written) = (0, 0);
        println!("name | level | experience | gold | path | seconds | upgrades | hat | nickname | last used");
        for entry in entries.flatten() {
            let Ok(bytes) = std::fs::read(entry.path()) else { continue };
            let Ok(figure) = <[u8; SIZE]>::try_from(bytes.as_slice()) else { continue };
            read += 1;
            assert!(number_ok(&figure), "{:?}", entry.file_name());
            // Written by a game once an area's first block is: RPCS3's figure
            // maker fills in each sector's last block, with the tag's keys,
            // before any game has played the figure.
            let starts = AREA_STARTS.map(|start| &figure[start * BLOCK..(start + 1) * BLOCK]);
            if starts.iter().any(|block| block.iter().any(|&byte| byte != 0)) {
                written += 1;
                // Characters keep less under the third checksum than traps do, so
                // the two that every figure has are checked.
                assert!(current(&decrypted(&figure), head_ok).is_some(), "{:?} doesn't check out", entry.file_name());
                if let Some(found) = progress(&figure) {
                    let third = current(&decrypted(&figure), head_ok)
                        .is_some_and(|area| rest_ok(&area, figures::kind(id(&figure)) == Kind::Crystal));
                    assert!(third, "{:?}'s third checksum", entry.file_name());
                    let bits = found.upgrades.map(|u| {
                        [u.basic, u.path, vec![u.soul_gem], u.other_path, vec![u.wow_pow]]
                            .map(|part| part.iter().map(|&bought| if bought { '1' } else { '0' }).collect::<String>())
                            .join(" ")
                    });
                    println!(
                        "{} | {:?} | {:?} | {:?} | {:?} | {:?} | {} | {:?} | {:?} | {:?}",
                        entry.path().file_stem().unwrap_or_default().to_string_lossy(),
                        found.level,
                        found.experience,
                        found.gold,
                        found.path,
                        found.seconds,
                        bits.unwrap_or_default(),
                        found.hat,
                        found.nickname,
                        found.last_used,
                    );
                }
            }
        }
        println!("{read} figures here, {written} written by a game, all check out");
    }
}
