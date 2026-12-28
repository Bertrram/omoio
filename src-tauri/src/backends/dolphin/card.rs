//! Reads the saves out of a GameCube memory card kept as one .raw file, as
//! the files Dolphin keeps a card in otherwise. Nothing here writes to a card.
//!
//! The layout and what makes a card whole are read in Dolphin's source at
//! 2609a, 25 December 2026 (`GCMemcard::Open` and `ExportFile`, Core/HW/
//! GCMemcard/GCMemcard.cpp lines 90 to 275 and 786 to 801; the structs,
//! GCMemcard.h lines 180 to 365). Dolphin turns a card into files the same way
//! (`MigrateFromMemcardFile`, GCMemcardDirectory.cpp lines 737 to 761), and
//! puts right the two games that tie a save to its card as it loads one
//! (lines 110 to 114).

use super::disc;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};
#[cfg(windows)]
use windows::Win32::Foundation::{FILETIME, SYSTEMTIME};
#[cfg(windows)]
use windows::Win32::System::Time::{FileTimeToSystemTime, SystemTimeToFileTime, TzSpecificLocalTimeToSystemTime};

const BLOCK: usize = 0x2000;
/// The header, two directories and two maps of the blocks come first.
const SYSTEM_BLOCKS: usize = 5;
const BLOCKS_PER_MEGABIT: usize = 16;
const SIZES_IN_MEGABITS: [usize; 6] = [4, 8, 16, 32, 64, 128];
/// A save in the directory. The file starts with the same.
const ENTRY: usize = 0x40;
const ENTRIES: usize = 127;
const LAST_BLOCK: u16 = 0xFFFF;

fn be16(bytes: &[u8], at: usize) -> u16 {
    u16::from_be_bytes([bytes[at], bytes[at + 1]])
}

/// `CalculateMemcardChecksums` (GCMemcard.cpp lines 339 to 361), against the
/// two sums the card has.
fn adds_up(bytes: &[u8], sums: &[u8]) -> bool {
    let (mut sum, mut inverse) = (0u16, 0u16);
    for at in (0..bytes.len()).step_by(2) {
        sum = sum.wrapping_add(be16(bytes, at));
        inverse = inverse.wrapping_add(!be16(bytes, at));
    }
    let as_kept = |sum: u16| if sum == 0xFFFF { 0 } else { sum };
    (as_kept(sum), as_kept(inverse)) == (be16(sums, 0), be16(sums, 2))
}

/// Of the two copies a card has of a block, the one in use: whole, and
/// written last.
fn in_use<'a>(one: Option<&'a [u8]>, two: Option<&'a [u8]>, counter: usize) -> Option<&'a [u8]> {
    let written = |block: &[u8]| be16(block, counter) as i16;
    match (one, two) {
        (Some(one), Some(two)) if written(two) > written(one) => Some(two),
        (one, two) => one.or(two),
    }
}

/// Every save on a card, each as a whole .gci file. None when the card is
/// damaged, by the same rules as in Dolphin, which then reads nothing from it.
pub fn saves(card: &[u8]) -> Option<Vec<Vec<u8>>> {
    let blocks = card.len() / BLOCK;
    let megabits = blocks / BLOCKS_PER_MEGABIT;
    if card.len() != megabits * BLOCKS_PER_MEGABIT * BLOCK || !SIZES_IN_MEGABITS.contains(&megabits) {
        return None;
    }
    let block = |n: usize| &card[n * BLOCK..(n + 1) * BLOCK];
    let header = block(0);
    if usize::from(be16(header, 0x22)) != megabits || !adds_up(&header[..0x1FC], &header[0x1FC..]) {
        return None;
    }

    let next = |map: &[u8], block: usize| be16(map, 0xA + 2 * (block - SYSTEM_BLOCKS));
    let whole_directory = |n: usize| Some(block(n)).filter(|held| adds_up(&held[..0x1FFC], &held[0x1FFC..]));
    let whole_map = |n: usize| {
        let free = |map: &[u8]| (SYSTEM_BLOCKS..blocks).filter(|&block| next(map, block) == 0).count();
        Some(block(n)).filter(|map| adds_up(&map[4..], map) && usize::from(be16(map, 6)) == free(map))
    };
    let (directories, maps) = ([whole_directory(1), whole_directory(2)], [whole_map(3), whole_map(4)]);
    // The console gives up on a card with two bad blocks of these four, even
    // when a good one of each kind is left.
    if directories.iter().chain(&maps).filter(|block| block.is_none()).count() > 1 {
        return None;
    }
    let directory = in_use(directories[0], directories[1], 0x1FFA)?;
    let map = in_use(maps[0], maps[1], 4)?;

    let entries = directory[..ENTRIES * ENTRY].chunks_exact(ENTRY).filter(|entry| entry[..4] != [0xFF; 4]);
    entries
        .map(|entry| {
            let (mut at, count) = (be16(entry, 0x36), be16(entry, 0x38));
            let mut save = entry.to_vec();
            for left in (0..count).rev() {
                let here = Some(usize::from(at)).filter(|here| (SYSTEM_BLOCKS..blocks).contains(here))?;
                save.extend(block(here));
                at = next(map, here);
                if (at == LAST_BLOCK) != (left == 0) {
                    return None;
                }
            }
            (count > 0).then_some(save)
        })
        .collect()
}

