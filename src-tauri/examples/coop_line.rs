//! Tries the path between two PCs on one, over an internet made up in memory
//! (coop_line/net.rs), and prints what it measured.
//!
//!   cargo run --example coop_line -- <what> [seed]
//!
//! | What | |
//! |---|---|
//! | open | two routers of every kind, and what is said when they can't |
//! | wait | the reply pasted after 0, 75 and 590 seconds, which takes ten minutes |
//! | relay | what the friend's relay adds, over real sockets on 127.0.0.1 |
//! | loss | delay, loss and runs of loss, with and without repair |
//! | narrow | a line that falls from 12 to 4 Mbit/s |
//! | cuts | 2, 20 and 61 seconds without a line |
//! | moves | a new address in play, behind each kind of router |
//! | webrtc | cuts and swapped fingerprints with a real WebRTC connection on top |
//! | card | two paths over this PC's own network card |
//! | server | this PC's outside address and router, by the address server |
//! | fuzz | changed and made-up input for every reader, for `seed` seconds |

use omoio_lib::coop::path::{self, Found, Heard, Path, Wire};
use omoio_lib::coop::relay;
use omoio_lib::core::coop::address::{Net, NoWay, GIVE_UP};
use omoio_lib::core::coop::code::{self, Fingerprint, Invite, Name, Place, Reply, Router};
use omoio_lib::core::coop::packet;
use omoio_lib::core::coop::rate::{Rate, Setting};
use omoio_lib::core::coop::Side;
use std::collections::HashMap;
use std::net::{SocketAddr, UdpSocket};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};
use std::sync::mpsc::Receiver;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

#[path = "coop_line/net.rs"]
#[allow(dead_code)]
mod net;
#[path = "coop_line/webrtc.rs"]
mod webrtc;
use net::{Kind, Lets, Way, World, SERVERS};

const KEY: [u8; 32] = [7; 32];
const HOME: Way = Way { delay_ms: 20.0, jitter_ms: 2.0, lost: 0.0, lost_in_runs: 0.0, kbps: 0.0, buffer_ms: 0.0, cut: false };
const STRICT: Kind = Kind { changes: false, lets: Lets::Port };

type End = (Path, Found, Receiver<Heard>);

fn main() {
    let mut args = std::env::args().skip(1);
    let what = args.next().unwrap_or_default();
    let seed = args.next().and_then(|seed| seed.parse().ok()).unwrap_or(1);
    let load = Load::start();
    match what.as_str() {
        "open" => open(seed),
        "wait" => wait(seed),
        "relay" => relay_adds(),
        "loss" => loss(seed),
        "narrow" => narrow(seed),
        "cuts" => cuts(seed),
        "moves" => moves(seed),
        "webrtc" => webrtc::all(seed),
        "card" => card(),
        "server" => server(),
        "fuzz" => fuzz(Duration::from_secs(seed)),
        _ => return println!("open, wait, relay, loss, narrow, cuts, moves, webrtc, card, server or fuzz"),
    }
    println!("PC load while it ran: {}", load.end());
}

fn world(seed: u64, way: Way, host: Kind, friend: Kind) -> (Arc<World>, End, End) {
    let world = World::new(way, seed.wrapping_mul(0x9E37_79B9_7F4A_7C15));
    let servers = SERVERS.map(|server| server.parse().unwrap());
    let open = |outside: &str, kind| Path::open_on(world.behind(outside, kind), Place::Elsewhere, &servers).unwrap();
    let (host, friend) = (open("81.10.20.30", host), open("90.40.50.60", friend));
    (world, host, friend)
}

fn reach(host: &End, friend: &End) {
    friend.0.reach(KEY, Side::Friend, &host.1.at);
    host.0.reach(KEY, Side::Host, &friend.1.at);
}

fn wait_up(end: &End, within: Duration) -> Option<Duration> {
    let began = Instant::now();
    while let Ok(heard) = end.2.recv_timeout(within.saturating_sub(began.elapsed())) {
        if matches!(heard, Heard::Up { .. }) {
            return Some(began.elapsed());
        }
    }
    None
}

