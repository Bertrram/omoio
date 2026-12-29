//! The friend's side with every part made up, as host/tests.rs has the
//! host's.

use super::*;
use crate::coop::visitors::tests::trip;
use std::sync::mpsc::channel;
use std::sync::{Arc, Mutex};

#[derive(Default)]
struct World {
    did: Vec<String>,
    said: Vec<FromFriend>,
    state: CoopState,
    held: bool,
}

#[derive(Clone, Default)]
struct Fake(Arc<Mutex<World>>);

impl Parts for Fake {
    fn page(&mut self, message: ToPage) {
        let mut world = self.0.lock().unwrap();
        match message {
            ToPage::Open { port, epoch, fingerprint, .. } => world.did.push(format!("open {epoch} on {port} for {}", &fingerprint[..5])),
            ToPage::Say { text } => world.said.push(words::from_friend(&text).unwrap()),
            ToPage::Figures { mine, .. } => world.did.push(format!("{} with the host", mine.len())),
            ToPage::Duel { now } => world.did.push(now.map_or("no duel".into(), |now| format!("duel, {:?}", now.table.stage))),
            ToPage::Waits { seconds } => world.did.push(format!("waits {seconds}")),
            ToPage::Rest {} => world.did.push("page at rest".into()),
            _ => panic!("the pad and the button don't come this way"),
        }
    }
    fn answer(&mut self, epoch: u16, _: &str, _: &str) {
        self.0.lock().unwrap().did.push(format!("answer {epoch}"));
    }
    fn call(&mut self, what: Option<What>) {
        self.0.lock().unwrap().did.push(what.map_or("call nothing".into(), |what| format!("call {what:?}")));
    }
    fn hide_window(&mut self) {
        self.0.lock().unwrap().did.push("hide".into());
    }
    fn show_window(&mut self, _: Console, title_id: &str, title: &str) {
        self.0.lock().unwrap().did.push(format!("show {title} {title_id}"));
    }
    fn show(&mut self, state: &CoopState) {
        self.0.lock().unwrap().state = state.clone();
    }
    fn pad_held(&self) -> bool {
        self.0.lock().unwrap().held
    }
    fn end(&mut self, said: bool) {
        self.0.lock().unwrap().did.push(if said { "end after a word" } else { "end" }.into());
    }
}

struct Try {
    friend: Friend<Fake>,
    fake: Fake,
    now: Instant,
}

impl Try {
    fn new() -> Try {
        let (fake, now) = (Fake::default(), Instant::now());
        Try { friend: Friend::new(fake.clone(), Name::clean("Mia"), None, now), fake, now }
    }

    fn linked(code: Option<&str>) -> Try {
        let mut one = Try::new();
        one.tell(Told::Linked(Box::new(Linked {
            host: Fingerprint([0xAB; 32]),
            name: Name::clean("Bertram"),
            console: Console::Wii,
            title: "One game".into(),
            port: 77,
            code: code.map(str::to_string),
            no_way: Problem { text: "No way.".into(), can: Vec::new() },
        })));
        one
    }

    fn ready() -> Try {
        let mut one = Try::linked(None);
        one.setup(1);
        one.hears(welcome());
        one.hears(FromHost::Plays { way: Way::Turns, figures: false });
        one
    }

    fn setup(&mut self, epoch: u16) {
        self.tell(Told::Heard(Heard::Setup { epoch, ufrag: "u".into(), pass: "p".into() }));
    }

    fn tell(&mut self, told: Told) {
        self.friend.hear(told, self.now);
        self.friend.look(self.now);
    }

    fn hears(&mut self, word: FromHost) {
        self.tell(Told::Word(serde_json::to_string(&word).unwrap()));
    }

    fn wait(&mut self, ms: u64) {
        self.now += Duration::from_millis(ms);
        self.friend.look(self.now);
    }

    fn state(&self) -> CoopState {
        self.fake.0.lock().unwrap().state.clone()
    }

    fn did(&self) -> Vec<String> {
        std::mem::take(&mut self.fake.0.lock().unwrap().did)
    }

    fn said(&self) -> Vec<FromFriend> {
        std::mem::take(&mut self.fake.0.lock().unwrap().said)
    }

