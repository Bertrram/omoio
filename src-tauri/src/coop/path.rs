//! The way between the two PCs. It owns the only socket that reaches outside
//! this PC: it finds the addresses this PC can be reached at, opens the way
//! through both routers, repairs loss, measures the line and moves to a new
//! address when the network changes. What it sends is laid out in
//! core/coop/packet.rs.
//!
//! Most home routers let a packet in only from an address and port this PC
//! has already sent to. So both PCs send to each other from the start, again
//! and again: the first packets are turned away, and as soon as both routers
//! have seen one go out, both let the other's in.
//!
//! The host picks the way. It asks at every address it knows, and the first
//! that answers is the one, told to the friend with `Chosen`. That goes on
//! all session, and an answer that stops coming has the host ask everywhere
//! again.
//!
//! Who sent a packet is only what the packet says. So neither side sends the
//! other's address more than a few small questions until a number that went
//! only there has come back from it, and nothing more once it has gone quiet.
//! Else a friend could have this PC send a whole picture at anyone.
//!
//! A new address of one PC reaches the other only if the other's router lets
//! in what it didn't ask for, or if both are in one home. Nothing can tell
//! the other PC of it otherwise, since the two talk over nothing else.

use crate::core::coop::address::{self, Net};
use crate::core::coop::code::{Place, Router, ADDRESSES};
use crate::core::coop::packet::{self, Body, Signed, What};
use crate::core::coop::rate::{Line, Rate};
use crate::core::coop::repair::{Guard, Mender};
use crate::core::coop::Side;
use super::capture::go_first;
use super::heard::Says;
pub use super::heard::{Heard, Hears};
use std::collections::VecDeque;
use std::net::{IpAddr, SocketAddr, ToSocketAddrs};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::mpsc::channel;
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

/// The server that tells this PC its outside address. Cloudflare calls it
/// its public STUN server, free and unlimited, and names both ports
/// (developers.cloudflare.com/realtime/turn/faq and /generate-credentials,
/// read 22 December 2026). No other operator's terms were found to say as
/// much, so there is one. It sees this PC's address and nothing else.
///
/// Two ports are enough to see a router that picks an outside port for each
/// address and port it sends to, which is how the difficult ones do it. One
/// that picks by address alone looks like an ordinary one here.
pub const SERVER: &str = "stun.cloudflare.com";
const SERVER_PORTS: [u16; 2] = [3478, 443];

/// How long is waited for the server's address and for its answers.
const NAMED_IN: Duration = Duration::from_secs(3);
const ANSWERS_IN: Duration = Duration::from_secs(2);
/// How long an address of the other kind is waited for once one is known.
const OTHER_KIND_IN: Duration = Duration::from_millis(300);

/// How often the server is asked again until the other PC is reached.
/// Routers forget a port that is quiet, some after 30 seconds, and with it
/// the address in the code.
const KEEP_OPEN: Duration = Duration::from_secs(15);

const TICK: Duration = Duration::from_millis(5);
/// How often every known address is asked, at first and later. The friend's
/// Omoio may ask for ten minutes before the host pastes the reply.
const ASK_FAST: Duration = Duration::from_millis(50);
const ASK_SLOW: Duration = Duration::from_millis(200);
const FAST_FOR: Duration = Duration::from_secs(5);
/// How often the host tells the friend which way it uses. The friend's side
/// measures the delay by these, some for every report.
const CHOSEN_EVERY: Duration = Duration::from_millis(20);
const FRIEND_ASKS_EVERY: Duration = Duration::from_millis(100);
const REPORT_EVERY: Duration = Duration::from_millis(100);
/// How often a set-up is said again. Nothing answers it, so it never stops.
const SETUP_EVERY: Duration = Duration::from_millis(50);
const SETUP_LATER: Duration = Duration::from_millis(500);

/// How long without an answer before other ways are looked for.
const QUIET: Duration = Duration::from_millis(300);
/// How long before it is said that the way is gone.
const GONE: Duration = Duration::from_secs(3);
/// How long after a cut the counts still have the cut in them. A cut isn't a
/// line that is sent too much.
const CUT_COUNTS: Duration = Duration::from_millis(300);

/// A friend's Omoio makes a connection anew a few times an evening.
const SETUP_AT_MOST: Duration = Duration::from_secs(1);

/// How many times faster than the line's rate a frame's packets go out, so
/// it is there soon and a whole picture still doesn't come all at once.
const FASTER: u64 = 4;

/// The most signed packets that are taken in a second. Two PCs that ask each
/// other at sixteen addresses each send 700 at first, and 200 in play.
const SIGNED: u32 = 1_000;

/// How many of WebRTC's encrypted packets are kept to be sent again after a
/// cut, and the longest cut after which they are of use: a new connection is
/// made after a longer one.
const KEPT: usize = 16;
const KEPT_FOR: Duration = Duration::from_secs(5);
/// What such a packet begins with (RFC 7983).
pub(super) const DTLS: std::ops::RangeInclusive<u8> = 20..=63;

/// The most frames that wait to be sent.
const WAITING: usize = 32;

const GOODBYES: u8 = 4;

/// How often a session at rest is said to be so, or asked back into. It goes
/// on for as long as it is, so none of them has to arrive.
const CALL_EVERY: Duration = Duration::from_millis(300);

/// A way that has been gone this long is looked for less often. A friend may
/// be away all evening, and somebody else may have their address by then.
const LONG_GONE: Duration = Duration::from_secs(360);
const ASK_SELDOM: Duration = Duration::from_secs(5);

/// Where this PC can be reached.
pub struct Found {
    /// Empty when nothing told this PC its outside address.
    pub at: Vec<SocketAddr>,
    pub router: Router,
}

/// What the path sends through: this PC's network, or one made up for a test.
pub trait Wire: Send + Sync {
    fn send(&self, packet: &[u8], to: SocketAddr);
    /// Waits a moment for a packet, and says how long it is and who sent it.
    fn receive(&self, into: &mut [u8]) -> Option<(usize, SocketAddr)>;
    /// Ends a wait in `receive`.
    fn wake(&self);
    fn port(&self) -> u16;
    fn networks(&self) -> Vec<Net>;
}

type Take = Box<dyn FnMut(&[u8]) + Send>;

pub struct Path {
    shared: Arc<Shared>,
    threads: Vec<JoinHandle<()>>,
}

struct Shared {
    wire: Arc<dyn Wire>,
    place: Place,
    began: Instant,
    now: Mutex<Now>,
    guard: Mutex<Guard>,
    mender: Mutex<Mender>,
    frames: Mutex<VecDeque<(Vec<Vec<u8>>, usize)>>,
    waiting: Condvar,
    kbps: AtomicU32,
    take: Mutex<Option<Take>>,
    kept: Mutex<VecDeque<(Instant, Vec<u8>)>>,
    says: Says,
    stop: AtomicBool,
}

/// Where things stand.
struct Now {
    networks: Vec<Net>,
    servers: Vec<Asked>,
    /// Asked last, and answered last.
    servers_at: Instant,
    /// This side and the key, from `reach` on.
    signs: Option<(Side, [u8; 32])>,
    reached_at: Instant,
    counter: u64,
    heard_counter: u64,
    /// The signed packets in the second that began then.
    signed: (Instant, u32),
    known: Vec<Known>,
    route: Option<SocketAddr>,
    /// The friend's side: where the host says its way is, until that is seen to
    /// be so, and when it was last asked there.
    picked: Option<SocketAddr>,
    picked_at: Option<Instant>,
    /// When the way was last seen to be open.
    seen_at: Instant,
    up: bool,
    rtt_us: u32,
    asked_at: Option<Instant>,
    chosen_at: Option<Instant>,
    looked_at: Instant,
    ours: Option<Ours>,
    /// What is said over and over while nobody plays.
    call: Option<What>,
    called_at: Option<Instant>,
    epoch: Option<(u16, Instant)>,
    reported_at: Instant,
    /// The bytes that came since then.
    came: usize,
    counts_from: Instant,
    /// The shortest trip since the last report and in it, by two clocks that
    /// don't agree, so only the difference means anything.
    trip: Option<i64>,
    trip_before: Option<i64>,
    goodbyes: u8,
    left: bool,
    /// An internet code met behind one router: addresses in the home are as
    /// good as the outside ones then.
    home_too: bool,
}

/// This side's set-up.
struct Ours {
    epoch: u16,
    ufrag: String,
    pass: String,
    since: Instant,
    said_at: Option<Instant>,
}

struct Asked {
    server: SocketAddr,
    id: [u8; 12],
    said: Option<SocketAddr>,
}

struct Known {
    at: SocketAddr,
    /// The numbers in the last asks sent there, one of which an answer has to
    /// hold, and when each went.
    asks: VecDeque<(u64, Instant)>,
}

impl Path {
    /// Opens the socket and finds this PC's addresses. Nothing goes to the
    /// other PC until `reach`. Elsewhere it asks `SERVER`, and takes some
    /// seconds when that doesn't answer; at home it asks no one.
    pub fn open(place: Place) -> Result<(Path, Found, Hears), String> {
        Path::open_over(place, |network| network)
    }

