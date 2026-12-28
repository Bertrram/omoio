//! Both sides against a small server on this PC (standin.rs), one that
//! behaves and many that don't.
//!
//! Where the doc comment of a test says which change to the code has to make
//! it fail, that change was made once and the test seen to fail.

use super::standin::{answer, ended, http, Rooms, Says, StandIn};
use super::*;
use crate::core::console::Console;
use crate::core::coop::code::{Fingerprint, Place, Router};
use crate::core::coop::stopped::Can;
use std::sync::atomic::AtomicUsize;
use std::sync::{mpsc, Arc};
use tauri::async_runtime::block_on;

/// The steps' times made short, so the tests are too. Long enough for an
/// unoptimised build on a busy PC to do its sums in.
const QUICK: Times = Times {
    connect: Duration::from_secs(3),
    start: Duration::from_secs(4),
    alone: Duration::from_secs(2),
    held: Duration::from_secs(5),
    again: [Duration::from_millis(20), Duration::from_millis(40), Duration::from_millis(80)],
    again_in_all: Duration::from_secs(8),
    rest: Duration::from_millis(20),
    answered: Duration::from_secs(4),
    proved: Duration::from_secs(4),
    replied: Duration::from_secs(4),
    reply: Duration::from_secs(2),
    reply_in_all: Duration::from_secs(4),
    end: Duration::from_secs(4),
    end_when_closing: Duration::from_secs(1),
    join: Duration::from_secs(20),
    all: Duration::from_secs(25),
};

const HOLD: Duration = Duration::from_millis(400);

/// Names and numbers that would be easy to find if they got out.
const MIA: &str = "MarkerMia";
const BERTRAM: &str = "MarkerBertram";
const TITLE: &str = "MarkerTitle";

const LOST: &str = "Lost the connection. Try a new code, or use a long code.";

fn invite() -> Invite {
    Invite {
        place: Place::Elsewhere,
        router: Router::Keeps,
        secret: *b"MarkerSecret0001",
        key: Fingerprint(*b"MarkerHostFingerprint00000000001"),
        console: Console::WiiU,
        title: TITLE.to_string(),
        name: Name::clean(BERTRAM),
        at: vec!["203.0.113.77:52001".parse().unwrap(), "[2001:db8:77::5]:52001".parse().unwrap()],
    }
}

fn reply() -> Reply {
    Reply {
        router: Router::Changes,
        key: Fingerprint(*b"MarkerFriendFingerprint000000002"),
        name: Name::clean(MIA),
        at: vec!["198.51.100.88:52002".parse().unwrap()],
    }
}

fn soon<T>(from: &mpsc::Receiver<T>) -> T {
    from.recv_timeout(Duration::from_secs(30)).unwrap()
}

/// A host's PC, on a thread of its own.
struct Hosting {
    says: mpsc::Receiver<HostSays>,
    press: tokio::sync::mpsc::Sender<Press>,
    done: std::thread::JoinHandle<(Result<Approved, HostStopped>, Presses)>,
}

impl Hosting {
    fn new(server: Server) -> Hosting {
        let (say, says) = mpsc::channel();
        let (press, mut presses) = tokio::sync::mpsc::channel(8);
        let done = std::thread::spawn(move || {
            let done = block_on(host(&server, &mut presses, |said| say.send(said).unwrap()));
            (done, presses)
        });
        Hosting { says, press, done }
    }

    fn code(&self) -> (String, Option<Spoiled>) {
        match soon(&self.says) {
            HostSays::Code { code, after, .. } => (code, after),
            HostSays::Asked(_) => panic!("asked before a code"),
        }
    }

    fn asked(&self) -> Name {
        match soon(&self.says) {
            HostSays::Asked(name) => name,
            HostSays::Code { after, .. } => panic!("a new code, {after:?}"),
        }
    }

    fn press(&self, press: Press) {
        self.press.try_send(press).unwrap();
    }

    fn stopped(self) -> HostStopped {
        self.done.join().unwrap().0.err().expect("someone was let in")
    }
}

/// A friend's PC, on a thread of its own.
struct Joining {
    waiting: mpsc::Receiver<()>,
    press: tokio::sync::mpsc::Sender<Press>,
    done: std::thread::JoinHandle<Result<LetIn, FriendStopped>>,
}

impl Joining {
    fn new(server: Server, typed: &str, name: &str) -> Joining {
        let (say, waiting) = mpsc::channel();
        let (press, mut presses) = tokio::sync::mpsc::channel(8);
        let (typed, name) = (typed.to_string(), Name::clean(name));
        let done = std::thread::spawn(move || {
            block_on(join(&server, &typed, &name, &mut presses, || say.send(()).unwrap()))
        });
        Joining { waiting, press, done }
    }

    fn stopped(self) -> FriendStopped {
        self.done.join().unwrap().err().expect("was let in")
    }
}

fn rooms() -> (StandIn, Arc<Rooms>) {
    let rooms = Rooms::new(HOLD);
    let behind = rooms.clone();
    (StandIn::new(move |request| behind.says(request)), rooms)
}

