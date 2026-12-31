//! The host's side with every part made up: each test plays what is heard and
//! moves the clock itself.

use super::*;
use crate::coop::meeting::HostSays;
use crate::coop::visitors::tests::trip;
use crate::core::coop::code::Router;
use crate::core::coop::pad;
use crate::core::pad_state::PadState;
use std::sync::mpsc::channel;

/// Everything the session asked of the world outside, in order.
#[derive(Default)]
struct World {
    did: Vec<String>,
    said: Vec<FromHost>,
    states: Vec<CoopState>,
    fails: bool,
    held: bool,
    here: Option<Here>,
    lent: Vec<Lend>,
    fps: u32,
}

#[derive(Clone, Default)]
struct Fake(Arc<Mutex<World>>);

impl Fake {
    fn did(&self, what: impl Into<String>) {
        self.0.lock().unwrap().did.push(what.into());
    }
}

impl Parts for Fake {
    fn press(&mut self, press: Press) {
        self.did(format!("press {press:?}"));
    }
    fn reach(&mut self, _: [u8; 32], _: &Reply, _: u32) {
        self.did("reach");
    }
    fn connect(&mut self, _: &Fingerprint, epoch: u16) -> Result<(), String> {
        self.did(format!("connect {epoch}"));
        if self.0.lock().unwrap().fails { Err("Broken.".into()) } else { Ok(()) }
    }
    fn meet(&mut self, _: &str, _: &str) {
        self.did("meet");
    }
    fn disconnect(&mut self) {
        self.did("disconnect");
    }
    fn say(&mut self, word: &FromHost) {
        self.0.lock().unwrap().said.push(word.clone());
    }
    fn figures(&mut self, friend: &str, job: Job) {
        self.did(match job {
            Job::Put { ask, .. } => format!("put {ask} of {friend}"),
            Job::Make { ask, id, variant } => format!("make {ask}, {id} {variant}, for {friend}"),
            Job::Refuse { ask, .. } => format!("refuse {ask}"),
            Job::Off { trip } => format!("off {}", trip.0[0]),
            Job::Have { trip, version } => format!("have {} {version}", trip.0[0]),
            Job::Owed { mark, host } => format!("owed {} by {}", mark.0[0], host.0[0]),
            Job::Again => "again".into(),
            Job::End { stopping, hears } => format!("home, stopping {stopping}, hears {hears}"),
        });
    }
    fn lend(&mut self, friend: &str, lend: Lend) {
        self.did(match &lend {
            Lend::On(files) => format!("lend {} of {friend}", files.iter().flatten().count()),
            Lend::Off { over } => format!("take back, over {over}"),
        });
        self.0.lock().unwrap().lent.push(lend);
    }
    fn send(&mut self, setting: Setting, _: u32) {
        self.0.lock().unwrap().fps = setting.fps;
    }
    fn capture(&mut self, window: isize, pid: u32) {
        self.did(format!("capture {window} of {pid}"));
    }
    fn pad_held(&mut self) -> bool {
        self.0.lock().unwrap().held
    }
    fn plays_on(&self) -> Option<String> {
        Some("PS5 Controller".into())
    }
    fn here(&mut self, _: isize) -> Here {
        self.0.lock().unwrap().here.unwrap_or(Here { in_front: true, asked: true, another: false })
    }
    fn show(&mut self, state: &CoopState) {
        self.0.lock().unwrap().states.push(state.clone());
    }
    fn rest(&mut self) {
        self.did("rest");
    }
    fn end(&mut self, said: bool) {
        self.did(if said { "end after a word" } else { "end" });
    }
    fn clock_us(&self) -> u64 {
        42
    }
}

struct Try {
    host: Host<Fake>,
    fake: Fake,
    pad: Arc<FriendPad>,
    turns: Arc<Mutex<Turns>>,
    now: Instant,
}

const ON: Game = Game::On { window: 9, pid: 7, phase: Phase::Playing };

impl Try {
    fn new(way: Way) -> Try {
        Try::into(way, Game::NotOn)
    }

    fn into(way: Way, game: Game) -> Try {
        let about = About {
            pc: trip(9),
            me: Name::clean("Bertram"),
            console: Console::Wii,
            title_id: "ABCD01".into(),
            title: "One game".into(),
            way,
            figures: false,
            duels: None,
            seat: "Player 2 has a controller.".into(),
        };
        let (fake, pad, turns) = (Fake::default(), Arc::<FriendPad>::default(), Arc::<Mutex<Turns>>::default());
        let host = Host::new(fake.clone(), about, pad.clone(), turns.clone(), game);
        Try { host, fake, pad, turns, now: Instant::now() }
    }

    /// `way` with a friend who is ready.
    fn ready(way: Way) -> Try {
        let mut one = Try::new(way);
        one.link(Place::Elsewhere);
        one.arrives();
        assert!(one.state().step == Step::Ready);
        one
    }

    fn playing(way: Way) -> Try {
        let mut one = Try::ready(way);
        one.tell(Told::Game(Game::Starting));
        one.tell(Told::Game(ON));
        assert!(one.state().step == Step::Playing);
        one
    }

    fn link(&mut self, place: Place) {
        let invite = invite(place);
        self.tell(Told::Met(Box::new((invite, reply()))));
    }

    fn arrives(&mut self) {
        self.tell(Told::Heard(Heard::Up { rtt_us: 1 }));
        self.greets();
    }

    /// The connection that was made comes to be.
    fn greets(&mut self) {
        let epoch = self.epoch();
        self.tell(Told::Said(epoch, Said::Connected));
        self.says(FromFriend::Hello { v: VERSION, name: "Someone else".into() });
    }

    fn epoch(&self) -> u16 {
        match &self.host.stage {
            Stage::Linked(linked) => linked.epoch,
            _ => panic!("not linked"),
        }
    }

    fn tell(&mut self, told: Told) {
        self.host.hear(told, self.now);
        self.host.look(self.now);
    }

    fn says(&mut self, word: FromFriend) {
        let text = serde_json::to_string(&word).unwrap();
        self.tell(Told::Said(self.epoch(), Said::Ctl(text)));
    }

    fn wait(&mut self, ms: u64) {
        self.now += Duration::from_millis(ms);
        self.host.look(self.now);
    }

    fn state(&self) -> CoopState {
        self.fake.0.lock().unwrap().states.last().unwrap().clone()
    }

    fn did(&self) -> Vec<String> {
        std::mem::take(&mut self.fake.0.lock().unwrap().did)
    }

    fn said(&self) -> Vec<FromHost> {
        std::mem::take(&mut self.fake.0.lock().unwrap().said)
    }

    fn problem(&self) -> (String, Vec<Can>) {
        let problem = self.state().problem.unwrap();
        (problem.text, problem.can)
    }

    fn is_over(&self) -> bool {
        matches!(self.host.stage, Stage::Over)
    }

    /// The host passes the controller to a friend whose pad is heard.
    fn passes(&mut self) {
        self.pad.hear(&pad::write(&PadState::rest(), false, 1), self.now);
        self.turns.lock().unwrap().pass(Turn::Friend);
        self.tell(Told::Look);
    }

