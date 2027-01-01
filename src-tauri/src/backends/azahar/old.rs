//! What an Azahar the player had before Omoio holds, or one of the two it was
//! made from, Citra and Lime3DS, for bringing it over (crate::bring_over).
//! Everything here only reads.
//!
//! Read in Azahar's source at 2127.1.1 (5f88522), 25 December 2026. The three
//! lay out their folders alike: Azahar offers to copy the other two's over as
//! they are (citra_qt/user_data_migration.cpp). Of the console's own storage
//! only the time played is opened: its numbers and keys are there. A save
//! isn't tied to them, as the emulator names the SD card's folders by zeros on
//! every PC (core/hle/service/fs/archive.h lines 22 to 24).

use super::saves;
use crate::backends::dolphin::ini;
use crate::backends::{old_places, Holds, OldCopy, OldSaves};
use crate::core::console::Console;
use crate::core::ctr;
use crate::core::types::drive_is_away;
use crate::import::{find_dumps, SCAN_DEPTH};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use tauri::{AppHandle, Manager};

struct Emulator {
    /// Its folder in %APPDATA% is called the same (common/common_paths.h lines
    /// 26 to 28).
    name: &'static str,
    exes: &'static [&'static str],
}

static EMULATORS: [Emulator; 3] = [
    Emulator { name: "Azahar", exes: &["azahar.exe"] },
    // The second is what it was called up to 2116.
    Emulator { name: "Lime3DS", exes: &["lime3ds.exe", "lime3ds-gui.exe"] },
    Emulator { name: "Citra", exes: &["citra-qt.exe"] },
];

impl Emulator {
    fn program_in(&self, folder: &Path) -> Option<PathBuf> {
        self.exes.iter().map(|exe| folder.join(exe)).find(|program| program.is_file())
    }

    fn copy(&self, data: PathBuf, program: Option<PathBuf>) -> OldCopy {
        OldCopy { console: Console::N3ds, name: self.name, data, program, exes: self.exes, user: None }
    }
}

pub fn copies(app: &AppHandle) -> Vec<OldCopy> {
    let appdata = app.path().data_dir().ok();
    let programs = EMULATORS.iter().flat_map(|one| {
        // EmuDeck's place for it is in functions/EmuScripts/emuDeckAzahar.ps1.
        one.exes.iter().flat_map(move |exe| old_places::programs(app, exe, one.name, one.name))
    });
    let folders = programs.filter_map(|program| Some(program.parent()?.to_path_buf()));
    let folders = folders.chain(EMULATORS.iter().filter_map(|one| Some(appdata.as_ref()?.join(one.name))));
    folders.filter_map(|folder| picked(&folder, appdata.as_deref())?.ok()).collect()
}

/// A folder with one of them in it, or its data folder. The data is in `user`
/// beside the program when that is there, and otherwise in %APPDATA%
/// (`SetUserPath`, common/file_util.cpp lines 935 to 957).
pub fn picked(folder: &Path, appdata: Option<&Path>) -> Option<Result<OldCopy, String>> {
    if let Some((one, program)) = EMULATORS.iter().find_map(|one| Some((one, one.program_in(folder)?))) {
        let beside = Some(folder.join("user")).filter(|user| user.is_dir());
        let data = beside.or_else(|| Some(appdata?.join(one.name))).filter(|data| card_of(data).is_dir() || settings_of(data).is_file());
        let nothing = || format!("This {} hasn't saved anything yet, so there is nothing to bring over.", one.name);
        return Some(data.map(|data| one.copy(data, Some(program))).ok_or_else(nothing));
    }
    let beside = |one: &'static Emulator| Some((one, one.program_in(folder.parent()?)?));
    if let Some((one, program)) = EMULATORS.iter().find_map(beside).filter(|_| settings_of(folder).is_file()) {
        return Some(Ok(one.copy(folder.to_path_buf(), Some(program))));
    }
    let named = EMULATORS.iter().find(|one| folder.file_name().is_some_and(|name| name.eq_ignore_ascii_case(one.name)));
    // Other emulators have settings of the same name, and none this folder.
    let is_data = card_of(folder).is_dir() || named.is_some() && settings_of(folder).is_file();
    is_data.then(|| Ok(named.unwrap_or(&EMULATORS[0]).copy(folder.to_path_buf(), None)))
}

fn settings_of(data: &Path) -> PathBuf {
    data.join("config").join("qt-config.ini")
}

fn card_of(data: &Path) -> PathBuf {
    saves::card(&data.join("sdmc"))
}

