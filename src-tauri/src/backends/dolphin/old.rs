//! What a Dolphin the player had before Omoio holds, for bringing it over
//! (crate::bring_over). Everything here only reads. One Dolphin runs both of
//! its consoles, so its Wii half answers for both.
//!
//! Read in Dolphin's source at 2609a, 25 December 2026. In the Wii's storage
//! only `title` is looked in, and there only games' `data`.

use super::saves::{has_files, is_save_file, GAMECUBE_REGIONS, WII_TITLE_KINDS};
use super::{card, disc, ini};
use crate::backends::{old_places, Holds, OldCopy, OldSaves, SaveFolder, Stamp};
use crate::core::console::Console;
use crate::core::types::drive_is_away;
use crate::import::{find_dumps, SCAN_DEPTH};
use std::collections::BTreeMap;
use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use tauri::{AppHandle, Manager};
#[cfg(windows)]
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
    #[cfg(target_os = "linux")]
    pub fn this(app: &AppHandle) -> Self {
        Self { documents: app.path().document_dir().ok(), appdata: app.path().data_dir().ok(), ..Self::default() }
    }

    #[cfg(windows)]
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
    // EmuDeck's place for it is in functions/EmuScripts/emuDeckDolphin.ps1.
    let programs = old_places::programs(app, EXE, "dolphin", "Dolphin-x64");
    let with_program = programs.iter().filter_map(|program| picked(program.parent()?, &pc)?.ok());
    let without = pc.user_of(None).and_then(|user| picked(&user, &pc)?.ok());
    with_program.chain(without).collect()
}

/// A folder with Dolphin in it, or its user folder.
pub fn picked(folder: &Path, pc: &Pc) -> Option<Result<OldCopy, String>> {
    let copy = |data: PathBuf, program: Option<PathBuf>| OldCopy { console: Console::Wii, name: "Dolphin", data, program, exes: &[EXE], user: None };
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

    /// A slot's card for each region, by the name of the region's folder in
    /// Omoio's. One kept as files moves over from the one file as its folder is
    /// first used (`SetupGciFolder`, Core/HW/EXI/EXI_DeviceMemoryCard.cpp lines
    /// 194 to 214), so until then the file is the card.
    fn cards(&self, user: &Path, slot: Slot) -> Vec<Card> {
        let one_file = self.text("Core", &format!("Slot{}", slot.name)).is_some_and(|kind| kind == ONE_FILE);
        let (folders, files) = (self.folders(user, slot.name), self.files(user, slot.name, one_file));
        let cards = GAMECUBE_REGIONS.iter().zip(folders.into_iter().zip(files));
        cards
            .map(|(&region, (folder, file))| match one_file || (!folder.exists() && file.is_file()) {
                true => Card { region, slot, place: file, one_file: true },
                false => Card { region, slot, place: folder, one_file: false },
            })
            .collect()
    }

    /// Where a slot's card keeps its saves as files. A folder set by hand gets
    /// the region at its end, and there Japan is JPN (MainSettings.cpp lines
    /// 848 to 901).
    fn folders(&self, user: &Path, slot: char) -> Vec<PathBuf> {
        let set = self.text("Core", &format!("GCIFolder{slot}Path"));
        let base = set.map(|set| {
            let set = set.replace('\\', "/");
            let set = set.trim_end_matches('/');
            let ending = ["/USA", "/JPN", "/EUR", "/DEV"].iter().find_map(|&region| set.strip_suffix(region));
            PathBuf::from(ending.unwrap_or(set))
        });
        let folder = |&region: &&str| match &base {
            Some(base) => base.join(if region == "JAP" { "JPN" } else { region }),
            None => user.join("GC").join(region).join(format!("Card {slot}")),
        };
        GAMECUBE_REGIONS.iter().map(folder).collect()
    }

    /// The one file a slot's card is, `GC/MemoryCardA.EUR.raw` unless set by
    /// hand (`GetMemcardPath`, MainSettings.cpp lines 775 to 835). A smaller
    /// card has its size in the name too (Core/HW/EXI/EXI.cpp lines 123 to 126),
    /// but only while the slot is `in_use` as one: the file a folder's saves
    /// move over from is looked for without it (`MigrateFromMemcardFile`,
    /// Core/HW/GCMemcard/GCMemcardDirectory.cpp lines 739 to 743).
    fn files(&self, user: &Path, slot: char, in_use: bool) -> Vec<PathBuf> {
        let smaller: Option<usize> = self.text("Core", "MemoryCardSize").and_then(|size| size.parse().ok());
        let size = smaller.filter(|_| in_use).and_then(|size| [".59", ".123", ".251", ".507", ".1019"].get(size).copied()).unwrap_or("");
        let set = self.folder("Core", &format!("Memcard{slot}Path"));
        let set = set.unwrap_or_else(|| user.join("GC").join(format!("MemoryCard{slot}.raw")));
        let part = |part: Option<&OsStr>| part.unwrap_or_default().to_string_lossy().into_owned();
        let ending = Some(part(set.extension())).filter(|ending| !ending.is_empty()).map_or_else(String::new, |ending| format!(".{ending}"));
        let name = part(set.file_stem());
        let name = [".USA", ".JAP", ".EUR", ".DEV"].iter().find_map(|&region| name.strip_suffix(region)).unwrap_or(&name);
        GAMECUBE_REGIONS.iter().map(|region| set.with_file_name(format!("{name}.{region}{size}{ending}"))).collect()
    }
}