    fn problem(&self) -> String {
        self.state().problem.unwrap().text
    }
}

#[test]
fn a_friend_goes_from_the_code_to_the_picture() {
    let mut one = Try::new();
    assert!(one.state().step == Step::Connecting && one.state().side == Some(Who::Friend));
    one.tell(Told::Waiting);
    assert!(one.state().step == Step::Asked);

    let mut one = Try::linked(None);
    assert!(one.state().step == Step::Connecting && one.state().name.as_deref() == Some("Bertram"));
    one.setup(1);
    one.setup(1);
    one.tell(Told::Answer { epoch: 1, ufrag: "u".into(), pass: "p".into() });
    one.tell(Told::Answer { epoch: 9, ufrag: "u".into(), pass: "p".into() });
    assert_eq!(one.did(), ["open 1 on 77 for AB:AB", "answer 1"]);
    assert!(one.said() == [FromFriend::Hello { v: VERSION, name: "Mia".into() }]);

    let mut one = Try::ready();
    assert!(one.state().step == Step::Ready && one.state().way == Some(Way::Turns));
    one.did();
    one.hears(FromHost::Phase { now: Phase::Waiting });
    assert!(one.did().is_empty(), "no window before there is a game");
    one.hears(FromHost::Phase { now: Phase::Playing });
    one.hears(FromHost::Phase { now: Phase::Menu });
    assert_eq!(one.did(), ["show One game ABCD01"], "once, whatever the host does then");
    assert!(one.state().step == Step::Playing);
}

#[test]
fn the_players_own_light_is_lit_while_they_try_the_pad() {
    let mut early = Try::linked(None);
    early.fake.0.lock().unwrap().held = true;
    early.wait(100);
    assert!(!early.state().friend_pad);

    let mut one = Try::ready();
    assert!(!one.state().friend_pad);
    one.fake.0.lock().unwrap().held = true;
    one.wait(100);
    assert!(one.state().friend_pad);
    one.hears(FromHost::Phase { now: Phase::Playing });
    assert!(!one.state().friend_pad, "the game shows it from here on");
}

#[test]
fn the_code_to_send_back_is_shown_until_the_host_has_it() {
    let mut one = Try::linked(Some("omoio1-B"));
    assert!(one.state().step == Step::Asked && one.state().code.as_deref() == Some("omoio1-B"));
    one.wait(600_000);
    assert!(!one.friend.over, "the host may have used it at the last moment");
    one.setup(1);
    assert!(one.state().code.is_none() && one.state().step == Step::Connecting);

    let mut late = Try::linked(Some("omoio1-B"));
    late.wait(630_000);
    assert!(late.friend.over && late.problem().contains("didn't connect in time"));
}

#[test]
fn a_host_who_is_never_reached_is_given_up() {
    let mut one = Try::linked(None);
    one.wait(28_900);
    assert!(!one.friend.over);
    one.wait(100);
    assert_eq!(one.problem(), "No way.");

    let mut half = Try::linked(None);
    half.setup(1);
    half.wait(30_000);
    assert!(half.problem().contains("finish connecting"));
}

#[test]
fn a_line_that_is_gone_is_waited_for_a_minute() {
    let mut one = Try::ready();
    one.hears(FromHost::Phase { now: Phase::Playing });
    one.tell(Told::Heard(Heard::Down));
    assert!(one.state().step == Step::Waiting && one.state().seconds_left == Some(60));
    one.wait(10_000);
    one.tell(Told::Heard(Heard::Up { rtt_us: 1 }));
    assert!(one.state().step == Step::Playing && one.state().seconds_left.is_none());
    // The host makes a new connection, and the page says hello on it.
    one.did();
    one.said();
    one.setup(2);
    assert_eq!(one.did(), ["open 2 on 77 for AB:AB"]);
    assert!(matches!(one.said()[..], [FromFriend::Hello { .. }]));
    one.tell(Told::Heard(Heard::Down));
    one.wait(60_000);
    assert!(one.friend.over && one.problem().contains("Lost the connection"));
}