    /// The friend holds a button.
    fn presses(&self, number: u32) -> bool {
        let state = PadState { buttons: 1, ..PadState::rest() };
        self.pad.hear(&pad::write(&state, false, number), self.now);
        self.pad.state(self.now) != PadState::rest()
    }
}

fn invite(place: Place) -> Invite {
    Invite {
        place,
        router: Router::Keeps,
        secret: [3; 16],
        key: Fingerprint([1; 32]),
        console: Console::Wii,
        title: "One game".into(),
        name: Name::clean("Bertram"),
        at: vec!["203.0.113.7:1000".parse().unwrap()],
    }
}

fn reply() -> Reply {
    Reply { router: Router::Keeps, key: Fingerprint([2; 32]), name: Name::clean("Mia"), at: vec!["198.51.100.8:2000".parse().unwrap()] }
}

fn paste(one: &mut Try, text: String) -> Result<(), String> {
    let (answer, answered) = channel();
    one.tell(Told::Pasted(text, answer));
    answered.recv().unwrap()
}

#[test]
fn a_short_code_goes_from_the_code_to_the_friend_being_ready() {
    let mut one = Try::new(Way::Two);
    assert!(one.state().step == Step::Inviting && one.state().code.is_none(), "still being made");
    let until = one.now + Duration::from_secs(480);
    one.tell(Told::Says(HostSays::Code { code: "ABCD".into(), until, after: None }));
    assert_eq!((one.state().code.as_deref(), one.state().seconds_left), (Some("ABCD"), Some(480)));
    one.tell(Told::Says(HostSays::Asked(Name::clean("Mia"))));
    assert!(one.state().step == Step::Asked && one.state().name.as_deref() == Some("Mia"));
    assert!(one.did().is_empty(), "no address is looked for before the host has said yes");
    one.tell(Told::LetIn);
    one.tell(Told::LetIn);
    assert_eq!(one.did(), ["press LetIn"], "once");
    one.link(Place::Elsewhere);
    assert!(one.state().step == Step::Connecting && one.state().code.is_none());
    one.arrives();
    assert_eq!(one.did(), ["reach", "connect 1"]);
    assert!(one.state().step == Step::Ready);
    assert_eq!(one.state().name.as_deref(), Some("Mia"), "never what the friend's side says of itself later");
    let said = one.said();
    assert!(matches!(&said[0], FromHost::Welcome { name, title, .. } if name == "Bertram" && title == "One game"));
    assert!(matches!(said[1], FromHost::Plays { way: Way::Two, figures: false }));
    assert!(matches!(said[2], FromHost::Keeps {}));
    assert!(matches!(said[3], FromHost::Phase { now: Phase::Waiting }) && said.len() == 4);
}

#[test]
fn a_long_code_works_once_for_ten_minutes_and_with_its_own_reply_only() {
    let mut one = Try::new(Way::Two);
    assert!(paste(&mut one, code::write_reply(&reply(), &[3; 16])).is_err(), "no code yet");
    one.tell(Told::Made(Box::new(invite(Place::Elsewhere))));
    assert_eq!(one.state().seconds_left, Some(600));
    let other = paste(&mut one, code::write_reply(&reply(), &[4; 16])).unwrap_err();
    assert_eq!(other, unreadable(code::Unreadable::WrongInvite, true));
    let own = one.state().code.unwrap();
    assert!(paste(&mut one, own).is_err(), "the invite itself");
    assert!(paste(&mut one, "hello".into()).is_err());
    assert!(one.state().step == Step::Inviting, "and the code still works");

    let text = code::write_reply(&reply(), &[3; 16]);
    paste(&mut one, text.clone()).unwrap();
    assert!(one.state().step == Step::Asked && one.did().is_empty(), "nobody is reached before Let in");
    assert!(paste(&mut one, text.clone()).is_err(), "used");
    one.tell(Told::LetIn);
    assert_eq!(one.did(), ["reach"]);
    assert!(paste(&mut one, text).is_err(), "used");

    let mut late = Try::new(Way::Two);
    late.tell(Told::Made(Box::new(invite(Place::Elsewhere))));
    late.wait(599_000);
    assert!(!late.is_over());
    late.wait(1_000);
    assert!(late.is_over() && late.problem().1 == [Can::Long, Can::Code]);
    assert!(paste(&mut late, code::write_reply(&reply(), &[3; 16])).is_err());
}

#[test]
fn someone_turned_away_reaches_nothing() {
    let mut one = Try::new(Way::Two);
    one.tell(Told::Made(Box::new(invite(Place::Elsewhere))));
    paste(&mut one, code::write_reply(&reply(), &[3; 16])).unwrap();
    one.tell(Told::DontLetIn);
    assert!(one.is_over() && one.problem().0.starts_with("You didn't let Mia in"), "and the host knows the code is used");
    assert_eq!(one.problem().1, [Can::Long, Can::Code]);
    assert_eq!(one.did(), ["end"]);

    let mut short = Try::new(Way::Two);
    short.tell(Told::Says(HostSays::Asked(Name::clean("Mia"))));
    short.tell(Told::DontLetIn);
    assert_eq!(short.did(), ["press DontLetIn"]);
}

#[test]
fn two_pcs_that_never_meet_say_why_within_half_a_minute() {
    let mut one = Try::new(Way::Two);
    one.link(Place::Elsewhere);
    one.wait(23_900);
    assert!(!one.is_over());
    one.wait(100);
    let (text, can) = one.problem();
    assert!(text.starts_with("Couldn't connect. Try with Mia as the host.") && text.contains("Tailscale"), "{text}");
    assert_eq!(can, [Can::Swap, Can::Again, Can::Home], "there is a button for what is said");

    let mut home = Try::new(Way::Two);
    home.link(Place::Home);
    home.wait(30_000);
    assert!(!home.problem().0.contains("Tailscale") && !home.problem().1.contains(&Can::Home));

    let mut same = Try::new(Way::Two);
    let mut answer = reply();
    answer.at = invite(Place::Elsewhere).at;
    same.tell(Told::Met(Box::new((invite(Place::Elsewhere), answer))));
    same.wait(30_000);
    assert_eq!(same.problem().1, [Can::Home]);
}

#[test]
fn a_stranger_who_answers_is_tried_three_times_and_gets_nothing() {
    let mut one = Try::new(Way::Two);
    one.link(Place::Elsewhere);
    one.tell(Told::Heard(Heard::Up { rtt_us: 1 }));
    for epoch in 1..=3 {
        one.tell(Told::Said(epoch, Said::Closed("refused")));
    }
    assert!(one.is_over());
    assert!(one.problem().0.contains("isn't Mia's"));
    assert!(one.said().is_empty());
}

#[test]
fn a_line_that_breaks_off_at_once_each_time_isnt_made_for_ever() {
    let mut one = Try::ready(Way::Two);
    for _ in 1..3 {
        let epoch = one.epoch();
        one.tell(Told::Said(epoch, Said::Closed("gone")));
        one.greets();
    }
    let epoch = one.epoch();
    one.tell(Told::Said(epoch, Said::Closed("gone")));
    assert_eq!(one.problem().0, "The connection to Mia broke off again and again. Try again with a new code.");
    assert!(one.is_over());
}

