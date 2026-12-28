//! The game currently being played.
//!
//! RPCS3 runs as its own process. Omoio keeps hold of it so the picture can be
//! placed inside our window, so Stop actually stops it, and so a game never
//! outlives the app that started it.

use crate::backends::rpcs3::overlay;
use crate::core::console::Console;
use crate::core::coop::words::{Phase, Why};
use serde::Serialize;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, PoisonError};
use tauri::{AppHandle, Emitter, Manager, WebviewWindow};
use crate::keys::VK_F11;
#[cfg(target_os = "linux")]
use crate::win_types::HwndExt;
#[cfg(windows)]
use windows::Win32::System::WindowsProgramming::QueryUnbiasedInterruptTime;

/// Where the game picture sits inside our window: across the whole of it,
/// below the bar at the top, which keeps showing what is running and the way
/// to stop it. The bar's height in the interface's own units, `--bar` in
/// src/styles/tokens.css.
const CONTENT_TOP: f64 = 52.0;

#[derive(Clone, Serialize)]
pub struct Playing {
    pub title_id: String,
    pub title: String,
    /// Which console, so the right emulator's log is kept afterwards.
    pub console: crate::core::console::Console,
}

#[derive(Default)]
pub struct Session {
    inner: Mutex<Option<Running>>,
    /// Whether a game is being started, before there is one to stop, and
    /// whether the player has called that off.
    starting: AtomicBool,
    called_off: AtomicBool,
    /// Held while a game is stopped, so no emulator is asked by two at once.
    stopping: Mutex<()>,
}

/// A game being started, until this is dropped (`Session::start`).
pub struct Starting<'a>(&'a Session);

impl Starting<'_> {
    /// `Err("cancelled")` once the player has called the start off.
    pub fn go_on(&self) -> Result<(), String> {
        if self.0.called_off.load(Ordering::Relaxed) {
            return Err("cancelled".to_string());
        }
        Ok(())
    }
}

impl Drop for Starting<'_> {
    fn drop(&mut self) {
        self.0.starting.store(false, Ordering::Relaxed);
    }
}

/// A moment by a clock that stands still while the PC sleeps, which
/// `Instant` doesn't on Windows: a game left running overnight was played
/// for the evening, not the night ("QueryUnbiasedInterruptTime function",
/// Microsoft Learn: the count leaves out time the system spends asleep or
/// in hibernation). Linux's CLOCK_MONOTONIC leaves it out too.
struct Awake(u64);

impl Awake {
    #[cfg(target_os = "linux")]
    fn now() -> Self {
        let mut at = libc::timespec { tv_sec: 0, tv_nsec: 0 };
        // SAFETY: fills in the struct handed over.
        unsafe { libc::clock_gettime(libc::CLOCK_MONOTONIC, &mut at) };
        Self(at.tv_sec as u64 * 10_000_000 + at.tv_nsec as u64 / 100)
    }

    #[cfg(windows)]
    fn now() -> Self {
        let mut hundred_nanoseconds = 0;
        // Fails only without somewhere to put the time.
        let _ = unsafe { QueryUnbiasedInterruptTime(&mut hundred_nanoseconds) };
        Self(hundred_nanoseconds)
    }

    fn seconds_since(&self) -> u64 {
        Self::now().0.saturating_sub(self.0) / 10_000_000
    }
}

/// Held while a session is closed off or its play time is added, so its
/// watcher and whoever ends it for the next game never count a minute twice,
/// and whoever comes second finds the interface told already.
static CLOSING_OFF: Mutex<()> = Mutex::new(());

/// The thread keeping the last session's log, for Omoio to wait on as it
/// closes.
static KEEPING: Mutex<Option<std::thread::JoinHandle<()>>> = Mutex::new(None);

/// A session as it ended, for the log kept of it.
struct Ended {
    playing: Playing,
    notes: Vec<String>,
    seconds: u64,
    /// How many of those are in the game's lasting total already.
    counted: u64,
    /// Whether the game's window ever came.
    opened: bool,
    stopped_by_us: bool,
    refused: Option<String>,
    process: Option<crate::process_watch::Watched>,
    began: std::time::SystemTime,
}

impl Ended {
    /// What is still to go in the game's lasting total. Nothing for a game
    /// whose window never came: the emulator can sit on a message that it
    /// won't start it, and not every backend can tell (`refused_start`).
    fn uncounted(&self) -> Option<u64> {
        self.opened.then(|| self.seconds.saturating_sub(self.counted))
    }
}

struct Running {
    pid: u32,
    /// The emulator's process, held from the moment it started, for how
    /// it ended. `None` when Windows wouldn't open it.
    process: Option<crate::process_watch::Watched>,
    playing: Playing,
    window: Option<isize>,
    /// Whether the game's window ever came, in Omoio's or not: one that comes
    /// while Omoio is minimised waits outside it.
    seen: bool,
    fullscreen: bool,
    #[cfg(target_os = "linux")]
    placement: overlay::Placement,
    /// Taken off the screen for Big Picture while the game carries on.
    hidden: bool,
    started: Awake,
    /// The same moment by the clock, to tell the emulator's log of this
    /// session from one an earlier session left.
    began: std::time::SystemTime,
    /// How many seconds of it are in the game's lasting total already.
    counted: u64,
    /// How many seconds in the game's window went, while no other has come:
    /// an emulator that stays open after its game isn't being played.
    over: Option<u64>,
    /// Set by Stop, so a session we ended is never reported as a crash.
    stopped_by_us: bool,
    /// What Omoio did to the game's emulator or its windows on its own, with
    /// when, for the log kept of the game.
    notes: Vec<String>,
    /// Why the emulator wouldn't start the game, in the player's words, when
    /// Omoio stopped it for that.
    refused: Option<String>,
}

impl Running {
    fn seconds(&self) -> u64 {
        self.over.unwrap_or_else(|| self.started.seconds_since())
    }
}

impl Session {
    /// Takes the place of whatever session is there, so the game before is
    /// ended with `end_game` first.
    pub fn begin(&self, launched: crate::process_watch::Launched, playing: Playing) {
        *self.inner.lock().unwrap() = Some(Running {
            pid: launched.pid,
            process: launched.process,
            playing,
            window: None,
            seen: false,
            fullscreen: false,
            #[cfg(target_os = "linux")]
            placement: overlay::Placement::default(),
            hidden: false,
            started: Awake::now(),
            began: std::time::SystemTime::now(),
            counted: 0,
            over: None,
            stopped_by_us: false,
            notes: Vec::new(),
            refused: None,
        });
    }

    /// Marks a game as being started, for `call_off` to reach.
    pub fn start(&self) -> Starting<'_> {
        self.called_off.store(false, Ordering::Relaxed);
        self.starting.store(true, Ordering::Relaxed);
        Starting(self)
    }

    /// Calls off a game being started, if one is. Between Play and the
    /// emulator running there is no process for `stop` to end.
    pub fn call_off(&self) {
        if self.starting.load(Ordering::Relaxed) {
            self.called_off.store(true, Ordering::Relaxed);
        }
    }

    /// Waits for `work` as a game starts, for no longer than `limit`. `None`
    /// when it wasn't done by then, or the player called the start off.
    pub fn wait_for<T>(&self, limit: std::time::Duration, work: impl std::future::Future<Output = T>) -> Option<T> {
        // The clock is made inside the block, where the runtime it needs is.
        tauri::async_runtime::block_on(async {
            crate::net::or_cancelled(&self.called_off, tokio::time::timeout(limit, work)).await?.ok()
        })
    }

    /// Keeps why the emulator wouldn't start the game, so the log kept of it
    /// says it was refused rather than stopped from Omoio.
    fn refused(&self, why: &str) {
        if let Some(running) = self.inner.lock().unwrap().as_mut() {
            running.refused = Some(why.to_string());
        }
    }

    /// Writes down something Omoio did on its own, with how far into the
    /// game it was, so the log a player sends shows it beside the
    /// emulator's own lines.
    pub fn note(&self, what: &str) {
        if let Some(pid) = self.pid() {
            self.note_of(pid, what);
        }
    }

    /// `note`, for the game started as `pid` only: a stop can end as the next
    /// game has begun.
    fn note_of(&self, pid: u32, what: &str) {
        if let Some(running) = self.inner.lock().unwrap().as_mut().filter(|r| r.pid == pid) {
            let at = running.started.seconds_since();
            running.notes.push(format!("Omoio, {}:{:02} into the game: {what}", at / 60, at % 60));
        }
    }

    /// How long ago the game was started, without the time the PC slept.
    fn waited(&self) -> std::time::Duration {
        let inner = self.inner.lock().unwrap();
        std::time::Duration::from_secs(inner.as_ref().map_or(0, |running| running.started.seconds_since()))
    }

    pub fn is_hidden(&self) -> bool {
        self.inner.lock().unwrap().as_ref().is_some_and(|r| r.hidden)
    }

    /// Takes the game picture off the screen and leaves the game running.
    /// A game still starting has no window yet; it is hidden the moment it
    /// gets one. Says whether a game was running.
    pub fn hide_game(&self) -> bool {
        let window = {
            let mut inner = self.inner.lock().unwrap();
            let Some(running) = inner.as_mut() else {
                return false;
            };
            running.hidden = true;
            running.window
        };
        // Outside the lock: the call waits on the emulator's window.
        if let Some(window) = window {
            overlay::hide(window);
        }
        true
    }

    /// Hands the keyboard and pad back to the game after Omoio moved it,
    /// unless it is hidden behind Big Picture, and says whether the game is
    /// in front afterwards. A program the user went to keeps the front.
    /// Once, at once. Windows also accepts an empty foreground. See
    /// `give_game_front` for the hand-over that also makes sure it held.
    pub fn focus_game(&self) -> bool {
        let Some((game, pid)) = self.shown() else {
            return false;
        };
        let front = overlay::front();
        match next_step(front_at(front, game, pid, 0)) {
            Step::Wait => true,
            #[cfg(windows)]
            Step::Take => overlay::bring_to_front(game),
            #[cfg(target_os = "linux")]
            Step::Take => overlay::bring_to_front(game, front),
            Step::Stop => false,
        }
    }

    /// The game's window and its emulator, while the window is on the
    /// screen.
    pub(crate) fn shown(&self) -> Option<(isize, u32)> {
        let (window, pid) = {
            let inner = self.inner.lock().unwrap();
            let running = inner.as_ref().filter(|r| !r.hidden)?;
            (running.window?, running.pid)
        };
        // A window that has gone, while `watch` waits to see whether another
        // comes (`GAME_GONE`), is given nothing: every hand-over to it fails.
        overlay::exists(window).then_some((window, pid))
    }

    /// Puts the game picture back, and with `activate` gives it the keyboard.
    /// Not the one of a game being stopped.
    pub fn show_game(&self, _activate: bool) {
        let window = {
            let mut inner = self.inner.lock().unwrap();
            let Some(running) = inner.as_mut().filter(|r| !r.stopped_by_us) else {
                return;
            };
            running.hidden = false;
            running.window
        };
        if let Some(window) = window {
            #[cfg(windows)]
            overlay::show(window, _activate);
            #[cfg(target_os = "linux")]
            overlay::show(window);
        }
    }

    pub fn playing(&self) -> Option<Playing> {
        self.inner.lock().unwrap().as_ref().map(|r| r.playing.clone())
    }

    pub fn is_fullscreen(&self) -> bool {
        self.inner.lock().unwrap().as_ref().is_some_and(|r| r.fullscreen)
    }

    pub fn set_fullscreen(&self, on: bool) {
        if let Some(running) = self.inner.lock().unwrap().as_mut() {
            running.fullscreen = on;
            // Asked for anew, also when only the window had left it.
            #[cfg(target_os = "linux")]
            {
                running.placement = Default::default();
            }
        }
    }

    pub fn pid(&self) -> Option<u32> {
        self.inner.lock().unwrap().as_ref().map(|r| r.pid)
    }

    pub fn window(&self) -> Option<isize> {
        self.inner.lock().unwrap().as_ref().and_then(|r| r.window)
    }

    fn adopt_window(&self, window: isize) {
        if let Some(running) = self.inner.lock().unwrap().as_mut() {
            running.window = Some(window);
            #[cfg(target_os = "linux")]
            {
                running.placement = overlay::Placement::default();
            }
        }
    }

    /// Notes that the game's window came, so the game counts as played.
    fn saw_window(&self) {
        if let Some(running) = self.inner.lock().unwrap().as_mut() {
            running.seen = true;
        }
    }

    /// Stops the play time where the game's window went. One that comes back
    /// was played all along.
    fn window_gone(&self, gone: bool) {
        if let Some(running) = self.inner.lock().unwrap().as_mut() {
            running.over = gone.then(|| running.seconds());
        }
    }

    /// Ends the session of the game started as `pid`, and only that one,
    /// under one lock: its watcher can wait on tasklist between its look at
    /// the pid and this, and a game started meanwhile keeps its own session.
    fn end(&self, pid: u32) -> Option<Ended> {
        let mut inner = self.inner.lock().unwrap();
        if inner.as_ref().map(|r| r.pid) != Some(pid) {
            return None;
        }
        inner.take().map(|r| Ended {
            seconds: r.seconds(),
            counted: r.counted,
            opened: r.seen,
            stopped_by_us: r.stopped_by_us,
            playing: r.playing,
            notes: r.notes,
            refused: r.refused,
            process: r.process,
            began: r.began,
        })
    }

    /// Adds what has been played of the game started as `pid` since the last
    /// time to its lasting total, while it runs.
    fn count_play(&self, app: &AppHandle, pid: u32) {
        let _turn = CLOSING_OFF.lock().unwrap_or_else(PoisonError::into_inner);
        let Some((title_id, seconds, counted)) = self
            .inner
            .lock()
            .unwrap()
            .as_ref()
            // As `Ended::uncounted` has it, none before the window came.
            .filter(|r| r.pid == pid && r.seen)
            .map(|r| (r.playing.title_id.clone(), r.seconds(), r.counted))
        else {
            return;
        };
        if add_play(app, &title_id, seconds.saturating_sub(counted), std::time::SystemTime::now()) {
            // Another game can have started while the total was saved.
            if let Some(running) = self.inner.lock().unwrap().as_mut().filter(|r| r.pid == pid) {
                running.counted = seconds;
            }
        }
    }

    /// Whether the emulator started as `pid` has ended. Asked of the handle
    /// Omoio holds to it, which costs nothing; tasklist, started every look
    /// before, is the fallback for a process Windows wouldn't open.
    fn has_ended(&self, pid: u32) -> bool {
        {
            let inner = self.inner.lock().unwrap();
            if let Some(process) = inner.as_ref().filter(|r| r.pid == pid).and_then(|r| r.process.as_ref()) {
                return !process.running();
            }
        }
        !still_running(pid)
    }

    /// Ends the game if one is running. The emulator is asked to close the
    /// way its own Stop does, so a save or a figure being written is written
    /// whole, and killed only if it hasn't closed within some seconds
    /// (`backends::close`), which this waits for. The picture goes at once,
    /// so a stop is seen the moment it is asked for.
    pub fn stop(&self) -> bool {
        self.stop_within(std::time::Duration::MAX)
    }

    fn stop_within(&self, limit: std::time::Duration) -> bool {
        let Some(pid) = self.pid() else {
            return false;
        };
        let _turn = self.stopping.lock().unwrap_or_else(PoisonError::into_inner);
        // Stopped by whoever had the turn before.
        if self.pid() != Some(pid) || self.stopped_by_us() && self.has_ended(pid) {
            return true;
        }
        let backend = self.playing().and_then(|playing| crate::backends::for_console(playing.console));
        let Some(window) = self.mark_stopped(pid) else {
            return true;
        };
        // Outside the lock: the call waits on the emulator's window.
        if let Some(window) = window {
            overlay::hide(window);
        }
        let asked = std::time::Instant::now();
        let closed = backend.is_some_and(|backend| crate::backends::close(backend, pid, limit));
        let took = asked.elapsed().as_secs_f32();
        if closed {
            self.note_of(pid, &format!("stopped: the emulator closed in {took:.1} seconds"));
        } else {
            self.note_of(pid, &format!("stopped: the emulator was ended after {took:.1} seconds, as it couldn't be asked to close or didn't"));
            kill(pid);
            let give_up = std::time::Instant::now() + GONE_WITHIN;
            while !self.has_ended(pid) && std::time::Instant::now() < give_up {
                std::thread::sleep(std::time::Duration::from_millis(20));
            }
        }
        true
    }

    /// Marks the game started as `pid` as stopped from Omoio and off the
    /// screen, and gives its window, if it has one. `None` when that game is
    /// over: one started right after it is never hidden for it.
    fn mark_stopped(&self, pid: u32) -> Option<Option<isize>> {
        let mut inner = self.inner.lock().unwrap();
        let running = inner.as_mut().filter(|r| r.pid == pid)?;
        running.stopped_by_us = true;
        running.hidden = true;
        Some(running.window)
    }

    fn stopped_by_us(&self) -> bool {
        self.inner.lock().unwrap().as_ref().is_some_and(|r| r.stopped_by_us)
    }

    /// Stops the emulator started as `pid`, as `stop` does. One that has
    /// ended by itself is left alone, so a crash isn't kept as a stop from
    /// Omoio.
    fn stop_and_wait(&self, pid: u32, limit: std::time::Duration) {
        if !self.has_ended(pid) {
            self.stop_within(limit);
        }
    }
}