    /// `open`, over what `lay` makes of this PC's network. The try-out
    /// program lays a worse line over it.
    pub fn open_over(place: Place, lay: impl FnOnce(Arc<dyn Wire>) -> Arc<dyn Wire>) -> Result<(Path, Found, Hears), String> {
        let wire = lay(Arc::new(outside::Outside::open()?));
        let servers = if place == Place::Elsewhere { servers() } else { Vec::new() };
        Path::open_on(wire, place, &servers)
    }

    /// `open` on a network of the caller's.
    pub fn open_on(wire: Arc<dyn Wire>, place: Place, servers: &[SocketAddr]) -> Result<(Path, Found, Hears), String> {
        let says = Says::default();
        let hears = says.hears();
        let began = Instant::now();
        let mut asked = Vec::new();
        for server in servers {
            asked.push(Asked { server: *server, id: chance()?, said: None });
        }
        let now = Now {
            networks: wire.networks(),
            servers: asked,
            servers_at: began,
            signs: None,
            reached_at: began,
            counter: 0,
            heard_counter: 0,
            signed: (began, 0),
            known: Vec::new(),
            route: None,
            picked: None,
            picked_at: None,
            seen_at: began,
            up: false,
            rtt_us: 0,
            asked_at: None,
            chosen_at: None,
            looked_at: began,
            ours: None,
            call: None,
            called_at: None,
            epoch: None,
            reported_at: began,
            came: 0,
            counts_from: began,
            trip: None,
            trip_before: None,
            goodbyes: 0,
            left: false,
            home_too: false,
        };
        let shared = Arc::new(Shared {
            wire,
            place,
            began,
            now: Mutex::new(now),
            guard: Mutex::default(),
            mender: Mutex::default(),
            frames: Mutex::default(),
            waiting: Condvar::new(),
            kbps: AtomicU32::new(Rate::new(place).total_kbps()),
            take: Mutex::new(None),
            kept: Mutex::default(),
            says,
            stop: AtomicBool::new(false),
        });
        let mut threads = Vec::new();
        for work in [Shared::listen, Shared::tick_on, Shared::send_frames] {
            let shared = shared.clone();
            threads.push(std::thread::spawn(move || {
                // A game that uses all of the processor would else hold up
                // the picture and the friend's pad for seconds.
                go_first();
                work(&shared);
            }));
        }
        let path = Path { shared, threads };
        let found = path.find();
        Ok((path, found, hears))
    }

    fn find(&self) -> Found {
        let shared = &self.shared;
        if shared.place == Place::Home {
            let now = shared.now();
            return Found { at: at_home(&now.networks, shared.wire.port()), router: Router::Unknown };
        }
        let mut first = None;
        while shared.began.elapsed() < ANSWERS_IN + NAMED_IN {
            {
                // Asked again a few times, since a packet can get lost.
                let mut now = shared.now();
                let waited = first.get_or_insert_with(Instant::now).elapsed();
                let missing = |four: bool| now.servers.iter().any(|asked| asked.server.is_ipv4() == four && asked.said.is_none());
                let done = (!missing(true) && !missing(false)) || (!missing(true) && waited >= OTHER_KIND_IN);
                if done || waited >= ANSWERS_IN {
                    break;
                }
                if waited < TICK || now.servers_at.elapsed() >= OTHER_KIND_IN {
                    now.servers_at = Instant::now();
                    for asked in now.servers.iter().filter(|asked| asked.said.is_none()) {
                        shared.wire.send(&address::question(&asked.id), asked.server);
                    }
                }
            }
            std::thread::sleep(TICK);
        }
        let now = shared.now();
        let said = |four: bool| now.servers.iter().filter(move |asked| asked.server.is_ipv4() == four).filter_map(|asked| asked.said);
        let ports: Vec<_> = if said(true).next().is_some() { said(true).collect() } else { said(false).collect() };
        let router = match ports.as_slice() {
            [first, rest @ ..] if !rest.is_empty() => if rest.iter().all(|at| at == first) { Router::Keeps } else { Router::Changes },
            _ => Router::Unknown,
        };
        let mut at: Vec<SocketAddr> =
            said(true).take(1).chain(said(false).take(1)).filter(|at| address::allowed(*at, Place::Elsewhere, &[])).collect();
        // Linux: the addresses in the home go along, for a friend behind the
        // same router. Anyone else, Omoio on Windows too, may not send to
        // them (`allowed`).
        if cfg!(target_os = "linux") && !at.is_empty() {
            let room = ADDRESSES - at.len();
            at.extend(beside(&now.networks, shared.wire.port()).into_iter().take(room));
        }
        Found { at, router }
    }

    /// Starts opening the way to the other PC, which said it is at one of
    /// `at`. `side` is this PC's.
    pub fn reach(&self, key: [u8; 32], side: Side, at: &[SocketAddr]) {
        let mut now = self.shared.now();
        now.signs = Some((side, key));
        now.reached_at = Instant::now();
        now.asked_at = None;
        if cfg!(target_os = "linux") && self.shared.place == Place::Elsewhere {
            let mine: Vec<SocketAddr> = now.servers.iter().filter_map(|asked| asked.said).collect();
            now.home_too = address::same_outside(&mine, at);
        }
        for at in at.iter().take(ADDRESSES) {
            now.know(plain(*at), self.shared.place);
        }
    }

    /// Hands every packet of WebRTC's to `take` instead of to the receiver,
    /// on the thread that hears them, so none waits for another thread.
    /// `take` must be quick and must not keep the path alive.
    pub fn hand_to(&self, take: impl FnMut(&[u8]) + Send + 'static) {
        *hold(&self.shared.take) = Some(Box::new(take));
    }

    /// How much is sent in all, from `Rate`, which a frame's packets are
    /// spread by.
    pub fn pace(&self, kbps: u32) {
        self.shared.kbps.store(kbps.max(1), Ordering::Relaxed);
    }

    /// Sends one packet alone: sound, the pad, or one of WebRTC's own.
    pub fn send(&self, packet: &[u8]) {
        if packet.first().is_some_and(|first| DTLS.contains(first)) {
            let mut kept = hold(&self.shared.kept);
            if kept.len() >= KEPT {
                kept.pop_front();
            }
            kept.push_back((Instant::now(), packet.to_vec()));
        }
        let way = self.shared.now().way();
        if let Some(way) = way {
            self.shared.send_alone(packet, way);
        }
    }

    /// Sends the packets of one frame with repair packets among them, one to
    /// every `k`.
    pub fn send_frame(&self, packets: Vec<Vec<u8>>, k: usize) {
        let mut frames = hold(&self.shared.frames);
        if frames.len() < WAITING {
            frames.push_back((packets, k));
            self.shared.waiting.notify_one();
        }
    }

    /// Tells the other side this side's name and password for connection
    /// `epoch`, until it has them. They are left unsaid when WebRTC doesn't
    /// allow them.
    pub fn setup(&self, epoch: u16, ufrag: &str, pass: &str) {
        if packet::fits(ufrag, pass) {
            let (ufrag, pass) = (ufrag.to_string(), pass.to_string());
            self.shared.now().ours = Some(Ours { epoch, ufrag, pass, since: Instant::now(), said_at: None });
        }
    }

    /// Says `what` to the other side, `Rests` or `Again`, until told something
    /// else. The name and password of the last connection are said no more.
    pub fn call(&self, what: Option<What>) {
        let mut now = self.shared.now();
        now.call = what;
        now.called_at = None;
        if what.is_some() {
            now.ours = None;
        }
    }

    /// Tells the other side this one is leaving, and takes and sends nothing
    /// else from here on. Dropping the path right after still says it.
    pub fn bye(&self) {
        let mut now = self.shared.now();
        if now.signs.is_some() && !now.left {
            now.goodbyes = GOODBYES;
            now.left = true;
        }
    }
}

impl Drop for Path {
    fn drop(&mut self) {
        // A few milliseconds for the goodbyes to go out.
        let until = Instant::now() + TICK * 4 * u32::from(GOODBYES);
        while self.shared.now().goodbyes > 0 && Instant::now() < until {
            std::thread::sleep(TICK);
        }
        {
            // Held while it turns, or the sender could miss it and wait on.
            let _frames = hold(&self.shared.frames);
            self.shared.stop.store(true, Ordering::Relaxed);
        }
        self.shared.waiting.notify_all();
        self.shared.wire.wake();
        for thread in self.threads.drain(..) {
            let _ = thread.join();
        }
    }
}

