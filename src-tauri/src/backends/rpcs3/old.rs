//! What an RPCS3 the player had before Omoio holds, for bringing it over
//! (crate::bring_over). Everything here only reads.
//!
//! Read in RPCS3's source at 127867be7ace3eb40b2bdc0ac0b2e75bfedce18b
//! (0.0.44-20783), 25 December 2026. RPCS3 has no installer and writes
//! nothing about itself to the registry. In a user's folder only `savedata`
//! and `trophy` are ever opened.

use super::account::USER;
use crate::backends::{old_places, Holds, OldCopy, OldSaves, OldSet, SaveFolder};
use crate::core::console::Console;
use crate::core::sfo::Sfo;
use crate::core::trophies;
use crate::core::types::drive_is_away;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use tauri::AppHandle;
use yaml_rust2::{Yaml, YamlLoader};

const EXE: &str = "rpcs3.exe";

const NOTHING_YET: &str = "This RPCS3 hasn't saved anything yet, so there is nothing to bring over.";

/// The folder RPCS3 is told to keep its data in (Utilities/File.cpp lines
/// 2656 to 2672). It counts only where Omoio has the variable too.
pub fn config_dir() -> Option<PathBuf> {
    std::env::var_os("RPCS3_CONFIG_DIR").filter(|dir| !dir.is_empty()).map(PathBuf::from)
}

pub fn copies(app: &AppHandle) -> Vec<OldCopy> {
    // EmuDeck's place for it is in functions/EmuScripts/emuDeckRPCS3.ps1.
    let programs = old_places::programs(app, EXE, "rpcs3", "RPCS3");
    let config_dir = config_dir();
    let folders = programs.iter().filter_map(|program| program.parent());
    folders.filter_map(|folder| picked(folder, config_dir.as_deref())?.ok()).collect()
}

/// A folder with RPCS3 in it, or the data folder of one.
pub fn picked(folder: &Path, config_dir: Option<&Path>) -> Option<Result<OldCopy, String>> {
    let program = folder.join(EXE);
    let copy = |data: PathBuf, program: Option<PathBuf>| OldCopy { console: Console::Ps3, name: "RPCS3", data, program, exes: &[EXE], user: None };
    if program.is_file() {
        let data = data_of(folder, config_dir);
        return Some(if holds_data(&data) { Ok(copy(data, Some(program))) } else { Err(NOTHING_YET.to_string()) });
    }
    holds_data(folder).then(|| {
        let beside = folder.parent().map(|parent| parent.join(EXE)).filter(|program| program.is_file());
        Ok(copy(folder.to_path_buf(), beside))
    })
}

/// `portable` beside the program, then the variable, then the program's own
/// folder (Utilities/File.cpp lines 2647 to 2697).
fn data_of(folder: &Path, config_dir: Option<&Path>) -> PathBuf {
    let portable = folder.join("portable");
    match config_dir {
        _ if portable.is_dir() => portable,
        Some(dir) => dir.to_path_buf(),
        None => folder.to_path_buf(),
    }
}

fn holds_data(data: &Path) -> bool {
    ["config/vfs.yml", "config/games.yml", "games.yml", "dev_hdd0/home"].iter().any(|name| data.join(name).exists())
}

fn yaml(file: &Path) -> Option<Yaml> {
    YamlLoader::load_from_str(&std::fs::read_to_string(file).ok()?).ok()?.into_iter().next()
}

/// The PS3's drive, where `vfs.yml` says it is (Emu/vfs_config.h lines 12 to
/// 25; `cfg_vfs::get`, Emu/vfs_config.cpp lines 14 to 65).
fn hdd0(data: &Path) -> PathBuf {
    let places = yaml(&data.join("config").join("vfs.yml"));
    let place = |name: &str| {
        let text = places.as_ref()?.as_hash()?.get(&Yaml::String(name.to_string()))?.as_str()?;
        Some(text.to_string()).filter(|text| !text.is_empty())
    };
    let emulator = place("$(EmulatorDir)").unwrap_or_else(|| data.to_string_lossy().into_owned());
    let emulator = format!("{}/", emulator.trim_end_matches(['/', '\\']));
    PathBuf::from(place("/dev_hdd0/").unwrap_or_else(|| "$(EmulatorDir)dev_hdd0/".to_string()).replace("$(EmulatorDir)", &emulator))
}