/// How long a killed emulator is waited for. Windows ends it in a moment;
/// the rest is room for a slow PC.
const GONE_WITHIN: std::time::Duration = std::time::Duration::from_secs(3);

/// Ends the running game, if there is one, and closes its session off before
/// returning. Its watcher only looks now and then, and the next game's
/// session, or Omoio closing, would come before it and lose the play time
/// and the log. Never on the window's thread, as `stop` can wait.
pub fn end_game(app: &AppHandle) {
    end_game_within(app, std::time::Duration::MAX);
}

fn end_game_within(app: &AppHandle, limit: std::time::Duration) {
    // One that ended by itself may still be being closed off, which stops the
    // pads and puts the players back: done now, that would be the next game's.
    drop(CLOSING_OFF.lock().unwrap_or_else(PoisonError::into_inner));
    let session = app.state::<Session>();
    if let Some(pid) = session.pid() {
        // While the game still runs, so a friend in it is told and gone first.
        crate::coop::wind_down(app, Why::GameEnded);
        session.stop_and_wait(pid, limit);
        close_off(app, pid);
    }
}

/// How long an emulator gets to close as Windows shuts down, which gives
/// Omoio about five seconds for everything (lib.rs, `RunEvent::Exit`).
const WINDOWS_WAITS: std::time::Duration = std::time::Duration::from_secs(4);

/// Ends the running game, if there is one, as Omoio ends, and keeps what is
/// to be kept of it. The play time first, since Windows may not wait for the
/// rest.
pub fn end_with_omoio(app: &AppHandle) {
    let session = app.state::<Session>();
    if let Some(pid) = session.pid() {
        session.count_play(app, pid);
    }
    crate::coop::close(app);
    end_game_within(app, WINDOWS_WAITS);
    finish_keeping();
}

/// Waits until the last session's play time and log are kept, and the copy
/// of its saves is taken.
pub fn finish_keeping() {
    crate::auto_saves::finish();
    let keeping = KEEPING.lock().unwrap_or_else(PoisonError::into_inner).take();
    if let Some(keeping) = keeping {
        let _ = keeping.join();
    }
}

/// Takes down the session of the game started as `pid`, once, and tells the
/// interface it is over. By the time this returns that is done, whoever did it.
fn close_off(app: &AppHandle, pid: u32) {
    let _turn = CLOSING_OFF.lock().unwrap_or_else(PoisonError::into_inner);
    let Some(mut ended) = app.state::<Session>().end(pid) else {
        return;
    };
    let ended_at = std::time::SystemTime::now();
    // One that crashed or was closed by itself still has the friend in it.
    crate::coop::wind_down(app, Why::GameEnded);
    crate::coop::put_away(app);
    crate::controllers::give_back(app);
    crate::duel_loans::tidy(app);
    // Cemu says why it won't start a game only in a message, which Omoio read
    // and closed (backends::cemu::start_errors).
    let refused = crate::backends::cemu::start_errors::take(pid);
    ended.notes.extend(
        crate::backends::for_console(ended.playing.console)
            .map(|backend| backend.session_notes(pid))
            .unwrap_or_default(),
    );
    if !ended.opened {
        let got_to = crate::backends::for_console(ended.playing.console).and_then(|backend| backend.start_got_to(app, ended.began));
        ended.notes.extend(got_to.map(|far| format!("Omoio, as it ended without a game window: {far}")));
    }
    // Read the log before anything else can overwrite it: a game started
    // again at once starts the same emulator, which writes its log afresh.
    let log = read_emulator_log(app, &ended, refused.as_ref());
    if let Some(refused) = &refused {
        say_refused(app, &ended.playing, &refused.shown, refused.is_vulkan());
    }
    let _ = app.emit("game-stopped", ended.playing.clone());
    if let (Some(backend), (text, true)) = (crate::backends::for_console(ended.playing.console), &log) {
        backend.learn_saves(app, &ended.playing.title_id, text, ended.began);
    }
    // After a crash or a stop too: what the game had saved by then is worth
    // keeping, and an older copy is there should the newest be half written.
    if ended.opened && refused.is_none() && ended.refused.is_none() {
        crate::auto_saves::owe(app, &ended.playing.title_id);
    }
    // Windows' report of a crash can take a few seconds to be written, so it
    // is waited for on a thread of its own, and the window and the next game
    // never wait on it.
    let app = app.clone();
    let keeping = std::thread::spawn(move || keep_session_log(&app, ended, refused, log, ended_at));
    *KEEPING.lock().unwrap_or_else(PoisonError::into_inner) = Some(keeping);
}

#[cfg(windows)]
fn kill(pid: u32) {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let _ = std::process::Command::new("taskkill")
        .args(["/PID", &pid.to_string(), "/T", "/F"])
        .creation_flags(CREATE_NO_WINDOW)
        .output();
}

/// Ends the process and everything it started, as `taskkill /T /F` does.
#[cfg(target_os = "linux")]
fn kill(pid: u32) {
    if pid <= 1 {
        return;
    }
    // Found before any is ended, since a child whose parent goes is moved.
    let all = with_descendants(pid);
    for pid in all {
        // SAFETY: a signal to one process of the player's own.
        unsafe { libc::kill(pid as libc::pid_t, libc::SIGKILL) };
    }
}

/// The process and those it started, and those they started.
#[cfg(target_os = "linux")]
fn with_descendants(pid: u32) -> Vec<u32> {
    let parents: Vec<(u32, u32)> = std::fs::read_dir("/proc")
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|entry| entry.file_name().to_str()?.parse::<u32>().ok())
        .filter_map(|pid| Some((pid, stat_of(pid)?.1)))
        .collect();
    let mut all = vec![pid];
    let mut at = 0;
    while at < all.len() {
        let of = all[at];
        all.extend(parents.iter().filter(|(_, parent)| *parent == of).map(|(child, _)| *child));
        at += 1;
    }
    all
}

/// A process's state letter and its parent (proc(5), stat).
#[cfg(target_os = "linux")]
fn stat_of(pid: u32) -> Option<(char, u32)> {
    let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
    let mut fields = stat.rsplit_once(") ")?.1.split(' ');
    Some((fields.next()?.chars().next()?, fields.next()?.parse().ok()?))
}

fn still_running(pid: u32) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let Ok(out) = std::process::Command::new("tasklist")
            .args(["/FI", &format!("PID eq {pid}"), "/NH"])
            .creation_flags(CREATE_NO_WINDOW)
            .output()
        else {
            return false;
        };
        String::from_utf8_lossy(&out.stdout).contains(&pid.to_string())
    }
    // One that has ended and isn't collected yet runs no more.
    #[cfg(target_os = "linux")]
    {
        stat_of(pid).is_some_and(|(state, _)| state != 'Z' && state != 'X')
    }
}

