//! Both PCs as Omoio plays them against the server in meet/, which each test
//! starts for itself on this PC only. Needs Node and the server's packages:
//! `cargo test --lib real:: -- --ignored --nocapture`, which also prints what
//! was measured.
//!
//! Between a PC and the server is a `Line`, which can be cut, go silent or be
//! slow, and in one test a `Liar`, which changes what the server says.

use super::*;
use crate::core::coop::stopped::NotOn;
use std::io::{BufRead, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::AtomicU32;

const MINUTE: Duration = Duration::from_secs(60);

/// The server in meet/, as its own process.
struct Real {
    child: Child,
    address: String,
    /// The file with the certificate, which it clears away itself unless it
    /// is killed.
    authority: std::path::PathBuf,
    certificate: reqwest::Certificate,
}

impl Real {
    fn new() -> Real {
        Real::with(serde_json::json!({}))
    }

    /// With the way to look at its costs, and its clock `faster` times too
    /// fast. At 20 its 8 minutes are 24 seconds and its 10 are 30, and each
    /// wait it holds is still longer than Omoio's rest between two.
    fn measured(faster: u32) -> Real {
        Real::with(serde_json::json!({ "main": "test/worker/measured.js", "vars": { "FASTER": faster.to_string() } }))
    }

    fn with(options: serde_json::Value) -> Real {
        let mut node = Command::new("node");
        // A group of its own, so that workerd can be ended with it.
        #[cfg(target_os = "linux")]
        std::os::unix::process::CommandExt::process_group(&mut node, 0);
        let mut child = node
            .args(["test/local.mjs", &options.to_string()])
            .current_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/../meet"))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let mut line = String::new();
        std::io::BufReader::new(child.stdout.take().unwrap()).read_line(&mut line).unwrap();
        let said: serde_json::Value = serde_json::from_str(&line).unwrap();
        let address = said["address"].as_str().unwrap().to_string();
        assert!(address.starts_with("https://127.0.0.1:"), "{address}");
        let authority = std::path::PathBuf::from(said["authority"].as_str().unwrap());
        let certificate = reqwest::Certificate::from_pem(&std::fs::read(&authority).unwrap()).unwrap();
        Real { child, address, authority, certificate }
    }

    /// What a PC of its own, with an internet address nobody else has, uses.
    /// Cloudflare puts that address in the header. Here the test does.
    fn builder(&self) -> reqwest::ClientBuilder {
        static NEXT: AtomicU32 = AtomicU32::new(1);
        let from = std::net::Ipv4Addr::from(0xc612_0000 + NEXT.fetch_add(1, Ordering::Relaxed));
        let headers = [("CF-Connecting-IP".parse().unwrap(), from.to_string().parse().unwrap())];
        reqwest::Client::builder().tls_certs_only([self.certificate.clone()]).default_headers(headers.into_iter().collect())
    }

    fn server(&self, times: Times) -> Server {
        Server::new(&self.address, self.builder(), times).unwrap()
    }

    fn port(&self) -> u16 {
        port_in(&self.address)
    }

    /// What it has cost so far, from a server made with `measured`.
    fn cost(&self) -> serde_json::Value {
        let client = self.builder().build().unwrap();
        block_on(async { client.get(&self.address).send().await.unwrap().json().await.unwrap() })
    }

    /// Gone from one moment to the next, workerd and all.
    fn kill(&mut self) {
        #[cfg(windows)]
        {
            let done = Command::new("taskkill").args(["/T", "/F", "/PID", &self.child.id().to_string()]).output().unwrap();
            assert!(done.status.success());
        }
        // SAFETY: only numbers; the group is this child's own.
        #[cfg(target_os = "linux")]
        assert_eq!(unsafe { libc::kill(-(self.child.id() as i32), libc::SIGKILL) }, 0);
        self.child.wait().unwrap();
        std::fs::remove_dir_all(self.authority.parent().unwrap()).unwrap();
    }
}

impl Drop for Real {
    fn drop(&mut self) {
        // It stops when its input closes.
        drop(self.child.stdin.take());
        let _ = self.child.wait();
    }
}

fn port_in(address: &str) -> u16 {
    address.trim_end_matches("/meet").rsplit(':').next().unwrap().parse().unwrap()
}

#[derive(Clone, Copy, PartialEq)]
enum State {
    Good,
    /// Every connection is closed and no new one is taken.
    Cut,
    /// Nothing goes through either way, and nobody is told.
    Silent,
}

/// One PC's way to the server.
#[derive(Clone)]
struct Line(Arc<Mutex<Wire>>);

struct Wire {
    port: u16,
    to: u16,
    state: State,
    delay: Duration,
    open: Vec<TcpStream>,
}

impl Line {
    fn new(to: &Real) -> Line {
        Line::slow(to, Duration::ZERO)
    }

    /// `delay` is how long it takes one way.
    fn slow(to: &Real, delay: Duration) -> Line {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let line = Line(Arc::new(Mutex::new(Wire { port, to: to.port(), state: State::Good, delay, open: Vec::new() })));
        let own = line.clone();
        std::thread::spawn(move || {
            for near in listener.incoming() {
                own.carry(near.unwrap());
            }
        });
        line
    }

    fn carry(&self, near: TcpStream) {
        let mut wire = self.0.lock().unwrap();
        if wire.state == State::Cut {
            return;
        }
        let Ok(far) = TcpStream::connect(("127.0.0.1", wire.to)) else { return };
        for (from, to) in [(&near, &far), (&far, &near)] {
            from.set_nodelay(true).unwrap();
            wire.open.push(from.try_clone().unwrap());
            let (line, mut from, mut to) = (self.clone(), from.try_clone().unwrap(), to.try_clone().unwrap());
            let (put, take) = mpsc::channel::<(Instant, Vec<u8>)>();
            let delay = wire.delay;
            std::thread::spawn(move || {
                let mut bytes = [0; 4096];
                while let Ok(length @ 1..) = from.read(&mut bytes) {
                    if line.is(State::Good) && put.send((Instant::now() + delay, bytes[..length].to_vec())).is_err() {
                        return;
                    }
                }
                // A line that is silent doesn't tell that one end is gone.
                while line.is(State::Silent) {
                    std::thread::sleep(Duration::from_millis(100));
                }
            });
            std::thread::spawn(move || {
                for (at, bytes) in take {
                    std::thread::sleep(at.saturating_duration_since(Instant::now()));
                    if to.write_all(&bytes).is_err() {
                        break;
                    }
                }
                let _ = to.shutdown(std::net::Shutdown::Both);
            });
        }
    }

    fn is(&self, state: State) -> bool {
        self.0.lock().unwrap().state == state
    }

    fn turn(&self, state: State) {
        let mut wire = self.0.lock().unwrap();
        wire.state = state;
        if state == State::Cut {
            for stream in wire.open.drain(..) {
                let _ = stream.shutdown(std::net::Shutdown::Both);
            }
        }
    }

    /// Whoever is on the line is cut off, and gets another server when they
    /// try again.
    fn leads_to(&self, port: u16) {
        self.turn(State::Cut);
        let mut wire = self.0.lock().unwrap();
        wire.to = port;
        wire.state = State::Good;
    }

    /// The client of the PC on this line. It trusts the servers in `trusted`.
    fn server(&self, at: &Real, trusted: &[reqwest::Certificate], times: Times) -> Server {
        let builder = at.builder().tls_certs_only(trusted.iter().chain([&at.certificate]).cloned());
        Server::new(&format!("https://127.0.0.1:{}/meet", self.0.lock().unwrap().port), builder, times).unwrap()
    }
}

/// Lets the friend in and goes all the way. What each side has then, and when.
fn finish(hosting: Hosting, joining: Joining, invite: Invite, reply: Reply) -> (Reply, Invite, Duration) {
    let started = Instant::now();
    hosting.press(Press::LetIn);
    let (approved, mut presses) = hosting.done.join().unwrap();
    let approved = approved.unwrap_or_else(|why| panic!("{}", why.words()));
    let replied = std::thread::spawn(move || block_on(approved.invite(&invite, &mut presses)));
    let let_in = joining.done.join().unwrap().unwrap_or_else(|why| panic!("{why:?}"));
    let got = let_in.invite.clone();
    let_in.reply(&reply).unwrap();
    let replied = replied.join().unwrap().unwrap_or_else(|why| panic!("{}", why.words()));
    (replied, got, started.elapsed())
}

/// Both PCs up to the question on the host's screen.
fn asked(host: Server, friend: Server) -> (Hosting, Joining) {
    let hosting = Hosting::new(host);
    let joining = Joining::new(friend, &hosting.code().0, MIA);
    assert_eq!(hosting.asked().as_str(), MIA);
    soon(&joining.waiting);
    // Until both are waiting at the server, which is what the tests end.
    std::thread::sleep(Duration::from_millis(200));
    (hosting, joining)
}

/// The words on a screen, and how long they took to come. A panic, or
/// nothing after `within`, fails.
fn after<T: Send + 'static>(what: &str, within: Duration, words: impl FnOnce() -> T + Send + 'static) -> (T, Duration) {
    let started = Instant::now();
    let (say, said) = mpsc::channel();
    std::thread::spawn(move || say.send(words()).unwrap());
    let words = said.recv_timeout(within).unwrap_or_else(|_| panic!("{what}: nothing after {within:?}"));
    (words, started.elapsed())
}

