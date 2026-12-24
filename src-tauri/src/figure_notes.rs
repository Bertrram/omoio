//! What Omoio keeps of the player's saved Skylanders figures by their files'
//! names, all of it together, so a figure that is renamed, started over or
//! deleted takes it along: which character it is, when it was used and in
//! which game, whether it is a favourite, and its earlier copies. Omoio only
//! moves, renames and copies the files. The emulator makes every figure.

use crate::commands::{note_portal, running_emulator};
use crate::coop::away;
use crate::core::figure_data;
use crate::core::figure_notes::{Notes, Pair, Portal};
use crate::core::figures::{self, Character, Kind};
use crate::core::files::{change_list, move_without_replacing, read_list};
use crate::core::settings::Settings;
use crate::portal_menu::{self, back_up_into, copies_in, data_dir, move_backups, saved, Numbers};
use crate::session::Session;
use serde::Serialize;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex, MutexGuard, PoisonError};
use std::time::Instant;
use tauri::{AppHandle, Manager};

static PORTAL: LazyLock<Mutex<Portal>> = LazyLock::new(Mutex::default);

fn portal() -> MutexGuard<'static, Portal> {
    PORTAL.lock().unwrap_or_else(PoisonError::into_inner)
}

fn file_name(figure: &Path) -> String {
    figure.file_name().unwrap_or_default().to_string_lossy().into_owned()
}

fn stem(figure: &Path) -> String {
    figure.file_stem().unwrap_or_default().to_string_lossy().into_owned()
}

// ---- what is on the running game's portal ----

/// `figure` is being put on. From here on the game may know it.
pub fn putting_on(pid: u32, figure: &Path) {
    portal().of(pid).touched(&file_name(figure));
}

/// `id` is the character it is, from before it went on: Dolphin keeps the file
/// to itself while it is.
pub fn put_on(pid: u32, slot: usize, figure: &Path, id: Option<u16>, names: &[String]) {
    let Some(name) = names.get(slot).filter(|name| !name.is_empty()) else { return };
    portal().of(pid).put_on(slot, &file_name(figure), id, name);
}

pub fn took_off(pid: u32, slot: usize) {
    portal().of(pid).took_off(slot);
}

pub fn read(pid: u32, names: &[String]) {
    portal().of(pid).read(names);
}

/// Marks the figures the player has starred, and those that have been on the
/// running game's portal.
pub fn mark(app: &AppHandle, figures: &mut [portal_menu::Figure]) {
    let notes = notes(app);
    let pid = app.state::<Session>().pid();
    let mut portal = portal();
    for figure in figures {
        let file = file_name(Path::new(&figure.path));
        figure.favourite = notes.is_favourite(&file);
        figure.been_on = pid.is_some_and(|pid| portal.of(pid).has_been(&file));
    }
}

/// A Skylander the menu may offer to bring back: its file or a swapper's two,
/// and the files of those that were on when it came off.
#[derive(Serialize)]
pub struct LastFigure {
    files: Vec<String>,
    beside: Vec<String>,
}

/// The Skylanders the menu may offer to bring back, the best first
/// (`Portal::last`).
#[tauri::command]
pub fn last_figure(app: AppHandle) -> Vec<LastFigure> {
    let (Some(pid), Ok(data)) = (app.state::<Session>().pid(), data_dir(&app)) else {
        return Vec::new();
    };
    let folder = data.join("figures");
    let recent: Vec<(String, u16)> = Settings::load(&data.join("settings.json"))
        .recent_figures
        .into_iter()
        .filter_map(|file| {
            let [id, _] = portal_menu::character_of(&app, &folder.join(&file))?;
            Some((file, id))
        })
        .collect();
    let mut portal = portal();
    let portal = portal.of(pid);
    let paths = |files: &[String]| -> Vec<String> { files.iter().map(|file| folder.join(file).to_string_lossy().into_owned()).collect() };
    portal.last(&recent).iter().map(|files| LastFigure { files: paths(files), beside: paths(portal.beside()) }).collect()
}