/// How often a running game's play time is added to its total, so closing
/// Omoio over a game, or losing power, costs a minute of it at most.
const COUNT_EVERY: std::time::Duration = std::time::Duration::from_secs(60);

/// Set when a game ended and what was played of it couldn't be added.
static UNKEPT_PLAY: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Whether that happened, once, for the library to say.
pub fn take_unkept_play() -> bool {
    UNKEPT_PLAY.swap(false, std::sync::atomic::Ordering::Relaxed)
}

/// Says whether it was added, so what wasn't is added the next time.
fn add_play(app: &AppHandle, title_id: &str, seconds: u64, at: std::time::SystemTime) -> bool {
    let at = at.duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    let added = app
        .path()
        .data_dir()
        .map_err(|e| e.to_string())
        .and_then(|dir| crate::core::playtime::add(&dir.join("Omoio"), title_id, seconds, at));
    if let Err(why) = &added {
        crate::omoio_log::line(&format!("couldn't keep the play time of {title_id}: {why}"));
    }
    added.is_ok()
}

/// What a look for the game's window comes to, while it isn't in Omoio's.
#[derive(Debug, PartialEq)]
enum Look {
    /// It is there, and Omoio's window has a place for it.
    Take,
    /// It is there, and waits until Omoio is no longer minimised.
    Leave,
    /// It hasn't come, so the emulator may have refused the game.
    AskWhy,
    /// It came, and has gone again.
    Gone,
}

/// `seen` is whether an earlier look found it. A game that runs while Omoio is
/// minimised was once taken for one that never started, and stopped after a
/// minute.
fn look(found: bool, minimised: bool, seen: bool) -> Look {
    match (found, minimised, seen) {
        (true, false, _) => Look::Take,
        (true, true, _) => Look::Leave,
        (false, _, false) => Look::AskWhy,
        (false, _, true) => Look::Gone,
    }
}

/// Keeps the game picture lined up with our window, and notices when the game
/// ends. Runs until the game is gone, then tells the interface.
pub fn watch(app: AppHandle, pid: u32) {
    tauri::async_runtime::spawn(async move {
        // Whether the game's window has come, and whether it is in Omoio's.
        let (mut seen, mut attached) = (false, false);
        let since = std::time::SystemTime::now();
        // How many times the game's window has been looked for, and whether
        // the emulator's refusal to start the game has been passed on.
        let (mut looks, mut refused) = (0u32, false);
        // How long the start had taken when the player was last asked whether
        // to wait for it.
        let mut asked_at = std::time::Duration::ZERO;
        // Since when the game's window has been gone with no other in its
        // place, and whether the emulator has been asked to close for it.
        let (mut gone_since, mut closed_after): (Option<std::time::Instant>, bool) = (None, false);
        // When the game's window appeared, until its pads have been asked
        // about.
        let mut pads_unasked: Option<std::time::Instant> = None;
        let mut counted_at = std::time::Instant::now();
        let (mut covered, mut behind) = (false, Behind::default());
        // How often the game's window was found under Omoio's.
        #[cfg(windows)]
        let mut lifted = 0u32;
        std::thread::spawn({
            let app = app.clone();
            move || note_sound_output(&app, pid)
        });
        // The key state is remembered until read, so clear anything left over
        // from before the game started. Otherwise an F11 pressed elsewhere
        // minutes ago throws the game to fullscreen the moment it appears.
        let mut f11 = false;
        crate::portal_menu::menu_key_pressed(VK_F11, &mut f11);

        loop {
            tokio::time::sleep(std::time::Duration::from_millis(400)).await;

            let session = app.state::<Session>();
            // A stop or a second launch means this watcher is finished.
            if session.pid() != Some(pid) {
                return;
            }

            if session.has_ended(pid) {
                close_off(&app, pid);
                return;
            }

            let Some(window) = app.get_webview_window("main") else {
                continue;
            };
            let host = window.hwnd().map(|h| h.0 as isize).unwrap_or(0);

            // The game holds the keyboard, so this is the only way back out of
            // a picture that covers the screen. Read it even when we are not
            // going to act on it, so a press meant for another window is
            // consumed rather than saved up for later. Big Picture always
            // fills the screen, so there it changes nothing.
            let pressed = crate::portal_menu::menu_key_pressed(VK_F11, &mut f11);
            if let (true, Some(game)) = (pressed, session.window()) {
                if !crate::big_picture::is_on() && overlay::ours_has_focus(game, host) {
                    #[cfg(windows)]
                    let now = !session.is_fullscreen();
                    // The desktop or the emulator may have ended it since.
                    #[cfg(target_os = "linux")]
                    let now = !(session.is_fullscreen() && crate::x11::is_fullscreen(game));
                    session.set_fullscreen(now);
                    #[cfg(target_os = "linux")]
                    {
                        if !now {
                            raise_omoio_for_game(&app);
                        }
                        place(&window, &session);
                    }
                    let _ = app.emit("game-fullscreen", now);
                    give_game_front(&app);
                }
            }

            let backend = session.playing().and_then(|playing| crate::backends::for_console(playing.console));
            let is_game = |title: &str| backend.is_none_or(|backend| backend.is_game_window(title));
            let mut gone = false;

            if !attached {
                // The window only exists once RPCS3 has something to draw, so
                // this keeps looking while the game boots.
                let found = overlay::find_window(pid, &is_game);
                // A window minimised has no place for it to go.
                let come_to = look(found.is_some(), window.is_minimized().unwrap_or(false), seen);
                if found.is_some() && !seen {
                    seen = true;
                    session.saw_window();
                    if let Some(playing) = session.playing() {
                        crate::auto_saves::playing(&app, &playing.title_id);
                    }
                }
                if let (Look::Take, Some(game)) = (&come_to, found) {
                    take_window(&app, &session, game, host, pid, true);
                    attached = true;
                    pads_unasked = Some(std::time::Instant::now());
                    let _ = app.emit("game-started", session.playing());
                }
                // A 3DS game without a name of its own leaves its window's title
                // as it was when it ends, so its picture is watched from the start.
                if let (Look::Leave, Some(backend), Some(game)) = (&come_to, backend, found) {
                    backend.tidy_window(pid, game);
                }
                gone = come_to == Look::Gone;
                // An emulator that won't start the game never opens its
                // window, so one that says why is asked every two seconds
                // meanwhile, and stopped once it has.
                looks = looks.wrapping_add(1);
                if come_to == Look::AskWhy && !refused && looks % 5 == 0 {
                    // Looked for once more after the answer: a window that
                    // came between the two is of a game that did start.
                    let why = backend
                        .and_then(|backend| backend.refused_start(&app, since))
                        .filter(|_| overlay::find_window(pid, &is_game).is_none());
                    if let Some(why) = why {
                        refused = true;
                        session.note(&format!("stopped the emulator, which said it won't start the game: {why}"));
                        session.refused(&why);
                        if let Some(playing) = session.playing() {
                            say_refused(&app, &playing, &why, false);
                        }
                        session.stop();
                    }
                    let waited = session.waited();
                    let held_up = backend
                        .filter(|_| !refused)
                        .and_then(|backend| Some((backend, backend.held_up(&app, since, waited.saturating_sub(asked_at))?)))
                        .filter(|_| overlay::find_window(pid, &is_game).is_none());
                    if let (Some((backend, message)), Some(playing)) = (held_up, session.playing()) {
                        asked_at = waited;
                        let far = backend.start_got_to(&app, since).unwrap_or_default();
                        session.note(&format!("no game window yet, so the player was asked whether to wait. {far}"));
                        let _ = app.emit(
                            "game-held-up",
                            HeldUp { title_id: &playing.title_id, title: &playing.title, emulator: backend.name(), message: &message },
                        );
                        // The emulator's own window can be in front of the
                        // question.
                        if overlay::front_belongs_to(&[pid]) {
                            #[cfg(windows)]
                            overlay::bring_to_front(host);
                            #[cfg(target_os = "linux")]
                            overlay::bring_to_front(host, overlay::front());
                        }
                    }
                }
            }

            if attached {
                match session.window().filter(|&game| overlay::exists(game)) {
                    Some(_game) => {
                        #[cfg(windows)]
                        overlay::keep(_game, host);
                    }
                    None => {
                        // Should an emulator make its game's window again
                        // while the game runs on, the new one is taken, and
                        // the emulator is asked to close only once no game
                        // window has come for a while (`GAME_GONE`), never at
                        // once and over and over as before. That was a risk
                        // found in the code, not what closed Dolphin on
                        // Alt+Tab for players, which is still not found.
                        if let Some(game) = overlay::find_window(pid, &is_game) {
                            take_window(&app, &session, game, host, pid, false);
                            session.note("took the game's new window: the one it had was gone, and the game ran on");
                        } else {
                            gone = true;
                        }
                    }
                }
                place(&window, &session);
                // With everything minimised GNOME once gave the keyboard to a
                // window of the emulator's that is kept out of sight.
                #[cfg(target_os = "linux")]
                if let Some((game, _)) = session.shown() {
                    let front = overlay::front();
                    if crate::x11::is_unseen(front) && overlay::process_of(front) == pid && !crate::x11::minimised(game) {
                        overlay::bring_to_front(game, front);
                    }
                }
                if let (Some(backend), Some(game)) = (backend, session.window()) {
                    backend.tidy_window(pid, game);
                }
                // X11's window managers keep a window over the one it
                // belongs to (`overlay::attach`), so only Windows looks.
                #[cfg(windows)]
                if let Some((game, _)) = session.shown() {
                    if overlay::keep_over(game, host) {
                        lifted += 1;
                        if lifted <= LIFTS_NOTED {
                            session.note("the game's window was under Omoio's, so it was put back over it");
                        }
                    }
                }
                tell_phase(&app, pid);

                // For a report of sound or a pad that stopped "after a menu"
                // (Discord, October and December 2026), whose log said
                // nothing of either. A toy's menu writes its own lines
                // (`portal_menu::write_down`).
                let over = crate::portal_menu::showing(&app) || session.is_hidden();
                let covers = session.is_hidden() || crate::portal_menu::card_showing(&app);
                // A stop hides the picture as well, and has a note of its own.
                if covers != covered && !session.stopped_by_us() {
                    covered = covers;
                    session.note(if covers {
                        "Big Picture or the friend's card came over the game"
                    } else {
                        "back in the game from Big Picture or the friend's card"
                    });
                }
                let front = session.shown().filter(|_| !over).map(|(game, _)| front_now(game, pid, host));
                if let Some(front) = behind.look(front, std::time::Instant::now()) {
                    session.note(&format!("the game isn't in front, {} is", front.who()));
                }
            }

            session.window_gone(gone);
            // Only once its window has come: an emulator can sit on a message
            // that it won't start the game.
            if seen && !gone && counted_at.elapsed() >= COUNT_EVERY {
                counted_at = std::time::Instant::now();
                session.count_play(&app, pid);
            }

            if !gone {
                gone_since = None;
            } else if !closed_after && gone_since.get_or_insert_with(std::time::Instant::now).elapsed() >= GAME_GONE {
                closed_after = true;
                if backend.is_some_and(|backend| backend.close_after_game(pid)) {
                    session.note(&format!(
                        "asked the emulator to close: its game's window had been gone for {} seconds, with no other in its place",
                        GAME_GONE.as_secs()
                    ));
                }
            }

            if pads_unasked.is_some_and(|since| since.elapsed() >= PADS_SET_UP) {
                pads_unasked = None;
                ask_about_pads(&app);
            }
        }
    });
}

/// How many times one game's log says that its window was under Omoio's.
#[cfg(windows)]
const LIFTS_NOTED: u32 = 5;

