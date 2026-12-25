//! Where Azahar keeps a 3DS game's saved games, for Omoio's backups of them
//! (crate::saves), read in Azahar's source at the release Omoio installs
//! (src/core/file_sys/archive_source_sd_savedata.cpp and
//! archive_extsavedata.cpp, Azahar 2127.1.1, read 22 December 2026).
//!
//! Both kinds are plain files on Azahar's copy of the console's SD card,
//! under two folders the console names by its own numbers and Azahar by
//! zeros. A game's save is in its title's `data` folder. What a game keeps
//! beside it, such as pictures or downloaded levels, is extra data, under a
//! number of its own that its program gives (`ctr::Game::extra_data`).

use crate::backends::SaveFolder;
use crate::core::console::Console;
use crate::core::ctr;
use crate::core::library::Game;
use std::path::{Path, PathBuf};

const SAVE: &str = "save";
/// What the game's save is called in its title's folder.
const DATA: &str = "data";
/// Two games can name the same, as Pokémon X and Y do.
pub(super) const EXTRA_DATA: &str = "extra data";

/// The console's part of the SD card in `sdmc`.
pub(super) fn card(sdmc: &Path) -> PathBuf {
    let zeros = "0".repeat(32);
    sdmc.join("Nintendo 3DS").join(&zeros).join(&zeros)
}

/// The title id's two halves, as the card's folders are named.
fn halves(id: u64) -> (String, String) {
    (format!("{:08x}", id >> 32), format!("{:08x}", id & 0xFFFF_FFFF))
}

fn title_id(library_id: &str) -> Option<u64> {
    (library_id.len() == 16).then(|| u64::from_str_radix(library_id, 16).ok()).flatten()
}

/// Homebrew has none, and writes wherever on the card it likes.
pub fn has_title(library_id: &str) -> bool {
    title_id(library_id).is_some()
}

fn extra_data(game: &Path) -> Option<u64> {
    ctr::read(&mut std::fs::File::open(game).ok()?).ok()?.extra_data
}

/// Whether another 3DS game in `library` names the same extra data. One whose
/// file can't be read, as on a drive that is away, may.
pub(super) fn is_shared(game: &Game, library: &[Game]) -> bool {
    let Some(id) = extra_data(&game.path) else {
        return false;
    };
    let others = library.iter().filter(|other| {
        other.console == Console::N3ds && other.is_set_up() && other.title_id != game.title_id && has_title(&other.title_id)
    });
    let read = |path: &Path| ctr::read(&mut std::fs::File::open(path).ok()?).ok();
    others.map(|other| read(&other.path)).any(|other| other.is_none_or(|other| other.extra_data == Some(id)))
}

pub(super) fn has_files(dir: &Path) -> bool {
    std::fs::read_dir(dir).into_iter().flatten().flatten().any(|entry| {
        let path = entry.path();
        path.is_file() || (path.is_dir() && has_files(&path))
    })
}

pub fn folders(user: &Path, library_id: &str, game: &Path) -> Vec<SaveFolder> {
    folders_on(&card(&user.join("sdmc")), library_id, game)
}

/// The same on any `card`.
pub(super) fn folders_on(card: &Path, library_id: &str, game: &Path) -> Vec<SaveFolder> {
    let kept = |kept_as: &str, path: Option<PathBuf>, inside: Option<String>| {
        let path = path?;
        let saves = path.join(inside?);
        has_files(&saves).then(|| SaveFolder { kept_as: kept_as.to_string(), path, saves: vec![saves] })
    };
    [
        kept(SAVE, folder_on(card, library_id, game, SAVE), Some(DATA.to_string())),
        kept(EXTRA_DATA, folder_on(card, library_id, game, EXTRA_DATA), extra_data(game).map(|id| halves(id).1)),
    ]
    .into_iter()
    .flatten()
    .collect()
}

/// The folder a backup's part goes back into. The extra data's number is
/// read from the game, so its folder is known only while the game is there.
pub fn folder(user: &Path, library_id: &str, game: &Path, kept_as: &str) -> Option<PathBuf> {
    folder_on(&card(&user.join("sdmc")), library_id, game, kept_as)
}

