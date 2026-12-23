//! The files of the Skylanders Omoio lends for a duel (core/loan.rs). They
//! have a folder of their own, never the player's figures folder, and are
//! deleted once they are off the portal, as a game ends and as Omoio starts,
//! whichever comes first.

use crate::core::figure_data::SIZE;
use crate::core::loan;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use tauri::AppHandle;

/// What a loan's file name starts with. The uninstaller goes by it too
/// (installer-hooks.nsh).
const NAME: &str = "omoio-loan-";

fn folder(app: &AppHandle) -> Result<PathBuf, String> {
    Ok(crate::portal_menu::data_dir(app)?.join("duel-loans"))
}

/// Whether a file is a figure Omoio lent, told by its first block.
pub fn is_loan(file: &Path) -> bool {
    let mut start = [0u8; 16];
    std::fs::File::open(file).and_then(|mut file| file.read_exact(&mut start)).is_ok() && loan::is_loan(&start)
}

/// Turns a loan away where the player's own figures go.
pub fn turn_away(file: &Path) -> Result<(), String> {
    match is_loan(file) {
        true => Err("That Skylander was lent for a duel, so it can't be kept.".to_string()),
        false => Ok(()),
    }
}

/// Deletes every loan figure left. One an emulator still holds stays until
/// the next time.
pub fn tidy(app: &AppHandle) {
    if let Ok(folder) = folder(app) {
        empty(&folder);
    }
}

/// `tidy` as Omoio starts. Not beside another Omoio, whose duel may be on.
pub fn tidy_left(app: &AppHandle) {
    if folder(app).is_ok_and(|folder| folder.exists()) && crate::backends::processes::only_omoio() {
        tidy(app);
    }
}

fn empty(folder: &Path) {
    let Ok(files) = std::fs::read_dir(folder) else {
        return;
    };
    for file in files.flatten().map(|entry| entry.path()) {
        // What has no mark isn't Omoio's to delete, however it got here, but
        // for a loan only half written, told by its name.
        let named = file.file_name().is_some_and(|name| name.to_string_lossy().starts_with(NAME));
        let half = named && std::fs::metadata(&file).is_ok_and(|file| file.is_file() && file.len() < SIZE as u64);
        if !half && !is_loan(&file) {
            crate::omoio_log::line("duel: left a file in the loan folder that isn't a loan");
            continue;
        }
        if let Err(why) = std::fs::remove_file(&file) {
            crate::omoio_log::line(&format!("duel: couldn't delete a loan figure yet: {why}"));
        }
    }
    // Only goes when it is empty.
    let _ = std::fs::remove_dir(folder);
}

/// Writes the figures for one fight, each side's in the order they go on the
/// portal, and gives their files. The last fight's go first, so they must be
/// off the portal. Never writes over a file: one still held, by an emulator
/// or a virus scanner, keeps its name, and the new one gets another.
///
/// Called by the duel page's "put them on", which comes with src/duel.rs.
#[expect(dead_code, reason = "src/duel.rs, which puts them on the portal, comes next")]
pub fn write(app: &AppHandle, loans: &[Vec<[u8; SIZE]>; 2]) -> Result<[Vec<PathBuf>; 2], String> {
    write_in(&folder(app)?, loans)
}