/// Takes the game's window into Omoio's, when it first appears or when the
/// emulator made it again. Hidden while Big Picture is over the game, and
/// given the front only from Omoio or the emulator, and never from the
/// portal menu, which keeps the game deaf while it is up. Looked at again for
/// a moment afterwards (`give_game_front`), as Omoio's own window can take the
/// front back while the emulator is still starting.
fn take_window(app: &AppHandle, session: &Session, game: isize, _host: isize, pid: u32, _first: bool) {
    #[cfg(windows)]
    overlay::attach(game, _host);
    session.adopt_window(game);
    #[cfg(target_os = "linux")]
    if let Some(window) = app.get_webview_window("main") {
        place(&window, session);
    }
    crate::coop::window_taken(app, game, pid);
    if session.is_hidden() {
        overlay::hide(game);
        return;
    }
    #[cfg(windows)]
    if front_is_ours(pid) && !crate::portal_menu::showing(app) {
        give_game_front(app);
    }
    #[cfg(target_os = "linux")]
    if _first && !crate::portal_menu::showing(app) {
        session.focus_game();
    }
}

/// Tells a friend in the game whether it hears anyone now.
fn tell_phase(app: &AppHandle, pid: u32) {
    if !crate::coop::is_seated(app) {
        return;
    }
    let session = app.state::<Session>();
    let Some(playing) = session.playing() else { return };
    let menu = crate::portal_menu::showing(app);
    let away = !menu && !session.is_hidden() && deaf_behind(playing.console) && !front_is_ours(pid);
    crate::coop::phase(app, phase_of(menu, session.is_hidden(), away));
}

fn phase_of(menu: bool, hidden: bool, away: bool) -> Phase {
    match (menu, hidden, away) {
        (true, ..) => Phase::Menu,
        (_, true, _) => Phase::Hidden,
        (.., true) => Phase::Away,
        _ => Phase::Playing,
    }
}

/// Since when a game with no menu over it has been without the front, where
/// Dolphin's and RPCS3's don't hear the pad, and whether that is written down.
#[derive(Default)]
struct Behind(Option<std::time::Instant>, bool);

impl Behind {
    /// Who has the front instead, once each time the game loses it for longer
    /// than a second. `None` as `front` is a game nothing is to be said of.
    fn look(&mut self, front: Option<Front>, now: std::time::Instant) -> Option<Front> {
        let Some(front) = front.filter(|&front| front != Front::Game) else {
            *self = Self::default();
            return None;
        };
        let since = *self.0.get_or_insert(now);
        if self.1 || now.duration_since(since) <= std::time::Duration::from_secs(1) {
            return None;
        }
        self.1 = true;
        Some(front)
    }
}

/// Writes down each time Windows moves its sound to another device, for as
/// long as this game runs. Dolphin's sound moves along with it and may not
/// start again, and at the level Omoio keeps its log it says nothing of that
/// (`wasapi_stream_render_loop`, src/cubeb_wasapi.cpp in the cubeb Dolphin
/// 2609a is built with). The device's name may be the player's own, so it is
/// left out.
#[cfg(target_os = "linux")]
fn note_sound_output(app: &AppHandle, pid: u32) {
    let mut outputs = crate::coop::sound::Outputs::new();
    let mut heard = SoundOutput::at_first(outputs.now());
    let session = app.state::<Session>();
    while session.pid() == Some(pid) {
        std::thread::sleep(std::time::Duration::from_secs(2));
        if let Some(said) = heard.look(outputs.now()) {
            session.note(said);
        }
    }
}

#[cfg(windows)]
fn note_sound_output(app: &AppHandle, pid: u32) {
    use windows::Win32::Media::Audio::{eConsole, eRender, IMMDeviceEnumerator, MMDeviceEnumerator};
    use windows::Win32::System::Com::{
        CoCreateInstance, CoInitializeEx, CoTaskMemFree, CLSCTX_ALL, COINIT_MULTITHREADED,
    };
    let all: IMMDeviceEnumerator = unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        match CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL) {
            Ok(all) => all,
            Err(_) => return,
        }
    };
    // None while no device is there to play sound.
    let output = || unsafe {
        let id = all.GetDefaultAudioEndpoint(eRender, eConsole).ok()?.GetId().ok()?;
        let text = id.to_string().ok();
        CoTaskMemFree(Some(id.0 as *const _));
        text
    };
    let mut heard = SoundOutput::at_first(output());
    let session = app.state::<Session>();
    while session.pid() == Some(pid) {
        std::thread::sleep(std::time::Duration::from_secs(2));
        if let Some(said) = heard.look(output()) {
            session.note(said);
        }
    }
}

/// Who the log says has the sound device.
#[cfg(windows)]
macro_rules! sound_of {
    () => {
        "Windows"
    };
}
#[cfg(target_os = "linux")]
macro_rules! sound_of {
    () => {
        "Linux"
    };
}

/// The sound device Windows has now, by its id, and the last one it had.
struct SoundOutput {
    now: Option<String>,
    last: Option<String>,
}

impl SoundOutput {
    fn at_first(now: Option<String>) -> Self {
        Self { last: now.clone(), now }
    }

    /// What to write down of the device there now, when it changed. A TV or a
    /// headset that slept and woke is the same device back, not another.
    fn look(&mut self, found: Option<String>) -> Option<&'static str> {
        if found == self.now {
            return None;
        }
        self.now = found.clone();
        let Some(found) = found else {
            return Some(concat!(sound_of!(), " has no sound device"));
        };
        Some(match self.last.replace(found.clone()) {
            None => concat!(sound_of!(), " has a sound device now"),
            Some(last) if last == found => concat!(sound_of!(), " has its sound device back"),
            Some(_) => concat!(sound_of!(), " moved its sound to another device"),
        })
    }
}

/// Whether this console's emulator hears a pad only while its game is the
/// window in front. RPCS3 and Dolphin are kept so by Omoio (backends/rpcs3/
/// launch.rs, backends/dolphin/settings.rs). Cemu hears one from anywhere, so
/// the friend plays on while the host is in another program.
fn deaf_behind(console: Console) -> bool {
    console != Console::WiiU
}

/// How long the game's window may be gone, with no other in its place,
/// before the game is taken for over and its emulator asked to close.
/// Dolphin 2609a makes its game's window anew only once the game has
/// stopped or failed to start (`MainWindow::OnStopComplete` and
/// `HideRenderWidget`, DolphinQt/MainWindow.cpp lines 923 to 952 and 1307 to
/// 1333), and Qt keeps the same window when it moves one that asks for a
/// window of its own (`setParent_sys`, qwidget.cpp lines 10949 to 10954, Qt
/// 6.8.3; read 27 October 2026), so this is room for a case not found there,
/// at the cost of a stopped game's emulator closing three seconds later.
const GAME_GONE: std::time::Duration = std::time::Duration::from_secs(3);

/// How long after the game's window appears to ask whether the emulator
/// found every pad. RPCS3 sets its pads up a fraction of a second after it
/// opens the window (its log, 8 October 2026); the rest is room for that to
/// reach its log file.
const PADS_SET_UP: std::time::Duration = std::time::Duration::from_secs(5);

/// Tells the interface when the emulator couldn't find a player's pad, which
/// would otherwise show only as a game that ignores it. Off the watcher's
/// task, since the emulator's log can be large.
fn ask_about_pads(app: &AppHandle) {
    let Some(playing) = app.state::<Session>().playing() else {
        return;
    };
    let Some(backend) = crate::backends::for_console(playing.console) else {
        return;
    };
    let app = app.clone();
    std::thread::spawn(move || {
        if let Some(message) = backend.unfound_pad(&app, &playing.title_id) {
            let _ = app.emit("pad-not-found", message);
        }
    });
}

/// Keeps the running game from hearing the pad while one of Omoio's menus is
/// over it: the portal menu, or Big Picture with the game hidden behind it.
/// Worked out afresh from what is showing, one change at a time, so a menu
/// closing just as another opens never leaves the game listening. Omoio's
/// window takes the keyboard back afterwards: the emulator's own window for
/// this can take it, and keys typed there would change its settings.
pub fn quiet_game(app: &AppHandle) {
    static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());
    let app = app.clone();
    std::thread::spawn(move || {
        let _turn = ONE_AT_A_TIME.lock().unwrap();
        let session = app.state::<Session>();
        let (Some(pid), Some(playing)) = (session.pid(), session.playing()) else {
            return;
        };
        let Some(backend) = crate::backends::for_console(playing.console) else {
            return;
        };
        let portal = crate::portal_menu::showing(&app);
        let over = portal || session.is_hidden();
        // Cemu's input settings window would keep it from closing.
        if over && session.stopped_by_us() {
            return;
        }
        // The pads Omoio plays itself go quiet first, since that takes no
        // answer from the emulator, and are heard again last.
        if over {
            crate::dsu::hush(true);
        }
        tell_phase(&app, pid);
        // Cemu can't close its input settings window while its figure maker
        // is open over it (`backends::cemu::portal::making`); the portal
        // command under way lets the game hear when it ends
        // (`portal_menu::take_front`).
        if !over && crate::backends::cemu::portal::making() {
            return;
        }
        // Over a game the menu isn't offered in, the window shows only why,
        // so the emulator's portal window stays shut.
        if portal && !crate::portal_menu::card_showing(&app) && crate::portal_menu::note(&app).is_none() {
            // A game with another toy has its emulator's window for that toy
            // readied, and never the portal's: Cemu's opens its Emulated USB
            // Devices window whenever its portal server holds no Skylanders
            // names (backends/cemu/portal.rs, `ready` and `server`), as in
            // every game that isn't Skylanders.
            match crate::core::toys::toy_of(playing.console, &playing.title_id, &playing.title) {
                Some(toy) if toy != crate::core::toys::Toy::Skylanders => backend.ready_toy(pid, toy),
                _ => backend.ready_portal(pid),
            }
            // Cemu reads keys in whichever of its windows is active
            // (`CemuApp::FilterEvent`, CemuApp.cpp lines 389 to 409, v2.6),
            // and its portal window takes the front as it opens
            // (MainWindow.cpp lines 1500 to 1517), before the input settings
            // window that keeps the game deaf is up. So a keyboard player's
            // arrow keys meant for the menu could reach the game until `hush`
            // was done (read in the source on 20 October 2026, not yet seen).
            // The menu takes the front back at once, which makes Cemu let go
            // of every key (lines 401 to 405). Only for a keyboard player, so
            // nothing changes for a pad. After a toy's window too, which
            // RPCS3 and Dolphin show as they show their portal's
            // (rpcs3qt/main_window.cpp lines 3204 to 3214, master b2e52d6;
            // Dolphin shows its Infinity Base window and makes it the active
            // one, DolphinQt/MainWindow.cpp lines 1472 to 1482, 2609a; read 4
            // November 2026).
            // Never from another program the player went to meanwhile.
            if front_is_ours(pid) && crate::controllers::keyboard_plays(&app, backend, &playing.title_id) {
                if let Some(window) = app.get_webview_window("portal") {
                    let _ = window.set_focus();
                }
            }
        }
        // Readying the portal can wait on the emulator for seconds, long
        // enough for the player to have gone to another program, which keeps
        // the front.
        // By then that game may be over and the next one starting, which is
        // to have the front itself.
        if backend.hush(pid, over).is_ok() && over && session.pid() == Some(pid) && front_is_ours(pid) {
            if let Some(window) = app.get_webview_window(if portal { "portal" } else { "main" }) {
                let _ = window.set_focus();
            }
        }
        if !over {
            crate::dsu::hush(false);
        }
    });
}

/// Whether Omoio or the emulator has the front. Windows also allows a
/// briefly empty foreground while switching windows.
#[cfg(windows)]
pub(crate) fn front_is_ours(pid: u32) -> bool {
    if overlay::front() != 0 {
        return overlay::front_belongs_to(&[std::process::id(), pid]);
    }
    // Nobody is in front for a moment on the way to another program too, so
    // nobody counts only when it is still nobody a look later, as
    // `retry_step` has it.
    std::thread::sleep(LOOK_EVERY);
    overlay::front() == 0 || overlay::front_belongs_to(&[std::process::id(), pid])
}

#[cfg(target_os = "linux")]
pub(crate) fn front_is_ours(pid: u32) -> bool {
    overlay::front_belongs_to(&[std::process::id(), pid])
}

