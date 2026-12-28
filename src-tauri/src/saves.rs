//! Copies of a game's saved games, kept outside the emulator.
//!
//! Each emulator says where a game's saves sit in its storage
//! (`EmulatorBackend::save_folders`); taking, listing and putting back copies
//! is the same for all of them and lives here.
//!
//! Backups live in Omoio's own folder, not inside the emulator, so
//! reinstalling the emulator or clearing its storage does not take someone's
//! saves with it. One backup is a folder named for when it was taken,
//! holding a folder for each place the saves came from, by the name the
//! emulator keeps it under, and the saves in that as they were:
//! `saves/<title id>/<taken>/<kept as>/<save>`. RPCS3's backups have been
//! laid out that way from the start, with the RPCS3 user as the name.

use crate::backends::{EmulatorBackend, SaveFolder};
use crate::core::console::Console;
use crate::core::files::move_folder;
use crate::core::library::Game;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use tauri::{AppHandle, Manager};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Backup {
    /// Seconds since the epoch, as the session log names use.
    pub made: u64,
    pub bytes: u64,
    /// How many saves it holds, which is not always one: a game can keep
    /// several folders, or several files on a GameCube memory card.
    pub saves: usize,
    /// Omoio took it by itself after a game (auto_saves.rs) and may remove
    /// it. Every other copy is the player's and stays until they delete it.
    pub automatic: bool,
    /// What the game had saved when another copy was put in its place, kept
    /// so that can be undone.
    pub replaced: bool,
    /// It came from the emulator the player had before Omoio (bring_over.rs).
    pub brought: bool,
}

/// The empty file directly in a copy's folder that says Omoio took it by
/// itself. Saves lie in folders there, so nothing takes it for one, and a
/// copy without it is always the player's: every one made before Omoio took
/// any by itself, and any whose mark got lost.
pub(crate) const AUTOMATIC: &str = "omoio-automatic";

/// The same for a copy taken as another was put back.
const REPLACED: &str = "omoio-replaced";

/// The same for one brought over from the emulator the player had before.
pub(crate) const BROUGHT: &str = "omoio-brought";

pub(crate) fn backups_dir(app: &AppHandle, title_id: &str) -> Result<PathBuf, String> {
    let data = app.path().data_dir().map_err(|e| e.to_string())?;
    Ok(data.join("Omoio").join("saves").join(title_id))
}

fn now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

pub fn has_saves(app: &AppHandle, backend: &dyn EmulatorBackend, game: &Game) -> bool {
    backend.save_folders(app, game).iter().any(|folder| !folder.saves.is_empty())
}

/// Takes a copy of this game's saves. Returns `None` when there is nothing to
/// copy, which is not a failure: a game that has never been played has no
/// saves, and saying so is better than writing an empty backup.
pub fn back_up(app: &AppHandle, backend: &dyn EmulatorBackend, game: &Game) -> Result<Option<Backup>, String> {
    take(&backend.save_folders(app, game), &backups_dir(app, &game.title_id)?)
}

/// What we have kept for this game, newest first. Fails when the copies are
/// there and can't be read, which must never be taken for having none.
pub fn list(app: &AppHandle, title_id: &str) -> Result<Vec<Backup>, String> {
    readable(&backups_dir(app, title_id)?)
}

fn readable(backups: &Path) -> Result<Vec<Backup>, String> {
    match std::fs::read_dir(backups) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
            crate::omoio_log::line(&format!("couldn't read the copies of saves in {}: {e}", backups.display()));
            Err("Omoio couldn't read the copies it keeps of this game's saves. They haven't been deleted. Close other \
                 programs that may be using them, then try again."
                .to_string())
        }
        _ => Ok(list_in(backups)),
    }
}

/// Whether the game has saved anything, its copies, and what to say of them.
pub type Told = (bool, Vec<Backup>, Option<String>);

/// Copies that can be read are shown even when the game can't be looked up,
/// with why beside them. Whether it has saved anything isn't known then, so
/// it isn't said to have none.
pub fn told(has_saves: Result<bool, String>, copies: Vec<Backup>, not_taken: Option<&str>) -> Result<Told, String> {
    match has_saves {
        Ok(has_saves) => Ok((has_saves, copies, not_taken.map(str::to_string))),
        Err(why) if copies.is_empty() => Err(why),
        Err(why) => Ok((true, copies, Some(why))),
    }
}

/// Puts a backup back, replacing what the game has saved under the same
/// names, and what the emulator says is the same save under another name.
/// Saves the game made since that the backup doesn't hold are left.
///
/// The current saves are copied aside first. Restoring is the one action here
/// that destroys something, and doing it without a way back would make a
/// mis-click unrecoverable.
pub fn restore(app: &AppHandle, backend: &dyn EmulatorBackend, game: &Game, made: u64) -> Result<(), String> {
    restore_in(
        &free_note(&notes_dir(app)?),
        &backups_dir(app, &game.title_id)?,
        made,
        &backend.save_folders(app, game),
        &|kept_as| backend.save_folder(app, game, kept_as),
        &|kept, saved| backend.is_same_save(kept, saved),
        &|part, save| backend.is_save_of(game, part, save),
    )
}

/// Takes a copy of what the game has saved, then clears it, so the game begins
/// as new. The copy is the player's own, and putting it back is the way back.
/// `None` when there is nothing saved.
///
/// What goes is all of `save_folders` but a part another game in `library`
/// has too (`shares_saves`), which leaves a game as it was before its first
/// start, and every emulator makes the rest again by itself:
/// - RPCS3 makes a save's folder as the game saves (`savedata_op`,
///   Emu/Cell/Modules/cellSaveData.cpp).
/// - Cemu makes `user`, the accounts' folders and `meta` as the game asks for
///   its saves (`SAVEInit`, nn_save.cpp, and `_ACPCreateSaveDir`,
///   iosu_acp.cpp).
/// - Dolphin makes a Wii title's `data` at every start (`ESDevice::DIVerify`,
///   Core/IOS/ES/ES.cpp), and reads a GameCube card anew from the files in
///   its folder (GCMemcardDirectory.cpp).
/// - Azahar tells the game that its save isn't formatted or its extra data
///   isn't there, as on a first start, and makes them as the game asks
///   (archive_source_sd_savedata.cpp and archive_extsavedata.cpp).
///
/// All read on 25 December 2026, in the releases Omoio installs, or RPCS3's
/// newest.
pub fn start_over(app: &AppHandle, backend: &dyn EmulatorBackend, game: &Game, library: &[Game]) -> Result<Option<Backup>, String> {
    let (note, now) = (free_note(&notes_dir(app)?), backend.save_folders(app, game));
    start_over_in(&note, &backups_dir(app, &game.title_id)?, &now, backend.shares_saves(game, library))
}

/// `stays` is the part that is only copied.
fn start_over_in(note: &Path, backups: &Path, now: &[SaveFolder], stays: Option<&str>) -> Result<Option<Backup>, String> {
    let own = now.iter().filter(|folder| Some(folder.kept_as.as_str()) != stays);
    let out: Vec<PathBuf> = own.flat_map(|folder| folder.saves.clone()).collect();
    if out.is_empty() && !now.is_empty() {
        return Err("All that is left is shared with another of your games, so it stays.".into());
    }
    let Some(kept) = take(now, backups)? else {
        return Ok(None);
    };
    match move_all(note, Moving { copied: false, swaps: Vec::new(), out }, &|| Ok(())) {
        Ok(()) => Ok(Some(kept)),
        Err(true) => {
            Err("Couldn't clear this game's saves, so they were left as they were. Close the game, then try again.".into())
        }
        Err(false) => Err("Couldn't clear all of this game's saves. The saves you had are in the newest copy of this game.".into()),
    }
}

/// Where saves on their way in or out are noted (`Moving`).
pub(crate) fn notes_dir(app: &AppHandle) -> Result<PathBuf, String> {
    Ok(app.path().data_dir().map_err(|e| e.to_string())?.join("Omoio"))
}

const NOTE: &str = "moving-saves";

/// One that isn't taken: another may wait for a drive that is away.
fn free_note(dir: &Path) -> PathBuf {
    let named = |n: u32| dir.join(if n == 1 { format!("{NOTE}.json") } else { format!("{NOTE}-{n}.json") });
    (1..).map(named).find(|note| !note.exists()).unwrap_or_else(|| named(1))
}

/// Finishes every one noted in `dir`, and says why one couldn't be.
fn finish_all(dir: &Path) -> Result<(), String> {
    let is_note = |path: &PathBuf| {
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        name.starts_with(NOTE) && name.ends_with(".json")
    };
    let entries = std::fs::read_dir(dir).into_iter().flatten().flatten();
    let mut notes: Vec<PathBuf> = entries.map(|entry| entry.path()).filter(is_note).collect();
    notes.sort();
    notes.iter().map(|note| finish_in(note)).fold(Ok(()), Result::and)
}

/// Finishes putting saves in their place, or clearing them, when Omoio ended
/// in the middle of it. Asked before a game starts or a save is moved, so neither meets a
/// save that is half in its place. Saves on a drive that is away wait for
/// it, and hold no other game back meanwhile.
pub fn finish(app: &AppHandle) -> Result<(), String> {
    finish_all(&notes_dir(app)?).map_err(|why| {
        crate::omoio_log::line(&format!("couldn't finish putting saves back: {why}"));
        "Omoio was closed while it changed a game's saves, and another program keeps it from finishing. Close that \
         program, then try again."
            .to_string()
    })
}

