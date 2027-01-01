//! A copy of a game's saves after every time it was played, taken by itself.
//!
//! The copies are ordinary ones (saves.rs) with a mark that they are
//! Omoio's, and only marked ones are ever removed for a newer one. The game
//! must be over and its emulator gone before one is taken: which games are
//! owed a copy is noted as they end, and either a thread of its own or the
//! next game's start, whichever has the turn first, takes them. It is noted
//! on disk too, from when a game's window comes: Omoio can end before the copy
//! is taken, as when Windows shuts down over a game, and the next Omoio then
//! takes it.

use crate::backends::{EmulatorBackend, SaveFolder};
use crate::core::files::{self, free_space};
use crate::core::library::Library;
use crate::saves::{self, Backup};
use std::collections::{BTreeMap, BTreeSet};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant, SystemTime};
use tauri::{AppHandle, Emitter, Manager};

/// How much Omoio keeps of its own. These numbers are Omoio's own judgement:
/// the largest save folder seen while this was written was about 660 KB on
/// the PS3 and 2 MB on the Wii U (23 December 2026), so ordinary games never
/// come near them.
struct Limits {
    /// Copies of one game.
    copies: usize,
    /// The days played whose last copy stays, however many came after it.
    days: usize,
    /// All of one game's together.
    together: u64,
    /// One copy.
    one: u64,
    /// What has to be free on the drive once a copy is made.
    leave_free: u64,
}

const LIMITS: Limits = Limits { copies: 10, days: 4, together: 1 << 30, one: 250 << 20, leave_free: 2 << 30 };

/// How long the thread waits for the emulator to be gone. Dolphin, asked to
/// close, can take eight seconds (`backends::close`).
const GONE_WITHIN: Duration = Duration::from_secs(10);

/// Before the one more try, when a save changed while it was copied.
const SETTLE: Duration = Duration::from_secs(2);

/// The games that ended and have no copy yet, by title id.
static OWED: Mutex<Vec<String>> = Mutex::new(Vec::new());

/// The thread taking them, for Omoio to wait on as it closes.
static TAKING: Mutex<Option<std::thread::JoinHandle<()>>> = Mutex::new(None);

/// Why a game's last copy wasn't taken, for the list of its copies. Only
/// for as long as Omoio is open: the next time it is played it is tried
/// again.
static NOT_TAKEN: Mutex<BTreeMap<String, Skip>> = Mutex::new(BTreeMap::new());

#[derive(Debug, Clone, Copy, PartialEq)]
enum Skip {
    /// Less would be left on the drive than `Limits::leave_free`.
    NoRoom,
    /// Larger than `Limits::one`.
    TooLarge,
}

fn locked<T>(what: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    what.lock().unwrap_or_else(PoisonError::into_inner)
}

fn wanted(app: &AppHandle) -> bool {
    let on = crate::commands::settings_path(app).map(|file| crate::core::settings::Settings::load(&file));
    // Without the settings it isn't known whether the player wants them.
    on.is_ok_and(|settings| settings.copy_saves_after_play && !settings.unopened)
}

/// The games played whose copy isn't taken yet, for the next Omoio.
fn owed_file(app: &AppHandle) -> Option<PathBuf> {
    Some(app.path().data_dir().ok()?.join("Omoio").join("saves-owed.json"))
}

/// Notes on disk that this game is being played, so its copy is taken even if
/// Omoio ends with it.
pub fn playing(app: &AppHandle, title_id: &str) {
    if let Some(file) = owed_file(app).filter(|_| wanted(app)) {
        let _ = files::change_list(&file, |owed| note(owed, title_id));
    }
}

/// Takes the copies the last Omoio ended without taking.
pub fn take_missed(app: &AppHandle) {
    let missed: Vec<String> = owed_file(app).and_then(|file| files::read_list(&file).ok()).unwrap_or_default();
    for title_id in missed {
        owe(app, &title_id);
    }
}

/// Puts the games noted on disk back among those owed a copy, for a game about
/// to start: one that outlived the last Omoio has only now been closed, and
/// its saves are to be copied before anything writes to them again.
pub fn recall(app: &AppHandle) {
    if let Some(file) = owed_file(app).filter(|_| wanted(app)) {
        note_all(&mut locked(&OWED), &file);
    }
}

