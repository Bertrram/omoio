//! A PS3 game's trophies, from the files a trophy set is made of.
//!
//! Facts read in RPCS3's source (RPCS3/rpcs3 7172747, 22 December 2026) and
//! checked against the six sets on a real install and the two TROPHY.TRP in
//! their games' dumps:
//!
//! - A game brings each set as `TROPDIR/<NPWR id>/TROPHY.TRP`, a plain
//!   archive (Loader/TRP.h): big-endian, the magic DC A2 4D 00, the file
//!   count at byte 16, then from byte 64 one 64-byte entry a file, its name
//!   in 32 bytes, its offset and its size in 8 each. Nothing in it is
//!   encrypted, only signed.
//! - The words are in its SFM files, XML with a `trophy` for each: `id`,
//!   `ttype` (P, G, S or B), `hidden` ("yes" or "no"), and inside it `name`
//!   and `detail`. A set with add-ons also has a `group` for each, with a
//!   `name` and `detail` of its own (rpcs3qt/trophy_manager_dialog.cpp),
//!   which are no trophy's. TROP.SFM is the set's own language and TROP_05.SFM, say,
//!   Italian, by the PS3's number for it. The archive's TROPCONF.SFM has no
//!   words; the one RPCS3 installs is the language's file under that name
//!   (`sceNpTrophyRegisterContext`, Emu/Cell/Modules/sceNpTrophy.cpp).
//! - TROPUSR.DAT, which RPCS3 writes, says what is unlocked
//!   (Loader/TROPUSR.h): big-endian, the magic 81 8F 54 AD, the table count
//!   at byte 8, then from byte 48 one 32-byte header a table, with its type,
//!   its entries' size without their own 16-byte header, their count at byte
//!   12 and where they start at byte 16. In table 6 an entry has the
//!   trophy's id at byte 16, 1 at byte 20 once unlocked, and at byte 40 when,
//!   in microseconds of UTC since the year 1 (`cellRtcGetCurrentTick`,
//!   Emu/Cell/Modules/cellRtc.cpp).

use serde::Serialize;
use std::collections::HashMap;
use std::io::{Read, Seek, SeekFrom};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Grade {
    Platinum,
    Gold,
    Silver,
    Bronze,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Trophy {
    pub id: u32,
    pub name: String,
    pub detail: String,
    /// `None` for one RPCS3 wouldn't know either.
    pub grade: Option<Grade>,
    /// Its name and what it takes are kept secret until it is unlocked.
    pub hidden: bool,
    pub unlocked: bool,
    /// Seconds since the epoch.
    pub unlocked_at: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct TrophySet {
    /// The NPWR id, "NPWR03657_00".
    pub id: String,
    pub title: String,
    pub trophies: Vec<Trophy>,
}

/// What a game's page shows of its trophies.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Trophies {
    /// Nearly always one. A disc of several games can bring one for each.
    pub sets: Vec<TrophySet>,
    /// The game has a set Omoio can't read until the game has run: one in an
    /// encrypted disc image, which RPCS3 unpacks as the game starts.
    pub waiting: bool,
    /// The game's files can't be found, so a set, or whether it has any,
    /// can't be read.
    pub missing: bool,
}

/// Seconds from the year 1, where the PS3 counts from, to 1970.
const YEAR_1_TO_1970: u64 = 62_135_596_800;

/// Whether a folder is named as a trophy set is: "NPWR03657_00".
pub fn is_set_id(name: &str) -> bool {
    let Some((number, edition)) = name.strip_prefix("NPWR").and_then(|rest| rest.split_once('_')) else {
        return false;
    };
    let digits = |text: &str, count: usize| text.len() == count && text.bytes().all(|b| b.is_ascii_digit());
    digits(number, 5) && digits(edition, 2)
}

/// The set an SFM file describes, every trophy locked. `None` when it holds
/// no trophies with names.
pub fn read_set(id: &str, sfm: &[u8]) -> Option<TrophySet> {
    use quick_xml::events::Event;
    let text = String::from_utf8_lossy(sfm);
    let mut reader = quick_xml::Reader::from_str(text.trim_start_matches('\u{feff}'));
    let mut set = TrophySet { id: id.to_string(), title: String::new(), trophies: Vec::new() };
    let mut in_trophy = false;
    while let Ok(event) = reader.read_event() {
        let start = match event {
            Event::Start(start) => start,
            Event::End(end) if end.name().as_ref() == b"trophy" => {
                in_trophy = false;
                continue;
            }
            Event::Eof => break,
            _ => continue,
        };
        match start.name().as_ref() {
            b"trophy" => {
                let attribute = |name: &str| {
                    let found = start.try_get_attribute(name).ok().flatten();
                    found.map(|found| String::from_utf8_lossy(&found.value).into_owned()).unwrap_or_default()
                };
                let Ok(id) = attribute("id").trim().parse() else {
                    continue;
                };
                set.trophies.push(Trophy {
                    id,
                    name: String::new(),
                    detail: String::new(),
                    grade: match attribute("ttype").as_str() {
                        "P" => Some(Grade::Platinum),
                        "G" => Some(Grade::Gold),
                        "S" => Some(Grade::Silver),
                        "B" => Some(Grade::Bronze),
                        _ => None,
                    },
                    hidden: attribute("hidden").starts_with('y'),
                    unlocked: false,
                    unlocked_at: None,
                });
                in_trophy = true;
            }
            tag @ (b"title-name" | b"name" | b"detail") => {
                let Ok(raw) = reader.read_text(start.name()) else {
                    break;
                };
                let raw = String::from_utf8_lossy(&raw);
                let words = quick_xml::escape::unescape(&raw).map_or_else(|_| raw.to_string(), |words| words.into_owned());
                let words = words.trim().to_string();
                match (tag, set.trophies.last_mut().filter(|_| in_trophy)) {
                    (b"title-name", _) => set.title = words,
                    (b"name", Some(trophy)) => trophy.name = words,
                    (b"detail", Some(trophy)) => trophy.detail = words,
                    _ => {}
                }
            }
            _ => {}
        }
    }
    set.trophies.iter().any(|trophy| !trophy.name.is_empty()).then_some(set)
}

fn u32_at(bytes: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_be_bytes(bytes.get(at..at.checked_add(4)?)?.try_into().ok()?))
}

