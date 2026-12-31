//! The few files of a PS3 disc image the picture reader needs, copied out
//! for it. omoio-portraits reads a game's folder, and a player's Spyro's
//! Adventure imported as an image got only "can't be read from a PS3 disc
//! image yet" (Discord, Devdragonx12, December 2026).
//!
//! Only an image whose files are plain is copied from: in an encrypted one
//! the game's files need the disc's key, which Omoio never uses.

use crate::core::figures::{self, Game};
use crate::core::infinity::InfinityGame;
use crate::core::toys::{self, Toy};
use crate::core::{iso9660, library, ps3_image};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

/// The files omoio-portraits reads for each Skylanders game on the PS3,
/// below PS3_GAME, as its main.rs names them (omoio-portraits v0.4.0,
/// 52b6961, read 9 December 2026), and PARAM.SFO, by which it tells the
/// game. The hats' names are in Giants' and Trap Team's global.bld, and what
/// they do in the init_setup.bld `characters` takes (v0.6.0's src/hats.rs,
/// read 30 December 2026). Trap Team's Storm Hat has no model of its own and
/// gets the shop's picture (its src/hat_pictures.rs), as two of its trinkets
/// do. Giants' badge for a Giant is read from the hub's level; the reader
/// would look through every level for it when the hub has none, and an
/// image's copy gives it only the hub and the ship. The ship has the
/// Legendary Treasures' names and pictures.
/// SWAP Force's lists of hats and treasures are in permanent.pak and the
/// treasures' pictures in collectibleicons.pak, and the elements' symbols in
/// town3_elementalstones.pak (its src/main.rs, src/finds.rs,
/// src/treasures.rs and src/swap_force_hats.rs, 4d0596a, read 31 December
/// 2026).
fn skylanders_files(game: Game) -> Option<&'static [&'static str]> {
    Some(match game {
        Game::Spyro => &["PARAM.SFO", "USRDIR/uigameimage.str"],
        Game::Giants => &[
            "PARAM.SFO",
            "USRDIR/misc/ui_collection_champions.bld",
            "USRDIR/misc/ui_cardgame_handselect_streaming.bld",
            "USRDIR/level/level_008_islandtown.bld",
            "USRDIR/level/level_hub_2_stage_1.bld",
            "USRDIR/permanent/global.bld",
        ],
        Game::SwapForce => &[
            "PARAM.SFO",
            "USRDIR/archives/characterillustrations.pak",
            "USRDIR/archives/permanent.pak",
            "USRDIR/archives/collectibleicons.pak",
            "USRDIR/archives/town3_elementalstones.pak",
        ],
        Game::TrapTeam => &[
            "PARAM.SFO",
            "USRDIR/misc/UI_Collection_Champions.arc",
            "USRDIR/misc/ui_collection_traps.arc",
            "USRDIR/misc/ui_villainvault_stream.arc",
            "USRDIR/misc/storeitem_hat_225.arc",
            "USRDIR/misc/storeitem_bauble_008.arc",
            "USRDIR/misc/storeitem_bauble_024.arc",
            "USRDIR/permanent/global.bld",
        ],
        _ => return None,
    })
}

/// The files the reader reads for Disney Infinity 1.0 (its infinity.rs,
/// `HALL_OF_HEROES` and `ICONS`, v0.5.0, read 24 December 2026).
const INFINITY_FILES: [&str; 3] = [
    "PARAM.SFO",
    "USRDIR/ASSETS/UI/HALLOFHEROES/HALLOFHEROES.ZIP",
    "USRDIR/ASSETS/UI/ICONS/ICONS.ZIP",
];

/// The files the reader reads for `game`, below PS3_GAME, a game known as
/// figure_pictures.rs knows it. LEGO Dimensions keeps everything in a few
/// large archives, GAME.DAT, GAME0.DAT and on, each listed by a .HDR of the
/// same name, and the reader looks through them all (its dimensions.rs,
/// `archives`, v0.5.0, read 24 December 2026).
fn files_for(image: &mut (impl Read + Seek), game: &library::Game) -> Option<Vec<String>> {
    let owned = |files: &[&str]| -> Vec<String> { files.iter().map(|file| file.to_string()).collect() };
    if let Some(which) = figures::game_from_title(&game.title) {
        return skylanders_files(which).map(owned);
    }
    match toys::toy_of(game.console, &game.title_id, &game.title)? {
        Toy::Infinity if InfinityGame::of(game.console, &game.title_id, &game.title) == Some(InfinityGame::One) => {
            Some(owned(&INFINITY_FILES))
        }
        Toy::ToyPad => {
            let mut files = owned(&["PARAM.SFO"]);
            for list in iso9660::names(image, &["PS3_GAME", "USRDIR"]) {
                let name = list.to_ascii_uppercase();
                if let Some(archive) = name.strip_suffix(".HDR").filter(|archive| archive.starts_with("GAME")) {
                    files.extend([format!("USRDIR/{archive}.HDR"), format!("USRDIR/{archive}.DAT")]);
                }
            }
            Some(files)
        }
        _ => None,
    }
}