fn open(seed: u64) {
    let kinds = [("strict", false, Lets::Port), ("by address", false, Lets::Address), ("open", false, Lets::Anyone), ("changes port", true, Lets::Port)];
    println!("N1 to N3. 20 ms each way. Milliseconds from Let in until both sides have the way.");
    let tries: Vec<_> = kinds.iter().flat_map(|host| kinds.iter().map(move |friend| (*host, *friend))).collect();
    let each: Vec<_> = tries.into_iter().map(|((host_name, hc, hl), (friend_name, fc, fl))| {
        std::thread::spawn(move || {
            let (_world, host, friend) = world(seed, HOME, Kind { changes: hc, lets: hl }, Kind { changes: fc, lets: fl });
            // Through real codes, as the players do it.
            let (keys, theirs) = (Fingerprint([1; 32]), Fingerprint([2; 32]));
            let secret = code::secret().unwrap();
            let invite = Invite { place: Place::Elsewhere, router: host.1.router, secret, key: keys, console: omoio_lib::core::console::Console::WiiU, title: "Skylanders SWAP Force".into(), name: Name::clean("Bertram"), at: host.1.at.clone() };
            let invite = code::read_invite(&code::write_invite(&invite)).ok().unwrap();
            let key = packet::key(&invite.secret, &invite.key, &theirs);
            friend.0.reach(key, Side::Friend, &invite.at);
            let reply = Reply { router: friend.1.router, key: theirs, name: Name::clean("Mia"), at: friend.1.at.clone() };
            let reply = code::read_reply(&code::write_reply(&reply, &secret), &secret).ok().unwrap();
            let began = Instant::now();
            host.0.reach(packet::key(&secret, &keys, &reply.key), Side::Host, &reply.at);
            let up = wait_up(&host, GIVE_UP).and_then(|_| wait_up(&friend, GIVE_UP));
            let said = match up {
                Some(_) => format!("open after {:.0} ms", began.elapsed().as_secs_f64() * 1000.0),
                None => format!("not in {:.0} s: \"{}\"", began.elapsed().as_secs_f64(), NoWay::why(Place::Elsewhere, (host.1.router, &host.1.at), (reply.router, &reply.at)).words("Mia")),
            };
            format!("  host {host_name:<13} friend {friend_name:<13} {said}")
        })
    }).collect();
    each.into_iter().for_each(|one| println!("{}", one.join().unwrap()));
}

fn wait(seed: u64) {
    println!("N1. Both routers strict and forgetting a quiet port after 30 s.");
    let each: Vec<_> = [0, 75, 590].map(|seconds| {
        std::thread::spawn(move || {
            let (_world, host, friend) = world(seed, HOME, STRICT, STRICT);
            friend.0.reach(KEY, Side::Friend, &host.1.at);
            std::thread::sleep(Duration::from_secs(seconds));
            let began = Instant::now();
            host.0.reach(KEY, Side::Host, &friend.1.at);
            let up = wait_up(&host, GIVE_UP).and_then(|_| wait_up(&friend, GIVE_UP));
            println!("  reply after {seconds} s: {}", up.map_or("never".into(), |_| format!("open {:.0} ms after Let in", began.elapsed().as_secs_f64() * 1000.0)));
        })
    }).into();
    each.into_iter().for_each(|one| one.join().unwrap());
}

