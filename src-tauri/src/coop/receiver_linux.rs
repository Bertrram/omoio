//! The friend's end of the connection, for a Linux webview without WebRTC
//! (WebKitGTK as distributions build it). It is what src/coop/link.ts does
//! with `RTCPeerConnection`, done here: the same fixed description, channels,
//! resends and reports, so the host can't tell the two apart. The host may be
//! on Windows or Linux.
//!
//! str0m holds the connection, openh264 decodes the picture, and the sound
//! goes from Opus to PulseAudio. The page (src/coop/nativeLink.ts) is handed
//! the newest picture as it asks for one, and paints it.

use super::capture::go_first;
use super::peer::{self, Keys};
use libpulse_binding as pulse;
use openh264::formats::YUVSource;
use pulse::context::{Context, FlagSet as ContextFlags, State as ContextState};
use pulse::def::BufferAttr;
use pulse::mainloop::standard::Mainloop;
use pulse::sample::{Format, Spec};
use pulse::stream::{FlagSet as StreamFlags, SeekMode, State as StreamState, Stream};
use pulse::time::MicroSeconds;
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::collections::VecDeque;
use std::net::{Ipv4Addr, SocketAddr, UdpSocket};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{channel, sync_channel, Receiver, RecvTimeoutError, Sender, SyncSender, TrySendError};
use std::sync::{Arc, Condvar, Mutex, PoisonError};
use std::time::{Duration, Instant};
use str0m::channel::{ChannelConfig, ChannelId, Reliability};
use str0m::ice::IceCreds;
use str0m::media::{KeyframeRequestKind, MediaKind};
use str0m::net::{Protocol, Receive};
use str0m::{Candidate, Event, Input, Output, Rtc, RtcError};

/// What the page is told, but for the pictures.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "t", rename_all = "kebab-case")]
pub enum Native {
    /// The ordered channel is open, so what waits can be said.
    Open,
    /// Something the host said.
    Word { text: String },
    /// The PC at the other end isn't the one the code is from.
    Stranger,
}

pub type Hear = Arc<dyn Fn(Native) + Send + Sync>;

/// One visit's local receiver and the fingerprint used in its reply.
#[derive(Serialize)]
pub struct Started {
    session: u64,
    fingerprint: String,
}

/// This side's name and password for one connection.
#[derive(Clone, Debug, Serialize)]
pub struct Own {
    pub ufrag: String,
    pub pass: String,
}

/// Bytes in front of a picture's planes.
pub const HEADER: usize = 16;

/// The longest thing the host says, the same number as src/coop/link.ts.
const LONGEST: usize = 16 * 1024;
/// No pad goes while this many bytes of them wait: 40 pads, fewer than the
/// host takes at once. link.ts asks for two at most, but a browser counts only
/// what hasn't gone, and str0m also what has gone and isn't yet answered for,
/// which is all of the trip there and back.
const PADS_WAITING: usize = 40 * 16;
/// A whole picture is asked for no more often than this.
const ASKS: Duration = Duration::from_millis(300);
/// How many pictures may wait to be decoded. More than this and the processor
/// can't keep up, so they are dropped and a whole one asked for.
const WAIT: usize = 30;

/// The newest picture decoded, for the page.
#[derive(Default)]
pub struct Screen {
    newest: Mutex<(u32, Arc<Vec<u8>>)>,
    came: Condvar,
}

impl Screen {
    fn show(&self, mut picture: Vec<u8>) {
        let mut newest = hold(&self.newest);
        newest.0 = newest.0.wrapping_add(1).max(1);
        if let Some(number) = picture.first_chunk_mut::<4>() {
            *number = newest.0.to_le_bytes();
        }
        newest.1 = Arc::new(picture);
        self.came.notify_all();
    }

    /// The newest picture if it isn't number `after`, waiting `wait` for one.
    ///
    /// In front of it, little-endian: its number (u32), the host's clock on it
    /// in 1/90,000 seconds (u32), width and height (u16), four bytes unused.
    /// Then brightness, and each colour plane at half the size both ways.
    pub fn next(&self, after: u32, wait: Duration) -> Option<Arc<Vec<u8>>> {
        let newest = hold(&self.newest);
        let (newest, _) = self
            .came
            .wait_timeout_while(newest, wait, |(number, _)| *number == after || *number == 0)
            .unwrap_or_else(PoisonError::into_inner);
        (newest.0 != after && newest.0 != 0).then(|| newest.1.clone())
    }
}

