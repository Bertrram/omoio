//! The host's end of the WebRTC connection: the picture and sound go out, the
//! friend's pad and words come in.
//!
//! Both ends are set up without an offer or answer passing between them. The
//! codes and the path's set-up packet carry what differs from one connection
//! to the next, which is the certificates' fingerprints and the names and
//! passwords. The friend's page fills those into a description that is
//! otherwise fixed, and what it says has to be what is written here:
//!
//! | | |
//! |---|---|
//! | Host | offers, is passive in DTLS and controls ICE |
//! | Picture | mid `v`, H.264 Main (4d0020) as payload 114, resent as 115, streams 1001 and 1002 |
//! | Sound | mid `a`, Opus as payload 111, stream 1003 |
//! | Channels | mid `d`, `pad` is 0, unordered and never resent, `ctl` is 1 |
//! | Extensions | 2 send time, 3 transport number, 4 mid, 6 playout delay, for the picture |
//!
//! The picture's part also says `a=rtcp-xr:rcvr-rtt=all`. Without it the page
//! doesn't measure how long the trip is and takes it for a tenth of a second,
//! which is how long it then waits before it asks for a lost piece again.
//!
//! The page sends a pad when it changes, with 5 ms at least between two, and
//! every 8 ms besides. A controller may change 1,000 times a
//! second, and the host takes 250 (`PADS`).
//!
//! The page sends no pad while more than two wait to go out (`bufferedAmount`).
//! They pile up while the line is gone, and would all come at once after it:
//! presses from seconds ago, and more than the host takes, so that it hears
//! nothing new for the rest of that second.
//!
//! One thread holds the connection and everything reaches it as a `Task`. The
//! addresses WebRTC sees are made up, since the path knows the real ones and
//! they may change while a game is played.

use super::capture::{go_first, View};
use super::encode::Encoded;
use super::path::{Path, DTLS};
use crate::core::coop::code::Fingerprint;
use crate::core::coop::packet::{PASS, UFRAG};
use crate::core::coop::pad::SILENCE;
use base64::prelude::{Engine, BASE64_STANDARD_NO_PAD};
use sha2::{Digest, Sha256};
use std::collections::VecDeque;
use std::net::{Ipv4Addr, SocketAddr, SocketAddrV4};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{sync_channel, Receiver, RecvTimeoutError, SyncSender, TrySendError};
use std::sync::Arc;
use std::time::{Duration, Instant};
use str0m::change::DirectApi;
use str0m::channel::{ChannelConfig, ChannelId, Reliability};
use str0m::config::DtlsCert;
use str0m::ice::IceCreds;
use str0m::media::{Frequency, MediaKind, MediaTime};
use str0m::net::{Protocol, Receive};
use str0m::rtp::Extension;
use str0m::{Candidate, Event, IceConnectionState, Input, Output, Rtc, RtcConfig, RtcError};

/// This PC's certificate for one session. A connection made anew within it
/// uses the same one, so the codes still hold.
pub struct Keys {
    cert: DtlsCert,
}

impl Keys {
    /// `Err` when Windows can't make one.
    pub fn new() -> Result<Keys, String> {
        let cert = str0m::crypto::from_feature_flags().dtls_provider.generate_certificate();
        Ok(Keys { cert: cert.ok_or("Windows couldn't make a certificate for the connection.")? })
    }

    pub fn fingerprint(&self) -> Fingerprint {
        Fingerprint(Sha256::digest(&self.cert.certificate).into())
    }
}

