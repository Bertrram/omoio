//! The hats, trinkets and Legendary Treasures the player has in each
//! Skylanders game.
//!
//! The saves are found where each emulator says they are, as for the copies
//! Omoio keeps of them (`EmulatorBackend::save_folders`), and only ever read.
//! What is in them is core/hat_saves.rs's.

use crate::backends;
use crate::finds;
use crate::core::figure_data::Progress;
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
    /// Of its hats.
    #[serde(flatten)]
    hats: Told,
    /// `None` for a game that has none, and so for the treasures.
    trinkets: Option<Told>,
    treasures: Option<Told>,
}

/// What a game's saves say of one kind of thing in it.
#[derive(Debug, PartialEq, Eq, Serialize)]
struct Told {
    /// `None` when the game hasn't been saved in, or its saves can't tell.
    collected: Option<Collected>,
    /// Every save of it was read. Else there may be more than these.
    whole: bool,
}

/// What the player's figures wear. It is never called missing: a hat may have
/// come from another game than the one whose save is read, and a figure from
/// another player.
#[derive(Default)]
pub struct Worn {
    hats: BTreeSet<u16>,
    trinkets: BTreeSet<u16>,
}

impl Worn {
    pub fn by<'a>(figures: impl Iterator<Item = &'a Progress>) -> Self {
        let mut worn = Self::default();
        for figure in figures {
            worn.hats.extend(figure.hat_id);
            worn.trinkets.extend(figure.trinket_id.map(u16::from));
        }
        worn
    }
}

/// What was read of one kind of thing, a set for each slot.
#[derive(Default)]
struct Marks {
    read: Vec<BTreeSet<u16>>,
    /// One couldn't be read, so there may be more in it.
    unread: bool,
}

impl Marks {
    fn add(&mut self, slot: Option<BTreeSet<u16>>) {
        self.unread |= slot.is_none();
        self.read.extend(slot);
    }

    fn told(&self, together: impl Fn(&[BTreeSet<u16>], bool) -> Option<Collected>, worn: &BTreeSet<u16>) -> Told {
        let mut collected = together(&self.read, !self.unread);
        if let Some(collected) = &mut collected {
            collected.lacks.retain(|one| !worn.contains(one));
        }
        Told { collected, whole: !self.unread }
    }
}

/// The slots of one game, from every copy of it in the library.
#[derive(Default)]
struct Slots {
    hats: Marks,
    trinkets: Marks,
    treasures: Marks,
}

