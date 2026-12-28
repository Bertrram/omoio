//! Playing with a friend over the internet: the network, the capture of the
//! game and the session that joins them. The parts with no input or output
//! are in `core::coop`.
//!
//! On the host, the game's window (capture.rs) and sound (sound.rs) are
//! encoded and go to the friend over WebRTC (peer.rs), and the friend's pad
//! comes back the same way. On both PCs one socket carries all of it
//! (path.rs). The friend's picture is a WebView2 page, which talks to its own
//! Omoio over 127.0.0.1 (relay.rs). Before all that, a short code can bring
//! the two PCs together (meeting.rs).
//!
//! The rest of Omoio calls only what is in this file.
//!
//! What is read here comes from another PC, and a panic would close Omoio
//! with the game, so these modules may not unwrap or index either.

#![deny(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

pub mod away;
pub mod capture;
pub mod commands;
#[cfg_attr(target_os = "linux", path = "encode_linux.rs")]
pub mod encode;
mod friend;
pub mod heard;
mod host;
mod lender;
pub mod meeting;
pub mod path;
pub mod peer;
/// The friend's end of the connection where the webview has no WebRTC.
#[cfg(target_os = "linux")]
#[path = "receiver_linux.rs"]
pub mod receiver;
pub mod relay;
#[cfg(debug_assertions)]
mod scripted;
pub mod sound;
mod strip;
pub mod visitors;
#[cfg_attr(target_os = "linux", path = "xbox_pad_linux.rs")]
pub mod xbox_pad;

use crate::backends::friend::WayIn;
use crate::backends::{EmulatorBackend, NO_FRIENDS_YET};
use crate::core::console::Console;
use crate::core::coop::code::{Fingerprint, Name, Place, Unreadable};
use crate::core::coop::pad::FriendPad;
use crate::core::coop::state::{CoopState, Step, ToPage, Who};
use crate::core::coop::turns::{Turn, Turns, Way};
use crate::core::coop::words::{Bytes, Bytes16, Phase, Why};
use crate::core::coop::{code, short, shown};
use crate::core::library::Game;
use crate::core::settings::Settings;
use crate::session::Session;
use host::{Game as Now, Kind};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};
use tauri::ipc::Channel;
use tauri::{AppHandle, Emitter, Manager};
use tokio::sync::oneshot;

/// Why the picture or sound can't be sent.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Trouble {
    NoEncoder,
    EncoderBusy,
    NoCapture,
    /// The window isn't one of the emulator's process.
    NotTheGame,
    /// The window has closed.
    GameClosed,
    NoSound,
}

impl Trouble {
    /// What the player is told, with what to do about it.
    pub fn says(self) -> &'static str {
        match self {
            #[cfg(windows)]
            Trouble::NoEncoder => {
                "This PC couldn't turn the game's picture into video. Update the graphics driver, then try again."
            }
            #[cfg(target_os = "linux")]
            Trouble::NoEncoder => {
                "This PC couldn't turn the game's picture into video. Start the game again. If that doesn't help, Omoio's log on the Logs page says why."
            }
            #[cfg(windows)]
            Trouble::EncoderBusy => {
                "The graphics card's video encoder is taken. Stop any recording or streaming, then try again."
            }
            #[cfg(target_os = "linux")]
            Trouble::EncoderBusy => {
                "The video encoder is busy. Start the game again."
            }
            #[cfg(windows)]
            Trouble::NoCapture => {
                "Windows didn't let Omoio take the game's picture, so your friend can't see it. Start the game again. If that doesn't help, Omoio's log on the Logs page says why."
            }
            #[cfg(target_os = "linux")]
            Trouble::NoCapture => {
                "Omoio couldn't take the game's picture, so your friend can't see it. Start the game again. If that doesn't help, Omoio's log on the Logs page says why."
            }
            Trouble::NotTheGame => "Omoio didn't find the game's window. Start the game again.",
            Trouble::GameClosed => "The game has closed.",
            Trouble::NoSound => "Omoio couldn't take the game's sound, so your friend plays without it.",
        }
    }
}

/// Work on a thread of its own that goes on until this is dropped, which
/// waits for it to end.
pub struct Running {
    stop: Arc<AtomicBool>,
    /// Nothing is ever said over it. It is gone when the work is.
    ended: Receiver<()>,
    thread: Option<std::thread::JoinHandle<()>>,
}

/// How long is waited at most. Windows and the drivers have never come back
/// from some calls, and Omoio must be able to go on after a game all the same.
/// The picture and the sound together fit in the three seconds of `wind_down`.
const ENDS: Duration = Duration::from_millis(1_200);

impl Running {
    /// Starts `work`, which ends soon after what it is given turns true.
    pub fn start(work: impl FnOnce(&AtomicBool) + Send + 'static) -> Running {
        let stop = Arc::new(AtomicBool::new(false));
        let stopping = stop.clone();
        let (end, ended) = channel::<()>();
        let thread = std::thread::spawn(move || {
            let _end = end;
            work(&stopping);
        });
        Running { stop, ended, thread: Some(thread) }
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        let hangs = matches!(self.ended.recv_timeout(ENDS), Err(RecvTimeoutError::Timeout));
        if let Some(thread) = self.thread.take().filter(|_| !hangs) {
            let _ = thread.join();
        }
    }
}

/// The friend's window, with the host's picture in it.
pub const VISIT: &str = "visit";

/// How long a long code can be used.
const INVITE_LASTS: Duration = Duration::from_secs(600);

/// How long a friend who is gone is waited for.
const WAITS: Duration = Duration::from_secs(60);

/// The same in a running game, when both Omoios can hold a session at rest.
/// Until then the friend is back without being let in again. After it someone
/// else may sit at that PC, so the host is asked.
const WAITS_IN_GAME: Duration = Duration::from_secs(300);

/// How long a session at rest is kept without a line to the other PC.
const KEPT_WITHOUT_A_LINE: Duration = Duration::from_secs(3600);

/// How long after a player asked for it a start is still the one that makes a
/// place for a friend. A later one is for playing alone.
const STARTS_AGAIN: Duration = Duration::from_secs(120);

