//! Bringing over what a player has in the emulators they had before Omoio:
//! their games, saves, trophies, figures and Wii U disc keys. Each emulator
//! says where its own things are (`look_through` on `EmulatorBackend`), and
//! the rest is the same for all of them and lives here.
//!
//! The old emulator is only ever read. Games are added from where they are.
//! Nothing Omoio has is replaced unless the player asked for that one game,
//! and what was there is then kept as a copy first (saves.rs).

use crate::backends::cemu::NEEDS_KEYS;
use crate::backends::old_places::drive;
use crate::backends::{all, for_console, processes, EmulatorBackend, Holds, OldCopy, OldKeys, OldSaves, OldSet, SaveFolder};
use crate::commands::{self, is_inside, Known};
use crate::core::console::Console;
use crate::core::files::{change_list, free_space, read_list};
use crate::core::library::{Game, Library};
use crate::core::trophies;
use crate::core::types::drive_is_away;
use crate::{portal_menu, saves};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant, SystemTime};
use tauri::{AppHandle, Emitter, Manager};

/// What this file asks of the rest of Omoio, so its tests can answer with
/// folders of their own.
trait Omoio {
    /// Omoio's own folder in %APPDATA%.
    fn data(&self) -> PathBuf;
    /// What the game has saved in Omoio's emulator now.
    fn saved(&self, saves: &OldSaves) -> Vec<SaveFolder>;
    fn save_folder(&self, saves: &OldSaves, kept_as: &str) -> Option<PathBuf>;
    fn is_for(&self, saves: &OldSaves, game: &Game) -> bool;
    /// Where the copies of the game's saves are kept.
    fn backups(&self, game: &Game) -> Result<PathBuf, String>;
    fn restore(&self, game: &Game, made: u64) -> Result<(), String>;
}

struct App(AppHandle);

impl App {
    /// Saves are found by the game's id alone, whether it is in the library
    /// or not.
    fn emulator(saves: &OldSaves) -> Option<(&'static dyn EmulatorBackend, Game)> {
        Some((for_console(saves.console)?, Game::not_set_up(saves.console, saves.id.clone(), String::new())))
    }
}

impl Omoio for App {
    fn data(&self) -> PathBuf {
        saves::notes_dir(&self.0).unwrap_or_default()
    }

    fn saved(&self, saves: &OldSaves) -> Vec<SaveFolder> {
        Self::emulator(saves).map(|(backend, game)| backend.save_folders(&self.0, &game)).unwrap_or_default()
    }

    fn save_folder(&self, saves: &OldSaves, kept_as: &str) -> Option<PathBuf> {
        let (backend, game) = Self::emulator(saves)?;
        backend.save_folder(&self.0, &game, kept_as)
    }

    fn is_for(&self, saves: &OldSaves, game: &Game) -> bool {
        let id = || for_console(game.console)?.save_id(&self.0, game);
        game.console == saves.console
            && id().is_some_and(|id| id.get(..saves.id.len()).is_some_and(|id| id.eq_ignore_ascii_case(&saves.id)))
    }

    fn backups(&self, game: &Game) -> Result<PathBuf, String> {
        saves::backups_dir(&self.0, &game.title_id)
    }

    fn restore(&self, game: &Game, made: u64) -> Result<(), String> {
        let backend = for_console(game.console).ok_or("No emulator runs this game.")?;
        saves::restore(&self.0, backend, game, made)
    }
}

/// One thing that can come over.
enum Thing {
    Keys(OldKeys),
    Game(Game),
    Saves(OldSaves),
    Set(OldSet),
    Figure(PathBuf),
}

struct Item {
    /// Which old copy it is in, by its place in `Old::copies`.
    copy: usize,
    name: String,
    bytes: u64,
    /// Omoio has a save of its own for the game.
    both: bool,
    thing: Thing,
}

/// What was found and looked at. It stays here, and the screen says what it
/// wants by number, so no path of its ever decides what is copied where.
struct Old {
    copies: Vec<OldCopy>,
    items: Vec<Item>,
    /// The games read so far, so looking again doesn't measure them again.
    read: BTreeMap<PathBuf, Game>,
}

fn old() -> MutexGuard<'static, Old> {
    static OLD: Mutex<Old> = Mutex::new(Old { copies: Vec::new(), items: Vec::new(), read: BTreeMap::new() });
    OLD.lock().unwrap_or_else(PoisonError::into_inner)
}

const COULDNT_READ: &str = "Omoio couldn't read this one. Another program may be using it.";
const CHANGED: &str = "changed";

/// A file of something old, as it is now.
#[derive(PartialEq)]
struct Held {
    /// From where it is kept, such as "00000001/BLES01689/DATA.BIN".
    inside: String,
    path: PathBuf,
    bytes: u64,
    changed: Option<SystemTime>,
}

/// Every file of these saves, in order. A link in one is an error: saves.rs
/// passes over it, and the copy would lack what is behind it.
fn files(saves: &[(String, PathBuf)]) -> Result<Vec<Held>, String> {
    let mut found = Vec::new();
    let mut left: Vec<(String, PathBuf)> = saves.to_vec();
    while let Some((inside, path)) = left.pop() {
        let about = std::fs::metadata(&path).map_err(|why| format!("{}: {why}", path.display()))?;
        if !about.is_dir() {
            found.push(Held { inside, path, bytes: about.len(), changed: about.modified().ok() });
            continue;
        }
        for entry in std::fs::read_dir(&path).map_err(|why| format!("{}: {why}", path.display()))? {
            let entry = entry.map_err(|why| why.to_string())?;
            let kind = entry.file_type().map_err(|why| why.to_string())?;
            if !kind.is_dir() && !kind.is_file() {
                return Err(format!("{} is a link", entry.path().display()));
            }
            left.push((format!("{inside}/{}", entry.file_name().to_string_lossy()), entry.path()));
        }
    }
    found.sort_by(|a, b| a.inside.cmp(&b.inside));
    Ok(found)
}

fn each(folders: &[SaveFolder]) -> Vec<(String, PathBuf)> {
    let name = |save: &Path| save.file_name().unwrap_or_default().to_string_lossy().into_owned();
    let saves = |folder: &SaveFolder| {
        let kept_as = folder.kept_as.clone();
        folder.saves.iter().map(move |save| (format!("{kept_as}/{}", name(save)), save.clone())).collect::<Vec<_>>()
    };
    folders.iter().flat_map(saves).collect()
}

fn sha256(bytes: &[u8]) -> String {
    Sha256::digest(bytes).iter().map(|byte| format!("{byte:02x}")).collect()
}

/// Everything in these files as one number.
fn fingerprint(files: &[Held]) -> Result<String, String> {
    let mut all = String::new();
    for file in files {
        let held = std::fs::read(&file.path).map_err(|why| format!("{}: {why}", file.path.display()))?;
        all += &format!("{}\n{}\n", file.inside, sha256(&held));
    }
    Ok(sha256(all.as_bytes()))
}

fn newest(files: &[Held]) -> u64 {
    let seconds = |time: SystemTime| time.duration_since(SystemTime::UNIX_EPOCH).map_or(0, |since| since.as_secs());
    files.iter().filter_map(|file| file.changed).map(seconds).max().unwrap_or(0)
}

/// Whether Omoio has each of these saves with the same in it. It may have
/// others of the game's beside them.
fn has_them(theirs: &[Held], ours: &[Held]) -> bool {
    let save = |file: &Held| file.inside.splitn(3, '/').take(2).collect::<Vec<_>>().join("/");
    let named: HashSet<String> = theirs.iter().map(save).collect();
    let ours: Vec<&Held> = ours.iter().filter(|file| named.contains(&save(file))).collect();
    let same = |(a, b): (&Held, &&Held)| {
        a.inside == b.inside && a.bytes == b.bytes && std::fs::read(&a.path).ok().is_some_and(|held| std::fs::read(&b.path).ok() == Some(held))
    };
    theirs.len() == ours.len() && theirs.iter().zip(&ours).all(same)
}