/// qt-config.ini. A value counts only when the line beside it says it isn't
/// the default (`QtConfig::ReadSetting`, citra_qt/configuration/config.cpp
/// lines 1489 to 1497).
struct Settings(String);

impl Settings {
    fn text(&self, section: &str, key: &str) -> Option<String> {
        ini::get(&self.0, section, key).map(|raw| plain(&raw)).filter(|text| !text.is_empty())
    }

    fn is_on(&self, section: &str, key: &str) -> bool {
        self.text(section, &format!("{key}\\default")).as_deref() != Some("true") && self.text(section, key).as_deref() == Some("true")
    }

    /// The SD card, which can be put elsewhere (`ReadDataStorageValues`, lines
    /// 503 to 522).
    fn card(&self, data: &Path) -> PathBuf {
        const STORAGE: &str = "Data%20Storage";
        let elsewhere = self.is_on(STORAGE, "use_custom_storage").then(|| self.text(STORAGE, "sdmc_directory")).flatten();
        elsewhere.map_or_else(|| card_of(data), |folder| saves::card(Path::new(&folder)))
    }

    /// The folders its list of games comes from, and whether it looks in the
    /// folders in them too (`ReadPathValues`, lines 662 to 705). Lists from
    /// before there could be several name one.
    fn folders(&self) -> Vec<(PathBuf, bool)> {
        let count: usize = self.text("UI", "Paths\\gamedirs\\size").and_then(|size| size.parse().ok()).unwrap_or(0);
        let one = |path: &str, deep: &str| {
            let folder = self.text("UI", &format!("Paths\\{path}"))?;
            Some((PathBuf::from(folder), self.is_on("UI", &format!("Paths\\{deep}"))))
        };
        let mut found: Vec<_> = (1..=count.min(1000))
            .filter_map(|n: usize| one(&format!("gamedirs\\{n}\\path"), &format!("gamedirs\\{n}\\deep_scan")))
            .collect();
        if found.is_empty() {
            found.extend(one("gameListRootDir", "gameListDeepScan"));
        }
        // The installed ones and the console's own, which are looked at apart.
        found.retain(|(folder, _)| ["INSTALLED", "SYSTEM", "."].iter().all(|not| folder.as_os_str() != *not));
        found
    }
}

/// A text as Qt writes one in an INI file: in quotes when it has a comma or
/// the like in it, with `\\`, `\"` and `\x` and the digits of a letter's
/// number (`QSettingsPrivate::iniUnescapedStringList`, Qt 6 qsettings.cpp).
fn plain(raw: &str) -> String {
    let mut made = String::new();
    let mut left = raw.trim().chars().peekable();
    while let Some(c) = left.next() {
        match c {
            '"' => {}
            '\\' => match left.next() {
                Some('x') => {
                    let mut number = 0u32;
                    while let Some(digit) = left.peek().and_then(|c| c.to_digit(16)) {
                        number = number.wrapping_mul(16).wrapping_add(digit);
                        left.next();
                    }
                    made.extend(char::from_u32(number));
                }
                Some('n') => made.push('\n'),
                Some('t') => made.push('\t'),
                Some(other) => made.push(other),
                None => {}
            },
            _ => made.push(c),
        }
    }
    made
}

fn entries(folder: &Path) -> Vec<PathBuf> {
    let mut found: Vec<_> = std::fs::read_dir(folder).into_iter().flatten().flatten().map(|entry| entry.path()).collect();
    found.sort();
    found
}

/// The kinds of title Omoio takes, a game and a demo, by the upper half of
/// their ids.
const GAMES: [&str; 2] = ["00040000", "00040002"];
/// Updates and add-ons.
const MORE: [&str; 2] = ["0004000e", "0004008c"];

/// A title's programs, one of which is the game.
fn programs(title: &Path) -> Vec<PathBuf> {
    let mut found = entries(&title.join("content"));
    found.retain(|path| path.extension().is_some_and(|ending| ending.eq_ignore_ascii_case("app")));
    found
}

fn read(game: &Path) -> Option<ctr::Game> {
    ctr::read(&mut std::fs::File::open(game).ok()?).ok()
}

