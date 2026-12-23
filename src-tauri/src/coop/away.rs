//! The friend's own figures while they are on the host's portal. They can't
//! be used, renamed, deleted or restored meanwhile, and each version the game
//! writes is kept beside the file until it comes home.
//!
//! No step of this can lose a figure. The file itself isn't touched while it
//! is away. In `%APPDATA%\Omoio\away` there are, by a number `away.json` has
//! for it, the figure as it was sent (`.was`) and as it last came back
//! (`.now`). Once it is home the newest goes in the figure's place, whole or
//! not at all, after a copy of the old one is among its earlier copies. What
//! a crash or a power cut leaves behind is taken in as Omoio starts.
//!
//! The host's PC may still have a newer version then, when the line went
//! first. So a trip is noted until that PC has said it has nothing of it any
//! more, and what is left is asked for the next time the two play.

use super::visitors::listed;
use crate::core::coop::state::{Mine, ToPage};
use crate::core::coop::words::{Bytes, Bytes1024, Bytes16, FromFriend, FromHost, Slot, Why};
use crate::core::figure_data::{self, SIZE};
use crate::core::figures;
use crate::core::loan::is_loan;
use crate::core::files::{change_list, read_list, replace};
use crate::core::vehicles::plays_on;
use crate::portal_menu::{copies_in, data_dir, is_figure, keep_copy};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::io;
use std::path::{Path, PathBuf};
use tauri::AppHandle;

const FOLDER: &str = "away";

/// No more than this is asked of one host at a time, which is what a host
/// answers (visitors.rs). The rest is asked for the next time.
const MOST_OWED: usize = 64;

/// One figure that went to a host.
#[derive(Clone, Serialize, Deserialize)]
struct Note {
    /// Its own file, by name.
    file: String,
    /// The host it went to, and the name they know this trip by. `None` once
    /// they have nothing of it any more.
    trip: Option<Bytes16>,
    pc: Bytes16,
    host: String,
    /// The sum of its own file as Omoio last left it. With another one there,
    /// somebody has changed it since.
    left: Bytes<32>,
    /// It can't be used here yet.
    away: bool,
    /// The host said this version was the last.
    last: bool,
}

/// Every figure that hasn't come all the way home, by number.
type Notes = BTreeMap<u32, Note>;

fn sum(figure: &[u8]) -> Bytes<32> {
    Bytes(Box::new(Sha256::digest(figure).into()))
}

fn list(data: &Path) -> PathBuf {
    data.join(FOLDER).join("away.json")
}

fn change(data: &Path, number: u32, change: impl FnOnce(&mut Note)) -> io::Result<()> {
    change_list(&list(data), |notes: &mut Notes| notes.get_mut(&number).map(change).is_some())
}

fn was(data: &Path, number: u32) -> PathBuf {
    data.join(FOLDER).join(format!("{number}.was"))
}

fn now(data: &Path, number: u32) -> PathBuf {
    data.join(FOLDER).join(format!("{number}.now"))
}

fn file_name(figure: &Path) -> String {
    figure.file_name().unwrap_or_default().to_string_lossy().into_owned()
}

fn stem(figure: &Path) -> String {
    figure.file_stem().unwrap_or_default().to_string_lossy().into_owned()
}

/// Whether a saved figure is here to be used or changed, or why not.
pub fn is_here(app: &AppHandle, figure: &Path) -> Result<(), String> {
    is_here_in(&data_dir(app)?, figure)
}

fn is_here_in(data: &Path, figure: &Path) -> Result<(), String> {
    let notes: Notes = read_list(&list(data)).map_err(|_| "Couldn't look up that figure. Try again.")?;
    let name = file_name(figure);
    if notes.values().any(|note| note.away && note.file.eq_ignore_ascii_case(&name)) {
        return Err(format!("{} is on your friend's portal. It comes home when you take it off there or leave.", stem(figure)));
    }
    Ok(())
}

fn figure(file: &Path) -> io::Result<Bytes1024> {
    let bytes = <Box<[u8; SIZE]>>::try_from(std::fs::read(file)?.into_boxed_slice());
    bytes.map(Bytes).map_err(|_| io::ErrorKind::InvalidData.into())
}