/// Both sides up to the question on the host's screen.
fn up_to_asked(at: &StandIn) -> (Hosting, Joining, String) {
    let hosting = Hosting::new(at.server(QUICK));
    let (code, _) = hosting.code();
    let joining = Joining::new(at.server(QUICK), &code, MIA);
    assert_eq!(hosting.asked().as_str(), MIA);
    soon(&joining.waiting);
    // Until both are waiting there. Who comes a moment after the end hears
    // only that there is no such code.
    let waits = |kind: u8, have: Option<u8>| at.heard().iter().any(|(_, body)| body[3] == kind && (have.is_none() || body.get(20) == have.as_ref()));
    while !(waits(2, Some(2)) && waits(5, None)) {
        std::thread::sleep(Duration::from_millis(5));
    }
    std::thread::sleep(Duration::from_millis(50));
    (hosting, joining, code)
}

/// The whole of it, and what the server had of it.
/// Fails when the invite is sent unlocked, or before Let in is pressed.
#[test]
fn two_pcs_meet_and_the_server_learns_nothing() {
    let (at, _) = rooms();
    let (hosting, joining, code) = up_to_asked(&at);

    // Nothing of the invite has left before Let in, however long that takes.
    std::thread::sleep(HOLD * 3);
    assert!(!at.kinds().contains(&6));
    hosting.press(Press::LetIn);
    let (approved, mut presses) = hosting.done.join().unwrap();
    let approved = approved.unwrap_or_else(|why| panic!("{}", why.words()));
    assert_eq!(approved.name().as_str(), MIA);
    assert!(!at.kinds().contains(&6));

    let replied = std::thread::spawn(move || block_on(approved.invite(&invite(), &mut presses)));
    let let_in = joining.done.join().unwrap().unwrap_or_else(|why| panic!("{why:?}"));
    assert!(let_in.invite == invite());
    // The reply says another name than the one that was let in.
    let other = Reply { name: Name::clean("MarkerOther"), ..reply() };
    let_in.reply(&other).unwrap();
    let got = replied.join().unwrap().unwrap_or_else(|why| panic!("{}", why.words()));
    assert!(got == reply(), "the reply, with the name that was let in");
    assert_eq!(at.told_why(), Some(0));

    let kinds = at.kinds();
    for (kind, times) in [(1, 1), (3, 1), (4, 1), (5, 1), (6, 1), (7, 1), (8, 1)] {
        assert_eq!(kinds.iter().filter(|k| **k == kind).count(), times, "kind {kind} in {kinds:?}");
    }
    let secret: String = code.replace('-', "")[3..8].to_string();
    let everything: Vec<u8> = at.heard().into_iter().flat_map(|(head, body)| [head.into_bytes(), body].concat()).collect();
    let v6: std::net::Ipv6Addr = "2001:db8:77::5".parse().unwrap();
    for marker in [
        &b"Marker"[..],
        b"omoio1-",
        secret.as_bytes(),
        &invite().secret,
        &invite().key.0,
        &reply().key.0,
        &[203, 0, 113, 77],
        &[198, 51, 100, 88],
        &v6.octets(),
        b"203.0.113.77",
    ] {
        assert!(!everything.windows(marker.len()).any(|bytes| bytes == marker), "{}", String::from_utf8_lossy(marker));
    }
    // Nor in the letters the long codes are written in.
    for long in [code::write_invite(&invite()), code::write_reply(&other, &invite().secret)] {
        for piece in long.as_bytes()[7..].chunks_exact(12) {
            assert!(!everything.windows(12).any(|bytes| bytes == piece));
        }
    }
    // What the server does learn from the requests themselves.
    for (head, _) in at.heard() {
        let head = head.to_lowercase();
        assert!(head.starts_with("post /meet http/1.1\r\n"), "{head}");
        assert!(head.contains(&format!("user-agent: omoio/{}\r\n", env!("CARGO_PKG_VERSION"))), "{head}");
        assert!(head.contains("content-type: application/x-omoio-meet\r\n"), "{head}");
        assert!(["cookie", "referer", "origin", "accept-language"].iter().all(|name| !head.contains(name)), "{head}");
    }
}

#[test]
fn let_in_pressed_before_anyone_asked_lets_nobody_in() {
    let (at, _) = rooms();
    let hosting = Hosting::new(at.server(QUICK));
    let (code, _) = hosting.code();
    hosting.press(Press::LetIn);
    hosting.press(Press::DontLetIn);
    let _joining = Joining::new(at.server(QUICK), &code, MIA);
    hosting.press(Press::LetIn);
    assert_eq!(hosting.asked().as_str(), MIA);
    std::thread::sleep(HOLD * 2);
    assert!(!hosting.done.is_finished());
    hosting.press(Press::Cancel);
    assert!(hosting.stopped() == HostStopped::Cancelled);
}

/// The same in the moment after the friend has proved the code and before the
/// player is asked, when nothing else takes the presses away.
/// Fails when a press from before the question counts.
#[test]
fn a_press_from_just_before_the_question_is_no_answer_to_it() {
    let asks_with = |pressed: &[Press]| {
        // Whoever asked has left again, so the question ends by itself.
        let at = StandIn::new(|request| if request[3] == 8 { answer(0x88, &[]) } else { ended(4) });
        let code = Short::new(1).unwrap();
        let (friend, ke1) = meet::Friend::new(&code).unwrap();
        let (host, ke2) = meet::Host::new(&code).unwrap().answer(&ke1).unwrap();
        let (step, name) = host.name(&friend.prove(&ke2, &Name::clean(MIA)).unwrap().1).unwrap();
        let (press, mut presses) = tokio::sync::mpsc::channel(8);
        pressed.iter().for_each(|one| press.try_send(*one).unwrap());
        let shown = AtomicUsize::new(0);
        let says = |_| drop(shown.fetch_add(1, Ordering::Relaxed));
        let ticket = Ticket::new(&at.server(QUICK)).unwrap();
        let until = Instant::now() + Duration::from_secs(10);
        let done = block_on(question(ticket, step, name, until, &mut presses, &says));
        let stopped = match done {
            Err(Over::Stopped(why)) => why,
            _ => panic!("let in by {pressed:?}"),
        };
        (stopped, shown.into_inner())
    };
    let left = || HostStopped::Left(Some(Name::clean(MIA)));
    assert!(asks_with(&[Press::LetIn]) == (left(), 1));
    assert!(asks_with(&[Press::DontLetIn, Press::LetIn]) == (left(), 1));
    assert!(asks_with(&[Press::LetIn, Press::Cancel]) == (HostStopped::Cancelled, 0));
}