#[test]
fn a_line_that_held_a_while_is_made_again_however_often_it_breaks() {
    let mut one = Try::ready(Way::Two);
    for _ in 0..8 {
        one.wait(11_000);
        let epoch = one.epoch();
        one.tell(Told::Said(epoch, Said::Closed("gone")));
        one.greets();
    }
    assert!(!one.is_over());
}

/// Making the connection again would let the flood go on.
#[test]
fn a_friend_who_is_cut_off_isnt_connected_again() {
    let mut one = Try::playing(Way::Turns);
    one.turns.lock().unwrap().pass(Turn::Friend);
    one.did();
    let epoch = one.epoch();
    one.tell(Told::Said(epoch, Said::CutOff("too much")));
    assert!(one.is_over());
    assert_eq!(one.did(), ["end"]);
    assert_eq!(one.turns.lock().unwrap().now(), Turn::Host);
    assert_eq!(one.problem(), ("Mia's PC sent more than Omoio does, so Omoio ended the session.".into(), vec![Can::Again]));
}

#[test]
fn another_version_of_omoio_is_told_so() {
    let mut one = Try::new(Way::Two);
    one.link(Place::Elsewhere);
    one.tell(Told::Heard(Heard::Up { rtt_us: 1 }));
    one.says(FromFriend::Hello { v: VERSION + 1, name: "Mia".into() });
    assert!(one.is_over() && one.problem().0.contains("different versions"));
}

#[test]
fn nothing_counts_before_hello_and_a_ping_is_answered_always() {
    let mut one = Try::into(Way::Turns, ON);
    one.link(Place::Elsewhere);
    one.tell(Told::Heard(Heard::Up { rtt_us: 1 }));
    one.says(FromFriend::AskTurn {});
    one.says(FromFriend::Delay { ms: 5 });
    one.says(FromFriend::Ping { n: 1, at: 2 });
    assert!(!one.state().asked && one.state().delay_ms.is_none());
    assert!(one.said() == [FromHost::Pong { n: 1, at: 2, host_at: 42 }]);
}

#[test]
fn the_picture_starts_with_the_games_window_and_again_with_a_new_one() {
    let mut one = Try::ready(Way::Two);
    one.did();
    one.said();
    one.tell(Told::Game(Game::Starting));
    assert!(one.did().is_empty() && one.state().step == Step::Ready);
    one.tell(Told::Game(ON));
    one.wait(1_000);
    assert_eq!(one.did(), ["capture 9 of 7"], "once");
    assert!(one.said() == [FromHost::Phase { now: Phase::Playing }]);
    one.tell(Told::Game(Game::On { window: 10, pid: 7, phase: Phase::Playing }));
    assert_eq!(one.did(), ["capture 10 of 7"]);
}

#[test]
fn a_game_that_doesnt_start_leaves_the_friend_waiting_for_the_next_try() {
    let mut one = Try::ready(Way::Turns);
    one.tell(Told::Game(Game::Starting));
    one.tell(Told::Game(Game::NotOn));
    assert!(one.state().step == Step::Ready && !one.is_over());
    one.tell(Told::Game(Game::Starting));
    one.tell(Told::Game(ON));
    assert!(one.state().step == Step::Playing);
}

#[test]
fn the_friends_pad_is_heard_only_while_the_host_plays() {
    let mut one = Try::playing(Way::Two);
    for (at, phase) in [Phase::Menu, Phase::Hidden, Phase::Away].into_iter().enumerate() {
        one.tell(Told::Game(Game::On { window: 9, pid: 7, phase }));
        assert!(!one.presses(at as u32 * 2 + 1), "{phase:?}");
        assert!(one.said().iter().any(|word| *word == FromHost::Phase { now: phase }));
        one.tell(Told::Game(ON));
    }
    one.tell(Told::End(Why::Removed, channel().0));
    assert!(!one.presses(100), "nor once it is over");
}

#[test]
fn the_controller_goes_to_the_friend_and_back() {
    let mut one = Try::playing(Way::Turns);
    assert_eq!(one.state().turn, Some(Turn::Host));
    one.said();
    one.says(FromFriend::GiveBack {});
    one.says(FromFriend::AskTurn {});
    assert!(one.state().asked);
    one.passes();
    assert!(one.state().turn == Some(Turn::Friend) && !one.state().asked);
    one.says(FromFriend::GiveBack {});
    assert_eq!(one.state().turn, Some(Turn::Host));
    assert!(one.said() == [FromHost::Turn { now: Turn::Friend }, FromHost::Turn { now: Turn::Host }]);
    // Asked again within half a minute it is let go by.
    one.says(FromFriend::AskTurn {});
    assert!(!one.state().asked);
    one.wait(30_000);
    one.says(FromFriend::AskTurn {});
    assert!(one.state().asked);
    one.wait(30_000);
    assert!(!one.state().asked, "and not for ever");
}

#[test]
fn a_friend_whose_pad_goes_silent_gives_the_controller_back() {
    let mut one = Try::playing(Way::Turns);
    one.passes();
    one.wait(2_900);
    assert_eq!(one.state().turn, Some(Turn::Friend));
    one.wait(100);
    assert_eq!(one.state().turn, Some(Turn::Host));
    assert!(one.said().contains(&FromHost::Turn { now: Turn::Host }));
    // Heard again, it is still the host's.
    one.pad.hear(&pad::write(&PadState::rest(), false, 2), one.now);
    one.wait(50);
    assert_eq!(one.state().turn, Some(Turn::Host));

    let mut never = Try::playing(Way::Turns);
    never.turns.lock().unwrap().pass(Turn::Friend);
    never.tell(Told::Look);
    assert_eq!(never.state().turn, Some(Turn::Host), "a pad that was never heard gets no turn");
}

#[test]
fn two_players_have_no_turns() {
    let mut one = Try::playing(Way::Two);
    one.says(FromFriend::AskTurn {});
    assert!(one.state().turn.is_none() && !one.state().asked);
    assert!(!one.said().iter().any(|word| matches!(word, FromHost::Turn { .. })));
}

#[test]
fn a_line_that_goes_gives_the_controller_back_and_waits_a_minute() {
    let mut one = Try::playing(Way::Turns);
    one.passes();
    one.tell(Told::Heard(Heard::Down));
    let state = one.state();
    assert!(state.step == Step::Waiting && state.line == Some(Line::Lost) && state.seconds_left == Some(60));
    assert_eq!(state.turn, Some(Turn::Host));
    // Back soon: the same connection, and the host keeps the controller.
    one.did();
    one.wait(1_000);
    one.tell(Told::Heard(Heard::Up { rtt_us: 1 }));
    assert!(one.state().step == Step::Playing && one.state().turn == Some(Turn::Host) && one.did().is_empty());

    // Back after long: a new connection, and only once the friend's page
    // speaks is the friend back.
    one.tell(Told::Heard(Heard::Down));
    one.wait(20_000);
    one.tell(Told::Heard(Heard::Up { rtt_us: 1 }));
    assert_eq!(one.did(), ["connect 2"]);
    assert!(one.state().step == Step::Waiting);
    one.said();
    one.says(FromFriend::Hello { v: VERSION, name: "Mia".into() });
    assert!(one.state().step == Step::Playing && one.state().seconds_left.is_none());
    assert!(one.said().contains(&FromHost::Turn { now: Turn::Host }), "told where things stand");

    one.tell(Told::Heard(Heard::Down));
    one.wait(60_000);
    assert!(one.is_over());
    assert_eq!(one.problem(), ("Mia is gone. The game goes on.".into(), vec![Can::Again]));
}