fn note_all(owed: &mut Vec<String>, file: &Path) {
    for title_id in files::read_list::<Vec<String>>(file).unwrap_or_default() {
        note(owed, &title_id);
    }
}

/// Notes that this game was played and is over, and starts taking its copy.
pub fn owe(app: &AppHandle, title_id: &str) {
    if !wanted(app) {
        return;
    }
    note(&mut locked(&OWED), title_id);
    let app = app.clone();
    let before = locked(&TAKING).take();
    let taking = std::thread::spawn(move || {
        // One thread at a time, so waiting on the last waits on them all.
        if let Some(before) = before {
            let _ = before.join();
        }
        wait_until_gone(&app);
        crate::commands::take_owed_saves(&app);
    });
    *locked(&TAKING) = Some(taking);
}

/// Says whether it is new.
fn note(owed: &mut Vec<String>, title_id: &str) -> bool {
    let new = !owed.iter().any(|had| had == title_id);
    if new {
        owed.push(title_id.to_string());
    }
    new
}

/// Says whether it was there.
fn forget(owed: &mut Vec<String>, title_id: &str) -> bool {
    let before = owed.len();
    owed.retain(|had| had != title_id);
    owed.len() != before
}

/// Waits until every copy owed is taken.
pub fn finish() {
    let taking = locked(&TAKING).take();
    if let Some(taking) = taking {
        let _ = taking.join();
    }
}

/// Waits a while for the emulators of the games owed a copy to be gone.
fn wait_until_gone(app: &AppHandle) {
    let owed = locked(&OWED).clone();
    let backends: Vec<_> =
        owed.iter().filter_map(|id| Some(crate::commands::game_and_emulator(app, id).ok()?.0)).collect();
    let give_up = Instant::now() + GONE_WITHIN;
    while backends.iter().any(|backend| backend.is_running(app)) && Instant::now() < give_up {
        std::thread::sleep(Duration::from_millis(200));
    }
}

/// Whether a copy is owed to any game.
pub fn owed() -> bool {
    !locked(&OWED).is_empty()
}

/// Takes every copy owed. Only with the turn at saves held
/// (`commands::STARTING_OR_MOVING_SAVES`), so no game starts meanwhile.
/// `patient` tries a save that changed once more, which a game about to
/// start doesn't wait for.
pub fn take_owed(app: &AppHandle, patient: bool) {
    let done = |title_id: &str| {
        if let Some(file) = owed_file(app) {
            let _ = files::change_list(&file, |owed| forget(owed, title_id));
        }
    };
    for title_id in std::mem::take(&mut *locked(&OWED)) {
        let Ok((backend, game)) = crate::commands::game_and_emulator(app, &title_id) else {
            // Noted still when the list couldn't be opened, for the next Omoio.
            if crate::commands::library_path(app).is_ok_and(|file| Library::load(&file).lacks(&title_id)) {
                done(&title_id);
            } else {
                crate::omoio_log::line(&format!("no copy of the saves of {title_id}: the game list couldn't be opened"));
            }
            continue;
        };
        // One the player opened by itself counts as well: it could write at
        // any moment. It stays noted on disk, for the next Omoio.
        if backend.is_running(app) {
            crate::omoio_log::line(&format!("no copy of the saves of {title_id}: {} was still open", backend.name()));
            continue;
        }
        let Ok(backups) = saves::backups_dir(app, &title_id) else {
            continue;
        };
        let now = || backend.save_folders(app, &game);
        let mut taken = take(&now, &backups, free_space(&backups), &LIMITS);
        if patient && matches!(taken, Taken::Changed) {
            std::thread::sleep(SETTLE);
            taken = take(&now, &backups, free_space(&backups), &LIMITS);
        }
        settle(app, backend, &title_id, taken);
        write_down(app, backend, &game, "after it was played");
        done(&title_id);
    }
}