/// Writes `saves` into `folder` under the names Dolphin gives them, each last
/// changed when its game saved it, or with the card if the console's clock was
/// ahead of that.
pub fn write_out(saves: &[Vec<u8>], folder: &Path, japanese: bool, card_changed: Option<SystemTime>) -> std::io::Result<()> {
    std::fs::create_dir_all(folder)?;
    for save in saves {
        let part = |part: &[u8]| disc::decode_title(part, japanese);
        let name = escaped(&format!("{}-{}-{}", part(&save[4..6]), part(&save[..4]), part(&save[8..0x28])));
        let names = (1..).map(|n| if n == 1 { format!("{name}.gci") } else { format!("{name} {n}.gci") });
        let free: Option<PathBuf> = names.map(|name| folder.join(name)).find(|path| !path.exists());
        let path = free.unwrap_or_default();
        std::fs::write(&path, save)?;
        let seconds = u32::from_be_bytes(save[0x28..0x2C].try_into().unwrap_or_default());
        let saved = saved_at(seconds).into_iter().chain(card_changed).min();
        if let Some(saved) = saved {
            std::fs::OpenOptions::new().write(true).open(&path)?.set_modified(saved)?;
        }
    }
    Ok(())
}

/// `GenerateDefaultGCIFilename` and `EscapeFileName` (GCMemcardDirectory.cpp
/// lines 42 to 61; Common/NandPaths.cpp lines 119 to 146).
fn escaped(name: &str) -> String {
    let mut made = String::new();
    for c in name.replace("__", "__5f____5f__").chars() {
        match c {
            '"' | '*' | '/' | ':' | '<' | '>' | '?' | '\\' | '|' | '\0'..='\x1F' | '\x7F' => {
                made += &format!("__{:02x}__", u32::from(c));
            }
            _ => made.push(c),
        }
    }
    made
}

/// A save's own time: seconds since 2000 by the console's clock, which
/// Dolphin sets to the PC's local time (Core/HW/EXI/EXI_DeviceIPL.cpp lines
/// 401 to 427).
#[cfg(target_os = "linux")]
fn saved_at(seconds: u32) -> Option<SystemTime> {
    const YEAR_2000: i64 = 946_684_800;
    let there = YEAR_2000 + i64::from(seconds);
    // The local time as if it were UTC, read again as local.
    // SAFETY: both fill in or read the struct handed over.
    let here = unsafe {
        let mut time: libc::tm = std::mem::zeroed();
        if libc::gmtime_r(&there, &mut time).is_null() {
            return None;
        }
        time.tm_isdst = -1;
        libc::mktime(&mut time)
    };
    Some(SystemTime::UNIX_EPOCH + Duration::from_secs(u64::try_from(here).ok()?))
}