/// What the folders in `folder` are called, with any that is a link followed:
/// EmuDeck and Scoop keep `savedata` and `trophy` behind one.
fn folders(folder: &Path) -> Vec<(String, PathBuf)> {
    let entries = std::fs::read_dir(folder).into_iter().flatten().flatten();
    let mut found: Vec<_> = entries
        .map(|entry| (entry.file_name().to_string_lossy().into_owned(), entry.path()))
        .filter(|(_, path)| path.is_dir())
        .collect();
    found.sort();
    found
}

/// The users with saves or trophies, and the one it was last played with
/// (Emu/system_utils.cpp lines 61 to 71; rpcs3qt/user_account.cpp lines 18 to
/// 60; rpcs3qt/persistent_settings.cpp lines 42 to 59).
fn users(data: &Path, home: &Path) -> (Vec<(String, String)>, Option<String>) {
    let is_user = |name: &str| name.len() == 8 && name != "00000000" && name.bytes().all(|b| b.is_ascii_digit());
    let played = |path: &Path| ["savedata", "trophy"].iter().any(|part| !folders(&path.join(part)).is_empty());
    let users: Vec<(String, String)> = folders(home)
        .into_iter()
        .filter(|(id, path)| is_user(id) && played(path))
        .map(|(id, path)| {
            let name = std::fs::read_to_string(path.join("localusername")).unwrap_or_default();
            let name = if name.trim().is_empty() { id.clone() } else { name.trim().to_string() };
            (id, name)
        })
        .collect();
    let settings = std::fs::read_to_string(data.join("GuiConfigs").join("persistent_settings.dat")).unwrap_or_default();
    let last = crate::backends::dolphin::ini::get(&settings, "Users", "active_user").unwrap_or_else(|| USER.to_string());
    let one = users.iter().find(|(id, _)| *id == last).or(users.first()).map(|(id, _)| id.clone());
    (users, one)
}

fn category(folder: &Path) -> Option<String> {
    Sfo::parse(&std::fs::read(folder.join("PARAM.SFO")).ok()?).ok()?.text("CATEGORY").map(str::to_string)
}

/// A PSN game, a PS1 Classic or a PSP remaster (Emu/System.cpp lines 2239 to
/// 2284).
fn is_installed(category: &str) -> bool {
    ["HG", "1P", "PE"].contains(&category)
}

/// The title id a save's name starts with, as nearly every game names its
/// saves. The name is the game's own choice (Emu/Cell/Modules/cellSaveData.cpp
/// lines 1542 to 1546), so one without can't be told whose it is.
fn title_id(name: &str) -> Option<&str> {
    let id = name.get(..9).filter(|id| id.is_ascii())?;
    let (letters, digits) = id.split_at(4);
    (letters.bytes().all(|b| b.is_ascii_uppercase()) && digits.bytes().all(|b| b.is_ascii_digit())).then_some(id)
}

/// Each game's saves, and how many can't be told whose they are. `.backup_`
/// and `.working_` are halves of one being written (cellSaveData.cpp lines
/// 1555, 2236 to 2301). A folder is a save when its PARAM.SFO says so (lines
/// 285 to 304). One whose PARAM.SFO can't be read still counts for the game it
/// is named after, so that game's saves come whole or not at all.
fn saves(savedata: &Path) -> (Vec<OldSaves>, usize) {
    let mut games: BTreeMap<String, (Option<String>, Vec<PathBuf>)> = BTreeMap::new();
    let mut unknown = 0;
    for (name, path) in folders(savedata) {
        let about = match std::fs::read(path.join("PARAM.SFO")) {
            Ok(held) => Sfo::parse(&held).ok().filter(|sfo| sfo.text("SAVEDATA_DIRECTORY").is_some()),
            Err(why) if why.kind() == std::io::ErrorKind::NotFound => None,
            Err(_) => Some(Sfo::default()),
        };
        let Some(sfo) = about.filter(|_| !name.starts_with('.')) else {
            continue;
        };
        let Some(id) = title_id(&name) else {
            unknown += 1;
            continue;
        };
        let (title, saves) = games.entry(id.to_string()).or_default();
        *title = title.take().or_else(|| sfo.title().map(|title| title.split_whitespace().collect::<Vec<_>>().join(" ")));
        saves.push(path);
    }
    let games = games.into_iter().map(|(id, (name, saves))| {
        let theirs = vec![SaveFolder { kept_as: USER.to_string(), path: savedata.to_path_buf(), saves }];
        OldSaves { console: Console::Ps3, id, name, theirs, ..OldSaves::default() }
    });
    (games.collect(), unknown)
}

