//! Playing with a friend without a game: a window with a moving picture is
//! captured, encoded and sent to a page in another window, which sends its
//! keyboard and controller back. It has its own app id and touches none of
//! Omoio's data. The page's folder is in the temp folder until the next start.
//!
//!   cargo run --release --example coop_try -- [what] [line] [seconds] [how]
//!
//! | What | |
//! |---|---|
//! | (nothing) | two people try it between their homes, with real codes |
//! | measure | both sides on this PC, over a line made up in memory, and what the picture did |
//! | cost | what capture and encoding cost the processor, the "game" being another process |
//!
//! The lines are `clean`, `far` (20 ms each way), `loss1`, `loss3`, `bursts`
//! and `narrow`, which falls from 14 to 4 Mbit/s after ten seconds. With
//! `soft` the picture is encoded by Windows and not by the graphics card, and
//! with `weak` the page has no graphics card to decode it with.

use omoio_lib::coop::capture::{picture_by, View};
use omoio_lib::coop::encode::{makers, Encoded, Maker};
use omoio_lib::coop::path::{Heard, Path, Wire};
use omoio_lib::coop::peer::{Keys, Out, Peer, Said};
use omoio_lib::coop::{relay, Running};
use omoio_lib::core::console::Console;
use omoio_lib::core::coop::address::Net;
use omoio_lib::core::coop::code::{self, Fingerprint, Invite, Name, Place, Reply};
use omoio_lib::core::coop::rate::{Rate, Setting};
use omoio_lib::core::coop::{packet, Side};
use serde_json::{json, Value};
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering::Relaxed};
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tauri::http::Response;
use tauri::{WebviewUrl, WebviewWindow, WebviewWindowBuilder};

#[path = "coop_line/net.rs"]
#[allow(dead_code)]
mod net;
#[path = "coop_try/scene.rs"]
mod scene;
use net::{Kind, Lets, Way, World};
use scene::{Look, Scene, PATCHES};

const LOOK: Look = Look { at: (20, 20), size: (1280, 720), framed: true, sharp: true, fps: 60 };

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let arg = |at: usize, or: &str| args.get(at).cloned().unwrap_or(or.into());
    let seconds = arg(2, "30").parse().unwrap();
    let (soft, weak) = (arg(3, "") == "soft", arg(3, "") == "weak");
    match arg(0, "").as_str() {
        "" => window(Mode::Homes),
        "measure" => window(Mode::Measure { line: arg(1, "clean"), seconds, soft, weak }),
        "cost" => cost(seconds, soft),
        // In place of the game, until it is ended.
        "scene" => {
            let scene = Scene::open(LOOK, || 0);
            println!("{}", scene.window);
            std::thread::sleep(Duration::from_secs(600));
        }
        _ => println!("measure, cost, or nothing"),
    }
}

/// The clock both sides and the picture go by.
fn clock_ms() -> f64 {
    static BEGAN: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();
    BEGAN.get_or_init(Instant::now).elapsed().as_secs_f64() * 1000.0
}

fn encoders(soft: bool) -> impl FnOnce() -> Vec<Maker> + Send {
    move || makers().into_iter().filter(|maker| !soft || !maker.card).collect()
}

enum Mode {
    Homes,
    Measure { line: String, seconds: u64, soft: bool, weak: bool },
}

/// What the page says, by name.
type Page = Receiver<(String, Value)>;

