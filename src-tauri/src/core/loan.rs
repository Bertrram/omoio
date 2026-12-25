//! The figures Omoio lends for a duel: files of its own, fully upgraded, so
//! neither player starts ahead. Bertram allowed them for duels on 22 December
//! 2026: apart from the player's figures, only while a duel is on, and
//! deleted after it. This is the one place Omoio encrypts figure data. It
//! takes an id and no file, so it can't write to a figure anybody has.
//!
//! Each carries a mark in its first block, where the figures the emulators
//! make have zeros. Every data block's key is made from that block, so a
//! loan figure with its mark taken off no longer reads.
//!
//! What goes where is what `figure_data` reads: two areas, each with a copy
//! of the same, and in each the part later games added. SWAP Force on
//! Cemu took them at level 20: Skylanders from the first game, its own and a
//! swapper. Giants on RPCS3 has them at its own top level, 15, and Spyro's
//! Adventure on Dolphin at 10 (24 and 25 December 2026).

use super::duel_draw::Side;
use super::figure_data::{cipher, crc16, sector_end, Path, AREA_STARTS, BLOCK, SIZE};
use super::figures::{self, Class, Half};
use super::roster;
use super::vehicles::VEHICLES;
use aes::cipher::BlockCipherEncrypt;
use sha2::{Digest, Sha256};

const MARK: &[u8; 8] = b"OmoioLn1";

/// Where the mark sits in the file.
const MARKED: std::ops::Range<usize> = 8..16;

/// The bytes of an area a character uses: 112 of the first games' and the 64
/// later ones added.
const USED: usize = 176;

/// Whether a figure file, or as much of it as `start` holds, is one Omoio
/// lent.
pub fn is_loan(start: &[u8]) -> bool {
    start.get(MARKED) == Some(MARK)
}

/// A loan figure's serial number: a new one for each fight, so a Skylander
/// lent again is a new toy to the game and not a tired one. `part` is 1 for a
/// swapper's bottom half, 2 for a race's vehicle and 0 for anything else.
fn serial(seed: &[u8; 32], round: u8, again: u8, side: Side, part: u8) -> [u8; 4] {
    let digest = Sha256::new()
        .chain_update(b"omoio-duel-loan-1")
        .chain_update(seed)
        .chain_update([round, again, side as u8, part])
        .finalize();
    [digest[0], digest[1], digest[2], digest[3]]
}

/// The variant of the plain toy of each Skylander and vehicle a duel draws: Dolphin's
/// list has it for all of them (`list_skylanders`, Skylander.cpp, 2609a).
/// RPCS3's and Cemu's own lists have 0x0000 for the ones after Spyro's
/// Adventure. SWAP Force took 0x2000 for its own; a Giant hasn't been tried.
fn variant(id: u16) -> u16 {
    match id {
        0..=99 => 0x0000,
        _ if figures::class(id) == Some(Class::Giant) => 0x1206,
        100..=199 => 0x1000,
        3220..=3299 => 0x4000,
        _ => 0x2000,
    }
}

/// The name of a figure that carries the variant above, as an emulator's list
/// has it. Cemu's own can't name one.
pub fn plain_toy(id: u16, variant_there: u16) -> Option<String> {
    let known = variant_there != 0 && variant(id) == variant_there;
    let vehicle = VEHICLES.iter().find(|vehicle| vehicle.id == id).map(|vehicle| vehicle.name);
    let name = vehicle.or(Some(roster::name(id))).filter(|&name| known && name != roster::NOBODY)?;
    Some(match figures::half(id) {
        Some(Half::Top) => format!("{name} (Top)"),
        Some(Half::Bottom) => format!("{name} (Bottom)"),
        None => name.to_string(),
    })
}

/// A drawn swapper's own bottom half.
pub(super) fn bottom(id: u16) -> Option<u16> {
    (figures::half(id) == Some(Half::Top)).then(|| id - 1000)
}

/// The files for a drawn Skylander: one, or a swapper's top and then its own
/// bottom, both on the same path.
pub(super) fn files(id: u16, path: Path, seed: &[u8; 32], round: u8, again: u8, side: Side) -> Vec<[u8; SIZE]> {
    [Some(id), bottom(id)]
        .into_iter()
        .flatten()
        .zip(0..)
        .map(|(id, part)| figure(id, variant(id), path, serial(seed, round, again, side, part)))
        .collect()
}

/// The file for a race's vehicle, which both players drive. It is as new:
/// what a vehicle keeps of its upgrades isn't known, and one that is shared
/// puts neither player ahead.
pub(super) fn vehicle(id: u16, seed: &[u8; 32], round: u8, again: u8) -> [u8; SIZE] {
    unused(id, variant(id), serial(seed, round, again, Side::Host, 2))
}

