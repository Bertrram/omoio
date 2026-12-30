//! The hats the player has collected in each Skylanders game.
//!
//! The saves are found where each emulator says they are, as for the copies
//! Omoio keeps of them (`EmulatorBackend::save_folders`), and only ever read.
//! What is in them is core/hat_saves.rs's.

use crate::backends;
use crate::core::figures::{self, Game};
use crate::core::hat_saves::{self, Collected};
use crate::core::library::Library;
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};
use std::io::Read;
use std::path::{Path, PathBuf};
use tauri::AppHandle;

#[derive(Debug, PartialEq, Eq, Serialize)]
pub struct InGame {
    game: Game,
    /// `None` when the game hasn't been saved in, or its saves can't tell.
    collected: Option<Collected>,
    /// Every save of it was read. Else there may be more hats than these.
    whole: bool,
}

/// The slots read of one game, from every copy of it in the library.
#[derive(Default)]
struct Slots {
    read: Vec<BTreeSet<u16>>,
    /// One couldn't be read, so a hat may have been collected in it.
    unread: bool,
}

/// Each Skylanders game in the library, the newest first. A hat one of the
/// player's figures wears, `worn`, is never called missing: it may have come
/// from another game than the one whose save is read.
pub fn of_library(app: &AppHandle, library: &Library, worn: &BTreeSet<u16>) -> Vec<InGame> {
    let mut found: BTreeMap<Game, Slots> = BTreeMap::new();
    for game in library.games() {
        let Some(which) = figures::game_from_title(&game.title) else { continue };
        let slots = found.entry(which).or_default();
        // Cemu doesn't tell where a disc image saves until it has been played.
        let Some(backend) = backends::for_console(game.console).filter(|backend| backend.save_id(app, game).is_some()) else {
            slots.unread = true;
            continue;
        };
        let saves: Vec<PathBuf> = backend.save_folders(app, game).into_iter().flat_map(|folder| folder.saves).collect();
        slots.add(which, &saves);
    }
    found.into_iter().rev().map(|(game, slots)| InGame { game, collected: slots.told(game, worn), whole: !slots.unread }).collect()
}

impl Slots {
    /// The slots in one copy's saves, each a folder. A copy that has saved
    /// and has no slot Omoio knows saves in another way, as Spyro's Adventure
    /// does on the PS3.
    fn add(&mut self, game: Game, saves: &[PathBuf]) {
        let mut any = false;
        for folder in saves {
            let Ok(files) = std::fs::read_dir(folder) else { continue };
            for file in files.flatten() {
                let name = file.file_name();
                let Some(name) = name.to_str().filter(|name| hat_saves::is_slot(name)) else { continue };
                any = true;
                let bytes = bytes_of(&file.path()).unwrap_or_default();
                match hat_saves::read(game, &bytes) {
                    Some(hats) => self.read.push(hats),
                    None => self.unread |= !hat_saves::is_unused(name, &bytes),
                }
            }
        }
        self.unread |= !any && !saves.is_empty();
    }

    fn told(&self, game: Game, worn: &BTreeSet<u16>) -> Option<Collected> {
        let mut collected = hat_saves::together(game, &self.read, !self.unread)?;
        collected.lacks.retain(|hat| !worn.contains(hat));
        Some(collected)
    }
}

/// One byte past the largest save is enough to tell a file is too long.
fn bytes_of(file: &Path) -> std::io::Result<Vec<u8>> {
    let mut bytes = Vec::new();
    std::fs::File::open(file)?.take(hat_saves::MOST_BYTES + 1).read_to_end(&mut bytes)?;
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::hat_saves::tests::slot;

    struct Saves(PathBuf);

    impl Saves {
        fn new(name: &str) -> Self {
            let folder = std::env::temp_dir().join(format!("omoio-hat-saves-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&folder);
            std::fs::create_dir_all(&folder).unwrap();
            Self(folder)
        }

        fn write(&self, file: &str, bytes: &[u8]) {
            std::fs::write(self.0.join(file), bytes).unwrap();
        }

        fn told(&self, game: Game) -> Option<Collected> {
            let mut slots = Slots::default();
            slots.add(game, std::slice::from_ref(&self.0));
            slots.told(game, &BTreeSet::from([30]))
        }
    }

    impl Drop for Saves {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn every_slot_counts_and_an_unused_one_on_the_ps3_is_left_out() {
        let saves = Saves::new("slots");
        assert_eq!(saves.told(Game::TrapTeam), None, "nothing saved");
        saves.write("E_HEADER", &[1; 380]);
        saves.write("E_SLOT_1", &slot(Game::TrapTeam, &[11]));
        saves.write("E_SLOT_2", &slot(Game::TrapTeam, &[97]));
        saves.write("E_SLOT_3", &[0x3A; 1004]);
        let told = saves.told(Game::TrapTeam).unwrap();
        assert_eq!(told.has.into_iter().collect::<Vec<_>>(), [12, 97]);
        assert!(told.lacks.contains(&1));
        assert!(!told.lacks.contains(&30), "one a figure wears");
    }

    #[test]
    fn a_slot_that_cant_be_read_leaves_the_other_hats_unknown() {
        let saves = Saves::new("unread");
        saves.write("Save_Slot_1", &slot(Game::TrapTeam, &[11]));
        for bad in [vec![0xCD; 1004], vec![0; 5000], Vec::new()] {
            saves.write("Save_Slot_2", &bad);
            let told = saves.told(Game::TrapTeam).unwrap();
            assert!(told.has.contains(&12) && told.lacks.is_empty());
        }
        saves.write("Save_Slot_1", &[0; 1004]);
        assert_eq!(saves.told(Game::TrapTeam), None);
    }

    #[test]
    fn a_damaged_slot_on_the_ps3_is_not_taken_for_an_unused_one() {
        let saves = Saves::new("damaged");
        saves.write("E_SLOT_1", &slot(Game::TrapTeam, &[11]));
        let mut damaged = slot(Game::TrapTeam, &[97]);
        damaged[600] ^= 1;
        saves.write("E_SLOT_2", &damaged);
        let told = saves.told(Game::TrapTeam).unwrap();
        assert!(told.has.contains(&12) && told.lacks.is_empty());
    }

    #[test]
    fn another_copy_that_saves_otherwise_leaves_them_unknown_too() {
        let (wii, ps3) = (Saves::new("wii"), Saves::new("ps3"));
        wii.write("Save_Slot_1", &slot(Game::Spyro, &[11]));
        ps3.write("SAVEGAME.DAT", &[1; 100]);
        let mut slots = Slots::default();
        slots.add(Game::Spyro, std::slice::from_ref(&wii.0));
        slots.add(Game::Spyro, &[]);
        assert!(!slots.unread, "a copy never saved in changes nothing");
        slots.add(Game::Spyro, std::slice::from_ref(&ps3.0));
        let told = slots.told(Game::Spyro, &BTreeSet::new()).unwrap();
        assert!(told.has.contains(&12) && told.lacks.is_empty());
    }
}
