//! Whether a game's own program is as long as its header says, for a game
//! kept as a folder, where no single file says how long the whole game is.
//! Only offsets and sizes are read, which are plain even in a program whose
//! code is encrypted.

use std::io::{Read, Seek, SeekFrom};

fn read<const N: usize>(file: &mut (impl Read + Seek), at: u64) -> Option<[u8; N]> {
    let mut bytes = [0; N];
    file.seek(SeekFrom::Start(at)).ok()?;
    file.read_exact(&mut bytes).ok()?;
    Some(bytes)
}

fn be16(bytes: &[u8], at: usize) -> u16 {
    u16::from_be_bytes([bytes[at], bytes[at + 1]])
}

fn be32(bytes: &[u8], at: usize) -> u64 {
    u64::from(u32::from_be_bytes(bytes[at..at + 4].try_into().unwrap()))
}

fn be64(bytes: &[u8], at: usize) -> u64 {
    u64::from_be_bytes(bytes[at..at + 8].try_into().unwrap())
}

/// Whether a PS3 program (EBOOT.BIN) ends before its last segment does. Its
/// SELF header says where its ELF header and its list of segments are, each
/// with an offset in this file and a size (`sce_header`, `ext_hdr` and
/// `segment_ext_header`, Crypto/unself.h, and `SELFDecrypter::LoadHeaders`,
/// unself.cpp, RPCS3/rpcs3, read 31 December 2026). A program that isn't a
/// SELF, as homebrew's may not be, is left alone.
pub fn ps3_cut_short(file: &mut (impl Read + Seek), length: u64) -> bool {
    const SELF: u16 = 1;
    let Some(header) = read::<0x70>(file, 0).filter(|header| header.starts_with(b"SCE\0") && be16(header, 10) == SELF) else {
        return false;
    };
    let (elf_at, segments_at) = (be64(&header, 0x30), be64(&header, 0x48));
    if elf_at == 0 || segments_at == 0 {
        return false;
    }
    // How many segments there are is further in for a 64-bit program.
    let count_at = |class: u8| if class == 1 { 0x2C } else { 0x38 };
    let count = read::<0x40>(file, elf_at).map(|elf| be16(&elf, count_at(elf[4])));
    // The headers come first, so a program without them ends inside them.
    let Some(count) = count else { return elf_at.saturating_add(0x40) > length };
    (0..u64::from(count)).any(|index| {
        let at = segments_at.saturating_add(index * 0x20);
        match read::<0x10>(file, at) {
            Some(segment) => {
                let (offset, size) = (be64(&segment, 0), be64(&segment, 8));
                size > 0 && offset.saturating_add(size) > length
            }
            None => at.saturating_add(0x10) > length,
        }
    })
}

/// Whether a Wii U program (.rpx) ends before its last section does, by the
/// section table its header points to. Cemu refuses a section that runs past
/// the end (`RPLFileHeader` and `RPLFileSectionEntry`, Cafe/OS/RPL/
/// rpl_structs.h, and `RPLLoader_CheckBounds` in rpl.cpp, cemu-project/Cemu,
/// read 31 December 2026).
pub fn wii_u_cut_short(file: &mut (impl Read + Seek), length: u64) -> bool {
    /// A section that takes up memory and no room in the file.
    const NOTHING_KEPT: u64 = 8;
    // An ELF for the Wii U's system says so at 7, as Cemu checks.
    let Some(header) =
        read::<0x34>(file, 0).filter(|header| header.starts_with(b"\x7fELF") && header[7..9] == [0xCA, 0xFE])
    else {
        return false;
    };
    let (table, each, count) = (be32(&header, 0x20), u64::from(be16(&header, 0x2E)), be16(&header, 0x30));
    if table == 0 || each < 0x18 {
        return false;
    }
    (0..u64::from(count)).any(|index| {
        let at = table + index * each;
        match read::<0x18>(file, at) {
            Some(section) => {
                let (offset, size) = (be32(&section, 0x10), be32(&section, 0x14));
                be32(&section, 4) != NOTHING_KEPT && offset > 0 && size > 0 && offset + size > length
            }
            None => at + 0x18 > length,
        }
    })
}

