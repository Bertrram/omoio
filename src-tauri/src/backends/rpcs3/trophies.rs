//! A PS3 game's trophies: what the game's own sets hold, and what the
//! player has unlocked in RPCS3.
//!
//! RPCS3 keeps an unlocked trophy under the set's NPWR id, in
//! `dev_hdd0/home/<user>/trophy/<NPWR id>/`, and nothing in there names the
//! game. The game does: its sets are the folders of its own TROPDIR, and
//! that is where RPCS3 gets a set from (`sceNpTrophyRegisterContext`,
//! Emu/Cell/Modules/sceNpTrophy.cpp, RPCS3/rpcs3 7172747, read 22 December
//! 2026): `TROPDIR/<NPWR id>/TROPHY.TRP` in the folder the game runs from,
//! which is its update's in dev_hdd0 once it has one, or else on the disc,
//! `PS3_GAME/TROPDIR`. So the folder's name ties the two together, with
//! nothing guessed.
//!
//! RPCS3 unpacks the set the first time the game asks for it. Until then the
//! names come out of TROPHY.TRP, which isn't encrypted (core/trophies.rs)
//! unless the disc image around it is. An encrypted image's folders can
//! still be listed, so its set is known, and shows once RPCS3 has unpacked it.
//!
//! Which sets are a game's is remembered in Omoio's folder, so its trophies
//! still show while the drive the game is on is unplugged. For a game whose
//! files went before Omoio remembered that, the set's own title tells: it is
//! the game's name (`by_title`).

use crate::core::trophies::{self, Trophies};
use crate::core::{iso9660, library::Game};
use std::collections::BTreeMap;
use std::fs::File;
use std::path::{Path, PathBuf};
use tauri::{AppHandle, Manager};

/// One of a game's sets: its NPWR id, and the file its TROPHY.TRP is, or is
/// in, with where it starts there. No file for a set only remembered.
struct Set {
    id: String,
    file: Option<PathBuf>,
    at: u64,
}

/// The PS3's languages by the number RPCS3 names a set's files with
/// (`CellSysutilLang`, Emu/Cell/Modules/cellSysutil.h), as config.yml spells
/// them (`fmt_class_string<CellSysutilLang>`, cellSysutil.cpp).
const LANGUAGES: [&str; 20] = [
    "Japanese",
    "English (US)",
    "French",
    "Spanish",
    "German",
    "Italian",
    "Dutch",
    "Portuguese (Portugal)",
    "Russian",
    "Korean",
    "Chinese (Traditional)",
    "Chinese (Simplified)",
    "Finnish",
    "Swedish",
    "Danish",
    "Norwegian",
    "Polish",
    "Portuguese (Brazil)",
    "English (UK)",
    "Turkish",
];

/// The sets in the folders a game runs from, its update's first, as RPCS3
/// looks. `update` is the game's folder in dev_hdd0.
fn sets(update: &Path, game: &Path) -> Vec<Set> {
    let mut found: Vec<Set> = Vec::new();
    let mut add = |set: Set| {
        if trophies::is_set_id(&set.id) && !found.iter().any(|known| known.id == set.id) {
            found.push(set);
        }
    };
    for folder in [crate::core::files::any_case(update, "TROPDIR"), crate::core::files::any_case(game, "PS3_GAME/TROPDIR"), crate::core::files::any_case(game, "TROPDIR")] {
        for entry in std::fs::read_dir(folder).into_iter().flatten().flatten() {
            let file = crate::core::files::any_case(&entry.path(), "TROPHY.TRP");
            if file.is_file() {
                add(Set { id: entry.file_name().to_string_lossy().into_owned(), file: Some(file), at: 0 });
            }
        }
    }
    if crate::import::is_image(game) {
        if let Ok(mut image) = File::open(game) {
            for id in iso9660::names(&mut image, &["PS3_GAME", "TROPDIR"]) {
                let trp = iso9660::locate(&mut image, &["PS3_GAME", "TROPDIR", &id, "TROPHY.TRP"]);
                if let Some(trp) = trp.filter(|trp| !trp.directory) {
                    add(Set { id, file: Some(game.to_path_buf()), at: trp.offset });
                }
            }
        }
    }
    found.sort_by(|a, b| a.id.cmp(&b.id));
    found
}