/// The invite and reply that short codes bring are the ones long codes do,
/// from the smallest there are to the largest.
#[test]
#[ignore = "starts the server in meet/ with Node"]
fn a_short_code_brings_what_the_long_codes_do() {
    let at = Real::measured(1);
    let many = |family: u8| -> Vec<std::net::SocketAddr> {
        (1..=8).map(|n| if family == 4 { format!("203.0.113.{n}:5200{n}") } else { format!("[2001:db8::{n}]:5200{n}") }.parse().unwrap()).collect()
    };
    let largest = Invite { title: "\u{00c5}".repeat(20), name: Name::clean(&"\u{00c5}".repeat(24)), at: many(6), ..invite() };
    let smallest = Invite { title: String::new(), name: Name::clean("A"), at: many(4)[..1].to_vec(), console: Console::Ps3, router: Router::Unknown, ..invite() };
    let long_reply = Reply { name: Name::clean(&"\u{00d8}".repeat(24)), at: many(6), ..reply() };
    let short_reply = Reply { name: Name::clean("B"), at: many(4)[..1].to_vec(), ..reply() };
    for (invite, reply) in [(invite(), reply()), (largest, long_reply), (smallest, short_reply)] {
        let hosting = Hosting::new(at.server(TIMES));
        let (code, _) = hosting.code();
        let joining = Joining::new(at.server(TIMES), &code, reply.name.as_str());
        assert!(hosting.asked() == reply.name, "the name on the host's screen");
        let (replied, invited, _) = finish(hosting, joining, invite.clone(), reply.clone());

        let long = code::read_invite(&code::write_invite(&invite)).unwrap_or_else(|_| panic!());
        assert!(invited == long && invited == invite);
        let long = code::read_reply(&code::write_reply(&reply, &invite.secret), &invite.secret).unwrap_or_else(|_| panic!());
        assert!(replied == long && replied == reply);
        // Used once, so it is gone.
        let again = Joining::new(at.server(TIMES), &code, MIA).stopped();
        assert_eq!(again, FriendStopped::NoSuchCode);
    }
    let cost = at.cost();
    assert_eq!((&cost["codes"], &cost["stores"]), (&0.into(), &0.into()), "{cost}");
}