fn hold<T>(lock: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    lock.lock().unwrap_or_else(PoisonError::into_inner)
}

/// What the connection's thread is asked to do.
enum Do {
    Say(String),
    Pad(Vec<u8>),
}

/// How the friend's side is doing, for the page and for measuring.
#[derive(Default)]
pub struct Counts {
    /// Packets of sound that came.
    pub sound: AtomicU64,
    pub pictures: AtomicU64,
    /// Pictures that came after a hole, or that couldn't be decoded.
    pub broken: AtomicU64,
    /// Whole pictures asked for.
    pub asked: AtomicU64,
    /// Microseconds spent decoding pictures.
    pub decoding_us: AtomicU64,
}

/// One connection, ended when dropped.
struct Connection {
    asks: Sender<Do>,
    /// Wakes the thread out of its wait for a packet.
    wake: UdpSocket,
    at: SocketAddr,
    stop: Arc<AtomicBool>,
    open: Arc<AtomicBool>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl Connection {
    fn wake(&self) {
        let _ = self.wake.send_to(&[0], self.at);
    }
}

impl Drop for Connection {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        self.wake();
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

/// The friend's side for as long as the window is open: one certificate, the
/// one the codes are about, and one connection at a time.
pub struct Friend {
    keys: Keys,
    hear: Hear,
    pub screen: Arc<Screen>,
    pub counts: Arc<Counts>,
    /// One port for every connection of this visit. Omoio's relay goes on
    /// sending what the host's PC says to the port it last heard play, and a
    /// connection from another never got the host's answer (relay.rs).
    socket: UdpSocket,
    now: Option<Connection>,
    /// Monotonic session id assigned on `start()` so delayed tasks from a
    /// previous page cannot touch a replacement receiver.
    session: u64,
    /// Monotonic attempt counter from the page so a late `open` or `close`
    /// cannot affect a newer attempt.
    generation: u64,
}

static NEXT_SESSION: AtomicU64 = AtomicU64::new(1);

impl Friend {
    pub fn new(hear: Hear) -> Result<Friend, String> {
        Ok(Friend {
            keys: Keys::new()?,
            hear,
            screen: Arc::default(),
            counts: Arc::default(),
            socket: UdpSocket::bind((Ipv4Addr::LOCALHOST, 0)).map_err(|_| "Couldn't open a connection for the picture.")?,
            now: None,
            session: NEXT_SESSION.fetch_add(1, Ordering::Relaxed),
            generation: 0,
        })
    }

    /// "A1:B2:…", as a browser writes its certificate's.
    pub fn fingerprint(&self) -> String {
        let bytes = Sha256::digest(&self.keys.cert.certificate);
        bytes.iter().map(|byte| format!("{byte:02X}")).collect::<Vec<_>>().join(":")
    }

    /// Makes the connection to the host that Omoio's relay on `port` of this
    /// PC leads to, in place of the one before.
    pub fn open(&mut self, port: u16, ufrag: &str, pass: &str, fingerprint: &str) -> Result<Own, String> {
        self.open_attempt(0, port, ufrag, pass, fingerprint)
    }

