//! Puts an update or add-ons the player has themselves in the emulator's
//! storage, where it looks for them, and takes them out again. Only copied:
//! what the emulator can't read as it is was refused before it came here.
//! The copy is a part (archive.rs) until it is whole, and noted while it is
//! there (leftovers.rs), so half an update is never played.

use crate::archive::{self, Completed, Failure};
use crate::backends::{EmulatorBackend, Extra, ExtraKind};
use crate::commands::{self, InstallState};
use crate::core::files::{free_space, move_folder};
use crate::core::library::{Game, Library};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use tauri::{AppHandle, State};

/// What the import sheet says once it is in: a heading and sentences.
#[derive(Debug, PartialEq, serde::Serialize)]
pub struct Added {
    heading: &'static str,
    said: Vec<String>,
}

fn words(extra: &Extra, title: &str, saves_copied: bool) -> Added {
    let (heading, first) = match (extra.kind, extra.version) {
        (ExtraKind::Update, Some(version)) => ("Update added", format!("{title} is now version {version}.")),
        (ExtraKind::Update, None) => ("Update added", format!("The update for {title} is in place.")),
        (ExtraKind::AddOns, _) => ("Add-ons added", format!("The add-ons for {title} are in place.")),
    };
    let mut said = vec![first, "Omoio made a copy, so what you picked isn't needed to play.".to_string()];
    if !saves_copied {
        said.push("Omoio couldn't copy your saved games first. Press Back up now under Saved games before you play.".to_string());
    }
    Added { heading, said }
}

const NOT_WHOLE: &str = "Part of this update is missing, so it can't be used. Import the whole folder, with code, content and meta in it.";
const NOT_WHOLE_ADD_ONS: &str = "Part of these add-ons is missing, so they can't be used. Import the whole folder, with code, content and meta in it.";

fn not_added(why: &str) -> String {
    crate::omoio_log::line(&format!("Import: couldn't add an update or add-ons: {why}"));
    "Couldn't add it to the game, which is as it was. Check that the drive the emulators are on has room, then try again.".to_string()
}

/// Which game it is for and where it goes, or why it can't go in now.
fn target(app: &AppHandle, backend: &dyn EmulatorBackend, extra: &Extra) -> Result<(Game, PathBuf), String> {
    let name = backend.name();
    if backend.detect_version(app).is_none() {
        return Err(format!("Install {name} first, in Settings, under Emulators. Then import this again."));
    }
    let found = backend.extra_target(app, extra, Library::load(&commands::library_path(app)?).games())?;
    refuse_while_open(app, backend)?;
    Ok(found)
}

fn refuse_while_open(app: &AppHandle, backend: &dyn EmulatorBackend) -> Result<(), String> {
    match backend.is_running(app) {
        true => Err(format!("Close {} first, then try again.", backend.name())),
        false => Ok(()),
    }
}

fn room(place: &Path, needed: u64) -> Result<(), String> {
    match free_space(place).filter(|free| *free < needed) {
        Some(free) => Err(format!(
            "This needs {}, and the drive the emulators are on has {} free. Free some room, then try again.",
            commands::size_text(needed, true),
            commands::size_text(free, false)
        )),
        None => Ok(()),
    }
}

/// Everything that can be known of an archive before it is unpacked, so what
/// can't go in is refused in seconds.
pub fn check_archive(app: &AppHandle, source: &Path) -> Result<(), String> {
    let Some(kind) = archive::detect_kind(source) else {
        return Ok(());
    };
    let names = archive::names(source, kind).unwrap_or_default();
    let read = |name: &str| archive::read_small(source, kind, name);
    if crate::backends::several_packed(&names, &read) {
        return Err(commands::for_an_archive(crate::backends::SEVERAL_GAMES));
    }
    let Some((backend, extra)) = crate::backends::extra_packed(&names, &read) else {
        return Ok(());
    };
    let (_, place) = target(app, backend, &extra)?;
    room(&place, archive::unpacked_size(source, kind).unwrap_or(0))
}