/// One of the console's two places for a memory card. Omoio's Dolphin has a
/// card in slot A only, so saves of a game in both are told apart.
#[derive(Clone, Copy)]
struct Slot {
    name: char,
    /// What the player is told it is.
    place: Option<&'static str>,
}

const SLOT_A: Slot = Slot { name: 'A', place: None };
const SLOT_B: Slot = Slot { name: 'B', place: Some("slot B") };

struct Card {
    region: &'static str,
    slot: Slot,
    place: PathBuf,
    one_file: bool,
}

impl Card {
    fn name(&self) -> String {
        let games = match self.region {
            "JAP" => "Japanese",
            "EUR" => "European",
            _ => "American",
        };
        format!("the memory card for {games} games in slot {}", self.slot.name)
    }
}

/// How a slot is filled (`EXIDeviceType`, Core/HW/EXI/EXI_Device.h line 25).
/// Slot A holds a folder of files and slot B nothing unless told otherwise
/// (MainSettings.cpp lines 133 to 136).
const ONE_FILE: &str = "1";
const FOLDER: &str = "8";

/// The files with a whole save in them, by the game's code: a header, then as
/// many blocks as it says. Dolphin refuses any other (Core/HW/GCMemcard/
/// GCIFile.cpp lines 44 to 55). And how many couldn't be read.
fn whole_gamecube_saves(card: &Path) -> (Vec<(String, PathBuf)>, usize) {
    let (mut found, mut unread) = (Vec::new(), 0);
    let files = std::fs::read_dir(card).into_iter().flatten().flatten().map(|entry| entry.path());
    for path in files.filter(|path| is_save_file(path)) {
        let held = match start_of(&path, 0x3A) {
            Ok(held) => held,
            Err(why) => {
                unread += usize::from(why.kind() != std::io::ErrorKind::UnexpectedEof);
                continue;
            }
        };
        let blocks = u16::from_be_bytes([held[0x38], held[0x39]]);
        let whole = path.metadata().is_ok_and(|file| file.len() == 0x40 + u64::from(blocks) * 0x2000);
        if whole && held[..4].iter().all(u8::is_ascii_alphanumeric) {
            found.push((String::from_utf8_lossy(&held[..4]).into_owned(), path));
        }
    }
    found.sort();
    (found, unread)
}

fn start_of(path: &Path, length: usize) -> std::io::Result<Vec<u8>> {
    use std::io::Read;
    let mut held = vec![0; length];
    std::fs::File::open(path)?.read_exact(&mut held)?;
    Ok(held)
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
    let held = start_of(&data.join("banner.bin"), 0x60).ok()?;
    let units: Vec<u16> = held[0x20..].chunks_exact(2).map(|pair| u16::from_be_bytes([pair[0], pair[1]])).collect();
    let end = units.iter().position(|&unit| unit == 0).unwrap_or(units.len());
    let title = String::from_utf16_lossy(&units[..end]).split_whitespace().collect::<Vec<_>>().join(" ");
    (held.starts_with(b"WIBN") && !title.is_empty()).then_some(title)
}

