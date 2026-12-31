//! Figure files the player already has, brought in: dumps of figures they own
//! among them (Bertram, 31 December 2026). Each is read whole and looked at
//! before it is copied into the figures folder, so a damaged one is told of
//! here and not by a game. The file it came from is only ever read, and no
//! file in the figures folder is written over.

use crate::core::figure_data::{self, State, SIZE};
use crate::core::figures::{self, Half, Kind};
use crate::core::files::{change_list, replace};
use crate::core::roster;
use crate::core::toys::Toy;
use crate::portal_menu::{self, as_it_was, data_dir, figure_files, is_figure, is_whole_figure, made_in, Numbers};
use crate::{duel_loans, toy_menu};
use serde::Serialize;
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use tauri::AppHandle;

/// What came of one file.
#[derive(Debug, PartialEq, Serialize)]
pub struct Answer {
    /// The file's own name.
    file: String,
    #[serde(flatten)]
    is: Is,
}

#[derive(Debug, PartialEq, Serialize)]
#[serde(tag = "is", rename_all = "snake_case")]
enum Is {
    /// `name` is what it is called in Omoio, and `path` where a Skylanders
    /// figure is.
    Added { name: String, path: Option<PathBuf>, toy: Toy },
    /// The player has this figure. When the file holds another save of it,
    /// `other_save` is true, and it can be added beside the one there.
    There { name: String, path: Option<PathBuf>, other_save: bool, level: Option<u8>, level_in_file: Option<u8> },
    /// Not taken, and why.
    Left { said: String },
}

fn left(said: &str) -> Is {
    Is::Left { said: said.to_string() }
}

/// Copies figure files the player picked or dropped into the figures folder.
/// With `beside`, another save of a figure that is there goes in as a figure
/// of its own.
#[tauri::command]
pub async fn add_figures(app: AppHandle, paths: Vec<String>, beside: bool) -> Result<Vec<Answer>, String> {
    let data = data_dir(&app)?;
    Ok(paths.iter().map(|path| add_in(&data, Path::new(path), beside)).collect())
}

/// More than any figure file is, a tag app's text among them, and less than
/// any game.
const MOST_FOR_A_FIGURE: u64 = 64 * 1024;

/// Which of the files dropped on the window are figures, by name and size.
/// With `meant`, they were dropped where the figures are: any small file is
/// one of them, so what is wrong with it can be said, and a folder is looked
/// through for figures, and the folders in it. Elsewhere a folder is a game.
#[tauri::command]
pub async fn dropped_figures(paths: Vec<String>, meant: bool) -> Vec<PathBuf> {
    let small = |path: &Path| path.metadata().is_ok_and(|file| file.is_file() && file.len() <= MOST_FOR_A_FIGURE);
    let of = |path: PathBuf| {
        if meant && path.is_dir() {
            figure_files(&path, true)
        } else {
            Some(path).filter(|path| is_whole_figure(path) || meant && small(path)).into_iter().collect()
        }
    };
    paths.into_iter().map(PathBuf::from).flat_map(of).collect()
}

fn add_in(data: &Path, file: &Path, beside: bool) -> Answer {
    let name = file.file_name().unwrap_or_default().to_string_lossy().into_owned();
    Answer { file: name, is: add(data, file, beside).unwrap_or_else(|said| Is::Left { said }) }
}

fn add(data: &Path, file: &Path, beside: bool) -> Result<Is, String> {
    duel_loans::turn_away(file)?;
    if !is_figure(file) {
        return Ok(left("Omoio can't read this kind of file. It takes .sky, .bin, .dump and .dmp."));
    }
    let stem = file.file_stem().unwrap_or_default().to_string_lossy().into_owned();
    if let Some(toy) = toy_menu::toy_of_file(file) {
        return Ok(match portal_menu::add_one(data, file, false)? {
            true => Is::Added { name: stem, path: None, toy },
            false => Is::There { name: stem, path: None, other_save: false, level: None, level_in_file: None },
        });
    }
    let Some(held) = read(file).map_err(|_| "Couldn't read this file. Close any program that has it open, then try again.")? else {
        return Ok(left("This isn't a whole figure. A Skylander's file is 1,024 bytes."));
    };
    Ok(match figure_data::state(&held) {
        State::Foreign => left("This file is damaged, or it isn't a Skylander. Make the copy of your figure again."),
        State::Damaged => left("What a game saved in this file is damaged. Make the copy of your figure again."),
        State::Decrypted => left("This copy is decrypted, and no game can read it. Make the copy of your figure again without that."),
        // Told above, by the file.
        State::Loan => left("That Skylander was lent for a duel, so it can't be kept."),
        State::New | State::Good if !is_known(figure_data::id(&held)) => left("Omoio doesn't know this figure, so it was left out."),
        State::New | State::Good => {
            let ending = file.extension().unwrap_or_default().to_string_lossy();
            keep(data, &held, &stem, &ending, beside).map_err(|_| "Couldn't copy it. Check that the drive has room.")?
        }
    })
}

