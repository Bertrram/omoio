//! A real WebRTC connection over the path and the relay, to see that it
//! lives through a cut, is made again after a long one without new codes, and
//! never comes to be with another certificate than the code names. Both ends
//! are str0m. The friend's stands where WebView2 will, on a socket of its own
//! on 127.0.0.1.

use super::{reach, stand_in, wait_up, world, End, Heard, Side, GIVE_UP, HOME, STRICT};
use omoio_lib::coop::{path::Path, relay};
use sha2::{Digest, Sha256};
use std::net::{SocketAddr, UdpSocket};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use str0m::channel::{ChannelConfig, ChannelId, Reliability};
use str0m::config::{DtlsCert, Fingerprint};
use str0m::ice::IceCreds;
use str0m::media::{MediaKind, MediaTime};
use str0m::net::{Protocol, Receive};
use str0m::{Candidate, Event, IceConnectionState, Input, Output, Rtc};

type Creds = (String, String);

fn cert() -> DtlsCert {
    str0m::crypto::from_feature_flags().dtls_provider.generate_certificate().unwrap()
}

/// 144 bits of password, all from Windows' generator.
fn creds() -> Creds {
    use base64::{engine::general_purpose::STANDARD_NO_PAD, Engine};
    let mut random = [0; 24];
    getrandom::fill(&mut random).unwrap();
    (STANDARD_NO_PAD.encode(&random[..6]), STANDARD_NO_PAD.encode(&random[6..]))
}

fn build(side: Side, cert: &DtlsCert, theirs: [u8; 32], mine: &Creds, other: &Creds) -> (Rtc, ChannelId) {
    let ice = |(ufrag, pass): &Creds| IceCreds { ufrag: ufrag.clone(), pass: pass.clone() };
    let host = side == Side::Host;
    let mut builder = Rtc::builder().set_dtls_cert(cert.clone()).set_local_ice_credentials(ice(mine)).clear_codecs();
    builder.codec_config().add_h264(114.into(), Some(115.into()), true, 0x64001f);
    let mut rtc = builder.build(Instant::now());
    let mut direct = rtc.direct_api();
    direct.set_ice_controlling(!host);
    direct.set_remote_ice_credentials(ice(other));
    direct.set_remote_fingerprint(Fingerprint { hash_func: "sha-256".into(), bytes: theirs.to_vec() });
    direct.declare_media("v".into(), MediaKind::Video);
    if host {
        direct.declare_stream_tx(1001.into(), Some(1002.into()), "v".into(), None);
    } else {
        direct.expect_stream_rx(1001.into(), Some(1002.into()), "v".into(), None);
    }
    let pad = direct.create_data_channel(ChannelConfig { label: "pad".into(), ordered: false, negotiated: Some(0), reliability: Reliability::MaxRetransmits { retransmits: 0 }, ..Default::default() });
    direct.start_dtls(!host).unwrap();
    direct.start_sctp(!host);
    (rtc, pad)
}

