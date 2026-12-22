//! A Nintendo 3DS game's file, read for what it is and refused when it is
//! encrypted. Layouts from 3dbrew (NCSD, NCCH, NCCH/Extended Header, ExeFS,
//! SMDH, CIA, Title metadata, 3DSX Format) and from Azahar's own readers at
//! the release Omoio installs (core/file_sys/ncch_container.cpp and
//! core/loader, Azahar 2127.1.1), read 22 December 2026.
//!
//! A card image (.3ds, .cci) is an NCSD, whose first partition is the game's
//! program. The program is an NCCH, which is also a file of its own (.cxi).
//! A package (.cia) holds the same program as its first content, after its
//! certificates, ticket and title metadata. Homebrew comes as a .3dsx.
//!
//! A decrypted dump says so with a flag in its NCCH, and Azahar starts a game
//! only when the flag is set (`NCCHContainer::LoadHeader`). The flag alone is
//! not believed, since a tool can set it on a dump that is still scrambled,
//! so the parts that are plain in every decrypted dump are looked at too.
//! Nothing here decrypts anything, or takes a key.

use crate::core::tga::{self, Picture};
use sha2::{Digest, Sha256};
use std::io::{Cursor, Read, Seek, SeekFrom};

/// The unit an NCSD's and an NCCH's offsets and sizes are counted in.
const UNIT: u64 = 0x200;

pub const ENCRYPTED: &str =
    "This 3DS game is encrypted, and Omoio can't read it. It takes 3DS games that are already decrypted.";
pub const MARKED_ENCRYPTED: &str =
    "This 3DS game is marked as encrypted, so the emulator won't start it. Omoio takes 3DS games that are already decrypted.";
const CUT_SHORT: &str = "This 3DS game's file is cut short or damaged. Copy the game again.";
const UPDATE: &str = "This is an update for a 3DS game, which Omoio doesn't install yet. Import the game itself.";
const ADD_ON: &str = "This is an add-on for a 3DS game, which Omoio doesn't install yet. Import the game itself.";
const NOT_A_GAME: &str = "This is a part of the 3DS's own software, not a game.";
const DSI_GAME: &str = "This is a DSi game, which Omoio doesn't play.";
pub const COMPRESSED: &str = "This 3DS game is compressed, and Omoio doesn't take those yet. Import the uncompressed file.";

/// What the first bytes of a file say it is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Card,
    Program,
    Package,
    Homebrew,
    /// Azahar's own compressed form of any of the others.
    Compressed,
}

/// Where a program, an NCCH, lies in its file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Part {
    pub at: u64,
    pub size: u64,
}

#[derive(Debug)]
pub struct Game {
    pub kind: Kind,
    /// `None` for homebrew, which has none.
    pub title_id: Option<u64>,
    pub title: Option<String>,
    pub icon: Option<Picture>,
    /// The number the game keeps its extra data under, when it has any.
    pub extra_data: Option<u64>,
    pub program: Part,
}

fn bytes<const N: usize>(file: &mut (impl Read + Seek), at: u64) -> Option<[u8; N]> {
    let mut found = [0; N];
    file.seek(SeekFrom::Start(at)).ok()?;
    file.read_exact(&mut found).ok()?;
    Some(found)
}

fn u16_at(data: &[u8], at: usize) -> u16 {
    u16::from_le_bytes([data[at], data[at + 1]])
}

fn u32_at(data: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(data[at..at + 4].try_into().unwrap())
}

fn u64_at(data: &[u8], at: usize) -> u64 {
    u64::from_le_bytes(data[at..at + 8].try_into().unwrap())
}

fn is_hash_of(data: &[u8], hash: &[u8]) -> bool {
    Sha256::digest(data).as_slice() == hash
}