/// The version of a figure that came home last, if any did.
fn newest(data: &Path, number: u32) -> io::Result<Option<Bytes1024>> {
    match figure(&now(data, number)) {
        Err(error) if [io::ErrorKind::NotFound, io::ErrorKind::InvalidData].contains(&error.kind()) => Ok(None),
        newest => newest.map(Some),
    }
}

/// Notes that a saved figure goes away to `host`, and gives what is sent of
/// it.
fn send(data: &Path, path: &Path, trip: &Bytes16, pc: &Bytes16, host: &str) -> Result<(u32, Bytes1024), String> {
    let name = stem(path);
    if path.parent() != Some(&data.join("figures")) || !is_figure(path) {
        return Err("That isn't one of your saved figures.".to_string());
    }
    is_here_in(data, path)?;
    let bytes = figure(path).map_err(|_| format!("Couldn't read {name}. Try again."))?;
    if !figure_data::number_ok(&bytes.0) || is_loan(bytes.0.as_slice()) {
        return Err(format!("{name} isn't a figure Omoio can send."));
    }
    // Without it the number of one that is still away could be taken twice.
    let notes: Notes = read_list(&list(data)).map_err(|_| format!("Couldn't look up {name}. Try again."))?;
    let number = notes.keys().last().map_or(1, |last| last.saturating_add(1));
    let note = Note {
        file: file_name(path),
        trip: Some(trip.clone()),
        pc: pc.clone(),
        host: host.into(),
        left: sum(bytes.0.as_slice()),
        away: true,
        last: false,
    };
    let kept = keep_a_copy(data, &file_name(path), bytes.0.as_slice()).and_then(|()| {
        // One an older session left under this number is of another figure.
        remove(&now(data, number))?;
        replace(&was(data, number), bytes.0.as_slice())?;
        change_list(&list(data), |notes: &mut Notes| notes.insert(number, note).is_none())
    });
    kept.map_err(|_| format!("Couldn't keep a copy of {name}, so it stays here. Check that this PC has room."))?;
    Ok((number, bytes))
}

/// Keeps `bytes` among the earlier copies of the figure `file`, and makes
/// sure they are there.
fn keep_a_copy(data: &Path, file: &str, bytes: &[u8]) -> io::Result<()> {
    let backups = data.join("figures").join("Backups");
    let taken = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |since| since.as_secs());
    let extension = Path::new(file).extension().unwrap_or_default().to_os_string();
    keep_copy(file.as_ref(), &extension, bytes, &backups, taken)?;
    let newest = copies_in(&backups.join(file)).pop().ok_or(io::ErrorKind::NotFound)?;
    if std::fs::read(newest)? != bytes {
        return Err(io::ErrorKind::InvalidData.into());
    }
    Ok(())
}

fn remove(file: &Path) -> io::Result<()> {
    match std::fs::remove_file(file) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
        _ => Ok(()),
    }
}

/// Where a figure's own file is now: under its name, or another one it was
/// given since, or a free one when it is gone. With what it holds.
fn own_file(data: &Path, note: &Note, sent: Option<&Bytes1024>) -> io::Result<(PathBuf, Option<Vec<u8>>)> {
    let folder = data.join("figures");
    let named = folder.join(&note.file);
    let is_it = |held: &[u8]| {
        let held = <&[u8; SIZE]>::try_from(held).ok();
        sent.is_none_or(|sent| held.is_some_and(|held| figure_data::is_version_of(held, &sent.0)))
    };
    let there = match std::fs::read(&named) {
        Ok(held) if is_it(&held) => return Ok((named, Some(held))),
        Ok(_) => true,
        Err(error) if error.kind() == io::ErrorKind::NotFound => false,
        Err(error) => return Err(error),
    };
    if sent.is_some() {
        let files = std::fs::read_dir(&folder)?.flatten().map(|entry| entry.path()).filter(|path| is_figure(path));
        let mut same: Vec<_> = files.filter_map(|path| std::fs::read(&path).ok().filter(|held| is_it(held)).map(|held| (path, held))).collect();
        // One nobody has changed since comes first.
        same.sort_by_cached_key(|(path, held)| (sum(held) != note.left, path.clone()));
        if let Some((path, held)) = same.into_iter().next() {
            return Ok((path, Some(held)));
        }
    }
    if !there {
        return Ok((named, None));
    }
    let kind = named.extension().unwrap_or_default().to_string_lossy().into_owned();
    let free = (2..).map(|count: u32| folder.join(format!("{} {count}.{kind}", stem(&named)))).find(|path| !path.exists());
    Ok((free.unwrap_or(named), None))
}

