//! Captures the game's window, that window and nothing else on the screen.
//!
//! Windows hands over each new picture of the window as the graphics card
//! drew it, without what lies over it. The card shrinks it, puts black bars
//! where the shape differs and turns it into the colours an encoder takes.
//! Then it is read into ordinary memory and given to the encoder.
//!
//! One picture waits at most, the newest. A queue would show the friend
//! everything, only later and later.

use super::encode::{makers, Encoded, Encoder, Maker, Nv12, Shape, Told};
use super::peer::Out;
use super::{Running, Trouble};
use crate::core::coop::rate::Setting;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{channel, sync_channel, Receiver, Sender};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};
use windows::core::{factory, Error, Interface};
use windows::Foundation::{TimeSpan, TypedEventHandler};
use windows::Graphics::Capture::{Direct3D11CaptureFrame, Direct3D11CaptureFramePool, GraphicsCaptureItem, GraphicsCaptureSession};
use windows::Graphics::DirectX::Direct3D11::IDirect3DDevice;
use windows::Graphics::DirectX::DirectXPixelFormat;
use windows::Graphics::SizeInt32;
use windows::Win32::Foundation::{E_FAIL, HWND, POINT, RECT};
use windows::Win32::Graphics::Direct3D::D3D_DRIVER_TYPE_HARDWARE;
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_EXTENDED_FRAME_BOUNDS};
use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT_NV12, DXGI_RATIONAL, DXGI_SAMPLE_DESC};
use windows::Win32::Graphics::Dxgi::IDXGIDevice;
use windows::Win32::Graphics::Gdi::{ClientToScreen, GetMonitorInfoW, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTONEAREST};
use windows::Win32::Media::{timeBeginPeriod, timeEndPeriod};
use windows::Win32::System::Com::{CoInitializeEx, COINIT_MULTITHREADED};
use windows::Win32::System::Threading::{
    GetCurrentProcess, GetCurrentThread, ProcessPowerThrottling, SetProcessInformation, SetThreadPriority, PROCESS_POWER_THROTTLING_CURRENT_VERSION,
    PROCESS_POWER_THROTTLING_EXECUTION_SPEED, PROCESS_POWER_THROTTLING_IGNORE_TIMER_RESOLUTION, PROCESS_POWER_THROTTLING_STATE, THREAD_PRIORITY_HIGHEST,
};
use windows::Win32::System::WinRT::Direct3D11::{CreateDirect3D11DeviceFromDXGIDevice, IDirect3DDxgiInterfaceAccess};
use windows::Win32::System::WinRT::Graphics::Capture::IGraphicsCaptureItemInterop;
use windows::Win32::UI::HiDpi::{SetThreadDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2};
use windows::Win32::UI::WindowsAndMessaging::{
    GetClientRect, GetForegroundWindow, GetWindowLongPtrW, GetWindowRect, GetWindowThreadProcessId, IsIconic, IsWindowVisible, SetWindowLongPtrW, GWL_EXSTYLE,
    WS_EX_APPWINDOW,
};

/// The most pictures a second from Windows' own encoder. It works on the
/// processor, which the game needs more.
const FPS_WITHOUT_CARD: u32 = 30;

/// How long the window may stand still before its last picture goes again. A
/// friend who lost some of it has it whole a moment later, and it sharpens.
const STILL: Duration = Duration::from_millis(100);

/// The least time between two whole pictures, each many times as large as
/// the rest.
const WHOLE: Duration = Duration::from_millis(300);

/// An encoder has hung when it has had pictures this long and given none, takes
/// none for this long, or doesn't finish what is in it in this time.
const HUNG: Duration = Duration::from_secs(2);

/// How long a new one may take before it asks for its first picture. How long
/// they really take hasn't been measured.
const STARTS: Duration = Duration::from_secs(5);

/// One that worked this long before it failed is tried again before the next.
const WORKED: Duration = Duration::from_secs(30);

/// How long the end of a capture is waited for. It takes a few milliseconds.
const CLOSES: Duration = Duration::from_millis(500);

/// How long Windows gives no new picture of a window that is shown before the
/// log says so, and the least time between two times it does. A game that
/// stands still gives none either.
const STANDS: Duration = Duration::from_secs(3);
const STANDS_AGAIN: Duration = Duration::from_secs(30);

/// How often the log says how many pictures there were and how large, and the
/// shortest time that is worth saying it of.
const TALLY: Duration = Duration::from_secs(30);
const TALLY_LEAST: Duration = Duration::from_secs(1);

/// How the picture is doing, for both players to be told.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum View {
    /// It is sent.
    Sent,
    /// It is sent at 30 pictures a second, since no graphics card encodes it.
    Slow,
    /// The window is minimised, so there is nothing new to see.
    Hidden,
    /// It has ended for good.
    Ended(Trouble),
}

/// Why an encoder is replaced.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Change {
    Failed,
    Hung,
    /// The picture is to have another size, or to come more or less often.
    Shape,
}

/// Whether the same encoder is started anew, after it worked this long and
/// did or didn't finish what was in it. Never one that has hung: starting it
/// shuts down the one before, which may hang or crash Omoio.
fn same_again(why: Change, worked: Duration, finished: bool) -> bool {
    match why {
        Change::Hung => false,
        Change::Shape => finished,
        Change::Failed => finished && worked >= WORKED,
    }
}

/// Whether an encoder has hung. `owing` is since when it has had pictures
/// without giving one back, `starved` whether it takes none while there is one
/// to give, and `silent` since when it has said nothing and been given nothing.
fn has_hung(now: Instant, owing: Option<Instant>, starved: bool, silent: Instant) -> bool {
    let long = |since: Instant| now.saturating_duration_since(since) > HUNG;
    owing.is_some_and(long) || starved && long(silent)
}

/// When Windows last gave a new picture. The one before goes again and again
/// meanwhile, so to the friend and to the rest of this file nothing is wrong.
struct Fresh {
    since: Instant,
    /// The log has said that it stands still, and when it last did.
    stands: bool,
    said: Option<Instant>,
}

impl Fresh {
    fn new(now: Instant) -> Fresh {
        Fresh { since: now, stands: false, said: None }
    }

    /// For how long there has been no new picture, when that is to be said.
    fn stands(&mut self, now: Instant) -> Option<Duration> {
        let long = now.saturating_duration_since(self.since);
        let lately = self.said.is_some_and(|said| now.saturating_duration_since(said) < STANDS_AGAIN);
        if self.stands || lately || long < STANDS {
            return None;
        }
        (self.stands, self.said) = (true, Some(now));
        Some(long)
    }

    /// A new one came, or none can while the window isn't shown. For how long
    /// there was none, when that was said.
    fn came(&mut self, now: Instant) -> Option<Duration> {
        let since = std::mem::replace(&mut self.since, now);
        std::mem::take(&mut self.stands).then(|| now.saturating_duration_since(since))
    }
}

/// Sends the picture of `window` to `out` as `setting` says, which may change
/// meanwhile. The window must be process `pid`'s, the emulator's.
///
/// It goes on through a window that changes size or screen or is minimised,
/// and through an encoder that fails, and tells `out` what the players should
/// know of it. An encoder that hung before in this game is left out: the same
/// driver would likely hang again. The next game tries it afresh.
pub fn picture(window: isize, pid: u32, setting: Arc<Mutex<Setting>>, out: Arc<dyn Out>) -> Result<Running, Trouble> {
    let hung = out.clone();
    let fit = move || makers().into_iter().filter(|maker| !hung.has_hung(pid, &maker.name)).collect();
    picture_by(fit, window, pid, setting, out)
}

/// How often a game that is away is looked for.
const LOOK_AGAIN: Duration = Duration::from_millis(50);

/// `picture` with the encoders to choose from, in the order to try them.
pub fn picture_by(
    makers: impl FnOnce() -> Vec<Maker> + Send + 'static,
    window: isize,
    pid: u32,
    setting: Arc<Mutex<Setting>>,
    out: Arc<dyn Out>,
) -> Result<Running, Trouble> {
    if !belongs(window, pid) {
        return Err(Trouble::NotTheGame);
    }
    let (say, started) = sync_channel(1);
    // What belongs to the graphics card and the encoder stays on this one
    // thread, so it is all made there too.
    let running = Running::start(move |stop| {
        let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        go_first();
        // Windows otherwise wakes a waiting thread only every 16 ms, which is
        // as long as a picture lasts.
        unsafe { timeBeginPeriod(1) };
        stay_quick(true);
        // Windows captures no hidden window, and a friend can be let in from
        // Big Picture while the game is behind it.
        if away(window) {
            out.view(View::Hidden);
            let _ = say.send(Ok(()));
            while away(window) && belongs(window, pid) && !stop.load(Ordering::Relaxed) {
                std::thread::sleep(LOOK_AGAIN);
            }
        }
        if !stop.load(Ordering::Relaxed) {
            match Work::new(makers(), window, pid, setting, out.clone()) {
                Ok(mut work) => {
                    let _ = say.send(Ok(()));
                    work.go_on(stop);
                }
                // Nobody waits for the answer any more once the game was away.
                Err(trouble) => {
                    if say.send(Err(trouble)).is_err() {
                        ended(trouble);
                        out.view(View::Ended(trouble));
                    }
                }
            }
        }
        stay_quick(false);
        unsafe { timeEndPeriod(1) };
    });
    started.recv().unwrap_or(Err(Trouble::NoCapture)).map(|()| running)
}

