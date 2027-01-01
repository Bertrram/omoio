//! Puts an update or add-ons the player has themselves in the emulator's
//! storage, where it looks for them, and takes them out again. Only copied:
//! what the emulator can't read as it is was refused before it came here.
//! The copy is a part (archive.rs) until it is whole, and noted while it is
//! there (leftovers.rs), so half an update is never played. The one it takes
//! the place of is noted too, in a list of its own, while it is moved aside:
//! should Omoio end before the new one is in, the next start puts it back.

use crate::archive::{self, Completed, Failure};
use crate::backends::{EmulatorBackend, Extra, ExtraKind};
use crate::commands::{self, InstallState};
use crate::core::files::{free_space, in_use, move_folder, move_folder_while};
use crate::core::library::{Game, Library};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};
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

const KEPT_OPEN: &str = "Another program, most likely a virus scanner, kept using the files, so nothing was added. The game is as it was. Import it again in a while.";
const NOT_PUT_BACK: &str = "Another program, most likely a virus scanner, kept using the files, so the game is without its old update or add-ons for now. Restart Omoio and they are put back.";

fn not_moved(why: std::io::Error) -> String {
    if !in_use(&why) {
        return not_added(&why.to_string());
    }
    crate::omoio_log::line(&format!("Import: an update or add-ons stayed in use: {why}"));
    KEPT_OPEN.to_string()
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
            commands::importing::size_text(needed, true),
            commands::importing::size_text(free, false)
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
        return Err(commands::importing::for_an_archive(crate::backends::SEVERAL_GAMES));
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
    let saves = tauri::async_runtime::block_on(commands::saves::back_up_saves(app.clone(), game.title_id.clone()));
    if let Err(why) = &saves {
        crate::omoio_log::line(&format!("couldn't back up the saves of {} before its update: {why}", game.title_id));
    }

    // Copying them can take a while, and doesn't look for a Cancel.
    not_cancelled(cancel)?;

    let (note, aside) = (commands::importing::unpacking_note(app)?, aside_note(app)?);
    let part = archive::partial(&place);
    let whole = archive::partial(&place.with_extension("new"));
    let parent = place.parent().ok_or_else(|| not_added("no folder to put it in"))?;
    std::fs::create_dir_all(parent).map_err(|why| not_added(&why.to_string()))?;
    // Any left by a run Omoio was closed in the middle of, once none of them
    // is one a game has lost its own to.
    {
        let _turn = commands::saves::nothing_starts();
        put_back(&note, &aside);
    }
    if crate::leftovers::noted(&aside).iter().any(|old| old.parent() == Some(parent)) {
        return Err(KEPT_OPEN.to_string());
    }
    archive::clear_partial(parent);
    for ours in [&part, &whole] {
        crate::leftovers::add(&note, ours);
    }
    let outcome = fill(&extra.root, &part, ours, cancel, &mut |done, total| {
        commands::importing::emit_import_progress(app, "copying", done, total)
    })
    .and_then(|()| {
        commands::importing::emit_import_progress(app, "identifying", 0, 0);
        let_go(&part, &whole, cancel, archive::PATIENCE)
    })
    .and_then(|()| {
        let _turn = commands::saves::nothing_starts();
        refuse_while_open(app, backend)?;
        not_cancelled(cancel)?;
        swap(&whole, &place, &note, &aside)
    });
    for ours in [&part, &whole] {
        crate::leftovers::remove(&note, ours);
    }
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

/// Waits until all of `part` is on the disk and no program, such as a virus
/// scanner, has a file in it open, and calls it `whole`. The one the game has
/// is in its place all the while, and is moved only once this one can follow.
fn let_go(part: &Path, whole: &Path, cancel: &AtomicBool, patience: Duration) -> Result<(), String> {
    let started = Instant::now();
    let stopped = || cancel.load(Ordering::Relaxed);
    let keep_trying = || !stopped() && started.elapsed() < patience;
    match on_disk(&archive::extended_length(part), &stopped, &keep_trying).and_then(|()| move_folder_while(part, whole, keep_trying)) {
        Ok(()) => Ok(()),
        Err(_) if stopped() => Err("cancelled".to_string()),
        Err(why) => Err(not_moved(why)),
    }
}

/// `saves::flush` for every file, one at a time, so a Cancel is heard.
fn on_disk(at: &Path, stopped: &dyn Fn() -> bool, keep_trying: &dyn Fn() -> bool) -> std::io::Result<()> {
    if at.is_dir() {
        return std::fs::read_dir(at)?.try_for_each(|entry| on_disk(&entry?.path(), stopped, keep_trying));
    }
    loop {
        if stopped() {
            return Err(std::io::ErrorKind::Interrupted.into());
        }
        match crate::saves::flush(at) {
            Err(why) if in_use(&why) && keep_trying() => std::thread::sleep(Duration::from_millis(100)),
            done => return done,
        }
    }
}

/// Where the ones moved aside are noted, apart from the parts, which are
/// deleted at a start.
fn aside_note(app: &AppHandle) -> Result<PathBuf, String> {
    Ok(commands::importing::unpacking_note(app)?.with_file_name("updates-aside.txt"))
}

/// What the one in `place` is called while a new one takes its place.
fn moved_aside(place: &Path) -> PathBuf {
    archive::partial(&place.with_extension("old"))
}

/// Gives the whole copy its place. The one there before is moved aside
/// first and put back should that fail, as Cemu does.
fn swap(whole: &Path, place: &Path, note: &Path, aside: &Path) -> Result<(), String> {
    let old = moved_aside(place);
    let had = place.exists();
    if had {
        crate::leftovers::add(aside, &old);
        if let Err(why) = move_folder(place, &old) {
            crate::leftovers::forget(aside, &old);
            return Err(not_moved(why));
        }
    }
    if let Err(why) = move_folder(whole, place) {
        if had {
            if let Err(why) = move_folder(&old, place) {
                crate::omoio_log::line(&format!("Import: couldn't put an update or add-ons back: {why}"));
                return Err(NOT_PUT_BACK.to_string());
            }
            crate::leftovers::forget(aside, &old);
        }
        return Err(not_moved(why));
    }
    if had {
        drop_old(&old, note, aside);
    }
    Ok(())
}

/// Deletes one whose place is taken. Under another name first: half deleted,
/// it must never be put back. Held by another program, it waits for the next
/// start.
fn drop_old(old: &Path, note: &Path, aside: &Path) {
    let going = archive::partial(old);
    crate::leftovers::add(note, &going);
    if move_folder(old, &going).is_ok() {
        crate::leftovers::forget(aside, old);
    }
    crate::leftovers::remove(note, &going);
}

/// Puts back what was moved aside for one that never came, and deletes what
/// one that did come took the place of. No swap may be under way.
fn put_back(note: &Path, aside: &Path) {
    for old in crate::leftovers::noted(aside) {
        // "10abcd00.old.omoio-part" is the one of "10abcd00".
        let place = old.with_extension("").with_extension("");
        if !old.exists() {
            // Forgets it, unless its drive isn't there.
            crate::leftovers::remove(aside, &old);
        } else if place.exists() {
            drop_old(&old, note, aside);
        } else if move_folder(&old, &place).is_ok() {
            crate::leftovers::forget(aside, &old);
            crate::omoio_log::line("Import: put back an update or add-ons that a new one never took the place of");
        }
    }
}

/// `put_back` as Omoio starts, before a game can.
pub fn put_back_left_aside(app: &AppHandle) {
    if let (Ok(note), Ok(aside)) = (commands::importing::unpacking_note(app), aside_note(app)) {
        let _turn = commands::saves::nothing_starts();
        put_back(&note, &aside);
    }
}

/// Whether a start has any of that to do: not while another Omoio runs, which
/// may be in the middle of it.
pub fn any_left_aside(app: &AppHandle) -> bool {
    aside_note(app).is_ok_and(|aside| aside.exists()) && crate::backends::processes::only_omoio()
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
    commands::saves::back_up_saves(app.clone(), title_id.clone()).await?;
    tauri::async_runtime::spawn_blocking(move || {
        let (backend, game) = commands::game_and_emulator(&app, &title_id)?;
        let note = commands::importing::unpacking_note(&app)?;
        let _turn = commands::saves::nothing_starts();
        refuse_while_open(&app, backend)?;
        let aside = aside_note(&app)?;
        put_back(&note, &aside);
        for extra in backend.extras(&app, &game) {
            // Left there, it would be put back once this one is gone.
            if crate::leftovers::noted(&aside).contains(&moved_aside(&extra.root)) {
                return Err("Another program is using these files. Close it, then try again.".to_string());
            }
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
        let (part, aside) = (archive::partial(&place), dir.join("aside.txt"));
        update(&from);
        write(&place.join("content/old.bin"), b"old");

        let mut seen = Vec::new();
        fill(&from, &part, false, &Arc::default(), &mut |done, total| seen.push((done, total))).unwrap();
        assert!(place.join("content/old.bin").is_file(), "the old one until the new one is whole");
        assert_eq!((seen.first(), seen.last()), (Some(&(0, 5007)), Some(&(5007, 5007))));
        let whole = archive::partial(&place.with_extension("new"));
        let_go(&part, &whole, &AtomicBool::new(false), Duration::ZERO).unwrap();
        swap(&whole, &place, &note, &aside).unwrap();
        assert_eq!(std::fs::read(place.join("content/deep/er/data.bin")).unwrap(), [7; 5000]);
        assert!(!place.join("content/old.bin").exists() && !place.join("notes.txt").exists());
        let there: Vec<_> = std::fs::read_dir(dir.join("title")).unwrap().flatten().map(|entry| entry.file_name()).collect();
        assert_eq!(there, ["10abcd00"], "no part is left");
        assert!(from.join("code/app.xml").is_file(), "the player's own stays");
        assert!(!note.exists() && !aside.exists());

        // One Omoio unpacked itself is moved.
        fill(&from, &part, true, &Arc::default(), &mut |_, _| panic!("nothing to copy")).unwrap();
        assert!(!from.exists() && part.join("code/app.xml").is_file());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn stopped_or_failed_the_old_one_is_as_it_was() {
        let dir = scratch("stopped");
        let (from, place, note) = (dir.join("Update"), dir.join("10abcd00"), dir.join("note.txt"));
        let (part, aside) = (archive::partial(&place), dir.join("aside.txt"));
        update(&from);
        write(&place.join("content/old.bin"), b"old");
        let cancel = Arc::new(AtomicBool::new(false));
        cancel.store(true, Ordering::Relaxed);
        assert_eq!(fill(&from, &part, false, &cancel, &mut |_, _| {}).unwrap_err(), "cancelled");
        assert_eq!(not_cancelled(&cancel).unwrap_err(), "cancelled");

        std::fs::remove_dir_all(&part).unwrap();
        assert!(swap(&part, &place, &note, &aside).is_err(), "nothing to put there");
        assert!(!note.exists() && !aside.exists());
        assert_eq!(std::fs::read(place.join("content/old.bin")).unwrap(), b"old");
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 2, "only the update and the old one");

        std::fs::remove_dir_all(from.join("meta")).unwrap();
        assert!(fill(&from, &part, false, &Arc::default(), &mut |_, _| {}).unwrap_err().starts_with("Couldn't add it"));
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn one_moved_aside_when_omoio_ended_is_put_back() {
        let dir = scratch("put-back");
        let (title, note, aside) = (dir.join("title"), dir.join("note.txt"), dir.join("aside.txt"));
        let (lost, taken) = (title.join("10abcd00"), title.join("10abcd01"));
        write(&moved_aside(&lost).join("content/old.bin"), b"old");
        write(&moved_aside(&taken).join("content/old.bin"), b"old");
        write(&taken.join("content/new.bin"), b"new");
        // One that was only about to be moved, and one on a drive that isn't there.
        let unplugged = ('D'..='Z').map(|letter| PathBuf::from(format!("{letter}:\\"))).find(|drive| !drive.exists()).unwrap();
        let away = moved_aside(&unplugged.join("10abcd02"));
        for old in [moved_aside(&lost), moved_aside(&taken), moved_aside(&title.join("10abcd03")), away.clone()] {
            crate::leftovers::add(&aside, &old);
        }

        put_back(&note, &aside);
        assert_eq!(crate::leftovers::noted(&aside), [away]);
        assert!(!note.exists());
        archive::clear_partial(&title);
        assert_eq!(std::fs::read(lost.join("content/old.bin")).unwrap(), b"old");
        assert!(taken.join("content/new.bin").is_file() && !taken.join("content/old.bin").exists());
        assert_eq!(std::fs::read_dir(&title).unwrap().count(), 2);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_copy_another_program_still_reads_is_waited_for() {
        let dir = scratch("held");
        let (part, whole) = (dir.join("10abcd00.omoio-part"), dir.join("10abcd00.new.omoio-part"));
        update(&part);
        let cancel = AtomicBool::new(false);
        let open = || std::fs::File::open(part.join("content/deep/er/data.bin")).unwrap();

        let held = open();
        assert_eq!(let_go(&part, &whole, &cancel, Duration::ZERO).unwrap_err(), KEPT_OPEN, "the drive isn't blamed");
        cancel.store(true, Ordering::Relaxed);
        assert_eq!(let_go(&part, &whole, &cancel, archive::PATIENCE).unwrap_err(), "cancelled");
        cancel.store(false, Ordering::Relaxed);
        let reader = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(400));
            drop(held);
        });
        let_go(&part, &whole, &cancel, archive::PATIENCE).unwrap();
        reader.join().unwrap();
        assert!(!part.exists() && whole.join("code/app.xml").is_file());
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
