//! What there is of a friend's figures on the host's disk. Each has a file of
//! Omoio's own name and a note beside it, which says whose it is, by which
//! trip its owner asks for it, and which version of it they have said they
//! keep.
//!
//! One rule says what may be deleted (`let_go`): a figure goes once its owner
//! has it exactly as it is here now, and no emulator has it open. All else
//! stays, through the end of a session, a crash and a restart, until its
//! owner is back and has it. A session that is on goes by the same rule.
//!
//! The names of the trips that are over stay in a list, since only by them can
//! this PC prove to an owner who asks that it is the one they went to.

use super::read;
use crate::core::coop::words::{Bytes, Bytes1024, Bytes16};
use crate::core::figure_data;
use crate::core::files::{change_list, read_list, replace};
use crate::core::roster;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::io;
use std::os::windows::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

/// The trips there is nothing left of, the last to end at the end.
const ENDED: &str = "ended.json";
const MOST_ENDED: usize = 1_000;

/// Held while a figure and its note come or go, so neither is ever taken for
/// one without the other.
static CHANGING: Mutex<()> = Mutex::new(());

#[derive(Serialize, Deserialize)]
struct Note {
    /// What its owner is called.
    friend: String,
    trip: Bytes16,
    /// The sum of the version its owner has. At first that is the one they
    /// sent, since their own file stays as it was meanwhile.
    has: Bytes<32>,
}

fn sum(figure: &Bytes1024) -> Bytes<32> {
    let mut sum = Box::new([0; 32]);
    sum.iter_mut().zip(Sha256::digest(figure.0.as_slice())).for_each(|(to, from)| *to = from);
    Bytes(sum)
}

fn note_of(file: &Path) -> PathBuf {
    file.with_extension("json")
}

fn note(file: &Path) -> io::Result<Note> {
    Ok(serde_json::from_slice(&std::fs::read(note_of(file))?)?)
}

/// Writes down whose `file` is, which is on the portal already. Its owner has
/// it as `figure`.
pub fn belongs(file: &Path, friend: &str, trip: &Bytes16, figure: &Bytes1024) -> io::Result<()> {
    let _turn = CHANGING.lock().unwrap_or_else(PoisonError::into_inner);
    note_down(file, friend, trip, figure)
}

fn note_down(file: &Path, friend: &str, trip: &Bytes16, figure: &Bytes1024) -> io::Result<()> {
    let note = Note { friend: friend.into(), trip: trip.clone(), has: sum(figure) };
    replace(&note_of(file), serde_json::to_vec(&note)?)
}

/// Writes a figure down as `file`, and before that whose it is.
pub fn write(file: &Path, friend: &str, trip: &Bytes16, figure: &Bytes1024) -> io::Result<()> {
    let _turn = CHANGING.lock().unwrap_or_else(PoisonError::into_inner);
    let written = note_down(file, friend, trip, figure).and_then(|()| replace(file, figure.0.as_slice()));
    if written.is_err() {
        let _ = std::fs::remove_file(note_of(file));
    }
    written
}

/// Its owner has said they keep this version.
pub fn has(file: &Path, version: &Bytes1024) -> io::Result<()> {
    let _turn = CHANGING.lock().unwrap_or_else(PoisonError::into_inner);
    let note = Note { has: sum(version), ..note(file)? };
    replace(&note_of(file), serde_json::to_vec(&note)?)
}

/// The figure, when no program has it open for anything.
pub fn alone(file: &Path) -> Option<Bytes1024> {
    let opened = std::fs::OpenOptions::new().read(true).share_mode(0).open(file).ok()?;
    read(opened)
}

/// Deletes a figure whose owner has it as it is here. `false` while there is
/// anything left of it.
pub fn let_go(file: &Path) -> bool {
    let _turn = CHANGING.lock().unwrap_or_else(PoisonError::into_inner);
    if !is_there(file) {
        return remove(&note_of(file)).is_ok();
    }
    let note = match note(file) {
        Ok(note) => Some(note),
        // Its note goes first, so this one was on its way out.
        Err(error) if error.kind() == io::ErrorKind::NotFound => None,
        Err(_) => return false,
    };
    if let Some(Note { trip, has, .. }) = note {
        if alone(file).is_none_or(|figure| sum(&figure) != has) || end(file, trip).is_err() {
            return false;
        }
    }
    remove(&note_of(file)).and_then(|()| remove(file)).is_ok()
}

/// Notes that the trip of `file` is over.
fn end(file: &Path, trip: Bytes16) -> io::Result<()> {
    change_list(&file.with_file_name(ENDED), |ended: &mut Vec<Bytes16>| {
        let new = !ended.contains(&trip);
        if new {
            ended.drain(..(ended.len() + 1).saturating_sub(MOST_ENDED));
            ended.push(trip);
        }
        new
    })
}