#[test]
fn why_it_ended_is_said_in_words() {
    for (why, words) in [
        (Why::GameEnded, "Bertram stopped the game."),
        (Why::Removed, "Bertram ended it for you."),
        (Why::Failed, "Bertram ended it."),
    ] {
        let mut one = Try::ready();
        one.did();
        one.said();
        one.hears(FromHost::Bye { why });
        assert_eq!(one.problem(), words);
        assert_eq!(one.did(), ["end"]);
        assert!(one.said().is_empty(), "no answer to a goodbye");
    }
}

#[test]
fn leaving_says_so_and_ends_once() {
    let mut one = Try::ready();
    one.did();
    one.said();
    let (done, ended) = channel();
    one.tell(Told::End(done));
    assert!(ended.try_recv().is_ok());
    assert!(one.said() == [FromFriend::Bye {}] && one.did() == ["end after a word"]);
    assert!(one.state() == CoopState::default());
    one.tell(Told::End(channel().0));
    assert!(one.did().is_empty());

    let mut early = Try::linked(None);
    early.tell(Told::End(channel().0));
    assert!(early.said().is_empty() && early.did() == ["end"]);
}

#[test]
fn the_host_hears_how_slow_it_is_once_a_second() {
    let mut one = Try::ready();
    one.said();
    one.tell(Told::Delay(60));
    one.tell(Told::Delay(61));
    one.wait(1_000);
    one.tell(Told::Delay(120));
    assert!(one.said() == [FromFriend::Delay { ms: 60 }, FromFriend::Delay { ms: 120 }]);
    assert!(one.state().line == Some(Line::Slow));
    one.tell(Told::Delay(90));
    assert!(one.state().line == Some(Line::Slow), "not yet well under");
    one.tell(Told::Delay(70));
    assert!(one.state().line == Some(Line::Good));
}