/// The friend's page and the host's end as two sockets, and between them
/// either nothing or the relay and both paths on this PC's own network card.
fn relay_adds() {
    let host = Path::open(Place::Home).unwrap();
    let friend = Path::open(Place::Home).unwrap();
    reach(&host, &friend);
    if wait_up(&host, GIVE_UP).is_none() || wait_up(&friend, GIVE_UP).is_none() {
        return println!("N4: the two paths didn't connect on this PC's network card");
    }
    let began = Instant::now();
    let clock = move || began.elapsed().as_micros() as u64;
    let trips = |send: &dyn Fn(&[u8]), page: &UdpSocket| {
        page.set_read_timeout(Some(Duration::from_millis(500))).unwrap();
        let mut took = Vec::new();
        let mut buffer = [0; 2048];
        for turn in 0..4_000u32 {
            let mut packet = vec![0x80; 1_100];
            packet[4..12].copy_from_slice(&clock().to_le_bytes());
            send(&packet);
            if page.recv_from(&mut buffer).is_ok() {
                took.push((clock() - u64::from_le_bytes(buffer[4..12].try_into().unwrap())) as f64 / 1000.0);
            }
            if turn % 4 == 0 {
                std::thread::sleep(Duration::from_millis(1));
            }
        }
        took
    };
    let page = UdpSocket::bind("127.0.0.1:0").unwrap();
    let plain = UdpSocket::bind("127.0.0.1:0").unwrap();
    let to = page.local_addr().unwrap();
    let mut without = trips(&|packet| { plain.send_to(packet, to).unwrap(); }, &page);

    // The path alone, answered where the relay would pass it on.
    let (told, tells) = std::sync::mpsc::channel();
    friend.0.hand_to(move |packet| { let _ = told.send((clock(), u64::from_le_bytes(packet[4..12].try_into().unwrap()))); });
    let mut alone = Vec::new();
    for turn in 0..4_000u32 {
        let mut packet = vec![0x80; 1_100];
        packet[4..12].copy_from_slice(&clock().to_le_bytes());
        host.0.send(&packet);
        if let Ok((now, sent)) = tells.recv_timeout(Duration::from_millis(500)) {
            alone.push((now - sent) as f64 / 1000.0);
        }
        if turn % 4 == 0 {
            std::thread::sleep(Duration::from_millis(1));
        }
    }
    let path = Arc::new(friend.0);
    let port = relay::start(path.clone()).unwrap();
    page.send_to(b"\x16page", ("127.0.0.1", port)).unwrap();
    std::thread::sleep(Duration::from_millis(100));
    let mut with = trips(&|packet| host.0.send(packet), &page);
    println!("N4. One way, 1,100 bytes, 4,000 times. Median and 95 of 100, in ms.");
    println!("  one socket to another       {}", middle(&mut without));
    println!("  both paths, no relay        {}", middle(&mut alone));
    println!("  both paths and the relay    {}", middle(&mut with));
    println!("  the relay adds              {:.3} ms at the median", with[with.len() / 2] - alone[alone.len() / 2]);
}

fn middle(all: &mut [f64]) -> String {
    all.sort_by(f64::total_cmp);
    match all.len() {
        0 => "nothing came".into(),
        n => format!("{:.2} / {:.2}  ({n})", all[n / 2], all[n * 95 / 100]),
    }
}

/// What came of the frames that were sent.
#[derive(Default)]
struct Tally {
    sent: u32,
    whole: u32,
    /// Trip of every whole frame, from when it was handed in, in ms.
    trips: Vec<f64>,
    /// When each whole frame came, by the runner's clock.
    at: Vec<f64>,
    mended: f64,
    lost: f64,
    reports: u32,
    settings: Vec<(f64, u32, Setting)>,
    events: Vec<(f64, &'static str, &'static str)>,
}

/// Runs a picture of 60 frames a second with sound beside it from the host
/// to the friend. The frames are only numbers, in as many packets as one of
/// that size takes, with one eight times as big each five seconds.
struct Runner {
    stop: Arc<AtomicBool>,
    began: Instant,
    tally: Arc<Mutex<Tally>>,
    threads: Vec<std::thread::JoinHandle<()>>,
}