/// The player lets the friend in and thinks better of it while this PC still
/// looks for its own addresses. A second connection lies ready, as after a
/// spoiled code, so the invite could leave at once.
/// Fails when a press that is already waiting comes second.
#[test]
fn cancel_before_the_invite_is_made_keeps_it_here() {
    for _ in 0..30 {
        let (at, _) = rooms();
        let server = at.server(QUICK);
        let hosting = Hosting::new(server.clone());
        let joining = Joining::new(at.server(QUICK), &hosting.code().0, MIA);
        hosting.asked();
        let _ = block_on(server.once(&Request::End(End::Left).write(&[9; 16])));
        hosting.press(Press::LetIn);
        let Hosting { says: _says, press, done } = hosting;
        let (approved, mut presses) = done.join().unwrap();
        let approved = approved.unwrap_or_else(|why| panic!("{}", why.words()));
        press.try_send(Press::Cancel).unwrap();
        assert!(block_on(approved.invite(&invite(), &mut presses)).err() == Some(HostStopped::Cancelled));
        assert_eq!(joining.stopped(), FriendStopped::StoppedAnswering);
        assert!(!at.kinds().contains(&6), "the invite left");
    }
}

#[test]
fn a_friend_who_is_not_let_in_hears_so() {
    let (at, _) = rooms();
    let (hosting, joining, _) = up_to_asked(&at);
    hosting.press(Press::DontLetIn);
    let stopped = hosting.stopped();
    assert_eq!(stopped.words(), "MarkerMia wasn't let in.");
    assert_eq!(stopped.can(), [Can::Code]);
    assert_eq!(joining.stopped(), FriendStopped::NotLetIn);
    assert_eq!(at.told_why(), Some(3));
}

/// Fails when a code that was given up on isn't ended.
#[test]
fn giving_up_at_any_moment_tells_the_other() {
    for press in [Press::Cancel, Press::Closing] {
        let (at, _) = rooms();
        let (hosting, joining, _) = up_to_asked(&at);
        hosting.press(press);
        assert!(hosting.stopped() == HostStopped::Cancelled);
        if press == Press::Closing {
            assert!(at.kinds().contains(&8), "the server knows before Omoio is gone");
        }
        assert_eq!(joining.stopped(), FriendStopped::StoppedAnswering);
        assert_eq!(at.told_why(), Some(4));

        let (at, _) = rooms();
        let (hosting, joining, _) = up_to_asked(&at);
        joining.press.try_send(press).unwrap();
        assert_eq!(joining.stopped(), FriendStopped::Cancelled);
        assert_eq!(hosting.stopped().words(), "MarkerMia left before you were connected.");
        assert_eq!(at.told_why(), Some(4));
    }
    // A player whose window is gone can't press anything any more.
    let (at, _) = rooms();
    let Hosting { says, press, done } = Hosting::new(at.server(QUICK));
    soon(&says);
    drop(press);
    assert!(done.join().unwrap().0.err() == Some(HostStopped::Cancelled));
    assert_eq!(at.told_why(), Some(4));

    // Let in, and then nothing is made of it.
    let (at, _) = rooms();
    let (hosting, joining, _) = up_to_asked(&at);
    hosting.press(Press::LetIn);
    drop(hosting.done.join().unwrap());
    assert_eq!(joining.stopped(), FriendStopped::StoppedAnswering);
}

/// A server, or anyone who joins, that guesses. It gets one guess at each of
/// three codes, whatever it answers, and then the host has to press again.
/// Fails when the host answers a second time, or goes on making codes.
#[test]
fn guessing_at_the_host_gets_three_tries_and_nothing_else() {
    let guess = Short::read("KHQ-4MP-2X1").unwrap_or_else(|_| panic!());
    let friend = Mutex::new(None);
    let at = StandIn::new(move |request| match request[3] {
        1 => answer(0x81, &guess.room.to_le_bytes()),
        // Asks again and again, each time with another guess.
        2 | 4 if request.len() == 21 && request[20] > 1 => answer(0x82, &[]),
        2 => {
            let (step, ke1) = meet::Friend::new(&guess).unwrap();
            *friend.lock().unwrap() = Some(step);
            answer(0x83, &ke1)
        }
        4 => {
            let step = friend.lock().unwrap().take().unwrap();
            let ke2 = request[20..].try_into().unwrap();
            assert!(step.prove(&ke2, &Name::clean(MIA)).is_err(), "one in 33 million");
            answer(0x85, &[7; 144])
        }
        _ => answer(0x88, &[]),
    });
    let hosting = Hosting::new(at.server(QUICK));
    let (first, after) = hosting.code();
    assert!(after.is_none());
    let (second, after) = hosting.code();
    assert!(after == Some(Spoiled::WrongCode));
    let (third, _) = hosting.code();
    assert!(first != second && second != third && first != third);
    let stopped = hosting.stopped();
    assert!(stopped == HostStopped::ThreeSpoiled);
    assert_eq!(stopped.can(), [Can::Code, Can::Long]);

    // One answer for each of three tickets, and never one for a second try.
    std::thread::sleep(Duration::from_millis(200));
    let answers: Vec<Vec<u8>> = at.heard().into_iter().filter(|(_, body)| body[3] == 4).map(|(_, body)| body[4..20].to_vec()).collect();
    assert_eq!(answers.len(), 3);
    assert_eq!(answers.iter().collect::<std::collections::HashSet<_>>().len(), 3);
    assert_eq!(at.kinds().iter().filter(|kind| **kind == 1).count(), 3);
}