impl Shared {
    fn now(&self) -> MutexGuard<'_, Now> {
        hold(&self.now)
    }

    fn running(&self) -> bool {
        !self.stop.load(Ordering::Relaxed)
    }

    /// This PC's clock in microseconds, from when the path was opened.
    fn clock(&self) -> u64 {
        self.began.elapsed().as_micros() as u64
    }

    fn say(&self, heard: Heard) {
        self.says.say(heard);
    }

    fn send_alone(&self, packet: &[u8], to: SocketAddr) {
        let sent = hold(&self.guard).frame(vec![packet.to_vec()], 0);
        sent.iter().for_each(|packet| self.wire.send(packet, to));
    }

    fn listen(&self) {
        let mut packet = [0; 2048];
        while self.running() {
            let Some((length, from)) = self.wire.receive(&mut packet) else { continue };
            if let Some(packet) = packet.get(..length) {
                self.hear(packet, plain(from));
            }
        }
    }

    fn hear(&self, packet: &[u8], from: SocketAddr) {
        match packet.first() {
            Some(&(packet::DATA | packet::REPAIR)) => {
                {
                    let mut now = self.now();
                    if now.left || now.route != Some(from) {
                        return;
                    }
                    now.came += packet.len();
                }
                let whole = hold(&self.mender).take(packet);
                let mut take = hold(&self.take);
                for packet in whole {
                    match take.as_mut() {
                        Some(take) => take(&packet),
                        None => self.say(Heard::Packet(packet)),
                    }
                }
            }
            Some(&(packet::PROBE | packet::REPORT | packet::SETUP)) => self.hear_signed(packet, from),
            Some(1) => {
                for asked in &mut self.now().servers {
                    if asked.server == from {
                        asked.said = address::answer(packet, &asked.id).or(asked.said);
                    }
                }
            }
            _ => {}
        }
    }

    fn hear_signed(&self, packet: &[u8], from: SocketAddr) {
        let mut now = self.now();
        let Some((side, key)) = now.signs else { return };
        let other = if side == Side::Host { Side::Friend } else { Side::Host };
        if now.left || !now.may(from, self.place) {
            return;
        }
        let Some(signed) = packet::read(packet, &key, other).filter(|signed| signed.counter > now.heard_counter) else { return };
        // Counted only once it is known to be the other side's, so a stranger
        // can't use up what it may send.
        if now.signed.0.elapsed() >= Duration::from_secs(1) {
            now.signed = (Instant::now(), 0);
        }
        now.signed.1 += 1;
        if now.signed.1 > SIGNED {
            return;
        }
        now.heard_counter = signed.counter;
        match signed.body {
            Body::Probe { what: What::Bye, .. } => {
                now.left = true;
                now.route = None;
                self.say(Heard::Bye);
            }
            Body::Probe { what: What::Answer, echo, .. } => self.hear_answer(&mut now, from, echo),
            Body::Probe { what: What::Rests, .. } if now.route == Some(from) => self.say(Heard::Rests),
            Body::Probe { what: What::Again, .. } if now.route == Some(from) && side == Side::Host => self.say(Heard::Again),
            Body::Probe { what: What::Rests | What::Again, .. } => {}
            Body::Probe { what, sent, echo } => {
                // Whatever address it came from is one the other PC is at,
                // though no code named it: a router may have picked it.
                now.know(from, self.place);
                let clock = self.clock();
                self.probe(&mut now, What::Answer, from, clock, echo);
                if what == What::Chosen && side == Side::Friend {
                    self.follow(&mut now, from, clock, sent);
                } else if side == Side::Host && now.route != Some(from) && now.lost_sight() {
                    self.ask(&mut now, from);
                }
            }
            Body::Report { received, mended, lost, delay_us, kbps } => {
                if side == Side::Host && now.route == Some(from) {
                    let all = (f32::from(received) + f32::from(mended) + f32::from(lost)).max(1.0);
                    self.say(Heard::Line(Line { lost: f32::from(lost) / all, mended: f32::from(mended) / all, delay_up_us: delay_us, kbps }));
                }
            }
            Body::Setup { epoch, ufrag, pass } => {
                let new = now.epoch.is_none_or(|(last, at)| epoch > last && at.elapsed() >= SETUP_AT_MOST);
                if new && now.route == Some(from) {
                    now.epoch = Some((epoch, Instant::now()));
                    self.say(Heard::Setup { epoch, ufrag, pass });
                }
            }
        }
    }

    /// An answer with the number that was sent there proves the way in both
    /// directions. The host takes the first when it needs one, and the friend
    /// the one the host picked.
    fn hear_answer(&self, now: &mut Now, from: SocketAddr, echo: u64) {
        let Some(known) = now.known.iter().find(|known| known.at == from) else { return };
        let Some((_, asked)) = known.asks.iter().find(|(number, _)| *number == echo) else { return };
        now.rtt_us = asked.elapsed().as_micros().min(u128::from(u32::MAX)) as u32;
        let host = matches!(now.signs, Some((Side::Host, _)));
        if now.route != Some(from) {
            let wanted = if host { now.lost_sight() } else { now.picked == Some(from) };
            if !wanted {
                return;
            }
            now.route = Some(from);
            (now.chosen_at, now.picked, now.trip, now.trip_before) = (None, None, None, None);
        } else if !host {
            // The friend's side goes by what the host picks, which it says
            // more often.
            return;
        }
        self.see(now);
    }

    /// The friend: the host picked this way, so it is the one from now on, once
    /// it is seen that the host is there.
    fn follow(&self, now: &mut Now, from: SocketAddr, clock: u64, sent: u64) {
        if now.route != Some(from) {
            now.picked = Some(from);
            if due(now.picked_at, CHOSEN_EVERY / 2) {
                now.picked_at = Some(Instant::now());
                self.ask(now, from);
            }
            return;
        }
        let trip = clock.wrapping_sub(sent) as i64;
        now.trip = Some(now.trip.map_or(trip, |least| least.min(trip)));
        self.see(now);
    }

    fn see(&self, now: &mut Now) {
        let before = std::mem::replace(&mut now.seen_at, Instant::now());
        let away = before.elapsed();
        if away >= QUIET {
            now.counts_from = Instant::now() + CUT_COUNTS;
            if let Some(route) = now.route.filter(|_| away < KEPT_FOR) {
                self.send_again(route, before);
            }
        }
        if !now.up {
            now.up = true;
            self.say(Heard::Up { rtt_us: now.rtt_us });
        }
    }

    /// Sends what went out last while the way was gone. WebRTC says it again
    /// too, but waits longer each time, and until it is through the pads and
    /// words after it wait as well.
    fn send_again(&self, to: SocketAddr, seen: Instant) {
        for (at, packet) in hold(&self.kept).drain(..) {
            // The last ones before the cut was noticed may be lost too.
            if at + QUIET >= seen {
                self.send_alone(&packet, to);
            }
        }
    }

    fn sign(&self, now: &mut Now, body: Body, to: SocketAddr) {
        let Some((side, key)) = now.signs else { return };
        now.counter += 1;
        self.wire.send(&packet::write(&Signed { side, counter: now.counter, body }, &key), to);
    }

    fn probe(&self, now: &mut Now, what: What, to: SocketAddr, sent: u64, echo: u64) {
        self.sign(now, Body::Probe { what, sent, echo }, to);
    }

    fn ask(&self, now: &mut Now, to: SocketAddr) {
        self.ask_as(now, What::Ask, to);
    }

    fn ask_as(&self, now: &mut Now, what: What, to: SocketAddr) {
        // Without a number by chance the answer would prove nothing.
        let Ok(number) = chance().map(u64::from_le_bytes) else { return };
        if let Some(known) = now.known.iter_mut().find(|known| known.at == to) {
            known.asks.push_back((number, Instant::now()));
            // Three seconds of them while a way is in use.
            if known.asks.len() > 150 {
                known.asks.pop_front();
            }
        }
        self.probe(now, what, to, self.clock(), number);
    }

    fn tick_on(&self) {
        while self.running() {
            self.tick();
            std::thread::sleep(TICK);
        }
    }

    fn tick(&self) {
        let mut guard = self.now();
        let now = &mut *guard;
        if now.left {
            if now.goodbyes > 0 {
                now.goodbyes -= 1;
                let to = now.route.map_or_else(|| now.known.iter().map(|known| known.at).collect(), |route| vec![route]);
                to.into_iter().for_each(|to| self.probe(now, What::Bye, to, 0, 0));
            }
            return;
        }
        if !now.up && due(Some(now.servers_at), KEEP_OPEN) {
            now.servers_at = Instant::now();
            now.servers.iter().for_each(|asked| self.wire.send(&address::question(&asked.id), asked.server));
        }
        let Some((side, _)) = now.signs else { return };
        if now.up && now.seen_at.elapsed() >= GONE {
            now.up = false;
            self.say(Heard::Down);
        }
        let quiet = now.lost_sight();
        if quiet {
            if due(Some(now.looked_at), Duration::from_secs(1)) {
                now.looked_at = Instant::now();
                now.networks = self.wire.networks();
            }
            let every = match now.route {
                None if now.reached_at.elapsed() < FAST_FOR => ASK_FAST,
                Some(_) if now.seen_at.elapsed() >= LONG_GONE => ASK_SELDOM,
                _ => ASK_SLOW,
            };
            if due(now.asked_at, every) {
                now.asked_at = Some(Instant::now());
                let all: Vec<_> = now.known.iter().map(|known| known.at).collect();
                all.into_iter().for_each(|at| self.ask(now, at));
            }
        }
        let Some(route) = now.route else { return };
        match side {
            // Once the way is gone the host only asks, so the friend's side
            // sees that it is gone as well.
            Side::Host if now.up && due(now.chosen_at, CHOSEN_EVERY) => {
                now.chosen_at = Some(Instant::now());
                self.ask_as(now, What::Chosen, route);
            }
            Side::Friend if !quiet => {
                if due(now.asked_at, FRIEND_ASKS_EVERY) {
                    now.asked_at = Some(Instant::now());
                    self.ask(now, route);
                }
                if due(Some(now.reported_at), REPORT_EVERY) {
                    self.report(now, route);
                    now.reported_at = Instant::now();
                }
            }
            _ => {}
        }
        if let Some(what) = now.call.filter(|_| now.up && due(now.called_at, CALL_EVERY)) {
            now.called_at = Some(Instant::now());
            self.probe(now, what, route, 0, 0);
        }
        let Some(ours) = &mut now.ours else { return };
        let every = if ours.since.elapsed() < FAST_FOR { SETUP_EVERY } else { SETUP_LATER };
        if now.up && due(ours.said_at, every) {
            ours.said_at = Some(Instant::now());
            let body = Body::Setup { epoch: ours.epoch, ufrag: ours.ufrag.clone(), pass: ours.pass.clone() };
            self.sign(now, body, route);
        }
    }

    fn report(&self, now: &mut Now, route: SocketAddr) {
        let count = hold(&self.mender).count();
        let trip = now.trip.take();
        let kbps = std::mem::take(&mut now.came) as u128 * 8_000 / now.reported_at.elapsed().as_micros().max(1);
        // The trip is left as it was at the last report that was sent, so the
        // next one says how much longer it has got over both.
        if Instant::now() < now.counts_from {
            return;
        }
        let delay_us = match (now.trip_before, trip) {
            (Some(before), Some(trip)) => trip.saturating_sub(before).clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32,
            _ => 0,
        };
        now.trip_before = trip.or(now.trip_before);
        let short = |count: u32| count.min(u32::from(u16::MAX)) as u16;
        self.sign(now, Body::Report { received: short(count.received), mended: short(count.mended), lost: short(count.lost), delay_us, kbps: kbps.min(u128::from(u32::MAX)) as u32 }, route);
    }

    /// Sends the frames that wait, their packets spread over a little time.
    fn send_frames(&self) {
        let mut next = Instant::now();
        loop {
            let (packets, k) = {
                let mut frames = hold(&self.frames);
                loop {
                    if !self.running() {
                        return;
                    }
                    match frames.pop_front() {
                        Some(frame) => break frame,
                        None => frames = self.waiting.wait(frames).unwrap_or_else(PoisonError::into_inner),
                    }
                }
            };
            // Numbered as it leaves, not as it is handed in, so sound sent
            // meanwhile doesn't make a waiting frame's groups look late. In a
            // line of its own, which lets go of the guard: within the `for` it
            // would be held to the end, and the sound would wait for it.
            let ready = hold(&self.guard).frame(packets, k);
            for packet in ready {
                let now = Instant::now();
                // Windows wakes a sleeper up to a millisecond late, which the
                // packets after it make up for.
                next = next.max(now.checked_sub(Duration::from_millis(1)).unwrap_or(now));
                if next > now + Duration::from_micros(300) {
                    std::thread::sleep(next - now);
                }
                let Some(way) = self.now().way() else { break };
                self.wire.send(&packet, way);
                let per_ms = u64::from(self.kbps.load(Ordering::Relaxed)) * FASTER;
                next += Duration::from_nanos(packet.len() as u64 * 8 * 1_000_000 / per_ms.max(1));
            }
        }
    }
}