/// Keeps what came of a copy, in the log or for the list of copies.
fn settle(app: &AppHandle, backend: &dyn EmulatorBackend, title_id: &str, taken: Taken) {
    let log = |why: &str| crate::omoio_log::line(&format!("no copy of the saves of {title_id}: {why}"));
    let mut not_taken = locked(&NOT_TAKEN);
    not_taken.remove(title_id);
    match taken {
        Taken::Copied(_) => {
            let _ = app.emit("saves-copied", title_id);
        }
        Taken::Nothing | Taken::Same => {}
        Taken::Skipped(why) => {
            not_taken.insert(title_id.to_string(), why);
        }
        Taken::RoomUnknown => log("Windows didn't say how much room the drive has"),
        Taken::Changed => log(&format!("they changed while they were copied, after {} had closed", backend.name())),
        Taken::Failed(why) => log(&why),
    }
}

/// Why this game's last copy wasn't taken, for the list of its copies.
pub fn why_not(title_id: &str) -> Option<&'static str> {
    Some(match locked(&NOT_TAKEN).get(title_id)? {
        Skip::NoRoom => "The last copy wasn't made. The drive is almost full.",
        Skip::TooLarge => "These saves are too large to copy after every game. Back them up yourself.",
    })
}

#[derive(Debug, PartialEq)]
enum Taken {
    Copied(Backup),
    /// The game has no saves.
    Nothing,
    /// The newest copy holds the same.
    Same,
    Skipped(Skip),
    RoomUnknown,
    Changed,
    Failed(String),
}

/// Takes one copy of what `now` finds, and removes Omoio's own oldest ones
/// past the limits once it is in place.
fn take(now: &dyn Fn() -> Vec<SaveFolder>, backups: &Path, free: Option<u64>, limits: &Limits) -> Taken {
    saves::sweep(backups);
    let folders = now();
    let before = fingerprint(&folders);
    if folders.iter().all(|folder| folder.saves.is_empty()) {
        return Taken::Nothing;
    }
    let bytes: u64 = before.iter().map(|(_, bytes, _)| bytes).sum();
    if saves::list_in(backups).first().is_some_and(|newest| holds_the_same(&folders, &backups.join(newest.made.to_string()))) {
        return Taken::Same;
    }
    if bytes > limits.one {
        return Taken::Skipped(Skip::TooLarge);
    }
    match free {
        None => return Taken::RoomUnknown,
        Some(free) if free < bytes + limits.leave_free => return Taken::Skipped(Skip::NoRoom),
        Some(_) => {}
    }
    let changed = std::cell::Cell::new(false);
    let still_good = || {
        changed.set(fingerprint(&now()) != before);
        if changed.get() { Err("changed".to_string()) } else { Ok(()) }
    };
    match saves::take_as(&folders, backups, Some(saves::AUTOMATIC), &still_good) {
        Ok(copy) => {
            prune(backups, copy.made, limits);
            Taken::Copied(copy)
        }
        Err(_) if changed.get() => Taken::Changed,
        Err(why) => Taken::Failed(why),
    }
}

/// Removes Omoio's own copies past the limits, the oldest first, and never
/// `latest` or one of the player's. The last copy of a day is kept longer than
/// the others: a game whose save is lost begins as new and saves again, so ten
/// tries at it in one evening would push out every copy of what was lost
/// (Discord, cuetara, Giants on the Wii U, 30 December 2026).
fn prune(backups: &Path, latest: u64, limits: &Limits) {
    let copies: Vec<Backup> = saves::list_in(backups).into_iter().filter(|copy| copy.automatic).collect();
    let kept = stays(&copies, latest, limits, local_day);
    for copy in copies.iter().filter(|copy| !kept.contains(&copy.made)) {
        // Out of the list before it goes, so one removed only half is never
        // offered.
        let gone = saves::part_named(backups, copy.made);
        if files::move_folder(&backups.join(copy.made.to_string()), &gone).is_ok() {
            let _ = std::fs::remove_dir_all(&gone);
        }
    }
}