/// Opens the page and does what `mode` says beside it.
fn window(mode: Mode) {
    clock_ms();
    let (say, said) = channel::<(String, Value)>();
    let say = Mutex::new(say);
    let mut said = Some(said);
    let mut mode = Some(mode);
    let data = folder();
    tauri::Builder::default()
        .register_uri_scheme_protocol("try", move |_, request| {
            let what = request.uri().path().trim_start_matches('/').to_string();
            let (kind, body) = match what.as_str() {
                "" => ("text/html", include_str!("coop_try/page.html").as_bytes().to_vec()),
                "clock" => ("application/json", json!({ "ms": clock_ms() }).to_string().into_bytes()),
                _ => {
                    let body = serde_json::from_slice(request.body()).unwrap_or(Value::Null);
                    let _ = say.lock().unwrap().send((what, body));
                    ("application/json", b"{}".to_vec())
                }
            };
            Response::builder().header("Content-Type", kind).body(body).unwrap()
        })
        .setup(move |app| {
            let measuring = matches!(mode, Some(Mode::Measure { .. }));
            let mut page = WebviewWindowBuilder::new(app, "page", WebviewUrl::CustomProtocol("try://localhost/".parse().unwrap()))
                .title("Omoio connection test")
                .data_directory(data.clone())
                .inner_size(if measuring { 1280.0 } else { 900.0 }, 720.0)
                .position(if measuring { 860.0 } else { 120.0 }, if measuring { 640.0 } else { 90.0 })
                .always_on_top(measuring)
                .focused(!measuring);
            if matches!(mode, Some(Mode::Measure { weak: true, .. })) {
                page = page.additional_browser_args("--disable-accelerated-video-decode");
            }
            let page = page.build()?;
            let (mode, said, app) = (mode.take().unwrap(), said.take().unwrap(), app.handle().clone());
            std::thread::spawn(move || {
                match mode {
                    Mode::Homes => homes(&page, &said),
                    Mode::Measure { line, seconds, soft, .. } => measure(&page, &said, &line, seconds, soft),
                }
                app.exit(0);
            });
            Ok(())
        })
        .run(tauri::generate_context!("examples/coop_try/tauri.conf.json"))
        .unwrap();
}

/// Where the page's browser keeps its things. It holds on to them until it has
/// ended, so those of earlier runs are cleared here.
fn folder() -> std::path::PathBuf {
    const NAME: &str = "omoio-connection-test-";
    let running = sysinfo::System::new_all();
    for old in std::fs::read_dir(std::env::temp_dir()).into_iter().flatten().flatten() {
        let process = old.file_name().to_str().and_then(|name| name.strip_prefix(NAME)?.parse().ok());
        if process.is_some_and(|process| running.process(sysinfo::Pid::from_u32(process)).is_none()) {
            let _ = std::fs::remove_dir_all(old.path());
        }
    }
    std::env::temp_dir().join(format!("{NAME}{}", std::process::id()))
}

fn tell(page: &WebviewWindow, what: &str, with: Value) {
    let _ = page.eval(format!("{what}({with})"));
}

/// The host's side once the codes are exchanged, until it is dropped.
struct Host {
    _running: Running,
    seen: Arc<Seen>,
}

/// What the host's side did, for the numbers.
#[derive(Default)]
struct Seen {
    settings: Mutex<Vec<(f64, u32, Setting)>>,
    encoded: Mutex<Vec<f64>>,
    pads: AtomicU64,
    connections: AtomicUsize,
}

/// Passes on to the peer, and notes how old each picture was by then.
struct Noted {
    peer: Arc<Peer>,
    seen: Arc<Seen>,
    /// How far the clock here is from the performance counter's.
    apart: f64,
}

impl Out for Noted {
    fn video(&self, frame: Encoded) {
        self.seen.encoded.lock().unwrap().push(clock_ms() - frame.at_us as f64 / 1000.0 - self.apart);
        self.peer.video(frame);
    }

    fn sound(&self, opus: &[u8], at_us: u64) {
        self.peer.sound(opus, at_us);
    }

    fn wants_whole(&self) -> bool {
        self.peer.wants_whole()
    }

    fn view(&self, view: View) {
        self.peer.view(view);
    }
}

/// `clock_ms` less the performance counter in milliseconds.
fn apart() -> f64 {
    #[link(name = "kernel32")]
    extern "system" {
        fn QueryPerformanceCounter(counter: *mut i64) -> i32;
        fn QueryPerformanceFrequency(each: *mut i64) -> i32;
    }
    let (mut counter, mut each) = (0, 0);
    unsafe {
        QueryPerformanceFrequency(&mut each);
        QueryPerformanceCounter(&mut counter);
    }
    clock_ms() - counter as f64 * 1000.0 / each as f64
}

type End = (Path, Receiver<Heard>);