#[test]
#[ignore = "starts the server in meet/ with Node"]
fn a_wrong_code_spoils_it_and_three_stop_it() {
    let at = Real::new();
    let hosting = Hosting::new(at.server(TIMES));
    let mut before = None;
    for nth in 0..3 {
        let (code, after) = hosting.code();
        assert!(after == before);
        before = Some(Spoiled::WrongCode);
        let right = Short::read(&code).unwrap_or_else(|_| panic!());
        let wrong = std::iter::repeat_with(|| Short::new(right.room).unwrap()).find(|wrong| *wrong != right).unwrap();
        assert_eq!(Joining::new(at.server(TIMES), &wrong.show(), MIA).stopped(), FriendStopped::WrongCode);
        // The right one is no use any more either.
        assert_eq!(Joining::new(at.server(TIMES), &code, MIA).stopped(), FriendStopped::NoSuchCode, "{nth}");
    }
    assert_eq!(hosting.stopped().words(), "Three codes were spoiled. Check who you gave them to, or use a long code.");

    // Not let in, and one who changes their mind.
    let (hosting, joining) = asked(at.server(TIMES), at.server(TIMES));
    hosting.press(Press::DontLetIn);
    assert_eq!(hosting.stopped().words(), "MarkerMia wasn't let in.");
    assert_eq!(joining.stopped(), FriendStopped::NotLetIn);
    let (hosting, joining) = asked(at.server(TIMES), at.server(TIMES));
    joining.press.try_send(Press::Closing).unwrap();
    joining.stopped();
    assert_eq!(hosting.stopped().words(), "MarkerMia left before you were connected.");
    let (hosting, joining) = asked(at.server(TIMES), at.server(TIMES));
    hosting.press(Press::Cancel);
    hosting.stopped();
    assert_eq!(joining.stopped(), FriendStopped::StoppedAnswering);
}

#[test]
#[ignore = "starts the server in meet/ with Node"]
fn one_of_eight_friends_at_once_gets_in() {
    let at = Real::new();
    for _ in 0..8 {
        let hosting = Hosting::new(at.server(TIMES));
        let (code, _) = hosting.code();
        let mut friends: Vec<Joining> = (0..8).map(|n| Joining::new(at.server(TIMES), &code, &format!("Friend {n}"))).collect();
        let name = hosting.asked();
        let first = friends.remove(name.as_str().trim_start_matches("Friend ").parse().unwrap());
        for other in friends {
            assert_eq!(other.stopped(), FriendStopped::NoSuchCode);
        }
        let (replied, invited, _) = finish(hosting, first, invite(), Reply { name: name.clone(), ..reply() });
        assert!(invited == invite() && replied.name == name);
    }
}

/// The server's own clock ends it here, 20 times too fast. Omoio's runs as
/// it should.
#[test]
#[ignore = "starts the server in meet/ with Node"]
fn a_code_runs_out_after_8_minutes_and_a_meeting_after_10() {
    let at = Real::measured(20);
    std::thread::scope(|all| {
        all.spawn(|| {
            let started = Instant::now();
            let hosting = Hosting::new(at.server(TIMES));
            let (code, _) = hosting.code();
            assert_eq!(hosting.stopped().words(), "The code ran out.");
            let minutes = started.elapsed().as_secs_f32() / 3.0;
            assert!((7.9..8.8).contains(&minutes), "{minutes}");
            assert_eq!(Joining::new(at.server(TIMES), &code, MIA).stopped(), FriendStopped::NoSuchCode);
        });
        all.spawn(|| {
            let started = Instant::now();
            let (hosting, joining) = asked(at.server(TIMES), at.server(TIMES));
            assert_eq!(hosting.stopped().words(), "MarkerMia waited, but the time ran out.");
            assert_eq!(joining.stopped().words(), "The code expired. Ask your friend for a new one.");
            let minutes = started.elapsed().as_secs_f32() / 3.0;
            assert!((9.9..10.8).contains(&minutes), "{minutes}");
        });
    });
    assert_eq!(at.cost()["codes"], 0);
}