/// `found` as it is, remembered in `file`, or with the sets remembered from
/// before when the game's own files can't be read.
fn remembered(file: &Path, game: &Game, mut found: Vec<Set>) -> Vec<Set> {
    let now: Vec<String> = found.iter().map(|set| set.id.clone()).collect();
    let there = !found.is_empty() && game.path.exists();
    let _ = crate::core::files::change_list(file, |known: &mut BTreeMap<String, Vec<String>>| {
        let before = known.get(&game.title_id).cloned().unwrap_or_default();
        if there {
            let new = now != before;
            known.insert(game.title_id.clone(), now);
            return new;
        }
        for id in before {
            if !found.iter().any(|set| set.id == id) {
                found.push(Set { id, file: None, at: 0 });
            }
        }
        found.sort_by(|a, b| a.id.cmp(&b.id));
        false
    });
    found
}

/// The set in RPCS3's folder titled as `game` is, for one with nothing left
/// to say which is its own. None of another game's in `file`, and none when
/// two have that title, as nothing tells them apart.
fn by_title(file: &Path, unpacked: &Path, game: &Game) -> Option<Set> {
    // A set can have marks in its title that the game's own lacks.
    let plain = |title: &str| title.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect::<String>();
    let known: BTreeMap<String, Vec<String>> =
        std::fs::read(file).ok().and_then(|bytes| serde_json::from_slice(&bytes).ok()).unwrap_or_default();
    let wanted = plain(&game.title);
    let mut same = std::fs::read_dir(unpacked).ok()?.flatten().filter_map(|entry| {
        let id = entry.file_name().to_string_lossy().into_owned();
        if !trophies::is_set_id(&id) || known.values().flatten().any(|taken| *taken == id) {
            return None;
        }
        let set = trophies::read_set(&id, &std::fs::read(entry.path().join("TROPCONF.SFM")).ok()?)?;
        (!wanted.is_empty() && plain(&set.title) == wanted).then_some(Set { id, file: None, at: 0 })
    });
    let found = same.next()?;
    same.next().is_none().then_some(found)
}

/// The files with a set's words, for a player whose games are in `language`:
/// that language's, or else the set's own, as RPCS3 picks one.
fn words(language: Option<&str>) -> Vec<String> {
    let number = LANGUAGES.iter().position(|name| Some(*name) == language);
    number.map(|number| format!("TROP_{number:02}.SFM")).into_iter().chain(["TROP.SFM".to_string()]).collect()
}

fn packed(set: &Set, names: &[String]) -> Option<Vec<u8>> {
    let names: Vec<&str> = names.iter().map(String::as_str).collect();
    trophies::packed(&mut File::open(set.file.as_ref()?).ok()?, set.at, &names)
}

/// `unpacked` is the player's trophy folder in RPCS3.
fn read_in(unpacked: &Path, sets: &[Set], language: Option<&str>) -> Trophies {
    let mut read = Trophies::default();
    for set in sets {
        let folder = unpacked.join(&set.id);
        let parse = |bytes: Vec<u8>| trophies::read_set(&set.id, &bytes);
        let installed = std::fs::read(folder.join("TROPCONF.SFM")).ok().and_then(parse);
        let Some(mut found) = installed.or_else(|| packed(set, &words(language)).and_then(parse)) else {
            match set.file {
                Some(_) => read.waiting = true,
                None => read.missing = true,
            }
            continue;
        };
        let unlocked = trophies::unlocked(&std::fs::read(folder.join("TROPUSR.DAT")).unwrap_or_default());
        for trophy in &mut found.trophies {
            if let Some(at) = unlocked.get(&trophy.id) {
                trophy.unlocked = true;
                trophy.unlocked_at = *at;
            }
        }
        read.sets.push(found);
    }
    read
}