impl Runner {
    fn start(host: End, friend: End, fixed: Option<(u32, usize)>, top: bool) -> Runner {
        let (stop, tally, began) = (Arc::new(AtomicBool::new(false)), Arc::new(Mutex::new(Tally::default())), Instant::now());
        let clock = move || began.elapsed().as_secs_f64() * 1000.0;
        let mut threads = Vec::new();
        let host_path = Arc::new(host.0);
        {
            let (stop, tally) = (stop.clone(), tally.clone());
            threads.push(std::thread::spawn(move || {
                let path = friend.0;
                let mut coming: HashMap<u32, (u16, f64)> = HashMap::new();
                while !stop.load(Relaxed) {
                    match friend.2.recv_timeout(Duration::from_millis(100)) {
                        Ok(Heard::Packet(packet)) if packet.len() >= 24 && packet[1] == b'v' => {
                            let frame = u32::from_le_bytes(packet[4..8].try_into().unwrap());
                            let count = u16::from_le_bytes(packet[8..10].try_into().unwrap());
                            let sent = f64::from_le_bytes(packet[12..20].try_into().unwrap());
                            let entry = coming.entry(frame).or_insert((0, sent));
                            entry.0 += 1;
                            if entry.0 == count {
                                coming.remove(&frame);
                                let mut tally = tally.lock().unwrap();
                                tally.whole += 1;
                                tally.trips.push(clock() - sent);
                                tally.at.push(clock());
                            }
                        }
                        Ok(Heard::Up { .. }) => tally.lock().unwrap().events.push((clock(), "friend", "up")),
                        Ok(Heard::Down) => tally.lock().unwrap().events.push((clock(), "friend", "down")),
                        _ => {}
                    }
                }
                drop(path);
            }));
        }
        let setting = Arc::new(Mutex::new(fixed.map_or(Rate::new(Place::Elsewhere).setting(), |(video_kbps, k)| Setting { video_kbps, k, height: 720 })));
        {
            let (stop, tally, setting, path) = (stop.clone(), tally.clone(), setting.clone(), host_path.clone());
            threads.push(std::thread::spawn(move || {
                let mut rate = Rate::new(Place::Elsewhere);
                if top {
                    (0..500).for_each(|turn| { rate.hear(path_line(0.0, 0), turn * 100); });
                    *setting.lock().unwrap() = rate.setting();
                    path.pace(rate.total_kbps());
                }
                while !stop.load(Relaxed) {
                    match host.2.recv_timeout(Duration::from_millis(100)) {
                        Ok(Heard::Line(line)) => {
                            let mut tally = tally.lock().unwrap();
                            tally.mended += f64::from(line.mended);
                            tally.lost += f64::from(line.lost);
                            tally.reports += 1;
                            if fixed.is_none() {
                                let new = rate.hear(line, 50_000 + clock() as u64);
                                *setting.lock().unwrap() = new;
                                path.pace(rate.total_kbps());
                                tally.settings.push((clock(), rate.total_kbps(), new));
                            }
                        }
                        Ok(Heard::Up { .. }) => tally.lock().unwrap().events.push((clock(), "host", "up")),
                        Ok(Heard::Down) => tally.lock().unwrap().events.push((clock(), "host", "down")),
                        _ => {}
                    }
                }
            }));
        }
        {
            let (stop, path) = (stop.clone(), host_path.clone());
            threads.push(std::thread::spawn(move || {
                let mut next = Instant::now();
                while !stop.load(Relaxed) {
                    path.send(&[0x80; 200]);
                    next += Duration::from_millis(10);
                    std::thread::sleep(next.saturating_duration_since(Instant::now()));
                }
            }));
        }
        {
            let (stop, tally) = (stop.clone(), tally.clone());
            threads.push(std::thread::spawn(move || {
                let mut next = Instant::now();
                for frame in 0u32.. {
                    if stop.load(Relaxed) {
                        break;
                    }
                    let now = *setting.lock().unwrap();
                    let bytes = now.video_kbps as usize * 1000 / 8 / 60 * if frame % 300 == 0 { 8 } else { 1 };
                    let count = bytes.div_ceil(1_150).max(1);
                    let packets = (0..count).map(|_| {
                        let mut packet = vec![0x80; (bytes / count + 50).max(24)];
                        packet[1] = b'v';
                        packet[4..8].copy_from_slice(&frame.to_le_bytes());
                        packet[8..10].copy_from_slice(&(count as u16).to_le_bytes());
                        packet[12..20].copy_from_slice(&clock().to_le_bytes());
                        // Each its own, or the second of two alike would be
                        // taken for the first sent twice.
                        packet[20..24].copy_from_slice(&(NUMBER.fetch_add(1, Relaxed) as u32).to_le_bytes());
                        packet
                    }).collect();
                    path_send(&host_path, packets, now.k);
                    tally.lock().unwrap().sent += 1;
                    next += Duration::from_nanos(16_666_667);
                    std::thread::sleep(next.saturating_duration_since(Instant::now()));
                }
            }));
        }
        Runner { stop, began, tally, threads }
    }

    fn clock(&self) -> f64 {
        self.began.elapsed().as_secs_f64() * 1000.0
    }

    fn end(self) -> Tally {
        self.stop.store(true, Relaxed);
        self.threads.into_iter().for_each(|thread| thread.join().unwrap());
        std::mem::take(&mut *self.tally.lock().unwrap())
    }
}

static NUMBER: AtomicU64 = AtomicU64::new(0);

fn path_send(path: &Path, packets: Vec<Vec<u8>>, k: usize) {
    path.send_frame(packets, k);
}

fn path_line(lost: f32, delay_up_us: i32) -> omoio_lib::core::coop::rate::Line {
    omoio_lib::core::coop::rate::Line { lost, mended: 0.0, delay_up_us }
}