/// A real friend with a code that is one letter off, past the check.
#[test]
fn a_wrong_code_gives_the_host_a_new_one() {
    let (at, _) = rooms();
    let hosting = Hosting::new(at.server(QUICK));
    let (code, _) = hosting.code();
    let right = Short::read(&code).unwrap_or_else(|_| panic!());
    let wrong = std::iter::repeat_with(|| Short::new(right.room).unwrap()).find(|wrong| *wrong != right).unwrap();
    assert_eq!(Joining::new(at.server(QUICK), &wrong.show(), MIA).stopped(), FriendStopped::WrongCode);
    let (again, after) = hosting.code();
    assert!(after == Some(Spoiled::WrongCode));
    assert_ne!(code, again);
    // The spoiled one is over for everyone, and the new one works.
    assert_eq!(Joining::new(at.server(QUICK), &code, MIA).stopped(), FriendStopped::NoSuchCode);
    let _joining = Joining::new(at.server(QUICK), &again, MIA);
    assert_eq!(hosting.asked().as_str(), MIA);
    hosting.press(Press::Cancel);
    hosting.stopped();
}

/// A guess can be looked at without a word about it, so whoever joins and
/// goes again has spent the code, whatever they say. The host is told and
/// gets a new one.
#[test]
fn whoever_joins_and_leaves_before_proving_the_code_has_spoiled_it() {
    for (looked, why) in [(false, End::Left), (true, End::Left), (true, End::NotLetIn), (true, End::Finished)] {
        let (at, _) = rooms();
        let hosting = Hosting::new(at.server(QUICK));
        let code = Short::read(&hosting.code().0).unwrap_or_else(|_| panic!());
        let guesser = at.server(QUICK);
        let ask = |request: Request<'_>| block_on(guesser.once(&request.write(&[9; 16])));
        let (_, ke1) = meet::Friend::new(&Short::new(code.room).unwrap()).unwrap();
        assert!(matches!(ask(Request::Join { room: code.room, ke1: &ke1 }), Ok(Answer::Nothing)));
        if looked {
            assert!(matches!(ask(Request::Wait(0)), Ok(Answer::Answered(_))));
        }
        let _ = ask(Request::End(why));
        assert!(hosting.code().1 == Some(Spoiled::Stopped));
        hosting.press(Press::Cancel);
        hosting.stopped();
    }
}

/// A server that answers the friend itself, with a guess.
/// Fails when the friend stops remembering a code that failed.
#[test]
fn guessing_at_the_friend_gets_one_try_and_nothing_else() {
    let guess = Short::read("900-ABC-DEJ").unwrap_or_else(|_| panic!());
    let ke2 = Mutex::new(None);
    let at = StandIn::new(move |request| match request[3] {
        3 => {
            let ke1 = request[22..].try_into().unwrap();
            *ke2.lock().unwrap() = Some(meet::Host::new(&guess).unwrap().answer(&ke1).unwrap().1);
            answer(0x82, &[])
        }
        2 => answer(0x84, &ke2.lock().unwrap().unwrap()),
        _ => answer(0x88, &[]),
    });
    let right = std::iter::repeat_with(|| Short::new(9216).unwrap()).find(|right| right.show() != "900-ABC-DEJ").unwrap();
    let joining = Joining::new(at.server(QUICK), &right.show(), MIA);
    assert_eq!(joining.stopped(), FriendStopped::WrongCode);
    assert_eq!(at.told_why(), Some(2));
    let heard = at.heard().len();
    for typed in [right.show(), right.show().to_lowercase().replace('-', " ")] {
        assert_eq!(Joining::new(at.server(QUICK), &typed, MIA).stopped(), FriendStopped::WrongCode);
    }
    assert_eq!(at.heard().len(), heard, "a second try reached the server");
}