/// Each side loses its connection at each point, once so that both ends
/// notice and once so that neither does.
#[test]
#[ignore = "starts the server in meet/ with Node"]
fn either_side_gone_midway_is_told_to_the_other() {
    let at = Real::measured(1);
    let at = &at;
    std::thread::scope(|all| {
        for (how, state) in [("cut", State::Cut), ("silent", State::Silent)] {
            // Before anyone came. The code is still good for a while, and then
            // it isn't.
            all.spawn(move || {
                let line = Line::new(at);
                let hosting = Hosting::new(line.server(at, &[], TIMES));
                let (code, _) = hosting.code();
                line.turn(state);
                let (words, took) = after("the host alone", 2 * MINUTE, move || hosting.stopped().words());
                println!("{how}: a host with a code shown: {words:?} after {took:.1?}");
                assert_eq!(words, LOST);
                let late = at.server(TIMES);
                let (stopped, took) = after("a friend after", MINUTE, move || Joining::new(late, &code, MIA).stopped());
                println!("{how}: a friend who types that code then: {:?} after {took:.1?}", stopped.words());
                assert!(matches!(stopped, FriendStopped::NoSuchCode | FriendStopped::StoppedAnswering | FriendStopped::CodeStopped));
            });
            for who in ["host", "friend"] {
                all.spawn(move || {
                    let (mine, good) = (Line::new(at), Line::new(at));
                    let (host, friend) = if who == "host" { (&mine, &good) } else { (&good, &mine) };
                    let (hosting, joining) = asked(host.server(at, &[], TIMES), friend.server(at, &[], TIMES));
                    mine.turn(state);
                    let host = std::thread::spawn(move || after("the host", 2 * MINUTE, move || hosting.stopped().words()));
                    let (words, took) = after("the friend", 2 * MINUTE, move || joining.stopped().words());
                    println!("{how}: the {who} gone while asking: the friend sees {words:?} after {took:.1?}");
                    let lost = "Lost the connection. Ask your friend for a new code, or for a long code.";
                    let left = "Your friend's Omoio stopped answering. Ask for a new code.";
                    assert_eq!(words, if who == "host" { left } else { lost });
                    let (words, took) = host.join().unwrap();
                    println!("{how}: the {who} gone while asking: the host sees {words:?} after {took:.1?}");
                    assert_eq!(words, if who == "host" { LOST } else { "MarkerMia left before you were connected." });
                });
            }
            // As the host presses Let in.
            all.spawn(move || {
                let (host, friend) = (Line::new(at), Line::new(at));
                let (hosting, joining) = asked(host.server(at, &[], TIMES), friend.server(at, &[], TIMES));
                friend.turn(state);
                hosting.press(Press::LetIn);
                let (approved, mut presses) = hosting.done.join().unwrap();
                let approved = approved.unwrap_or_else(|why| panic!("{}", why.words()));
                let (words, took) = after("the host", 2 * MINUTE, move || block_on(approved.invite(&invite(), &mut presses)).err().unwrap().words());
                println!("{how}: the friend gone at Let in: the host sees {words:?} after {took:.1?}");
                assert!([LOST, "MarkerMia left before you were connected."].contains(&words.as_str()), "{words}");
                assert_eq!(joining.stopped(), FriendStopped::Lost);
            });
        }
        // Joined, and then not a word.
        all.spawn(move || {
            let hosting = Hosting::new(at.server(TIMES));
            let (code, _) = hosting.code();
            let code = Short::read(&code).unwrap_or_else(|_| panic!());
            let (_, ke1) = meet::Friend::new(&code).unwrap();
            let join = Request::Join { room: code.room, ke1: &ke1 }.write(&[9; 16]);
            assert!(matches!(block_on(at.server(TIMES).once(&join)), Ok(Answer::Nothing)));
            let started = Instant::now();
            assert!(hosting.code().1 == Some(Spoiled::Stopped));
            println!("someone who joins and says nothing: a new code after {:.1?}", started.elapsed());
            assert!(started.elapsed() < Duration::from_secs(22));
            hosting.press(Press::Cancel);
            hosting.stopped();
        });
    });
    // And nothing of any of them is left.
    let until = Instant::now() + 2 * MINUTE;
    while at.cost()["codes"] != 0 {
        assert!(Instant::now() < until, "{}", at.cost());
        std::thread::sleep(Duration::from_secs(1));
    }
}

/// The server goes at each point, for good or to start again without its
/// codes.
#[test]
#[ignore = "starts the server in meet/ with Node"]
fn the_server_gone_midway_is_told_and_changes_nothing_once_they_have_met() {
    // For good.
    let mut at = Real::new();
    let alone = Hosting::new(at.server(TIMES));
    alone.code();
    let (hosting, joining) = asked(at.server(TIMES), at.server(TIMES));
    let (just_let_in, let_in_later) = asked(at.server(TIMES), at.server(TIMES));
    just_let_in.press(Press::LetIn);
    let (approved, mut presses) = just_let_in.done.join().unwrap();
    let approved = approved.unwrap_or_else(|why| panic!("{}", why.words()));
    // This one has the invite, and replies into nothing.
    let (hosting_too, joining_too) = asked(at.server(TIMES), at.server(TIMES));
    hosting_too.press(Press::LetIn);
    let (approved_too, mut presses_too) = hosting_too.done.join().unwrap();
    let approved_too = approved_too.unwrap_or_else(|why| panic!("{}", why.words()));
    let replied_too = std::thread::spawn(move || block_on(approved_too.invite(&invite(), &mut presses_too)));
    let let_in = joining_too.done.join().unwrap().unwrap_or_else(|why| panic!("{why:?}"));
    at.kill();
    let started = Instant::now();
    assert!(let_in.reply(&reply()).is_ok(), "she goes on to open the path");
    assert!(started.elapsed() < Duration::from_secs(1));
    assert_eq!(alone.stopped().words(), LOST);
    assert_eq!(hosting.stopped().words(), LOST);
    println!("the server killed: both have their words after {:.1?}", started.elapsed());
    assert_eq!(joining.stopped(), FriendStopped::Lost);
    let stopped = block_on(approved.invite(&invite(), &mut presses)).err().unwrap();
    assert_eq!(stopped.words(), LOST);
    assert_eq!(let_in_later.stopped(), FriendStopped::Lost);
    assert_eq!(replied_too.join().unwrap().err().unwrap().words(), LOST);
    assert!(started.elapsed() < MINUTE, "{:?}", started.elapsed());

    // And again.
    let (first, second) = (Real::new(), Real::new());
    let line = Line::new(&first);
    let server = || line.server(&first, &[second.certificate.clone()], TIMES);
    let alone = Hosting::new(server());
    let (old, _) = alone.code();
    let (hosting, joining) = asked(server(), server());
    line.leads_to(second.port());
    let (new, after) = alone.code();
    assert!(after == Some(Spoiled::Stopped) && new != old);
    assert!(hosting.stopped() == HostStopped::CodeStopped);
    assert_eq!(joining.stopped(), FriendStopped::CodeStopped);
    let joining = Joining::new(server(), &new, MIA);
    alone.asked();
    let (replied, ..) = finish(alone, joining, invite(), reply());
    assert!(replied == reply());
}

