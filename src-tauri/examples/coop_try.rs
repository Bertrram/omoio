//! Playing with a friend without a game. Two of these, each on its own PC or
//! both on one, connect with a pasted invite and reply. The host's shows a
//! test picture in a window of its own, which is captured with its sound and
//! sent to the friend's, and the friend's controller, keyboard and a made-up
//! figure come back. It has its own app id and touches none of Omoio's data.
//! The page's folder is in the temp folder until the next start.
//!
//!   cargo run --release --example coop_try -- [what] ...
//!
//! | What | |
//! |---|---|
//! | (nothing) | for people |
//! | pair (line) (seconds) [soft or weak] | starts two, passes the codes between them and measures |
//! | cut (seconds) | the same, with the line gone that long |
//! | wrong (friend or host) | the same, where one of them isn't who the codes say |
//! | codes | changed, used and old codes, and a second person with the same invite |
//! | cost (seconds) [soft] | what capture and encoding cost the processor |
//! | far ... | one side alone, with the other on a PC elsewhere, see far.rs |
//!
//! The lines are in `line_named`. With `soft` the picture is encoded by
//! Windows and not by the graphics card, and with `weak` the page has no
//! graphics card to decode it with.

#![windows_subsystem = "windows"]

use omoio_lib::coop::capture::{picture_by, View};
use omoio_lib::coop::encode::{makers, Encoded, Maker};
use omoio_lib::coop::path::{Heard, Path};
use omoio_lib::coop::peer::{Keys, Out, Peer, Said, Tries};
use omoio_lib::coop::sound::sound;
use omoio_lib::coop::{relay, Running, Trouble};
use omoio_lib::core::console::Console;
use omoio_lib::core::coop::address::{Net, NoWay, GIVE_UP};
use omoio_lib::core::coop::code::{self, Fingerprint, Invite, Name, Place, Reply, Router, Unreadable};
use omoio_lib::core::coop::pad::SILENCE;
use omoio_lib::core::coop::rate::{self, Rate, Setting};
use omoio_lib::core::coop::words::{self, FromFriend, FromHost, Phase, Slot, Why};
use omoio_lib::core::coop::{packet, turns, Side};
use omoio_lib::core::portal_slots::Owner;
use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::SocketAddr;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::atomic::Ordering::Relaxed;
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};
use tauri::http::Response;
use tauri::{WebviewUrl, WebviewWindow, WebviewWindowBuilder};

#[path = "coop_try/beep.rs"]
mod beep;
#[path = "coop_try/far.rs"]
mod far;
#[path = "coop_try/line.rs"]
mod line;
#[path = "coop_line/net.rs"]
#[allow(dead_code)]
mod net;
#[path = "coop_try/pair.rs"]
mod pair;
#[path = "coop_try/scene.rs"]
mod scene;
use line::Line;
use net::Way;
use omoio_lib::coop::path::Wire;
use scene::{Friend as Player, Look, Scene};

const LOOK: Look = Look { at: (20, 20), size: (1280, 720), framed: true, sharp: true, fps: 60 };

/// How long an invite can be answered.
const INVITE_LASTS: Duration = Duration::from_secs(600);
/// How long a friend who is gone is waited for.
const WAITS: Duration = Duration::from_secs(60);
/// A connection is made anew once the way was gone this long.
const ANEW: Duration = Duration::from_secs(5);

fn main() {
    // This program has no console, so what it prints is for whoever started
    // it with somewhere to print to.
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    match args.as_slice() {
        [] => window(Options::default()),
        ["driven", options] => window(Options::read(options)),
        ["scene", volume, every_us] => game(volume.parse().unwrap(), every_us.parse().unwrap(), false),
        ["scene", volume, every_us, "aside"] => game(volume.parse().unwrap(), every_us.parse().unwrap(), true),
        _ => pair::run(&args),
    }
}

/// Microseconds on the clock Windows stamps sound and pictures with, which
/// every program on this PC shares.
fn now_us() -> u64 {
    use windows::Win32::System::Performance::{QueryPerformanceCounter, QueryPerformanceFrequency};
    static EACH: OnceLock<i64> = OnceLock::new();
    let mut count = 0;
    unsafe {
        let each = *EACH.get_or_init(|| {
            let mut each = 0;
            let _ = QueryPerformanceFrequency(&mut each);
            each
        });
        let _ = QueryPerformanceCounter(&mut count);
        (count as u128 * 1_000_000 / each as u128) as u64
    }
}

fn now_ms() -> f64 {
    now_us() as f64 / 1000.0
}

/// How a copy of this was started by `pair`, or by a person.
#[derive(Default, serde::Serialize, serde::Deserialize)]
struct Options {
    driven: bool,
    name: String,
    /// The line laid over this PC's network.
    line: String,
    soft: bool,
    weak: bool,
    /// Its certificate isn't the one its code names.
    wrong: bool,
    /// The invite lasts this many seconds.
    lasts: Option<u64>,
    /// It beeps ten times a second and not once, to tell when the sound is back.
    beeps_often: bool,
    /// The codes went by a short code, so the friend waits no longer than the
    /// host does.
    short: bool,
    /// Nothing of it is in the way of whoever uses this PC meanwhile.
    aside: bool,
}