/// Puts it in, and says whose it was. `ours` is a folder Omoio unpacked,
/// which is moved there when it is on the same drive.
pub fn add(
    app: &AppHandle,
    backend: &dyn EmulatorBackend,
    extra: &Extra,
    ours: bool,
    cancel: &Arc<AtomicBool>,
) -> Result<(Game, Added), String> {
    let (game, place) = target(app, backend, extra)?;
    if extra.version.is_none() {
        let update = extra.kind == ExtraKind::Update;
        return Err(if update { NOT_WHOLE } else { NOT_WHOLE_ADD_ONS }.to_string());
    }
    // For the reason `install_update` gives.
    let saves = tauri::async_runtime::block_on(commands::back_up_saves(app.clone(), game.title_id.clone()));
    if let Err(why) = &saves {
        crate::omoio_log::line(&format!("couldn't back up the saves of {} before its update: {why}", game.title_id));
    }

    // Copying them can take a while, and doesn't look for a Cancel.
    not_cancelled(cancel)?;

    let note = commands::unpacking_note(app)?;
    let part = archive::partial(&place);
    let parent = place.parent().ok_or_else(|| not_added("no folder to put it in"))?;
    std::fs::create_dir_all(parent).map_err(|why| not_added(&why.to_string()))?;
    // Any left by a run Omoio was closed in the middle of.
    archive::clear_partial(parent);
    crate::leftovers::add(&note, &part);
    let outcome = fill(&extra.root, &part, ours, cancel, &mut |done, total| {
        commands::emit_import_progress(app, "copying", done, total)
    })
    .and_then(|()| {
        let _turn = commands::nothing_starts();
        refuse_while_open(app, backend)?;
        not_cancelled(cancel)?;
        swap(&part, &place, &note).map_err(|why| not_added(&why.to_string()))
    });
    crate::leftovers::remove(&note, &part);
    outcome.map(|()| {
        let added = words(extra, &game.title, saves.is_ok());
        (game, added)
    })
}

fn not_cancelled(cancel: &AtomicBool) -> Result<(), String> {
    match cancel.load(Ordering::Relaxed) {
        true => Err("cancelled".to_string()),
        false => Ok(()),
    }
}

/// Fills `part` with the three folders Cemu copies too, and no other.
fn fill(
    from: &Path,
    part: &Path,
    ours: bool,
    cancel: &Arc<AtomicBool>,
    progress: &mut dyn FnMut(u64, u64),
) -> Result<(), String> {
    if ours && move_folder(from, part).is_ok() {
        return Ok(());
    }
    let from = archive::extended_length(from);
    let (mut files, mut total) = (Vec::new(), 0);
    let mut left: Vec<PathBuf> = ["code", "content", "meta"].map(PathBuf::from).into();
    let failed = |why: std::io::Error| not_added(&why.to_string());
    std::fs::create_dir_all(part).map_err(failed)?;
    let part = archive::extended_length(part);
    while let Some(folder) = left.pop() {
        std::fs::create_dir_all(part.join(&folder)).map_err(failed)?;
        for entry in std::fs::read_dir(from.join(&folder)).map_err(failed)? {
            let entry = entry.map_err(failed)?;
            let (inside, about) = (folder.join(entry.file_name()), std::fs::metadata(entry.path()).map_err(failed)?);
            if about.is_dir() {
                left.push(inside);
            } else {
                total += about.len();
                files.push(inside);
            }
        }
    }
    room(&part, total)?;

    let (mut written, mut told) = (0, 0);
    progress(0, total);
    for file in files {
        let mut source = std::fs::File::open(from.join(&file)).map_err(failed)?;
        let mut copy = std::fs::File::create(part.join(&file)).map_err(failed)?;
        let done = archive::copy_watching_cancel(&mut source, &mut copy, cancel, &mut written, &mut |done| {
            // One event per percent rather than per chunk.
            if done - told >= (total / 100).max(1) || done == total {
                told = done;
                progress(done, total);
            }
        });
        match done {
            Ok(Completed::Whole) => {}
            Ok(Completed::Stopped) => return Err("cancelled".to_string()),
            Err(Failure::Drive(why)) => return Err(not_added(&why.to_string())),
            Err(Failure::Archive(why) | Failure::InUse(why)) => return Err(not_added(&why)),
        }
    }
    Ok(())
}