/// Where the games whose upgrades the reader knows keep the characters: what
/// each one's upgrades are, and their icons.
const CHARACTERS: [&str; 3] = ["PS3_GAME", "USRDIR", "character"];

/// The files in it the reader reads for the upgrades (its src/upgrades.rs,
/// `Characters::find`): each character's two archives, the shortest named of
/// those with its number, and the prices in Trap Team. That is 1.9 GB of the
/// folder's 2.7 in Giants and 2.7 of 6.0 in Trap Team. The rest are the same
/// characters in other colours, enemies, scenes, and the villains, which
/// have numbers from 1000 on as the swappers' bottoms do, but no `_bot`.
fn characters(image: &mut (impl Read + Seek), game: Game) -> Vec<String> {
    if !matches!(game, Game::Giants | Game::TrapTeam) {
        return Vec::new();
    }
    let mut names = iso9660::names(image, &CHARACTERS);
    let stems: Vec<String> = names.iter().map(|name| stem(name)).collect();
    names.retain(|name| {
        let own = stem(name);
        let bottom = own.ends_with("_bot");
        let numbered = own
            .split_once('_')
            .and_then(|(number, _)| number.parse::<u16>().ok())
            .is_some_and(|number| bottom || !(1000..2000).contains(&number));
        let scene = own.ends_with("_musicmini") || own.ends_with("_stream");
        let variant = stems.iter().any(|plain| own.strip_prefix(plain.as_str()).is_some_and(|rest| rest.starts_with('_')));
        own == "init_setup" || (numbered && !scene && !variant)
    });
    names
}

/// Where the games keep a file for each hat, trinket and Legendary Treasure.
const COLLECTED: [[&str; 3]; 3] = [["PS3_GAME", "USRDIR", "outfit"], ["PS3_GAME", "USRDIR", "item"], ["PS3_GAME", "USRDIR", "archives"]];

/// Whether the reader draws a hat, a trinket or a treasure from this file of
/// one of those folders (its src/hat_pictures.rs, src/finds.rs and
/// src/swap_force_hats.rs). SWAP Force's list names each hat's archive, all
/// of them `<hat>_hatData`. That is from the Wii U's files; the PS3's haven't
/// been seen.
fn collected(game: Game, folder: &str, name: &str) -> bool {
    let name = name.to_ascii_lowercase();
    let numbered = |start: &str| {
        name.strip_prefix(start).and_then(|rest| rest.strip_suffix(".bld")).is_some_and(|number| number.parse::<u16>().is_ok())
    };
    match (game, folder) {
        (Game::Giants, "outfit") => numbered("hat_"),
        (Game::TrapTeam, "outfit") => numbered("hat_") || numbered("bauble_"),
        (Game::TrapTeam, "item") => numbered("levelcollectablestream_lt_"),
        (Game::SwapForce, "archives") => name.ends_with("_hatdata.pak"),
        _ => false,
    }
}

fn stem(name: &str) -> String {
    name.rsplit_once('.').map_or(name, |(stem, _)| stem).to_ascii_lowercase()
}

/// What a player is told for an image whose files are encrypted.
pub const ENCRYPTED: &str =
    "Pictures can't be read from an encrypted PS3 disc image. A decrypted image or the game's folder gives them.";

/// Whether the image's files need its key, by its own first sectors.
pub fn encrypted(image: &Path) -> bool {
    std::fs::File::open(image).is_ok_and(|mut file| {
        ps3_image::encrypted(&mut file) || ps3_image::encrypted_by_3k3y(&mut file)
    })
}

/// The files of `game` that are in the image, each with where it lies.
fn found(image: &mut (impl Read + Seek), game: &library::Game) -> Option<Vec<(String, iso9660::Entry)>> {
    let wanted = files_for(image, game)?;
    let find = |path: String| {
        let names: Vec<&str> = std::iter::once("PS3_GAME").chain(path.split('/')).collect();
        iso9660::locate(image, &names).filter(|entry| !entry.directory).map(|entry| (path, entry))
    };
    let mut found: Vec<_> = wanted.into_iter().filter_map(find).collect();
    // PARAM.SFO and at least one file with pictures.
    if found.len() < 2 {
        return None;
    }
    if let Some(which) = figures::game_from_title(&game.title) {
        let names = characters(image, which);
        for folder @ [.., last] in std::iter::once(CHARACTERS).chain(COLLECTED) {
            let there = iso9660::list(image, &folder).into_iter();
            let read = |name: &String| if folder == CHARACTERS { names.contains(name) } else { collected(which, last, name) };
            found.extend(there.filter(|(name, entry)| !entry.directory && read(name)).map(|(name, entry)| (format!("USRDIR/{last}/{name}"), entry)));
        }
    }
    Some(found)
}