/// Sends the picture of `scene` over the path, as fast as the line lets it,
/// and makes the connection anew after the line was gone for long.
fn host(end: End, keys: Keys, friend: Fingerprint, place: Place, scene: Scene, soft: bool, light: impl Fn(Vec<u8>) + Send + 'static) -> Host {
    let seen = Arc::new(Seen::default());
    let noted = seen.clone();
    let running = Running::start(move |stop| {
        // All of it, or it would close as this function ends.
        let scene = scene;
        let (path, heard) = end;
        let path = Arc::new(path);
        let mut rate = Rate::new(place);
        let setting = Arc::new(Mutex::new(rate.setting()));
        path.pace(rate.total_kbps());
        let mut epoch = 0u16;
        let mut link: Option<(Arc<Peer>, Receiver<Said>)> = None;
        let mut picture: Option<Running> = None;
        let mut down: Option<Instant> = None;
        while !stop.load(Relaxed) {
            match heard.recv_timeout(Duration::from_millis(2)) {
                Ok(Heard::Up { .. }) => {
                    if link.is_none() || down.take().is_some_and(|since| since.elapsed() > Duration::from_secs(5)) {
                        epoch += 1;
                        picture = None;
                        let (peer, said) = Peer::start(path.clone(), &keys, &friend, epoch).unwrap();
                        let peer = Arc::new(peer);
                        let takes = Arc::downgrade(&peer);
                        path.hand_to(move |packet| {
                            if let Some(peer) = takes.upgrade() {
                                peer.take(packet);
                            }
                        });
                        link = Some((peer, said));
                    }
                }
                Ok(Heard::Down) => down = Some(Instant::now()),
                Ok(Heard::Setup { epoch: theirs, ufrag, pass }) if theirs == epoch => {
                    if let Some((peer, _)) = &link {
                        let _ = peer.meet(&ufrag, &pass);
                    }
                }
                Ok(Heard::Line(line)) => {
                    let new = rate.hear(line, clock_ms() as u64);
                    *setting.lock().unwrap() = new;
                    path.pace(rate.total_kbps());
                    noted.settings.lock().unwrap().push((clock_ms(), rate.total_kbps(), new));
                }
                Ok(Heard::Bye) | Err(RecvTimeoutError::Disconnected) => break,
                _ => {}
            }
            let Some((peer, said)) = &link else { continue };
            for what in said.try_iter() {
                match what {
                    Said::Connected => {
                        noted.connections.fetch_add(1, Relaxed);
                        let out = Arc::new(Noted { peer: peer.clone(), seen: noted.clone(), apart: apart() });
                        picture = match picture_by(encoders(soft), scene.window, std::process::id(), setting.clone(), out) {
                            Ok(running) => Some(running),
                            Err(trouble) => {
                                println!("{}", trouble.says());
                                None
                            }
                        };
                    }
                    Said::Pad(bytes) => {
                        noted.pads.fetch_add(1, Relaxed);
                        light(bytes);
                    }
                    Said::Ctl(text) => {
                        if let Ok(mut said) = serde_json::from_str::<Value>(&text) {
                            said["t"] = json!("pong");
                            let _ = peer.say(&said.to_string());
                        }
                    }
                    Said::View(view) => println!("the picture is {view:?}"),
                    Said::Closed(why) => println!("the connection ended: {why}"),
                }
            }
        }
        drop(picture);
        path.bye();
    });
    Host { _running: running, seen }
}

/// The friend's side: the page is told of each connection, and what it
/// answers goes back.
struct Friend {
    path: Arc<Path>,
    _running: Running,
}

fn friend(end: End, host: Fingerprint, page: &WebviewWindow) -> Friend {
    let (path, heard) = end;
    let path = Arc::new(path);
    let port = relay::start(path.clone()).unwrap();
    let page = page.clone();
    let running = Running::start(move |stop| {
        let mut last = 0;
        while !stop.load(Relaxed) {
            if let Ok(Heard::Setup { epoch, ufrag, pass }) = heard.recv_timeout(Duration::from_millis(50)) {
                if epoch != last {
                    last = epoch;
                    let fingerprint: Vec<_> = host.0.iter().map(|byte| format!("{byte:02X}")).collect();
                    tell(&page, "open", json!({ "port": port, "epoch": epoch, "ufrag": ufrag, "pass": pass, "fingerprint": fingerprint.join(":") }));
                }
            }
        }
    });
    Friend { path, _running: running }
}