/// Puts the newest version of a figure that was away in its place. When its
/// own file has changed meanwhile, that one stays, and the version from the
/// host's game is among its earlier copies. The figure is away until this
/// went well, and it can be done again after any of its steps.
fn home(data: &Path, number: u32) -> io::Result<()> {
    let notes: Notes = read_list(&list(data))?;
    let Some(note) = notes.get(&number).filter(|note| note.away) else { return Ok(()) };
    let newest = newest(data, number)?;
    let sent = figure(&was(data, number)).ok();
    let (own, held) = own_file(data, note, sent.as_ref())?;
    let mut left = note.left.clone();
    match (held, newest) {
        // Its own file is gone, so what went out is put back at least.
        (None, newest) => {
            if let Some(whole) = newest.or(sent) {
                replace(&own, whole.0.as_slice())?;
                left = sum(whole.0.as_slice());
            }
        }
        (Some(held), Some(newest)) if held != newest.0.as_slice() => {
            if sum(&held) == note.left {
                keep_a_copy(data, &file_name(&own), &held)?;
                replace(&own, newest.0.as_slice())?;
                left = sum(newest.0.as_slice());
            } else {
                keep_a_copy(data, &file_name(&own), newest.0.as_slice())?;
            }
        }
        // Put in its place before, when noting so didn't go well.
        (Some(held), _) => left = sum(&held),
    }
    let file = file_name(&own);
    change(data, number, |note| (note.file, note.left, note.away) = (file, left, false))?;
    forget(data, number)
}

/// Forgets a figure that is home and that its host has nothing of any more.
fn forget(data: &Path, number: u32) -> io::Result<()> {
    let mut done = false;
    change_list(&list(data), |notes: &mut Notes| {
        done = notes.get(&number).is_some_and(|note| !note.away && note.trip.is_none());
        done && notes.remove(&number).is_some()
    })?;
    if done {
        let _ = remove(&now(data, number)).and(remove(&was(data, number)));
    }
    Ok(())
}

/// Takes in what is still away from a session that Omoio didn't see the end
/// of.
pub fn take_in(app: &AppHandle) {
    let Ok(data) = data_dir(app) else { return };
    if !data.join(FOLDER).exists() {
        return;
    }
    let left = take_in_all(&data);
    if left > 0 {
        crate::omoio_log::line(&format!("{left} of this player's own didn't come home yet"));
    }
}

/// Gives how many are still away.
fn take_in_all(data: &Path) -> usize {
    let Ok(notes) = read_list::<Notes>(&list(data)) else { return 0 };
    let left = notes.keys().filter(|&&number| home(data, number).is_err()).count();
    if read_list::<Notes>(&list(data)).is_ok_and(|notes| notes.is_empty()) {
        // Copies from before a figure was noted, or after it was home.
        let _ = std::fs::remove_dir_all(data.join(FOLDER));
    }
    left
}

/// What to tell this player of figures a host may still have a newer version
/// of.
pub fn waits(app: &AppHandle) -> Option<String> {
    waits_in(&data_dir(app).ok()?)
}

fn waits_in(data: &Path) -> Option<String> {
    let notes: Notes = read_list(&list(data)).ok()?;
    let mut hosts: BTreeMap<&str, Vec<String>> = BTreeMap::new();
    for note in notes.values().filter(|note| note.trip.is_some() && !note.last) {
        let names = hosts.entry(&note.host).or_default();
        let name = stem(Path::new(&note.file));
        if !names.contains(&name) {
            names.push(name);
        }
    }
    let line = |(host, names): (&str, Vec<String>)| {
        let names: Vec<&str> = names.iter().map(String::as_str).collect();
        format!("What {} did last may still be on {host}'s PC. It comes home the next time you two play.", listed(&names))
    };
    (!hosts.is_empty()).then(|| hosts.into_iter().map(line).collect::<Vec<_>>().join(" "))
}