/// Lets this thread go before the game's when all of the processor is in use,
/// or the friend's picture stops for as long as it waits. It needs only a few
/// milliseconds of each picture.
pub(super) fn go_first() {
    let _ = unsafe { SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_HIGHEST) };
}

/// Keeps Windows from slowing Omoio down behind the game, or with `false`
/// leaves that to Windows again once nobody else wants it. A capture that is
/// replaced may end after the next has begun.
///
/// A program whose windows are all covered may be woken only every 16 ms on
/// Windows 11, whatever it asked for, and be given the slow cores
/// (`SetProcessInformation` and "Quality of Service" on learn.microsoft.com).
/// Behind a game that is what Omoio is: a wait of 1 ms took 13 on one PC. A
/// Windows that doesn't know one of the two turns the call down.
fn stay_quick(on: bool) {
    static WANTED: Mutex<u32> = Mutex::new(0);
    let mut wanted = WANTED.lock().unwrap_or_else(PoisonError::into_inner);
    *wanted = if on { *wanted + 1 } else { wanted.saturating_sub(1) };
    let state = PROCESS_POWER_THROTTLING_STATE {
        Version: PROCESS_POWER_THROTTLING_CURRENT_VERSION,
        ControlMask: if *wanted > 0 { PROCESS_POWER_THROTTLING_EXECUTION_SPEED | PROCESS_POWER_THROTTLING_IGNORE_TIMER_RESOLUTION } else { 0 },
        StateMask: 0,
    };
    let _ = unsafe { SetProcessInformation(GetCurrentProcess(), ProcessPowerThrottling, (&raw const state).cast(), size_of_val(&state) as u32) };
}

/// Whether `window` is one of process `pid`'s. A window that has closed is
/// nobody's, and its number may be another's later.
fn belongs(window: isize, pid: u32) -> bool {
    let mut owner = 0;
    unsafe { GetWindowThreadProcessId(HWND(window as *mut _), Some(&mut owner)) };
    owner != 0 && owner == pid
}

/// Whether `window` is minimised, or hidden as the game's is behind Big
/// Picture.
fn away(window: isize) -> bool {
    let window = HWND(window as *mut _);
    unsafe { IsIconic(window).as_bool() || !IsWindowVisible(window).as_bool() }
}

/// What wakes the thread. The number is which encoder said it, since one that
/// was replaced may still have something to say.
enum Wake {
    Frame,
    Closed,
    Ready(u32),
    Made(u32),
    Failed(u32),
}

/// Where an encoder's pictures and words go.
#[derive(Clone)]
struct Links {
    setting: Arc<Mutex<Setting>>,
    out: Arc<dyn Out>,
    wake: Sender<Wake>,
    /// The bytes of the pictures the encoders gave since the last tally.
    made: Arc<AtomicU64>,
}

impl Links {
    fn setting(&self) -> Setting {
        *self.setting.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Starts an encoder whose pictures go straight to `out`, from the thread
    /// that has them.
    fn start(&self, maker: &Maker, turn: u32) -> Option<Encoder> {
        let links = self.clone();
        let tell = move |told| {
            let _ = links.wake.send(match told {
                Told::Ready => Wake::Ready(turn),
                Told::Failed => Wake::Failed(turn),
                Told::Picture { bytes, at_us, key } => {
                    links.made.fetch_add(bytes.len() as u64, Ordering::Relaxed);
                    links.out.video(Encoded { bytes, at_us, key, k: links.setting().k });
                    Wake::Made(turn)
                }
            });
        };
        let setting = self.setting();
        maker.start(shape(setting, maker.card), setting.video_kbps, Arc::new(tell)).ok()
    }
}

struct Work {
    window: isize,
    pid: u32,
    links: Links,
    woken: Receiver<Wake>,
    grab: Grab,
    /// When capture was last begun anew, and how often in a row.
    begun: Instant,
    failures: u32,
    fresh: Fresh,
    /// Since when the pictures are counted, and how many the encoder was given.
    counted: Instant,
    given: u32,
    makers: std::vec::IntoIter<Maker>,
    maker: Maker,
    /// `None` only while another is started.
    encoder: Option<Encoder>,
    /// Which encoder this is, counted from the first.
    turn: u32,
    encoder_began: Instant,
    /// How many pictures it takes now.
    ready: usize,
    /// Since when it has had pictures without giving one back.
    owing: Option<Instant>,
    /// Since when it has said nothing and been given nothing. Later than now
    /// for one that has only just begun, which may take longer.
    silent: Instant,
    waiting: Option<Shot>,
    last: Option<Last>,
    /// The time the last picture went out with. The next has a later one.
    sent_us: u64,
    /// When the waiting picture came.
    came: Instant,
    pace: Pace,
    whole_at: Option<Instant>,
    whole_wanted: bool,
    view: Option<View>,
}

/// Keeps a game that draws more pictures than are sent to those that are.
struct Pace {
    /// When the next picture is due.
    due: Instant,
}

impl Pace {
    /// From when on a picture that came at `came` may go. It may go a whole
    /// picture early, since a game's don't come quite evenly and waiting makes
    /// them older. One that came too early even for that waits for longer: the
    /// next is then likely to come first and go in its place, with no wait at
    /// all. But one that was too early by a hair waits only for that, or of a
    /// game that draws twice as many as are sent now this and now the next
    /// would go, and the picture would stutter.
    fn from(&self, came: Instant, each: Duration) -> Instant {
        let early = self.due.checked_sub(each).unwrap_or(self.due);
        if came + each / 8 >= early { early } else { early + each / 2 }
    }

    /// Counted on from when this one was due, so that one that is late doesn't
    /// have those after it wait.
    fn went(&mut self, now: Instant, each: Duration) {
        self.due = (self.due + each).max(now);
    }
}

/// How long one picture lasts.
fn each(shape: Shape) -> Duration {
    Duration::from_secs(1) / shape.fps.max(1)
}

/// The picture that went last.
struct Last {
    shot: Shot,
    picture: Nv12,
    given: Instant,
}

impl Work {
    fn new(
        makers: Vec<Maker>,
        window: isize,
        pid: u32,
        setting: Arc<Mutex<Setting>>,
        out: Arc<dyn Out>,
    ) -> Result<Work, Trouble> {
        let (wake, woken) = channel();
        let grab = Grab::start(window, wake.clone()).map_err(|_| Trouble::NoCapture)?;
        let links = Links { setting, out, wake, made: Arc::default() };
        let had_card = makers.iter().any(|maker| maker.card);
        let mut makers = makers.into_iter();
        let (maker, encoder) = makers
            .find_map(|maker| links.start(&maker, 0).map(|encoder| (maker, encoder)))
            .ok_or(if had_card { Trouble::EncoderBusy } else { Trouble::NoEncoder })?;
        let now = Instant::now();
        let mut work = Work {
            window,
            pid,
            links,
            woken,
            grab,
            begun: now,
            failures: 0,
            fresh: Fresh::new(now),
            counted: now,
            given: 0,
            makers,
            maker,
            encoder: Some(encoder),
            turn: 0,
            encoder_began: now,
            ready: 0,
            owing: None,
            silent: now + (STARTS - HUNG),
            waiting: None,
            last: None,
            sent_us: 0,
            came: now,
            pace: Pace { due: now },
            whole_at: None,
            whole_wanted: false,
            view: None,
        };
        crate::omoio_log::line(&format!("a friend's picture: begins with {}", encoder_name(&work.maker)));
        work.look()?;
        Ok(work)
    }

    fn go_on(&mut self, stop: &AtomicBool) {
        while !stop.load(Ordering::Relaxed) {
            if let Err(trouble) = self.step() {
                ended(trouble);
                self.tell(View::Ended(trouble));
                return;
            }
        }
    }

    /// Waits for something to happen and does what it asks for.
    fn step(&mut self) -> Result<(), Trouble> {
        // Also wakes for what nothing tells of: the friend asking for a whole
        // picture, the window being minimised, and the thread being stopped.
        let mut wait = Duration::from_millis(20);
        if self.ready > 0 && self.waiting.is_some() {
            let each = each(shape(self.links.setting(), self.maker.card));
            wait = wait.min(self.pace.from(self.came, each).saturating_duration_since(Instant::now()));
        }
        let wake = self.woken.recv_timeout(wait).ok();
        self.hear(wake)?;
        if self.counted.elapsed() >= TALLY {
            self.tally();
        }
        while has_hung(Instant::now(), self.owing, self.ready == 0 && (self.waiting.is_some() || self.last.is_some()), self.silent) {
            // What it said may wait behind something else when this thread was
            // held up.
            match self.woken.try_recv() {
                Ok(wake) => self.hear(Some(wake))?,
                Err(_) => self.start_encoder(Change::Hung)?,
            }
        }
        self.feed()
    }

    /// Hears what woke the thread, or with `None` that nothing did.
    fn hear(&mut self, wake: Option<Wake>) -> Result<(), Trouble> {
        match wake {
            Some(Wake::Frame) => match self.grab.newest() {
                Ok(Some(newest)) => {
                    (self.waiting, self.came) = (Some(newest), Instant::now());
                    if let Some(long) = self.fresh.came(Instant::now()) {
                        crate::omoio_log::line(&format!("a friend's picture: Windows gives new pictures again, after {} s without", long.as_secs()));
                    }
                }
                Ok(None) => {}
                Err(why) => {
                    failed("the next picture")(why);
                    self.begin_again()?
                }
            },
            Some(Wake::Closed) => return Err(Trouble::GameClosed),
            Some(Wake::Ready(turn)) if turn == self.turn => (self.ready, self.silent) = (self.ready + 1, Instant::now()),
            Some(Wake::Made(turn)) if turn == self.turn => (self.owing, self.silent) = (None, Instant::now()),
            Some(Wake::Failed(turn)) if turn == self.turn => self.start_encoder(Change::Failed)?,
            Some(Wake::Ready(_) | Wake::Made(_) | Wake::Failed(_)) => {}
            None => self.look()?,
        }
        Ok(())
    }