/// What is in front, seen from a game Omoio is handing the front to.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Front {
    Game,
    /// No window, which Windows allows "in certain circumstances, such as
    /// when a window is losing activation" ("GetForegroundWindow function",
    /// Microsoft Learn, read 14 October 2026).
    Nobody,
    /// Omoio's own window, with the interface or Big Picture in it.
    OmoioMain,
    /// Another of Omoio's windows, such as the portal menu.
    OmoioOther,
    /// One of the emulator's windows that nothing owns, such as its main
    /// window.
    Emulator,
    /// A window the emulator put up over one of its own, or one that keeps
    /// the game from being used until it is answered: a dialog or a message,
    /// which may be there to be read.
    EmulatorDialog,
    /// Any other program: the user went there, and stays there.
    Other,
}

impl Front {
    /// Who it is, for a note in the session's log. Another program is
    /// never named: its window's title is the player's business.
    fn who(self) -> &'static str {
        match self {
            Self::Game => "the game",
            Self::Nobody => "no window",
            Self::OmoioMain => "Omoio's window",
            Self::OmoioOther => "the portal menu or another of Omoio's windows",
            Self::Emulator => "one of the emulator's own windows",
            Self::EmulatorDialog => "a window the emulator put up over its own",
            Self::Other => "another program",
        }
    }
}

/// What to do about it.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Step {
    /// Nothing for now: the game is in front, or may be about to be.
    Wait,
    /// Give the game the front.
    Take,
    /// Leave the front where it is, and stop looking.
    Stop,
}

/// At the moment Omoio hands over after the player asks.
fn next_step(front: Front) -> Step {
    match front {
        Front::Game => Step::Wait,
        Front::OmoioMain | Front::OmoioOther | Front::Emulator => Step::Take,
        #[cfg(windows)]
        Front::Nobody => Step::Take,
        // Mutter can give the front to its overview or to a Wayland app.
        #[cfg(target_os = "linux")]
        Front::Nobody => Step::Stop,
        Front::EmulatorDialog | Front::Other => Step::Stop,
    }
}

/// Looking again after a hand-over, in case something took the front back.
/// Omoio's window is taken from only while the game covers the screen; in
/// a window the user may have gone to Omoio's on purpose. Nobody in front
/// counts only when it was so at the look before too, so a switch to
/// another program, which may pass through nobody (`Front::Nobody`), is
/// never cut short.
#[cfg(windows)]
fn retry_step(front: Front, covers_screen: bool, nobody_before: bool) -> Step {
    match front {
        Front::Game => Step::Wait,
        Front::Nobody if nobody_before => Step::Take,
        Front::Nobody => Step::Wait,
        Front::OmoioMain if covers_screen => Step::Take,
        Front::Emulator => Step::Take,
        Front::OmoioMain | Front::OmoioOther | Front::EmulatorDialog | Front::Other => Step::Stop,
    }
}

/// What is in front now. `main` is Omoio's own window, 0 when it doesn't
/// matter which of Omoio's windows it is.
fn front_now(game: isize, emulator: u32, main: isize) -> Front {
    front_at(overlay::front(), game, emulator, main)
}

fn front_at(front: isize, game: isize, emulator: u32, main: isize) -> Front {
    if front == 0 {
        return Front::Nobody;
    }
    if front == game {
        return Front::Game;
    }
    let owner = overlay::process_of(front);
    if owner == std::process::id() {
        if front == main {
            Front::OmoioMain
        } else {
            Front::OmoioOther
        }
    } else if owner == emulator {
        // A window of the emulator's that Omoio works in out of sight, such
        // as Dolphin's figure maker or a file window of its portal, holds no
        // message for the player. One left in front by an errand that ended
        // after the menu closed kept Dolphin's game deaf until a click
        // (Discord, spettualberto: the game heard him "only if i were
        // spamming mouse left click", December 2026), so it counts as the
        // emulator's own and the game takes the front from it.
        // Azahar's messages about a game have no owner, and Qt turns the
        // game's window off while one waits for its answer
        // (`GMainWindow::OnCoreError`, citra_qt/citra_qt.cpp 2127.1.1).
        if (overlay::has_owner(front) || !overlay::enabled(game)) && !overlay::off_screen(front) {
            Front::EmulatorDialog
        } else {
            Front::Emulator
        }
    } else {
        Front::Other
    }
}

/// Whether the game's picture fills the screen, so Omoio's own window has
/// nothing the user can see or use while the game is on it.
#[cfg(windows)]
fn covers_screen(session: &Session) -> bool {
    crate::big_picture::is_on() || session.is_fullscreen()
}

/// How long, and how often, Omoio looks again after handing the game the
/// front, and how many times at most it takes it back meanwhile. Long enough
/// for what the hand-over set off in Omoio's own window and in the
/// emulator's to have happened, short enough that nothing the user does
/// later is answered.
/// Three seconds, as a Dolphin errand begun before the menu closed can
/// still bring up one of its windows after a second and a half. These
/// numbers are Omoio's own choice, not measured on a player's PC; the
/// player tests in December 2026 will say whether they are right.
#[cfg(windows)]
const KEEP_WATCH: std::time::Duration = std::time::Duration::from_millis(3000);
const LOOK_EVERY: std::time::Duration = std::time::Duration::from_millis(50);
#[cfg(windows)]
const TAKES: u32 = 5;

/// Which hand-over is being watched. A newer one ends the watch of the one
/// before, so two never look at once.
static HANDOVER: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// Brings Omoio's window up before a fullscreen game goes back into it, or
/// before Big Picture takes the game off the screen. Only on the player's
/// own asking, with Omoio or its emulator still in front and no visible
/// emulator dialog to answer.
#[cfg(target_os = "linux")]
pub fn raise_omoio_for_game(app: &AppHandle) {
    let session = app.state::<Session>();
    let Some((game, pid)) = session.shown() else { return };
    let from = overlay::front();
    if matches!(front_at(from, game, pid, 0), Front::Other | Front::Nobody | Front::EmulatorDialog) {
        return;
    }
    let Some(window) = app.get_webview_window("main") else { return };
    let _ = window.unminimize();
    if let Ok(host) = window.hwnd() {
        overlay::bring_to_front(host.id(), from);
    }
}

/// Hands over after an explicit player action. The originating window must
/// keep focus if the desktop needs time to manage a window just shown again.
#[cfg(target_os = "linux")]
pub fn give_game_front(app: &AppHandle) {
    let session = app.state::<Session>();
    let turn = HANDOVER.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
    let Some((game, pid)) = session.shown() else {
        return;
    };
    let from = overlay::front();
    if next_step(front_at(from, game, pid, 0)) != Step::Take || overlay::bring_to_front(game, from) {
        return;
    }
    let app = app.clone();
    std::thread::spawn(move || {
        let until = std::time::Instant::now() + std::time::Duration::from_secs(3);
        while std::time::Instant::now() < until {
            std::thread::sleep(std::time::Duration::from_millis(100));
            let current = HANDOVER.load(std::sync::atomic::Ordering::Relaxed) == turn;
            if !current
                || overlay::front() != from
                || app.state::<Session>().shown() != Some((game, pid))
                || crate::portal_menu::showing(&app)
                || overlay::bring_to_front(game, from)
            {
                return;
            }
        }
    });
}

/// Gives the game the front and makes sure it keeps it: after the portal
/// menu closes, after Resume, after leaving Big Picture into a game that
/// fills the screen, and when Omoio's own window comes to the front over
/// such a game.
///
/// Dolphin and RPCS3 hear the pad only while the game's window is the
/// window in front: Dolphin compares `GetForegroundWindow()` with its render
/// window when background input is off (`Host::GetRenderFocus` in
/// DolphinQt/Host.cpp and `UpdateInputGate` in Core/Core.cpp, Dolphin
/// 2609a), and RPCS3 follows Qt's word on whether its game window is active
/// (`activeChanged` in rpcs3qt/gs_frame.cpp, master of 14 October 2026).
/// Up to 0.3.1 the hand-over was one SetForegroundWindow whose answer was
/// never read, and in Big Picture the game stayed deaf after every close of
/// the menu (Discord, ticket #4, 9 and 10 October 2026). There Windows may
/// refuse Omoio the front once Omoio no longer has it, since a pad gives
/// Omoio no keyboard or mouse input (overlay::bring_to_front), and hiding
/// the portal menu while it was in front let Windows give the front to a
/// window of its own choosing first
/// ("ShowWindow function", SW_HIDE: "Hides the window and activates another
/// window"; Window Features: the next window "as determined by the ALT+ESC
/// key combination"; both Microsoft Learn, read 14 October 2026). So the
/// menu hands over before it hides (portal_menu::close), the hand-over
/// presses Alt when Windows refuses, and this looks again for a moment in
/// case something takes the front straight back. Never from another
/// program, and off the calling thread after the first try.
#[cfg(windows)]
pub fn give_game_front(app: &AppHandle) {
    let session = app.state::<Session>();
    session.focus_game();
    let Some((game, pid)) = session.shown() else {
        return;
    };
    let turn = HANDOVER.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
    let app = app.clone();
    std::thread::spawn(move || keep_front(&app, game, pid, turn));
}

#[cfg(windows)]
fn keep_front(app: &AppHandle, game: isize, pid: u32, turn: u64) {
    use std::sync::atomic::Ordering;
    let main = app
        .get_webview_window("main")
        .and_then(|window| window.hwnd().ok())
        .map(|hwnd| hwnd.0 as isize)
        .unwrap_or(0);
    let until = std::time::Instant::now() + KEEP_WATCH;
    let (mut takes, mut nobody_before, mut last) = (0, false, Front::Game);
    // A game left without the front doesn't hear the pad (Dolphin's and
    // RPCS3's), so where the front stayed is written down for the log a
    // player sends (reports of a pad that stopped, October 2026).
    let left_with = |front: Front| {
        if front != Front::Game {
            app.state::<Session>()
                .note(&format!("handed the game the front, and {} had it when Omoio let go", front.who()));
        }
    };
    while std::time::Instant::now() < until {
        std::thread::sleep(LOOK_EVERY);
        let session = app.state::<Session>();
        // A newer hand-over, another game, the game taken off the screen,
        // or a menu over it: none of that is this watch's business.
        if HANDOVER.load(Ordering::Relaxed) != turn
            || session.shown() != Some((game, pid))
            || crate::portal_menu::showing(app)
        {
            return;
        }
        let front = front_now(game, pid, main);
        last = front;
        match retry_step(front, covers_screen(&session), nobody_before) {
            Step::Wait => {}
            Step::Stop => return left_with(front),
            Step::Take if takes == TAKES => return left_with(front),
            Step::Take => {
                takes += 1;
                overlay::bring_to_front(game);
            }
        }
        nobody_before = front == Front::Nobody;
    }
    left_with(last);
}

/// Omoio's own window came to the front. Over a game that fills the screen,
/// in Big Picture or in Omoio's fullscreen, there is nothing of Omoio's to
/// use, so the game gets the front. Alt+Tab back to Omoio brings Omoio's
/// own window, not the game's, which Omoio owns and so keeps off the
/// taskbar (attach() in overlay.rs). With the portal menu up, or the game
/// hidden behind Big Picture, Omoio keeps the front. Over a game in a window
/// it keeps it too when the keyboard brought it there, as someone may be on
/// the way to a button in the bar. The mouse is done with the bar once it is
/// let go, and the game would stay deaf to the pad until clicked.
#[cfg(windows)]
pub fn omoio_activated(app: &AppHandle) {
    let session = app.state::<Session>();
    if session.shown().is_none() || crate::portal_menu::showing(app) {
        return;
    }
    if covers_screen(&session) {
        return give_game_front(app);
    }
    if !overlay::mouse_down() {
        return;
    }
    let main = overlay::front();
    let app = app.clone();
    std::thread::spawn(move || {
        while overlay::mouse_down() {
            std::thread::sleep(LOOK_EVERY);
        }
        // A moment for what the press set off, such as the portal menu.
        std::thread::sleep(AFTER_PRESS);
        if overlay::front() == main && !crate::portal_menu::showing(&app) {
            give_game_front(&app);
        }
    });
}

