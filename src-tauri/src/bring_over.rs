//! Bringing over what a player has in the emulators they had before Omoio:
//! their games, saves, trophies, figures, play time, community packs and Wii
//! U disc keys. Each emulator says where its own things are (`look_through`
//! on `EmulatorBackend`), and the rest is the same for all of them and lives
//! here.
//!
//! The old emulator is only ever read. Games are added from where they are.
//! Nothing Omoio has is replaced unless the player asked for that one game,
//! and what was there is then kept as a copy first (saves.rs).

use crate::backends::cemu::NEEDS_KEYS;
use crate::backends::old_places::{counted, drive};
use crate::backends::{all, for_console, processes, EmulatorBackend, Holds, OldCopy, OldKeys, OldPack, OldSaves, OldSet, SaveFolder, Stamp};
use crate::commands::{self, is_inside, Known};
use crate::core::console::Console;
use crate::core::files::{change_list, free_space, read_list};
use crate::core::library::{Game, Library};
use crate::core::{playtime, trophies};
use crate::core::types::drive_is_away;
use crate::{portal_menu, saves};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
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
    /// Whether the emulator knows the game by an id starting with `id`.
    fn has_id(&self, game: &Game, id: &str) -> bool;
    fn is_for(&self, saves: &OldSaves, game: &Game) -> bool {
        game.console == saves.console && self.has_id(game, &saves.id)
    }
    /// Where the copies of the game's saves are kept.
    fn backups(&self, game: &Game) -> Result<PathBuf, String>;
    fn restore(&self, game: &Game, made: u64) -> Result<(), String>;
    fn switch_on(&self, pack: &OldPack) -> Result<(), String>;
    /// Takes out what was only noted of games that came in.
    fn drop_notes(&self, _library: &mut Library, _came: &[Game]) {}
}

struct App(AppHandle);

impl App {
    /// Saves are found by the game's id alone, whether it is in the library
    /// or not.
    fn emulator(saves: &OldSaves) -> Option<(&'static dyn EmulatorBackend, Game)> {
        let mut game = Game::not_set_up(saves.console, saves.id.clone(), String::new());
        game.path = saves.game.clone().unwrap_or_default();
        Some((for_console(saves.console)?, game))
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

    fn has_id(&self, game: &Game, id: &str) -> bool {
        let own = || for_console(game.console)?.save_id(&self.0, game);
        own().is_some_and(|own| own.get(..id.len()).is_some_and(|start| start.eq_ignore_ascii_case(id)))
    }

    fn backups(&self, game: &Game) -> Result<PathBuf, String> {
        saves::backups_dir(&self.0, &game.title_id)
    }

    fn restore(&self, game: &Game, made: u64) -> Result<(), String> {
        let backend = for_console(game.console).ok_or("No emulator runs this game.")?;
        saves::restore(&self.0, backend, game, made)
    }

    fn switch_on(&self, pack: &OldPack) -> Result<(), String> {
        (pack.switch_on)(&self.0)
    }

    fn drop_notes(&self, library: &mut Library, came: &[Game]) {
        commands::drop_notes(&self.0, library, came);
    }
}

/// One thing that can come over.
enum Thing {
    Keys(OldKeys),
    /// And whether it can only be read with the disc keys beside it here.
    Game(Game, bool),
    Saves(OldSaves),
    Set(OldSet),
    Figure(PathBuf),
    /// How long the game with this id was played, in seconds.
    Time(String, u64),
    Pack(OldPack),
}

struct Item {
    /// Which old copy it is in, by its place in `Old::copies`.
    copy: usize,
    /// The same for the same game's saves in another old copy.
    key: String,
    name: String,
    bytes: u64,
    /// Omoio has a save of its own for the game.
    both: bool,
    /// Which of several goes first: when a save was last changed, or how many
    /// trophies are unlocked in a set, or how long a game was played.
    rank: u64,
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

/// Where the saves on an old memory card kept as one file are written out,
/// while they are listed and copied. Omoio's own folder has it.
pub(crate) const READ_OUT: &str = "old-cards";

pub(crate) fn read_out(app: &AppHandle) -> Result<PathBuf, String> {
    Ok(saves::notes_dir(app)?.join(READ_OUT))
}

const COULDNT_READ: &str = "Omoio couldn't read this one. Another program may be using it.";
const CHANGED: &str = "changed";

/// A file of something old, as it is now.
#[derive(PartialEq, Clone)]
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

