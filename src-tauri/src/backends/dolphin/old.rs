//! What a Dolphin the player had before Omoio holds, for bringing it over
//! (crate::bring_over). Everything here only reads. One Dolphin runs both of
//! its consoles, so its Wii half answers for both.
//!
//! Read in Dolphin's source at 2609a, 25 December 2026. In the Wii's storage
//! only `title` is looked in, and there only games' `data`.

use super::saves::{gamecube_code, has_files, GAMECUBE_REGIONS, WII_TITLE_KINDS};
use super::{disc, ini};
use crate::backends::{old_places, Holds, OldCopy, OldSaves, SaveFolder};
use crate::core::console::Console;
use crate::core::types::drive_is_away;
use crate::import::{find_dumps, SCAN_DEPTH};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use tauri::{AppHandle, Manager};
use windows::Win32::System::Registry::HKEY_CURRENT_USER;

const EXE: &str = "Dolphin.exe";

/// What decides a Dolphin's folder apart from its own (`SetUserDirectory`,
/// UICommon/UICommon.cpp lines 304 to 483).
#[derive(Default)]
pub struct Pc {
    /// `LocalUserConfig`: every Dolphin keeps its things beside itself.
    beside: bool,
    /// `UserConfigPath`: the folder Dolphin wrote down.
    told: Option<PathBuf>,
    documents: Option<PathBuf>,
    appdata: Option<PathBuf>,
}

impl Pc {
    pub fn this(app: &AppHandle) -> Self {
        const KEY: &str = r"Software\Dolphin Emulator";
        Self {
            beside: old_places::registry_number(HKEY_CURRENT_USER, KEY, "LocalUserConfig").is_some_and(|on| on != 0),
            told: old_places::registry_text(HKEY_CURRENT_USER, KEY, "UserConfigPath").map(PathBuf::from),
            documents: app.path().document_dir().ok(),
            appdata: app.path().data_dir().ok(),
        }
    }

    /// The folder of the Dolphin in `program`, or of one whose program isn't
    /// known.
    fn user_of(&self, program: Option<&Path>) -> Option<PathBuf> {
        let own = program.map(|folder| folder.join("User"));
        if self.beside || program.is_some_and(|folder| folder.join("portable.txt").exists()) {
            return own;
        }
        let named = |folder: &Option<PathBuf>| folder.as_ref().map(|folder| folder.join("Dolphin Emulator")).filter(|dir| dir.is_dir());
        self.told.clone().or_else(|| named(&self.documents)).or_else(|| named(&self.appdata)).or(own)
    }
}

pub fn copies(app: &AppHandle) -> Vec<OldCopy> {
    let pc = Pc::this(app);
    let programs = old_places::programs(app, EXE, "dolphin");
    let with_program = programs.iter().filter_map(|program| picked(program.parent()?, &pc)?.ok());
    let without = pc.user_of(None).and_then(|user| picked(&user, &pc)?.ok());
    with_program.chain(without).collect()
}

/// A folder with Dolphin in it, or its user folder.
pub fn picked(folder: &Path, pc: &Pc) -> Option<Result<OldCopy, String>> {
    let copy = |data: PathBuf, program: Option<PathBuf>| OldCopy { console: Console::Wii, data, program, exe: EXE, user: None };
    if is_user(folder) {
        let beside = folder.parent().map(|parent| parent.join(EXE)).filter(|program| program.is_file());
        return Some(Ok(copy(folder.to_path_buf(), beside)));
    }
    let program = folder.join(EXE);
    program.is_file().then(|| {
        let user = pc.user_of(Some(folder)).filter(|user| is_user(user));
        let user = user.ok_or("This Dolphin hasn't saved anything yet, so there is nothing to bring over.")?;
        Ok(copy(user, Some(program)))
    })
}

fn is_user(folder: &Path) -> bool {
    settings_of(folder).is_file()
}

fn settings_of(user: &Path) -> PathBuf {
    user.join("Config").join("Dolphin.ini")
}

/// Dolphin.ini, read for the folders it moves and the games' (Core/Config/
/// MainSettings.cpp lines 68 to 105 and 333 to 368; UICommon.cpp lines 102 to
/// 118).
struct Settings(String);