/// Which of `copies`, newest first, stay. The last ones of the latest days
/// have the room first, since a large save's tries of one evening would fill
/// it, and then the newest others. `day` is the day one was made on.
fn stays(copies: &[Backup], latest: u64, limits: &Limits, day: impl Fn(u64) -> u64) -> BTreeSet<u64> {
    let mut lasts: Vec<&Backup> = Vec::new();
    for copy in copies {
        if lasts.last().is_none_or(|last| day(last.made) != day(copy.made)) {
            lasts.push(copy);
        }
    }
    lasts.truncate(limits.days);
    let mut kept = BTreeSet::from([latest]);
    let mut together: u64 = copies.iter().filter(|copy| copy.made == latest).map(|copy| copy.bytes).sum();
    let newest = copies.iter().take(limits.copies).collect();
    for some in [lasts, newest] {
        for copy in some {
            if kept.contains(&copy.made) {
                continue;
            }
            // What is older than one there is no room for goes too.
            if together + copy.bytes > limits.together {
                break;
            }
            together += copy.bytes;
            kept.insert(copy.made);
        }
    }
    kept
}

/// The player's own day at `made`, counted from 1970: in California a day by
/// UTC changes in the afternoon, so an afternoon's play would count as two.
#[cfg(windows)]
fn local_day(made: u64) -> u64 {
    use windows::Win32::Foundation::{FILETIME, SYSTEMTIME};
    use windows::Win32::System::Time::{FileTimeToSystemTime, SystemTimeToFileTime, SystemTimeToTzSpecificLocalTime};
    /// From 1601, where Windows counts from.
    const TO_1970: u64 = 11_644_473_600;
    const A_SECOND: u64 = 10_000_000;
    let local = || -> windows::core::Result<u64> {
        let ticks = made.saturating_add(TO_1970).saturating_mul(A_SECOND);
        let mut time = FILETIME { dwLowDateTime: ticks as u32, dwHighDateTime: (ticks >> 32) as u32 };
        let (mut utc, mut here) = (SYSTEMTIME::default(), SYSTEMTIME::default());
        unsafe {
            FileTimeToSystemTime(&time, &mut utc)?;
            SystemTimeToTzSpecificLocalTime(None, &utc, &mut here)?;
            SystemTimeToFileTime(&here, &mut time)?;
        }
        let ticks = (u64::from(time.dwHighDateTime) << 32) | u64::from(time.dwLowDateTime);
        Ok((ticks / A_SECOND).saturating_sub(TO_1970))
    };
    local().unwrap_or(made) / 86_400
}

#[cfg(not(windows))]
fn local_day(made: u64) -> u64 {
    made.saturating_add_signed(crate::linux::ahead_of_utc(made as i64)) / 86_400
}

/// Writes down what saves a game has as it starts and once it is over. A
/// report of a game that began as new said nothing of whether its save was
/// gone, smaller or only not read.
pub fn write_down(app: &AppHandle, backend: &dyn EmulatorBackend, game: &crate::core::library::Game, when: &str) {
    if let Ok(backups) = saves::backups_dir(app, &game.title_id) {
        let saves = told(&backend.save_folders(app, game), &backups);
        crate::omoio_log::line(&format!("Saves of {} {when}: {saves}", game.title_id));
    }
}

fn told(folders: &[SaveFolder], backups: &Path) -> String {
    let count = |n: usize, one: &str, more: &str| if n == 1 { format!("1 {one}") } else { format!("{n} {more}") };
    let stamp = |at: SystemTime| {
        let since = at.duration_since(SystemTime::UNIX_EPOCH).unwrap_or_default();
        crate::omoio_log::stamp(since.as_millis() as u64)
    };
    let files = fingerprint(folders);
    let now = if files.is_empty() {
        "none".to_string()
    } else {
        // The accounts of a Wii U game, or a PS3 game's save folders.
        let names: Vec<_> = folders.iter().flat_map(|folder| &folder.saves).filter_map(|save| save.file_name()).collect();
        let listed = names.iter().take(6).map(|name| name.to_string_lossy()).collect::<Vec<_>>().join(", ");
        let bytes: u64 = files.iter().map(|(_, bytes, _)| bytes).sum();
        let last = files.iter().filter_map(|(_, _, written)| *written).max().map_or("unknown".to_string(), stamp);
        format!("{listed}: {}, {bytes} bytes, last written {last}", count(files.len(), "file", "files"))
    };
    let copies = saves::list_in(backups);
    match copies.first() {
        None => format!("{now}, and no copies kept"),
        Some(newest) => {
            let from = crate::omoio_log::stamp(newest.made * 1000);
            format!("{now}; {} kept, the newest from {from}", count(copies.len(), "copy", "copies"))
        }
    }
}