pub fn forget(app: &AppHandle, title_id: &str, made: u64) -> Result<(), String> {
    let dir = backups_dir(app, title_id)?.join(made.to_string());
    if dir.is_dir() {
        std::fs::remove_dir_all(&dir).map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// Makes a copy Omoio took by itself the player's, so it is never removed
/// for a newer one.
pub fn keep(app: &AppHandle, title_id: &str, made: u64) -> Result<(), String> {
    keep_in(&backups_dir(app, title_id)?, made)
}

fn keep_in(backups: &Path, made: u64) -> Result<(), String> {
    match std::fs::remove_file(backups.join(made.to_string()).join(AUTOMATIC)) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e.to_string()),
        _ => Ok(()),
    }
}

/// The file beside the saves in a copy taken out of Omoio, saying which game
/// they are for.
const LABEL: &str = "omoio-saves.json";

/// Whose saves a copy taken out of Omoio holds.
#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
struct Label {
    console: Console,
    /// `EmulatorBackend::save_id`.
    game: String,
    title: String,
    made: u64,
    /// Every file of the saves as it was when they were taken out. A copy on
    /// a stick pulled too soon, or in a cloud folder still on its way, looks
    /// whole, and putting it back would take what it lacks out of the game.
    files: Vec<Held>,
}

/// One file of the saves in a copy.
#[derive(Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
struct Held {
    /// From the copy's folder, with `/` between the names.
    path: String,
    bytes: u64,
    sha256: String,
}

/// The files of the saves in a copy, in order. Only its folders hold saves:
/// what lies beside them is Omoio's.
fn held_in(copy: &Path) -> std::io::Result<Vec<Held>> {
    use sha2::{Digest, Sha256};
    let mut found = Vec::new();
    let mut folders = vec![(copy.to_path_buf(), String::new())];
    while let Some((folder, inside)) = folders.pop() {
        for entry in std::fs::read_dir(folder)? {
            let entry = entry?;
            let path = format!("{inside}{}", entry.file_name().to_string_lossy());
            let kind = entry.file_type()?;
            if kind.is_dir() {
                folders.push((entry.path(), format!("{path}/")));
            } else if kind.is_file() && !inside.is_empty() {
                // Saves are small enough to read whole.
                let bytes = std::fs::read(entry.path())?;
                let sha256 = Sha256::digest(&bytes).iter().map(|byte| format!("{byte:02x}")).collect();
                found.push(Held { path, bytes: bytes.len() as u64, sha256 });
            }
        }
    }
    found.sort();
    Ok(found)
}

/// Copies a backup into a folder of its own in `into`, a folder the user
/// picked, and says what that folder is called.
pub fn take_out(app: &AppHandle, backend: &dyn EmulatorBackend, game: &Game, made: u64, into: &Path) -> Result<String, String> {
    let label = Label {
        console: game.console,
        game: backend.save_id(app, game).ok_or(NO_ID)?,
        title: game.title.clone(),
        made,
        files: Vec::new(),
    };
    take_out_in(&backups_dir(app, &game.title_id)?, label, into)
}

/// Brings in a copy taken out of Omoio, here or on another PC, as one more
/// backup of this game. The game's saves are untouched until it is restored,
/// which copies them aside first.
pub fn bring_in(app: &AppHandle, backend: &dyn EmulatorBackend, game: &Game, from: &Path) -> Result<Backup, String> {
    let id = backend.save_id(app, game).ok_or(NO_ID)?;
    bring_in_from(from, &backups_dir(app, &game.title_id)?, game.console, &id, &|part, save| {
        backend.save_folder(app, game, part).is_some() && backend.is_save_of(game, part, save)
    })
}

const NO_ID: &str = "Omoio doesn't know this game's own id yet, which its saves go by. Start the game once, then try again.";

/// Fills in the files of `label` as it goes.
fn take_out_in(backups: &Path, mut label: Label, into: &Path) -> Result<String, String> {
    let from = backups.join(label.made.to_string());
    if !from.is_dir() {
        return Err("That copy isn't there any more.".into());
    }
    let day = crate::omoio_log::stamp(label.made.saturating_mul(1000));
    let name = format!("{} saves {}", crate::start_game::file_name(&label.title), day.split(' ').next().unwrap_or_default());
    let name = (1..)
        .map(|n| if n == 1 { name.clone() } else { format!("{name} ({n})") })
        .find(|name| !into.join(name).exists())
        .unwrap_or(name);
    let folder = into.join(name.trim());
    let copied = copy_whole(&from, &folder).and_then(|()| {
        // Taken out by the player, it is theirs from here on.
        for mark in [AUTOMATIC, REPLACED, BROUGHT] {
            let _ = std::fs::remove_file(folder.join(mark));
        }
        // Of the copy Omoio keeps, so a drive that wrote something else is
        // found out as the copy is brought in.
        label.files = held_in(&from).map_err(|e| e.to_string())?;
        let text = serde_json::to_string_pretty(&label).map_err(|e| e.to_string())?;
        std::fs::write(folder.join(LABEL), text).map_err(|e| e.to_string())
    });
    if let Err(why) = copied {
        // Made just now, so nothing of the user's is in it.
        let _ = std::fs::remove_dir_all(&folder);
        crate::omoio_log::line(&format!("couldn't copy saves out: {why}"));
        return Err("Couldn't copy the saves there. Check that the drive has room and can be written to.".into());
    }
    Ok(folder.file_name().unwrap_or_default().to_string_lossy().into_owned())
}

const NOT_WHOLE: &str = "Some files in that copy are missing or damaged, so nothing was brought in. Copy the whole folder \
     again from where you took it out, then try again.";

/// `belongs` says whether a save in a part, by the part's name, can be the
/// game's.
fn bring_in_from(
    from: &Path,
    backups: &Path,
    console: Console,
    id: &str,
    belongs: &dyn Fn(&str, &Path) -> bool,
) -> Result<Backup, String> {
    let label: Label = std::fs::read(from.join(LABEL)).ok().and_then(|text| serde_json::from_slice(&text).ok()).ok_or(
        "That folder doesn't say which game its saves are for. Pick a folder that Copy to a folder made.",
    )?;
    if label.console != console || !label.game.eq_ignore_ascii_case(id) {
        return Err(format!("Those saves are for {}. Bring them in on that game's page.", label.title));
    }
    let entries = |dir: &Path| -> Result<Vec<PathBuf>, String> {
        let found: Result<Vec<_>, _> = std::fs::read_dir(dir).map_err(|e| e.to_string())?.map(|e| e.map(|e| e.path())).collect();
        found.map_err(|e| e.to_string())
    };
    let parts: Vec<PathBuf> = entries(from)?.into_iter().filter(|path| path.is_dir()).collect();
    let mut saves = 0;
    for part in &parts {
        let kept_as = part.file_name().unwrap_or_default().to_string_lossy();
        for save in entries(part)? {
            if !belongs(&kept_as, &save) {
                return Err("Something in that folder isn't a save of this game, so nothing was brought in.".into());
            }
            saves += 1;
        }
    }
    if saves == 0 {
        return Err(if label.files.is_empty() { "There are no saves in that folder." } else { NOT_WHOLE }.into());
    }

    let mut made = label.made.min(now());
    while backups.join(made.to_string()).exists() {
        made += 1;
    }
    // Under a name `list` passes over until all of it is here.
    let coming = backups.join(COMING);
    let _ = std::fs::remove_dir_all(&coming);
    let brought = parts
        .iter()
        .try_for_each(|part| copy_whole(part, &coming.join(part.file_name().unwrap_or_default())))
        .and_then(|()| held_in(&coming).map_err(|e| e.to_string()));
    // A copy that stopped on the way says nothing about the files.
    let whole = brought.as_ref().map_or(true, |came| label.files.iter().all(|file| came.contains(file)));
    let kept = brought.and_then(|_| match whole {
        true => move_folder(&coming, &backups.join(made.to_string())).map_err(|e| e.to_string()),
        false => Err("files are missing or aren't as they were taken out".into()),
    });
    if let Err(why) = kept {
        let _ = std::fs::remove_dir_all(&coming);
        crate::omoio_log::line(&format!("couldn't bring saves in: {why}"));
        return Err(if whole {
            "Couldn't copy those saves in. Check that the drive is still there, then try again."
        } else {
            NOT_WHOLE
        }
        .into());
    }
    let (bytes, saves) = measure(&backups.join(made.to_string()));
    Ok(Backup { made, bytes, saves, automatic: false, replaced: false, brought: false })
}

/// Copies a folder and makes sure all of it came: `copy_tree` passes over
/// what it can't list.
fn copy_whole(from: &Path, to: &Path) -> Result<(), String> {
    copy_tree(from, to)?;
    if size(from) != size(to) {
        return Err("the copy came out another size".into());
    }
    Ok(())
}

/// Copies the saves in `folders` into a new backup among `backups`.
fn take(folders: &[SaveFolder], backups: &Path) -> Result<Option<Backup>, String> {
    take_marked(folders, backups, None)
}