/// The sets with something unlocked, or that can't be read. RPCS3 makes the others again as a game
/// starts (Emu/Cell/Modules/sceNpTrophy.cpp lines 470 to 500).
fn sets(folder: &Path, into: &Path) -> Vec<OldSet> {
    folders(folder)
        .into_iter()
        .filter(|(id, path)| {
            trophies::is_set_id(id)
                && match std::fs::read(path.join("TROPUSR.DAT")) {
                    Ok(held) => !trophies::unlocked(&held).is_empty(),
                    Err(why) => why.kind() != std::io::ErrorKind::NotFound,
                }
        })
        .map(|(id, folder)| OldSet {
            name: std::fs::read(folder.join("TROPCONF.SFM")).ok().and_then(|sfm| Some(trophies::read_set(&id, &sfm)?.title)),
            into: into.join(&id),
            id,
            folder,
        })
        .collect()
}

/// The places in `games.yml` (Emu/games_config.cpp lines 94 to 210), which
/// very old copies keep beside the program. A disc's own PS3_GAME folder is
/// marked with `/./` at its end (Emu/System.cpp lines 2180 to 2184).
fn listed(data: &Path) -> Vec<PathBuf> {
    let list = [data.join("config").join("games.yml"), data.join("games.yml")].iter().find_map(|file| yaml(file));
    let places = list.as_ref().and_then(|list| list.as_hash()).into_iter().flat_map(|list| list.values());
    places
        .filter_map(|place| place.as_str())
        .map(|place| match place.strip_suffix("/./") {
            Some(inside) => Path::new(inside).parent().unwrap_or(Path::new(inside)).to_path_buf(),
            None => PathBuf::from(place.trim_end_matches(['/', '\\'])),
        })
        .collect()
}