/// Cloudflare starts the object again under the Worker, as it does when the
/// code is deployed, while requests are held.
/// Fails when the Worker gives up at the first error.
#[test]
#[ignore = "starts the server in meet/ with Node"]
fn an_object_that_is_reset_gives_a_new_code_by_itself() {
    let at = Real::with(serde_json::json!({ "main": "test/worker/reset.js" }));
    let alone = Hosting::new(at.server(TIMES));
    let (old, _) = alone.code();
    let (hosting, joining) = asked(at.server(TIMES), at.server(TIMES));
    std::thread::sleep(Duration::from_millis(500));
    let client = at.builder().build().unwrap();
    let said = block_on(async { client.get(&at.address).send().await.unwrap().text().await.unwrap() });
    assert!(said.contains("reset"), "{said}");
    let started = Instant::now();
    let (new, after) = alone.code();
    println!("the object reset: a new code after {:.1?}", started.elapsed());
    assert!(after == Some(Spoiled::Stopped) && new != old);
    assert!(hosting.stopped() == HostStopped::CodeStopped);
    assert_eq!(joining.stopped(), FriendStopped::CodeStopped);
    let joining = Joining::new(at.server(TIMES), &new, MIA);
    alone.asked();
    assert!(finish(alone, joining, invite(), reply()).0 == reply());
}

/// A line that takes everything and gives nothing back.
#[test]
#[ignore = "starts the server in meet/ with Node"]
fn a_server_that_never_answers_is_told() {
    let at = Real::new();
    let line = Line::new(&at);
    let (hosting, joining) = asked(line.server(&at, &[], TIMES), line.server(&at, &[], TIMES));
    line.turn(State::Silent);
    let host = line.server(&at, &[], TIMES);
    let friend = line.server(&at, &[], TIMES);
    let (stopped, took) = after("making a code", Duration::from_secs(7), move || Hosting::new(host).stopped());
    assert!(stopped == HostStopped::Server(NotOn::NotWorking));
    println!("never answers: Open gives up after {took:.1?}");
    let (stopped, took) = after("joining", Duration::from_secs(7), move || Joining::new(friend, "001-000-01J", MIA).stopped());
    assert_eq!(stopped, FriendStopped::Server(NotOn::NotWorking));
    println!("never answers: Join gives up after {took:.1?}");
    let started = Instant::now();
    let (words, _) = after("the host midway", Duration::from_secs(90), move || hosting.stopped().words());
    println!("the line falls silent midway: the host sees {words:?} {:.1?} after that", started.elapsed());
    assert_eq!(words, LOST);
    assert_eq!(joining.stopped(), FriendStopped::Lost);

    // It still takes connections and requests, and that is all.
    let rooms = Rooms::new(Duration::from_secs(25));
    let stuck = Arc::new(AtomicBool::new(false));
    let is_stuck = stuck.clone();
    let at = StandIn::new(move |request| {
        let said = rooms.says(request);
        if is_stuck.load(Ordering::Relaxed) { Says::Silence } else { said }
    });
    let (hosting, joining) = asked(at.server(TIMES), at.server(TIMES));
    stuck.store(true, Ordering::Relaxed);
    let started = Instant::now();
    let (words, _) = after("the host midway", Duration::from_secs(90), move || hosting.stopped().words());
    println!("the server gets stuck midway: the host sees {words:?} after {:.1?}", started.elapsed());
    assert_eq!(words, LOST);
    assert_eq!(joining.stopped(), FriendStopped::Lost);
}

/// Cloudflare's own page once the day's requests are used up, at the start
/// and midway, and the empty 503 when only the object can't be asked.
#[test]
#[ignore = "starts the server in meet/ with Node"]
fn over_the_daily_limit_offers_a_long_code() {
    let host = "Short codes aren't working right now. Use a long code instead.";
    let friend = "Short codes aren't working right now. Ask your friend for a long code.";
    let at = Real::new();
    // The status isn't in Cloudflare's documentation, so any of them.
    for status in ["429 Too Many Requests", "200 OK", "503 Service Unavailable", "530 Origin error"] {
        let used_up = StandIn::new(move |_| Says::Raw(http(status, "text/html; charset=UTF-8", b"<!doctype html><title>Error 1027</title>This website has been temporarily rate limited")));
        assert_eq!(Hosting::new(used_up.server(TIMES)).stopped().words(), host);
        assert_eq!(Joining::new(used_up.server(TIMES), "001-000-01J", MIA).stopped().words(), friend);

        let line = Line::new(&at);
        let trusted = [reqwest::Certificate::from_der(&used_up.certificate).unwrap()];
        let server = || line.server(&at, &trusted, TIMES);
        let alone = Hosting::new(server());
        alone.code();
        let (hosting, joining) = asked(server(), server());
        line.leads_to(port_in(&used_up.address));
        assert_eq!(alone.stopped().words(), host);
        assert_eq!(hosting.stopped().words(), host);
        assert_eq!(joining.stopped().words(), friend);
    }
    let broken = Real::with(serde_json::json!({ "main": "test/worker/failing.js" }));
    assert_eq!(Hosting::new(broken.server(TIMES)).stopped().words(), host);
    assert_eq!(Joining::new(broken.server(TIMES), "001-000-01J", MIA).stopped().words(), friend);
}