impl Friend {
    fn answer(&self, body: &Value) {
        let text = |name: &str| body[name].as_str().unwrap_or_default().to_string();
        self.path.setup(body["epoch"].as_u64().unwrap_or(0) as u16, &text("ufrag"), &text("pass"));
    }
}

fn fingerprint(body: &Value) -> Option<Fingerprint> {
    let bytes: Option<Vec<u8>> = body["hex"].as_str()?.split(':').map(|byte| u8::from_str_radix(byte, 16).ok()).collect();
    bytes?.try_into().ok().map(Fingerprint)
}

/// Two people with one window each.
fn homes(page: &WebviewWindow, said: &Page) {
    struct Inviting {
        end: End,
        keys: Keys,
        invite: Invite,
    }
    let name = Name::clean(&std::env::var("USERNAME").unwrap_or_default());
    let mut mine = None;
    let mut inviting: Option<Inviting> = None;
    let mut hosting: Option<Host> = None;
    let mut visiting: Option<Friend> = None;
    let show = |text: String| tell(page, "show", json!({ "text": text }));
    let mut waited: Option<(String, Instant)> = None;
    loop {
        if let (Some((name, since)), Some(hosting)) = (&waited, &hosting) {
            let up = hosting.seen.connections.load(Relaxed) > 0;
            if up {
                show(format!("{name} is connected and sees the moving picture."));
            } else if since.elapsed() > Duration::from_secs(30) {
                show(format!("Couldn't connect to {name}. Try with {name} making the invite. On the same network, make one for this home."));
            }
            if up || since.elapsed() > Duration::from_secs(30) {
                waited = None;
            }
        }
        let (what, body) = match said.recv_timeout(Duration::from_millis(200)) {
            Ok(said) => said,
            Err(RecvTimeoutError::Timeout) => continue,
            Err(RecvTimeoutError::Disconnected) => break,
        };
        match what.as_str() {
            "log" => println!("{body}"),
            "fingerprint" => mine = fingerprint(&body),
            "answer" => {
                visiting.iter().for_each(|friend| friend.answer(&body));
                tell(page, "showPicture", json!(true));
            }
            "elsewhere" | "home" => {
                let place = if what == "home" { Place::Home } else { Place::Elsewhere };
                show("Finding this PC's address".into());
                let made = Path::open(place).and_then(|(path, found, heard)| {
                    let keys = Keys::new()?;
                    let title = "Test picture".into();
                    let invite = Invite { place, router: found.router, secret: code::secret()?, key: keys.fingerprint(), console: Console::WiiU, title, name: name.clone(), at: found.at };
                    Ok(Inviting { end: (path, heard), keys, invite })
                });
                match made {
                    Ok(made) => {
                        tell(page, "show", json!({ "code": code::write_invite(&made.invite), "text": "Send this to the other player, then paste their reply." }));
                        inviting = Some(made);
                    }
                    Err(why) => show(why),
                }
            }
            "paste" => {
                let text = body["text"].as_str().unwrap_or_default();
                if let Some(made) = inviting.take() {
                    match code::read_reply(text, &made.invite.secret) {
                        Ok(reply) => {
                            let key = packet::key(&made.invite.secret, &made.invite.key, &reply.key);
                            made.end.0.reach(key, Side::Host, &reply.at);
                            let scene = Scene::open(LOOK, || (clock_ms() * 10.0) as u32);
                            let page = page.clone();
                            let light = move |bytes: Vec<u8>| tell(&page, "light", json!(bytes));
                            hosting = Some(host(made.end, made.keys, reply.key, made.invite.place, scene, false, light));
                            let name = reply.name.as_str().to_string();
                            show(format!("Connecting to {name}"));
                            waited = Some((name, Instant::now()));
                        }
                        Err(why) => {
                            show(format!("That isn't a reply to this invite ({why:?})."));
                            inviting = Some(made);
                        }
                    }
                } else if let (Ok(invite), Some(mine)) = (code::read_invite(text), mine) {
                    show("Finding this PC's address".into());
                    match Path::open(invite.place) {
                        Ok((path, found, heard)) => {
                            path.reach(packet::key(&invite.secret, &invite.key, &mine), Side::Friend, &invite.at);
                            let reply = Reply { router: found.router, key: mine, name: name.clone(), at: found.at };
                            tell(page, "show", json!({ "code": code::write_reply(&reply, &invite.secret), "text": format!("Send this reply to {}. The picture comes by itself.", invite.name.as_str()) }));
                            visiting = Some(friend((path, heard), invite.key, page));
                        }
                        Err(why) => show(why),
                    }
                } else {
                    show("There is no invite in that text.".into());
                }
            }
            _ => {}
        }
    }
    drop((hosting, visiting));
}

