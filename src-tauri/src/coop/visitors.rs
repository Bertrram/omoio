//! The friend's figures while they are on the host's portal: copies in
//! `%APPDATA%\Omoio\visitors`, emptied at the end of a session and at every
//! start of Omoio, and never the host's own.
//!
//! A figure comes from another PC, so it is taken for nothing but its bytes:
//! 1,024 of them that a figure's own checksum agrees with. No name comes with
//! it. It gets one of Omoio's, and nothing reads what a game has kept in it.
//!
//! What the game writes goes home while the figure is still on, once the file
//! has been still for a second, and once more when it is off. The friend's
//! Omoio says which version it has kept, and says it again on a new
//! connection when a word was lost with the old one.

use super::host;
use crate::core::coop::words::{Bytes, Bytes1024, FromHost, Slot, Why};
use crate::core::figure_data::{self, SIZE};
use crate::core::figures::{self, Kind};
use crate::core::portal_slots::{Owner, Placed};
use crate::portal_lock;
use crate::session::Session;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, RecvTimeoutError, Sender};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager};

/// The folder in Omoio's data folder.
const FOLDER: &str = "visitors";

/// No more of a friend's figures than this at a time, which is every slot of
/// the largest portal, and no more often than this.
const MOST: usize = 16;
const APART: Duration = Duration::from_secs(1);

/// A game writes a figure block by block. One that has been still this long
/// is whole.
const STILL: Duration = Duration::from_secs(1);
const LOOK_EVERY: Duration = Duration::from_millis(200);

/// How long the session hears nothing of the friend's figures before their
/// copies go anyway, once it has ended.
const GIVES_UP: Duration = Duration::from_secs(20);

/// Where the figures Omoio lends for a duel carry their mark, and the mark
/// (`core/loan.rs` on branch 050-duel). They are lent for the duel alone, so
/// one is never let in here.
const LOAN: &[u8] = b"OmoioLn1";
const LOAN_AT: std::ops::Range<usize> = 8..16;

pub fn is_loan(figure: &[u8; SIZE]) -> bool {
    figure.get(LOAN_AT) == Some(LOAN)
}

/// What the session asks of the friend's figures.
pub(super) enum Job {
    Put { ask: u32, figure: Bytes1024 },
    Off { slot: u8 },
    Have { slot: u8, version: u32 },
    /// The friend is on a new connection, and may have missed what was said
    /// on the last one.
    Again,
    /// All of them go off and home. `stopping` when the game is about to be
    /// closed, and `hears` while the friend can still say what they kept.
    End { stopping: bool, hears: bool },
}

/// The running game's portal, as far as a friend's figures need it.
pub(super) trait Portal: Send {
    /// Whether the running game knows this figure.
    fn reads(&self, id: u16, variant: u16) -> bool;
    /// Puts the figure on wherever there is room, and says where.
    fn put(&mut self, file: &Path, id: u16, variant: u16) -> Result<usize, Why>;
    /// Whether `file` is still what is in `slot`. The host may take any
    /// figure off.
    fn holds(&self, slot: usize, file: &Path) -> bool;
    /// Takes `file` off `slot`, unless it is off already.
    fn off(&mut self, slot: usize, file: &Path) -> Result<(), String>;
    /// All that is on the portal.
    fn all(&self) -> Vec<Slot>;
}

struct Visitor {
    ask: u32,
    slot: usize,
    file: PathBuf,
    /// The file as it was last read, and since when it is so.
    seen: Bytes1024,
    since: Instant,
    /// What went home last, as `version`. 0 is the figure as it came.
    sent: Bytes1024,
    version: u32,
    /// Off the portal, so the version that went home last is the last one.
    off: bool,
}

impl Visitor {
    fn version(&self) -> FromHost {
        FromHost::Version { slot: self.slot as u8, version: self.version, last: self.off, figure: self.sent.clone() }
    }
}

pub(super) struct Visitors<P> {
    portal: P,
    folder: PathBuf,
    say: Box<dyn Fn(&FromHost) + Send>,
    all: Vec<Visitor>,
    /// Counts up over every figure, so a number is never of another one that
    /// was in the same slot.
    versions: u32,
    last_put: Option<Instant>,
    told: Vec<Slot>,
}

impl<P: Portal> Visitors<P> {
    pub fn new(portal: P, folder: PathBuf, say: Box<dyn Fn(&FromHost) + Send>) -> Visitors<P> {
        Visitors { portal, folder, say, all: Vec::new(), versions: 0, last_put: None, told: Vec::new() }
    }