/// Every file of the saves with its size and when it was last written, in
/// order, to tell whether anything wrote to them meanwhile.
fn fingerprint(folders: &[SaveFolder]) -> Vec<(PathBuf, u64, Option<SystemTime>)> {
    let mut files: Vec<_> = folders
        .iter()
        .flat_map(|folder| &folder.saves)
        .flat_map(|save| files_in(save))
        .map(|file| {
            let held = std::fs::metadata(&file);
            let (bytes, written) = held.map(|held| (held.len(), held.modified().ok())).unwrap_or((0, None));
            (file, bytes, written)
        })
        .collect();
    files.sort();
    files
}

/// The file itself, or every one in a folder.
fn files_in(path: &Path) -> Vec<PathBuf> {
    if !path.is_dir() {
        return vec![path.to_path_buf()];
    }
    let entries = std::fs::read_dir(path).into_iter().flatten().flatten();
    entries.flat_map(|entry| files_in(&entry.path())).collect()
}

/// Whether the copy in `copy` holds these very saves, by name and byte for
/// byte.
fn holds_the_same(folders: &[SaveFolder], copy: &Path) -> bool {
    // Each file of the saves with the place it has in a copy (`saves::fill`).
    let ours: BTreeMap<PathBuf, PathBuf> = folders
        .iter()
        .flat_map(|folder| folder.saves.iter().map(move |save| (folder, save)))
        .flat_map(|(folder, save)| {
            let kept = copy.join(&folder.kept_as).join(save.file_name().unwrap_or_default());
            files_in(save).into_iter().filter_map(move |file| {
                let inside = file.strip_prefix(save).ok()?.to_path_buf();
                let place = if inside.as_os_str().is_empty() { kept.clone() } else { kept.join(inside) };
                Some((place, file))
            })
        })
        .collect();
    let mut kept = Vec::new();
    for part in std::fs::read_dir(copy).into_iter().flatten().flatten().map(|entry| entry.path()) {
        if part.is_dir() {
            kept.extend(files_in(&part));
        }
    }
    kept.len() == ours.len() && kept.iter().all(|file| ours.get(file).is_some_and(|own| same_bytes(file, own)))
}