/// One of this player's saved figures, for the menu over the host's picture.
#[derive(serde::Serialize)]
pub struct Own {
    path: String,
    name: String,
    element: Option<figures::Element>,
    /// Read from this player's own games.
    picture: Option<PathBuf>,
}

/// The pictures of these Skylanders that this player's own games gave.
pub fn pictures(app: &AppHandle, ids: &[u16]) -> Result<Vec<Option<PathBuf>>, String> {
    let data = data_dir(app)?;
    let library = crate::core::library::Library::load(&data.join("library.json"));
    let (pictures, _) = crate::collection::pictures(&data, library.games());
    Ok(ids.iter().map(|&id| crate::collection::picture(&pictures, id, 0)).collect())
}

/// The saved figures the host's game reads, the ones used lately first.
pub fn own(app: &AppHandle) -> Vec<Own> {
    let (Some(visiting), Ok(data)) = (super::visiting(app), data_dir(app)) else { return Vec::new() };
    let library = crate::core::library::Library::load(&data.join("library.json"));
    let (pictures, _) = crate::collection::pictures(&data, library.games());
    let game = figures::game_from_title(&visiting.title);
    crate::portal_menu::list(app)
        .into_iter()
        .filter_map(|figure| {
            let (id, variant) = figure.id.zip(figure.variant)?;
            let reads = game.is_none_or(|game| figures::reads(game, id, variant)) && plays_on(visiting.console, id);
            reads.then(|| Own {
                picture: crate::collection::picture(&pictures, id, variant),
                path: figure.path,
                name: figure.name,
                element: figure.element,
            })
        })
        .collect()
}

struct Out {
    path: PathBuf,
    number: u32,
    trip: Bytes16,
    sent: Bytes1024,
    ask: u32,
    /// Once the host has put it on.
    slot: Option<u8>,
    leaving: bool,
}

/// This player's figures in one session.
pub(super) struct Trip {
    data: PathBuf,
    /// The host's PC, and their name.
    host: Option<(Bytes16, String)>,
    out: Vec<Out>,
    /// What was asked for of earlier sessions and hasn't come yet.
    owed: Vec<Bytes16>,
    on: Vec<Slot>,
    asks: u32,
    said: Option<String>,
    /// One has been with the host.
    went: bool,
}

impl Trip {
    pub fn new(data: PathBuf) -> Trip {
        Trip { data, host: None, out: Vec::new(), owed: Vec::new(), on: Vec::new(), asks: 0, said: None, went: false }
    }

    /// Sends one of this player's figures to the host.
    pub fn put(&mut self, path: &Path) -> Option<FromFriend> {
        self.said = None;
        if let Some(coming) = self.out.iter().find(|one| one.slot.is_none()) {
            self.said = Some(format!("{} is on its way. One at a time.", stem(&coming.path)));
            return None;
        }
        match self.send(path) {
            Ok((number, trip, sent)) => {
                self.asks += 1;
                let word = FromFriend::Put { ask: self.asks, trip: trip.clone(), figure: sent.clone() };
                self.out.push(Out { path: path.to_path_buf(), number, trip, sent, ask: self.asks, slot: None, leaving: false });
                Some(word)
            }
            Err(why) => {
                self.said = Some(why);
                None
            }
        }
    }

    fn send(&self, path: &Path) -> Result<(u32, Bytes16, Bytes1024), String> {
        let (pc, host) = self.host.as_ref().ok_or("The game isn't on yet. Try again in a moment.")?;
        // Sent out again now, it would come home as two that each did
        // something else.
        if let Ok(own) = figure(path) {
            let notes: Notes = read_list(&list(&self.data)).unwrap_or_default();
            let coming = notes.iter().filter(|(_, note)| note.trip.as_ref().is_some_and(|trip| self.owed.contains(trip)));
            let mut sent = coming.filter_map(|(&number, _)| figure(&was(&self.data, number)).ok());
            if sent.any(|sent| figure_data::is_version_of(&own.0, &sent.0)) {
                return Err(format!("What {} did last time is still on its way from {host}'s PC. Try again in a moment.", stem(path)));
            }
        }
        let trip = Bytes(Box::new(crate::core::coop::code::secret()?));
        let (number, sent) = send(&self.data, path, &trip, pc, host)?;
        Ok((number, trip, sent))
    }