/// The longest time between two whole frames, in ms.
fn longest_gap(at: &[f64]) -> f64 {
    at.windows(2).map(|two| two[1] - two[0]).fold(0.0, f64::max)
}

fn loss(seed: u64) {
    println!("20 ms each way, 30 s each, no resending on top. A frame counts when all of it came.");
    println!("  line                       repair        whole     fps  trip ms, median/95     longest gap  mended   lost");
    let ways = [("clean", 0.0, 0.0), ("1% one by one", 0.01, 0.0), ("3% one by one", 0.03, 0.0), ("1% in runs of 3 to 8", 0.0, 0.01)];
    let runs: Vec<_> = ways.into_iter().flat_map(|way| [(way, None), (way, Some((5_000, 0)))]).collect();
    for ((name, lost, lost_in_runs), fixed) in runs {
        let (_world, host, friend) = world(seed, Way { lost, lost_in_runs, ..HOME }, STRICT, STRICT);
        reach(&host, &friend);
        if wait_up(&host, GIVE_UP).is_none() || wait_up(&friend, GIVE_UP).is_none() {
            println!("  {name}: the way didn't open");
            continue;
        }
        let runner = Runner::start(host, friend, fixed, false);
        std::thread::sleep(Duration::from_secs(30));
        let mut tally = runner.end();
        let reports = f64::from(tally.reports.max(1));
        let k = tally.settings.last().map_or("none".into(), |(_, kbps, setting)| format!("k {}, {:.1}M", setting.k, *kbps as f64 / 1000.0));
        println!("  {name:<26} {k:<12} {:>5.1}%  {:>5.1}  {:<22} {:>6.0} ms  {:>5.2}%  {:>5.2}%",
            100.0 * f64::from(tally.whole) / f64::from(tally.sent), f64::from(tally.whole) / 30.0, middle(&mut tally.trips), longest_gap(&tally.at), 100.0 * tally.mended / reports, 100.0 * tally.lost / reports);
    }
}

fn narrow(seed: u64) {
    println!("The line falls from more than 12 to 4 Mbit/s after 5 s. Trip in ms, sent in Mbit/s.");
    for buffer_ms in [100.0, 300.0, 1_000.0] {
        let (world, host, friend) = world(seed, Way { kbps: 14_000.0, buffer_ms, ..HOME }, STRICT, STRICT);
        reach(&host, &friend);
        if wait_up(&host, GIVE_UP).is_none() || wait_up(&friend, GIVE_UP).is_none() {
            println!("  the way didn't open");
            continue;
        }
        let runner = Runner::start(host, friend, None, true);
        std::thread::sleep(Duration::from_secs(5));
        let fell = runner.clock();
        world.change(|way| way.kbps = 4_000.0);
        std::thread::sleep(Duration::from_secs(30));
        let tally = runner.end();
        let after: Vec<(f64, f64)> = tally.at.iter().zip(&tally.trips).map(|(at, trip)| ((at - fell) / 1000.0, *trip)).filter(|(at, _)| *at > 0.0).collect();
        let last_long = after.iter().filter(|(_, trip)| *trip > 100.0).map(|(at, _)| *at).fold(0.0, f64::max);
        let first_calm = after.iter().filter(|(at, _)| *at > 0.3).find(|(_, trip)| *trip < 100.0).map_or(f64::NAN, |(at, _)| *at);
        println!("  buffer of {buffer_ms} ms: trip under 100 ms again {first_calm:.1} s after, last one over at {last_long:.1} s, worst {:.0} ms", after.iter().map(|(_, trip)| *trip).fold(0.0, f64::max));
        for (from, to) in [(0.0, 1.0), (1.0, 2.0), (2.0, 5.0), (5.0, 10.0), (10.0, 20.0), (20.0, 30.0)] {
            let mut trips: Vec<f64> = after.iter().filter(|(at, _)| (from..to).contains(at)).map(|(_, trip)| *trip).collect();
            let rates: Vec<f64> = tally.settings.iter().filter(|(at, ..)| (from..to).contains(&((at - fell) / 1000.0))).map(|(_, kbps, _)| f64::from(*kbps) / 1000.0).collect();
            let (low, high) = rates.iter().fold((f64::MAX, 0.0f64), |(low, high), rate| (low.min(*rate), high.max(*rate)));
            println!("    {from:>2} to {to:>2} s  trip {:<22} {:>5.1} fps  sent {low:.1} to {high:.1}", middle(&mut trips), trips.len() as f64 / (to - from));
        }
    }
}