    /// Whether anything of this kind was dealt with, whatever it held.
    fn knows(&self, kind: &str) -> bool {
        self.held.iter().any(|key| key.strip_prefix(kind).is_some_and(|rest| rest.starts_with(':')))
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
    /// Omoio has one of its own, last changed then.
    Both(u64),
    /// The same, and this one was brought over before. Omoio's was played on
    /// since, or this one was kept as a copy.
    Before(u64),
    /// This one was brought over before, and Omoio has nothing for the game
    /// now: the player started it over, and may mean to begin as new.
    Gone,
}

/// How the old saves stand to Omoio's. A part other games can have too
/// (`OldSaves::shared`) is new where Omoio lacks it, and where Omoio has
/// another it stays out, which is what the second says.
fn state(omoio: &dyn Omoio, saves: &OldSaves, theirs: &[Held], memory: &mut Memory) -> Result<(State, bool), String> {
    let ours = files(&each(&omoio.saved(saves)))?;
    let kind = format!("save:{}", saves.id);
    if ours.is_empty() {
        let was_here = memory.knows(&kind) && memory.has(&kind, &fingerprint(theirs)?);
        return Ok((if was_here { State::Gone } else { State::New }, false));
    }
    let print = fingerprint(theirs)?;
    let is_shared = |file: &Held| saves.shared.is_some_and(|part| file.inside.split('/').next() == Some(part));
    let (shared, own): (Vec<Held>, Vec<Held>) = theirs.iter().cloned().partition(|file| is_shared(file));
    let lacks = |part: bool| !ours.iter().any(|file| is_shared(file) == part);
    // One that is changed on its way in is there as it was changed.
    let there = has_them(&own, &ours)
        || match Staged::saves(omoio, saves)? {
            Some((_staged, folders)) => has_them(&files(&each(&folders))?, &ours),
            None => false,
        };
    if !there && !lacks(false) {
        let ours = newest(&ours);
        return Ok((if memory.has(&kind, &print) { State::Before(ours) } else { State::Both(ours) }, false));
    }
    let shared_there = has_them(&shared, &ours);
    let another = !shared_there && !lacks(true);
    if !there || (!shared_there && !another) {
        return Ok((State::New, another));
    }
    if another {
        return Ok((State::Here, !memory.has(&kind, &print)));
    }
    memory.add(&kind, &print);
    Ok((State::Here, false))
}

/// The trophies unlocked in Omoio's own set, or `None` when it has no such
/// set. One that can't be read may hold some.
fn unlocked_in_omoio(set: &OldSet) -> std::io::Result<Option<HashSet<u32>>> {
    match std::fs::read(set.into.join("TROPUSR.DAT")) {
        Ok(held) => Ok(Some(trophies::unlocked(&held).into_keys().collect())),
        Err(why) if why.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(why) => Err(why),
    }
}

/// Whether both are games of one emulator: Dolphin's list holds both of its
/// consoles'.
fn share_emulator(one: Console, other: Console) -> bool {
    for_console(one).map(|backend| backend.name()) == for_console(other).map(|backend| backend.name())
}

fn time_key(console: Console, id: &str) -> String {
    let name = for_console(console).map_or("", |backend| backend.name());
    format!("time:{name}:{}", id.to_ascii_lowercase())
}

#[derive(Serialize, Debug, Default)]
pub struct Row {
    id: usize,
    /// Stays the same when the list is looked through again. The same game's
    /// saves in two old copies have the same.
    key: String,
    name: String,
    /// Where in the old copy a save is, when that has to be told.
    place: Option<&'static str>,
    bytes: u64,
    /// When a save was last changed, and Omoio's own for the same game.
    changed: u64,
    ours: Option<u64>,
    /// How many trophies are unlocked in a set, and in Omoio's own, where
    /// both have some.
    unlocked: Option<(usize, usize)>,
    /// How much longer a game was played than what was brought over before.
    seconds: u64,
    /// It was brought over once already, and Omoio's is another now.
    before: bool,
    /// A pack the player may have switched off in Omoio, which can't tell.
    unsure: bool,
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
    /// Sets with trophies unlocked in Omoio too, where the player chooses.
    both_trophies: Vec<Row>,
    figures: Vec<Row>,
    time: Vec<Row>,
    packs: Vec<Row>,
    /// Whether figures are played with in this emulator at all.
    portal: bool,
    /// The emulator remembers where figures are, though not every toy's.
    knows_figures: bool,
    /// The folder picked last for them has none.
    no_figures: bool,
    /// Games that can't be added, each with why.
    refused: Vec<(String, String)>,
    left: Vec<String>,
    stays: Vec<String>,
    problems: Vec<String>,
}

type Say<'a> = &'a mut dyn FnMut(&'static str, usize, usize);
/// Reads a game, or says why it can't be taken, or nothing when it is no
/// business of this emulator's. The second is whether disc keys can come over
/// with it, and in what comes back whether it needs them.
type Read<'a> = &'a mut dyn FnMut(&Path, bool) -> Result<(Game, bool), Option<String>>;

const CANCELLED: &str = "cancelled";

/// Sorts what one old copy has into what can come over, after what the ones
/// before it have in `items`. `card` comes with who it is.
fn look(
    omoio: &dyn Omoio,
    mut card: Card,
    mut holds: Holds,
    figure_folders: &[PathBuf],
    library: &Library,
    items: &mut Vec<Item>,
    read: Read,
    say: Say,
    cancel: &AtomicBool,
) -> Result<Card, String> {
    let copy = card.copy;
    let mut memory = Memory::load(omoio);
    let offer = |items: &mut Vec<Item>, rows: &mut Vec<Row>, row: Row, rank: u64, thing: Thing| {
        let Row { key, name, bytes, ours, .. } = &row;
        items.push(Item { copy, key: key.clone(), name: name.clone(), bytes: *bytes, both: ours.is_some(), rank, thing });
        rows.push(Row { id: items.len() - 1, ..row });
    };

    let mut new_keys = false;
    if let Some(keys) = holds.keys {
        card.problems.extend(keys.problem.clone());
        if let Some(name) = counted(keys.new, "1 disc key", "{n} disc keys") {
            new_keys = true;
            offer(items, &mut card.keys, Row { key: "keys".to_string(), name, ..Row::default() }, 0, Thing::Keys(keys));
        }
    }

    let total = holds.games.len();
    for (done, path) in holds.games.iter().enumerate() {
        if cancel.load(Ordering::Relaxed) {
            return Err(CANCELLED.to_string());
        }
        say("reading", done + 1, total);
        let mut refuse = |why: &str| {
            let name = path.file_name().unwrap_or(path.as_os_str()).to_string_lossy().into_owned();
            crate::omoio_log::line(&format!("Bring over: left out {name}: {why}"));
            card.refused.push((name, why.to_string()));
        };
        if !path.exists() {
            refuse(&format!("{} still lists it, but its files are gone.", card.name));
            continue;
        }
        let (game, needs_keys) = match read(path, new_keys) {
            Ok(read) => read,
            Err(why) => {
                why.iter().for_each(|why| refuse(why));
                continue;
            }
        };
        // A folder on Dolphin's list can hold other consoles' games too.
        if !share_emulator(game.console, card.console) {
            continue;
        }
        let found = items.iter().filter_map(|item| if let Thing::Game(game, _) = &item.thing { Some(game) } else { None });
        match commands::known(found.chain(library.games()), &game) {
            Known::Here => {}
            Known::Another => refuse("Another game's file has the same name. Rename this one after its game, then look again."),
            Known::New | Known::Lost => {
                let (key, name, bytes) = (format!("game:{}", game.title_id), game.title.clone(), game.size_bytes);
                offer(items, &mut card.games, Row { key, name, bytes, ..Row::default() }, 0, Thing::Game(game, needs_keys));
            }
        }
    }

    say("saves", 0, 0);
    for saves in holds.saves {
        if cancel.load(Ordering::Relaxed) {
            return Err(CANCELLED.to_string());
        }
        let found = items.iter().filter_map(|item| if let Thing::Game(game, _) = &item.thing { Some(game) } else { None });
        let title = library.games().iter().chain(found).find(|game| omoio.is_for(&saves, game)).map(|game| game.title.clone());
        let name = title.or_else(|| saves.name.clone()).unwrap_or_else(|| saves.id.clone());
        let key = format!("save:{}:{}", saves.console.short(), saves.id);
        let looked = files(&each(&saves.theirs)).and_then(|theirs| Ok((state(omoio, &saves, &theirs, &mut memory)?, theirs)));
        let ((state, another), theirs) = match looked {
            Ok(looked) => looked,
            Err(why) => {
                crate::omoio_log::line(&format!("Bring over: couldn't read a save: {why}"));
                card.problems.push(format!("{name}: Omoio couldn't read its saves, so they stay where they are."));
                continue;
            }
        };
        if another {
            card.left.push(format!(
                "What {name} keeps beside its save, such as pictures or levels. Omoio already has some for this game, and that stays."
            ));
        }
        // Another old copy can have the very same.
        let twin = |item: &Item| match &item.thing {
            Thing::Saves(other) => item.key == key && files(&each(&other.theirs)).is_ok_and(|held| has_them(&theirs, &held)),
            _ => false,
        };
        if state == State::Here || theirs.is_empty() || items.iter().any(twin) {
            continue;
        }
        let (ours, before) = match state {
            State::Both(ours) => (Some(ours), false),
            State::Before(ours) => (Some(ours), true),
            State::Gone => (None, true),
            _ => (None, false),
        };
        let (bytes, changed) = (theirs.iter().map(|file| file.bytes).sum(), newest(&theirs));
        let row = Row { id: 0, key, name, place: saves.place, bytes, changed, ours, before, ..Row::default() };
        offer(items, &mut card.saves, row, changed, Thing::Saves(saves));
    }

    // Only for games Omoio has or is about to have.
    let name_of = |items: &[Item], id: &str| {
        let found = items.iter().filter_map(|item| if let Thing::Game(game, _) = &item.thing { Some(game) } else { None });
        let mut games = library.games().iter().chain(found).filter(|game| share_emulator(game.console, card.console));
        games.find(|game| omoio.has_id(game, id)).map(|game| (game.title.clone(), game.title_id.clone()))
    };
    let mut time = Vec::new();
    // What came over before is noted with the time itself. Without it the
    // same hours could be added twice.
    let counted_here = if holds.time.is_empty() { Ok(playtime::Totals::new()) } else { playtime::read(&omoio.data()) };
    let counted_here = counted_here.unwrap_or_else(|why| {
        crate::omoio_log::line(&format!("Bring over: couldn't read the play time: {why}"));
        card.problems.push("Omoio couldn't read the play time it has counted, so none is added to it. Another program may be using it.".to_string());
        holds.time.clear();
        playtime::Totals::new()
    });
    for (id, played) in holds.time {
        let Some((name, title_id)) = name_of(items, &id) else { continue };
        let seconds = played.saturating_sub(counted_here.get(&title_id).map_or(0, |game| game.brought));
        if seconds >= 60 {
            let key = time_key(card.console, &id);
            offer(items, &mut time, Row { key, name, seconds, ..Row::default() }, played, Thing::Time(id, played));
        }
    }
    let mut packs = Vec::new();
    for pack in holds.packs {
        let key = format!("pack:{}", pack.id);
        let Some((game, _)) = pack.games.iter().find_map(|id| name_of(items, id)) else { continue };
        if items.iter().any(|item| item.key == key) {
            continue;
        }
        // Switched off in Omoio since.
        let before = memory.has(&key, "on");
        let unsure = pack.unsure && pack.games.iter().any(|id| in_library(omoio, library, card.console, id).is_some());
        let row = Row { name: format!("{game}, {}", pack.name), before, unsure, key, ..Row::default() };
        offer(items, &mut packs, row, 0, Thing::Pack(pack));
    }
    (card.time, card.packs) = (time, packs);

    let mut unread = 0;
    for set in holds.trophies {
        let (Ok(held), Ok(ours)) = (std::fs::read(set.folder.join("TROPUSR.DAT")), unlocked_in_omoio(&set)) else {
            unread += 1;
            continue;
        };
        let (theirs, ours) = (trophies::unlocked(&held), ours.unwrap_or_default());
        // Omoio's has every one of them.
        if !ours.is_empty() && theirs.keys().all(|trophy| ours.contains(trophy)) {
            continue;
        }
        let key = format!("trophies:{}", set.id);
        let (name, bytes) = (set.name.clone().unwrap_or_else(|| set.id.clone()), saves::size(&set.folder));
        let unlocked = (!ours.is_empty()).then_some((theirs.len(), ours.len()));
        let rows = if ours.is_empty() { &mut card.trophies } else { &mut card.both_trophies };
        offer(items, rows, Row { key, name, bytes, unlocked, ..Row::default() }, theirs.len() as u64, Thing::Set(set));
    }
    card.problems.extend(holds.problems);
    card.problems.extend(counted(
        unread,
        "The trophies of 1 game couldn't be read, so they stay where they are. Another program may be using them.",
        "The trophies of {n} games couldn't be read, so they stay where they are. Another program may be using them.",
    ));

    card.knows_figures = holds.figures.is_some();
    let held = |figure: &PathBuf| std::fs::read(figure).ok().map(|bytes| sha256(&bytes));
    let mut have: HashSet<String> = portal_menu::figure_files(&omoio.data().join("figures"), true).iter().filter_map(held).collect();
    have.extend(items.iter().filter_map(|item| if let Thing::Figure(figure) = &item.thing { held(figure) } else { None }));
    let mut figures = holds.figures.map_or_else(Vec::new, |folder| portal_menu::figure_files(&folder, false));
    for folder in figure_folders {
        let inside = portal_menu::figure_files(folder, true);
        card.no_figures = inside.is_empty();
        figures.extend(inside);
    }
    let mut unread = 0;
    for figure in figures {
        let Some(print) = held(&figure) else {
            unread += 1;
            continue;
        };
        if have.insert(print.clone()) {
            let name = figure.file_stem().unwrap_or_default().to_string_lossy().into_owned();
            // Played on in Omoio since, or taken away there.
            let before = memory.has("figure", &print);
            let row = Row { key: format!("figure:{print}"), name, bytes: saves::size(&figure), before, ..Row::default() };
            offer(items, &mut card.figures, row, 0, Thing::Figure(figure));
        }
    }
    card.problems.extend(counted(
        unread,
        "1 figure couldn't be read, so it stays where it is. Another program may be using it, or it is only online.",
        "{n} figures couldn't be read, so they stay where they are. Another program may be using them, or they are only online.",
    ));

    let drives: BTreeSet<String> = holds.away.iter().map(|place| drive(place)).collect();
    card.problems.extend(drives.iter().map(|drive| {
        format!("Some of your games are on drive {drive}, which isn't connected. Connect it, then look again.")
    }));
    card.left.extend(holds.left);
    (card.stays, card.users, card.user) = (holds.stays, holds.users, holds.user);
    Ok(card)
}

/// Of a trophy set several old copies have, only the one with most unlocked
/// is offered, since a set comes whole or not at all. Of play time only the
/// longest: the one was often copied from the other, as Azahar does with
/// Citra's, and the same hours would count twice.
fn keep_fullest(cards: &mut [Card], items: &[Item]) {
    let mut fullest: HashMap<&str, (u64, usize)> = HashMap::new();
    for (id, item) in items.iter().enumerate() {
        let best = fullest.entry(&item.key).or_insert((item.rank, id));
        if item.rank > best.0 {
            *best = (item.rank, id);
        }
    }
    for card in cards {
        let sets = |card: &Card| card.trophies.len() + card.both_trophies.len();
        let before = sets(card);
        for rows in [&mut card.trophies, &mut card.both_trophies, &mut card.time] {
            rows.retain(|row| fullest[row.key.as_str()].1 == row.id);
        }
        card.left.extend(counted(
            before - sets(card),
            "1 game's trophies come from another of your old copies, which has at least as many unlocked.",
            "{n} games' trophies come from another of your old copies, which has at least as many unlocked.",
        ));
    }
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
    /// How many games' play time came over, and how many packs are now on.
    time: usize,
    packs: usize,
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

const OMOIOS_TROPHIES: &str = "Omoio has trophies unlocked for this game, and they stay.";
const LEFT_TOO: &str = "The save you chose for this game couldn't be copied, so this one was left too.";

/// Brings one game's saves over. What Omoio has is looked at again, since
/// the game may have been played, or come from another old copy, since the
/// list was made.
fn bring_saves(omoio: &dyn Omoio, library: &Library, item: &Item, saves: &OldSaves, use_theirs: bool, memory: &mut Memory) -> Result<Saved, String> {
    let theirs = each(&saves.theirs);
    let before = files(&theirs).map_err(logged)?;
    let print = fingerprint(&before).map_err(logged)?;
    let same_still = || match files(&theirs) {
        Ok(now) if now == before && saves.read_from.iter().all(|was| Stamp::of(&was.path).is_ok_and(|now| now == *was)) => Ok(()),
        _ => Err(CHANGED.to_string()),
    };
    // Whatever went wrong, a save that changed meanwhile is the reason to give.
    let failed = |why: String| if same_still().is_err() { CHANGED.to_string() } else { logged(why) };

    let (state, _) = state(omoio, saves, &before, memory).map_err(logged)?;
    if state == State::Here {
        return Ok(Saved::Nothing);
    }
    let staged = Staged::saves(omoio, saves).map_err(failed)?;
    let folders = staged.as_ref().map_or(&saves.theirs, |(_, folders)| folders);
    let done = if matches!(state, State::New | State::Gone) {
        let place = |folder: &SaveFolder| Some((omoio.save_folder(saves, &folder.kept_as)?, folder.saves.clone()));
        let now = omoio.saved(saves);
        let lacks = |folder: &&SaveFolder| saves.shared.is_none() || !now.iter().any(|ours| ours.kept_as == folder.kept_as);
        let places: Option<Vec<_>> = folders.iter().filter(lacks).map(place).collect();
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
        let game = game.ok_or_else(|| format!("Add {} to your library, then press Look again.", item.name))?;
        let kept = saves::take_as(folders, &omoio.backups(game)?, Some(saves::BROUGHT), &same_still).map_err(failed)?;
        // Before it is put to use, so a second try doesn't keep it twice.
        memory.add(&format!("save:{}", saves.id), &print);
        if use_theirs {
            let there = "The old save is under Saved games on the game's page, and can be put back there.";
            omoio.restore(game, kept.made).map_err(|why| format!("{why} {there}"))?;
            Saved::Copied
        } else {
            Saved::Kept
        }
    };
    memory.add(&format!("save:{}", saves.id), &print);
    Ok(done)
}

/// Where Omoio's own trophies are kept when the player chose the old ones.
const BEFORE: &str = "trophies-before";

fn bring_set(omoio: &dyn Omoio, set: &OldSet, use_theirs: bool) -> Result<(), String> {
    // Kept even when none is unlocked in it: a damaged one reads so too.
    if let Some(unlocked) = unlocked_in_omoio(set).map_err(|why| logged(why.to_string()))? {
        if !unlocked.is_empty() && !use_theirs {
            return Err(OMOIOS_TROPHIES.to_string());
        }
        let now = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map_or(0, |since| since.as_secs());
        let ours = SaveFolder { kept_as: set.id.clone(), path: set.into.clone(), saves: vec![set.into.clone()] };
        let aside = omoio.data().join(BEFORE).join(now.to_string());
        // Another set of the same second can be in there.
        let copy = aside.join(&set.id);
        saves::fill(&[ours], &aside).and_then(|_| saves::flush(&copy).map_err(|why| why.to_string())).map_err(|why| {
            let _ = std::fs::remove_dir_all(&copy);
            let _ = std::fs::remove_dir(&aside);
            logged(why)
        })?;
    }
    let theirs = [(String::new(), set.folder.clone())];
    let before = files(&theirs).map_err(logged)?;
    let same_still = || match files(&theirs) {
        Ok(now) if now == before => Ok(()),
        _ => Err(CHANGED.to_string()),
    };
    saves::put_all_in(&omoio.data(), &[(set.folder.clone(), set.into.clone())], &same_still)
        .map_err(|_| if same_still().is_err() { CHANGED.to_string() } else { logged("trophies couldn't be put in their place".to_string()) })
}

/// The library's game of an old emulator's id. One the player left out has
/// nothing to add play time to or to switch a pack on for.
fn in_library<'a>(omoio: &dyn Omoio, library: &'a Library, console: Console, id: &str) -> Option<&'a Game> {
    library.games().iter().find(|game| share_emulator(game.console, console) && omoio.has_id(game, id))
}

fn bring_figure(omoio: &dyn Omoio, figure: &Path, memory: &mut Memory) -> Result<bool, String> {
    let held = std::fs::read(figure).map_err(|why| logged(why.to_string()))?;
    let added = portal_menu::add_one(&omoio.data(), figure, true).map_err(logged)?;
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
            Thing::Game(..) | Thing::Keys(_) | Thing::Time(..) | Thing::Pack(_) => None,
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
            let (needed, has) = (size(needed), size(free));
            // With less than that free, no smaller choice fits either.
            match free > KEPT_FREE {
                true => format!("{needed} needed, and Omoio leaves 1 GB free. Drive {drive} has {has}. Untick something or make room."),
                false => format!("{needed} needed, and Omoio leaves 1 GB free. Drive {drive} has {has}. Make room, then look again."),
            }
        })
    })
}

