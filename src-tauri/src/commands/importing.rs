//! Bringing one game in: from a folder, a disc image or an archive.

use crate::archive;
use crate::backends::EmulatorBackend;
use crate::core::console::Console;
use crate::core::import_warning::{self, Warning};
use crate::core::library::{Game, Library};
use crate::core::settings::Settings;
use crate::core::types::{GameEntry, Progress};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use super::{InstallState, library_path, omoio_data_dir, settings_path};
use super::library::{compat_lists, entry, warning_for};
use tauri::{AppHandle, Emitter, State};

/// Starts a new import, of one thing or of several dropped together, so a
/// Cancel pressed from here on counts, whichever part of it is under way.
#[tauri::command]
pub fn begin_import(state: State<'_, InstallState>) {
    state.cancel_import.store(false, Ordering::Relaxed);
}

#[tauri::command]
pub fn cancel_import(state: State<'_, InstallState>) {
    state.cancel_import.store(true, Ordering::Relaxed);
}

/// Where a game being unpacked is noted, for taking it away if Omoio is
/// closed before it is whole.
pub(crate) fn unpacking_note(app: &AppHandle) -> Result<PathBuf, String> {
    Ok(omoio_data_dir(app)?.join("unpacking.txt"))
}

/// Deletes what an import left half unpacked when Omoio was closed in the
/// middle of it, and adds a game that was whole by then to the library. On a
/// thread of its own, since it can be many gigabytes, and from a list read
/// first, so an import begun meanwhile is never taken for one left behind.
pub fn tidy_unpacking(app: &AppHandle) {
    let Ok(note) = unpacking_note(app) else {
        return;
    };
    let left = left_unpacking(&note);
    let aside = crate::game_extras::any_left_aside(app);
    if !left.is_empty() || aside {
        let app = app.clone();
        std::thread::spawn(move || {
            if aside {
                crate::game_extras::put_back_left_aside(&app);
            }
            for place in &left {
                // Only a folder named the way Omoio names one it unpacks
                // into is ever deleted on the note's word.
                if archive::is_partial(place) {
                    if !place.exists() || archive::clear(place) {
                        crate::leftovers::remove(&note, place);
                    }
                } else if library_path(&app).is_ok_and(|library| add_unpacked(&library, &note, place)) {
                    let _ = app.emit("library-changed", ());
                }
            }
        });
    }
}

/// The folders noted as being unpacked that nobody is importing any more:
/// none while another Omoio runs, since they may be the game it is importing.
fn left_unpacking(note: &Path) -> Vec<PathBuf> {
    let left = crate::leftovers::noted(note);
    if left.is_empty() || crate::backends::processes::only_omoio() { left } else { Vec::new() }
}

/// Adds the game in a folder Omoio unpacked whole, but was closed before it
/// had added, and says whether it did. It stays noted while its drive isn't
/// there or the library can't be saved.
fn add_unpacked(library: &Path, note: &Path, place: &Path) -> bool {
    if !place.exists() {
        if place.ancestors().last().is_some_and(Path::exists) {
            crate::leftovers::forget(note, place);
        }
        return false;
    }
    let Ok(mut game) = crate::backends::identify(place) else {
        crate::leftovers::forget(note, place);
        return false;
    };
    let added = Library::edit(library, |library| {
        crate::backends::keep_known_id(&mut game, library.games());
        let had = library.games().iter().any(|had| had.title_id == game.title_id && had.path.exists());
        if !had {
            library.upsert(game);
        }
        Ok(!had)
    });
    if added.is_ok() {
        crate::leftovers::forget(note, place);
    }
    added.unwrap_or(false)
}

/// `Library::drop_notes_of` for each game that came in, with the names its
/// console's list has for it, which are read only when there is a note.
pub(crate) fn drop_notes(app: &AppHandle, library: &mut Library, came: &[Game]) {
    for backend in crate::backends::all() {
        if !library.has_notes(backend.console()) {
            continue;
        }
        let list = backend.catalogue(app).unwrap_or_default();
        for game in came.iter().filter(|game| game.console == backend.console()) {
            let listed = list.iter().find(|entry| entry.named && entry.title_id == game.title_id);
            library.drop_notes_of(game, listed.map(|entry| entry.name.as_str()));
        }
    }
}

