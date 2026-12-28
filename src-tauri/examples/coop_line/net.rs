//! An internet made up in memory: two PCs, their routers, an address server
//! and a line that delays and loses. Nothing leaves the process, so the
//! addresses can be ones that `address::allowed` takes for real.
//!
//! The example and the tests in src/coop/path.rs both read this file, and
//! each gives it `Wire` and `Net` from where it stands.

use super::{Net, Wire};
use std::collections::{HashMap, HashSet, VecDeque};
use std::net::{IpAddr, SocketAddr};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

pub const SERVERS: [&str; 2] = ["162.159.207.0:3478", "162.159.207.0:443"];

/// How long a router remembers a port nothing goes out of. Some home routers
/// take half a minute, the shortest that is common.
pub const FORGETS: Duration = Duration::from_secs(30);

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Lets {
    /// Anyone in, once a port is open.
    Anyone,
    /// Any port of an address that was sent to.
    Address,
    /// Only the address and port that were sent to.
    Port,
}

#[derive(Clone, Copy, Debug)]
pub struct Kind {
    /// Another outside port for each address and port that is sent to.
    pub changes: bool,
    pub lets: Lets,
}

/// What happens to a packet on its way. The same both ways.
#[derive(Clone, Copy, Default, PartialEq)]
pub struct Way {
    pub delay_ms: f64,
    pub jitter_ms: f64,
    /// The share lost one by one, and in runs of 3 to 8.
    pub lost: f64,
    pub lost_in_runs: f64,
    /// 0 for no limit. What doesn't fit waits, up to `buffer_ms`.
    pub kbps: f64,
    pub buffer_ms: f64,
    pub cut: bool,
}

/// Numbers by chance, the same ones for the same seed.
pub struct Chance(u64);

impl Chance {
    pub fn new(seed: u64) -> Chance {
        Chance(seed | 1)
    }

    /// From 0 up to 1.
    fn next(&mut self) -> f64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 11) as f64 / (1u64 << 53) as f64
    }
}

/// One direction of a line.
pub struct Lane {
    /// When the last packet is through the narrow part, and in.
    through: Instant,
    last: Instant,
    /// How many more are lost in this run.
    run: u32,
}

impl Lane {
    pub fn new() -> Lane {
        Lane { through: Instant::now(), last: Instant::now(), run: 0 }
    }

    /// When a packet of `length` bytes that leaves now is there, or nothing
    /// when it is lost.
    pub fn carries(&mut self, way: &Way, chance: &mut Chance, length: usize) -> Option<Instant> {
        let (roll, start, jitter) = (chance.next(), chance.next(), chance.next());
        let run = 3 + (chance.next() * 6.0) as u32;
        if way.cut {
            return None;
        }
        if self.run > 0 {
            self.run -= 1;
            return None;
        }
        // 5.5 packets are lost in a run of 3 to 8, on average.
        if start < way.lost_in_runs / 5.5 {
            self.run = run - 1;
            return None;
        }
        if roll < way.lost {
            return None;
        }
        let now = Instant::now();
        let mut out = now;
        if way.kbps > 0.0 {
            let through = self.through.max(now);
            if (through - now).as_secs_f64() * 1000.0 > way.buffer_ms {
                return None;
            }
            // With the 28 bytes of IPv4 and UDP around it.
            self.through = through + Duration::from_secs_f64((length + 28) as f64 * 8.0 / way.kbps / 1000.0);
            out = self.through;
        }
        self.last = self.last.max(out + Duration::from_secs_f64((way.delay_ms + jitter * way.jitter_ms) / 1000.0));
        Some(self.last)
    }
}

struct Router {
    outside: IpAddr,
    kind: Kind,
    next: u16,
    /// Outside port by who is sent to, or by nothing when it keeps one.
    ports: HashMap<Option<SocketAddr>, u16>,
    sent: HashMap<(u16, SocketAddr), Instant>,
    used: HashMap<u16, Instant>,
}

struct Pc {
    inside: SocketAddr,
    router: Option<Router>,
    networks: Vec<Net>,
    inbox: VecDeque<(Vec<u8>, SocketAddr)>,
    /// The way to this PC.
    lane: Lane,
}

/// One packet as it left a PC: who sent it, where to, and what.
pub struct Left {
    pub pc: usize,
    pub to: SocketAddr,
    pub packet: Vec<u8>,
}

struct State {
    pcs: Vec<Pc>,
    way: Way,
    flying: VecDeque<(Instant, SocketAddr, SocketAddr, Vec<u8>)>,
    chance: Chance,
    left: Vec<Left>,
    keep: bool,
    answers: bool,
}

pub struct World {
    state: Mutex<State>,
    came: Condvar,
}