/// From a press to the picture that shows it, over this many milliseconds the
/// line is called slow.
const SLOW_MS: u32 = 100;

/// How long a session gets to end before whoever asked goes on without it.
const ENDS_IN: Duration = Duration::from_secs(3);

/// After the host took the controller back, the same button opens nothing for
/// this long: a second press, sure of being needed, would open the card over
/// the game the host now plays.
const TAKING: Duration = Duration::from_secs(1);

const NO_ADDRESS: &str = "This network didn't say what this PC's address is. Try another network.";
const NONE_ON: &str = "There is no friend to do that with.";
const VISITING: &str = "You are joining a friend. Leave that first.";

fn hold<T: ?Sized>(lock: &Mutex<T>) -> MutexGuard<'_, T> {
    lock.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Microseconds on this PC's performance counter, which the pictures are
/// stamped with too.
#[cfg(target_os = "linux")]
fn clock_us() -> u64 {
    let mut at = libc::timespec { tv_sec: 0, tv_nsec: 0 };
    // SAFETY: fills in the struct handed over.
    unsafe { libc::clock_gettime(libc::CLOCK_MONOTONIC, &mut at) };
    at.tv_sec as u64 * 1_000_000 + at.tv_nsec as u64 / 1_000
}

/// The same on Windows.
#[cfg(windows)]
fn clock_us() -> u64 {
    use windows::Win32::System::Performance::{QueryPerformanceCounter, QueryPerformanceFrequency};
    let (mut count, mut a_second) = (0, 0);
    let _ = unsafe { QueryPerformanceCounter(&mut count) };
    let _ = unsafe { QueryPerformanceFrequency(&mut a_second) };
    (count as u128 * 1_000_000 / (a_second as u128).max(1)) as u64
}

/// What the player is told of a long code that can't be used. `reply` is
/// whether the one the friend sends back was wanted.
fn unreadable(why: Unreadable, reply: bool) -> &'static str {
    match why {
        Unreadable::NotACode if reply => "There is no code in what you copied. Copy the whole message your friend sent back, then paste it here.",
        Unreadable::NotACode => "There is no code in that. Copy the whole message your friend sent.",
        Unreadable::OtherKind if reply => "That is the code you sent. Paste the one your friend sends back.",
        Unreadable::OtherKind => "That code answers an invite. Ask your friend for the invite itself.",
        Unreadable::Broken => "Part of that code is missing or changed. Copy it again, all of it.",
        Unreadable::NewerOmoio => "That code is from a newer Omoio. Update Omoio, then try again.",
        Unreadable::OlderOmoio => "That code is from an older Omoio. Ask your friend to update, then try again.",
        Unreadable::WrongInvite => "That code answers another invite. Ask your friend to use the one you see here.",
        Unreadable::NoAddress => "That code says no way to reach your friend's PC. Your friend's network may block direct play.",
    }
}

/// What the host is told of a pad plugged in for the friend that isn't in the
/// game. `name` is the friend's, `None` when nobody is there.
fn pad_out_says(out: xbox_pad::Out, way: Way, name: Option<&str>) -> String {
    let whose = match way {
        Way::Two => format!("{}'s controller", name.unwrap_or("Your friend")),
        Way::Turns => "The controller you share".to_string(),
    };
    match (out, name) {
        (xbox_pad::Out::NotBack, _) => format!(
            "{whose} isn't back in the game yet. Turn on the others you had on, or start the game again."
        ),
        (xbox_pad::Out::Gone, Some(name)) => format!("{whose} isn't in the game any more. Stop the game, then invite {name} again."),
        (xbox_pad::Out::Gone, None) => format!("{whose} isn't in the game any more. Stop the game and start it again."),
    }
}

/// This PC's way out and what goes with it, put there by whatever opened it
/// off the session's thread, and taken away for good when the session ends,
/// whichever comes first.
struct Opened<K>(Arc<Mutex<Slot<K>>>);

enum Slot<K> {
    Empty,
    Open(Arc<path::Path>, K),
    Closed,
}

impl<K> Default for Opened<K> {
    fn default() -> Self {
        Opened(Arc::new(Mutex::new(Slot::Empty)))
    }
}

impl<K> Clone for Opened<K> {
    fn clone(&self) -> Self {
        Opened(self.0.clone())
    }
}

impl<K> Opened<K> {
    fn put(&self, path: impl Into<Arc<path::Path>>, with: K) {
        let mut slot = hold(&self.0);
        if !matches!(*slot, Slot::Closed) {
            *slot = Slot::Open(path.into(), with);
        }
    }

    fn with<T>(&self, what: impl FnOnce(&Arc<path::Path>, &K) -> T) -> Option<T> {
        match &*hold(&self.0) {
            Slot::Open(path, with) => Some(what(path, with)),
            _ => None,
        }
    }

    /// Says goodbye and closes it. Dropping it gives the goodbye time to go.
    fn close(&self) {
        let slot = std::mem::replace(&mut *hold(&self.0), Slot::Closed);
        if let Slot::Open(path, _) = slot {
            path.bye();
        }
    }
}

/// The host's game as the friend's Omoio knows it.
#[derive(Clone)]
pub struct Visiting {
    pub console: Console,
    pub title_id: String,
    pub title: String,
    /// The friend's window with the picture in it.
    pub window: isize,
}

/// The friend's place in the game about to start.
pub struct Seating {
    pub way: Way,
    pub friend: Arc<FriendPad>,
    pub turns: Arc<Mutex<Turns>>,
}

/// What a press on the menu button does, or did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pressed {
    /// Opens the game's own menu, as with no session, if it has one.
    OwnMenu,
    /// Opens the card about the session.
    Card,
    /// The host has taken the controller back with it, so nothing opens.
    Taken,
}

/// Playing with a friend as this Omoio has it, on either side. One session at
/// a time, each with a number, so what an old one still says is known as such.
#[derive(Default)]
pub struct Coop {
    on: Mutex<On>,
    /// What the pages were last told, and which session said it.
    state: Mutex<(u64, CoopState)>,
    count: AtomicU64,
    /// The friend's window: what is in it once it is shown, and its page.
    visiting: Mutex<Option<Visiting>>,
    page: Mutex<Option<friend::Page>>,
    /// Where the certificate that page makes goes, once.
    key: Mutex<Option<oneshot::Sender<Fingerprint>>>,
}