/// Unpacks a compressed dump into the games folder, then imports what came out.
#[tauri::command]
pub async fn import_archive(
    app: AppHandle,
    path: String,
    state: State<'_, InstallState>,
) -> Result<GameImport, String> {
    let _importing = state.begin_importing()?;
    let cancel = state.cancel_import.clone();

    let games_folder = Settings::load(&settings_path(&app)?)
        .games_folder
        .ok_or("Choose a games folder first.")?;
    let note = unpacking_note(&app)?;

    tauri::async_runtime::spawn_blocking(move || {
        let cancelled = || cancel.load(Ordering::Relaxed);
        // Pressed while the archive was being looked at (`import_check`).
        if cancelled() {
            return Err("cancelled".to_string());
        }
        // Fails for one on a drive that isn't there.
        std::fs::create_dir_all(&games_folder).map_err(|_| NO_GAMES_FOLDER.to_string())?;
        if crate::backends::processes::only_omoio() {
            archive::clear_partial(&games_folder);
        }
        crate::game_extras::check_archive(&app, Path::new(&path))?;
        // `ours` once it was unpacked just now. A folder from before is the
        // player's by now, and is never taken away.
        let (mut dest, mut ours) = unpack_archive(&app, Path::new(&path), &games_folder, &cancel)?;
        let mut found = crate::backends::identify(&dest);
        // An archive made of an archive, as sharing a folder twice leaves.
        // One level is opened; the copy in between goes as soon as it is
        // done, or at a later start should Omoio be closed meanwhile.
        if ours && found.is_err() && archive::archives_inside(&dest).len() == 1 {
            let outer = on_its_way_out(&note, &dest);
            let unpacked = match archive::archives_inside(&outer).as_slice() {
                [inner] => unpack_archive(&app, inner, &games_folder, &cancel),
                _ => Err(ARCHIVES_INSIDE.to_string()),
            };
            crate::leftovers::remove(&note, &outer);
            (dest, ours) = unpacked?;
            found = crate::backends::identify(&dest);
        }
        if crate::backends::extra(&dest).is_some() {
            // A part again, so it goes at a later start should Omoio be
            // closed before it is in.
            let folder = if ours { on_its_way_out(&note, &dest) } else { dest };
            let extra = crate::backends::extra(&folder).ok_or(FILES_IN_USE.to_string());
            let added = extra.and_then(|extra| add_extra(&app, extra, ours, &cancel));
            if ours {
                crate::leftovers::remove(&note, &folder);
            }
            return added;
        }
        let take_away = |folder: &Path| {
            if ours {
                crate::leftovers::remove(&note, &on_its_way_out(&note, folder));
            }
        };
        let mut game = match found {
            Ok(game) => game,
            Err(e) => {
                let e = if archive::archives_inside(&dest).is_empty() { e } else { ARCHIVES_INSIDE.to_string() };
                // Nothing importable came out, so don't leave it behind.
                take_away(&dest);
                return Err(for_an_archive(&e));
            }
        };
        if cancelled() {
            take_away(&dest);
            return Err("cancelled".to_string());
        }
        // A disc image in an archive can't be named before it is unpacked
        // (`identify_packed` reads only small files), so a game already in
        // the library is found only now, and the second copy goes.
        let library = Library::load(&library_path(&app)?);
        crate::backends::keep_known_id(&mut game, library.games());
        if library
            .games()
            .iter()
            .any(|had| had.title_id == game.title_id && had.path.exists() && !(ours && had.path.starts_with(&dest)))
        {
            take_away(&dest);
            return Err("That game is already in your library.".to_string());
        }

        // A folder from before isn't noted yet, and `NOT_ADDED` counts on it.
        crate::leftovers::add(&note, &dest);
        Library::edit(&library_path(&app)?, |library| {
            library.upsert(game.clone());
            drop_notes(&app, library, std::slice::from_ref(&game));
            Ok(())
        })
        .map_err(|why| {
            crate::omoio_log::line(&format!("Import: couldn't add the unpacked game: {why}"));
            NOT_ADDED.to_string()
        })?;
        crate::leftovers::forget(&note, &dest);
        Ok(GameImport { game: entry(&app, game), added: None })
    })
    .await
    .map_err(|e| e.to_string())?
}

/// What an import gives: the game that came in, or the one that got the
/// update or add-ons picked, which `added` says.
#[derive(serde::Serialize)]
pub struct GameImport {
    #[serde(flatten)]
    game: GameEntry,
    added: Option<crate::game_extras::Added>,
}