/// How long each title was played: its id and the seconds, eight bytes each
/// (common/play_time_manager.cpp lines 18 to 60). An older one kept it with
/// its log, and it moves when there is none in the new place.
fn time_played(data: &Path) -> Vec<(String, u64)> {
    let held = ["sysdata", "log"].iter().find_map(|part| std::fs::read(data.join(part).join("play_time.bin")).ok());
    let number = |bytes: &[u8]| u64::from_le_bytes(bytes.try_into().unwrap());
    let pairs = held.unwrap_or_default();
    pairs.chunks_exact(16).map(|pair| (format!("{:016X}", number(&pair[..8])), number(&pair[8..]))).collect()
}

/// `library` holds the files of the 3DS games Omoio has.
pub fn look(old: &OldCopy, library: &[PathBuf], cancel: &AtomicBool) -> Result<Holds, String> {
    let settings = Settings(old_places::settings(old.name, &settings_of(&old.data))?);
    let mut holds = Holds { time: time_played(&old.data), ..Holds::default() };
    for (folder, deep) in settings.folders() {
        if drive_is_away(&folder) {
            holds.away.push(folder);
        } else {
            holds.games.extend(find_dumps(&folder, if deep { SCAN_DEPTH } else { 1 }, cancel, &mut |_| {}).0);
        }
    }
    // It never played these. They are what an installed game came as.
    holds.games.retain(|game| !["cia", "zcia"].contains(&super::extension(&game.to_string_lossy()).as_str()));

    let card = settings.card(&old.data);
    let titles = |kind: &str| entries(&card.join("title").join(kind));
    let mut locked = 0;
    for title in GAMES.iter().flat_map(|kind| titles(kind)) {
        let programs = programs(&title);
        match programs.iter().find(|program| read(program).is_some()) {
            Some(game) => holds.games.push(game.clone()),
            // Azahar locks what it installs from an encrypted package to its
            // own console (core/hle/service/am/am.cpp lines 127 to 136).
            None => locked += usize::from(!programs.is_empty()),
        }
    }
    holds.games.sort();
    holds.games.dedup();

    let extdata = card.join("extdata").join("00000000");
    if drive_is_away(&card) {
        holds.problems.push(old_places::saves_away(old.name, &card));
    } else {
        let places = [card.join("title"), card.join("title").join(GAMES[0]), extdata.clone()];
        holds.problems.extend(old_places::shut(old.name, &places));
    }

    // Only a game's file says which extra data is its.
    let mut known: BTreeMap<String, (PathBuf, Option<String>)> = BTreeMap::new();
    let mut claimed = BTreeSet::new();
    for file in library.iter().chain(&holds.games) {
        let Some((game, id)) = read(file).and_then(|game| Some((game.title_id?, game))).map(|(id, game)| (game, id)) else { continue };
        claimed.extend(game.extra_data.map(|id| format!("{:08x}", id & 0xFFFF_FFFF)));
        known.entry(format!("{id:016X}")).or_insert((file.clone(), game.title));
    }
    let id_of = |title: PathBuf| {
        let low = title.file_name()?.to_string_lossy().to_ascii_uppercase();
        let high = title.parent()?.file_name()?.to_string_lossy().to_ascii_uppercase();
        (low.len() == 8 && low.bytes().all(|b| b.is_ascii_hexdigit())).then(|| format!("{high}{low}"))
    };
    let mut ids: BTreeSet<String> = GAMES.iter().flat_map(|kind| titles(kind)).filter_map(id_of).collect();
    ids.extend(known.keys().cloned());
    for id in ids {
        let (file, name) = known.get(&id).cloned().unwrap_or_default();
        let theirs = saves::folders_on(&card, &id, &file);
        if !theirs.is_empty() {
            let shared = Some(saves::EXTRA_DATA);
            holds.saves.push(OldSaves { console: Console::N3ds, id, name, theirs, shared, game: Some(file), ..OldSaves::default() });
        }
    }

    let is_named = |folder: &Path| folder.file_name().map(|name| name.to_string_lossy().to_ascii_lowercase());
    let unclaimed = entries(&extdata).iter().filter(|data| is_named(data).is_some_and(|id| !claimed.contains(&id)) && saves::has_files(data)).count();
    let anything_in = |folder: PathBuf| !entries(&folder).is_empty();
    holds.left = [
        old_places::counted(
            locked,
            &format!("1 game installed in {} in a form Omoio can't read. Import the file it was installed from, if that is decrypted.", old.name),
            &format!("{{n}} games installed in {} in a form Omoio can't read. Import the files they were installed from, if those are decrypted.", old.name),
        ),
        MORE.iter().any(|kind| titles(kind).iter().any(|title| !programs(title).is_empty()))
            .then(|| format!("Game updates and add-ons installed in {}. Omoio can't copy those yet.", old.name)),
        old_places::counted(
            unclaimed,
            "What 1 game keeps beside its save, such as pictures or levels. Omoio needs the game's own file to tell whose it is.",
            "What {n} games keep beside their saves, such as pictures or levels. Omoio needs the games' own files to tell whose it is.",
        ),
        anything_in(card.join("../../../3ds")).then(|| "What homebrew keeps on the SD card.".to_string()),
    ]
    .into_iter()
    .flatten()
    .collect();
    let mods = ["load/mods", "load/textures", "cheats"].iter().any(|part| anything_in(old.data.join(part)));
    holds.stays = [
        Some(old_places::CONTROLLERS),
        Some(old_places::SETTINGS),
        anything_in(old.data.join("states")).then_some(old_places::SAVE_STATES),
        mods.then_some("Mods, texture packs and cheats. Omoio has no place for them on the 3DS yet."),
        Some("Miis, friends and the console's name and number. They belong to that one console, and Omoio's is another."),
    ]
    .into_iter()
    .flatten()
    .map(str::to_string)
    .collect();
    Ok(holds)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::backends::old_places::tests::Folder;
    use crate::core::ctr::tests::{program, TITLE};

    /// The SD card's folder in the data folder `at`.
    fn on_card(at: &str) -> String {
        let zeros = "0".repeat(32);
        format!("{at}/sdmc/Nintendo 3DS/{zeros}/{zeros}")
    }

    fn save(at: &Folder, data: &str, low: &str) {
        let title = format!("{}/title/00040000/{low}/data", on_card(data));
        at.file(&format!("{title}/00000001/save.bin"), b"theirs");
        at.file(&format!("{title}/00000001.metadata"), b"format");
    }

    fn looked(data: &Path) -> Holds {
        look(&picked(data, None).unwrap().unwrap(), &[], &AtomicBool::new(false)).unwrap()
    }

    #[test]
    fn each_of_the_three_is_found_with_its_data_in_either_place() {
        let at = Folder::new("azahar-places");
        let appdata = at.0.join("AppData");
        let found = |folder: &str| picked(&at.0.join(folder), Some(&appdata)).map(|copy| copy.map(|copy| (copy.name, copy.data)));
        at.file("one/azahar.exe", b"");
        assert!(found("one").unwrap().unwrap_err().starts_with("This Azahar hasn't saved anything yet"));
        at.file("one/user/config/qt-config.ini", b"");
        assert_eq!(found("one"), Some(Ok(("Azahar", at.0.join("one").join("user")))));
        assert_eq!(found("one/user"), Some(Ok(("Azahar", at.0.join("one/user")))));

        at.file("two/citra-qt.exe", b"");
        at.file("AppData/Citra/config/qt-config.ini", b"");
        assert_eq!(found("two"), Some(Ok(("Citra", appdata.join("Citra")))));
        assert_eq!(found("AppData/Citra"), Some(Ok(("Citra", at.0.join("AppData/Citra")))));
        at.file("three/lime3ds-gui.exe", b"");
        save(&at, "three/user", "00001234");
        assert_eq!(found("three"), Some(Ok(("Lime3DS", at.0.join("three").join("user")))));

        at.file("other/user/config/qt-config.ini", b"");
        assert_eq!(found("other/user"), None, "another emulator with settings of that name");
        assert_eq!(found("other"), None);
    }

    #[cfg(windows)]
    #[test]
    fn games_and_saves_come_from_its_folders_and_its_card() {
        let at = Folder::new("azahar-look");
        let folder = at.0.to_string_lossy().replace('\\', "/");
        let ini = format!(
            "[UI]\nPaths\\gamedirs\\1\\path=INSTALLED\nPaths\\gamedirs\\2\\path=\"{folder}/my, games\"\n\
             Paths\\gamedirs\\2\\deep_scan\\default=true\nPaths\\gamedirs\\2\\deep_scan=false\nPaths\\gamedirs\\size=2\n"
        );
        at.file("Citra/config/qt-config.ini", ini.as_bytes());
        at.file("my, games/one.cxi", &program(TITLE));
        at.file("my, games/one.cia", b"what it came as");
        at.file("my, games/deeper/two.cxi", &program(TITLE + 1));
        let card = on_card("Citra");
        save(&at, "Citra", "000ff0a0");
        save(&at, "Citra", "00001234");
        at.file(&format!("{card}/extdata/00000000/000002a5/user/photo"), b"theirs too");
        at.file(&format!("{card}/extdata/00000000/000009ff/user/photo"), b"whose?");
        at.file(&format!("{card}/title/00040000/00005678/content/00000000.app"), &program(0x0004_0000_0000_5678));
        at.file(&format!("{card}/title/00040000/00009abc/content/00000000.app"), &[0x5A; 0x400]);
        at.file(&format!("{card}/title/0004000e/000ff0a0/content/00000000.app"), &[0; 0x400]);
        let time: Vec<u8> = [TITLE, 7200].iter().flat_map(|number| number.to_le_bytes()).collect();
        at.file("Citra/log/play_time.bin", &time);
        let secret = at.file("Citra/nand/private/movable.sed", b"never read");
        use std::os::windows::fs::OpenOptionsExt;
        let held = std::fs::OpenOptions::new().read(true).share_mode(0).open(secret).unwrap();
        let holds = looked(&at.0.join("Citra"));
        drop(held);

        let names: Vec<_> = holds.games.iter().map(|game| game.file_name().unwrap().to_string_lossy().into_owned()).collect();
        assert_eq!(names, ["00000000.app", "one.cxi"]);
        let found: Vec<_> = holds.saves.iter().map(|game| (game.id.as_str(), game.theirs.len(), game.name.is_some())).collect();
        // The made up programs all name the same extra data.
        let both = [("0004000000001234", 1, false), ("0004000000005678", 1, true), ("00040000000FF0A0", 2, true)];
        assert_eq!(found, both);
        assert_eq!(holds.time, [("00040000000FF0A0".to_string(), 7200)]);
        let left = holds.left.join("\n");
        for part in ["1 game installed in Citra in a form", "Game updates and add-ons", "What 1 game keeps beside"] {
            assert!(left.contains(part), "{part}: {left}");
        }
        assert!(holds.problems.is_empty());
    }

    #[test]
    fn a_card_kept_elsewhere_is_looked_in_only_when_that_is_on() {
        let at = Folder::new("azahar-elsewhere");
        save(&at, "data", "00001234");
        save(&at, "D", "00005678");
        let folder = at.0.join("D").join("sdmc").to_string_lossy().replace('\\', "\\\\");
        let ids = |on: &str| {
            let ini = format!("[Data%20Storage]\nuse_custom_storage\\default={}\nuse_custom_storage={on}\nsdmc_directory={folder}\n", on == "false");
            at.file("data/config/qt-config.ini", ini.as_bytes());
            looked(&at.0.join("data")).saves.into_iter().map(|game| game.id).collect::<Vec<_>>()
        };
        assert_eq!(ids("false"), ["0004000000001234"]);
        assert_eq!(ids("true"), ["0004000000005678"]);
    }

    #[test]
    fn qts_way_of_writing_a_text_is_undone() {
        assert_eq!(plain(r#""D:\\3DS, mine""#), r"D:\3DS, mine");
        assert_eq!(plain(r"D:/Pok\xe9mon"), "D:/Pokémon");
        assert_eq!(plain("D:/Pokémon"), "D:/Pokémon");
    }

    /// The names this gives the parts are those Omoio's own saves are found
    /// and put back by.
    #[test]
    fn saves_are_found_where_omoios_azahar_has_them() {
        let at = Folder::new("azahar-to");
        let omoio = at.0.join("omoio");
        save(&at, "Azahar", "000ff0a0");
        at.file(&format!("{}/extdata/00000000/000002a5/user/photo", on_card("Azahar")), b"x");
        let game = at.file("game.cxi", &program(TITLE));
        let old = picked(&at.0.join("Azahar"), None).unwrap().unwrap();
        let holds = look(&old, &[game.clone()], &AtomicBool::new(false)).unwrap();
        let saves = &holds.saves[0];
        let into = |part: &crate::backends::SaveFolder| {
            let into = super::super::saves::folder(&omoio, &saves.id, saves.game.as_ref().unwrap(), &part.kept_as).unwrap();
            (part.saves[0].clone(), into.join(part.saves[0].file_name().unwrap()))
        };
        crate::saves::put_all_in(&at.0, &saves.theirs.iter().map(into).collect::<Vec<_>>(), &|| Ok(())).unwrap();
        assert_eq!(super::super::saves::folders(&omoio, &saves.id, &game).len(), 2);
        let title = omoio.join(on_card("").trim_start_matches('/')).join("title/00040000/000ff0a0");
        assert!(title.join("data/00000001.metadata").is_file());
    }
}