#[test]
#[ignore = "starts the server in meet/ with Node"]
fn another_version_a_switched_off_server_and_too_many_tries_have_their_words() {
    let with = |vars: serde_json::Value| Real::with(serde_json::json!({ "main": "test/worker/measured.js", "vars": vars }));
    let long = |words: &str| (format!("{words} Use a long code instead."), format!("{words} Ask your friend for a long code."));
    let both = |words: &str| (words.to_string(), words.to_string());
    let old = both("Update Omoio to use short codes, or use a long code.");
    for (vars, (host, friend)) in [
        (serde_json::json!({ "OMOIO": "0", "FASTER": "1" }), old.clone()),
        (serde_json::json!({ "OMOIO": "2", "FASTER": "1" }), both("You and your friend have different versions of Omoio. Update both, or use a long code.")),
        (serde_json::json!({ "SHORT_CODES": "off", "FASTER": "1" }), long("Short codes are switched off for now.")),
    ] {
        let at = with(vars);
        assert_eq!(Hosting::new(at.server(TIMES)).stopped().words(), host);
        assert_eq!(Joining::new(at.server(TIMES), "001-000-01J", MIA).stopped().words(), friend);
        assert_eq!(at.cost()["asks"], 0, "refused before the object is asked");
    }
    // A later server that knows nothing of version 1 says so in its own.
    let later = StandIn::new(|_| Says::Answer(vec![0x4f, 0x4d, 7, 0x89, 9]));
    assert_eq!(Hosting::new(later.server(TIMES)).stopped().words(), old.0);
    assert_eq!(Joining::new(later.server(TIMES), "001-000-01J", MIA).stopped().words(), old.1);

    // The 21st try from one address, and the 6th code at once.
    let at = Real::new();
    let (tries, tries_too) = (at.server(TIMES), at.server(TIMES));
    let words = "Too many tries from your network. Wait 10 minutes, or use a long code.";
    for _ in 0..20 {
        assert_eq!(Joining::new(tries.clone(), "001-000-01J", MIA).stopped(), FriendStopped::NoSuchCode);
    }
    assert_eq!(Joining::new(tries, "001-000-01J", MIA).stopped().words(), words);
    let five: Vec<Hosting> = (0..5).map(|_| Hosting::new(tries_too.clone())).inspect(|one| drop(one.code())).collect();
    assert_eq!(Hosting::new(tries_too).stopped().words(), words);
    for one in five {
        one.press(Press::Cancel);
        one.stopped();
    }
}

/// What a server can put in the place of a true answer.
fn lies() -> Vec<(&'static str, fn(&[u8], &[u8], &[u8]) -> Says)> {
    // Given the true answer, the request it was to, and the answer before.
    fn noise(kind: u8, size: usize) -> Says {
        let mut fields = vec![0; size];
        getrandom::fill(&mut fields).unwrap();
        answer(kind, &fields)
    }
    fn guess() -> Short {
        Short::new(20023).unwrap()
    }
    vec![
        ("another room", |_, _, _| answer(0x81, &[7, 7])),
        ("no such room", |_, _, _| answer(0x81, &[255, 255])),
        ("nothing yet", |_, _, _| answer(0x82, &[])),
        ("a friend of its own", |_, _, _| answer(0x83, &meet::Friend::new(&guess()).unwrap().1)),
        ("a friend of noise", |_, _, _| noise(0x83, 96)),
        ("a host of its own", |_, _, _| {
            let (_, ke1) = meet::Friend::new(&guess()).unwrap();
            answer(0x84, &meet::Host::new(&guess()).unwrap().answer(&ke1).unwrap().1)
        }),
        ("a host of noise", |_, _, _| noise(0x84, 320)),
        ("a proof of noise", |_, _, _| noise(0x85, 144)),
        ("an invite of noise", |_, _, _| noise(0x86, 448)),
        ("a reply of noise", |_, _, _| noise(0x87, 448)),
        ("taken", |_, _, _| answer(0x88, &[])),
        ("no such code", |_, _, _| ended(1)),
        ("a wrong code", |_, _, _| ended(2)),
        ("not let in", |_, _, _| ended(3)),
        ("the other left", |_, _, _| ended(4)),
        ("the time ran out", |_, _, _| ended(5)),
        ("too many tries", |_, _, _| ended(6)),
        ("full", |_, _, _| ended(7)),
        ("switched off", |_, _, _| ended(8)),
        ("too old", |_, _, _| ended(9)),
        ("other versions", |_, _, _| ended(10)),
        ("not understood", |_, _, _| ended(11)),
        ("a reason nobody knows", |_, _, _| ended(200)),
        ("its first bit changed", |said, _, _| changed(said, 4)),
        ("its last bit changed", |said, _, _| changed(said, said.len() - 1)),
        ("a byte short", |said, _, _| Says::Answer(said[..said.len() - 1].to_vec())),
        ("a byte long", |said, _, _| Says::Answer([said, &[0]].concat())),
        ("in another version", |said, _, _| changed(said, 2)),
        ("empty", |_, _, _| Says::Answer(Vec::new())),
        // What it was sent, given back as if the other side had said it.
        ("its own words", |_, request, _| Says::Answer([&[0x4f, 0x4d, 1, request[3] | 0x80], &request[20..]].concat())),
        ("the answer before", |_, _, before| Says::Answer(before.to_vec())),
        ("cut off", |_, _, _| Says::Cut),
    ]
}

fn changed(said: &[u8], at: usize) -> Says {
    let mut said = said.to_vec();
    if let Some(byte) = said.get_mut(at) {
        *byte ^= 1;
    }
    Says::Answer(said)
}

/// How a meeting went.
struct Met {
    host: Result<Reply, HostStopped>,
    friend: Result<Invite, FriendStopped>,
    codes: usize,
    took: Duration,
}