fn add_extra(
    app: &AppHandle,
    (backend, extra): (&dyn EmulatorBackend, crate::backends::Extra),
    ours: bool,
    cancel: &Arc<AtomicBool>,
) -> Result<GameImport, String> {
    let (game, added) = crate::game_extras::add(app, backend, &extra, ours, cancel)?;
    Ok(GameImport { game: entry(app, game), added: Some(added) })
}

/// Makes a whole folder a part again before it is deleted, on disk and in
/// the note, so one deleted only half is never added to the library later.
fn on_its_way_out(note: &Path, folder: &Path) -> PathBuf {
    let part = archive::as_part(folder);
    if part != folder {
        crate::leftovers::add(note, &part);
    }
    crate::leftovers::forget(note, folder);
    part
}

/// It is noted, so the next start adds it (`add_unpacked`).
const NOT_ADDED: &str = "The game is unpacked, but Omoio couldn't save it in your game list. Restart Omoio and it is added, without unpacking it again.";

const ARCHIVES_INSIDE: &str =
    "This archive holds other archives, not a game. Unpack it with another program, then import the game inside.";

const FILES_IN_USE: &str = "Another program, most likely a virus scanner, kept using the files Omoio unpacked, so the import couldn't finish. Import the game again when it is done.";

/// Unpacks one archive into a folder of its own in the games folder, once
/// nothing says it can't be imported, and gives that folder, or the one it
/// was unpacked into before, and whether it was unpacked now.
fn unpack_archive(
    app: &AppHandle,
    source: &Path,
    games_folder: &Path,
    cancel: &std::sync::Arc<AtomicBool>,
) -> Result<(PathBuf, bool), String> {
    // A .zipx starts as a zip does, but holds methods Omoio's zip reader may
    // not know, and a .rar given a .zip's name is still a .rar
    // (core/picked.rs).
    let name = source.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default();
    let head = crate::backends::first_bytes(source, crate::core::picked::HEAD).unwrap_or_default();
    if crate::core::picked::other_archive(&name, &head) {
        return Err(crate::backends::OTHER_ARCHIVE.to_string());
    }
    let kind = archive::detect_kind(source).ok_or("That file isn't a .7z or .zip archive.")?;
    let there = |title_id: &str| -> Result<(), String> {
        let library = Library::load(&library_path(app)?);
        if library.games().iter().any(|had| had.title_id == title_id && had.path.exists()) {
            return Err("That game is already in your library.".to_string());
        }
        Ok(())
    };

    // A package says which game it is, and whether it can be taken, before
    // it is unpacked.
    if kind == archive::Kind::Package {
        there(&crate::backends::azahar::in_package(source)?.title_id)?;
    }

    // Answered from the names inside, before anything is unpacked: a dump
    // that needs a key is refused in seconds rather than after the wait.
    let names = archive::names(source, kind).map_err(unreadable_archive)?;
    if let Some(why) = crate::backends::refuses(app, &names) {
        return Err(why);
    }

    // Unpacking the same archive again would leave a second copy of the
    // whole game behind the replaced library entry.
    let read = |name: &str| archive::read_small(source, kind, name);
    if let Some(game) = crate::backends::identify_packed(&names, &read) {
        there(&game.title_id)?;
    }
    if let Some(why) = crate::import::packed_problem(&names, &read) {
        return Err(why.to_string());
    }
    // The same for a 3DS game, which says it in the start of its one large
    // file.
    if let Some(id) = crate::backends::packed_start(&names, &|name, count| archive::read_start(source, kind, name, count))? {
        there(&id)?;
    }

    let name = source
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .ok_or("That file has no name.")?;
    let needed = archive::unpacked_size(source, kind).map_err(unreadable_archive)?;
    // One event per percent rather than per chunk: 3900 files would
    // otherwise flood the interface with redundant redraws.
    let step = (needed / 100).max(1);
    let mut last_sent = 0u64;
    let before = archive::unpacked_before(source, kind, games_folder, &name, cancel, &mut |done| {
        // It starts over for each folder looked through.
        if done.abs_diff(last_sent) >= step {
            last_sent = done;
            emit_import_progress(app, "checking", done, needed);
        }
    })
    .map_err(|archive::Cancelled| "cancelled".to_string())?;
    if let Some(before) = before.filter(|before| crate::backends::identify(before).is_ok()) {
        return Ok((before, false));
    }

    // For an archive inside another, the outer one's files are on the drive
    // already, so what is free is what is left for the game.
    if let Some(free) = crate::core::files::free_space(games_folder).filter(|free| *free < needed) {
        return Err(no_room(needed, free));
    }

    last_sent = 0;
    let outcome = archive::unpack(source, kind, games_folder, &name, &unpacking_note(app)?, cancel, &mut |done| {
        if done - last_sent >= step || done >= needed {
            last_sent = done;
            // Whole, it may still wait for a virus scanner to get its name.
            let stage = if done >= needed { "identifying" } else { "unpacking" };
            emit_import_progress(app, stage, done, needed);
        }
    });
    match outcome {
        Ok(Ok(dest)) => {
            emit_import_progress(app, "identifying", needed, needed);
            Ok((dest, true))
        }
        Ok(Err(archive::Cancelled)) => Err("cancelled".to_string()),
        Err(archive::Failure::Archive(why)) => Err(unreadable_archive(why)),
        Err(archive::Failure::Drive(why)) => Err(not_written(&why, crate::core::files::free_space(games_folder))),
        Err(archive::Failure::InUse(why)) => {
            crate::omoio_log::line(&format!("Import: couldn't name the unpacked folder: {why}"));
            Err(FILES_IN_USE.to_string())
        }
    }
}