// ---- favourites and mixed swappers ----

fn notes_file(data: &Path) -> PathBuf {
    data.join("menu-figures.json")
}

fn notes(app: &AppHandle) -> Notes {
    data_dir(app).ok().and_then(|data| read_list(&notes_file(&data)).ok()).unwrap_or_default()
}

fn change_notes(app: &AppHandle, change: impl FnOnce(&mut Notes) -> bool) -> Result<(), String> {
    change_list(&notes_file(&data_dir(app)?), change).map_err(|_| "Couldn't save that. Try again.".to_string())
}

/// Stars one of the player's saved figures, or takes the star away.
#[tauri::command]
pub fn favourite_figure(app: AppHandle, path: String, on: bool) -> Result<(), String> {
    let file = file_name(saved(&app, &path)?);
    change_notes(&app, |notes| notes.favourite(&file, on))
}

/// The swappers the player has put together of two, the last one first.
#[tauri::command]
pub fn swapper_pairs(app: AppHandle) -> Vec<Pair> {
    notes(&app).pairs().to_vec()
}

#[tauri::command]
pub fn note_pair(app: AppHandle, pair: Pair) -> Result<(), String> {
    change_notes(&app, |notes| notes.note_pair(pair))
}

#[tauri::command]
pub fn forget_pair(app: AppHandle, pair: Pair) -> Result<(), String> {
    change_notes(&app, |notes| notes.forget_pair(pair))
}

// ---- a figure's file renamed or gone ----

/// Moves what is kept under the file name `from` to `to`. Which character it
/// is goes first and is tried twice: without it the figure counts as one the
/// player brought. Whatever can't be written is only left behind.
fn notes_follow(data: &Path, from: &str, to: &str) {
    let move_character = || {
        change_list(&portal_menu::made_in(data), |made: &mut Numbers| {
            let character = made.remove(from);
            let stale = made.remove(to);
            if let Some(character) = character {
                made.insert(to.to_string(), character);
            }
            character.is_some() || stale.is_some()
        })
    };
    if let Err(why) = move_character().or_else(|_| move_character()) {
        crate::omoio_log::line(&format!("A renamed figure lost which character it is: {why}"));
    }
    let _ = Settings::edit(&data.join("settings.json"), |settings| {
        settings.recent_figures.retain(|used| used != to);
        for used in settings.recent_figures.iter_mut().filter(|used| *used == from) {
            *used = to.to_string();
        }
    });
    crate::upgrades::renamed(data, from, Some(to));
    let _ = change_list(&notes_file(data), |notes: &mut Notes| notes.renamed(from, to));
}

/// Forgets a figure whose file is deleted. Its earlier copies stay.
pub fn gone(data: &Path, file: &str) {
    let _ = change_list(&portal_menu::made_in(data), |made: &mut Numbers| made.remove(file).is_some());
    let _ = Settings::edit(&data.join("settings.json"), |settings| settings.recent_figures.retain(|used| used != file));
    crate::upgrades::renamed(data, file, None);
    let _ = change_list(&notes_file(data), |notes: &mut Notes| notes.favourite(file, false));
    portal().gone(file);
}

/// Whether no other program has the file open. Every emulator keeps a
/// figure's open for as long as it is on its portal
/// (`portal_menu::restore_from`).
fn is_free(figure: &Path) -> io::Result<bool> {
    use std::os::windows::fs::OpenOptionsExt;
    match std::fs::OpenOptions::new().read(true).share_mode(0).open(figure) {
        Ok(_) => Ok(true),
        Err(error) if error.raw_os_error() == Some(portal_menu::IN_USE) => Ok(false),
        Err(error) => Err(error),
    }
}

/// Gives one of the player's saved figures the name they typed, as
/// `toy_menu::rename` does for the other toys. Returns its new path.
#[tauri::command]
pub fn rename_figure(app: AppHandle, path: String, name: String) -> Result<String, String> {
    let figure = saved(&app, &path)?;
    away::is_here(&app, figure)?;
    let to = rename_in(&data_dir(&app)?, figure, &name)?;
    portal().renamed(&file_name(figure), &file_name(&to));
    Ok(to.to_string_lossy().into_owned())
}