/// Everything dealt with before, with what the old one held then, so a
/// second look brings up only what is new since.
struct Memory {
    file: PathBuf,
    held: BTreeSet<String>,
}

impl Memory {
    fn load(omoio: &dyn Omoio) -> Self {
        let file = omoio.data().join("brought-over.json");
        // One that can't be read costs a question asked twice.
        Self { held: read_list(&file).unwrap_or_default(), file }
    }

    fn has(&self, kind: &str, held: &str) -> bool {
        self.held.contains(&format!("{kind}:{held}"))
    }

    fn add(&mut self, kind: &str, held: &str) {
        let key = format!("{kind}:{held}");
        if !self.held.insert(key.clone()) {
            return;
        }
        if let Err(why) = change_list(&self.file, |list: &mut BTreeSet<String>| list.insert(key)) {
            crate::omoio_log::line(&format!("couldn't note what was brought over: {why}"));
        }
    }
}

#[derive(PartialEq)]
enum State {
    New,
    Here,
    /// Omoio has one of its own. When each was last changed: Omoio's, theirs.
    Both(u64, u64),
}

/// How the old saves stand to Omoio's. With nothing in Omoio there is
/// nothing to ask, whatever came over before.
fn state(omoio: &dyn Omoio, saves: &OldSaves, theirs: &[Held], memory: &mut Memory) -> Result<State, String> {
    let ours = files(&each(&omoio.saved(saves)))?;
    if ours.is_empty() {
        return Ok(State::New);
    }
    let kind = format!("save:{}", saves.id);
    let print = fingerprint(theirs)?;
    if has_them(theirs, &ours) {
        memory.add(&kind, &print);
    }
    Ok(if memory.has(&kind, &print) { State::Here } else { State::Both(newest(&ours), newest(theirs)) })
}

/// Trophies in Omoio stay when any is unlocked there. A set RPCS3 made with
/// none is empty of anything of the player's.
fn omoio_has_trophies(set: &OldSet) -> bool {
    std::fs::read(set.into.join("TROPUSR.DAT")).is_ok_and(|held| !trophies::unlocked(&held).is_empty())
}

#[derive(Serialize, Debug, Default)]
pub struct Row {
    id: usize,
    name: String,
    bytes: u64,
    /// When Omoio's save and the old one were last changed, for a game with
    /// one in both places.
    both: Option<(u64, u64)>,
}

/// One old emulator, for the list.
#[derive(Serialize, Debug, Default)]
pub struct Card {
    copy: usize,
    name: &'static str,
    console: Console,
    folder: String,
    /// Omoio has its own of this emulator to bring things to.
    installed: bool,
    users: Vec<(String, String)>,
    user: Option<String>,
    keys: Vec<Row>,
    games: Vec<Row>,
    saves: Vec<Row>,
    trophies: Vec<Row>,
    /// Sets with something unlocked in both places.
    trophies_stay: usize,
    figures: Vec<Row>,
    /// The emulator doesn't say where its figures are.
    ask_figures: bool,
    stays: Vec<String>,
    problems: Vec<String>,
}