/// What an archive that doesn't fit is told. What it needs is rounded up and
/// what is free down, so the two never look the same.
fn no_room(needed: u64, free: u64) -> String {
    format!(
        "This game needs {} unpacked, and the drive your games folder is on has {} free. Free some room, or choose another folder in Settings.",
        size_text(needed, true),
        size_text(free, false)
    )
}

pub(crate) fn size_text(bytes: u64, up: bool) -> String {
    let (unit, name) = if bytes < 1 << 30 { (1u64 << 20, "MB") } else { (1 << 30, "GB") };
    let tenths = u128::from(bytes) * 10;
    let unit = u128::from(unit);
    let tenths = if up { tenths.div_ceil(unit) } else { tenths / unit };
    match tenths % 10 {
        0 => format!("{} {name}", tenths / 10),
        rest => format!("{}.{rest} {name}", tenths / 10),
    }
}

const NO_GAMES_FOLDER: &str =
    "Your games folder isn't there. Reconnect the drive it's on, or choose another folder in Settings.";

/// What a game that couldn't be written to the games folder is told, so a
/// good archive is never blamed for the drive.
fn not_written(why: &std::io::Error, free: Option<u64>) -> String {
    use std::io::ErrorKind;
    crate::omoio_log::line(&format!("Import: couldn't write to the games folder: {why}"));
    // A drive in the FAT32 format holds no file of 4 GB or more, however
    // much room is left.
    const ROOM: u64 = 1 << 30;
    let too_large = why.kind() == ErrorKind::FileTooLarge
        || (why.kind() == ErrorKind::StorageFull && free.is_some_and(|free| free > ROOM));
    if too_large {
        "A file in this game is too large for the drive your games folder is on. Choose a folder on another drive in Settings."
            .to_string()
    } else if why.kind() == ErrorKind::StorageFull {
        "The drive your games folder is on is full. Free some room, or choose another folder in Settings.".to_string()
    } else if free.is_none() {
        NO_GAMES_FOLDER.to_string()
    } else {
        "Couldn't write to your games folder. Check that the drive is connected and that the folder can be changed, or choose another folder in Settings."
            .to_string()
    }
}

/// What an archive the zip or 7z reader couldn't read is told. The reader's
/// own words, which reached players up to 0.3.6, go to Omoio's log.
fn unreadable_archive(why: String) -> String {
    crate::omoio_log::line(&format!("Import: couldn't read an archive: {why}"));
    "Couldn't read this archive. It may be damaged, not fully downloaded or locked with a password. Unpack it with another program, then import the game's folder."
        .to_string()
}

