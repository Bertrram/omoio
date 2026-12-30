//! The friend's figures while they are on the host's portal: copies in
//! `%APPDATA%\Omoio\visitors`, never the host's own. Once the friend has one
//! as it is here, it is deleted. One they don't have yet stays, however the
//! session ends, and goes home the next time the two play (visitors/kept.rs).
//!
//! A figure comes from another PC, so it is taken for nothing but its bytes:
//! 1,024 of them that a figure's own checksum agrees with. No name comes with
//! it. It gets one of Omoio's, and nothing reads what a game has kept in it.
//!
//! What the game writes goes home while the figure is still on, once the file
//! has been still for a second, and once more when it is off. That last
//! version is said again until the friend's Omoio says it has kept it, since
//! a word may be lost and a full disk may get room.

mod kept;

pub(super) use kept::listed;

use super::host;
use crate::core::coop::code::Fingerprint;
use crate::core::coop::words::{mark, Bytes, Bytes1024, Bytes16, Bytes32, FromHost, Slot, Why};
use crate::core::figure_data::{self, SIZE};
use crate::core::figures::{self, Character, Kind};
use crate::core::loan::is_loan;
use crate::core::portal_slots::{Owner, Placed};
use crate::portal_lock::{self, On};
use crate::session::Session;
use std::path::{Path, PathBuf};
use std::collections::VecDeque;
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender, TryRecvError};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager};

/// The folder in Omoio's data folder.
const FOLDER: &str = "visitors";

/// No more of a friend's figures than this at a time, which is every slot of
/// the largest portal, and no more often than this. Two put on one after the
/// other by hand are further apart, and each takes the game a moment.
const MOST: usize = 16;
const APART: Duration = Duration::from_millis(250);

/// Two figures made for a friend are further apart than this, from one done to
/// the next begun: making one through a window can take longer, and the game
/// hears no controller meanwhile. The put that follows each counts for itself.
const MAKES_APART: Duration = Duration::from_secs(1);

/// How long a new one that is on since it was made waits for its owner to put
/// it on, which their Omoio does as soon as it has it.
const CLAIMED: Duration = Duration::from_secs(10);

/// How many characters go in one word, which with the longest names stays
/// well under what a friend reads at once, and how long a name may be there.
const IN_A_PART: usize = 60;
const LONGEST_NAME: usize = 80;

/// The most parts the list goes in. All the games together fill about ten.
const MOST_PARTS: usize = 100;

/// How often it is looked whether there are any to tell of yet.
const TELL_AGAIN: Duration = Duration::from_secs(2);

/// A friend is owed no more than this at once. The rest is asked for the next
/// time.
const MOST_OWED: usize = 64;

/// A game writes a figure block by block. One that has been still this long
/// is whole.
const STILL: Duration = Duration::from_secs(1);
const LOOK_EVERY: Duration = Duration::from_millis(200);

/// How often a last version is said that the friend hasn't kept yet.
const SAY_AGAIN: Duration = Duration::from_secs(5);

/// How often an emulator that didn't let a figure go is asked again: this
/// often at first, and then more seldom for as long as the game runs.
const ASK_AGAIN: Duration = Duration::from_millis(500);
const ASK_SELDOM: Duration = Duration::from_secs(5);
const AT_FIRST: u32 = 40;

