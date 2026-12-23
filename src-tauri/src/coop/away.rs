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

use crate::core::coop::state::{Mine, ToPage};
use crate::core::coop::words::{Bytes, Bytes1024, FromFriend, FromHost, Slot, Why};
use crate::core::figure_data::{self, SIZE};
use crate::core::figures;
use crate::core::loan::is_loan;
use crate::core::files::{change_list, read_list, replace};
use crate::core::vehicles::plays_on;
use crate::portal_menu::{copies_in, data_dir, is_figure, keep_copy};
use std::collections::BTreeMap;
use std::io;
use std::path::{Path, PathBuf};
use tauri::AppHandle;

const FOLDER: &str = "away";

/// The files that are away, by name, each with its number.
type Away = BTreeMap<String, u32>;

fn list(data: &Path) -> PathBuf {
    data.join(FOLDER).join("away.json")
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
    let away: Away = read_list(&list(data)).map_err(|_| "Couldn't look up that figure. Try again.")?;
    if away.contains_key(&file_name(figure)) {
        return Err(format!("{} is on your friend's portal. It comes home when you take it off there or leave.", stem(figure)));
    }
    Ok(())
}

fn figure(file: &Path) -> io::Result<Bytes1024> {
    let bytes = <Box<[u8; SIZE]>>::try_from(std::fs::read(file)?.into_boxed_slice());
    bytes.map(Bytes).map_err(|_| io::ErrorKind::InvalidData.into())
}