    pub fn open_attempt(
        &mut self,
        attempt: u64,
        port: u16,
        ufrag: &str,
        pass: &str,
        fingerprint: &str,
    ) -> Result<Own, String> {
        if attempt != 0 && attempt < self.generation {
            return Err("closed".to_string());
        }
        self.generation = self.generation.max(attempt);
        let failed = || "Couldn't open a connection for the picture.".to_string();
        let print: Option<Vec<u8>> = fingerprint.split(':').map(|byte| u8::from_str_radix(byte, 16).ok()).collect();
        let print = print.filter(|print| print.len() == 32).ok_or_else(failed)?;
        self.now = None;
        let socket = self.socket.try_clone().map_err(|_| failed())?;
        let at = socket.local_addr().map_err(|_| failed())?;
        let host = SocketAddr::from((Ipv4Addr::LOCALHOST, port));
        let ours = peer::credentials()?;
        let own = Own { ufrag: ours.ufrag.clone(), pass: ours.pass.clone() };

        let now = Instant::now();
        let mut rtc = peer::config(&self.keys, ours)
            .set_sctp_max_message_size(LONGEST as u32)
            // A whole picture can be some hundreds of packets.
            .set_reordering_size_video(500)
            // Sound isn't sent again, so a lost piece is waited for no longer
            // than what is held for playing: two packets.
            .set_reordering_size_audio(2)
            .build(now);
        for (candidate, local) in [(at, true), (host, false)] {
            let candidate = Candidate::host(candidate, "udp").map_err(|_| failed())?;
            if local {
                rtc.add_local_candidate(candidate);
            } else {
                rtc.add_remote_candidate(candidate);
            }
        }
        let mut api = rtc.direct_api();
        api.set_ice_controlling(false);
        api.declare_media("v".into(), MediaKind::Video);
        api.expect_stream_rx(1001.into(), Some(1002.into()), "v".into(), None);
        api.declare_media("a".into(), MediaKind::Audio);
        api.expect_stream_rx(1003.into(), None, "a".into(), None);
        let pad = api.create_data_channel(ChannelConfig {
            label: "pad".into(),
            ordered: false,
            reliability: Reliability::MaxRetransmits { retransmits: 0 },
            negotiated: Some(0),
            ..Default::default()
        });
        let ctl = api.create_data_channel(ChannelConfig { label: "ctl".into(), negotiated: Some(1), ..Default::default() });
        api.set_remote_ice_credentials(IceCreds { ufrag: ufrag.into(), pass: pass.into() });
        api.set_remote_fingerprint(str0m::config::Fingerprint { hash_func: "sha-256".into(), bytes: print });
        api.start_dtls(true).map_err(|_| failed())?;
        api.start_sctp(true);

        let (asks, asked) = channel();
        let (stop, open) = (Arc::new(AtomicBool::new(false)), Arc::new(AtomicBool::new(false)));
        let wake = UdpSocket::bind((Ipv4Addr::LOCALHOST, 0)).map_err(|_| failed())?;
        let link = Link {
            rtc,
            socket,
            at,
            host,
            pad,
            ctl,
            asked,
            hear: self.hear.clone(),
            counts: self.counts.clone(),
            open: open.clone(),
            connected: false,
            whole_wanted: Arc::new(AtomicBool::new(false)),
            asked_at: None,
            pictures: pictures(self.screen.clone(), self.counts.clone()),
            waits_for_whole: true,
            sound: sounds(),
        };
        let stopping = stop.clone();
        let thread = std::thread::spawn(move || link.go_on(&stopping));
        self.now = Some(Connection { asks, wake, at, stop, open, thread: Some(thread) });
        Ok(own)
    }

    /// Says something to the host. `false` when the channel isn't open.
    pub fn say(&self, text: String) -> bool {
        let Some(now) = self.now.as_ref().filter(|now| now.open.load(Ordering::Relaxed)) else { return false };
        let asked = now.asks.send(Do::Say(text)).is_ok();
        now.wake();
        asked
    }

    pub fn pad(&self, pad: Vec<u8>) {
        if let Some(now) = &self.now {
            if now.asks.send(Do::Pad(pad)).is_ok() {
                now.wake();
            }
        }
    }

    pub fn close(&mut self) {
        self.close_attempt(0);
    }