fn u64_at(bytes: &[u8], at: usize) -> Option<u64> {
    Some(u64::from_be_bytes(bytes.get(at..at.checked_add(8)?)?.try_into().ok()?))
}

/// The trophies a TROPUSR.DAT has as unlocked, by id, each with when, in
/// seconds since the epoch, if it says. What can't be read counts as locked.
pub fn unlocked(tropusr: &[u8]) -> HashMap<u32, Option<u64>> {
    let mut found = HashMap::new();
    if u32_at(tropusr, 0) != Some(0x818F_54AD) {
        return found;
    }
    let tables = u32_at(tropusr, 8).unwrap_or(0) as usize;
    // A table past the end of the file reads as none, whatever count a
    // damaged header gives.
    for table in (0..tables).map(|index| 48 + index * 32).take_while(|at| at + 32 <= tropusr.len()) {
        if u32_at(tropusr, table) != Some(6) {
            continue;
        }
        let (Some(size), Some(count), Some(start)) =
            (u32_at(tropusr, table + 4), u32_at(tropusr, table + 12), u64_at(tropusr, table + 16))
        else {
            continue;
        };
        let entries = tropusr.get(usize::try_from(start).unwrap_or(usize::MAX)..).unwrap_or_default();
        for entry in entries.chunks_exact(size as usize + 16).take(count as usize) {
            if let (Some(id), Some(1..)) = (u32_at(entry, 16), u32_at(entry, 20)) {
                let at = u64_at(entry, 40).and_then(|ticks| (ticks / 1_000_000).checked_sub(YEAR_1_TO_1970));
                found.insert(id, at);
            }
        }
    }
    found
}

/// The most of a file in a TROPHY.TRP read. Its SFM files are a few
/// kilobytes and its pictures about a hundred.
const LARGEST_FILE: u64 = 4 << 20;
/// The most files looked through in a TROPHY.TRP. A set has at most 128
/// trophies, a picture for each, and twenty languages.
const MOST_FILES: u32 = 1024;