/// What the session asks of the friend's figures.
pub(super) enum Job {
    Put { ask: u32, trip: Bytes16, figure: Bytes1024 },
    /// The friend wants a new figure of a character, to keep.
    Make { ask: u32, id: u16, variant: u16 },
    /// Says no to a figure.
    Refuse { ask: u32, trip: Bytes16, why: Why },
    Off { trip: Bytes16 },
    Have { trip: Bytes16, version: u32 },
    /// The friend asks for one from an earlier session, of the PC that goes by
    /// `host` in this one.
    Owed { mark: Bytes32, host: Fingerprint },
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
    /// Puts the figure on wherever there is room, and says where. With an
    /// error it isn't on.
    fn put(&mut self, file: &Path, id: u16, variant: u16) -> Result<On, Why>;
    /// Whether `file` is still what is in `slot`. The host may take any
    /// figure off.
    fn holds(&self, slot: usize, file: &Path) -> bool;
    /// Takes `file` off `slot`, unless it is off already.
    fn off(&mut self, slot: usize, file: &Path) -> Result<(), String>;
    /// Every character the running emulator can make a figure of that the game
    /// takes. Empty while that isn't known.
    fn characters(&self) -> Vec<Character>;
    /// Has the emulator make one into `file`, which isn't there yet. Says where
    /// it is when it had to be put on to be made. With an error it is off.
    fn make(&mut self, character: &Character, file: &Path) -> Result<Option<On>, Why>;
    /// All that is on the portal.
    fn all(&self) -> Vec<Slot>;
}

/// Where a figure of the friend's is.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Place {
    On,
    /// To come off, as the friend asked, the session's end, or because the
    /// emulator never said whether it is on. Asked for this often so far.
    Leaving { asked: u32, last: Instant },
    /// Off, or as good as: the game is about to close with it on.
    Off,
    /// From an earlier session, and read only once no emulator has it open.
    Late,
}

struct Visitor {
    /// `None` for one from an earlier session, and for one the friend was told
    /// didn't go on.
    ask: Option<u32>,
    trip: Bytes16,
    slot: usize,
    file: PathBuf,
    place: Place,
    /// The emulator said it is on.
    sure: bool,
    /// The file as it was last read, and since when it is so.
    seen: Bytes1024,
    since: Instant,
    /// What went home last, as `version`. 0 is the figure as it came.
    sent: Bytes1024,
    version: u32,
    /// When the last version was said, once there is one.
    last_said: Option<Instant>,
    /// The version the friend has said they keep.
    has: u32,
}

impl Visitor {
    fn is_off(&self) -> bool {
        matches!(self.place, Place::Off | Place::Late)
    }

    fn version(&self) -> FromHost {
        FromHost::Version { trip: self.trip.clone(), version: self.version, last: self.last_said.is_some(), figure: self.sent.clone() }
    }
}

/// A new figure that is on the portal since it was made, until its owner puts
/// it on.
struct New {
    slot: usize,
    file: PathBuf,
    /// As the friend got it.
    figure: Bytes1024,
    since: Instant,
}

pub(super) struct Visitors<P> {
    portal: P,
    folder: PathBuf,
    friend: String,
    say: Box<dyn Fn(&FromHost) + Send>,
    all: Vec<Visitor>,
    /// Counts up over every figure.
    versions: u32,
    last_put: Option<Instant>,
    last_made: Option<Instant>,
    new: Option<New>,
    /// New ones that were never handed over and may still be on the portal,
    /// with their slot and when it was last asked for.
    stuck: Vec<(usize, PathBuf, Instant)>,
    /// The characters the friend was told of on this connection, the only ones
    /// made for them.
    offered: Vec<Character>,
    /// When it was last looked whether there are any.
    asked: Option<Instant>,
    /// What the friend knows is on the portal. `None` before anything was said
    /// on this connection, since they may still have what was said on the last.
    told: Option<Vec<Slot>>,
}

impl<P: Portal> Visitors<P> {
    pub fn new(portal: P, folder: PathBuf, friend: String, say: Box<dyn Fn(&FromHost) + Send>) -> Visitors<P> {
        Visitors { portal, folder, friend, say, all: Vec::new(), versions: 0, last_put: None, last_made: None, new: None, stuck: Vec::new(), offered: Vec::new(), asked: None, told: None }
    }

    pub fn put(&mut self, ask: u32, trip: Bytes16, figure: Bytes1024, now: Instant) {
        // Asked again on a new connection, since the answer was lost.
        if let Some(there) = self.all.iter().find(|one| one.trip == trip) {
            return match there.ask {
                Some(_) => (self.say)(&FromHost::Done { ask, slot: there.slot as u8 }),
                None => self.refuse(ask, trip, Why::Failed, now),
            };
        }
        match self.let_in(ask, trip.clone(), figure, now) {
            Ok(slot) => (self.say)(&FromHost::Done { ask, slot: slot as u8 }),
            Err(why) => self.refuse(ask, trip, why, now),
        }
        self.tell_portal();
    }