fn folder_on(card: &Path, library_id: &str, game: &Path, kept_as: &str) -> Option<PathBuf> {
    match kept_as {
        SAVE => {
            let (upper, lower) = halves(title_id(library_id)?);
            Some(card.join("title").join(upper).join(lower))
        }
        EXTRA_DATA => Some(card.join("extdata").join(halves(extra_data(game)?).0)),
        _ => None,
    }
}

/// Every game's extra data lies in the one folder, so only the game's own
/// number there is its own.
pub fn is_save_of(game: &Path, kept_as: &str, save: &Path) -> bool {
    let named = |name: &str| save.is_dir() && save.file_name().is_some_and(|own| own.eq_ignore_ascii_case(name));
    match kept_as {
        SAVE => named(DATA),
        EXTRA_DATA => extra_data(game).is_some_and(|id| named(&halves(id).1)),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::ctr::tests::{program, TITLE};

    #[test]
    fn extra_data_another_game_names_is_shared() {
        let dir = std::env::temp_dir().join(format!("omoio-azahar-shared-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let game = |id: u64, file: &str| Game { path: dir.join(file), ..Game::not_set_up(Console::N3ds, format!("{id:016X}"), file.into()) };
        let (one, other) = (game(TITLE, "one.cxi"), game(TITLE + 1, "other.cxi"));
        std::fs::write(&one.path, program(TITLE)).unwrap();
        assert!(!is_shared(&one, &[one.clone()]));
        assert!(!is_shared(&one, &[one.clone(), Game::not_set_up(Console::N3ds, other.title_id.clone(), "noted".into())]));
        assert!(is_shared(&one, &[one.clone(), other.clone()]), "its file is away");
        // The made up programs all name the same.
        std::fs::write(&other.path, program(TITLE + 1)).unwrap();
        assert!(is_shared(&one, &[one.clone(), other]));
        let elsewhere = Game { console: Console::WiiU, ..game(TITLE + 2, "away") };
        assert!(!is_shared(&one, &[elsewhere]), "another console's");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_save_and_its_extra_data_are_found_once_there_are_any() {
        let dir = std::env::temp_dir().join(format!("omoio-azahar-saves-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let game = dir.join("game.cxi");
        std::fs::write(&game, program(TITLE)).unwrap();
        let id = format!("{TITLE:016X}");
        // The folders Azahar made for this title on 22 December 2026.
        let zeros = "0".repeat(32);
        let card = dir.join("sdmc").join("Nintendo 3DS").join(&zeros).join(&zeros);
        let title = card.join("title").join("00040000").join("000ff0a0");
        let extra = card.join("extdata").join("00000000");
        std::fs::create_dir_all(title.join("data").join("00000001")).unwrap();
        assert!(folders(&dir, &id, &game).is_empty(), "an empty folder is no save");
        std::fs::write(title.join("data").join("00000001").join("save.bin"), "x").unwrap();
        std::fs::create_dir_all(extra.join("000002a5").join("user")).unwrap();
        std::fs::write(extra.join("000002a5").join("user").join("photo"), "x").unwrap();
        std::fs::create_dir_all(extra.join("000002a6")).unwrap();
        std::fs::write(extra.join("000002a6").join("another game's"), "x").unwrap();
        assert_eq!(
            folders(&dir, &id, &game),
            [
                SaveFolder { kept_as: SAVE.to_string(), path: title.clone(), saves: vec![title.join("data")] },
                SaveFolder { kept_as: EXTRA_DATA.to_string(), path: extra.clone(), saves: vec![extra.join("000002a5")] },
            ]
        );
        let mine = |part: &str, save: PathBuf| is_save_of(&game, part, &save);
        assert!(mine(SAVE, title.join("data")) && mine(EXTRA_DATA, extra.join("000002a5")));
        assert!(!mine(EXTRA_DATA, extra.join("000002a6")), "another game's extra data");
        assert!(!mine(SAVE, extra.join("000002a5")) && !mine(EXTRA_DATA, title.join("data")));
        std::fs::remove_file(&game).unwrap();
        assert_eq!(folder(&dir, &id, &game, SAVE), Some(title), "the save alone, with the game away");
        assert_eq!(folder(&dir, &id, &game, EXTRA_DATA), None);
        assert_eq!(folder(&dir, "3DSX0123456789AB", &game, SAVE), None, "homebrew has no title");
        assert!(has_title(&id) && !has_title("3DSX0123456789AB"));
        assert_eq!(folder(&dir, &id, &game, ".."), None);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