#[test]
fn the_host_hears_that_no_picture_comes_and_only_that() {
    let mut one = Try::ready();
    one.said();
    let of = |how: &str| {
        let text = format!(r#"{{"how":"{how}","seconds":4,"pictures":{{"packets":9,"received":5,"decoded":3,"whole":1,"asked":2}}}}"#);
        serde_json::from_str::<Stands>(&text).unwrap()
    };
    one.tell(Told::Stands(of("undecoded")));
    one.tell(Told::Stands(of("back")));
    assert!(one.said().is_empty());
    one.tell(Told::Stands(of("none")));
    assert!(one.said() == [FromFriend::NoPicture {}]);
    assert_eq!(
        of("none").words(),
        "the picture of a friend's game: none came for 4 s, though the line is there (9 packets, 5 pictures, 3 decoded, 1 of them whole, 2 asked for)"
    );
}

#[test]
fn the_page_can_pass_on_nothing_but_the_hosts_words() {
    let mut one = Try::ready();
    let before = one.state();
    for text in ["", "{}", r#"{"t":"hello","v":1,"name":"x"}"#, r#"{"t":"bye"}"#] {
        one.tell(Told::Word(text.into()));
    }
    assert!(one.state() == before);
}

fn welcome() -> FromHost {
    FromHost::Welcome { v: VERSION, pc: trip(9), name: "B".into(), console: Console::Wii, title_id: "ABCD01".into(), title: "One game".into() }
}

/// One figure is with the host, in slot 1.
fn brought(name: &str) -> (Try, std::path::PathBuf) {
    use crate::core::figure_data::tests::made;
    let data = super::super::visitors::tests::scratch(&format!("friend-{name}"));
    let path = data.join("figures").join("Bash.sky");
    std::fs::create_dir_all(data.join("figures")).unwrap();
    std::fs::write(&path, made(4, 0)).unwrap();
    let mut one = Try::ready();
    one.friend.trip = Some(Trip::new(data.clone()));
    one.hears(welcome());
    one.said();
    one.tell(Told::Put(path.clone()));
    assert!(one.friend.trip.as_ref().unwrap().is_home(), "not offered in this game");
    one.hears(FromHost::Plays { way: Way::Two, figures: true });
    one.tell(Told::Put(path.clone()));
    assert!(one.friend.trip.as_ref().unwrap().is_home(), "no game yet");
    one.hears(FromHost::Phase { now: Phase::Playing });
    one.said();
    one.tell(Told::Put(path.clone()));
    assert!(matches!(one.said()[..], [FromFriend::Put { ask: 1, .. }]));
    one.hears(FromHost::Done { ask: 1, slot: 1 });
    one.did();
    (one, data)
}

#[test]
fn leaving_waits_until_everything_is_home() {
    use crate::core::coop::words::Bytes;
    use crate::core::figure_data::tests::made;
    let (mut one, data) = brought("leaves");
    let (done, ended) = channel();
    one.tell(Told::End(done));
    let [FromFriend::Off { trip }] = &one.said()[..] else { panic!("not asked back") };
    let trip = trip.clone();
    assert!(ended.try_recv().is_err());
    let mut better = made(4, 0);
    better[0x80] = 5;
    one.hears(FromHost::Version { trip: trip.clone(), version: 1, last: true, figure: Bytes(Box::new(better)) });
    assert!(one.said() == [FromFriend::Have { trip, version: 1 }, FromFriend::Bye {}]);
    assert!(one.friend.over && ended.try_recv().is_ok());
    assert_eq!(std::fs::read(data.join("figures").join("Bash.sky")).unwrap(), better);

    // A host who doesn't answer is waited for only so long.
    let (mut one, silent) = brought("silent");
    let (done, ended) = channel();
    one.tell(Told::End(done));
    one.wait(2_199);
    assert!(!one.friend.over);
    one.wait(1);
    assert!(one.friend.over && ended.try_recv().is_ok());
    assert_eq!(std::fs::read(silent.join("figures").join("Bash.sky")).unwrap(), made(4, 0));

    // And one who ends it isn't.
    let (mut one, ends) = brought("ends");
    one.hears(FromHost::Bye { why: Why::GameEnded });
    assert!(one.friend.over && one.did() == ["0 with the host", "end"]);
    for data in [data, silent, ends] {
        let _ = std::fs::remove_dir_all(data);
    }
}

/// The answer to a figure was lost with the line, so it is sent again.
#[test]
fn what_was_not_answered_is_said_again_on_a_new_connection() {
    let (mut one, data) = brought("again");
    let other = data.join("figures").join("Other.sky");
    std::fs::write(&other, crate::core::figure_data::tests::made(5, 0)).unwrap();
    one.tell(Told::Put(other));
    one.said();
    one.setup(2);
    one.hears(welcome());
    assert!(matches!(one.said()[..], [FromFriend::Hello { .. }, FromFriend::Put { ask: 2, .. }]));
    let _ = std::fs::remove_dir_all(data);
}

#[test]
fn a_duel_the_host_offers_shows_and_can_be_answered() {
    use crate::core::duel_draw::Format;
    let mut one = Try::ready();
    let press = |one: &mut Try, press| {
        let (answer, answered) = channel();
        one.tell(Told::Duel(press, answer));
        answered.recv().unwrap()
    };
    assert!(press(&mut one, DuelPress::Ban(0)).is_err(), "before the game");
    one.hears(FromHost::Phase { now: Phase::Playing });
    one.did();
    one.said();
    let mut host = Table::new(Side::Host);
    for b in host.press(Game::Giants, DuelPress::Start(Format::TwoRandom)).unwrap() {
        one.hears(FromHost::Duel { b });
    }
    assert_eq!(one.did(), ["duel, Banning"]);
    assert!(press(&mut one, DuelPress::Start(Format::TwoRandom)).is_err());
    press(&mut one, DuelPress::Ban(2)).unwrap();
    one.hears(FromHost::Bye { why: Why::GameEnded });
    let said = one.said();
    assert!(said.iter().any(|word| matches!(word, FromFriend::Duel { .. })));
}

/// In the game of a host whose Omoio can hold a session at rest.
fn keeping() -> Try {
    let mut one = Try::ready();
    one.hears(FromHost::Keeps {});
    one.hears(FromHost::Phase { now: Phase::Playing });
    assert!(one.did().contains(&"waits 300".to_string()) && one.said().contains(&FromFriend::Keeps {}));
    one
}

fn left() -> Try {
    let mut one = keeping();
    let (done, ended) = channel();
    one.tell(Told::Leave(done));
    assert!(ended.try_recv().is_ok());
    assert_eq!(one.did(), ["call Rests", "page at rest", "hide"]);
    assert!(one.state().step == Step::Away && one.state().name.as_deref() == Some("Bertram"));
    one
}

#[test]
fn a_player_who_left_comes_back_with_one_press_and_the_same_keys() {
    let mut one = left();
    one.setup(2);
    assert!(one.did().is_empty() && one.state().step == Step::Away, "not before they ask");
    one.tell(Told::Again);
    one.tell(Told::Again);
    assert_eq!(one.did(), ["call Again"]);
    assert!(one.state().step == Step::Asked);
    one.tell(Told::Heard(Heard::Rests));
    assert!(one.state().step == Step::Asked, "the host hasn't said yet");
    one.setup(3);
    assert_eq!(one.did(), ["call nothing", "open 3 on 77 for AB:AB"]);
    one.said();
    one.hears(welcome());
    one.hears(FromHost::Phase { now: Phase::Playing });
    assert_eq!(one.did(), ["show One game ABCD01"]);
    assert!(one.state().step == Step::Playing);
}

/// Let in again, and the line or the player goes before the host has said that
/// the game is on.
#[test]
fn a_player_let_in_again_can_come_back_from_the_start() {
    for leaves in [false, true] {
        let mut one = left();
        one.tell(Told::Again);
        one.setup(2);
        one.hears(welcome());
        assert!(one.state().step == Step::Ready);
        if leaves {
            one.tell(Told::Leave(channel().0));
        } else {
            one.tell(Told::Heard(Heard::Down));
            one.wait(60_000);
        }
        assert!(one.state().step == Step::Away && !one.friend.over);
    }
}

#[test]
fn asking_can_be_stopped_and_stops_by_itself() {
    let mut one = left();
    one.tell(Told::Again);
    one.tell(Told::NotNow);
    assert_eq!(one.did(), ["call Again", "call Rests"]);
    assert!(one.state().step == Step::Away && one.state().problem.is_none());

    one.tell(Told::Heard(Heard::Down));
    one.tell(Told::Again);
    assert!(one.state().step == Step::Connecting);
    one.wait(30_000);
    assert!(one.state().step == Step::Away && one.problem().contains("doesn't answer"));
    one.wait(3_600_000);
    assert!(one.friend.over);
}

#[test]
fn a_line_that_is_gone_in_a_game_is_waited_for_five_minutes_and_then_asked_for() {
    let mut one = keeping();
    one.tell(Told::Heard(Heard::Down));
    assert_eq!(one.state().seconds_left, Some(300));
    one.wait(300_000);
    assert!(one.state().step == Step::Away && !one.friend.over);
    assert_eq!(one.problem(), "Lost the connection to Bertram.");

    // Or the host gave up a moment before.
    let mut host = keeping();
    host.tell(Told::Heard(Heard::Rests));
    assert!(host.state().step == Step::Away);
}

#[test]
fn a_session_at_rest_ends_when_the_host_ends_it_or_the_player_does() {
    for (asks, words) in [(false, "someone else was invited"), (true, "didn't let you in")] {
        let mut one = left();
        if asks {
            one.tell(Told::Again);
        }
        one.did();
        one.tell(Told::Heard(Heard::Bye));
        assert!(one.friend.over && one.problem().contains(words));
        assert_eq!(one.did(), ["end"]);
    }
    let mut one = left();
    one.tell(Told::End(channel().0));
    assert!(one.friend.over && one.state() == CoopState::default());
    let mut twice = left();
    twice.tell(Told::Leave(channel().0));
    assert!(twice.friend.over, "leaving once more is for good");
}

/// An older host's Omoio says nothing of it.
#[test]
fn leaving_an_older_host_is_for_good() {
    let mut one = Try::ready();
    one.hears(FromHost::Phase { now: Phase::Playing });
    one.did();
    one.said();
    one.tell(Told::Leave(channel().0));
    assert!(one.friend.over && one.said() == [FromFriend::Bye {}] && one.did() == ["end after a word"]);
}