fn cuts(seed: u64) {
    println!("N5 to N7, the path alone. 20 ms each way.");
    let each: Vec<_> = [2, 20, 61].map(|seconds| {
        std::thread::spawn(move || {
            let (world, host, friend) = world(seed, HOME, STRICT, STRICT);
            reach(&host, &friend);
            if wait_up(&host, GIVE_UP).is_none() || wait_up(&friend, GIVE_UP).is_none() {
                return println!("  the way didn't open");
            }
            let runner = Runner::start(host, friend, None, false);
            std::thread::sleep(Duration::from_secs(5));
            let cut = runner.clock();
            world.change(|way| way.cut = true);
            std::thread::sleep(Duration::from_secs(seconds));
            let back = runner.clock();
            world.change(|way| way.cut = false);
            std::thread::sleep(Duration::from_secs(4));
            let tally = runner.end();
            let first = tally.at.iter().find(|at| **at > back + 1.0).map_or("never".into(), |at| format!("{:.0} ms", at - back));
            let events: Vec<_> = tally.events.iter().map(|(at, who, what)| format!("{who} {what} {:.2} s after the {}", (at - if *at > back { back } else { cut }) / 1000.0, if *at > back { "return" } else { "cut" })).collect();
            let low = tally.settings.iter().filter(|(at, ..)| *at > back).map(|(_, kbps, _)| *kbps).min().unwrap_or(0);
            println!("  {seconds} s: the first whole frame {first} after the return, {low} kbit/s at least. {}", events.join(", "));
        })
    }).into();
    each.into_iter().for_each(|one| one.join().unwrap());
}

fn moves(seed: u64) {
    println!("N8. The friend's or the host's address changes in play. 20 ms each way.");
    let kinds = [("strict", STRICT), ("by address", Kind { changes: false, lets: Lets::Address }), ("open", Kind { changes: false, lets: Lets::Anyone })];
    let mut each = Vec::new();
    for mover in ["friend", "host"] {
        for to in ["a new address", "a new port"] {
            for (name, kind) in kinds {
                each.push(std::thread::spawn(move || {
                    let friend_moves = mover == "friend";
                    let (world, host, friend) = if friend_moves { world(seed, HOME, kind, STRICT) } else { world(seed, HOME, STRICT, kind) };
                    reach(&host, &friend);
                    if wait_up(&host, GIVE_UP).is_none() || wait_up(&friend, GIVE_UP).is_none() {
                        return "  the way didn't open".into();
                    }
                    let runner = Runner::start(host, friend, None, false);
                    std::thread::sleep(Duration::from_secs(3));
                    let moved = runner.clock();
                    let same = if friend_moves { "90.40.50.60" } else { "81.10.20.30" };
                    world.moves(usize::from(friend_moves), if to == "a new port" { same } else { "93.1.2.3" });
                    std::thread::sleep(Duration::from_secs(10));
                    let tally = runner.end();
                    let first = tally.at.iter().find(|at| **at > moved + 30.0).map_or("never in 10 s".into(), |at| format!("after {:.0} ms", at - moved));
                    format!("  the {mover} gets {to:<14} the other's router {name:<11} picture {first}")
                }));
            }
        }
    }
    each.into_iter().for_each(|one| println!("{}", one.join().unwrap()));
    let world = World::new(HOME, seed);
    let host = Path::open_on(world.at_home("192.168.1.20:50000"), Place::Home, &[]).unwrap();
    let friend = Path::open_on(world.at_home("192.168.1.30:50001"), Place::Home, &[]).unwrap();
    reach(&host, &friend);
    if wait_up(&host, GIVE_UP).is_some() && wait_up(&friend, GIVE_UP).is_some() {
        let runner = Runner::start(host, friend, None, false);
        std::thread::sleep(Duration::from_secs(3));
        let moved = runner.clock();
        world.moves(1, "192.168.1.77");
        std::thread::sleep(Duration::from_secs(5));
        let tally = runner.end();
        let first = tally.at.iter().find(|at| **at > moved + 30.0).map_or("never in 5 s".into(), |at| format!("after {:.0} ms", at - moved));
        println!("  both at home, the friend gets a new address             picture {first}");
    }
}