    pub fn close_attempt(&mut self, attempt: u64) {
        if attempt != 0 && attempt < self.generation {
            return;
        }
        self.generation = if attempt != 0 { self.generation.max(attempt) } else { self.generation.saturating_add(1) };
        self.now = None;
    }
}

/// The one for the window with the picture.
static FRIEND: Mutex<Option<Friend>> = Mutex::new(None);

/// Starts afresh, for a page that has just come.
pub fn start(hear: Hear) -> Result<Started, String> {
    let friend = Friend::new(hear)?;
    let started = Started { session: friend.session, fingerprint: friend.fingerprint() };
    *hold(&FRIEND) = Some(friend);
    Ok(started)
}

pub fn with<T>(session: u64, what: impl FnOnce(&mut Friend) -> T) -> Option<T> {
    hold(&FRIEND).as_mut().filter(|friend| friend.session == session).map(what)
}

/// The window has gone.
pub fn close() {
    *hold(&FRIEND) = None;
}

/// A picture as it came.
struct Came {
    bytes: Vec<u8>,
    /// The host's clock, in 1/90,000 seconds.
    time: u32,
}

/// The connection itself, on its own thread.
struct Link {
    rtc: Rtc,
    socket: UdpSocket,
    at: SocketAddr,
    host: SocketAddr,
    pad: ChannelId,
    ctl: ChannelId,
    asked: Receiver<Do>,
    hear: Hear,
    counts: Arc<Counts>,
    open: Arc<AtomicBool>,
    connected: bool,
    /// Set when the decoder can't go on without a whole picture.
    whole_wanted: Arc<AtomicBool>,
    asked_at: Option<Instant>,
    pictures: (SyncSender<Came>, Arc<AtomicBool>),
    /// After a hole nothing is decoded until a whole picture comes, or the
    /// player would see it broken.
    waits_for_whole: bool,
    sound: SyncSender<(Vec<u8>, u64)>,
}

impl Link {
    fn go_on(mut self, stop: &AtomicBool) {
        go_first();
        self.whole_wanted = self.pictures.1.clone();
        let mut packet = vec![0; 2048];
        while !stop.load(Ordering::Relaxed) {
            while let Ok(what) = self.asked.try_recv() {
                self.say(what);
            }
            self.ask_for_whole();
            let next = match self.pump() {
                Ok(next) => next,
                Err(why) => return self.failed(why),
            };
            let wait = next.saturating_duration_since(Instant::now()).clamp(Duration::from_millis(1), ASKS);
            let _ = self.socket.set_read_timeout(Some(wait));
            match self.socket.recv_from(&mut packet) {
                // Only the relay is listened to.
                Ok((length, from)) if from == self.host => {
                    let Some(contents) = packet.get(..length).and_then(|packet| packet.try_into().ok()) else { continue };
                    let came = Receive { proto: Protocol::Udp, source: self.host, destination: self.at, contents };
                    let input = Input::Receive(Instant::now(), came);
                    if self.rtc.accepts(&input) {
                        if let Err(why) = self.rtc.handle_input(input) {
                            return self.failed(why);
                        }
                    }
                }
                _ => {}
            }
            if let Err(why) = self.rtc.handle_input(Input::Timeout(Instant::now())) {
                return self.failed(why);
            }
        }
        // Tells the host, so it needn't find out by waiting.
        if self.rtc.close().is_ok() {
            let _ = self.pump();
        }
    }

    fn failed(&mut self, why: RtcError) {
        self.open.store(false, Ordering::Relaxed);
        crate::omoio_log::line(&format!("a friend's picture: the connection ended: {why}"));
        // A certificate that isn't the one in the code never connects.
        if !self.connected && matches!(why, RtcError::RemoteSdp(_) | RtcError::Dtls(_)) {
            (self.hear)(Native::Stranger);
        }
    }

    fn pump(&mut self) -> Result<Instant, RtcError> {
        loop {
            match self.rtc.poll_output()? {
                Output::Transmit(out) => {
                    let _ = self.socket.send_to(&out.contents, self.host);
                }
                Output::Event(event) => self.heard(event),
                Output::Timeout(next) => return Ok(next),
            }
        }
    }

    fn say(&mut self, what: Do) {
        match what {
            Do::Say(text) => {
                if let Some(mut channel) = self.rtc.channel(self.ctl) {
                    let _ = channel.write(false, text.as_bytes());
                }
            }
            Do::Pad(pad) => {
                if let Some(mut channel) = self.rtc.channel(self.pad) {
                    if channel.buffered_amount() <= PADS_WAITING {
                        let _ = channel.write(true, &pad);
                    }
                }
            }
        }
    }

    fn ask_for_whole(&mut self) {
        if !(self.waits_for_whole || self.whole_wanted.load(Ordering::Relaxed))
            || !self.connected
            || self.asked_at.is_some_and(|at| at.elapsed() < ASKS)
        {
            return;
        }
        // Not right at the start: the host sends a whole one unasked then.
        if self.asked_at.is_none() {
            self.asked_at = Some(Instant::now());
            return;
        }
        if let Some(stream) = self.rtc.direct_api().stream_rx(&1001.into()) {
            stream.request_keyframe(KeyframeRequestKind::Pli);
            self.asked_at = Some(Instant::now());
            self.counts.asked.fetch_add(1, Ordering::Relaxed);
        }
    }

