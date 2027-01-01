//! Looking through a whole folder for games.

use crate::import;
use crate::core::import_warning::Warning;
use crate::core::library::{Game, Library};
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use super::{InstallState, library_path};
use super::importing::drop_notes;
use super::library::{compat_lists, warning_for};
use tauri::{AppHandle, Emitter, State};

#[derive(serde::Serialize, Clone)]
pub struct ScanProgress {
    pub stage: String,
    pub done: usize,
    pub total: usize,
    pub title: String,
}

#[derive(serde::Serialize, Default)]
pub struct ScanResult {
    pub added: usize,
    /// Games the library had with their files gone, or only noted from the
    /// catalogue, which play from where the scan found them now.
    pub found_again: usize,
    pub already_there: usize,
    /// What was left out for a reason not counted below, which importing it
    /// by itself says. Not a game's update or add-on, which a drive of games
    /// is full of.
    pub not_games: usize,
    /// PS3 disc images left out because they are encrypted and their key
    /// file isn't beside them, which the player can put right.
    pub encrypted: usize,
    /// Wii U disc images left out for want of the user's keys.
    pub without_keys: usize,
    /// Wii U disc images left out because their file is named as another
    /// game's is, which renaming them puts right.
    pub same_name: usize,
    /// 3DS games left out because they are encrypted, which Omoio doesn't
    /// take, 3DS packages (.cia), each of which has to be unpacked, and 3DS
    /// games in Azahar's compressed form.
    pub encrypted_3ds: usize,
    pub packages: usize,
    pub compressed_3ds: usize,
    /// .zip, .7z and .rar files met on the way, which a scan doesn't open.
    pub archives: usize,
    pub cancelled: bool,
    /// The games added that may not run well, said once at the end rather
    /// than asked about one at a time across a whole drive.
    pub warnings: Vec<Warning>,
}

/// What the library has of a game a scan found.
#[derive(Debug, PartialEq)]
pub(crate) enum Known {
    New,
    /// Its files are gone from where they were or in the Recycle Bin, or it
    /// was only noted from the catalogue and never had any.
    Lost,
    Here,
    /// Another game goes by the same id, as Wii U disc images in files of
    /// the same name do.
    Another,
}

pub(crate) fn known<'a>(mut library: impl Iterator<Item = &'a Game>, found: &Game) -> Known {
    match library.find(|had| had.title_id == found.title_id) {
        None => Known::New,
        Some(had) if !crate::backends::for_console(had.console).is_some_and(|backend| backend.is_same_game(had, found)) => {
            Known::Another
        }
        Some(had) if had.is_set_up() && had.path.exists() && !crate::import::in_recycle_bin(&had.path) => Known::Here,
        Some(_) => Known::Lost,
    }
}

/// Puts games found where they lie in the library, each that is new or whose
/// files were gone, and says how many that were. `tidy` is `drop_notes`.
pub(crate) fn add_found(library_file: &Path, found: Vec<Game>, tidy: impl FnOnce(&mut Library, &[Game])) -> Result<usize, String> {
    Library::edit(library_file, |library| {
        tidy(library, &found);
        let mut added = 0;
        for mut game in found {
            if matches!(known(library.games().iter(), &game), Known::New | Known::Lost) {
                // Omoio's own note, which the game's files don't hold.
                game.update_version = library.get_mut(&game.title_id).and_then(|had| had.update_version.clone());
                library.upsert(game);
                added += 1;
            }
        }
        Ok(added)
    })
}

/// How many of the files a scan left out are written to Omoio's log, so a
/// drive full of another console's games doesn't push out the rest of it.
const LEFT_OUT_LOGGED: usize = 20;

/// Whether `why` says that what couldn't be taken is an update or add-ons,
/// which a folder of games is full of, rather than a game.
pub(crate) fn is_an_extra(why: &str) -> bool {
    // As the emulators word them (import.rs, cemu/mod.rs, core/ctr.rs).
    let not_the_game = ["This is a game update,", "This is add-on content,", " holds a game update,", " holds add-on content,", " for a 3DS game, which"];
    not_the_game.iter().any(|said| why.contains(said))
}