/// The real socket, on this PC's own network card, at 6 Mbit/s.
fn card() {
    let (host, friend) = (Path::open(Place::Home).unwrap(), Path::open(Place::Home).unwrap());
    println!("Two paths on this PC's network card, {} and {} addresses.", host.1.at.len(), friend.1.at.len());
    let began = Instant::now();
    reach(&host, &friend);
    if wait_up(&host, GIVE_UP).is_none() || wait_up(&friend, GIVE_UP).is_none() {
        return println!("  the way didn't open");
    }
    println!("  open after {:.0} ms", began.elapsed().as_secs_f64() * 1000.0);
    let runner = Runner::start(host, friend, None, false);
    std::thread::sleep(Duration::from_secs(30));
    let mut tally = runner.end();
    println!("  {} of {} frames whole, trip {} ms, longest gap {:.0} ms", tally.whole, tally.sent, middle(&mut tally.trips), longest_gap(&tally.at));
}

fn server() {
    let began = Instant::now();
    match Path::open(Place::Elsewhere) {
        Err(why) => println!("{why}"),
        Ok((_path, found, _heard)) => {
            let router = match found.router { Router::Unknown => "unknown", Router::Keeps => "keeps its port", Router::Changes => "changes its port" };
            // The addresses themselves are nobody's business but this PC's.
            let kinds: Vec<_> = found.at.iter().map(|at| if at.is_ipv4() { "IPv4" } else { "IPv6" }).collect();
            println!("{} answered in {:.0} ms: {} outside address(es) {kinds:?}, the router {router}", path::SERVER, began.elapsed().as_secs_f64() * 1000.0, found.at.len());
        }
    }
}