/// How a line is, by name.
fn line(name: &str) -> Way {
    let far = Way { delay_ms: 20.0, jitter_ms: 2.0, ..Default::default() };
    match name {
        "clean" => Way::default(),
        "far" => far,
        "loss1" => Way { lost: 0.01, ..far },
        "loss3" => Way { lost: 0.03, ..far },
        "bursts" => Way { lost_in_runs: 0.01, ..far },
        "narrow" => Way { kbps: 14_000.0, buffer_ms: 300.0, ..far },
        _ => panic!("no line is called {name}"),
    }
}

fn measure(page: &WebviewWindow, said: &Page, name: &str, seconds: u64, soft: bool) {
    let wait = |wanted: &str| loop {
        match said.recv_timeout(Duration::from_secs(60)).expect("the page answers") {
            (what, body) if what == wanted => return body,
            (what, body) if what == "log" => println!("{}", body["line"].as_str().unwrap_or_default()),
            _ => {}
        }
    };
    let theirs = fingerprint(&wait("fingerprint")).unwrap();
    let keys = Keys::new().unwrap();
    let world = World::new(line(name), 0x9E37_79B9_7F4A_7C15 ^ std::process::id() as u64);
    let strict = Kind { changes: false, lets: Lets::Port };
    let servers = net::SERVERS.map(|server| server.parse().unwrap());
    let open = |outside: &str| Path::open_on(world.behind(outside, strict), Place::Elsewhere, &servers).unwrap();
    let ((host_path, host_at, host_heard), (friend_path, friend_at, friend_heard)) = (open("81.10.20.30"), open("90.40.50.60"));
    let key = packet::key(&[7; 16], &keys.fingerprint(), &theirs);
    friend_path.reach(key, Side::Friend, &host_at.at);
    let visiting = friend((friend_path, friend_heard), keys.fingerprint(), page);
    let began = clock_ms();
    host_path.reach(key, Side::Host, &friend_at.at);
    let scene = Scene::open(LOOK, || (clock_ms() * 10.0) as u32);
    let hosting = host((host_path, host_heard), keys, theirs, Place::Elsewhere, scene, soft, |_| {});
    visiting.answer(&wait("answer"));
    while hosting.seen.connections.load(Relaxed) == 0 {
        std::thread::sleep(Duration::from_millis(1));
    }
    println!("connected {:.0} ms after Let in", clock_ms() - began);
    // The page settles, and the rate climbs as far as it does.
    std::thread::sleep(Duration::from_secs(if name == "narrow" { 45 } else { 4 }));

    let from = clock_ms();
    let pads = hosting.seen.pads.load(Relaxed);
    hosting.seen.encoded.lock().unwrap().clear();
    let load = Load::start();
    tell(page, "measure", json!(seconds));
    let mut fell = None;
    if name == "narrow" {
        std::thread::sleep(Duration::from_secs(10));
        world.change(|way| way.kbps = 4_000.0);
        fell = Some(clock_ms());
    }
    let measured = wait("measured");
    let took = (clock_ms() - from) / 1000.0;
    println!("PC load {}", load.end());
    report(&measured, seconds as f64);
    let encoded = hosting.seen.encoded.lock().unwrap().clone();
    println!("pictures encoded            {:.1} a second", encoded.len() as f64 / took);
    println!("captured to encoded         {} ms", middle(encoded));
    println!("pads heard                  {:.0} a second", (hosting.seen.pads.load(Relaxed) - pads) as f64 / took);
    let settings = hosting.seen.settings.lock().unwrap();
    if let Some((_, kbps, setting)) = settings.last() {
        println!("sent at the end             {kbps} kbit/s in all, {setting:?}");
    }
    if let Some(fell) = fell {
        after(&measured, &settings, fell);
    }
}

fn numbers(list: &Value, at: usize) -> Vec<f64> {
    list.as_array().into_iter().flatten().filter_map(|one| one[at].as_f64()).collect()
}