/// A file's bytes when it is a Skylander's size. Not read further than that:
/// a .bin can be a disc image.
fn read(file: &Path) -> io::Result<Option<[u8; SIZE]>> {
    let mut held = Vec::new();
    std::fs::File::open(file)?.take(SIZE as u64 + 1).read_to_end(&mut held)?;
    Ok(held.try_into().ok())
}

fn is_known(id: u16) -> bool {
    figures::kind(id) != Kind::Character || figures::element(id).is_some()
}

/// The saved figure that is the same toy: the first two blocks alike, which
/// hold the serial number, what it is and the maker's own, and no game
/// writes. Not the tag's keys, which one program fills in and another leaves
/// out. One that holds the same save comes before another.
fn same_toy(folder: &Path, held: &[u8; SIZE]) -> Option<(PathBuf, [u8; SIZE])> {
    let there = figure_files(folder, false).into_iter().filter_map(|path| as_it_was(&path).map(|bytes| (path, bytes)));
    let mut same: Vec<_> = there.filter(|(_, bytes)| bytes[..0x20] == held[..0x20]).collect();
    let at = same.iter().position(|(_, bytes)| bytes == held).unwrap_or(0);
    (!same.is_empty()).then(|| same.swap_remove(at))
}

/// A file being written beside the figure, and its copies, are called after
/// it with more added, and Windows takes 255 characters at most.
const MOST_IN_A_NAME: usize = 100;

fn keep(data: &Path, held: &[u8; SIZE], stem: &str, ending: &str, beside: bool) -> io::Result<Is> {
    let _turn = portal_menu::one_at_a_time();
    let folder = data.join("figures");
    std::fs::create_dir_all(&folder)?;
    if let Some((path, there)) = same_toy(&folder, held) {
        let other_save = there != *held;
        if !other_save || !beside {
            let level = |figure| figure_data::progress(figure).and_then(|progress| progress.level);
            let name = path.file_stem().unwrap_or_default().to_string_lossy().into_owned();
            return Ok(Is::There { name, path: Some(path), other_save, level: level(&there), level_in_file: level(held) });
        }
    }
    let name: String = called(stem, figure_data::id(held), figure_data::variant(held)).chars().take(MOST_IN_A_NAME).collect();
    // One name to a figure whatever the file ends in: the pages know a figure
    // by its name without that.
    let taken = |sky: &str| portal_menu::EXTENSIONS.iter().any(|ending| folder.join(sky).with_extension(ending).exists());
    let name = figures::free_name(&name, taken);
    let name = name.strip_suffix(".sky").unwrap_or(&name).to_string();
    let file = format!("{name}.{}", ending.to_lowercase());
    let path = folder.join(&file);
    replace(&path, held)?;
    // What was noted of a file of this name that is gone isn't this one's.
    let _ = change_list(&made_in(data), |made: &mut Numbers| made.remove(&file).is_some());
    Ok(Is::Added { name, path: Some(path), toy: Toy::Skylanders })
}

