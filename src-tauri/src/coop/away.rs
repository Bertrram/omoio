//! The friend's own figures while they are on the host's portal. They can't
//! be used, renamed, deleted or restored meanwhile, and each version the game
//! writes is kept beside the file until it comes home.
//!
//! No step of this can lose a figure. The file itself isn't touched while it
//! is away. In `%APPDATA%\Omoio\away` there are, by a number `away.json` has
//! for it, the figure as it was sent (`.was`), as it last came back (`.now`),
//! and where it went (`.trip`), should that list ever be lost. Once it is home
//! the newest goes in the figure's place, whole or not at all, after a copy of
//! the old one is among its earlier copies. What a crash or a power cut leaves
//! behind is taken in as Omoio starts.
//!
//! The host's PC may still have a newer version then, when the line went
//! first. So a trip is noted until that PC has said it has nothing of it any
//! more, and what is left is asked for the next time the two play. The trip's
//! name is a secret between the two PCs. A host is asked in a way that tells
//! it nothing it doesn't know, and only one that says the name is believed.
//!
//! A new figure is made by the host's emulator, since none runs here, and is
//! this player's own from then on: it is saved among the others before it goes
//! anywhere. Only one no game has written to is taken, of the character that
//! was asked for.
//!
//! A host may also be a changed Omoio that sends anything. However often it
//! does, one trip adds no more than a few earlier copies, so the figure as it
//! was sent is still among them.

use super::visitors::listed;
use crate::core::console::Console;
use crate::core::coop::code::Fingerprint;
use crate::core::coop::state::{Mine, ToPage};
use crate::core::coop::words::{mark, Bytes, Bytes1024, Bytes16, Bytes32, FromFriend, FromHost, Slot, Why};
use crate::core::figure_data::{self, SIZE};
use crate::core::figures::{self, Character, Half, Kind};
use crate::core::files::{change_list, read_list, replace};
use crate::core::loan::is_loan;
use crate::core::roster;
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

/// How many earlier copies one trip adds beside the figure as it was sent: the
/// first and the latest.
const COPIES: usize = 2;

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
    left: Bytes32,
    /// It can't be used here yet.
    away: bool,
    /// The host said this version was the last.
    last: bool,
    /// The host has had it on.
    on: bool,
    /// A PC that goes by `pc` knew nothing of the trip.
    unknown: bool,
    /// The earlier copies this trip added, by name.
    copies: Vec<String>,
}

/// Every figure that hasn't come all the way home, by number.
type Notes = BTreeMap<u32, Note>;

fn sum(figure: &[u8]) -> Bytes32 {
    Bytes(Box::new(Sha256::digest(figure).into()))
}

fn list(data: &Path) -> PathBuf {
    data.join(FOLDER).join("away.json")
}

/// Every figure that is noted. One whose files are there without a note, as
/// after the list was damaged and set aside, is noted again.
fn notes(data: &Path) -> io::Result<Notes> {
    let notes: Notes = read_list(&list(data))?;
    if numbers(data)?.iter().all(|number| notes.contains_key(number)) {
        return Ok(notes);
    }
    change_list(&list(data), |notes: &mut Notes| {
        let lost: Vec<u32> = numbers(data).unwrap_or_default().into_iter().filter(|number| !notes.contains_key(number)).collect();
        let found: Vec<_> = lost.into_iter().filter_map(|number| Some((number, note_again(data, number)?))).collect();
        let any = !found.is_empty();
        notes.extend(found);
        any
    })?;
    read_list(&list(data))
}

/// The numbers there are figures by.
fn numbers(data: &Path) -> io::Result<Vec<u32>> {
    let files = match std::fs::read_dir(data.join(FOLDER)) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        files => files?,
    };
    let figures = files.flatten().map(|entry| entry.path()).filter(|path| path.extension().is_some_and(|kind| kind == "was" || kind == "now"));
    Ok(figures.filter_map(|path| path.file_stem()?.to_str()?.parse().ok()).collect())
}