/// The median, 95 and 99 of 100, and the most.
fn middle(mut all: Vec<f64>) -> String {
    all.sort_by(f64::total_cmp);
    match all.len() {
        0 => "nothing".into(),
        n => format!("{:.1} / {:.1} / {:.1} / {:.1}", all[n / 2], all[n * 95 / 100], all[n * 99 / 100], all[n - 1]),
    }
}

fn report(measured: &Value, seconds: f64) {
    let (shown, trips) = (numbers(&measured["pictures"], 0), numbers(&measured["pictures"], 1));
    let gaps: Vec<_> = shown.windows(2).map(|two| two[1] - two[0]).collect();
    let mbit = numbers(&measured["each"], 3);
    println!("drawn to shown              {} ms  (median, 95, 99, most)", middle(trips.clone()));
    // The page can say when it drew a picture and when it expects the screen
    // to have it. Neither counts what the screen itself takes.
    println!("drawn to on the screen      {} ms", middle(numbers(&measured["pictures"], 3)));
    println!("pictures shown              {:.1} a second", trips.len() as f64 / seconds);
    let long = gaps.iter().filter(|gap| **gap > 100.0).count();
    println!("between two                 {} ms, {long} over 100 ms", middle(gaps));
    println!("received                    {:.1} Mbit/s", mbit.iter().sum::<f64>() / mbit.len().max(1) as f64 / 1000.0);
    println!("grain left                  {} %", middle(numbers(&measured["each"], 1)));
    let pongs = measured["pongs"].as_array().map(|all| all.iter().filter_map(Value::as_f64).collect()).unwrap_or_default();
    println!("said and answered           {} ms", middle(pongs));
    println!("the page                    {} decodes in {:.2} ms, holds {:.1} ms, dropped {}, froze {}, asked for a whole one {}, whole ones {}, resent {}, clock to {:.2} ms",
        measured["decoder"], measured["decodeMs"].as_f64().unwrap_or(f64::NAN), measured["held"].as_f64().unwrap_or(f64::NAN), measured["dropped"], measured["freezes"], measured["asked"], measured["keys"], measured["nacks"], measured["clockTrip"].as_f64().unwrap_or(f64::NAN) / 2.0);
    println!("the trip there and back     {:.0} ms by the page's measure", measured["trip"].as_f64().unwrap_or(f64::NAN) * 1000.0);
    let off = PATCHES.iter().enumerate().flat_map(|(at, colour)| {
        let seen = &measured["colours"][at];
        (0..3).map(move |part| (seen[part].as_i64().unwrap_or(-255) - i64::from(colour[part])).abs())
    });
    println!("colours                     off by {} of 255 at most", off.max().unwrap_or(0));
}

/// How the picture came through the line getting narrower.
fn after(measured: &Value, settings: &[(f64, u32, Setting)], fell: f64) {
    let (shown, trips) = (numbers(&measured["pictures"], 0), numbers(&measured["pictures"], 1));
    let sizes = numbers(&measured["pictures"], 2);
    // The first moment from which on no picture in the next two seconds is
    // late, since the PC's own load makes one late now and then.
    let late: Vec<_> = shown.iter().zip(&trips).filter(|(at, trip)| **at > fell && **trip > 100.0).map(|(at, _)| at - fell).collect();
    let back = late.iter().find(|at| !late.iter().any(|other| *other > **at && *other < **at + 2_000.0)).copied().unwrap_or(0.0);
    println!("back under 100 ms           {:.1} s after the line got narrower, {} late pictures after that", back / 1000.0, late.iter().filter(|at| **at > back).count());
    for (from, to) in [(-5.0, 0.0), (0.0, 1.0), (1.0, 2.0), (2.0, 5.0), (5.0, 10.0), (10.0, 20.0), (20.0, 30.0), (30.0, 40.0)] {
        let within = |at: &f64| (from..to).contains(&((at - fell) / 1000.0));
        let some: Vec<_> = shown.iter().zip(&trips).filter(|(at, _)| within(at)).map(|(_, trip)| *trip).collect();
        if some.is_empty() {
            continue;
        }
        let small = shown.iter().zip(&sizes).filter(|(at, size)| within(at) && **size < 720.0).count();
        let grain: Vec<_> = numbers(&measured["each"], 0).iter().zip(numbers(&measured["each"], 1)).filter(|(at, _)| within(at)).map(|(_, grain)| grain).collect();
        let sent: Vec<_> = settings.iter().filter(|(at, ..)| within(at)).map(|(_, kbps, _)| f64::from(*kbps)).collect();
        println!("  {from:>3} to {to:>2} s  {:>5.1} a second, {} ms, {:.0}% in 540p, {:.0}% of the grain, {:.0} kbit/s",
            some.len() as f64 / (to - from), middle(some.clone()), 100.0 * small as f64 / some.len() as f64, grain.iter().sum::<f64>() / grain.len().max(1) as f64, sent.iter().sum::<f64>() / sent.len().max(1) as f64);
    }
}