/// Notes that a saved figure goes away, and gives what is sent of it.
fn send(data: &Path, path: &Path) -> Result<(u32, Bytes1024), String> {
    let name = stem(path);
    if path.parent() != Some(&data.join("figures")) || !is_figure(path) {
        return Err("That isn't one of your saved figures.".to_string());
    }
    is_here_in(data, path)?;
    let bytes = figure(path).map_err(|_| format!("Couldn't read {name}. Try again."))?;
    if !figure_data::number_ok(&bytes.0) || is_loan(bytes.0.as_slice()) {
        return Err(format!("{name} isn't a figure Omoio can send."));
    }
    let away: Away = read_list(&list(data)).unwrap_or_default();
    let number = away.values().max().map_or(1, |last| last.saturating_add(1));
    let kept = keep_a_copy(data, &file_name(path), bytes.0.as_slice()).and_then(|()| {
        // One an older session left under this number is of another figure.
        remove(&now(data, number))?;
        replace(&was(data, number), bytes.0.as_slice())?;
        change_list(&list(data), |away: &mut Away| away.insert(file_name(path), number).is_none())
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

/// Puts the newest version of a figure that was away in its place. When its
/// own file has changed meanwhile, that one stays, and the version from the
/// host's game is among its earlier copies. The figure is away until this
/// went well, and it can be done again after any of its steps.
fn home(data: &Path, file: &str) -> io::Result<()> {
    let away: Away = read_list(&list(data))?;
    let Some(&number) = away.get(file) else { return Ok(()) };
    let newest = match figure(&now(data, number)) {
        Err(error) if [io::ErrorKind::NotFound, io::ErrorKind::InvalidData].contains(&error.kind()) => None,
        newest => Some(newest?),
    };
    let own = data.join("figures").join(file);
    let sent = figure(&was(data, number)).ok();
    match (std::fs::read(&own), newest) {
        // Its own file is gone, so what went out is put back at least.
        (Err(error), newest) if error.kind() == io::ErrorKind::NotFound => {
            if let Some(whole) = newest.or(sent) {
                replace(&own, whole.0.as_slice())?;
            }
        }
        (Err(error), Some(_)) => return Err(error),
        (Ok(held), Some(newest)) if held != newest.0.as_slice() => {
            let as_sent = sent.is_some_and(|sent| held == sent.0.as_slice() && figure_data::is_version_of(&newest.0, &sent.0));
            if as_sent {
                keep_a_copy(data, file, &held)?;
                replace(&own, newest.0.as_slice())?;
            } else {
                keep_a_copy(data, file, newest.0.as_slice())?;
            }
        }
        _ => {}
    }
    change_list(&list(data), |away: &mut Away| away.remove(file).is_some())?;
    let _ = remove(&now(data, number)).and(remove(&was(data, number)));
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
    let Ok(away) = read_list::<Away>(&list(data)) else { return 0 };
    let left = away.keys().filter(|file| home(data, file).is_err()).count();
    if left == 0 {
        // Copies from before a figure was noted, or after it was home.
        let _ = std::fs::remove_dir_all(data.join(FOLDER));
    }
    left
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
    sent: Bytes1024,
    ask: u32,
    /// Once the host has put it on.
    slot: Option<u8>,
    version: u32,
    leaving: bool,
}

/// This player's figures in one session.
pub(super) struct Trip {
    data: PathBuf,
    out: Vec<Out>,
    on: Vec<Slot>,
    asks: u32,
    said: Option<String>,
    /// One has been with the host.
    went: bool,
}

impl Trip {
    pub fn new(data: PathBuf) -> Trip {
        Trip { data, out: Vec::new(), on: Vec::new(), asks: 0, said: None, went: false }
    }

    /// Sends one of this player's figures to the host.
    pub fn put(&mut self, path: &Path) -> Option<FromFriend> {
        self.said = None;
        if let Some(coming) = self.out.iter().find(|one| one.slot.is_none()) {
            self.said = Some(format!("{} is on its way. One at a time.", stem(&coming.path)));
            return None;
        }
        match send(&self.data, path) {
            Ok((number, sent)) => {
                self.asks += 1;
                let word = FromFriend::Put { ask: self.asks, figure: sent.clone() };
                self.out.push(Out { path: path.to_path_buf(), number, sent, ask: self.asks, slot: None, version: 0, leaving: false });
                Some(word)
            }
            Err(why) => {
                self.said = Some(why);
                None
            }
        }
    }

    /// Asks for one of them back.
    pub fn off(&mut self, path: &Path) -> Option<FromFriend> {
        self.said = None;
        let one = self.out.iter_mut().find(|one| one.path == path)?;
        let slot = one.slot?;
        one.leaving = true;
        Some(FromFriend::Off { slot })
    }

    /// Asks for all of them back.
    pub fn leave(&mut self) -> Vec<FromFriend> {
        self.out.iter_mut().filter_map(|one| {
            one.leaving = true;
            one.slot.map(|slot| FromFriend::Off { slot })
        }).collect()
    }

    /// What is said again on a new connection, since the host may have missed
    /// it.
    pub fn again(&mut self) -> Vec<FromFriend> {
        self.out.iter_mut().filter_map(|one| match one.slot {
            None => Some(FromFriend::Put { ask: one.ask, figure: one.sent.clone() }),
            Some(slot) => one.leaving.then_some(FromFriend::Off { slot }),
        }).collect()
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
                    return one.leaving.then_some(FromFriend::Off { slot: *slot });
                }
                None
            }
            FromHost::No { ask, why } => {
                let at = self.out.iter().position(|one| one.ask == *ask && one.slot.is_none())?;
                let one = self.out.remove(at);
                self.said = Some(no(*why, &stem(&one.path), host));
                self.take_home(&one);
                None
            }
            FromHost::Version { slot, version, last, figure } => self.version(*slot, *version, *last, figure),
            FromHost::Portal { slots } => {
                self.on.clone_from(slots);
                None
            }
            _ => None,
        }
    }

    fn version(&mut self, slot: u8, version: u32, last: bool, figure: &Bytes1024) -> Option<FromFriend> {
        let have = Some(FromFriend::Have { slot, version });
        // Home already, and the host didn't hear so.
        let Some(at) = self.out.iter().position(|one| one.slot == Some(slot)) else { return have };
        let one = self.out.get_mut(at)?;
        let name = stem(&one.path);
        // A game writes neither what a figure is nor its sectors' ends, so
        // anything else there isn't this figure.
        let is_it = figure_data::is_version_of(&figure.0, &one.sent.0);
        if is_it && version > one.version {
            if figure.0 != one.sent.0 || one.version > 0 {
                if replace(&now(&self.data, one.number), figure.0.as_slice()).is_err() {
                    self.said = Some(format!("Couldn't save what {name} has done. Check that this PC has room."));
                    return None;
                }
            }
            one.version = version;
        }
        if !last {
            return have.filter(|_| is_it);
        }
        let one = self.out.remove(at);
        self.said = Some(format!("{name} is off the portal and home"));
        self.take_home(&one);
        have
    }

    fn take_home(&mut self, one: &Out) {
        if home(&self.data, &file_name(&one.path)).is_err() {
            self.said = Some(format!("{} is safe, but couldn't go back in its place yet. Omoio tries again when it starts.", stem(&one.path)));
        }
    }

    /// Takes them all in as they last came, at the end of the session.
    pub fn end(&mut self) {
        self.on.clear();
        self.said = self.went.then(|| "Your figures are home.".to_string());
        for one in std::mem::take(&mut self.out) {
            self.take_home(&one);
        }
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