    /// Sees whether the window is still the game's, and whether it is shown.
    fn look(&mut self) -> Result<(), Trouble> {
        if !belongs(self.window, self.pid) {
            return Err(Trouble::GameClosed);
        }
        let hidden = away(self.window);
        if hidden {
            self.fresh.came(Instant::now());
        } else if let Some(long) = self.fresh.stands(Instant::now()) {
            let about = format!("{}, {}", place_of(self.window), self.grab.card());
            crate::omoio_log::line(&format!("a friend's picture: no new one from Windows for {} s, {about}", long.as_secs()));
        }
        self.tell(match self.maker.card {
            _ if hidden => View::Hidden,
            true => View::Sent,
            false => View::Slow,
        });
        Ok(())
    }

    /// Writes how many pictures there were since the last time, which tells a
    /// PC that is too slow from a line that is.
    fn tally(&mut self) {
        let took = self.counted.elapsed();
        let Some(encoder) = self.encoder.as_ref().filter(|_| took >= TALLY_LEAST) else { return };
        let tally = Tally {
            took,
            captured: std::mem::take(&mut self.grab.came),
            given: std::mem::take(&mut self.given),
            bytes: self.links.made.swap(0, Ordering::Relaxed),
            asked_kbps: self.links.setting().video_kbps,
            height: encoder.shape().height,
        };
        self.counted = Instant::now();
        crate::omoio_log::line(&format!("a friend's picture: {}", tally.words()));
    }

    fn tell(&mut self, view: View) {
        if self.view != Some(view) {
            self.view = Some(view);
            self.links.out.view(view);
        }
    }

    /// Gives the encoder the next picture, if it is time, it takes one and
    /// there is one to give.
    fn feed(&mut self) -> Result<(), Trouble> {
        self.whole_wanted |= self.links.out.wants_whole();
        let now = Instant::now();
        let whole = self.whole_wanted && self.whole_at.is_none_or(|at| now - at >= WHOLE);
        let again = self.last.as_ref().is_some_and(|last| whole || now - last.given >= STILL);
        if self.ready == 0 || self.waiting.is_none() && !again {
            return Ok(());
        }
        let setting = self.links.setting();
        let shape = shape(setting, self.maker.card);
        if now < self.pace.from(self.came, each(shape)) {
            return Ok(());
        }
        let Some(encoder) = self.encoder.as_mut().filter(|encoder| encoder.shape() == shape) else {
            return self.start_encoder(Change::Shape);
        };
        encoder.rate(setting.video_kbps);

        let (next, at_us) = match self.waiting.take() {
            Some(shot) => match self.grab.read(&shot, shape) {
                Ok(picture) => (Last { picture, given: now, shot }, None),
                Err(why) => {
                    failed("turning a picture for the video")(why);
                    return self.begin_again();
                }
            },
            // The window stands still, so its last picture is still right.
            None => match self.last.take() {
                Some(last) => {
                    let later = (now - last.given).as_micros() as u64;
                    (Last { given: now, ..last }, Some(self.sent_us + later))
                }
                None => return Ok(()),
            },
        };
        // A picture can have been captured a little before one shown again.
        self.sent_us = at_us.unwrap_or(next.shot.at_us).max(self.sent_us + 1);
        let given = encoder.give(&next.picture, self.sent_us, whole);
        self.last = Some(next);
        if given.is_err() {
            return self.start_encoder(Change::Failed);
        }
        self.given += 1;
        (self.ready, self.silent) = (self.ready - 1, now);
        self.owing.get_or_insert(now);
        self.pace.went(now, each(shape));
        if whole {
            self.whole_at = Some(now);
            self.whole_wanted = false;
        }
        Ok(())
    }

    /// Starts capture anew after the graphics card dropped it, as it does when
    /// its driver is updated or has crashed.
    fn begin_again(&mut self) -> Result<(), Trouble> {
        self.failures = if self.begun.elapsed() > WORKED { 0 } else { self.failures };
        (self.waiting, self.last) = (None, None);
        while self.failures < 5 {
            self.failures += 1;
            // The driver needs a moment before it takes anyone back.
            std::thread::sleep(Duration::from_millis(200));
            if !belongs(self.window, self.pid) {
                return Err(Trouble::GameClosed);
            }
            self.begun = Instant::now();
            if let Ok(grab) = Grab::start(self.window, self.links.wake.clone()) {
                self.grab = grab;
                return Ok(());
            }
        }
        Err(Trouble::NoCapture)
    }