/// Never over another file, and with the file's own extension.
fn rename_in(data: &Path, figure: &Path, name: &str) -> Result<PathBuf, String> {
    let failed = |_| "Couldn't rename that figure.".to_string();
    let clean = figures::file_safe(name);
    if clean.is_empty() {
        return Err("Type a name for the figure.".to_string());
    }
    if !is_free(figure).map_err(failed)? {
        return Err(format!("Take {} off the portal first, then rename it.", stem(figure)));
    }
    let old = file_name(figure);
    let extension = figure.extension().unwrap_or_default().to_string_lossy();
    let new = format!("{clean}.{extension}");
    if new == old {
        return Ok(figure.to_path_buf());
    }
    let to = figure.with_file_name(&new);
    // Only the case changes: Windows sees one file, and renames it.
    let same_file = new.to_lowercase() == old.to_lowercase();
    if !same_file && to.exists() {
        return Err(format!("You have a figure called {clean} already."));
    }
    move_without_replacing(figure, &to).map_err(failed)?;
    notes_follow(data, &old, &new);
    move_backups(&data.join("figures").join("Backups"), &old, &new, same_file);
    Ok(to)
}

// ---- starting a figure over ----

/// A new figure in the place of an old one.
#[derive(Serialize)]
pub struct StartedOver {
    path: String,
    /// What the portal holds now, or `None` when the new figure was made
    /// but the emulator couldn't put it on.
    names: Option<Vec<String>>,
    old: Old,
}

/// Where the figure started over went.
#[derive(Debug, PartialEq, Serialize)]
pub struct Old {
    /// What it is called now, by which its copies are found.
    name: String,
    /// Whether the Recycle Bin took it. If not, it is among the saved ones.
    binned: bool,
}

/// Has the emulator make a new figure of the character one of the player's
/// saved figures is, in its place and on the portal in `slot`, and moves the
/// old one to the Recycle Bin. Only a figure Omoio had made: one the player
/// brought may carry a factory signature no new one has. Not a Creation
/// Crystal, whose Imaginator can't be made again, and not a figure this game
/// has had on its portal, since it may still know the old one.
#[tauri::command]
pub async fn start_figure_over(app: AppHandle, path: String, slot: usize, character: Character) -> Result<StartedOver, String> {
    let (backend, pid) = running_emulator(&app)?;
    let figure = saved(&app, &path)?.to_path_buf();
    away::is_here(&app, &figure)?;
    let name = stem(&figure);
    let made = portal_menu::made_list(&app).get(&file_name(&figure)).copied();
    let is_crystal = figures::kind(character.id) == Kind::Crystal;
    if is_crystal || made.is_none_or(|[id, _]| id != character.id) {
        return Err(format!("Omoio can't make {name} again."));
    }
    let been_on = format!("{name} has been on the portal in this game. Close the game, start it again and pick Start over before {name} goes on.");
    if portal().of(pid).has_been(&file_name(&figure)) {
        return Err(been_on);
    }
    if !is_free(&figure).map_err(|_| format!("Couldn't open {name}'s file."))? {
        return Err(been_on);
    }
    let data = data_dir(&app)?;
    let (new, asked) = (character.clone(), Instant::now());
    let at = figure.clone();
    let done = tauri::async_runtime::spawn_blocking(move || {
        let make = |file: &Path| {
            putting_on(pid, file);
            crate::portal_lock::host_puts(pid, slot, file, Some([new.id, new.variant]), || backend.portal_create(pid, slot, &new, file))
        };
        start_over_in(&data, &at, &new, make, portal_menu::to_recycle_bin)
    })
    .await;
    // Even when the errand panicked, so the game is let hear again.
    portal_menu::take_front(&app);
    let (names, old) = done.map_err(|e| e.to_string())??;
    let what = format!("started {} ({} {:#06x}) over on slot {slot}", character.name, character.id, character.variant);
    note_portal(&app, &what, asked, &names);
    portal_menu::made(&app, &figure, &character);
    let names = names.ok();
    if let Some(names) = &names {
        portal_menu::used(&app, &path);
        put_on(pid, slot, &figure, Some(character.id), names);
    }
    let names = names.map(crate::portal_lock::as_shown);
    Ok(StartedOver { path, names, old })
}