#[test]
fn a_word_from_an_old_connection_is_nobodys() {
    let mut one = Try::playing(Way::Turns);
    one.tell(Told::Said(9, Said::Ctl(r#"{"t":"bye"}"#.into())));
    one.tell(Told::Said(9, Said::Closed("old")));
    assert!(one.state().step == Step::Playing);
}

#[test]
fn a_friend_can_come_back_into_the_same_running_game() {
    let mut one = Try::into(Way::Two, ON);
    assert!(one.did().is_empty(), "no picture before there is a friend");
    one.link(Place::Elsewhere);
    one.arrives();
    assert!(one.state().step == Step::Playing);
    assert_eq!(one.did(), ["reach", "connect 1", "capture 9 of 7"]);
}

/// However far it got, everything is let go, once.
#[test]
fn ending_at_any_step_leaves_nothing_on() {
    let steps: [fn() -> Try; 6] = [
        || Try::new(Way::Two),
        || {
            let mut one = Try::new(Way::Two);
            one.tell(Told::Says(HostSays::Asked(Name::clean("Mia"))));
            one
        },
        || {
            let mut one = Try::new(Way::Two);
            one.link(Place::Elsewhere);
            one
        },
        || Try::ready(Way::Turns),
        || Try::playing(Way::Turns),
        || {
            let mut one = Try::playing(Way::Turns);
            one.tell(Told::Heard(Heard::Down));
            one.tell(Told::Said(1, Said::Closed("gone")));
            one
        },
    ];
    for (step, make) in steps.into_iter().enumerate() {
        let mut one = make();
        one.turns.lock().unwrap().pass(Turn::Friend);
        one.did();
        one.said();
        let (done, ended) = channel();
        one.tell(Told::End(Why::GameEnded, done));
        assert!(ended.try_recv().is_ok() && one.is_over(), "step {step}");
        let here = matches!(step, 3 | 4);
        assert_eq!(one.did(), [if here { "end after a word" } else { "end" }], "step {step}");
        assert!(one.said() == if here { vec![FromHost::Bye { why: Why::GameEnded }] } else { Vec::new() }, "step {step}");
        // A code nobody used is said to be over. A friend who was there isn't
        // news to the host who stopped the game.
        if step < 3 {
            assert!(one.problem().0.contains("the code doesn't work any more"), "step {step}");
        } else {
            assert!(one.state() == CoopState::default(), "step {step}");
        }
        assert_eq!(one.turns.lock().unwrap().now(), Turn::Host);
        assert!(!one.presses(1_000));
        one.tell(Told::End(Why::GameEnded, channel().0));
        assert!(one.did().is_empty(), "only once");
    }
}

#[test]
fn a_code_that_ends_with_the_game_says_which_it_was() {
    for (game, what) in [(Game::NotOn, "The game started"), (ON, "The game stopped")] {
        let mut one = Try::into(Way::Two, game);
        one.tell(Told::End(Why::GameEnded, channel().0));
        assert!(one.problem().0.starts_with(what), "{}", one.problem().0);
        assert_eq!(one.problem().1, [Can::Code, Can::Long]);
    }
    let mut cancelled = Try::new(Way::Two);
    cancelled.tell(Told::End(Why::Removed, channel().0));
    assert!(cancelled.state() == CoopState::default(), "the host did that");
}

/// The host holds the button for up to a second as they give the controller
/// away, and the friend may leave in that second.
#[test]
fn the_controller_is_never_given_to_a_friend_who_has_gone() {
    let pass = |one: &mut Try| {
        let (done, passed) = channel();
        one.tell(Told::Pass(Turn::Friend, done));
        passed.try_recv().is_ok()
    };
    let mut one = Try::playing(Way::Turns);
    one.pad.hear(&pad::write(&PadState::rest(), false, 1), one.now);
    assert!(pass(&mut one));
    assert!(one.state().turn == Some(Turn::Friend));

    let mut left = Try::playing(Way::Turns);
    left.tell(Told::Heard(Heard::Bye));
    assert!(!pass(&mut left));
    assert_eq!(left.turns.lock().unwrap().now(), Turn::Host);

    let mut lost = Try::playing(Way::Turns);
    lost.tell(Told::Heard(Heard::Down));
    assert!(!pass(&mut lost) && lost.turns.lock().unwrap().now() == Turn::Host);
    assert!(!pass(&mut Try::playing(Way::Two)));
}

#[test]
fn a_friend_who_leaves_is_said_to_have_left() {
    for word in [Told::Heard(Heard::Bye), Told::Said(1, Said::Ctl(r#"{"t":"bye"}"#.into()))] {
        let mut one = Try::playing(Way::Two);
        one.tell(word);
        assert_eq!(one.problem(), ("Mia left. The game goes on.".into(), vec![Can::Again]));
    }
}

#[test]
fn the_lights_are_lit_only_while_both_try_their_pads() {
    let mut one = Try::ready(Way::Two);
    one.fake.0.lock().unwrap().held = true;
    one.wait(50);
    assert!(one.state().host_pad && one.state().host_on.as_deref() == Some("PS5 Controller"));
    let drifts = PadState { sticks: [131, 122, 128, 128], ..PadState::rest() };
    one.pad.hear(&pad::write(&drifts, false, 1), one.now);
    one.wait(1);
    assert!(!one.state().friend_pad, "a stick that doesn't rest in the middle is no press");
    assert!(one.presses(2));
    one.wait(1);
    assert!(one.state().friend_pad);
    one.tell(Told::Game(Game::Starting));
    one.tell(Told::Game(ON));
    assert!(!one.state().host_pad && !one.state().friend_pad && one.state().host_on.is_none());
}

#[test]
fn what_cant_be_sent_is_said_and_the_game_goes_on() {
    let mut one = Try::playing(Way::Two);
    one.tell(Told::Sending(vec![Trouble::NoSound]));
    assert_eq!(one.problem().0, Trouble::NoSound.says());
    assert!(one.state().step == Step::Playing);
}

#[test]
fn the_line_is_noted_every_half_minute_and_when_the_picture_changes_size() {
    let line = |lost, mended| rate::Line { lost, mended, delay_up_us: 0, kbps: 0 };
    let began = Instant::now();
    let at = |ms| began + Duration::from_millis(ms);
    let mut noted = Noted::default();
    assert_eq!(noted.hear(&line(0.5, 0.0), (720, 60), at(0)), Some(0.5), "the first says what it begins with");
    assert_eq!(noted.hear(&line(0.0, 0.0), (720, 60), at(100)), None);
    assert_eq!(noted.hear(&line(0.25, 0.25), (720, 60), at(30_000)), Some(0.25), "both kinds, over all reports");
    assert_eq!(noted.hear(&line(0.0, 0.0), (540, 60), at(31_000)), Some(0.0));
    assert_eq!(noted.hear(&line(0.0, 0.0), (540, 60), at(60_900)), None);
}

/// The picture ends on the host's side, with the friend still there.
fn picture_ends(one: &mut Try, trouble: Trouble) {
    let epoch = one.epoch();
    one.tell(Told::Said(epoch, Said::View(View::Ended(trouble))));
}

#[test]
fn a_picture_that_ends_in_the_game_starts_again_three_times_and_then_the_friend_is_told() {
    for trouble in [Trouble::NoCapture, Trouble::NoEncoder] {
        let mut one = Try::playing(Way::Two);
        (one.did(), one.said());
        for number in 0..3 {
            one.pad.hear(&pad::write(&PadState::rest(), false, number), one.now);
            picture_ends(&mut one, trouble);
            // A new connection says it once more.
            picture_ends(&mut one, trouble);
            assert_eq!(one.problem().0, trouble.says());
            one.wait(2_900);
            assert!(one.did().is_empty(), "the driver gets a moment");
            one.wait(100);
            assert_eq!(one.did(), ["capture 9 of 7"]);
            one.tell(Told::Sending(Vec::new()));
            assert!(one.state().problem.is_none(), "it works again, as far as anyone knows");
        }
        assert!(one.said().is_empty());
        picture_ends(&mut one, trouble);
        one.wait(10_000);
        assert!(one.did().is_empty() && one.said() == [FromHost::NoPicture {}], "{trouble:?}");
        assert!(one.state().step == Step::Playing, "the game and the sound go on");
    }
}

#[test]
fn a_friend_whose_pc_cant_follow_has_fewer_pictures_until_it_can() {
    let mut one = Try::playing(Way::Two);
    let fps = |one: &Try| one.fake.0.lock().unwrap().fps;
    one.says(FromFriend::Takes { fps: 30 });
    assert_eq!(fps(&one), 30);
    one.wait(1_000);
    one.says(FromFriend::Takes { fps: 60 });
    assert_eq!(fps(&one), 30, "not again so soon, since each has the encoder start anew");
    one.wait(1_000);
    one.says(FromFriend::Takes { fps: 60 });
    assert_eq!(fps(&one), 60);
}

#[test]
fn a_picture_that_doesnt_even_start_again_counts_as_well() {
    let mut one = Try::playing(Way::Two);
    one.did();
    for _ in 0..3 {
        one.tell(Told::Sending(vec![Trouble::NoCapture, Trouble::NoSound]));
        one.wait(3_000);
        assert_eq!(one.did(), ["capture 9 of 7"]);
    }
    one.said();
    one.tell(Told::Sending(vec![Trouble::NoCapture]));
    one.wait(3_000);
    assert!(one.did().is_empty() && one.said() == [FromHost::NoPicture {}]);
}

#[test]
fn a_picture_that_lasted_is_started_again_however_often_it_ends() {
    let mut one = Try::playing(Way::Two);
    one.did();
    for _ in 0..6 {
        one.wait(60_000);
        picture_ends(&mut one, Trouble::NoEncoder);
        one.wait(3_000);
        assert_eq!(one.did(), ["capture 9 of 7"]);
    }
}

#[test]
fn a_picture_that_ended_with_its_game_isnt_started_again() {
    let mut one = Try::playing(Way::Two);
    one.did();
    picture_ends(&mut one, Trouble::GameClosed);
    one.tell(Told::Sending(vec![Trouble::NoSound]));
    one.wait(3_000);
    assert!(one.did().is_empty());
    // It ends for good, and the game a moment later.
    picture_ends(&mut one, Trouble::NoCapture);
    one.tell(Told::Game(Game::NotOn));
    one.wait(10_000);
    assert!(one.did().is_empty());
    one.tell(Told::Game(ON));
    one.wait(10_000);
    assert_eq!(one.did(), ["capture 9 of 7"], "once, for the next game");
}

#[test]
fn a_figure_from_a_friend_who_has_none_is_refused() {
    let mut one = Try::playing(Way::Turns);
    one.said();
    one.says(FromFriend::Make { ask: 4, id: 1, variant: 0 });
    assert!(one.said() == [FromHost::No { ask: 4, why: Why::Failed }]);
}

#[test]
fn the_thread_ends_with_the_session() {
    let one = Try::ready(Way::Two);
    let (tell, told) = channel();
    let host = one.host;
    let thread = std::thread::spawn(move || host.go_on(&told));
    let (done, ended) = channel();
    tell.send(Told::End(Why::GameEnded, done)).unwrap();
    ended.recv_timeout(Duration::from_secs(5)).unwrap();
    thread.join().unwrap();
    assert!(tell.send(Told::Look).is_err());
}

#[test]
fn the_host_is_told_once_when_the_friends_pad_has_gone_and_the_session_goes_on() {
    for (way, whose) in [(Way::Two, "Mia's controller"), (Way::Turns, "The controller you share")] {
        let mut one = Try::playing(way);
        one.tell(Told::PadOut(Some(Out::NotBack)));
        assert!(one.problem().0.starts_with(whose), "{}", one.problem().0);
        one.tell(Told::PadOut(None));
        assert!(one.state().problem.is_none(), "it is back");
        one.tell(Told::PadOut(Some(Out::Gone)));
        let (text, _) = one.problem();
        assert!(text.starts_with(whose) && text.ends_with("invite Mia again."), "{text}");
        let shown = one.fake.0.lock().unwrap().states.len();
        one.tell(Told::PadOut(Some(Out::Gone)));
        assert_eq!(one.fake.0.lock().unwrap().states.len(), shown);
        // The picture starts well after that, and the pad is still out.
        one.tell(Told::Sending(Vec::new()));
        one.tell(Told::PadOut(Some(Out::Gone)));
        assert_eq!(one.problem().0, text);
        assert!(one.state().step == Step::Playing);
    }
}

/// `secs` in which the friend's Omoio says all the time that nothing is held.
fn goes_on(one: &mut Try, number: &mut u32, secs: u64) {
    for _ in 0..secs * 10 {
        *number += 1;
        one.pad.hear(&pad::write(&PadState::rest(), false, *number), one.now);
        one.wait(100);
    }
}

#[test]
fn the_part_of_the_way_that_doesnt_work_is_said_while_it_doesnt() {
    let (mut one, mut number) = (Try::playing(Way::Two), 0);
    goes_on(&mut one, &mut number, 20);
    assert!(one.state().problem.is_none(), "nobody has pressed anything yet");

    one.fake.0.lock().unwrap().here = Some(Here { in_front: false, asked: true, another: false });
    goes_on(&mut one, &mut number, 5);
    assert_eq!(one.problem().0, Broken::Behind.words("Mia"));
    one.tell(Told::Game(Game::On { window: 9, pid: 7, phase: Phase::Menu }));
    assert!(one.state().problem.is_none(), "the menu is meant to be in front");
    one.tell(Told::Game(ON));
    goes_on(&mut one, &mut number, 5);
    // The picture's own trouble takes its place, until that is over.
    one.tell(Told::Sending(vec![Trouble::NoSound]));
    goes_on(&mut one, &mut number, 1);
    assert_eq!(one.problem().0, Trouble::NoSound.says());
    one.tell(Told::Sending(Vec::new()));
    assert_eq!(one.problem().0, Broken::Behind.words("Mia"));
    one.fake.0.lock().unwrap().here = None;
    goes_on(&mut one, &mut number, 1);
    assert!(one.state().problem.is_none());

    // Another program is in front of a game that hears no pad behind one.
    one.tell(Told::Game(Game::On { window: 9, pid: 7, phase: Phase::Away }));
    goes_on(&mut one, &mut number, 3);
    assert!(one.state().problem.is_none());
    goes_on(&mut one, &mut number, 2);
    assert_eq!(one.problem().0, Broken::Behind.words("Mia"));
    one.tell(Told::Game(Game::On { window: 9, pid: 7, phase: Phase::Hidden }));
    assert!(one.state().problem.is_none(), "Big Picture is meant to be in front");
    one.tell(Told::Game(ON));
    goes_on(&mut one, &mut number, 5);
    assert!(one.state().problem.is_none());

    // Nothing more comes from the friend, and then their pad is out, which
    // says more.
    for _ in 0..60 {
        one.wait(100);
    }
    assert_eq!(one.problem().0, Broken::NothingComes.words("Mia"));
    one.tell(Told::PadOut(Some(Out::Gone)));
    let gone = one.problem().0;
    for _ in 0..60 {
        one.wait(100);
    }
    assert_eq!(one.problem().0, gone);

    let mut turns = Try::playing(Way::Turns);
    for _ in 0..60 {
        turns.wait(100);
    }
    assert!(turns.state().problem.is_none(), "the friend waits for their turn");
}

fn figure() -> crate::core::coop::words::Bytes1024 {
    crate::core::coop::words::Bytes(Box::new([0; 1024]))
}

/// A friend who brought a figure into the game that is on.
fn brought() -> Try {
    let mut one = Try::new(Way::Two);
    one.host.about.figures = true;
    one.link(Place::Elsewhere);
    one.arrives();
    one.did();
    one.said();
    one.says(FromFriend::Put { ask: 1, trip: trip(1), figure: figure() });
    assert!(one.said() == [FromHost::No { ask: 1, why: Why::GameEnded }, FromHost::Gone { trip: trip(1) }] && one.did().is_empty(), "no game to put it in yet");
    one.tell(Told::Game(ON));
    one.says(FromFriend::Put { ask: 2, trip: trip(2), figure: figure() });
    assert!(one.did().contains(&"put 2 of Mia".to_string()), "by the name in the code");
    one
}

/// The friend's page asks the host to go first for as long as it knows of no
/// figure of theirs, so it is told before the friend brings one.
#[test]
fn a_friend_is_told_what_is_on_the_portal_from_the_start() {
    let mut one = Try::new(Way::Two);
    one.host.about.figures = true;
    one.link(Place::Elsewhere);
    one.arrives();
    assert_eq!(one.did(), ["reach", "connect 1", "again"]);
    one.tell(Told::End(Why::Removed, channel().0));
    assert!(one.is_over() && one.did() == ["end after a word"], "nothing was brought, so nothing is waited for");
}

#[test]
fn a_new_figure_is_made_only_while_a_game_that_takes_them_is_on() {
    let mut one = Try::ready(Way::Two);
    one.host.about.figures = true;
    one.did();
    one.said();
    one.says(FromFriend::Make { ask: 1, id: 16, variant: 0 });
    assert!(one.said() == [FromHost::No { ask: 1, why: Why::GameEnded }]);
    one.tell(Told::Game(Game::Starting));
    one.tell(Told::Game(ON));
    one.did();
    one.said();
    one.says(FromFriend::Make { ask: 2, id: 16, variant: 0 });
    assert!(one.did().iter().any(|did| did.starts_with("make 2, 16 0, for ")));
    assert!(one.said().is_empty(), "who looks after the figures answers");
}

#[test]
fn what_a_friend_brings_is_turned_away_where_it_is_not_offered() {
    for way in [Way::Two, Way::Turns] {
        let mut one = Try::playing(way);
        one.did();
        one.said();
        one.says(FromFriend::Put { ask: 1, trip: trip(1), figure: figure() });
        one.says(FromFriend::Make { ask: 2, id: 16, variant: 0 });
        one.says(FromFriend::Off { trip: trip(0) });
        one.says(FromFriend::Have { trip: trip(0), version: 1 });
        assert!(one.said() == [FromHost::No { ask: 1, why: Why::Failed }, FromHost::Gone { trip: trip(1) }, FromHost::No { ask: 2, why: Why::Failed }]);
        assert!(one.did().is_empty());
        // What is theirs from an earlier session is, whatever is played now.
        one.says(FromFriend::Owed { mark: crate::core::coop::words::Bytes(Box::new([5; 32])) });
        one.says(FromFriend::Have { trip: trip(5), version: 1 });
        assert_eq!(one.did(), ["owed 5 by 1", "have 5 1"]);
        one.says(FromFriend::Put { ask: 6, trip: trip(5), figure: figure() });
        assert!(one.did() == ["refuse 6"] && one.said().is_empty(), "who has it says what there is of it");
    }
}

/// However it ends, what the friend brought goes home first, and the session
/// ends in time whether or not they say so.
#[test]
fn it_ends_once_what_the_friend_brought_is_home() {
    for why in [Why::GameEnded, Why::Removed] {
        let mut one = brought();
        one.did();
        one.said();
        let (done, ended) = channel();
        one.tell(Told::End(why, done));
        let stopping = why == Why::GameEnded;
        assert_eq!(one.did(), [format!("home, stopping {stopping}, hears true")]);
        assert!(one.state().step == Step::Ending && one.said().is_empty() && ended.try_recv().is_err());
        assert!(!one.presses(1), "the pad is at rest");
        one.says(FromFriend::Put { ask: 3, trip: trip(3), figure: figure() });
        one.says(FromFriend::Have { trip: trip(1), version: 4 });
        assert_eq!(one.did(), ["have 1 4"], "nothing more comes in");
        one.tell(Told::FiguresHome);
        assert!(one.is_over() && one.said() == [FromHost::Bye { why }] && ended.try_recv().is_ok());
        assert_eq!(one.did(), ["end after a word"]);

        let mut slow = brought();
        let (done, ended) = channel();
        slow.tell(Told::End(why, done));
        slow.wait(if stopping { 1_499 } else { 2_199 });
        assert!(!slow.is_over());
        slow.wait(1);
        assert!(slow.is_over() && ended.try_recv().is_ok());
    }
}

/// A friend who left, or is gone for a minute, can't say what they kept, so
/// nothing is waited for.
#[test]
fn a_friend_who_is_gone_is_not_waited_for() {
    let mut left = brought();
    left.did();
    left.says(FromFriend::Bye {});
    assert!(left.is_over());
    assert_eq!(left.did(), ["home, stopping false, hears false", "end"]);

    let mut gone = brought();
    gone.did();
    gone.tell(Told::Heard(Heard::Down));
    gone.wait(59_999);
    assert!(!gone.is_over() && gone.did().is_empty(), "it stays where it is while the line may come back");
    gone.wait(1);
    assert!(gone.is_over());
    assert_eq!(gone.did(), ["home, stopping false, hears false", "end"]);
}

/// A friend's PC in a duel with this one.
struct Rival(Table);

impl Rival {
    /// Hears what the host said since the last time, and answers.
    fn hears(&mut self, one: &mut Try) {
        loop {
            let words: Vec<FromFriend> = one
                .said()
                .iter()
                .filter_map(|word| match word {
                    FromHost::Duel { b } => Some(self.0.hear(&b.0)),
                    _ => None,
                })
                .flatten()
                .map(|b| FromFriend::Duel { b })
                .collect();
            if words.is_empty() {
                return;
            }
            words.into_iter().for_each(|word| one.says(word));
        }
    }

    fn press(&mut self, one: &mut Try, press: DuelPress) {
        for b in self.0.press(figures::Game::Giants, press).unwrap() {
            one.says(FromFriend::Duel { b });
        }
        self.hears(one);
    }
}

fn press_duel(one: &mut Try, press: DuelPress) -> Result<(), String> {
    let (answer, answered) = channel();
    one.tell(Told::Duel(press, answer));
    answered.recv().unwrap()
}

fn put_on(one: &mut Try) -> Result<(), String> {
    let (answer, answered) = channel();
    one.tell(Told::Lend(answer));
    answered.recv().unwrap()
}

/// A duel in Giants up to where the figures go on.
fn dueling() -> (Try, Rival) {
    let mut one = Try::playing(Way::Two);
    one.host.about.duels = Some(figures::Game::Giants);
    let mut mia = Rival(Table::new(Side::Guest));
    begin_duel(&mut one, &mut mia);
    one.did();
    (one, mia)
}

fn begin_duel(one: &mut Try, mia: &mut Rival) {
    press_duel(one, DuelPress::Start(crate::core::duel_draw::Format::TwoRandom)).unwrap();
    mia.hears(one);
    let pick = DuelPress::Pick { card: 0, path: crate::core::figure_data::Path::Left };
    for press in [DuelPress::Ban(0), pick] {
        press_duel(one, press).unwrap();
        mia.hears(one);
        mia.press(one, press);
    }
    assert!(!one.state().duel.unwrap().placing);
}

/// Putting figures on takes seconds, and the next duel can be ready for its
/// own before the last one's are.
#[test]
fn figures_for_a_duel_that_is_over_dont_start_the_next_ones_fight() {
    for how in [Ok(()), Err("No.".to_string())] {
        let (mut one, mut mia) = dueling();
        put_on(&mut one).unwrap();
        press_duel(&mut one, DuelPress::Leave).unwrap();
        begin_duel(&mut one, &mut mia);
        assert_eq!(one.did(), ["lend 2 of Mia", "take back, over true"]);
        assert_eq!(put_on(&mut one).unwrap_err(), "The last duel is still being put away. Try again in a moment.");
        one.tell(Told::Lent(how));
        assert!(!one.host.duel.is_fighting() && one.state().duel.unwrap().said.is_none());
        assert!(one.did().is_empty());
        put_on(&mut one).unwrap();
        assert_eq!(one.did(), ["lend 2 of Mia"]);
        one.tell(Told::Lent(Ok(())));
        assert!(one.host.duel.is_fighting());
    }
}

#[test]
fn figures_are_lent_for_a_match_and_off_again_after_it() {
    use crate::core::duel::Answer;
    let (mut one, mut mia) = dueling();
    for round in 1..=2 {
        put_on(&mut one).unwrap();
        put_on(&mut one).unwrap();
        assert!(one.state().duel.unwrap().placing);
        assert_eq!(one.did(), ["lend 2 of Mia"], "once");
        one.tell(Told::Lent(Ok(())));
        mia.hears(&mut one);
        assert!(mia.0.is_fighting() && one.did().is_empty());
        mia.press(&mut one, DuelPress::Answer(Answer::Lost));
        assert_eq!(one.did(), [format!("take back, over {}", round == 2)]);
    }
    assert!(put_on(&mut one).is_err());
    one.wait(1_000);
    assert!(one.did().is_empty());
}

#[test]
fn what_was_lent_comes_off_however_the_duel_ends() {
    // Before they are on, as they go on, and in the fight.
    for on in [None, Some(false), Some(true)] {
        for friends in [true, false] {
            let (mut one, mut mia) = dueling();
            if let Some(there) = on {
                put_on(&mut one).unwrap();
                if there {
                    one.tell(Told::Lent(Ok(())));
                }
            }
            one.did();
            if friends {
                mia.press(&mut one, DuelPress::Leave);
            } else {
                press_duel(&mut one, DuelPress::Leave).unwrap();
            }
            let expected: &[&str] = if on.is_some() { &["take back, over true"] } else { &[] };
            assert_eq!(one.did(), expected);
            one.tell(Told::Lent(Ok(())));
            assert!(one.did().is_empty() && !one.host.duel.is_fighting());
        }
    }
}

#[test]
fn figures_that_didnt_go_on_are_said_and_can_be_tried_again() {
    let (mut one, _mia) = dueling();
    put_on(&mut one).unwrap();
    one.did();
    one.tell(Told::Lent(Err("No.".into())));
    let shown = one.state().duel.unwrap();
    assert!(shown.said.as_deref() == Some("No.") && !shown.placing);
    assert_eq!(one.did(), ["take back, over false"]);
    put_on(&mut one).unwrap();
    assert_eq!(one.did(), ["lend 2 of Mia"]);
    assert_eq!(one.state().duel.unwrap().said, None);
}

#[test]
fn a_duel_goes_on_after_a_lost_line_and_isnt_there_where_it_isnt_offered() {
    let (mut one, mut mia) = dueling();
    one.tell(Told::Heard(Heard::Down));
    one.wait(10_000);
    assert!(press_duel(&mut one, DuelPress::Rematch).is_err());
    one.arrives();
    mia.hears(&mut one);
    put_on(&mut one).unwrap();
    one.tell(Told::Lent(Ok(())));
    mia.hears(&mut one);
    assert!(mia.0.is_fighting());

    let mut one = Try::playing(Way::Two);
    assert!(press_duel(&mut one, DuelPress::Start(crate::core::duel_draw::Format::TwoRandom)).is_err());
    one.did();
    one.said();
    one.says(FromFriend::Duel { b: words::Bytes(Box::new([1; 256])) });
    assert!(one.did().is_empty() && one.said().is_empty() && one.state().duel.is_none());
}

#[test]
fn an_older_omoio_isnt_offered_a_duel_it_would_describe_another_way() {
    let start = DuelPress::Start(crate::core::duel_draw::Format::TwoRandom);
    for (game, keeps, offered) in [
        (figures::Game::Imaginators, false, false),
        (figures::Game::Imaginators, true, true),
        (figures::Game::Giants, false, true),
    ] {
        let mut one = Try::playing(Way::Two);
        one.host.about.duels = Some(game);
        if keeps {
            one.says(FromFriend::Keeps {});
        }
        assert_eq!(press_duel(&mut one, start).is_ok(), offered, "{game:?}");
        assert_eq!(one.state().duel.is_some(), offered);
    }
}

/// `way` with a friend in the game whose Omoio can hold a session at rest.
fn keeping(way: Way) -> Try {
    let mut one = Try::playing(way);
    one.says(FromFriend::Keeps {});
    one.did();
    one.said();
    one
}

fn rested() -> Try {
    let mut one = keeping(Way::Two);
    one.tell(Told::Heard(Heard::Rests));
    assert!(one.state().step == Step::Away);
    one.did();
    one
}

#[test]
fn a_lost_friend_is_waited_for_five_minutes_and_then_the_place_is_kept() {
    let mut one = keeping(Way::Turns);
    one.passes();
    one.tell(Told::Heard(Heard::Down));
    assert_eq!(one.state().seconds_left, Some(300));
    one.wait(299_000);
    assert!(one.state().step == Step::Waiting);
    // Back in time, nobody is asked.
    one.tell(Told::Heard(Heard::Up { rtt_us: 1 }));
    one.greets();
    assert!(one.state().step == Step::Playing);
    assert_eq!(one.did(), ["connect 2"]);

    one.tell(Told::Heard(Heard::Down));
    one.wait(300_000);
    assert!(one.state().step == Step::Away && !one.is_over());
    assert_eq!(one.problem(), ("Mia is gone. The game goes on.".into(), Vec::new()));
    assert_eq!(one.did(), ["rest"]);
    assert_eq!(one.turns.lock().unwrap().now(), Turn::Host);
    assert!(!one.presses(50));
}

/// S1: whoever comes back after that comes in only on the host's yes.
#[test]
fn nobody_comes_back_into_a_session_at_rest_without_the_hosts_yes() {
    let mut one = rested();
    assert_eq!(one.problem().0, "Mia left. The game goes on.");
    one.tell(Told::LetIn);
    one.tell(Told::Heard(Heard::Down));
    one.tell(Told::Heard(Heard::Up { rtt_us: 1 }));
    one.tell(Told::Heard(Heard::Setup { epoch: 1, ufrag: "u".into(), pass: "p".into() }));
    one.tell(Told::Said(1, Said::Ctl(r#"{"t":"hello","v":1,"name":"Mia"}"#.into())));
    assert!(one.state().step == Step::Away && one.did().is_empty() && one.said().is_empty(), "nothing goes out by itself");
    one.tell(Told::Heard(Heard::Again));
    one.wait(60_000);
    assert!(one.state().step == Step::Asked && one.state().name.as_deref() == Some("Mia"));
    assert!(one.did().is_empty() && !one.presses(60));

    one.tell(Told::LetIn);
    one.tell(Told::LetIn);
    assert_eq!(one.did(), ["connect 2"], "once");
    assert!(one.state().step == Step::Connecting);
    // Still on its way from before the yes.
    one.tell(Told::Heard(Heard::Again));
    assert!(one.state().step == Step::Connecting);
    one.greets();
    assert!(one.state().step == Step::Playing && one.state().problem.is_none());
    assert_eq!(one.did(), ["capture 9 of 7"]);
    // What was held all along is let go first, as after a menu.
    one.pad.hear(&pad::write(&PadState::rest(), false, 70), one.now);
    one.pad.state(one.now);
    assert!(one.presses(71));
}

#[test]
fn a_friend_who_stops_asking_or_is_turned_away_isnt_let_in() {
    let mut one = rested();
    one.tell(Told::Heard(Heard::Again));
    one.tell(Told::Heard(Heard::Rests));
    one.tell(Told::LetIn);
    assert!(one.state().step == Step::Away && one.did().is_empty());
    one.tell(Told::Heard(Heard::Again));
    one.tell(Told::Heard(Heard::Down));
    one.tell(Told::LetIn);
    assert!(one.state().step == Step::Away && one.did().is_empty());

    one.tell(Told::Heard(Heard::Up { rtt_us: 1 }));
    one.tell(Told::Heard(Heard::Again));
    one.tell(Told::DontLetIn);
    assert!(one.is_over() && one.state() == CoopState::default());
    assert_eq!(one.did(), ["end"], "and the way with its keys is closed");
}

/// S2: what the keys are good for ends with the game, the host's word or an
/// hour without a line.
#[test]
fn a_session_at_rest_ends_with_the_game_or_the_host() {
    for end in [Why::GameEnded, Why::Removed] {
        let mut one = rested();
        one.tell(Told::End(end, channel().0));
        assert!(one.is_over() && one.did() == ["end"] && one.state() == CoopState::default());
    }
    let mut stopped = rested();
    stopped.tell(Told::Game(Game::NotOn));
    assert!(stopped.is_over());
    let mut hour = rested();
    hour.wait(10_000_000);
    assert!(!hour.is_over(), "the line is there");
    hour.tell(Told::Heard(Heard::Down));
    hour.wait(3_600_000);
    assert!(hour.is_over());
}

/// S3: an Omoio that has never said it can isn't held at rest.
#[test]
fn an_older_omoio_is_waited_for_a_minute_and_ends() {
    let mut one = Try::playing(Way::Two);
    one.tell(Told::Heard(Heard::Down));
    assert_eq!(one.state().seconds_left, Some(60));
    one.wait(60_000);
    assert!(one.is_over());

    let mut early = Try::ready(Way::Two);
    early.says(FromFriend::Keeps {});
    early.tell(Told::Heard(Heard::Down));
    early.wait(60_000);
    assert!(early.is_over(), "there is no game to come back into");
}

#[test]
fn a_friend_who_was_let_in_and_doesnt_arrive_can_ask_again() {
    let mut one = rested();
    one.tell(Told::Heard(Heard::Again));
    one.tell(Told::LetIn);
    one.did();
    one.wait(30_000);
    assert!(one.state().step == Step::Away && one.did() == ["rest"]);
    one.tell(Told::Heard(Heard::Again));
    one.tell(Told::LetIn);
    assert_eq!(one.did(), ["connect 3"]);
}

#[test]
fn what_a_friend_brought_and_a_duel_go_as_the_session_rests() {
    let mut one = keeping(Way::Two);
    one.host.about.figures = true;
    one.host.brought = true;
    (one.host.lent, one.host.kept) = (true, true);
    one.host.about.duels = Some(figures::Game::Giants);
    let (answer, answered) = channel();
    one.tell(Told::Duel(DuelPress::Start(crate::core::duel_draw::Format::TwoRandom), answer));
    answered.recv().unwrap().unwrap();
    assert!(one.state().duel.is_some());
    one.host.lent = true;
    one.did();
    one.tell(Told::Heard(Heard::Rests));
    let did = one.did();
    assert_eq!(did, ["home, stopping false, hears false", "take back, over true", "rest"]);
    assert!(one.state().duel.is_none() && one.host.duel.id().is_none());
    one.wait(1_000);
    assert!(one.did().is_empty(), "once");
}