impl Options {
    fn read(text: &str) -> Options {
        serde_json::from_str(text).unwrap()
    }
}

/// The lines there are, as the page offers them.
const LINES: [(&str, &str); 8] = [
    ("clean", "As it is"),
    ("far", "20 ms each way"),
    ("farther", "60 ms each way"),
    ("loss1", "20 ms, 1% lost"),
    ("loss3", "20 ms, 3% lost"),
    ("far1", "60 ms, 1% lost"),
    ("far3", "60 ms, 3% lost"),
    ("bursts", "20 ms, 1% lost in runs"),
];

fn line_named(name: &str) -> Way {
    let far = Way { delay_ms: 20.0, jitter_ms: 2.0, ..Default::default() };
    let farther = Way { delay_ms: 60.0, ..far };
    match name {
        "" | "clean" => Way::default(),
        "far" => far,
        "farther" => farther,
        "loss1" => Way { lost: 0.01, ..far },
        "loss3" => Way { lost: 0.03, ..far },
        "far1" => Way { lost: 0.01, ..farther },
        "far3" => Way { lost: 0.03, ..farther },
        "bursts" => Way { lost_in_runs: 0.01, ..far },
        "wide" => Way { kbps: 14_000.0, buffer_ms: 300.0, ..far },
        "narrow" => Way { kbps: 4_000.0, buffer_ms: 300.0, ..far },
        "cut" => Way { cut: true, ..Default::default() },
        // One that carries so many kbit/s and loses nothing, as `at6000`.
        _ if name.starts_with("at") => Way { kbps: name[2..].parse().unwrap(), buffer_ms: 300.0, ..far },
        _ => panic!("no line is called {name}"),
    }
}

/// The test picture and its sound, in a process of their own as a game is.
/// The friend's pad comes in on the standard input, 16 bytes at a time, and
/// this ends with it or when the window is closed.
fn game(volume: f32, every_us: u64, aside: bool) {
    let pad = Arc::new(Mutex::new((0u16, [128u8; 2])));
    let shown = pad.clone();
    let friend = move || {
        let (buttons, stick) = *shown.lock().unwrap();
        Some(Player { buttons, stick, beeps: now_us() % 1_000_000 < 100_000 })
    };
    let scene = Scene::open_with(LOOK, || (now_us() / 100) as u32, friend);
    if aside {
        use windows::Win32::Foundation::HWND;
        use windows::Win32::UI::WindowsAndMessaging::{SetWindowPos, HWND_BOTTOM, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE};
        let _ = unsafe { SetWindowPos(HWND(scene.window as *mut _), Some(HWND_BOTTOM), 0, 0, 0, 0, SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE) };
    }
    beep::start(volume, every_us, now_us);
    println!("{}", scene.window);
    std::thread::spawn(move || {
        let mut packet = [0; 16];
        while std::io::stdin().read_exact(&mut packet).is_ok() {
            *pad.lock().unwrap() = (u16::from_le_bytes([packet[6], packet[7]]), [packet[8], packet[9]]);
        }
        std::process::exit(0);
    });
    while !scene.over() {
        std::thread::sleep(Duration::from_millis(50));
    }
}

struct Game {
    child: Child,
    pad: ChildStdin,
    window: isize,
}

impl Game {
    fn start(volume: f32, every_us: u64, aside: bool) -> Game {
        let this = std::env::current_exe().unwrap();
        let mut child = Command::new(this)
            .args(["scene", &volume.to_string(), &every_us.to_string()])
            .args(aside.then_some("aside"))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let mut line = String::new();
        BufReader::new(child.stdout.take().unwrap()).read_line(&mut line).unwrap();
        Game { pad: child.stdin.take().unwrap(), window: line.trim().parse().unwrap(), child }
    }
}