fn take_marked(folders: &[SaveFolder], backups: &Path, mark: Option<&str>) -> Result<Option<Backup>, String> {
    if folders.iter().all(|folder| folder.saves.is_empty()) {
        return Ok(None);
    }
    take_as(folders, backups, mark, &|| Ok(())).map(Some).map_err(|_| COULDNT_COPY.to_string())
}

/// `take` for saves that are there, with `mark` beside them.
/// `still_good` is asked once every save is copied and can call it off.
pub(crate) fn take_as(
    folders: &[SaveFolder],
    backups: &Path,
    mark: Option<&str>,
    still_good: &dyn Fn() -> Result<(), String>,
) -> Result<Backup, String> {
    let made = next_name(backups, now());
    // Under a name `list_in` doesn't list until every save is in it, so a
    // copy cut short is never offered as a whole one.
    let part = part_named(backups, made);
    let _ = std::fs::remove_dir_all(&part);
    let filled = fill(folders, &part).and_then(|bytes| {
        still_good()?;
        // Another copy can be made of a save that is still there. One about
        // to be cleared or replaced has only this.
        if mark != Some(AUTOMATIC) {
            flush(&part).map_err(|e| e.to_string())?;
        }
        // In before the name, so a copy of Omoio's is never listed as the
        // player's.
        if let Some(mark) = mark {
            std::fs::write(part.join(mark), "").map_err(|e| e.to_string())?;
        }
        move_folder(&part, &backups.join(made.to_string())).map_err(|e| e.to_string())?;
        Ok(bytes)
    });
    match filled {
        Ok(bytes) => Ok(Backup {
            made,
            bytes,
            saves: folders.iter().map(|folder| folder.saves.len()).sum(),
            automatic: mark == Some(AUTOMATIC),
            replaced: mark == Some(REPLACED),
            brought: mark == Some(BROUGHT),
        }),
        Err(why) => {
            let _ = std::fs::remove_dir_all(&part);
            Err(why)
        }
    }
}

/// What a copy taken `now` is called: later than every one there is, so the
/// newest stays the newest on a PC whose clock was set back, and two in the
/// same second, as putting a backup back straight after taking one makes,
/// never share a folder.
fn next_name(backups: &Path, now: u64) -> u64 {
    list_in(backups).first().map_or(now, |newest| now.max(newest.made + 1))
}

/// Clears the copies that were being made or removed when Omoio ended, of
/// every game. Asked once as Omoio starts, before it makes any.
pub fn tidy(app: &AppHandle) {
    let Ok(data) = app.path().data_dir() else {
        return;
    };
    let _ = std::fs::remove_dir_all(data.join("Omoio").join(crate::bring_over::READ_OUT));
    for backups in std::fs::read_dir(data.join("Omoio").join("saves")).into_iter().flatten().flatten() {
        sweep(&backups.path());
        let _ = std::fs::remove_dir_all(backups.path().join(COMING));
    }
}

/// Clears one game's. Nobody else may be making one meanwhile.
pub(crate) fn sweep(backups: &Path) {
    let entries = std::fs::read_dir(backups).into_iter().flatten().flatten();
    for path in entries.map(|entry| entry.path()) {
        let name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
        if name.strip_suffix(".part").is_some_and(|made| made.parse::<u64>().is_ok()) {
            let _ = std::fs::remove_dir_all(&path);
        }
    }
}

/// What a copy is called while it is being brought in.
const COMING: &str = "coming";

/// What a copy is called while it is being made or removed.
pub(crate) fn part_named(backups: &Path, made: u64) -> PathBuf {
    backups.join(format!("{made}.part"))
}

const COULDNT_COPY: &str =
    "Couldn't copy the saves. Close the game, check that the drive isn't full, then try again.";

pub(crate) fn fill(folders: &[SaveFolder], into: &Path) -> Result<u64, String> {
    let mut bytes = 0;
    for folder in folders {
        for save in &folder.saves {
            let name = save.file_name().unwrap_or_default();
            bytes += copy(save, &into.join(&folder.kept_as).join(name))?;
        }
    }
    Ok(bytes)
}

pub(crate) fn list_in(backups: &Path) -> Vec<Backup> {
    let Ok(entries) = std::fs::read_dir(backups) else {
        return Vec::new();
    };

    let mut found: Vec<Backup> = entries
        .flatten()
        .filter(|e| e.path().is_dir())
        .filter_map(|e| {
            let made = e.file_name().to_string_lossy().parse().ok()?;
            let (bytes, saves) = measure(&e.path());
            let marked = |mark: &str| e.path().join(mark).is_file();
            Some(Backup {
                made,
                bytes,
                saves,
                automatic: marked(AUTOMATIC),
                replaced: marked(REPLACED),
                brought: marked(BROUGHT),
            })
        })
        .collect();
    found.sort_by(|a, b| b.made.cmp(&a.made));
    found
}

/// `now` is what the game has saved at the moment, `folder_for` where a
/// backup's part goes back, and `same` and `belongs` the emulator's
/// `is_same_save` and `is_save_of`.
pub(crate) fn restore_in(
    note: &Path,
    backups: &Path,
    made: u64,
    now: &[SaveFolder],
    folder_for: &dyn Fn(&str) -> Option<PathBuf>,
    same: &dyn Fn(&Path, &Path) -> bool,
    belongs: &dyn Fn(&str, &Path) -> bool,
) -> Result<(), String> {
    let from = backups.join(made.to_string());
    if !from.is_dir() {
        return Err("That copy isn't there any more.".into());
    }

    // Every part has to have somewhere to go before anything is touched, so
    // a backup is never put back only in part.
    let mut parts = Vec::new();
    for part in std::fs::read_dir(&from).map_err(|e| e.to_string())?.flatten() {
        if !part.path().is_dir() {
            continue;
        }
        let kept_as = part.file_name().to_string_lossy().into_owned();
        let folder = folder_for(&kept_as).ok_or("Omoio can't tell where this copy's saves go back.")?;
        parts.push((part.path(), kept_as, folder));
    }

    let mut swaps = Vec::new();
    for (part, kept_as, folder) in parts {
        let saved = now.iter().filter(|place| place.kept_as == kept_as).flat_map(|place| &place.saves);
        for save in std::fs::read_dir(&part).map_err(|e| e.to_string())? {
            let kept = save.map_err(|e| e.to_string())?.path();
            let target = folder.join(kept.file_name().unwrap_or_default());
            // The copy taken first holds only what the emulator says is this
            // game's, so nothing else may be replaced.
            if target.exists() && !saved.clone().any(|own| *own == target) && !belongs(&kept_as, &target) {
                let name = target.file_name().unwrap_or_default().to_string_lossy();
                return Err(format!(
                    "Another game has a save named {name} there already, so nothing was changed. Rename that one in \
                     the emulator's folder, then try again."
                ));
            }
            // The same save under another name would leave the emulator two
            // of it, and it would go on loading the one it has now.
            let mut replaced: Vec<PathBuf> = saved.clone().filter(|old| same(&kept, old)).cloned().collect();
            // Replaced whole, so a save that shrank does not keep stale files.
            replaced.push(target.clone());
            swaps.push(Swap { fresh: beside(&target, "omoio-part"), kept, target, replaced });
        }
    }
    take_marked(now, backups, Some(REPLACED))?;
    let undone = match swap_in(note, swaps, &|| Ok(())) {
        Ok(()) => return Ok(()),
        Err(undone) => undone,
    };
    Err(if undone {
        "Couldn't put this copy back, so your saves were left as they were. Close the game, check that the \
         drive isn't full, then try again."
    } else {
        "Couldn't put this copy back. The saves you had are in the newest copy of this game."
    }
    .to_string())
}

/// One save of a backup on its way back.
#[derive(Serialize, Deserialize)]
struct Swap {
    kept: PathBuf,
    /// Where it is copied first, beside `target`.
    fresh: PathBuf,
    target: PathBuf,
    /// What goes as it comes in.
    replaced: Vec<PathBuf>,
}

fn beside(save: &Path, ending: &str) -> PathBuf {
    let mut name = save.file_name().unwrap_or_default().to_os_string();
    name.push(".");
    name.push(ending);
    save.with_file_name(name)
}

/// A backup on its way back, noted on disk until it is there, so one that
/// Omoio ended in the middle of is finished later (`finish`). Saves on their
/// way out as a game starts over go the same way.
#[derive(Serialize, Deserialize)]
struct Moving {
    /// Whether every save is copied in beside its place. Until then nothing
    /// the game has was touched, and from then on nothing is missing for all
    /// of them to go in.
    copied: bool,
    swaps: Vec<Swap>,
    /// What goes with nothing in its place. All of it is in a copy.
    #[serde(default)]
    out: Vec<PathBuf>,
}

impl Moving {
    fn note(&mut self, note: &Path, copied: bool) -> Result<(), String> {
        self.copied = copied;
        let text = serde_json::to_vec(self).map_err(|e| e.to_string())?;
        crate::core::files::replace(note, text).map_err(|e| e.to_string())
    }

    fn copy_in(&self) -> Result<(), String> {
        self.swaps.iter().try_for_each(|swap| copy(&swap.kept, &swap.fresh).map(|_| ()))
    }

    fn drop_copies(&self) {
        for swap in &self.swaps {
            let _ = remove(&swap.fresh);
        }
    }