/// What the friend's page says.
pub enum Said {
    Connected,
    /// A pad packet as it came. Whether it is a good one is for `FriendPad`.
    Pad(Vec<u8>),
    Ctl(String),
    /// How the picture is doing on this PC.
    View(View),
    /// The connection has ended, and why, for the log. A new one may be made,
    /// as often as `Tries` says. A page that closes a channel or says too long
    /// a text ends up here too. One that does so after more than ten seconds
    /// each time is connected again each time, which costs a handshake.
    Closed(&'static str),
    /// It was ended because the friend's side sent far too much or opened a
    /// channel of its own. The session ends with it: a new one would only go
    /// the same way.
    CutOff(&'static str),
}

/// How often in a row a connection is made that doesn't last.
const TRIES: u32 = 3;
const LASTED: Duration = Duration::from_secs(10);

/// Counts the connections of a session, so that one that breaks off again and
/// again isn't made for ever.
#[derive(Default)]
pub struct Tries {
    made: u32,
    connected: Option<Instant>,
}

impl Tries {
    pub fn connected(&mut self, now: Instant) {
        self.connected = Some(now);
    }

    /// Whether another may be made after the last one. The count starts over
    /// after one that lasted a while, not one that only came to be.
    pub fn another(&mut self, now: Instant) -> bool {
        if self.connected.take().is_some_and(|since| now.duration_since(since) >= LASTED) {
            self.made = 0;
        }
        self.made += 1;
        self.made <= TRIES
    }
}

/// Where the picture and sound go. `Peer` is one, a test's own another.
pub trait Out: Send + Sync {
    fn video(&self, frame: Encoded);
    /// 10 ms of Opus, captured at `at_us` on the same clock as the picture's.
    fn sound(&self, opus: &[u8], at_us: u64);
    /// Whether the friend has asked for a whole picture since this was last
    /// asked, having lost part of one or only just come.
    fn wants_whole(&self) -> bool {
        false
    }
    /// How the picture is doing, each time that changes.
    fn view(&self, _view: View) {}
    /// The encoder of this name has hung in the game that is process `pid`.
    fn hung(&self, _pid: u32, _encoder: &str) {}
    /// Whether one of this name has, in this game. It isn't started again.
    fn has_hung(&self, _pid: u32, _encoder: &str) -> bool {
        false
    }
}

/// What the packets go over: the `Path`, or a test's own line.
pub trait Way: Send + Sync {
    fn send(&self, packet: &[u8]);
    fn send_frame(&self, packets: Vec<Vec<u8>>, k: usize);
    fn setup(&self, epoch: u16, ufrag: &str, pass: &str);
}

impl Way for Path {
    fn send(&self, packet: &[u8]) {
        Path::send(self, packet);
    }

    fn send_frame(&self, packets: Vec<Vec<u8>>, k: usize) {
        Path::send_frame(self, packets, k);
    }

    fn setup(&self, epoch: u16, ufrag: &str, pass: &str) {
        Path::setup(self, epoch, ufrag, pass);
    }
}

// These say nothing of either PC: they are addresses kept for documents
// (RFC 5737), and nothing is ever sent to them.
const HOST: SocketAddr = SocketAddr::V4(SocketAddrV4::new(Ipv4Addr::new(192, 0, 2, 1), 50_000));
const FRIEND: SocketAddr = SocketAddr::V4(SocketAddrV4::new(Ipv4Addr::new(192, 0, 2, 2), 50_000));

const PICTURE: u8 = 114;
const PICTURE_AGAIN: u8 = 115;
const SOUND: u8 = 111;

/// A piece of a picture that was lost and is sent again goes twice, this far
/// apart so that no short run of losses takes both. Asking once more takes the
/// page another trip there and back, and the picture stands still for it.
const APART: Duration = Duration::from_millis(10);

/// What str0m is told for that. It leaves out the 32 bytes that go in front
/// of each piece of a picture: 12 of header and 20 of extensions.
const MTU: usize = 1_168;

/// The longest text either side may say.
const HEAR: usize = 2 * 1024;
const SAY: usize = 16 * 1024;

/// How much may wait to be said. The longest list of characters is a few
/// times 16 KB.
const SAYING: usize = 256 * 1024;

/// How many of the friend's packets may wait. The rest of the queue is kept
/// for the host's own, so a flood can't keep the picture out.
const PACKETS: usize = 512;
const QUEUE: usize = 1_024;

/// How much a friend may send in a second. A page sends up to 200 pads, and a
/// few messages a minute. This many pads at once are taken after a pause, as
/// when the line stood still.
const PADS: u32 = 250;
const PADS_AT_ONCE: f32 = 50.0;
const WORDS: u32 = 10;

/// The packets of a friend that are opened in a second. A page sends 200 pads,
/// answers to them and to the picture, and what it asks for again.
const OPENED: u32 = 1_000;

/// And the bytes of them. A page sends a third of it, and what comes on a
/// channel no one opened is never heard of here, only seen in this.
const OPENED_BYTES: usize = 100_000;

/// A friend who sends this many pads, or more words or packets than may be, for
/// this many seconds in a row is cut off.
const PADS_TOO_MANY: u32 = 2 * PADS;
const TOO_MUCH: u32 = 5;

enum Task {
    Packet(Vec<u8>),
    Meet(IceCreds),
    Video(Encoded),
    Sound(Vec<u8>, u64),
    Say(String),
}

pub struct Peer {
    tasks: SyncSender<Task>,
    shared: Arc<Shared>,
    said: SyncSender<Said>,
}

#[derive(Default)]
struct Shared {
    /// The friend's packets that wait.
    packets: AtomicUsize,
    /// The bytes that wait to be said.
    saying: AtomicUsize,
    wants_whole: AtomicBool,
    up: AtomicBool,
}

impl Peer {
    /// Starts connection `epoch` over `way`, which must be open, and sends the
    /// friend the name and password of this side. Nothing is let in until the
    /// friend's are known (`meet`). It ends when this is dropped.
    pub fn start(
        way: Arc<dyn Way>,
        keys: &Keys,
        friend: &Fingerprint,
        epoch: u16,
    ) -> Result<(Peer, Receiver<Said>), String> {
        let ours = credentials()?;
        way.setup(epoch, &ours.ufrag, &ours.pass);
        let (tasks, to_do) = sync_channel(QUEUE);
        let (said, heard) = sync_channel(QUEUE);
        let shared = Arc::new(Shared::default());
        let link = Link::new(way, keys, *friend, ours, said.clone(), shared.clone());
        std::thread::spawn(move || {
            go_first();
            link.go_on(to_do);
        });
        Ok((Peer { tasks, shared, said }, heard))
    }

    /// Lets the friend's page in, which goes by this name and password.
    pub fn meet(&self, ufrag: &str, pass: &str) -> Result<(), String> {
        let fine = |text: &str| text.bytes().all(|byte| byte.is_ascii_alphanumeric() || byte == b'+' || byte == b'/');
        if !(UFRAG.contains(&ufrag.len()) && PASS.contains(&pass.len()) && fine(ufrag) && fine(pass)) {
            return Err("The friend's side sent a name or password WebRTC can't have.".into());
        }
        let theirs = IceCreds { ufrag: ufrag.into(), pass: pass.into() };
        self.tasks.try_send(Task::Meet(theirs)).map_err(|_| "The connection has ended.".into())
    }

    /// Takes a packet the path heard.
    pub fn take(&self, packet: &[u8]) {
        if self.shared.packets.fetch_add(1, Ordering::Relaxed) >= PACKETS
            || self.tasks.try_send(Task::Packet(packet.to_vec())).is_err()
        {
            self.shared.packets.fetch_sub(1, Ordering::Relaxed);
        }
    }

    /// Says `text` to the page, in order and until it has it.
    pub fn say(&self, text: &str) -> Result<(), String> {
        if text.len() > SAY {
            return Err(format!("{} bytes are too many to say at once.", text.len()));
        }
        let full = || Err("The friend's side isn't taking in what is said.".into());
        if self.shared.saying.fetch_add(text.len(), Ordering::Relaxed) + text.len() > SAYING {
            self.shared.saying.fetch_sub(text.len(), Ordering::Relaxed);
            return full();
        }
        self.tasks.try_send(Task::Say(text.into())).or_else(|_| {
            self.shared.saying.fetch_sub(text.len(), Ordering::Relaxed);
            full()
        })
    }
}

impl Out for Peer {
    fn video(&self, frame: Encoded) {
        if !self.shared.up.load(Ordering::Relaxed) {
            return;
        }
        // The ones after a picture that is left out can't be shown.
        if let Err(TrySendError::Full(_)) = self.tasks.try_send(Task::Video(frame)) {
            self.shared.wants_whole.store(true, Ordering::Relaxed);
        }
    }

    fn sound(&self, opus: &[u8], at_us: u64) {
        if self.shared.up.load(Ordering::Relaxed) {
            let _ = self.tasks.try_send(Task::Sound(opus.to_vec(), at_us));
        }
    }

    fn wants_whole(&self) -> bool {
        self.shared.wants_whole.swap(false, Ordering::Relaxed)
    }

    fn view(&self, view: View) {
        let _ = self.said.try_send(Said::View(view));
    }
}

/// A name and password for one connection. WebRTC's own come from a generator
/// that isn't meant for secrets, so these come from Windows'.
fn credentials() -> Result<IceCreds, String> {
    let mut random = [0; 24];
    getrandom::fill(&mut random).map_err(|why| format!("Windows gave no random numbers: {why}"))?;
    let (ufrag, pass) = random.split_at(6);
    // Six bits to a character, and every one is a character both may have.
    Ok(IceCreds { ufrag: BASE64_STANDARD_NO_PAD.encode(ufrag), pass: BASE64_STANDARD_NO_PAD.encode(pass) })
}

/// Why the connection's thread stops.
enum Over {
    Ended(&'static str),
    CutOff(&'static str),
}

impl From<RtcError> for Over {
    fn from(why: RtcError) -> Over {
        Over::Ended(match why {
            RtcError::RemoteSdp(_) => "the other side's certificate isn't the one in its code",
            RtcError::Dtls(_) => "the encryption couldn't be set up",
            _ => "WebRTC gave up",
        })
    }
}

/// The connection itself, on its own thread.
struct Link {
    rtc: Rtc,
    way: Arc<dyn Way>,
    friend: Fingerprint,
    said: SyncSender<Said>,
    shared: Arc<Shared>,
    pad: ChannelId,
    ctl: ChannelId,
    met: bool,
    /// When the friend's last packet came.
    heard: Instant,
    saying: VecDeque<String>,
    /// What is sent a second time, and when.
    again: VecDeque<(Instant, Vec<u8>)>,
    second: Second,
    /// How many pads are taken now, and since when that is so.
    takes: (f32, Instant),
}

/// What the friend has sent in this second.
struct Second {
    began: Instant,
    packets: u32,
    bytes: usize,
    pads: u32,
    words: u32,
    /// How many seconds before it had too much.
    before: u32,
}

impl Link {
    fn new(
        way: Arc<dyn Way>,
        keys: &Keys,
        friend: Fingerprint,
        ours: IceCreds,
        said: SyncSender<Said>,
        shared: Arc<Shared>,
    ) -> Link {
        let now = Instant::now();
        let mut rtc = config(keys, ours).build(now);
        for (candidate, local) in [(HOST, true), (FRIEND, false)] {
            if let Ok(candidate) = Candidate::host(candidate, "udp") {
                if local {
                    rtc.add_local_candidate(candidate);
                } else {
                    rtc.add_remote_candidate(candidate);
                }
            }
        }
        let (pad, ctl) = describe(&mut rtc.direct_api());
        let second = Second { began: now, packets: 0, bytes: 0, pads: 0, words: 0, before: 0 };
        let takes = (PADS_AT_ONCE, now);
        Link { rtc, way, friend, said, shared, pad, ctl, met: false, heard: now, saying: VecDeque::new(), again: VecDeque::new(), second, takes }
    }

    fn go_on(mut self, to_do: Receiver<Task>) {
        let ended = loop {
            let next = match self.pump(None) {
                Ok(next) => next,
                Err(over) => break over,
            };
            let next = self.again.front().map_or(next, |(at, _)| next.min(*at));
            let done = match to_do.recv_timeout(next.saturating_duration_since(Instant::now())) {
                Ok(task) => self.take(task),
                Err(RecvTimeoutError::Timeout) => self.rtc.handle_input(Input::Timeout(Instant::now())).map_err(Over::from),
                Err(RecvTimeoutError::Disconnected) => Err(Over::Ended("this side ended it")),
            };
            if let Err(over) = done {
                break over;
            }
        };
        self.shared.up.store(false, Ordering::Relaxed);
        // Tells the page, so it needn't find out by waiting.
        if self.rtc.close().is_ok() {
            let _ = self.pump(None);
        }
        // This one is waited with until there is room for it, since a session
        // that never hears of it would go on without a connection.
        let _ = self.said.send(match ended {
            Over::Ended(why) => Said::Closed(why),
            Over::CutOff(why) => Said::CutOff(why),
        });
    }

    fn take(&mut self, task: Task) -> Result<(), Over> {
        let now = Instant::now();
        match task {
            Task::Packet(packet) => {
                self.shared.packets.fetch_sub(1, Ordering::Relaxed);
                self.second.packets += 1;
                self.second.bytes += packet.len();
                // The line was gone. Left to ask for a whole picture itself, the
                // page stood still for 1.2 s after a cut of one second.
                if now.duration_since(std::mem::replace(&mut self.heard, now)) >= SILENCE {
                    self.shared.wants_whole.store(true, Ordering::Relaxed);
                }
                self.count()?;
                if !self.met || self.second.packets > OPENED || self.second.bytes > OPENED_BYTES {
                    return Ok(());
                }
                let Ok(contents) = packet.as_slice().try_into() else { return Ok(()) };
                let input = Input::Receive(now, Receive { proto: Protocol::Udp, source: FRIEND, destination: HOST, contents });
                if self.rtc.accepts(&input) {
                    self.rtc.handle_input(input)?;
                }
            }
            Task::Meet(theirs) if !self.met => {
                self.met = true;
                let mut api = self.rtc.direct_api();
                api.set_remote_ice_credentials(theirs);
                api.set_remote_fingerprint(str0m::config::Fingerprint {
                    hash_func: "sha-256".into(),
                    bytes: self.friend.0.to_vec(),
                });
                api.start_dtls(false)?;
                api.start_sctp(false);
                self.rtc.handle_input(Input::Timeout(now))?;
            }
            Task::Meet(_) => {}
            Task::Video(frame) => {
                let zero = MediaTime::from_millis(0);
                let time = MediaTime::from_90khz(frame.at_us * 9 / 100);
                if let Some(writer) = self.rtc.writer("v".into()) {
                    // Shown as soon as it is there, not held back to even out
                    // what comes late.
                    writer.playout_delay(zero, zero).write(PICTURE.into(), now, time, frame.bytes)?;
                }
                self.rtc.handle_input(Input::Timeout(now))?;
                self.pump(Some(frame.k))?;
            }
            Task::Sound(opus, at_us) => {
                let time = MediaTime::new(at_us * 48 / 1_000, Frequency::FORTY_EIGHT_KHZ);
                if let Some(writer) = self.rtc.writer("a".into()) {
                    writer.write(SOUND.into(), now, time, opus)?;
                }
                self.rtc.handle_input(Input::Timeout(now))?;
            }
            Task::Say(text) => self.saying.push_back(text),
        }
        Ok(())
    }

    /// Sends what WebRTC has to send and hears what it has to say, and gives
    /// when it next wants to be woken. What goes out right after a picture is
    /// that picture, and with `frame` is sent as one.
    fn pump(&mut self, frame: Option<usize>) -> Result<Instant, Over> {
        self.say_more()?;
        while self.again.front().is_some_and(|(at, _)| *at <= Instant::now()) {
            if let Some((_, packet)) = self.again.pop_front() {
                self.way.send(&packet);
            }
        }
        let mut packets = Vec::new();
        let next = loop {
            match self.rtc.poll_output()? {
                Output::Transmit(out) if frame.is_some() => packets.push(out.contents.to_vec()),
                Output::Transmit(out) => {
                    self.way.send(&out.contents);
                    // Words that are lost come again only after a second or
                    // more, so they all go twice. The page drops the second.
                    if out.contents.first().is_some_and(|first| DTLS.contains(first)) {
                        self.way.send(&out.contents);
                    }
                    if repeats(&out.contents) {
                        self.again.push_back((Instant::now() + APART, out.contents.to_vec()));
                    }
                }
                Output::Event(event) => self.hear(event)?,
                Output::Timeout(next) => break next,
            }
        };
        if let (Some(k), false) = (frame, packets.is_empty()) {
            self.way.send_frame(packets, k);
        }
        Ok(next)
    }

    /// Hands WebRTC as much of what waits to be said as it takes.
    fn say_more(&mut self) -> Result<(), Over> {
        while let Some(text) = self.saying.front() {
            let Some(mut channel) = self.rtc.channel(self.ctl) else { break };
            if !channel.write(false, text.as_bytes())? {
                break;
            }
            self.shared.saying.fetch_sub(text.len(), Ordering::Relaxed);
            self.saying.pop_front();
        }
        Ok(())
    }

    fn hear(&mut self, event: Event) -> Result<(), Over> {
        match event {
            Event::Connected => {
                self.shared.wants_whole.store(true, Ordering::Relaxed);
                self.shared.up.store(true, Ordering::Relaxed);
                let _ = self.said.try_send(Said::Connected);
            }
            Event::KeyframeRequest(_) => self.shared.wants_whole.store(true, Ordering::Relaxed),
            Event::ChannelData(data) if data.id == self.pad => {
                self.second.pads += 1;
                self.count()?;
                // Sixteen bytes, as core/coop/pad.rs lays them out.
                if data.binary && data.data.len() == 16 && self.takes_pad() {
                    let _ = self.said.try_send(Said::Pad(data.data));
                }
            }
            Event::ChannelData(data) if data.id == self.ctl => {
                self.second.words += 1;
                self.count()?;
                if !data.binary && data.data.len() <= HEAR && self.second.words <= WORDS {
                    if let Ok(text) = String::from_utf8(data.data) {
                        let _ = self.said.try_send(Said::Ctl(text));
                    }
                }
            }
            Event::ChannelOpen(id, _) if id != self.pad && id != self.ctl => return Err(Over::CutOff("the other side opened a channel of its own")),
            // WebRTC closes the channel of a text longer than `HEAR`, and what
            // is said after it would come to nothing.
            Event::ChannelClose(_) => return Err(Over::Ended("a channel was closed")),
            Event::IceConnectionStateChange(IceConnectionState::Disconnected) => return Err(Over::Ended("the page stopped answering")),
            Event::Closed => return Err(Over::Ended("the page ended it")),
            _ => {}
        }
        Ok(())
    }

    /// Whether one more pad is taken. They are let through evenly, so that one
    /// who sends too many has a pad that is a little late and not one that
    /// stands still for the rest of each second.
    fn takes_pad(&mut self) -> bool {
        let now = Instant::now();
        let (left, since) = self.takes;
        let left = (left + now.duration_since(since).as_secs_f32() * PADS as f32).min(PADS_AT_ONCE);
        let taken = left >= 1.0;
        self.takes = (if taken { left - 1.0 } else { left }, now);
        taken
    }

    /// Starts a new second when it is time, and cuts off a friend who keeps
    /// sending too much.
    fn count(&mut self) -> Result<(), Over> {
        let second = &mut self.second;
        let past = second.began.elapsed().as_secs();
        if past == 0 {
            return Ok(());
        }
        let too_much = second.pads > PADS_TOO_MANY || second.words > WORDS || second.packets > OPENED || second.bytes > OPENED_BYTES;
        let before = if too_much && past == 1 { second.before + 1 } else { 0 };
        self.second = Second { began: Instant::now(), packets: 0, bytes: 0, pads: 0, words: 0, before };
        if before >= TOO_MUCH {
            Err(Over::CutOff("the other side sent far too much"))
        } else {
            Ok(())
        }
    }
}

/// Whether a packet is a piece of a picture that is sent again. Its kind is in
/// the clear, with a bit of its own on top (RFC 3550, section 5.1).
fn repeats(packet: &[u8]) -> bool {
    matches!(packet, [first, kind, ..] if first >> 6 == 2 && kind & 0x7F == PICTURE_AGAIN)
}

fn config(keys: &Keys, ours: IceCreds) -> RtcConfig {
    let mut config = Rtc::builder()
        .set_dtls_cert(keys.cert.clone())
        .set_local_ice_credentials(ours)
        .set_mtu(MTU..=usize::MAX)
        .set_sctp_max_message_size(HEAR as u32)
        .set_extension(6, Extension::PlayoutDelay)
        .clear_codecs();
    let codecs = config.codec_config();
    // Main profile at level 3.2, which is 720p at 60 pictures a second.
    codecs.add_h264(PICTURE.into(), Some(PICTURE_AGAIN.into()), true, 0x4D_00_20);
    codecs.enable_opus(true, false);
    config
}

/// Sets out what is sent, as in the table at the top.
fn describe(api: &mut DirectApi) -> (ChannelId, ChannelId) {
    api.set_ice_controlling(true);
    api.declare_media("v".into(), MediaKind::Video);
    api.declare_stream_tx(1001.into(), Some(1002.into()), "v".into(), None);
    api.declare_media("a".into(), MediaKind::Audio);
    api.declare_stream_tx(1003.into(), None, "a".into(), None);
    let pad = api.create_data_channel(ChannelConfig {
        label: "pad".into(),
        ordered: false,
        reliability: Reliability::MaxRetransmits { retransmits: 0 },
        negotiated: Some(0),
        ..Default::default()
    });
    let ctl = api.create_data_channel(ChannelConfig { label: "ctl".into(), negotiated: Some(1), ..Default::default() });
    (pad, ctl)
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]
mod tests {
    use super::*;
    use std::collections::HashSet;
    use std::sync::mpsc::{channel, Sender};

    /// The most WebRTC puts in one packet. With the path's envelope and IPv6 it
    /// comes to 1,254 bytes, which every home connection carries whole.
    const PACKET: usize = 1_200;

    #[test]
    fn each_session_has_a_certificate_of_its_own_that_webrtc_names_the_same_way() {
        let (one, other) = (Keys::new().unwrap(), Keys::new().unwrap());
        assert!(one.fingerprint() != other.fingerprint());
        let mut rtc = Rtc::builder().set_dtls_cert(one.cert.clone()).build(Instant::now());
        let named = rtc.direct_api().local_dtls_fingerprint().clone();
        assert_eq!((named.hash_func.as_str(), named.bytes.as_slice()), ("sha-256", one.fingerprint().0.as_slice()));
    }

    #[test]
    fn no_two_connections_share_a_name_or_password() {
        let mut seen = HashSet::new();
        for _ in 0..10_000 {
            let made = credentials().unwrap();
            assert_eq!((made.ufrag.len(), made.pass.len()), (8, 24), "48 and 144 bits");
            assert!(UFRAG.contains(&made.ufrag.len()) && PASS.contains(&made.pass.len()));
            assert!(seen.insert(made.ufrag) && seen.insert(made.pass));
        }
    }

    /// The two mistakes that would let a stranger in, neither of which any
    /// other test here would notice.
    #[test]
    fn the_checks_are_never_switched_off_nor_the_password_left_to_webrtc() {
        let source = include_str!("peer.rs");
        for never in [concat!("IceCreds", "::new"), concat!("set_fingerprint", "_verification")] {
            assert!(!source.contains(never), "{never}");
        }
    }

    /// What the host's side sent, for the page's thread.
    enum Sent {
        Packets(Vec<Vec<u8>>),
        Setup(String, String),
    }

    struct Wire(Sender<Sent>);

    impl Way for Wire {
        fn send(&self, packet: &[u8]) {
            let _ = self.0.send(Sent::Packets(vec![packet.to_vec()]));
        }

        fn send_frame(&self, packets: Vec<Vec<u8>>, k: usize) {
            assert_eq!(k, 5, "as the picture said");
            let longest = packets.iter().map(Vec::len).max().unwrap();
            assert!(longest <= PACKET, "{longest}");
            let _ = self.0.send(Sent::Packets(packets));
        }

        fn setup(&self, _epoch: u16, ufrag: &str, pass: &str) {
            let _ = self.0.send(Sent::Setup(ufrag.into(), pass.into()));
        }
    }

    /// The friend's page, played by WebRTC in Rust.
    struct Page {
        rtc: Rtc,
        sent: Receiver<Sent>,
        pad: ChannelId,
        ctl: ChannelId,
        up: bool,
        pictures: Vec<Vec<u8>>,
        sounds: usize,
        words: Vec<String>,
        /// How many pieces of a picture it loses next.
        loses: usize,
        /// Those that came again, and when.
        again: Vec<(Instant, Vec<u8>)>,
        /// Every packet that went either way.
        on_the_wire: Vec<Vec<u8>>,
    }

    impl Page {
        fn new(keys: &Keys, host: &Fingerprint, sent: Receiver<Sent>) -> (Page, IceCreds) {
            let ours = credentials().unwrap();
            let mut rtc = config(keys, ours.clone()).set_sctp_max_message_size(SAY as u32).build(Instant::now());
            rtc.add_local_candidate(Candidate::host(FRIEND, "udp").unwrap());
            let mut api = rtc.direct_api();
            api.set_ice_controlling(false);
            api.declare_media("v".into(), MediaKind::Video);
            api.expect_stream_rx(1001.into(), Some(1002.into()), "v".into(), None);
            api.declare_media("a".into(), MediaKind::Audio);
            api.expect_stream_rx(1003.into(), None, "a".into(), None);
            let open = |api: &mut DirectApi, id| {
                api.create_data_channel(ChannelConfig { negotiated: Some(id), ordered: id == 1, ..Default::default() })
            };
            let (pad, ctl) = (open(&mut api, 0), open(&mut api, 1));
            let Ok(Sent::Setup(ufrag, pass)) = sent.recv() else { panic!("the set-up comes first") };
            api.set_remote_ice_credentials(IceCreds { ufrag, pass });
            api.set_remote_fingerprint(str0m::config::Fingerprint {
                hash_func: "sha-256".into(),
                bytes: host.0.to_vec(),
            });
            api.start_dtls(true).unwrap();
            api.start_sctp(true);
            rtc.add_remote_candidate(Candidate::host(HOST, "udp").unwrap());
            let page =
                Page { rtc, sent, pad, ctl, up: false, pictures: Vec::new(), sounds: 0, words: Vec::new(), loses: 0, again: Vec::new(), on_the_wire: Vec::new() };
            (page, ours)
        }

        /// Runs until `done` or for `long` at most, and says which.
        fn run(&mut self, peer: &Peer, long: Duration, mut done: impl FnMut(&mut Page) -> bool) -> bool {
            let until = Instant::now() + long;
            while Instant::now() < until {
                if done(self) {
                    return true;
                }
                loop {
                    match self.rtc.poll_output() {
                        Ok(Output::Transmit(out)) => {
                            peer.take(&out.contents);
                            self.on_the_wire.push(out.contents.to_vec());
                        }
                        Ok(Output::Event(Event::Connected)) => self.up = true,
                        Ok(Output::Event(Event::MediaData(media))) if media.mid == "v".into() => {
                            self.pictures.push(media.data.to_vec());
                        }
                        Ok(Output::Event(Event::MediaData(_))) => self.sounds += 1,
                        Ok(Output::Event(Event::ChannelData(data))) => {
                            self.words.push(String::from_utf8(data.data).unwrap());
                        }
                        Ok(Output::Event(_)) => {}
                        Ok(Output::Timeout(_)) | Err(_) => break,
                    }
                }
                let packets = match self.sent.recv_timeout(Duration::from_millis(5)) {
                    Ok(Sent::Packets(packets)) => packets,
                    _ => Vec::new(),
                };
                self.on_the_wire.extend(packets.iter().cloned());
                for packet in &packets {
                    if self.loses > 0 && packet.len() > 1_000 {
                        self.loses -= 1;
                        continue;
                    }
                    if repeats(packet) {
                        self.again.push((Instant::now(), packet.clone()));
                    }
                    let contents = packet.as_slice().try_into().unwrap();
                    let from = Receive { proto: Protocol::Udp, source: HOST, destination: FRIEND, contents };
                    let _ = self.rtc.handle_input(Input::Receive(Instant::now(), from));
                }
                let _ = self.rtc.handle_input(Input::Timeout(Instant::now()));
            }
            done(self)
        }

        fn write(&mut self, channel: ChannelId, binary: bool, bytes: &[u8]) -> bool {
            self.rtc.channel(channel).is_some_and(|mut channel| channel.write(binary, bytes).unwrap_or(false))
        }
    }

    const LONG: Duration = Duration::from_secs(10);

    fn joined() -> (Peer, Receiver<Said>, Page) {
        let (host, friend) = (Keys::new().unwrap(), Keys::new().unwrap());
        let (wire, sent) = channel();
        let (peer, said) = Peer::start(Arc::new(Wire(wire)), &host, &friend.fingerprint(), 1).unwrap();
        let (mut page, theirs) = Page::new(&friend, &host.fingerprint(), sent);
        peer.meet(&theirs.ufrag, &theirs.pass).unwrap();
        assert!(page.run(&peer, LONG, |page| page.up && page.rtc.channel(page.ctl).is_some()));
        assert!(matches!(said.recv_timeout(LONG), Ok(Said::Connected)));
        (peer, said, page)
    }

    /// One whole picture as an encoder gives it, `long` bytes of it picture.
    fn whole(long: usize) -> Vec<u8> {
        let mut bytes = vec![0, 0, 0, 1, 0x67, 0x4D, 0, 0x20, 0, 0, 0, 1, 0x68, 0xEE, 0, 0, 0, 1, 0x65];
        bytes.extend((0..long).map(|at| (at % 251 + 1) as u8));
        bytes
    }

    #[test]
    fn picture_sound_pad_and_words_all_arrive() {
        let (peer, said, mut page) = joined();
        assert!(peer.wants_whole(), "a friend who has only just come needs a whole picture");
        assert!(!peer.wants_whole());

        for at in 0..3 {
            peer.video(Encoded { bytes: whole(20_000), at_us: 1_000_000 + at * 16_667, key: true, k: 5 });
            peer.sound(&[0xF8, 0xFF, 0xFE], 1_000_000 + at * 10_000);
        }
        peer.say("{\"t\":\"pong\"}").unwrap();
        assert!(page.run(&peer, LONG, |page| page.pictures.len() == 3 && page.sounds == 3 && page.words.len() == 1));
        assert!(page.pictures[0].ends_with(&whole(20_000)[19..]), "byte for byte");
        assert_eq!(page.words, ["{\"t\":\"pong\"}"]);

        let (pad, ctl) = (page.pad, page.ctl);
        assert!(page.write(pad, true, &[7; 16]) && page.write(ctl, false, b"hello"));
        // None of these is one, so none is passed on.
        assert!(page.write(pad, true, &[7; 17]) && page.write(pad, false, b"sixteen letters!"));
        assert!(page.write(ctl, true, b"bytes"));
        page.run(&peer, Duration::from_millis(300), |_| false);
        let mut heard = (0, 0);
        for what in said.try_iter() {
            match what {
                Said::Pad(pad) => heard.0 += usize::from(pad == [7; 16]),
                Said::Ctl(text) => heard.1 += usize::from(text == "hello"),
                _ => panic!("nothing else was said"),
            }
        }
        assert_eq!(heard, (1, 1));
    }

    /// The page asks for one itself, but up to a second later.
    #[test]
    fn a_friend_who_was_silent_gets_a_whole_picture_unasked() {
        let (peer, _said, mut page) = joined();
        let pad = page.pad;
        let mut plays = |long| {
            page.run(&peer, long, |page| {
                page.write(pad, true, &[7; 16]);
                false
            });
            peer.wants_whole()
        };
        plays(Duration::from_millis(100));
        // A busy PC may hold the pads up once, but not each time.
        assert!((0..5).any(|_| !plays(Duration::from_millis(500))), "not while the pads come");
        std::thread::sleep(SILENCE + Duration::from_millis(30));
        assert!(plays(Duration::from_millis(100)));
        assert!((0..5).any(|_| !plays(Duration::from_millis(500))), "once");
    }

    /// The page asks for a lost piece again, and gets it twice.
    #[test]
    fn a_piece_that_was_lost_is_sent_again_twice() {
        let (peer, _said, mut page) = joined();
        let picture = |at: u64| Encoded { bytes: whole(20_000), at_us: 1_000_000 + at * 16_667, key: true, k: 5 };
        peer.video(picture(0));
        assert!(page.run(&peer, LONG, |page| page.pictures.len() == 1));

        page.loses = 1;
        peer.video(picture(1));
        peer.video(picture(2));
        assert!(page.run(&peer, LONG, |page| page.pictures.len() == 3), "whole again");
        page.run(&peer, Duration::from_millis(100), |_| false);
        assert_eq!(page.again.len(), 2);
        assert_eq!(page.again[0].1, page.again[1].1);
        assert!(page.again[1].0 - page.again[0].0 >= APART / 2);
    }

    #[test]
    fn a_certificate_other_than_the_codes_never_connects() {
        for swap_host in [false, true] {
            let (host, friend, other) = (Keys::new().unwrap(), Keys::new().unwrap(), Keys::new().unwrap());
            let (wire, sent) = channel();
            let expected = if swap_host { &friend } else { &other };
            let (peer, said) = Peer::start(Arc::new(Wire(wire)), &host, &expected.fingerprint(), 1).unwrap();
            let named = if swap_host { &other } else { &host };
            let (mut page, theirs) = Page::new(&friend, &named.fingerprint(), sent);
            peer.meet(&theirs.ufrag, &theirs.pass).unwrap();
            page.run(&peer, Duration::from_secs(2), |page| {
                peer.video(Encoded { bytes: whole(2_000), at_us: 1, key: true, k: 5 });
                !page.pictures.is_empty()
            });
            assert!(page.pictures.is_empty() && page.words.is_empty());
            assert!(!said.try_iter().any(|what| matches!(what, Said::Connected | Said::Pad(_) | Said::Ctl(_))));
        }
    }

    #[test]
    fn nothing_is_let_in_before_the_friends_name_is_known() {
        let (host, friend) = (Keys::new().unwrap(), Keys::new().unwrap());
        let (wire, sent) = channel();
        let (peer, _said) = Peer::start(Arc::new(Wire(wire)), &host, &friend.fingerprint(), 1).unwrap();
        let (mut page, _) = Page::new(&friend, &host.fingerprint(), sent);
        assert!(!page.run(&peer, Duration::from_secs(1), |page| page.up));
        assert!(page.sent.try_recv().is_err(), "and not a packet goes out");
        for (ufrag, pass) in [("abc", "aaaaaaaaaaaaaaaaaaaaaa"), ("abcd", "short"), ("ab\ncd", "aaaaaaaaaaaaaaaaaaaaaa")] {
            assert!(peer.meet(ufrag, pass).is_err());
        }
    }

    #[test]
    fn more_than_a_friend_may_send_is_left_out_and_then_cut_off() {
        let (peer, said, mut page) = joined();
        let pad = page.pad;
        let began = Instant::now();
        let mut heard = 0;
        let mut ended = None;
        page.run(&peer, LONG, |page| {
            for _ in 0..100 {
                page.write(pad, true, &[7; 16]);
            }
            for what in said.try_iter() {
                match what {
                    Said::Pad(_) => heard += 1,
                    Said::CutOff(why) => ended = Some(why),
                    _ => {}
                }
            }
            ended.is_some()
        });
        assert_eq!(ended, Some("the other side sent far too much"));
        let seconds = began.elapsed().as_secs() as u32 + 1;
        assert!(seconds <= 8, "{seconds}");
        // The second it began in and the one it ended in may not be whole.
        assert!(heard <= PADS * (seconds + 1), "{heard} in {seconds} s");
    }

    /// Each round is a flood that no one has to look at, then one pad. What is
    /// over the limit of a second is let go unopened, or a flood would keep
    /// this PC busy for the five seconds until it ends the connection.
    #[test]
    fn packets_over_the_limit_of_a_second_are_never_opened() {
        // The first goes over the number of packets and far from the bytes, the
        // second the other way round.
        for (many, long) in [(400, 1), (30, PACKET)] {
            let (peer, said, mut page) = joined();
            let pad = page.pad;
            let began = Instant::now();
            let (mut written, mut heard) = (0u8, 0);
            while began.elapsed() < Duration::from_secs(3) {
                for _ in 0..many {
                    peer.take(&vec![0; long]);
                }
                // The pad must not be one there was no room for.
                while peer.shared.packets.load(Ordering::Relaxed) > 0 {
                    std::thread::sleep(Duration::from_millis(1));
                }
                written += 1;
                assert!(page.write(pad, true, &[written; 16]));
                page.run(&peer, Duration::from_millis(50), |_| false);
                // One that was let go is sent again, and may be heard later.
                heard += u8::from(said.try_iter().any(|what| matches!(what, Said::Pad(pad) if pad == [written; 16])));
            }
            assert!(heard > 0 && heard < written / 2, "{many} packets of {long}: {heard} of {written} pads heard");
        }
    }

    /// How the connection ended, if it has.
    fn ended(said: &Receiver<Said>) -> Option<&'static str> {
        said.try_iter().find_map(|what| if let Said::CutOff(why) = what { Some(why) } else { None })
    }

    /// A controller at 250 Hz, whose page repeats each state besides.
    #[test]
    fn a_page_that_sends_half_again_too_many_pads_plays_on_evenly() {
        let (peer, said, mut page) = joined();
        let pad = page.pad;
        let (began, mut written) = (Instant::now(), 0);
        let mut heard = Vec::new();
        page.run(&peer, Duration::from_secs(7), |page| {
            while f64::from(written) < began.elapsed().as_secs_f64() * 375.0 {
                page.write(pad, true, &[7; 16]);
                written += 1;
            }
            for what in said.try_iter() {
                match what {
                    Said::Pad(_) => heard.push(Instant::now()),
                    Said::Closed(why) | Said::CutOff(why) => panic!("{why}"),
                    _ => {}
                }
            }
            false
        });
        assert!((1_600..=1_810).contains(&heard.len()), "{} of {written}", heard.len());
        let longest = heard.windows(2).map(|two| two[1] - two[0]).max().unwrap();
        assert!(longest < Duration::from_millis(300), "{longest:?}");
    }

    #[test]
    fn a_channel_of_the_friends_own_ends_it() {
        let (peer, said, mut page) = joined();
        let own = page.rtc.direct_api().create_data_channel(ChannelConfig { label: "own".into(), negotiated: None, ..Default::default() });
        let mut why = None;
        page.run(&peer, Duration::from_secs(5), |page| {
            for _ in 0..50 {
                page.write(own, true, &[7; 16]);
            }
            why = why.or(ended(&said));
            why.is_some()
        });
        assert!(why.is_some_and(|why| why.ends_with("a channel of its own")), "{why:?}");
    }

    /// WebRTC says nothing of what comes on one that was never opened, so
    /// only the packets tell of it.
    #[test]
    fn a_flood_on_a_channel_that_was_never_opened_ends_it_too() {
        let (peer, said, mut page) = joined();
        let own = page.rtc.direct_api().create_data_channel(ChannelConfig { negotiated: Some(5), ordered: false, ..Default::default() });
        let (mut why, mut others) = (None, 0);
        // Five seconds, and as many again after one in which the PC is too busy
        // to flood.
        page.run(&peer, 3 * LONG, |page| {
            for _ in 0..100 {
                page.write(own, true, &[7; 16]);
            }
            for what in said.try_iter() {
                match what {
                    Said::CutOff(reason) => why = Some(reason),
                    _ => others += 1,
                }
            }
            why.is_some()
        });
        assert_eq!((why, others), (Some("the other side sent far too much"), 0));
    }

    #[test]
    fn a_text_longer_than_any_of_ours_isnt_heard_and_ends_it() {
        let (peer, said, mut page) = joined();
        let ctl = page.ctl;
        assert!(page.write(ctl, false, &[b'a'; HEAR]) && page.write(ctl, false, &[b'b'; HEAR + 1]));
        let (mut heard, mut ends) = (Vec::new(), None);
        page.run(&peer, LONG, |_| {
            for what in said.try_iter() {
                match what {
                    Said::Ctl(text) => heard.push(text),
                    Said::Closed(why) => ends = Some(why),
                    _ => {}
                }
            }
            ends.is_some()
        });
        assert!(ends.is_some() && heard == ["a".repeat(HEAR)], "{} texts, ended: {ends:?}", heard.len());
    }

    /// Without its words or its pad a connection would go on for nothing.
    #[test]
    fn a_channel_the_page_closes_ends_it() {
        let (peer, said, mut page) = joined();
        let ctl = page.ctl;
        page.rtc.direct_api().close_data_channel(ctl);
        let mut ends = None;
        page.run(&peer, LONG, |_| {
            ends = ends.or(said.try_iter().find_map(|what| if let Said::Closed(why) = what { Some(why) } else { None }));
            ends.is_some()
        });
        assert_eq!(ends, Some("a channel was closed"));
    }

    #[test]
    fn more_words_than_may_be_are_left_out() {
        let (peer, said, mut page) = joined();
        let ctl = page.ctl;
        for _ in 0..100 {
            page.write(ctl, false, b"hello");
        }
        page.run(&peer, Duration::from_millis(500), |_| false);
        let heard = said.try_iter().filter(|what| matches!(what, Said::Ctl(_))).count() as u32;
        // They may come on both sides of the turn of a second.
        assert!((WORDS..=2 * WORDS).contains(&heard), "{heard}");
    }

    /// While the connection's thread is busy.
    #[test]
    fn a_flood_leaves_room_for_the_hosts_own() {
        let (tasks, to_do) = sync_channel(QUEUE);
        let shared = Arc::new(Shared::default());
        shared.up.store(true, Ordering::Relaxed);
        let peer = Peer { tasks, shared, said: sync_channel(1).0 };
        for _ in 0..10_000 {
            peer.take(&[0; 40]);
        }
        peer.video(Encoded { bytes: vec![0], at_us: 1, key: true, k: 5 });
        assert!(!peer.wants_whole(), "the picture had room");
        let waiting: Vec<_> = to_do.try_iter().collect();
        assert_eq!((waiting.len(), waiting.iter().filter(|task| matches!(task, Task::Packet(_))).count()), (PACKETS + 1, PACKETS));
    }

    /// C20: 50,000 packets in each second, real ones among them.
    #[test]
    fn a_flood_of_packets_ends_it_and_nothing_piles_up() {
        flood(Duration::from_secs(8));
    }

    #[test]
    #[ignore = "a minute, and it measures the memory of the whole program"]
    fn a_minute_of_a_flood_takes_no_more_memory() {
        flood(Duration::from_secs(2));
        let before = memory();
        flood(Duration::from_secs(60));
        let grown = memory().saturating_sub(before);
        println!("{} KB more", grown / 1024);
        assert!(grown < 8 << 20, "{grown} bytes more");
    }

    fn memory() -> u64 {
        let this = sysinfo::Pid::from_u32(std::process::id());
        let mut system = sysinfo::System::new();
        system.refresh_processes(sysinfo::ProcessesToUpdate::Some(&[this]), true);
        system.process(this).unwrap().memory()
    }

    /// Goes on for `long`, through as many connections as that ends.
    fn flood(long: Duration) {
        let until = Instant::now() + long;
        let (mut sent, mut ends, mut most) = (0u64, 0, 0);
        while Instant::now() < until {
            let (peer, said, mut page) = joined();
            let pad = page.pad;
            let from = page.on_the_wire.len();
            page.write(pad, true, &[7; 16]);
            page.run(&peer, Duration::from_millis(50), |_| false);
            let real = page.on_the_wire[from..].iter().find(|packet| DTLS.contains(&packet[0])).unwrap().clone();
            let began = Instant::now();
            let mut here = 0u64;
            let why = loop {
                if let Some(why) = ended(&said) {
                    break Some(why);
                }
                if Instant::now() >= until || began.elapsed() > Duration::from_secs(8) {
                    break None;
                }
                while here < began.elapsed().as_millis() as u64 * 50 {
                    here += 1;
                    let packet = match here % 3 {
                        0 => real.clone(),
                        1 => vec![0x80; 1_200],
                        _ => here.to_le_bytes().repeat(5),
                    };
                    peer.take(&packet);
                }
                most = most.max(peer.shared.packets.load(Ordering::Relaxed));
                std::thread::sleep(Duration::from_millis(1));
            };
            sent += here;
            if let Some(why) = why {
                ends += 1;
                assert_eq!(why, "the other side sent far too much");
                assert!(began.elapsed() < Duration::from_secs(8), "{:?}", began.elapsed());
            }
        }
        println!("{sent} packets, cut off {ends} times, {most} waited at most");
        assert!(most <= PACKETS + 1 && (ends > 0 || long < Duration::from_secs(8)), "{most} waited, cut off {ends} times");
    }

    /// C6: what is said is encrypted both ways.
    #[test]
    fn no_name_and_no_figure_can_be_read_on_the_way() {
        const NAME: &str = "Quetzalcoatlus of Marker Lane";
        let figure = BASE64_STANDARD_NO_PAD.encode((0..1_024).map(|at| (at * 7 % 251) as u8).collect::<Vec<_>>());
        let (peer, said, mut page) = joined();
        let ctl = page.ctl;
        peer.say(&format!("{{\"name\":\"{NAME}\",\"figure\":\"{figure}\"}}")).unwrap();
        assert!(page.write(ctl, false, format!("{{\"name\":\"{NAME}\",\"figure\":\"{figure}\"}}").as_bytes()));
        let mut heard = false;
        assert!(page.run(&peer, LONG, |page| {
            heard |= said.try_iter().any(|what| matches!(what, Said::Ctl(text) if text.contains(NAME) && text.contains(&figure)));
            heard && page.words.iter().any(|text| text.contains(NAME) && text.contains(&figure))
        }), "both came whole");
        let has = |packet: &[u8], part: &[u8]| packet.windows(part.len()).any(|found| found == part);
        assert!(page.on_the_wire.len() > 10);
        for packet in &page.on_the_wire {
            assert!(!has(packet, &NAME.as_bytes()[..12]) && !has(packet, b"figure"));
            // Any piece of the figure, wherever a packet begins with it.
            assert!((0..figure.len() - 16).step_by(16).all(|at| !has(packet, &figure.as_bytes()[at..at + 16])));
        }
    }

    #[test]
    fn a_connection_that_never_lasts_is_not_made_for_ever() {
        let began = Instant::now();
        let after = |seconds| began + Duration::from_secs(seconds);
        let mut tries = Tries::default();
        assert!((0..TRIES).all(|_| tries.another(began)));
        assert!(!tries.another(began));

        let mut tries = Tries::default();
        for turn in 0..u64::from(TRIES) {
            assert!(tries.another(after(turn * 6)));
            tries.connected(after(turn * 6));
        }
        assert!(!tries.another(after(18)), "one that comes to be and is ended five seconds later counts too");

        let mut tries = Tries::default();
        for turn in 0..50 {
            assert!(tries.another(after(turn * 20)), "after ones that lasted");
            tries.connected(after(turn * 20));
        }
    }

    #[test]
    fn what_waits_to_be_said_has_a_limit() {
        let (host, friend) = (Keys::new().unwrap(), Keys::new().unwrap());
        let (wire, _sent) = channel();
        let (peer, _said) = Peer::start(Arc::new(Wire(wire)), &host, &friend.fingerprint(), 1).unwrap();
        assert!(peer.say(&"a".repeat(SAY + 1)).is_err());
        let text = "a".repeat(SAY);
        let taken = (0..100).take_while(|_| peer.say(&text).is_ok()).count();
        assert_eq!(taken, SAYING / SAY);
    }

    #[test]
    fn a_page_hears_of_the_end_at_once() {
        let (peer, _said, mut page) = joined();
        let packets = {
            let Peer { tasks, shared, said } = peer;
            drop((tasks, said));
            let until = Instant::now() + LONG;
            let mut packets = Vec::new();
            while Arc::strong_count(&shared) > 1 && Instant::now() < until {
                packets.extend(page.sent.recv_timeout(Duration::from_millis(5)));
            }
            packets.extend(page.sent.try_iter());
            packets
        };
        let mut ended = false;
        for sent in packets {
            let Sent::Packets(packets) = sent else { continue };
            for packet in packets {
                let contents = packet.as_slice().try_into().unwrap();
                let from = Receive { proto: Protocol::Udp, source: HOST, destination: FRIEND, contents };
                let _ = page.rtc.handle_input(Input::Receive(Instant::now(), from));
                while let Ok(Output::Event(_) | Output::Transmit(_)) = page.rtc.poll_output() {}
                ended |= !page.rtc.is_alive() || !page.rtc.is_connected();
            }
        }
        assert!(ended);
    }

    /// Packets that are nearly right, since ones that are only noise are
    /// turned away at the door. A panic here would close Omoio.
    #[test]
    fn broken_packets_change_nothing() {
        broken_packets(Duration::from_secs(3));
    }

    #[test]
    #[ignore = "the long run of the test above, a minute"]
    fn broken_packets_change_nothing_for_a_minute() {
        broken_packets(Duration::from_secs(60));
    }

    fn broken_packets(long: Duration) {
        let (peer, said, mut page) = joined();
        let mut random = 0x2545_F491_4F6C_DD1D_u64;
        let mut roll = move |below: usize| {
            random ^= random << 13;
            random ^= random >> 7;
            random ^= random << 17;
            (random % below as u64) as usize
        };
        let (pad, ctl) = (page.pad, page.ctl);
        let mut real: Vec<Vec<u8>> = Vec::new();
        let until = Instant::now() + long;
        let mut sent = 0u64;
        while Instant::now() < until {
            page.write(pad, true, &[7; 16]);
            if roll(100) == 0 {
                page.write(ctl, false, b"hello");
            }
            let _ = page.rtc.handle_input(Input::Timeout(Instant::now()));
            while let Ok(Output::Transmit(out)) = page.rtc.poll_output() {
                real.push(out.contents.to_vec());
            }
            if real.len() > 200 {
                real.drain(..100);
            }
            for _ in 0..50 {
                let mut packet = match real.len() {
                    0 => vec![0; 40],
                    count => real[roll(count)].clone(),
                };
                match roll(4) {
                    0 => packet.truncate(roll(packet.len().max(1))),
                    1 => packet.extend((0..roll(1_400)).map(|at| at as u8)),
                    _ => {}
                }
                for _ in 0..=roll(8) {
                    if !packet.is_empty() {
                        let at = roll(packet.len());
                        packet[at] = roll(256) as u8;
                    }
                }
                peer.take(&packet);
                sent += 1;
            }
            std::thread::sleep(Duration::from_millis(1));
        }
        println!("{sent} broken packets");
        // Whether the connection still stands or was ended, the thread that
        // holds it hasn't panicked: it takes all it was given, or said why not.
        let mut ended = None;
        let calm = page.run(&peer, LONG, |_| {
            ended = ended.take().or(said.try_iter().find(|what| matches!(what, Said::Closed(_) | Said::CutOff(_))));
            ended.is_some() || peer.shared.packets.load(Ordering::Relaxed) == 0
        });
        if let Some(Said::Closed(why) | Said::CutOff(why)) = &ended {
            println!("ended: {why}");
        }
        assert!(calm && (ended.is_some() || peer.tasks.try_send(Task::Packet(Vec::new())).is_ok()));
    }
}