/// The same on Linux, where a restore from the dash or Alt+Tab brings up
/// Omoio's window and not the game's inside it: without this the game stays
/// deaf to the pad and keys until clicked. A click in Omoio's bar is let
/// finish first, so its button still works.
#[cfg(target_os = "linux")]
pub fn omoio_activated(app: &AppHandle) {
    let session = app.state::<Session>();
    if session.shown().is_none() || crate::portal_menu::showing(app) {
        return;
    }
    let app = app.clone();
    std::thread::spawn(move || {
        let held = || crate::x11::pointer().is_some_and(|at| at.left);
        while held() {
            std::thread::sleep(LOOK_EVERY);
        }
        // A moment for what the press set off, such as the portal menu.
        std::thread::sleep(AFTER_PRESS);
        let Some(host) = app.get_webview_window("main").and_then(|window| window.hwnd().ok()) else {
            return;
        };
        if overlay::front() == host.id() && !held() && !crate::portal_menu::showing(&app) {
            give_game_front(&app);
        }
    });
}

const AFTER_PRESS: std::time::Duration = std::time::Duration::from_millis(250);

/// Fills in a game's version from the emulator's log when the game's own
/// files couldn't give one, as with an encrypted Wii U disc image.
fn learn_version(app: &AppHandle, title_id: &str, version: String) {
    let Ok(data_dir) = app.path().data_dir() else {
        return;
    };
    let file = data_dir.join("Omoio").join("library.json");
    use crate::core::library::Library;
    let unknown = |library: &Library| {
        library.games().iter().any(|game| game.title_id == title_id && game.version.is_none())
    };
    // Looked at first, so a game whose version is known costs no save.
    if unknown(&Library::load(&file)) {
        let _ = Library::edit(&file, |library| {
            if let Some(game) = library.get_mut(title_id).filter(|game| game.version.is_none()) {
                game.version = Some(version);
            }
            Ok(())
        });
    }
}

/// Why a game didn't start, for the window to show.
#[derive(Clone, serde::Serialize)]
struct Refused<'a> {
    title_id: &'a str,
    message: &'a str,
    /// The game to try again on OpenGL, when Vulkan failed and it can be set
    /// for that game.
    opengl: Option<&'a str>,
}

fn say_refused(app: &AppHandle, playing: &Playing, message: &str, vulkan: bool) {
    let offered = vulkan && crate::backends::cemu::can_use_opengl(app, &playing.title_id);
    let _ = app.emit("game-refused", Refused { title_id: &playing.title_id, message, opengl: offered.then_some(&playing.title_id) });
}

/// A game whose emulator is stuck before it, for the window to ask whether to
/// wait for it or close the emulator.
#[derive(Clone, serde::Serialize)]
struct HeldUp<'a> {
    title_id: &'a str,
    title: &'a str,
    emulator: &'a str,
    message: &'a str,
}

/// The emulator's log of the session, read as it ended, and whether it is
/// this session's: an emulator that ended before it wrote its log leaves the
/// one an earlier session wrote. Cemu writes log.txt afresh only once a game
/// has loaded (cemuLog_createLogFile, CemuLogging.cpp, called from
/// CafeSystem.cpp line 208, Bertram's Cemu at v2.6-2, read 4 November 2026),
/// so a Cemu ended while loading would otherwise hand on the last session's
/// crashlog. A log is this session's when it was written after the
/// emulator's process was made, or, where Omoio holds no handle to it, after
/// the session began, with a few seconds for the launch. Only its two ends
/// are read, and so kept: a long session's log can fill a drive.
fn read_emulator_log(
    app: &AppHandle,
    ended: &Ended,
    refused: Option<&crate::backends::cemu::start_errors::Refusal>,
) -> (String, bool) {
    // Cemu starts no log for a game it refused, and the one there is the
    // game before's, so what it said in its message is kept in its place.
    if let Some(refused) = refused {
        return (refused.said.clone(), true);
    }
    let Some(path) = crate::backends::for_console(ended.playing.console).and_then(|backend| backend.log_file(app)) else {
        return (String::new(), false);
    };
    let text = crate::core::files::read_ends(&path, crate::core::files::LOG_END).unwrap_or_default();
    let since = match &ended.process {
        Some(process) => process.started(),
        None => ended.began - std::time::Duration::from_secs(5),
    };
    let fresh = std::fs::metadata(&path)
        .and_then(|meta| meta.modified())
        .is_ok_and(|written| written >= since);
    (text, fresh)
}

/// How long before the end Windows' display driver events count as part of
/// it. They name no process (event 4101 holds only the driver's name), so
/// their time is all that ties them to the end.
const DISPLAY_BEFORE_END: std::time::Duration = std::time::Duration::from_secs(15);

/// One writer at a time for sessions.json: a session's record can be
/// written again a few seconds after it ends, once Windows' report is in,
/// and the next game's can end meanwhile.
static SESSIONS: Mutex<()> = Mutex::new(());

/// Deletes every kept session with its log. Omoio's own log is in the same
/// folder and stays, since a report is no help without it. The rest still go
/// when one file won't. That one's session stays in the list, so the Logs
/// page still shows it and `list_session` deletes its log in time.
pub fn forget_kept(logs: &std::path::Path) -> Result<(), String> {
    let _one_writer = SESSIONS.lock().unwrap_or_else(PoisonError::into_inner);
    let mut kept: Vec<_> = std::fs::read_dir(logs).into_iter().flatten().flatten().collect();
    kept.retain(|entry| !crate::omoio_log::FILES.iter().any(|ours| entry.file_name().eq_ignore_ascii_case(ours)));
    kept.retain(|entry| entry.file_name() != "sessions.json");
    let mut failed = None;
    for entry in kept {
        let path = entry.path();
        let gone = if path.is_dir() { std::fs::remove_dir_all(&path) } else { std::fs::remove_file(&path) };
        failed = gone.err().or(failed);
    }
    let index = logs.join("sessions.json");
    let listed = if failed.is_some() {
        crate::core::files::change_list(&index, |all: &mut Vec<crate::core::playlog::Session>| {
            let before = all.len();
            all.retain(|session| std::path::Path::new(&session.log_file).exists());
            all.len() != before
        })
    } else if index.exists() {
        std::fs::remove_file(&index)
    } else {
        Ok(())
    };
    match failed.or(listed.err()) {
        None => Ok(()),
        Some(why) => {
            crate::omoio_log::line(&format!("couldn't delete every session's log: {why}"));
            Err("Couldn't delete every log. Another program may have one open. Try again.".to_string())
        }
    }
}

/// Keeps what the emulator said about this session somewhere it will
/// survive, and records how it ended. Emulators overwrite their own log on
/// the next launch, so this is the only chance to keep it, and to learn from
/// it what the game's own files couldn't say.
///
/// An end Omoio didn't cause gets Omoio's note of the emulator's exit code,
/// and of what Windows logged about the emulator's process as it ended,
/// matched by its process id and the time it was made, never by its name.
/// The record is written at once, so closing Omoio straight after a game
/// loses nothing. Only an end Windows may report on (`windows_reports`) is
/// then waited for, a few seconds at most, on this thread of its own, and
/// the record written again with what Windows said.
fn keep_session_log(
    app: &AppHandle,
    mut ended: Ended,
    refused: Option<crate::backends::cemu::start_errors::Refusal>,
    (emulator_log, fresh): (String, bool),
    ended_at: std::time::SystemTime,
) {
    use crate::core::ending::{self, Evidence};

    let console = ended.playing.console;
    let backend = crate::backends::for_console(console);
    let emulator = backend.map(|backend| backend.name()).unwrap_or("The emulator");
    // A log an earlier session left says nothing about this one, its
    // version included.
    if fresh {
        if let Some(version) = backend.and_then(|backend| backend.version_from_log(&emulator_log)) {
            learn_version(app, &ended.playing.title_id, version);
        }
    }

    let refusal = refused.as_ref().map(|refused| refused.shown.clone()).or(ended.refused.clone());
    // Before the session goes in sessions.json, which the totals start from
    // when they have no file yet, so it can't be counted from there as well.
    if let Some(seconds) = ended.uncounted().filter(|_| refusal.is_none()) {
        if !add_play(app, &ended.playing.title_id, seconds, ended_at) {
            UNKEPT_PLAY.store(true, std::sync::atomic::Ordering::Relaxed);
        }
    }
    let ours = refusal.is_some() || ended.stopped_by_us;
    // A refused game's log is still worth reading: RPCS3 logs why it
    // refused a disc image as an error, which the PS3 prompt passes on.
    let problems = if fresh { ending::log_problems(console, &emulator_log, 40) } else { Vec::new() };
    let crash_line = if fresh && refusal.is_none() { ending::log_crash(console, &emulator_log) } else { None };
    let exit_code = ended.process.as_ref().and_then(|process| process.exit_code());
    #[cfg(target_os = "linux")]
    let by_signal = ended
        .process
        .as_ref()
        .and_then(|process| process.ended())
        .map(|exit| matches!(exit, crate::process_watch::Exit::Signal { .. }));
    #[cfg(not(target_os = "linux"))]
    let by_signal = None;
    // The display driver's events name no process, so they are what Windows
    // has already written about the last moments of the game.
    let display = match ended.process.as_ref().filter(|_| !ours) {
        Some(_) => crate::event_log::events_since(ended_at - DISPLAY_BEFORE_END)
            .iter()
            .filter_map(|xml| ending::parse_event(xml))
            .filter(ending::is_display_event)
            .collect(),
        None => Vec::new(),
    };
    let mut evidence = Evidence {
        refusal,
        stopped_by_us: ended.stopped_by_us,
        exit_code,
        by_signal,
        crash_line,
        events: display,
    };

    // An emulator can crash without a word in its log, or before it starts
    // one, so a crash counts by the same evidence the Logs page goes by, and
    // only what the log says needs a log of this session.
    let said = if fresh { emulator_log.as_str() } else { "" };
    let told = ended
        .process
        .as_ref()
        .filter(|_| evidence.refusal.is_none())
        .and_then(|process| ended_at.duration_since(process.started()).ok())
        .and_then(|ran| {
            let crashed = ending::decide(&evidence) == crate::core::playlog::Ending::Crashed;
            ending::start_trouble(console, said, ran, ours, crashed, crate::backends::cemu::other_cemu(app))
        });
    // In the kept log too, so a report shows what the player was told.
    ended.notes.extend(told.map(|line| format!("Omoio told the player: {line}")));

    let Ok(data_dir) = app.path().data_dir() else {
        return;
    };
    let logs = data_dir.join("Omoio").join("logs");
    if std::fs::create_dir_all(&logs).is_err() {
        return;
    }
    // Stamped with the moment the game ended, so two games that end close
    // together keep their order and their own log files.
    let stamp = ended_at
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let log_file = logs.join(format!("{}-{stamp}.log", ended.playing.title_id));
    let record = Record { ended: &ended, emulator, emulator_log: &emulator_log, problems: &problems, stamp, log_file: &log_file };

    write_record(&data_dir, &logs, &record, &evidence);
    let _ = app.emit("session-kept", ());
    if let Some(line) = told {
        say_refused(app, &ended.playing, line, ending::vulkan_failed(said));
    }

    let waits = !ours && evidence.by_signal != Some(false) && exit_code.is_some_and(ending::windows_reports);
    if let Some(process) = ended.process.as_ref().filter(|_| waits) {
        let (pid, created, started) = (process.pid, process.created, process.started());
        let about_it: Vec<_> = crate::event_log::wait_for_events(started, ended_at, |xml| {
            ending::parse_event(xml).is_some_and(|event| ending::is_about(&event, pid, created))
        })
        .iter()
        .filter_map(|xml| ending::parse_event(xml))
        .collect();
        if !about_it.is_empty() {
            evidence.events.splice(0..0, about_it);
            write_record(&data_dir, &logs, &record, &evidence);
            let _ = app.emit("session-kept", ());
        }
    }
}

/// What a session's record is made of, beside how it ended.
struct Record<'a> {
    ended: &'a Ended,
    emulator: &'a str,
    emulator_log: &'a str,
    problems: &'a [String],
    stamp: u64,
    log_file: &'a std::path::Path,
}