/// Two presses or two windows with one code are no way to a second guess.
/// Fails when a code is only remembered once it was found to be wrong.
#[test]
fn guessing_at_one_code_joined_many_times_at_once_gets_one_try() {
    let ke1s: Mutex<std::collections::HashMap<Vec<u8>, [u8; 96]>> = Mutex::default();
    let at = StandIn::new(move |request| {
        let ticket = request[4..20].to_vec();
        match request[3] {
            3 => {
                ke1s.lock().unwrap().insert(ticket, request[22..].try_into().unwrap());
                // Until all of them are here.
                std::thread::sleep(Duration::from_millis(500));
                answer(0x82, &[])
            }
            2 => {
                let ke1 = ke1s.lock().unwrap()[&ticket];
                answer(0x84, &meet::Host::new(&Short::new(9216).unwrap()).unwrap().answer(&ke1).unwrap().1)
            }
            _ => answer(0x88, &[]),
        }
    });
    let code = Short::new(9216).unwrap().show();
    let all: Vec<Joining> = (0..6).map(|_| Joining::new(at.server(QUICK), &code, MIA)).collect();
    for one in all {
        assert_eq!(one.stopped(), FriendStopped::WrongCode);
    }
    std::thread::sleep(Duration::from_millis(300));
    // Only the one that worked its guess out can say that it was wrong.
    let looked = at.heard().iter().filter(|(_, body)| body[3] == 8 && body[20] == 2).count();
    assert_eq!(looked, 1);
}

#[test]
fn a_typing_mistake_never_leaves_this_pc() {
    let (at, _) = rooms();
    for typed in ["", "KHQ-4MP-2X", "KHQ-4MP-2X2", "KHQ-4MP-2X!"] {
        assert_eq!(Joining::new(at.server(QUICK), typed, MIA).stopped(), FriendStopped::Mistyped);
    }
    assert!(at.heard().is_empty());
}

/// What each of the server's reasons says on each screen, at the start and
/// once a code was in use.
#[test]
fn each_reason_has_its_words() {
    let not_working = "Short codes aren't working right now.";
    let both = [
        (6, "Too many tries from your network. Wait 10 minutes, or use a long code."),
        (9, "Update Omoio to use short codes, or use a long code."),
        (10, "You and your friend have different versions of Omoio. Update both, or use a long code."),
    ];
    let start = |why: u8, host: String, friend: String| {
        let at = StandIn::new(move |_| ended(why));
        let stopped = Hosting::new(at.server(QUICK)).stopped();
        assert_eq!(stopped.words(), host, "{why} to a host");
        assert_eq!(stopped.can(), [Can::Long]);
        let joining = Joining::new(at.server(QUICK), "001-000-01J", MIA);
        assert_eq!(joining.stopped().words(), friend, "{why} to a friend");
        // It was over already, so nobody says so once more.
        std::thread::sleep(Duration::from_millis(100));
        assert_eq!(at.kinds(), [1, 3]);
    };
    for (why, words) in both {
        start(why, words.into(), words.into());
    }
    for why in [7, 11, 12, 255] {
        start(why, format!("{not_working} Use a long code instead."), format!("{not_working} Ask your friend for a long code."));
    }
    start(
        8,
        "Short codes are switched off for now. Use a long code instead.".into(),
        "Short codes are switched off for now. Ask your friend for a long code.".into(),
    );

    for (why, host, friend) in [
        // An older server also says this if the code expired between polls.
        (
            1,
            if cfg!(windows) { "The code stopped working before you were connected." } else { "The code stopped working. Make a new one." },
            FriendStopped::CodeStopped,
        ),
        (4, "MarkerMia left before you were connected.", FriendStopped::StoppedAnswering),
        (5, "MarkerMia waited, but the time ran out.", FriendStopped::NoAnswer),
    ] {
        let (at, rooms) = rooms();
        let (hosting, joining, _) = up_to_asked(&at);
        rooms.end_all(why);
        let stopped = hosting.stopped();
        assert_eq!(stopped.words(), host);
        assert_eq!(stopped.can(), [Can::Code]);
        let stopped = joining.stopped();
        assert_eq!(stopped, friend);
        if why == 1 {
            assert_eq!(stopped.words(), "That code stopped working. Ask your friend for a new one.");
        }
    }
}

#[test]
fn a_server_that_starts_again_gives_the_host_a_new_code() {
    let (at, rooms) = rooms();
    let hosting = Hosting::new(at.server(QUICK));
    for _ in 0..2 {
        hosting.code();
        rooms.end_all(1);
    }
    let (_, after) = hosting.code();
    assert!(after == Some(Spoiled::Stopped));
    rooms.end_all(1);
    // It counts as well, or a server could have codes made for ever.
    assert!(hosting.stopped() == HostStopped::ThreeSpoiled);
}

#[test]
fn reaching_the_codes_deadline_during_a_request_counts_as_expiring() {
    let at = StandIn::new(|_| Says::Silence);
    let server = at.server(Times { again_in_all: Duration::ZERO, ..QUICK });
    let request = Request::Wait(2).write(&[0; 16]);
    block_on(async {
        let until = Instant::now() + Duration::from_millis(200);
        assert!(matches!(server.ask(&request, QUICK.held, until).await, Err(Fault::Time)));
    });
}