/// Counts a file or folder a scan left out, and logs why by its name alone.
fn left_out(result: &mut ScanResult, dump: &Path, why: &str) {
    if is_an_extra(why) {
        return;
    }
    result.not_games += 1;
    if result.not_games <= LEFT_OUT_LOGGED {
        let name = dump.file_name().unwrap_or_default().to_string_lossy();
        crate::omoio_log::line(&format!("Scan: left out {name}: {why}"));
    }
}

/// Imports every dump under a folder in one pass.
///
/// A game in the library that is where it was is left alone rather than
/// replaced, so a second scan over the same drive is harmless and quick.
#[tauri::command]
pub async fn scan_folder(
    app: AppHandle,
    path: String,
    state: State<'_, InstallState>,
) -> Result<ScanResult, String> {
    state.cancel_import.store(false, Ordering::Relaxed);
    let cancel = state.cancel_import.clone();

    tauri::async_runtime::spawn_blocking(move || {
        let root = PathBuf::from(&path);
        if !root.is_dir() {
            return Err("That folder isn't there.".to_string());
        }

        let mut seen = 0usize;
        let (dumps, archives) = import::find_dumps(&root, import::SCAN_DEPTH, &cancel, &mut |_| {
            seen += 1;
            let _ = app.emit(
                "scan-progress",
                ScanProgress {
                    stage: "looking".into(),
                    done: seen,
                    total: 0,
                    title: String::new(),
                },
            );
        });

        // Read for what is already there, and changed only at the end, in
        // one go, so imports made while a drive is scanned stay.
        let library_file = library_path(&app)?;
        let library = Library::load(&library_file);
        let mut result = ScanResult {
            // Stopped while still looking, perhaps before anything was found.
            cancelled: cancel.load(Ordering::Relaxed),
            archives,
            ..Default::default()
        };
        let mut added = Vec::new();
        let mut found = Vec::new();
        let mut packages = Vec::new();

        let total = dumps.len();
        for (done, dump) in dumps.iter().enumerate() {
            if cancel.load(Ordering::Relaxed) {
                result.cancelled = true;
                break;
            }
            if let Some(why) = crate::backends::refuses(&app, &[dump.to_string_lossy().into_owned()]) {
                if why == crate::backends::cemu::NEEDS_KEYS {
                    result.without_keys += 1;
                } else {
                    left_out(&mut result, dump, &why);
                }
                continue;
            }
            match crate::backends::identify(dump) {
                Ok(mut game) => {
                    crate::backends::keep_known_id(&mut game, library.games());
                    // The scan's own finds first: a second copy of a lost
                    // game isn't lost any more.
                    let known = known(found.iter().chain(library.games()), &game);
                    if known == Known::Here {
                        result.already_there += 1;
                    } else if known == Known::Another {
                        result.same_name += 1;
                    } else {
                        let _ = app.emit(
                            "scan-progress",
                            ScanProgress {
                                stage: "reading".into(),
                                done: done + 1,
                                total,
                                title: game.title.clone(),
                            },
                        );
                        if known == Known::Lost {
                            result.found_again += 1;
                        } else {
                            added.push(game.clone());
                            result.added += 1;
                        }
                        found.push(game);
                    }
                }
                Err(why) if why == crate::import::Error::EncryptedImage.to_string() => result.encrypted += 1,
                Err(why) if why == crate::core::ctr::ENCRYPTED || why == crate::core::ctr::MARKED_ENCRYPTED => {
                    result.encrypted_3ds += 1
                }
                Err(why) if why == crate::backends::azahar::PACKAGE => packages.push(dump),
                Err(why) if why == crate::core::ctr::COMPRESSED => result.compressed_3ds += 1,
                // A folder that is not a game, or is an update rather than a
                // title, is not a failure worth stopping a whole drive for.
                Err(why) => left_out(&mut result, dump, &why),
            }
        }
        // A package whose game is there already has nothing left to import.
        // Asked last, since the game may have come later in the same scan.
        for package in packages {
            match crate::backends::azahar::in_package(package) {
                Ok(game) if known(found.iter().chain(library.games()), &game) == Known::Here => result.already_there += 1,
                _ => result.packages += 1,
            }
        }

        if !found.is_empty() {
            add_found(&library_file, found, |library, came| drop_notes(&app, library, came))?;
            crate::own_folders::mark(&app);
            let lists = compat_lists(&app);
            result.warnings = added.iter().filter_map(|game| warning_for(game, &lists)).collect();
        }
        Ok(result)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::commands::tests::game;
    use crate::core::console::Console;

    #[test]
    fn a_scan_counts_what_it_left_out_but_not_updates() {
        use crate::import::Error;
        let mut result = ScanResult::default();
        let mut leave = |why: &str| {
            left_out(&mut result, Path::new("D:\\Games\\Giants"), why);
            result.not_games
        };
        assert_eq!(leave(&Error::NoProgram.to_string()), 1);
        assert_eq!(leave(&Error::EncryptedBy3k3y.to_string()), 2);
        assert_eq!(leave(&Error::IsAnUpdate.to_string()), 2);
        assert_eq!(leave("This is add-on content, not a game. Import the game itself first."), 2);
        assert_eq!(leave("This .wua holds a game update, not the game. Omoio can add an update that is a folder with code, content and meta in it."), 2);
        assert_eq!(leave("This is an add-on for a 3DS game, which Omoio doesn't install yet. Import the game itself."), 2);
    }

    #[test]
    fn a_scan_leaves_alone_only_a_game_that_is_where_it_was() {
        let there = std::env::temp_dir();
        let gone = there.join("omoio-never-here");
        let library = [game("BLES00001", &there), game("BLES00002", &gone), game("BLES00003", Path::new(""))];
        let known = |id| known(library.iter(), &game(id, &there));
        assert_eq!(known("BLES00001"), Known::Here);
        assert_eq!(known("BLES00002"), Known::Lost, "its drive has another letter now");
        assert_eq!(known("BLES00003"), Known::Lost, "noted from the catalogue");
        assert_eq!(known("BLES00004"), Known::New);

        let dir = there.join(format!("omoio-deleted-{}", std::process::id()));
        let deleted = dir.join("$Recycle.Bin").join("$RABC");
        std::fs::create_dir_all(&deleted).unwrap();
        let had = [game("BLES00001", &deleted)];
        assert_eq!(super::known(had.iter(), &game("BLES00001", &there)), Known::Lost, "an older scan took the deleted copy");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Disc dumpers call every image game.wux, and its id is made of its name.
    #[test]
    fn a_scan_never_turns_a_lost_disc_image_into_another_game() {
        let image = |title: &str, size_bytes: u64, path: &str| Game {
            console: Console::WiiU,
            title: title.into(),
            size_bytes,
            ..game("WUD0000000000001", Path::new(path))
        };
        let known = |had: Game, found: Game| known([had].iter(), &found);
        let trap_team = || image("Skylanders Trap Team", 7, "Q:\\gone\\Trap Team\\game.wux");
        assert_eq!(known(trap_team(), image("Skylanders SWAP Force", 7, "Q:\\new\\game.wux")), Known::Another);
        assert_eq!(known(trap_team(), image("game", 7, "Q:\\new\\game.wux")), Known::Another);
        assert_eq!(known(trap_team(), image("Skylanders Trap Team", 7, "Q:\\new\\game.wux")), Known::Lost);
        let unnamed = || image("game", 7, "Q:\\gone\\game.wux");
        assert_eq!(known(unnamed(), image("game", 8, "Q:\\new\\game.wux")), Known::Another, "another size");
        assert_eq!(known(unnamed(), image("Skylanders SWAP Force", 8, "Q:\\new\\game.wux")), Known::Another);
        assert_eq!(known(unnamed(), image("game", 7, "Q:\\new\\game.wux")), Known::Lost);
        let whole = |path| image("game", 7, path);
        assert_eq!(known(whole("Q:\\Zelda\\game.wud"), whole("Q:\\Mario\\game.wud")), Known::Another);
        assert_eq!(known(whole("Q:\\Zelda\\game.wud"), whole("R:\\new\\Zelda\\game.wud")), Known::Lost);
    }

    #[test]
    fn a_second_copy_of_a_lost_game_is_already_there() {
        let there = std::env::temp_dir();
        let library = [game("BLES00001", Path::new("Q:\\gone"))];
        let found = [game("BLES00001", &there)];
        assert_eq!(known(found.iter().chain(&library), &game("BLES00001", &there)), Known::Here);
    }
}