fn write_in(folder: &Path, loans: &[Vec<[u8; SIZE]>; 2]) -> Result<[Vec<PathBuf>; 2], String> {
    empty(folder);
    let written = std::fs::create_dir_all(folder).and_then(|()| {
        let mut files = [Vec::new(), Vec::new()];
        let mut names = (1..).map(|n| folder.join(format!("{NAME}{n}.sky")));
        for (side, figures) in loans.iter().enumerate() {
            for figure in figures {
                let file = names.find(|file| !file.exists()).expect("the numbers don't run out");
                std::fs::File::create_new(&file)?.write_all(figure)?;
                files[side].push(file);
            }
        }
        Ok(files)
    });
    written.map_err(|why| {
        crate::omoio_log::line(&format!("duel: couldn't write the loan figures: {why}"));
        empty(folder);
        "Couldn't make the Skylanders for the duel. Try again, and restart the game if it keeps happening.".to_string()
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::duel::{Duel, Move};
    use crate::core::duel_draw::{Format, Secret, Side, Terms};
    use crate::core::figure_data::{progress, Path as Upgrade};
    use crate::core::figures::Game;

    /// A folder of its own for each test, gone after it.
    struct Temp(PathBuf);

    impl Temp {
        fn new(name: &str) -> Self {
            let root = std::env::temp_dir().join(format!("omoio-duel-loans-{}-{name}", std::process::id()));
            let _ = std::fs::remove_dir_all(&root);
            std::fs::create_dir_all(&root).unwrap();
            Self(root)
        }
    }

    impl Drop for Temp {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    /// A duel in SWAP Force up to its first fight, with a swapper in it.
    fn loans() -> [Vec<[u8; SIZE]>; 2] {
        (0..=255)
            .find_map(|n| {
                let mut duel = Duel::new([n; 16], Terms::new(Game::SwapForce, Format::TwoRandom)?);
                let secret = Secret { ban: 0, number: [n; 32] };
                for side in [Side::Host, Side::Guest, Side::Host, Side::Guest] {
                    duel.act(side, duel.due(side, &secret)?).ok()?;
                }
                for side in Side::BOTH {
                    duel.act(side, Move::Pick { round: 1, card: 0, path: Upgrade::Left }).ok()?;
                }
                let (_, loans) = duel.loans()?;
                (loans[0].len() == 2).then_some(loans)
            })
            .expect("a swapper is drawn some time")
    }

    #[test]
    fn the_files_read_back_as_they_were_made_and_all_go() {
        let temp = Temp::new("life");
        let folder = temp.0.join("duel-loans");
        let loans = loans();
        for _ in 0..2 {
            // The second time over the first fight's, left behind.
            let files = write_in(&folder, &loans).unwrap();
            for (file, figure) in files.iter().flatten().zip(loans.iter().flatten()) {
                assert!(is_loan(file));
                let read: [u8; SIZE] = std::fs::read(file).unwrap().try_into().unwrap();
                assert_eq!(&read, figure);
                assert!(progress(&read).is_some_and(|read| read.upgrades.is_some_and(|bought| bought.soul_gem)));
            }
            assert_eq!(std::fs::read_dir(&folder).unwrap().count(), loans.iter().flatten().count());
        }
        empty(&folder);
        assert!(!folder.exists());
        // Nothing to tidy is no trouble.
        empty(&folder);
    }

    #[test]
    fn nothing_of_the_players_is_touched() {
        let temp = Temp::new("theirs");
        let (folder, figures) = (temp.0.join("duel-loans"), temp.0.join("figures"));
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::create_dir_all(&figures).unwrap();
        // One with a loan's name, and an Infinity figure and a LEGO tag, which
        // are smaller than a Skylander.
        let theirs = [
            (figures.join("omoio-loan-1.sky"), SIZE),
            (folder.join("omoio-loan-1.sky"), SIZE),
            (folder.join("Spyro.sky"), SIZE),
            (folder.join("Elsa.bin"), 320),
            (folder.join("Gandalf.bin"), 180),
        ];
        for (file, size) in &theirs {
            std::fs::write(file, vec![7u8; *size]).unwrap();
            assert!(turn_away(file).is_ok());
        }
        // None is in the way of a fight, and none goes with it.
        let lent = write_in(&folder, &loans()).unwrap();
        assert!(lent.iter().flatten().all(|file| turn_away(file).is_err()));
        empty(&folder);
        for (file, size) in &theirs {
            assert_eq!(std::fs::read(file).unwrap(), vec![7u8; *size]);
        }
        assert_eq!(std::fs::read_dir(&folder).unwrap().count(), 4);
    }

    #[test]
    fn a_half_written_loan_goes_and_one_held_open_waits_for_the_next_time() {
        use std::os::windows::fs::OpenOptionsExt;
        let temp = Temp::new("held");
        let files = write_in(&temp.0, &loans()).unwrap();
        std::fs::write(temp.0.join("omoio-loan-9.sky"), [0u8; 9]).unwrap();
        // Read and written by others, as an emulator shares it, but not deleted.
        let held = std::fs::OpenOptions::new().read(true).write(true).share_mode(3).open(&files[0][0]).unwrap();
        empty(&temp.0);
        let left: Vec<PathBuf> = std::fs::read_dir(&temp.0).unwrap().flatten().map(|entry| entry.path()).collect();
        assert_eq!(left, [files[0][0].clone()]);
        // The next fight doesn't wait for it.
        let next = write_in(&temp.0, &loans()).unwrap();
        assert!(!next.iter().flatten().any(|file| *file == files[0][0]));
        drop(held);
        empty(&temp.0);
        assert!(!temp.0.exists());
    }
}