    /// Asks for one of them back.
    pub fn off(&mut self, path: &Path) -> Option<FromFriend> {
        self.said = None;
        let one = self.out.iter_mut().find(|one| one.path == path)?;
        one.slot?;
        one.leaving = true;
        Some(FromFriend::Off { trip: one.trip.clone() })
    }

    /// Asks for all of them back.
    pub fn leave(&mut self) -> Vec<FromFriend> {
        self.out.iter_mut().filter_map(|one| {
            one.leaving = true;
            one.slot.map(|_| FromFriend::Off { trip: one.trip.clone() })
        }).collect()
    }

    /// Meets the host, for the first time or on a new connection. Asks for
    /// what this PC of theirs still has from earlier sessions, and says again
    /// what they may have missed.
    pub fn meet(&mut self, pc: &Bytes16, host: &str) -> Vec<FromFriend> {
        self.host = Some((pc.clone(), host.to_string()));
        let notes: Notes = read_list(&list(&self.data)).unwrap_or_default();
        let there = notes.into_values().filter(|note| note.pc == *pc).filter_map(|note| note.trip);
        self.owed = there.filter(|trip| self.out.iter().all(|one| one.trip != *trip)).take(MOST_OWED).collect();
        let owed = self.owed.iter().map(|trip| FromFriend::Owed { trip: trip.clone() });
        let again = self.out.iter().filter_map(|one| match one.slot {
            None => Some(FromFriend::Put { ask: one.ask, trip: one.trip.clone(), figure: one.sent.clone() }),
            Some(_) => one.leaving.then(|| FromFriend::Off { trip: one.trip.clone() }),
        });
        owed.chain(again).collect()
    }

    /// Hears what the host says about them, and gives the answer. `host` is
    /// the host's name.
    pub fn hear(&mut self, word: &FromHost, host: &str) -> Option<FromFriend> {
        match word {
            FromHost::Done { ask, slot } => {
                if let Some(one) = self.out.iter_mut().find(|one| one.ask == *ask && one.slot.is_none()) {
                    one.slot = Some(*slot);
                    self.went = true;
                    self.said = Some(format!("{} is on the portal", stem(&one.path)));
                    // Asked back before it was on.
                    return one.leaving.then(|| FromFriend::Off { trip: one.trip.clone() });
                }
                None
            }
            FromHost::No { ask, why } => {
                let at = self.out.iter().position(|one| one.ask == *ask && one.slot.is_none())?;
                let one = self.out.remove(at);
                self.said = Some(no(*why, &stem(&one.path), host));
                self.take_home(one.number, &stem(&one.path));
                self.gone(&one.trip);
                None
            }
            FromHost::Version { trip, version, last, figure } => self.version(trip, *version, *last, figure),
            FromHost::Gone { trip } => {
                self.gone(trip);
                None
            }
            FromHost::Portal { slots } => {
                self.on.clone_from(slots);
                None
            }
            _ => None,
        }
    }

    /// Keeps a version, and says so only once it is on the disk. Without that
    /// word the host keeps it too, and says it again.
    fn version(&mut self, trip: &Bytes16, version: u32, last: bool, figure: &Bytes1024) -> Option<FromFriend> {
        let notes: Notes = read_list(&list(&self.data)).ok()?;
        let (&number, note) = notes.iter().find(|(_, note)| note.trip.as_ref() == Some(trip))?;
        let at = self.out.iter().position(|one| one.trip == *trip);
        let name = stem(Path::new(&note.file));
        // A game writes neither what a figure is nor its sectors' ends, so
        // anything else there isn't this figure.
        if !self::figure(&was(&self.data, number)).is_ok_and(|sent| figure_data::is_version_of(&figure.0, &sent.0)) {
            if let Some(at) = at.filter(|_| last) {
                self.out.remove(at);
                self.said = Some(format!("What came back wasn't {name}, so {name} is home as it was."));
                self.take_home(number, &name);
            }
            return None;
        }
        let new = self.keep(number, note, last, figure);
        let Ok(new) = new else {
            self.said = Some(format!("Couldn't save what {name} has done. Make room on this PC, and Omoio tries again by itself."));
            return None;
        };
        if last {
            let late = self.owed.contains(trip);
            self.owed.retain(|owed| owed != trip);
            if let Some(at) = at {
                self.out.remove(at);
                self.said = Some(format!("{name} is off the portal and home"));
            } else if late && new {
                self.said = Some(format!("What {name} did last time is home now"));
            }
            self.take_home(number, &name);
        }
        Some(FromFriend::Have { trip: trip.clone(), version })
    }