impl State {
    /// Who would get a packet from `from` to `to` now.
    fn receiver(&self, from: SocketAddr, to: SocketAddr) -> Option<usize> {
        self.pcs.iter().position(|pc| match &pc.router {
            None => pc.inside == to,
            // Over the home network, which no router stands in.
            Some(_) if pc.inside == to && inside(from) => true,
            Some(router) => {
                let fresh = |at: Option<&Instant>| at.is_some_and(|at| at.elapsed() < FORGETS);
                let sent = |test: &dyn Fn(&SocketAddr) -> bool| router.sent.iter().any(|((port, there), at)| *port == to.port() && test(there) && at.elapsed() < FORGETS);
                router.outside == to.ip()
                    && fresh(router.used.get(&to.port()))
                    && match router.kind.lets {
                        Lets::Anyone => true,
                        Lets::Address => sent(&|there| there.ip() == from.ip()),
                        Lets::Port => sent(&|there| *there == from),
                    }
            }
        })
    }

    fn fly(&mut self, from: SocketAddr, to: SocketAddr, packet: Vec<u8>) {
        if self.way.cut {
            return;
        }
        // An address server is as far away, and never loses anything.
        if SERVERS.iter().any(|server| server.parse().is_ok_and(|server: SocketAddr| server == to || server == from)) {
            let wait = Duration::from_secs_f64((self.way.delay_ms + self.chance.next() * self.way.jitter_ms) / 1000.0);
            self.flying.push_back((Instant::now() + wait, from, to, packet));
            return;
        }
        let there = |pc: &&mut Pc| {
            pc.router.as_ref().map_or(pc.inside == to, |router| router.outside == to.ip() || (pc.inside == to && inside(from)))
        };
        let Some(pc) = self.pcs.iter_mut().find(there) else { return };
        if let Some(at) = pc.lane.carries(&self.way, &mut self.chance, packet.len()) {
            self.flying.push_back((at, from, to, packet));
        }
    }
}

fn inside(at: SocketAddr) -> bool {
    matches!(at.ip(), IpAddr::V4(ip) if ip.is_private())
}

impl World {
    pub fn new(way: Way, seed: u64) -> Arc<World> {
        let state = State { pcs: Vec::new(), way, flying: VecDeque::new(), chance: Chance::new(seed), left: Vec::new(), keep: false, answers: true };
        let world = Arc::new(World { state: Mutex::new(state), came: Condvar::new() });
        let turns = Arc::downgrade(&world);
        std::thread::spawn(move || {
            while let Some(world) = turns.upgrade() {
                world.deliver();
                drop(world);
                std::thread::sleep(Duration::from_micros(300));
            }
        });
        world
    }

    fn deliver(&self) {
        let mut state = self.state.lock().unwrap();
        let now = Instant::now();
        let (due, later): (Vec<_>, Vec<_>) = state.flying.drain(..).partition(|flying| flying.0 <= now);
        state.flying = later.into();
        for (_, from, to, packet) in due {
            if SERVERS.iter().any(|server| server.parse() == Ok(to)) {
                if state.answers {
                    if let Some(answer) = answer(&packet, from) {
                        state.fly(to, from, answer);
                    }
                }
            } else if let Some(pc) = state.receiver(from, to) {
                state.pcs[pc].inbox.push_back((packet, from));
                self.came.notify_all();
            }
        }
    }

    /// Puts a PC behind a router of `kind`, with `outside` as its address.
    pub fn behind(self: &Arc<Self>, outside: &str, kind: Kind) -> Arc<End> {
        let before = self.state.lock().unwrap().pcs.len() as u16;
        // Ports of its own, since two of these may share one outside address.
        let next = 40_000 + 1_000 * before;
        let router = Router { outside: outside.parse().unwrap(), kind, next, ports: HashMap::new(), sent: HashMap::new(), used: HashMap::new() };
        let inside = SocketAddr::new("192.168.1.20".parse().unwrap(), 50_000 + before);
        self.add(inside, Some(router))
    }

    /// Puts a PC on the home's own network.
    pub fn at_home(self: &Arc<Self>, inside: &str) -> Arc<End> {
        self.add(inside.parse().unwrap(), None)
    }

    fn add(self: &Arc<Self>, inside: SocketAddr, router: Option<Router>) -> Arc<End> {
        let mut state = self.state.lock().unwrap();
        let networks = vec![Net::of(inside.ip(), 24, Some("192.168.1.1".parse().unwrap()))];
        state.pcs.push(Pc { inside, router, networks, inbox: VecDeque::new(), lane: Lane::new() });
        Arc::new(End { world: self.clone(), pc: state.pcs.len() - 1 })
    }