/// Counts what it is sent and drops it.
#[derive(Default)]
struct Nowhere {
    pictures: AtomicUsize,
    bytes: AtomicUsize,
}

impl Out for Nowhere {
    fn video(&self, frame: Encoded) {
        self.pictures.fetch_add(1, Relaxed);
        self.bytes.fetch_add(frame.bytes.len(), Relaxed);
    }

    fn sound(&self, _opus: &[u8], _at_us: u64) {}
}

fn cost(seconds: u64, soft: bool) {
    let this = std::env::current_exe().unwrap();
    let mut game = std::process::Command::new(this).arg("scene").stdout(std::process::Stdio::piped()).spawn().unwrap();
    let mut line = String::new();
    std::io::BufRead::read_line(&mut std::io::BufReader::new(game.stdout.take().unwrap()), &mut line).unwrap();
    let window = line.trim().parse().unwrap();
    let setting = Arc::new(Mutex::new(Setting { video_kbps: 10_000, k: 10, height: 720 }));
    let out = Arc::new(Nowhere::default());
    let running = picture_by(encoders(soft), window, game.id(), setting, out.clone());
    match running {
        Err(trouble) => println!("{}", trouble.says()),
        Ok(running) => {
            std::thread::sleep(Duration::from_secs(2));
            let (load, began, used, pictures) = (Load::start(), Instant::now(), used(), out.pictures.load(Relaxed));
            out.bytes.store(0, Relaxed);
            std::thread::sleep(Duration::from_secs(seconds));
            let took = began.elapsed().as_secs_f64();
            println!("PC load {}", load.end());
            println!("P6. {:.1}% of one core, {:.1} pictures a second, {:.1} Mbit/s", 100.0 * (self::used() - used) / took, (out.pictures.load(Relaxed) - pictures) as f64 / took, out.bytes.load(Relaxed) as f64 * 8.0 / took / 1e6);
            drop(running);
        }
    }
    let _ = game.kill();
    let _ = game.wait();
}

/// The seconds of processor time this process has used.
fn used() -> f64 {
    use windows::Win32::Foundation::FILETIME;
    use windows::Win32::System::Threading::{GetCurrentProcess, GetProcessTimes};
    let mut times = [FILETIME::default(); 4];
    let [made, ended, kernel, user] = &mut times;
    unsafe { GetProcessTimes(GetCurrentProcess(), made, ended, kernel, user).unwrap() };
    let seconds = |time: &FILETIME| (u64::from(time.dwHighDateTime) << 32 | u64::from(time.dwLowDateTime)) as f64 / 1e7;
    seconds(kernel) + seconds(user)
}

/// How busy the PC was, since other things run on it too.
struct Load(Arc<Mutex<Vec<f32>>>, #[allow(dead_code)] Running);

impl Load {
    fn start() -> Load {
        let all = Arc::new(Mutex::new(Vec::new()));
        let kept = all.clone();
        Load(all, Running::start(move |stop| {
            let mut system = sysinfo::System::new();
            system.refresh_cpu_usage();
            while !stop.load(Relaxed) {
                std::thread::sleep(Duration::from_millis(500));
                system.refresh_cpu_usage();
                kept.lock().unwrap().push(system.global_cpu_usage());
            }
        }))
    }

    fn end(self) -> String {
        let all = self.0.lock().unwrap();
        format!("{:.0}% on average, {:.0}% at most", all.iter().sum::<f32>() / all.len().max(1) as f32, all.iter().copied().fold(0.0, f32::max))
    }
}