    /// Whether this version is news.
    fn keep(&self, number: u32, note: &Note, last: bool, figure: &Bytes1024) -> io::Result<bool> {
        let had = match newest(&self.data, number)? {
            Some(newest) => newest,
            None => self::figure(&was(&self.data, number))?,
        };
        let new = had != *figure;
        // Away until it is in its place, also when Omoio starts again first.
        if (new && !note.away) || last != note.last {
            change(&self.data, number, |note| {
                note.away |= new;
                note.last = last;
            })?;
        }
        if new {
            replace(&now(&self.data, number), figure.0.as_slice())?;
        }
        Ok(new)
    }

    /// The host has nothing of this trip any more.
    fn gone(&mut self, trip: &Bytes16) {
        self.owed.retain(|owed| owed != trip);
        let Ok(notes) = read_list::<Notes>(&list(&self.data)) else { return };
        let Some((&number, _)) = notes.iter().find(|(_, note)| note.trip.as_ref() == Some(trip)) else { return };
        // When this can't be noted it is asked for again the next time.
        let _ = change(&self.data, number, |note| note.trip = None).and_then(|()| forget(&self.data, number));
    }

    fn take_home(&mut self, number: u32, name: &str) {
        if home(&self.data, number).is_err() {
            self.said = Some(format!("{name} is safe, but couldn't go back in its place yet. Omoio tries again when it starts."));
        }
    }

    /// Takes them all in as they last came, at the end of the session.
    pub fn end(&mut self) {
        self.on.clear();
        let short: Vec<String> = self.out.iter().filter(|one| one.slot.is_some()).map(|one| stem(&one.path)).collect();
        let short: Vec<&str> = short.iter().map(String::as_str).collect();
        self.said = match (&self.host, short.is_empty()) {
            (Some((_, host)), false) => {
                Some(format!("Your figures are home, but what {} did last may still be on {host}'s PC. It comes home the next time you two play.", listed(&short)))
            }
            _ => self.went.then(|| "Your figures are home.".to_string()),
        };
        for one in std::mem::take(&mut self.out) {
            self.take_home(one.number, &stem(&one.path));
        }
        // And a late one there was no room for when it came.
        take_in_all(&self.data);
    }

    pub fn is_home(&self) -> bool {
        self.out.is_empty()
    }

    /// As the page shows it.
    pub fn shown(&self) -> ToPage {
        let mine = |one: &Out| Mine { path: one.path.to_string_lossy().into_owned(), slot: one.slot, leaving: one.leaving };
        ToPage::Figures { on: self.on.clone(), mine: self.out.iter().map(mine).collect(), said: self.said.clone() }
    }
}

/// Why the host didn't put `name` on.
fn no(why: Why, name: &str, host: &str) -> String {
    match why {
        Why::PortalFull => format!("The portal is full, so {name} stays here. Take one of yours off first."),
        Why::HostFirst => format!("{host} puts a Skylander on first. Then {name} can go on."),
        Why::HostsTrap => format!("{host}'s trap is on, and a game takes one at a time."),
        Why::HostsVehicle => format!("{host}'s vehicle is on, and a game takes one at a time."),
        Why::NotAFigure => format!("{name} doesn't work in this game."),
        Why::DuelOn => format!("A duel is on, so {name} stays here until it is over."),
        Why::TooFast | Why::Busy => format!("That was too quick. Try {name} again."),
        Why::GameEnded => format!("{host}'s game isn't on yet. Try {name} again in a moment."),
        Why::Removed | Why::Failed => format!("{name} didn't go on. Try again."),
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]
mod tests;