/// Gives the whole copy its place. The one there before is moved aside
/// first and put back should that fail, as Cemu does.
fn swap(part: &Path, place: &Path, note: &Path) -> std::io::Result<()> {
    let old = archive::partial(&place.with_extension("old"));
    let had = place.exists();
    if had {
        move_folder(place, &old)?;
    }
    if let Err(why) = move_folder(part, place) {
        if had {
            let _ = move_folder(&old, place);
        }
        return Err(why);
    }
    if had {
        crate::leftovers::add(note, &old);
        crate::leftovers::remove(note, &old);
    }
    Ok(())
}

/// The paths with the updates and add-ons among them last, so a game dropped
/// together with its update is in the library before the update is.
#[tauri::command(async)]
pub fn extras_last(mut paths: Vec<PathBuf>) -> Vec<PathBuf> {
    paths.sort_by_cached_key(|path| match archive::detect_kind(path) {
        Some(kind) => {
            let names = archive::names(path, kind).unwrap_or_default();
            crate::backends::extra_packed(&names, &|name| archive::read_small(path, kind, name)).is_some()
        }
        None => crate::backends::extra(path).is_some(),
    });
    paths
}

/// A game's updates and add-ons, for its page.
#[derive(serde::Serialize)]
pub struct ExtrasThere {
    /// How much room they take.
    bytes: u64,
    /// Why they can't be removed here, when they can't.
    elsewhere: Option<&'static str>,
}

/// `None` with none.
#[tauri::command(async)]
pub fn extras_there(app: AppHandle, title_id: String) -> Option<ExtrasThere> {
    let (backend, game) = commands::game_and_emulator(&app, &title_id).ok()?;
    let extras = backend.extras(&app, &game);
    (!extras.is_empty()).then(|| ExtrasThere {
        bytes: extras.iter().map(|extra| crate::import::directory_size(&extra.root)).sum(),
        elsewhere: backend.extras_elsewhere(&app),
    })
}