/// Whether a GameCube or Wii program (main.dol) ends before the last of its
/// eighteen sections does: their offsets come first and their sizes at 0x90
/// (`DolHeader`, Core/Boot/DolReader.h, and `DolReader::Initialize`, Dolphin
/// 2609a, which refuses such a one).
pub fn dol_cut_short(file: &mut (impl Read + Seek), length: u64) -> bool {
    let Some(header) = read::<0xD8>(file, 0) else { return length < 0xD8 };
    (0..18).any(|section| {
        let (offset, size) = (be32(&header, section * 4), be32(&header, 0x90 + section * 4));
        size > 0 && offset + size > length
    })
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::io::Cursor;

    /// A PS3 program with these segments, each an offset and a size, and as
    /// long as its last one needs.
    pub(crate) fn ps3(segments: &[(u64, u64)]) -> Vec<u8> {
        let end = segments.iter().map(|(offset, size)| offset + size).max().unwrap_or(0);
        let mut bytes = vec![0u8; (end as usize).max(0x400)];
        bytes[..4].copy_from_slice(b"SCE\0");
        bytes[11] = 1;
        bytes[0x30..0x38].copy_from_slice(&0x90u64.to_be_bytes());
        bytes[0x48..0x50].copy_from_slice(&0x200u64.to_be_bytes());
        bytes[0x90..0x95].copy_from_slice(b"\x7fELF\x02");
        bytes[0x90 + 0x38..0x90 + 0x3A].copy_from_slice(&(segments.len() as u16).to_be_bytes());
        for (index, (offset, size)) in segments.iter().enumerate() {
            let at = 0x200 + index * 0x20;
            bytes[at..at + 8].copy_from_slice(&offset.to_be_bytes());
            bytes[at + 8..at + 16].copy_from_slice(&size.to_be_bytes());
        }
        bytes
    }

    /// A Wii U program with these sections: a type, an offset and a size.
    pub(crate) fn wii_u(sections: &[(u32, u32, u32)]) -> Vec<u8> {
        let kept = sections.iter().filter(|(kind, ..)| *kind != 8);
        let end = kept.map(|(_, offset, size)| offset + size).max().unwrap_or(0);
        let mut bytes = vec![0u8; (end as usize).max(0x400)];
        bytes[..9].copy_from_slice(b"\x7fELF\x01\x02\x01\xCA\xFE");
        bytes[0x20..0x24].copy_from_slice(&0x40u32.to_be_bytes());
        bytes[0x2E..0x30].copy_from_slice(&0x28u16.to_be_bytes());
        bytes[0x30..0x32].copy_from_slice(&(sections.len() as u16).to_be_bytes());
        for (index, (kind, offset, size)) in sections.iter().enumerate() {
            let at = 0x40 + index * 0x28;
            for (place, value) in [(4, kind), (0x10, offset), (0x14, size)] {
                bytes[at + place..at + place + 4].copy_from_slice(&value.to_be_bytes());
            }
        }
        bytes
    }

    pub(crate) fn dol(sections: &[(u32, u32)]) -> Vec<u8> {
        let end = sections.iter().map(|(offset, size)| offset + size).max().unwrap_or(0);
        let mut bytes = vec![0u8; (end as usize).max(0x100)];
        for (index, (offset, size)) in sections.iter().enumerate() {
            bytes[index * 4..index * 4 + 4].copy_from_slice(&offset.to_be_bytes());
            bytes[0x90 + index * 4..0x94 + index * 4].copy_from_slice(&size.to_be_bytes());
        }
        bytes
    }

    type Check = fn(&mut Cursor<Vec<u8>>, u64) -> bool;

    fn says(check: Check, bytes: &[u8]) -> bool {
        check(&mut Cursor::new(bytes.to_vec()), bytes.len() as u64)
    }

    #[test]
    fn a_program_is_cut_short_only_when_a_part_of_it_runs_past_the_end() {
        let cases: [(Check, Vec<u8>); 3] = [
            (ps3_cut_short, ps3(&[(0x900, 0x1000), (0x1900, 0x333), (0, 0)])),
            // The one that keeps nothing says a size far past the end.
            (wii_u_cut_short, wii_u(&[(0, 0, 0), (1, 0x400, 0x1000), (8, 0x1400, 0x90_0000), (3, 0x1400, 0x21)])),
            (dol_cut_short, dol(&[(0x100, 0x800), (0x900, 0x20), (0, 0)])),
        ];
        for (check, whole) in cases {
            assert!(!says(check, &whole));
            // More after the end is odd, and still whole.
            assert!(!says(check, &[whole.as_slice(), &[0; 77]].concat()));
            assert!(says(check, &whole[..whole.len() - 1]));
            assert!(says(check, &whole[..whole.len() / 2]));
        }
    }

    #[test]
    fn a_program_cut_inside_its_own_headers_is_cut_short() {
        assert!(says(ps3_cut_short, &ps3(&[(0x900, 0x1000)])[..0xA0]));
        assert!(says(ps3_cut_short, &ps3(&[(0x900, 0x1000)])[..0x208]));
        assert!(says(wii_u_cut_short, &wii_u(&[(1, 0x400, 0x1000)])[..0x50]));
        assert!(says(dol_cut_short, &dol(&[(0x100, 0x800)])[..0x80]));
    }

    #[test]
    fn a_program_of_another_kind_is_left_alone() {
        for check in [ps3_cut_short as Check, wii_u_cut_short] {
            assert!(!says(check, b"\x7fELF\x02\x02\x01\x66 homebrew's own"));
            assert!(!says(check, &[0u8; 0x200]));
            assert!(!says(check, b""));
        }
        // One that says nothing of where its segments are.
        let mut bare = ps3(&[(0x900, 0x1000)]);
        bare[0x48..0x50].fill(0);
        bare.truncate(0x400);
        assert!(!says(ps3_cut_short, &bare));
    }

    /// Reads real PS3 programs without changing them: every one under
    /// OMOIO_PS3_PROGRAMS, such as RPCS3's own folder, which holds hundreds
    /// of Sony's.
    #[test]
    #[ignore]
    fn no_real_ps3_program_is_said_to_be_cut_short() {
        let mut left = vec![std::path::PathBuf::from(std::env::var("OMOIO_PS3_PROGRAMS").unwrap())];
        let mut read = 0;
        while let Some(at) = left.pop() {
            for entry in std::fs::read_dir(&at).unwrap().flatten() {
                let path = entry.path();
                if path.is_dir() {
                    left.push(path);
                } else if crate::backends::first_bytes(&path, 4).is_some_and(|start| start == b"SCE\0") {
                    let mut file = std::fs::File::open(&path).unwrap();
                    let length = file.metadata().unwrap().len();
                    assert!(!ps3_cut_short(&mut file, length), "{}", path.display());
                    read += 1;
                }
            }
        }
        println!("{read} read");
        assert!(read > 0);
    }
}