    pub fn put(&mut self, ask: u32, figure: Bytes1024, now: Instant) {
        // Asked again on a new connection, since the answer was lost.
        if let Some(there) = self.all.iter().find(|one| one.ask == ask) {
            return (self.say)(&FromHost::Done { ask, slot: there.slot as u8 });
        }
        let word = match self.let_in(ask, figure, now) {
            Ok(slot) => FromHost::Done { ask, slot: slot as u8 },
            Err(why) => FromHost::No { ask, why },
        };
        (self.say)(&word);
        self.tell_portal();
    }

    fn let_in(&mut self, ask: u32, figure: Bytes1024, now: Instant) -> Result<usize, Why> {
        if self.last_put.is_some_and(|last| now.saturating_duration_since(last) < APART) {
            return Err(Why::TooFast);
        }
        self.last_put = Some(now);
        let bytes = &figure.0;
        if !figure_data::number_ok(bytes) || is_loan(bytes) {
            return Err(Why::NotAFigure);
        }
        let (id, variant) = (figure_data::id(bytes), figure_data::variant(bytes));
        if !self.portal.reads(id, variant) {
            return Err(Why::NotAFigure);
        }
        if self.all.len() >= MOST {
            return Err(Why::PortalFull);
        }
        let file = self.folder.join(name().map_err(|_| Why::Failed)?);
        write_new(&file, bytes.as_slice()).map_err(|_| Why::Failed)?;
        let slot = self.portal.put(&file, id, variant).inspect_err(|_| {
            let _ = std::fs::remove_file(&file);
        })?;
        self.look_off();
        self.all.push(Visitor { ask, slot, file, seen: figure.clone(), since: now, sent: figure, version: 0, off: false });
        Ok(slot)
    }

    pub fn off(&mut self, slot: u8, now: Instant) {
        // Said again when it is off already and its last version was lost.
        for one in self.all.iter().filter(|one| one.slot == usize::from(slot)) {
            if one.off {
                (self.say)(&one.version());
            } else {
                let _ = self.portal.off(one.slot, &one.file);
            }
        }
        self.look(now);
    }

    /// The friend has kept a version. After the last one nothing of the
    /// figure is left here.
    pub fn have(&mut self, slot: u8, version: u32) {
        self.all.retain(|one| {
            let home = one.off && one.slot == usize::from(slot) && one.version == version;
            if home {
                let _ = std::fs::remove_file(&one.file);
            }
            !home
        });
    }

    pub fn again(&mut self) {
        for one in &self.all {
            (self.say)(&FromHost::Done { ask: one.ask, slot: one.slot as u8 });
            if one.version > 0 {
                (self.say)(&one.version());
            }
        }
        self.told.clear();
        self.tell_portal();
    }

    /// Sends home what the game has written since the last look.
    pub fn look(&mut self, now: Instant) {
        self.look_off();
        for one in self.all.iter_mut().filter(|one| !one.off) {
            let Some(bytes) = read(&one.file) else { continue };
            if bytes != one.seen {
                (one.seen, one.since) = (bytes, now);
            } else if one.seen != one.sent && now.saturating_duration_since(one.since) >= STILL {
                self.versions += 1;
                (one.sent, one.version) = (one.seen.clone(), self.versions);
                (self.say)(&one.version());
            }
        }
        self.tell_portal();
    }

    /// Those that have come off, whoever took them, go home as they are now.
    fn look_off(&mut self) {
        for one in self.all.iter_mut().filter(|one| !one.off) {
            if !self.portal.holds(one.slot, &one.file) {
                self.versions += 1;
                last(one, self.versions);
                (self.say)(&one.version());
            }
        }
    }

    /// Everything goes home. Before the game is closed a figure is read where
    /// it is, which takes no time, since what the game writes is in its file
    /// at once. An emulator that lets nobody read it has it taken off.
    pub fn end(&mut self, stopping: bool) {
        for one in self.all.iter_mut().filter(|one| !one.off) {
            if stopping && read(&one.file).is_some() {
                self.versions += 1;
                last(one, self.versions);
                (self.say)(&one.version());
            } else {
                let _ = self.portal.off(one.slot, &one.file);
            }
        }
        self.look_off();
        self.tell_portal();
    }

    /// Whether nothing is on the portal, and with `hears`, whether the friend
    /// has said so of every last version too.
    pub fn is_home(&self, hears: bool) -> bool {
        if hears { self.all.is_empty() } else { self.all.iter().all(|one| one.off) }
    }