    /// Whether a save is neither in its place nor beside it, as when the
    /// drive it is on isn't there. Before the copies were all made one can be
    /// missing, so only their folder tells.
    fn is_away(&self) -> bool {
        self.swaps.iter().any(|swap| {
            let folder = swap.target.parent().is_some_and(Path::exists);
            !folder || (self.copied && !swap.fresh.exists() && !swap.target.exists())
        }) || self.out.iter().any(|old| !old.parent().is_some_and(Path::exists))
    }

    /// Takes away what an earlier time left aside, so from here on a save set
    /// aside is one of these and was moved already.
    fn clear_aside(&self) -> Result<(), String> {
        self.out.iter().map(|old| beside(old, ASIDE)).filter(|aside| aside.exists()).try_for_each(|aside| remove(&aside))
    }

    /// Moves the old saves out and the new ones in, giving each move to
    /// `moved`. A save that is in its place has no copy left.
    fn swap(&self, mut moved: impl FnMut(&Path, &Path)) -> std::io::Result<()> {
        let mut step = |from: &Path, to: &Path| -> std::io::Result<()> {
            move_folder(from, to)?;
            moved(from, to);
            Ok(())
        };
        for swap in self.swaps.iter().filter(|swap| swap.fresh.exists()) {
            for old in swap.replaced.iter().filter(|old| old.exists()) {
                let aside = beside(old, ASIDE);
                // From an earlier time, and in a backup.
                let _ = remove(&aside);
                step(old, &aside)?;
            }
            step(&swap.fresh, &swap.target)?;
        }
        for old in &self.out {
            let aside = beside(old, ASIDE);
            // One there again beside the one set aside was made since.
            if old.exists() && !aside.exists() {
                step(old, &aside)?;
            }
        }
        Ok(())
    }

    fn drop_old(&self) {
        for old in self.swaps.iter().flat_map(|swap| &swap.replaced).chain(&self.out) {
            let _ = remove(&beside(old, ASIDE));
        }
    }
}

/// What a save on its way out is called until the new one is in.
const ASIDE: &str = "omoio-old";

/// Puts a copy of each first path in place of what is at the second, all of
/// them or none, as a backup is put back: finished later when Omoio ends in
/// the middle of it. `still_good` is asked once every one is copied and can
/// call it off. `Err` says whether what was there is there again.
pub(crate) fn put_all_in(
    notes: &Path,
    saves: &[(PathBuf, PathBuf)],
    still_good: &dyn Fn() -> Result<(), String>,
) -> Result<(), bool> {
    for folder in saves.iter().filter_map(|(_, target)| target.parent()) {
        std::fs::create_dir_all(folder).map_err(|_| true)?;
    }
    let swap = |(kept, target): &(PathBuf, PathBuf)| Swap {
        kept: kept.clone(),
        fresh: beside(target, "omoio-part"),
        target: target.clone(),
        replaced: vec![target.clone()],
    };
    swap_in(&free_note(notes), saves.iter().map(swap).collect(), still_good)
}

/// Copies every save in beside its place before any the game has is
/// touched, then moves the old ones out and the new ones in. When something
/// fails, all of it is moved back; the error says whether that went well.
fn swap_in(note: &Path, swaps: Vec<Swap>, still_good: &dyn Fn() -> Result<(), String>) -> Result<(), bool> {
    move_all(note, Moving { copied: false, swaps, out: Vec::new() }, still_good)
}

fn move_all(note: &Path, mut moving: Moving, still_good: &dyn Fn() -> Result<(), String>) -> Result<(), bool> {
    if moving.note(note, false).is_err() {
        return Err(true);
    }
    moving.drop_copies();
    let mut moved: Vec<(PathBuf, PathBuf)> = Vec::new();
    let copied = moving
        .copy_in()
        .and_then(|()| still_good())
        .and_then(|()| moving.clear_aside())
        .and_then(|()| moving.note(note, true));
    let swapped = copied.and_then(|()| {
        moving.swap(|from, to| moved.push((from.to_path_buf(), to.to_path_buf()))).map_err(|e| e.to_string())
    });
    let done = match swapped {
        Ok(()) => {
            moving.drop_old();
            Ok(())
        }
        Err(_) => {
            let mut undone = true;
            for (from, to) in moved.iter().rev() {
                undone &= move_folder(to, from).is_ok();
            }
            // Before the copies go, or the ones still there would be taken
            // for the rest of a backup to put in.
            let _ = moving.note(note, false);
            moving.drop_copies();
            Err(undone)
        }
    };
    let _ = std::fs::remove_file(note);
    done
}

fn finish_in(note: &Path) -> Result<(), String> {
    let bytes = match std::fs::read(note) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(e.to_string()),
    };
    if let Ok(moving) = serde_json::from_slice::<Moving>(&bytes) {
        let away = moving.is_away();
        if moving.copied {
            moving.swap(|_, _| {}).map_err(|e| e.to_string())?;
            moving.drop_old();
        } else {
            moving.drop_copies();
        }
        // Moved nothing it couldn't see, and is asked again until the drive
        // is back.
        if away {
            crate::omoio_log::line("saves on their way in wait for the drive they are on");
            return Ok(());
        }
    }
    std::fs::remove_file(note).map_err(|e| e.to_string())
}

/// Copies a save, a file or a folder with everything under it, returning
/// the bytes copied.
fn copy(from: &Path, to: &Path) -> Result<u64, String> {
    if from.is_dir() {
        return copy_tree(from, to);
    }
    if let Some(parent) = to.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    std::fs::copy(from, to).map_err(|e| e.to_string())
}

fn copy_tree(from: &Path, to: &Path) -> Result<u64, String> {
    std::fs::create_dir_all(to).map_err(|e| e.to_string())?;
    let mut bytes = 0;

    for entry in std::fs::read_dir(from).map_err(|e| e.to_string())? {
        let entry = entry.map_err(|e| e.to_string())?;
        let target = to.join(entry.file_name());
        match entry.file_type() {
            Ok(kind) if kind.is_dir() => bytes += copy_tree(&entry.path(), &target)?,
            Ok(kind) if kind.is_file() => {
                bytes += std::fs::copy(entry.path(), &target).map_err(|e| e.to_string())?;
            }
            _ => {}
        }
    }
    Ok(bytes)
}

/// Waits until a file, or every one under a folder, is on the disk. Windows
/// can write what was moved or removed after a copy before the copy itself,
/// and a power cut between the two would leave neither.
pub(crate) fn flush(path: &Path) -> std::io::Result<()> {
    if path.is_dir() {
        return std::fs::read_dir(path)?.try_for_each(|entry| flush(&entry?.path()));
    }
    let as_it_was = std::fs::metadata(path)?.permissions();
    let locked = as_it_was.readonly();
    // One marked read-only came as it was, and can't be opened for this.
    if locked {
        let mut open = as_it_was.clone();
        open.set_readonly(false);
        std::fs::set_permissions(path, open)?;
    }
    std::fs::OpenOptions::new().write(true).open(path)?.sync_all()?;
    if locked {
        std::fs::set_permissions(path, as_it_was)?;
    }
    Ok(())
}

fn remove(path: &Path) -> Result<(), String> {
    let removed = if path.is_dir() { std::fs::remove_dir_all(path) } else { std::fs::remove_file(path) };
    removed.map_err(|e| e.to_string())
}

/// Size on disk and how many saves a backup holds.
fn measure(dir: &Path) -> (u64, usize) {
    let mut bytes = 0;
    let mut saves = 0;

    let Ok(parts) = std::fs::read_dir(dir) else {
        return (0, 0);
    };
    for part in parts.flatten() {
        let Ok(inside) = std::fs::read_dir(part.path()) else {
            continue;
        };
        for save in inside.flatten() {
            saves += 1;
            bytes += size(&save.path());
        }
    }
    (bytes, saves)
}