/// A figure as the emulators make one, marked, that no game has written to.
fn unused(id: u16, variant: u16, serial: [u8; 4]) -> [u8; SIZE] {
    let mut out = [0u8; SIZE];
    out[..4].copy_from_slice(&serial);
    out[4] = serial.iter().fold(0, |sum, byte| sum ^ byte);
    out[5..8].copy_from_slice(&[0x81, 0x01, 0x0F]);
    out[MARKED].copy_from_slice(MARK);
    out[0x10..0x12].copy_from_slice(&id.to_le_bytes());
    out[0x1C..0x1E].copy_from_slice(&variant.to_le_bytes());
    let sum = crc16(&out[..0x1E]);
    out[0x1E..0x20].copy_from_slice(&sum.to_le_bytes());
    // What may be read and written in each sector, as on a real tag.
    for (sector, bytes) in out.chunks_exact_mut(4 * BLOCK).enumerate() {
        let access = if sector == 0 { [0x0F, 0x0F, 0x0F, 0x69] } else { [0x7F, 0x0F, 0x08, 0x69] };
        bytes[54..58].copy_from_slice(&access);
    }
    out
}

/// One with every upgrade bought and the experience of level 20. No hat,
/// gold, nickname or Wow Pow.
fn figure(id: u16, variant: u16, path: Path, serial: [u8; 4]) -> [u8; SIZE] {
    let mut out = unused(id, variant, serial);
    for (first, counter) in AREA_STARTS.into_iter().zip(1..) {
        let data = area(id, path, counter);
        let blocks = (first..).filter(|&block| !sector_end(block));
        for (block, bytes) in blocks.zip(data.chunks_exact(BLOCK)) {
            let mut bytes: aes::Block = bytes.try_into().expect("a block is 16 bytes");
            cipher(&out, block).encrypt_block(&mut bytes);
            out[block * BLOCK..(block + 1) * BLOCK].copy_from_slice(&bytes);
        }
    }
    out
}