/// A package has no name of its own at its start, so its header is known by
/// its fixed size, its type and version of 0, and sizes that fit together.
pub fn kind(file: &mut (impl Read + Seek)) -> Option<Kind> {
    let head: [u8; 0x20] = bytes(file, 0)?;
    match &head[..4] {
        b"3DSX" => return Some(Kind::Homebrew),
        b"Z3DS" => return Some(Kind::Compressed),
        _ => {}
    }
    if head[..8] == [0x20, 0x20, 0, 0, 0, 0, 0, 0] && u32_at(&head, 0x0C) > 0 && u32_at(&head, 0x10) > 0 {
        return Some(Kind::Package);
    }
    match &bytes::<4>(file, 0x100)? {
        b"NCSD" => Some(Kind::Card),
        b"NCCH" => Some(Kind::Program),
        _ => None,
    }
}

/// Reads a game's file, or says why it can't be taken, in words for the
/// person importing it.
pub fn read(file: &mut (impl Read + Seek)) -> Result<Game, &'static str> {
    let kind = kind(file).ok_or(CUT_SHORT)?;
    let length = file.seek(SeekFrom::End(0)).map_err(|_| CUT_SHORT)?;
    let program = match kind {
        Kind::Compressed => return Err(COMPRESSED),
        Kind::Homebrew => return Ok(homebrew(file, length)),
        Kind::Card => {
            let table: [u8; 8] = bytes(file, 0x120).ok_or(CUT_SHORT)?;
            Part { at: u64::from(u32_at(&table, 0)) * UNIT, size: u64::from(u32_at(&table, 4)) * UNIT }
        }
        Kind::Program => Part { at: 0, size: length },
        Kind::Package => package_program(file)?,
    };
    if program.size < UNIT || program.at.checked_add(program.size).is_none_or(|end| end > length) {
        return Err(CUT_SHORT);
    }
    read_program(file, kind, program)
}

/// The first content of a package, which is its game's program. Title
/// metadata is big-endian, unlike everything else.
fn package_program(file: &mut (impl Read + Seek)) -> Result<Part, &'static str> {
    let header: [u8; 0x20] = bytes(file, 0).ok_or(CUT_SHORT)?;
    // Each section starts on the next 64 bytes.
    let align = |at: u64| at.next_multiple_of(0x40);
    let [header_size, certificates, ticket, metadata_size] =
        [0, 8, 0x0C, 0x10].map(|at| u64::from(u32_at(&header, at)));
    let metadata = align(align(align(header_size) + certificates) + ticket);
    let signature: [u8; 4] = bytes(file, metadata).ok_or(CUT_SHORT)?;
    let signature = match u32::from_be_bytes(signature) {
        0x10000 | 0x10003 => 0x200,
        0x10001 | 0x10004 => 0x100,
        0x10002 | 0x10005 => 0x3C,
        _ => return Err(CUT_SHORT),
    };
    let body = metadata + align(4 + signature);
    let title_id = u64::from_be_bytes(bytes(file, body + 0x4C).ok_or(CUT_SHORT)?);
    takes(title_id)?;
    let content: [u8; 0x10] = bytes(file, body + 0x9C4).ok_or(CUT_SHORT)?;
    if content[7] & 1 != 0 {
        return Err(ENCRYPTED);
    }
    let size = u64::from_be_bytes(content[8..].try_into().unwrap());
    Ok(Part { at: align(metadata + metadata_size), size })
}

/// Only games and demos, by the upper half of the title id (3dbrew, Title
/// list).
fn takes(title_id: u64) -> Result<(), &'static str> {
    match title_id >> 32 {
        0x0004_0000 | 0x0004_0002 => Ok(()),
        0x0004_000E => Err(UPDATE),
        0x0004_008C => Err(ADD_ON),
        0x0004_8004 => Err(DSI_GAME),
        _ => Err(NOT_A_GAME),
    }
}

/// How much of a file `from_start` needs: a card image's program starts at
/// 0x4000, and what is read of it is its first 0x600.
pub const START: usize = 0x8000;