impl Now {
    /// Whether there is no way, or the one there is has gone quiet.
    fn lost_sight(&self) -> bool {
        self.route.is_none() || self.seen_at.elapsed() >= QUIET
    }

    /// Where WebRTC's packets go, while there is a way and no one has left.
    fn may(&self, at: SocketAddr, place: Place) -> bool {
        address::allowed(at, place, &self.networks) || (self.home_too && address::allowed(at, Place::Home, &self.networks))
    }

    fn way(&self) -> Option<SocketAddr> {
        self.route.filter(|_| self.up && !self.left)
    }

    fn know(&mut self, at: SocketAddr, place: Place) {
        if !self.may(at, place) || self.known.iter().any(|known| known.at == at) {
            return;
        }
        // The codes' own come first and stay, and so does the way in use. A
        // router that picks a new port each time may add more than are worth
        // asking.
        if self.known.len() >= 2 * ADDRESSES {
            let route = self.route;
            if let Some(oldest) = self.known.iter().enumerate().skip(ADDRESSES).find(|(_, known)| Some(known.at) != route).map(|(at, _)| at) {
                self.known.remove(oldest);
            }
        }
        self.known.push(Known { at, asks: VecDeque::new() });
    }
}

fn due(last: Option<Instant>, every: Duration) -> bool {
    last.is_none_or(|last| last.elapsed() >= every)
}

/// An IPv4 address as itself, whichever way the socket writes it.
fn plain(at: SocketAddr) -> SocketAddr {
    SocketAddr::new(at.ip().to_canonical(), at.port())
}

/// A panic elsewhere closes Omoio, so no lock is left behind by one.
fn hold<T: ?Sized>(lock: &Mutex<T>) -> MutexGuard<'_, T> {
    lock.lock().unwrap_or_else(PoisonError::into_inner)
}

fn chance<const N: usize>() -> Result<[u8; N], String> {
    let mut bytes = [0; N];
    getrandom::fill(&mut bytes).map_err(|_| if cfg!(windows) { "Windows couldn't make a random number." } else { "Couldn't make a random number." }.to_string())?;
    Ok(bytes)
}

/// The networks this PC is on, for `address::allowed`.
pub fn networks() -> Vec<Net> {
    outside::networks()
}

/// This PC's own addresses in the home, those on a network with a router
/// first, since the rest are often of programs that make up a network.
fn at_home(networks: &[Net], port: u16) -> Vec<SocketAddr> {
    let mut mine: Vec<&Net> = networks.iter().filter(|net| address::allowed(SocketAddr::new(net.ip, port), Place::Home, networks)).collect();
    mine.sort_by_key(|net| (net.gateway.is_none(), net.ip.is_ipv6()));
    let mut at: Vec<SocketAddr> = Vec::new();
    for net in mine {
        let one = SocketAddr::new(net.ip, port);
        if !at.contains(&one) && at.len() < ADDRESSES {
            at.push(one);
        }
    }
    at
}

/// What an internet code carries of `at_home`: private IPv4 addresses on
/// networks with a router, so none of those that programs make up.
fn beside(networks: &[Net], port: u16) -> Vec<SocketAddr> {
    let routed: Vec<Net> = networks.iter().filter(|net| net.gateway.is_some()).copied().collect();
    let mut at = at_home(&routed, port);
    at.retain(|at| matches!(at.ip(), IpAddr::V4(ip) if ip.is_private()));
    at
}

/// Where `SERVER` is, or nothing when no one can say. Windows can't be
/// stopped from looking, so it does it on a thread that is left alone.
fn servers() -> Vec<SocketAddr> {
    let (found, finds) = channel();
    std::thread::spawn(move || {
        let _ = found.send((SERVER, 0).to_socket_addrs().map(|at| at.map(|at| at.ip()).collect::<Vec<IpAddr>>()));
    });
    let all = finds.recv_timeout(NAMED_IN).ok().and_then(Result::ok).unwrap_or_default();
    let mut servers = Vec::new();
    for four in [true, false] {
        for ip in all.iter().filter(|ip| ip.is_ipv4() == four && address::public(**ip)).take(1) {
            servers.extend(SERVER_PORTS.map(|port| SocketAddr::new(*ip, port)));
        }
    }
    servers
}

#[cfg(target_os = "linux")]
#[path = "path_linux.rs"]
mod outside;

/// The socket and the adapters.
#[cfg(windows)]
mod outside {
    use super::{Net, Wire};
    use std::net::{IpAddr, Ipv4Addr, SocketAddr, UdpSocket};
    use std::os::windows::io::FromRawSocket;
    use std::time::Duration;
    use windows::Win32::NetworkManagement::IpHelper::{
        GetAdaptersAddresses, GAA_FLAG_INCLUDE_GATEWAYS, GAA_FLAG_SKIP_ANYCAST, GAA_FLAG_SKIP_DNS_SERVER,
        GAA_FLAG_SKIP_FRIENDLY_NAME, GAA_FLAG_SKIP_MULTICAST, IP_ADAPTER_ADDRESSES_LH,
    };
    use windows::Win32::NetworkManagement::Ndis::IfOperStatusUp;
    use windows::Win32::Networking::WinSock::{
        bind, closesocket, setsockopt, IpDadStatePreferred, WSASocketW, WSAStartup, AF_INET, AF_INET6, AF_UNSPEC,
        IPPROTO_IPV6, IPPROTO_UDP, IPV6_V6ONLY, SOCKADDR, SOCKADDR_IN, SOCKADDR_IN6, SOCKET, SOCKET_ADDRESS, SOCK_DGRAM,
        SOL_SOCKET, SO_RCVBUF, SO_SNDBUF, WSADATA, WSAEMSGSIZE, WSA_FLAG_NO_HANDLE_INHERIT, WSA_FLAG_OVERLAPPED,
    };