/// Every save on `cards`, by its game and slot. A card kept as one file is read
/// once and its saves written into `out` as files, which stand in for it from
/// then on. Also says which cards couldn't be read, and how many files.
fn gamecube_saves(cards: &[Card], out: &Path) -> (Vec<OldSaves>, Vec<String>) {
    let mut games: BTreeMap<(String, char), OldSaves> = BTreeMap::new();
    let (mut problems, mut unread) = (Vec::new(), 0);
    for card in cards {
        let (folder, was) = if card.one_file {
            let folder = out.join(format!("{} {}", card.region, card.slot.name));
            match taken_out(card, &folder) {
                Ok(None) => continue,
                Ok(Some(was)) => (folder, Some(was)),
                Err(why) => {
                    problems.push(why);
                    continue;
                }
            }
        } else {
            (card.place.clone(), None)
        };
        let (saves, not) = whole_gamecube_saves(&folder);
        unread += not;
        for (code, save) in saves {
            let game = games.entry((code.clone(), card.slot.name)).or_insert_with(|| OldSaves {
                console: Console::GameCube,
                name: gamecube_title(&save, code.ends_with('J')),
                id: code,
                place: card.slot.place,
                ..OldSaves::default()
            });
            match game.theirs.iter_mut().find(|part| part.kept_as == card.region) {
                Some(part) => part.saves.push(save),
                None => {
                    game.theirs.push(SaveFolder { kept_as: card.region.to_string(), path: folder.clone(), saves: vec![save] });
                    game.read_from.extend(was.clone());
                }
            }
        }
    }
    problems.extend(old_places::counted(
        unread,
        "1 GameCube save couldn't be read, so it stays where it is. Another program may be using it, or it is only online.",
        "{n} GameCube saves couldn't be read, so they stay where they are. Another program may be using them, or they are only online.",
    ));
    (games.into_values().collect(), problems)
}

/// Reads a card kept as one file into `folder`. `None` when there is no such
/// card, and otherwise what the file was as it was read.
fn taken_out(card: &Card, folder: &Path) -> Result<Option<Stamp>, String> {
    let unread = |why: std::io::Error| {
        crate::omoio_log::line(&format!("Bring over: couldn't read {}: {why}", card.place.display()));
        format!(
            "Omoio couldn't read {}, so its saves stay where they are. Another program may be using it, or it is only online.",
            card.name()
        )
    };
    let was = match Stamp::of(&card.place) {
        Err(why) if why.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        was => was.map_err(unread)?,
    };
    // Any larger is no card, and isn't read to find that out.
    let held = if was.bytes <= LARGEST_CARD { std::fs::read(&card.place).map_err(unread)? } else { Vec::new() };
    let saves = card::saves(&held).ok_or_else(|| {
        crate::omoio_log::line(&format!("Bring over: {} is damaged", card.place.display()));
        format!("{} is damaged, so Omoio can't tell its saves apart and they stay where they are.", capital(&card.name()))
    })?;
    card::write_out(&saves, folder, card.region == "JAP", was.changed).map_err(unread)?;
    Ok(Some(was))
}

/// 2043 blocks and the 5 before them.
const LARGEST_CARD: u64 = 2048 * 0x2000;

fn capital(text: &str) -> String {
    text[..1].to_uppercase() + &text[1..]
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
            ..OldSaves::default()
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
            holds.games.extend(find_dumps(&place, deep, cancel, &mut |_| {}).0);
        } else {
            holds.games.push(place);
        }
    }
    holds.games.sort();
    holds.games.dedup();
}

