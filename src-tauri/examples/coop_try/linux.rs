//! The Linux half of coop_try.rs: the host's side of a session and the
//! friend's in one program, over this PC's own network, with what the friend
//! sees, hears and presses measured.
//!
//!   cargo run --release --example coop_try -- pair [line] [seconds]
//!   cargo run --release --example coop_try -- pair [line] [seconds] short <address> <authority.pem>
//!   cargo run --release --example coop_try -- page [line] [seconds]
//!
//! `short` goes by a short code through the server `meet/test/local.mjs`
//! starts. With `page` the friend's page is somebody else's: this prints what
//! it is to be opened with and reads its fingerprint and answer (the browser
//! route a friend on Windows takes). The lines are "clean", "loss1", "loss3"
//! and "bursts". It needs an X server, a sound server with two sinks, the
//! default and one called "friend", and paplay and parec.

use omoio_lib::coop::capture::{picture, picture_by, View};
use omoio_lib::coop::encode::{makers, Encoded, Maker};
use omoio_lib::coop::meeting::{self, HostSays, Press};
use omoio_lib::coop::path::{Heard, Hears, Path, Wire};
use omoio_lib::coop::peer::{Keys, Out, Peer, Said};
use omoio_lib::coop::receiver::{Friend, Native, HEADER};
use omoio_lib::coop::sound::sound;
use omoio_lib::coop::{relay, Running};
use omoio_lib::core::console::Console;
use omoio_lib::core::coop::address::Net;
use omoio_lib::core::coop::code::{Fingerprint, Invite, Name, Place, Reply};
use omoio_lib::core::coop::pad::{self, FriendPad};
use omoio_lib::core::coop::rate::Setting;
use omoio_lib::core::coop::{packet, Side};
use omoio_lib::core::pad_state::PadState;
use std::io::{BufRead, BufReader, Read, Write};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{channel, Receiver};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use x11rb::connection::Connection;
use x11rb::protocol::xproto::{
    AtomEnum, ConnectionExt as _, CreateGCAux, CreateWindowAux, PropMode, Rectangle, WindowClass,
};
use x11rb::wrapper::ConnectionExt as _;

#[path = "line.rs"]
mod line;
#[path = "../coop_line/net.rs"]
#[allow(dead_code)]
mod net;
use line::Line;
use net::Way;

const WIDTH: u16 = 1280;
const HEIGHT: u16 = 720;
/// The button the friend presses, South, and where the window shows it.
const SOUTH: u16 = 1 << 14;
const SHOWN_AT: (usize, usize) = (650, 450);

pub fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    match args.as_slice() {
        ["scene", tone] => scene(tone),
        [what @ ("pair" | "page"), rest @ ..] => {
            let line = rest.first().copied().unwrap_or("clean");
            let seconds = rest.get(1).and_then(|seconds| seconds.parse().ok()).unwrap_or(20);
            let meet = match rest.get(2..) {
                Some(["short", address, authority]) => Some((address.to_string(), authority.to_string())),
                _ => None,
            };
            pair(*what == "page", line, Duration::from_secs(seconds), meet);
        }
        _ => println!("pair or page: see the top of coop_try/linux.rs"),
    }
}

/// Microseconds on the clock pictures and sound are stamped with.
fn now_us() -> u64 {
    let mut now = libc::timespec { tv_sec: 0, tv_nsec: 0 };
    // SAFETY: fills in the struct handed over.
    unsafe { libc::clock_gettime(libc::CLOCK_MONOTONIC, &mut now) };
    now.tv_sec as u64 * 1_000_000 + now.tv_nsec as u64 / 1_000
}