#[cfg(windows)]
fn saved_at(seconds: u32) -> Option<SystemTime> {
    const UNIX_EPOCH: u64 = 11_644_473_600;
    const YEAR_2000: u64 = UNIX_EPOCH + 946_684_800;
    const STEPS: u64 = 10_000_000;
    let steps = (YEAR_2000 + u64::from(seconds)) * STEPS;
    let local = FILETIME { dwLowDateTime: steps as u32, dwHighDateTime: (steps >> 32) as u32 };
    let (mut there, mut here, mut time) = (SYSTEMTIME::default(), SYSTEMTIME::default(), FILETIME::default());
    // Each fills in the value handed over last.
    unsafe {
        FileTimeToSystemTime(&local, &mut there).ok()?;
        TzSpecificLocalTimeToSystemTime(None, &there, &mut here).ok()?;
        SystemTimeToFileTime(&here, &mut time).ok()?;
    }
    let steps = u64::from(time.dwHighDateTime) << 32 | u64::from(time.dwLowDateTime);
    Some(SystemTime::UNIX_EPOCH + Duration::from_secs((steps / STEPS).checked_sub(UNIX_EPOCH)?))
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// Puts the two sums of `area` at `at`.
    fn sum(block: &mut [u8], area: std::ops::Range<usize>, at: usize) {
        let words = block[area].chunks_exact(2).map(|pair| u16::from_be_bytes([pair[0], pair[1]]));
        let (sum, inverse) = words.fold((0u16, 0u16), |(sum, inverse), word| (sum.wrapping_add(word), inverse.wrapping_add(!word)));
        for (n, sum) in [sum, inverse].into_iter().enumerate() {
            block[at + 2 * n..at + 2 * n + 2].copy_from_slice(&(if sum == 0xFFFF { 0 } else { sum }).to_be_bytes());
        }
    }

    /// Puts every sum right again after a change.
    pub(crate) fn sums(card: &mut [u8]) {
        sum(&mut card[..BLOCK], 0..0x1FC, 0x1FC);
        for n in [1, 2] {
            sum(&mut card[n * BLOCK..(n + 1) * BLOCK], 0..0x1FFC, 0x1FFC);
        }
        for n in [3, 4] {
            sum(&mut card[n * BLOCK..(n + 1) * BLOCK], 4..BLOCK, 0);
        }
    }

    /// The smallest card, 59 blocks, with these files on it. Their blocks lie
    /// last first, as a card much used has them in any order. The directory
    /// and map in use are the second ones, and the first are empty.
    pub(crate) fn raw(files: &[Vec<u8>]) -> Vec<u8> {
        let blocks = 4 * BLOCKS_PER_MEGABIT;
        let mut card = vec![0; blocks * BLOCK];
        card[..3 * BLOCK].fill(0xFF);
        card[0x22..0x24].copy_from_slice(&4u16.to_be_bytes());
        for (n, written) in [(1, 0u16), (2, 1)] {
            card[n * BLOCK + 0x1FFA..n * BLOCK + 0x1FFC].copy_from_slice(&written.to_be_bytes());
        }
        let mut free = blocks - SYSTEM_BLOCKS;
        card[3 * BLOCK + 6..3 * BLOCK + 8].copy_from_slice(&(free as u16).to_be_bytes());
        for (n, file) in files.iter().enumerate() {
            let count = file.len() / BLOCK;
            let lowest = SYSTEM_BLOCKS + free - count;
            free -= count;
            let entry = 2 * BLOCK + n * ENTRY;
            card[entry..entry + ENTRY].copy_from_slice(&file[..ENTRY]);
            card[entry + 0x36..entry + 0x38].copy_from_slice(&((lowest + count - 1) as u16).to_be_bytes());
            for (part, held) in file[ENTRY..].chunks_exact(BLOCK).enumerate() {
                let here = lowest + count - 1 - part;
                card[here * BLOCK..(here + 1) * BLOCK].copy_from_slice(held);
                let next = if part + 1 == count { LAST_BLOCK } else { here as u16 - 1 };
                let at = 4 * BLOCK + 0xA + 2 * (here - SYSTEM_BLOCKS);
                card[at..at + 2].copy_from_slice(&next.to_be_bytes());
            }
        }
        card[4 * BLOCK + 4..4 * BLOCK + 6].copy_from_slice(&1u16.to_be_bytes());
        card[4 * BLOCK + 6..4 * BLOCK + 8].copy_from_slice(&(free as u16).to_be_bytes());
        sums(&mut card);
        card
    }

    pub(crate) fn file(game: &str, name: &str, blocks: usize, saved: u32) -> Vec<u8> {
        let mut file = vec![0xFF; ENTRY];
        file[..4].copy_from_slice(game.as_bytes());
        file[4..6].copy_from_slice(b"01");
        file[8..0x28].fill(0);
        file[8..8 + name.len()].copy_from_slice(name.as_bytes());
        file[0x28..0x2C].copy_from_slice(&saved.to_be_bytes());
        file[0x38..0x3A].copy_from_slice(&(blocks as u16).to_be_bytes());
        for n in 0..blocks {
            file.extend(vec![n as u8 + 1; BLOCK]);
        }
        file
    }

    /// Apart from where on the card it began, which Dolphin sets anew.
    fn same(read: &[Vec<u8>], files: &[Vec<u8>]) -> bool {
        let without = |file: &Vec<u8>| [&file[..0x36], &file[0x38..]].concat();
        read.iter().map(without).eq(files.iter().map(without))
    }

    #[test]
    fn every_save_on_a_card_is_read_whole() {
        let files = [file("GZLP", "zelda", 3, 9), file("GALP", "smash", 1, 9)];
        assert!(same(&saves(&raw(&files)).unwrap(), &files));
        assert_eq!(saves(&raw(&[])), Some(Vec::new()), "an empty card");
    }

    #[test]
    fn one_bad_block_is_made_up_for_by_its_twin_and_two_are_not() {
        let files = [file("GZLP", "zelda", 3, 9)];
        let whole = raw(&files);
        let broken = |blocks: &[usize]| {
            let mut card = whole.clone();
            blocks.iter().for_each(|block| card[block * BLOCK + 0x100] ^= 1);
            saves(&card)
        };
        assert!(same(&broken(&[1]).unwrap(), &files));
        assert_eq!(broken(&[2]), Some(Vec::new()), "the directory before it had none");
        assert!(same(&broken(&[3]).unwrap(), &files));
        assert_eq!(broken(&[4]), None, "the older map doesn't fit the directory");
        assert_eq!(broken(&[1, 3]), None);
        assert_eq!(broken(&[0]), None);
        assert_eq!(saves(&whole[..whole.len() - 1]), None);
        assert_eq!(saves(&[]), None);
    }

    #[test]
    fn a_map_that_leads_astray_is_damage() {
        let astray = |to: u16| {
            let mut card = raw(&[file("GZLP", "zelda", 3, 9)]);
            let at = 4 * BLOCK + 0xA + 2 * (63 - SYSTEM_BLOCKS);
            card[at..at + 2].copy_from_slice(&to.to_be_bytes());
            sums(&mut card);
            saves(&card)
        };
        assert!(astray(62).is_some(), "where it did lead");
        for to in [63, 2, 64, 5000, LAST_BLOCK] {
            assert_eq!(astray(to), None, "{to}");
        }
    }

    #[test]
    fn a_save_is_written_out_with_its_name_and_time() {
        let at = crate::backends::old_places::tests::Folder::new("card-out");
        let folder = at.0.join("out");
        // Noon on 1 July 2020, by the clock on the wall.
        let saved = 7487 * 86400 + 12 * 3600;
        let files = [file("GZLP", "a/b__c", 1, saved), file("GALP", "ahead", 1, u32::MAX)];
        let changed = SystemTime::UNIX_EPOCH + Duration::from_secs(1_700_000_000);
        write_out(&files, &folder, false, Some(changed)).unwrap();
        let first = folder.join("01-GZLP-a__2f__b__5f____5f__c.gci");
        assert_eq!(std::fs::read(&first).unwrap(), files[0]);
        let time = |path: &Path| path.metadata().unwrap().modified().unwrap();
        let noon = SystemTime::UNIX_EPOCH + Duration::from_secs(946_684_800 + u64::from(saved));
        let off = time(&first).duration_since(noon).unwrap_or_else(|before| before.duration());
        assert!(off <= Duration::from_secs(14 * 3600) && off.as_secs() % 900 == 0, "a time zone off at most");
        assert_eq!(time(&folder.join("01-GALP-ahead.gci")), changed);
    }
}