/// The host's own clock, against a server that never says it is over.
/// Fails when the 8 minutes, the 10, or the time to prove the code aren't
/// kept here.
#[test]
fn the_time_runs_out_by_this_pcs_clock() {
    let short = Times { join: Duration::from_millis(1500), ..QUICK };
    let (at, _) = rooms();
    let started = Instant::now();
    let stopped = Hosting::new(at.server(short)).stopped();
    assert!(stopped == HostStopped::RanOut);
    assert!((1500..4000).contains(&started.elapsed().as_millis()), "{:?}", started.elapsed());
    assert_eq!(at.told_why(), Some(4));

    // A friend came, and the host went for coffee.
    let short = Times { all: Duration::from_secs(5), ..QUICK };
    let (at, _) = rooms();
    let hosting = Hosting::new(at.server(short));
    let joining = Joining::new(at.server(short), &hosting.code().0, MIA);
    hosting.asked();
    assert_eq!(hosting.stopped().words(), "MarkerMia waited, but the time ran out.");
    assert_eq!(joining.stopped(), FriendStopped::NoAnswer);

    // Someone joined, and then said nothing.
    let at = StandIn::new(|request| match (request[3], request.get(20)) {
        (1, _) => answer(0x81, &[1, 0]),
        (2, Some(0)) => answer(0x83, &meet::Friend::new(&Short::new(1).unwrap()).unwrap().1),
        (8, _) => answer(0x88, &[]),
        _ => answer(0x82, &[]),
    });
    let hosting = Hosting::new(at.server(Times { proved: Duration::from_millis(300), ..QUICK }));
    hosting.code();
    let shown = Instant::now();
    assert!(hosting.code().1 == Some(Spoiled::Stopped));
    assert!(shown.elapsed() < Duration::from_secs(10), "{:?}", shown.elapsed());
    hosting.press(Press::Cancel);
    hosting.stopped();
}

/// A server that never holds a request and never says anything can't have
/// this PC ask without a rest, or for ever.
#[test]
fn nothing_yet_for_ever_ends() {
    let at = StandIn::new(|request| if request[3] == 8 { answer(0x88, &[]) } else { answer(0x82, &[]) });
    let times = Times { answered: Duration::from_secs(1), rest: Duration::from_millis(100), ..QUICK };
    let joining = Joining::new(at.server(times), "001-000-01J", MIA);
    assert_eq!(joining.stopped(), FriendStopped::StoppedAnswering);
    assert!((2..=12).contains(&at.heard().len()), "{} requests in a second", at.heard().len());
}

/// Fails when a lost request isn't sent again, or isn't the same.
#[test]
fn a_lost_connection_is_tried_again_with_the_same_bytes() {
    let rooms = Rooms::new(HOLD);
    let lost = Arc::new(AtomicUsize::new(0));
    let (behind, losing) = (rooms.clone(), lost.clone());
    // Every other request does arrive, but its answer never does.
    let at = StandIn::new(move |request| {
        let said = behind.says(request);
        if losing.fetch_add(1, Ordering::Relaxed).is_multiple_of(2) { Says::Cut } else { said }
    });
    let (hosting, joining, _) = up_to_asked(&at);
    hosting.press(Press::LetIn);
    let (approved, mut presses) = hosting.done.join().unwrap();
    let approved = approved.unwrap_or_else(|why| panic!("{}", why.words()));
    let replied = std::thread::spawn(move || block_on(approved.invite(&invite(), &mut presses)));
    joining.done.join().unwrap().unwrap_or_else(|why| panic!("{why:?}")).reply(&reply()).unwrap();
    assert!(replied.join().unwrap().is_ok_and(|got| got == reply()));
    assert!(lost.load(Ordering::Relaxed) > 8);
    // However often a message went, it was one message.
    for kind in [1, 3, 4, 5, 6, 7] {
        let sent: std::collections::HashSet<Vec<u8>> =
            at.heard().into_iter().filter(|(_, body)| body[3] == kind).map(|(_, body)| body).collect();
        assert_eq!(sent.len(), 1, "kind {kind}");
    }

    // And when it never comes back.
    let (at, _) = self::rooms();
    let (hosting, joining, _) = up_to_asked(&at);
    at.go();
    let stopped = hosting.stopped();
    assert_eq!(stopped.words(), LOST);
    // Some networks cut every wait short, and each new code ends the same way.
    assert_eq!(stopped.can(), [Can::Code, Can::Long]);
    assert_eq!(joining.stopped(), FriendStopped::Lost);
    assert!(FriendStopped::Lost.words().contains("long code"));
}

/// The connection kept from the last code has died without a sign, as when a
/// VPN was switched on since. A new one works.
/// Fails when the first request has only the one connection to wait for.
#[test]
fn a_dead_connection_from_before_costs_seconds_and_no_code() {
    for joins in [false, true] {
        let dead = Arc::new(AtomicUsize::new(0));
        let swallow = dead.clone();
        let at = StandIn::new(move |request| match request[3] {
            1 | 3 if swallow.load(Ordering::Relaxed) == 1 => {
                swallow.store(2, Ordering::Relaxed);
                Says::Silence
            }
            1 => answer(0x81, &[1, 0]),
            3 => ended(1),
            8 => answer(0x88, &[]),
            _ => answer(0x82, &[]),
        });
        let server = at.server(TIMES);
        assert!(block_on(server.once(&Request::End(End::Left).write(&[9; 16]))).is_ok());
        dead.store(1, Ordering::Relaxed);
        let started = Instant::now();
        if joins {
            assert_eq!(Joining::new(server, "001-000-01J", MIA).stopped(), FriendStopped::NoSuchCode);
        } else {
            let hosting = Hosting::new(server);
            hosting.code();
            hosting.press(Press::Cancel);
            hosting.stopped();
        }
        assert!(started.elapsed() < Duration::from_secs(4), "{:?}", started.elapsed());
        // However often it is sent, it is one request to the server.
        let kind = if joins { 3 } else { 1 };
        let sent: std::collections::HashSet<_> = at.heard().into_iter().filter(|(_, body)| body[3] == kind).collect();
        assert_eq!(sent.len(), 1);
    }
}