/// What the start of a game's file already says, for one still packed in an
/// archive: which title it is, or why it can't be taken. `None` when only the
/// whole file can say.
pub fn from_start(start: &[u8]) -> Result<Option<u64>, &'static str> {
    let mut file = Cursor::new(start);
    let at = match kind(&mut file) {
        Some(Kind::Card) => bytes(&mut file, 0x120).map(|at| u64::from(u32::from_le_bytes(at)) * UNIT),
        Some(Kind::Program) => Some(0),
        Some(Kind::Compressed) => return Err(COMPRESSED),
        _ => None,
    };
    let Some((header, extended)) = at.and_then(|at| Some((bytes(&mut file, at)?, bytes(&mut file, at + 0x200)?))) else {
        return Ok(None);
    };
    if &header[0x100..0x104] != b"NCCH" {
        return Ok(None);
    }
    if !names_itself(&header, &extended) {
        return Err(ENCRYPTED);
    }
    if !says_plain(&header) {
        return Err(MARKED_ENCRYPTED);
    }
    let title_id = u64_at(&header, 0x118);
    takes(title_id)?;
    Ok(Some(title_id))
}

fn says_plain(header: &[u8; 0x200]) -> bool {
    header[0x18F] & 4 != 0
}

/// Whether the extended header, which every program that starts has, is
/// plain.
fn names_itself(header: &[u8; 0x200], extended: &[u8; 0x400]) -> bool {
    u32_at(header, 0x180) == 0
        || is_hash_of(extended, &header[0x160..0x180])
        // A changed game's hashes no longer match, but it still names itself.
        || u64_at(extended, 0x200) == u64_at(header, 0x118)
}

fn read_program(file: &mut (impl Read + Seek), kind: Kind, program: Part) -> Result<Game, &'static str> {
    let header: [u8; 0x200] = bytes(file, program.at).ok_or(CUT_SHORT)?;
    if &header[0x100..0x104] != b"NCCH" {
        return Err(CUT_SHORT);
    }
    let title_id = u64_at(&header, 0x118);
    let inside = |at: usize, size: usize| {
        let part = Part {
            at: program.at + u64::from(u32_at(&header, at)) * UNIT,
            size: u64::from(u32_at(&header, size)) * UNIT,
        };
        (part.size > 0).then_some(part)
    };
    let (files, data) = (inside(0x1A0, 0x1A4), inside(0x1B0, 0x1B4));
    let end = program.at + program.size;
    if [files, data].into_iter().flatten().any(|part| part.at + part.size > end) {
        return Err(CUT_SHORT);
    }

    let extended: [u8; 0x400] = bytes(file, program.at + 0x200).ok_or(CUT_SHORT)?;
    let mut plain = names_itself(&header, &extended);
    let mut icon = None;
    if let Some(files) = files {
        let list: [u8; 0x200] = bytes(file, files.at).ok_or(CUT_SHORT)?;
        plain &= (u32_at(&header, 0x1A8) == 1 && is_hash_of(&list, &header[0x1C0..0x1E0])) || names_files(&list, files.size);
        icon = list[..0xA0]
            .chunks_exact(0x10)
            .find(|entry| &entry[..8] == b"icon\0\0\0\0")
            .and_then(|entry| bytes(file, files.at + 0x200 + u64::from(u32_at(entry, 8))));
        plain &= icon.is_none_or(|icon: [u8; SMDH]| &icon[..4] == b"SMDH");
    }
    if let Some(data) = data {
        plain &= bytes(file, data.at) == Some(*b"IVFC");
    }
    match (says_plain(&header), plain) {
        (_, false) => return Err(ENCRYPTED),
        (false, true) => return Err(MARKED_ENCRYPTED),
        (true, true) => {}
    }
    takes(title_id)?;
    if files.is_none() {
        return Err(NOT_A_GAME);
    }
    Ok(Game {
        kind,
        title_id: Some(title_id),
        title: icon.as_ref().and_then(title),
        icon: icon.as_ref().map(picture),
        extra_data: extra_data(&extended),
        program,
    })
}