/// What a figure brought in is called: as its file, when that says who it is,
/// and else after its character. A dump is often called by a number.
fn called(stem: &str, id: u16, variant: u16) -> String {
    let character = Some(roster::name(id)).filter(|&name| name != roster::NOBODY);
    let half = match figures::half(id) {
        Some(Half::Top) => " (Top)",
        Some(Half::Bottom) => " (Bottom)",
        None => "",
    };
    let own = figures::unlisted_name(id, variant).or_else(|| character.map(|name| format!("{name}{half}")));
    let letters = |name: &str| name.chars().filter(|c| c.is_alphanumeric()).collect::<String>().to_lowercase();
    let says = |name: &str| letters(stem).contains(&letters(name));
    match own {
        Some(own) if !says(&own) && !character.is_some_and(says) => own,
        _ => stem.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::figure_data::tests::{made, one_played};
    use crate::core::figure_edit::{changed, Wanted};

    /// The player's own folder and Omoio's, for one test.
    struct Folders(PathBuf);

    impl Folders {
        fn new(test: &str) -> Self {
            let root = std::env::temp_dir().join(format!("omoio-figure-add-{}-{test}", std::process::id()));
            let _ = std::fs::remove_dir_all(&root);
            std::fs::create_dir_all(root.join("mine")).unwrap();
            Self(root)
        }

        fn mine(&self, name: &str, bytes: &[u8]) -> PathBuf {
            let file = self.0.join("mine").join(name);
            std::fs::write(&file, bytes).unwrap();
            file
        }

        fn data(&self) -> PathBuf {
            self.0.join("omoio")
        }

        fn add(&self, file: &Path, beside: bool) -> Is {
            let (before, written) = (std::fs::read(file).unwrap(), file.metadata().unwrap().modified().unwrap());
            let answer = add_in(&self.data(), file, beside);
            assert_eq!(answer.file, file.file_name().unwrap().to_string_lossy());
            assert_eq!(std::fs::read(file).unwrap(), before, "the player's own file is as it was");
            assert_eq!(file.metadata().unwrap().modified().unwrap(), written);
            answer.is
        }

        /// The names in the figures folder.
        fn saved(&self) -> Vec<String> {
            let files = std::fs::read_dir(self.data().join("figures")).into_iter().flatten().flatten();
            let mut names: Vec<_> = files.filter(|entry| entry.path().is_file()).map(|entry| entry.file_name().to_string_lossy().into_owned()).collect();
            names.sort();
            names
        }
    }

    impl Drop for Folders {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    /// `figure` with a serial number of its own, no game's data in it.
    fn another(id: u16, serial: u8) -> [u8; SIZE] {
        let mut figure = made(id, 0);
        figure[0] = serial;
        let sum = figure_data::crc16(&figure[..0x1E]);
        figure[0x1E..0x20].copy_from_slice(&sum.to_le_bytes());
        figure
    }

    fn said(is: Is) -> String {
        match is {
            Is::Left { said } => said,
            taken => panic!("{taken:?}"),
        }
    }

    #[test]
    fn a_dump_is_copied_whole_and_called_after_its_character() {
        let at = Folders::new("copied");
        let Is::Added { name, path: Some(path), toy: Toy::Skylanders } = at.add(&at.mine("dump_0423.BIN", &one_played(16)), false) else {
            panic!("it is a good one");
        };
        assert_eq!(name, "Spyro");
        assert_eq!(path, at.data().join("figures").join("Spyro.bin"));
        assert_eq!(std::fs::read(path).unwrap(), one_played(16));
        // Another toy of the same character, whatever its file ends in.
        for (serial, file) in [(1, "dump_1.sky"), (2, "Tobias' spyro.dmp"), (3, "Spyro.bin")] {
            assert!(matches!(at.add(&at.mine(file, &another(16, serial)), false), Is::Added { .. }), "{file}");
        }
        assert_eq!(at.saved(), ["Spyro 2.sky", "Spyro 3.bin", "Spyro.bin", "Tobias' spyro.dmp"]);
    }

    #[test]
    fn a_figure_that_is_there_is_told_by_its_first_blocks_whatever_its_name() {
        let at = Folders::new("there");
        let own = at.mine("Spyro.sky", &one_played(16));
        at.add(&own, false);
        // Another program's copy of the toy, with the tag's keys filled in.
        let mut keys = one_played(16);
        keys[3 * 16..4 * 16].fill(0xA5);
        let is = at.add(&at.mine("scan 7.bin", &keys), false);
        let there = |other_save, level_in_file| Is::There {
            name: "Spyro".to_string(),
            path: Some(at.data().join("figures").join("Spyro.sky")),
            other_save,
            level: Some(11),
            level_in_file,
        };
        assert_eq!(is, there(true, Some(11)));
        assert_eq!(at.add(&own, true), there(false, Some(11)), "the very same is never added twice");
        let further = changed(&one_played(16), &Wanted { level: Some(14), ..Wanted::default() }).unwrap();
        let further = at.mine("later.sky", &further);
        assert_eq!(at.add(&further, false), there(true, Some(14)));
        assert_eq!(at.saved(), ["Spyro.sky"]);
        assert_eq!(std::fs::read(at.data().join("figures").join("Spyro.sky")).unwrap(), one_played(16), "what is there stays");
        assert!(matches!(at.add(&further, true), Is::Added { name, .. } if name == "Spyro 2"));
        assert_eq!(at.saved(), ["Spyro 2.sky", "Spyro.sky"]);
        // One already in the figures folder, picked there.
        assert!(matches!(add_in(&at.data(), &at.data().join("figures").join("Spyro.sky"), false).is, Is::There { other_save: false, .. }));
    }

    #[test]
    fn what_isnt_a_whole_good_figure_is_left_out_and_said_so() {
        let at = Folders::new("left");
        let good = one_played(16);
        let is = |name: &str, bytes: &[u8]| said(at.add(&at.mine(name, bytes), false));
        for size in [0, 16, 1008, 1025, 4096] {
            assert!(is("a.bin", &vec![0; size]).starts_with("This isn't a whole figure."), "{size}");
        }
        assert!(is("a.nfc", &good).starts_with("Omoio can't read this kind of file."));
        assert!(is("a.bin", &[0; SIZE]).starts_with("This file is damaged, or it isn't a Skylander."));
        let mut off = good;
        off[5] ^= 1;
        assert!(is("a.bin", &off).starts_with("This file is damaged, or it isn't a Skylander."));
        let mut off = good;
        off[8 * 16] ^= 1;
        assert!(is("a.bin", &off).starts_with("What a game saved in this file is damaged."));
        assert!(is("a.bin", &figure_data::decrypted(&good)).starts_with("This copy is decrypted"));
        assert!(is("a.bin", &made(599, 0)).starts_with("Omoio doesn't know this figure"));
        let mut loan = good;
        loan[8..16].copy_from_slice(b"OmoioLn1");
        assert!(is("a.bin", &loan).starts_with("That Skylander was lent for a duel"));
        assert!(said(add_in(&at.data(), &at.0.join("gone.sky"), false).is).starts_with("Couldn't read this file."));
        assert_eq!(at.saved().len(), 0);
    }

    #[test]
    fn traps_and_new_figures_are_taken_and_toys_go_to_their_own_folder() {
        let at = Folders::new("others");
        for (name, bytes) in [("My trap.sky", made(211, 0x3000)), ("New.sky", made(17, 0)), ("Car.sky", made(3224, 0x4000))] {
            assert!(matches!(at.add(&at.mine(name, &bytes), false), Is::Added { toy: Toy::Skylanders, .. }), "{name}");
        }
        assert!(at.saved().contains(&"Voodood.sky".to_string()));
        let tag = at.mine("Batman.bin", &[1; 180]);
        assert_eq!(at.add(&tag, false), Is::Added { name: "Batman".to_string(), path: None, toy: Toy::ToyPad });
        assert!(matches!(at.add(&tag, false), Is::There { other_save: false, .. }));
        assert_eq!(at.saved().len(), 3);
    }

    #[test]
    fn a_file_that_says_who_it_is_keeps_its_name() {
        assert_eq!(called("Legendary Spyro", 16, 0x0805), "Legendary Spyro");
        assert_eq!(called("wreckingball_backup", 23, 0), "wreckingball_backup");
        assert_eq!(called("0423", 2000, 0x2000), "Boom Jet (Top)");
        assert_eq!(called("0423", 1000, 0), "Boom Jet (Bottom)");
        assert_eq!(called("0423", 201, 0), "0423", "one Omoio has no name for");
    }

    #[test]
    fn what_was_noted_of_a_figure_that_is_gone_isnt_this_ones() {
        let at = Folders::new("noted");
        change_list(&made_in(&at.data()), |made: &mut Numbers| made.insert("Spyro.sky".into(), [17, 0]).is_none()).unwrap();
        at.add(&at.mine("Spyro.sky", &one_played(16)), false);
        assert!(crate::core::files::read_list::<Numbers>(&made_in(&at.data())).unwrap().is_empty());
    }

    #[test]
    fn a_dropped_folder_is_looked_through_and_other_files_are_not_figures() {
        let at = Folders::new("dropped");
        let spyro = at.mine("Spyro.sky", &one_played(16));
        at.mine("game.bin", &[0; 5000]);
        let tag = at.mine("Batman.bin", &[1; 180]);
        let paths = |all: &[&Path]| all.iter().map(|path| path.to_string_lossy().into_owned()).collect::<Vec<_>>();
        let found = |all: &[&Path], meant| tauri::async_runtime::block_on(dropped_figures(paths(all), meant));
        let folder = at.0.join("mine");
        assert_eq!(found(&[&folder], true), [tag, spyro.clone()]);
        assert!(found(&[&folder], false).is_empty(), "a folder is a game elsewhere");
        let wrong = folder.join("game.bin");
        assert_eq!(found(&[&spyro, &wrong], false), [spyro.clone()]);
        assert_eq!(found(&[&spyro, &wrong], true), [spyro.clone(), wrong], "a small file is answered where the figures are");
        let game = at.mine("disc.bin", &[0; 70_000]);
        assert_eq!(found(&[&spyro, &game], true), [spyro]);
    }

    #[test]
    fn two_toys_added_at_once_never_take_one_name() {
        let at = Folders::new("at-once");
        for round in 0..20u8 {
            let files = [1, 2].map(|n| at.mine(&format!("dump_{n}.bin"), &another(16, round * 2 + n)));
            let start = std::sync::Barrier::new(2);
            std::thread::scope(|both| {
                for file in &files {
                    both.spawn(|| {
                        start.wait();
                        assert!(matches!(at.add(file, false), Is::Added { .. }));
                    });
                }
            });
            assert_eq!(at.saved().len(), usize::from(round + 1) * 2, "one was written over the other");
        }
    }

    #[test]
    fn a_file_with_a_very_long_name_is_taken() {
        let at = Folders::new("long");
        let long = format!("Spyro {}", "x".repeat(240));
        assert!(matches!(at.add(&at.mine(&format!("{long}.bin"), &one_played(16)), false), Is::Added { .. }));
        assert_eq!(at.saved().len(), 1);
    }
}