    /// Makes a figure for the friend to keep. The emulator makes it, as it
    /// makes the host's own. It is nobody's here: it goes to the friend at
    /// once, who puts it on like any other of theirs. One that had to be on to
    /// be made stays where it is meanwhile, if it can be read there.
    pub fn make(&mut self, ask: u32, id: u16, variant: u16, now: Instant) {
        let made = self.made(id, variant, now);
        (self.say)(&made.map_or_else(|why| FromHost::No { ask, why }, |figure| FromHost::Made { ask, figure }));
    }

    /// Says no to one that was asked for.
    fn no(&self, ask: u32, why: Why) {
        (self.say)(&FromHost::No { ask, why });
    }

    fn made(&mut self, id: u16, variant: u16, now: Instant) -> Result<Bytes1024, Why> {
        // Asked again on a new connection, since the answer was lost.
        if let Some(new) = self.new.as_mut().filter(|new| (figure_data::id(&new.figure.0), figure_data::variant(&new.figure.0)) == (id, variant)) {
            new.since = now;
            return Ok(new.figure.clone());
        }
        if self.last_made.is_some_and(|last| now.saturating_duration_since(last) < MAKES_APART) {
            return Err(Why::TooFast);
        }
        self.last_made = Some(now);
        let character = self.offered.iter().find(|one| (one.id, one.variant) == (id, variant)).cloned().ok_or(Why::NotAFigure)?;
        let file = self.folder.join(name().map_err(|_| Why::Failed)?);
        self.leave_new(now);
        let began = Instant::now();
        let made = self.portal.make(&character, &file);
        self.last_made = Some(now + began.elapsed());
        // A trap of the friend's own may have made way for it.
        self.look_off(now);
        if let Ok(Some(On { slot, sure: false })) = made {
            self.stuck.push((slot, file, now));
            return Err(Why::Failed);
        }
        // The game may have begun to write to one that is on: a game that waits
        // for a figure does at once. It goes to the friend as it is, and what
        // is written next follows it home.
        let figure = read_at(&file);
        let Ok(Some(On { slot, .. })) = made else {
            // One the emulator wrote before it ran into a problem goes too.
            // What can't be deleted now is as Omoio starts, since nobody is
            // owed it.
            let _ = std::fs::remove_file(&file);
            return made.and(figure.ok_or(Why::Failed));
        };
        let Some(figure) = figure else {
            // Dolphin lets nobody read one it made while it is on. It comes off
            // for its owner to put on, like one they had. Spyro's Adventure
            // takes that at once (six tries, 30 December 2026).
            if self.portal.off(slot, &file).is_err() {
                self.stuck.push((slot, file, now));
                return Err(Why::Failed);
            }
            let figure = read_at(&file);
            let _ = std::fs::remove_file(&file);
            return figure.ok_or(Why::Failed);
        };
        self.new = Some(New { slot, file, figure: figure.clone(), since: now + began.elapsed() });
        Ok(figure)
    }

    /// Takes off one that is nobody's.
    fn leave(&mut self, slot: usize, file: PathBuf, now: Instant) {
        if self.portal.off(slot, &file).is_ok() {
            let _ = std::fs::remove_file(&file);
        } else {
            self.stuck.push((slot, file, now));
        }
    }

    /// The new one nobody put on goes.
    fn leave_new(&mut self, now: Instant) {
        if let Some(new) = self.new.take() {
            self.leave(new.slot, new.file, now);
        }
    }