    pub struct Outside {
        socket: UdpSocket,
        /// Takes IPv6 as well, and wants IPv4 addresses written as IPv6 ones.
        six: bool,
        port: u16,
    }

    impl Outside {
        /// One socket for both kinds of address, or for IPv4 alone where
        /// Windows has IPv6 switched off.
        pub fn open() -> Result<Outside, String> {
            let failed = |_| "Windows couldn't open a connection to the network.".to_string();
            let (socket, six) = match both_kinds() {
                Some(socket) => (socket, true),
                None => (UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0)).map_err(failed)?, false),
            };
            socket.set_read_timeout(Some(Duration::from_millis(250))).map_err(failed)?;
            let port = socket.local_addr().map_err(failed)?.port();
            Ok(Outside { socket, six, port })
        }
    }

    impl Wire for Outside {
        fn send(&self, packet: &[u8], to: SocketAddr) {
            let to = match to {
                SocketAddr::V4(at) if self.six => SocketAddr::new(at.ip().to_ipv6_mapped().into(), at.port()),
                _ => to,
            };
            // Without a network it fails, and the path sees that nothing
            // comes back.
            let _ = self.socket.send_to(packet, to);
        }

        fn receive(&self, into: &mut [u8]) -> Option<(usize, SocketAddr)> {
            use std::io::ErrorKind::{ConnectionReset, TimedOut, WouldBlock};
            match self.socket.recv_from(into) {
                Ok(came) => Some(came),
                Err(why) => {
                    // Windows hands on a "nobody there" from a packet sent
                    // before as an error here, and one for a packet longer
                    // than any of ours. Both are gone with that. Anything else
                    // might come back at once, again and again.
                    let too_long = why.raw_os_error() == Some(WSAEMSGSIZE.0);
                    if !too_long && !matches!(why.kind(), ConnectionReset | TimedOut | WouldBlock) {
                        std::thread::sleep(Duration::from_millis(1));
                    }
                    None
                }
            }
        }

        fn wake(&self) {
            if let Ok(own) = UdpSocket::bind((Ipv4Addr::LOCALHOST, 0)) {
                let _ = own.send_to(&[0], (Ipv4Addr::LOCALHOST, self.port));
            }
        }

        fn port(&self) -> u16 {
            self.port
        }

        fn networks(&self) -> Vec<Net> {
            networks()
        }
    }

    /// Made by hand, since Rust's own is bound before it can be told to take
    /// IPv4 too, and Windows doesn't allow that after.
    fn both_kinds() -> Option<UdpSocket> {
        let flags = WSA_FLAG_OVERLAPPED | WSA_FLAG_NO_HANDLE_INHERIT;
        // SAFETY: every pointer is to a value on this stack that outlives the
        // call, with its own size beside it. The socket is closed here or
        // owned by what is returned.
        unsafe {
            // Counted by Windows, so doing it again beside Rust's is fine.
            if WSAStartup(0x0202, &mut WSADATA::default()) != 0 {
                return None;
            }
            let socket = WSASocketW(i32::from(AF_INET6.0), SOCK_DGRAM.0, IPPROTO_UDP.0, None, 0, flags).ok()?;
            let set = |level: i32, what: i32, value: i32| setsockopt(socket, level, what, Some(&value.to_ne_bytes())) == 0;
            let any = SOCKADDR_IN6 { sin6_family: AF_INET6, ..Default::default() };
            // A whole picture can be 200 kB, and Windows keeps 64 for a
            // reader that is a moment late.
            let _ = set(SOL_SOCKET, SO_RCVBUF, 2 << 20) && set(SOL_SOCKET, SO_SNDBUF, 1 << 20);
            if !set(IPPROTO_IPV6.0, IPV6_V6ONLY, 0) || bind(socket, (&raw const any).cast::<SOCKADDR>(), size_of::<SOCKADDR_IN6>() as i32) != 0 {
                close(socket);
                return None;
            }
            Some(UdpSocket::from_raw_socket(socket.0 as u64))
        }
    }

    unsafe fn close(socket: SOCKET) {
        let _ = unsafe { closesocket(socket) };
    }

    /// Every address of this PC's adapters that are on, with its network.
    pub fn networks() -> Vec<Net> {
        let flags = GAA_FLAG_INCLUDE_GATEWAYS | GAA_FLAG_SKIP_ANYCAST | GAA_FLAG_SKIP_MULTICAST | GAA_FLAG_SKIP_DNS_SERVER | GAA_FLAG_SKIP_FRIENDLY_NAME;
        let mut nets = Vec::new();
        // In u64s, for the alignment Windows' structures want.
        let mut room = vec![0u64; 4096];
        for _ in 0..3 {
            let mut size = (room.len() * 8) as u32;
            let first = room.as_mut_ptr().cast::<IP_ADAPTER_ADDRESSES_LH>();
            // SAFETY: `first` has `size` bytes behind it. Once the call says
            // it worked, the lists it left there hold until `room` changes,
            // and each ends in a null pointer.
            unsafe {
                match GetAdaptersAddresses(u32::from(AF_UNSPEC.0), flags, None, Some(first), &mut size) {
                    0 => {}
                    // Too little room, and `size` is how much it takes.
                    111 => {
                        room.resize(size as usize / 8 + 512, 0);
                        continue;
                    }
                    _ => return nets,
                }
                let mut adapter = first.cast_const();
                while let Some(one) = adapter.as_ref() {
                    adapter = one.Next;
                    if one.OperStatus != IfOperStatusUp {
                        continue;
                    }
                    let mut gateways = Vec::new();
                    let mut gateway = one.FirstGatewayAddress.cast_const();
                    while let Some(this) = gateway.as_ref() {
                        gateway = this.Next;
                        gateways.extend(ip(&this.Address));
                    }
                    let mut address = one.FirstUnicastAddress.cast_const();
                    while let Some(this) = address.as_ref() {
                        address = this.Next;
                        let Some(ip) = ip(&this.Address).filter(|_| this.DadState == IpDadStatePreferred) else { continue };
                        let mut own = gateways.iter().filter(|gateway| gateway.is_ipv4() == ip.is_ipv4()).peekable();
                        if own.peek().is_none() {
                            nets.push(Net::of(ip, this.OnLinkPrefixLength, None));
                        }
                        nets.extend(own.map(|gateway| Net::of(ip, this.OnLinkPrefixLength, Some(*gateway))));
                    }
                }
            }
            break;
        }
        nets
    }

    /// SAFETY: `at` must be one Windows filled in.
    unsafe fn ip(at: &SOCKET_ADDRESS) -> Option<IpAddr> {
        unsafe {
            let family = at.lpSockaddr.as_ref()?.sa_family;
            let length = usize::try_from(at.iSockaddrLength).ok()?;
            if family == AF_INET && length >= size_of::<SOCKADDR_IN>() {
                let own = at.lpSockaddr.cast::<SOCKADDR_IN>().read_unaligned();
                Some(own.sin_addr.S_un.S_addr.to_ne_bytes().into())
            } else if family == AF_INET6 && length >= size_of::<SOCKADDR_IN6>() {
                let own = at.lpSockaddr.cast::<SOCKADDR_IN6>().read_unaligned();
                Some(own.sin6_addr.u.Byte.into())
            } else {
                None
            }
        }
    }
}

#[cfg(test)]
#[path = "../../examples/coop_line/net.rs"]
#[allow(dead_code, clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]
mod net;

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]
mod tests {
    use super::net::{sent_to, Kind, Lets, Way, World, SERVERS};
    use super::*;

    const KEY: [u8; 32] = [7; 32];
    const LAN: Way = Way { delay_ms: 5.0, jitter_ms: 1.0, lost: 0.0, lost_in_runs: 0.0, kbps: 0.0, buffer_ms: 0.0, cut: false };

    fn port_only(changes: bool) -> Kind {
        Kind { changes, lets: Lets::Port }
    }

    struct Two {
        world: Arc<World>,
        host: (Path, Found, Hears),
        friend: (Path, Found, Hears),
    }

    fn two(host: Kind, friend: Kind) -> Two {
        let world = World::new(LAN, 5);
        world.watch();
        let servers = SERVERS.map(|server| server.parse().unwrap());
        let open = |outside, kind| Path::open_on(world.behind(outside, kind), Place::Elsewhere, &servers).unwrap();
        let (host, friend) = (open("81.10.20.30", host), open("90.40.50.60", friend));
        Two { world, host, friend }
    }

    impl Two {
        fn reach(&self) {
            self.friend.0.reach(KEY, Side::Friend, &self.host.1.at);
            self.host.0.reach(KEY, Side::Host, &self.friend.1.at);
        }

        /// `reach`, up to where both have a way. Only the tests of that itself
        /// say how fast it has to be: the rest run beside a flood or two.
        fn join(&self) {
            self.reach();
            assert!(up(&self.host.2, TWO_SECONDS * 5) && up(&self.friend.2, TWO_SECONDS * 5));
        }
    }