    fn heard(&mut self, event: Event) {
        match event {
            Event::Connected => self.connected = true,
            Event::ChannelOpen(id, _) if id == self.ctl => {
                self.open.store(true, Ordering::Relaxed);
                (self.hear)(Native::Open);
            }
            Event::ChannelData(data) if data.id == self.ctl && !data.binary && data.data.len() <= LONGEST => {
                if let Ok(text) = String::from_utf8(data.data) {
                    (self.hear)(Native::Word { text });
                }
            }
            Event::MediaData(media) if media.mid == "v".into() => self.picture(media.data.to_vec(), media.time.numer(), media.contiguous),
            Event::MediaData(media) => {
                self.counts.sound.fetch_add(1, Ordering::Relaxed);
                let _ = self.sound.try_send((media.data.to_vec(), media.time.numer()));
            }
            _ => {}
        }
    }

    fn picture(&mut self, bytes: Vec<u8>, time: u64, contiguous: bool) {
        let whole = is_whole(&bytes);
        if !contiguous {
            self.counts.broken.fetch_add(1, Ordering::Relaxed);
            self.waits_for_whole = true;
        }
        if self.whole_wanted.load(Ordering::Relaxed) {
            self.waits_for_whole = true;
        }
        if self.waits_for_whole {
            if !whole {
                return;
            }
            self.waits_for_whole = false;
            self.whole_wanted.store(false, Ordering::Relaxed);
        }
        if let Err(TrySendError::Full(_)) = self.pictures.0.try_send(Came { bytes, time: time as u32 }) {
            self.waits_for_whole = true;
        }
    }
}

/// Whether an H.264 byte stream holds a picture that can be shown without the
/// ones before it.
fn is_whole(bytes: &[u8]) -> bool {
    bytes.windows(4).any(|at| matches!(at, [0, 0, 1, first] if first & 31 == 5))
}

/// Starts the thread that decodes pictures onto `screen`. It ends when the
/// sender goes. The flag is set when it needs a whole picture to go on.
fn pictures(screen: Arc<Screen>, counts: Arc<Counts>) -> (SyncSender<Came>, Arc<AtomicBool>) {
    let (give, given) = sync_channel::<Came>(WAIT);
    let broken = Arc::new(AtomicBool::new(false));
    let says = broken.clone();
    std::thread::spawn(move || {
        let Ok(mut decoder) = openh264::decoder::Decoder::new() else {
            crate::omoio_log::line("a friend's picture: the decoder didn't start");
            return;
        };
        while let Ok(came) = given.recv() {
            let began = Instant::now();
            match decoder.decode(&came.bytes) {
                Ok(Some(decoded)) => {
                    let picture = packed(&decoded, came.time);
                    counts.decoding_us.fetch_add(began.elapsed().as_micros() as u64, Ordering::Relaxed);
                    counts.pictures.fetch_add(1, Ordering::Relaxed);
                    screen.show(picture);
                }
                Ok(None) => {}
                Err(why) => {
                    crate::omoio_log::line(&format!("a friend's picture: one couldn't be decoded: {why}"));
                    counts.broken.fetch_add(1, Ordering::Relaxed);
                    says.store(true, Ordering::Relaxed);
                }
            }
        }
    });
    (give, broken)
}

/// A decoded picture as `Screen::next` has it.
fn packed(decoded: &impl YUVSource, time: u32) -> Vec<u8> {
    let (width, height) = decoded.dimensions();
    let (y, u, v) = decoded.strides();
    let mut picture = Vec::with_capacity(HEADER + width * height * 3 / 2);
    picture.extend([0; 4]);
    picture.extend(time.to_le_bytes());
    picture.extend((width as u16).to_le_bytes());
    picture.extend((height as u16).to_le_bytes());
    picture.extend([0; 4]);
    for (plane, stride, wide, high) in
        [(decoded.y(), y, width, height), (decoded.u(), u, width / 2, height / 2), (decoded.v(), v, width / 2, height / 2)]
    {
        for row in plane.chunks(stride.max(1)).take(high) {
            picture.extend_from_slice(row.get(..wide).unwrap_or(row));
        }
    }
    picture
}

/// Starts the thread that plays the host's sound. It ends when the sender
/// goes.
fn sounds() -> SyncSender<(Vec<u8>, u64)> {
    let (give, given) = sync_channel(50);
    std::thread::spawn(move || {
        go_first();
        play(&given);
    });
    give
}

/// 48 kHz stereo, as sent.
const RATE: u32 = 48_000;
/// 10 ms of it, in samples of both sides.
const PACKET: usize = 960;
/// More than this waiting to be played is dropped from the front: 100 ms.
const LATE: usize = 10 * PACKET;
/// A hole of more than this many packets isn't filled.
const FILLS: u64 = 5;
/// The most of the sound server's messages read at once.
const MESSAGES: usize = 64;

struct Speaker {
    stream: Stream,
    context: Context,
    mainloop: Mainloop,
}

impl Speaker {
    fn open() -> Option<Speaker> {
        let mainloop = Mainloop::new()?;
        let mut context = Context::new(&mainloop, "Omoio")?;
        context.connect(None, ContextFlags::NOAUTOSPAWN, None).ok()?;
        let spec = Spec { format: Format::F32le, rate: RATE, channels: 2 };
        let mut mainloop = mainloop;
        let until = Instant::now() + Duration::from_secs(1);
        while context.get_state() != ContextState::Ready {
            turn(&mut mainloop, Duration::from_millis(5))?;
            if matches!(context.get_state(), ContextState::Failed | ContextState::Terminated) || Instant::now() > until {
                return None;
            }
        }
        let mut stream = Stream::new(&mut context, "the game on a friend's PC", &spec, None)?;
        let piece = (PACKET * size_of::<f32>()) as u32;
        // 40 ms held, and begun once 20 ms is there.
        let buffer = BufferAttr { maxlength: u32::MAX, tlength: 4 * piece, prebuf: 2 * piece, minreq: piece, fragsize: u32::MAX };
        stream.connect_playback(None, Some(&buffer), StreamFlags::ADJUST_LATENCY, None, None).ok()?;
        Some(Speaker { stream, context, mainloop })
    }