    /// The slot and file of `figure` when it is on since it was made, now
    /// noted as its owner's.
    fn claim(&mut self, trip: &Bytes16, figure: &Bytes1024, now: Instant) -> Option<(usize, PathBuf)> {
        let new = self.new.take_if(|new| new.figure == *figure)?;
        if self.portal.holds(new.slot, &new.file) && kept::belongs(&new.file, &self.friend, trip, figure).is_ok() {
            return Some((new.slot, new.file));
        }
        self.leave(new.slot, new.file, now);
        None
    }

    /// Asks again for what the emulator didn't let go of after it made it.
    fn take_off_stuck(&mut self, now: Instant) {
        let portal = &mut self.portal;
        self.stuck.retain_mut(|(slot, file, last)| {
            if now.saturating_duration_since(*last) < ASK_SELDOM {
                return true;
            }
            *last = now;
            let off = portal.off(*slot, file).is_ok();
            if off {
                // It is nobody's. What can't be deleted is as Omoio starts.
                let _ = std::fs::remove_file(file);
            }
            !off
        });
    }

    /// Tells the friend which characters there are, once that is known. A
    /// friend whose host never says so picks among their own.
    fn tell_characters(&mut self, now: Instant) {
        if !self.offered.is_empty() || self.asked.is_some_and(|last| now.saturating_duration_since(last) < TELL_AGAIN) {
            return;
        }
        self.asked = Some(now);
        self.offered = self.portal.characters();
        self.offered.retain(|one| one.name.len() <= LONGEST_NAME);
        self.offered.truncate(IN_A_PART * MOST_PARTS);
        let of = self.offered.len().div_ceil(IN_A_PART) as u8;
        for (part, list) in (1..).zip(self.offered.chunks(IN_A_PART)) {
            (self.say)(&FromHost::Characters { part, of, list: list.to_vec() });
        }
    }

    /// Says no to a figure, and what there is of it here: nothing, or what a
    /// game wrote before it came off again, which goes home like any other.
    pub fn refuse(&mut self, ask: u32, trip: Bytes16, why: Why, now: Instant) {
        (self.say)(&FromHost::No { ask, why });
        match self.all.iter().position(|one| one.trip == trip) {
            Some(at) => self.settle(at, now, true),
            None => (self.say)(&FromHost::Gone { trip }),
        }
    }

    fn let_in(&mut self, ask: u32, trip: Bytes16, figure: Bytes1024, now: Instant) -> Result<usize, Why> {
        if self.last_put.is_some_and(|last| now.saturating_duration_since(last) < APART) {
            return Err(Why::TooFast);
        }
        self.last_put = Some(now);
        let bytes = &figure.0;
        if !figure_data::number_ok(bytes) || is_loan(bytes.as_slice()) {
            return Err(Why::NotAFigure);
        }
        let (id, variant) = (figure_data::id(bytes), figure_data::variant(bytes));
        if !self.portal.reads(id, variant) {
            return Err(Why::NotAFigure);
        }
        if self.all.iter().filter(|one| !one.is_off()).count() >= MOST || self.all.len() >= MOST + MOST_OWED {
            return Err(Why::PortalFull);
        }
        let (on, file) = match self.claim(&trip, &figure, now) {
            Some((slot, file)) => (Ok(On { slot, sure: true }), file),
            None => {
                let file = self.folder.join(name().map_err(|_| Why::Failed)?);
                kept::write(&file, &self.friend, &trip, &figure).map_err(|_| Why::Failed)?;
                (self.portal.put(&file, id, variant), file)
            }
        };
        if on.is_err() && kept::let_go(&file) {
            return on.map(|on| on.slot);
        }
        self.look_off(now);
        self.all.push(Visitor {
            ask: on.is_ok().then_some(ask),
            trip,
            slot: on.map_or(0, |on| on.slot),
            file,
            place: match on {
                Ok(On { sure: true, .. }) => Place::On,
                Ok(_) => Place::Leaving { asked: 0, last: now },
                // It was on for long enough that the game may have written to
                // it.
                Err(_) => Place::Off,
            },
            sure: on.map_or(true, |on| on.sure),
            seen: figure.clone(),
            since: now,
            sent: figure,
            version: 0,
            last_said: None,
            has: 0,
        });
        on.map(|on| on.slot)
    }