#[derive(Default)]
struct On {
    host: Option<Hosting>,
    friend: Option<Sender<friend::Told>>,
    /// Kept until the game's emulator has ended, whether or not the friend is
    /// still there, since it was wired up as the game started.
    seat: Option<Seated>,
    /// The game that is started again to have a place for a friend, and when
    /// that was asked for.
    next: Option<(String, Way, Instant)>,
}

struct Hosting {
    tell: Sender<host::Told>,
    title_id: String,
    place: Sitting,
}

/// The friend's pad and whose turn it is, the same for the session, the pads
/// Omoio plays into the game and whoever comes back to it.
#[derive(Clone)]
struct Sitting {
    way: Way,
    pad: Arc<FriendPad>,
    turns: Arc<Mutex<Turns>>,
}

struct Seated {
    title_id: String,
    place: Sitting,
    game: Now,
    taken_at: Option<Instant>,
    /// The friend's pad, for an emulator that reads only what is plugged in,
    /// and what was last said of it not being in the game.
    plugged: Option<xbox_pad::XboxPad>,
    /// How the friend's pad gets in once someone is let in, in a game that was
    /// started alone. Until then nobody has a controller lying idle.
    waits_on: Option<WayIn>,
    /// It couldn't get in, and isn't tried again in this game.
    never_in: bool,
    said_out: Option<xbox_pad::Out>,
}

impl Seated {
    fn new(title_id: &str, place: Sitting) -> Seated {
        Seated { title_id: title_id.to_string(), place, game: Now::NotOn, taken_at: None, plugged: None, waits_on: None, never_in: false, said_out: None }
    }

    /// Why the friend's pad isn't in the game, for as long as it isn't.
    fn out(&self) -> Option<xbox_pad::Out> {
        if self.never_in {
            return Some(xbox_pad::Out::Gone);
        }
        self.plugged.as_ref().and_then(xbox_pad::XboxPad::out)
    }

    /// Whether a friend can be let in to the running game to play `way`.
    fn takes(&self, way: Way) -> bool {
        self.place.way == way && !self.never_in
    }
}

/// How far a session is that a press on the menu button comes in.
#[derive(Clone, Copy, PartialEq)]
enum Here {
    Nobody,
    /// Someone with the code waits to be let in, which only the card can do.
    Asks,
    Friend,
}

/// What a press on the menu button does, and what it does to the turn.
fn press(way: Way, turns: &mut Turns, taken_at: &mut Option<Instant>, here: Here, own_menu: bool, now: Instant) -> Pressed {
    if way == Way::Turns && turns.now() == Turn::Friend {
        turns.pass(Turn::Host);
        *taken_at = Some(now);
        return Pressed::Taken;
    }
    if taken_at.is_some_and(|taken| now.saturating_duration_since(taken) < TAKING) {
        return Pressed::Taken;
    }
    match here {
        Here::Asks => Pressed::Card,
        Here::Friend if way == Way::Turns || !own_menu => Pressed::Card,
        Here::Friend | Here::Nobody => Pressed::OwnMenu,
    }
}

impl On {
    fn tell_host(&self, told: host::Told) -> Result<(), String> {
        let host = self.host.as_ref().ok_or(NONE_ON)?;
        host.tell.send(told).map_err(|_| NONE_ON.to_string())
    }

    fn tell_friend(&self, told: friend::Told) -> Result<(), String> {
        let friend = self.friend.as_ref().ok_or(NONE_ON)?;
        friend.send(told).map_err(|_| NONE_ON.to_string())
    }

    /// The seat `seating` was made for, unless its game has stopped since.
    fn seat_of(&mut self, title_id: &str, seating: &Seating) -> Option<&mut Seated> {
        self.seat.as_mut().filter(|seat| seat.title_id == title_id && Arc::ptr_eq(&seat.place.pad, &seating.friend))
    }

    /// Keeps what the game is doing, and passes it on.
    fn game(&mut self, game: Now) {
        let Some(seat) = self.seat.as_mut().filter(|seat| seat.game != game) else { return };
        seat.game = game;
        let _ = self.tell_host(host::Told::Game(game));
    }
}

/// Keeps what session `number` shows and tells the pages, unless a newer one
/// has said something.
fn publish(app: &AppHandle, number: u64, state: &CoopState) {
    let coop = app.state::<Coop>();
    {
        let mut kept = hold(&coop.state);
        if kept.0 > number || kept.1 == *state {
            return;
        }
        // What a report of a session that failed is read by: never a code, a
        // key, an address or a name.
        let was = &kept.1;
        if (was.side, was.step) != (state.side, state.step) || was.problem.is_some() != state.problem.is_some() {
            crate::omoio_log::line(&format!(
                "co-op: {:?} {:?}{}",
                state.side,
                state.step,
                state.problem.as_ref().map_or(String::new(), |problem| format!(", with a problem (offers {:?})", problem.can))
            ));
        }
        *kept = (number, state.clone());
    }
    let _ = app.emit("coop", state);
}

fn state(app: &AppHandle) -> CoopState {
    hold(&app.state::<Coop>().state).1.clone()
}

/// Whether a session is on or on its way, on either side. One this player has
/// left for now keeps them from nothing.
pub fn is_on(app: &AppHandle) -> bool {
    let now = state(app);
    now.step != Step::Idle && !(now.step == Step::Away && now.side == Some(Who::Friend))
}

/// Whether there is anything to end as Omoio closes: a session at rest has a
/// window too, out of sight, which would keep Omoio open.
pub fn has_to_end(app: &AppHandle) -> bool {
    state(app).step != Step::Idle
}

fn settings(app: &AppHandle) -> Result<std::path::PathBuf, String> {
    crate::commands::settings_path(app)
}

/// What friends see this player called.
fn my_name(app: &AppHandle) -> Name {
    let kept = settings(app).ok().and_then(|file| Settings::load(&file).friends_see);
    Name::clean(&kept.unwrap_or_default())
}