/// What isn't our server says so within seconds, with the times Omoio uses.
/// Fails when the time for the start is taken away.
#[test]
fn a_server_that_is_gone_or_silent_is_told_within_seven_seconds() {
    let page = |status: &str| Says::Raw(http(status, "text/html", b"<html><body>Sign in to the hotel's network</body></html>"));
    let gone = StandIn::new(|_| Says::Cut);
    gone.go();
    std::thread::sleep(Duration::from_millis(200));
    let servers = [
        ("gone", gone),
        ("silent", StandIn::new(|_| Says::Silence)),
        ("hangs up", StandIn::new(|_| Says::Cut)),
        ("a page", StandIn::new(move |_| page("200 OK"))),
        ("500", StandIn::new(move |_| page("500 Internal Server Error"))),
        ("an empty 404", StandIn::new(|_| Says::Raw(http("404 Not Found", CONTENT_TYPE, b"")))),
        ("an empty 503", StandIn::new(|_| Says::Raw(http("503 Service Unavailable", CONTENT_TYPE, b"")))),
        ("our answer with a 500", StandIn::new(|_| Says::Raw(http("500 Oh", CONTENT_TYPE, &[0x4f, 0x4d, 1, 0x81, 1, 0])))),
        ("our answer as a page", StandIn::new(|_| Says::Raw(http("200 OK", "text/html", &[0x4f, 0x4d, 1, 0x81, 1, 0])))),
    ];
    std::thread::scope(|all| {
        for (what, at) in &servers {
            all.spawn(move || {
                let started = Instant::now();
                let Hosting { says, press: _press, done } = Hosting::new(at.server(TIMES));
                let stopped = done.join().unwrap().0.err().unwrap();
                assert_eq!(stopped.words(), "Short codes aren't working right now. Use a long code instead.", "{what}");
                assert!(says.try_recv().is_err(), "{what}: a code was shown first");
                assert!(started.elapsed() < Duration::from_secs(7), "{what}: {:?}", started.elapsed());
            });
            all.spawn(move || {
                let started = Instant::now();
                let stopped = Joining::new(at.server(TIMES), "001-000-01J", MIA).stopped();
                assert_eq!(stopped.words(), "Short codes aren't working right now. Ask your friend for a long code.", "{what}");
                assert!(started.elapsed() < Duration::from_secs(7), "{what}: {:?}", started.elapsed());
            });
        }
    });
}

/// Fails when redirects are allowed.
#[test]
fn a_redirect_is_not_followed() {
    let elsewhere = StandIn::new(|_| answer(0x81, &[1, 0]));
    for status in ["301 Moved", "302 Found", "307 Temporary", "308 Permanent"] {
        let to = format!("HTTP/1.1 {status}\r\nLocation: {}\r\nContent-Length: 0\r\n\r\n", elsewhere.address);
        let at = StandIn::new(move |_| Says::Raw(to.clone().into_bytes()));
        // It trusts the other one, so only the redirect stands in the way.
        let both = [&at.certificate, &elsewhere.certificate].map(|der| reqwest::Certificate::from_der(der).unwrap());
        let trusting = Server::new(&at.address, reqwest::Client::builder().tls_certs_only(both), QUICK).unwrap();
        assert!(Hosting::new(trusting).stopped() == HostStopped::Server(NotOn::NotWorking));
        assert!(!at.heard().is_empty());
    }
    assert!(elsewhere.heard().is_empty());
}

/// Fails when the certificate isn't checked, or plain HTTP is allowed.
#[test]
fn an_unknown_certificate_and_plain_http_are_refused() {
    let (at, _) = rooms();
    let another = StandIn::new(|_| Says::Cut);
    let stopped = Hosting::new(at.server_that_trusts(&another, QUICK)).stopped();
    assert!(stopped == HostStopped::Server(NotOn::NotWorking));
    // As Omoio is, which trusts what Windows does.
    let as_shipped = Server::new(&at.address, reqwest::Client::builder(), QUICK).unwrap();
    assert!(Hosting::new(as_shipped).stopped() == HostStopped::Server(NotOn::NotWorking));
    assert!(at.heard().is_empty());

    let plain = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    plain.set_nonblocking(true).unwrap();
    let address = format!("http://{}/meet", plain.local_addr().unwrap());
    let server = Server::new(&address, reqwest::Client::builder(), QUICK).unwrap();
    assert!(Hosting::new(server).stopped() == HostStopped::Server(NotOn::NotWorking));
    assert!(plain.accept().is_err(), "it was connected to");
}

/// Fails when the size isn't bounded: each of these goes on for ever, or
/// says it is long and then keeps this PC waiting.
#[test]
fn a_long_answer_is_refused_before_it_is_over() {
    let ours = "HTTP/1.1 200 OK\r\nContent-Type: application/x-omoio-meet\r\n";
    let head = |with: &str| format!("{ours}{with}\r\n\r\n").into_bytes();
    let (said_length, in_parts) = (head("Content-Length: 1048576"), head("Transfer-Encoding: chunked"));
    let until_closed = head("Connection: close");
    let at = [
        StandIn::new(move |_| Says::Raw(said_length.clone())),
        StandIn::new(move |_| Says::Endless(in_parts.clone(), b"8\r\nOM......\r\n")),
        StandIn::new(move |_| Says::Endless(until_closed.clone(), b"OM......")),
        // One byte over the longest, whole.
        StandIn::new(|_| Says::Raw(http("200 OK", CONTENT_TYPE, &[0; 453]))),
    ];
    for (which, at) in at.iter().enumerate() {
        let server = at.server(QUICK);
        let answer = block_on(async { timeout(Duration::from_secs(4), server.once(&[0; 20])).await });
        assert!(matches!(answer, Ok(Err(Fault::NotOurs))), "{which}");
    }
}