    pub fn off(&mut self, trip: &Bytes16, now: Instant) {
        if let Some(at) = self.all.iter().position(|one| one.trip == *trip) {
            self.take_off(at, now);
            self.settle(at, now, true);
        }
        self.look(now);
    }

    /// Asks the emulator to let go of one that is on.
    fn take_off(&mut self, at: usize, now: Instant) {
        let Some(one) = self.all.get_mut(at).filter(|one| !one.is_off()) else { return };
        let asked = if let Place::Leaving { asked, .. } = one.place { asked } else { 0 };
        let off = self.portal.off(one.slot, &one.file).is_ok();
        one.place = if off { Place::Off } else { Place::Leaving { asked: asked.saturating_add(1), last: now } };
    }

    /// The friend has kept a version.
    pub fn have(&mut self, trip: &Bytes16, version: u32, now: Instant) {
        let Some(at) = self.all.iter().position(|one| one.trip == *trip && one.version == version && version > 0) else { return };
        if let Some(one) = self.all.get_mut(at) {
            // When this can't be noted the figure stays, and is said again.
            if kept::has(&one.file, &one.sent).is_ok() {
                one.has = version;
            }
        }
        self.settle(at, now, false);
        self.all.retain(|one| !one.file.as_os_str().is_empty());
    }

    /// Finds what is left of a trip in an earlier session.
    pub fn owed(&mut self, asked: Bytes32, host: &Fingerprint, now: Instant) {
        let is_it = |trip: &Bytes16| mark(trip, host) == asked;
        if let Some(at) = self.all.iter().position(|one| is_it(&one.trip)) {
            return self.settle(at, now, true);
        }
        // Without an answer the friend asks again the next time, as when it may
        // be here and can't be read now.
        let Ok(there) = kept::find(&self.folder, is_it) else { return };
        let Some((file, trip)) = there else {
            let Ok(ended) = kept::ended(&self.folder, is_it) else { return };
            return (self.say)(&ended.map_or(FromHost::Unknown { mark: asked }, |trip| FromHost::Gone { trip }));
        };
        if kept::let_go(&file) {
            return (self.say)(&FromHost::Gone { trip });
        }
        if self.all.len() >= MOST + MOST_OWED {
            return;
        }
        let nothing = Bytes(Box::new([0; SIZE]));
        self.all.push(Visitor {
            ask: None,
            trip,
            slot: 0,
            file,
            place: Place::Late,
            sure: true,
            seen: nothing.clone(),
            since: now,
            sent: nothing,
            version: 0,
            last_said: None,
            has: 0,
        });
        self.look(now);
    }

    pub fn again(&mut self) {
        for one in &self.all {
            if let Some(ask) = one.ask {
                (self.say)(&FromHost::Done { ask, slot: one.slot as u8 });
            }
            if one.version > 0 {
                (self.say)(&one.version());
            }
        }
        self.told = None;
        self.tell_portal();
        (self.offered, self.asked) = (Vec::new(), None);
    }

    /// Sends home what the game has written since the last look.
    pub fn look(&mut self, now: Instant) {
        self.look_off(now);
        if self.new.as_ref().is_some_and(|new| now.saturating_duration_since(new.since) >= CLAIMED) {
            self.leave_new(now);
        }
        self.take_off_stuck(now);
        for at in 0..self.all.len() {
            let Some(one) = self.all.get_mut(at) else { continue };
            match one.place {
                Place::Off | Place::Late => {
                    self.settle(at, now, false);
                    continue;
                }
                Place::Leaving { asked, last } => {
                    let wait = if asked < AT_FIRST { ASK_AGAIN } else { ASK_SELDOM };
                    if now.saturating_duration_since(last) >= wait {
                        self.take_off(at, now);
                    }
                }
                Place::On => {}
            }
            let Some(one) = self.all.get_mut(at) else { continue };
            if one.is_off() {
                self.settle(at, now, false);
                continue;
            }
            let Some(bytes) = read_at(&one.file) else { continue };
            if bytes != one.seen {
                (one.seen, one.since) = (bytes, now);
            } else if one.seen != one.sent && now.saturating_duration_since(one.since) >= STILL {
                self.versions += 1;
                (one.sent, one.version) = (one.seen.clone(), self.versions);
                (self.say)(&one.version());
            }
        }
        self.all.retain(|one| !one.file.as_os_str().is_empty());
        self.tell_portal();
        self.tell_characters(now);
    }