/// What this PC goes by for its friends, the same from one session to the
/// next, so a friend who is owed something asks for it where it is. Drawn the
/// first time, and said to nobody who isn't let in.
fn pc(app: &AppHandle) -> Option<Bytes16> {
    pc_in(&crate::portal_menu::data_dir(app).ok()?.join("friends-know.json"))
}

fn pc_in(file: &std::path::Path) -> Option<Bytes16> {
    let kept = || crate::core::files::read_list::<Option<Bytes16>>(file).ok().flatten();
    let new = Bytes(Box::new(code::secret().ok()?));
    let change = |known: &mut Option<Bytes16>| {
        let first = known.is_none();
        known.get_or_insert(new);
        first
    };
    crate::core::files::change_list(file, change).ok()?;
    kept()
}

/// What to tell the player, on either side of a session, of what hasn't got
/// all the way home. Nothing while one is on, since it may be on its way.
fn waits(app: &AppHandle) -> Option<String> {
    if matches!(state(app).step, Step::Ready | Step::Playing | Step::Waiting | Step::Ending) {
        return None;
    }
    let lines: Vec<String> = [visitors::waits(app), away::waits(app)].into_iter().flatten().collect();
    (!lines.is_empty()).then(|| lines.join(" "))
}

/// Ends the session on either side and waits for it, three seconds at most.
/// A game that runs goes on, and so does the friend's place in it.
fn end(app: &AppHandle, why: Why) {
    let (done, ended) = channel();
    let told = {
        let coop = app.state::<Coop>();
        let mut on = hold(&coop.on);
        let host = on.host.take().is_some_and(|host| host.tell.send(host::Told::End(why, done.clone())).is_ok());
        let friend = on.friend.take().is_some_and(|friend| friend.send(friend::Told::End(done)).is_ok());
        host || friend
    };
    // One that had ended by itself drops the way to say so, which ends this
    // wait at once.
    if told {
        let _ = ended.recv_timeout(ENDS_IN);
    }
}

/// Whether a friend can be invited to this game now, and all the session has
/// to know about it. With the friend's place, when the game runs already.
fn look_at_game(app: &AppHandle, title_id: &str, way: Way) -> Result<(host::About, Option<(Sitting, Now)>), String> {
    if state(app).side == Some(Who::Friend) && is_on(app) {
        return Err(VISITING.into());
    }
    let (backend, game) = crate::commands::game_and_emulator(app, title_id)?;
    let offered = shown::with_friend(game.console, &game.title, crate::commands::has_portal_menu(app, backend, &game));
    let offered = offered.filter(|offered| offered.ways.contains(&way)).ok_or(NO_FRIENDS_YET)?;
    let running = app.state::<Session>().playing();
    let kept = hold(&app.state::<Coop>().on)
        .seat
        .as_ref()
        .filter(|seat| seat.title_id == title_id && seat.place.way == way)
        .map(|seat| (seat.place.clone(), seat.game));
    if let (Some(running), None) = (running, &kept) {
        if running.title_id != title_id {
            return Err(format!("Stop {} first.", running.title));
        }
        if free_place(app, backend, &game, way).is_none() {
            return Err(format!("{} has to start again before a friend can join.", running.title));
        }
    }
    let seat = backend.takes_a_friend(app, &game, way)?;
    if encode::makers().is_empty() {
        return Err(Trouble::NoEncoder.says().into());
    }
    let duels = shown::duels(game.console, &game.title, way, crate::commands::has_portal_menu(app, backend, &game));
    let pc = pc(app);
    let about = host::About {
        // Without a name to be found by, nothing could get home later.
        figures: offered.figures && way == Way::Two && pc.is_some(),
        pc: pc.unwrap_or_else(|| Bytes(Box::new([0; 16]))),
        me: my_name(app),
        console: game.console,
        title_id: game.title_id,
        title: game.title,
        way,
        duels,
        seat: seat.plays_with,
    };
    Ok((about, kept))
}

/// How a friend would get in as player 2 of the running `game`, which was
/// started without a place for them, if they can.
fn free_place(app: &AppHandle, backend: &dyn EmulatorBackend, game: &Game, way: Way) -> Option<WayIn> {
    if way != Way::Two || is_seated(app) {
        return None;
    }
    backend.way_in(app, game, app.state::<Session>().pid()?)
}

/// Whether a pad plugged in now lands in `slot`, for `EmulatorBackend::way_in`.
pub fn pad_would_land_in(slot: usize) -> bool {
    xbox_pad::XboxPad::would_land_in(slot)
}

/// Whether this game has to start again before a friend can play in it.
fn has_to_restart(app: &AppHandle, title_id: &str, way: Way) -> Result<bool, String> {
    if app.state::<Session>().playing().is_none_or(|running| running.title_id != title_id) {
        return Ok(false);
    }
    let has_a_place = hold(&app.state::<Coop>().on).seat.as_ref().is_some_and(|seat| seat.takes(way));
    let (backend, game) = crate::commands::game_and_emulator(app, title_id)?;
    Ok(!has_a_place && free_place(app, backend, &game, way).is_none())
}

/// Whether the running game is one a friend can play in.
fn is_for_friends(app: &AppHandle) -> bool {
    app.state::<Session>().playing().is_some_and(|running| {
        crate::commands::game_and_emulator(app, &running.title_id).is_ok_and(|(backend, game)| {
            shown::with_friend(game.console, &game.title, crate::commands::has_portal_menu(app, backend, &game)).is_some()
        })
    })
}

/// Keeps a place for a friend in this game's next start, which comes next.
fn make_room(app: &AppHandle, title_id: &str, way: Way) -> Result<(), String> {
    let (backend, game) = crate::commands::game_and_emulator(app, title_id)?;
    backend.takes_a_friend(app, &game, way)?;
    hold(&app.state::<Coop>().on).next = Some((title_id.to_string(), way, Instant::now()));
    Ok(())
}