fn picture_in(unpacked: &Path, sets: &[Set], id: &str, trophy: u32) -> Option<Vec<u8>> {
    let set = sets.iter().find(|set| set.id == id)?;
    let name = format!("TROP{trophy:03}.PNG");
    std::fs::read(unpacked.join(&set.id).join(&name)).ok().or_else(|| packed(set, &[name]))
}

/// Where RPCS3 unpacks sets for the player, and the game's own sets.
fn places(app: &AppHandle, game: &Game) -> Option<(PathBuf, Vec<Set>)> {
    let hdd = super::install_dir(app).ok()?.join("dev_hdd0");
    let unpacked = hdd.join("home").join(super::account::USER).join("trophy");
    let known = app.path().data_dir().ok()?.join("Omoio").join("trophy-sets.json");
    let found = sets(&hdd.join("game").join(&game.title_id), &game.path);
    let mut found = remembered(&known, game, found);
    if found.is_empty() && !game.path.exists() {
        found.extend(by_title(&known, &unpacked, game));
    }
    Some((unpacked, found))
}

/// Remembers the game's sets as it starts, while its files are surely there,
/// so a trophy unlocked in it can always be shown.
pub fn remember(app: &AppHandle, game: &Game) {
    let _ = places(app, game);
}

pub fn read(app: &AppHandle, game: &Game) -> Trophies {
    let Some((unpacked, sets)) = places(app, game) else {
        return Trophies::default();
    };
    let mut read = read_in(&unpacked, &sets, super::account::game_language(app).as_deref());
    read.missing |= sets.is_empty() && !game.path.exists();
    read
}