/// The old figure is renamed out of the way first and only thrown out at the
/// end, so whatever goes wrong the player has it, with its earlier copies:
/// under its own name when no new one was made, and as "(old)" when Omoio is
/// stopped halfway. One restored from the Recycle Bin comes back beside the
/// new one, not over it.
///
/// A copy of it is kept as well, since a drive can have its Recycle Bin
/// switched off, where Windows deletes for good.
///
/// Gives what `make` said, and where the old one is.
fn start_over_in<T>(
    data: &Path,
    figure: &Path,
    character: &Character,
    make: impl FnOnce(&Path) -> Result<T, String>,
    bin: impl FnOnce(&Path) -> Result<(), String>,
) -> Result<(Result<T, String>, Old), String> {
    let name = stem(figure);
    let backups = data.join("figures").join("Backups");
    let as_it_was = format!("Couldn't start {name} over. It is as it was.");
    let file = file_name(figure);
    let old_file = figures::free_name(&format!("{name} (old)"), |file| figure.with_file_name(file).exists() || backups.join(file).exists());
    let old = figure.with_file_name(&old_file);
    let put_back = || {
        let back = move_without_replacing(&old, figure);
        if back.is_ok() {
            move_backups(&backups, &old_file, &file, false);
        }
        back
    };

    move_without_replacing(figure, &old).map_err(|_| as_it_was.clone())?;
    move_backups(&backups, &file, &old_file, false);
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |since| since.as_secs());
    let copied = back_up_into(&old, &backups, now).is_ok() && {
        let newest = copies_in(&backups.join(&old_file)).pop().and_then(|copy| std::fs::read(copy).ok());
        newest.is_some() && newest == std::fs::read(&old).ok()
    };
    if !copied {
        return Err(put_back().map_or_else(|_| format!("Couldn't start {name} over. It is in Saved as {}.", stem(&old)), |()| as_it_was));
    }

    let made = make(figure);
    if !is_new(figure, character.id) {
        let _ = std::fs::remove_file(figure);
        let new = &character.name;
        return Err(put_back().map_or_else(
            |_| format!("Couldn't make a new {new}. {name} is in Saved as {}.", stem(&old)),
            |()| format!("Couldn't make a new {new}. {name} is as it was."),
        ));
    }
    Ok((made, Old { name: stem(&old), binned: bin(&old).is_ok() }))
}