/// Writes the kept log and the session's entry in sessions.json, or writes
/// them again, the entry in its place, once Windows' report is in.
fn write_record(data_dir: &std::path::Path, logs: &std::path::Path, record: &Record, evidence: &crate::core::ending::Evidence) {
    use crate::core::ending;
    use crate::core::playlog::{self, Session as LoggedSession};

    let console = record.ended.playing.console;
    let how = ending::decide(evidence);
    let end_notes = ending::notes(record.emulator, evidence);
    let summary = ending::summary(console, record.emulator, how, evidence, record.problems);

    // Omoio's notes go after the emulator's own lines, where nothing reads
    // them for the emulator's marks.
    let mut log = record.emulator_log.to_string();
    for note in record.ended.notes.iter().chain(&end_notes) {
        log.push_str(&format!("\n{note}\n"));
    }

    let _one_writer = SESSIONS.lock().unwrap_or_else(PoisonError::into_inner);
    let _ = std::fs::write(record.log_file, &log);

    let session = LoggedSession {
        console,
        title_id: record.ended.playing.title_id.clone(),
        title: record.ended.playing.title.clone(),
        started: record.stamp.to_string(),
        seconds: record.ended.seconds,
        ending: how,
        machine: playlog::read_machine(&log),
        problems: record.problems.to_vec(),
        log_file: record.log_file.to_string_lossy().into_owned(),
        exit_code: evidence.exit_code,
        // The page lists them under a heading of their own, so the label
        // each carries in the kept log isn't repeated there.
        notes: end_notes
            .iter()
            .map(|note| note.strip_prefix("Omoio's note: ").unwrap_or(note).to_string())
            .collect(),
        summary: Some(summary),
        counted: true,
    };

    let index = logs.join("sessions.json");
    let settings = crate::core::settings::Settings::load(&data_dir.join("Omoio").join("settings.json"));
    // Settings that can't be opened don't say how many to keep, so none goes.
    let keep = (!settings.unopened).then_some(settings.keep_sessions);
    // A scan or a backup has the list for a moment, not for long.
    let mut tries = 10;
    while let Err(why) = list_session(&index, &session, keep) {
        tries -= 1;
        if tries == 0 {
            crate::omoio_log::line(&format!("couldn't list the session of {}: {why}", session.title_id));
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(200));
    }
}

/// Puts a session in the list, or in the place of its earlier record, and
/// keeps as many as the user asked for. The logs of the ones that go, go with
/// them, so this never grows without bound on someone's disk.
fn list_session(
    index: &std::path::Path,
    session: &crate::core::playlog::Session,
    keep: Option<usize>,
) -> std::io::Result<()> {
    let mut gone = Vec::new();
    crate::core::files::change_list(index, |all: &mut Vec<crate::core::playlog::Session>| {
        match all.iter_mut().find(|kept| kept.log_file == session.log_file) {
            Some(kept) => *kept = session.clone(),
            None => all.insert(0, session.clone()),
        }
        if let Some(keep) = keep.filter(|&keep| keep < all.len()) {
            gone = all.split_off(keep);
        }
        true
    })?;
    for old in gone {
        let _ = std::fs::remove_file(&old.log_file);
    }
    Ok(())
}

/// Fills the content area, or the whole screen when the user asked for that
/// or Big Picture is on.
#[cfg(windows)]
pub fn place(window: &WebviewWindow, session: &Session) {
    let Some(game) = session.window() else {
        return;
    };
    let scale = window.scale_factor().unwrap_or(1.0);

    if session.is_fullscreen() || crate::big_picture::is_on() {
        if let Ok(Some(monitor)) = window.current_monitor() {
            let pos = monitor.position();
            let size = monitor.size();
            let seen = crate::coop::is_seated(window.app_handle());
            overlay::place(game, pos.x, pos.y, size.width as i32, covering(size.height as i32, seen));
        }
        return;
    }

    let (Ok(pos), Ok(size)) = (window.inner_position(), window.inner_size()) else {
        return;
    };
    let (x, y, width, height) = under_the_bar((pos.x, pos.y), (size.width as i32, size.height as i32), scale);
    overlay::place(game, x, y, width, height);
}

#[cfg(target_os = "linux")]
pub fn place(window: &WebviewWindow, session: &Session) {
    let Ok(host) = window.hwnd() else { return };
    let host = host.id();
    let scale = window.scale_factor().unwrap_or(1.0);
    let mut inner = session.inner.lock().unwrap();
    let Some(running) = inner.as_mut() else { return };
    let Some(game) = running.window else { return };
    let fullscreen = running.fullscreen || crate::big_picture::is_on();
    let below_bar = if fullscreen {
        None
    } else {
        let Some(at) = crate::x11::geometry(host) else { return };
        let below = under_the_bar((at.left, at.top), (at.right - at.left, at.bottom - at.top), scale);
        Some(clear_of_the_edges(below, scale, crate::x11::has_state(host, "_NET_WM_STATE_MAXIMIZED_HORZ")))
    };
    running.placement.place(game, host, below_bar, crate::big_picture::is_on());
}

/// How tall the game's window is to cover a screen this tall. One line more
/// while a friend is shown the game: a graphics card may hand the screen
/// itself to a window that fits it exactly, and Windows then has no picture
/// of the window to send. Seen with Cemu's Vulkan on an NVIDIA card, 24
/// December 2026.
#[cfg(any(windows, test))]
fn covering(screen: i32, friend: bool) -> i32 {
    screen + i32::from(friend)
}

/// Leaves the edges of Omoio's window free for a drag to resize it by, five
/// units of the interface wide (tauri-runtime-wry's `BORDERLESS_RESIZE_INSET`).
/// Under the game's window they were out of the mouse's reach, so only the top
/// edge resized. A maximised window has no edges to drag.
#[cfg(any(target_os = "linux", test))]
fn clear_of_the_edges((x, y, width, height): (i32, i32, i32, i32), scale: f64, maximised: bool) -> (i32, i32, i32, i32) {
    let edge = if maximised { 0 } else { (5.0 * scale).ceil() as i32 };
    (x + edge, y, width - 2 * edge, height - edge)
}