    /// Those that have come off, whoever took them, go home as they are now.
    fn look_off(&mut self, now: Instant) {
        for at in 0..self.all.len() {
            let Some(one) = self.all.get_mut(at).filter(|one| !one.is_off() && one.sure) else { continue };
            if !self.portal.holds(one.slot, &one.file) {
                one.place = Place::Off;
                self.settle(at, now, false);
            }
        }
    }

    /// Brings one that is off a step nearer home: its last version is said
    /// until the friend has it, and then it is deleted. What can't be read is
    /// never said to be the last, since what it holds isn't known. One that is
    /// gone has no file any more.
    fn settle(&mut self, at: usize, now: Instant, say: bool) {
        let Some(one) = self.all.get_mut(at).filter(|one| one.is_off() && !one.file.as_os_str().is_empty()) else { return };
        let figure = if one.place == Place::Late { kept::alone(&one.file) } else { read_at(&one.file) };
        let Some(figure) = figure else { return };
        let said = one.last_said.filter(|_| figure == one.sent);
        if said.is_some() && one.has == one.version && kept::let_go(&one.file) {
            one.file = PathBuf::new();
            return (self.say)(&FromHost::Gone { trip: one.trip.clone() });
        }
        if said.is_none() {
            self.versions += 1;
            (one.sent, one.version) = (figure, self.versions);
        }
        let due = said.is_none_or(|said| now.saturating_duration_since(said) >= SAY_AGAIN);
        if (due || say) && one.has != one.version {
            one.last_said = Some(now);
            (self.say)(&one.version());
        }
    }

    /// Everything goes home. Before the game is closed a figure is read where
    /// it is, which takes no time, since what the game writes is in its file
    /// at once. An emulator that lets nobody read it has it taken off. Each
    /// is on its way before the next is asked for.
    pub fn end(&mut self, stopping: bool, now: Instant) {
        if stopping {
            // It has no note, so it is deleted once the game is closed.
            self.new = None;
        }
        self.leave_new(now);
        for at in 0..self.all.len() {
            let Some(one) = self.all.get_mut(at) else { continue };
            if stopping && one.sure && !one.is_off() && read_at(&one.file).is_some() {
                one.place = Place::Off;
            } else {
                self.take_off(at, now);
            }
            self.settle(at, now, true);
        }
        self.look(now);
    }

    /// Whether nothing is on the portal, and with `hears`, whether the friend
    /// has said so of every last version too.
    pub fn is_home(&self, hears: bool) -> bool {
        (hears || self.stuck.is_empty()) && self.all.iter().all(|one| one.is_off() && (!hears || one.place == Place::Late || (one.last_said.is_some() && one.has == one.version)))
    }

    fn tell_portal(&mut self) {
        let slots = self.portal.all();
        if self.told.as_ref() != Some(&slots) {
            (self.say)(&FromHost::Portal { slots: slots.clone() });
            self.told = Some(slots);
        }
    }
}

/// A figure's file, when it is whole. Never more than a figure is read.
fn read(mut opened: std::fs::File) -> Option<Bytes1024> {
    use std::io::Read;
    if opened.metadata().ok()?.len() != SIZE as u64 {
        return None;
    }
    let mut bytes = Box::new([0u8; SIZE]);
    opened.read_exact(bytes.as_mut_slice()).ok()?;
    Some(Bytes(bytes))
}

fn read_at(file: &Path) -> Option<Bytes1024> {
    read(std::fs::File::open(file).ok()?)
}