/// The room the copy takes, `None` when the image isn't one to copy from.
pub fn size(game: &library::Game) -> Option<u64> {
    let mut file = std::fs::File::open(&game.path).ok()?;
    if ps3_image::encrypted(&mut file) || ps3_image::encrypted_by_3k3y(&mut file) {
        return None;
    }
    Some(found(&mut file, game)?.iter().map(|(_, entry)| entry.size).sum())
}

/// Copies the files into `into`, laid out as a game's folder, and returns
/// that folder.
pub fn make(game: &library::Game, into: &Path, progress: &dyn Fn(u32), cancel: &AtomicBool) -> Result<PathBuf, String> {
    const CANT: &str = "Couldn't copy the pictures' files out of the disc image.";
    let mut file = std::fs::File::open(&game.path).map_err(|_| CANT.to_string())?;
    let files = found(&mut file, game).ok_or(CANT)?;
    let total: u64 = files.iter().map(|(_, entry)| entry.size).sum::<u64>().max(1);
    let folder = into.join("game");
    let mut done = 0u64;
    let mut buffer = vec![0u8; 1 << 20];
    for (path, entry) in files {
        // Some of the names are the image's own.
        let to = crate::archive::safe_join(&folder.join("PS3_GAME"), &path).ok_or(CANT)?;
        if let Some(parent) = to.parent() {
            std::fs::create_dir_all(parent).map_err(|_| CANT.to_string())?;
        }
        let mut out = std::fs::File::create(&to).map_err(|_| CANT.to_string())?;
        file.seek(SeekFrom::Start(entry.offset)).map_err(|_| CANT.to_string())?;
        let mut left = entry.size;
        while left > 0 {
            if cancel.load(Ordering::Relaxed) {
                return Err("cancelled".to_string());
            }
            let take = usize::try_from(left.min(buffer.len() as u64)).unwrap_or(buffer.len());
            file.read_exact(&mut buffer[..take]).map_err(|_| CANT.to_string())?;
            out.write_all(&buffer[..take]).map_err(|_| CANT.to_string())?;
            left -= take as u64;
            done += take as u64;
            progress((done * 100 / total) as u32);
        }
    }
    Ok(folder)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn game(title_id: &str, title: &str, path: &Path) -> library::Game {
        let game = library::Game::not_set_up(crate::core::console::Console::Ps3, title_id.to_string(), title.to_string());
        library::Game { path: path.to_path_buf(), ..game }
    }

    #[test]
    fn an_image_of_a_toy_game_gives_the_files_its_pictures_are_in() {
        let root = std::env::temp_dir().join(format!("omoio-toy-copy-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        let image = root.join("Game.iso");
        std::fs::write(&image, crate::core::ps3_image::tests::disc(&[
            ("PS3_GAME/PARAM.SFO", b"sfo"),
            ("PS3_GAME/USRDIR/ASSETS/UI/HALLOFHEROES/HALLOFHEROES.ZIP", b"heroes"),
            ("PS3_GAME/USRDIR/ASSETS/UI/ICONS/ICONS.ZIP", b"icons"),
            ("PS3_GAME/USRDIR/ASSETS/UI/ICONS/OTHER.ZIP", b"others"),
        ]))
        .unwrap();
        let infinity = game("BLES01842", "Disney Infinity", &image);
        assert_eq!(size(&infinity), Some(3 + 6 + 5));
        let folder = make(&infinity, &root.join("copy"), &|_| {}, &AtomicBool::new(false)).unwrap();
        let heroes = folder.join("PS3_GAME/USRDIR/ASSETS/UI/HALLOFHEROES/HALLOFHEROES.ZIP");
        assert_eq!(std::fs::read(heroes).unwrap(), b"heroes");
        assert_eq!(size(&game("BLUS31418", "Disney Infinity: Marvel Super Heroes", &image)), None, "the reader doesn't know 2.0");

        std::fs::write(&image, crate::core::ps3_image::tests::disc(&[
            ("PS3_GAME/PARAM.SFO", b"sfo"),
            ("PS3_GAME/USRDIR/GAME.HDR", b"list"),
            ("PS3_GAME/USRDIR/GAME.DAT", b"all of it"),
            ("PS3_GAME/USRDIR/GAME0.HDR", b"more"),
            ("PS3_GAME/USRDIR/GAME0.DAT", b"the rest"),
            ("PS3_GAME/USRDIR/EBOOT.BIN", b"SCE program"),
        ]))
        .unwrap();
        let dimensions = game("BLES02105", "LEGO Dimensions", &image);
        assert_eq!(size(&dimensions), Some(3 + 4 + 9 + 4 + 8));
        let folder = make(&dimensions, &root.join("lego"), &|_| {}, &AtomicBool::new(false)).unwrap();
        assert_eq!(std::fs::read(folder.join("PS3_GAME/USRDIR/GAME0.DAT")).unwrap(), b"the rest");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn names_that_lead_out_of_the_copy_write_nothing_there() {
        let root = std::env::temp_dir().join(format!("omoio-copy-out-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        let image = root.join("Game.iso");
        let disc = |files: &[(&str, &[u8])]| std::fs::write(&image, crate::core::ps3_image::tests::disc(files)).unwrap();
        let copy = |game: &library::Game| make(game, &root.join("copy"), &|_| {}, &AtomicBool::new(false)).unwrap();

        disc(&[
            ("PS3_GAME/PARAM.SFO", b"sfo"),
            ("PS3_GAME/USRDIR/permanent/global.bld", b"prices"),
            ("PS3_GAME/USRDIR/character/5_a\\..\\..\\..\\..\\..\\..\\x.bat", b"harm"),
        ]);
        copy(&game("BLUS30968", "Skylanders Giants", &image));
        disc(&[
            ("PS3_GAME/PARAM.SFO", b"sfo"),
            ("PS3_GAME/USRDIR/GAME.HDR", b"list"),
            ("PS3_GAME/USRDIR/GAME\\..\\..\\..\\..\\..\\X.HDR", b"harm"),
        ]);
        let folder = copy(&game("BLES02105", "LEGO Dimensions", &image));
        assert!(folder.join("PS3_GAME/USRDIR/GAME.HDR").is_file());
        let mut left: Vec<_> = std::fs::read_dir(&root).unwrap().map(|entry| entry.unwrap().file_name()).collect();
        left.sort();
        assert_eq!(left, ["Game.iso", "copy"]);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn only_skylanders_games_the_reader_knows_have_files_to_copy() {
        assert!(skylanders_files(Game::Spyro).is_some_and(|files| files.contains(&"USRDIR/uigameimage.str")));
        assert!(skylanders_files(Game::TrapTeam).is_some_and(|files| files.len() == 8 && files.contains(&"USRDIR/permanent/global.bld")));
        assert_eq!(skylanders_files(Game::SuperChargers), None);
        assert!([Game::Spyro, Game::Giants, Game::SwapForce, Game::TrapTeam]
            .iter()
            .all(|&game| skylanders_files(game).is_some_and(|files| files[0] == "PARAM.SFO")));
    }

    #[test]
    fn an_image_of_giants_gives_each_characters_own_archives_too() {
        let mut disc = std::io::Cursor::new(crate::core::ps3_image::tests::disc(&[
            ("PS3_GAME/PARAM.SFO", b"sfo"),
            ("PS3_GAME/USRDIR/misc/ui_collection_champions.bld", b"pictures"),
            ("PS3_GAME/USRDIR/permanent/global.bld", b"prices"),
            ("PS3_GAME/USRDIR/character/900_someone.bld", b"script"),
            ("PS3_GAME/USRDIR/character/900_Someone.arc", b"icons"),
            ("PS3_GAME/USRDIR/character/900_someone_dark.arc", b"the same in dark"),
            ("PS3_GAME/USRDIR/character/900_musicmini.bld", b"music"),
            ("PS3_GAME/USRDIR/character/an_enemy.bld", b"enemy"),
            ("PS3_GAME/USRDIR/character/1000_a_villain.bld", b"villain"),
            ("PS3_GAME/USRDIR/character/1000_someone_bot.bld", b"half"),
            ("PS3_GAME/USRDIR/character/3099_another.bld", b"script"),
            ("PS3_GAME/USRDIR/character/init_setup.bld", b"prices"),
            ("PS3_GAME/USRDIR/outfit/Hat_004.bld", b"a hat"),
            ("PS3_GAME/USRDIR/outfit/hat_004_stream.bld", b"no hat"),
            ("PS3_GAME/USRDIR/outfit/jacket_004.bld", b"no hat either"),
        ]));
        let mut names: Vec<String> = found(&mut disc, &game("BLUS30968", "Skylanders Giants", Path::new(""))).unwrap().into_iter().map(|(path, _)| path).collect();
        names.sort();
        assert_eq!(
            names,
            [
                "PARAM.SFO",
                "USRDIR/character/1000_someone_bot.bld",
                "USRDIR/character/3099_another.bld",
                "USRDIR/character/900_Someone.arc",
                "USRDIR/character/900_someone.bld",
                "USRDIR/character/init_setup.bld",
                "USRDIR/misc/ui_collection_champions.bld",
                "USRDIR/outfit/Hat_004.bld",
                "USRDIR/permanent/global.bld",
            ]
        );
        assert!(characters(&mut disc, Game::SwapForce).is_empty(), "the reader knows none of its upgrades");
    }

    #[test]
    fn an_image_gives_the_files_of_trinkets_treasures_and_swap_forces_hats() {
        let names = |title_id: &str, title: &str, files: &[&str]| {
            let files: Vec<(String, &[u8])> = files.iter().map(|file| (format!("PS3_GAME/{file}"), &b"file"[..])).collect();
            let files: Vec<(&str, &[u8])> = files.iter().map(|(path, bytes)| (path.as_str(), *bytes)).collect();
            let mut disc = std::io::Cursor::new(crate::core::ps3_image::tests::disc(&files));
            let mut names: Vec<String> = found(&mut disc, &game(title_id, title, Path::new(""))).unwrap().into_iter().map(|(path, _)| path).collect();
            names.sort();
            names
        };
        let wanted = [
            "PARAM.SFO",
            "USRDIR/item/levelcollectablestream_lt_300.bld",
            "USRDIR/misc/storeitem_bauble_008.arc",
            "USRDIR/misc/storeitem_bauble_024.arc",
            "USRDIR/outfit/bauble_000.bld",
            "USRDIR/outfit/hat_004.bld",
        ];
        let others = [
            "USRDIR/item/levelcollectablestream_hatbox.bld",
            "USRDIR/item/levelcollectablestream_persephone.arc",
            "USRDIR/misc/storeitem_bauble_008.bld",
            "USRDIR/misc/storeitem_bauble_011.arc",
        ];
        assert_eq!(names("BLES02055", "Skylanders Trap Team", &[&wanted[..], &others].concat()), wanted);

        let wanted = [
            "PARAM.SFO",
            "USRDIR/archives/Cowboy_hatData.pak",
            "USRDIR/archives/collectibleicons.pak",
            "USRDIR/archives/permanent.pak",
            "USRDIR/archives/wabbit_hatdata.pak",
        ];
        assert_eq!(names("BLES01860", "Skylanders SWAP Force", &[&wanted[..], &["USRDIR/archives/woodburrow.pak"]].concat()), wanted);

        let wanted = ["PARAM.SFO", "USRDIR/level/level_hub_2_stage_1.bld", "USRDIR/permanent/global.bld"];
        assert_eq!(names("BLES01689", "Skylanders Giants", &[&wanted[..], &["USRDIR/level/level_hub_2_stage_1.arc"]].concat()), wanted);
    }

    #[test]
    fn a_plain_image_gives_its_picture_files_laid_out_as_a_folder() {
        let bytes = crate::core::ps3_image::tests::disc(&[
            ("PS3_GAME/PARAM.SFO", b"sfo"),
            ("PS3_GAME/USRDIR/uigameimage.str", b"strm pictures"),
            ("PS3_GAME/USRDIR/EBOOT.BIN", b"SCE program"),
        ]);
        let root = std::env::temp_dir().join(format!("omoio-image-copy-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        let image = root.join("Spyro.iso");
        std::fs::write(&image, &bytes).unwrap();
        let spyro = game("BLUS30779", "Skylanders Spyro's Adventure", &image);
        assert_eq!(size(&spyro), Some(3 + 13));
        assert_eq!(size(&game("BLES01860", "Skylanders SWAP Force", &image)), None, "none of SWAP Force's files");
        let folder = make(&spyro, &root.join("copy"), &|_| {}, &AtomicBool::new(false)).unwrap();
        assert_eq!(std::fs::read(folder.join("PS3_GAME/USRDIR/uigameimage.str")).unwrap(), b"strm pictures");
        assert_eq!(std::fs::read(folder.join("PS3_GAME/PARAM.SFO")).unwrap(), b"sfo");
        assert!(!folder.join("PS3_GAME/USRDIR/EBOOT.BIN").exists(), "only what the reader needs");
        let _ = std::fs::remove_dir_all(&root);
    }
}