impl Settings {
    fn text(&self, section: &str, key: &str) -> Option<String> {
        ini::get(&self.0, section, key).filter(|value| !value.is_empty())
    }

    fn folder(&self, section: &str, key: &str) -> Option<PathBuf> {
        self.text(section, key).map(PathBuf::from)
    }

    /// Where a slot's card keeps its saves as files, by the name of each
    /// region's folder in Omoio's. A folder set by hand gets the region at
    /// its end, and there Japan is JPN (MainSettings.cpp lines 848 to 901).
    fn cards(&self, user: &Path, slot: char) -> Vec<(&'static str, PathBuf)> {
        let set = self.text("Core", &format!("GCIFolder{slot}Path"));
        let base = set.map(|set| {
            let set = set.replace('\\', "/");
            let set = set.trim_end_matches('/');
            let ending = ["/USA", "/JPN", "/EUR", "/DEV"].iter().find_map(|&region| set.strip_suffix(region));
            PathBuf::from(ending.unwrap_or(set))
        });
        let folder = |region: &'static str| match &base {
            Some(base) => base.join(if region == "JAP" { "JPN" } else { region }),
            None => user.join("GC").join(region).join(format!("Card {slot}")),
        };
        GAMECUBE_REGIONS.iter().map(|&region| (region, folder(region))).collect()
    }
}

/// How a slot is filled (`EXIDeviceType`, Core/HW/EXI/EXI_Device.h line 25).
/// Slot A holds a folder of files and slot B nothing unless told otherwise
/// (MainSettings.cpp lines 133 to 136).
const ONE_FILE: &str = "1";
const FOLDER: &str = "8";

/// The files with a whole save in them: a header, then as many blocks as it
/// says. Dolphin refuses any other (Core/HW/GCMemcard/GCIFile.cpp lines 44 to
/// 55).
fn whole_gamecube_saves(card: &Path) -> Vec<(String, PathBuf)> {
    let whole = |path: &Path| {
        let blocks = start_of(path, 0x3A).map(|held| u16::from_be_bytes([held[0x38], held[0x39]]));
        let size = path.metadata().map(|file| file.len()).ok();
        blocks.is_some_and(|blocks| size == Some(0x40 + u64::from(blocks) * 0x2000))
    };
    let mut found: Vec<_> = std::fs::read_dir(card)
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| whole(path))
        .filter_map(|path| Some((gamecube_code(&path)?, path)))
        .collect();
    found.sort();
    found
}

fn start_of(path: &Path, length: usize) -> Option<Vec<u8>> {
    use std::io::Read;
    let mut held = vec![0; length];
    std::fs::File::open(path).ok()?.read_exact(&mut held).ok()?;
    Some(held)
}

/// The first line a GameCube save shows on the console, 32 bytes at the place
/// the header gives (Core/HW/GCMemcard/GCMemcard.cpp lines 512 to 539).
fn gamecube_title(save: &Path, japanese: bool) -> Option<String> {
    let held = std::fs::read(save).ok()?;
    let at = 0x40 + u32::from_be_bytes(held.get(0x3C..0x40)?.try_into().ok()?) as usize;
    Some(disc::decode_title(held.get(at..at.checked_add(32)?)?, japanese)).filter(|title| !title.is_empty())
}

/// The name in a Wii save's banner, UTF-16 from 0x20 (`Header`, DiscIO/
/// WiiSaveBanner.h).
fn wii_title(data: &Path) -> Option<String> {
    let held = start_of(&data.join("banner.bin"), 0x60)?;
    let units: Vec<u16> = held[0x20..].chunks_exact(2).map(|pair| u16::from_be_bytes([pair[0], pair[1]])).collect();
    let end = units.iter().position(|&unit| unit == 0).unwrap_or(units.len());
    let title = String::from_utf16_lossy(&units[..end]).split_whitespace().collect::<Vec<_>>().join(" ");
    (held.starts_with(b"WIBN") && !title.is_empty()).then_some(title)
}