/// Makes a place for a friend in the running game, which was started without
/// one, for a pad that goes in by `way_in` once they are let in.
fn sit_down(app: &AppHandle, title_id: &str, way_in: WayIn) -> Result<(Sitting, Now), String> {
    let session = app.state::<Session>();
    let (Some(pid), Some(window)) = (session.pid(), session.window()) else {
        return Err("The game's window isn't there yet. Try again in a moment.".into());
    };
    let place = Sitting { way: Way::Two, pad: Arc::default(), turns: Arc::default() };
    let game = Now::On { window, pid, phase: Phase::Playing };
    hold(&app.state::<Coop>().on).seat =
        Some(Seated { game, waits_on: Some(way_in), ..Seated::new(title_id, place.clone()) });
    strip::open(app);
    crate::portal_menu::listen_for_friend(app, pid);
    Ok((place, game))
}

/// Puts the friend's pad in to the running game, off every other thread:
/// Windows can take seconds to make one.
fn put_in_now(app: &AppHandle, title_id: String, seating: Seating, way_in: WayIn, pid: u32) {
    let app = app.clone();
    std::thread::spawn(move || match way_in {
        WayIn::PluggedIn(slot) => plug_in_now(&app, &title_id, &seating, slot, pid),
        WayIn::Served => serve_now(&app, &title_id, &seating, pid),
    });
}

/// Serves the friend's pad to the running game and has its emulator connect
/// player 2 on it.
fn serve_now(app: &AppHandle, title_id: &str, seating: &Seating, pid: u32) {
    let connected = crate::dsu::start(crate::dsu::seats(&[], Some(seating), None)).and_then(|()| {
        crate::dsu::follow(pid);
        let (backend, _) = crate::commands::game_and_emulator(app, title_id)?;
        backend.connect_player_two(app, pid)
    });
    if let Err(why) = connected {
        crate::omoio_log::line(&format!("The friend's pad isn't in the running game: {why}"));
        crate::dsu::stop();
        if let Some(seat) = hold(&app.state::<Coop>().on).seat_of(title_id, seating) {
            seat.never_in = true;
        }
    }
}

fn plug_in_now(app: &AppHandle, title_id: &str, seating: &Seating, slot: usize, pid: u32) {
    let plugged = xbox_pad::XboxPad::for_running(seating, slot, pid);
    let coop = app.state::<Coop>();
    let mut on = hold(&coop.on);
    let seat = on.seat_of(title_id, seating);
    // Without a seat the game has stopped meanwhile. Taking the pad out
    // again waits, so it goes after the lock.
    let left = match (plugged, seat) {
        (Ok(pad), Some(seat)) => seat.plugged.replace(pad),
        (Ok(pad), None) => Some(pad),
        (Err(_), None) => None,
        (Err(_), Some(seat)) => {
            seat.never_in = true;
            None
        }
    };
    drop(on);
    drop(left);
}

/// Invites a friend to a game. Not on the window's thread.
fn invite(app: &AppHandle, title_id: &str, way: Way, place: Place, kind: Kind) -> Result<(), String> {
    if kind == Kind::Short && meeting::server().is_none() {
        return Err("Short codes aren't working right now. Use a long code.".into());
    }
    let (about, mut kept) = look_at_game(app, title_id, way)?;
    end(app, Why::Removed);
    if kept.is_none() && app.state::<Session>().playing().is_some() {
        let (backend, game) = crate::commands::game_and_emulator(app, title_id)?;
        let way_in = free_place(app, backend, &game, way).ok_or("The game has to start again before a friend can join.")?;
        kept = Some(sit_down(app, title_id, way_in)?);
    }
    let (sitting, game) = kept.unwrap_or_else(|| (Sitting { way, pad: Arc::default(), turns: Arc::default() }, Now::NotOn));
    let coop = app.state::<Coop>();
    let number = coop.count.fetch_add(1, Ordering::Relaxed) + 1;
    let mut on = hold(&coop.on);
    let tell = host::start(app, number, about, kind, place, &sitting, game);
    on.host = Some(Hosting { tell, title_id: title_id.to_string(), place: sitting });
    Ok(())
}

/// Joins a friend with either kind of code. Not on the window's thread.
fn join(app: &AppHandle, typed: &str) -> Result<(), String> {
    let code = if short::is_long(typed) {
        friend::Code::Long(Box::new(code::read_invite(typed).map_err(|why| unreadable(why, false))?))
    } else {
        short::Short::read(typed).map_err(|_| crate::core::coop::stopped::FriendStopped::Mistyped.words())?;
        friend::Code::Short(typed.to_string())
    };
    if let Some(playing) = app.state::<Session>().playing() {
        return Err(format!("Stop {} first.", playing.title));
    }
    if is_on(app) && state(app).side == Some(Who::Host) {
        return Err("You have a friend with you already. End that first.".into());
    }
    end(app, Why::Removed);
    let coop = app.state::<Coop>();
    let number = coop.count.fetch_add(1, Ordering::Relaxed) + 1;
    let tell = friend::start(app, number, code, my_name(app))?;
    hold(&coop.on).friend = Some(tell);
    Ok(())
}

/// A game is about to start. A friend who is ready for this one gets a place
/// in it, which `seating` gives from here on. Any other session ends: its
/// friend is waiting for another game, or isn't there yet.
pub fn starting(app: &AppHandle, game: &Game) -> Result<(), String> {
    if state(app).side == Some(Who::Friend) && is_on(app) {
        return Err(VISITING.into());
    }
    let coop = app.state::<Coop>();
    let step = state(app).step;
    {
        let mut on = hold(&coop.on);
        let sitting = on.host.as_ref().filter(|host| sits_in(step, &host.title_id, &game.title_id)).map(|host| host.place.clone());
        if let Some(place) = sitting {
            on.seat = Some(Seated::new(&game.title_id, place));
            on.game(Now::Starting);
            drop(on);
            strip::open(app);
            return Ok(());
        }
    }
    end(app, Why::GameEnded);
    {
        let mut on = hold(&coop.on);
        let next = on.next.take().filter(|(title_id, _, asked)| *title_id == game.title_id && asked.elapsed() < STARTS_AGAIN);
        if let Some((_, way, _)) = next {
            on.seat = Some(Seated::new(&game.title_id, Sitting { way, pad: Arc::default(), turns: Arc::default() }));
            on.game(Now::Starting);
            drop(on);
            strip::open(app);
            return Ok(());
        }
    }
    #[cfg(debug_assertions)]
    scripted::sit(app, game)?;
    Ok(())
}