/// The note of a figure from what else is known of it. Without its trip it
/// can't be asked for any more, but what came back of it still gets home.
fn note_again(data: &Path, number: u32) -> Option<Note> {
    let came = newest(data, number).ok()?;
    if let Some(note) = std::fs::read(trip_of(data, number)).ok().and_then(|note| serde_json::from_slice::<Note>(&note).ok()) {
        return Some(Note { on: came.is_some(), ..note });
    }
    let sent = figure(&was(data, number)).ok();
    let name = roster::name(figure_data::id(&sent.as_ref().or(came.as_ref())?.0));
    Some(Note {
        file: format!("{name}.sky"),
        trip: None,
        pc: Bytes(Box::new([0; 16])),
        host: String::new(),
        left: sum(sent.as_ref().map_or(&[], |sent| sent.0.as_slice())),
        away: true,
        last: true,
        on: true,
        unknown: false,
        copies: Vec::new(),
    })
}

fn change(data: &Path, number: u32, change: impl FnOnce(&mut Note)) -> io::Result<()> {
    notes(data)?;
    change_list(&list(data), |notes: &mut Notes| notes.get_mut(&number).map(change).is_some())
}

fn was(data: &Path, number: u32) -> PathBuf {
    data.join(FOLDER).join(format!("{number}.was"))
}

fn now(data: &Path, number: u32) -> PathBuf {
    data.join(FOLDER).join(format!("{number}.now"))
}

fn trip_of(data: &Path, number: u32) -> PathBuf {
    data.join(FOLDER).join(format!("{number}.trip"))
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
    let notes = notes(data).map_err(|_| "Couldn't look up that figure. Try again.")?;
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
    let notes = notes(data).map_err(|_| format!("Couldn't look up {name}. Try again."))?;
    let there = numbers(data).map_err(|_| format!("Couldn't look up {name}. Try again."))?;
    let number = notes.keys().copied().chain(there).max().map_or(1, |last| last.saturating_add(1));
    let note = Note {
        file: file_name(path),
        trip: Some(trip.clone()),
        pc: pc.clone(),
        host: host.into(),
        left: sum(bytes.0.as_slice()),
        away: true,
        last: false,
        on: false,
        unknown: false,
        copies: Vec::new(),
    };
    let kept = keep_a_copy(data, &file_name(path), bytes.0.as_slice()).and_then(|_| {
        replace(&trip_of(data, number), serde_json::to_vec(&note)?)?;
        replace(&was(data, number), bytes.0.as_slice())?;
        change_list(&list(data), |notes: &mut Notes| {
            notes.insert(number, note);
            true
        })
    });
    if kept.is_err() {
        // It never went, so nothing may say that it did.
        let _ = remove_files(data, number);
        return Err(format!("Couldn't keep a copy of {name}, so it stays here. Check that this PC has room."));
    }
    Ok((number, bytes))
}

/// Writes a new figure among this player's own, under its character's name.
/// Never over a file that is there.
fn save_new(data: &Path, character: &Character, bytes: &[u8]) -> io::Result<PathBuf> {
    let folder = data.join("figures");
    std::fs::create_dir_all(&folder)?;
    let path = folder.join(figures::free_name(&character.name, |file| folder.join(file).exists()));
    let mut file = std::fs::File::create_new(&path)?;
    let written = io::Write::write_all(&mut file, bytes).and_then(|()| file.sync_all());
    drop(file);
    if let Err(why) = written {
        let _ = std::fs::remove_file(&path);
        return Err(why);
    }
    if let Err(why) = crate::portal_menu::note_made(data, &path, character) {
        crate::omoio_log::line(&format!("couldn't note which character a new figure is: {why}"));
    }
    Ok(path)
}