    /// Starts this encoder anew, or the next one when this one may not be or
    /// won't start.
    fn start_encoder(&mut self, why: Change) -> Result<(), Trouble> {
        // What was counted is the old one's, and of the old size.
        self.tally();
        let (worked, before) = (self.encoder_began.elapsed(), encoder_name(&self.maker));
        let log = |then: &str| crate::omoio_log::line(&format!("a friend's picture: {before} {then}, {why:?} after {} s", worked.as_secs()));
        // The one before it has to be gone: both would be the same one.
        let finished = match self.encoder.take() {
            Some(encoder) if why == Change::Hung => {
                self.links.out.hung(self.pid, &self.maker.name);
                encoder.leave();
                false
            }
            Some(encoder) => encoder.end(HUNG),
            None => true,
        };
        self.turn += 1;
        self.encoder = if same_again(why, worked, finished) { self.links.start(&self.maker, self.turn) } else { None };
        if self.encoder.is_some() {
            log("started again");
        }
        while self.encoder.is_none() {
            let Some(next) = self.makers.next() else {
                log("stopped and no other is left");
                return Err(Trouble::NoEncoder);
            };
            self.maker = next;
            self.encoder = self.links.start(&self.maker, self.turn);
            log(&format!("gave way to {}{}", encoder_name(&self.maker), if self.encoder.is_some() { "" } else { ", which didn't start" }));
        }
        let now = Instant::now();
        (self.ready, self.owing, self.silent, self.encoder_began) = (0, None, now + (STARTS - HUNG), now);
        // Its first picture is a whole one. A window that stands still gives
        // no other, so what was last seen of it goes again.
        self.whole_at = Some(now);
        self.waiting = self.waiting.take().or(self.last.take().map(|last| last.shot));
        self.look()
    }
}

/// What there was of the picture in some time, for the log.
struct Tally {
    took: Duration,
    /// How many new pictures Windows gave, and how many went to the encoder,
    /// with those that were shown again.
    captured: u32,
    given: u32,
    bytes: u64,
    /// What the encoder is to use now.
    asked_kbps: u32,
    height: u32,
}

impl Tally {
    fn words(&self) -> String {
        let secs = self.took.as_secs_f64();
        format!(
            "{:.0} s with {:.0} new pictures a second, {:.0} to the encoder, {:.0} kbit/s from it of {} asked, {} lines",
            secs,
            f64::from(self.captured) / secs,
            f64::from(self.given) / secs,
            self.bytes as f64 * 8.0 / 1000.0 / secs,
            self.asked_kbps,
            self.height
        )
    }
}

/// Every end but the one that was asked for is in the log, with why.
fn ended(trouble: Trouble) {
    crate::omoio_log::line(&format!("a friend's picture: ended, {trouble:?}"));
}

/// Where `window` is on its screen, for the log. A graphics card may give the
/// screen itself to a window that fits it exactly (`covering` in session.rs).
fn place_of(window: isize) -> String {
    let window = HWND(window as *mut _);
    let mut at = RECT::default();
    let mut about = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
    let front = unsafe {
        let _ = GetWindowRect(window, &mut at);
        let _ = GetMonitorInfoW(MonitorFromWindow(window, MONITOR_DEFAULTTONEAREST), &mut about);
        GetForegroundWindow() == window
    };
    place_words(at, about.rcMonitor, front)
}

fn place_words(at: RECT, screen: RECT, front: bool) -> String {
    let size = |of: RECT| format!("{}x{}", of.right - of.left, of.bottom - of.top);
    let full = at.left <= screen.left && at.top <= screen.top && at.right >= screen.right && at.bottom >= screen.bottom;
    format!(
        "window {} at {},{}, screen {}, {}full screen, {}in front",
        size(at),
        at.left - screen.left,
        at.top - screen.top,
        size(screen),
        if full { "" } else { "not " },
        if front { "" } else { "not " }
    )
}

/// What the log calls an encoder. A PC with two graphics cards has one of each.
fn encoder_name(maker: &Maker) -> String {
    format!("{} encoder ({})", if maker.card { "a graphics card's" } else { "Windows' own" }, maker.name)
}

fn shape(setting: Setting, card: bool) -> Shape {
    let (width, height) = if setting.height >= 720 { (1280, 720) } else { (960, 540) };
    Shape { width, height, fps: if card { setting.fps } else { setting.fps.min(FPS_WITHOUT_CARD) } }
}

/// A picture of the window, still on the graphics card.
struct Shot {
    frame: Direct3D11CaptureFrame,
    /// What of it is inside the window's frame. Found out as it comes, since
    /// a window that is minimised later has no inside.
    part: RECT,
    /// When Windows drew it, in microseconds by the performance counter.
    at_us: u64,
}

impl Drop for Shot {
    /// Windows has only a few to draw on, and waits for them to come back.
    fn drop(&mut self) {
        let _ = self.frame.Close();
    }
}

/// The capture of one window.
struct Grab {
    window: isize,
    device: ID3D11Device,
    context: ID3D11DeviceContext,
    for_capture: IDirect3DDevice,
    pool: Direct3D11CaptureFramePool,
    session: GraphicsCaptureSession,
    _item: GraphicsCaptureItem,
    /// The size of the pictures the pool makes.
    size: SizeInt32,
    turner: Option<Turner>,
    /// How many pictures came since the last tally.
    came: u32,
}

const FORMAT: DirectXPixelFormat = DirectXPixelFormat::B8G8R8A8UIntNormalized;

/// One is being drawn, one waits, one was sent last, and one is to spare.
const POOL: i32 = 4;

type Made<T> = windows::core::Result<T>;

/// Writes down which step of a capture Windows turned down, and with what.
fn failed(step: &'static str) -> impl FnOnce(Error) -> Error {
    move |why| {
        crate::omoio_log::line(&format!("a friend's picture: {step} failed: {why}"));
        why
    }
}

/// `window` as something to capture.
///
/// Windows Server 2022, close to Windows 10, and Server 2025 turn down a window
/// that another owns with E_INVALIDARG, and Omoio owns the game's
/// (`overlay::attach`). Not one marked for the taskbar, and it is only looked
/// at in this call: the pictures go on once the mark is gone again.
fn capturable(window: isize) -> Made<GraphicsCaptureItem> {
    let window = HWND(window as *mut _);
    let windows = factory::<GraphicsCaptureItem, IGraphicsCaptureItemInterop>()?;
    let ask = || unsafe { windows.CreateForWindow(window) };
    ask().or_else(|_| unsafe {
        let style = GetWindowLongPtrW(window, GWL_EXSTYLE);
        SetWindowLongPtrW(window, GWL_EXSTYLE, style | WS_EX_APPWINDOW.0 as isize);
        let item = ask();
        SetWindowLongPtrW(window, GWL_EXSTYLE, style);
        item
    })
}

impl Grab {
    fn start(window: isize, wake: Sender<Wake>) -> Made<Grab> {
        if !GraphicsCaptureSession::IsSupported().map_err(failed("asking for capture"))? {
            return Err(failed("finding capture in this Windows")(E_FAIL.into()));
        }
        // The size of a window is otherwise told as it would be on a screen
        // at 100%, and its picture isn't that size.
        unsafe { SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
        let (mut device, mut context) = (None, None);
        unsafe {
            D3D11CreateDevice(
                None,
                D3D_DRIVER_TYPE_HARDWARE,
                Default::default(),
                D3D11_CREATE_DEVICE_BGRA_SUPPORT | D3D11_CREATE_DEVICE_VIDEO_SUPPORT,
                None,
                D3D11_SDK_VERSION,
                Some(&mut device),
                None,
                Some(&mut context),
            )
            .map_err(failed("opening the graphics card"))?
        };
        let (device, context): (ID3D11Device, ID3D11DeviceContext) = (device.ok_or(E_FAIL)?, context.ok_or(E_FAIL)?);
        // Capture draws into its pictures from a thread of its own.
        let threads: ID3D11Multithread = device.cast().map_err(failed("sharing the graphics card between threads"))?;
        let _ = unsafe { threads.SetMultithreadProtected(true) };
        let for_capture: IDirect3DDevice = device
            .cast::<IDXGIDevice>()
            .and_then(|card| unsafe { CreateDirect3D11DeviceFromDXGIDevice(&card) }?.cast())
            .map_err(failed("lending the graphics card"))?;

        let item = capturable(window).map_err(failed("asking for the game's window"))?;
        let mut size = item.Size().map_err(failed("asking for the window's size"))?;
        // Windows can say 0 by 0 of a window it has yet to draw, which is no
        // size for a picture. `newest` puts right what is off in this one.
        if size.Width < 1 || size.Height < 1 {
            let mut whole = RECT::default();
            let _ = unsafe { GetWindowRect(HWND(window as *mut _), &mut whole) };
            size = SizeInt32 { Width: (whole.right - whole.left).max(1), Height: (whole.bottom - whole.top).max(1) };
        }
        let pool = Direct3D11CaptureFramePool::CreateFreeThreaded(&for_capture, FORMAT, POOL, size).map_err(failed("making room for pictures"))?;
        let frame = Mutex::new(wake.clone());
        pool.FrameArrived(&TypedEventHandler::new(move |_, _| {
            let _ = frame.lock().unwrap_or_else(PoisonError::into_inner).send(Wake::Frame);
            Ok(())
        }))
        .map_err(failed("waiting for pictures"))?;
        let closed = Mutex::new(wake);
        item.Closed(&TypedEventHandler::new(move |_, _| {
            let _ = closed.lock().unwrap_or_else(PoisonError::into_inner).send(Wake::Closed);
            Ok(())
        }))
        .map_err(failed("waiting for the window to close"))?;

        let session = pool.CreateCaptureSession(&item).map_err(failed("making the capture"))?;
        // Each fails on a Windows older than it is, which captures all the
        // same: with the mouse pointer in the picture before Windows 10 2004,
        // with a yellow border around the game before Windows 11, and later
        // without some pictures of a game at 60 a second.
        let _ = session.SetIsCursorCaptureEnabled(false);
        let _ = session.SetIsBorderRequired(false);
        let _ = session.SetMinUpdateInterval(TimeSpan { Duration: 10_000 });
        session.StartCapture().map_err(failed("starting the capture"))?;
        Ok(Grab { window, device, context, for_capture, pool, session, _item: item, size, turner: None, came: 0 })
    }

    /// What the graphics card it is captured with is called, for the log.
    fn card(&self) -> String {
        let about = self.device.cast::<IDXGIDevice>().and_then(|card| unsafe { card.GetAdapter()?.GetDesc() });
        about.map_or_else(
            |why| format!("a graphics card that doesn't say its name: {why}"),
            |about| String::from_utf16_lossy(&about.Description).trim_end_matches('\0').into(),
        )
    }

    /// The newest picture since the last call. The ones before it are let go.
    /// While the window is minimised they all are: what is drawn then is a
    /// title bar.
    fn newest(&mut self) -> Made<Option<Shot>> {
        let mut newest = None;
        while let Ok(frame) = self.pool.TryGetNextFrame() {
            let at_us = frame.SystemRelativeTime()?.Duration as u64 / 10;
            self.came += 1;
            newest = Some(Shot { frame, part: RECT::default(), at_us });
        }
        if let Some(shot) = &mut newest {
            let content = shot.frame.ContentSize()?;
            let drawn = (self.size.Width.min(content.Width), self.size.Height.min(content.Height));
            shot.part = inside(self.window, drawn);
            // The window has another size now. What doesn't fit in this
            // picture is missing from it, and there from the next.
            if content != self.size && content.Width > 0 && content.Height > 0 {
                self.pool.Recreate(&self.for_capture, FORMAT, POOL, content)?;
                self.size = content;
            }
        }
        // Last, since a window that is minimised while the above looks at it
        // has no inside any more.
        if away(self.window) {
            newest = None;
        }
        // A graphics card that was reset gives no error here, only nothing.
        unsafe { self.device.GetDeviceRemovedReason()? };
        Ok(newest)
    }

    /// `shot` as a picture of `shape`, with the inside of the window in the
    /// middle.
    fn read(&mut self, shot: &Shot, shape: Shape) -> Made<Nv12> {
        let texture: ID3D11Texture2D =
            unsafe { shot.frame.Surface()?.cast::<IDirect3DDxgiInterfaceAccess>()?.GetInterface()? };
        let mut about = D3D11_TEXTURE2D_DESC::default();
        unsafe { texture.GetDesc(&mut about) };
        let turner = match self.turner.take() {
            Some(turner) if turner.fits((about.Width, about.Height), shape) => turner,
            _ => Turner::new(&self.device, &self.context, (about.Width, about.Height), shape)?,
        };
        let picture = turner.turn(&self.context, &texture, shot.part);
        self.turner = Some(turner);
        picture
    }
}

impl Drop for Grab {
    /// Closes it on a thread of its own. When the window's program has only
    /// just ended Windows sometimes never comes back from this, and this thread
    /// has to end all the same.
    fn drop(&mut self) {
        let (session, pool, item) = (self.session.clone(), self.pool.clone(), self._item.clone());
        let (end, ended) = channel::<()>();
        std::thread::spawn(move || {
            let _end = end;
            let _ = session.Close();
            let _ = pool.Close();
            // Letting go of them may wait for the same thing.
            drop((session, pool, item));
        });
        let _ = ended.recv_timeout(CLOSES);
    }
}

/// The part of a window's picture, `drawn` large, that is inside its frame:
/// not its title bar or menu.
fn inside(window: isize, drawn: (i32, i32)) -> RECT {
    let window = HWND(window as *mut _);
    let (mut frame, mut client, mut corner) = (RECT::default(), RECT::default(), POINT::default());
    let known = unsafe {
        DwmGetWindowAttribute(
            window,
            DWMWA_EXTENDED_FRAME_BOUNDS,
            &mut frame as *mut RECT as *mut _,
            std::mem::size_of::<RECT>() as u32,
        )
        .is_ok()
            && GetClientRect(window, &mut client).is_ok()
            && ClientToScreen(window, &mut corner).as_bool()
    };
    let (left, top) = (corner.x - frame.left, corner.y - frame.top);
    cut(known.then_some(RECT { left, top, right: left + client.right, bottom: top + client.bottom }), drawn)
}

/// `part` of a picture `drawn` large, as far as it is in it. All of it when
/// `part` isn't, as for a window that has only just closed.
fn cut(part: Option<RECT>, drawn: (i32, i32)) -> RECT {
    let all = RECT { left: 0, top: 0, right: drawn.0, bottom: drawn.1 };
    let Some(part) = part else { return all };
    let cut = RECT {
        left: part.left.max(0),
        top: part.top.max(0),
        right: part.right.min(all.right),
        bottom: part.bottom.min(all.bottom),
    };
    if cut.right - cut.left < 16 || cut.bottom - cut.top < 16 {
        all
    } else {
        cut
    }
}

/// Where a picture of `from` goes in one of `shape`: in the middle, as large
/// as it fits, in its own shape.
fn fit(from: RECT, shape: Shape) -> RECT {
    let (width, height) = (i64::from(from.right - from.left).max(1), i64::from(from.bottom - from.top).max(1));
    let (all_width, all_height) = (i64::from(shape.width), i64::from(shape.height));
    // Two pixels share a colour both ways, so an edge between them would mix
    // the picture with the bar.
    let even = |value: i64| (value / 2 * 2).max(2);
    let (width, height) = if width * all_height >= height * all_width {
        (all_width, even(height * all_width / width))
    } else {
        (even(width * all_height / height), all_height)
    };
    let (left, top) = ((all_width - width) / 4 * 2, (all_height - height) / 4 * 2);
    RECT { left: left as i32, top: top as i32, right: (left + width) as i32, bottom: (top + height) as i32 }
}

/// Shrinks a picture and turns its colours on the graphics card, with the
/// part of it that is made for video.
struct Turner {
    from: (u32, u32),
    shape: Shape,
    device: ID3D11VideoDevice,
    context: ID3D11VideoContext,
    list: ID3D11VideoProcessorEnumerator,
    processor: ID3D11VideoProcessor,
    turned: ID3D11Texture2D,
    into: ID3D11VideoProcessorOutputView,
    /// Where the processor can read it.
    readable: ID3D11Texture2D,
}

impl Turner {
    fn new(device: &ID3D11Device, context: &ID3D11DeviceContext, from: (u32, u32), shape: Shape) -> Made<Turner> {
        let rate = DXGI_RATIONAL { Numerator: shape.fps, Denominator: 1 };
        let about = D3D11_VIDEO_PROCESSOR_CONTENT_DESC {
            InputFrameFormat: D3D11_VIDEO_FRAME_FORMAT_PROGRESSIVE,
            InputFrameRate: rate,
            InputWidth: from.0,
            InputHeight: from.1,
            OutputFrameRate: rate,
            OutputWidth: shape.width,
            OutputHeight: shape.height,
            Usage: D3D11_VIDEO_USAGE_PLAYBACK_NORMAL,
        };
        let texture = |usage, bind: u32, read: u32| -> Made<ID3D11Texture2D> {
            let about = D3D11_TEXTURE2D_DESC {
                Width: shape.width,
                Height: shape.height,
                MipLevels: 1,
                ArraySize: 1,
                Format: DXGI_FORMAT_NV12,
                SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                Usage: usage,
                BindFlags: bind,
                CPUAccessFlags: read,
                MiscFlags: 0,
            };
            let mut made = None;
            unsafe { device.CreateTexture2D(&about, None, Some(&mut made))? };
            made.ok_or(E_FAIL.into())
        };
        let turned = texture(D3D11_USAGE_DEFAULT, D3D11_BIND_RENDER_TARGET.0 as u32, 0)?;
        let readable = texture(D3D11_USAGE_STAGING, 0, D3D11_CPU_ACCESS_READ.0 as u32)?;
        let (device, context): (ID3D11VideoDevice, ID3D11VideoContext) = (device.cast()?, context.cast()?);
        unsafe {
            let list = device.CreateVideoProcessorEnumerator(&about)?;
            let processor = device.CreateVideoProcessor(&list, 0)?;
            let mut into = None;
            let view = D3D11_VIDEO_PROCESSOR_OUTPUT_VIEW_DESC {
                ViewDimension: D3D11_VPOV_DIMENSION_TEXTURE2D,
                Anonymous: D3D11_VIDEO_PROCESSOR_OUTPUT_VIEW_DESC_0 { Texture2D: D3D11_TEX2D_VPOV { MipSlice: 0 } },
            };
            device.CreateVideoProcessorOutputView(&turned, &list, &view, Some(&mut into))?;

            // The window has a screen's colours, from 0 to 255. The video has
            // HD television's, from 16 to 235: bit 2 is which, bit 4 the range.
            context.VideoProcessorSetStreamColorSpace(&processor, 0, &D3D11_VIDEO_PROCESSOR_COLOR_SPACE { _bitfield: 2 << 4 });
            context.VideoProcessorSetOutputColorSpace(
                &processor,
                &D3D11_VIDEO_PROCESSOR_COLOR_SPACE { _bitfield: 1 << 2 | 1 << 4 },
            );
            // No sharpening or smoothing of the driver's own.
            context.VideoProcessorSetStreamAutoProcessingMode(&processor, 0, false);
            let black = D3D11_VIDEO_COLOR {
                Anonymous: D3D11_VIDEO_COLOR_0 { RGBA: D3D11_VIDEO_COLOR_RGBA { R: 0.0, G: 0.0, B: 0.0, A: 1.0 } },
            };
            context.VideoProcessorSetOutputBackgroundColor(&processor, false, &black);
            Ok(Turner { from, shape, device, context, list, processor, turned, into: into.ok_or(E_FAIL)?, readable })
        }
    }