/// Plugs in the friend's pad for the game about to start, when there is a
/// friend, for an emulator that can't be served one. Before the players are
/// seated, since RPCS3 is told the pad's slot, and not on the window's
/// thread: Windows can take seconds to make it.
pub fn plug_in(app: &AppHandle, title_id: &str) -> Result<(), String> {
    let Some(seating) = seating(app) else { return Ok(()) };
    // One served for a game before this has the keyboard, which only one pad
    // can be played from.
    crate::dsu::stop();
    let plugged = xbox_pad::XboxPad::for_game(app, title_id, &seating)?;
    if let Some(seat) = hold(&app.state::<Coop>().on).seat.as_mut() {
        seat.plugged = Some(plugged);
    }
    Ok(())
}

/// The game's emulator has ended, or never started, so what it was given for
/// the friend goes: no pad is served or plugged in for them any more, and the
/// host's own players are back in its files. A friend whose game never came
/// waits for it to be started again.
pub fn put_away(app: &AppHandle) {
    let seat = {
        let coop = app.state::<Coop>();
        let mut on = hold(&coop.on);
        on.game(Now::NotOn);
        on.seat.take()
    };
    // On Linux serving starts during preparation, even for a game played
    // alone.
    #[cfg(target_os = "linux")]
    crate::dsu::stop();
    if let Some(seat) = seat {
        // Out before the host's players go back, one of whom may have been
        // waiting on its slot.
        drop(seat);
        // Served from before the friend was in the emulator's files, so it is
        // stopped even when `put_back` has nothing to do.
        #[cfg(windows)]
        crate::dsu::stop();
        if let Err(err) = crate::controllers::put_back(app) {
            crate::omoio_log::line(&format!("The players from before a friend joined aren't back: {err}"));
        }
        strip::close(app);
        visitors::tidy(app);
    }
}

/// Set while a session is on, for the game about to start.
pub fn seating(app: &AppHandle) -> Option<Seating> {
    let coop = app.state::<Coop>();
    let on = hold(&coop.on);
    let place = &on.seat.as_ref()?.place;
    Some(Seating { way: place.way, friend: place.pad.clone(), turns: place.turns.clone() })
}

/// The host pressed the menu button in the game. In `Way::Turns` one press
/// takes the controller back here and now, whatever the network does.
pub fn button(app: &AppHandle) -> Pressed {
    let now = state(app);
    let here = match now.step {
        _ if now.side != Some(Who::Host) => Here::Nobody,
        Step::Idle | Step::Away => Here::Nobody,
        Step::Asked => Here::Asks,
        _ => Here::Friend,
    };
    let own_menu = crate::portal_menu::offered(app);
    let coop = app.state::<Coop>();
    let mut on = hold(&coop.on);
    let Some(seat) = on.seat.as_mut() else { return Pressed::OwnMenu };
    let pressed = press(seat.place.way, &mut hold(&seat.place.turns), &mut seat.taken_at, here, own_menu, Instant::now());
    if pressed == Pressed::Taken {
        let _ = on.tell_host(host::Told::Look);
    }
    pressed
}

/// Whether a friend has a place in the running game, so the menu button is
/// listened for in a game without a menu of its own.
pub fn is_seated(app: &AppHandle) -> bool {
    hold(&app.state::<Coop>().on).seat.is_some()
}

/// Whether a friend is in the running game as player 2, or is waited for.
pub fn plays_along(app: &AppHandle) -> bool {
    let now = state(app);
    is_seated(app) && now.way == Some(Way::Two) && matches!(now.step, Step::Ready | Step::Playing | Step::Waiting)
}

/// The running game a friend has a place in, so that one can be invited back
/// into it.
fn seated_in(app: &AppHandle) -> Option<String> {
    hold(&app.state::<Coop>().on).seat.as_ref().map(|seat| seat.title_id.clone())
}

/// Whether this player is with a friend whose game hasn't started, and tries
/// their pad.
fn tries_a_pad(app: &AppHandle) -> bool {
    let coop = app.state::<Coop>();
    let kept = hold(&coop.state);
    kept.1.side == Some(Who::Friend) && kept.1.step == Step::Ready
}

/// How a friend plays in this game if it starts now: one who is ready, or one
/// it is started again for. As `starting` seats them.
pub fn plays_in(app: &AppHandle, title_id: &str) -> Option<Way> {
    let step = state(app).step;
    let coop = app.state::<Coop>();
    let on = hold(&coop.on);
    let ready = on.host.as_ref().filter(|host| sits_in(step, &host.title_id, title_id)).map(|host| host.place.way);
    let next = on.next.as_ref().filter(|(next, _, asked)| next == title_id && asked.elapsed() < STARTS_AGAIN);
    ready.or(next.map(|(_, way, _)| *way))
}

/// Whether the friend invited to `hosted` gets a place in `game` as it
/// starts. One whose line is gone keeps theirs while they are waited for.
fn sits_in(step: Step, hosted: &str, game: &str) -> bool {
    matches!(step, Step::Ready | Step::Waiting) && hosted == game
}

/// The game's window is there, so its picture can be sent.
pub fn window_taken(app: &AppHandle, window: isize, pid: u32) {
    hold(&app.state::<Coop>().on).game(Now::On { window, pid, phase: Phase::Playing });
}

/// What the game is doing now, for the friend to see.
pub fn phase(app: &AppHandle, phase: Phase) {
    let let_in = matches!(state(app).step, Step::Connecting | Step::Ready | Step::Playing);
    let coop = app.state::<Coop>();
    let mut on = hold(&coop.on);
    let now = on.seat.as_ref().map(|seat| seat.game);
    if let Some(Now::On { window, pid, .. }) = now {
        on.game(Now::On { window, pid, phase });
    }
    let Some(seat) = on.seat.as_mut() else { return };
    if let (true, Now::On { pid, .. }) = (let_in, seat.game) {
        if let Some(way_in) = seat.waits_on.take() {
            let Sitting { way, pad, turns } = seat.place.clone();
            put_in_now(app, seat.title_id.clone(), Seating { way, friend: pad, turns }, way_in, pid);
        }
    }
    let out = seat.out();
    let before = std::mem::replace(&mut seat.said_out, out);
    let way = seat.place.way;
    if out.is_none() && before.is_none() {
        return;
    }
    // Said each time, since a friend invited back wasn't there for the first,
    // and the picture's own trouble takes its place.
    let session = on.tell_host(host::Told::PadOut(out)).is_ok();
    drop(on);
    // With no session, this is still the host's only controller when the two
    // took turns. An empty line takes the last one away.
    if way == Way::Turns && !session && out != before {
        let _ = app.emit("pad-not-found", out.map(|out| pad_out_says(out, way, None)).unwrap_or_default());
    }
}