/// Keeps `bytes` among the earlier copies of the figure `file`, and makes
/// sure they are there. Gives the copy, unless the newest one was the same.
fn keep_a_copy(data: &Path, file: &str, bytes: &[u8]) -> io::Result<Option<PathBuf>> {
    let backups = data.join("figures").join("Backups");
    let taken = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |since| since.as_secs());
    let extension = Path::new(file).extension().unwrap_or_default().to_os_string();
    let new = keep_copy(file.as_ref(), &extension, bytes, &backups, taken)?;
    let newest = copies_in(&backups.join(file)).pop().ok_or(io::ErrorKind::NotFound)?;
    if std::fs::read(newest)? != bytes {
        return Err(io::ErrorKind::InvalidData.into());
    }
    Ok(new)
}

/// The same for one of the versions of a trip that has added `copies`. When
/// there are enough of them the one before goes.
fn keep_a_version(data: &Path, file: &str, bytes: &[u8], copies: &mut Vec<String>) -> io::Result<()> {
    if let Some(copy) = keep_a_copy(data, file, bytes)? {
        copies.push(file_name(&copy));
        if copies.len() > COPIES {
            let _ = remove(&copy.with_file_name(copies.remove(COPIES - 1)));
        }
    }
    Ok(())
}

/// Removes all there is of a figure but its note.
fn remove_files(data: &Path, number: u32) -> io::Result<()> {
    remove(&now(data, number))?;
    remove(&was(data, number))?;
    remove(&trip_of(data, number))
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
/// went well, and it can be done again after any of its steps. Gives whether
/// the newest version is only among the earlier copies.
fn home(data: &Path, number: u32) -> io::Result<bool> {
    let notes = notes(data)?;
    let Some(note) = notes.get(&number).filter(|note| note.away) else { return Ok(false) };
    let newest = newest(data, number)?;
    let sent = figure(&was(data, number)).ok();
    let (own, held) = own_file(data, note, sent.as_ref().or(newest.as_ref()))?;
    let (mut left, mut copies, mut apart) = (note.left.clone(), note.copies.clone(), false);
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
                keep_a_version(data, &file_name(&own), &held, &mut copies)?;
                replace(&own, newest.0.as_slice())?;
                left = sum(newest.0.as_slice());
            } else {
                keep_a_version(data, &file_name(&own), newest.0.as_slice(), &mut copies)?;
                apart = true;
            }
        }
        // Put in its place before, when noting so didn't go well.
        (Some(held), Some(_)) => left = sum(&held),
        // Nothing came. If its own file has changed since, a later version
        // still has to find that it has.
        (Some(_), None) => {}
    }
    let file = file_name(&own);
    change(data, number, |note| (note.file, note.left, note.away, note.copies) = (file, left, false, copies))?;
    forget(data, number)?;
    Ok(apart)
}

/// Forgets a figure that is home and that its host has nothing of any more.
fn forget(data: &Path, number: u32) -> io::Result<()> {
    change_list(&list(data), |notes: &mut Notes| {
        let done = notes.get(&number).is_some_and(|note| !note.away && note.trip.is_none());
        // The note goes last, since files without one are of a figure that
        // still has to get home.
        done && remove_files(data, number).is_ok() && notes.remove(&number).is_some()
    })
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
    let Ok(all) = notes(data) else { return 0 };
    let left = all.keys().filter(|&&number| home(data, number).and_then(|_| forget(data, number)).is_err()).count();
    if notes(data).is_ok_and(|notes| notes.is_empty()) && numbers(data).is_ok_and(|numbers| numbers.is_empty()) {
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
    let notes = notes(data).ok()?;
    let mut hosts: BTreeMap<&str, Vec<String>> = BTreeMap::new();
    // One that no host has said they had on, and that the PC it went to knows
    // nothing of, never got there.
    for note in notes.values().filter(|note| note.trip.is_some() && !note.last && (note.on || !note.unknown)) {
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
    id: u16,
    variant: u16,
    element: Option<figures::Element>,
    kind: Kind,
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
                id,
                variant,
                element: figure.element,
                kind: figures::kind(id),
            })
        })
        .collect()
}