/// The game: a window of its own that draws 60 times a second, three patches
/// of colour, a bar that moves and a square while the friend holds South, and
/// a tone from a program it started. The friend's pad comes on its input.
fn scene(tone: &str) {
    let (conn, screen) = x11rb::connect(None).expect("an X server");
    let root = &conn.setup().roots[screen];
    let (root, depth) = (root.root, root.root_depth);
    let window = conn.generate_id().unwrap();
    conn.create_window(depth, window, root, 0, 0, WIDTH, HEIGHT, 0, WindowClass::INPUT_OUTPUT, 0, &CreateWindowAux::new())
        .unwrap();
    let atom = |name: &str| conn.intern_atom(false, name.as_bytes()).unwrap().reply().unwrap().atom;
    conn.change_property32(PropMode::REPLACE, window, atom("_NET_WM_PID"), AtomEnum::CARDINAL, &[std::process::id()])
        .unwrap();
    conn.map_window(window).unwrap();
    let drawn = conn.generate_id().unwrap();
    conn.create_pixmap(depth, drawn, window, WIDTH, HEIGHT).unwrap();
    let gc = conn.generate_id().unwrap();
    conn.create_gc(gc, window, &CreateGCAux::new().graphics_exposures(0)).unwrap();
    conn.flush().unwrap();

    let held = Arc::new(AtomicBool::new(false));
    let pressed = held.clone();
    std::thread::spawn(move || {
        let mut packet = [0; 16];
        while std::io::stdin().read_exact(&mut packet).is_ok() {
            let buttons = u16::from_le_bytes([packet[6], packet[7]]);
            pressed.store(buttons & SOUTH != 0, Ordering::Relaxed);
        }
        std::process::exit(0);
    });
    let mut player = Command::new("paplay")
        .args(["--latency-msec=50", tone])
        .env_remove("PULSE_SINK")
        .spawn()
        .expect("paplay");
    println!("{window}");
    let fill = |colour: u32, x: i16, y: i16, width: u16, height: u16| {
        conn.change_gc(gc, &x11rb::protocol::xproto::ChangeGCAux::new().foreground(colour)).unwrap();
        conn.poly_fill_rectangle(drawn, gc, &[Rectangle { x, y, width, height }]).unwrap();
    };
    let began = Instant::now();
    for frame in 0_u64.. {
        fill(0x40_40_40, 0, 0, WIDTH, HEIGHT);
        for (at, colour) in [0xFF_00_00, 0x00_FF_00, 0x00_00_FF].into_iter().enumerate() {
            fill(colour, at as i16 * 64, 0, 64, 64);
        }
        fill(0xFF_FF_FF, (frame * 8 % 1216) as i16, 300, 64, 64);
        if held.load(Ordering::Relaxed) {
            fill(0xFF_00_FF, 600, 400, 100, 100);
        }
        conn.copy_area(drawn, window, gc, 0, 0, 0, 0, WIDTH, HEIGHT).unwrap();
        conn.flush().unwrap();
        if matches!(player.try_wait(), Ok(Some(_))) {
            player = Command::new("paplay").args(["--latency-msec=50", tone]).env_remove("PULSE_SINK").spawn().unwrap();
        }
        let next = began + Duration::from_micros(frame * 16_667);
        std::thread::sleep(next.saturating_duration_since(Instant::now()));
    }
}

/// Ten minutes of a 440 hertz tone.
fn tone() -> std::path::PathBuf {
    let path = std::env::temp_dir().join("omoio-coop-try-tone.wav");
    let samples: Vec<u8> = (0..48_000 * 600)
        .flat_map(|at| {
            let value = ((at % 48_000) as f32 * 440.0 / 48_000.0).fract() * std::f32::consts::TAU;
            let one = ((value.sin() * 8_000.0) as i16).to_le_bytes();
            [one[0], one[1], one[0], one[1]]
        })
        .collect();
    let mut wav = b"RIFF".to_vec();
    wav.extend((36 + samples.len() as u32).to_le_bytes());
    wav.extend(b"WAVEfmt ");
    for part in [16_u32.to_le_bytes(), [1, 0, 2, 0], 48_000_u32.to_le_bytes(), 192_000_u32.to_le_bytes(), [4, 0, 16, 0]] {
        wav.extend(part);
    }
    wav.extend(b"data");
    wav.extend((samples.len() as u32).to_le_bytes());
    wav.extend(samples);
    std::fs::write(&path, wav).unwrap();
    path
}