impl Drop for Game {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// What reaches the one thread that decides.
enum Told {
    /// The page, or `pair` in the player's place, by name.
    Page(String, Value),
    /// The path of session `.0`.
    Heard(u32, Heard),
    /// Connection `.1` of session `.0`.
    Said(u32, u16, Said),
    Started(u32, Result<Running, Trouble>, Result<Running, Trouble>),
}

/// Opens the page and plays one side beside it.
fn window(options: Options) {
    // The waits below are of a few milliseconds.
    unsafe { windows::Win32::Media::timeBeginPeriod(1) };
    let (tell, told) = channel();
    let mut start = Some((options, told, tell.clone()));
    let tell = Mutex::new(tell);
    let data = folder();
    tauri::Builder::default()
        .register_uri_scheme_protocol("try", move |_, request| {
            let what = request.uri().path().trim_start_matches('/').to_string();
            let (kind, body) = match what.as_str() {
                "" => ("text/html", include_str!("coop_try/page.html").as_bytes().to_vec()),
                "tokens.css" => ("text/css", include_str!("../../src/styles/tokens.css").as_bytes().to_vec()),
                "clock" => ("application/json", json!({ "ms": now_ms() }).to_string().into_bytes()),
                _ => {
                    let body = serde_json::from_slice(request.body()).unwrap_or(Value::Null);
                    let _ = tell.lock().unwrap().send(Told::Page(what, body));
                    ("application/json", b"{}".to_vec())
                }
            };
            Response::builder().header("Content-Type", kind).body(body).unwrap()
        })
        .setup(move |app| {
            let (options, told, tell) = start.take().unwrap();
            let mut page = WebviewWindowBuilder::new(app, "page", WebviewUrl::CustomProtocol("try://localhost/".parse().unwrap()))
                .title("Omoio connection test")
                .data_directory(data.clone())
                .inner_size(760.0, 660.0);
            if options.driven {
                // Beside the test picture and never behind it, since a page
                // no one can see stops drawing. No one presses anything
                // either, which a page's sound otherwise waits for.
                let mut args = "--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection --autoplay-policy=no-user-gesture-required".to_string();
                if options.weak {
                    args += " --disable-accelerated-video-decode";
                }
                page = page.inner_size(560.0, 360.0).position(890.0, if options.name == "Bertram" { 520.0 } else { 20.0 }).always_on_top(true).focused(false).additional_browser_args(&args);
            }
            if options.aside {
                page = page.always_on_top(false).visible(false);
            } else if options.short {
                // A runner's screen has 1024 by 768.
                page = page.inner_size(1000.0, 640.0).position(0.0, 0.0);
            }
            let page = page.build()?;
            let app = app.handle().clone();
            if options.driven {
                let tell = tell.clone();
                std::thread::spawn(move || {
                    for line in std::io::stdin().lines().map_while(Result::ok) {
                        let body = serde_json::from_str(&line).unwrap();
                        let _ = tell.send(Told::Page("driver".into(), body));
                    }
                    // Whoever drove it has ended.
                    let _ = tell.send(Told::Page("end".into(), Value::Null));
                });
            }
            std::thread::spawn(move || {
                Play::new(page, options, tell).go_on(&told);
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

/// Where the picture and sound go. They go on while a connection is made
/// anew, so the new one has a picture at once.
#[derive(Default)]
struct Sent {
    peer: Mutex<Option<Arc<Peer>>>,
    /// How old each picture was once it was encoded, in ms.
    encoded: Mutex<Vec<f64>>,
}

impl Sent {
    fn peer(&self) -> Option<Arc<Peer>> {
        self.peer.lock().unwrap().clone()
    }
}

impl Out for Sent {
    fn video(&self, frame: Encoded) {
        self.encoded.lock().unwrap().push((now_us() as f64 - frame.at_us as f64) / 1000.0);
        if let Some(peer) = self.peer() {
            peer.video(frame);
        }
    }

    fn sound(&self, opus: &[u8], at_us: u64) {
        if let Some(peer) = self.peer() {
            peer.sound(opus, at_us);
        }
    }

    fn wants_whole(&self) -> bool {
        self.peer().is_some_and(|peer| peer.wants_whole())
    }

    fn view(&self, view: View) {
        if let Some(peer) = self.peer() {
            peer.view(view);
        }
    }
}

/// The friend's pad as the test picture has it.
struct Pad {
    number: Option<u32>,
    heard: Instant,
    rests: bool,
    pressed: Vec<u8>,
}

const AT_REST: [u8; 16] = [1, 1, 0, 0, 0, 0, 0, 0, 128, 128, 128, 128, 0, 0, 0, 0];

/// This side's way to the other, once codes are being passed.
struct Opened {
    path: Path,
    line: Arc<Line>,
    router: Router,
    at: Vec<SocketAddr>,
}

struct Inviting {
    way: Opened,
    keys: Keys,
    invite: Invite,
    made: Instant,
}

struct Host {
    path: Arc<Path>,
    line: Arc<Line>,
    keys: Keys,
    friend: Fingerprint,
    name: String,
    /// What is said if the two never reach each other.
    no_way: String,
    let_in: f64,
    rate: Rate,
    setting: Arc<Mutex<Setting>>,
    sent: Arc<Sent>,
    epoch: u16,
    /// Connections that came to be, and tries since the last.
    connected: u32,
    tries: Tries,
    up: bool,
    down: Option<Instant>,
    pad: Pad,
    figures: u32,
    running: Vec<Running>,
    /// Last, so its picture is still there until nothing captures it.
    game: Game,
}

struct Visitor {
    path: Arc<Path>,
    line: Arc<Line>,
    port: u16,
    host: Fingerprint,
    name: String,
    /// What is said if the two never reach each other.
    no_way: String,
    epoch: u16,
    replied: Instant,
    connected: bool,
    down: Option<Instant>,
}

enum Stage {
    Idle,
    Invited(Inviting),
    Asked(Inviting, Reply),
    Hosting(Host),
    Read(Invite),
    Visiting(Visitor),
}

/// One player's side.
struct Play {
    page: WebviewWindow,
    options: Options,
    tell: Sender<Told>,
    name: Name,
    mine: Option<Fingerprint>,
    stage: Stage,
    session: u32,
    line: String,
    cut_until: Option<Instant>,
    waits: u64,
    /// For `pair`: when each pad came, by number, and each change of rate.
    pads: Vec<(u32, f64)>,
    rates: Vec<(f64, u32, Setting, rate::Line)>,
    events: Vec<(f64, String)>,
}

impl Play {
    fn new(page: WebviewWindow, options: Options, tell: Sender<Told>) -> Play {
        let name = if options.driven { options.name.clone() } else { std::env::var("USERNAME").unwrap_or_default() };
        let line = options.line.clone();
        Play { page, options, tell, name: Name::clean(&name), mine: None, stage: Stage::Idle, session: 0, line, cut_until: None, waits: 0, pads: Vec::new(), rates: Vec::new(), events: Vec::new() }
    }

    fn go_on(mut self, told: &Receiver<Told>) {
        loop {
            match told.recv_timeout(Duration::from_millis(5)) {
                Ok(Told::Page(what, _)) if what == "end" => break,
                Ok(Told::Page(what, body)) => self.page_says(&what, &body),
                Ok(Told::Heard(session, heard)) if session == self.session => self.heard(heard),
                Ok(Told::Said(session, epoch, said)) if session == self.session => self.said(epoch, said),
                Ok(Told::Started(session, picture, sound)) if session == self.session => self.started(picture, sound),
                Ok(_) | Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => break,
            }
            self.look();
        }
        self.leave();
    }

    fn call(&self, what: &str, with: Value) {
        let _ = self.page.eval(format!("{what}({with})"));
    }

    fn note(&mut self, what: impl Into<String>) {
        self.events.push((now_ms(), what.into()));
    }

    /// Shows a step: its words, its buttons as (what they do, what they say),
    /// and what else belongs to it.
    fn show(&self, step: &str, text: &str, buttons: &[(&str, &str)], more: Value) {
        let mut state = json!({ "step": step, "text": text, "buttons": buttons });
        if let (Some(state), Value::Object(more)) = (state.as_object_mut(), more) {
            state.extend(more);
        }
        if self.options.driven {
            println!("{}", json!({ "shown": state }));
        }
        self.call("show", state);
    }

    fn idle(&mut self, text: &str) {
        self.leave();
        let text = if text.is_empty() { "Two PCs and a test picture. One of you invites, the other joins. You will see each other's internet address, so do this only with someone you know." } else { text };
        self.show("idle", text, &[("elsewhere", "Somewhere else"), ("home", "In this home")], json!({ "name": self.name.as_str(), "paste": "Paste an invite here" }));
    }

    /// Ends whatever goes on.
    fn leave(&mut self) {
        self.session += 1;
        self.cut_until = None;
        match std::mem::replace(&mut self.stage, Stage::Idle) {
            Stage::Hosting(mut host) => {
                host.running.clear();
                *host.sent.peer.lock().unwrap() = None;
                host.path.bye();
            }
            Stage::Visiting(visitor) => {
                visitor.path.bye();
                self.call("close", Value::Null);
            }
            _ => {}
        }
    }

    fn open(&self, place: Place) -> Result<Opened, String> {
        let way = line_named(&self.line);
        let mut line = None;
        let (path, found, heard) = Path::open_over(place, |wire| {
            let (made, end) = Line::over(wire, way, now_us);
            line = Some(made);
            end
        })?;
        if found.at.is_empty() {
            return Err("This network didn't say what this PC's address is. Try another network.".into());
        }
        let (tell, session) = (self.tell.clone(), self.session);
        std::thread::spawn(move || heard.iter().try_for_each(|heard| tell.send(Told::Heard(session, heard))));
        Ok(Opened { path, line: line.unwrap(), router: found.router, at: found.at })
    }

    fn page_says(&mut self, what: &str, body: &Value) {
        let text = |name: &str| body[name].as_str().unwrap_or_default().to_string();
        match what {
            "log" => {
                if self.options.driven {
                    println!("{}", json!({ "log": body["line"] }));
                }
            }
            "fingerprint" => {
                let bytes: Option<Vec<u8>> = text("hex").split(':').map(|byte| u8::from_str_radix(byte, 16).ok()).collect();
                self.mine = bytes.and_then(|bytes| bytes.try_into().ok()).map(|print| self.own(Fingerprint(print)));
                self.call("lines", json!(LINES));
                self.idle("");
            }
            "measured" => println!("{}", json!({ "measured": body })),
            "driver" => self.drive(body),
            "answer" => {
                if let Stage::Visiting(visitor) = &self.stage {
                    visitor.path.setup(body["epoch"].as_u64().unwrap_or(0) as u16, &text("ufrag"), &text("pass"));
                }
            }
            "state" => self.page_is(&text("state"), &text("dtls")),
            "do" => {
                let name = text("name");
                if !name.is_empty() {
                    self.name = Name::clean(&name);
                }
                self.press(&text("what"), &text("text"));
            }
            _ => {}
        }
    }

    /// The fingerprint that goes in a code, which `wrong` makes another's.
    fn own(&self, print: Fingerprint) -> Fingerprint {
        let mut print = print;
        if self.options.wrong {
            print.0[7] ^= 1;
        }
        print
    }

    /// Something `pair` asks for.
    fn drive(&mut self, body: &Value) {
        if let Some(what) = body["press"].as_str() {
            self.call("press", json!(what));
        } else if let Some(text) = body["paste"].as_str() {
            self.call("paste", json!(text));
        } else if let Some(seconds) = body["measure"].as_f64() {
            self.call("measure", json!(seconds));
        } else if body["watch"].is_boolean() {
            self.call("watch", Value::Null);
        } else if let Some(on) = body["hold"].as_bool() {
            self.call("hold", json!(on));
        } else if let Some(name) = body["line"].as_str() {
            self.set_line(name);
        } else if body["seen"].is_boolean() {
            let host = match &self.stage {
                Stage::Hosting(host) => json!({
                    "encoded": std::mem::take(&mut *host.sent.encoded.lock().unwrap()),
                    "connected": host.connected, "letIn": host.let_in, "figures": host.figures,
                    "first": host.line.first.load(Relaxed) as f64 / 1000.0,
                }),
                Stage::Visiting(visitor) => json!({ "first": visitor.line.first.load(Relaxed) as f64 / 1000.0 }),
                _ => json!({}),
            };
            println!("{}", json!({ "seen": { "now": now_ms(), "side": host, "pads": std::mem::take(&mut self.pads), "rates": std::mem::take(&mut self.rates).iter().map(|(at, kbps, setting, line)| json!([at, kbps, setting.video_kbps, setting.k, setting.height, line.lost, line.mended, line.delay_up_us, line.kbps])).collect::<Vec<_>>(), "events": std::mem::take(&mut self.events) } }));
        }
    }

    fn set_line(&mut self, name: &str) {
        let line = match &self.stage {
            Stage::Hosting(host) => &host.line,
            Stage::Visiting(visitor) => &visitor.line,
            _ => return self.line = name.into(),
        };
        line.change(line_named(name));
        if name != "cut" {
            self.line = name.into();
        }
        self.note(format!("line {name}"));
    }

    fn press(&mut self, what: &str, text: &str) {
        match (what, std::mem::replace(&mut self.stage, Stage::Idle)) {
            ("home" | "elsewhere", Stage::Idle) => {
                self.show("busy", "Finding this PC's address", &[], json!({}));
                let place = if what == "home" { Place::Home } else { Place::Elsewhere };
                match self.invite(place) {
                    Ok(inviting) => {
                        self.stage = Stage::Invited(inviting);
                        self.invited("Send this invite to your friend in a private chat, then paste the reply you get. It works once, for ten minutes.");
                    }
                    Err(why) => self.idle(&why),
                }
            }
            ("paste", Stage::Idle) => match code::read_invite(text) {
                Ok(invite) => {
                    let words = format!("{} invites you to {}. You will see each other's internet address.", invite.name.as_str(), invite.title);
                    self.stage = Stage::Read(invite);
                    self.show("read", &words, &[("reply", "Make a reply"), ("back", "Not now")], json!({}));
                }
                Err(Unreadable::OtherKind) => self.idle("That is a reply, and there is no open invite it belongs to. An invite works once. Make a new one for each person."),
                Err(why) => self.idle(unreadable(why, "invite")),
            },
            ("paste", Stage::Invited(inviting)) => {
                if inviting.made.elapsed() > self.lasts() {
                    return self.idle("That invite is more than ten minutes old, so it no longer works. Make a new one.");
                }
                match code::read_reply(text, &inviting.invite.secret) {
                    Ok(reply) => {
                        let words = format!("{} wants to join.", reply.name.as_str());
                        let let_in = format!("Let {} in", reply.name.as_str());
                        self.stage = Stage::Asked(inviting, reply);
                        self.show("asked", &words, &[("let-in", &let_in), ("back", "Turn away")], json!({}));
                    }
                    Err(why) => {
                        self.stage = Stage::Invited(inviting);
                        self.invited(unreadable(why, "reply"));
                    }
                }
            }
            ("let-in", Stage::Asked(inviting, reply)) => self.let_in(inviting, reply),
            ("reply", Stage::Read(invite)) => {
                self.show("busy", "Finding this PC's address", &[], json!({}));
                match self.reply(invite) {
                    Ok((visitor, reply)) => {
                        let words = format!("Send this reply to {}, and leave this open. The picture comes by itself.", visitor.name);
                        self.stage = Stage::Visiting(visitor);
                        self.show("waiting", &words, &[("copy", "Copy reply"), ("back", "Leave")], json!({ "code": reply }));
                    }
                    Err(why) => self.idle(&why),
                }
            }
            ("back", stage) => {
                self.stage = stage;
                self.idle("");
            }
            ("cut", Stage::Hosting(host)) => {
                host.line.change(line_named("cut"));
                self.stage = Stage::Hosting(host);
                self.cut_until = Some(Instant::now() + Duration::from_secs(20));
                self.note("line cut");
            }
            ("paste", stage @ Stage::Hosting(_)) => {
                self.stage = stage;
                self.hosting("That invite has been used. Make a new one for each person.");
            }
            (line, stage) => {
                self.stage = stage;
                if LINES.iter().any(|(name, _)| *name == line) {
                    self.set_line(line);
                }
            }
        }
    }

    fn lasts(&self) -> Duration {
        self.options.lasts.map_or(INVITE_LASTS, Duration::from_secs)
    }

    fn invited(&self, text: &str) {
        if let Stage::Invited(inviting) = &self.stage {
            self.show("invited", text, &[("copy", "Copy invite"), ("back", "Cancel")], json!({ "code": code::write_invite(&inviting.invite), "paste": "Paste the reply here" }));
        }
    }

    fn invite(&self, place: Place) -> Result<Inviting, String> {
        let way = self.open(place)?;
        let keys = Keys::new()?;
        let key = self.own(keys.fingerprint());
        let invite = Invite { place, router: way.router, secret: code::secret()?, key, console: Console::WiiU, title: "a test picture".into(), name: self.name.clone(), at: way.at.clone() };
        Ok(Inviting { way, keys, invite, made: Instant::now() })
    }

    fn reply(&self, invite: Invite) -> Result<(Visitor, String), String> {
        let mine = self.mine.ok_or("The page has no certificate yet. Try again.")?;
        let way = self.open(invite.place)?;
        way.path.reach(packet::key(&invite.secret, &invite.key, &mine), Side::Friend, &invite.at);
        let why = NoWay::why(invite.place, (way.router, &way.at), (invite.router, &invite.at));
        let no_way = why.words_to_friend(invite.name.as_str());
        let reply = code::write_reply(&Reply { router: way.router, key: mine, name: self.name.clone(), at: way.at }, &invite.secret);
        let path = Arc::new(way.path);
        let port = relay::start(path.clone())?;
        let name = invite.name.as_str().to_string();
        Ok((Visitor { path, line: way.line, port, host: invite.key, name, no_way, epoch: 0, replied: Instant::now(), connected: false, down: None }, reply))
    }

    fn let_in(&mut self, inviting: Inviting, reply: Reply) {
        let Inviting { way, keys, invite, .. } = inviting;
        let let_in = now_ms();
        way.path.reach(packet::key(&invite.secret, &invite.key, &reply.key), Side::Host, &reply.at);
        // A quiet beep while no one is there to hear it.
        let game = Game::start(
            if self.options.driven { 0.01 } else { 0.1 },
            if self.options.beeps_often { 100_000 } else { 1_000_000 },
            self.options.aside,
        );
        // Any line but this home's own is one between two homes.
        let place = if self.options.driven { Place::Elsewhere } else { invite.place };
        let rate = Rate::new(place);
        way.path.pace(rate.total_kbps());
        let setting = Arc::new(Mutex::new(rate.setting()));
        let sent = Arc::new(Sent::default());
        let (tell, session, soft) = (self.tell.clone(), self.session, self.options.soft);
        let (window, pid, sets, out) = (game.window, game.child.id(), setting.clone(), sent.clone());
        std::thread::spawn(move || {
            let picture = picture_by(encoders(soft), window, pid, sets, out.clone());
            let _ = tell.send(Told::Started(session, picture, sound(pid, out, || ())));
        });
        let name = reply.name.as_str().to_string();
        let why = NoWay::why(invite.place, (invite.router, &invite.at), (reply.router, &reply.at));
        let mut no_way = why.words(&name);
        if invite.place == Place::Elsewhere && why != NoWay::SameNetwork {
            no_way += " If you both use the same VPN, such as Tailscale, choose In this home.";
        }
        let pad = Pad { number: None, heard: Instant::now(), rests: true, pressed: Vec::new() };
        self.stage = Stage::Hosting(Host { path: Arc::new(way.path), line: way.line, keys, friend: reply.key, name: name.clone(), no_way, let_in, rate, setting, sent, epoch: 0, connected: 0, tries: Tries::default(), up: false, down: None, pad, figures: 0, running: Vec::new(), game });
        self.hosting(&format!("Connecting to {name}"));
    }

    fn hosting(&self, text: &str) {
        if let Stage::Hosting(host) = &self.stage {
            let remove = format!("Remove {}", host.name);
            self.show("hosting", text, &[("cut", "Cut the line for 20 s"), ("back", &remove)], json!({ "line": self.line }));
        }
    }

    fn started(&mut self, picture: Result<Running, Trouble>, sound: Result<Running, Trouble>) {
        let Stage::Hosting(host) = &mut self.stage else { return };
        let mut trouble = Vec::new();
        for one in [picture, sound] {
            match one {
                Ok(running) => host.running.push(running),
                Err(why) => trouble.push(why.says()),
            }
        }
        if !trouble.is_empty() {
            self.hosting(&trouble.join(" "));
        }
        self.note("captured");
    }

    fn heard(&mut self, heard: Heard) {
        match (&mut self.stage, heard) {
            (Stage::Hosting(host), Heard::Up { .. }) => {
                host.up = true;
                // It is said to be gone three seconds after it is.
                let long = host.down.take().is_some_and(|down| down.elapsed() + Duration::from_secs(3) > ANEW);
                if long || host.sent.peer().is_none() {
                    self.connect();
                } else {
                    self.playing();
                }
                self.note("way open");
            }
            (Stage::Hosting(host), Heard::Setup { epoch, ufrag, pass }) if epoch == host.epoch => {
                let _ = host.sent.peer().map(|peer| peer.meet(&ufrag, &pass));
            }
            (Stage::Hosting(host), Heard::Line(line)) => {
                let new = host.rate.hear(line, now_us() / 1000);
                *host.setting.lock().unwrap() = new;
                host.path.pace(host.rate.total_kbps());
                if self.options.driven {
                    self.rates.push((now_ms(), host.rate.total_kbps(), new, line));
                }
            }
            (Stage::Visiting(visitor), Heard::Setup { epoch, ufrag, pass }) if epoch != visitor.epoch => {
                visitor.epoch = epoch;
                let print: Vec<_> = visitor.host.0.iter().map(|byte| format!("{byte:02X}")).collect();
                let with = json!({ "port": visitor.port, "epoch": epoch, "ufrag": ufrag, "pass": pass, "fingerprint": print.join(":"), "name": self.name.as_str() });
                self.call("open", with);
                self.note(format!("connection {epoch}"));
            }
            (Stage::Visiting(visitor), Heard::Up { .. }) => {
                visitor.down = None;
                if visitor.connected {
                    self.watching();
                }
                self.note("way open");
            }
            (Stage::Hosting(Host { down, up, .. }), Heard::Down) => {
                (*down, *up) = (Some(Instant::now()), false);
                self.note("way gone");
            }
            (Stage::Visiting(Visitor { down, .. }), Heard::Down) => {
                *down = Some(Instant::now());
                self.note("way gone");
            }
            (Stage::Hosting(host), Heard::Bye) => {
                let words = format!("{} left.", host.name);
                self.idle(&words);
            }
            (Stage::Visiting(visitor), Heard::Bye) => {
                let words = format!("{} ended it.", visitor.name);
                self.idle(&words);
            }
            _ => {}
        }
    }

    /// Makes a connection, or one more, over a path that is open.
    fn connect(&mut self) {
        let Stage::Hosting(host) = &mut self.stage else { return };
        if !host.tries.another(Instant::now()) {
            let words = match host.connected {
                0 => format!("The PC that answered isn't {}'s by the reply, so nothing was sent to it. Make a new invite.", host.name),
                _ => format!("The connection to {} broke off again and again. Make a new invite.", host.name),
            };
            return self.idle(&words);
        }
        host.epoch += 1;
        *host.sent.peer.lock().unwrap() = None;
        match Peer::start(host.path.clone(), &host.keys, &host.friend, host.epoch) {
            Ok((peer, said)) => {
                let peer = Arc::new(peer);
                let takes = Arc::downgrade(&peer);
                host.path.hand_to(move |packet| {
                    if let Some(peer) = takes.upgrade() {
                        peer.take(packet);
                    }
                });
                *host.sent.peer.lock().unwrap() = Some(peer);
                let (tell, session, epoch) = (self.tell.clone(), self.session, host.epoch);
                std::thread::spawn(move || said.iter().try_for_each(|said| tell.send(Told::Said(session, epoch, said))));
            }
            Err(why) => self.idle(&why),
        }
    }

    fn said(&mut self, epoch: u16, said: Said) {
        let Stage::Hosting(host) = &mut self.stage else { return };
        if epoch != host.epoch {
            return;
        }
        match said {
            Said::Connected => {
                host.connected += 1;
                host.tries.connected(Instant::now());
                self.playing();
                self.note(format!("connected {epoch}"));
            }
            Said::Pad(bytes) => self.pad(&bytes),
            Said::Ctl(text) => self.word(&text),
            Said::View(View::Ended(_)) => self.idle("The test picture was closed."),
            Said::View(View::Slow) => self.hosting("Your graphics card can't encode video, so the picture goes at 30 a second."),
            Said::View(_) => {}
            Said::CutOff(why) => {
                let words = format!("{}'s PC sent more than Omoio does, so the session was ended.", host.name);
                self.note(format!("cut off: {why}"));
                self.idle(&words);
            }
            Said::Closed(why) => {
                *host.sent.peer.lock().unwrap() = None;
                let up = host.up;
                self.note(format!("closed: {why}"));
                if up {
                    self.connect();
                }
            }
        }
    }

    fn playing(&self) {
        if let Stage::Hosting(host) = &self.stage {
            self.hosting(&format!("{} is playing as player 2.", host.name));
        }
    }

    fn pad(&mut self, bytes: &[u8]) {
        let Stage::Hosting(host) = &mut self.stage else { return };
        let Ok(bytes) = <[u8; 16]>::try_from(bytes) else { return };
        let number = u32::from_le_bytes([bytes[2], bytes[3], bytes[4], bytes[5]]);
        if bytes[0] != 1 || bytes[14..] != [0, 0] || host.pad.number.is_some_and(|last| number <= last) {
            return;
        }
        (host.pad.number, host.pad.heard, host.pad.rests) = (Some(number), Instant::now(), false);
        let _ = host.game.pad.write_all(&bytes);
        if self.options.driven {
            self.pads.push((number, now_ms()));
        }
        self.light(&bytes);
    }

    /// Shows what of the friend's pad is pressed, when that changed.
    fn light(&mut self, bytes: &[u8; 16]) {
        let Stage::Hosting(host) = &mut self.stage else { return };
        if host.pad.pressed != bytes[6..14] {
            host.pad.pressed = bytes[6..14].to_vec();
            let pressed = json!(host.pad.pressed);
            self.call("light", pressed);
        }
    }

    /// The words of the figures' channel. A figure stays in memory and goes
    /// back as the game would have written it, which is unchanged.
    fn word(&mut self, text: &str) {
        let Stage::Hosting(host) = &mut self.stage else { return };
        let Some(peer) = host.sent.peer() else { return };
        let say = |word: FromHost| {
            let _ = serde_json::to_string(&word).map(|text| peer.say(&text));
        };
        match words::from_friend(text) {
            Some(FromFriend::Hello { .. }) => {
                say(FromHost::Welcome { v: words::VERSION, pc: words::Bytes(Box::new([0; 16])), name: self.name.as_str().into(), console: Console::WiiU, title_id: String::new(), title: "Test picture".into() });
                say(FromHost::Plays { way: turns::Way::Two, figures: false });
                say(FromHost::Phase { now: Phase::Playing });
            }
            Some(FromFriend::Ping { n, at }) => say(FromHost::Pong { n, at, host_at: now_us() }),
            Some(FromFriend::Put { ask, trip, figure }) => {
                host.figures += 1;
                let version = host.figures;
                say(FromHost::Done { ask, slot: 1 });
                say(FromHost::Portal { slots: vec![Slot { slot: 1, owner: Owner::Friend, id: 0, variant: 0, name: "Test figure".into() }] });
                say(FromHost::Version { trip, version, last: false, figure });
            }
            Some(FromFriend::Off { .. }) => say(FromHost::Portal { slots: Vec::new() }),
            Some(FromFriend::Make { ask, .. }) => say(FromHost::No { ask, why: Why::Failed }),
            Some(FromFriend::Bye {}) => self.idle("Your friend left."),
            _ => {}
        }
    }

    fn page_is(&mut self, state: &str, dtls: &str) {
        self.note(format!("page {state}"));
        let Stage::Visiting(visitor) = &mut self.stage else { return };
        match state {
            "connected" => {
                visitor.connected = true;
                self.watching();
            }
            // The certificate the host showed isn't the one in the invite.
            "failed" if dtls == "failed" && !visitor.connected => {
                let words = format!("The PC that answered isn't {}'s by the invite, so nothing was sent to it. Ask for a new invite.", visitor.name);
                self.idle(&words);
            }
            _ => {}
        }
    }

    fn watching(&self) {
        if let Stage::Visiting(visitor) = &self.stage {
            self.show("watching", &format!("Playing with {}", visitor.name), &[("figure", "Send a test figure"), ("back", "Leave")], json!({}));
        }
    }

    /// What time alone changes.
    fn look(&mut self) {
        if self.cut_until.is_some_and(|until| Instant::now() >= until) {
            self.cut_until = None;
            self.set_line(&self.line.clone());
        }
        let mut rested = false;
        let (name, down) = match &mut self.stage {
            Stage::Hosting(host) => {
                if !host.pad.rests && host.pad.heard.elapsed() >= SILENCE {
                    host.pad.rests = true;
                    rested = true;
                    let _ = host.game.pad.write_all(&AT_REST);
                }
                if host.connected == 0 && now_ms() - host.let_in > GIVE_UP.as_secs_f64() * 1000.0 {
                    let words = host.no_way.clone();
                    return self.idle(&words);
                }
                (host.name.clone(), host.down)
            }
            Stage::Visiting(visitor) => {
                // As in src/coop/friend.rs, a little longer than the host.
                if self.options.short && !visitor.connected && visitor.replied.elapsed() > GIVE_UP + Duration::from_secs(5) {
                    let words = visitor.no_way.clone();
                    return self.idle(&words);
                }
                if !visitor.connected && visitor.epoch == 0 && visitor.replied.elapsed() > INVITE_LASTS + GIVE_UP {
                    let words = format!("{} didn't use your reply in time. Ask for a new invite.", visitor.name);
                    return self.idle(&words);
                }
                (visitor.name.clone(), visitor.down)
            }
            _ => return,
        };
        if rested {
            self.note("pad at rest");
            self.light(&AT_REST);
        }
        let Some(down) = down else { return self.waits = 0 };
        let left = WAITS.saturating_sub(down.elapsed()).as_secs();
        if left == 0 {
            return self.idle(&format!("{name} has been gone for a minute. Make a new invite to go on."));
        }
        if left != self.waits {
            self.waits = left;
            let words = format!("Waiting for {name}, {left} s");
            if matches!(self.stage, Stage::Hosting(_)) {
                self.hosting(&words);
            } else {
                self.show("away", &words, &[("back", "Leave")], json!({}));
            }
        }
    }
}

fn encoders(soft: bool) -> impl FnOnce() -> Vec<Maker> + Send {
    move || makers().into_iter().filter(|maker| !soft || !maker.card).collect()
}

/// What the player is told of a pasted text that can't be used.
fn unreadable(why: Unreadable, wanted: &str) -> &'static str {
    match why {
        Unreadable::NotACode | Unreadable::OtherKind if wanted == "invite" => "There is no invite in that text. Copy the whole message your friend sent.",
        Unreadable::NotACode => "There is no reply in that text. Copy the whole message your friend sent.",
        Unreadable::OtherKind => "That is an invite, not the reply to yours. Paste what your friend sent back.",
        Unreadable::Broken => "Part of that code is missing or changed. Copy it again, all of it.",
        Unreadable::NewerOmoio => "That code is from a newer version than this one.",
        Unreadable::OlderOmoio => "That code is from an older version than this one.",
        Unreadable::WrongInvite => "That reply is to another invite. Ask for one to the invite you see here.",
        Unreadable::NoAddress => "That code has no address in it. Your friend's network may block direct play.",
    }
}