    /// What `heard` says next that `wanted` takes, within `within`.
    fn next<T>(heard: &Hears, within: Duration, wanted: impl Fn(Heard) -> Option<T>) -> Option<T> {
        let until = Instant::now() + within;
        while let Ok(one) = heard.recv_timeout(until.saturating_duration_since(Instant::now())) {
            if let Some(found) = wanted(one) {
                return Some(found);
            }
        }
        None
    }

    fn up(heard: &Hears, within: Duration) -> bool {
        next(heard, within, |heard| matches!(heard, Heard::Up { .. }).then_some(())).is_some()
    }

    fn packet(heard: &Hears) -> Option<Vec<u8>> {
        next(heard, Duration::from_millis(400), |heard| if let Heard::Packet(packet) = heard { Some(packet) } else { None })
    }

    const TWO_SECONDS: Duration = Duration::from_secs(2);

    #[test]
    fn two_ordinary_routers_let_each_other_in() {
        let two = two(port_only(false), port_only(false));
        assert!(two.host.1.router == Router::Keeps && two.friend.1.router == Router::Keeps);
        let outside: Vec<_> = two.host.1.at.iter().filter(|at| !at.ip().to_string().starts_with("192.168.")).collect();
        assert!(outside.iter().all(|at| at.ip().to_string() == "81.10.20.30") && outside.len() == 1);
        // Linux adds the address in the home, after the outside one.
        assert_eq!(two.host.1.at.len(), if cfg!(target_os = "linux") { 2 } else { 1 });
        two.join();
        two.host.0.send(b"\x80sound");
        two.host.0.send_frame(vec![b"\x80one".to_vec(), b"\x80two".to_vec()], 10);
        let mut came: Vec<_> = (0..3).filter_map(|_| packet(&two.friend.2)).collect();
        came.sort();
        assert_eq!(came, [b"\x80one".to_vec(), b"\x80sound".to_vec(), b"\x80two".to_vec()]);
        two.friend.0.send(b"\x80pad");
        assert_eq!(packet(&two.host.2), Some(b"\x80pad".to_vec()));
    }

    /// An internet code between two PCs behind one router, which turns
    /// nothing round: the addresses in the home carry it.
    #[cfg(target_os = "linux")]
    #[test]
    fn an_internet_code_behind_one_router_goes_over_the_home_network() {
        let world = World::new(LAN, 5);
        let servers = SERVERS.map(|server| server.parse().unwrap());
        let open = || Path::open_on(world.behind("81.10.20.30", port_only(false)), Place::Elsewhere, &servers).unwrap();
        let two = Two { host: open(), friend: open(), world: world.clone() };
        two.reach();
        assert!(up(&two.host.2, TWO_SECONDS) && up(&two.friend.2, TWO_SECONDS));
        two.friend.0.send(b"\x80pad");
        assert_eq!(packet(&two.host.2), Some(b"\x80pad".to_vec()));
    }

    /// Behind two routers an address in the home is someone else's, and
    /// nothing is sent to it.
    #[test]
    fn an_address_in_the_home_from_another_home_is_never_asked() {
        let two = two(port_only(false), port_only(false));
        two.world.watch();
        two.join();
        for pc in [0, 1] {
            assert!(sent_to(&two.world.left(), pc).iter().all(|at| !at.ip().to_string().starts_with("192.168.")));
        }
    }

    #[test]
    fn one_difficult_router_gets_through_to_one_that_isnt_strict() {
        for lets in [Lets::Address, Lets::Anyone] {
            for host_changes in [true, false] {
                let easy = Kind { changes: false, lets };
                let two = if host_changes { two(port_only(true), easy) } else { two(easy, port_only(true)) };
                assert!([&two.host, &two.friend].iter().any(|end| end.1.router == Router::Changes));
                two.reach();
                assert!(up(&two.host.2, TWO_SECONDS) && up(&two.friend.2, TWO_SECONDS), "{lets:?}, host changes: {host_changes}");
            }
        }
    }

    #[test]
    fn two_difficult_routers_dont_and_it_goes_on_trying_quietly() {
        let two = two(port_only(true), port_only(true));
        two.reach();
        assert!(!up(&two.host.2, TWO_SECONDS));
        let why = address::NoWay::why(Place::Elsewhere, (two.host.1.router, &two.host.1.at), (two.friend.1.router, &two.friend.1.at));
        assert_eq!(why, address::NoWay::BothChange);
    }

    #[test]
    fn a_network_without_an_answer_says_so() {
        let world = World::new(LAN, 1);
        world.server_answers(false);
        let began = Instant::now();
        let (_path, found, _heard) = Path::open_on(world.behind("81.10.20.30", port_only(false)), Place::Elsewhere, &[SERVERS[0].parse().unwrap()]).unwrap();
        assert!(found.at.is_empty() && found.router == Router::Unknown);
        assert!(began.elapsed() < Duration::from_secs(3));
    }

    /// C7: nothing goes to the friend before Let in, whatever is asked for.
    #[test]
    fn nothing_goes_to_the_other_pc_before_it_is_reached() {
        let two = two(port_only(false), port_only(false));
        let servers: std::collections::HashSet<SocketAddr> = SERVERS.iter().map(|server| server.parse().unwrap()).collect();
        two.friend.0.reach(KEY, Side::Friend, &two.host.1.at);
        two.host.0.setup(1, "abcd", "abcdefghijklmnopqrstuvwx");
        two.host.0.send(b"\x80sound");
        two.host.0.send_frame(vec![b"\x80picture".to_vec()], 5);
        two.host.0.bye();
        std::thread::sleep(Duration::from_millis(500));
        let left = two.world.left();
        assert_eq!(sent_to(&left, 0), servers);
        assert!(left.iter().filter(|one| one.pc == 0).all(|one| one.packet.len() == 20), "only the question");
    }

    /// C23: a code that names other places has nothing sent to them.
    #[test]
    fn nothing_goes_to_an_address_that_isnt_allowed() {
        let two = two(port_only(false), port_only(false));
        let bad = ["127.0.0.1:26762", "192.168.1.1:5000", "10.0.0.5:5000", "81.10.20.31:80", "[::1]:5000", "224.0.0.251:5353", "[::ffff:127.0.0.1]:5000"];
        let mut at: Vec<SocketAddr> = bad.iter().map(|at| at.parse().unwrap()).collect();
        at.extend(&two.friend.1.at);
        two.host.0.reach(KEY, Side::Host, &at);
        // Its address in the home is another home's here.
        let friend: Vec<SocketAddr> = two.friend.1.at.iter().filter(|at| !at.ip().to_string().starts_with("192.168.")).copied().collect();
        std::thread::sleep(Duration::from_millis(300));
        let to = sent_to(&two.world.left(), 0);
        assert!(friend.iter().all(|at| to.contains(at)));
        assert!(to.iter().all(|at| friend.contains(at) || SERVERS.contains(&at.to_string().as_str())), "{}", to.len());
    }

    /// C8 and C22: packets that are forged, changed, played again or sent back
    /// at their maker, from an address the friend isn't at.
    #[test]
    fn a_stranger_changes_nothing() {
        let two = two(port_only(false), port_only(false));
        two.join();
        std::thread::sleep(Duration::from_millis(200));
        // Everything both sent so far: the friend's to be played again, the
        // host's to be sent back at it.
        let left = two.world.left();
        // One that isn't there yet would be new to the host, not played again.
        std::thread::sleep(Duration::from_millis(200));
        let route = two.host.0.shared.now().route;
        let stranger: SocketAddr = "77.1.2.3:4444".parse().unwrap();
        let mut all: Vec<Vec<u8>> = left.into_iter().map(|one| one.packet).filter(|packet| packet[0] >= packet::PROBE).collect();
        assert!(all.len() > 5);
        for (at, body) in [
            Body::Setup { epoch: 9, ufrag: "evil".into(), pass: "abcdefghijklmnopqrstuvwx".into() },
            Body::Probe { what: What::Bye, sent: 0, echo: 0 },
            Body::Probe { what: What::Ask, sent: 0, echo: 0 },
            Body::Probe { what: What::Rests, sent: 0, echo: 0 },
            Body::Probe { what: What::Again, sent: 0, echo: 0 },
            Body::Report { received: 0, mended: 0, lost: 9, delay_us: 0, kbps: 0 },
        ].into_iter().enumerate() {
            all.push(packet::write(&Signed { side: Side::Friend, counter: u64::MAX - 9 + at as u64, body }, &[8; 32]));
        }
        all.push([&[packet::DATA, 0, 0, 0], b"\x80evil".as_slice()].concat());
        let mut changed = all.clone();
        changed.iter_mut().for_each(|packet| packet[5] ^= 1);
        two.world.left();
        for packet in all.iter().chain(&changed) {
            two.world.slip_in(0, stranger, packet);
        }
        std::thread::sleep(Duration::from_millis(300));
        let told = next(&two.host.2, Duration::from_millis(50), |heard| match heard {
            Heard::Packet(_) => Some("a packet"),
            Heard::Setup { .. } => Some("a set-up"),
            Heard::Bye => Some("a goodbye"),
            Heard::Rests | Heard::Again => Some("a session at rest"),
            Heard::Down => Some("the way gone"),
            Heard::Up { .. } | Heard::Line(_) => None,
        });
        assert_eq!(told, None);
        assert!(!sent_to(&two.world.left(), 0).contains(&stranger), "a stranger is never answered");
        let now = two.host.0.shared.now();
        assert!(now.route == route && now.known.iter().all(|known| known.at != stranger));
        assert!(now.heard_counter < 10_000);
    }