/// `out` is a folder of Omoio's for the saves on cards kept as one file.
pub fn look(old: &OldCopy, out: &Path, cancel: &AtomicBool) -> Result<Holds, String> {
    let user = &old.data;
    let settings = Settings(old_places::settings("Dolphin", &settings_of(user))?);
    let mut holds = Holds::default();
    games(&settings, &mut holds, cancel);

    let nand = settings.folder("General", "NANDRootPath").unwrap_or_else(|| user.join("Wii"));
    let mut cards = settings.cards(user, SLOT_A);
    if settings.text("Core", "SlotB").is_some_and(|kind| kind == ONE_FILE || kind == FOLDER) {
        cards.extend(settings.cards(user, SLOT_B));
    }
    let titles = WII_TITLE_KINDS.map(|kind| nand.join("title").join(kind));
    let mut places = cards.iter().map(|card| &card.place).chain(&titles);
    let away = places.find(|place| drive_is_away(place)).map(|place| old_places::saves_away("Dolphin", place));
    let folders = cards.iter().filter(|card| !card.one_file).map(|card| card.place.clone()).chain(titles.iter().cloned());
    holds.problems.extend(away.or_else(|| old_places::shut("Dolphin", &folders.collect::<Vec<_>>())));
    // Each old copy's in a folder of its own.
    let out = (0..).map(|n| out.join(n.to_string())).find(|out| !out.exists()).unwrap_or_default();
    let (saves, problems) = gamecube_saves(&cards, &out);
    holds.saves = saves;
    holds.problems.extend(problems);
    holds.saves.extend(wii_saves(&nand));

    // Made the first time its portal window opens (DolphinQt/SkylanderPortal/
    // SkylanderPortalWindow.cpp lines 65 to 80).
    holds.figures = Some(settings.folder("General", "SkylandersCollectionPath").unwrap_or_else(|| user.join("Skylanders")));

    // In milliseconds (Core/TimePlayed.cpp).
    let kept = std::fs::read_to_string(user.join("Config").join("TimePlayed.ini")).unwrap_or_default();
    holds.time = old_places::numbers(&kept, "TimePlayed").into_iter().map(|(id, played)| (id, played / 1000)).collect();

    let anything_in = |folder: PathBuf| std::fs::read_dir(folder).is_ok_and(|mut entries| entries.next().is_some());
    let said = |lines: &[Option<&str>]| lines.iter().flatten().map(|line| line.to_string()).collect();
    holds.left = said(&[
        anything_in(nand.join("title").join("00010001"))
            .then_some("Wii channels and WiiWare, with their saves. Omoio plays disc games."),
        ["Textures", "GraphicMods"]
            .iter()
            .any(|part| anything_in(user.join("Load").join(part)))
            .then_some("Texture packs and graphics mods. Omoio can't copy those yet."),
    ]);
    holds.stays = said(&[
        Some(old_places::CONTROLLERS),
        Some(old_places::SETTINGS),
        anything_in(user.join("StateSaves")).then_some(old_places::SAVE_STATES),
    ]);
    Ok(holds)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::backends::dolphin::card::tests::raw;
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
        look(&picked(&at.0, &Pc::default()).unwrap().unwrap(), &at.0.join("out"), &AtomicBool::new(false)).unwrap()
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

    #[cfg(windows)]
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
        assert_eq!(slots(&holds), [("GMPP", Some("slot B")), ("GZLP", None)]);
        let said = [holds.stays, holds.left].concat().join("\n");
        for part in ["Save states", "Wii channels"] {
            assert!(said.contains(part), "{part}");
        }
    }

    fn slots(holds: &Holds) -> Vec<(&str, Option<&str>)> {
        holds.saves.iter().map(|game| (game.id.as_str(), game.place)).collect()
    }

    #[test]
    fn saves_are_read_from_cards_kept_as_one_file() {
        let at = Folder::new("dolphin-raw");
        at.file("Config/Dolphin.ini", b"[Core]\nSlotA = 1\nSlotB = 1\n");
        at.file("GC/EUR/Card A/older.gci", &whole_gci("GZLP", "zelda", "Older"));
        assert!(looked(&at).saves.is_empty(), "no card there");
        let (zelda, smash) = (whole_gci("GZLP", "zelda", "The Wind"), whole_gci("GALE", "smash", "Smash"));
        let card = at.file("GC/MemoryCardA.EUR.raw", &raw(&[zelda.clone()]));
        at.file("GC/MemoryCardA.USA.raw", &raw(&[smash]));
        at.file("GC/MemoryCardB.EUR.raw", &raw(&[zelda]));
        let holds = looked(&at);
        assert_eq!(slots(&holds), [("GALE", None), ("GZLP", None), ("GZLP", Some("slot B"))]);
        assert_eq!(holds.saves[1].name.as_deref(), Some("The Wind"));
        assert_eq!(holds.saves[1].theirs[0].kept_as, "EUR");
        assert_eq!(holds.saves[1].read_from, [Stamp::of(&card).unwrap()]);
        assert!(holds.problems.is_empty() && holds.left.is_empty());
    }

    #[test]
    fn a_card_is_where_dolphin_would_look_for_it() {
        let at = Folder::new("dolphin-raw-places");
        let zelda = raw(&[whole_gci("GZLJ", "zelda", "")]);
        let found = |ini: &str| {
            at.file("Config/Dolphin.ini", ini.as_bytes());
            slots(&looked(&at)).len()
        };
        at.file("cards/Mine.JAP.raw", &zelda);
        let folder = at.0.to_string_lossy().replace('\\', "/");
        assert_eq!(found(&format!("[Core]\nSlotA = 1\nMemcardAPath = {folder}/cards/Mine.USA.raw\n")), 1);
        assert_eq!(found("[Core]\nSlotA = 1\n"), 0);
        at.file("GC/MemoryCardA.JAP.251.raw", &zelda);
        assert_eq!(found("[Core]\nSlotA = 1\nMemoryCardSize = 2\n"), 1);
        assert_eq!(found("[Core]\nSlotA = 1\n"), 0);

        // Not moved over yet, and then moved.
        assert_eq!(found("[Core]\nMemoryCardSize = 2\n"), 0);
        at.file("GC/MemoryCardA.JAP.raw", &zelda);
        assert_eq!(found(""), 1);
        assert_eq!(found("[Core]\nSlotA = 8\nMemoryCardSize = 2\n"), 1);
        std::fs::create_dir_all(at.0.join("GC/JAP/Card A")).unwrap();
        assert_eq!(found(""), 0);
    }

    #[cfg(windows)]
    #[test]
    fn a_damaged_card_and_one_that_cant_be_read_are_said() {
        use std::os::windows::fs::OpenOptionsExt;
        let at = Folder::new("dolphin-raw-damaged");
        at.file("Config/Dolphin.ini", b"[Core]\nSlotA = 1\nSlotB = 1\n");
        let whole = raw(&[whole_gci("GZLP", "zelda", "")]);
        at.file("GC/MemoryCardA.EUR.raw", &whole[..whole.len() / 2]);
        let other = at.file("GC/MemoryCardB.USA.raw", &whole);
        let held = std::fs::OpenOptions::new().read(true).share_mode(0).open(other).unwrap();
        let holds = looked(&at);
        drop(held);
        assert!(holds.saves.is_empty() && holds.problems.len() == 2);
        assert!(holds.problems[0].starts_with("The memory card for European games in slot A is damaged"));
        assert!(holds.problems[1].starts_with("Omoio couldn't read the memory card for American games in slot B"));
    }

    #[cfg(windows)]
    #[test]
    fn what_cant_be_read_is_said_and_not_taken_for_nothing() {
        use std::os::windows::fs::OpenOptionsExt;
        let hold = |file: &Path| std::fs::OpenOptions::new().read(true).share_mode(0).open(file).unwrap();
        let at = Folder::new("dolphin-unread");
        let ini = at.file("Config/Dolphin.ini", b"");
        at.file("GC/EUR/Card A/one.gci", &whole_gci("GZLP", "zelda", "Zelda"));
        let online = at.file("GC/EUR/Card A/two.gci", &whole_gci("GALP", "smash", "Smash"));
        let held = hold(&online);
        let holds = looked(&at);
        drop(held);
        assert_eq!(holds.saves.len(), 1);
        assert!(holds.problems.len() == 1 && holds.problems[0].starts_with("1 GameCube save couldn't be read"));

        let held = hold(&ini);
        let old = picked(&at.0, &Pc::default()).unwrap().unwrap();
        let why = look(&old, &at.0.join("out"), &AtomicBool::new(false)).err().unwrap();
        drop(held);
        assert!(why.contains("couldn't read Dolphin's settings"));
    }

    /// The names this gives a game's saves are those Omoio's own are found
    /// and put back by.
    #[test]
    fn saves_are_found_where_omoios_dolphin_has_them() {
        use crate::backends::dolphin::saves::{gamecube_folder, gamecube_folders, wii_folder, wii_folders};
        let at = Folder::new("dolphin-to");
        at.file("old/Config/Dolphin.ini", b"");
        at.file("old/GC/JAP/Card A/a.gci", &whole_gci("GZLJ", "zelda", ""));
        at.file("old/Wii/title/00010004/52534245/data/save.bin", b"brawl");
        let old = picked(&at.0.join("old"), &Pc::default()).unwrap().unwrap();
        let saves = look(&old, &at.0.join("out"), &AtomicBool::new(false)).unwrap().saves;
        assert_eq!(saves.len(), 2);
        let omoio = at.0.join("omoio");
        for game in saves {
            let cube = game.console == Console::GameCube;
            // With the maker after it, the id a game has in the library.
            for id in [game.id.clone(), format!("{}01", game.id)] {
                let part = &game.theirs[0];
                let into = if cube { gamecube_folder(&omoio, &part.kept_as) } else { wii_folder(&omoio, &id, &part.kept_as) };
                let into = into.unwrap();
                crate::saves::put_all_in(&at.0, &[(part.saves[0].clone(), into.join(part.saves[0].file_name().unwrap()))], &|| Ok(())).unwrap();
                let found = if cube { gamecube_folders(&omoio, &id) } else { wii_folders(&omoio, &id) };
                assert_eq!((found.len(), &found[0].kept_as, found[0].saves.len()), (1, &part.kept_as, 1), "{id}");
            }
        }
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