pub(crate) fn size(path: &Path) -> u64 {
    if path.is_file() {
        return std::fs::metadata(path).map(|m| m.len()).unwrap_or(0);
    }
    let mut total = 0;
    let mut stack = vec![path.to_path_buf()];
    while let Some(next) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&next) else {
            continue;
        };
        for entry in entries.flatten() {
            match entry.file_type() {
                Ok(kind) if kind.is_dir() => stack.push(entry.path()),
                Ok(kind) if kind.is_file() => {
                    total += entry.metadata().map(|m| m.len()).unwrap_or(0);
                }
                _ => {}
            }
        }
    }
    total
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Tree(PathBuf);

    impl Tree {
        fn new(name: &str) -> Self {
            let root = std::env::temp_dir()
                .join(format!("omoio-saves-{}-{name}", std::process::id()));
            let _ = std::fs::remove_dir_all(&root);
            std::fs::create_dir_all(&root).unwrap();
            Tree(root)
        }

        fn file(&self, at: &str, bytes: &[u8]) {
            let path = self.0.join(at);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, bytes).unwrap();
        }

        fn read(&self, at: &str) -> Vec<u8> {
            std::fs::read(self.0.join(at)).unwrap()
        }

        fn has(&self, at: &str) -> bool {
            self.0.join(at).exists()
        }

        fn folder(&self, kept_as: &str, at: &str, saves: &[&str]) -> SaveFolder {
            SaveFolder {
                kept_as: kept_as.to_string(),
                path: self.0.join(at),
                saves: saves.iter().map(|save| self.0.join(at).join(save)).collect(),
            }
        }
    }

    impl Drop for Tree {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn by_name(_: &Path, _: &Path) -> bool {
        false
    }

    #[test]
    fn several_saves_go_in_together_or_not_at_all() {
        let tree = Tree::new("all-in");
        tree.file("old/ONE/data", b"one");
        tree.file("old/TWO/data", b"two");
        tree.file("place/ONE/data", b"had");
        let at = |inside: &str| tree.0.join(inside);
        let both = [(at("old/ONE"), at("place/ONE")), (at("old/TWO"), at("place/TWO"))];
        let gone = [(at("old/ONE"), at("place/ONE")), (at("old/THREE"), at("place/THREE"))];
        assert_eq!(put_all_in(&tree.0, &both, &|| Err("changed".to_string())), Err(true));
        assert_eq!(put_all_in(&tree.0, &gone, &|| Ok(())), Err(true));
        assert_eq!(tree.read("place/ONE/data"), b"had");
        assert_eq!(std::fs::read_dir(at("place")).unwrap().count(), 1, "nothing is left beside it");

        assert_eq!(put_all_in(&tree.0, &both, &|| Ok(())), Ok(()));
        assert_eq!((tree.read("place/ONE/data"), tree.read("place/TWO/data")), (b"one".to_vec(), b"two".to_vec()));
        assert_eq!(std::fs::read_dir(at("place")).unwrap().count(), 2);
        assert_eq!(std::fs::read_dir(&tree.0).unwrap().count(), 2, "no note is left");
    }

    #[test]
    fn a_copy_brought_over_says_so() {
        let tree = Tree::new("brought");
        tree.file("saves/ONE/data", b"one");
        let folders = [tree.folder("user", "saves", &["ONE"])];
        let backups = tree.0.join("backups");
        let kept = take_as(&folders, &backups, Some(BROUGHT), &|| Ok(())).unwrap();
        assert!(kept.brought && list_in(&backups)[0].brought && !kept.automatic);
        assert_eq!(list_in(&backups)[0].saves, 1);
    }

    fn any(_: &str, _: &Path) -> bool {
        true
    }

    #[test]
    fn copies_that_cant_be_read_are_not_taken_for_none() {
        let tree = Tree::new("unread");
        assert_eq!(readable(&tree.0.join("never")), Ok(vec![]), "none were ever kept");
        tree.file("kept/100/00000001/SAVE/DATA.BIN", &[0; 8]);
        assert_eq!(readable(&tree.0.join("kept")).unwrap().len(), 1);
        // A file where the folder should be is one Windows won't list either.
        tree.file("broken", b"");
        assert!(readable(&tree.0.join("broken")).is_err());
    }

    #[test]
    fn copies_are_shown_when_the_game_cant_be_looked_up() {
        let copy = Backup { made: 100, bytes: 8, saves: 1, automatic: false, replaced: false, brought: false };
        let locked = || Err("Couldn't open the game list.".to_string());
        let why = Some("Couldn't open the game list.".to_string());
        assert_eq!(told(locked(), vec![copy.clone()], None), Ok((true, vec![copy.clone()], why)));
        assert!(told(locked(), vec![], None).is_err(), "no copies is not no saves");
        let no_room = Some("No room.".to_string());
        assert_eq!(told(Ok(false), vec![copy.clone()], Some("No room.")), Ok((false, vec![copy], no_room)));
    }

    #[test]
    fn copies_a_whole_save_folder() {
        let tree = Tree::new("copy");
        tree.file("from/PARAM.SFO", &[0; 100]);
        tree.file("from/deep/inner/DATA.BIN", &[0; 250]);

        let bytes = copy(&tree.0.join("from"), &tree.0.join("to")).unwrap();

        assert_eq!(bytes, 350);
        assert!(tree.has("to/PARAM.SFO"));
        assert!(tree.has("to/deep/inner/DATA.BIN"));
    }

    #[test]
    fn a_copy_that_fails_half_way_isnt_kept_as_a_backup() {
        let tree = Tree::new("half");
        tree.file("saves/one/DATA.BIN", &[1; 10]);
        let backups = tree.0.join("backups");
        let folders = [tree.folder("00000001", "saves", &["one", "gone"])];
        assert!(take(&folders, &backups).is_err());
        assert!(list_in(&backups).is_empty());
    }

    #[test]
    fn measures_a_backup_by_its_saves() {
        // The shape a backup is written in: <kept as>/<save>, a save being a
        // folder (RPCS3) or a file (a GameCube memory card's).
        let tree = Tree::new("measure");
        tree.file("00000001/BCES00141/DATA.BIN", &[0; 400]);
        tree.file("00000001/BCES00141-AUTO/DATA.BIN", &[0; 600]);
        tree.file("EUR/01-GALP-SuperSmashBros.gci", &[0; 64]);

        let (bytes, saves) = measure(&tree.0);
        assert_eq!(bytes, 1064);
        assert_eq!(saves, 3, "each save counts, not each place");
    }

    #[test]
    fn an_empty_backup_measures_as_nothing() {
        let tree = Tree::new("empty");
        assert_eq!(measure(&tree.0), (0, 0));
        assert_eq!(size(&tree.0.join("no-such-folder")), 0);
    }

    #[test]
    fn a_backup_keeps_each_save_under_the_name_of_its_place() {
        let tree = Tree::new("take");
        tree.file("hdd/home/00000001/savedata/BLES01234/DATA.BIN", &[1; 300]);
        tree.file("hdd/home/00000001/savedata/BLES01234-AUTO/DATA.BIN", &[2; 200]);
        tree.file("card/EUR/Card A/01-GALP-x.gci", &[3; 64]);
        let folders = [
            tree.folder("00000001", "hdd/home/00000001/savedata", &["BLES01234", "BLES01234-AUTO"]),
            tree.folder("EUR", "card/EUR/Card A", &["01-GALP-x.gci"]),
        ];

        let backups = tree.0.join("backups");
        let made = take(&folders, &backups).unwrap().unwrap();

        assert_eq!((made.bytes, made.saves), (564, 3));
        let kept = backups.join(made.made.to_string());
        assert!(kept.join("00000001/BLES01234/DATA.BIN").is_file());
        assert!(kept.join("00000001/BLES01234-AUTO/DATA.BIN").is_file());
        assert!(kept.join("EUR/01-GALP-x.gci").is_file());
        assert_eq!(list_in(&backups), [made]);
    }

    #[test]
    fn nothing_to_copy_takes_no_backup() {
        let tree = Tree::new("nothing");
        let backups = tree.0.join("backups");
        assert_eq!(take(&[], &backups).unwrap(), None);
        assert_eq!(take(&[tree.folder("EUR", "card", &[])], &backups).unwrap(), None);
        assert!(!backups.exists());
    }

    #[test]
    fn two_backups_in_one_second_are_kept_apart() {
        let tree = Tree::new("same-second");
        tree.file("saves/data/one", &[1; 10]);
        let folders = [tree.folder("00010000", "saves", &["data"])];
        let backups = tree.0.join("backups");

        let first = take(&folders, &backups).unwrap().unwrap();
        let second = take(&folders, &backups).unwrap().unwrap();

        assert_ne!(first.made, second.made);
        assert_eq!(list_in(&backups).len(), 2);
    }

    #[test]
    fn putting_back_replaces_saves_of_the_same_name_and_leaves_the_rest() {
        let tree = Tree::new("restore");
        let savedata = "home/00000001/savedata";
        tree.file("backups/100/00000001/BLES01234/DATA.BIN", b"old");
        tree.file(&format!("{savedata}/BLES01234/DATA.BIN"), b"new and longer");
        tree.file(&format!("{savedata}/BLES01234/EXTRA.BIN"), b"stale");
        tree.file(&format!("{savedata}/BLES01234-AUTO/DATA.BIN"), b"made since");
        let now = [tree.folder("00000001", savedata, &["BLES01234", "BLES01234-AUTO"])];
        let home = tree.0.join(savedata);

        restore_in(&tree.0.join("note.json"), &tree.0.join("backups"), 100, &now, &|_| Some(home.clone()), &by_name, &any).unwrap();

        assert_eq!(tree.read(&format!("{savedata}/BLES01234/DATA.BIN")), b"old");
        assert!(!tree.has(&format!("{savedata}/BLES01234/EXTRA.BIN")), "replaced whole");
        assert_eq!(tree.read(&format!("{savedata}/BLES01234-AUTO/DATA.BIN")), b"made since");
        // What was there went into a backup of its own first.
        let backups = list_in(&tree.0.join("backups"));
        assert_eq!(backups.len(), 2);
        assert_eq!(backups[0].saves, 2);
    }

    #[test]
    fn putting_back_takes_out_the_same_save_under_another_name() {
        let tree = Tree::new("restore-same");
        tree.file("backups/100/EUR/zelda.gci", b"kept");
        tree.file("card/01-GZLP-zelda.gci", b"now");
        tree.file("card/01-GALP-other.gci", b"another save");
        let now = [tree.folder("EUR", "card", &["01-GZLP-zelda.gci"])];
        let card = tree.0.join("card");
        let same = |kept: &Path, saved: &Path| {
            kept.ends_with("zelda.gci") && saved.ends_with("01-GZLP-zelda.gci")
        };

        restore_in(&tree.0.join("note.json"), &tree.0.join("backups"), 100, &now, &|_| Some(card.clone()), &same, &any).unwrap();

        assert_eq!(tree.read("card/zelda.gci"), b"kept");
        assert!(!tree.has("card/01-GZLP-zelda.gci"));
        assert_eq!(tree.read("card/01-GALP-other.gci"), b"another save");
    }

    #[test]
    fn putting_back_never_takes_another_games_save_of_the_same_name() {
        let tree = Tree::new("restore-anothers");
        tree.file("backups/100/EUR/a.gci", b"mine, kept");
        tree.file("backups/100/EUR/save.gci", b"mine, kept too");
        tree.file("card/a.gci", b"mine, now");
        tree.file("card/save.gci", b"another game's");
        let now = [tree.folder("EUR", "card", &["a.gci"])];
        let card = tree.0.join("card");
        let mine = |_: &str, save: &Path| std::fs::read(save).unwrap().starts_with(b"mine");
        let restore = || restore_in(&tree.0.join("note.json"), &tree.0.join("backups"), 100, &now, &|_| Some(card.clone()), &by_name, &mine);

        assert!(restore().unwrap_err().contains("save.gci"));
        assert_eq!(tree.read("card/save.gci"), b"another game's");
        assert_eq!(tree.read("card/a.gci"), b"mine, now");
        assert_eq!(list_in(&tree.0.join("backups")).len(), 1, "nothing was begun");
        std::fs::rename(card.join("save.gci"), card.join("other.gci")).unwrap();
        restore().unwrap();
        assert_eq!(tree.read("card/save.gci"), b"mine, kept too");
        assert_eq!(tree.read("card/other.gci"), b"another game's");
    }

    #[test]
    fn a_backup_goes_back_where_nothing_is_saved_any_more() {
        let tree = Tree::new("restore-empty");
        tree.file("backups/100/00010000/data/banner.bin", b"banner");
        let title = tree.0.join("nand/title/00010000/53535050");

        restore_in(&tree.0.join("note.json"), &tree.0.join("backups"), 100, &[], &|_| Some(title.clone()), &by_name, &any).unwrap();

        assert_eq!(tree.read("nand/title/00010000/53535050/data/banner.bin"), b"banner");
        assert_eq!(list_in(&tree.0.join("backups")).len(), 1, "nothing to copy aside");
    }

    #[test]
    fn a_backup_with_a_part_that_has_nowhere_to_go_changes_nothing() {
        let tree = Tree::new("restore-nowhere");
        tree.file("backups/100/EUR/a.gci", b"a");
        tree.file("backups/100/XYZ/b.gci", b"b");
        tree.file("card/a.gci", b"now");
        let now = [tree.folder("EUR", "card", &["a.gci"])];
        let card = tree.0.join("card");
        let folder_for = |kept_as: &str| (kept_as == "EUR").then(|| card.clone());

        assert!(restore_in(&tree.0.join("note.json"), &tree.0.join("backups"), 100, &now, &folder_for, &by_name, &any).is_err());
        assert_eq!(tree.read("card/a.gci"), b"now");
    }

    /// A backup taken out and what `bring_in_from` makes of it elsewhere.
    fn taken_out(tree: &Tree) -> PathBuf {
        tree.file("backups/100/00000001/BLES01234/DATA.BIN", b"level 20");
        tree.file("backups/100/00000001/BLES01234-AUTO/deep/DATA.BIN", b"auto");
        let label = Label { console: Console::Ps3, game: "BLES01234".into(), title: "Spyro: A Game".into(), made: 100, files: Vec::new() };
        std::fs::create_dir_all(tree.0.join("usb")).unwrap();
        let name = take_out_in(&tree.0.join("backups"), label, &tree.0.join("usb")).unwrap();
        assert_eq!(name, "Spyro A Game saves 1970-01-01");
        tree.0.join("usb").join(name)
    }

    fn mine(part: &str, save: &Path) -> bool {
        part == "00000001" && crate::backends::rpcs3::saves::is_save_of("BLES01234", save)
    }

    #[test]
    fn a_copy_taken_out_comes_back_in_as_a_backup() {
        let tree = Tree::new("out-and-in");
        let out = taken_out(&tree);
        let other_pc = tree.0.join("other");

        let brought = bring_in_from(&out, &other_pc, Console::Ps3, "BLES01234", &mine).unwrap();

        assert_eq!(brought, Backup { made: 100, bytes: 12, saves: 2, automatic: false, replaced: false, brought: false });
        assert_eq!(list_in(&other_pc), [brought]);
        assert_eq!(tree.read("other/100/00000001/BLES01234/DATA.BIN"), b"level 20");
        assert_eq!(tree.read("other/100/00000001/BLES01234-AUTO/deep/DATA.BIN"), b"auto");
        assert!(!tree.has("other/100/omoio-saves.json") && !tree.has("other/coming"));
        // Beside the ones already there, never over them, and out again
        // under a name of its own.
        assert_eq!(bring_in_from(&out, &other_pc, Console::Ps3, "BLES01234", &mine).unwrap().made, 101);
        let label = Label { console: Console::Ps3, game: "BLES01234".into(), title: "Spyro: A Game".into(), made: 100, files: Vec::new() };
        let again = take_out_in(&tree.0.join("backups"), label, &tree.0.join("usb")).unwrap();
        assert_eq!(again, "Spyro A Game saves 1970-01-01 (2)");
    }

    #[test]
    fn a_copy_with_a_file_missing_or_changed_is_not_brought_in() {
        let bring = |tree: &Tree, out: &Path| bring_in_from(out, &tree.0.join("other"), Console::Ps3, "BLES01234", &mine);
        let spoil: [(&str, fn(&Path)); 5] = [
            ("a file", |out| std::fs::remove_file(out.join("00000001/BLES01234-AUTO/deep/DATA.BIN")).unwrap()),
            ("a whole save", |out| std::fs::remove_dir_all(out.join("00000001/BLES01234")).unwrap()),
            ("every save", |out| std::fs::remove_dir_all(out.join("00000001")).unwrap()),
            ("cut short", |out| std::fs::write(out.join("00000001/BLES01234/DATA.BIN"), b"level").unwrap()),
            // As long as it was, as a cloud folder's stand-in is.
            ("other bytes", |out| std::fs::write(out.join("00000001/BLES01234/DATA.BIN"), [0; 8]).unwrap()),
        ];
        for (what, spoil) in spoil {
            let tree = Tree::new("not-whole");
            let out = taken_out(&tree);
            spoil(&out);
            assert_eq!(bring(&tree, &out), Err(NOT_WHOLE.to_string()), "{what}");
            assert!(list_in(&tree.0.join("other")).is_empty() && !tree.has("other/coming"), "{what}");
        }
        // Something Windows or a cloud service left beside them is no harm.
        let tree = Tree::new("more-than-whole");
        let out = taken_out(&tree);
        std::fs::write(out.join("desktop.ini"), b"").unwrap();
        std::fs::write(out.join("00000001/BLES01234/Thumbs.db"), b"").unwrap();
        assert!(bring(&tree, &out).is_ok());
    }

    #[test]
    fn what_a_restore_replaced_can_be_told_from_the_other_copies() {
        let tree = Tree::new("replaced");
        tree.file("backups/100/EUR/a.gci", b"old");
        tree.file("card/a.gci", b"now");
        let now = [tree.folder("EUR", "card", &["a.gci"])];
        let (card, backups) = (tree.0.join("card"), tree.0.join("backups"));
        restore_in(&tree.0.join("note.json"), &backups, 100, &now, &|_| Some(card.clone()), &by_name, &any).unwrap();
        assert_eq!(list_in(&backups).iter().map(|copy| copy.replaced).collect::<Vec<_>>(), [true, false]);
        assert_eq!(std::fs::read_dir(&card).unwrap().count(), 1, "the mark isn't among the saves");
    }

    #[test]
    fn saves_that_arent_this_games_are_not_brought_in() {
        let tree = Tree::new("not-mine");
        let out = taken_out(&tree);
        let into = tree.0.join("other");
        let bring = |from: &Path, console, id: &str| bring_in_from(from, &into, console, id, &mine).unwrap_err();

        assert!(bring(&out, Console::Ps3, "BLES09999").contains("Spyro: A Game"));
        assert!(bring(&out, Console::Wii, "BLES01234").contains("Spyro: A Game"));
        assert!(bring(&tree.0.join("backups/100"), Console::Ps3, "BLES01234").contains("doesn't say which game"));
        // Labelled for this game with another's save in it.
        std::fs::create_dir_all(out.join("00000001/BLES09999")).unwrap();
        assert!(bring(&out, Console::Ps3, "BLES01234").contains("isn't a save of this game"));
        assert!(!into.exists(), "nothing was written");
    }

    #[cfg(windows)]
    /// Opened with no sharing, as an emulator holds a file it writes, so
    /// copying and moving it fail.
    fn hold(path: PathBuf) -> std::fs::File {
        use std::os::windows::fs::OpenOptionsExt;
        std::fs::OpenOptions::new().read(true).share_mode(0).open(path).unwrap()
    }

    #[cfg(windows)]
    #[test]
    fn a_backup_that_fails_part_way_is_not_listed() {
        let tree = Tree::new("part-way");
        tree.file("savedata/BLES01234/A.BIN", b"a");
        tree.file("savedata/BLES01234/B.BIN", b"b");
        let folders = [tree.folder("00000001", "savedata", &["BLES01234"])];
        let backups = tree.0.join("backups");

        let held = hold(tree.0.join("savedata/BLES01234/B.BIN"));
        assert_eq!(take(&folders, &backups).unwrap_err(), COULDNT_COPY);
        drop(held);

        assert_eq!(list_in(&backups), []);
        assert_eq!(std::fs::read_dir(&backups).unwrap().count(), 0, "and nothing of it is left");
        // One left by Omoio being closed half way isn't offered either.
        tree.file("backups/100.part/00000001/BLES01234/A.BIN", b"a");
        assert_eq!(list_in(&backups), []);
        assert_eq!(take(&folders, &backups).unwrap().unwrap().saves, 1);
    }

    #[cfg(windows)]
    #[test]
    fn a_backup_that_cant_be_copied_back_leaves_the_saves_as_they_were() {
        let tree = Tree::new("restore-fails");
        tree.file("backups/100/00000001/ONE/DATA.BIN", b"old one");
        tree.file("backups/100/00000001/TWO/DATA.BIN", b"old two");
        tree.file("savedata/ONE/DATA.BIN", b"now one");
        tree.file("savedata/TWO/DATA.BIN", b"now two");
        let now = [tree.folder("00000001", "savedata", &["ONE", "TWO"])];
        let home = tree.0.join("savedata");

        let held = hold(tree.0.join("backups/100/00000001/TWO/DATA.BIN"));
        assert!(restore_in(&tree.0.join("note.json"), &tree.0.join("backups"), 100, &now, &|_| Some(home.clone()), &by_name, &any).is_err());
        drop(held);

        assert_eq!(tree.read("savedata/ONE/DATA.BIN"), b"now one");
        assert_eq!(tree.read("savedata/TWO/DATA.BIN"), b"now two");
        assert_eq!(std::fs::read_dir(&home).unwrap().count(), 2, "nothing is left beside them");
    }

    #[cfg(windows)]
    #[test]
    fn a_save_that_cant_be_moved_out_puts_the_others_back() {
        let tree = Tree::new("restore-held");
        tree.file("backup/ONE/DATA.BIN", b"old one");
        tree.file("backup/TWO/DATA.BIN", b"old two");
        tree.file("savedata/ONE/DATA.BIN", b"now one");
        tree.file("savedata/TWO/DATA.BIN", b"now two");
        let swap = |name: &str| {
            let target = tree.0.join("savedata").join(name);
            Swap {
                kept: tree.0.join("backup").join(name),
                fresh: beside(&target, "omoio-part"),
                replaced: vec![target.clone()],
                target,
            }
        };

        let held = hold(tree.0.join("savedata/TWO/DATA.BIN"));
        assert_eq!(swap_in(&tree.0.join("note.json"), vec![swap("ONE"), swap("TWO")], &|| Ok(())), Err(true));
        drop(held);

        assert!(!tree.has("note.json"), "nothing is left to finish");
        assert_eq!(tree.read("savedata/ONE/DATA.BIN"), b"now one");
        assert_eq!(tree.read("savedata/TWO/DATA.BIN"), b"now two");
        assert_eq!(std::fs::read_dir(tree.0.join("savedata")).unwrap().count(), 2);
    }

    /// Omoio ended after each step in turn, as an update or a power cut can
    /// end it: whatever was done by then, the next start ends with the
    /// backup's saves in place, or the game's own before any was touched.
    #[test]
    fn a_backup_omoio_ended_in_the_middle_of_is_finished_later() {
        for steps in 0..=5 {
            let tree = Tree::new(&format!("restore-ended-{steps}"));
            let note = tree.0.join("note.json");
            tree.file("backup/ONE/DATA.BIN", b"old one");
            tree.file("backup/TWO/DATA.BIN", b"old two");
            tree.file("savedata/ONE/DATA.BIN", b"now one");
            tree.file("savedata/TWO/DATA.BIN", b"now two");
            let home = tree.0.join("savedata");
            let swaps = ["ONE", "TWO"].map(|name| {
                let target = home.join(name);
                Swap {
                    kept: tree.0.join("backup").join(name),
                    fresh: beside(&target, "omoio-part"),
                    replaced: vec![target.clone()],
                    target,
                }
            });
            let mut moving = Moving { copied: false, swaps: swaps.into(), out: Vec::new() };
            moving.note(&note, false).unwrap();
            moving.copy_in().unwrap();
            if steps > 0 {
                moving.note(&note, true).unwrap();
            }
            let moves = ["ONE", "TWO"].iter().flat_map(|name| {
                let save = home.join(name);
                [(save.clone(), beside(&save, ASIDE)), (beside(&save, "omoio-part"), save)]
            });
            for (from, to) in moves.take(steps.max(1) - 1) {
                std::fs::rename(from, to).unwrap();
            }

            finish_in(&note).unwrap();

            let expected: [&[u8]; 2] = if steps > 0 { [b"old one", b"old two"] } else { [b"now one", b"now two"] };
            assert_eq!(tree.read("savedata/ONE/DATA.BIN"), expected[0], "{steps}");
            assert_eq!(tree.read("savedata/TWO/DATA.BIN"), expected[1], "{steps}");
            assert_eq!(std::fs::read_dir(&home).unwrap().count(), 2, "nothing is left beside them");
            assert!(!note.exists());
            finish_in(&note).unwrap();
        }
    }

    /// The drive with the saves, or a folder on the way to them, is gone at
    /// the next start, at each point Omoio could have ended.
    #[test]
    fn saves_on_a_drive_that_is_away_are_finished_once_it_is_back() {
        for (copied, moved_out) in [(false, false), (true, false), (true, true)] {
            let tree = Tree::new(&format!("restore-away-{copied}-{moved_out}"));
            let notes = tree.0.join("Omoio");
            let target = tree.0.join("drive/mlc/save/ONE");
            tree.file("backup/ONE/DATA.BIN", b"old one");
            tree.file("drive/mlc/save/ONE/DATA.BIN", b"now one");
            let swap = Swap {
                kept: tree.0.join("backup/ONE"),
                fresh: beside(&target, "omoio-part"),
                replaced: vec![target.clone()],
                target: target.clone(),
            };
            let mut moving = Moving { copied, swaps: vec![swap], out: Vec::new() };
            moving.note(&free_note(&notes), copied).unwrap();
            moving.copy_in().unwrap();
            if moved_out {
                std::fs::rename(&target, beside(&target, ASIDE)).unwrap();
            }
            std::fs::rename(tree.0.join("drive"), tree.0.join("unplugged")).unwrap();

            finish_all(&notes).unwrap();

            assert!(tree.has("Omoio/moving-saves.json"), "kept until the drive is back");
            assert_eq!(free_note(&notes), notes.join("moving-saves-2.json"), "another restore keeps a note of its own");
            assert!(!tree.has("drive"), "nothing is made in its place");
            std::fs::rename(tree.0.join("unplugged"), tree.0.join("drive")).unwrap();
            finish_all(&notes).unwrap();

            let expected: &[u8] = if copied { b"old one" } else { b"now one" };
            assert_eq!(tree.read("drive/mlc/save/ONE/DATA.BIN"), expected);
            assert_eq!(std::fs::read_dir(tree.0.join("drive/mlc/save")).unwrap().count(), 1, "nothing is left beside it");
            assert!(!tree.has("Omoio/moving-saves.json"));
        }
    }

    /// Another drive under the same letter: the folders are there, the save
    /// and its copy are not.
    #[test]
    fn a_save_that_isnt_where_it_was_left_isnt_taken_for_finished() {
        let tree = Tree::new("restore-other-drive");
        let note = tree.0.join("moving-saves.json");
        let target = tree.0.join("drive/ONE");
        std::fs::create_dir_all(tree.0.join("drive")).unwrap();
        let swap = Swap {
            kept: tree.0.join("backup/ONE"),
            fresh: beside(&target, "omoio-part"),
            replaced: vec![target.clone()],
            target,
        };
        Moving { copied: true, swaps: vec![swap], out: Vec::new() }.note(&note, true).unwrap();
        finish_in(&note).unwrap();
        assert!(note.exists());
    }

    #[cfg(windows)]
    #[test]
    fn a_backup_that_cant_be_finished_yet_is_tried_again() {
        let tree = Tree::new("restore-ended-held");
        let note = tree.0.join("note.json");
        tree.file("savedata/ONE/DATA.BIN", b"now one");
        tree.file("savedata/ONE.omoio-part/DATA.BIN", b"old one");
        let target = tree.0.join("savedata").join("ONE");
        let swap = Swap {
            kept: tree.0.join("backup").join("ONE"),
            fresh: beside(&target, "omoio-part"),
            replaced: vec![target.clone()],
            target,
        };
        Moving { copied: false, swaps: vec![swap], out: Vec::new() }.note(&note, true).unwrap();

        let held = hold(tree.0.join("savedata/ONE/DATA.BIN"));
        assert!(finish_in(&note).is_err());
        assert_eq!(tree.read("savedata/ONE.omoio-part/DATA.BIN"), b"old one");
        drop(held);
        finish_in(&note).unwrap();
        assert_eq!(tree.read("savedata/ONE/DATA.BIN"), b"old one");
    }

    #[test]
    fn starting_over_clears_the_games_saves_and_the_copy_brings_them_back() {
        let tree = Tree::new("over");
        let (note, backups, home) = (tree.0.join("note.json"), tree.0.join("backups"), tree.0.join("savedata"));
        assert_eq!(start_over_in(&note, &backups, &[], None), Ok(None), "nothing saved yet");
        tree.file("savedata/ONE/DATA.BIN", b"level 20");
        tree.file("savedata/ONE-AUTO/deep/DATA.BIN", b"auto");
        tree.file("savedata/OTHER/DATA.BIN", b"another game's");
        // From a time that couldn't be tidied up after.
        tree.file("savedata/ONE.omoio-old/DATA.BIN", b"stale");
        let now = [tree.folder("00000001", "savedata", &["ONE", "ONE-AUTO"])];

        let kept = start_over_in(&note, &backups, &now, None).unwrap().unwrap();

        assert_eq!((kept.saves, kept.automatic), (2, false), "Omoio never removes it by itself");
        assert_eq!(std::fs::read_dir(&home).unwrap().count(), 1);
        assert_eq!(tree.read("savedata/OTHER/DATA.BIN"), b"another game's");
        assert!(!note.exists());
        restore_in(&note, &backups, kept.made, &[], &|_| Some(home.clone()), &by_name, &any).unwrap();
        assert_eq!(tree.read("savedata/ONE/DATA.BIN"), b"level 20");
        assert_eq!(tree.read("savedata/ONE-AUTO/deep/DATA.BIN"), b"auto");
    }

    #[test]
    fn starting_over_leaves_what_another_game_shares_but_copies_it() {
        let tree = Tree::new("over-shared");
        let (note, backups) = (tree.0.join("note.json"), tree.0.join("backups"));
        tree.file("title/data/save.bin", b"level 20");
        tree.file("extdata/000002a5/photo", b"both games'");
        let own = tree.folder("save", "title", &["data"]);
        let shared = tree.folder("extra data", "extdata", &["000002a5"]);

        let kept = start_over_in(&note, &backups, &[own, shared.clone()], Some("extra data")).unwrap().unwrap();

        assert_eq!(kept.saves, 2);
        assert!(!tree.has("title/data"));
        assert_eq!(tree.read("extdata/000002a5/photo"), b"both games'");
        assert!(start_over_in(&note, &backups, &[shared], Some("extra data")).unwrap_err().contains("shared"));
        assert_eq!(list_in(&backups).len(), 1, "nothing to clear makes no copy");
    }

    #[test]
    fn a_copy_of_a_read_only_save_is_flushed_and_stays_read_only() {
        let tree = Tree::new("flush");
        tree.file("savedata/ONE/deep/DATA.BIN", b"level 20");
        let file = tree.0.join("savedata/ONE/deep/DATA.BIN");
        let mut locked = std::fs::metadata(&file).unwrap().permissions();
        locked.set_readonly(true);
        std::fs::set_permissions(&file, locked).unwrap();
        let kept = take(&[tree.folder("00000001", "savedata", &["ONE"])], &tree.0.join("backups")).unwrap().unwrap();
        let copy = tree.0.join(format!("backups/{}/00000001/ONE/deep/DATA.BIN", kept.made));
        assert_eq!(std::fs::read(&copy).unwrap(), b"level 20");
        for file in [copy, file] {
            let mut open = std::fs::metadata(&file).unwrap().permissions();
            assert!(open.readonly());
            // So the test can clear up after itself.
            open.set_readonly(false);
            std::fs::set_permissions(&file, open).unwrap();
        }
    }

    #[cfg(windows)]
    #[test]
    fn starting_over_changes_nothing_when_a_save_cant_be_copied_or_moved() {
        use std::os::windows::fs::OpenOptionsExt;
        const SHARED_FOR_READING: u32 = 1;
        // Held closed it can't be copied. Held open for reading it can, and
        // still not moved.
        for (share, copies) in [(0, 0), (SHARED_FOR_READING, 1)] {
            let tree = Tree::new(&format!("over-held-{share}"));
            tree.file("savedata/ONE/DATA.BIN", b"now one");
            tree.file("savedata/TWO/DATA.BIN", b"now two");
            let now = [tree.folder("00000001", "savedata", &["ONE", "TWO"])];
            let two = tree.0.join("savedata/TWO/DATA.BIN");
            let held = std::fs::OpenOptions::new().read(true).share_mode(share).open(two).unwrap();

            assert!(start_over_in(&tree.0.join("note.json"), &tree.0.join("backups"), &now, None).is_err());
            drop(held);

            assert_eq!(list_in(&tree.0.join("backups")).len(), copies);
            assert_eq!(tree.read("savedata/ONE/DATA.BIN"), b"now one");
            assert_eq!(tree.read("savedata/TWO/DATA.BIN"), b"now two");
            assert_eq!(std::fs::read_dir(tree.0.join("savedata")).unwrap().count(), 2);
            assert!(!tree.has("note.json"));
        }
    }

    /// Omoio ended before the note was whole, after it, and after each move.
    #[test]
    fn starting_over_that_omoio_ended_in_the_middle_of_is_finished_later() {
        for steps in 0..=3 {
            let tree = Tree::new(&format!("over-ended-{steps}"));
            let (note, home) = (tree.0.join("note.json"), tree.0.join("savedata"));
            tree.file("savedata/ONE/DATA.BIN", b"now one");
            tree.file("savedata/TWO/DATA.BIN", b"now two");
            let out = vec![home.join("ONE"), home.join("TWO")];
            Moving { copied: false, swaps: Vec::new(), out: out.clone() }.note(&note, steps > 0).unwrap();
            for old in out.iter().take(steps.max(1) - 1) {
                std::fs::rename(old, beside(old, ASIDE)).unwrap();
            }

            finish_in(&note).unwrap();

            assert_eq!(std::fs::read_dir(&home).unwrap().count(), if steps > 0 { 0 } else { 2 }, "{steps}");
            assert!(!note.exists());
        }
        // The game saved anew before Omoio could finish.
        let tree = Tree::new("over-ended-anew");
        let (note, save) = (tree.0.join("note.json"), tree.0.join("savedata").join("ONE"));
        tree.file("savedata/ONE.omoio-old/DATA.BIN", b"old");
        tree.file("savedata/ONE/DATA.BIN", b"new");
        Moving { copied: false, swaps: Vec::new(), out: vec![save.clone()] }.note(&note, true).unwrap();
        finish_in(&note).unwrap();
        assert_eq!(tree.read("savedata/ONE/DATA.BIN"), b"new");
        assert!(!beside(&save, ASIDE).exists());
    }

    #[test]
    fn a_clock_set_back_leaves_the_newest_copy_the_newest() {
        let tree = Tree::new("clock");
        assert_eq!(next_name(&tree.0, 500), 500);
        tree.file("900/EUR/a.gci", b"a");
        tree.file("950.part/EUR/a.gci", b"a");
        assert_eq!(next_name(&tree.0, 500), 901);
        assert_eq!(next_name(&tree.0, 900), 901);
        assert_eq!(next_name(&tree.0, 2000), 2000);
    }

    #[test]
    fn omoios_mark_is_never_a_save_and_never_leaves() {
        let tree = Tree::new("mark");
        tree.file("backups/100/00000001/BLES01234/DATA.BIN", b"level 20");
        tree.file("backups/100/omoio-automatic", b"");
        let backups = tree.0.join("backups");
        assert_eq!(list_in(&backups), [Backup { made: 100, bytes: 8, saves: 1, automatic: true, replaced: false, brought: false }]);

        // Put back, it isn't among the saves.
        let home = tree.0.join("savedata");
        restore_in(&tree.0.join("note.json"), &backups, 100, &[], &|_| Some(home.clone()), &by_name, &any).unwrap();
        assert_eq!(std::fs::read_dir(&home).unwrap().count(), 1);

        // Taken out and brought in again, the copy is the player's.
        std::fs::create_dir_all(tree.0.join("usb")).unwrap();
        let label = Label { console: Console::Ps3, game: "BLES01234".into(), title: "Spyro".into(), made: 100, files: Vec::new() };
        let out = tree.0.join("usb").join(take_out_in(&backups, label, &tree.0.join("usb")).unwrap());
        assert!(!out.join(AUTOMATIC).exists());
        assert!(!bring_in_from(&out, &tree.0.join("other"), Console::Ps3, "BLES01234", &mine).unwrap().automatic);

        // Kept, it is too.
        keep_in(&backups, 100).unwrap();
        assert!(!list_in(&backups)[0].automatic);
        keep_in(&backups, 100).unwrap();
        keep_in(&backups, 999).unwrap();
    }

    #[test]
    fn a_backup_that_is_gone_is_said_so() {
        let tree = Tree::new("restore-gone");
        let err = restore_in(&tree.0.join("note.json"), &tree.0.join("backups"), 100, &[], &|_| None, &by_name, &any).unwrap_err();
        assert_eq!(err, "That copy isn't there any more.");
    }
}