    pub fn change(&self, change: impl FnOnce(&mut Way)) {
        change(&mut self.state.lock().unwrap().way);
    }

    /// Gives the PC another address, as a new network or a router that
    /// started again does.
    pub fn moves(&self, pc: usize, to: &str) {
        let mut state = self.state.lock().unwrap();
        let pc = &mut state.pcs[pc];
        match &mut pc.router {
            Some(router) => {
                router.outside = to.parse().unwrap();
                router.next += 1_000;
                router.ports.clear();
                router.sent.clear();
                router.used.clear();
            }
            None => pc.inside.set_ip(to.parse().unwrap()),
        }
    }

    pub fn server_answers(&self, answers: bool) {
        self.state.lock().unwrap().answers = answers;
    }

    /// Keeps every packet from now on, for `left`.
    pub fn watch(&self) {
        self.state.lock().unwrap().keep = true;
    }

    pub fn left(&self) -> Vec<Left> {
        std::mem::take(&mut self.state.lock().unwrap().left)
    }

    /// How many packets PC `pc` hasn't taken yet.
    pub fn waits(&self, pc: usize) -> usize {
        self.state.lock().unwrap().pcs[pc].inbox.len()
    }

    /// Puts a packet in front of a PC as if its router had let it in.
    pub fn slip_in(&self, pc: usize, from: SocketAddr, packet: &[u8]) {
        self.state.lock().unwrap().pcs[pc].inbox.push_back((packet.to_vec(), from));
        self.came.notify_all();
    }
}

/// One PC's end of it.
pub struct End {
    world: Arc<World>,
    pub pc: usize,
}

impl Wire for End {
    fn send(&self, packet: &[u8], to: SocketAddr) {
        let mut state = self.world.state.lock().unwrap();
        if state.keep {
            state.left.push(Left { pc: self.pc, to, packet: packet.to_vec() });
        }
        // Two behind one router reach each other's address in the home, and
        // the router turns nothing of theirs round.
        let outside = state.pcs[self.pc].router.as_ref().map(|router| router.outside);
        let beside = outside.is_some() && state.pcs.iter().any(|pc| pc.inside == to && pc.router.as_ref().map(|router| router.outside) == outside);
        if outside == Some(to.ip()) {
            return;
        }
        let pc = &mut state.pcs[self.pc];
        let mut from = pc.inside;
        if let Some(router) = pc.router.as_mut().filter(|_| !beside) {
            let key = router.kind.changes.then_some(to);
            let old = router.ports.get(&key).copied().filter(|port| router.used.get(port).is_some_and(|at| at.elapsed() < FORGETS));
            let port = old.unwrap_or_else(|| {
                router.next += 7;
                router.next
            });
            router.ports.insert(key, port);
            router.used.insert(port, Instant::now());
            router.sent.insert((port, to), Instant::now());
            from = SocketAddr::new(router.outside, port);
        }
        state.fly(from, to, packet.to_vec());
    }

    fn receive(&self, into: &mut [u8]) -> Option<(usize, SocketAddr)> {
        let mut state = self.world.state.lock().unwrap();
        if state.pcs[self.pc].inbox.is_empty() {
            state = self.world.came.wait_timeout(state, Duration::from_millis(100)).unwrap().0;
        }
        let (packet, from) = state.pcs[self.pc].inbox.pop_front()?;
        into[..packet.len()].copy_from_slice(&packet);
        Some((packet.len(), from))
    }

    fn wake(&self) {
        self.world.came.notify_all();
    }

    fn port(&self) -> u16 {
        self.world.state.lock().unwrap().pcs[self.pc].inside.port()
    }

    fn networks(&self) -> Vec<Net> {
        self.world.state.lock().unwrap().pcs[self.pc].networks.clone()
    }
}

/// A server's answer to a STUN question (RFC 8489, section 14.2), for IPv4.
fn answer(question: &[u8], from: SocketAddr) -> Option<Vec<u8>> {
    let IpAddr::V4(ip) = from.ip() else { return None };
    if question.len() != 20 || question[..2] != [0, 1] {
        return None;
    }
    let mut packet = vec![1, 1, 0, 12];
    packet.extend(&question[4..]);
    packet.extend([0, 0x20, 0, 8, 0, 1]);
    packet.extend((from.port() ^ 0x2112).to_be_bytes());
    packet.extend((ip.to_bits() ^ 0x2112_A442).to_be_bytes());
    Some(packet)
}

/// Every address a PC sent something to.
pub fn sent_to(left: &[Left], pc: usize) -> HashSet<SocketAddr> {
    left.iter().filter(|one| one.pc == pc).map(|one| one.to).collect()
}