    fn tell_portal(&mut self) {
        let slots = self.portal.all();
        if slots != self.told {
            (self.say)(&FromHost::Portal { slots: slots.clone() });
            self.told = slots;
        }
    }
}

/// The figure is off, or as good as. What can't be read any more goes as it
/// last could.
fn last(one: &mut Visitor, version: u32) {
    if let Some(bytes) = read(&one.file) {
        one.sent = bytes;
    } else {
        one.sent = one.seen.clone();
    }
    (one.version, one.off) = (version, true);
}

/// A figure's file, when it is whole. Never more than a figure is read.
fn read(file: &Path) -> Option<Bytes1024> {
    use io::Read;
    let mut opened = std::fs::File::open(file).ok()?;
    if opened.metadata().ok()?.len() != SIZE as u64 {
        return None;
    }
    let mut bytes = Box::new([0u8; SIZE]);
    opened.read_exact(bytes.as_mut_slice()).ok()?;
    Some(Bytes(bytes))
}

/// 32 characters from 0 to f that nobody chose, so no name a friend could
/// think of is ever one here.
fn name() -> Result<String, String> {
    let random = crate::core::coop::code::secret()?;
    let hex: String = random.iter().take(16).map(|byte| format!("{byte:02x}")).collect();
    Ok(format!("{hex}.sky"))
}

fn write_new(file: &Path, bytes: &[u8]) -> io::Result<()> {
    use io::Write;
    let mut new = std::fs::OpenOptions::new().write(true).create_new(true).open(file)?;
    new.write_all(bytes)?;
    new.sync_all()
}

/// Makes `folder`. A link in its place goes, and what it leads to stays.
fn make(folder: &Path) -> io::Result<()> {
    if std::fs::symlink_metadata(folder).is_ok_and(|about| about.file_type().is_symlink()) {
        std::fs::remove_dir(folder).or_else(|_| std::fs::remove_file(folder))?;
    }
    std::fs::create_dir_all(folder)
}

/// Leaves `folder` there with nothing in it. A link in it is taken away, not
/// followed.
fn empty(folder: &Path) -> io::Result<()> {
    make(folder)?;
    let mut left = Ok(());
    for entry in std::fs::read_dir(folder)?.flatten() {
        let path = entry.path();
        let gone = match entry.file_type() {
            // The link itself, whichever kind it is.
            Ok(kind) if kind.is_symlink() => std::fs::remove_dir(&path).or_else(|_| std::fs::remove_file(&path)),
            // Follows no link either (`remove_dir_all`, Rust's std).
            Ok(kind) if kind.is_dir() => std::fs::remove_dir_all(&path),
            _ => std::fs::remove_file(&path),
        };
        left = left.and(gone);
    }
    left
}

fn folder(app: &AppHandle) -> Option<PathBuf> {
    Some(crate::portal_menu::data_dir(app).ok()?.join(FOLDER))
}

/// Throws away what a friend left behind, at the start of Omoio and once a
/// game's emulator has let go of its files.
pub fn tidy(app: &AppHandle) {
    let Some(folder) = folder(app).filter(|folder| std::fs::symlink_metadata(folder).is_ok()) else { return };
    if let Err(err) = empty(&folder) {
        crate::omoio_log::line(&format!("what a friend left behind isn't all gone: {:?}", err.kind()));
    }
}

/// Looks after a friend's figures on a thread of its own, since putting one
/// on can take seconds and the session goes on meanwhile. `say` speaks to the
/// friend, and `tell` hears once everything is home. The thread ends with the
/// session.
pub(super) fn start(app: &AppHandle, about: &host::About, friend: String, say: Box<dyn Fn(&FromHost) + Send>, tell: Sender<host::Told>) -> Option<Sender<Job>> {
    let folder = folder(app)?;
    make(&folder).ok()?;
    let (jobs, asked) = channel();
    let portal = Real { app: app.clone(), title: about.title.clone(), console: about.console, friend };
    std::thread::spawn(move || {
        let mut visitors = Visitors::new(portal, folder, say);
        let mut ending: Option<(bool, Instant)> = None;
        loop {
            let job = asked.recv_timeout(LOOK_EVERY);
            let now = Instant::now();
            match job {
                Ok(Job::Put { ask, .. }) if ending.is_some() => (visitors.say)(&FromHost::No { ask, why: Why::GameEnded }),
                Ok(Job::Put { ask, figure }) => visitors.put(ask, figure, now),
                Ok(Job::Off { slot }) => visitors.off(slot, now),
                Ok(Job::Have { slot, version }) => visitors.have(slot, version),
                Ok(Job::Again) => visitors.again(),
                Ok(Job::End { stopping, hears }) => {
                    visitors.end(stopping);
                    ending = Some((hears, now));
                }
                Err(RecvTimeoutError::Timeout) => {}
                // The session is over, whatever it was told.
                Err(RecvTimeoutError::Disconnected) if ending.is_none_or(|(hears, _)| hears) => {
                    visitors.end(false);
                    ending = Some((false, now));
                }
                Err(RecvTimeoutError::Disconnected) => std::thread::sleep(LOOK_EVERY),
            }
            visitors.look(now);
            let Some((hears, since)) = ending else { continue };
            if visitors.is_home(hears) || now.saturating_duration_since(since) > GIVES_UP {
                break;
            }
            // One the emulator didn't let go of is asked for again.
            if !visitors.is_home(false) {
                visitors.end(false);
            }
        }
        for one in &visitors.all {
            let _ = std::fs::remove_file(&one.file);
        }
        let _ = tell.send(host::Told::FiguresHome);
    });
    Some(jobs)
}