/// Takes them out, once the saves are copied: one from the newer version may
/// not load on the older.
#[tauri::command]
pub async fn remove_extras(app: AppHandle, title_id: String, state: State<'_, InstallState>) -> Result<(), String> {
    let _importing = state.begin_importing()?;
    if let Some(why) = commands::game_and_emulator(&app, &title_id)?.0.extras_elsewhere(&app) {
        return Err(why.to_string());
    }
    commands::back_up_saves(app.clone(), title_id.clone()).await?;
    tauri::async_runtime::spawn_blocking(move || {
        let (backend, game) = commands::game_and_emulator(&app, &title_id)?;
        let note = commands::unpacking_note(&app)?;
        let _turn = commands::nothing_starts();
        refuse_while_open(&app, backend)?;
        for extra in backend.extras(&app, &game) {
            let part = archive::partial(&extra.root);
            move_folder(&extra.root, &part).map_err(|why| {
                crate::omoio_log::line(&format!("couldn't remove an update or add-ons: {why}"));
                "Another program is using these files. Close it, then try again.".to_string()
            })?;
            crate::leftovers::add(&note, &part);
            crate::leftovers::remove(&note, &part);
            backend.extra_removed(&app, &extra);
            // A disc image's version is the one a play ran, which can be an
            // update's. Back to what the file itself says, which is nothing
            // until the next play tells it anew.
            if extra.kind == ExtraKind::Update && game.path.is_file() {
                let Ok(own) = backend.identify(&game.path) else {
                    continue;
                };
                Library::edit(&commands::library_path(&app)?, |library| {
                    if let Some(game) = library.get_mut(&title_id) {
                        game.version = own.version;
                    }
                    Ok(())
                })?;
            }
        }
        Ok(())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("omoio-game-extras-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn write(path: &Path, bytes: &[u8]) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, bytes).unwrap();
    }

    fn update(at: &Path) {
        for (name, bytes) in [("code/app.xml", &b"app"[..]), ("content/deep/er/data.bin", &[7; 5000][..]), ("meta/meta.xml", &b"meta"[..])] {
            write(&at.join(name), bytes);
        }
        write(&at.join("notes.txt"), b"not part of it");
    }

    #[test]
    fn an_update_is_copied_whole_and_takes_the_old_ones_place() {
        let dir = scratch("copy");
        let (from, place, note) = (dir.join("Update"), dir.join("title").join("10abcd00"), dir.join("note.txt"));
        let part = archive::partial(&place);
        update(&from);
        write(&place.join("content/old.bin"), b"old");

        let mut seen = Vec::new();
        fill(&from, &part, false, &Arc::default(), &mut |done, total| seen.push((done, total))).unwrap();
        assert!(place.join("content/old.bin").is_file(), "the old one until the new one is whole");
        assert_eq!((seen.first(), seen.last()), (Some(&(0, 5007)), Some(&(5007, 5007))));
        swap(&part, &place, &note).unwrap();
        assert_eq!(std::fs::read(place.join("content/deep/er/data.bin")).unwrap(), [7; 5000]);
        assert!(!place.join("content/old.bin").exists() && !place.join("notes.txt").exists());
        let there: Vec<_> = std::fs::read_dir(dir.join("title")).unwrap().flatten().map(|entry| entry.file_name()).collect();
        assert_eq!(there, ["10abcd00"], "no part is left");
        assert!(from.join("code/app.xml").is_file(), "the player's own stays");
        assert!(!note.exists());

        // One Omoio unpacked itself is moved.
        fill(&from, &part, true, &Arc::default(), &mut |_, _| panic!("nothing to copy")).unwrap();
        assert!(!from.exists() && part.join("code/app.xml").is_file());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn stopped_or_failed_the_old_one_is_as_it_was() {
        let dir = scratch("stopped");
        let (from, place, note) = (dir.join("Update"), dir.join("10abcd00"), dir.join("note.txt"));
        let part = archive::partial(&place);
        update(&from);
        write(&place.join("content/old.bin"), b"old");
        let cancel = Arc::new(AtomicBool::new(false));
        cancel.store(true, Ordering::Relaxed);
        assert_eq!(fill(&from, &part, false, &cancel, &mut |_, _| {}).unwrap_err(), "cancelled");
        assert_eq!(not_cancelled(&cancel).unwrap_err(), "cancelled");

        std::fs::remove_dir_all(&part).unwrap();
        assert!(swap(&part, &place, &note).is_err(), "nothing to put there");
        assert_eq!(std::fs::read(place.join("content/old.bin")).unwrap(), b"old");
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 2, "only the update and the old one");

        std::fs::remove_dir_all(from.join("meta")).unwrap();
        assert!(fill(&from, &part, false, &Arc::default(), &mut |_, _| {}).unwrap_err().starts_with("Couldn't add it"));
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn what_is_said_names_the_game_and_its_version() {
        let extra = |kind| Extra { root: PathBuf::new(), kind, game_id: String::new(), title: "As it says".into(), version: Some(208) };
        let said = words(&extra(ExtraKind::Update), "Example Game", true);
        assert_eq!((said.heading, said.said[0].as_str(), said.said.len()), ("Update added", "Example Game is now version 208.", 2));
        let said = words(&extra(ExtraKind::AddOns), "Example Game", false);
        assert_eq!((said.heading, said.said.len()), ("Add-ons added", 3));
        assert!(said.said[2].contains("Back up now"));
    }

    #[test]
    fn a_game_dropped_with_its_update_goes_first() {
        let dir = scratch("order");
        let folder = |name: &str, id: &str| {
            let at = dir.join(name);
            update(&at);
            write(&at.join("meta/meta.xml"), format!("<menu><title_id>{id}</title_id></menu>").as_bytes());
            at
        };
        let (update, game) = (folder("A update", "0005000e10abcd00"), folder("B game", "0005000010abcd00"));
        let other = dir.join("C.txt");
        assert_eq!(
            extras_last(vec![update.clone(), game.clone(), other.clone()]),
            [game, other, update]
        );
        std::fs::remove_dir_all(dir).unwrap();
    }
}