    fn fits(&self, from: (u32, u32), shape: Shape) -> bool {
        self.from == from && self.shape == shape
    }

    /// `part` of `texture`, in the middle of a picture of this shape.
    fn turn(&self, context: &ID3D11DeviceContext, texture: &ID3D11Texture2D, part: RECT) -> Made<Nv12> {
        unsafe {
            let mut view = None;
            let about = D3D11_VIDEO_PROCESSOR_INPUT_VIEW_DESC {
                FourCC: 0,
                ViewDimension: D3D11_VPIV_DIMENSION_TEXTURE2D,
                Anonymous: D3D11_VIDEO_PROCESSOR_INPUT_VIEW_DESC_0 { Texture2D: D3D11_TEX2D_VPIV { MipSlice: 0, ArraySlice: 0 } },
            };
            self.device.CreateVideoProcessorInputView(texture, &self.list, &about, Some(&mut view))?;
            self.context.VideoProcessorSetStreamSourceRect(&self.processor, 0, true, Some(&part));
            self.context.VideoProcessorSetStreamDestRect(&self.processor, 0, true, Some(&fit(part, self.shape)));
            let mut stream = D3D11_VIDEO_PROCESSOR_STREAM {
                Enable: true.into(),
                pInputSurface: std::mem::ManuallyDrop::new(view),
                ..Default::default()
            };
            let turned = self.context.VideoProcessorBlt(&self.processor, &self.into, 0, std::slice::from_ref(&stream));
            std::mem::ManuallyDrop::drop(&mut stream.pInputSurface);
            turned?;

            context.CopyResource(&self.readable, &self.turned);
            let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
            context.Map(&self.readable, 0, D3D11_MAP_READ, 0, Some(&mut mapped))?;
            let (width, pitch) = (self.shape.width as usize, mapped.RowPitch as usize);
            let rows = self.shape.height as usize * 3 / 2;
            // SAFETY: a mapped NV12 texture has its rows of colour straight
            // after its rows of brightness, all `pitch` apart.
            let bytes = std::slice::from_raw_parts(mapped.pData as *const u8, pitch * rows);
            let picture = Nv12::new(self.shape, |into| {
                for (row, from) in into.chunks_exact_mut(width).zip(bytes.chunks_exact(pitch)) {
                    row.copy_from_slice(from.get(..width).unwrap_or_default());
                }
            });
            context.Unmap(&self.readable, 0);
            picture
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]
mod tests {
    use super::*;
    use scene::{Look, Scene, PATCH, PATCHES, PATCHES_AT};
    use std::sync::atomic::AtomicUsize;
    use windows::core::w;
    use windows::Win32::Foundation::{COLORREF, LPARAM, WPARAM};
    use windows::Win32::Graphics::Gdi::CreateSolidBrush;
    use windows::Win32::UI::WindowsAndMessaging::*;

    #[path = "../../../../examples/coop_try/scene.rs"]
    mod scene;

    const LOOK: Look = Look { at: (40, 40), size: (1280, 720), framed: true, sharp: true, fps: 60 };
    const SHAPE: Shape = Shape { width: 1280, height: 720, fps: 60 };

    fn rect(left: i32, top: i32, right: i32, bottom: i32) -> RECT {
        RECT { left, top, right, bottom }
    }

    #[test]
    fn a_window_of_another_shape_goes_in_the_middle_with_bars() {
        let of = |width, height| fit(rect(0, 0, width, height), SHAPE);
        assert_eq!(of(1280, 720), rect(0, 0, 1280, 720));
        assert_eq!(of(3840, 2160), rect(0, 0, 1280, 720));
        assert_eq!(of(1024, 768), rect(160, 0, 1120, 720), "bars at the sides");
        assert_eq!(of(2196, 1464), rect(100, 0, 1180, 720));
        assert_eq!(of(2560, 1080), rect(0, 90, 1280, 630), "bars above and below");
        for (width, height) in [(1, 5000), (5000, 1), (1279, 721), (333, 777)] {
            let at = of(width, height);
            assert!(at.left >= 0 && at.top >= 0 && at.right <= 1280 && at.bottom <= 720 && at.right > at.left && at.bottom > at.top);
            assert_eq!((at.left % 2, at.top % 2, at.right % 2, at.bottom % 2), (0, 0, 0, 0));
        }
    }

    #[test]
    fn the_frame_of_a_window_is_cut_off() {
        assert_eq!(cut(Some(rect(1, 31, 1281, 751)), (1282, 752)), rect(1, 31, 1281, 751));
        assert_eq!(cut(Some(rect(-8, 0, 2000, 900)), (1920, 800)), rect(0, 0, 1920, 800), "never more than was drawn");
        assert_eq!(cut(Some(rect(-32000, -32000, -31000, -31000)), (640, 480)), rect(0, 0, 640, 480), "nowhere in it");
        assert_eq!(cut(None, (640, 480)), rect(0, 0, 640, 480));
    }

    #[test]
    fn an_encoder_that_hung_is_never_started_again() {
        let long = WORKED * 10;
        for why in [Change::Failed, Change::Hung, Change::Shape] {
            assert!(!same_again(why, long, false), "{why:?}, and left with a picture in it");
        }
        assert!(!same_again(Change::Hung, long, true));
        assert!(same_again(Change::Failed, long, true), "one that worked for long gets another try");
        assert!(!same_again(Change::Failed, WORKED / 2, true));
        assert!(same_again(Change::Shape, Duration::ZERO, true));
    }

    #[test]
    fn an_encoder_has_hung_when_it_gives_or_takes_nothing_for_long() {
        let began = Instant::now();
        let at = |ms| began + Duration::from_millis(ms);
        assert!(!has_hung(at(2_000), Some(began), false, at(1_900)));
        assert!(has_hung(at(2_001), Some(began), false, at(1_900)), "it gives none back");
        // It gave one back, still has another and never asks again.
        assert!(!has_hung(at(2_000), None, true, began));
        assert!(has_hung(at(2_001), None, true, began), "it takes none");
        assert!(!has_hung(at(60_000), None, false, began), "there was nothing to give it");
        let new = began + (STARTS - HUNG);
        assert!(!has_hung(at(5_000), None, true, new) && has_hung(at(5_001), None, true, new), "a new one may take longer");
    }

    /// Ten seconds of a game that draws `drawn` pictures a second, with `sent`
    /// going out at most. `late` says how many us late a picture is, by which
    /// it is and by chance. Gives how many went a second, how long they waited,
    /// the mean and the most in ms, and the share that was drawn more than a
    /// quarter sooner or later after the one before than it should.
    fn paced(drawn: u64, sent: u32, late: impl Fn(u64, u64) -> u64) -> (f64, f64, f64, f64) {
        let (began, each) = (Instant::now(), Duration::from_secs(1) / sent);
        let mut chance = 7u64;
        let mut comes: Vec<_> = (0..drawn * 10)
            .map(|at| {
                chance = chance.wrapping_mul(1_664_525).wrapping_add(1_013_904_223) % (1 << 32);
                at * 1_000_000 / drawn + late(at, chance >> 16)
            })
            .collect();
        comes.sort();
        let mut comes = comes.into_iter().peekable();
        let (mut pace, mut waiting, mut waited, mut went) = (Pace { due: began }, None, Vec::new(), Vec::new());
        for us in (0..10_000_000).step_by(100) {
            while let Some(came) = comes.next_if(|at| *at <= us) {
                waiting = Some(came);
            }
            let now = began + Duration::from_micros(us);
            if let Some(came) = waiting.take_if(|came| now >= pace.from(began + Duration::from_micros(*came), each)) {
                waited.push((us - came) as f64 / 1_000.0);
                went.push(began + Duration::from_micros(came));
                pace.went(now, each);
            }
        }
        let uneven = went.windows(2).filter(|two| (two[1] - two[0]).abs_diff(each) > each / 4).count() as f64 / went.len() as f64;
        (waited.len() as f64 / 10.0, waited.iter().sum::<f64>() / waited.len() as f64, waited.iter().copied().fold(0.0, f64::max), uneven)
    }

    #[test]
    fn a_picture_waits_only_where_the_game_draws_more_than_are_sent() {
        // A third of them up to 6 ms late, and one a second very late.
        let late = |drawn: u64| move |at: u64, chance: u64| if at % drawn == 7 { 41_000 } else if at % 3 == 0 { chance % 6_000 } else { 0 };
        for (drawn, sent) in [(60, 60), (50, 60), (30, 60), (30, 30)] {
            let (went, mean, most, _) = paced(drawn, sent, late(drawn));
            assert!(went > drawn as f64 * 0.95, "{went} of {drawn}");
            assert!(mean < 0.1 && most < 6.0, "{drawn} drawn and {sent} sent: they waited {mean} ms, {most} at most");
        }
        for (drawn, sent) in [(120, 60), (144, 60), (75, 60), (60, 30)] {
            let (went, mean, ..) = paced(drawn, sent, late(drawn));
            assert!((f64::from(sent) * 0.95..=f64::from(sent) * 1.01).contains(&went), "{went} of {sent}");
            assert!(mean < 4.0, "{drawn} drawn and {sent} sent: they waited {mean} ms");
        }
    }

    #[test]
    fn every_other_picture_goes_evenly() {
        for (drawn, sent) in [(60, 30), (120, 60)] {
            // It stands still at first, so the next is due from when one of its
            // own came, and each that follows comes right about when it may go.
            let late = |at: u64, chance: u64| if at < 10 { (10 - at) * 1_000_000 / drawn + 1_000 } else { chance % 2_000 };
            let (went, mean, _, uneven) = paced(drawn, sent, late);
            assert!(went > f64::from(sent) * 0.95 && mean < 1.0, "{drawn} drawn and {sent} sent: {went} went and waited {mean} ms");
            assert!(uneven < 0.02, "{drawn} drawn and {sent} sent: {uneven} of them uneven");
        }
    }

    #[test]
    fn a_picture_that_stands_still_is_said_once_and_so_is_its_end() {
        let began = Instant::now();
        let at = |ms| began + Duration::from_millis(ms);
        let mut fresh = Fresh::new(began);
        assert_eq!(fresh.stands(at(2_999)), None);
        assert_eq!(fresh.came(at(2_999)), None, "that is nothing to say");
        assert_eq!(fresh.stands(at(5_998)), None, "counted from the last one");
        assert_eq!(fresh.stands(at(6_000)), Some(Duration::from_millis(3_001)));
        assert_eq!(fresh.stands(at(60_000)), None, "once");
        assert_eq!(fresh.came(at(9_000)), Some(Duration::from_millis(6_001)));
        assert_eq!(fresh.came(at(9_016)), None);
        // A menu that moves only now and then doesn't fill the log, but one
        // that stands still for good is said all the same.
        assert_eq!(fresh.stands(at(20_000)), None);
        assert_eq!(fresh.stands(at(36_000)), Some(Duration::from_millis(26_984)));
    }

    #[test]
    fn the_log_says_how_many_pictures_there_were() {
        let tally = Tally { took: Duration::from_secs(30), captured: 1_790, given: 900, bytes: 9_000_000, asked_kbps: 5_300, height: 720 };
        assert_eq!(tally.words(), "30 s with 60 new pictures a second, 30 to the encoder, 2400 kbit/s from it of 5300 asked, 720 lines");
    }

    #[test]
    fn the_log_says_how_the_window_fits_the_screen() {
        let screen = rect(1920, 0, 3840, 1080);
        assert_eq!(place_words(rect(1920, 0, 3840, 1081), screen, true), "window 1920x1081 at 0,0, screen 1920x1080, full screen, in front");
        assert_eq!(place_words(rect(2000, 40, 3280, 760), screen, false), "window 1280x720 at 80,40, screen 1920x1080, not full screen, not in front");
    }

    /// Keeps what a capture sends.
    #[derive(Default)]
    struct Kept {
        views: Mutex<Vec<View>>,
        pictures: Mutex<Vec<(u64, bool, usize)>>,
        asks: AtomicUsize,
    }

    impl Out for Kept {
        fn video(&self, frame: Encoded) {
            self.pictures.lock().unwrap().push((frame.at_us, frame.key, frame.bytes.len()));
        }

        fn sound(&self, _opus: &[u8], _at_us: u64) {}

        fn wants_whole(&self) -> bool {
            self.asks.fetch_update(Ordering::Relaxed, Ordering::Relaxed, |asks| asks.checked_sub(1)).is_ok()
        }

        fn view(&self, view: View) {
            self.views.lock().unwrap().push(view);
        }
    }

    impl Kept {
        fn count(&self) -> usize {
            self.pictures.lock().unwrap().len()
        }

        fn whole(&self) -> usize {
            self.pictures.lock().unwrap().iter().filter(|picture| picture.1).count()
        }

        fn views(&self) -> Vec<View> {
            self.views.lock().unwrap().clone()
        }
    }

    fn until(what: &str, mut done: impl FnMut() -> bool) {
        let began = Instant::now();
        while !done() {
            assert!(began.elapsed() < Duration::from_secs(8), "{what}");
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    fn sleep(ms: u64) {
        std::thread::sleep(Duration::from_millis(ms));
    }

    fn setting(height: u16) -> Arc<Mutex<Setting>> {
        Arc::new(Mutex::new(Setting { video_kbps: 6_000, k: 10, height, fps: 60 }))
    }

    fn started(scene: &Scene, setting: &Arc<Mutex<Setting>>) -> (Running, Arc<Kept>) {
        let kept = Arc::new(Kept::default());
        let running = picture(scene.window, std::process::id(), setting.clone(), kept.clone()).unwrap();
        until("a picture", || kept.count() > 0);
        (running, kept)
    }

    /// The next picture of `grab`, once `ready` ones have gone by.
    fn shot(grab: &mut Grab, ready: usize) -> Shot {
        let mut last = None;
        let mut count = 0;
        until("a picture of the window", || {
            if let Some(shot) = grab.newest().unwrap() {
                count += 1;
                last = Some(shot);
            }
            count > ready
        });
        last.unwrap()
    }

    fn seen(grab: &mut Grab, ready: usize) -> Vec<u8> {
        let shot = shot(grab, ready);
        grab.read(&shot, SHAPE).unwrap().read()
    }

    fn at(picture: &[u8], x: usize, y: usize) -> [i32; 3] {
        let colour = 1280 * 720 + y / 2 * 1280 + x / 2 * 2;
        [picture[y * 1280 + x].into(), picture[colour].into(), picture[colour + 1].into()]
    }

    /// A colour as HD television has it (ITU-R BT.709, 16 to 235).
    fn hd([red, green, blue]: [u8; 3]) -> [i32; 3] {
        let [red, green, blue] = [red, green, blue].map(|value| f64::from(value) / 255.0);
        let light = 0.2126 * red + 0.7152 * green + 0.0722 * blue;
        [16.0 + 219.0 * light, 128.0 + 224.0 * (blue - light) / 1.8556, 128.0 + 224.0 * (red - light) / 1.5748]
            .map(|value| value.round() as i32)
    }

    fn close(one: [i32; 3], other: [i32; 3]) -> bool {
        one.iter().zip(other).all(|(one, other)| (one - other).abs() <= 3)
    }

    /// Whether every coloured square is where it belongs, which it is only
    /// when the frame is cut off exactly and the colours are right.
    fn patches_are_right(picture: &[u8]) {
        for (index, colour) in PATCHES.into_iter().enumerate() {
            for (x, y) in [(3, 3), (PATCH / 2, PATCH / 2), (PATCH - 4, PATCH - 4)] {
                let found = at(picture, PATCHES_AT.0 + index * PATCH + x, PATCHES_AT.1 + y);
                assert!(close(found, hd(colour)), "{colour:?} at {x}, {y}: {found:?}, not {:?}", hd(colour));
            }
        }
    }

    #[test]
    #[ignore = "opens windows"]
    fn the_picture_is_the_inside_of_the_window_in_its_own_colours() {
        for (framed, sharp) in [(true, true), (false, true), (true, false)] {
            let scene = Scene::open(Look { framed, sharp, ..LOOK }, || 0xFFFF_0000);
            let (wake, _woken) = channel();
            let mut grab = Grab::start(scene.window, wake).unwrap();
            let picture = seen(&mut grab, 3);
            let scale = unsafe { windows::Win32::UI::HiDpi::GetDpiForSystem() } * 100 / 96;
            println!("framed: {framed}, sharp: {sharp}, the screen at {scale}%");
            patches_are_right(&picture);
            assert!(close(at(&picture, 8, 8), hd([0; 3])) && close(at(&picture, 500, 8), hd([255; 3])));
        }
    }

    const MAGENTA: [u8; 3] = [255, 0, 255];

    /// How many pixels of a picture are like magenta, which the scene has
    /// none of.
    fn magenta(picture: &[u8]) -> usize {
        let wanted = hd(MAGENTA);
        (0..720).step_by(2).flat_map(|y| (0..1280).step_by(2).map(move |x| (x, y))).filter(|(x, y)| close(at(picture, *x, *y), wanted)).count()
    }

    unsafe extern "system" fn intruder_proc(window: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> windows::Win32::Foundation::LRESULT {
        unsafe { DefWindowProcW(window, message, wparam, lparam) }
    }

    /// A magenta window over the scene, owned by it if `owner` says so, as a
    /// message of the game's own would be. It goes with its thread.
    fn intruder(owner: Option<isize>) -> Running {
        let (say, shown) = sync_channel(1);
        let running = Running::start(move |stop| unsafe {
            let class = WNDCLASSW {
                lpfnWndProc: Some(intruder_proc),
                lpszClassName: w!("OmoioCoopIntruder"),
                hbrBackground: CreateSolidBrush(COLORREF(0x00FF_00FF)),
                ..Default::default()
            };
            RegisterClassW(&class);
            let style = WS_POPUP | WS_VISIBLE;
            let extra = WS_EX_TOPMOST | WS_EX_NOACTIVATE;
            let owner = owner.map(|window| HWND(window as *mut _));
            let window = CreateWindowExW(extra, w!("OmoioCoopIntruder"), w!("over"), style, 300, 200, 700, 400, owner, None, None, None).unwrap();
            let _ = SetWindowPos(window, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
            say.send(()).unwrap();
            while !stop.load(Ordering::Relaxed) {
                let mut message = MSG::default();
                while PeekMessageW(&mut message, None, 0, 0, PM_REMOVE).as_bool() {
                    DispatchMessageW(&message);
                }
                sleep(5);
            }
            let _ = DestroyWindow(window);
        });
        shown.recv().unwrap();
        running
    }

    #[test]
    #[ignore = "opens windows"]
    fn nothing_that_lies_over_the_window_is_in_its_picture() {
        let scene = Scene::open(LOOK, || 0);
        let (wake, _woken) = channel();
        let mut grab = Grab::start(scene.window, wake.clone()).unwrap();
        assert_eq!(magenta(&seen(&mut grab, 3)), 0);
        for owner in [None, Some(scene.window)] {
            let over = intruder(owner);
            sleep(300);
            for _ in 0..10 {
                assert_eq!(magenta(&seen(&mut grab, 3)), 0, "a window over it, its own: {}", owner.is_some());
            }
            drop(over);
        }
        // The same picture of the window itself, so that the test would see
        // one if it were there.
        let over = intruder(None);
        let found = unsafe { FindWindowW(w!("OmoioCoopIntruder"), None) }.unwrap();
        let mut other = Grab::start(found.0 as isize, wake).unwrap();
        assert!(magenta(&seen(&mut other, 0)) > 100_000);
        drop(over);
    }

    /// C12, as far as a PC with no screen can tell.
    #[test]
    fn only_a_window_of_the_games_own_process_is_captured() {
        let kept: Arc<dyn Out> = Arc::new(Kept::default());
        let shell = unsafe { GetShellWindow() }.0 as isize;
        let desktop = unsafe { GetDesktopWindow() }.0 as isize;
        for (window, pid) in [(desktop, std::process::id()), (shell, std::process::id()), (0, 0), (0, std::process::id()), (0x7FFF_FFF0, std::process::id())] {
            assert_eq!(picture(window, pid, setting(720), kept.clone()).err(), Some(Trouble::NotTheGame), "{window:#x}");
        }
        let source = include_str!("capture.rs");
        for never in [concat!("CreateFor", "Monitor"), concat!("DuplicateOutput", "("), concat!("Bit", "Blt")] {
            assert!(!source.contains(never), "{never}");
        }
    }

    #[test]
    #[ignore = "opens windows"]
    fn a_window_of_another_process_is_refused() {
        let scene = Scene::open(LOOK, || 0);
        let kept: Arc<dyn Out> = Arc::new(Kept::default());
        let desktop = unsafe { GetDesktopWindow() }.0 as isize;
        for (window, pid) in [(scene.window, std::process::id() + 4), (desktop, std::process::id()), (0, 0), (0, std::process::id())] {
            assert_eq!(picture(window, pid, setting(720), kept.clone()).err(), Some(Trouble::NotTheGame));
        }
        let gone = scene.window;
        drop(scene);
        assert_eq!(picture(gone, std::process::id(), setting(720), kept).err(), Some(Trouble::NotTheGame));
    }

    #[test]
    #[ignore = "opens windows"]
    fn the_picture_goes_on_through_what_happens_to_the_window() {
        let scene = Scene::open(LOOK, || 0);
        let window = HWND(scene.window as *mut _);
        let setting = setting(720);
        let (running, kept) = started(&scene, &setting);
        let more = |what: &str| {
            let count = kept.count();
            until(what, || kept.count() > count + 30);
        };
        more("at first");
        for (width, height) in [(1500, 900), (1100, 700)] {
            unsafe { SetWindowPos(window, None, 0, 0, width, height, SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE) }.unwrap();
            more("resized");
        }
        unsafe { SetWindowPos(window, None, 300, 200, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE) }.unwrap();
        more("moved");

        let _ = unsafe { ShowWindow(window, SW_SHOWMINNOACTIVE) };
        until("hidden", || kept.views().last() == Some(&View::Hidden));
        let whole = kept.whole();
        kept.asks.store(1, Ordering::Relaxed);
        until("a whole picture though there is nothing new", || kept.whole() > whole);
        let _ = unsafe { ShowWindow(window, SW_SHOWNOACTIVATE) };
        until("shown again", || kept.views().last() == Some(&View::Sent));
        more("shown again");

        setting.lock().unwrap().height = 540;
        let whole = kept.whole();
        until("a whole picture in the new size", || kept.whole() > whole);
        more("smaller");

        setting.lock().unwrap().fps = 30;
        let whole = kept.whole();
        until("a whole picture before the fewer ones", || kept.whole() > whole);
        let before = kept.count();
        sleep(2_000);
        let came = kept.count() - before;
        assert!((50..=64).contains(&came), "{came} in two seconds");
        setting.lock().unwrap().fps = 60;
        let whole = kept.whole();
        until("a whole picture before all of them", || kept.whole() > whole);
        let before = kept.count();
        sleep(2_000);
        let came = kept.count() - before;
        assert!(came >= 100, "{came} in two seconds");
        let times: Vec<_> = kept.pictures.lock().unwrap().iter().map(|picture| picture.0).collect();
        assert!(times.windows(2).all(|two| two[0] < two[1]), "each later than the one before");

        drop(scene);
        until("the end", || kept.views().last() == Some(&View::Ended(Trouble::GameClosed)));
        let count = kept.count();
        sleep(300);
        assert_eq!(kept.count(), count);
        drop(running);
        assert_eq!(kept.views(), [View::Sent, View::Hidden, View::Sent, View::Ended(Trouble::GameClosed)]);
    }

    /// Omoio owns the game's window (`overlay::attach`), and some versions of
    /// Windows capture no owned window. The other scenes here have no owner,
    /// so none of them showed it.
    #[test]
    #[ignore = "opens windows"]
    fn a_game_that_omoio_owns_is_captured_and_left_as_it_was() {
        let omoio = Scene::open(LOOK, || 0);
        let game = Scene::open(Look { framed: false, ..LOOK }, || 0xFFFF_0000);
        let window = HWND(game.window as *mut _);
        crate::backends::rpcs3::overlay::attach(game.window, omoio.window);
        let is = || unsafe { (GetWindowLongPtrW(window, GWL_EXSTYLE), GetWindow(window, GW_OWNER).unwrap().0 as isize) };
        let before = is();
        assert_eq!(before.1, omoio.window);
        let (wake, woken) = channel();
        let mut grab = Grab::start(game.window, wake).unwrap();
        assert_eq!(is(), before);
        let picture = shot(&mut grab, 3);
        assert_eq!((picture.part.right - picture.part.left, picture.part.bottom - picture.part.top), LOOK.size);
        // GitHub's PCs have no graphics card to turn its colours.
        match grab.device.cast::<ID3D11VideoDevice>() {
            Ok(_) => patches_are_right(&grab.read(&picture, SHAPE).unwrap().read()),
            Err(_) => println!("no graphics card, so the colours weren't looked at"),
        }
        drop(picture);
        assert!(!woken.try_iter().any(|wake| matches!(wake, Wake::Closed)), "Windows went on with the capture");
        // The owner goes with its windows, so the game's goes first.
        drop((grab, game));
    }

    /// A minimised window is a title bar to Windows, and drawing that brings
    /// pictures of it.
    #[test]
    #[ignore = "opens windows"]
    fn a_minimised_window_gives_no_picture_and_its_last_one_can_be_read_again() {
        let scene = Scene::open(LOOK, || 0xFFFF_0000);
        let window = HWND(scene.window as *mut _);
        let (wake, _woken) = channel();
        let mut grab = Grab::start(scene.window, wake).unwrap();
        for _ in 0..5 {
            // The first ones after a window is shown again can be empty.
            let last = shot(&mut grab, 10);
            let _ = unsafe { ShowWindow(window, SW_SHOWMINNOACTIVE) };
            until("minimised", || away(scene.window));
            for _ in 0..100 {
                assert!(grab.newest().unwrap().is_none());
                sleep(5);
            }
            patches_are_right(&grab.read(&last, SHAPE).unwrap().read());
            let _ = unsafe { ShowWindow(window, SW_SHOWNOACTIVATE) };
            until("shown again", || !away(scene.window));
        }
    }

    /// Big Picture hides the game's window, and a friend can be let in there.
    #[test]
    #[ignore = "opens windows"]
    fn a_hidden_window_is_waited_for_and_goes_on_when_it_is_shown_again() {
        let scene = Scene::open(LOOK, || 0xFFFF_0000);
        let window = HWND(scene.window as *mut _);
        let _ = unsafe { ShowWindow(window, SW_HIDE) };
        until("hidden", || away(scene.window));
        let kept = Arc::new(Kept::default());
        let start = || picture(scene.window, std::process::id(), setting(720), kept.clone()).unwrap();
        let running = start();
        sleep(300);
        assert_eq!((kept.count(), kept.views()), (0, vec![View::Hidden]));
        for _ in 0..3 {
            let _ = unsafe { ShowWindow(window, SW_SHOWNOACTIVATE) };
            let count = kept.count();
            until("pictures", || kept.count() > count + 20);
            assert_eq!(kept.views().last(), Some(&View::Sent));
            let _ = unsafe { ShowWindow(window, SW_HIDE) };
            until("hidden", || kept.views().last() == Some(&View::Hidden));
        }
        drop(running);

        // One that is never shown again doesn't keep it.
        let running = start();
        let began = Instant::now();
        drop(running);
        assert!(began.elapsed() < Duration::from_millis(500), "{:?}", began.elapsed());
    }

    #[test]
    #[ignore = "opens windows"]
    fn whole_pictures_come_when_asked_but_not_too_often() {
        let scene = Scene::open(LOOK, || 0);
        let (_running, kept) = started(&scene, &setting(720));
        sleep(500);
        let whole = kept.whole();
        kept.asks.store(1_000, Ordering::Relaxed);
        sleep(1_500);
        let came = kept.whole() - whole;
        assert!((4..=6).contains(&came), "{came} in a second and a half");
    }

    #[test]
    #[ignore = "opens windows"]
    fn without_an_encoder_it_says_so_and_without_the_cards_it_is_slower() {
        let scene = Scene::open(LOOK, || 0);
        let kept = Arc::new(Kept::default());
        let none = picture_by(Vec::new, scene.window, std::process::id(), setting(720), kept.clone());
        assert_eq!(none.err(), Some(Trouble::NoEncoder));

        let windows_own = || makers().into_iter().filter(|maker| !maker.card).collect();
        let running = picture_by(windows_own, scene.window, std::process::id(), setting(720), kept.clone()).unwrap();
        until("a picture", || kept.count() > 0);
        assert_eq!(kept.views(), [View::Slow]);
        let before = kept.count();
        sleep(2_000);
        let came = kept.count() - before;
        assert!((50..=64).contains(&came), "{came} in two seconds");
        drop(running);
    }

    /// The window of the test below, in a process of its own.
    #[test]
    #[ignore = "opens a window until it is ended"]
    fn a_window_to_be_ended() {
        let scene = Scene::open(LOOK, || 0);
        println!("\nwindow {}", scene.window);
        sleep(60_000);
    }

    /// The game crashes after its picture changed size, which is when Windows
    /// now and then never comes back from closing the capture.
    #[test]
    #[ignore = "opens windows for some minutes"]
    fn a_game_that_ends_is_let_go_in_time_every_time() {
        let (mut hung, mut longest) = (0, Duration::ZERO);
        for _ in 0..60 {
            let mut game = std::process::Command::new(std::env::current_exe().unwrap())
                .args(["coop::capture::tests::a_window_to_be_ended", "--exact", "--ignored", "--nocapture"])
                .stdout(std::process::Stdio::piped())
                .spawn()
                .unwrap();
            let said = std::io::BufRead::lines(std::io::BufReader::new(game.stdout.take().unwrap()));
            let window = said.map_while(Result::ok).find_map(|line| line.strip_prefix("window ")?.parse().ok()).unwrap();
            let (setting, kept) = (setting(720), Arc::new(Kept::default()));
            let running = picture(window, game.id(), setting.clone(), kept.clone()).unwrap();
            for height in [540, 720, 540, 720] {
                let count = kept.count();
                until("pictures", || kept.count() > count + 15);
                setting.lock().unwrap().height = height;
            }
            game.kill().unwrap();
            game.wait().unwrap();
            until("the end", || matches!(kept.views().last(), Some(View::Ended(_))));
            let began = Instant::now();
            drop(running);
            let took = began.elapsed();
            hung += usize::from(took > CLOSES * 9 / 10);
            longest = longest.max(took);
        }
        println!("Windows didn't come back {hung} times of 60, {longest:?} at most");
        // Not what `Running` waits at most: the capture's own thread has to end.
        assert!(longest < Duration::from_secs(1), "{longest:?}");
    }

    /// The encoder is shut down under it, as a driver that crashes does.
    #[test]
    #[ignore = "opens windows"]
    fn an_encoder_that_fails_gives_way_to_the_next_until_there_is_none() {
        let scene = Scene::open(LOOK, || 0);
        let kept = Arc::new(Kept::default());
        let (say, breaks) = channel();
        let all = move || {
            let all = makers();
            all.iter().for_each(|maker| say.send((maker.card, maker.breaks())).unwrap());
            all
        };
        let running = picture_by(all, scene.window, std::process::id(), setting(720), kept.clone()).unwrap();
        for (card, to_break) in breaks {
            let count = kept.count();
            until("pictures from this one", || kept.count() > count + 20);
            assert_eq!(kept.views().last(), Some(if card { &View::Sent } else { &View::Slow }));
            to_break();
        }
        until("the end", || kept.views().last() == Some(&View::Ended(Trouble::NoEncoder)));
        drop(running);
    }
}