/// A character the host's emulator can make a figure of, for the same menu.
#[derive(serde::Serialize)]
pub struct Offered {
    #[serde(flatten)]
    character: Character,
    element: Option<figures::Element>,
    kind: Kind,
    half: Option<Half>,
    /// A special edition that looks like the ordinary figure in the game.
    same_look: bool,
    picture: Option<PathBuf>,
}

/// The most characters taken from a host, and the longest name. All the games
/// together have under a thousand.
const MOST_OFFERED: usize = 4_000;
const LONGEST_NAME: usize = 80;

/// The characters in `list`, which a host sent, that this player can pick in
/// `title`. The list may come before the window is shown, so what is in the
/// window (`visiting`) isn't asked which game it is.
pub fn offered(app: &AppHandle, console: Console, title: &str, list: Vec<Character>) -> Vec<Offered> {
    let Ok(data) = data_dir(app) else { return Vec::new() };
    let library = crate::core::library::Library::load(&data.join("library.json"));
    let (pictures, _) = crate::collection::pictures(&data, library.games());
    let game = figures::game_from_title(title);
    let list = list.into_iter().take(MOST_OFFERED).filter(|one| one.name.len() <= LONGEST_NAME && !figures::file_safe(&one.name).is_empty()).collect();
    figures::offers(list, game, console)
        .into_iter()
        .map(|offer| Offered {
            picture: crate::collection::picture(&pictures, offer.character.id, offer.character.variant),
            element: offer.element,
            kind: offer.kind,
            half: offer.half,
            same_look: offer.same_look,
            character: offer.character,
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
    /// The host's PC, their name, and what the PC goes by in this session.
    host: Option<(Bytes16, String, Fingerprint)>,
    out: Vec<Out>,
    /// What was asked for of earlier sessions and hasn't come yet, and what the
    /// host said no to and hasn't said to be gone.
    owed: Vec<Bytes16>,
    on: Vec<Slot>,
    asks: u32,
    /// The new one that was asked for and hasn't come yet.
    making: Option<(u32, Character)>,
    said: Option<String>,
    /// One has been with the host.
    went: bool,
}

impl Trip {
    pub fn new(data: PathBuf) -> Trip {
        Trip { data, host: None, out: Vec::new(), owed: Vec::new(), on: Vec::new(), asks: 0, making: None, said: None, went: false }
    }

    /// Sends one of this player's figures to the host.
    pub fn put(&mut self, path: &Path) -> Option<FromFriend> {
        self.said = None;
        if self.one_is_coming() {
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

    /// Whether one is on its way already, and says so.
    fn one_is_coming(&mut self) -> bool {
        let coming = self.out.iter().find(|one| one.slot.is_none()).map(|one| stem(&one.path));
        let Some(name) = coming.or_else(|| self.making.as_ref().map(|(_, character)| character.name.clone())) else { return false };
        self.said = Some(format!("{name} is on its way. One at a time."));
        true
    }

    /// Asks the host for a new figure of `character`.
    pub fn make(&mut self, character: Character) -> Option<FromFriend> {
        self.said = None;
        if self.one_is_coming() {
            return None;
        }
        if self.host.is_none() {
            self.said = Some("The game isn't on yet. Try again in a moment.".to_string());
            return None;
        }
        self.asks += 1;
        let word = FromFriend::Make { ask: self.asks, id: character.id, variant: character.variant };
        self.making = Some((self.asks, character));
        Some(word)
    }

    /// Saves the new figure among this player's own, and sends it out like any
    /// other of them. The host's game may have written to it already.
    fn made(&mut self, ask: u32, figure: &Bytes1024) -> Option<FromFriend> {
        let (_, character) = self.making.take_if(|(asked, _)| *asked == ask)?;
        let name = &character.name;
        let bytes = &figure.0;
        let is_it = figure_data::number_ok(bytes)
            && !is_loan(bytes.as_slice())
            && (figure_data::id(bytes), figure_data::variant(bytes)) == (character.id, character.variant);
        if !is_it {
            self.said = Some(format!("What came wasn't a new {name}, so it wasn't saved. Try again."));
            return None;
        }
        match save_new(&self.data, &character, bytes.as_slice()) {
            Ok(path) => self.put(&path),
            Err(_) => {
                self.said = Some(format!("Couldn't save {name}. Check that this PC has room."));
                None
            }
        }
    }

    fn send(&self, path: &Path) -> Result<(u32, Bytes16, Bytes1024), String> {
        let (pc, host, _) = self.host.as_ref().ok_or("The game isn't on yet. Try again in a moment.")?;
        // Sent out again now, it would come home as two that each did
        // something else.
        if let Ok(own) = figure(path) {
            let notes = notes(&self.data).unwrap_or_default();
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

    /// Asks for all of them back. A new one that is still being made isn't
    /// waited for, or it would go on after this.
    pub fn leave(&mut self) -> Vec<FromFriend> {
        self.making = None;
        self.out.iter_mut().filter_map(|one| {
            one.leaving = true;
            one.slot.map(|_| FromFriend::Off { trip: one.trip.clone() })
        }).collect()
    }

    /// Meets the host, for the first time or on a new connection. Asks for
    /// what this PC of theirs still has from earlier sessions, and says again
    /// what they may have missed. `key` is the certificate the connection was
    /// checked by.
    pub fn meet(&mut self, pc: &Bytes16, host: &str, key: Fingerprint) -> Vec<FromFriend> {
        self.host = Some((pc.clone(), host.to_string(), key));
        let notes = notes(&self.data).unwrap_or_default();
        let mut there: Vec<Note> = notes.into_values().filter(|note| note.pc == *pc).collect();
        // What nobody knew of the last time leaves room for the rest.
        there.sort_by_key(|note| note.unknown);
        self.owed = there.into_iter().filter_map(|note| note.trip).filter(|trip| self.out.iter().all(|one| one.trip != *trip)).take(MOST_OWED).collect();
        let owed = self.owed.iter().map(|trip| FromFriend::Owed { mark: mark(trip, &key) });
        let again = self.out.iter().filter_map(|one| match one.slot {
            None => Some(FromFriend::Put { ask: one.ask, trip: one.trip.clone(), figure: one.sent.clone() }),
            Some(_) => one.leaving.then(|| FromFriend::Off { trip: one.trip.clone() }),
        });
        let making = self.making.iter().map(|(ask, character)| FromFriend::Make { ask: *ask, id: character.id, variant: character.variant });
        owed.chain(again).chain(making).collect()
    }

    /// Hears what the host says about them, and gives the answer. `host` is
    /// the host's name.
    pub fn hear(&mut self, word: &FromHost, host: &str) -> Option<FromFriend> {
        match word {
            FromHost::Done { ask, slot } => {
                if let Some(one) = self.out.iter_mut().find(|one| one.ask == *ask && one.slot.is_none()) {
                    one.slot = Some(*slot);
                    self.went = true;
                    // Also noted with the first version that comes.
                    let _ = change(&self.data, one.number, |note| note.on = true);
                    self.said = Some(format!("{} is on the portal", stem(&one.path)));
                    // Asked back before it was on.
                    return one.leaving.then(|| FromFriend::Off { trip: one.trip.clone() });
                }
                None
            }
            FromHost::Made { ask, figure } => self.made(*ask, figure),
            FromHost::No { ask, why } => {
                if let Some((_, character)) = self.making.take_if(|(asked, _)| *asked == *ask) {
                    self.said = Some(no(*why, &character.name, host));
                    return None;
                }
                let at = self.out.iter().position(|one| one.ask == *ask && one.slot.is_none())?;
                let one = self.out.remove(at);
                self.said = Some(no(*why, &stem(&one.path), host));
                self.take_home(one.number, &stem(&one.path));
                // The game may have had it for a moment, and what it wrote
                // comes yet. The host says when there is nothing.
                self.owed.push(one.trip);
                None
            }
            FromHost::Version { trip, version, last, figure } => self.version(trip, *version, *last, figure),
            FromHost::Gone { trip } => {
                self.gone(trip);
                None
            }
            FromHost::Unknown { mark: asked } => {
                self.unknown(asked);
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
        let notes = notes(&self.data).ok()?;
        let (&number, note) = notes.iter().find(|(_, note)| note.trip.as_ref() == Some(trip))?;
        let at = self.out.iter().position(|one| one.trip == *trip);
        let name = stem(Path::new(&note.file));
        // A game writes neither what a figure is nor its sectors' ends, so
        // anything else there isn't this figure. Nor does it leave one it can
        // read as one it can't.
        let is_it = |sent: Bytes1024| {
            figure_data::is_version_of(&figure.0, &sent.0) && (figure_data::is_written(&figure.0) || !figure_data::is_written(&sent.0))
        };
        if !self::figure(&was(&self.data, number)).is_ok_and(is_it) {
            if last {
                self.owed.retain(|owed| owed != trip);
            }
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
            if self.take_home(number, &name) {
                self.said = Some(format!("{name} has changed on this PC since it went, so it stays as it is. What it did in {}'s game is in its earlier copies.", note.host));
            }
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
        if (new && !note.away) || last != note.last || !note.on {
            change(&self.data, number, |note| {
                note.away |= new;
                note.last = last;
                note.on = true;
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
        let Ok(notes) = notes(&self.data) else { return };
        let Some((&number, _)) = notes.iter().find(|(_, note)| note.trip.as_ref() == Some(trip)) else { return };
        // When this can't be noted it is asked for again the next time.
        let _ = change(&self.data, number, |note| note.trip = None).and_then(|()| forget(&self.data, number));
    }

    /// This host knows nothing of a trip. That may be another PC than the one
    /// it went to, so the trip is asked for again all the same.
    fn unknown(&mut self, asked: &Bytes32) {
        let Some((_, _, key)) = &self.host else { return };
        let Some(at) = self.owed.iter().position(|trip| mark(trip, key) == *asked) else { return };
        let trip = self.owed.remove(at);
        let Ok(notes) = notes(&self.data) else { return };
        if let Some((&number, _)) = notes.iter().find(|(_, note)| note.trip.as_ref() == Some(&trip) && !note.unknown) {
            let _ = change(&self.data, number, |note| note.unknown = true);
        }
    }

    /// Whether what it did is only among its earlier copies.
    fn take_home(&mut self, number: u32, name: &str) -> bool {
        home(&self.data, number).unwrap_or_else(|_| {
            self.said = Some(format!("{name} is safe, but couldn't go back in its place yet. Omoio tries again when it starts."));
            false
        })
    }

    /// Takes them all in as they last came, at the end of the session.
    pub fn end(&mut self) {
        self.on.clear();
        self.making = None;
        let short: Vec<String> = self.out.iter().filter(|one| one.slot.is_some()).map(|one| stem(&one.path)).collect();
        let short: Vec<&str> = short.iter().map(String::as_str).collect();
        self.said = match (&self.host, short.is_empty()) {
            (Some((_, host, _)), false) => {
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

    /// The same player, for the next time the two are together.
    pub fn afresh(&self) -> Trip {
        Trip::new(self.data.clone())
    }

    pub fn is_home(&self) -> bool {
        self.out.is_empty()
    }

    /// As the page shows it.
    pub fn shown(&self) -> ToPage {
        let mine = |one: &Out| Mine { path: one.path.to_string_lossy().into_owned(), slot: one.slot, leaving: one.leaving };
        ToPage::Figures { on: self.on.clone(), mine: self.out.iter().map(mine).collect(), said: self.said.clone(), making: self.making.as_ref().map(|(_, one)| [one.id, one.variant]) }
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