struct Game {
    child: Child,
    pad: ChildStdin,
    window: isize,
}

impl Game {
    fn start() -> Game {
        let mut child = Command::new(std::env::current_exe().unwrap())
            .arg("scene")
            .arg(tone())
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let mut line = String::new();
        BufReader::new(child.stdout.take().unwrap()).read_line(&mut line).unwrap();
        let window = line.trim().parse().expect("the window");
        std::thread::sleep(Duration::from_millis(300));
        Game { pad: child.stdin.take().unwrap(), window, child }
    }
}

impl Drop for Game {
    fn drop(&mut self) {
        // paplay ends with it, as its output goes nowhere once the game has.
        let _ = Command::new("pkill").args(["-P", &self.child.id().to_string()]).status();
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// The codes, by a long one or through the server: the invite the friend got,
/// and the reply the host got.
fn meet(host: &(Path, Vec<std::net::SocketAddr>), friend: &(Path, Vec<std::net::SocketAddr>), keys: (Fingerprint, Fingerprint), routers: (omoio_lib::core::coop::code::Router, omoio_lib::core::coop::code::Router), server: Option<(String, String)>) -> (Invite, Reply) {
    let invite = Invite {
        place: Place::Home,
        router: routers.0,
        secret: omoio_lib::core::coop::code::secret().unwrap(),
        key: keys.0,
        console: Console::Ps3,
        title: "A test picture".into(),
        name: Name::clean("Host"),
        at: host.1.clone(),
    };
    let reply = Reply { router: routers.1, key: keys.1, name: Name::clean("Mia"), at: friend.1.clone() };
    let Some((address, authority)) = server else { return (invite, reply) };

    let trusted = std::fs::read(authority).expect("the server's certificate");
    let server = move || {
        let trusted = reqwest::Certificate::from_pem(&trusted).unwrap();
        meeting::Server::at(&address, reqwest::Client::builder().tls_certs_only([trusted])).expect("a server")
    };
    let began = Instant::now();
    let (hosting, joining) = (server(), server());
    let (press, mut pressed) = tokio::sync::mpsc::channel(4);
    let (say, code) = channel();
    let host = tauri::async_runtime::spawn(async move {
        let let_in = press.clone();
        let approved = meeting::host(&hosting, &mut pressed, move |said| match said {
            HostSays::Code { code, .. } => drop(say.send(code)),
            HostSays::Asked(_) => drop(let_in.try_send(Press::LetIn)),
        })
        .await
        .ok()
        .expect("a friend with the code");
        let reply = approved.invite(&invite, &mut pressed).await.ok().expect("a reply");
        drop(press);
        (invite, reply)
    });
    let code = code.recv_timeout(Duration::from_secs(20)).expect("a code");
    println!("short code: {code}");
    let friend = tauri::async_runtime::spawn(async move {
        let (_press, mut pressed) = tokio::sync::mpsc::channel(4);
        let let_in = meeting::join(&joining, &code, &reply.name, &mut pressed, || ()).await.ok().expect("let in");
        let_in.reply(&reply).ok().expect("sent");
        tokio::time::sleep(Duration::from_secs(1)).await;
    });
    let (invite, reply) = tauri::async_runtime::block_on(host).unwrap();
    tauri::async_runtime::block_on(friend).unwrap();
    println!("met through the server in {:.1} s", began.elapsed().as_secs_f32());
    (invite, reply)
}

/// Where the host's picture and sound go, counted on the way.
struct Counted {
    peer: Arc<Peer>,
    pictures: AtomicU64,
    bytes: AtomicU64,
    whole: AtomicU64,
}

impl Out for Counted {
    fn video(&self, frame: Encoded) {
        self.pictures.fetch_add(1, Ordering::Relaxed);
        self.bytes.fetch_add(frame.bytes.len() as u64, Ordering::Relaxed);
        self.whole.fetch_add(u64::from(frame.key), Ordering::Relaxed);
        self.peer.video(frame);
    }
    fn sound(&self, opus: &[u8], at_us: u64) {
        self.peer.sound(opus, at_us);
    }
    fn wants_whole(&self) -> bool {
        self.peer.wants_whole()
    }
    fn view(&self, view: View) {
        println!("the picture: {view:?}");
    }
}

fn next(heard: &Hears, what: &str, wanted: impl Fn(Heard) -> Option<(u16, String, String)>) -> (u16, String, String) {
    let until = Instant::now() + Duration::from_secs(20);
    while let Ok(one) = heard.recv_timeout(until.saturating_duration_since(Instant::now())) {
        if let Some(found) = wanted(one) {
            return found;
        }
    }
    panic!("{what} never came");
}

/// The friend's page: Omoio's own where the webview has no WebRTC, or one
/// outside that is spoken with over this program's input and output.
enum Page {
    Native(Friend, Receiver<Native>),
    Outside,
}

fn read_line() -> String {
    let mut line = String::new();
    std::io::stdin().read_line(&mut line).expect("the page's answer");
    line.trim().to_string()
}

fn print_of(text: &str) -> Fingerprint {
    let bytes: Vec<u8> = text.split(':').map(|byte| u8::from_str_radix(byte, 16).expect("a fingerprint")).collect();
    Fingerprint(bytes.try_into().expect("32 bytes"))
}

fn pair(outside: bool, line_name: &str, lasts: Duration, server: Option<(String, String)>) {
    // What this program plays, the friend's side of the sound, goes to a sink
    // of its own.
    std::env::set_var("PULSE_SINK", "friend");
    let way = match line_name {
        "clean" => Way::default(),
        "loss1" => Way { delay_ms: 20.0, jitter_ms: 2.0, lost: 0.01, ..Way::default() },
        "loss3" => Way { delay_ms: 20.0, jitter_ms: 2.0, lost: 0.03, ..Way::default() },
        "bursts" => Way { delay_ms: 20.0, jitter_ms: 2.0, lost_in_runs: 0.01, ..Way::default() },
        _ => return println!("no line is called {line_name}"),
    };
    let game = Game::start();
    let host_keys = Keys::new().unwrap();
    let mut page = if outside {
        Page::Outside
    } else {
        let (hear, heard) = channel();
        let hear = Mutex::new(hear);
        let friend = Friend::new(Arc::new(move |said| drop(hear.lock().unwrap().send(said)))).unwrap();
        Page::Native(friend, heard)
    };
    let theirs = match &page {
        Page::Native(friend, _) => print_of(&friend.fingerprint()),
        Page::Outside => print_of(&read_line()),
    };

    let (host_path, host_found, host_heard) = Path::open(Place::Home).unwrap();
    let mut laid = None;
    let (friend_path, friend_found, friend_heard) = Path::open_over(Place::Home, |wire: Arc<dyn Wire>| {
        let (line, wire) = Line::over(wire, way, now_us);
        laid = Some(line);
        wire
    })
    .unwrap();
    let (host, friend) = ((host_path, host_found.at.clone()), (friend_path, friend_found.at.clone()));
    let (invite, reply) = meet(&host, &friend, (host_keys.fingerprint(), theirs), (host_found.router, friend_found.router), server);
    let (host_path, friend_path) = (Arc::new(host.0), Arc::new(friend.0));

    friend_path.reach(packet::key(&invite.secret, &invite.key, &theirs), Side::Friend, &invite.at);
    let port = relay::start(friend_path.clone()).unwrap();
    host_path.reach(packet::key(&invite.secret, &host_keys.fingerprint(), &reply.key), Side::Host, &reply.at);
    next(&host_heard, "the way", |heard| matches!(heard, Heard::Up { .. }).then(Default::default));
    println!("the two PCs reach each other, over a line: {line_name}");

    let epoch = 1;
    let (peer, said) = Peer::start(host_path.clone(), &host_keys, &reply.key, epoch).unwrap();
    let peer = Arc::new(peer);
    let taking = peer.clone();
    host_path.hand_to(move |packet| taking.take(packet));
    let (_, ufrag, pass) = next(&friend_heard, "the host's name", |heard| match heard {
        Heard::Setup { epoch, ufrag, pass } => Some((epoch, ufrag, pass)),
        _ => None,
    });
    let host_print: String =
        host_keys.fingerprint().0.iter().map(|byte| format!("{byte:02X}")).collect::<Vec<_>>().join(":");
    let (own_ufrag, own_pass) = match &mut page {
        Page::Native(friend, _) => {
            let own = friend.open(port, &ufrag, &pass, &host_print).unwrap();
            (own.ufrag, own.pass)
        }
        Page::Outside => {
            println!("OPEN {{\"t\":\"open\",\"epoch\":{epoch},\"port\":{port},\"ufrag\":\"{ufrag}\",\"pass\":\"{pass}\",\"fingerprint\":\"{host_print}\"}}");
            let answer = read_line();
            let (ufrag, pass) = answer.split_once(' ').expect("a name and a password");
            (ufrag.to_string(), pass.to_string())
        }
    };
    friend_path.setup(epoch, &own_ufrag, &own_pass);
    let (_, ufrag, pass) = next(&host_heard, "the page's name", |heard| match heard {
        Heard::Setup { epoch, ufrag, pass } => Some((epoch, ufrag, pass)),
        _ => None,
    });
    peer.meet(&ufrag, &pass).unwrap();

    // The host: picture, sound, and the friend's pad back into the game.
    let out = Arc::new(Counted { peer: peer.clone(), pictures: 0.into(), bytes: 0.into(), whole: 0.into() });
    let setting = Arc::new(Mutex::new(Setting { video_kbps: 8_000, k: 10, height: HEIGHT }));
    let stop = Arc::new(AtomicBool::new(false));
    let friend_pad = Arc::new(FriendPad::default());
    
    let (window, pid) = (game.window, game.child.id());
    let mut pads = std::fs::File::from(std::os::fd::AsFd::as_fd(&game.pad).try_clone_to_owned().unwrap());
    let hosting = {
        let (stop, out, friend_pad, peer) = (stop.clone(), out.clone(), friend_pad.clone(), peer.clone());
        std::thread::spawn(move || {
            let mut running: Vec<Running> = Vec::new();
            let (mut taken, began) = (0_u64, now_us());
            while !stop.load(Ordering::Relaxed) {
                match said.recv_timeout(Duration::from_millis(20)) {
                    Ok(Said::Connected) => {
                        println!("connected");
                        // openh264 goes at 30 as the shared rules have it; with
                        // COOP_TRY_60 it is asked for 60, to load the friend's side.
                        let started = if std::env::var_os("COOP_TRY_60").is_some() {
                            let fast = || makers().into_iter().map(|maker| Maker { card: true, ..maker }).collect();
                            picture_by(fast, window, pid, setting.clone(), out.clone())
                        } else {
                            picture(window, pid, setting.clone(), out.clone())
                        };
                        running.push(started.expect("the picture"));
                        running.push(sound(pid, out.clone(), || println!("no sound")).expect("the sound"));
                    }
                    Ok(Said::Pad(bytes)) => {
                        taken += u64::from(friend_pad.hear(&bytes, Instant::now()));
                        if bytes.len() == 16 {
                            let _ = pads.write_all(&bytes);
                        }
                    }
                    Ok(Said::Ctl(text)) if text.contains("\"ping\"") => {
                        // The pong as the app writes it (core/coop/words.rs).
                        let at = text.split("\"at\":").nth(1).and_then(|rest| rest.split('}').next()).unwrap_or("0");
                        let n = text.split("\"n\":").nth(1).and_then(|rest| rest.split(',').next()).unwrap_or("0");
                        let _ = peer.say(&format!("{{\"t\":\"pong\",\"n\":{n},\"at\":{at},\"host_at\":{}}}", now_us()));
                    }
                    Ok(Said::Closed(why) | Said::CutOff(why)) => {
                        println!("the host's connection ended: {why}");
                        break;
                    }
                    _ => {}
                }
            }
            let seconds = (now_us() - began) as f64 / 1e6;
            drop(running);
            println!("host: {taken} pads heard in {seconds:.1} s");
        })
    };

    match &mut page {
        Page::Native(friend, heard) => visit(friend, heard, lasts),
        Page::Outside => {
            println!("PLAY {}", lasts.as_secs());
            // Ends when the page says it has seen enough.
            println!("page: {}", read_line());
        }
    }
    stop.store(true, Ordering::Relaxed);
    hosting.join().unwrap();
    let seconds = lasts.as_secs_f64();
    println!(
        "host: {:.1} pictures a second sent, {} whole, {:.0} kbit/s",
        out.pictures.load(Ordering::Relaxed) as f64 / seconds,
        out.whole.load(Ordering::Relaxed),
        out.bytes.load(Ordering::Relaxed) as f64 * 8.0 / 1000.0 / seconds
    );
    host_path.bye();
    drop(laid);
}

/// The friend's side for `lasts`: watches, listens, presses and measures.
fn visit(friend: &mut Friend, heard: &Receiver<Native>, lasts: Duration) {
    let mut listening = Command::new("parec")
        .args(["--raw", "--format=float32le", "--channels=2", "--rate=48000", "--latency-msec=20", "-d", "friend.monitor"])
        .stdout(Stdio::piped())
        .spawn()
        .expect("parec");
    let mut from = listening.stdout.take().unwrap();
    let sound = std::thread::spawn(move || {
        let mut all = Vec::new();
        let _ = from.read_to_end(&mut all);
        all.chunks_exact(8).map(|frame| f32::from_le_bytes(frame[..4].try_into().unwrap())).collect::<Vec<_>>()
    });

    let screen = friend.screen.clone();
    let began = Instant::now();
    let (mut shown, mut seen, mut number, mut pongs) = (0, 0_u64, 0_u32, 0);
    let (mut ages, mut presses, mut wrong) = (Vec::new(), Vec::new(), 0_u64);
    let (mut held, mut changed, mut sent, mut pinged) = (false, None::<Instant>, Instant::now(), Instant::now());
    let mut first = None;
    let mut size = (0, 0);
    while began.elapsed() < lasts {
        // The pad every 8 ms; South goes down or up once a second.
        if sent.elapsed() >= Duration::from_millis(8) {
            let down = began.elapsed().as_millis() / 1000 % 2 == 1;
            if down != held {
                (held, changed) = (down, Some(Instant::now()));
            }
            number += 1;
            let state = PadState { buttons: if held { SOUTH } else { 0 }, ..PadState::rest() };
            friend.pad(pad::write(&state, false, number).to_vec());
            sent = Instant::now();
        }
        if pinged.elapsed() >= Duration::from_secs(1) {
            friend.say(format!("{{\"t\":\"ping\",\"n\":{number},\"at\":{}}}", now_us()));
            pinged = Instant::now();
        }
        for said in heard.try_iter() {
            if let Native::Word { text } = said {
                pongs += u32::from(text.contains("pong"));
            }
        }
        let Some(picture) = screen.next(shown, Duration::from_millis(2)) else { continue };
        let word = |at: usize| u32::from_le_bytes(picture[at..at + 4].try_into().unwrap());
        shown = word(0);
        seen += 1;
        first.get_or_insert_with(|| began.elapsed());
        let (width, height) =
            (usize::from(u16::from_le_bytes([picture[8], picture[9]])), usize::from(u16::from_le_bytes([picture[10], picture[11]])));
        size = (width, height);
        // Both clocks are this PC's: the age in 1/90,000 seconds.
        let age = ((now_us() * 9 / 100) as u32).wrapping_sub(word(4));
        ages.push(f64::from(age) / 90.0);
        let planes = &picture[HEADER..];
        let at = |x: usize, y: usize| {
            let colour = y / 2 * (width / 2) + x / 2;
            [planes[y * width + x], planes[width * height + colour], planes[width * height * 5 / 4 + colour]]
        };
        let near = |found: [u8; 3], wanted: [i32; 3]| found.iter().zip(wanted).all(|(&one, other)| (i32::from(one) - other).abs() <= 8);
        // Red, green and blue as HD television has them.
        let right = near(at(32, 32), [63, 102, 240]) && near(at(96, 32), [173, 42, 26]) && near(at(160, 32), [32, 240, 118]);
        wrong += u64::from(!right);
        let square = near(at(SHOWN_AT.0, SHOWN_AT.1), [78, 214, 230]);
        if square == held {
            if let Some(at) = changed.take() {
                presses.push(at.elapsed().as_secs_f64() * 1000.0);
            }
        }
    }
    let _ = listening.kill();
    let _ = listening.wait();
    let sound = sound.join().unwrap();

    let middle = |all: &mut Vec<f64>| {
        all.sort_by(f64::total_cmp);
        let at = |part: f64| all.get((all.len().saturating_sub(1) as f64 * part) as usize).copied().unwrap_or(f64::NAN);
        (at(0.5), at(0.95), at(1.0))
    };
    let counts = &friend.counts;
    let got = counts.pictures.load(Ordering::Relaxed);
    let playing = first.map_or(0.0, |first| (lasts - first).as_secs_f64());
    println!("friend: first picture after {:.2} s, {}x{}", first.unwrap_or_default().as_secs_f64(), size.0, size.1);
    println!(
        "friend: {:.1} pictures a second decoded, {:.1} taken, {wrong} of {seen} with wrong colours",
        got as f64 / playing,
        seen as f64 / playing
    );
    println!(
        "friend: decoding {:.1} ms a picture, {} broken, {} whole ones asked for",
        counts.decoding_us.load(Ordering::Relaxed) as f64 / 1000.0 / got.max(1) as f64,
        counts.broken.load(Ordering::Relaxed),
        counts.asked.load(Ordering::Relaxed)
    );
    let (half, most, worst) = middle(&mut ages);
    println!("friend: a picture's age when decoded, ms: {half:.1} median, {most:.1} at 95%, {worst:.0} most");
    let count = presses.len();
    let (half, most, worst) = middle(&mut presses);
    println!("friend: press to picture, ms: {half:.1} median, {most:.1} at 95%, {worst:.0} most, of {count} presses");
    let tail = &sound[sound.len().saturating_sub(48_000 * 3)..];
    let (mut real, mut other, mut silent) = (0.0_f64, 0.0_f64, 0);
    for (at, value) in tail.iter().enumerate() {
        let phase = (at as f64 * 440.0 / 48_000.0).fract() * std::f64::consts::TAU;
        real += f64::from(*value) * phase.cos();
        other += f64::from(*value) * phase.sin();
    }
    for ten in tail.chunks(480) {
        silent += u32::from(ten.iter().all(|value| value.abs() < 0.001));
    }
    let loud = 2.0 * (real * real + other * other).sqrt() / tail.len().max(1) as f64;
    // Goertzel over 3 s loses level with every gap, so the gaps are counted too.
    println!(
        "friend: {} sound packets, {:.0} heard; 440 Hz level {loud:.3} of 0.244 sent, {silent} of {} pieces of 10 ms silent; {pongs} pongs",
        counts.sound.load(Ordering::Relaxed),
        sound.len(),
        tail.len() / 480
    );
}