/// One area's bytes before they are encrypted. `counter` says which of the
/// two was written last.
fn area(id: u16, path: Path, counter: u8) -> [u8; USED] {
    let half = figures::half(id);
    let mut out = [0u8; USED];
    let (first, later) = out.split_at_mut(0x70);
    // The three parts of the experience, each full: levels 1 to 10, 11 to 15
    // and 16 to 20. A swapper's is kept on its top.
    if half != Some(Half::Bottom) {
        first[..3].copy_from_slice(&33_000u32.to_le_bytes()[..3]);
        let middle: u16 = if id < 1000 { u16::MAX } else { 63_500 };
        later[3..5].copy_from_slice(&middle.to_le_bytes());
        later[8..12].copy_from_slice(&101_000u32.to_le_bytes());
    }
    let bought: u16 = if half.is_some() { 0xFD } else { 0x3FD };
    first[0x10..0x12].copy_from_slice(&(bought | u16::from(path == Path::Right) << 1).to_le_bytes());
    // The later part is there to be read.
    first[0x16] = 1;

    first[9] = counter;
    later[2] = counter;
    let mut rest = [0u8; 0x30 + 224];
    rest[..0x30].copy_from_slice(&first[0x40..]);
    first[0xA..0xC].copy_from_slice(&crc16(&rest).to_le_bytes());
    let sum = crc16(&first[0x10..0x40]);
    first[0xC..0xE].copy_from_slice(&sum.to_le_bytes());
    // These two are taken with fixed bytes where they are kept.
    first[0xE..0x10].copy_from_slice(&[0x05, 0x00]);
    let sum = crc16(&first[..0x10]);
    first[0xE..0x10].copy_from_slice(&sum.to_le_bytes());
    later[..2].copy_from_slice(&[0x06, 0x01]);
    let sum = crc16(later);
    later[..2].copy_from_slice(&sum.to_le_bytes());
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::duel_draw::pool;
    use crate::core::figure_data::{self, progress, Upgrades};
    use crate::core::figures::Game;

    fn sha(bytes: &[u8]) -> String {
        Sha256::digest(bytes).iter().map(|byte| format!("{byte:02x}")).collect()
    }

    /// The same files made by a separate program in Python, with another
    /// maker's AES (22 December 2026).
    #[test]
    fn the_files_are_the_reference_ones_byte_for_byte() {
        for (id, variant, path, expected) in [
            (16, 0x0000, Path::Left, "2b8ec23c8afe9fd3f9edb63519fe94db7e15be2a053595cd87728b8975425b60"),
            (112, 0x1206, Path::Right, "b2b5c07d71ba0ce920d483128e9106948c8399466165dffa919230196b1db5d1"),
            (2014, 0x2000, Path::Left, "8d36fbff23196de3b1503d99492da92494c328aa14c6edf57e2c673d0ccfbb48"),
            (1014, 0x2000, Path::Right, "7ef4ce688143f28c86e05a25f9ec0e0c4cafbb2ea943ff98ff11be9a39a51a32"),
        ] {
            assert_eq!(super::variant(id), variant);
            assert_eq!(sha(&figure(id, variant, path, [1, 2, 3, 4])), expected, "{id}");
        }
    }

    /// Read back by `progress`, which was written for the figures the games
    /// wrote and knows nothing of this file.
    #[test]
    fn every_skylander_a_duel_draws_reads_as_fully_upgraded() {
        for id in pool(Game::SwapForce) {
            for path in [Path::Left, Path::Right] {
                let made = files(id, path, &[7; 32], 1, 0, Side::Host);
                assert_eq!(made.len(), if (2000..3000).contains(&id) { 2 } else { 1 }, "{id}");
                for (file, part) in made.iter().zip([id, id.wrapping_sub(1000)]) {
                    assert!(is_loan(file) && figure_data::number_ok(file));
                    assert_eq!(figure_data::id(file), part);
                    let read = progress(file).expect("it reads");
                    let bottom = (1000..2000).contains(&part);
                    assert_eq!(read.level, (!bottom).then_some(20), "{part}");
                    assert_eq!(read.path, Some(path));
                    let half = part != id || made.len() == 2;
                    let bought = Upgrades {
                        basic: vec![true; if half { 3 } else { 4 }],
                        path: vec![true; if half { 2 } else { 3 }],
                        soul_gem: true,
                        other_path: vec![false; if half { 0 } else { 3 }],
                        wow_pow: false,
                    };
                    assert_eq!(read.upgrades, Some(bought));
                    assert_eq!((read.nickname, read.hat, read.hero_points), (None, None, None));
                    assert_eq!(read.gold.unwrap_or(0), 0);
                }
            }
        }
    }

    #[test]
    fn a_vehicle_is_a_new_one_of_omoios() {
        let made = super::vehicle(3224, &[7; 32], 1, 0);
        assert!(is_loan(&made) && figure_data::number_ok(&made));
        assert_eq!((figure_data::id(&made), figure_data::variant(&made)), (3224, 0x4000));
        assert_eq!(figures::kind(3224), figures::Kind::Vehicle);
        assert!(!figure_data::is_written(&made));
        assert_eq!(plain_toy(3224, 0x4000).as_deref(), Some("Hot Streak"));
        assert_ne!(made[..4], super::vehicle(3224, &[7; 32], 1, 1)[..4]);
    }

    #[test]
    fn either_copy_is_enough_on_its_own() {
        let whole = files(16, Path::Left, &[7; 32], 1, 0, Side::Host)[0];
        for first in AREA_STARTS {
            let mut one = whole;
            one[first * BLOCK] ^= 1;
            assert_eq!(progress(&one), progress(&whole));
        }
    }

    #[test]
    fn a_loan_with_its_mark_taken_off_no_longer_reads() {
        let mut kept = files(16, Path::Left, &[7; 32], 1, 0, Side::Host)[0];
        kept[MARKED].fill(0);
        let sum = crc16(&kept[..0x1E]);
        kept[0x1E..0x20].copy_from_slice(&sum.to_le_bytes());
        assert!(!is_loan(&kept));
        assert_eq!(progress(&kept), None);
    }

    #[test]
    fn only_the_mark_makes_a_loan() {
        assert!(!is_loan(&[0; SIZE]));
        assert!(!is_loan(b"OmoioLn1"));
        assert!(!is_loan(&[]));
    }

    #[test]
    fn every_fight_gets_serial_numbers_of_its_own() {
        let seed = [7; 32];
        let mut seen = std::collections::BTreeSet::new();
        for round in 1..=3 {
            for again in 0..3 {
                for side in Side::BOTH {
                    for file in files(2014, Path::Left, &seed, round, again, side) {
                        assert!(seen.insert(file[..4].to_vec()));
                    }
                }
            }
        }
        // As the reference makes them, from its first drawn seed.
        let mut seed = [0u8; 32];
        let hex = "ef825a144a9fb7bc4178b756611b823fb117ec1d8c4c7694cbac4425e4892480";
        for (n, byte) in seed.iter_mut().enumerate() {
            *byte = u8::from_str_radix(&hex[2 * n..2 * n + 2], 16).unwrap();
        }
        assert_eq!(serial(&seed, 1, 0, Side::Host, 0), [0xDA, 0xB7, 0x39, 0xC2]);
    }
}