/// A trophy's own picture, as the bytes of a PNG file.
pub fn picture(app: &AppHandle, game: &Game, set: &str, trophy: u32) -> Option<Vec<u8>> {
    let (unpacked, sets) = places(app, game)?;
    picture_in(&unpacked, &sets, set, trophy)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::language;
    use crate::core::trophies::tests::{tropusr, trp, SFM};

    const ID: &str = "NPWR00001_00";

    fn temp(name: &str) -> PathBuf {
        let root = std::env::temp_dir().join(format!("omoio-trophies-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        root
    }

    fn write(path: PathBuf, bytes: &[u8]) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, bytes).unwrap();
    }

    #[test]
    fn a_dumps_own_set_says_which_of_rpcs3s_folders_is_the_games() {
        let root = temp("dump");
        let (game, update, unpacked) = (root.join("game"), root.join("update"), root.join("trophy"));
        let danish = SFM.replace("A surprise", "En overraskelse");
        let archive = trp(&[("TROP.SFM", SFM.as_bytes()), ("TROP_14.SFM", danish.as_bytes()), ("TROP001.PNG", b"packed")]);
        write(game.join("PS3_GAME/TROPDIR").join(ID).join("TROPHY.TRP"), &archive);
        write(game.join("PS3_GAME/TROPDIR/notes/TROPHY.TRP"), &archive);
        // Another game's, which this one's dump says nothing of.
        write(unpacked.join("NPWR00002_00/TROPCONF.SFM"), SFM.as_bytes());

        let found = sets(&update, &game);
        assert_eq!(found.iter().map(|set| set.id.as_str()).collect::<Vec<_>>(), [ID]);
        // Not run yet: every trophy, locked, in the player's language.
        let new = read_in(&unpacked, &found, Some("Danish"));
        assert_eq!(new.sets[0].trophies[1].name, "En overraskelse");
        assert!(!new.waiting && new.sets[0].trophies.iter().all(|trophy| !trophy.unlocked));
        assert_eq!(read_in(&unpacked, &found, Some("Turkish")).sets[0].trophies[1].name, "A surprise");
        assert_eq!(picture_in(&unpacked, &found, ID, 1).unwrap(), b"packed");
        assert_eq!(picture_in(&unpacked, &found, "NPWR00002_00", 1), None);

        // Run, with one unlocked.
        write(unpacked.join(ID).join("TROPCONF.SFM"), SFM.as_bytes());
        write(unpacked.join(ID).join("TROPUSR.DAT"), &tropusr(&[(0, None), (1, Some(1_791_378_980))]));
        write(unpacked.join(ID).join("TROP001.PNG"), b"unpacked");
        let played = read_in(&unpacked, &found, Some("Danish"));
        assert_eq!(played.sets.len(), 1);
        assert_eq!(played.sets[0].trophies[1].name, "A surprise");
        assert_eq!(played.sets[0].trophies[1].unlocked_at, Some(1_791_378_980));
        assert!(!played.sets[0].trophies[0].unlocked);
        assert_eq!(picture_in(&unpacked, &found, ID, 1).unwrap(), b"unpacked");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_disc_images_set_is_read_where_it_lies_or_waits_when_encrypted() {
        let root = temp("image");
        let unpacked = root.join("trophy");
        let image = |name: &str, archive: &[u8]| {
            let path = root.join(name);
            let place = format!("PS3_GAME/TROPDIR/{ID}/TROPHY.TRP");
            write(path.clone(), &crate::core::ps3_image::tests::disc(&[("PS3_GAME/PARAM.SFO", b"sfo"), (&place, archive)]));
            path
        };
        let clear = sets(&root.join("none"), &image("clear.iso", &trp(&[("TROP.SFM", SFM.as_bytes())])));
        assert_eq!(read_in(&unpacked, &clear, None).sets[0].trophies.len(), 2);

        let encrypted = sets(&root.join("none"), &image("encrypted.iso", &[0x5A; 4096]));
        assert_eq!(read_in(&unpacked, &encrypted, None), Trophies { waiting: true, ..Trophies::default() });
        write(unpacked.join(ID).join("TROPCONF.SFM"), SFM.as_bytes());
        let played = read_in(&unpacked, &encrypted, None);
        assert!(!played.waiting && played.sets.len() == 1);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_games_sets_are_remembered_while_its_drive_is_away() {
        let root = temp("remembered");
        let (known, unpacked, update) = (root.join("sets.json"), root.join("trophy"), root.join("update"));
        let mut game = Game::not_set_up(crate::core::console::Console::Ps3, "BLES00001".into(), "Bits".into());
        game.path = root.join("drive");
        let ask = |game: &Game| remembered(&known, game, sets(&update, &game.path));
        assert!(ask(&game).is_empty() && !known.exists());

        write(game.path.join("PS3_GAME/TROPDIR").join(ID).join("TROPHY.TRP"), &trp(&[("TROP.SFM", SFM.as_bytes())]));
        assert_eq!(read_in(&unpacked, &ask(&game), None).sets.len(), 1);

        // Unplugged: nothing to read until RPCS3's own copy is there.
        std::fs::rename(&game.path, root.join("unplugged")).unwrap();
        assert_eq!(read_in(&unpacked, &ask(&game), None), Trophies { missing: true, ..Trophies::default() });
        write(unpacked.join(ID).join("TROPCONF.SFM"), SFM.as_bytes());
        write(unpacked.join(ID).join("TROPUSR.DAT"), &tropusr(&[(0, None), (1, Some(1_791_378_980))]));
        write(unpacked.join(ID).join("TROP001.PNG"), b"unpacked");
        let away = read_in(&unpacked, &ask(&game), None);
        assert!(!away.missing && !away.waiting && away.sets[0].trophies[1].unlocked);
        assert_eq!(picture_in(&unpacked, &ask(&game), ID, 1).unwrap(), b"unpacked");

        // An update with a set of its own doesn't hide the disc's.
        write(update.join("TROPDIR/NPWR00002_00/TROPHY.TRP"), &trp(&[("TROP.SFM", SFM.as_bytes())]));
        assert_eq!(read_in(&unpacked, &ask(&game), None).sets.len(), 2);
        let other = Game { title_id: "BLES00002".into(), ..game.clone() };
        assert!(remembered(&known, &other, Vec::new()).is_empty());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_game_gone_before_its_set_was_remembered_has_the_one_of_its_name() {
        let root = temp("by-title");
        let (known, unpacked) = (root.join("sets.json"), root.join("trophy"));
        let mut game = Game::not_set_up(crate::core::console::Console::Ps3, "BLES00001".into(), "BITS & Pieces\u{2122}".into());
        game.path = root.join("gone");
        let found = |game: &Game| by_title(&known, &unpacked, game).map(|set| set.id);
        assert_eq!(found(&game), None);
        write(unpacked.join(ID).join("TROPCONF.SFM"), SFM.as_bytes());
        write(unpacked.join(ID).join("TROPUSR.DAT"), &tropusr(&[(0, None), (1, Some(1_791_378_980))]));
        assert_eq!(found(&game).as_deref(), Some(ID));
        let set = by_title(&known, &unpacked, &game).unwrap();
        assert!(read_in(&unpacked, &[set], None).sets[0].trophies[1].unlocked);
        assert_eq!(found(&Game { title: "Bits".into(), ..game.clone() }), None);

        // Another game's own, or one of two with that title.
        std::fs::write(&known, format!(r#"{{"BLES00002":["{ID}"]}}"#)).unwrap();
        assert_eq!(found(&game), None);
        std::fs::remove_file(&known).unwrap();
        write(unpacked.join("NPWR00002_00/TROPCONF.SFM"), SFM.as_bytes());
        assert_eq!(found(&game), None);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn every_game_language_has_its_number() {
        for picked in &language::LANGUAGES {
            let name = language::rpcs3(picked.id).unwrap();
            assert!(LANGUAGES.contains(&name), "{name}");
        }
        assert_eq!(words(Some("Italian")), ["TROP_05.SFM", "TROP.SFM"]);
        assert_eq!(words(None), ["TROP.SFM"]);
    }

    /// Reads a real game's trophies and changes nothing: OMOIO_RPCS3 is
    /// RPCS3's folder, OMOIO_GAME the game's folder or .iso, and
    /// OMOIO_TITLE_ID its title id.
    #[test]
    #[ignore = "needs a real RPCS3 and the name of a game played in it"]
    fn a_real_game_that_is_gone_has_its_trophies_by_name() {
        let from = |name: &str| std::env::var(name).unwrap();
        let unpacked = Path::new(&from("OMOIO_RPCS3")).join("dev_hdd0/home").join(super::super::account::USER).join("trophy");
        let game = Game::not_set_up(crate::core::console::Console::Ps3, "NONE00000".into(), from("OMOIO_TITLE"));
        let found = by_title(Path::new("not there"), &unpacked, &game).unwrap();
        for set in read_in(&unpacked, &[found], None).sets {
            println!("{} {}: {} of {}", set.id, set.title, set.trophies.iter().filter(|trophy| trophy.unlocked).count(), set.trophies.len());
        }
    }

    #[test]
    #[ignore = "needs a real game"]
    fn a_real_games_trophies_are_read() {
        let from = |name: &str| std::env::var(name).unwrap();
        let hdd = Path::new(&from("OMOIO_RPCS3")).join("dev_hdd0");
        let found = sets(&hdd.join("game").join(from("OMOIO_TITLE_ID")), Path::new(&from("OMOIO_GAME")));
        for unpacked in [hdd.join("home").join(super::super::account::USER).join("trophy"), hdd.join("not run yet")] {
            for set in read_in(&unpacked, &found, Some("Danish")).sets {
                let unlocked: Vec<_> = set.trophies.iter().filter(|trophy| trophy.unlocked).collect();
                println!("{} {}: {} trophies, unlocked {unlocked:?}", set.id, set.title, set.trophies.len());
                println!("  first {:?}", set.trophies[0]);
                for trophy in &set.trophies {
                    let picture = picture_in(&unpacked, &found, &set.id, trophy.id).unwrap();
                    assert!(picture.starts_with(b"\x89PNG"), "{}", trophy.id);
                }
            }
        }
        assert!(!found.is_empty());
    }
}