/// Whether a whole figure of `id` is at `figure`. An emulator that has it on
/// its portal may let nobody else read it, and then its size says enough.
fn is_new(figure: &Path, id: u16) -> bool {
    match std::fs::read(figure) {
        Ok(bytes) => <[u8; figure_data::SIZE]>::try_from(bytes).is_ok_and(|bytes| figure_data::number_ok(&bytes) && figure_data::id(&bytes) == id),
        Err(error) => error.raw_os_error() == Some(portal_menu::IN_USE) && figure.metadata().is_ok_and(|file| file.len() == figure_data::SIZE as u64),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::windows::fs::OpenOptionsExt;

    /// A figure of `id`, `mark` standing in for what a game wrote to it.
    fn figure(id: u16, mark: u8) -> Vec<u8> {
        let mut figure = vec![0u8; figure_data::SIZE];
        figure[0x10..0x12].copy_from_slice(&id.to_le_bytes());
        let crc = figure_data::crc16(&figure[..0x1E]);
        figure[0x1E..0x20].copy_from_slice(&crc.to_le_bytes());
        figure[0x80] = mark;
        figure
    }

    /// A data folder of its own for one test, with Spyro made by Omoio in
    /// it: used last, in Trap Team, a favourite, and with one earlier copy.
    struct Data(PathBuf);

    impl Data {
        fn new(test: &str) -> Self {
            let data = Self(std::env::temp_dir().join(format!("omoio-figure-notes-{}-{test}", std::process::id())));
            let _ = std::fs::remove_dir_all(&data.0);
            std::fs::create_dir_all(data.0.join("figures/Backups/Spyro.sky")).unwrap();
            std::fs::write(data.figure("Spyro.sky"), figure(16, 9)).unwrap();
            std::fs::write(data.0.join("figures/Backups/Spyro.sky/100.sky"), figure(16, 5)).unwrap();
            change_list(&portal_menu::made_in(&data.0), |made: &mut Numbers| made.insert("Spyro.sky".into(), [16, 0]).is_none()).unwrap();
            change_list(&notes_file(&data.0), |notes: &mut Notes| notes.favourite("Spyro.sky", true)).unwrap();
            Settings::edit(&data.0.join("settings.json"), |settings| settings.recent_figures = vec!["Spyro.sky".into(), "Hex.sky".into()]).unwrap();
            crate::upgrades::used_in(&data.0, "Spyro.sky", "BLES1");
            data
        }

        fn figure(&self, file: &str) -> PathBuf {
            self.0.join("figures").join(file)
        }

        fn made(&self) -> Vec<String> {
            read_list::<Numbers>(&portal_menu::made_in(&self.0)).unwrap().into_keys().collect()
        }

        fn recent(&self) -> Vec<String> {
            Settings::load(&self.0.join("settings.json")).recent_figures
        }

        fn is_favourite(&self, file: &str) -> bool {
            read_list::<Notes>(&notes_file(&self.0)).unwrap().is_favourite(file)
        }

        /// The copies kept of a figure, by what a game had written then.
        fn copies(&self, file: &str) -> Vec<u8> {
            copies_in(&self.0.join("figures/Backups").join(file)).iter().map(|copy| std::fs::read(copy).unwrap()[0x80]).collect()
        }

        fn files(&self) -> Vec<String> {
            let entries = std::fs::read_dir(self.0.join("figures")).unwrap().flatten().filter(|entry| entry.path().is_file());
            let mut names: Vec<String> = entries.map(|entry| entry.file_name().to_string_lossy().into_owned()).collect();
            names.sort();
            names
        }

        fn games(&self) -> String {
            std::fs::read_to_string(self.0.join("figure-games.json")).unwrap()
        }
    }

    impl Drop for Data {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn spyro() -> Character {
        Character { name: "Spyro".into(), id: 16, variant: 0 }
    }

    fn makes(file: &Path) -> Result<(), String> {
        assert!(!file.exists(), "no emulator makes a figure over a file");
        std::fs::write(file, figure(16, 0)).map_err(|e| e.to_string())
    }

    fn throws_out(file: &Path) -> Result<(), String> {
        std::fs::remove_file(file).map_err(|e| e.to_string())
    }

    #[test]
    fn a_renamed_figure_takes_everything_along() {
        let data = Data::new("renamed");
        let to = rename_in(&data.0, &data.figure("Spyro.sky"), " Purple: one. ").unwrap();
        assert_eq!(to, data.figure("Purple one.sky"));
        assert_eq!(std::fs::read(&to).unwrap(), figure(16, 9));
        assert_eq!(data.files(), ["Purple one.sky"]);
        assert_eq!(data.made(), ["Purple one.sky"]);
        assert_eq!(data.recent(), ["Purple one.sky", "Hex.sky"]);
        assert_eq!(data.games(), r#"{"Purple one.sky":"BLES1"}"#);
        assert_eq!(data.copies("Purple one.sky"), [5]);
        assert!(data.is_favourite("Purple one.sky") && !data.is_favourite("Spyro.sky"));
        // Only the case: one file, renamed.
        rename_in(&data.0, &to, "PURPLE one").unwrap();
        assert_eq!((data.files(), data.made()), (vec!["PURPLE one.sky".to_string()], vec!["PURPLE one.sky".to_string()]));
        assert_eq!(data.copies("PURPLE one.sky"), [5]);
    }

    #[test]
    fn a_rename_is_refused_rather_than_costing_a_figure() {
        let data = Data::new("refused");
        let spyro = data.figure("Spyro.sky");
        std::fs::write(data.figure("Hex.sky"), figure(29, 1)).unwrap();
        assert!(rename_in(&data.0, &spyro, "hex").unwrap_err().contains("called hex already"));
        assert!(rename_in(&data.0, &spyro, " ?. ").unwrap_err().contains("Type a name"));
        let on = std::fs::OpenOptions::new().read(true).write(true).share_mode(3).open(&spyro).unwrap();
        assert!(rename_in(&data.0, &spyro, "Purple").unwrap_err().starts_with("Take Spyro off"));
        drop(on);
        assert_eq!(data.files(), ["Hex.sky", "Spyro.sky"]);
        assert_eq!((data.made(), data.copies("Spyro.sky")), (vec!["Spyro.sky".to_string()], vec![5]));
        assert_eq!(rename_in(&data.0, &spyro, "Spyro").unwrap(), spyro);
    }

    #[test]
    fn a_figure_the_player_brought_keeps_its_extension_and_isnt_taken_for_another() {
        let data = Data::new("brought");
        std::fs::remove_file(data.figure("Spyro.sky")).unwrap();
        std::fs::write(data.figure("dump.bin"), figure(29, 1)).unwrap();
        rename_in(&data.0, &data.figure("dump.bin"), "Hex").unwrap();
        assert_eq!(data.files(), ["Hex.bin"]);
        // A name an old note of a figure that is gone still has.
        rename_in(&data.0, &data.figure("Hex.bin"), "Hexy").unwrap();
        std::fs::rename(data.figure("Hexy.bin"), data.figure("Hexy.sky")).unwrap();
        rename_in(&data.0, &data.figure("Hexy.sky"), "Spyro").unwrap();
        assert!(data.made().is_empty() && !data.is_favourite("Spyro.sky"));
    }

    #[test]
    fn a_deleted_figure_leaves_only_its_copies() {
        let data = Data::new("gone");
        gone(&data.0, "Spyro.sky");
        assert!(data.made().is_empty() && !data.is_favourite("Spyro.sky"));
        assert_eq!((data.recent(), data.games()), (vec!["Hex.sky".to_string()], "{}".to_string()));
        assert_eq!(data.copies("Spyro.sky"), [5]);
    }

    #[test]
    fn a_figure_started_over_is_new_and_the_old_one_can_be_put_back() {
        let data = Data::new("over");
        let (made, old) = start_over_in(&data.0, &data.figure("Spyro.sky"), &spyro(), makes, throws_out).unwrap();
        assert_eq!((made, old), (Ok(()), Old { name: "Spyro (old)".into(), binned: true }));
        assert_eq!(data.files(), ["Spyro.sky"]);
        assert_eq!(std::fs::read(data.figure("Spyro.sky")).unwrap(), figure(16, 0));
        assert_eq!(data.copies("Spyro (old).sky"), [5, 9], "as it was, in case the Recycle Bin is off");
        assert!(data.copies("Spyro.sky").is_empty(), "none of the new one's");
        assert!(data.is_favourite("Spyro.sky"));
        // Again: the name the first old one had, and still has among the
        // copies, is not used twice.
        assert!(start_over_in(&data.0, &data.figure("Spyro.sky"), &spyro(), makes, throws_out).unwrap().0.is_ok());
        assert_eq!((data.copies("Spyro (old).sky"), data.copies("Spyro (old) 2.sky")), (vec![5, 9], vec![0]));
    }

    #[test]
    fn a_figure_that_couldnt_be_made_again_is_as_it_was() {
        let data = Data::new("not-made");
        let as_it_was = |why: String| {
            assert!(why.ends_with("Spyro is as it was."), "{why}");
            assert_eq!(data.files(), ["Spyro.sky"]);
            assert_eq!(std::fs::read(data.figure("Spyro.sky")).unwrap(), figure(16, 9));
            assert_eq!(data.copies("Spyro.sky"), [5, 9]);
            assert_eq!(data.made(), ["Spyro.sky"]);
        };
        let keeps = |_: &Path| -> Result<(), String> { panic!("nothing goes to the Recycle Bin") };
        let over = |make: &dyn Fn(&Path) -> Result<(), String>| start_over_in(&data.0, &data.figure("Spyro.sky"), &spyro(), make, keeps).unwrap_err();
        as_it_was(over(&|_| Err("The emulator closed.".into())));
        // Half a file, another figure, or no file at all from a maker that
        // says all went well.
        as_it_was(over(&|file| std::fs::write(file, [0; 100]).map_err(|e| e.to_string())));
        as_it_was(over(&|file| std::fs::write(file, figure(9, 0)).map_err(|e| e.to_string())));
        as_it_was(over(&|_| Ok(())));
    }

    #[test]
    fn a_new_figure_the_emulator_didnt_put_on_is_still_the_new_one() {
        let data = Data::new("made-not-on");
        let make = |file: &Path| makes(file).and(Err::<(), _>("The portal is gone.".into()));
        let (made, old) = start_over_in(&data.0, &data.figure("Spyro.sky"), &spyro(), make, throws_out).unwrap();
        assert!(made.is_err() && old.binned);
        assert_eq!(std::fs::read(data.figure("Spyro.sky")).unwrap(), figure(16, 0));
    }

    #[test]
    fn an_emulator_that_lets_nobody_read_the_new_figure_has_made_it() {
        let data = Data::new("locked");
        let make = |file: &Path| {
            makes(file)?;
            std::fs::OpenOptions::new().read(true).write(true).share_mode(0).open(file).map_err(|e| e.to_string())
        };
        let (made, old) = start_over_in(&data.0, &data.figure("Spyro.sky"), &spyro(), make, throws_out).unwrap();
        assert!(made.is_ok() && old.binned);
    }

    #[test]
    fn an_old_figure_the_recycle_bin_wont_take_stays_beside_the_new_one() {
        let data = Data::new("no-bin");
        let bin = |_: &Path| Err("No Recycle Bin.".to_string());
        let (_, old) = start_over_in(&data.0, &data.figure("Spyro.sky"), &spyro(), makes, bin).unwrap();
        assert_eq!(old, Old { name: "Spyro (old)".into(), binned: false });
        assert_eq!(data.files(), ["Spyro (old).sky", "Spyro.sky"]);
        assert_eq!(std::fs::read(data.figure("Spyro (old).sky")).unwrap(), figure(16, 9));
    }

    #[test]
    fn nothing_is_started_over_without_a_copy_on_the_disk() {
        let data = Data::new("no-copy");
        // A file where the folder of copies goes.
        std::fs::remove_dir_all(data.0.join("figures/Backups")).unwrap();
        std::fs::write(data.0.join("figures/Backups"), b"").unwrap();
        let never = |_: &Path| -> Result<(), String> { panic!("not without a copy") };
        let why = start_over_in(&data.0, &data.figure("Spyro.sky"), &spyro(), never, never).unwrap_err();
        assert_eq!(why, "Couldn't start Spyro over. It is as it was.");
        assert_eq!(std::fs::read(data.figure("Spyro.sky")).unwrap(), figure(16, 9));
    }

    #[test]
    fn a_figure_on_the_portal_cant_be_moved_away() {
        let data = Data::new("on");
        let spyro = data.figure("Spyro.sky");
        assert!(is_free(&spyro).unwrap());
        let on = std::fs::OpenOptions::new().read(true).write(true).open(&spyro).unwrap();
        assert!(!is_free(&spyro).unwrap());
        drop(on);
        assert!(is_free(&data.figure("Gone.sky")).is_err());
    }
}