/// Our answers at the wrong moment, and noise, to both sides at each step.
/// Fails on any panic, and on anyone being let in.
#[test]
fn a_server_that_talks_nonsense_gets_nowhere() {
    let sizes = [(0x81, 2), (0x82, 0), (0x83, 96), (0x84, 320), (0x85, 144), (0x86, 448), (0x87, 448), (0x88, 0), (0x89, 1), (0x8a, 9)];
    let seed = Mutex::new(Dice(77));
    let at = StandIn::new(move |request| {
        let mut dice = seed.lock().unwrap();
        // Mostly the right start, so that the later steps are reached.
        let (kind, size) = match (request[3], dice.roll(3)) {
            (1, 1..) => (0x81, 2),
            (3, 1..) => (0x82, 0),
            _ => sizes[dice.roll(sizes.len())],
        };
        let mut fields: Vec<u8> = (0..size).map(|_| dice.roll(256) as u8).collect();
        if kind == 0x81 {
            fields[1] &= 0x7f;
        }
        answer(kind, &fields)
    });
    let times = Times { join: Duration::from_millis(300), answered: Duration::from_millis(300), proved: Duration::from_millis(300), rest: Duration::from_millis(1), all: Duration::from_millis(900), ..QUICK };
    std::thread::scope(|all| {
        for _ in 0..4 {
            all.spawn(|| {
                for _ in 0..40 {
                    let hosting = Hosting::new(at.server(times));
                    let joining = Joining::new(at.server(times), &Short::new(5).unwrap().show(), MIA);
                    hosting.stopped();
                    joining.stopped();
                }
            });
        }
    });
    assert!(at.heard().len() > 300, "{}", at.heard().len());
}

struct Dice(u64);

impl Dice {
    fn roll(&mut self, sides: usize) -> usize {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (self.0 >> 33) as usize % sides
    }
}

/// The server dies as the friend replies. She goes on to open the path.
/// Fails when the reply is waited for.
#[test]
fn the_server_going_away_after_the_reply_changes_nothing() {
    let rooms = Rooms::new(HOLD);
    let behind = rooms.clone();
    let at = StandIn::new(move |request| if request[3] == 7 { Says::Silence } else { behind.says(request) });
    let (hosting, joining, _) = up_to_asked(&at);
    hosting.press(Press::LetIn);
    let (approved, mut presses) = hosting.done.join().unwrap();
    let approved = approved.unwrap_or_else(|why| panic!("{}", why.words()));
    let replied = std::thread::spawn(move || block_on(approved.invite(&invite(), &mut presses)));
    let let_in = joining.done.join().unwrap().unwrap_or_else(|why| panic!("{why:?}"));
    let started = Instant::now();
    assert!(let_in.reply(&reply()).is_ok());
    assert!(started.elapsed() < Duration::from_millis(500), "{:?}", started.elapsed());
    // The host has no address to go to, so it can't go on, and says so.
    assert_eq!(replied.join().unwrap().err().unwrap().words(), LOST);
}

/// A host with the right code that sends something else than an invite.
#[test]
fn an_invite_that_cannot_be_read_ends_it() {
    let (at, _) = rooms();
    let (hosting, joining, _) = up_to_asked(&at);
    hosting.press(Press::LetIn);
    let (approved, mut presses) = hosting.done.join().unwrap();
    let approved = approved.unwrap_or_else(|why| panic!("{}", why.words()));
    // An invite with nowhere to go to can be written and not read.
    let nowhere = Invite { at: Vec::new(), ..invite() };
    let replied = std::thread::spawn(move || block_on(approved.invite(&nowhere, &mut presses)));
    assert_eq!(joining.stopped(), FriendStopped::Lost);
    assert_eq!(at.told_why(), Some(4));
    assert_eq!(replied.join().unwrap().err().unwrap().words(), "MarkerMia left before you were connected.");
}

/// With no address in the build no short code is offered, and one that is
/// put there has to be the right form.
#[test]
fn short_codes_are_offered_only_with_a_server_in_the_build() {
    assert_eq!(server().is_some(), SERVER.is_some());
    assert!(SERVER.is_none_or(|at| at.starts_with("https://") && at.ends_with(".workers.dev/meet")));
}

/// Codes, names, addresses and keys go through these files.
/// Fails when one of them writes to the log or to a console.
#[test]
fn nothing_is_written_to_a_log() {
    for source in [
        include_str!("../meeting.rs"),
        include_str!("../../core/coop/meet.rs"),
        include_str!("../../core/coop/short.rs"),
        include_str!("../../core/coop/stopped.rs"),
    ] {
        // Only what ships, not the tests at its end.
        let shipped = source.split("mod tests {").next().unwrap();
        for word in ["omoio_log", "println!", "print!", "dbg!", "log::", "std::fs", "panic!", ".unwrap()", ".expect("] {
            assert!(!shipped.contains(word), "{word}");
        }
    }
}

/// Both sides against the server that ships.
mod real;