/// Why nothing more can be brought, when one thing couldn't be.
fn must_stop(name: &str, from: &Path, omoio: &dyn Omoio, bytes: u64) -> Option<String> {
    if drive_is_away(from) {
        return Some(format!(
            "Omoio lost the drive your old {name} is on. What was copied before that is in place. Connect it, then press Look again."
        ));
    }
    free_space(&omoio.data()).is_some_and(|free| free < bytes + (1 << 20)).then(|| {
        "The drive is full. What was copied is in place and nothing is half copied. Make room, then press Look again.".to_string()
    })
}

/// Brings `items` over, each with the number the screen has for it. The old
/// saves in `use_theirs` are the ones to play on with, and of a game Omoio has
/// no save for, the one changed last when none is chosen. `may_go` is asked
/// before each thing is copied. Looks at `cancel` between them, so each is
/// whole.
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
    let mut has_keys = false;
    // The keys and games first: a save that is in both places is kept with
    // its game.
    for (id, item) in items {
        match item.thing {
            Thing::Keys(keys) => match (keys.add)() {
                Ok(added) => {
                    brought.keys += added;
                    has_keys = true;
                }
                Err(why) => brought.failed.push((item.name, why)),
            },
            Thing::Game(game, needs_keys) => games.push((game, needs_keys)),
            _ => rest.push((id, item)),
        }
    }
    let (games, locked): (Vec<_>, Vec<_>) = games.into_iter().partition(|(_, needs_keys)| has_keys || !needs_keys);
    brought.failed.extend(locked.into_iter().map(|(game, _)| (game.title, NEEDS_KEYS.to_string())));
    let games: Vec<Game> = games.into_iter().map(|(game, _)| game).collect();
    if !games.is_empty() {
        say("games", 0, 0);
        brought.games = commands::add_found(&library_file, games, |library, came| omoio.drop_notes(library, came))?;
    }

    // One game's saves from several old copies go one after the other, the one
    // to play on with first.
    let mut first: HashMap<String, usize> = HashMap::new();
    for (at, (_, item)) in rest.iter().enumerate() {
        first.entry(item.key.clone()).or_insert(at);
    }
    rest.sort_by_key(|(id, item)| (first[&item.key], !use_theirs.contains(id), Reverse(item.rank)));
    let mut not_copied: HashSet<String> = HashSet::new();

    let library = Library::load(&library_file);
    let stage = |thing: &Thing| match thing {
        Thing::Saves(_) => "saves",
        Thing::Set(_) => "trophies",
        Thing::Time(..) | Thing::Pack(_) => "rest",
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

        // Should the one to play on with not come, the next isn't put in use
        // in its place.
        if !item.both && not_copied.contains(&item.key) {
            brought.failed.push((item.name, LEFT_TOO.to_string()));
            continue;
        }

        let mut from = PathBuf::new();
        let done = match &item.thing {
            Thing::Saves(saves) => {
                from.clone_from(saves.read_from.first().map_or(&saves.theirs[0].path, |card| &card.path));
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
                bring_set(omoio, set, use_theirs.contains(&id)).map(|()| brought.trophies += 1)
            }
            Thing::Figure(figure) => {
                from.clone_from(figure);
                bring_figure(omoio, figure, &mut memory).map(|came| brought.figures += usize::from(came))
            }
            Thing::Time(title, played) => {
                let console = copies[item.copy].console;
                from.clone_from(&copies[item.copy].data);
                match in_library(omoio, &library, console, title) {
                    Some(game) => playtime::bring(&omoio.data(), &game.title_id, *played)
                        .map(|came| brought.time += usize::from(came))
                        .map_err(logged),
                    None => Ok(()),
                }
            }
            Thing::Pack(pack) => {
                from.clone_from(&copies[item.copy].data);
                let console = copies[item.copy].console;
                match pack.games.iter().any(|id| in_library(omoio, &library, console, id).is_some()) {
                    true => omoio.switch_on(pack).map(|()| {
                        memory.add(&item.key, "on");
                        brought.packs += 1;
                    }),
                    false => Ok(()),
                }
            }
            Thing::Game(..) | Thing::Keys(_) => Ok(()),
        };
        if let Err(why) = done {
            let name = copies[item.copy].name;
            if let Some(why) = must_stop(name, &from, omoio, item.bytes) {
                brought.why = Some(why);
                break;
            }
            let why = match why.as_str() {
                CHANGED => format!("{name} changed this save while it was copied. Close {name}, then press Look again."),
                _ => why,
            };
            brought.failed.push((item.name, why));
            not_copied.insert(item.key);
        }
    }
    Ok(brought)
}