/// Every reader of what another PC sends, on a thread each. What they are
/// given is a good one with some of it changed, cut or said again, signed
/// anew where a signature would only keep the rest from being reached. A
/// panic stops it.
fn fuzz(for_how_long: Duration) {
    use omoio_lib::core::coop::address;
    use omoio_lib::core::coop::packet::{Body, Signed, What};
    use omoio_lib::core::coop::repair::{Guard, Mender};
    use hmac::{Hmac, KeyInit, Mac};

    fn random() -> impl FnMut(usize) -> usize {
        let mut seed = [0; 8];
        getrandom::fill(&mut seed).unwrap();
        let mut state = u64::from_le_bytes(seed) | 1;
        println!("  started from {state}");
        move |most| {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            (state >> 11) as usize % most.max(1)
        }
    }
    fn change(good: &[u8], next: &mut dyn FnMut(usize) -> usize) -> Vec<u8> {
        let mut bad = good.to_vec();
        for _ in 0..1 + next(4) {
            let at = next(bad.len());
            match next(6) {
                0 => bad.truncate(at),
                1 => bad.insert(at, next(256) as u8),
                2 => bad.extend_from_within(at..),
                3 if !bad.is_empty() => bad[at] = [0, 1, 4, 6, 8, 127, 128, 255][next(8)],
                _ if !bad.is_empty() => bad[at] ^= 1 << next(8),
                _ => {}
            }
        }
        bad
    }
    let run = |name: &'static str, mut one: Box<dyn FnMut(&mut dyn FnMut(usize) -> usize) + Send>| {
        std::thread::spawn(move || {
            let (mut next, until, mut count) = (random(), Instant::now() + for_how_long, 0u64);
            while Instant::now() < until {
                for _ in 0..100 {
                    one(&mut next);
                }
                count += 100;
            }
            println!("  {name}: {count} times, none stopped it");
        })
    };
    let at: Vec<SocketAddr> = vec!["81.10.20.30:50000".parse().unwrap(), "[2606:4700::1]:50000".parse().unwrap()];
    let secret = [3; 16];
    let bytes = |code: String| base64::Engine::decode(&base64::engine::general_purpose::URL_SAFE_NO_PAD, &code[code::PREFIX.len()..]).unwrap();
    let invite = bytes(code::write_invite(&Invite { place: Place::Elsewhere, router: Router::Keeps, secret, key: Fingerprint([1; 32]), console: omoio_lib::core::console::Console::Wii, title: "Skylanders".into(), name: Name::clean("Zo\u{eb}"), at: at.clone() }));
    let reply = bytes(code::write_reply(&Reply { router: Router::Keeps, key: Fingerprint([1; 32]), name: Name::clean("Mia"), at }, &secret));
    let codes = run("codes", Box::new(move |next| {
        let good = if next(2) == 0 { &invite } else { &reply };
        let mut body = change(&good[..good.len() - 4], next);
        let mut crc = flate2::Crc::new();
        crc.update(&body);
        body.extend(crc.sum().to_le_bytes());
        let text = format!("{}{}", code::PREFIX, base64::Engine::encode(&base64::engine::general_purpose::URL_SAFE_NO_PAD, &body));
        let _ = code::read_invite(&text);
        let _ = code::read_reply(&text, &secret);
        let _ = code::read_invite(&String::from_utf8_lossy(&change(text.as_bytes(), next)));
    }));
    let good: Vec<Vec<u8>> = [
        Body::Probe { what: What::Ask, sent: 5, echo: 6 },
        Body::Report { received: 1, mended: 2, lost: 3, delay_us: -4 },
        Body::Setup { epoch: 1, ufrag: "abcd".into(), pass: "abcdefghijklmnopqrstuvwx".into() },
    ].into_iter().map(|body| packet::write(&Signed { side: Side::Host, counter: 1, body }, &KEY)).collect();
    let packets = run("signed packets", Box::new(move |next| {
        let good = &good[next(3)];
        let mut body = change(&good[..good.len() - 16], next);
        let mut mac = Hmac::<sha2::Sha256>::new_from_slice(&KEY).unwrap();
        mac.update(&body);
        body.extend(&mac.finalize().into_bytes()[..16]);
        if let Some(read) = packet::read(&body, &KEY, Side::Host) {
            assert!(packet::write(&read, &KEY) == body);
        }
        let _ = packet::read(&change(good, next), &KEY, Side::Host);
    }));
    let (mut guard, mut mender) = (Guard::default(), Mender::default());
    let repairs = run("repair packets", Box::new(move |next| {
        let frame = (0..1 + next(12)).map(|_| vec![next(256) as u8; 1 + next(1_300)]).collect();
        for packet in guard.frame(frame, next(6)) {
            let packet = if next(3) == 0 { change(&packet, next) } else { packet };
            assert!(mender.take(&packet).len() <= 2);
        }
        if next(20) == 0 {
            mender.count();
        }
    }));
    let id = [9; 12];
    let mut answer = vec![1, 1, 0, 24, 0x21, 0x12, 0xA4, 0x42];
    answer.extend(id);
    answer.extend([0x80, 0x22, 0, 5, b'a', b'b', b'c', b'd', b'e', 0, 0, 0, 0, 0x20, 0, 8, 0, 1, 1, 2, 3, 4, 5, 6]);
    assert!(address::answer(&answer, &id).is_some());
    let answers = run("server answers", Box::new(move |next| {
        let mut bad = change(&answer, next);
        if next(2) == 0 && bad.len() >= 20 {
            let length = (bad.len() - 20) as u16;
            bad[2..4].copy_from_slice(&length.to_be_bytes());
        }
        let _ = address::answer(&bad, &id);
    }));
    [codes, packets, repairs, answers].into_iter().for_each(|one| one.join().unwrap());
}

/// How busy the PC was, since other things run on it too.
struct Load {
    stop: Arc<AtomicBool>,
    thread: std::thread::JoinHandle<Vec<f32>>,
}

impl Load {
    fn start() -> Load {
        let stop = Arc::new(AtomicBool::new(false));
        let stopping = stop.clone();
        let thread = std::thread::spawn(move || {
            let mut system = sysinfo::System::new();
            system.refresh_cpu_usage();
            let mut all = Vec::new();
            while all.is_empty() || !stopping.load(Relaxed) {
                std::thread::sleep(Duration::from_millis(500));
                system.refresh_cpu_usage();
                all.push(system.global_cpu_usage());
            }
            all
        });
        Load { stop, thread }
    }

    fn end(self) -> String {
        self.stop.store(true, Relaxed);
        let all = self.thread.join().unwrap();
        format!("{:.0}% on average, {:.0}% at most", all.iter().sum::<f32>() / all.len().max(1) as f32, all.iter().copied().fold(0.0, f32::max))
    }
}

/// Where the address that stands in for each PC is only a name: str0m sees
/// one address for the other side however often the real one changes.
fn stand_in(side: Side) -> SocketAddr {
    if side == Side::Host { "192.0.2.1:9".parse().unwrap() } else { "192.0.2.2:9".parse().unwrap() }
}