struct Real {
    app: AppHandle,
    title: String,
    console: crate::core::console::Console,
    friend: String,
}

impl Real {
    fn pid(&self) -> Option<u32> {
        self.app.state::<Session>().pid()
    }

    /// The host's menu shows what is on, so it reads it again.
    fn changed(&self) {
        let _ = self.app.emit("portal-guests", ());
    }
}

impl Portal for Real {
    fn reads(&self, id: u16, variant: u16) -> bool {
        let known = figures::kind(id) != Kind::Character || figures::element(id).is_some();
        let read = figures::game_from_title(&self.title).is_none_or(|game| figures::reads(game, id, variant));
        known && read && crate::core::vehicles::plays_on(self.console, id)
    }

    fn put(&mut self, file: &Path, id: u16, variant: u16) -> Result<usize, Why> {
        let (backend, pid) = crate::commands::running_emulator(&self.app).map_err(|_| Why::GameEnded)?;
        let asked = Instant::now();
        let placed = Placed { owner: Owner::Friend, file: file.to_path_buf(), id, variant, kind: figures::kind(id) };
        let put = portal_lock::friend_puts(
            pid,
            &self.friend,
            placed,
            || backend.portal_figures(pid),
            |slot| backend.portal_clear(pid, slot),
            |slot| backend.portal_load(pid, slot, file),
        );
        // The emulator's own windows may have taken the front.
        crate::portal_menu::take_front(&self.app);
        let how = match &put {
            Ok(slot) => format!("on slot {slot}"),
            Err(why) => format!("not on, {why:?}"),
        };
        crate::omoio_log::line(&format!("a friend's own: {how}, after {} ms", asked.elapsed().as_millis()));
        self.changed();
        put
    }

    fn holds(&self, slot: usize, file: &Path) -> bool {
        self.pid().is_some_and(|pid| {
            portal_lock::with(pid, |portal| {
                portal.slots.at(slot).is_some_and(|placed| placed.file == file) && portal.on.get(slot).is_some_and(|name| !name.is_empty())
            })
        })
    }

    fn off(&mut self, slot: usize, file: &Path) -> Result<(), String> {
        let (backend, pid) = crate::commands::running_emulator(&self.app)?;
        let asked = Instant::now();
        let off = portal_lock::with(pid, |portal| {
            if portal.slots.at(slot).is_none_or(|placed| placed.file != file) {
                return Ok(());
            }
            portal.clear(slot, || backend.portal_clear(pid, slot)).map(|_| ())
        });
        crate::portal_menu::take_front(&self.app);
        let how = if off.is_ok() { "off" } else { "still on" };
        crate::omoio_log::line(&format!("a friend's own: {how} slot {slot}, after {} ms", asked.elapsed().as_millis()));
        self.changed();
        off
    }

    fn all(&self) -> Vec<Slot> {
        let Some(pid) = self.pid() else { return Vec::new() };
        portal_lock::with(pid, |portal| {
            let named = |slot: usize| portal.on.get(slot).filter(|name| !name.is_empty());
            [Owner::Host, Owner::Friend]
                .into_iter()
                .flat_map(|owner| portal.slots.of(owner))
                .filter_map(|(slot, placed)| {
                    Some(Slot { slot: slot as u8, owner: placed.owner, id: placed.id, variant: placed.variant, name: named(slot)?.clone() })
                })
                .collect()
        })
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]
pub(super) mod tests;