/// Whether an ExeFS header lists files as one does: plain names, each file
/// within the whole.
fn names_files(list: &[u8; 0x200], size: u64) -> bool {
    let mut any = false;
    let entries = list[..0xA0].chunks_exact(0x10).filter(|entry| entry.iter().any(|&b| b != 0));
    entries.into_iter().all(|entry| {
        any = true;
        entry[..8].iter().all(|&b| b == 0 || b.is_ascii_graphic())
            && 0x200 + u64::from(u32_at(entry, 8)) + u64::from(u32_at(entry, 12)) <= size
    }) && any
}

/// As Azahar picks it (`NCCHContainer::ReadExtdataId`): one number, or the
/// first of six packed three to a word, when the game says so.
fn extra_data(extended: &[u8; 0x400]) -> Option<u64> {
    let own = u64_at(extended, 0x230);
    if extended[0x24F] >> 1 == 0 {
        return Some(own).filter(|&id| id != 0);
    }
    let packed = |word: u64| [40, 20, 0].map(|shift| (word >> shift) & 0xF_FFFF);
    packed(u64_at(extended, 0x240)).into_iter().chain(packed(own)).find(|&id| id != 0)
}

/// Homebrew needs no name or icon, and is played without them.
fn homebrew(file: &mut (impl Read + Seek), length: u64) -> Game {
    let smdh = bytes::<0x28>(file, 0)
        .filter(|head| u16_at(head, 4) > 0x20)
        .and_then(|head| bytes::<SMDH>(file, u64::from(u32_at(&head, 0x20))))
        .filter(|smdh| &smdh[..4] == b"SMDH");
    Game {
        kind: Kind::Homebrew,
        title_id: None,
        title: smdh.as_ref().and_then(title),
        icon: smdh.as_ref().map(picture),
        extra_data: None,
        program: Part { at: 0, size: length },
    }
}

/// The size of an SMDH, the game's name in each language and its icons.
const SMDH: usize = 0x36C0;
const LANGUAGES: usize = 12;

/// The game's name in English, or in the first language it has.
fn title(smdh: &[u8; SMDH]) -> Option<String> {
    let name = |language: usize| {
        let at = 8 + language * 0x200;
        // The short name, and the long one for a game without it.
        [(at, 0x80), (at + 0x80, 0x100)].into_iter().find_map(|(at, size)| {
            let units: Vec<u16> = smdh[at..at + size].chunks_exact(2).map(|c| u16_at(c, 0)).take_while(|&c| c != 0).collect();
            let text = String::from_utf16_lossy(&units);
            // The console's menu breaks long names over lines.
            let text = text.split(|c: char| c.is_whitespace() || c.is_control()).filter(|word| !word.is_empty()).collect::<Vec<_>>().join(" ");
            (!text.is_empty()).then_some(text)
        })
    };
    std::iter::once(1).chain(0..LANGUAGES).find_map(name)
}

/// The large icon, 48 by 48, kept in tiles of 8 by 8 whose pixels follow a Z
/// order, each as five bits of red, six of green and five of blue.
fn picture(smdh: &[u8; SMDH]) -> Picture {
    const SIDE: usize = 48;
    const ICON: usize = 0x24C0;
    let spread = |n: usize| (n & 1) | (n & 2) << 1 | (n & 4) << 2;
    let mut rgba = Vec::with_capacity(SIDE * SIDE * 4);
    for y in 0..SIDE {
        for x in 0..SIDE {
            let pixel = (y & !7) * SIDE + (x & !7) * 8 + (spread(x & 7) | spread(y & 7) << 1);
            let colour = u32::from(u16_at(smdh, ICON + pixel * 2));
            let (red, green, blue) = (colour >> 11, (colour >> 5) & 63, colour & 31);
            rgba.extend([red * 255 / 31, green * 255 / 63, blue * 255 / 31, 255].map(|c| c as u8));
        }
    }
    Picture { width: SIDE as u32, height: SIDE as u32, rgba }
}