/// Ends the session: the friend's pad at rest, then the picture. Takes three
/// seconds at most, and does nothing when there is no session, or while the
/// game's window hasn't come, since the friend can then wait for the next try.
pub fn wind_down(app: &AppHandle, why: Why) {
    let on = hold(&app.state::<Coop>().on).seat.as_ref().is_some_and(|seat| matches!(seat.game, Now::On { .. }));
    if on {
        end(app, why);
    }
}

/// Omoio is closing, and the friend's window with it, which would keep it
/// open.
pub fn close(app: &AppHandle) {
    end(app, Why::GameEnded);
    friend::close_window(app);
}

/// The game this PC's player is visiting on a friend's PC.
pub fn visiting(app: &AppHandle) -> Option<Visiting> {
    hold(&app.state::<Coop>().visiting).clone()
}

/// Whether the friend's window with the picture is in front, so what is
/// pressed is for the host's game and not for Omoio.
pub fn visit_in_front(app: &AppHandle) -> bool {
    visiting(app).is_some_and(|visiting| crate::backends::rpcs3::overlay::front() == visiting.window)
}

/// Opens the card in the friend's window, or closes it.
pub fn visit_menu(app: &AppHandle) {
    if let Some(page) = hold(&app.state::<Coop>().page).as_ref() {
        page.tell(ToPage::Menu {});
    }
}

/// The friend's window has gone. Closing it is how a player leaves too.
pub fn visit_closed(app: &AppHandle) {
    #[cfg(target_os = "linux")]
    receiver::close();
    if !friend::left_by_window() {
        return;
    }
    let app = app.clone();
    std::thread::spawn(move || leave(&app));
}

/// Whether the friend's window has to stay a moment after the player closes
/// it: the line to the host is in it, and what the player brought comes home
/// over it. It goes by itself then. The session is left off this thread, the
/// window's own.
pub fn leaves_before_closing(app: &AppHandle) -> bool {
    if state(app).side != Some(Who::Friend) || !is_on(app) {
        return false;
    }
    // Closed twice, it is on its way.
    if hold(&app.state::<Coop>().on).friend.is_some() {
        let app = app.clone();
        std::thread::spawn(move || leave(&app));
    }
    true
}

/// Leaves the friend's game, or a window that still says why it ended. The
/// session rests when the player may come back into it, and the window then
/// only hides.
fn leave(app: &AppHandle) {
    if state(app).side != Some(Who::Host) {
        let (done, left) = channel();
        if hold(&app.state::<Coop>().on).tell_friend(friend::Told::Leave(done)).is_ok() {
            let _ = left.recv_timeout(ENDS_IN);
            if state(app).step == Step::Away {
                return;
            }
        }
        end(app, Why::Removed);
    }
    friend::close_window(app);
}

/// The page in the friend's window is up.
fn page_opened(app: &AppHandle, page: Channel<ToPage>) {
    let page = friend::Page::new(app, page);
    // The one before goes once the lock is let go, since dropping it waits.
    let before = hold(&app.state::<Coop>().page).replace(page);
    drop(before);
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]
mod tests {
    use super::*;
    use std::time::Instant;

    #[test]
    fn a_friend_whose_line_is_gone_keeps_their_place_in_the_game() {
        assert!(sits_in(Step::Ready, "BLES01234", "BLES01234"));
        assert!(sits_in(Step::Waiting, "BLES01234", "BLES01234"));
        assert!(!sits_in(Step::Waiting, "BLES01234", "SSPP52"));
        for step in [Step::Inviting, Step::Asked, Step::Connecting, Step::Playing, Step::Ending] {
            assert!(!sits_in(step, "BLES01234", "BLES01234"));
        }
    }

    #[test]
    fn a_pad_that_never_went_in_is_said_until_the_game_starts_again() {
        let mut seat = Seated::new("BLES01234", Sitting { way: Way::Two, pad: Arc::default(), turns: Arc::default() });
        assert!(seat.takes(Way::Two) && !seat.takes(Way::Turns) && seat.out().is_none());
        seat.never_in = true;
        assert!(!seat.takes(Way::Two), "the next friend needs the game to start again");
        assert!(seat.out() == Some(xbox_pad::Out::Gone) && seat.out() == Some(xbox_pad::Out::Gone));
    }

    #[test]
    fn work_that_hangs_is_waited_for_only_so_long() {
        let (_never, waits) = channel::<()>();
        let running = Running::start(move |_| {
            let _ = waits.recv();
        });
        let began = Instant::now();
        drop(running);
        assert!((ENDS..ENDS * 2).contains(&began.elapsed()), "{:?}", began.elapsed());
    }

    /// The compiler's own check for this needs Clippy, which not every PC has.
    /// A panic in these would close Omoio with the game.
    #[test]
    fn nothing_that_reads_another_pcs_words_unwraps_or_indexes() {
        let panics = |text: &str| {
            // To the tests, not to the first thing that is only for them: most
            // of a file may come after that.
            let shipped = text.split("\nmod tests {").next().unwrap();
            shipped.lines().map(|line| line.split("//").next().unwrap()).position(|line| {
                let words = [".unwrap()", ".expect(", "panic!(", "unreachable!("].iter().any(|word| line.contains(word));
                let indexes = line.as_bytes().windows(2).any(|two| two[1] == b'[' && (two[0].is_ascii_alphanumeric() || b"_)]".contains(&two[0])));
                words || indexes
            })
        };
        let source = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut files = 0;
        for folder in ["coop", "core/coop"] {
            for file in std::fs::read_dir(source.join(folder)).unwrap() {
                let path = file.unwrap().path();
                // The examples are only read by tests.
                if path.extension().is_none_or(|kind| kind != "rs") || path.ends_with("vectors.rs") {
                    continue;
                }
                files += 1;
                let text = std::fs::read_to_string(&path).unwrap().replace("\r\n", "\n");
                if let Some(at) = panics(&text) {
                    panic!("{} line {}: {}", path.display(), at + 1, text.lines().nth(at).unwrap().trim());
                }
                // One in the last line before the tests is seen too.
                let shipped = text.split("\nmod tests {").next().unwrap().trim_end();
                for bad in ["packet[4]", "packet.first().unwrap()"] {
                    assert_eq!(panics(&text.replacen(shipped, &format!("{shipped}\n{bad}"), 1)), Some(shipped.lines().count()), "{}", path.display());
                }
            }
        }
        assert!(files > 12, "{files}");
    }