/// What `identify` said of an archive's unpacked folder, said of the archive
/// the player picked: the folder was Omoio's own, and is gone by now.
pub(crate) fn for_an_archive(said: &str) -> String {
    if said == crate::backends::SEVERAL_GAMES {
        return "This archive holds more than one game, or a game with its update or add-ons. Unpack it, then \
                import the game by itself first and the folder with its update or add-ons after it. For several \
                games, use Scan a folder for games."
            .to_string();
    }
    if said == crate::import::Error::EncryptedImage.to_string() {
        return "This archive holds an encrypted disc image without its key file. Unpack it, keep the key file \
                that came with the dump beside the image, named like it and ending .dkey, and import the image."
            .to_string();
    }
    match said.strip_prefix("This folder holds") {
        Some(rest) => format!("This archive holds{rest}"),
        None => said.to_string(),
    }
}

pub(crate) fn emit_import_progress(app: &AppHandle, stage: &str, bytes: u64, total: u64) {
    let _ = app.emit(
        "import-progress",
        Progress {
            stage: stage.to_string(),
            bytes,
            total,
        },
    );
}

#[derive(serde::Serialize)]
pub struct ImportCheck {
    /// False when the game couldn't be told before importing it, as with an
    /// archive whose game files sit deep inside, so the check waits until it
    /// has been unpacked.
    pub checked: bool,
    pub warning: Option<Warning>,
}

/// What to warn about before a game is imported: whether its emulator rates
/// it below playing well, whether another console has a version that plays
/// well, and whether part of this copy is missing, which for an archive only
/// `game_warning` can say, once it is out. Answered before the long
/// part of an import, unpacking an archive, starts.
#[tauri::command]
pub async fn import_check(app: AppHandle, path: String, state: State<'_, InstallState>) -> Result<ImportCheck, String> {
    let cancel = state.cancel_import.clone();
    let checking = tauri::async_runtime::spawn_blocking(move || {
        let path = PathBuf::from(&path);
        let warning = match archive::detect_kind(&path) {
            Some(kind) => {
                let names = archive::names(&path, kind).unwrap_or_default();
                // Refused anyway, so there is nothing to warn about.
                if crate::backends::refuses(&app, &names).is_some() {
                    return ImportCheck { checked: true, warning: None };
                }
                match crate::backends::identify_packed(&names, &|name| archive::read_small(&path, kind, name)) {
                    Some(game) => import_warning::warning(&game, &compat_lists(&app)),
                    None => return ImportCheck { checked: false, warning: None },
                }
            }
            None => {
                let refused = crate::backends::refuses(&app, &crate::backends::names_in(&path)).is_some();
                match crate::backends::identify(&path) {
                    Ok(game) if !refused => warning_for(&game, &compat_lists(&app)),
                    // The import itself says what is wrong.
                    _ => return ImportCheck { checked: true, warning: None },
                }
            }
        };
        ImportCheck { checked: true, warning }
    });
    match crate::net::or_cancelled(&cancel, checking).await {
        Some(checked) => checked.map_err(|e| e.to_string()),
        // The import that follows says it was stopped.
        None => Ok(ImportCheck { checked: true, warning: None }),
    }
}

/// The console a refused file or folder is for (`backends::console_of`).
#[tauri::command(async)]
pub fn import_console(app: AppHandle, path: PathBuf) -> Option<Console> {
    crate::backends::console_of(&app, &path)
}

#[tauri::command]
pub async fn import_game(app: AppHandle, path: String, state: State<'_, InstallState>) -> Result<GameImport, String> {
    let picked = PathBuf::from(&path);
    let extra = tauri::async_runtime::spawn_blocking(move || crate::backends::extra(&picked)).await.map_err(|e| e.to_string())?;
    if let Some(extra) = extra {
        let _importing = state.begin_importing()?;
        let cancel = state.cancel_import.clone();
        return tauri::async_runtime::spawn_blocking(move || add_extra(&app, extra, false, &cancel))
            .await
            .map_err(|e| e.to_string())?;
    }
    // Measuring a dump means walking every file in it, so this stays off the
    // UI thread, and a Cancel doesn't wait for it: it only reads, so it is
    // left to finish with nobody listening.
    let handle = app.clone();
    let reading = tauri::async_runtime::spawn_blocking(move || {
        match crate::backends::refuses(&handle, &crate::backends::names_in(Path::new(&path))) {
            Some(why) => Err(why),
            None => crate::backends::identify(Path::new(&path)),
        }
    });
    let mut game = crate::net::or_cancelled(&state.cancel_import, reading)
        .await
        .ok_or("cancelled")?
        .map_err(|e| e.to_string())??;
    tauri::async_runtime::spawn_blocking(move || {
        Library::edit(&library_path(&app)?, |library| {
            crate::backends::keep_known_id(&mut game, library.games());
            library.upsert(game.clone());
            drop_notes(&app, library, std::slice::from_ref(&game));
            Ok(())
        })?;
        crate::own_folders::mark(&app);
        Ok(GameImport { game: entry(&app, game), added: None })
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Points Omoio at a game that moved, so it plays from its new place with
/// everything Omoio kept for it, rather than being imported again. Only the
/// same game is taken: another title id would be another game.
#[tauri::command]
pub async fn find_game(app: AppHandle, title_id: String, path: String) -> Result<GameEntry, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let found = crate::backends::identify(Path::new(&path))?;
        let game = Library::edit(&library_path(&app)?, |library| {
            let game = found_again(library.games(), &title_id, found)
                .ok_or("That's another game. Pick this game's folder or file.")?;
            library.upsert(game.clone());
            Ok(game)
        })?;
        crate::own_folders::mark(&app);
        Ok(entry(&app, game))
    })
    .await
    .map_err(|e| e.to_string())?
}