/// `omoio_home` is the user's folder in Omoio's RPCS3.
pub fn look(old: &OldCopy, omoio_home: &Path, has_firmware: bool) -> Result<Holds, String> {
    for file in ["config/vfs.yml", "config/games.yml", "games.yml"] {
        old_places::settings("RPCS3", &old.data.join(file))?;
    }
    let hdd0 = hdd0(&old.data);
    let mut holds = Holds::default();
    let mut installed = 0;
    for game in listed(&old.data) {
        if drive_is_away(&game) {
            holds.away.push(game);
        } else if category(&game).is_some_and(|kind| is_installed(&kind)) {
            // RPCS3 writes into the folder of one it plays from another
            // place (Emu/System.cpp lines 2284 to 2292).
            installed += 1;
        } else {
            holds.games.push(game);
        }
    }

    // rpcs3qt/persistent_settings.h line 13, in milliseconds.
    let kept = std::fs::read_to_string(old.data.join("GuiConfigs").join("persistent_settings.dat")).unwrap_or_default();
    holds.time = old_places::numbers(&kept, "Playtime").into_iter().map(|(id, played)| (id, played / 1000)).collect();

    let mut unknown = 0;
    let mut data = false;
    if drive_is_away(&hdd0) {
        holds.problems.push(old_places::saves_away("RPCS3", &hdd0));
    } else {
        for (_, folder) in folders(&hdd0.join("game")) {
            match category(&folder).as_deref() {
                Some(kind) if is_installed(kind) => installed += 1,
                Some("GD") => data = true,
                _ => {}
            }
        }
        let home = hdd0.join("home");
        let (users, last) = users(&old.data, &home);
        holds.user = old.user.clone().filter(|chosen| users.iter().any(|(id, _)| id == chosen)).or(last);
        holds.users = users;
        let user = holds.user.as_ref().map(|user| home.join(user));
        let parts = user.iter().flat_map(|user| ["savedata", "trophy"].map(|part| user.join(part)));
        let places: Vec<PathBuf> = std::iter::once(home.clone()).chain(parts).collect();
        holds.problems.extend(old_places::shut("RPCS3", &places));
        if let Some(user) = &holds.user {
            (holds.saves, unknown) = saves(&home.join(user).join("savedata"));
            holds.trophies = sets(&home.join(user).join("trophy"), &omoio_home.join("trophy"));
        }
    }

    holds.stays = [
        Some(old_places::CONTROLLERS.to_string()),
        Some(old_places::SETTINGS.to_string()),
        (!folders(&old.data.join("savestates")).is_empty()).then(|| old_places::SAVE_STATES.to_string()),
        data.then(|| "Game updates and installed data. Omoio gets official updates from Sony, in Settings, under Game updates.".to_string()),
        (!has_firmware).then(|| "The PS3 firmware. Add it in Settings, under Emulators.".to_string()),
    ]
    .into_iter()
    .flatten()
    .collect();
    let left = [
        old_places::counted(
            installed,
            "1 game is installed in RPCS3 itself. Playing it from there would change your old RPCS3.",
            "{n} games are installed in RPCS3 itself. Playing them from there would change your old RPCS3.",
        ),
        old_places::counted(unknown, "1 save Omoio can't match to a game.", "{n} saves Omoio can't match to a game."),
    ];
    holds.left = left.into_iter().flatten().collect();
    Ok(holds)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::backends::old_places::tests::Folder;
    use crate::import::tests::sfo as sfo_file;

    fn save(at: &Folder, folder: &str) {
        let name = folder.rsplit('/').next().unwrap();
        at.file(&format!("{folder}/PARAM.SFO"), &save_sfo(name));
    }

    pub(crate) fn save_sfo(name: &str) -> Vec<u8> {
        sfo_file(&[("CATEGORY", "SD"), ("SAVEDATA_DIRECTORY", name), ("TITLE", "A\nGame")])
    }

    #[test]
    fn portable_comes_before_the_variable_and_that_before_the_programs_folder() {
        let at = Folder::new("places");
        at.file("rpcs3/rpcs3.exe", b"");
        let (program, told) = (at.0.join("rpcs3"), at.0.join("told"));
        assert_eq!(picked(&program, None), Some(Err(NOTHING_YET.to_string())));
        assert_eq!(picked(&at.0, None), None, "no RPCS3");

        at.file("rpcs3/config/games.yml", b"");
        at.file("told/config/games.yml", b"");
        let data = |told: Option<&Path>| picked(&program, told).unwrap().unwrap().data;
        assert_eq!(data(None), program);
        assert_eq!(data(Some(&told)), told);
        at.file("rpcs3/portable/config/games.yml", b"");
        assert_eq!(data(Some(&told)), program.join("portable"));

        let itself = picked(&program.join("portable"), None).unwrap().unwrap();
        assert_eq!((itself.data, itself.program), (program.join("portable"), Some(program.join(EXE))));
    }

    #[cfg(windows)]
    #[test]
    fn the_ps3s_drive_is_where_vfs_yml_says() {
        let at = Folder::new("vfs");
        let vfs = |text: &str| {
            at.file("config/vfs.yml", text.as_bytes());
            hdd0(&at.0)
        };
        assert_eq!(hdd0(&at.0), at.0.join("dev_hdd0"), "no file");
        assert_eq!(vfs("$(EmulatorDir): \"\"\n/dev_hdd0/: \"\"\n"), at.0.join("dev_hdd0"));
        assert_eq!(vfs("$(EmulatorDir): \"\"\n/dev_hdd0/: $(EmulatorDir)dev_hdd0/\n"), at.0.join("dev_hdd0"));
        assert_eq!(vfs("$(EmulatorDir): E:/PS3\n/dev_hdd0/: $(EmulatorDir)dev_hdd0/\n"), Path::new("E:/PS3/dev_hdd0"));
        assert_eq!(vfs("/dev_hdd0/: F:\\hdd\\\n"), Path::new("F:/hdd"));
    }

    /// The folder RPCS3 falls back to may hold older saves, so it isn't
    /// looked in instead.
    #[cfg(windows)]
    #[test]
    fn a_drive_that_is_away_is_said_and_nothing_is_read_instead() {
        let at = Folder::new("away");
        let away = (b'D'..=b'Z').map(|letter| format!("{}:", letter as char)).find(|root| !Path::new(&format!("{root}\\")).exists()).unwrap();
        save(&at, "dev_hdd0/home/00000001/savedata/BLES01689");
        at.file("config/vfs.yml", format!("/dev_hdd0/: {away}/hdd/\n").as_bytes());
        at.file("config/games.yml", format!("BLES01689: {away}/Games/One/\n").as_bytes());
        let old = picked(&at.0, None).unwrap().unwrap();
        let holds = look(&old, &at.0.join("omoio"), true).unwrap();
        assert!(holds.saves.is_empty());
        assert_eq!(holds.problems[0], format!("RPCS3 keeps its saves on drive {away}, which isn't connected. Connect it, then look again."));
        assert_eq!(holds.away.len(), 1);
    }

    #[test]
    fn games_yml_gives_each_kind_of_place() {
        let at = Folder::new("games");
        at.file("config/games.yml", b"BLES00001: C:/Games/One/\nBLES00002: \"C:/Games/Two/PS3_GAME/./\"\nBLES00003: C:/Games/Three.iso\n");
        assert_eq!(listed(&at.0), ["C:/Games/One", "C:/Games/Two", "C:/Games/Three.iso"].map(PathBuf::from));
    }

    #[cfg(windows)]
    #[test]
    fn saves_are_sorted_by_game_and_halves_left_out() {
        use std::os::windows::fs::OpenOptionsExt;
        let at = Folder::new("saves");
        let home = "dev_hdd0/home/00000002";
        for name in ["BLES01689", "BLES01689-AUTO", "BLUS30001", "MYSAVE", ".backup_BLES01689", ".working_BLUS30001"] {
            save(&at, &format!("{home}/savedata/{name}"));
        }
        at.file(&format!("{home}/savedata/BLES09999/PARAM.SFO"), b"not a save");
        at.file(&format!("{home}/localusername"), b"Spyro");
        save(&at, "dev_hdd0/home/00000001/savedata/BLES00001");
        at.file("GuiConfigs/persistent_settings.dat", b"[Users]\nactive_user=00000002\n");
        for (id, kind) in [("NPEB00001", "HG"), ("NPEE00002", "1P"), ("NPEH00003", "PE")] {
            at.file(&format!("dev_hdd0/game/{id}/PARAM.SFO"), &sfo_file(&[("CATEGORY", kind)]));
        }
        at.file("dev_hdd0/game/BLES01689/PARAM.SFO", &sfo_file(&[("CATEGORY", "GD")]));
        // Nobody may read this one, so the look would fail if it tried.
        let licence = at.file(&format!("{home}/exdata/a.rap"), b"never read");
        let held = std::fs::OpenOptions::new().read(true).share_mode(0).open(licence).unwrap();

        let mut old = picked(&at.0, None).unwrap().unwrap();
        let holds = look(&old, &at.0.join("omoio"), false).unwrap();
        drop(held);
        assert_eq!(holds.users, [("00000001".into(), "00000001".into()), ("00000002".to_string(), "Spyro".to_string())]);
        assert_eq!(holds.user.as_deref(), Some("00000002"), "the one last played with");
        let found: Vec<_> = holds.saves.iter().map(|game| (game.id.as_str(), game.theirs[0].saves.len())).collect();
        assert_eq!(found, [("BLES01689", 2), ("BLUS30001", 1)]);
        assert_eq!(holds.saves[0].name.as_deref(), Some("A Game"));
        assert_eq!(holds.saves[0].theirs[0].kept_as, USER, "Omoio plays as one user");
        let said = [holds.stays, holds.left].concat().join("\n");
        for part in ["3 games are installed", "Game updates and installed data", "firmware", "1 save Omoio can't match"] {
            assert!(said.contains(part), "{part}");
        }
        assert!(!said.to_lowercase().contains("exdata") && !said.contains("licence"));

        old.user = Some("00000001".to_string());
        assert_eq!(look(&old, &at.0.join("omoio"), true).unwrap().saves[0].id, "BLES00001", "the one chosen");
    }

    #[cfg(windows)]
    #[test]
    fn what_cant_be_read_is_said_and_not_taken_for_nothing() {
        use crate::core::trophies::tests::tropusr;
        use std::os::windows::fs::OpenOptionsExt;
        let hold = |file: &Path| std::fs::OpenOptions::new().read(true).share_mode(0).open(file).unwrap();
        let at = Folder::new("unread");
        let home = "dev_hdd0/home/00000001";
        save(&at, &format!("{home}/savedata/BLES01689"));
        save(&at, &format!("{home}/savedata/BLES01689-AUTO"));
        let set = at.file(&format!("{home}/trophy/NPWR00001_00/TROPUSR.DAT"), &tropusr(&[(0, Some(1))]));
        let vfs = at.file("config/vfs.yml", b"");
        let old = picked(&at.0, None).unwrap().unwrap();
        let held = [hold(&at.0.join(home).join("savedata/BLES01689-AUTO/PARAM.SFO")), hold(&set)];
        let holds = look(&old, &at.0.join("omoio"), true).unwrap();
        assert_eq!(holds.saves[0].theirs[0].saves.len(), 2, "whole or not at all");
        assert_eq!(holds.trophies.len(), 1);
        drop(held);

        let held = hold(&vfs);
        let why = look(&old, &at.0.join("omoio"), true).err().unwrap();
        drop(held);
        assert!(why.contains("couldn't read RPCS3's settings"));
    }

    /// The name this gives the user's part is the one Omoio's own saves are
    /// found and put back by.
    #[test]
    fn saves_are_found_where_omoios_rpcs3_has_them() {
        use crate::backends::rpcs3::saves::{folder_in, folders_in};
        let at = Folder::new("to");
        save(&at, "old/dev_hdd0/home/00000004/savedata/BLES01689-AUTO");
        let old = picked(&at.0.join("old"), None).unwrap().unwrap();
        let part = &look(&old, &at.0.join("omoio"), true).unwrap().saves[0].theirs[0];
        let home = at.0.join("omoio").join("home");
        let into = folder_in(&home, &part.kept_as).join(part.saves[0].file_name().unwrap());
        crate::saves::put_all_in(&at.0, &[(part.saves[0].clone(), into)], &|| Ok(())).unwrap();
        let found = folders_in(&home, "BLES01689");
        assert_eq!((found.len(), found[0].kept_as.as_str(), found[0].saves.len()), (1, USER, 1));
    }

    #[cfg(windows)]
    #[test]
    fn saves_and_trophies_behind_a_link_are_found() {
        use std::os::windows::process::CommandExt;
        let at = Folder::new("link");
        save(&at, "Emulation/saves/BLES01689");
        std::fs::create_dir_all(at.0.join("rpcs3/dev_hdd0/home/00000001")).unwrap();
        let link = at.0.join("rpcs3/dev_hdd0/home/00000001/savedata");
        let made = std::process::Command::new("cmd")
            .args(["/c", "mklink", "/J"])
            .arg(link.to_string_lossy().replace('/', "\\"))
            .arg(at.0.join("Emulation").join("saves"))
            .creation_flags(0x0800_0000)
            .output()
            .unwrap();
        assert!(made.status.success());
        let old = picked(&at.0.join("rpcs3"), None).unwrap().unwrap();
        assert_eq!(look(&old, &at.0.join("omoio"), true).unwrap().saves.len(), 1);
        std::fs::remove_dir(&link).unwrap();
    }

    #[test]
    fn only_trophy_sets_with_something_unlocked_come() {
        use crate::core::trophies::tests::{tropusr, SFM};
        let at = Folder::new("trophies");
        at.file("NPWR00001_00/TROPUSR.DAT", &tropusr(&[(0, Some(1_600_000_000)), (1, None)]));
        at.file("NPWR00001_00/TROPCONF.SFM", SFM.as_bytes());
        at.file("NPWR00002_00/TROPUSR.DAT", &tropusr(&[(0, None)]));
        at.file("NPWR00003_00\u{ff04}temp\u{ff04}1/TROPUSR.DAT", &tropusr(&[(0, Some(1))]));
        let found = sets(&at.0, Path::new("into"));
        assert_eq!(found.len(), 1);
        assert_eq!((found[0].name.as_deref(), found[0].into.as_path()), (Some("Bits & Pieces"), Path::new("into/NPWR00001_00")));
    }
}