/// The part of Omoio's window below the bar, in the screen's pixels: its
/// corner, width and height. `scale` is how many of those pixels Windows
/// draws one unit of the interface with.
fn under_the_bar((x, y): (i32, i32), (width, height): (i32, i32), scale: f64) -> (i32, i32, i32, i32) {
    let top = (CONTENT_TOP * scale).round() as i32;
    (x, y + top, width, height - top)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_game_leaves_the_windows_edges_to_the_mouse() {
        assert_eq!(clear_of_the_edges((320, 161, 1280, 805), 1.0, false), (325, 161, 1270, 800));
        assert_eq!(clear_of_the_edges((0, 52, 1920, 1028), 1.0, true), (0, 52, 1920, 1028));
        assert_eq!(clear_of_the_edges((0, 0, 100, 100), 1.5, false), (8, 0, 84, 92));
    }

    #[test]
    fn a_friend_is_told_the_nearest_reason_the_game_is_deaf() {
        assert_eq!(phase_of(false, false, false), Phase::Playing);
        assert_eq!(phase_of(true, true, true), Phase::Menu);
        assert_eq!(phase_of(false, true, true), Phase::Hidden);
        assert_eq!(phase_of(false, false, true), Phase::Away);
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn a_game_is_ended_with_everything_it_started() {
        let mut game = std::process::Command::new("/bin/sh").args(["-c", "sleep 60 & wait"]).spawn().unwrap();
        let until = std::time::Instant::now() + std::time::Duration::from_secs(5);
        while with_descendants(game.id()).len() < 2 && std::time::Instant::now() < until {
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        let all = with_descendants(game.id());
        assert_eq!(all.len(), 2);
        assert!(still_running(game.id()));
        kill(game.id());
        game.wait().unwrap();
        while still_running(all[1]) && std::time::Instant::now() < until {
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        assert!(!still_running(all[0]) && !still_running(all[1]));
        assert!(Awake::now().seconds_since() < 5);
    }

    #[cfg(windows)]
    #[test]
    fn omoios_own_log_stays_when_the_sessions_go() {
        let logs = std::env::temp_dir().join(format!("omoio-forget-kept-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&logs);
        std::fs::create_dir_all(&logs).unwrap();
        for name in ["1-BLES01234.log", "2-BLES01234.log", "omoio.log", "omoio.old.log"] {
            std::fs::write(logs.join(name), "x").unwrap();
        }
        let index = logs.join("sessions.json");
        let session = |n: u32| {
            serde_json::json!({
                "title_id": "BLES01234", "title": "A game", "started": n.to_string(), "seconds": n, "ending": "closed",
                "machine": {}, "problems": [], "log_file": logs.join(format!("{n}-BLES01234.log")),
            })
        };
        std::fs::write(&index, serde_json::json!([session(2), session(1)]).to_string()).unwrap();
        let left = || -> Vec<String> {
            let mut names: Vec<String> =
                std::fs::read_dir(&logs).unwrap().map(|entry| entry.unwrap().file_name().into_string().unwrap()).collect();
            names.sort();
            names
        };
        // One another program holds open: the others go, and it is told.
        let held = std::os::windows::fs::OpenOptionsExt::share_mode(std::fs::OpenOptions::new().read(true), 0)
            .open(logs.join("1-BLES01234.log"))
            .unwrap();
        assert!(forget_kept(&logs).is_err());
        assert_eq!(left(), ["1-BLES01234.log", "omoio.log", "omoio.old.log", "sessions.json"]);
        let listed: Vec<crate::core::playlog::Session> = crate::core::files::read_list(&index).unwrap();
        assert_eq!(listed.iter().map(|session| session.seconds).collect::<Vec<_>>(), [1], "only the one still there");
        drop(held);
        assert_eq!(forget_kept(&logs), Ok(()));
        assert_eq!(left(), ["omoio.log", "omoio.old.log"]);
        std::fs::remove_dir_all(&logs).unwrap();
        assert_eq!(forget_kept(&logs), Ok(()), "nothing was ever kept");
    }

    #[test]
    fn a_game_left_behind_is_written_down_once_each_time() {
        let start = std::time::Instant::now();
        let at = |millis| start + std::time::Duration::from_millis(millis);
        let mut behind = Behind::default();
        assert_eq!(behind.look(Some(Front::Game), at(0)), None);
        assert_eq!(behind.look(Some(Front::Other), at(400)), None, "on the way past");
        assert_eq!(behind.look(Some(Front::Emulator), at(1600)), Some(Front::Emulator));
        assert_eq!(behind.look(Some(Front::Emulator), at(2000)), None, "said already");
        assert_eq!(behind.look(Some(Front::Game), at(2400)), None);
        assert_eq!(behind.look(Some(Front::Other), at(2800)), None);
        assert_eq!(behind.look(None, at(9000)), None, "a menu is over it");
        assert_eq!(behind.look(Some(Front::Other), at(9400)), None, "counted afresh");
        assert_eq!(behind.look(Some(Front::Other), at(10_500)), Some(Front::Other));
    }

    #[test]
    fn a_sound_device_that_slept_and_woke_is_not_another_one() {
        let id = |name: &str| Some(name.to_string());
        let mut sound = SoundOutput::at_first(id("tv"));
        assert_eq!(sound.look(id("tv")), None);
        assert_eq!(sound.look(None), Some(concat!(sound_of!(), " has no sound device")));
        assert_eq!(sound.look(None), None);
        assert_eq!(sound.look(id("tv")), Some(concat!(sound_of!(), " has its sound device back")));
        assert_eq!(sound.look(id("headset")), Some(concat!(sound_of!(), " moved its sound to another device")));
        assert_eq!(sound.look(None), Some(concat!(sound_of!(), " has no sound device")));
        assert_eq!(sound.look(id("tv")), Some(concat!(sound_of!(), " moved its sound to another device")));
        let mut none = SoundOutput::at_first(None);
        assert_eq!(none.look(id("tv")), Some(concat!(sound_of!(), " has a sound device now")));
    }

    #[cfg(windows)]
    #[test]
    fn a_session_joins_the_list_without_costing_the_others() {
        let dir = std::env::temp_dir().join(format!("omoio-session-list-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let index = dir.join("sessions.json");
        let session = |n: u32| -> crate::core::playlog::Session {
            let log = dir.join(format!("{n}.log"));
            std::fs::write(&log, "log").unwrap();
            serde_json::from_value(serde_json::json!({
                "title_id": "SSPP52", "title": "A game", "started": n.to_string(), "seconds": n, "ending": "closed",
                "machine": {}, "problems": [], "log_file": log,
            }))
            .unwrap()
        };
        let listed = || -> Vec<u64> {
            let all: Vec<crate::core::playlog::Session> = crate::core::files::read_list(&index).unwrap();
            all.iter().map(|session| session.seconds).collect()
        };
        for n in 1..=3 {
            list_session(&index, &session(n), Some(20)).unwrap();
        }
        let locked = std::os::windows::fs::OpenOptionsExt::share_mode(std::fs::OpenOptions::new().read(true), 0)
            .open(&index)
            .unwrap();
        assert!(list_session(&index, &session(4), Some(2)).is_err());
        assert!(dir.join("1.log").exists(), "no log goes for a list that wasn't written");
        drop(locked);
        assert_eq!(listed(), [3, 2, 1]);

        list_session(&index, &session(4), None).unwrap();
        assert_eq!(listed(), [4, 3, 2, 1], "none goes while how many to keep isn't known");
        list_session(&index, &session(4), Some(2)).unwrap();
        assert_eq!(listed(), [4, 3], "written again, it stays one");
        assert!(dir.join("3.log").exists() && !dir.join("2.log").exists() && !dir.join("1.log").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_game_a_friend_sees_never_fits_the_screen_exactly() {
        assert_eq!((covering(1440, false), covering(1440, true)), (1440, 1441));
    }

    #[test]
    fn the_picture_fills_the_window_below_the_bar_at_every_scale() {
        assert_eq!(under_the_bar((100, 50), (1280, 800), 1.0), (100, 102, 1280, 748));
        // The same window at 125, 150 and 200 percent, on a second screen
        // left of the first.
        assert_eq!(under_the_bar((-1600, 0), (1600, 1000), 1.25), (-1600, 65, 1600, 935));
        assert_eq!(under_the_bar((-1920, 0), (1920, 1200), 1.5), (-1920, 78, 1920, 1122));
        assert_eq!(under_the_bar((0, 0), (2560, 1600), 2.0), (0, 104, 2560, 1496));
    }

    #[test]
    fn the_height_kept_for_the_bar_is_the_one_it_is_drawn_with() {
        let tokens = include_str!("../../src/styles/tokens.css");
        assert!(tokens.contains(&format!("--bar: {CONTENT_TOP}px;")));
    }

    #[test]
    fn only_a_game_whose_window_came_has_play_time() {
        let session = Session::default();
        let start = || {
            let playing = Playing {
                title_id: "SSPP52".into(),
                title: "A game".into(),
                console: crate::core::console::Console::Wii,
            };
            session.begin(crate::process_watch::Launched { pid: 1, process: None }, playing);
        };

        start();
        let ended = Ended { seconds: 2400, ..session.end(1).unwrap() };
        assert_eq!(ended.uncounted(), None);

        // Never taken into Omoio's, as with Omoio minimised all along.
        start();
        session.saw_window();
        assert_eq!(session.window(), None);
        let ended = Ended { seconds: 2400, counted: 2340, ..session.end(1).unwrap() };
        assert!(ended.opened, "a copy of its saves is owed too");
        assert_eq!(ended.uncounted(), Some(60));
    }

    #[test]
    fn a_stop_that_ends_late_leaves_the_next_game_alone() {
        let session = Session::default();
        let begin = |pid| session.begin(crate::process_watch::Launched { pid, process: None }, a_ps3_game());
        begin(1);
        assert_eq!(session.mark_stopped(1), Some(None));
        assert!(session.is_hidden() && session.stopped_by_us());

        // Quit, and the same game started again before the stop is through.
        session.end(1).unwrap();
        begin(2);
        assert_eq!(session.mark_stopped(1), None);
        session.note_of(1, "stopped: the emulator closed in 0.6 seconds");
        assert!(session.end(1).is_none());
        assert!(!session.is_hidden() && !session.stopped_by_us(), "the new game is on the screen");
        assert!(session.end(2).unwrap().notes.is_empty());
    }

    #[test]
    fn a_game_that_runs_while_omoio_is_minimised_is_never_asked_why_it_didnt_start() {
        assert_eq!(look(false, true, false), Look::AskWhy, "still starting");
        assert_eq!(look(true, true, false), Look::Leave);
        assert_eq!(look(true, true, true), Look::Leave);
        assert_eq!(look(true, false, true), Look::Take, "Omoio is back");
        assert_eq!(look(false, true, true), Look::Gone, "the game is over, so its emulator is asked to close");
    }

    #[test]
    fn an_emulator_left_open_after_its_game_adds_no_play_time() {
        let session = Session::default();
        session.begin(crate::process_watch::Launched { pid: 1, process: None }, a_ps3_game());
        let started = |ago: u64| {
            let at = Awake(Awake::now().0 - ago * 10_000_000);
            session.inner.lock().unwrap().as_mut().unwrap().started = at;
        };
        let seconds = || session.inner.lock().unwrap().as_ref().unwrap().seconds();

        started(20);
        session.window_gone(true);
        started(60);
        session.window_gone(true);
        assert!((20..22).contains(&seconds()), "it stands where the window went");
        session.window_gone(false);
        assert!(seconds() >= 60, "a window made again was the game all along");
        session.window_gone(true);
        started(90);
        assert!((60..62).contains(&session.end(1).unwrap().seconds));
    }

    /// A program that runs `count` seconds, standing in for an emulator.
    #[cfg(target_os = "linux")]
    fn ping(count: &str) -> std::process::Child {
        std::process::Command::new("sleep").arg(count).spawn().unwrap()
    }

    #[cfg(windows)]
    fn ping(count: &str) -> std::process::Child {
        std::process::Command::new("ping")
            .args(["-n", count, "127.0.0.1"])
            .stdout(std::process::Stdio::null())
            .spawn()
            .unwrap()
    }

    fn a_ps3_game() -> Playing {
        Playing { title_id: "BLES01234".into(), title: "A game".into(), console: crate::core::console::Console::Ps3 }
    }

    /// What a game Omoio ends ends with: taskkill's 1, or SIGKILL's 9 as a
    /// shell has it.
    const ENDED_WITH: u32 = if cfg!(windows) { 1 } else { 128 + 9 };

    #[test]
    fn a_game_ended_for_the_next_one_is_gone_and_closed_off_once() {
        let session = Session::default();
        let child = ping("30");
        let pid = child.id();
        session.begin(crate::process_watch::Launched::from_child(&child), a_ps3_game());

        session.stop_and_wait(pid, std::time::Duration::MAX);
        let ended = session.end(pid).expect("still there to be closed off");
        assert!(ended.stopped_by_us);
        assert_eq!(ended.process.and_then(|process| process.exit_code()), Some(ENDED_WITH), "gone before the next one starts");
        assert!(session.end(pid).is_none(), "its watcher finds nothing left to close off");
    }

    #[test]
    fn a_second_stop_leaves_a_stopped_game_alone() {
        let session = Session::default();
        let child = ping("30");
        let pid = child.id();
        session.begin(crate::process_watch::Launched::from_child(&child), a_ps3_game());
        std::thread::scope(|both| {
            both.spawn(|| session.stop_and_wait(pid, std::time::Duration::MAX));
            both.spawn(|| session.stop_and_wait(pid, std::time::Duration::MAX));
        });
        let notes = session.end(pid).unwrap().notes;
        assert_eq!(notes.iter().filter(|note| note.contains("stopped: ")).count(), 1, "{notes:?}");
    }

    #[test]
    fn omoio_closes_only_once_the_last_log_is_kept() {
        static KEPT: AtomicBool = AtomicBool::new(false);
        *KEEPING.lock().unwrap() = Some(std::thread::spawn(|| {
            std::thread::sleep(std::time::Duration::from_millis(100));
            KEPT.store(true, Ordering::Relaxed);
        }));
        finish_keeping();
        assert!(KEPT.load(Ordering::Relaxed));
        finish_keeping();
    }

    #[test]
    fn a_game_that_ended_by_itself_isnt_kept_as_stopped_by_omoio() {
        let session = Session::default();
        let mut child = ping("1");
        let pid = child.id();
        session.begin(crate::process_watch::Launched::from_child(&child), a_ps3_game());
        child.wait().unwrap();

        session.stop_and_wait(pid, std::time::Duration::MAX);
        assert!(!session.end(pid).unwrap().stopped_by_us);
    }

    #[test]
    fn a_start_called_off_before_the_emulator_runs_stays_off() {
        let session = Session::default();
        let first = session.start();
        assert_eq!(first.go_on(), Ok(()));
        session.call_off();
        assert_eq!(first.go_on(), Err("cancelled".to_string()));
        drop(first);
        assert_eq!(session.start().go_on(), Ok(()), "the next start is its own");
        // Stop pressed with nothing starting is no word on the next start.
        session.call_off();
        assert_eq!(session.start().go_on(), Ok(()));
    }

    #[test]
    fn a_wait_during_a_start_ends_when_the_player_stops_it() {
        use std::time::{Duration, Instant};
        let session = Session::default();
        let _starting = session.start();
        assert_eq!(session.wait_for(Duration::from_secs(5), async { 7 }), Some(7));
        assert_eq!(session.wait_for(Duration::from_millis(20), std::future::pending::<()>()), None, "time is up");
        let began = Instant::now();
        std::thread::scope(|scope| {
            scope.spawn(|| {
                std::thread::sleep(Duration::from_millis(50));
                session.call_off();
            });
            assert_eq!(session.wait_for(Duration::from_secs(30), std::future::pending::<()>()), None);
        });
        assert!(began.elapsed() < Duration::from_secs(10));
    }

    #[test]
    fn time_played_is_counted_in_seconds() {
        let began = Awake(Awake::now().0 - 90 * 10_000_000);
        assert!((90..92).contains(&began.seconds_since()));
    }

    #[test]
    fn the_front_is_never_taken_from_another_program() {
        assert_eq!(next_step(Front::Other), Step::Stop);
        #[cfg(windows)]
        for covers in [false, true] {
            for nobody_before in [false, true] {
                assert_eq!(retry_step(Front::Other, covers, nobody_before), Step::Stop);
            }
        }
    }

    #[test]
    fn a_hand_over_takes_the_front_from_omoio_and_the_emulator() {
        assert_eq!(next_step(Front::OmoioMain), Step::Take);
        assert_eq!(next_step(Front::OmoioOther), Step::Take);
        assert_eq!(next_step(Front::Emulator), Step::Take);
        assert_eq!(next_step(Front::Game), Step::Wait);
        // A dialog or message of the emulator's is left to be read.
        assert_eq!(next_step(Front::EmulatorDialog), Step::Stop);
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn a_hand_over_leaves_the_linux_overview_or_a_wayland_app_in_front() {
        let front = front_at(0, 123, 456, 789);
        assert_eq!(front, Front::Nobody);
        assert_eq!(next_step(front), Step::Stop);
    }

    #[cfg(windows)]
    #[test]
    fn omoios_window_is_taken_back_only_over_a_game_that_fills_the_screen() {
        assert_eq!(retry_step(Front::OmoioMain, true, false), Step::Take);
        assert_eq!(retry_step(Front::OmoioMain, false, false), Step::Stop);
        // The portal menu, opened again, keeps the front.
        assert_eq!(retry_step(Front::OmoioOther, true, false), Step::Stop);
    }

    #[cfg(windows)]
    #[test]
    fn nobody_in_front_waits_one_look_before_it_counts() {
        assert_eq!(next_step(Front::Nobody), Step::Take);
        assert_eq!(retry_step(Front::Nobody, true, false), Step::Wait);
        assert_eq!(retry_step(Front::Nobody, true, true), Step::Take);
        assert_eq!(retry_step(Front::Game, true, true), Step::Wait);
        assert_eq!(retry_step(Front::Emulator, false, false), Step::Take);
        assert_eq!(retry_step(Front::EmulatorDialog, true, true), Step::Stop);
    }
}