type Say<'a> = &'a mut dyn FnMut(&'static str, usize, usize);
/// Reads a game, or says why it can't be taken. The second is whether the
/// disc keys that go with it can come over too.
type Read<'a> = &'a mut dyn FnMut(&Path, bool) -> Result<Game, String>;

const CANCELLED: &str = "cancelled";

/// Sorts what one old copy has into what can come over, after what the ones
/// before it have in `items`. `card` comes with who it is.
fn look(
    omoio: &dyn Omoio,
    mut card: Card,
    holds: Holds,
    picked_figures: bool,
    library: &Library,
    items: &mut Vec<Item>,
    read: Read,
    say: Say,
    cancel: &AtomicBool,
) -> Result<Card, String> {
    let copy = card.copy;
    let mut memory = Memory::load(omoio);
    let offer = |items: &mut Vec<Item>, rows: &mut Vec<Row>, name: String, bytes: u64, both: Option<(u64, u64)>, thing: Thing| {
        rows.push(Row { id: items.len(), name: name.clone(), bytes, both });
        items.push(Item { copy, name, bytes, both: both.is_some(), thing });
    };

    let mut new_keys = false;
    if let Some(keys) = holds.keys {
        card.problems.extend(keys.problem.clone());
        if keys.new > 0 {
            new_keys = true;
            let name = if keys.new == 1 { "1 disc key".to_string() } else { format!("{} disc keys", keys.new) };
            offer(items, &mut card.keys, name, 0, None, Thing::Keys(keys));
        }
    }

    let (mut encrypted, mut without_keys, mut same_name) = (0, 0, 0);
    let total = holds.games.len();
    for (done, path) in holds.games.iter().enumerate() {
        if cancel.load(Ordering::Relaxed) {
            return Err(CANCELLED.to_string());
        }
        say("reading", done + 1, total);
        let game = match read(path, new_keys) {
            Ok(game) => game,
            Err(why) if why == crate::import::Error::EncryptedImage.to_string() => {
                encrypted += 1;
                continue;
            }
            Err(why) if why == NEEDS_KEYS => {
                without_keys += 1;
                continue;
            }
            Err(why) => {
                let name = path.file_name().unwrap_or_default().to_string_lossy();
                crate::omoio_log::line(&format!("Bring over: left out {name}: {why}"));
                continue;
            }
        };
        // A folder on Dolphin's list can hold other consoles' games too.
        if for_console(game.console).is_none_or(|backend| backend.name() != card.name) {
            continue;
        }
        let found = items.iter().filter_map(|item| if let Thing::Game(game) = &item.thing { Some(game) } else { None });
        match commands::known(found.chain(library.games()), &game) {
            Known::Here => {}
            Known::Another => same_name += 1,
            Known::New | Known::Lost => {
                offer(items, &mut card.games, game.title.clone(), game.size_bytes, None, Thing::Game(game))
            }
        }
    }

    say("saves", 0, 0);
    for saves in holds.saves {
        if cancel.load(Ordering::Relaxed) {
            return Err(CANCELLED.to_string());
        }
        let found = items.iter().filter_map(|item| if let Thing::Game(game) = &item.thing { Some(game) } else { None });
        let title = library.games().iter().chain(found).find(|game| omoio.is_for(&saves, game)).map(|game| game.title.clone());
        let name = title.or_else(|| saves.name.clone()).unwrap_or_else(|| saves.id.clone());
        let looked = files(&each(&saves.theirs)).and_then(|theirs| Ok((state(omoio, &saves, &theirs, &mut memory)?, theirs)));
        match looked {
            Ok((State::Here, _)) => {}
            Ok((_, theirs)) if theirs.is_empty() => {}
            Ok((state, theirs)) => {
                let both = if let State::Both(ours, old) = state { Some((ours, old)) } else { None };
                let bytes = theirs.iter().map(|file| file.bytes).sum();
                offer(items, &mut card.saves, name, bytes, both, Thing::Saves(saves));
            }
            Err(why) => {
                crate::omoio_log::line(&format!("Bring over: couldn't read a save: {why}"));
                card.problems.push(format!("{name}: Omoio couldn't read its saves, so they stay where they are."));
            }
        }
    }

    for set in holds.trophies {
        let Ok(held) = std::fs::read(set.folder.join("TROPUSR.DAT")) else {
            continue;
        };
        let (kind, print) = (format!("trophies:{}", set.id), sha256(&held));
        if omoio_has_trophies(&set) {
            if std::fs::read(set.into.join("TROPUSR.DAT")).is_ok_and(|ours| ours == held) {
                memory.add(&kind, &print);
            }
            card.trophies_stay += usize::from(!memory.has(&kind, &print));
            continue;
        }
        let bytes = saves::size(&set.folder);
        offer(items, &mut card.trophies, set.name.clone().unwrap_or_else(|| set.id.clone()), bytes, None, Thing::Set(set));
    }

    card.ask_figures = holds.figures.is_none();
    if let Some(folder) = holds.figures {
        let held = |figure: &PathBuf| std::fs::read(figure).ok().map(|bytes| sha256(&bytes));
        let mut have: HashSet<String> = portal_menu::figure_files(&omoio.data().join("figures"), true).iter().filter_map(held).collect();
        have.extend(items.iter().filter_map(|item| if let Thing::Figure(figure) = &item.thing { held(figure) } else { None }));
        for figure in portal_menu::figure_files(&folder, picked_figures) {
            let Some(print) = held(&figure) else { continue };
            if have.insert(print.clone()) && !memory.has("figure", &print) {
                let name = figure.file_stem().unwrap_or_default().to_string_lossy().into_owned();
                let bytes = saves::size(&figure);
                offer(items, &mut card.figures, name, bytes, None, Thing::Figure(figure));
            }
        }
    }

    card.problems.extend(holds.problem);
    let drives: BTreeSet<String> = holds.away.iter().map(|place| drive(place)).collect();
    card.problems.extend(drives.iter().map(|drive| {
        format!("Some of your games are on drive {drive}, which isn't connected. Connect it, then look again.")
    }));
    card.problems.extend(match encrypted {
        0 => None,
        1 => Some("1 disc image was left out: encrypted, and RPCS3 needs the key file that came with the dump beside it, named like the image and ending .dkey.".to_string()),
        _ => Some(format!("{encrypted} disc images were left out: encrypted, and RPCS3 needs the key file that came with each dump beside it, named like the image and ending .dkey.")),
    });
    card.problems.extend(match without_keys {
        0 => None,
        1 => Some("1 Wii U disc image was left out: Cemu needs your keys file for it, which you add on the Emulators screen.".to_string()),
        _ => Some(format!("{without_keys} Wii U disc images were left out: Cemu needs your keys file for them, which you add on the Emulators screen.")),
    });
    card.problems.extend(match same_name {
        0 => None,
        1 => Some("1 Wii U disc image was left out: another game's file has the same name. Rename it after its game, then look again.".to_string()),
        _ => Some(format!("{same_name} Wii U disc images were left out: another game's file has the same name. Rename each after its game, then look again.")),
    });
    (card.stays, card.users, card.user) = (holds.stays, holds.users, holds.user);
    Ok(card)
}

/// What came over, for the summary.
#[derive(Serialize, Debug, Default, PartialEq)]
pub struct Brought {
    /// The emulator that has to be closed first. Nothing was done.
    open: Option<&'static str>,
    keys: usize,
    games: usize,
    saves: usize,
    /// Old saves now among the copies kept for their game, because Omoio's
    /// own stays in use.
    kept: usize,
    trophies: usize,
    figures: usize,
    ps3_saves: bool,
    /// What didn't come over, each with why.
    failed: Vec<(String, String)>,
    stopped: bool,
    /// Why it stopped by itself.
    why: Option<String>,
    /// How many of the library's games are inside each old emulator's
    /// folders, and would go with them.
    inside: Vec<(&'static str, usize)>,
}

enum Saved {
    Copied,
    /// Kept as a copy, with Omoio's own still in use.
    Kept,
    Nothing,
}

/// A copy of the old saves on its way in, changed for Omoio's emulator. Goes
/// again when it is done with.
struct Staged(PathBuf);

impl Drop for Staged {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

impl Staged {
    fn saves(omoio: &dyn Omoio, saves: &OldSaves) -> Result<Option<(Staged, Vec<SaveFolder>)>, String> {
        let Some(adapt) = &saves.adapt else {
            return Ok(None);
        };
        let staged = Staged(omoio.data().join("bringing-saves"));
        let _ = std::fs::remove_dir_all(&staged.0);
        saves::fill(&saves.theirs, &staged.0)?;
        adapt(&staged.0)?;
        let mut folders = Vec::new();
        for part in std::fs::read_dir(&staged.0).map_err(|why| why.to_string())?.flatten() {
            let inside = std::fs::read_dir(part.path()).map_err(|why| why.to_string())?;
            let kept_as = part.file_name().to_string_lossy().into_owned();
            folders.push(SaveFolder { kept_as, path: part.path(), saves: inside.flatten().map(|save| save.path()).collect() });
        }
        Ok(Some((staged, folders)))
    }
}

fn logged(why: String) -> String {
    crate::omoio_log::line(&format!("Bring over: {why}"));
    COULDNT_READ.to_string()
}

/// Brings one game's saves over. What Omoio has is looked at again, since
/// the game may have been played, or come from another old copy, since the
/// list was made.
fn bring_saves(omoio: &dyn Omoio, library: &Library, item: &Item, saves: &OldSaves, use_theirs: bool, memory: &mut Memory) -> Result<Saved, String> {
    let theirs = each(&saves.theirs);
    let before = files(&theirs).map_err(logged)?;
    let print = fingerprint(&before).map_err(logged)?;
    let same_still = || match files(&theirs) {
        Ok(now) if now == before => Ok(()),
        _ => Err(CHANGED.to_string()),
    };
    // Whatever went wrong, a save that changed meanwhile is the reason to give.
    let failed = |why: String| if same_still().is_err() { CHANGED.to_string() } else { logged(why) };

    let state = state(omoio, saves, &before, memory).map_err(logged)?;
    if state == State::Here {
        return Ok(Saved::Nothing);
    }
    let staged = Staged::saves(omoio, saves).map_err(failed)?;
    let folders = staged.as_ref().map_or(&saves.theirs, |(_, folders)| folders);
    let done = if state == State::New {
        let place = |folder: &SaveFolder| Some((omoio.save_folder(saves, &folder.kept_as)?, folder.saves.clone()));
        let places: Option<Vec<_>> = folders.iter().map(place).collect();
        let into = places.ok_or_else(|| logged("a save has no place in Omoio's emulator".to_string()))?;
        let pairs: Vec<(PathBuf, PathBuf)> = into
            .into_iter()
            .flat_map(|(into, saves)| saves.into_iter().map(move |save| (save.clone(), into.join(save.file_name().unwrap_or_default()))))
            .collect();
        // One card or folder can hold every game's saves.
        if pairs.iter().any(|(_, into)| saves::size(into) > 0) {
            return Err("Another game's save in Omoio has the same name, so this one was left out.".to_string());
        }
        saves::put_all_in(&omoio.data(), &pairs, &same_still).map_err(|_| failed("a save couldn't be put in its place".to_string()))?;
        Saved::Copied
    } else {
        let game = library.games().iter().find(|game| omoio.is_for(saves, game));
        let game = game.ok_or_else(|| format!("Add {} to your library, then bring over again.", item.name))?;
        let kept = saves::take_as(folders, &omoio.backups(game)?, Some(saves::BROUGHT), &same_still).map_err(failed)?;
        if use_theirs {
            omoio.restore(game, kept.made)?;
        }
        if use_theirs { Saved::Copied } else { Saved::Kept }
    };
    memory.add(&format!("save:{}", saves.id), &print);
    Ok(done)
}

fn bring_set(omoio: &dyn Omoio, set: &OldSet, memory: &mut Memory) -> Result<bool, String> {
    if omoio_has_trophies(set) {
        return Ok(false);
    }
    let theirs = [(String::new(), set.folder.clone())];
    let before = files(&theirs).map_err(logged)?;
    let held = std::fs::read(set.folder.join("TROPUSR.DAT")).map_err(|why| logged(why.to_string()))?;
    let same_still = || match files(&theirs) {
        Ok(now) if now == before => Ok(()),
        _ => Err(CHANGED.to_string()),
    };
    saves::put_all_in(&omoio.data(), &[(set.folder.clone(), set.into.clone())], &same_still)
        .map_err(|_| if same_still().is_err() { CHANGED.to_string() } else { logged("trophies couldn't be put in their place".to_string()) })?;
    memory.add(&format!("trophies:{}", set.id), &sha256(&held));
    Ok(true)
}

fn bring_figure(omoio: &dyn Omoio, figure: &Path, memory: &mut Memory) -> Result<bool, String> {
    let held = std::fs::read(figure).map_err(|why| logged(why.to_string()))?;
    let added = portal_menu::add_one(&omoio.data().join("figures"), figure).map_err(logged)?;
    memory.add("figure", &sha256(&held));
    Ok(added)
}

/// Room left on a drive once everything is in.
const KEPT_FREE: u64 = 1 << 30;

/// "48 MB", rounded up.
fn size(bytes: u64) -> String {
    match bytes.div_ceil(1 << 20) {
        mb if mb >= 10 * 1024 => format!("{} GB", mb.div_ceil(1024)),
        mb => format!("{mb} MB"),
    }
}

/// Why it won't all fit, if it won't. A save in both places is there three
/// times for a moment: its copy, Omoio's kept, and the one going in.
fn no_room(omoio: &dyn Omoio, items: &[(usize, Item)]) -> Option<String> {
    let mut needs: BTreeMap<String, (PathBuf, u64)> = BTreeMap::new();
    for (_, item) in items {
        let into = match &item.thing {
            Thing::Saves(saves) => saves.theirs.first().and_then(|folder| omoio.save_folder(saves, &folder.kept_as)),
            Thing::Set(set) => Some(set.into.clone()),
            Thing::Figure(_) => Some(omoio.data()),
            Thing::Game(_) | Thing::Keys(_) => None,
        };
        let Some(into) = into else { continue };
        needs.entry(drive(&into)).or_insert((into, 0)).1 += item.bytes;
        if item.both {
            needs.entry(drive(&omoio.data())).or_insert((omoio.data(), 0)).1 += 2 * item.bytes;
        }
    }
    needs.into_iter().find_map(|(drive, (into, needed))| {
        let free = free_space(&into)?;
        (free < needed + KEPT_FREE).then(|| {
            let (needed, free) = (size(needed), size(free));
            format!("{needed} to copy, {free} free on drive {drive}. Untick something or make room.")
        })
    })
}

/// Why nothing more can be brought, when one thing couldn't be.
fn must_stop(name: &str, from: &Path, omoio: &dyn Omoio, bytes: u64) -> Option<String> {
    if drive_is_away(from) {
        return Some(format!(
            "Omoio lost the drive your old {name} is on. What was copied before that is in place. Connect it, then press Bring over again."
        ));
    }
    free_space(&omoio.data()).is_some_and(|free| free < bytes + (1 << 20)).then(|| {
        "The drive is full. What was copied is in place and nothing is half copied. Make room, then press Bring over again.".to_string()
    })
}

/// Brings `items` over, each with the number the screen has for it, and uses
/// the old save for the games in `use_theirs`. `may_go` is asked before each
/// thing is copied. Looks at `cancel` between them, so each is whole.
fn bring(
    omoio: &dyn Omoio,
    copies: &[OldCopy],
    items: Vec<(usize, Item)>,
    use_theirs: &HashSet<usize>,
    may_go: &mut dyn FnMut(&Item) -> Result<(), String>,
    say: Say,
    cancel: &AtomicBool,
) -> Result<Brought, String> {
    if let Some(why) = no_room(omoio, &items) {
        return Err(why);
    }
    let mut brought = Brought::default();
    let mut memory = Memory::load(omoio);
    let library_file = omoio.data().join("library.json");
    let mut rest = Vec::new();
    let mut games = Vec::new();
    // The keys and games first: a save that is in both places is kept with
    // its game.
    for (id, item) in items {
        match item.thing {
            Thing::Keys(keys) => match (keys.add)() {
                Ok(added) => brought.keys += added,
                Err(why) => brought.failed.push((item.name, why)),
            },
            Thing::Game(game) => games.push(game),
            _ => rest.push((id, item)),
        }
    }
    if !games.is_empty() {
        say("games", 0, 0);
        brought.games = commands::add_found(&library_file, games)?;
    }

    let library = Library::load(&library_file);
    let stage = |thing: &Thing| match thing {
        Thing::Saves(_) => "saves",
        Thing::Set(_) => "trophies",
        _ => "figures",
    };
    let mut totals: BTreeMap<&str, (usize, usize)> = BTreeMap::new();
    rest.iter().for_each(|(_, item)| totals.entry(stage(&item.thing)).or_default().1 += 1);
    for (id, item) in rest {
        if cancel.load(Ordering::Relaxed) {
            brought.stopped = true;
            break;
        }
        if let Err(why) = may_go(&item) {
            brought.why = Some(why);
            break;
        }
        let stage = stage(&item.thing);
        let count = totals.entry(stage).or_default();
        count.0 += 1;
        say(stage, count.0, count.1);

        let mut from = PathBuf::new();
        let done = match &item.thing {
            Thing::Saves(saves) => {
                from.clone_from(&saves.theirs[0].path);
                bring_saves(omoio, &library, &item, saves, use_theirs.contains(&id), &mut memory).map(|saved| match saved {
                    Saved::Copied => {
                        brought.saves += 1;
                        brought.ps3_saves |= saves.console == Console::Ps3;
                    }
                    Saved::Kept => brought.kept += 1,
                    Saved::Nothing => {}
                })
            }
            Thing::Set(set) => {
                from.clone_from(&set.folder);
                bring_set(omoio, set, &mut memory).map(|came| brought.trophies += usize::from(came))
            }
            Thing::Figure(figure) => {
                from.clone_from(figure);
                bring_figure(omoio, figure, &mut memory).map(|came| brought.figures += usize::from(came))
            }
            Thing::Game(_) | Thing::Keys(_) => Ok(()),
        };
        if let Err(why) = done {
            let name = emulator_name(&copies[item.copy]);
            if let Some(why) = must_stop(name, &from, omoio, item.bytes) {
                brought.why = Some(why);
                break;
            }
            let why = match why.as_str() {
                CHANGED => format!("{name} changed this save while it was copied. Close {name}, then press Bring over again."),
                _ => why,
            };
            brought.failed.push((item.name, why));
        }
    }
    Ok(brought)
}

fn emulator_name(copy: &OldCopy) -> &'static str {
    for_console(copy.console).map_or("", |backend| backend.name())
}

/// How many of the library's games are in the folders of each old emulator.
fn games_inside(copies: &[OldCopy], library: &Library) -> Vec<(&'static str, usize)> {
    let mut inside: BTreeMap<&'static str, usize> = BTreeMap::new();
    for copy in copies {
        let folders = [Some(copy.data.as_path()), copy.program.as_deref().and_then(Path::parent)];
        let is_in = |game: &&Game| game.is_set_up() && folders.iter().flatten().any(|folder| is_inside(&game.path, folder));
        *inside.entry(emulator_name(copy)).or_default() += library.games().iter().filter(is_in).count();
    }
    inside.into_iter().filter(|(_, count)| *count > 0).collect()
}

/// An old emulator found on this PC, or picked.
#[derive(Serialize)]
pub struct OldEmulator {
    copy: usize,
    name: &'static str,
    console: Console,
    folder: String,
}

fn local(app: &AppHandle) -> Result<PathBuf, String> {
    Ok(app.path().local_data_dir().map_err(|why| why.to_string())?.join("Omoio"))
}

/// Notes a copy once, however many ways lead to it.
fn note(copies: &mut Vec<OldCopy>, copy: OldCopy) -> usize {
    let real = |folder: &Path| folder.canonicalize().unwrap_or_else(|_| folder.to_path_buf());
    match copies.iter().position(|known| real(&known.data) == real(&copy.data)) {
        Some(at) => {
            let known = &mut copies[at];
            known.program = known.program.take().or(copy.program);
            at
        }
        None => {
            copies.push(copy);
            copies.len() - 1
        }
    }
}

fn shown(at: usize, copy: &OldCopy) -> OldEmulator {
    OldEmulator { copy: at, name: emulator_name(copy), console: copy.console, folder: copy.data.to_string_lossy().into_owned() }
}

/// The emulators the player had before, where Windows says they are. Reads
/// nothing in them.
#[tauri::command]
pub async fn old_emulators(app: AppHandle) -> Result<Vec<OldEmulator>, String> {
    commands::off_the_window(move || {
        let own = local(&app)?;
        let found: Vec<OldCopy> = all().iter().flat_map(|backend| backend.old_copies(&app)).collect();
        let mut old = old();
        for copy in found.into_iter().filter(|copy| !is_inside(&copy.data, &own)) {
            note(&mut old.copies, copy);
        }
        Ok(old.copies.iter().enumerate().filter(|(_, copy)| copy.data.exists()).map(|(at, copy)| shown(at, copy)).collect())
    })
    .await?
}

/// Takes the emulator in a folder the player picked.
#[tauri::command]
pub async fn choose_old_emulator(app: AppHandle, path: String) -> Result<OldEmulator, String> {
    commands::off_the_window(move || {
        let (own, picked) = (local(&app)?, PathBuf::from(path));
        for backend in all() {
            let Some(copy) = backend.old_copy(&app, &picked) else { continue };
            if is_inside(&picked, &own) || copy.as_ref().is_ok_and(|copy| is_inside(&copy.data, &own)) {
                return Err(format!("That's Omoio's own {}. Choose the one you had before.", backend.name()));
            }
            let mut old = old();
            let at = note(&mut old.copies, copy?);
            return Ok(shown(at, &old.copies[at]));
        }
        Err("This doesn't look like RPCS3, Dolphin or Cemu. Choose the folder the program is in.".to_string())
    })
    .await?
}

/// What was chosen on one old emulator's card.
#[derive(Deserialize)]
pub struct Choice {
    copy: usize,
    /// Whose saves, for one with several users.
    user: Option<String>,
    /// The folder its figures are in, for one that doesn't remember.
    figures: Option<PathBuf>,
}

#[derive(Serialize, Default)]
pub struct Look {
    /// The emulator that has to be closed first. Nothing was read.
    open: Option<&'static str>,
    cards: Vec<Card>,
    /// The room on the drive Omoio's emulators are on.
    drive: String,
    free: Option<u64>,
}

/// Whether the old emulator runs. When only its data is known, any program
/// of its name that isn't Omoio's could be it.
fn is_open(copy: &OldCopy, own: &Path) -> bool {
    let real = |path: &Path| path.canonicalize().unwrap_or_else(|_| path.to_path_buf());
    processes::named(copy.exe).iter().any(|running| match &copy.program {
        Some(program) => real(running) == real(program),
        None => !is_inside(running, own),
    })
}

#[derive(Serialize, Clone)]
struct Progress {
    stage: &'static str,
    done: usize,
    total: usize,
}

/// Tells the screen how far it is, at most ten times a second.
fn teller(app: &AppHandle) -> impl FnMut(&'static str, usize, usize) + '_ {
    let mut last: Option<(Instant, &'static str)> = None;
    move |stage, done, total| {
        if last.is_some_and(|(when, before)| before == stage && when.elapsed() < Duration::from_millis(100)) {
            return;
        }
        last = Some((Instant::now(), stage));
        let _ = app.emit("bring-over-progress", Progress { stage, done, total });
    }
}

/// Everything the old emulators have that Omoio lacks. Changes nothing.
#[tauri::command]
pub async fn look_over(app: AppHandle, choices: Vec<Choice>) -> Result<Look, String> {
    let cancel = app.state::<commands::InstallState>().cancel_import.clone();
    cancel.store(false, Ordering::Relaxed);
    commands::off_the_window(move || {
        let own = local(&app)?;
        let (copies, mut read) = {
            let mut old = old();
            old.items.clear();
            (old.copies.clone(), std::mem::take(&mut old.read))
        };
        let copies: Vec<(usize, OldCopy)> = copies.into_iter().enumerate().filter(|(_, copy)| copy.data.exists()).collect();
        if let Some((_, copy)) = copies.iter().find(|(_, copy)| is_open(copy, &own)) {
            return Ok(Look { open: Some(emulator_name(copy)), ..Look::default() });
        }
        let library = Library::load(&commands::library_path(&app)?);
        let mut say = teller(&app);
        let mut items = Vec::new();
        let mut cards = Vec::new();
        for (at, mut copy) in copies {
            let Some(backend) = for_console(copy.console) else { continue };
            let choice = choices.iter().find(|choice| choice.copy == at);
            copy.user = choice.and_then(|choice| choice.user.clone());
            let mut card = Card {
                copy: at,
                name: backend.name(),
                console: copy.console,
                folder: copy.data.to_string_lossy().into_owned(),
                installed: backend.detect_version(&app).is_some(),
                ..Card::default()
            };
            if !card.installed {
                cards.push(card);
                continue;
            }
            say("reading", 0, 0);
            let mut holds = match backend.look_through(&app, &copy, &cancel) {
                Ok(holds) => holds,
                Err(why) => {
                    card.problems.push(why);
                    cards.push(card);
                    continue;
                }
            };
            let figures = choice.and_then(|choice| choice.figures.clone());
            let picked = figures.is_some();
            holds.figures = figures.or(holds.figures);
            let mut identify = |path: &Path, new_keys: bool| {
                if let Some(game) = read.get(path) {
                    return Ok(game.clone());
                }
                let refused = crate::backends::refuses(&app, &[path.to_string_lossy().into_owned()]);
                if let Some(why) = refused.filter(|why| !(new_keys && why == NEEDS_KEYS)) {
                    return Err(why);
                }
                let mut game = crate::backends::identify(path)?;
                crate::backends::keep_known_id(&mut game, library.games());
                read.insert(path.to_path_buf(), game.clone());
                Ok(game)
            };
            cards.push(look(&App(app.clone()), card, holds, picked, &library, &mut items, &mut identify, &mut say, &cancel)?);
        }
        let mut old = old();
        (old.items, old.read) = (items, read);
        Ok(Look { open: None, cards, drive: drive(&own), free: free_space(&own) })
    })
    .await?
}

/// Brings over what was ticked, by its number in the last look, using the old
/// save instead of Omoio's for the games in `use_theirs`.
#[tauri::command]
pub async fn bring_over(app: AppHandle, picked: HashSet<usize>, use_theirs: HashSet<usize>) -> Result<Brought, String> {
    let cancel = app.state::<commands::InstallState>().cancel_import.clone();
    cancel.store(false, Ordering::Relaxed);
    commands::move_saves(app.clone(), move || {
        let own = local(&app)?;
        let (copies, items) = {
            let mut old = old();
            (old.copies.clone(), std::mem::take(&mut old.items))
        };
        let items: Vec<(usize, Item)> = items.into_iter().enumerate().filter(|(id, _)| picked.contains(id)).collect();
        let used: BTreeSet<usize> = items.iter().map(|(_, item)| item.copy).collect();
        let used: Vec<OldCopy> = used.into_iter().map(|at| copies[at].clone()).collect();
        if let Some(copy) = used.iter().find(|copy| is_open(copy, &own)) {
            return Ok(Brought { open: Some(emulator_name(copy)), ..Brought::default() });
        }
        for backend in used.iter().filter_map(|copy| for_console(copy.console)) {
            commands::refuse_while_open(&app, backend)?;
        }

        // Asked at most once a second: it goes through every running program.
        let mut asked: Option<Instant> = None;
        let mut may_go = |item: &Item| {
            let Some(backend) = for_console(copies[item.copy].console) else { return Ok(()) };
            if matches!(item.thing, Thing::Figure(_)) || asked.is_some_and(|when| when.elapsed() < Duration::from_secs(1)) {
                return Ok(());
            }
            asked = Some(Instant::now());
            match backend.is_running(&app) {
                true => Err(format!("{0} was opened, so Omoio stopped. Close it, then press Bring over again.", backend.name())),
                false => Ok(()),
            }
        };
        let mut brought =
            bring(&App(app.clone()), &copies, items, &use_theirs, &mut may_go, &mut teller(&app), &cancel)?;
        crate::own_folders::mark(&app);
        brought.inside = games_inside(&used, &Library::load(&commands::library_path(&app)?));
        Ok(brought)
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::backends::old_places::tests::Folder;
    use crate::backends::{cemu, dolphin, rpcs3};
    use crate::core::trophies::tests::tropusr;

    /// An Omoio made of folders: `omoio` for its own things and
    /// `omoio/emulators/<console>/<id>/<kept_as>` for each game's saves.
    struct Here(PathBuf);

    impl Here {
        fn new(at: &Folder) -> Self {
            let here = Here(at.0.join("omoio"));
            std::fs::create_dir_all(&here.0).unwrap();
            here
        }

        fn place(&self, saves: &OldSaves) -> PathBuf {
            self.0.join("emulators").join(saves.console.short()).join(&saves.id)
        }

        fn has(&self, game: Game) {
            Library::edit(&self.0.join("library.json"), |library| {
                library.upsert(game);
                Ok(())
            })
            .unwrap();
        }

        fn copies(&self, id: &str) -> Vec<saves::Backup> {
            saves::list_in(&self.0.join("saves").join(id))
        }
    }

    fn inside(folder: &Path) -> Vec<PathBuf> {
        let mut found: Vec<_> = std::fs::read_dir(folder).into_iter().flatten().flatten().map(|entry| entry.path()).collect();
        found.sort();
        found
    }

    impl Omoio for Here {
        fn data(&self) -> PathBuf {
            self.0.clone()
        }

        fn saved(&self, saves: &OldSaves) -> Vec<SaveFolder> {
            let part = |path: PathBuf| SaveFolder {
                kept_as: path.file_name().unwrap().to_string_lossy().into_owned(),
                saves: inside(&path),
                path,
            };
            inside(&self.place(saves)).into_iter().map(part).filter(|part| !part.saves.is_empty()).collect()
        }

        fn save_folder(&self, saves: &OldSaves, kept_as: &str) -> Option<PathBuf> {
            Some(self.place(saves).join(kept_as))
        }

        fn is_for(&self, saves: &OldSaves, game: &Game) -> bool {
            game.console == saves.console && game.title_id.starts_with(&saves.id)
        }

        fn backups(&self, game: &Game) -> Result<PathBuf, String> {
            Ok(self.0.join("saves").join(&game.title_id))
        }

        fn restore(&self, game: &Game, made: u64) -> Result<(), String> {
            let saves =
                OldSaves { console: game.console, id: game.title_id.clone(), name: None, theirs: Vec::new(), adapt: None };
            let (place, now) = (self.place(&saves), self.saved(&saves));
            let folder = |kept_as: &str| Some(place.join(kept_as));
            let note = self.0.join("moving-saves.json");
            saves::restore_in(&note, &self.backups(game)?, made, &now, &folder, &|_, _| false, &|_, _| true)
        }
    }

    const GAME: &str = "BLES01689";
    const SAVE: &str = "RPCS3/dev_hdd0/home/00000001/savedata";
    const TROPHIES: &str = "RPCS3/dev_hdd0/home/00000001/trophy";

    fn save(at: &Folder, name: &str, held: &str) {
        at.file(&format!("{SAVE}/{name}/PARAM.SFO"), &rpcs3::old::tests::save_sfo(name));
        at.file(&format!("{SAVE}/{name}/DATA.BIN"), held.as_bytes());
    }

    fn rpcs3(at: &Folder) -> OldCopy {
        at.file("RPCS3/rpcs3.exe", b"");
        at.file("RPCS3/config/games.yml", format!("{GAME}: {}/RPCS3/games/One/\n", at.0.display()).replace('\\', "/").as_bytes());
        std::fs::create_dir_all(at.0.join("RPCS3/games/One")).unwrap();
        save(at, GAME, "theirs");
        rpcs3::old::picked(&at.0.join("RPCS3"), None).unwrap().unwrap()
    }

    fn held_by(old: &OldCopy, omoio: &Path) -> Holds {
        let cancel = AtomicBool::new(false);
        match old.console {
            Console::Ps3 => rpcs3::old::look(old, &omoio.join("home"), true),
            Console::WiiU => cemu::old::look(old, &omoio.join("cemu"), &cancel),
            _ => dolphin::old::look(old, &cancel),
        }
    }

    fn a_game(path: &Path) -> Game {
        let mut game = Game::not_set_up(Console::Ps3, GAME.to_string(), "One".to_string());
        game.path = path.to_path_buf();
        game
    }

    fn look_at(here: &Here, copies: &[OldCopy]) -> (Vec<Card>, Vec<Item>) {
        let mut items = Vec::new();
        let library = Library::load(&here.0.join("library.json"));
        let mut cards = Vec::new();
        for (copy, old) in copies.iter().enumerate() {
            let card = Card { copy, name: emulator_name(old), console: old.console, ..Card::default() };
            let mut read = |path: &Path, _: bool| Ok(a_game(path));
            let holds = held_by(old, &here.0);
            cards.push(
                look(here, card, holds, false, &library, &mut items, &mut read, &mut |_, _, _| {}, &AtomicBool::new(false)).unwrap(),
            );
        }
        (cards, items)
    }

    /// Looks, then brings everything, with the old save for every game in
    /// both when `use_theirs`. Checks each time that nothing old changed.
    fn bring_all(at: &Folder, here: &Here, copies: &[OldCopy], use_theirs: bool) -> Brought {
        let before = everything_old(at);
        let (_, items) = look_at(here, copies);
        let theirs = items.iter().enumerate().filter(|(_, item)| use_theirs && item.both).map(|(id, _)| id).collect();
        let items = items.into_iter().enumerate().collect();
        let cancel = AtomicBool::new(false);
        let brought = bring(here, copies, items, &theirs, &mut |_| Ok(()), &mut |_, _, _| {}, &cancel).unwrap();
        assert!(everything_old(at) == before, "the old emulator is only read");
        brought
    }

    /// Every file and folder that isn't Omoio's, with what is in it and when
    /// it was changed.
    fn everything_old(at: &Folder) -> Vec<(PathBuf, SystemTime, Vec<u8>)> {
        let mut found = Vec::new();
        let mut left: Vec<PathBuf> = inside(&at.0).into_iter().filter(|path| !path.ends_with("omoio")).collect();
        while let Some(path) = left.pop() {
            let about = path.metadata().unwrap();
            let held = if about.is_dir() { Vec::new() } else { std::fs::read(&path).unwrap() };
            if about.is_dir() {
                left.extend(inside(&path));
            }
            found.push((path, about.modified().unwrap(), held));
        }
        found.sort();
        found
    }

    fn all_files(folder: &Path) -> Vec<String> {
        let mut found = Vec::new();
        let mut left = vec![folder.to_path_buf()];
        while let Some(next) = left.pop() {
            for path in inside(&next) {
                if path.is_dir() { left.push(path) } else { found.push(path.to_string_lossy().replace('\\', "/")) }
            }
        }
        found
    }

    fn ours(here: &Here, name: &str) -> PathBuf {
        here.0.join("emulators/PS3").join(&name[..9]).join("00000001").join(name).join("DATA.BIN")
    }

    fn write(path: &Path, held: &str) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, held).unwrap();
    }

    #[test]
    fn everything_from_every_emulator_comes_over_once() {
        let at = Folder::new("bring-all");
        let here = Here::new(&at);
        let old_rpcs3 = rpcs3(&at);
        at.file(&format!("{TROPHIES}/NPWR00001_00/TROPUSR.DAT"), &tropusr(&[(0, Some(5))]));
        at.file("Dolphin/Dolphin.exe", b"");
        at.file("Dolphin/portable.txt", b"");
        at.file("Dolphin/User/Config/Dolphin.ini", b"[Core]\nSlotA = 8\n");
        at.file("Dolphin/User/GC/EUR/Card A/a.gci", &dolphin::old::tests::whole_gci("GZLP", "zelda", "Zelda"));
        at.file("Dolphin/User/Wii/title/00010000/53535045/data/save.bin", b"spyro");
        at.file("Dolphin/User/Skylanders/Spyro.sky", &[7; 1024]);
        at.file("Dolphin/User/Skylanders/half.sky", &[7; 1023]);
        let old_dolphin = dolphin::old::picked(&at.0.join("Dolphin/User"), &Default::default()).unwrap().unwrap();
        let copies = [old_rpcs3, old_dolphin, cemu::old::tests::cemu(&at)];

        let brought = bring_all(&at, &here, &copies, false);
        let expected =
            Brought { keys: 1, games: 1, saves: 4, trophies: 1, figures: 1, ps3_saves: true, ..Brought::default() };
        assert_eq!(brought, expected);
        assert_eq!(std::fs::read(ours(&here, GAME)).unwrap(), b"theirs");
        let emulators = here.0.join("emulators");
        for file in [
            "GameCube/GZLP/EUR/a.gci",
            "Wii/SSPE/00010000/data/save.bin",
            "Wii U/0005000010172700/user/80000001/game.dat",
            "Wii U/0005000010172700/title/meta/meta.xml",
        ] {
            assert!(emulators.join(file).is_file(), "{file}");
        }
        assert!(here.0.join("home/trophy/NPWR00001_00/TROPUSR.DAT").is_file());
        assert!(here.0.join("figures/Spyro.sky").is_file());
        let left: Vec<_> = all_files(&here.0).into_iter().filter(|file| file.contains("omoio-part") || file.contains("bringing")).collect();
        assert!(left.is_empty(), "{left:?}");
        assert!(!all_files(&here.0).iter().any(|file| file.contains("account.dat")));

        let (_, again) = look_at(&here, &copies);
        assert!(again.is_empty(), "nothing is new the second time");
        assert_eq!(games_inside(&copies, &Library::load(&here.0.join("library.json"))), [("RPCS3", 1)]);
    }

    #[test]
    fn omoios_save_stays_in_use_and_the_old_one_is_kept() {
        let at = Folder::new("bring-keep");
        let here = Here::new(&at);
        let old = [rpcs3(&at)];
        write(&ours(&here, GAME), "omoio's");
        let (cards, _) = look_at(&here, &old);
        assert!(cards[0].saves[0].both.is_some());
        let brought = bring_all(&at, &here, &old, false);
        assert_eq!((brought.saves, brought.kept, brought.failed.len()), (0, 1, 0));
        assert_eq!(std::fs::read(ours(&here, GAME)).unwrap(), b"omoio's");
        let kept = here.copies(GAME);
        assert!(kept.len() == 1 && kept[0].brought);
        assert!(look_at(&here, &old).1.is_empty(), "it isn't asked twice");

        write(&ours(&here, GAME), "played on in Omoio");
        assert!(look_at(&here, &old).1.is_empty(), "still nothing new in the old one");
        save(&at, GAME, "played on in the old one");
        let (cards, _) = look_at(&here, &old);
        assert!(cards[0].saves.len() == 1 && cards[0].saves[0].both.is_some());
    }

    #[test]
    fn the_old_save_is_used_when_asked_for_and_omoios_is_kept() {
        let at = Folder::new("bring-use");
        let here = Here::new(&at);
        let old = [rpcs3(&at)];
        write(&ours(&here, GAME), "omoio's");
        assert_eq!(bring_all(&at, &here, &old, true).saves, 1);
        assert_eq!(std::fs::read(ours(&here, GAME)).unwrap(), b"theirs");
        let kept = here.0.join("saves").join(GAME);
        let held: Vec<_> = here.copies(GAME).iter().map(|copy| {
            std::fs::read_to_string(kept.join(copy.made.to_string()).join("00000001").join(GAME).join("DATA.BIN")).unwrap()
        }).collect();
        assert_eq!(held.len(), 2);
        assert!(held.contains(&"omoio's".to_string()) && held.contains(&"theirs".to_string()));
    }

    /// Cemu's needs its account put right on the way into the list too.
    #[test]
    fn a_wii_u_save_in_both_places_is_kept_under_omoios_account() {
        let at = Folder::new("bring-cemu-both");
        let here = Here::new(&at);
        let old = [cemu::old::tests::cemu(&at)];
        let id = cemu::old::tests::GAME;
        here.has(Game::not_set_up(Console::WiiU, id.to_string(), "Trap Team".to_string()));
        let ours = here.0.join("emulators/Wii U").join(id).join("user/80000001/game.dat");
        write(&ours, "omoio's");
        assert_eq!(bring_all(&at, &here, &old, true).saves, 1);
        assert_eq!(std::fs::read(ours).unwrap(), b"theirs");
        assert_eq!(here.copies(id).len(), 2);
    }

    #[test]
    fn a_save_in_both_places_needs_its_game_to_be_kept_with() {
        let at = Folder::new("bring-no-game");
        let here = Here::new(&at);
        let old = [rpcs3(&at)];
        save(&at, "BLUS30001", "theirs");
        write(&ours(&here, "BLUS30001"), "omoio's");
        let brought = bring_all(&at, &here, &old, true);
        assert_eq!(brought.failed, [("A Game".to_string(), "Add A Game to your library, then bring over again.".to_string())]);
        assert_eq!(std::fs::read(ours(&here, "BLUS30001")).unwrap(), b"omoio's");
        assert_eq!(brought.saves, 1, "the rest still comes");
    }

    #[test]
    fn some_of_a_games_saves_in_omoio_counts_as_both() {
        let at = Folder::new("bring-some");
        let here = Here::new(&at);
        let old = [rpcs3(&at)];
        save(&at, "BLES01689-2", "second");
        for file in ["PARAM.SFO", "DATA.BIN"] {
            let to = ours(&here, GAME).with_file_name(file);
            std::fs::create_dir_all(to.parent().unwrap()).unwrap();
            std::fs::copy(at.0.join(SAVE).join(GAME).join(file), to).unwrap();
        }
        assert!(look_at(&here, &old).0[0].saves[0].both.is_some());
        std::fs::remove_dir_all(at.0.join(SAVE).join("BLES01689-2")).unwrap();
        assert!(look_at(&here, &old).0[0].saves.is_empty(), "the same in both");
    }

    #[test]
    fn stopping_leaves_each_game_whole_and_the_next_time_brings_the_rest() {
        let at = Folder::new("bring-stop");
        let here = Here::new(&at);
        let old = [rpcs3(&at)];
        save(&at, "BLES09002", "two");
        save(&at, "BLES09003", "three");
        let (_, items) = look_at(&here, &old);
        let cancel = AtomicBool::new(false);
        let mut say = |stage: &str, _, _| {
            if stage == "saves" {
                cancel.store(true, Ordering::Relaxed);
            }
        };
        let items = items.into_iter().enumerate().collect();
        let brought = bring(&here, &old, items, &HashSet::new(), &mut |_| Ok(()), &mut say, &cancel).unwrap();
        assert!(brought.stopped);
        assert_eq!((brought.games, brought.saves), (1, 1));
        assert_eq!(std::fs::read(ours(&here, GAME)).unwrap(), b"theirs");
        assert!(!ours(&here, "BLES09002").exists() && !ours(&here, "BLES09003").exists());
        assert!(!all_files(&here.0).iter().any(|file| file.contains("omoio-part") || file.contains("moving-saves")));

        let rest = bring_all(&at, &here, &old, false);
        assert_eq!((rest.games, rest.saves), (0, 2));
    }

    #[test]
    fn omoios_emulator_opened_meanwhile_stops_it() {
        let at = Folder::new("bring-opened");
        let here = Here::new(&at);
        let old = [rpcs3(&at)];
        let items = look_at(&here, &old).1.into_iter().enumerate().collect();
        let mut opened = |_: &Item| Err("opened".to_string());
        let brought =
            bring(&here, &old, items, &HashSet::new(), &mut opened, &mut |_, _, _| {}, &AtomicBool::new(false)).unwrap();
        assert_eq!((brought.why.as_deref(), brought.saves), (Some("opened"), 0));
    }

    #[test]
    fn a_save_that_cant_be_read_leaves_omoios_as_it_was() {
        use std::os::windows::fs::OpenOptionsExt;
        let at = Folder::new("bring-held");
        let here = Here::new(&at);
        let old = [rpcs3(&at)];
        write(&ours(&here, GAME), "omoio's");
        let items: Vec<_> = look_at(&here, &old).1.into_iter().enumerate().collect();
        let theirs = items.iter().filter(|(_, item)| item.both).map(|(id, _)| *id).collect();
        let held = std::fs::OpenOptions::new().read(true).share_mode(0).open(at.0.join(SAVE).join(GAME).join("DATA.BIN")).unwrap();
        let brought =
            bring(&here, &old, items, &theirs, &mut |_| Ok(()), &mut |_, _, _| {}, &AtomicBool::new(false)).unwrap();
        drop(held);
        assert_eq!(brought.failed, [("One".to_string(), COULDNT_READ.to_string())]);
        assert_eq!(std::fs::read(ours(&here, GAME)).unwrap(), b"omoio's");
        assert!(here.copies(GAME).is_empty());
    }

    /// `adapt` runs once the copy is made, so it stands in for the old
    /// emulator saving right then.
    #[test]
    fn a_save_that_changes_while_it_is_copied_is_thrown_away() {
        let at = Folder::new("bring-changes");
        let here = Here::new(&at);
        let old = [rpcs3(&at)];
        let file = at.0.join(SAVE).join(GAME).join("DATA.BIN");
        let mut items: Vec<_> = look_at(&here, &old).1.into_iter().enumerate().collect();
        for (_, item) in &mut items {
            if let Thing::Saves(saves) = &mut item.thing {
                let file = file.clone();
                saves.adapt = Some(Box::new(move |_: &Path| std::fs::write(&file, "saved again").map_err(|why| why.to_string())));
            }
        }
        let brought =
            bring(&here, &old, items, &HashSet::new(), &mut |_| Ok(()), &mut |_, _, _| {}, &AtomicBool::new(false)).unwrap();
        assert!(brought.failed[0].1.starts_with("RPCS3 changed this save while it was copied."));
        assert!(!ours(&here, GAME).exists());
        assert!(!all_files(&here.0).iter().any(|file| file.contains("omoio-part") || file.contains("bringing")));
    }

    #[test]
    fn a_link_inside_a_save_leaves_it_out_and_says_so() {
        use std::os::windows::process::CommandExt;
        let at = Folder::new("bring-link");
        let here = Here::new(&at);
        let old = [rpcs3(&at)];
        std::fs::create_dir_all(at.0.join("elsewhere")).unwrap();
        let link = at.0.join(SAVE).join(GAME).join("more");
        let made = std::process::Command::new("cmd")
            .args(["/c", "mklink", "/J"])
            .arg(link.to_string_lossy().replace('/', "\\"))
            .arg(at.0.join("elsewhere"))
            .creation_flags(0x0800_0000)
            .output()
            .unwrap();
        assert!(made.status.success());
        let (cards, _) = look_at(&here, &old);
        std::fs::remove_dir(&link).unwrap();
        assert!(cards[0].saves.is_empty());
        assert_eq!(cards[0].problems, ["One: Omoio couldn't read its saves, so they stay where they are."]);
    }

    #[test]
    fn trophies_omoio_has_unlocked_stay() {
        let at = Folder::new("bring-trophies");
        let here = Here::new(&at);
        let old = [rpcs3(&at)];
        let theirs = tropusr(&[(0, Some(5)), (1, None)]);
        for id in ["NPWR00001_00", "NPWR00002_00"] {
            at.file(&format!("{TROPHIES}/{id}/TROPUSR.DAT"), &theirs);
        }
        // What RPCS3 makes the first time a game starts, and one played.
        at.file("omoio/home/trophy/NPWR00001_00/TROPUSR.DAT", &tropusr(&[(0, None), (1, None)]));
        let played = at.file("omoio/home/trophy/NPWR00002_00/TROPUSR.DAT", &tropusr(&[(0, None), (1, Some(9))]));
        let mine = std::fs::read(&played).unwrap();
        assert_eq!(look_at(&here, &old).0[0].trophies_stay, 1);
        assert_eq!(bring_all(&at, &here, &old, false).trophies, 1);
        assert_eq!(std::fs::read(here.0.join("home/trophy/NPWR00001_00/TROPUSR.DAT")).unwrap(), theirs);
        assert_eq!(std::fs::read(played).unwrap(), mine);
    }

    #[test]
    fn a_figure_of_the_same_name_gets_a_free_one() {
        let at = Folder::new("bring-figures");
        let here = Here::new(&at);
        at.file("Dolphin/User/Config/Dolphin.ini", b"");
        at.file("Dolphin/User/Skylanders/Spyro.sky", &[1; 1024]);
        at.file("Dolphin/User/Skylanders/Same.sky", &[2; 1024]);
        at.file("omoio/figures/Spyro.sky", &[9; 1024]);
        at.file("omoio/figures/Another name.sky", &[2; 1024]);
        let old = [dolphin::old::picked(&at.0.join("Dolphin/User"), &Default::default()).unwrap().unwrap()];
        assert_eq!(bring_all(&at, &here, &old, false).figures, 1);
        assert_eq!(std::fs::read(here.0.join("figures/Spyro.sky")).unwrap(), [9; 1024]);
        assert_eq!(std::fs::read(here.0.join("figures/Spyro 2.sky")).unwrap(), [1; 1024]);
        assert!(!here.0.join("figures/Same.sky").exists());

        std::fs::write(here.0.join("figures/Spyro 2.sky"), [5; 1024]).unwrap();
        assert!(look_at(&here, &old).1.is_empty(), "played on in Omoio, it isn't copied in again");
    }

    #[test]
    fn a_save_past_260_characters_comes_whole() {
        let at = Folder::new("bring-long");
        let here = Here::new(&at);
        let old = [rpcs3(&at)];
        let long = format!("{}/{}", "a".repeat(120), "b".repeat(120));
        at.file(&format!("{SAVE}/{GAME}/{long}/DATA.BIN"), b"deep");
        assert_eq!(bring_all(&at, &here, &old, false).saves, 1);
        assert_eq!(std::fs::read(ours(&here, GAME).with_file_name(&long).join("DATA.BIN")).unwrap(), b"deep");
    }

    #[test]
    fn a_copy_found_two_ways_is_noted_once() {
        let at = Folder::new("bring-twice");
        let old = rpcs3(&at);
        let mut copies = Vec::new();
        assert_eq!(note(&mut copies, OldCopy { program: None, ..old.clone() }), 0);
        assert_eq!(note(&mut copies, OldCopy { data: at.0.join("RPCS3/config/.."), ..old.clone() }), 0);
        assert_eq!((copies.len(), &copies[0].program), (1, &old.program));
    }

    #[test]
    fn sizes_are_said_in_whole_units() {
        assert_eq!([size(1), size(48 << 20), size(20 << 30)], ["1 MB", "48 MB", "20 GB"]);
    }
}