/// The library's game `title_id` in the place it was `found`, under the id it
/// has, since everything Omoio keeps for it is filed by that. `None` when what
/// was found is another game.
fn found_again(library: &[Game], title_id: &str, mut found: Game) -> Option<Game> {
    crate::backends::keep_known_id(&mut found, library);
    let had = library.iter().find(|game| game.title_id == title_id)?;
    let another = library.iter().any(|game| game.title_id == found.title_id && game.title_id != title_id);
    let same = crate::backends::for_console(had.console).is_some_and(|backend| backend.is_same_game(had, &found));
    if another || had.console != found.console || !same {
        return None;
    }
    let title = if had.title_id == found.title_id { found.title } else { had.title.clone() };
    Some(Game { title_id: had.title_id.clone(), title, update_version: had.update_version.clone(), ..found })
}

/// What a path dropped on the window is, so the interface can send it the right
/// way without guessing from a file extension.
///
/// An archive is recognised by its first bytes rather than its name, the same
/// way importing one does, so a .zip renamed to .bin is still an archive and a
/// text file called game.zip is not.
#[tauri::command]
pub fn dropped_kind(path: String) -> &'static str {
    let path = Path::new(&path);
    if path.is_dir() {
        "folder"
    } else if archive::detect_kind(path).is_some() {
        "archive"
    } else {
        "unknown"
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::commands::tests::game;

    #[test]
    fn a_game_that_does_not_fit_is_told_both_sizes() {
        const MB: u64 = 1 << 20;
        let said = no_room(700 * MB, 600 * MB + 1);
        assert!(said.contains("needs 700 MB unpacked") && said.contains("has 600 MB free"), "{said}");
        let (needed, free) = ((7.84 * 1024.0) as u64 * MB, (7.83 * 1024.0) as u64 * MB);
        let said = no_room(needed, free);
        assert!(said.contains("needs 7.9 GB unpacked") && said.contains("has 7.8 GB free"), "{said}");
    }

    #[test]
    fn a_game_unpacked_but_not_added_is_added_later() {
        use crate::core::ctr::tests::{program, TITLE};
        let dir = std::env::temp_dir().join(format!("omoio-unpacked-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let (library, note, place) = (dir.join("library.json"), dir.join("unpacking.txt"), dir.join("Game"));
        std::fs::create_dir_all(&place).unwrap();
        std::fs::write(place.join("Game.cxi"), program(TITLE)).unwrap();
        std::fs::write(&library, "{}").unwrap();
        crate::leftovers::add(&note, &place);

        let locked = std::os::windows::fs::OpenOptionsExt::share_mode(std::fs::OpenOptions::new().read(true), 0)
            .open(&library)
            .unwrap();
        assert!(!add_unpacked(&library, &note, &place));
        assert_eq!(crate::leftovers::noted(&note), [place.clone()], "tried again at the next start");
        drop(locked);
        assert!(add_unpacked(&library, &note, &place));
        assert_eq!(Library::load(&library).games()[0].path, place.join("Game.cxi"));
        assert!(!note.exists());

        // One that couldn't be used is never added, however little of it
        // could be deleted.
        crate::leftovers::add(&note, &place);
        let part = on_its_way_out(&note, &place);
        assert!(archive::is_partial(&part) && part.exists());
        assert_eq!(crate::leftovers::noted(&note), [part.clone()]);
        std::fs::rename(&part, &place).unwrap();
        crate::leftovers::forget(&note, &part);

        // A second copy of it, or a folder with no game in it, is only
        // forgotten.
        let (second, empty) = (dir.join("Game (2)"), dir.join("Empty"));
        std::fs::create_dir_all(&second).unwrap();
        std::fs::create_dir_all(&empty).unwrap();
        std::fs::write(second.join("Game.cxi"), program(TITLE)).unwrap();
        for folder in [&second, &empty, &dir.join("Gone")] {
            crate::leftovers::add(&note, folder);
            assert!(!add_unpacked(&library, &note, folder));
            assert!(!note.exists());
        }
        assert!(second.exists());
        assert_eq!(Library::load(&library).games().len(), 1);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The second Omoio here is this test's own program, started once more to
    /// run only this test, which then waits.
    #[test]
    fn a_second_omoio_leaves_the_game_the_first_one_unpacks() {
        const SECOND: &str = "OMOIO_TEST_SECOND";
        if std::env::var_os(SECOND).is_some() {
            std::thread::sleep(std::time::Duration::from_secs(30));
            return;
        }
        let dir = std::env::temp_dir().join(format!("omoio-second-{}", std::process::id()));
        let (note, part) = (dir.join("unpacking.txt"), dir.join("Game.omoio-part"));
        crate::leftovers::add(&note, &part);
        assert_eq!(left_unpacking(&note), [part.clone()], "left behind by an Omoio that is gone");
        let mut second = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "commands::importing::tests::a_second_omoio_leaves_the_game_the_first_one_unpacks"])
            .env(SECOND, "1")
            .stdout(std::process::Stdio::null())
            .spawn()
            .unwrap();
        let left = left_unpacking(&note);
        second.kill().unwrap();
        second.wait().unwrap();
        let _ = std::fs::remove_dir_all(&dir);
        assert!(left.is_empty());
    }

    #[test]
    fn a_game_found_again_keeps_the_id_everything_is_kept_under() {
        let image = |title_id: &str, title: &str, path: &str| Game {
            console: Console::WiiU,
            title: title.into(),
            ..game(title_id, Path::new(path))
        };
        let had = image("WUD0000000000001", "Skylanders Trap Team", "Q:\\gone\\Trap Team (Europe).wux");
        let other = image("WUD0000000000002", "Other", "Q:\\gone\\Other.wux");
        let library = [Game { update_version: Some("01.02".into()), ..had.clone() }, other.clone()];
        let renamed = image("WUD0000000000003", "Skylanders Trap Team", "Q:\\new\\tt.wux");
        let again = found_again(&library, &had.title_id, renamed.clone()).unwrap();
        assert_eq!((again.title_id.as_str(), again.path.as_path()), ("WUD0000000000001", renamed.path.as_path()));
        assert_eq!(again.update_version.as_deref(), Some("01.02"));
        assert_eq!(found_again(&library, &had.title_id, other), None, "another game of the library's");
        let swap_force = image("WUD0000000000004", "Skylanders SWAP Force", "Q:\\new\\sf.wux");
        assert_eq!(found_again(&library, &had.title_id, swap_force), None);
        assert_eq!(found_again(&[game("BLES00001", Path::new("Q:\\a"))], "BLES00001", game("BLES00002", Path::new("Q:\\b"))), None);
    }

    #[test]
    fn a_drives_own_trouble_is_never_called_a_damaged_archive() {
        use std::io::{Error, ErrorKind};
        let full = Error::from(ErrorKind::StorageFull);
        assert!(not_written(&full, Some(4096)).contains("is full"));
        assert!(not_written(&full, Some(50 << 30)).contains("too large"), "a FAT32 drive with room left");
        assert_eq!(not_written(&Error::from(ErrorKind::NotFound), None), NO_GAMES_FOLDER);
        assert!(not_written(&Error::from(ErrorKind::PermissionDenied), Some(1)).contains("Couldn't write"));
    }

    #[test]
    fn only_a_folder_omoio_was_unpacking_into_is_tidied_away() {
        assert!(archive::is_partial(Path::new("D:\\Games\\Game (2).omoio-part")));
        assert!(!archive::is_partial(Path::new("D:\\Games\\Game")));
        assert!(!archive::is_partial(Path::new("D:\\")));
    }
}