/// The trip `is_it` is true of, if one that is over is.
pub fn ended(folder: &Path, is_it: impl Fn(&Bytes16) -> bool) -> io::Result<Option<Bytes16>> {
    Ok(read_list::<Vec<Bytes16>>(&folder.join(ENDED))?.into_iter().find(is_it))
}

/// Whether a file is there, or may be.
fn is_there(file: &Path) -> bool {
    !std::fs::symlink_metadata(file).is_err_and(|error| error.kind() == io::ErrorKind::NotFound)
}

fn remove(file: &Path) -> io::Result<()> {
    match std::fs::remove_file(file) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
        _ => Ok(()),
    }
}

/// Every figure, with its note or why that can't be read.
fn all(folder: &Path) -> io::Result<Vec<(PathBuf, io::Result<Note>)>> {
    let files = std::fs::read_dir(folder)?.flatten().filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_file()));
    let figures = files.map(|entry| entry.path()).filter(|file| file.extension().is_some_and(|kind| kind == "sky"));
    Ok(figures.map(|file| (note(&file), file)).map(|(note, file)| (file, note)).collect())
}

/// The figure whose trip `is_it` is true of, if it is still here, and that
/// trip. An error when it may be, but its note can't be read now.
pub fn find(folder: &Path, is_it: impl Fn(&Bytes16) -> bool) -> io::Result<Option<(PathBuf, Bytes16)>> {
    let mut unread = Ok(None);
    for (file, note) in all(folder)? {
        match note {
            Ok(note) if is_it(&note.trip) => return Ok(Some((file, note.trip))),
            Err(error) if error.kind() != io::ErrorKind::NotFound => unread = Err(error),
            _ => {}
        }
    }
    unread
}

/// Makes `folder`. A link in its place goes, and what it leads to stays.
pub fn make(folder: &Path) -> io::Result<()> {
    if std::fs::symlink_metadata(folder).is_ok_and(|about| about.file_type().is_symlink()) {
        std::fs::remove_dir(folder).or_else(|_| std::fs::remove_file(folder))?;
    }
    std::fs::create_dir_all(folder)
}

/// Deletes all in `folder` that nobody is owed. A link in it is taken away,
/// not followed.
pub fn tidy(folder: &Path) -> io::Result<()> {
    make(folder)?;
    let mut left = Ok(());
    for entry in std::fs::read_dir(folder)?.flatten() {
        let path = entry.path();
        let gone = match entry.file_type() {
            // The link itself, whichever kind it is.
            Ok(kind) if kind.is_symlink() => std::fs::remove_dir(&path).or_else(|_| std::fs::remove_file(&path)),
            // Follows no link either (`remove_dir_all`, Rust's std).
            Ok(kind) if kind.is_dir() => std::fs::remove_dir_all(&path),
            _ if path.extension().is_some_and(|kind| kind == "sky") => {
                let_go(&path);
                Ok(())
            }
            _ if path.file_name().is_some_and(|name| name == ENDED) => Ok(()),
            _ => {
                let _turn = CHANGING.lock().unwrap_or_else(PoisonError::into_inner);
                if is_there(&path.with_extension("sky")) { Ok(()) } else { remove(&path) }
            }
        };
        left = left.and(gone);
    }
    left
}

/// What the host is told of the figures that are still here with something
/// their owners don't have.
pub fn waits(folder: &Path) -> Option<String> {
    let mut lines: Vec<(String, Vec<&str>)> = Vec::new();
    for (file, note) in all(folder).ok()?.into_iter().filter_map(|(file, note)| Some((file, note.ok()?))) {
        // One that can't be read now may well have changed.
        let figure = std::fs::File::open(&file).ok().and_then(read);
        if figure.as_ref().is_some_and(|figure| sum(figure) == note.has) {
            continue;
        }
        let name = figure.map_or("figure", |figure| roster::name(figure_data::id(&figure.0)));
        match lines.iter_mut().find(|(friend, _)| *friend == note.friend) {
            Some((_, names)) => names.push(name),
            None => lines.push((note.friend, vec![name])),
        }
    }
    let line = |(friend, names): (String, Vec<&str>)| {
        let (has, goes) = if names.len() == 1 { ("has", "It goes") } else { ("have", "They go") };
        format!("{friend}'s {} still {has} something to take home. {goes} the next time you two play.", listed(&names))
    };
    (!lines.is_empty()).then(|| lines.into_iter().map(line).collect::<Vec<_>>().join(" "))
}

/// "Spyro, Bash and Zap".
pub fn listed(names: &[&str]) -> String {
    match names.split_last() {
        Some((last, [])) => last.to_string(),
        Some((last, others)) => format!("{} and {last}", others.join(", ")),
        None => String::new(),
    }
}