/// What both ends saw.
#[derive(Default)]
struct Seen {
    connected: Vec<(f64, &'static str)>,
    gone: Vec<(f64, &'static str)>,
    frames: Vec<f64>,
    trips: Vec<f64>,
    pads: Vec<f64>,
    /// The connection the first frame after each came over.
    epochs: Vec<u16>,
}

/// A host and a friend as slice I will join them: a connection for each
/// epoch, a new one when the path was away over five seconds.
struct Pair {
    stop: Arc<AtomicBool>,
    began: Instant,
    seen: Arc<Mutex<Seen>>,
    threads: Vec<std::thread::JoinHandle<()>>,
}

/// Makes the connection again once the path was gone this long.
const ANEW: Duration = Duration::from_secs(5);

struct Epochs {
    epoch: u16,
    mine: Creds,
    down: Option<Instant>,
}

impl Epochs {
    fn start(path: &Path) -> Epochs {
        let mine = creds();
        path.setup(1, &mine.0, &mine.1);
        Epochs { epoch: 1, mine, down: None }
    }

    /// The path says it is gone or back.
    fn hear(&mut self, heard: &Heard, path: &Path) {
        match heard {
            // It says so three seconds in.
            Heard::Down => self.down = Some(Instant::now() - Duration::from_secs(3)),
            Heard::Up { .. } if self.down.take().is_some_and(|down| down.elapsed() > ANEW) => {
                self.epoch += 1;
                self.mine = creds();
                path.setup(self.epoch, &self.mine.0, &self.mine.1);
            }
            _ => {}
        }
    }
}

impl Pair {
    /// `lie` has the friend's certificate be another than the host was told,
    /// or the other way round.
    fn start(host: End, friend: End, lie: Option<Side>) -> Pair {
        let (stop, began, seen) = (Arc::new(AtomicBool::new(false)), Instant::now(), Arc::new(Mutex::new(Seen::default())));
        let clock = move || began.elapsed().as_secs_f64() * 1000.0;
        let (host_cert, friend_cert) = (cert(), cert());
        let print = |cert: &DtlsCert| -> [u8; 32] { Sha256::digest(&cert.certificate).into() };
        let told_host = if lie == Some(Side::Friend) { print(&cert()) } else { print(&friend_cert) };
        let told_friend = if lie == Some(Side::Host) { print(&cert()) } else { print(&host_cert) };
        let mut threads = Vec::new();

        let (stops, sees) = (stop.clone(), seen.clone());
        threads.push(std::thread::spawn(move || run_host(&host.0, &host.2, &host_cert, told_host, &stops, &sees, &clock)));
        let (stops, sees) = (stop.clone(), seen.clone());
        threads.push(std::thread::spawn(move || {
            let path = Arc::new(friend.0);
            let port = relay::start(path.clone()).unwrap();
            run_friend(&path, &friend.2, SocketAddr::from(([127, 0, 0, 1], port)), &friend_cert, told_friend, &stops, &sees, &clock);
        }));
        Pair { stop, began, seen, threads }
    }

    fn clock(&self) -> f64 {
        self.began.elapsed().as_secs_f64() * 1000.0
    }

    fn end(self) -> Seen {
        self.stop.store(true, Relaxed);
        self.threads.into_iter().for_each(|thread| thread.join().unwrap());
        std::mem::take(&mut *self.seen.lock().unwrap())
    }
}

/// A frame as an encoder gives it: a start code, a whole-picture NAL and its
/// bytes, none of which look like a start code.
fn frame(epoch: u16, sent: f64) -> Vec<u8> {
    let mut frame = vec![0, 0, 0, 1, 0x65];
    frame.extend(format!("{epoch:05}{sent:020.3}").bytes());
    frame.resize(9_000, 0xAB);
    frame
}

fn run_host(path: &Path, heard: &Receiver<Heard>, cert: &DtlsCert, theirs: [u8; 32], stop: &AtomicBool, seen: &Mutex<Seen>, clock: &dyn Fn() -> f64) {
    let mut epochs = Epochs::start(path);
    let mut now: Option<(u16, Rtc, ChannelId, bool)> = None;
    let mut next = Instant::now();
    while !stop.load(Relaxed) {
        let came = heard.recv_timeout(next.saturating_duration_since(Instant::now()).min(Duration::from_millis(5)));
        if let Ok(came) = &came {
            epochs.hear(came, path);
        }
        match came {
            Ok(Heard::Setup { epoch, ufrag, pass }) if epoch == epochs.epoch => {
                let (mut rtc, pad) = build(Side::Host, cert, theirs, &epochs.mine, &(ufrag, pass));
                rtc.add_local_candidate(Candidate::host(stand_in(Side::Host), "udp").unwrap());
                now = Some((epoch, rtc, pad, false));
            }
            Ok(Heard::Packet(packet)) => {
                if let Some((_, rtc, ..)) = &mut now {
                    if let Ok(contents) = packet.as_slice().try_into() {
                        let input = Receive { proto: Protocol::Udp, source: stand_in(Side::Friend), destination: stand_in(Side::Host), contents };
                        let _ = rtc.handle_input(Input::Receive(Instant::now(), input));
                    }
                }
            }
            Err(RecvTimeoutError::Disconnected) => return,
            _ => {}
        }
        let Some((epoch, rtc, _, connected)) = &mut now else { continue };
        let _ = rtc.handle_input(Input::Timeout(Instant::now()));
        let mut packets = Vec::new();
        if Instant::now() >= next {
            next += Duration::from_nanos(16_666_667);
            next = next.max(Instant::now());
            if *connected {
                if let Some(writer) = rtc.writer("v".into()) {
                    let time = MediaTime::from_90khz((clock() * 90.0) as u64);
                    writer.write(114.into(), Instant::now(), time, frame(*epoch, clock())).unwrap();
                }
            }
        }
        loop {
            match rtc.poll_output() {
                Ok(Output::Transmit(out)) => packets.push(out.contents.to_vec()),
                Ok(Output::Event(Event::Connected)) => {
                    *connected = true;
                    seen.lock().unwrap().connected.push((clock(), "host"));
                }
                Ok(Output::Event(Event::IceConnectionStateChange(IceConnectionState::Disconnected))) => seen.lock().unwrap().gone.push((clock(), "host")),
                Ok(Output::Event(Event::ChannelData(_))) => seen.lock().unwrap().pads.push(clock()),
                Ok(Output::Event(_)) => {}
                Ok(Output::Timeout(_)) | Err(_) => break,
            }
        }
        let (picture, rest): (Vec<_>, Vec<_>) = packets.into_iter().partition(|packet| packet.len() > 300 && packet[0] >= 128);
        rest.iter().for_each(|packet| path.send(packet));
        if !picture.is_empty() {
            path.send_frame(picture, 10);
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn run_friend(path: &Path, heard: &Receiver<Heard>, relay: SocketAddr, cert: &DtlsCert, theirs: [u8; 32], stop: &AtomicBool, seen: &Mutex<Seen>, clock: &dyn Fn() -> f64) {
    let mut epochs = Epochs::start(path);
    let mut now: Option<(Rtc, ChannelId, UdpSocket)> = None;
    let mut buffer = [0; 2048];
    let mut pad_at = Instant::now();
    while !stop.load(Relaxed) {
        while let Ok(came) = heard.try_recv() {
            epochs.hear(&came, path);
            if let Heard::Setup { epoch, ufrag, pass } = came {
                if epoch == epochs.epoch {
                    let (mut rtc, pad) = build(Side::Friend, cert, theirs, &epochs.mine, &(ufrag, pass));
                    // A new port for each connection, as a browser does.
                    let socket = UdpSocket::bind("127.0.0.1:0").unwrap();
                    socket.set_read_timeout(Some(Duration::from_millis(1))).unwrap();
                    rtc.add_local_candidate(Candidate::host(socket.local_addr().unwrap(), "udp").unwrap());
                    rtc.add_remote_candidate(Candidate::host(relay, "udp").unwrap());
                    now = Some((rtc, pad, socket));
                }
            }
        }
        let Some((rtc, pad, socket)) = &mut now else {
            std::thread::sleep(Duration::from_millis(1));
            continue;
        };
        if let Ok((length, source)) = socket.recv_from(&mut buffer) {
            if let Ok(contents) = buffer[..length].try_into() {
                let input = Receive { proto: Protocol::Udp, source, destination: socket.local_addr().unwrap(), contents };
                let _ = rtc.handle_input(Input::Receive(Instant::now(), input));
            }
        }
        let _ = rtc.handle_input(Input::Timeout(Instant::now()));
        if pad_at.elapsed() >= Duration::from_millis(8) {
            pad_at = Instant::now();
            if let Some(mut channel) = rtc.channel(*pad) {
                let _ = channel.write(true, &[1; 16]);
            }
        }
        loop {
            match rtc.poll_output() {
                Ok(Output::Transmit(out)) => { let _ = socket.send_to(&out.contents, out.destination); }
                Ok(Output::Event(Event::Connected)) => seen.lock().unwrap().connected.push((clock(), "friend")),
                Ok(Output::Event(Event::IceConnectionStateChange(IceConnectionState::Disconnected))) => seen.lock().unwrap().gone.push((clock(), "friend")),
                Ok(Output::Event(Event::MediaData(data))) => {
                    let text: String = data.data.iter().skip(5).take(25).map(|byte| char::from(*byte)).collect();
                    if let (Some(Ok(epoch)), Some(Ok(sent))) = (text.get(..5).map(str::parse), text.get(5..).map(str::parse::<f64>)) {
                        let mut seen = seen.lock().unwrap();
                        seen.frames.push(clock());
                        seen.trips.push(clock() - sent);
                        if seen.epochs.last() != Some(&epoch) {
                            seen.epochs.push(epoch);
                        }
                    }
                }
                Ok(Output::Event(_)) => {}
                Ok(Output::Timeout(_)) | Err(_) => break,
            }
        }
    }
}

pub fn all(seed: u64) {
    println!("N5 and N6 with WebRTC (str0m at both ends) through the path and the relay, and C3.");
    let mut each = Vec::new();
    for seconds in [2, 20] {
        each.push(std::thread::spawn(move || {
            let (world, host, friend) = world(seed, HOME, STRICT, STRICT);
            reach(&host, &friend);
            let pair = Pair::start(host, friend, None);
            std::thread::sleep(Duration::from_secs(6));
            let cut = pair.clock();
            world.change(|way| way.cut = true);
            std::thread::sleep(Duration::from_secs(seconds));
            let back = pair.clock();
            world.change(|way| way.cut = false);
            std::thread::sleep(Duration::from_secs(6));
            let seen = pair.end();
            let after = |all: &[f64]| all.iter().find(|at| **at > back + 1.0).map_or("never".into(), |at| format!("{:.0} ms", at - back));
            let before = seen.frames.iter().filter(|at| **at < cut).count();
            format!("  {seconds} s cut: {before} frames before it, the first frame {} and the first pad packet {} after the return, over connection(s) {:?}. Connected {} times, given up {} times.",
                after(&seen.frames), after(&seen.pads), seen.epochs, seen.connected.len(), seen.gone.len())
        }));
    }
    for (what, lie) in [("the right fingerprints", None), ("another certificate at the friend's", Some(Side::Friend)), ("another certificate at the host's", Some(Side::Host))] {
        each.push(std::thread::spawn(move || {
            let (_world, host, friend) = world(seed, HOME, STRICT, STRICT);
            reach(&host, &friend);
            if wait_up(&host, GIVE_UP).is_none() {
                return "  the way didn't open".into();
            }
            let pair = Pair::start(host, friend, lie);
            std::thread::sleep(Duration::from_secs(12));
            let seen = pair.end();
            format!("  {what}: connected {} times, {} frames, {} pad packets", seen.connected.len(), seen.frames.len(), seen.pads.len())
        }));
    }
    each.into_iter().for_each(|one| println!("{}", one.join().unwrap()));
}