    /// Writes as much of `waiting` as is taken. `None` once the server has
    /// gone.
    fn write(&mut self, waiting: &mut VecDeque<f32>) -> Option<()> {
        self.hear()?;
        if matches!(self.context.get_state(), ContextState::Failed | ContextState::Terminated)
            || self.stream.get_state() == StreamState::Failed
        {
            return None;
        }
        if self.stream.get_state() != StreamState::Ready {
            return Some(());
        }
        // Whole frames of both sides.
        let room = self.stream.writable_size()? / 8 * 2;
        let take = room.min(waiting.len()) / 2 * 2;
        if take > 0 {
            let bytes: Vec<u8> = waiting.drain(..take).flat_map(f32::to_le_bytes).collect();
            self.stream.write(&bytes, None, 0, SeekMode::Relative).ok()?;
            // What was written only leaves as the loop turns.
            self.hear()?;
        }
        Some(())
    }

    /// Everything the server has sent, not one message of it, and what waits
    /// to go to it. It says many times a second how much more it takes, among
    /// other things, and read one at a time those fall behind until most of
    /// the sound is dropped.
    fn hear(&mut self) -> Option<()> {
        for _ in 0..MESSAGES {
            if turn(&mut self.mainloop, Duration::ZERO)? == 0 {
                break;
            }
        }
        Some(())
    }
}

/// Waits for the server and hands on what came, and says how much that was.
fn turn(mainloop: &mut Mainloop, at_most: Duration) -> Option<u32> {
    mainloop.prepare(Some(MicroSeconds(at_most.as_micros() as u64))).ok()?;
    let came = mainloop.poll().ok()?;
    mainloop.dispatch().ok()?;
    Some(came)
}

fn play(given: &Receiver<(Vec<u8>, u64)>) {
    let Ok(mut decoder) = opus::Decoder::new(RATE, opus::Channels::Stereo) else { return };
    let mut speaker: Option<Speaker> = None;
    let mut tried: Option<Instant> = None;
    let mut waiting = VecDeque::new();
    // The time the next packet should have, in samples.
    let mut next: Option<u64> = None;
    let mut sound = [0.0; PACKET];
    loop {
        match given.recv_timeout(Duration::from_millis(5)) {
            Ok((packet, time)) => {
                // Lost ones are made up by Opus from what it heard before.
                let lost = next.map_or(0, |next| time.saturating_sub(next) / (PACKET as u64 / 2));
                for _ in 0..lost.min(FILLS) {
                    if let Ok(frames) = decoder.decode_float(&[], &mut sound, false) {
                        waiting.extend(sound.iter().take(frames * 2));
                    }
                }
                if let Ok(frames) = decoder.decode_float(&packet, &mut sound, false) {
                    waiting.extend(sound.iter().take(frames * 2));
                    next = Some(time + frames as u64);
                }
                let over = waiting.len().saturating_sub(LATE);
                waiting.drain(..over);
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return,
        }
        if speaker.is_none() && tried.is_none_or(|at| at.elapsed() > Duration::from_secs(2)) {
            tried = Some(Instant::now());
            speaker = Speaker::open();
        }
        if speaker.as_mut().is_some_and(|open| open.write(&mut waiting).is_none()) {
            speaker = None;
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]
mod tests {
    use super::*;

    #[test]
    fn a_whole_picture_is_told_from_the_rest() {
        assert!(is_whole(&[0, 0, 0, 1, 0x67, 1, 0, 0, 1, 0x65, 2]));
        assert!(!is_whole(&[0, 0, 0, 1, 0x41, 2, 0, 0]));
    }

    #[test]
    fn the_page_is_handed_the_newest_picture_once() {
        let screen = Screen::default();
        assert!(screen.next(0, Duration::from_millis(5)).is_none());
        screen.show(vec![0; HEADER]);
        screen.show(vec![0; HEADER + 1]);
        let newest = screen.next(0, Duration::ZERO).unwrap();
        assert_eq!((newest.len(), newest[0]), (HEADER + 1, 2));
        assert!(screen.next(2, Duration::from_millis(5)).is_none());
    }

    #[test]
    fn a_fingerprint_is_written_as_a_browser_writes_it() {
        let friend = Friend::new(Arc::new(|_| ())).unwrap();
        let print = friend.fingerprint();
        assert_eq!(print.len(), 95);
        assert!(print.split(':').all(|byte| byte.len() == 2 && u8::from_str_radix(byte, 16).is_ok()));
        assert!(!friend.say("nobody there".into()));
    }

    #[test]
    #[ignore = "needs a sound server of its own"]
    fn the_friends_player_takes_the_sound_as_fast_as_it_comes() {
        let mut speaker = Speaker::open().unwrap();
        let mut waiting = VecDeque::new();
        let (mut dropped, began) = (0, Instant::now());
        // Three seconds of it, as the packets come: 10 ms every 10 ms.
        for packet in 1..=300u32 {
            waiting.extend([0.0; PACKET]);
            let over = waiting.len().saturating_sub(LATE);
            waiting.drain(..over);
            dropped += over;
            speaker.write(&mut waiting).unwrap();
            std::thread::sleep((Duration::from_millis(10) * packet).saturating_sub(began.elapsed()));
        }
        assert!(dropped < 20 * PACKET, "{} ms of 3000 were dropped", dropped / PACKET * 10);
    }

    #[test]
    fn a_new_connection_of_a_visit_comes_from_the_same_port() {
        let mut friend = Friend::new(Arc::new(|_| ())).unwrap();
        let print = friend.fingerprint();
        let mut from = |attempt| {
            friend.open_attempt(attempt, 9, "ufrag", "pass", &print).unwrap();
            friend.now.as_ref().unwrap().at
        };
        assert_eq!(from(1), from(2));
    }

    #[test]
    fn a_stale_open_after_close_is_refused() {
        let mut friend = Friend::new(Arc::new(|_| ())).unwrap();
        let print = friend.fingerprint();
        friend.close_attempt(2);
        assert!(friend.open_attempt(1, 9, "ufrag", "pass", &print).is_err());
        assert!(friend.now.is_none());
    }

    #[test]
    fn a_previous_page_cannot_close_a_new_visit() {
        let previous = start(Arc::new(|_| ())).unwrap();
        let current = start(Arc::new(|_| ())).unwrap();
        let old_close = with(previous.session, |friend| friend.close_attempt(2));
        let generation = with(current.session, |friend| friend.generation);
        close();
        assert!(old_close.is_none());
        assert_eq!(generation, Some(0));
    }
}