/// 32 characters from 0 to f that nobody chose, so no name a friend could
/// think of is ever one here.
fn name() -> Result<String, String> {
    let random = crate::core::coop::code::secret()?;
    let hex: String = random.iter().map(|byte| format!("{byte:02x}")).collect();
    Ok(format!("{hex}.sky"))
}

fn folder(app: &AppHandle) -> Option<PathBuf> {
    let folder = crate::portal_menu::data_dir(app).ok()?.join(FOLDER);
    std::fs::symlink_metadata(&folder).is_ok().then_some(folder)
}

/// Throws away what a friend left behind that they have themselves, once a
/// game's emulator has let go of its files.
pub fn tidy(app: &AppHandle) {
    let Some(folder) = folder(app) else { return };
    if let Err(err) = kept::tidy(&folder) {
        crate::omoio_log::line(&format!("what a friend left behind isn't all gone: {:?}", err.kind()));
    }
}

/// `tidy` as Omoio starts. Not beside another Omoio, whose friend may be here.
pub fn tidy_left(app: &AppHandle) {
    if folder(app).is_some() && crate::backends::processes::only_omoio() {
        tidy(app);
    }
}

/// What to tell the host of figures that haven't taken everything home.
pub fn waits(app: &AppHandle) -> Option<String> {
    kept::waits(&folder(app)?)
}

/// The next job, and whether the session ends by what has come behind it, so
/// a friend who asks for a lot is not served first.
fn next_job(asked: &Receiver<Job>, waiting: &mut VecDeque<Job>) -> (Result<Job, RecvTimeoutError>, bool) {
    let job = waiting.pop_front().map_or_else(|| asked.recv_timeout(LOOK_EVERY), Ok);
    let closed = loop {
        match asked.try_recv() {
            Ok(job) => waiting.push_back(job),
            Err(why) => break why == TryRecvError::Disconnected,
        }
    };
    (job, closed || waiting.iter().any(|job| matches!(job, Job::End { .. })))
}

/// Looks after a friend's figures on a thread of its own, since putting one
/// on can take seconds and the session goes on meanwhile. `say` speaks to the
/// friend, and `tell` hears once everything is home. The thread ends with the
/// session, once nothing of the friend's is on the portal.
pub(super) fn start(app: &AppHandle, about: &host::About, friend: String, say: Box<dyn Fn(&FromHost) + Send>, tell: Sender<host::Told>) -> Option<Sender<Job>> {
    let folder = crate::portal_menu::data_dir(app).ok()?.join(FOLDER);
    kept::make(&folder).ok()?;
    let (jobs, asked) = channel();
    let portal = Real { app: app.clone(), title: about.title.clone(), console: about.console, friend: friend.clone(), brings: about.figures };
    let app = app.clone();
    std::thread::spawn(move || {
        let mut visitors = Visitors::new(portal, folder, friend, say);
        // Whether the friend is still heard, once it is ending.
        let mut ending: Option<bool> = None;
        let mut waiting = VecDeque::new();
        loop {
            let (job, ends) = next_job(&asked, &mut waiting);
            let now = Instant::now();
            let ends = ends || ending.is_some();
            match job {
                Ok(Job::Put { ask, trip, .. }) if ends => visitors.refuse(ask, trip, Why::GameEnded, now),
                Ok(Job::Put { ask, trip, figure }) => visitors.put(ask, trip, figure, now),
                Ok(Job::Make { ask, .. }) if ends => visitors.no(ask, Why::GameEnded),
                Ok(Job::Make { ask, id, variant }) => visitors.make(ask, id, variant, now),
                Ok(Job::Refuse { ask, trip, why }) => visitors.refuse(ask, trip, why, now),
                Ok(Job::Off { trip }) => visitors.off(&trip, now),
                Ok(Job::Have { trip, version }) => visitors.have(&trip, version, now),
                Ok(Job::Owed { mark, host }) => visitors.owed(mark, &host, now),
                Ok(Job::Again) => visitors.again(),
                Ok(Job::End { stopping, hears }) => {
                    visitors.end(stopping, now);
                    ending = Some(hears);
                }
                Err(RecvTimeoutError::Timeout) => {}
                // The session is over, whatever it was told.
                Err(RecvTimeoutError::Disconnected) if ending != Some(false) => {
                    visitors.end(false, now);
                    ending = Some(false);
                }
                Err(RecvTimeoutError::Disconnected) => std::thread::sleep(LOOK_EVERY),
            }
            visitors.look(now);
            let Some(hears) = ending else { continue };
            if visitors.is_home(hears) {
                let _ = tell.send(host::Told::FiguresHome);
                if !hears {
                    break;
                }
            }
        }
        // What nobody is owed. The rest waits for its owner.
        for one in &visitors.all {
            kept::let_go(&one.file);
        }
        let _ = app.emit("coop-waits", ());
    });
    Some(jobs)
}