fn gamecube_saves(cards: &[(&'static str, PathBuf)]) -> Vec<OldSaves> {
    let mut games: BTreeMap<String, Vec<SaveFolder>> = BTreeMap::new();
    for (region, card) in cards {
        for (code, save) in whole_gamecube_saves(card) {
            let folders = games.entry(code).or_default();
            match folders.iter_mut().find(|folder| folder.kept_as == *region) {
                Some(folder) => folder.saves.push(save),
                None => folders.push(SaveFolder { kept_as: region.to_string(), path: card.clone(), saves: vec![save] }),
            }
        }
    }
    games
        .into_iter()
        .map(|(id, theirs)| OldSaves {
            console: Console::GameCube,
            name: gamecube_title(&theirs[0].saves[0], id.ends_with('J')),
            id,
            theirs,
            adapt: None,
        })
        .collect()
}

/// Each disc game's `data` (Common/NandPaths.cpp lines 63 to 72). Dolphin
/// makes an empty one at every start.
fn wii_saves(nand: &Path) -> Vec<OldSaves> {
    let mut games: BTreeMap<String, Vec<SaveFolder>> = BTreeMap::new();
    for kind in WII_TITLE_KINDS {
        for title in std::fs::read_dir(nand.join("title").join(kind)).into_iter().flatten().flatten() {
            let name = title.file_name().to_string_lossy().into_owned();
            let Some(code) = u32::from_str_radix(&name, 16).ok().filter(|_| name.len() == 8).map(u32::to_be_bytes) else {
                continue;
            };
            let data = title.path().join("data");
            if code.iter().all(u8::is_ascii_alphanumeric) && has_files(&data) {
                let code = code.iter().map(|&byte| byte as char).collect();
                games.entry(code).or_default().push(SaveFolder { kept_as: kind.to_string(), path: title.path(), saves: vec![data] });
            }
        }
    }
    games
        .into_iter()
        .map(|(id, theirs)| OldSaves {
            console: Console::Wii,
            id,
            name: theirs.iter().find_map(|folder| wii_title(&folder.saves[0])),
            theirs,
            adapt: None,
        })
        .collect()
}

/// The folders Dolphin lists its games from, only as deep as it looks in them
/// (Core/Config/UISettings.cpp line 17), and the one it starts with. Folders
/// taken off its list leave empty keys past the count.
fn games(settings: &Settings, holds: &mut Holds, cancel: &AtomicBool) {
    let count: usize = settings.text("General", "ISOPaths").and_then(|count| count.parse().ok()).unwrap_or(0);
    let deep = match settings.text("General", "RecursiveISOPaths") {
        Some(on) if on.eq_ignore_ascii_case("true") => SCAN_DEPTH,
        _ => 1,
    };
    let folders = (0..count.min(1000)).filter_map(|n| settings.folder("General", &format!("ISOPath{n}")));
    for place in folders.chain(settings.folder("Core", "DefaultISO")) {
        if drive_is_away(&place) {
            holds.away.push(place);
        } else if place.is_dir() {
            holds.games.extend(find_dumps(&place, deep, cancel, &mut |_| {}));
        } else {
            holds.games.push(place);
        }
    }
    holds.games.sort();
    holds.games.dedup();
}

pub fn look(old: &OldCopy, cancel: &AtomicBool) -> Holds {
    let user = &old.data;
    let text = std::fs::read(settings_of(user)).map(|held| String::from_utf8_lossy(&held).into_owned()).unwrap_or_default();
    let settings = Settings(text.trim_start_matches('\u{feff}').to_string());
    let mut holds = Holds::default();
    games(&settings, &mut holds, cancel);

    let nand = settings.folder("General", "NANDRootPath").unwrap_or_else(|| user.join("Wii"));
    let one_file = settings.text("Core", "SlotA").is_some_and(|kind| kind == ONE_FILE);
    let cards = if one_file { Vec::new() } else { settings.cards(user, 'A') };
    let away = std::iter::once(&nand).chain(cards.iter().map(|(_, card)| card)).find(|place| drive_is_away(place));
    holds.problem = away.map(|place| old_places::saves_away("Dolphin", place));
    holds.saves = gamecube_saves(&cards);
    holds.saves.extend(wii_saves(&nand));

    // Made the first time its portal window opens (DolphinQt/SkylanderPortal/
    // SkylanderPortalWindow.cpp lines 65 to 80).
    holds.figures = Some(settings.folder("General", "SkylandersCollectionPath").unwrap_or_else(|| user.join("Skylanders")));

    let anything_in = |folder: PathBuf| std::fs::read_dir(folder).is_ok_and(|mut entries| entries.next().is_some());
    let other_slot = settings.text("Core", "SlotB").is_some_and(|kind| kind == FOLDER)
        && settings.cards(user, 'B').iter().any(|(_, card)| !whole_gamecube_saves(card).is_empty());
    holds.stays = [
        Some(old_places::CONTROLLERS),
        Some(old_places::SETTINGS),
        anything_in(user.join("StateSaves")).then_some(old_places::SAVE_STATES),
        anything_in(nand.join("title").join("00010001")).then_some("Wii channels and WiiWare. Omoio plays disc games."),
        one_file.then_some("GameCube saves on a memory card kept as one file. Omoio can't read those yet."),
        other_slot.then_some("GameCube saves on the memory card in slot B. Omoio plays from the one in slot A."),
    ]
    .into_iter()
    .flatten()
    .map(str::to_string)
    .collect();
    holds
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::backends::old_places::tests::Folder;

    /// A save of one block as a card folder holds it, saying `title`.
    pub(crate) fn whole_gci(game: &str, name: &str, title: &str) -> Vec<u8> {
        let mut held = vec![0; 0x40 + 0x2000];
        held[..4].copy_from_slice(game.as_bytes());
        held[4..6].copy_from_slice(b"01");
        held[8..8 + name.len()].copy_from_slice(name.as_bytes());
        held[0x38..0x3A].copy_from_slice(&1u16.to_be_bytes());
        held[0x3C..0x40].copy_from_slice(&16u32.to_be_bytes());
        held[0x50..0x50 + title.len()].copy_from_slice(title.as_bytes());
        held
    }

    fn banner(title: &str) -> Vec<u8> {
        let mut held = b"WIBN".to_vec();
        held.resize(0x20, 0);
        held.extend(title.encode_utf16().flat_map(u16::to_be_bytes));
        held.resize(0xA0, 0);
        held
    }

    fn looked(at: &Folder) -> Holds {
        look(&picked(&at.0, &Pc::default()).unwrap().unwrap(), &AtomicBool::new(false))
    }

    #[test]
    fn the_user_folder_is_found_in_dolphins_own_order() {
        let at = Folder::new("dolphin-order");
        let dolphin = at.0.join("Dolphin");
        at.file("Dolphin/Dolphin.exe", b"");
        for user in ["Dolphin/User", "told", "Documents/Dolphin Emulator", "AppData/Dolphin Emulator"] {
            at.file(&format!("{user}/Config/Dolphin.ini"), b"");
        }
        let mut pc = Pc {
            beside: true,
            told: Some(at.0.join("told")),
            documents: Some(at.0.join("Documents")),
            appdata: Some(at.0.join("AppData")),
        };
        let user = |pc: &Pc| picked(&dolphin, pc).unwrap().unwrap().data;
        assert_eq!(user(&pc), dolphin.join("User"));
        pc.beside = false;
        assert_eq!(user(&pc), at.0.join("told"));
        pc.told = None;
        assert_eq!(user(&pc), at.0.join("Documents").join("Dolphin Emulator"));
        pc.documents = None;
        assert_eq!(user(&pc), at.0.join("AppData").join("Dolphin Emulator"));
        assert_eq!(pc.user_of(None), Some(at.0.join("AppData").join("Dolphin Emulator")));
        at.file("Dolphin/portable.txt", b"");
        assert_eq!(user(&pc), dolphin.join("User"));

        let itself = picked(&dolphin.join("User"), &pc).unwrap().unwrap();
        assert_eq!(itself.program, Some(dolphin.join(EXE)));
        assert_eq!(picked(&at.0, &pc), None);
        std::fs::remove_file(dolphin.join("User/Config/Dolphin.ini")).unwrap();
        assert!(picked(&dolphin, &pc).unwrap().unwrap_err().contains("nothing to bring over"));
    }

    #[test]
    fn saves_are_found_where_dolphin_ini_moved_them() {
        let at = Folder::new("dolphin-moved");
        let folder = at.0.to_string_lossy().replace('\\', "/");
        let ini = format!("\u{feff}[General]\nNANDRootPath = {folder}/nand/\n[Core]\nGCIFolderAPath = {folder}/cards/USA/\n");
        at.file("Config/Dolphin.ini", ini.as_bytes());
        at.file("cards/JPN/a.gci", &whole_gci("GZLJ", "zelda", ""));
        at.file("cards/USA/b.gci", &whole_gci("GZLE", "zelda", "The Wind"));
        at.file("GC/EUR/Card A/older.gci", &whole_gci("GZLP", "zelda", "Older"));
        at.file("nand/title/00010000/53535045/data/banner.bin", &banner("Spyro"));
        let saves = looked(&at).saves;
        let found: Vec<_> = saves.iter().map(|game| (game.id.as_str(), game.theirs[0].kept_as.as_str(), game.name.as_deref())).collect();
        assert_eq!(found, [("GZLE", "USA", Some("The Wind")), ("GZLJ", "JAP", None), ("SSPE", "00010000", Some("Spyro"))]);
    }

    #[test]
    fn only_whole_saves_of_disc_games_are_taken() {
        let at = Folder::new("dolphin-whole");
        at.file("Config/Dolphin.ini", b"[Core]\nSlotB = 8\n");
        at.file("GC/EUR/Card A/whole.gci", &whole_gci("GZLP", "zelda", "Zelda"));
        at.file("GC/EUR/Card A/cut.gci", &whole_gci("GALP", "smash", "Smash")[..0x1000]);
        at.file("GC/EUR/Card A/gone.gci.deleted", &whole_gci("GMPP", "party", "Party"));
        at.file("GC/EUR/Card A/MC_SYSTEM_AREA", &[0; 0x40]);
        at.file("GC/EUR/Card B/other.gci", &whole_gci("GMPP", "party", "Party"));
        at.file("Wii/title/00010001/57414C45/data/save.bin", b"WiiWare");
        at.file("Wii/title/00000001/00000002/data/setting.txt", b"the Wii's own");
        std::fs::create_dir_all(at.0.join("Wii/title/00010000/53535050/data")).unwrap();
        let ticket = at.file("Wii/ticket/00010001/57414c45.tik", b"never read");
        at.file("StateSaves/GZLP01.s01", b"state");
        use std::os::windows::fs::OpenOptionsExt;
        let held = std::fs::OpenOptions::new().read(true).share_mode(0).open(ticket).unwrap();
        let holds = looked(&at);
        drop(held);
        assert_eq!(holds.saves.iter().map(|game| game.id.as_str()).collect::<Vec<_>>(), ["GZLP"]);
        let said = holds.stays.join("\n");
        for part in ["Save states", "Wii channels", "slot B"] {
            assert!(said.contains(part), "{part}");
        }
    }

    #[test]
    fn a_card_kept_as_one_file_is_said_and_older_files_beside_it_left() {
        let at = Folder::new("dolphin-raw");
        at.file("Config/Dolphin.ini", b"[Core]\nSlotA = 1\n");
        at.file("GC/EUR/Card A/older.gci", &whole_gci("GZLP", "zelda", "Older"));
        let holds = looked(&at);
        assert!(holds.saves.is_empty());
        assert!(holds.stays.iter().any(|said| said.contains("one file")));
    }

    #[test]
    fn games_come_from_the_folders_on_its_list_only_as_deep_as_it_looks() {
        let at = Folder::new("dolphin-games");
        let folder = at.0.to_string_lossy().replace('\\', "/");
        at.file("games/one.rvz", b"");
        at.file("games/more/two.rvz", b"");
        at.file("removed/three.rvz", b"");
        at.file("last/four.iso", b"");
        let ini = |deeper: &str| {
            let text = format!(
                "[General]\nISOPaths = 1\nISOPath0 = {folder}/games\nISOPath1 = {folder}/removed\nRecursiveISOPaths = {deeper}\n\
                 [Core]\nDefaultISO = {folder}/last/four.iso\n"
            );
            at.file("Config/Dolphin.ini", text.as_bytes());
            looked(&at).games.iter().map(|game| game.file_name().unwrap().to_string_lossy().into_owned()).collect::<Vec<_>>()
        };
        assert_eq!(ini("False"), ["one.rvz", "four.iso"]);
        assert_eq!(ini("True"), ["two.rvz", "one.rvz", "four.iso"]);
    }
}