    const VICTIM: &str = "77.1.2.3:4444";

    fn signed(side: Side, counter: u64, body: Body) -> Vec<u8> {
        packet::write(&Signed { side, counter, body }, &KEY)
    }

    /// The numbers PC `pc` sent to `to` in its asks, and when by its clock.
    fn asked(world: &World, pc: usize, side: Side, to: SocketAddr) -> Vec<(u64, u64)> {
        let asks = world.left().into_iter().filter(|one| one.pc == pc && one.to == to);
        asks.filter_map(|one| match packet::read(&one.packet, &KEY, side)?.body {
            Body::Probe { what: What::Ask, sent, echo } => Some((echo, sent)),
            _ => None,
        }).collect()
    }

    /// C8: a friend who names someone else's address can't make the host take
    /// it for the way, whatever is known of when the host asked there.
    #[test]
    fn an_answer_counts_only_with_the_number_that_was_sent_to_that_address() {
        let two = two(port_only(false), port_only(false));
        let (friend, victim) = (two.friend.1.at[0], VICTIM.parse().unwrap());
        let host = &two.host.0.shared;
        two.host.0.reach(KEY, Side::Host, &[friend, victim]);
        std::thread::sleep(Duration::from_millis(120));
        let asks = asked(&two.world, 0, Side::Host, friend);
        let (number, sent) = asks[0];
        let mut counter = 0;
        let mut answer = |from: SocketAddr, echo: u64| {
            counter += 1;
            two.world.slip_in(0, from, &signed(Side::Friend, counter, Body::Probe { what: What::Answer, sent: 0, echo }));
        };
        for echo in [0, number].into_iter().chain(sent.saturating_sub(50)..sent + 400) {
            answer(victim, echo);
        }
        answer(friend, sent);
        std::thread::sleep(Duration::from_millis(100));
        assert!(host.now().route.is_none() && !host.now().up);
        answer(friend, number);
        assert!(up(&two.host.2, TWO_SECONDS));
        assert_eq!(host.now().route, Some(friend));
        let all: std::collections::HashSet<u64> = asked(&two.world, 0, Side::Host, friend).into_iter().chain(asks).map(|(number, _)| number).collect();
        assert!(all.len() > 1 && !all.contains(&0), "another each time");
    }

    /// The same for the friend's side, which goes where the host points.
    #[test]
    fn the_way_the_host_picks_is_taken_only_once_it_answers() {
        let two = two(port_only(false), port_only(false));
        let victim: SocketAddr = VICTIM.parse().unwrap();
        let friend = &two.friend.0.shared;
        two.friend.0.reach(KEY, Side::Friend, &two.host.1.at);
        for counter in 1..=100 {
            two.world.slip_in(1, victim, &signed(Side::Host, counter, Body::Probe { what: What::Chosen, sent: 5, echo: 7 }));
            two.friend.0.send(b"\x80pad");
        }
        std::thread::sleep(Duration::from_millis(300));
        assert!(friend.now().route.is_none() && !friend.now().up);
        let left = two.world.left();
        assert!(left.iter().filter(|one| one.to == victim).all(|one| one.packet[0] == packet::PROBE), "questions and answers, no pad");
        let number = left.iter().filter(|one| one.to == victim).find_map(|one| match packet::read(&one.packet, &KEY, Side::Friend)?.body {
            Body::Probe { what: What::Ask, echo, .. } => Some(echo),
            _ => None,
        });
        two.world.slip_in(1, victim, &signed(Side::Host, 101, Body::Probe { what: What::Answer, sent: 5, echo: number.unwrap() }));
        assert!(up(&two.friend.2, TWO_SECONDS));
        assert_eq!(friend.now().route, Some(victim));
    }

    fn data(left: &[super::net::Left], pc: usize) -> usize {
        left.iter().filter(|one| one.pc == pc && one.packet[0] < packet::PROBE).count()
    }

    #[test]
    fn nothing_more_is_sent_once_the_way_is_gone() {
        let two = two(port_only(false), port_only(false));
        two.join();
        two.world.change(|way| way.cut = true);
        for (_, _, heard) in [&two.host, &two.friend] {
            assert!(next(heard, Duration::from_secs(4), |heard| matches!(heard, Heard::Down).then_some(())).is_some());
        }
        std::thread::sleep(Duration::from_millis(50));
        two.world.left();
        for _ in 0..20 {
            for (path, _, _) in [&two.host, &two.friend] {
                path.send(b"\x80sound");
                path.send_frame(vec![b"\x80picture".to_vec()], 5);
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        let left = two.world.left();
        assert!(left.iter().any(|one| one.pc == 0), "it still looks for the way");
        assert_eq!((data(&left, 0), data(&left, 1)), (0, 0));
        two.world.change(|way| way.cut = false);
        assert!(up(&two.host.2, Duration::from_secs(1)) && up(&two.friend.2, Duration::from_secs(1)));
        two.host.0.send(b"\x80again");
        assert_eq!(packet(&two.friend.2), Some(b"\x80again".to_vec()));
    }

    /// A removed friend's Omoio may not listen to the goodbye.
    #[test]
    fn after_a_goodbye_nothing_is_taken_and_nothing_sent() {
        let two = two(port_only(false), port_only(false));
        two.join();
        let friend = two.friend.1.at[0];
        two.host.0.bye();
        two.world.left();
        for turn in 0..20u8 {
            two.world.slip_in(0, friend, &[packet::DATA, 0, 200, turn, 0x80, turn]);
            two.host.0.send(b"\x80sound");
            two.host.0.send_frame(vec![b"\x80picture".to_vec()], 5);
        }
        assert_eq!(packet(&two.host.2), None);
        let left = two.world.left();
        assert_eq!(data(&left, 0), 0);
        assert_eq!(left.iter().filter(|one| one.pc == 0).count(), usize::from(GOODBYES), "but the goodbyes go out");
    }

    /// C20: a friend holds the key, so what they sign is limited as well.
    #[test]
    fn a_friend_who_signs_far_too_much_is_not_answered_for_all_of_it() {
        let two = two(port_only(false), port_only(false));
        two.join();
        let friend = two.friend.1.at[0];
        let began = Instant::now();
        two.world.left();
        for turn in 0..20_000 {
            let body = match turn % 2 {
                0 => Body::Probe { what: What::Ask, sent: 0, echo: turn },
                _ => Body::Report { received: 1, mended: 0, lost: 0, delay_us: 1, kbps: 5 },
            };
            two.world.slip_in(0, friend, &signed(Side::Friend, 1_000_000 + turn, body));
        }
        until_quiet(&two.world);
        let seconds = began.elapsed().as_secs() as usize + 1;
        let sent = two.world.left().iter().filter(|one| one.pc == 0).count();
        assert!(sent > 100 && sent <= (SIGNED as usize + 60) * (seconds + 1), "{sent} in {seconds} s");
        let mut reports = 0;
        while let Ok(heard) = two.host.2.try_recv() {
            reports += usize::from(matches!(heard, Heard::Line(_)));
        }
        assert!(reports <= 1, "{reports} waited");
    }

    /// Waits until everything that was put in front of the host is taken.
    fn until_quiet(world: &World) {
        let until = Instant::now() + Duration::from_secs(20);
        while world.waits(0) > 0 && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(5));
        }
        std::thread::sleep(Duration::from_millis(20));
    }

    /// Only the way in use says how to connect and how the line does, and a
    /// new connection is asked for once a second at most.
    #[test]
    fn set_ups_and_reports_count_only_from_the_way_in_use_and_not_too_often() {
        let two = two(port_only(false), port_only(false));
        two.join();
        let (friend, other) = (two.friend.1.at[0], VICTIM.parse().unwrap());
        let mut counter = 1_000_000;
        let mut say = |from: SocketAddr, body: Body| {
            counter += 1;
            two.world.slip_in(0, from, &signed(Side::Friend, counter, body));
        };
        let setup = |epoch: u16| Body::Setup { epoch, ufrag: "abcd".into(), pass: "abcdefghijklmnopqrstuvwx".into() };
        let report = |kbps| Body::Report { received: 1, mended: 0, lost: 0, delay_us: 0, kbps };
        say(other, setup(9));
        say(other, report(99));
        say(friend, setup(1));
        // Looked at before the next report, which would take the place of this
        // one.
        let (mut epochs, mut rates) = (Vec::new(), Vec::new());
        while epochs.is_empty() {
            match two.host.2.recv_timeout(TWO_SECONDS).unwrap() {
                Heard::Setup { epoch, .. } => epochs.push(epoch),
                Heard::Line(line) => rates.push(line.kbps),
                _ => {}
            }
        }
        assert!(!rates.contains(&99), "a report from another address was taken");
        for epoch in 2..=5 {
            say(friend, setup(epoch));
        }
        say(friend, report(11));
        std::thread::sleep(Duration::from_millis(100));
        while let Ok(heard) = two.host.2.try_recv() {
            match heard {
                Heard::Setup { epoch, .. } => epochs.push(epoch),
                Heard::Line(line) => rates.push(line.kbps),
                _ => {}
            }
        }
        assert_eq!((epochs, rates.last()), (vec![1], Some(&11)));
        std::thread::sleep(SETUP_AT_MOST);
        say(friend, setup(6));
        let later = next(&two.host.2, TWO_SECONDS, |heard| if let Heard::Setup { epoch, .. } = heard { Some(epoch) } else { None });
        assert_eq!(later, Some(6));
    }