/// The first of `names` the TROPHY.TRP starting at byte `at` of `file` has.
/// `None` for one that has none of them, or is encrypted.
pub fn packed(file: &mut (impl Read + Seek), at: u64, names: &[&str]) -> Option<Vec<u8>> {
    let mut read = |from: u64, size: usize| -> Option<Vec<u8>> {
        file.seek(SeekFrom::Start(at.checked_add(from)?)).ok()?;
        let mut bytes = vec![0; size];
        file.read_exact(&mut bytes).ok()?;
        Some(bytes)
    };
    let header = read(0, 64)?;
    if u32_at(&header, 0) != Some(0xDCA2_4D00) {
        return None;
    }
    let count = u32_at(&header, 16)?.min(MOST_FILES);
    let entries = read(64, count as usize * 64)?;
    let entry = names.iter().find_map(|name| {
        entries.chunks_exact(64).find(|entry| {
            let own = entry[..32].split(|b| *b == 0).next().unwrap_or_default();
            own.eq_ignore_ascii_case(name.as_bytes())
        })
    })?;
    let size = u64_at(entry, 40).filter(|size| *size <= LARGEST_FILE)?;
    read(u64_at(entry, 32)?, size as usize)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::io::Cursor;

    pub(crate) const SFM: &str = r#"<!--Sce-Np-Trophy-Signature: 00-->
<trophyconf version="1.1" policy="large">
 <npcommid>NPWR00001_00</npcommid>
 <title-name>Bits &amp; Pieces</title-name>
 <title-detail>Not the title</title-detail>
 <trophy id="000" hidden="no" ttype="P" pid="-1">
  <name>All of it</name>
  <detail>Get &quot;everything&quot;.</detail>
 </trophy>
 <trophy id="001" hidden="yes" ttype="B" pid="000">
  <name>A surprise</name>
  <detail>Find it.</detail>
 </trophy>
</trophyconf>"#;

    /// A TROPUSR.DAT as RPCS3 lays one out, with `trophies` as id and when it
    /// was unlocked in seconds since the epoch, locked for `None`.
    pub(crate) fn tropusr(trophies: &[(u32, Option<u64>)]) -> Vec<u8> {
        let count = trophies.len() as u32;
        let words = |bytes: &mut Vec<u8>, words: &[u32]| words.iter().for_each(|w| bytes.extend(w.to_be_bytes()));
        let mut bytes = Vec::new();
        words(&mut bytes, &[0x818F_54AD, 0x1_0000, 2, 0]);
        bytes.resize(48, 0);
        words(&mut bytes, &[4, 80, 1, count, 0, 112, 0, 0]);
        words(&mut bytes, &[6, 96, 1, count, 0, 112 + count * 96, 0, 0]);
        for (id, _) in trophies {
            words(&mut bytes, &[4, 80, *id, 0, *id, 4]);
            bytes.resize(bytes.len() + 72, 0);
        }
        for (id, at) in trophies {
            words(&mut bytes, &[6, 96, *id, 0, *id, u32::from(at.is_some()), 0, 0]);
            let ticks = at.map_or(0, |at| (at + YEAR_1_TO_1970) * 1_000_000 + 7);
            bytes.extend(ticks.to_be_bytes());
            bytes.extend(ticks.to_be_bytes());
            bytes.resize(bytes.len() + 64, 0);
        }
        bytes
    }

    /// A TROPHY.TRP holding `files`.
    pub(crate) fn trp(files: &[(&str, &[u8])]) -> Vec<u8> {
        let mut bytes = vec![0; 64 + files.len() * 64];
        bytes[..4].copy_from_slice(&[0xDC, 0xA2, 0x4D, 0]);
        bytes[16..20].copy_from_slice(&(files.len() as u32).to_be_bytes());
        for (index, (name, content)) in files.iter().enumerate() {
            let entry = 64 + index * 64;
            let start = bytes.len() as u64;
            bytes[entry..entry + name.len()].copy_from_slice(name.as_bytes());
            bytes[entry + 32..entry + 40].copy_from_slice(&start.to_be_bytes());
            bytes[entry + 40..entry + 48].copy_from_slice(&(content.len() as u64).to_be_bytes());
            bytes.extend_from_slice(content);
        }
        bytes
    }

    #[test]
    fn a_sets_words_grades_and_secrets_are_read() {
        let set = read_set("NPWR00001_00", SFM.as_bytes()).unwrap();
        assert_eq!(set.title, "Bits & Pieces");
        assert_eq!(set.trophies.len(), 2);
        let first = &set.trophies[0];
        assert_eq!((first.id, first.name.as_str(), first.detail.as_str()), (0, "All of it", "Get \"everything\"."));
        assert_eq!((first.grade, first.hidden, first.unlocked), (Some(Grade::Platinum), false, false));
        assert_eq!((set.trophies[1].grade, set.trophies[1].hidden), (Some(Grade::Bronze), true));
        // The archive's own TROPCONF.SFM lists the trophies without words.
        assert_eq!(read_set("NPWR00001_00", br#"<trophyconf><trophy id="000" ttype="P"></trophy></trophyconf>"#), None);
        assert_eq!(read_set("NPWR00001_00", b"\x9a\x13 scrambled"), None);
    }

    #[test]
    fn an_add_ons_name_is_never_a_trophys() {
        let group = r#"<group id="001"><name>Add-on</name><detail>Its own words</detail></group>"#;
        let later = r#"<trophy id="002" ttype="S" gid="001"><name>Later</name><detail>In the add-on.</detail></trophy>"#;
        let last = "</trophyconf>";
        let plain = read_set("NPWR00001_00", SFM.replace(last, &format!("{later}{last}")).as_bytes()).unwrap();
        assert_eq!((plain.trophies.len(), plain.trophies[2].name.as_str()), (3, "Later"));
        for grouped in [
            SFM.replace(last, &format!("{group}{later}{last}")),
            SFM.replace(last, &format!("{later}{group}{last}")),
            SFM.replace(last, &format!("{later}{last}")).replacen(" <trophy", &format!("{group} <trophy"), 1),
        ] {
            assert_eq!(read_set("NPWR00001_00", grouped.as_bytes()).unwrap(), plain);
        }
        // One without a number is left out, and its words with it.
        let unnumbered = SFM.replace(r#"id="001""#, "");
        assert_eq!(read_set("NPWR00001_00", unnumbered.as_bytes()).unwrap().trophies, plain.trophies[..1]);
    }

    #[test]
    fn what_is_unlocked_and_when_is_read() {
        let bytes = tropusr(&[(0, None), (1, Some(1_791_378_980)), (2, None)]);
        assert_eq!(unlocked(&bytes), HashMap::from([(1, Some(1_791_378_980))]));
        // Cut short, or with a count or a place that can't be, it gives what
        // it has and never fails.
        assert!(unlocked(&bytes[..bytes.len() - 150]).is_empty());
        let mut wild = bytes.clone();
        wild[8..12].copy_from_slice(&u32::MAX.to_be_bytes());
        wild[80 + 12..80 + 16].copy_from_slice(&u32::MAX.to_be_bytes());
        assert_eq!(unlocked(&wild).len(), 1);
        wild[80 + 16..80 + 24].copy_from_slice(&u64::MAX.to_be_bytes());
        assert!(unlocked(&wild).is_empty());
        assert!(unlocked(b"").is_empty());
    }

    #[test]
    fn a_file_is_taken_out_of_an_archive_wherever_it_starts() {
        let archive = trp(&[("TROPCONF.SFM", b"no words"), ("TROP.SFM", b"english"), ("TROP_14.SFM", b"dansk")]);
        let mut image = vec![7; 100];
        image.extend_from_slice(&archive);
        let mut file = Cursor::new(image);
        assert_eq!(packed(&mut file, 100, &["TROP_14.SFM", "TROP.SFM"]).unwrap(), b"dansk");
        assert_eq!(packed(&mut file, 100, &["TROP_05.SFM", "TROP.SFM"]).unwrap(), b"english");
        assert_eq!(packed(&mut file, 100, &["TROP000.PNG"]), None);
        assert_eq!(packed(&mut file, 0, &["TROP.SFM"]), None, "not an archive");
    }

    #[test]
    fn a_sets_folder_is_known_by_its_name() {
        assert!(is_set_id("NPWR03657_00"));
        for other in ["NPWR03657", "NPWR0365_00", "NPWR03657_00.tmp", "BLES01689", "..", "NPWR../.._00"] {
            assert!(!is_set_id(other), "{other}");
        }
    }
}