    #[test]
    fn dropping_what_runs_stops_it_and_waits() {
        let ended = Arc::new(AtomicBool::new(false));
        let end = ended.clone();
        let running = Running::start(move |stop| {
            while !stop.load(Ordering::Relaxed) {
                std::thread::sleep(Duration::from_millis(1));
            }
            end.store(true, Ordering::Relaxed);
        });
        assert!(!ended.load(Ordering::Relaxed));
        drop(running);
        assert!(ended.load(Ordering::Relaxed));
    }

    #[test]
    fn one_press_takes_the_controller_back_and_a_second_opens_nothing() {
        let (mut turns, mut taken, now) = (Turns::default(), None, Instant::now());
        turns.pass(Turn::Friend);
        let mut at = |turns: &mut Turns, ms| press(Way::Turns, turns, &mut taken, Here::Friend, true, now + Duration::from_millis(ms));
        assert_eq!(at(&mut turns, 0), Pressed::Taken);
        assert_eq!(turns.now(), Turn::Host);
        assert_eq!(at(&mut turns, 900), Pressed::Taken, "nothing opens");
        assert_eq!(at(&mut turns, 1_000), Pressed::Card);
        assert_eq!(turns.now(), Turn::Host, "only the card gives it away");
    }

    #[test]
    fn the_button_opens_the_games_own_menu_where_it_has_one_and_two_play() {
        let opens = |way, here, own_menu| press(way, &mut Turns::default(), &mut None, here, own_menu, Instant::now());
        assert_eq!(opens(Way::Two, Here::Friend, true), Pressed::OwnMenu);
        assert_eq!(opens(Way::Two, Here::Friend, false), Pressed::Card);
        assert_eq!(opens(Way::Turns, Here::Friend, true), Pressed::Card);
        assert_eq!(opens(Way::Two, Here::Asks, true), Pressed::Card, "someone is waiting");
        // Once the friend is gone it is a game like any other.
        assert_eq!(opens(Way::Turns, Here::Nobody, false), Pressed::OwnMenu);
    }

    /// The controller comes back with the button even when the friend is
    /// already lost.
    #[test]
    fn the_controller_never_stays_with_a_friend_who_is_gone() {
        let mut turns = Turns::default();
        turns.pass(Turn::Friend);
        assert_eq!(press(Way::Turns, &mut turns, &mut None, Here::Nobody, false, Instant::now()), Pressed::Taken);
        assert_eq!(turns.now(), Turn::Host);
    }

    #[test]
    fn a_way_out_opened_too_late_is_never_used() {
        let opened: Opened<()> = Opened::default();
        assert!(opened.with(|_, ()| ()).is_none());
        opened.close();
        let (path, ..) = path::Path::open_on(Arc::new(Nowhere), Place::Home, &[]).unwrap();
        opened.put(path, ());
        assert!(opened.with(|_, ()| ()).is_none());
    }

    struct Nowhere;

    impl path::Wire for Nowhere {
        fn send(&self, _: &[u8], _: std::net::SocketAddr) {}
        fn receive(&self, _: &mut [u8]) -> Option<(usize, std::net::SocketAddr)> {
            std::thread::sleep(Duration::from_millis(1));
            None
        }
        fn wake(&self) {}
        fn port(&self) -> u16 {
            1
        }
        fn networks(&self) -> Vec<crate::core::coop::address::Net> {
            Vec::new()
        }
    }

    /// Every file of this but those for figures, with what only its tests say
    /// cut off.
    fn sources() -> Vec<(String, String)> {
        let folder = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src").join("coop");
        let mut files = Vec::new();
        let mut folders = vec![folder];
        while let Some(folder) = folders.pop() {
            for entry in std::fs::read_dir(folder).unwrap() {
                let path = entry.unwrap().path();
                let name = path.file_name().unwrap().to_string_lossy().into_owned();
                if path.is_dir() {
                    folders.push(path);
                } else if !["away.rs", "lender.rs", "visitors.rs", "kept.rs", "tests.rs", "standin.rs", "real.rs"].contains(&name.as_str())
                    || (name == "real.rs" && !path.to_string_lossy().contains("meeting"))
                {
                    let text = std::fs::read_to_string(&path).unwrap();
                    files.push((name, text.split("#[cfg(test)]").next().unwrap().to_string()));
                }
            }
        }
        assert!(files.len() > 10);
        files
    }

    /// A friend plays any game, so what this says to a player is about any.
    #[test]
    fn nothing_said_here_is_about_one_kind_of_game() {
        for (name, text) in sources() {
            for line in text.lines().map(str::trim).filter(|line| !line.starts_with("//")) {
                for said in line.split('"').skip(1).step_by(2) {
                    let said = said.to_lowercase();
                    for word in ["skylander", "portal", "figure"] {
                        assert!(!said.contains(word), "{name}: {said}");
                    }
                }
            }
        }
    }

    /// What a friend sends goes to the pad Omoio gave them in the game and to
    /// nothing else: never to Windows as keys or a mouse, never to a program.
    #[test]
    fn nothing_from_a_friend_becomes_a_key_press_or_a_program() {
        for (name, text) in sources() {
            for never in ["SendInput", "keybd_event", "mouse_event", "SendMessage", "PostMessage", "Command::new", "ShellExecute"] {
                assert!(!text.contains(never), "{name}: {never}");
            }
        }
    }
}