/// A whole meeting where the host lets in whoever asks after he `thinks`, and
/// gives up once the friend has.
fn meeting(host: Server, friend: Server, thinks: Duration) -> Met {
    let started = Instant::now();
    let hosting = Hosting::new(host);
    let mut joined: Option<std::thread::JoinHandle<_>> = None;
    let mut codes = 0;
    let mut given_up = false;
    loop {
        match hosting.says.recv_timeout(Duration::from_millis(50)) {
            Ok(HostSays::Code { code, .. }) => {
                codes += 1;
                if joined.is_none() {
                    let joining = Joining::new(friend.clone(), &code, MIA);
                    joined = Some(std::thread::spawn(move || {
                        // All of it, so that she can still press something
                        // and hasn't gone.
                        let Joining { press: _press, waiting: _waiting, done } = joining;
                        let let_in = done.join().unwrap()?;
                        let invite = let_in.invite.clone();
                        let_in.reply(&reply()).map(|()| invite)
                    }));
                }
            }
            Ok(HostSays::Asked(name)) => {
                assert_eq!(name.as_str(), MIA, "a name the friend never gave");
                std::thread::sleep(thinks);
                // It may be over by now, with nobody left to hear it.
                let _ = hosting.press.try_send(Press::LetIn);
                break;
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
            Err(mpsc::RecvTimeoutError::Timeout) => {
                if !given_up && joined.as_ref().is_some_and(std::thread::JoinHandle::is_finished) {
                    std::thread::sleep(Duration::from_millis(500));
                    given_up = hosting.press.try_send(Press::Cancel).is_ok();
                }
                assert!(started.elapsed() < MINUTE, "it never ends");
            }
        }
    }
    let (approved, mut presses) = hosting.done.join().unwrap();
    let host = approved.and_then(|approved| block_on(approved.invite(&invite(), &mut presses)));
    let friend = joined.map_or(Err(FriendStopped::Cancelled), |joined| joined.join().unwrap());
    Met { host, friend, codes, took: started.elapsed() }
}

/// The real server behind one that tells each lie there is in the place of
/// each true answer, once or from then on. Whatever it says: nobody is asked
/// for who never came, no invite or reply arrives that wasn't sent, nothing
/// waits for ever, and nothing panics.
#[test]
#[ignore = "starts the server in meet/ with Node"]
fn a_server_that_lies_in_every_message_it_can_gets_nowhere() {
    let at = Real::new();
    // Which request, by its kind and how many of that kind its PC sent
    // before, and whether the host sends it.
    let places = [
        ("Open", 1, 0, true),
        ("the host's first wait", 2, 0, true),
        ("Answer", 4, 0, true),
        ("the host's wait while asking", 2, 1, true),
        ("Invite", 6, 0, true),
        ("the host's End", 8, 0, true),
        ("Join", 3, 0, false),
        ("the friend's wait", 2, 0, false),
        ("Prove", 5, 0, false),
        ("Reply", 7, 0, false),
    ];
    let jobs = Mutex::new(Vec::new());
    for place in places {
        for lie in lies() {
            for on in [false, true] {
                jobs.lock().unwrap().push((place, lie, on));
            }
        }
    }
    let all_of_them = jobs.lock().unwrap().len();
    let tally: Mutex<std::collections::BTreeMap<String, usize>> = Mutex::default();
    let longest = Mutex::new((Duration::ZERO, String::new()));
    std::thread::scope(|all| {
        for _ in 0..12 {
            all.spawn(|| loop {
                let Some(((place, kind, nth, from_host), (lie, tell), on)) = jobs.lock().unwrap().pop() else { return };
                let told = Arc::new(AtomicUsize::new(0));
                let (host, friend) = (at.server(TIMES), at.server(TIMES));
                let behind = |real: Server, liar: bool, told: Arc<AtomicUsize>| {
                    let past = Mutex::new((0, false, vec![0x4f, 0x4d, 1, 0x82]));
                    StandIn::new(move |request| {
                        let lying = {
                            let mut past = past.lock().unwrap();
                            let here = liar && request[3] == kind && past.0 == nth;
                            past.0 += usize::from(request[3] == kind);
                            past.1 |= here;
                            here || (on && past.1)
                        };
                        // The true answer to this one only comes once he has
                        // pressed something, and the lie has to be sooner.
                        let within = if lying && kind == 2 && liar && from_host { 200 } else { 60_000 };
                        let said = match block_on(async { timeout(Duration::from_millis(within), whole(&real, request)).await }) {
                            Ok(Ok(said)) => said,
                            Ok(Err(_)) => return Says::Cut,
                            Err(_) => vec![0x4f, 0x4d, 1, 0x82],
                        };
                        let mut past = past.lock().unwrap();
                        let before = std::mem::replace(&mut past.2, said.clone());
                        if !lying {
                            return Says::Answer(said);
                        }
                        told.fetch_add(1, Ordering::Relaxed);
                        tell(&said, request, &before)
                    })
                };
                let hosts = behind(host, from_host, told.clone());
                let friends = behind(friend, !from_host, told.clone());
                let times = Times { join: Duration::from_secs(12), all: Duration::from_secs(15), rest: Duration::from_millis(100), ..QUICK };
                // Long enough for the lie to come before he presses.
                let thinks = Duration::from_millis(if kind == 2 && from_host { 700 } else { 0 });
                let met = meeting(hosts.server(times), friends.server(times), thinks);
                let what = format!("{lie} for {place}{}", if on { " and from then on" } else { "" });

                assert!(met.codes <= 3, "{what}: {} codes", met.codes);
                assert!(met.took < Duration::from_secs(40), "{what}: {:?}", met.took);
                if let Ok(got) = &met.host {
                    assert!(*got == reply(), "{what}: another reply");
                    assert!(met.friend.is_ok(), "{what}: a reply from a friend who has no invite");
                }
                if let Ok(got) = &met.friend {
                    assert!(*got == invite(), "{what}: another invite");
                }
                // The End is sent and not waited for, and some never come to
                // the place at all.
                let end = match (&met.host, &met.friend) {
                    (Ok(_), Ok(_)) => "both met",
                    (Err(_), Ok(_)) => "only the friend has what she needs",
                    _ if told.load(Ordering::Relaxed) == 0 => panic!("{what}: never told, and they didn't meet"),
                    _ => "neither",
                };
                *tally.lock().unwrap().entry(format!("{place}: {end}")).or_default() += 1;
                let mut longest = longest.lock().unwrap();
                if met.took > longest.0 {
                    *longest = (met.took, what);
                }
            });
        }
    });
    let tally = tally.into_inner().unwrap();
    for (what, times) in &tally {
        println!("{times:4} {what}");
    }
    let (took, what) = longest.into_inner().unwrap();
    println!("{all_of_them} lies, the longest meeting {took:.1?}: {what}");
    assert_eq!(tally.values().sum::<usize>(), all_of_them);
}

/// The bytes the real server answers, as they are.
async fn whole(real: &Server, request: &[u8]) -> Result<Vec<u8>, reqwest::Error> {
    let sent = real.client.post(&real.address).header("Content-Type", CONTENT_TYPE).body(request.to_vec()).send().await?;
    Ok(sent.error_for_status()?.bytes().await?.to_vec())
}

/// What the specification calculated in section 6, counted.
#[test]
#[ignore = "starts the server in meet/ with Node"]
fn what_a_meeting_costs() {
    std::thread::scope(|all| {
        // A friend who types after a minute and is let in after 10 seconds.
        all.spawn(|| {
            let at = Real::measured(1);
            let hosting = Hosting::new(at.server(TIMES));
            let (code, _) = hosting.code();
            std::thread::sleep(MINUTE);
            let joining = Joining::new(at.server(TIMES), &code, MIA);
            hosting.asked();
            std::thread::sleep(Duration::from_secs(10));
            finish(hosting, joining, invite(), reply());
            std::thread::sleep(Duration::from_secs(1));
            print_cost("a friend after a minute, let in after 10 s", &at.cost(), 12);
        });
        all.spawn(|| {
            let at = Real::measured(20);
            assert!(Hosting::new(at.server(TIMES)).stopped() == HostStopped::RanOut);
            print_cost("nobody comes", &at.cost(), 22);
        });
        // She comes in the last minute, and he answers in the last seconds.
        all.spawn(|| {
            let at = Real::measured(20);
            let started = Instant::now();
            let hosting = Hosting::new(at.server(TIMES));
            let (code, _) = hosting.code();
            std::thread::sleep(Duration::from_millis(23_300).saturating_sub(started.elapsed()));
            let joining = Joining::new(at.server(TIMES), &code, MIA);
            hosting.asked();
            std::thread::sleep(Duration::from_millis(29_000).saturating_sub(started.elapsed()));
            finish(hosting, joining, invite(), reply());
            std::thread::sleep(Duration::from_millis(500));
            print_cost("the longest there can be", &at.cost(), 37);
        });
        // How long the object stays awake for one quick meeting.
        all.spawn(|| {
            let at = Real::measured(20);
            let (hosting, joining) = asked(at.server(TIMES), at.server(TIMES));
            finish(hosting, joining, invite(), reply());
            std::thread::sleep(Duration::from_secs(33));
            let cost = at.cost();
            print_cost("a quick one", &cost, 12);
            let awake = cost["awake"].as_f64().expect("it still keeps itself awake");
            println!("one quick meeting keeps the object awake for {awake:.0} s, {:.0} GB-s", awake * 0.128);
            assert!((595.0..=625.0).contains(&awake), "{awake}");
            assert_eq!(cost["addresses"], 0);
        });
    });
}

fn print_cost(what: &str, cost: &serde_json::Value, expected: u64) {
    let requests = cost["requests"].as_u64().unwrap();
    println!("{what}: {requests} requests, {expected} calculated, {} a day. {cost}", 100_000 / requests);
    assert_eq!(cost["requests"], cost["asks"], "{what}: each request asks the object once");
    assert_eq!(cost["stores"], 0, "{what}: something was written");
    assert!(requests <= expected, "{what}: {requests}");
}

/// Everything but the players' own time, on this PC and over lines as slow as
/// between two homes and Cloudflare.
#[test]
#[ignore = "starts the server in meet/ with Node"]
fn how_long_a_meeting_takes() {
    let at = Real::new();
    for one_way in [0, 15, 50, 150] {
        let mut took: Vec<[Duration; 3]> = (0..7)
            .map(|_| {
                let lines = [(); 2].map(|()| Line::slow(&at, Duration::from_millis(one_way)));
                let [host, friend] = lines.each_ref().map(|line| line.server(&at, &[], TIMES));
                let started = Instant::now();
                let hosting = Hosting::new(host);
                let (code, _) = hosting.code();
                let shown = started.elapsed();
                let started = Instant::now();
                let joining = Joining::new(friend, &code, MIA);
                hosting.asked();
                let asked = started.elapsed();
                soon(&joining.waiting);
                [shown, asked, finish(hosting, joining, invite(), reply()).2]
            })
            .collect();
        let middle = |part: usize, took: &mut Vec<[Duration; 3]>| {
            took.sort_by_key(|one| one[part]);
            took[took.len() / 2][part].as_millis()
        };
        let [shown, asked, met] = [0, 1, 2].map(|part| middle(part, &mut took));
        println!("{one_way:3} ms one way: the code after {shown} ms, the name after {asked} ms, both codes there after {met} ms");
        assert!(shown + asked + met < 6000);
    }
}