struct Real {
    app: AppHandle,
    title: String,
    console: crate::core::console::Console,
    friend: String,
    /// The friend can bring figures into this game, and not only has some
    /// from an earlier one to take home.
    brings: bool,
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

    fn put(&mut self, file: &Path, id: u16, variant: u16) -> Result<On, Why> {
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
            Ok(On { slot, sure: true }) => format!("on slot {slot}"),
            Ok(On { slot, .. }) => format!("maybe on slot {slot}, so it comes off again"),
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
        // Closed, and what was on it with it.
        let Ok((backend, pid)) = crate::commands::running_emulator(&self.app) else { return Ok(()) };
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

    fn characters(&self) -> Vec<Character> {
        let makes = crate::commands::running_emulator(&self.app).is_ok_and(|(backend, pid)| backend.portal_makes(pid));
        if !makes || !self.brings {
            return Vec::new();
        }
        let game = figures::game_from_title(&self.title);
        let known = crate::portal_menu::known_characters(&self.app, self.console, game);
        if known.is_empty() {
            return known;
        }
        let offers = figures::offers(crate::core::editions::completed(known, game), game, self.console);
        offers.into_iter().map(|offer| offer.character).filter(|one| self.reads(one.id, one.variant)).collect()
    }

    /// RPCS3 and Dolphin make one only by putting it on, in a window of their
    /// own out of sight, as for the host's menu. While that has the front the
    /// game hears no controller, which is about a second.
    fn make(&mut self, character: &Character, file: &Path) -> Result<Option<On>, Why> {
        let (backend, pid) = crate::commands::running_emulator(&self.app).map_err(|_| Why::GameEnded)?;
        if portal_lock::with(pid, |portal| portal.lent.is_some()) {
            return Err(Why::DuelOn);
        }
        let asked = Instant::now();
        let made = match backend.portal_make(pid, character, file) {
            Ok(true) => Ok(None),
            Err(_) => Err(Why::Failed),
            // It could when the friend was told so.
            Ok(false) if !backend.portal_makes(pid) => Err(Why::Failed),
            Ok(false) => {
                let (id, variant) = (character.id, character.variant);
                let placed = Placed { owner: Owner::Friend, file: file.to_path_buf(), id, variant, kind: figures::kind(id) };
                let made = portal_lock::friend_makes(
                    pid,
                    &self.friend,
                    placed,
                    || backend.portal_figures(pid),
                    |slot| backend.portal_clear(pid, slot),
                    |slot| backend.portal_create(pid, slot, character, file),
                );
                crate::portal_menu::take_front(&self.app);
                self.changed();
                made.map(Some)
            }
        };
        let how = match &made {
            Ok(None) => "made".to_string(),
            Ok(Some(On { slot, sure: true })) => format!("made on slot {slot}"),
            Ok(Some(On { slot, .. })) => format!("made and maybe on slot {slot}, so it comes off again:"),
            Err(why) => format!("couldn't make ({why:?})"),
        };
        crate::omoio_log::line(&format!("a friend's own: {how} figure {} {:#06x}, after {} ms", character.id, character.variant, asked.elapsed().as_millis()));
        made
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