    /// WebRTC says a lost word again only after waiting, longer each time.
    #[test]
    fn what_was_said_while_the_way_was_gone_goes_again_as_soon_as_it_is_back() {
        let two = two(port_only(false), port_only(false));
        two.join();
        two.friend.0.send(b"\x17long ago");
        assert!(packet(&two.host.2).is_some());
        std::thread::sleep(Duration::from_millis(400));
        two.world.change(|way| way.cut = true);
        std::thread::sleep(Duration::from_millis(500));
        two.friend.0.send(b"\x80picture");
        two.friend.0.send(b"\x17pad");
        two.world.change(|way| way.cut = false);
        let back = Instant::now();
        assert_eq!(packet(&two.host.2), Some(b"\x17pad".to_vec()));
        assert!(back.elapsed() < Duration::from_millis(400), "{:?}", back.elapsed());
        assert_eq!(packet(&two.host.2), None, "once, and nothing from before the cut");
    }

    /// Sound and pads don't wait for a whole picture to be out.
    #[test]
    fn a_packet_alone_goes_out_between_those_of_a_large_picture() {
        let two = two(port_only(false), port_only(false));
        two.join();
        two.host.0.pace(2_000);
        two.world.left();
        // 200 ms of it, at four times the rate.
        two.host.0.send_frame((0..200u8).map(|at| [vec![0x80, at], vec![0; 1_000]].concat()).collect(), 10);
        std::thread::sleep(Duration::from_millis(30));
        let began = Instant::now();
        two.host.0.send(b"\x80sound");
        let took = began.elapsed();
        std::thread::sleep(Duration::from_millis(500));
        let left: Vec<_> = two.world.left().into_iter().filter(|one| one.pc == 0 && one.packet[0] < packet::PROBE).collect();
        let at = left.iter().position(|one| one.packet.ends_with(b"sound")).unwrap();
        assert!(left.len() == 221 && at < 200, "number {at} of {}, after {took:?}", left.len());
    }

    /// Anyone the router lets in could send these.
    #[test]
    fn packets_longer_than_any_of_ours_cost_no_time() {
        let outside = outside::Outside::open().unwrap();
        let sends = std::net::UdpSocket::bind("127.0.0.1:0").unwrap();
        for _ in 0..500 {
            sends.send_to(&[0xC0; 3_000], ("127.0.0.1", outside.port())).unwrap();
        }
        sends.send_to(b"small", ("127.0.0.1", outside.port())).unwrap();
        let (began, mut packet) = (Instant::now(), [0; 2048]);
        while began.elapsed() < Duration::from_secs(3) {
            if outside.receive(&mut packet).is_some_and(|(length, _)| packet[..length] == *b"small") {
                break;
            }
        }
        assert!(began.elapsed() < Duration::from_millis(350), "{:?}", began.elapsed());
    }

    #[test]
    fn the_set_up_comes_once_for_each_connection_and_a_goodbye_ends_it() {
        let two = two(port_only(false), port_only(false));
        let pass = "abcdefghijklmnopqrstuvwx";
        two.host.0.setup(1, "host", pass);
        two.friend.0.setup(1, "frnd", pass);
        two.reach();
        let setup = |heard: &Hears| next(heard, TWO_SECONDS, |heard| if let Heard::Setup { epoch, ufrag, pass } = heard { Some((epoch, ufrag, pass)) } else { None });
        assert_eq!(setup(&two.host.2), Some((1, "frnd".into(), pass.into())));
        assert_eq!(setup(&two.friend.2), Some((1, "host".into(), pass.into())));
        two.host.0.setup(2, "next", pass);
        assert_eq!(setup(&two.friend.2), Some((2, "next".into(), pass.into())));
        assert_eq!(setup(&two.friend.2), None, "said again, but heard once");
        let Two { world: _world, host, friend } = two;
        host.0.bye();
        drop(host.0);
        assert!(next(&friend.2, Duration::from_millis(500), |heard| matches!(heard, Heard::Bye).then_some(())).is_some());
    }

    #[test]
    fn a_way_that_goes_is_said_to_be_gone_after_three_seconds_and_comes_back() {
        let two = two(port_only(false), port_only(false));
        two.join();
        two.world.change(|way| way.cut = true);
        let cut = Instant::now();
        for (_, _, heard) in [&two.host, &two.friend] {
            assert!(next(heard, Duration::from_secs(4), |heard| matches!(heard, Heard::Down).then_some(())).is_some());
            assert!((2_800..3_600).contains(&(cut.elapsed().as_millis() as u64)), "{:?}", cut.elapsed());
        }
        two.world.change(|way| way.cut = false);
        assert!(up(&two.host.2, Duration::from_secs(1)) && up(&two.friend.2, Duration::from_secs(1)));
    }

    /// The same friend finds the way again with the same key, and is heard to
    /// ask. The question sent again by someone else, or made with another key,
    /// is nothing.
    #[test]
    fn only_the_same_friend_can_ask_back_into_a_session_at_rest() {
        let two = two(port_only(false), port_only(false));
        two.join();
        let asks = |heard: &Hears, within| next(heard, within, |heard| matches!(heard, Heard::Again).then_some(())).is_some();
        two.host.0.call(Some(What::Rests));
        two.friend.0.call(Some(What::Rests));
        for (_, _, heard) in [&two.host, &two.friend] {
            assert!(next(heard, TWO_SECONDS, |heard| matches!(heard, Heard::Rests).then_some(())).is_some());
        }
        two.world.left();
        two.friend.0.call(Some(What::Again));
        assert!(asks(&two.host.2, TWO_SECONDS));
        two.friend.0.call(None);
        std::thread::sleep(Duration::from_millis(100));
        while two.host.2.try_recv().is_ok() {}
        let friend = two.friend.1.at[0];
        let again: Vec<_> = two.world.left().into_iter().filter(|one| {
            one.pc == 1 && packet::read(&one.packet, &KEY, Side::Friend).is_some_and(|read| matches!(read.body, Body::Probe { what: What::Again, .. }))
        }).collect();
        assert!(!again.is_empty());
        let guess = packet::write(&Signed { side: Side::Friend, counter: u64::MAX, body: Body::Probe { what: What::Again, sent: 0, echo: 0 } }, &[8; 32]);
        for from in [friend, VICTIM.parse().unwrap()] {
            again.iter().for_each(|one| two.world.slip_in(0, from, &one.packet));
            two.world.slip_in(0, from, &guess);
        }
        assert!(!asks(&two.host.2, Duration::from_millis(500)));
    }

    #[test]
    fn a_new_address_at_home_is_followed() {
        let world = World::new(LAN, 3);
        let host = Path::open_on(world.at_home("192.168.1.20:50000"), Place::Home, &[]).unwrap();
        let friend = Path::open_on(world.at_home("192.168.1.30:50001"), Place::Home, &[]).unwrap();
        assert_eq!(host.1.at, ["192.168.1.20:50000".parse().unwrap()]);
        friend.0.reach(KEY, Side::Friend, &host.1.at);
        host.0.reach(KEY, Side::Host, &friend.1.at);
        assert!(up(&host.2, TWO_SECONDS) && up(&friend.2, TWO_SECONDS));
        world.moves(1, "192.168.1.77");
        std::thread::sleep(Duration::from_millis(1_000));
        host.0.send(b"\x80there");
        assert_eq!(packet(&friend.2), Some(b"\x80there".to_vec()));
    }

    #[test]
    fn a_dropped_path_ends_at_once_and_leaves_no_thread_waiting() {
        let (path, found, heard) = Path::open(Place::Home).unwrap();
        assert!(found.at.iter().all(|at| at.port() >= 1024 && !at.ip().is_loopback()));
        assert!(found.router == Router::Unknown);
        let began = Instant::now();
        drop(path);
        assert!(began.elapsed() < Duration::from_secs(1), "{:?}", began.elapsed());
        assert_eq!(heard.iter().count(), 0);
    }

    #[test]
    fn this_pcs_networks_are_read() {
        let nets = networks();
        let out = std::net::UdpSocket::bind("0.0.0.0:0").unwrap();
        // Picks the address Windows would send from, and sends nothing.
        if out.connect("162.159.207.0:9").is_ok() {
            let own = out.local_addr().unwrap().ip();
            let mine: Vec<_> = nets.iter().filter(|net| net.ip == own).collect();
            assert!(!mine.is_empty() && mine.iter().any(|net| net.gateway.is_some()));
        }
        assert!(nets.iter().all(|net| net.prefix <= if net.ip.is_ipv4() { 32 } else { 128 }));
    }
}