/// Each Skylanders game in the library, the newest first.
pub fn of_library(app: &AppHandle, library: &Library, worn: &Worn) -> Vec<InGame> {
    let mut found: BTreeMap<Game, Slots> = BTreeMap::new();
    for game in library.games() {
        let Some(which) = figures::game_from_title(&game.title) else { continue };
        let slots = found.entry(which).or_default();
        // Cemu doesn't tell where a disc image saves until it has been played.
        let Some(backend) = backends::for_console(game.console).filter(|backend| backend.save_id(app, game).is_some()) else {
            slots.miss();
            continue;
        };
        let saves: Vec<PathBuf> = backend.save_folders(app, game).into_iter().flat_map(|folder| folder.saves).collect();
        slots.add(which, &saves);
    }
    found.into_iter().rev().map(|(game, slots)| slots.told(game, worn)).collect()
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
                let hats = hat_saves::read(game, &bytes);
                // Only of one that can't be read: far into the game, a sound
                // save can begin like an unused one.
                if hats.is_none() && hat_saves::is_unused(name, &bytes) {
                    continue;
                }
                self.hats.add(hats);
                self.trinkets.add(hat_saves::trinkets(game, &bytes));
                self.treasures.add(hat_saves::treasures(game, &bytes));
            }
        }
        if !any && !saves.is_empty() {
            self.miss();
        }
    }

    /// Some save of the game couldn't be read.
    fn miss(&mut self) {
        for kind in [&mut self.hats, &mut self.trinkets, &mut self.treasures] {
            kind.unread = true;
        }
    }

    fn told(&self, game: Game, worn: &Worn) -> InGame {
        let finds = |all: fn(Game) -> BTreeSet<u16>| move |slots: &[BTreeSet<u16>], sure| hat_saves::finds_together(all(game), slots, sure);
        InGame {
            game,
            hats: self.hats.told(|slots, sure| hat_saves::together(game, slots, sure), &worn.hats),
            trinkets: finds::has_trinkets(game).then(|| self.trinkets.told(finds(hat_saves::all_trinkets), &worn.trinkets)),
            treasures: finds::has_treasures(game).then(|| self.treasures.told(finds(hat_saves::all_treasures), &BTreeSet::new())),
        }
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
    use crate::core::hat_saves::tests::{slot, with_bits};

    struct Saves(PathBuf);

    /// One figure with hat 30 and trinket 7.
    fn worn() -> Worn {
        Worn::by([Progress { hat_id: Some(30), trinket_id: Some(7), ..Progress::default() }, Progress::default()].iter())
    }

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
            slots.told(game, &worn()).hats.collected
        }

        fn all(&self, game: Game) -> InGame {
            let mut slots = Slots::default();
            slots.add(game, std::slice::from_ref(&self.0));
            slots.told(game, &worn())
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
        assert!(!slots.hats.unread, "a copy never saved in changes nothing");
        slots.add(Game::Spyro, std::slice::from_ref(&ps3.0));
        let told = slots.told(Game::Spyro, &Worn::default()).hats.collected.unwrap();
        assert!(told.has.contains(&12) && told.lacks.is_empty());
    }

    #[test]
    fn one_pass_tells_the_trinkets_and_treasures_too() {
        let saves = Saves::new("finds");
        saves.write("Save_Slot_1", &with_bits(Game::TrapTeam, &[204 + 11, 57, 58, 468 + 1]));
        saves.write("Save_Slot_2", &with_bits(Game::TrapTeam, &[59, 468 + 5]));
        let told = saves.all(Game::TrapTeam);
        let (trinkets, treasures) = (told.trinkets.unwrap(), told.treasures.unwrap());
        let of = |told: &Told| told.collected.clone().unwrap();
        assert_eq!(of(&trinkets).has, BTreeSet::from([1, 5]));
        assert_eq!(of(&trinkets).lacks.len(), 30, "33 but for those two and the one a figure wears");
        assert!(!of(&trinkets).lacks.contains(&7) && of(&trinkets).lacks.contains(&30), "a hat's number is no trinket's");
        assert_eq!((of(&treasures).has, of(&treasures).lacks.len()), (BTreeSet::from([300, 314, 316]), 18));
        assert!(told.hats.collected.unwrap().has.contains(&12) && trinkets.whole && treasures.whole);
    }

    #[test]
    fn a_sound_save_that_begins_like_an_unused_one_counts() {
        let saves = Saves::new("far");
        let far = with_bits(Game::TrapTeam, &[28, 56 + 4, 204 + 11]);
        assert!(hat_saves::is_unused("E_SLOT_1", &far), "by its first words alone");
        saves.write("E_SLOT_1", &far);
        saves.write("E_SLOT_2", &with_bits(Game::TrapTeam, &[]));
        let told = saves.all(Game::TrapTeam);
        assert!(told.hats.collected.unwrap().has.contains(&12));
        assert_eq!(told.treasures.unwrap().collected.unwrap().has, BTreeSet::from([306]));
    }

    #[test]
    fn finds_that_dont_fit_leave_the_hats_and_each_other_alone() {
        let saves = Saves::new("odd");
        saves.write("Save_Slot_1", &with_bits(Game::TrapTeam, &[204 + 11, 57, 468 + 1]));
        // A treasure in the level that has none.
        saves.write("Save_Slot_2", &with_bits(Game::TrapTeam, &[56, 468 + 5]));
        let told = saves.all(Game::TrapTeam);
        let (trinkets, treasures) = (told.trinkets.unwrap(), told.treasures.unwrap());
        assert!(told.hats.whole && trinkets.whole && !treasures.whole);
        let treasures = treasures.collected.unwrap();
        assert_eq!((treasures.has, treasures.lacks), (BTreeSet::from([314]), BTreeSet::new()));
        assert_eq!(trinkets.collected.unwrap().has, BTreeSet::from([1, 5]));

        saves.write("Save_Slot_1", &[0; 1004]);
        let told = saves.all(Game::TrapTeam);
        assert_eq!(told.treasures, Some(Told { collected: None, whole: false }));
        assert!(!told.hats.whole && !told.trinkets.unwrap().whole);
    }

    #[test]
    fn a_game_without_them_says_so_and_one_that_cant_tell_has_none_to_say() {
        let saves = Saves::new("others");
        saves.write("SWAPFORCE_1.sav", &[1; 100]);
        let none = || Some(Told { collected: None, whole: false });
        let of = |game| {
            let told = saves.all(game);
            (told.trinkets, told.treasures)
        };
        assert_eq!(of(Game::SwapForce), (None, none()));
        assert_eq!(of(Game::SuperChargers), (None, none()));
        assert_eq!((of(Game::Spyro), of(Game::Imaginators)), ((None, None), (None, None)));

        saves.write("E_SLOT_1", &with_bits(Game::Giants, &[56, 57, 58, 40 + 8]));
        saves.write("E_SLOT_2", &[0; 716]);
        let giants = of(Game::Giants).1.unwrap().collected.unwrap();
        assert_eq!((giants.has, giants.lacks), (BTreeSet::from([8]), BTreeSet::new()));
    }

    /// Prints what the saves and figures under a folder say, each in its own
    /// line. For copies of real ones, which stay on the PC they are on:
    /// OMOIO_SAVES=<folder> cargo test --lib prints_what_saves_say -- --ignored --nocapture
    #[test]
    #[ignore]
    fn prints_what_saves_say() {
        let mut left = vec![PathBuf::from(std::env::var_os("OMOIO_SAVES").expect("OMOIO_SAVES"))];
        while let Some(folder) = left.pop() {
            for file in std::fs::read_dir(&folder).into_iter().flatten().flatten() {
                let path = file.path();
                if file.file_type().is_ok_and(|kind| kind.is_dir()) {
                    left.push(path);
                    continue;
                }
                let name = file.file_name().to_string_lossy().into_owned();
                if hat_saves::is_slot(&name) {
                    let bytes = bytes_of(&path).unwrap_or_default();
                    for game in [Game::Giants, Game::TrapTeam] {
                        let hats = hat_saves::read(game, &bytes).map(|hats| hats.len());
                        if hats.is_some() {
                            println!("{game:?} | hats {hats:?} | trinkets {:?} | treasures {:?} | {}", hat_saves::trinkets(game, &bytes), hat_saves::treasures(game, &bytes), path.display());
                        }
                    }
                } else if let Some(Ok(figure)) = path.extension().filter(|kind| *kind == "sky").map(|_| std::fs::read(&path).unwrap_or_default().as_slice().try_into()) {
                    let trinket = crate::core::figure_data::progress(&figure).and_then(|progress| progress.trinket_id);
                    if let Some(trinket) = trinket {
                        println!("trinket {trinket} on {}", path.display());
                    }
                }
            }
        }
    }
}