fn same_bytes(one: &Path, other: &Path) -> bool {
    let (Ok(one), Ok(other)) = (std::fs::File::open(one), std::fs::File::open(other)) else {
        return false;
    };
    let length = |file: &std::fs::File| file.metadata().map(|held| held.len()).ok();
    if length(&one).is_none() || length(&one) != length(&other) {
        return false;
    }
    let (mut one, mut other) = (std::io::BufReader::new(one), std::io::BufReader::new(other));
    let (mut a, mut b) = (vec![0; 1 << 16], vec![0; 1 << 16]);
    loop {
        let Ok(count) = one.read(&mut a) else {
            return false;
        };
        if count == 0 {
            return true;
        }
        if other.read_exact(&mut b[..count]).is_err() || a[..count] != b[..count] {
            return false;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Tree(PathBuf);

    impl Tree {
        fn new(name: &str) -> Self {
            let root = std::env::temp_dir().join(format!("omoio-auto-saves-{}-{name}", std::process::id()));
            let _ = std::fs::remove_dir_all(&root);
            std::fs::create_dir_all(&root).unwrap();
            Tree(root)
        }

        fn file(&self, at: &str, bytes: &[u8]) {
            let path = self.0.join(at);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, bytes).unwrap();
        }

        fn backups(&self) -> PathBuf {
            self.0.join("backups")
        }

        /// The saves the game has: one folder and one file of a card.
        fn now(&self) -> Vec<SaveFolder> {
            let folder = |kept_as: &str, path: PathBuf, save: &str| SaveFolder {
                kept_as: kept_as.to_string(),
                saves: Some(path.join(save)).filter(|save| save.exists()).into_iter().collect(),
                path,
            };
            vec![
                folder("00000001", self.0.join("savedata"), "BLES01234"),
                folder("EUR", self.0.join("card"), "a.gci"),
            ]
        }

        fn take(&self, limits: &Limits) -> Taken {
            take(&|| self.now(), &self.backups(), Some(u64::MAX / 2), limits)
        }

        fn made(&self) -> Vec<(u64, bool)> {
            saves::list_in(&self.backups()).into_iter().map(|copy| (copy.made, copy.automatic)).collect()
        }
    }

    impl Drop for Tree {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn the_newest_ten_are_kept_and_the_players_own_stay() {
        let tree = Tree::new("ten");
        for own in [1, 5, 9] {
            tree.file(&format!("backups/{own}/00000001/BLES01234/DATA.BIN"), &[9; 40]);
        }
        let mut last = 0;
        for played in 0..12u8 {
            tree.file("savedata/BLES01234/DATA.BIN", &[played; 40]);
            let Taken::Copied(copy) = tree.take(&LIMITS) else { panic!("play {played}") };
            assert!(copy.automatic && copy.made > last);
            last = copy.made;
        }
        let made = tree.made();
        assert_eq!(made.iter().filter(|(_, automatic)| *automatic).count(), 10);
        assert_eq!(made[0].0, last, "the newest is never the one to go");
        let own: Vec<u64> = made.iter().filter(|(_, automatic)| !automatic).map(|(made, _)| *made).collect();
        assert_eq!(own, [9, 5, 1]);
        assert!(std::fs::read_dir(tree.backups()).unwrap().flatten().all(|e| !e.file_name().to_string_lossy().ends_with(".part")));
    }

    #[test]
    fn the_last_copy_of_an_earlier_day_outlives_an_evening_of_new_ones() {
        let tree = Tree::new("days");
        let few = Limits { copies: 2, days: 3, ..LIMITS };
        const DAY: u64 = 86_400;
        // Two copies on each of four days, long ago.
        for day in [100, 101, 102, 103] {
            for made in [day * DAY + 10, day * DAY + 20] {
                tree.file(&format!("backups/{made}/00000001/BLES01234/DATA.BIN"), b"old");
                tree.file(&format!("backups/{made}/omoio-automatic"), b"");
            }
        }
        for played in ["1", "2", "3", "4"] {
            tree.file("savedata/BLES01234/DATA.BIN", played.as_bytes());
            assert!(matches!(tree.take(&few), Taken::Copied(_)));
        }
        let made: Vec<u64> = tree.made().iter().map(|(made, _)| *made).collect();
        assert_eq!(made.len(), 4, "{made:?}");
        assert_eq!(made[2..], [103 * DAY + 20, 102 * DAY + 20]);
    }

    fn copy(made: u64, bytes: u64) -> Backup {
        Backup { made, bytes, saves: 1, automatic: true, replaced: false, brought: false }
    }

    #[test]
    fn earlier_days_have_the_room_before_an_evening_of_large_saves() {
        const DAY: u64 = 86_400;
        let utc = |made| made / DAY;
        // Ten tries tonight, and one copy on each of three days before.
        let large = |bytes: u64| -> Vec<Backup> {
            let tonight = (0..10).rev().map(|nth| copy(9 * DAY + nth, bytes));
            tonight.chain([8 * DAY, 7 * DAY, 6 * DAY].map(|made| copy(made, bytes))).collect()
        };
        let of = |bytes: u64| stays(&large(bytes), 9 * DAY + 9, &LIMITS, utc);
        let kept = of(105 << 20);
        assert_eq!(kept.len(), 9, "all there is room for");
        assert!([8 * DAY, 7 * DAY, 6 * DAY].iter().all(|made| kept.contains(made)));
        assert!(!kept.contains(&(9 * DAY)), "tonight's first makes way");

        // The days alone are too much: the oldest goes.
        let few = Limits { together: 3 << 20, ..LIMITS };
        assert_eq!(stays(&large(1 << 20), 9 * DAY + 9, &few, utc), BTreeSet::from([9 * DAY + 9, 8 * DAY, 7 * DAY]));
        let none = Limits { together: 0, ..LIMITS };
        assert_eq!(stays(&large(1), 9 * DAY + 9, &none, utc), BTreeSet::from([9 * DAY + 9]), "never the latest");
    }

    #[test]
    fn a_day_is_the_players_own() {
        const HOUR: u64 = 3_600;
        // From 14 to 18 in California, where it is midnight by UTC at 16.
        let days: Vec<Backup> = (101..=105u64).rev().flat_map(|day| [18, 15].map(|hour: u64| copy((day * 24 + hour + 8) * HOUR, 1))).collect();
        let one = Limits { copies: 1, ..LIMITS };
        let kept = stays(&days, days[0].made, &one, |made| (made - 8 * HOUR) / (24 * HOUR));
        assert_eq!(kept, (102..=105u64).map(|day| (day * 24 + 26) * HOUR).collect());

        // Whatever the zone is here, it is the same day or the one beside it.
        let noon = 20_000 * 24 * HOUR + 12 * HOUR;
        assert!((19_999..=20_001).contains(&local_day(noon)));
        assert_eq!(local_day(noon + 24 * HOUR), local_day(noon) + 1);
    }

    #[test]
    fn the_log_tells_a_save_from_none() {
        let tree = Tree::new("line");
        assert_eq!(told(&tree.now(), &tree.backups()), "none, and no copies kept");
        tree.file("savedata/BLES01234/DATA.BIN", b"level 20");
        tree.file("backups/1766912400/EUR/a.gci", b"mine");
        let line = told(&tree.now(), &tree.backups());
        assert!(line.starts_with("BLES01234: 1 file, 8 bytes, last written 20"), "{line}");
        assert!(line.ends_with("; 1 copy kept, the newest from 2025-12-28 09:00:00.000"), "{line}");
    }

    #[test]
    fn a_kept_one_is_the_players_and_outlives_the_rest() {
        let tree = Tree::new("kept");
        let few = Limits { copies: 2, ..LIMITS };
        tree.file("savedata/BLES01234/DATA.BIN", b"0");
        let Taken::Copied(first) = tree.take(&few) else { panic!() };
        std::fs::remove_file(tree.backups().join(first.made.to_string()).join("omoio-automatic")).unwrap();
        for played in ["1", "2", "3", "4"] {
            tree.file("savedata/BLES01234/DATA.BIN", played.as_bytes());
            assert!(matches!(tree.take(&few), Taken::Copied(_)));
        }
        let made = tree.made();
        assert_eq!(made.len(), 3);
        assert_eq!(made[2], (first.made, false));
    }

    #[test]
    fn unchanged_saves_are_not_copied_again() {
        let tree = Tree::new("same");
        tree.file("savedata/BLES01234/deep/DATA.BIN", b"level 20");
        tree.file("card/a.gci", b"card");
        assert!(matches!(tree.take(&LIMITS), Taken::Copied(_)));
        assert_eq!(tree.take(&LIMITS), Taken::Same);
        // Same length and another byte, one more file, and one fewer.
        tree.file("card/a.gci", b"cart");
        assert!(matches!(tree.take(&LIMITS), Taken::Copied(_)));
        tree.file("savedata/BLES01234/deep/MORE.BIN", b"");
        assert!(matches!(tree.take(&LIMITS), Taken::Copied(_)));
        std::fs::remove_file(tree.0.join("card/a.gci")).unwrap();
        assert!(matches!(tree.take(&LIMITS), Taken::Copied(_)));
        assert_eq!(tree.take(&LIMITS), Taken::Same);
    }

    #[test]
    fn a_copy_the_player_took_counts_as_the_newest() {
        let tree = Tree::new("same-own");
        tree.file("savedata/BLES01234/DATA.BIN", b"level 20");
        tree.file("backups/100/00000001/BLES01234/DATA.BIN", b"level 20");
        assert_eq!(tree.take(&LIMITS), Taken::Same);
    }

    #[test]
    fn a_save_that_changes_while_it_is_copied_leaves_no_copy() {
        let tree = Tree::new("changed");
        tree.file("savedata/BLES01234/DATA.BIN", b"level 20");
        let looks = std::cell::Cell::new(0);
        let now = || {
            looks.set(looks.get() + 1);
            // The second look is the one after the copy.
            if looks.get() == 2 {
                tree.file("savedata/BLES01234/DATA.BIN", b"level 21, longer");
            }
            tree.now()
        };
        assert_eq!(take(&now, &tree.backups(), Some(u64::MAX / 2), &LIMITS), Taken::Changed);
        assert_eq!(std::fs::read_dir(tree.backups()).unwrap().count(), 0);
        assert!(matches!(tree.take(&LIMITS), Taken::Copied(_)), "the next try has it");
    }

    #[test]
    fn a_full_drive_and_large_saves_are_left_alone_and_nothing_is_removed() {
        let tree = Tree::new("room");
        let few = Limits { copies: 1, days: 1, together: 10, one: 100, leave_free: 1000 };
        tree.file("savedata/BLES01234/DATA.BIN", &[1; 60]);
        tree.file("backups/7/EUR/a.gci", b"mine");
        tree.file("backups/8/EUR/a.gci", b"an old one");
        tree.file("backups/8/omoio-automatic", b"");
        let take = |free| take(&|| tree.now(), &tree.backups(), free, &few);
        assert_eq!(take(Some(1059)), Taken::Skipped(Skip::NoRoom));
        assert_eq!(take(None), Taken::RoomUnknown);
        assert_eq!(tree.made(), [(8, true), (7, false)]);
        tree.file("savedata/BLES01234/DATA.BIN", &[1; 101]);
        assert_eq!(take(Some(u64::MAX / 2)), Taken::Skipped(Skip::TooLarge));
        assert_eq!(tree.made(), [(8, true), (7, false)]);
        tree.file("savedata/BLES01234/DATA.BIN", &[1; 60]);
        assert!(matches!(take(Some(1060)), Taken::Copied(_)), "exactly enough");
    }

    #[test]
    fn together_only_omoios_own_go_and_never_the_newest() {
        let tree = Tree::new("together");
        let small = Limits { together: 100, ..LIMITS };
        tree.file("backups/7/00000001/BLES01234/DATA.BIN", &[7; 500]);
        for played in 0..4u8 {
            tree.file("savedata/BLES01234/DATA.BIN", &[played; 45]);
            assert!(matches!(tree.take(&small), Taken::Copied(_)));
        }
        assert_eq!(tree.made().iter().map(|(_, automatic)| *automatic).collect::<Vec<_>>(), [true, true, false]);
        // One larger than all of it together is still there.
        tree.file("savedata/BLES01234/DATA.BIN", &[9; 200]);
        assert!(matches!(tree.take(&small), Taken::Copied(_)));
        assert_eq!(tree.made().iter().map(|(_, automatic)| *automatic).collect::<Vec<_>>(), [true, false]);
    }

    #[test]
    fn what_was_left_half_made_is_swept_and_never_listed() {
        let tree = Tree::new("half");
        tree.file("backups/50.part/00000001/BLES01234/DATA.BIN", b"half");
        tree.file("backups/coming/00000001/BLES01234/DATA.BIN", b"being brought in");
        assert_eq!(tree.made(), []);
        assert_eq!(tree.take(&LIMITS), Taken::Nothing);
        assert!(!tree.backups().join("50.part").exists());
        assert!(tree.backups().join("coming").exists(), "somebody else's");
    }

    #[test]
    fn a_game_is_owed_one_copy_however_often_it_ended() {
        let mut owed = Vec::new();
        note(&mut owed, "BLES01234");
        note(&mut owed, "SSPP52");
        note(&mut owed, "BLES01234");
        assert_eq!(owed, ["BLES01234", "SSPP52"]);
    }

    /// Windows shut down over the second game, before its copy.
    #[test]
    fn a_game_omoio_ended_with_is_still_owed_its_copy() {
        let tree = Tree::new("owed");
        std::fs::create_dir_all(&tree.0).unwrap();
        let file = tree.0.join("saves-owed.json");
        for title_id in ["BLES01234", "SSPP52", "SSPP52"] {
            files::change_list(&file, |owed| note(owed, title_id)).unwrap();
        }
        files::change_list(&file, |owed| forget(owed, "BLES01234")).unwrap();
        // The next game's start takes it too, beside one that just ended.
        let mut owed = vec!["BLES01234".to_string()];
        note_all(&mut owed, &file);
        note_all(&mut owed, &file);
        assert_eq!(owed, ["BLES01234", "SSPP52"]);
    }
}
