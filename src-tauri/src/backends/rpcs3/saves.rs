//! Where RPCS3 keeps a game's saved games, for Omoio's backups of them
//! (crate::saves).
//!
//! RPCS3 keeps saves under `dev_hdd0/home/<user>/savedata/`, one folder per
//! game plus whatever variants a game makes of its own. That was read off a
//! real install rather than assumed. A backup keeps each user's part under
//! the user's folder name.
//!
//! Only saves. Trophies are kept apart, in `trophy/`, and are read in
//! trophies.rs.

use crate::backends::SaveFolder;
use std::path::{Path, PathBuf};
use std::time::SystemTime;
use tauri::AppHandle;

fn home(app: &AppHandle) -> Result<PathBuf, String> {
    Ok(super::install_dir(app)?.join("dev_hdd0").join("home"))
}

pub fn folders(app: &AppHandle, title_id: &str) -> Vec<SaveFolder> {
    home(app).map(|home| folders_in(&home, title_id)).unwrap_or_default()
}

/// The folder a backup's part for the user `kept_as` goes back into.
pub fn folder(app: &AppHandle, kept_as: &str) -> Option<PathBuf> {
    Some(folder_in(&home(app).ok()?, kept_as))
}

pub(super) fn folder_in(home: &Path, kept_as: &str) -> PathBuf {
    home.join(kept_as).join("savedata")
}

/// A game's own folders all begin with its title id, which is how RPCS3
/// groups saves and their variants.
pub fn is_save_of(title_id: &str, save: &Path) -> bool {
    save.is_dir() && save.file_name().is_some_and(|name| name.to_string_lossy().starts_with(title_id))
}

/// Every user's save folder that holds some of this game's saves.
///
/// A game makes more than one: LittleBigPlanet keeps `BCES00141` beside
/// whatever else it decides to write, and RPCS3 supports several users, so
/// this looks through all of them rather than assuming the first.
pub(super) fn folders_in(home: &Path, title_id: &str) -> Vec<SaveFolder> {
    let Ok(users) = std::fs::read_dir(home) else {
        return Vec::new();
    };

    let mut found = Vec::new();
    for user in users.flatten() {
        let savedata = user.path().join("savedata");
        let Ok(saves) = std::fs::read_dir(&savedata) else {
            continue;
        };
        let mut mine: Vec<PathBuf> = saves
            .flatten()
            .map(|save| save.path())
            .filter(|save| is_save_of(title_id, save))
            .collect();
        if mine.is_empty() {
            continue;
        }
        mine.sort();
        found.push(SaveFolder {
            kept_as: user.file_name().to_string_lossy().into_owned(),
            path: savedata,
            saves: mine,
        });
    }
    found.sort_by(|a, b| a.kept_as.cmp(&b.kept_as));
    found
}

/// A game may name its save folder anything (`cellSaveData.cpp`), so one that
/// has none of its own is asked after in Omoio's log: whatever was saved
/// while it ran may be its, under another release's id.
pub fn note_others(app: &AppHandle, title_id: &str, since: SystemTime) {
    let Ok(home) = home(app) else { return };
    if folders_in(&home, title_id).is_empty() {
        for name in written_since(&home, since) {
            crate::omoio_log::line(&format!("{title_id} has no saves of its own, and {name} was saved while it ran"));
        }
    }
}

fn written_since(home: &Path, since: SystemTime) -> Vec<String> {
    let inside = |dir: PathBuf| std::fs::read_dir(dir).into_iter().flatten().flatten();
    inside(home.to_path_buf())
        .flat_map(|user| inside(user.path().join("savedata")))
        .filter(|save| save.metadata().and_then(|held| held.modified()).is_ok_and(|written| written >= since))
        .map(|save| save.file_name().to_string_lossy().into_owned())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_save_under_another_id_is_noted_only_when_it_was_just_written() {
        let home = std::env::temp_dir().join(format!("omoio-rpcs3-other-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&home);
        std::fs::create_dir_all(home.join("00000001/savedata/BLES00001-GAME")).unwrap();
        let minute = std::time::Duration::from_secs(60);
        assert_eq!(written_since(&home, SystemTime::now() - minute), ["BLES00001-GAME"]);
        assert!(written_since(&home, SystemTime::now() + minute).is_empty());
        let _ = std::fs::remove_dir_all(&home);
    }

    #[test]
    fn a_games_saves_are_found_under_every_user_with_their_variants() {
        let home = std::env::temp_dir().join(format!("omoio-rpcs3-saves-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&home);
        for folder in [
            "00000002/savedata/BCES00141",
            "00000001/savedata/BCES00141",
            "00000001/savedata/BCES00141-AUTO",
            "00000001/savedata/BLUS30001",
            "00000003/savedata/BLUS30001",
        ] {
            std::fs::create_dir_all(home.join(folder)).unwrap();
        }
        std::fs::write(home.join("00000001/savedata/BCES00141.txt"), b"not a save").unwrap();

        let found = folders_in(&home, "BCES00141");

        let user = |name: &str| home.join(name).join("savedata");
        assert_eq!(
            found,
            [
                SaveFolder {
                    kept_as: "00000001".to_string(),
                    path: user("00000001"),
                    saves: vec![user("00000001").join("BCES00141"), user("00000001").join("BCES00141-AUTO")],
                },
                SaveFolder {
                    kept_as: "00000002".to_string(),
                    path: user("00000002"),
                    saves: vec![user("00000002").join("BCES00141")],
                },
            ]
        );
        assert!(folders_in(&home, "BLES99999").is_empty());
        assert!(folders_in(&home.join("missing"), "BCES00141").is_empty());
        let _ = std::fs::remove_dir_all(&home);
    }
}