/// How many of the library's games are in the folders of each old emulator.
fn games_inside(copies: &[OldCopy], library: &Library) -> Vec<(&'static str, usize)> {
    let mut inside: BTreeMap<&'static str, usize> = BTreeMap::new();
    for copy in copies {
        let folders = [Some(copy.data.as_path()), copy.program.as_deref().and_then(Path::parent)];
        let is_in = |game: &&Game| game.is_set_up() && folders.iter().flatten().any(|folder| is_inside(&game.path, folder));
        *inside.entry(copy.name).or_default() += library.games().iter().filter(is_in).count();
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
    OldEmulator { copy: at, name: copy.name, console: copy.console, folder: copy.data.to_string_lossy().into_owned() }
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
        #[cfg(windows)]
        const NONE: &str = "This doesn't look like RPCS3, Dolphin, Cemu, Azahar or Citra. Choose the folder the program is in.";
        // Only Cemu's folders are known on Linux.
        #[cfg(target_os = "linux")]
        const NONE: &str = "This doesn't look like Cemu. Choose the folder it is in, or the one it keeps its data in.";
        Err(NONE.to_string())
    })
    .await?
}

/// What was chosen on one old emulator's card.
#[derive(Deserialize)]
pub struct Choice {
    copy: usize,
    /// Whose saves, for one with several users.
    user: Option<String>,
    /// Folders its figures are in, apart from the one it remembers.
    figures: Vec<PathBuf>,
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

/// Whether a program of the old emulator's name that isn't Omoio's is
/// running. Any such could be using its data: two Dolphins share a folder
/// unless told otherwise.
fn is_open(copy: &OldCopy, own: &Path) -> bool {
    copy.exes.iter().any(|exe| any_outside(&processes::named(exe), own))
}

fn any_outside(running: &[PathBuf], own: &Path) -> bool {
    running.iter().any(|program| !is_inside(program, own))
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
            return Ok(Look { open: Some(copy.name), ..Look::default() });
        }
        let _ = std::fs::remove_dir_all(read_out(&app)?);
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
                name: copy.name,
                console: copy.console,
                folder: copy.data.to_string_lossy().into_owned(),
                installed: backend.detect_version(&app).is_some(),
                portal: backend.features().portal,
                ..Card::default()
            };
            if !card.installed {
                cards.push(card);
                continue;
            }
            say("reading", 0, 0);
            let holds = match backend.look_through(&app, &copy, &cancel) {
                Ok(holds) => holds,
                Err(why) => {
                    card.problems.push(why);
                    cards.push(card);
                    continue;
                }
            };
            let mut identify = |path: &Path, new_keys: bool| {
                // A folder can hold another console's games, which nobody
                // asked about here. Updates and add-ons are no games.
                let others = || all().iter().find(|one| one.recognises(path)).is_some_and(|one| one.name() != backend.name());
                let reason = |why: String| Some(why).filter(|why| !commands::is_an_extra(why) && !others());
                let refused = crate::backends::refuses(&app, &[path.to_string_lossy().into_owned()]);
                let needs_keys = refused.as_deref() == Some(NEEDS_KEYS);
                if let Some(why) = refused.filter(|_| !(new_keys && needs_keys)) {
                    return Err(reason(why));
                }
                if let Some(game) = read.get(path) {
                    return Ok((game.clone(), needs_keys));
                }
                let mut game = crate::backends::identify(path).map_err(reason)?;
                crate::backends::keep_known_id(&mut game, library.games());
                read.insert(path.to_path_buf(), game.clone());
                Ok((game, needs_keys))
            };
            let figures = choice.map_or(&[][..], |choice| choice.figures.as_slice());
            cards.push(look(&App(app.clone()), card, holds, figures, &library, &mut items, &mut identify, &mut say, &cancel)?);
        }
        keep_fullest(&mut cards, &items);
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
            return Ok(Brought { open: Some(copy.name), ..Brought::default() });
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
                true => Err(format!("{0} was opened, so Omoio stopped. Close it, then press Look again.", backend.name())),
                false => Ok(()),
            }
        };
        let mut brought =
            bring(&App(app.clone()), &copies, items, &use_theirs, &mut may_go, &mut teller(&app), &cancel)?;
        let _ = std::fs::remove_dir_all(read_out(&app)?);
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
    use crate::backends::{azahar, cemu, dolphin, rpcs3};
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
            if let (Console::N3ds, Some(game)) = (saves.console, &saves.game) {
                return azahar::saves::folders(&self.0.join("azahar"), &saves.id, game);
            }
            let part = |path: PathBuf| SaveFolder {
                kept_as: path.file_name().unwrap().to_string_lossy().into_owned(),
                saves: inside(&path),
                path,
            };
            inside(&self.place(saves)).into_iter().map(part).filter(|part| !part.saves.is_empty()).collect()
        }

        fn save_folder(&self, saves: &OldSaves, kept_as: &str) -> Option<PathBuf> {
            if let (Console::N3ds, Some(game)) = (saves.console, &saves.game) {
                return azahar::saves::folder(&self.0.join("azahar"), &saves.id, game, kept_as);
            }
            Some(self.place(saves).join(kept_as))
        }

        fn has_id(&self, game: &Game, id: &str) -> bool {
            game.title_id.starts_with(id)
        }

        fn backups(&self, game: &Game) -> Result<PathBuf, String> {
            Ok(self.0.join("saves").join(&game.title_id))
        }

        fn restore(&self, game: &Game, made: u64) -> Result<(), String> {
            let saves = OldSaves { console: game.console, id: game.title_id.clone(), ..OldSaves::default() };
            let (place, now) = (self.place(&saves), self.saved(&saves));
            let folder = |kept_as: &str| Some(place.join(kept_as));
            let note = self.0.join("moving-saves.json");
            saves::restore_in(&note, &self.backups(game)?, made, &now, &folder, &|_, _| false, &|_, _| true)
        }

        fn switch_on(&self, pack: &OldPack) -> Result<(), String> {
            std::fs::write(self.0.join("on"), &pack.id).map_err(|why| why.to_string())
        }
    }

    const GAME: &str = "BLES01689";
    const SAVE: &str = "RPCS3/dev_hdd0/home/00000001/savedata";
    const TROPHIES: &str = "RPCS3/dev_hdd0/home/00000001/trophy";

    fn save(at: &Folder, name: &str, held: &str) {
        at.file(&format!("{SAVE}/{name}/PARAM.SFO"), &rpcs3::old::tests::save_sfo(name));
        at.file(&format!("{SAVE}/{name}/DATA.BIN"), held.as_bytes());
    }

    /// A second old RPCS3, with a save for the same game changed at `when`.
    fn second_rpcs3(at: &Folder, when: u64) -> OldCopy {
        let name = "Second/dev_hdd0/home/00000001/savedata/BLES01689";
        at.file("Second/rpcs3.exe", b"");
        at.file(&format!("{name}/PARAM.SFO"), &rpcs3::old::tests::save_sfo(GAME));
        at.file(&format!("{name}/DATA.BIN"), b"the second's");
        for (folder, when) in [(at.0.join(name), when), (at.0.join(SAVE).join(GAME), 2_000_000)] {
            for file in ["PARAM.SFO", "DATA.BIN"] {
                let file = std::fs::OpenOptions::new().write(true).open(folder.join(file)).unwrap();
                file.set_modified(SystemTime::UNIX_EPOCH + Duration::from_secs(when)).unwrap();
            }
        }
        rpcs3::old::picked(&at.0.join("Second"), None).unwrap().unwrap()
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
            Console::N3ds => azahar::old::look(old, &[], &cancel),
            _ => dolphin::old::look(old, &omoio.join(READ_OUT), &cancel),
        }
        .unwrap()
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
            let card = Card { copy, name: old.name, console: old.console, ..Card::default() };
            let mut read = |path: &Path, _: bool| Ok((a_game(path), false));
            let holds = held_by(old, &here.0);
            cards.push(
                look(here, card, holds, &[], &library, &mut items, &mut read, &mut |_, _, _| {}, &AtomicBool::new(false)).unwrap(),
            );
        }
        keep_fullest(&mut cards, &items);
        (cards, items)
    }

    /// What is ticked when the list opens.
    fn ticked(cards: &[Card]) -> HashSet<usize> {
        let rows = |card: &Card| -> Vec<(usize, bool)> {
            let all = [&card.keys, &card.games, &card.saves, &card.trophies, &card.figures, &card.time, &card.packs];
            all.iter().flat_map(|rows| rows.iter().map(|row| (row.id, row.before || row.unsure))).collect()
        };
        cards.iter().flat_map(rows).filter(|(_, before)| !before).map(|(id, _)| id).collect()
    }

    /// Looks, then brings everything, with the old save for every game in
    /// both when `use_theirs`. Checks each time that nothing old changed.
    fn bring_all(at: &Folder, here: &Here, copies: &[OldCopy], use_theirs: bool) -> Brought {
        let before = everything_old(at);
        let (cards, items) = look_at(here, copies);
        let theirs = items.iter().enumerate().filter(|(_, item)| use_theirs && item.both).map(|(id, _)| id).collect();
        let ticked = ticked(&cards);
        let items = items.into_iter().enumerate().filter(|(id, _)| ticked.contains(id)).collect();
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
        assert!(cards[0].saves[0].ours.is_some());
        let brought = bring_all(&at, &here, &old, false);
        assert_eq!((brought.saves, brought.kept, brought.failed.len()), (0, 1, 0));
        assert_eq!(std::fs::read(ours(&here, GAME)).unwrap(), b"omoio's");
        let kept = here.copies(GAME);
        assert!(kept.len() == 1 && kept[0].brought);
        assert!(ticked(&look_at(&here, &old).0).is_empty(), "it isn't asked twice");

        write(&ours(&here, GAME), "played on in Omoio");
        let (cards, _) = look_at(&here, &old);
        assert!(ticked(&cards).is_empty(), "still nothing new in the old one");
        assert!(cards[0].saves[0].before, "and it can still be had");
        save(&at, GAME, "played on in the old one");
        let (cards, _) = look_at(&here, &old);
        assert!(cards[0].saves.len() == 1 && cards[0].saves[0].ours.is_some() && !cards[0].saves[0].before);
    }

    /// Copied straight in, then written over by a new game in Omoio.
    #[test]
    fn a_save_lost_in_omoio_can_be_brought_again() {
        let at = Folder::new("bring-again");
        let here = Here::new(&at);
        let old = [rpcs3(&at)];
        bring_all(&at, &here, &old, false);
        write(&ours(&here, GAME), "a new game");
        let (cards, items) = look_at(&here, &old);
        assert!(cards[0].saves[0].before);
        let items: Vec<_> = items.into_iter().enumerate().collect();
        let theirs = HashSet::from([cards[0].saves[0].id]);
        let brought = bring(&here, &old, items, &theirs, &mut |_| Ok(()), &mut |_, _, _| {}, &AtomicBool::new(false)).unwrap();
        assert_eq!((brought.saves, brought.failed.len()), (1, 0));
        assert_eq!(std::fs::read(ours(&here, GAME)).unwrap(), b"theirs");
    }

    #[test]
    fn a_game_started_over_doesnt_get_its_old_save_back_unasked() {
        let at = Folder::new("bring-started-over");
        let here = Here::new(&at);
        let old = [rpcs3(&at)];
        bring_all(&at, &here, &old, false);
        std::fs::remove_dir_all(here.0.join("emulators")).unwrap();
        let (cards, items) = look_at(&here, &old);
        let row = &cards[0].saves[0];
        assert!(ticked(&cards).is_empty() && row.before && row.ours.is_none());
        let items: Vec<_> = items.into_iter().enumerate().collect();
        let brought =
            bring(&here, &old, items, &HashSet::new(), &mut |_| Ok(()), &mut |_, _, _| {}, &AtomicBool::new(false)).unwrap();
        assert_eq!((brought.saves, brought.failed.len()), (1, 0), "and it can still be had");

        std::fs::remove_dir_all(here.0.join("emulators")).unwrap();
        save(&at, GAME, "played on in the old one");
        assert_eq!(ticked(&look_at(&here, &old).0).len(), 1);
    }

    #[test]
    fn of_two_old_copies_the_save_changed_last_is_used_and_the_other_kept() {
        let at = Folder::new("bring-two");
        let here = Here::new(&at);
        let old = [rpcs3(&at), second_rpcs3(&at, 3_000_000)];
        let (cards, _) = look_at(&here, &old);
        let (one, two) = (&cards[0].saves[0], &cards[1].saves[0]);
        assert_eq!((&one.key, one.changed, two.changed), (&two.key, 2_000_000, 3_000_000), "the screen can ask");
        let brought = bring_all(&at, &here, &old, false);
        assert_eq!((brought.saves, brought.kept, brought.failed.len()), (1, 1, 0));
        assert_eq!(std::fs::read(ours(&here, GAME)).unwrap(), b"the second's");
        assert_eq!(here.copies(GAME).len(), 1);
    }

    #[test]
    fn of_two_old_copies_the_save_chosen_is_used() {
        let at = Folder::new("bring-two-chosen");
        let here = Here::new(&at);
        let old = [rpcs3(&at), second_rpcs3(&at, 3_000_000)];
        let (cards, items) = look_at(&here, &old);
        let chosen = HashSet::from([cards[0].saves[0].id]);
        let items = items.into_iter().enumerate().collect();
        bring(&here, &old, items, &chosen, &mut |_| Ok(()), &mut |_, _, _| {}, &AtomicBool::new(false)).unwrap();
        assert_eq!(std::fs::read(ours(&here, GAME)).unwrap(), b"theirs");
        assert_eq!(here.copies(GAME).len(), 1);
    }

    #[cfg(windows)]
    #[test]
    fn when_the_chosen_save_cant_be_read_the_other_isnt_used_instead() {
        use std::os::windows::fs::OpenOptionsExt;
        let at = Folder::new("bring-two-held");
        let here = Here::new(&at);
        let old = [rpcs3(&at), second_rpcs3(&at, 3_000_000)];
        let items = look_at(&here, &old).1.into_iter().enumerate().collect();
        let file = at.0.join("Second/dev_hdd0/home/00000001/savedata/BLES01689/DATA.BIN");
        let held = std::fs::OpenOptions::new().read(true).share_mode(0).open(file).unwrap();
        let brought =
            bring(&here, &old, items, &HashSet::new(), &mut |_| Ok(()), &mut |_, _, _| {}, &AtomicBool::new(false)).unwrap();
        drop(held);
        let why: Vec<_> = brought.failed.iter().map(|(_, why)| why.as_str()).collect();
        assert_eq!(why, [COULDNT_READ, LEFT_TOO]);
        assert!(!ours(&here, GAME).exists());
    }

    #[test]
    fn the_same_save_in_two_old_copies_is_listed_once() {
        let at = Folder::new("bring-two-same");
        let here = Here::new(&at);
        let old = [rpcs3(&at), second_rpcs3(&at, 3_000_000)];
        write(&at.0.join("Second/dev_hdd0/home/00000001/savedata/BLES01689/DATA.BIN"), "theirs");
        let (cards, _) = look_at(&here, &old);
        assert_eq!((cards[0].saves.len(), cards[1].saves.len()), (1, 0));
    }

    #[test]
    fn of_two_old_copies_the_fuller_trophies_come() {
        let at = Folder::new("bring-two-trophies");
        let here = Here::new(&at);
        let old = [rpcs3(&at), second_rpcs3(&at, 3_000_000)];
        let fuller = tropusr(&[(0, Some(5)), (1, Some(6))]);
        at.file(&format!("{TROPHIES}/NPWR00001_00/TROPUSR.DAT"), &tropusr(&[(0, Some(5)), (1, None)]));
        at.file("Second/dev_hdd0/home/00000001/trophy/NPWR00001_00/TROPUSR.DAT", &fuller);
        let (cards, _) = look_at(&here, &old);
        assert_eq!((cards[0].trophies.len(), cards[1].trophies.len()), (0, 1));
        assert!(cards[0].left.iter().any(|said| said.contains("another of your old copies")));
        assert_eq!(bring_all(&at, &here, &old, false).trophies, 1);
        assert_eq!(std::fs::read(here.0.join("home/trophy/NPWR00001_00/TROPUSR.DAT")).unwrap(), fuller);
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

    #[test]
    fn a_card_in_each_slot_is_brought_like_two_old_copies() {
        let at = Folder::new("bring-slots");
        let here = Here::new(&at);
        here.has(Game::not_set_up(Console::GameCube, "GZLP".to_string(), "Zelda".to_string()));
        at.file("Dolphin/User/Config/Dolphin.ini", b"[Core]\nSlotA = 1\nSlotB = 1\n");
        let card = |held: u8, saved: u8| {
            let mut save = dolphin::old::tests::whole_gci("GZLP", "zelda", "Zelda");
            (save[0x2B], save[0x1000]) = (saved, held);
            dolphin::card::tests::raw(&[save])
        };
        at.file("Dolphin/User/GC/MemoryCardA.EUR.raw", &card(1, 100));
        let second = at.file("Dolphin/User/GC/MemoryCardB.EUR.raw", &card(2, 200));
        let old = [dolphin::old::picked(&at.0.join("Dolphin/User"), &Default::default()).unwrap().unwrap()];
        let (cards, items) = look_at(&here, &old);
        let (one, two) = (&cards[0].saves[0], &cards[0].saves[1]);
        assert_eq!((&one.key, one.place, two.place), (&two.key, None, Some("slot B")));
        assert_eq!(two.changed - one.changed, 100);

        let was = std::fs::read(&second).unwrap();
        at.file("Dolphin/User/GC/MemoryCardB.EUR.raw", &card(3, 200)[1..]);
        let run = |items: Vec<Item>| {
            let items = items.into_iter().enumerate().collect();
            bring(&here, &old, items, &HashSet::new(), &mut |_| Ok(()), &mut |_, _, _| {}, &AtomicBool::new(false)).unwrap()
        };
        let why = run(items).failed;
        assert!(why.len() == 2 && why[0].1.starts_with("Dolphin changed this save"), "saved to since the look");

        std::fs::write(&second, was).unwrap();
        let brought = bring_all(&at, &here, &old, false);
        assert_eq!((brought.saves, brought.kept, brought.failed.len()), (1, 1, 0));
        let saved = here.0.join("emulators/GameCube/GZLP/EUR/01-GZLP-zelda.gci");
        assert_eq!(std::fs::read(saved).unwrap()[0x1000], 2, "the one saved last is played on with");
        assert_eq!(here.copies("GZLP").len(), 1);
        assert!(look_at(&here, &old).1.iter().all(|item| item.both), "nothing is new the second time");
    }

    /// As Pokémon X and Y do, and as the made up programs do.
    #[test]
    fn a_3ds_game_that_shares_its_extra_data_still_gets_its_save() {
        let at = Folder::new("bring-shared");
        let here = Here::new(&at);
        let zeros = "0".repeat(32);
        let card = format!("sdmc/Nintendo 3DS/{zeros}/{zeros}");
        let old_title = |low: &str| format!("Azahar/{card}/title/00040000/{low}");
        for (low, id) in [("00001234", 0x0004_0000_0000_1234), ("00005678", 0x0004_0000_0000_5678)] {
            at.file(&format!("{}/content/00000000.app", old_title(low)), &crate::core::ctr::tests::program(id));
            at.file(&format!("{}/data/00000001/save.bin", old_title(low)), low.as_bytes());
        }
        at.file(&format!("Azahar/{card}/extdata/00000000/000002a5/user/photo"), b"theirs");
        let old = [azahar::old::picked(&at.0.join("Azahar"), None).unwrap().unwrap()];
        let own = here.0.join("azahar").join(&card);
        let photo = own.join("extdata/00000000/000002a5/user/photo");
        let second = own.join("title/00040000/00005678");
        let came = |brought: Brought| (brought.saves, brought.kept, brought.failed.len());

        assert_eq!(came(bring_all(&at, &here, &old, false)), (2, 0, 0));
        assert_eq!(std::fs::read(second.join("data/00000001/save.bin")).unwrap(), b"00005678");
        assert_eq!(std::fs::read(&photo).unwrap(), b"theirs");
        assert!(look_at(&here, &old).1.is_empty(), "nothing is new the second time");

        // As after a save that came while the game's file was away.
        std::fs::remove_dir_all(own.join("extdata")).unwrap();
        assert!(look_at(&here, &old).0[0].saves.iter().all(|row| row.ours.is_none()));
        assert_eq!(came(bring_all(&at, &here, &old, false)), (1, 0, 0));
        assert_eq!(std::fs::read(&photo).unwrap(), b"theirs");

        // Only the first is played in Omoio.
        std::fs::remove_dir_all(&second).unwrap();
        std::fs::write(&photo, "played on").unwrap();
        let (cards, _) = look_at(&here, &old);
        assert!(cards[0].saves.len() == 1 && cards[0].saves[0].ours.is_none());
        assert_eq!(cards[0].left.iter().filter(|said| said.contains("keeps beside its save")).count(), 1);
        assert_eq!(came(bring_all(&at, &here, &old, false)), (1, 0, 0));
        assert_eq!(std::fs::read(second.join("data/00000001/save.bin")).unwrap(), b"00005678");
        assert_eq!(std::fs::read(&photo).unwrap(), b"played on", "Omoio's own stays");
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
        assert_eq!(brought.failed, [("A Game".to_string(), "Add A Game to your library, then press Look again.".to_string())]);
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
        assert!(look_at(&here, &old).0[0].saves[0].ours.is_some());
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

    #[cfg(windows)]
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

    #[cfg(windows)]
    #[test]
    fn an_old_save_that_cant_be_put_to_use_is_kept_once() {
        use std::os::windows::fs::OpenOptionsExt;
        let at = Folder::new("bring-ours-held");
        let here = Here::new(&at);
        let old = [rpcs3(&at)];
        write(&ours(&here, GAME), "omoio's");
        let items: Vec<_> = look_at(&here, &old).1.into_iter().enumerate().collect();
        let theirs = items.iter().filter(|(_, item)| item.both).map(|(id, _)| *id).collect();
        // Read by all, so it can be copied aside, and moved by none.
        let held = std::fs::OpenOptions::new().read(true).share_mode(1).open(ours(&here, GAME)).unwrap();
        let brought =
            bring(&here, &old, items, &theirs, &mut |_| Ok(()), &mut |_, _, _| {}, &AtomicBool::new(false)).unwrap();
        drop(held);
        assert!(brought.failed.len() == 1 && brought.failed[0].1.contains("under Saved games"));
        assert_eq!(std::fs::read(ours(&here, GAME)).unwrap(), b"omoio's");
        assert_eq!(here.copies(GAME).iter().filter(|copy| copy.brought).count(), 1);
        assert!(ticked(&look_at(&here, &old).0).is_empty(), "it isn't kept again by itself");
    }

    #[test]
    fn a_game_that_needs_the_disc_keys_waits_for_them() {
        let at = Folder::new("bring-locked");
        let here = Here::new(&at);
        let item = |key: &str, thing| Item { copy: 0, key: key.into(), name: "One".into(), bytes: 0, both: false, rank: 0, thing };
        let run = |with_keys: bool| {
            let mut items = vec![(0, item("game", Thing::Game(a_game(&at.0), true)))];
            if with_keys {
                let keys = OldKeys { new: 1, problem: None, add: Box::new(|| Ok(1)) };
                items.push((1, item("keys", Thing::Keys(keys))));
            }
            bring(&here, &[], items, &HashSet::new(), &mut |_| Ok(()), &mut |_, _, _| {}, &AtomicBool::new(false)).unwrap()
        };
        let without = run(false);
        assert_eq!((without.games, without.failed), (0, vec![("One".to_string(), NEEDS_KEYS.to_string())]));
        assert_eq!(run(true).games, 1);
    }

    #[test]
    fn games_that_cant_be_added_are_named_with_why() {
        let at = Folder::new("bring-refused");
        let here = Here::new(&at);
        let old = rpcs3(&at);
        let holds = Holds { games: ["RPCS3/games/One", "RPCS3/games", "gone.iso"].map(|game| at.0.join(game)).to_vec(), ..Holds::default() };
        let card = Card { name: "RPCS3", ..Card::default() };
        let mut read = |path: &Path, _: bool| Err(path.ends_with("One").then(|| "Not whole.".to_string()));
        let folder = [at.0.join("RPCS3")];
        let (library, cancel) = (Library::load(&here.0.join("library.json")), AtomicBool::new(false));
        let card = look(&here, card, holds, &folder, &library, &mut Vec::new(), &mut read, &mut |_, _, _| {}, &cancel).unwrap();
        let said = |name: &str, why: &str| (name.to_string(), why.to_string());
        assert_eq!(card.refused, [said("One", "Not whole."), said("gone.iso", "RPCS3 still lists it, but its files are gone.")]);
        assert!(card.no_figures && !card.knows_figures, "nor were there figures in the folder picked");
        assert_eq!(old.console, Console::Ps3);
    }

    #[test]
    fn any_other_program_of_the_name_counts_as_the_old_one_running() {
        let at = Folder::new("bring-open");
        let own = at.0.join("Omoio");
        let (ours, other) = (at.file("Omoio/dolphin/Dolphin.exe", b""), at.file("D/Dolphin.exe", b""));
        assert!(!any_outside(&[], &own) && !any_outside(&[ours.clone()], &own));
        assert!(any_outside(&[ours, other], &own));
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

    #[cfg(windows)]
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

    #[cfg(windows)]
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
        let both = |cards: &[Card]| cards[0].both_trophies.iter().map(|row| (row.id, row.unlocked)).collect::<Vec<_>>();
        assert_eq!(both(&look_at(&here, &old).0), [(3, Some((1, 1)))]);
        assert_eq!(bring_all(&at, &here, &old, false).trophies, 1);
        assert_eq!(std::fs::read(here.0.join("home/trophy/NPWR00001_00/TROPUSR.DAT")).unwrap(), theirs);
        assert_eq!(std::fs::read(&played).unwrap(), mine);
        // An empty one is kept too, since a damaged one reads the same.
        let kept = inside(&here.0.join(BEFORE)).remove(0);
        assert!(kept.join("NPWR00001_00/NPWR00001_00/TROPUSR.DAT").is_file());
        std::fs::remove_dir_all(here.0.join(BEFORE)).unwrap();

        let run = |use_theirs: bool| {
            let (cards, items) = look_at(&here, &old);
            let one = both(&cards)[0].0;
            let items = items.into_iter().enumerate().filter(|(id, _)| *id == one).collect();
            let theirs = HashSet::from_iter(use_theirs.then_some(one));
            bring(&here, &old, items, &theirs, &mut |_| Ok(()), &mut |_, _, _| {}, &AtomicBool::new(false)).unwrap()
        };
        assert_eq!(run(false).failed[0].1, OMOIOS_TROPHIES);
        assert_eq!(std::fs::read(&played).unwrap(), mine);
        use std::os::windows::fs::OpenOptionsExt;
        let icon = at.file("omoio/home/trophy/NPWR00002_00/ICON0.PNG", b"");
        let held = std::fs::OpenOptions::new().read(true).share_mode(0).open(icon).unwrap();
        assert_eq!(run(true).failed[0].1, COULDNT_READ);
        drop(held);
        assert_eq!(std::fs::read(&played).unwrap(), mine);
        assert!(inside(&here.0.join(BEFORE)).is_empty(), "no half copy is left");
        assert_eq!(run(true).trophies, 1);
        assert_eq!(std::fs::read(&played).unwrap(), theirs);
        let aside = inside(&inside(&here.0.join(BEFORE))[0]).remove(0).join("NPWR00002_00/TROPUSR.DAT");
        assert_eq!(std::fs::read(aside).unwrap(), mine, "Omoio's own is kept");
        assert!(both(&look_at(&here, &old).0).is_empty());
    }

    #[cfg(windows)]
    #[test]
    fn trophies_of_omoios_that_cant_be_read_are_never_replaced() {
        use std::os::windows::fs::OpenOptionsExt;
        let at = Folder::new("bring-trophies-held");
        let here = Here::new(&at);
        let old = [rpcs3(&at)];
        at.file(&format!("{TROPHIES}/NPWR00001_00/TROPUSR.DAT"), &tropusr(&[(0, Some(5))]));
        let ours = at.file("omoio/home/trophy/NPWR00001_00/TROPUSR.DAT", b"");
        let is_set = |item: &Item| matches!(item.thing, Thing::Set(_));
        let (_, items) = look_at(&here, &old);
        let set: Vec<_> = items.into_iter().enumerate().filter(|(_, item)| is_set(item)).collect();
        assert_eq!(set.len(), 1);
        std::fs::write(&ours, tropusr(&[(0, Some(9)), (1, Some(9))])).unwrap();

        let held = std::fs::OpenOptions::new().read(true).share_mode(0).open(&ours).unwrap();
        let (cards, items) = look_at(&here, &old);
        assert!(!items.iter().any(is_set) && cards[0].problems[0].starts_with("The trophies of 1 game couldn't be read"));
        let theirs = set.iter().map(|(id, _)| *id).collect();
        let brought = bring(&here, &old, set, &theirs, &mut |_| Ok(()), &mut |_, _, _| {}, &AtomicBool::new(false)).unwrap();
        drop(held);
        assert_eq!((brought.trophies, brought.failed[0].1.as_str()), (0, COULDNT_READ));
        assert_eq!(trophies::unlocked(&std::fs::read(&ours).unwrap()).len(), 2);

        // A damaged one is replaced, and kept.
        std::fs::write(&ours, b"damaged").unwrap();
        assert_eq!(bring_all(&at, &here, &old, false).trophies, 1);
        let kept = inside(&here.0.join(BEFORE)).remove(0).join("NPWR00001_00/NPWR00001_00/TROPUSR.DAT");
        assert_eq!(std::fs::read(kept).unwrap(), b"damaged");
    }

    #[test]
    fn a_pack_is_switched_on_for_a_game_omoio_has_and_not_again_unasked() {
        let at = Folder::new("bring-packs");
        let here = Here::new(&at);
        let old = [rpcs3(&at)];
        here.has(a_game(&at.0));
        let looked = || {
            let pack = |id: &str, game: &str| OldPack {
                id: id.to_string(),
                name: "60 FPS".to_string(),
                games: vec![game.to_string()],
                unsure: id == "unsure",
                switch_on: Box::new(|_: &AppHandle| Ok(())),
            };
            let holds = Holds { packs: vec![pack("one", GAME), pack("another", "BLUS30968"), pack("unsure", GAME)], ..Holds::default() };
            let card = Card { name: "RPCS3", console: Console::Ps3, ..Card::default() };
            let library = Library::load(&here.0.join("library.json"));
            let mut items = Vec::new();
            let mut read = |path: &Path, _: bool| Ok((a_game(path), false));
            let card = look(&here, card, holds, &[], &library, &mut items, &mut read, &mut |_, _, _| {}, &AtomicBool::new(false));
            (card.unwrap(), items)
        };
        let run = |items: Vec<Item>| {
            let items = items.into_iter().enumerate().take(1).collect();
            bring(&here, &old, items, &HashSet::new(), &mut |_| Ok(()), &mut |_, _, _| {}, &AtomicBool::new(false)).unwrap()
        };
        let library = here.0.join("library.json");
        let (_, items) = looked();
        let kept = std::fs::read(&library).unwrap();
        std::fs::remove_file(&library).unwrap();
        assert_eq!(run(items).packs, 0, "the game was left out");
        assert!(!here.0.join("on").exists());
        std::fs::write(&library, kept).unwrap();

        let (card, items) = looked();
        let said: Vec<_> = card.packs.iter().map(|row| (row.name.as_str(), row.before, row.unsure)).collect();
        assert_eq!(said, [("One, 60 FPS", false, false), ("One, 60 FPS", false, true)]);
        assert_eq!(run(items).packs, 1);
        assert_eq!(std::fs::read_to_string(here.0.join("on")).unwrap(), "one");
        assert!(looked().0.packs[0].before, "switched off in Omoio since");
    }

    /// Two old copies often hold the same hours, one copied from the other.
    #[cfg(windows)]
    #[test]
    fn time_played_is_added_once_and_only_for_games_omoio_has() {
        let at = Folder::new("bring-time");
        let here = Here::new(&at);
        let old = [rpcs3(&at), second_rpcs3(&at, 3_000_000)];
        let played = |copy: &str, hours: u64| {
            let text = format!("[Playtime]\nBLES01689={}\nBLUS30968=9000000\n", hours * 3_600_000);
            at.file(&format!("{copy}/GuiConfigs/persistent_settings.dat"), text.as_bytes());
        };
        let kept = || playtime::read(&here.0).unwrap().get(GAME).map(|game| game.seconds / 3600);
        here.has(a_game(&at.0));
        playtime::add(&here.0, GAME, 3600, 50).unwrap();
        played("RPCS3", 10);
        played("Second", 12);
        let (cards, _) = look_at(&here, &old);
        assert_eq!((cards[0].time.len(), cards[1].time.len()), (0, 1));
        assert_eq!(bring_all(&at, &here, &old, false).time, 1);
        assert_eq!(kept(), Some(13));
        // What says so is with the time itself, not in the list of the rest.
        std::fs::write(here.0.join("brought-over.json"), "{half").unwrap();
        assert_eq!(bring_all(&at, &here, &old, false).time, 0);
        assert_eq!(kept(), Some(13));
        played("RPCS3", 14);
        assert_eq!(bring_all(&at, &here, &old, false).time, 1);
        assert_eq!(kept(), Some(15));
        assert_eq!(playtime::read(&here.0).unwrap()[GAME].last, 50);

        use std::os::windows::fs::OpenOptionsExt;
        played("RPCS3", 20);
        let held = std::fs::OpenOptions::new().read(true).share_mode(0).open(here.0.join("playtime.json")).unwrap();
        let (cards, _) = look_at(&here, &old);
        drop(held);
        assert!(cards[0].time.is_empty() && cards[0].problems[0].contains("play time"));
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
        let (cards, _) = look_at(&here, &old);
        assert!(ticked(&cards).is_empty(), "played on in Omoio, it isn't copied in again");
        assert!(cards[0].figures.len() == 1 && cards[0].figures[0].before, "unless asked for");
    }

    /// The emulators' toy windows open only .bin files.
    #[test]
    fn a_toys_dump_is_added_as_a_bin_and_once_however_it_is_played_on() {
        let at = Folder::new("bring-dump");
        let data = at.0.join("omoio");
        let pad = data.join("figures").join(crate::core::toys::Toy::ToyPad.folder().unwrap());
        let batman = at.file("Batman.dump", &[1; 180]);
        assert_eq!(portal_menu::add_one(&data, &batman, true), Ok(true));
        let mut played = [9; 180];
        played[..16].fill(1);
        std::fs::write(pad.join("Batman.bin"), played).unwrap();
        assert_eq!(portal_menu::add_one(&data, &batman, true), Ok(false), "it is the one there");
        assert_eq!(portal_menu::add_one(&data, &at.file("Other/Batman.dump", &[2; 180]), true), Ok(true));
        assert_eq!(std::fs::read(pad.join("Batman 2.bin")).unwrap(), [2; 180]);
        assert_eq!(std::fs::read(pad.join("Batman.bin")).unwrap(), played);
    }

    /// Add figures with the same folder again, to get what is new in it.
    #[test]
    fn a_figure_added_by_hand_before_and_played_since_makes_no_double() {
        let at = Folder::new("add-again");
        let data = at.0.join("omoio");
        let add = |figure: &Path| portal_menu::add_one(&data, figure, false);
        let spyro = at.file("Mine/Spyro.sky", &[1; 1024]);
        let another = at.file("Other/Spyro.sky", &[2; 1024]);
        assert_eq!((add(&spyro), add(&another)), (Ok(true), Ok(true)));
        for (name, first) in [("Spyro.sky", 1), ("Spyro 2.sky", 2)] {
            // Block 8 is one a game writes to.
            let mut played = [first; 1024];
            played[128..144].fill(9);
            std::fs::write(data.join("figures").join(name), played).unwrap();
        }
        assert_eq!((add(&spyro), add(&another)), (Ok(false), Ok(false)));
        assert_eq!(portal_menu::add_one(&data, &spyro, true), Ok(true), "Bring over takes it as it was");

        let tag = at.file("Mine/Batman.bin", &[1; 180]);
        assert_eq!(add(&tag), Ok(true));
        let mut played = [9; 180];
        played[..16].fill(1);
        let pad = data.join("figures").join(crate::core::toys::Toy::ToyPad.folder().unwrap());
        std::fs::write(pad.join("Batman.bin"), played).unwrap();
        assert_eq!(add(&tag), Ok(false));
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