/// `picture` as a PNG file.
pub fn icon_png(game: &Game) -> Option<Vec<u8>> {
    tga::to_png(game.icon.as_ref()?)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub const TITLE: u64 = 0x0004_0000_000F_F0A0;

    fn put(into: &mut [u8], at: usize, bytes: &[u8]) {
        into[at..at + bytes.len()].copy_from_slice(bytes);
    }

    fn smdh(names: &[(usize, &str)]) -> Vec<u8> {
        let mut smdh = vec![0; SMDH];
        put(&mut smdh, 0, b"SMDH");
        for &(language, name) in names {
            let name: Vec<u8> = name.encode_utf16().flat_map(u16::to_le_bytes).collect();
            put(&mut smdh, 8 + language * 0x200, &name);
        }
        // The first pixel red, the one right of it green, the one under it blue.
        put(&mut smdh, 0x24C0, &(31u16 << 11).to_le_bytes());
        put(&mut smdh, 0x24C2, &(63u16 << 5).to_le_bytes());
        put(&mut smdh, 0x24C4, &31u16.to_le_bytes());
        smdh
    }

    /// A program as a decrypted dump has it, made here from nothing of any
    /// game's: an extended header, an ExeFS with an icon and a RomFS.
    pub fn program(title_id: u64) -> Vec<u8> {
        let icon = smdh(&[(1, "Omoio\ntest")]);
        let files = 0x200 + icon.len().next_multiple_of(0x200);
        let mut out = vec![0; 0xA00 + files + 0x200];
        put(&mut out, 0x100, b"NCCH");
        put(&mut out, 0x118, &title_id.to_le_bytes());
        put(&mut out, 0x180, &0x400u32.to_le_bytes());
        out[0x18F] = 4;
        for (at, value) in [(0x1A0, 5), (0x1A4, files / 0x200), (0x1A8, 1), (0x1B0, 5 + files / 0x200), (0x1B4, 1), (0x1B8, 1)] {
            put(&mut out, at, &(value as u32).to_le_bytes());
        }
        put(&mut out, 0x400, &title_id.to_le_bytes());
        put(&mut out, 0x430, &0x2A5u64.to_le_bytes());
        put(&mut out, 0xA00, b"icon");
        put(&mut out, 0xA0C, &(SMDH as u32).to_le_bytes());
        put(&mut out, 0xC00, &icon);
        put(&mut out, 0xA00 + files, b"IVFC");
        let hash = Sha256::digest(&out[0x200..0x600]);
        put(&mut out, 0x160, &hash);
        let hash = Sha256::digest(&out[0xA00..0xC00]);
        put(&mut out, 0x1C0, &hash);
        out
    }

    pub fn card(program: &[u8]) -> Vec<u8> {
        let mut out = vec![0; 0x4000];
        put(&mut out, 0x100, b"NCSD");
        put(&mut out, 0x120, &0x20u32.to_le_bytes());
        put(&mut out, 0x124, &((program.len() / 0x200) as u32).to_le_bytes());
        out.extend(program);
        out
    }

    pub fn package(title_id: u64, program: &[u8], encrypted: bool) -> Vec<u8> {
        const METADATA: usize = 0x140 + 0x9C4 + 0x30;
        let mut out = vec![0; 0x2040];
        for (at, value) in [(0, 0x2020), (8, 0xA00), (0x0C, 0x350), (0x10, METADATA)] {
            put(&mut out, at, &(value as u32).to_le_bytes());
        }
        out.extend(vec![0; 0xA00 + 0x380]);
        let mut metadata = vec![0; METADATA.next_multiple_of(0x40)];
        put(&mut metadata, 0, &0x10004u32.to_be_bytes());
        put(&mut metadata, 0x140 + 0x4C, &title_id.to_be_bytes());
        put(&mut metadata, 0x140 + 0x9C4 + 6, &u16::from(encrypted).to_be_bytes());
        put(&mut metadata, 0x140 + 0x9C4 + 8, &(program.len() as u64).to_be_bytes());
        out.extend(metadata);
        out.extend(program);
        out
    }

    fn read(file: &[u8]) -> Result<Game, &'static str> {
        super::read(&mut Cursor::new(file))
    }

    /// Scrambles a part as encryption would leave it.
    fn scramble(file: &mut [u8]) {
        for (at, byte) in file.iter_mut().enumerate() {
            *byte ^= (at as u8).wrapping_mul(151) ^ 0xA7;
        }
    }

    #[test]
    fn every_form_of_a_decrypted_game_is_read() {
        let program = program(TITLE);
        for (file, kind, at) in [
            (program.clone(), Kind::Program, 0),
            (card(&program), Kind::Card, 0x4000),
            (package(TITLE, &program, false), Kind::Package, 0x2040 + 0xA00 + 0x380 + 0xB40),
        ] {
            let game = read(&file).unwrap();
            assert_eq!(game.kind, kind);
            assert_eq!(game.title_id, Some(TITLE));
            assert_eq!(game.title.as_deref(), Some("Omoio test"));
            assert_eq!(game.extra_data, Some(0x2A5));
            assert_eq!(game.program, Part { at, size: program.len() as u64 });
            assert_eq!(&file[at as usize..][..program.len()], &program[..]);
        }
    }

    #[test]
    fn the_icon_is_put_back_in_order() {
        let game = read(&program(TITLE)).unwrap();
        let icon = game.icon.as_ref().unwrap();
        let pixel = |x: usize, y: usize| &icon.rgba[(y * 48 + x) * 4..][..4];
        assert_eq!(pixel(0, 0), [255, 0, 0, 255]);
        assert_eq!(pixel(1, 0), [0, 255, 0, 255]);
        assert_eq!(pixel(0, 1), [0, 0, 255, 255]);
        assert!(icon_png(&game).unwrap().starts_with(b"\x89PNG"));
    }

    #[test]
    fn an_encrypted_game_is_refused_whatever_its_flag_says() {
        for flag in [0, 4] {
            for (from, to) in [(0x200, 0xA00), (0xA00, 0x4400), (0x4400, 0x4600)] {
                let mut file = program(TITLE);
                file[0x18F] = flag;
                let to = to.min(file.len());
                scramble(&mut file[from..to]);
                assert_eq!(read(&card(&file)).unwrap_err(), ENCRYPTED, "flag {flag}, {from:#x}");
            }
        }
        let mut file = program(TITLE);
        file[0x18F] = 0;
        assert_eq!(read(&file).unwrap_err(), MARKED_ENCRYPTED);
        assert_eq!(read(&package(TITLE, &program(TITLE), true)).unwrap_err(), ENCRYPTED);
    }

    #[test]
    fn the_start_of_a_file_says_which_game_it_is_or_that_it_is_encrypted() {
        let start = |file: &[u8]| from_start(&file[..file.len().min(START)]);
        let mut plain = program(TITLE);
        assert_eq!(start(&card(&plain)), Ok(Some(TITLE)));
        assert_eq!(start(&plain), Ok(Some(TITLE)));
        assert_eq!(from_start(&card(&plain)[..0x4100]), Ok(None), "too little to tell");
        assert_eq!(start(&package(TITLE, &plain, false)), Ok(None));
        assert_eq!(start(&b"3D Studio's own .3ds".repeat(40)), Ok(None));
        let update = 0x0004_000E_000F_F0A0;
        assert_eq!(start(&card(&program(update))), Err(UPDATE));
        plain[0x18F] = 0;
        assert_eq!(start(&card(&plain)), Err(MARKED_ENCRYPTED));
        scramble(&mut plain[0x200..0xA00]);
        assert_eq!(start(&card(&plain)), Err(ENCRYPTED));
    }

    #[test]
    fn a_changed_game_whose_hashes_no_longer_match_is_taken() {
        let mut file = program(TITLE);
        file[0x160..0x180].fill(0);
        file[0x1C0..0x1E0].fill(0);
        assert!(read(&file).is_ok());
    }

    #[test]
    fn updates_add_ons_and_system_software_are_refused_in_their_own_words() {
        for (upper, why) in [(0x0004_000Eu64, UPDATE), (0x0004_008C, ADD_ON), (0x0004_8004, DSI_GAME), (0x0004_0010, NOT_A_GAME)] {
            let id = upper << 32 | 0xF_F0A0;
            assert_eq!(read(&package(id, &program(id), false)).unwrap_err(), why);
            assert_eq!(read(&program(id)).unwrap_err(), why);
        }
        assert!(read(&program(0x0004_0002_000F_F0A0)).is_ok(), "a demo is a game");
    }

    #[test]
    fn broken_and_hostile_files_are_refused_without_harm() {
        let whole = card(&program(TITLE));
        for length in (0..whole.len()).step_by(0x100) {
            assert!(read(&whole[..length]).is_err(), "{length:#x}");
        }
        // Every size and offset at its largest, one after another.
        for (base, ats) in [
            (whole.clone(), vec![0x120, 0x124, 0x41A0, 0x41A4, 0x41B0, 0x41B4]),
            (package(TITLE, &program(TITLE), false), vec![8, 0x0C, 0x10]),
        ] {
            for at in ats {
                let mut file = base.clone();
                file[at..at + 4].fill(0xFF);
                assert!(read(&file).is_err(), "{at:#x}");
            }
        }
        let mut icon = program(TITLE);
        icon[0xA08..0xA10].fill(0xFF);
        icon[0x1C0..0x1E0].fill(0);
        assert!(read(&icon).is_err());
        let mut content = package(TITLE, &program(TITLE), false);
        let size = 0x2040 + 0xA00 + 0x380 + 0x140 + 0x9C4 + 8;
        content[size..size + 8].fill(0xFF);
        assert_eq!(read(&content).unwrap_err(), CUT_SHORT);
        assert_eq!(kind(&mut Cursor::new(b"3D Studio's own .3ds".repeat(40))), None);
    }

    #[test]
    fn homebrew_is_read_with_and_without_a_name() {
        let mut file = vec![0; 0x2C];
        put(&mut file, 0, b"3DSX");
        put(&mut file, 4, &0x2Cu16.to_le_bytes());
        put(&mut file, 0x20, &0x2Cu32.to_le_bytes());
        file.extend(smdh(&[(0, "Kun japansk")]));
        let game = read(&file).unwrap();
        assert_eq!((game.kind, game.title_id), (Kind::Homebrew, None));
        assert_eq!(game.title.as_deref(), Some("Kun japansk"), "the first language there is");
        file[4] = 0x20;
        assert_eq!(read(&file).unwrap().title, None);
        file[4] = 0x2C;
        file[0x20..0x24].fill(0xFF);
        assert_eq!(read(&file).unwrap().title, None);
        let mut compressed = file;
        put(&mut compressed, 0, b"Z3DS");
        assert_eq!(read(&compressed).unwrap_err(), COMPRESSED);
    }

    #[test]
    fn extra_data_is_found_as_azahar_finds_it() {
        let mut extended = [0; 0x400];
        assert_eq!(extra_data(&extended), None);
        put(&mut extended, 0x230, &0x2A5u64.to_le_bytes());
        assert_eq!(extra_data(&extended), Some(0x2A5));
        extended[0x24F] = 2;
        assert_eq!(extra_data(&extended), Some(0x2A5), "the last of six");
        put(&mut extended, 0x240, &(0x123u64 << 20).to_le_bytes());
        assert_eq!(extra_data(&extended), Some(0x123));
    }
}
