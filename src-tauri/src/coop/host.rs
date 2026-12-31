//! The host's side of a session: what happens to it, one thing at a time, and
//! what follows. One thread hears everything here (`go_on`), so no two things
//! ever happen at once. What reaches out of it, the network, the capture and
//! the short codes, is behind `Parts` (host/real.rs), and the tests put parts
//! of their own there.
//!
//! The friend's place in the game isn't kept here but in mod.rs, since the
//! game goes on with it when the friend is gone.

mod real;

pub(super) use real::{start, Kind};

use super::capture::View;
use super::meeting::{HostSays, Press};
use super::path::Heard;
use super::lender::Lend;
use super::visitors::Job;
use super::peer::{Said, Tries};
use super::xbox_pad::Out;
use super::{hold, pad_out_says, unreadable, Trouble, INVITE_LASTS, KEPT_WITHOUT_A_LINE, SLOW_MS, WAITS, WAITS_IN_GAME};
use crate::core::console::Console;
use crate::core::coop::address::{NoWay, GIVE_UP};
use crate::core::coop::code::{self, Fingerprint, Invite, Name, Place, Reply};
use crate::core::coop::links::{Broken, Comes, Here, Links};
use crate::core::coop::pad::FriendPad;
use crate::core::coop::rate::{self, Rate, Setting};
use crate::core::coop::state::{Can, CoopState, DuelShown, Line, Problem, Step, Who};
use crate::core::coop::turns::{Turn, Turns, Way, TAKEN_BACK_AFTER};
use crate::core::coop::words::{self, Bytes16, Bytes256, FromFriend, FromHost, Phase, Why, VERSION};
use crate::core::duel::Move;
use crate::core::duel_draw::Side;
use crate::core::duel_table::{Press as DuelPress, Table};
use crate::core::figures;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// A line that was gone this long gets a new connection when it is back. One
/// over a shorter gap goes on by itself.
const ANEW: Duration = Duration::from_secs(5);

/// How long the line has been silent when the path says it is gone.
const SILENT: Duration = Duration::from_secs(3);

/// How long until the friend can ask for the controller again, and how long
/// the host is shown that they did.
const ASKS_AGAIN: Duration = Duration::from_secs(30);

/// How long the session waits for what the friend has in the game to get
/// home, before it ends. What takes longer stays on this PC for the next time.
/// All of an end fits in `ENDS_IN`, and before a game is closed there is less
/// to wait for (visitors.rs).
const HOME_IN: Duration = Duration::from_millis(2_200);
const HOME_IN_STOPPING: Duration = Duration::from_millis(1_500);

/// A picture that ended while the game goes on starts again after this long,
/// this often in a row. The count starts over after one that lasted.
const PICTURE_AGAIN_IN: Duration = Duration::from_secs(3);
const PICTURE_TRIES: u32 = 3;
const PICTURE_LASTED: Duration = Duration::from_secs(60);

/// How often the log says how the line to the friend does.
const LINE_NOTED: Duration = Duration::from_secs(30);

/// How often the friend's PC may say how many pictures it can show. Each time
/// has the encoder start anew.
const TAKES_AGAIN: Duration = Duration::from_secs(2);

/// How often the thread looks at what time alone changes.
const LOOK_EVERY: Duration = Duration::from_millis(50);

/// What reaches the thread.
pub(super) enum Told {
    /// From the short code.
    Says(HostSays),
    /// The long code can be shown.
    Made(Box<Invite>),
    /// The friend who was let in by a short code has replied.
    Met(Box<(Invite, Reply)>),
    /// No code can be made, or it stopped, with why when the player didn't do
    /// it.
    Stopped(Option<Problem>),
    /// The friend's long code, and where to say whether it can be used.
    Pasted(String, Sender<Result<(), String>>),
    LetIn,
    DontLetIn,
    Heard(Heard),
    /// From connection `.0`.
    Said(u16, Said),
    /// The picture and sound are on their way, but for these.
    Sending(Vec<Trouble>),
    Game(Game),
    /// Someone else changed whose turn it is.
    Look,
    /// The host gives the turn to `.0`. What `.1` is for is said once it is
    /// theirs, and goes unsaid when there is no friend to pass it to.
    Pass(Turn, Sender<()>),
    /// Why the pad plugged in for the friend isn't in the game, or that it is
    /// back.
    PadOut(Option<Out>),
    /// Nothing the friend brought is in the game any more, and they have it as
    /// it was last there.
    FiguresHome,
    /// What the host pressed in the duel, and where to say why it can't be.
    Duel(DuelPress, Sender<Result<(), String>>),
    /// Has the figures for the next match put on.
    Lend(Sender<Result<(), String>>),
    /// They are on, or why not.
    Lent(Result<(), String>),
    /// Ends the session, and says when that is done.
    End(Why, Sender<()>),
}

/// The game, as far as the session is concerned.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Game {
    #[default]
    NotOn,
    /// Its emulator is starting.
    Starting,
    On { window: isize, pid: u32, phase: Phase },
}

/// What the session is about, which never changes.
#[derive(Clone)]
pub(super) struct About {
    /// What this PC goes by for its friends (`pc` in mod.rs).
    pub pc: Bytes16,
    pub me: Name,
    pub console: Console,
    pub title_id: String,
    pub title: String,
    pub way: Way,
    pub figures: bool,
    /// The game two can duel in here, if this is one.
    pub duels: Option<figures::Game>,
    /// What the friend plays with (`Seat::plays_with`).
    pub seat: String,
}

/// What the session does outside itself.
pub(super) trait Parts: Send {
    /// Passes on what the player pressed while there is a short code.
    fn press(&mut self, press: Press);
    /// Starts reaching for the friend's PC, sending this much once it is
    /// reached.
    fn reach(&mut self, key: [u8; 32], reply: &Reply, kbps: u32);
    /// Makes connection `epoch` in place of the one before.
    fn connect(&mut self, friend: &Fingerprint, epoch: u16) -> Result<(), String>;
    fn meet(&mut self, ufrag: &str, pass: &str);
    fn disconnect(&mut self);
    fn say(&mut self, word: &FromHost);
    /// Hands on what is to be done with what the friend brought.
    fn figures(&mut self, friend: &str, job: Job);
    /// Puts the figures lent for a duel on or takes them off.
    fn lend(&mut self, friend: &str, lend: Lend);
    fn send(&mut self, setting: Setting, kbps: u32);
    /// Starts the picture and sound, in place of any before. What came of it
    /// is told (`Told::Sending`).
    fn capture(&mut self, window: isize, pid: u32);
    /// Whether anything is held on the pad the host will play on, while the
    /// two try theirs. A press on another of theirs makes it that one.
    fn pad_held(&mut self) -> bool;
    /// What the host will play on, by its name, as `pad_held` last found it.
    fn plays_on(&self) -> Option<String>;
    /// How the game in `window` stands towards the pads.
    fn here(&mut self, window: isize) -> Here;
    fn show(&mut self, state: &CoopState);
    /// Lets go of the friend's connection, the picture and sound and what
    /// looks after their figures, and keeps only the way to them. The next
    /// `connect` takes it up again.
    fn rest(&mut self);
    /// Ends everything above. With `said`, there is a last word on its way,
    /// which gets a moment to go out.
    fn end(&mut self, said: bool);
    fn clock_us(&self) -> u64;
}

enum Stage {
    /// Until a code is there, and with a short one all the way to the reply.
    Code,
    Long(Box<Invite>, Instant),
    Replied(Box<Invite>, Box<Reply>, Instant),
    Linked(Box<Linked>),
    /// The friend went, and may ask to come back while the game runs. Nothing
    /// is sent to them but that it is so.
    Away(Box<Linked>),
    Over,
}

/// The two PCs are to reach each other, or do.
struct Linked {
    friend: Fingerprint,
    /// What this PC goes by for the friend in this session.
    me: Fingerprint,
    name: String,
    /// What is said if they never do.
    no_way: Problem,
    since: Instant,
    rate: Rate,
    epoch: u16,
    tries: Tries,
    /// The way between the two PCs is open, and since when it isn't.
    up: bool,
    down: Option<Instant>,
    /// The friend's Omoio can hold a session at rest as well.
    keeps: bool,
    /// The friend's page has said hello on this connection, and on any since
    /// they were let in.
    here: bool,
    ever: bool,
    /// Since when a friend who was here isn't.
    gone: Option<Instant>,
    told_phase: Option<Phase>,
    told_turn: Option<Turn>,
    asked: Option<Instant>,
    slow: bool,
    noted: Noted,
    /// When the friend last said that no picture comes, and how many their PC
    /// can show.
    no_picture: Option<Instant>,
    takes: Option<Instant>,
}

/// What the friend's side reported of the line since the log last said it.
#[derive(Default)]
struct Noted {
    since: Option<Instant>,
    reports: u32,
    /// The shares lost in each, added up.
    lost: f32,
    /// Lines, and pictures a second.
    size: (u16, u32),
}

impl Noted {
    /// Hears a report, and gives what is to be said when it is time: every
    /// half minute, and when the picture's size or how often it comes changes.
    fn hear(&mut self, line: &rate::Line, size: (u16, u32), now: Instant) -> Option<f32> {
        self.reports += 1;
        self.lost += line.lost + line.mended;
        let long = now.saturating_duration_since(*self.since.get_or_insert(now)) >= LINE_NOTED;
        let other = std::mem::replace(&mut self.size, size) != size;
        if !long && !other {
            return None;
        }
        let lost = self.lost / self.reports as f32;
        *self = Noted { since: Some(now), size, ..Noted::default() };
        Some(lost)
    }
}

/// The picture and sound that are sent.
#[derive(Default)]
struct Captured {
    /// The game's window they are of.
    window: Option<isize>,
    began: Option<Instant>,
    /// When they start again, and how often they did.
    again: Option<Instant>,
    tries: u32,
}

pub(super) struct Host<P> {
    parts: P,
    about: About,
    pad: Arc<FriendPad>,
    turns: Arc<Mutex<Turns>>,
    stage: Stage,
    game: Game,
    captured: Captured,
    state: CoopState,
    /// When `state.seconds_left` runs out, for a code.
    until: Option<Instant>,
    shown: Option<CoopState>,
    /// The friend has brought something into the game, or is owed something
    /// from an earlier one.
    brought: bool,
    duel: Table,
    /// The duel figures are being put on for, which may be over by now, and
    /// the move that is made once they are on.
    placing: Option<([u8; 16], Move)>,
    /// Figures were lent and haven't been asked back.
    lent: bool,
    /// The portal is still kept for the duel.
    kept: bool,
    lend_said: Option<String>,
    links: Links,
    /// What `links` was last found to be wrong.
    broken: Option<Broken>,
    /// The friend's pad is out of the game, which is said already.
    pad_out: bool,
    ending: Option<Ending>,
}

/// The session ends once what the friend brought is home.
struct Ending {
    why: Option<Why>,
    problem: Option<Problem>,
    done: Vec<Sender<()>>,
    until: Option<Instant>,
}

impl<P: Parts> Host<P> {
    /// A session about to make its code. `game` is on already when a friend is
    /// invited back into it.
    pub fn new(parts: P, about: About, pad: Arc<FriendPad>, turns: Arc<Mutex<Turns>>, game: Game) -> Host<P> {
        let state = CoopState {
            side: Some(Who::Host),
            step: Step::Inviting,
            way: Some(about.way),
            console: Some(about.console),
            title: Some(about.title.clone()),
            seat: Some(about.seat.clone()),
            figures: about.figures,
            duels: about.duels.is_some(),
            ..CoopState::default()
        };
        let mut host = Host { parts, about, pad, turns, stage: Stage::Code, game, captured: Captured::default(), state, until: None, shown: None, brought: false, duel: Table::new(Side::Host), placing: None, lent: false, kept: false, lend_said: None, links: Links::default(), broken: None, pad_out: false, ending: None };
        host.look(Instant::now());
        host
    }

    /// Hears what is told until the session is over.
    pub fn go_on(mut self, told: &Receiver<Told>) {
        while !matches!(self.stage, Stage::Over) {
            match told.recv_timeout(LOOK_EVERY) {
                Ok(told) => self.hear(told, Instant::now()),
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => self.over(Some(Why::GameEnded), None),
            }
            self.look(Instant::now());
        }
    }

    fn hear(&mut self, told: Told, now: Instant) {
        if self.ending.is_some() {
            return self.hear_at_the_end(told);
        }
        match told {
            Told::Says(HostSays::Code { code, until, after }) => {
                self.state.step = Step::Inviting;
                self.state.name = None;
                self.state.code = Some(code);
                self.state.code_note = after.map(|why| why.words().to_string());
                self.until = Some(until);
            }
            Told::Says(HostSays::Asked(name)) => {
                self.state.step = Step::Asked;
                self.state.name = Some(name.as_str().to_string());
                self.state.code_note = None;
                self.until = None;
            }
            Told::Made(invite) => {
                self.state.code = Some(code::write_invite(&invite));
                self.until = Some(now + INVITE_LASTS);
                self.stage = Stage::Long(invite, now + INVITE_LASTS);
            }
            Told::Met(met) => {
                let (invite, reply) = *met;
                self.link(&invite, &reply, now);
            }
            Told::Stopped(problem) => self.over(None, problem),
            Told::Pasted(text, answer) => {
                let _ = answer.send(self.pasted(&text));
            }
            Told::LetIn => self.let_in(now),
            Told::DontLetIn => match std::mem::replace(&mut self.stage, Stage::Code) {
                stage @ Stage::Away(_) => {
                    self.stage = stage;
                    self.over(None, None);
                }
                // The code was used by whoever wrote the reply.
                Stage::Replied(_, reply, _) => {
                    let text = format!("You didn't let {} in, and a long code works once. Make a new one to invite someone else.", reply.name.as_str());
                    self.over(None, Some(Problem { text, can: vec![Can::Long, Can::Code] }));
                }
                stage => {
                    self.stage = stage;
                    self.parts.press(Press::DontLetIn);
                }
            },
            Told::Heard(heard) => self.heard(heard, now),
            Told::Said(epoch, said) => self.said(epoch, said, now),
            Told::Sending(troubles) => {
                let words: Vec<_> = troubles.iter().map(|trouble| trouble.says()).collect();
                self.state.problem = (!words.is_empty()).then(|| Problem { text: words.join(" "), can: Vec::new() });
                troubles.into_iter().for_each(|trouble| self.picture_ended(trouble, now));
            }
            Told::Game(game) => {
                // Each start of a game begins with the host.
                if game == Game::Starting {
                    hold(&self.turns).pass(Turn::Host);
                }
                if game == Game::NotOn {
                    self.captured = Captured::default();
                    (self.links, self.pad_out) = (Links::default(), false);
                }
                self.game = game;
            }
            Told::Look => {}
            // Here and not by whoever asks: the session may end while they
            // do, and its end gives the host the turn for good.
            Told::Pass(to, done) => {
                if self.about.way == Way::Turns && self.state.step == Step::Playing {
                    hold(&self.turns).pass(to);
                    let _ = done.send(());
                }
            }
            Told::PadOut(out) => {
                self.pad_out = out.is_some();
                let name = self.state.name.as_deref();
                let says = |out| pad_out_says(out, self.about.way, name);
                if let Some(out) = out {
                    self.state.problem = Some(Problem { text: says(out), can: Vec::new() });
                } else if self.state.problem.as_ref().is_some_and(|problem| problem.text == says(Out::NotBack)) {
                    self.state.problem = None;
                }
            }
            Told::End(why, done) => {
                let problem = (why == Why::GameEnded).then(|| self.without_a_friend()).flatten();
                self.over(Some(why), problem);
                match self.ending.as_mut() {
                    Some(ending) => ending.done.push(done),
                    None => {
                        let _ = done.send(());
                    }
                }
            }
            Told::FiguresHome => {}
            Told::Duel(press, answer) => {
                let _ = answer.send(self.press_duel(press));
            }
            Told::Lend(answer) => {
                let _ = answer.send(self.lend());
            }
            Told::Lent(how) => {
                let current = self.is_placing();
                // Those for a duel that is over come off again by themselves,
                // and are nothing to the one that is on now.
                let Some((_, step)) = self.placing.take().filter(|_| current) else { return };
                match how {
                    Ok(()) => {
                        let words = self.duel.placed(step).unwrap_or_default();
                        self.say_duel(words);
                    }
                    Err(why) => self.lend_said = Some(why),
                }
            }
        }
    }

    fn press_duel(&mut self, press: DuelPress) -> Result<(), String> {
        let game = self.about.duels.filter(|_| self.state.step == Step::Playing).ok_or("Your friend has to be in the game for a duel.")?;
        // Up to 0.5.2 the friend is told of a race in a vehicle Omoio lends,
        // and it lends none here any more. Those don't say they keep a session.
        let older = matches!(&self.stage, Stage::Linked(linked) if !linked.keeps);
        if older && game == figures::Game::Imaginators && matches!(press, DuelPress::Start(_)) {
            return Err("You and your friend have different versions of Omoio. Update both, then try again.".into());
        }
        let words = self.duel.press(game, press)?;
        self.lend_said = None;
        self.say_duel(words);
        Ok(())
    }

    /// Whether figures are on their way on for the duel that is on now.
    fn is_placing(&self) -> bool {
        self.placing.is_some_and(|(id, _)| self.duel.id() == Some(id))
    }

    fn lend(&mut self) -> Result<(), String> {
        let Stage::Linked(linked) = &self.stage else { return Err("Your friend isn't there.".into()) };
        if self.is_placing() {
            return Ok(());
        }
        let (id, (step, files)) = self.duel.id().zip(self.duel.loans()).ok_or("There is nobody to put on right now.")?;
        if self.placing.is_some() {
            return Err("The last duel is still being put away. Try again in a moment.".into());
        }
        self.parts.lend(&linked.name, Lend::On(files));
        (self.placing, self.lent, self.kept, self.lend_said) = (Some((id, step)), true, true, None);
        Ok(())
    }

    fn say_duel(&mut self, words: Vec<Bytes256>) {
        for b in words {
            self.parts.say(&FromHost::Duel { b });
        }
    }

    /// What time brings to a duel, and the lent figures off once nobody
    /// fights with them.
    fn look_at_duel(&mut self, now: Instant) {
        if self.about.duels.is_none() {
            return;
        }
        let up = self.state.step == Step::Playing;
        let words = self.duel.look(now, up);
        self.say_duel(words);
        let (fighting, fought) = (self.duel.is_fighting(), self.duel.is_fought());
        // While they are on their way on, a duel that is over takes them off
        // again at once, since these are done in order.
        let wanted = fighting || (self.is_placing() && fought);
        if (self.lent && !wanted) || (self.kept && !fought) {
            if let Stage::Linked(linked) = &self.stage {
                self.parts.lend(&linked.name, Lend::Off { over: !fought });
                (self.lent, self.kept) = (false, fought && self.kept);
            }
        }
        let placing = self.is_placing();
        self.state.duel = self.duel.shown(now).map(|table| DuelShown { table, placing, said: self.lend_said.clone() });
    }

    /// While the session ends, only what brings that on is heard.
    fn hear_at_the_end(&mut self, told: Told) {
        let Stage::Linked(linked) = &self.stage else { return };
        match told {
            Told::FiguresHome => self.finish(),
            Told::Said(epoch, Said::Ctl(text)) if epoch == linked.epoch => match words::from_friend(&text) {
                Some(FromFriend::Have { trip, version }) => {
                    let name = linked.name.clone();
                    self.parts.figures(&name, Job::Have { trip, version });
                }
                Some(FromFriend::Ping { n, at }) => {
                    let host_at = self.parts.clock_us();
                    self.parts.say(&FromHost::Pong { n, at, host_at });
                }
                // Nobody is left to say what they kept.
                Some(FromFriend::Bye {}) => self.finish(),
                _ => {}
            },
            Told::Heard(Heard::Bye | Heard::Down) => self.finish(),
            Told::End(_, done) => {
                if let Some(ending) = &mut self.ending {
                    ending.done.push(done);
                }
            }
            _ => {}
        }
    }

    /// What the host is told when the game starts or stops while a code is
    /// out, which nobody can use then.
    fn without_a_friend(&self) -> Option<Problem> {
        if matches!(&self.stage, Stage::Linked(linked) if linked.ever || linked.keeps) || matches!(self.stage, Stage::Away(_)) {
            return None;
        }
        let what = if self.playing() { "stopped" } else { "started" };
        let text = format!("The game {what} before your friend was in, so the code doesn't work any more. Make a new one.");
        Some(Problem { text, can: vec![Can::Code, Can::Long] })
    }

    fn pasted(&mut self, text: &str) -> Result<(), String> {
        let Stage::Long(invite, until) = &self.stage else {
            return Err("There is no invite that code belongs to. Make a new one.".into());
        };
        let reply = code::read_reply(text, &invite.secret).map_err(|why| unreadable(why, true).to_string())?;
        self.state.step = Step::Asked;
        self.state.name = Some(reply.name.as_str().to_string());
        self.state.code = None;
        self.stage = Stage::Replied(invite.clone(), Box::new(reply), *until);
        Ok(())
    }

    fn let_in(&mut self, now: Instant) {
        match std::mem::replace(&mut self.stage, Stage::Code) {
            Stage::Replied(invite, reply, _) => self.link(&invite, &reply, now),
            Stage::Away(mut linked) if self.state.step == Step::Asked && linked.up => {
                (linked.ever, linked.since, linked.tries) = (false, now, Tries::default());
                (self.state.step, self.state.problem) = (Step::Connecting, None);
                self.stage = Stage::Linked(linked);
                self.connect(now);
            }
            stage => {
                self.stage = stage;
                if self.state.step == Step::Asked && !matches!(self.stage, Stage::Away(_)) {
                    self.state.step = Step::Connecting;
                    self.parts.press(Press::LetIn);
                }
            }
        }
    }

    fn link(&mut self, invite: &Invite, reply: &Reply, now: Instant) {
        let name = reply.name.as_str().to_string();
        let rate = Rate::new(invite.place);
        let key = crate::core::coop::packet::key(&invite.secret, &invite.key, &reply.key);
        crate::omoio_log::line(&format!("a friend's PC: reached for, {:?}, the router here {:?}, there {:?}", invite.place, invite.router, reply.router));
        self.parts.reach(key, reply, rate.total_kbps());
        self.parts.send(rate.setting(), rate.total_kbps());
        self.state.step = Step::Connecting;
        self.state.name = Some(name.clone());
        self.state.code = None;
        self.until = None;
        self.stage = Stage::Linked(Box::new(Linked {
            friend: reply.key,
            me: invite.key,
            no_way: no_way(invite, reply, &name),
            name,
            since: now,
            rate,
            epoch: 0,
            tries: Tries::default(),
            up: false,
            down: None,
            keeps: false,
            here: false,
            ever: false,
            gone: None,
            told_phase: None,
            told_turn: None,
            asked: None,
            slow: false,
            noted: Noted::default(),
            no_picture: None,
            takes: None,
        }));
    }

    fn heard(&mut self, heard: Heard, now: Instant) {
        if matches!(self.stage, Stage::Away(_)) {
            return self.heard_away(heard, now);
        }
        let Stage::Linked(linked) = &mut self.stage else { return };
        match heard {
            Heard::Up { .. } => {
                linked.up = true;
                let long = linked.down.take().is_some_and(|down| now.saturating_duration_since(down) + SILENT > ANEW);
                if linked.epoch == 0 || long || !linked.here {
                    self.connect(now);
                }
            }
            Heard::Down => {
                (linked.up, linked.down) = (false, Some(now));
            }
            Heard::Setup { epoch, ufrag, pass } if epoch == linked.epoch => self.parts.meet(&ufrag, &pass),
            Heard::Line(line) => {
                let ms = now.saturating_duration_since(linked.since).as_millis() as u64;
                let setting = linked.rate.hear(line, ms);
                self.parts.send(setting, linked.rate.total_kbps());
                if let (Some(lost), Game::On { .. }) = (linked.noted.hear(&line, (setting.height, setting.fps), now), self.game) {
                    let delay = self.state.delay_ms.map_or("not known".into(), |ms| format!("{ms} ms"));
                    crate::omoio_log::line(&format!(
                        "a friend's line: {} kbit/s for all, {} of it the picture at {} lines, {} a second, {:.1}% lost or mended, the friend's delay {delay}",
                        linked.rate.total_kbps(),
                        setting.video_kbps,
                        setting.height,
                        setting.fps,
                        lost * 100.0
                    ));
                }
            }
            Heard::Bye => self.left(),
            // On its way since before they were let in again.
            Heard::Rests | Heard::Again if !linked.ever => {}
            Heard::Rests | Heard::Again if linked.keeps && matches!(self.game, Game::On { .. }) => {
                let text = if self.state.step == Step::Waiting {
                    format!("{} is gone. The game goes on.", linked.name)
                } else {
                    format!("{} left. The game goes on.", linked.name)
                };
                self.rest(text, now);
            }
            Heard::Rests | Heard::Again => self.left(),
            Heard::Packet(_) | Heard::Setup { .. } => {}
        }
    }

    fn heard_away(&mut self, heard: Heard, now: Instant) {
        let Stage::Away(linked) = &mut self.stage else { return };
        match heard {
            Heard::Up { .. } => (linked.up, linked.down) = (true, None),
            Heard::Down => {
                (linked.up, linked.down) = (false, Some(now));
                self.state.step = Step::Away;
            }
            Heard::Again if linked.up => (self.state.step, self.state.problem) = (Step::Asked, None),
            // They don't ask any more.
            Heard::Rests => self.state.step = Step::Away,
            Heard::Bye => {
                let text = format!("{} left. The game goes on.", linked.name);
                self.over(None, Some(Problem { text, can: vec![Can::Again] }));
            }
            _ => {}
        }
    }

    /// Nobody plays with the host for now, and the friend may ask to come
    /// back. All they brought and all that was lent goes, and a duel with it.
    fn rest(&mut self, text: String, now: Instant) {
        let mut linked = match std::mem::replace(&mut self.stage, Stage::Code) {
            Stage::Linked(linked) => linked,
            stage => {
                self.stage = stage;
                return;
            }
        };
        self.pad.hush(true);
        hold(&self.turns).pass(Turn::Host);
        if std::mem::take(&mut self.brought) {
            self.parts.figures(&linked.name, Job::End { stopping: false, hears: false });
        }
        if self.lent || self.kept {
            self.parts.lend(&linked.name, Lend::Off { over: true });
        }
        (self.lent, self.kept, self.placing, self.lend_said) = (false, false, None, None);
        self.duel = Table::new(Side::Host);
        self.captured = Captured::default();
        self.parts.rest();
        if !linked.up {
            linked.down.get_or_insert(now);
        }
        (linked.here, linked.ever, linked.gone) = (false, false, None);
        (linked.told_phase, linked.told_turn, linked.asked, linked.slow) = (None, None, None, false);
        self.state = CoopState {
            step: Step::Away,
            turn: None,
            asked: false,
            duel: None,
            line: None,
            delay_ms: None,
            friend_pad: false,
            host_pad: false,
            seconds_left: None,
            problem: Some(Problem { text, can: Vec::new() }),
            ..self.state.clone()
        };
        self.stage = Stage::Away(linked);
    }

    /// Makes a connection, or one more, over a way that is open.
    fn connect(&mut self, now: Instant) {
        let Stage::Linked(linked) = &mut self.stage else { return };
        if !linked.tries.another(now) {
            let text = if linked.ever {
                format!("The connection to {} broke off again and again. Try again with a new code.", linked.name)
            } else {
                format!("The PC that answered isn't {}'s, so Omoio sent it nothing. Try again with a new code.", linked.name)
            };
            if linked.ever && linked.keeps && matches!(self.game, Game::On { .. }) {
                let text = format!("The connection to {} broke off again and again. The game goes on.", linked.name);
                return self.rest(text, now);
            }
            return self.over(None, Some(Problem { text, can: vec![Can::Again] }));
        }
        linked.epoch = linked.epoch.wrapping_add(1);
        linked.here = false;
        if linked.ever {
            linked.gone.get_or_insert(now);
        }
        if let Err(text) = self.parts.connect(&linked.friend, linked.epoch) {
            self.over(None, Some(Problem { text, can: vec![Can::Again] }));
        }
    }

    fn said(&mut self, epoch: u16, said: Said, now: Instant) {
        let Stage::Linked(linked) = &mut self.stage else { return };
        if epoch != linked.epoch {
            return;
        }
        match said {
            Said::Connected => linked.tries.connected(now),
            // Straight to `FriendPad`, without waiting for this thread.
            Said::Pad(_) => {}
            Said::Ctl(text) => {
                if let Some(word) = words::from_friend(&text) {
                    self.word(word, now);
                }
            }
            Said::View(View::Ended(trouble)) if trouble != Trouble::GameClosed => {
                self.state.problem = Some(Problem { text: trouble.says().into(), can: Vec::new() });
                self.picture_ended(trouble, now);
            }
            Said::View(View::Slow) => {
                let text = "Your friend sees 30 pictures a second, since this PC's graphics card isn't making the video.".into();
                self.state.problem = Some(Problem { text, can: Vec::new() });
            }
            Said::View(_) => {}
            Said::CutOff(why) => {
                crate::omoio_log::line(&format!("a friend was cut off: {why}"));
                let text = format!("{}'s PC sent more than Omoio does, so Omoio ended the session.", linked.name);
                self.over(None, Some(Problem { text, can: vec![Can::Again] }));
            }
            Said::Closed(_) => {
                self.parts.disconnect();
                linked.here = false;
                if linked.up {
                    self.connect(now);
                } else if linked.ever {
                    linked.gone.get_or_insert(now);
                }
            }
        }
    }

    /// Has the picture start again, or tells the friend that it won't. The
    /// sound goes on by itself meanwhile, so nothing else would show it.
    fn picture_ended(&mut self, trouble: Trouble, now: Instant) {
        let captured = &mut self.captured;
        if !trouble.may_pass() || captured.window.is_none() || captured.again.is_some() {
            return;
        }
        if captured.began.is_some_and(|began| now.saturating_duration_since(began) >= PICTURE_LASTED) {
            captured.tries = 0;
        }
        if captured.tries < PICTURE_TRIES {
            captured.tries += 1;
            captured.again = Some(now + PICTURE_AGAIN_IN);
        } else {
            self.parts.say(&FromHost::NoPicture {});
        }
    }

    fn word(&mut self, word: FromFriend, now: Instant) {
        let Stage::Linked(linked) = &mut self.stage else { return };
        match word {
            FromFriend::Ping { n, at } => {
                let host_at = self.parts.clock_us();
                self.parts.say(&FromHost::Pong { n, at, host_at });
            }
            // The name is the one in the code, whatever is said here.
            FromFriend::Hello { v, .. } if v != VERSION => {
                let text = "You and your friend have different versions of Omoio. Update both, then try again.".into();
                self.over(Some(Why::Failed), Some(Problem { text, can: Vec::new() }));
            }
            FromFriend::Hello { .. } => {
                (linked.here, linked.ever, linked.gone) = (true, true, None);
                // Each connection of the friend's begins with all of them.
                linked.rate.friend_takes(60);
                (linked.told_phase, linked.told_turn) = (None, None);
                let about = &self.about;
                self.parts.say(&FromHost::Welcome {
                    v: VERSION,
                    pc: about.pc.clone(),
                    name: about.me.as_str().into(),
                    console: about.console,
                    title_id: about.title_id.clone(),
                    title: about.title.clone(),
                });
                self.parts.say(&FromHost::Plays { way: about.way, figures: about.figures });
                self.parts.say(&FromHost::Keeps {});
                // The friend is told what the host has on, before bringing any.
                if about.figures || self.brought {
                    let name = linked.name.clone();
                    self.parts.figures(&name, Job::Again);
                }
                if about.duels.is_some() {
                    let words = self.duel.again();
                    self.say_duel(words);
                }
            }
            FromFriend::Bye {} => self.left(),
            FromFriend::Keeps {} => linked.keeps = true,
            _ if !linked.here => {}
            FromFriend::AskTurn {} => {
                let may = linked.asked.is_none_or(|asked| now.saturating_duration_since(asked) >= ASKS_AGAIN);
                if may && self.about.way == Way::Turns && self.playing() && hold(&self.turns).now() == Turn::Host {
                    if let Stage::Linked(linked) = &mut self.stage {
                        linked.asked = Some(now);
                    }
                    self.state.asked = true;
                }
            }
            FromFriend::GiveBack {} => hold(&self.turns).pass(Turn::Host),
            FromFriend::Delay { ms } => {
                let ms = ms.min(9_999);
                // Said to be slow until it is well under, so it doesn't
                // flicker.
                linked.slow = ms > SLOW_MS || (linked.slow && ms > SLOW_MS * 4 / 5);
                self.state.delay_ms = Some(ms);
            }
            FromFriend::Takes { fps } => {
                if linked.takes.is_none_or(|said| now.saturating_duration_since(said) >= TAKES_AGAIN) {
                    linked.takes = Some(now);
                    linked.rate.friend_takes(fps);
                    self.parts.send(linked.rate.setting(), linked.rate.total_kbps());
                }
            }
            // The log is small, and a friend could fill it.
            FromFriend::NoPicture {} => {
                if linked.no_picture.is_none_or(|said| now.saturating_duration_since(said) >= LINE_NOTED) {
                    linked.no_picture = Some(now);
                    crate::omoio_log::line("a friend's picture: the friend says that none comes, though the line is there");
                }
            }
            FromFriend::Put { ask, trip, figure } if self.about.figures => {
                if !matches!(self.game, Game::On { .. }) {
                    return self.refuse(ask, trip, Why::GameEnded);
                }
                self.brought = true;
                let name = linked.name.clone();
                self.parts.figures(&name, Job::Put { ask, trip, figure });
            }
            FromFriend::Make { ask, id, variant } if self.about.figures => {
                if !matches!(self.game, Game::On { .. }) {
                    return self.parts.say(&FromHost::No { ask, why: Why::GameEnded });
                }
                let name = linked.name.clone();
                self.parts.figures(&name, Job::Make { ask, id, variant });
            }
            FromFriend::Off { trip } if self.brought => {
                let name = linked.name.clone();
                self.parts.figures(&name, Job::Off { trip });
            }
            FromFriend::Have { trip, version } if self.brought => {
                let name = linked.name.clone();
                self.parts.figures(&name, Job::Have { trip, version });
            }
            // From an earlier session, so it is theirs whatever is played now.
            FromFriend::Owed { mark } => {
                self.brought = true;
                let (name, host) = (linked.name.clone(), linked.me);
                self.parts.figures(&name, Job::Owed { mark, host });
            }
            FromFriend::Duel { b } if self.about.duels.is_some() => {
                let words = self.duel.hear(&b.0);
                self.say_duel(words);
            }
            FromFriend::Put { ask, trip, .. } => self.refuse(ask, trip, Why::Failed),
            FromFriend::Make { ask, .. } => {
                self.parts.say(&FromHost::No { ask, why: Why::Failed });
            }
            FromFriend::Off { .. } | FromFriend::Have { .. } | FromFriend::Duel { .. } | FromFriend::Swap { .. } => {}
        }
    }

    /// Says no to what the friend brings, and that nothing of it is here. Who
    /// looks after what they brought knows that, once there is something.
    fn refuse(&mut self, ask: u32, trip: Bytes16, why: Why) {
        if let (true, Stage::Linked(linked)) = (self.brought, &self.stage) {
            let name = linked.name.clone();
            return self.parts.figures(&name, Job::Refuse { ask, trip, why });
        }
        self.parts.say(&FromHost::No { ask, why });
        self.parts.say(&FromHost::Gone { trip });
    }

    fn playing(&self) -> bool {
        matches!(self.game, Game::On { .. })
    }

    /// The friend left, and the host plays on.
    fn left(&mut self) {
        let Stage::Linked(linked) = &self.stage else { return };
        let text = if self.playing() { format!("{} left. The game goes on.", linked.name) } else { format!("{} left.", linked.name) };
        self.over(None, Some(Problem { text, can: vec![Can::Again] }));
    }

    /// What time alone changes, and what follows from everything heard.
    fn look(&mut self, now: Instant) {
        if let Some(ending) = &mut self.ending {
            let wait = if ending.why == Some(Why::GameEnded) { HOME_IN_STOPPING } else { HOME_IN };
            if now >= *ending.until.get_or_insert(now + wait) {
                self.finish();
            }
            return;
        }
        match &self.stage {
            Stage::Over => return,
            Stage::Away(_) if !self.playing() => return self.over(None, None),
            Stage::Away(linked) if linked.down.is_some_and(|down| now.saturating_duration_since(down) >= KEPT_WITHOUT_A_LINE) => {
                return self.over(None, None);
            }
            Stage::Long(_, until) | Stage::Replied(_, _, until) if now >= *until => {
                let text = "That code was for 10 minutes, and they are up. Make a new one.".into();
                return self.over(None, Some(Problem { text, can: vec![Can::Long, Can::Code] }));
            }
            Stage::Linked(_) => {
                self.look_at_friend(now);
                if matches!(self.stage, Stage::Over) || self.ending.is_some() {
                    return;
                }
                if matches!(self.stage, Stage::Linked(_)) {
                    self.look_at_links(now);
                    self.look_at_duel(now);
                }
            }
            _ => {}
        }
        let ready = self.state.step == Step::Ready;
        self.state.host_pad = ready && self.parts.pad_held();
        self.state.host_on = if ready { self.parts.plays_on() } else { None };
        self.state.friend_pad = ready && self.pad.state(now).is_pressed();
        if let Some(until) = self.until {
            self.state.seconds_left = Some(seconds(until.saturating_duration_since(now)));
        }
        self.show();
    }

    /// Says which part of the way from a press to the game doesn't work, for
    /// as long as it doesn't.
    fn look_at_links(&mut self, now: Instant) {
        // Away is another program in front of a game that then hears no pad. A
        // menu over the game and Big Picture are meant to be there.
        let on = match self.game {
            Game::On { window, phase: phase @ (Phase::Playing | Phase::Away), .. } if self.state.step == Step::Playing && !self.pad_out => {
                Some((window, phase == Phase::Away))
            }
            _ => None,
        };
        let broken = if let Some((window, away)) = on {
            // A friend who waits for their turn has nothing to press.
            let friend = if self.state.turn == Some(Turn::Host) { Comes::Idle } else { self.pad.comes(now) };
            let here = self.parts.here(window);
            self.links.look(friend, Here { in_front: here.in_front && !away, ..here }, now)
        } else {
            self.links.look_away();
            None
        };
        let friend = self.state.name.as_deref().unwrap_or("Your friend");
        let says = |broken: Broken| broken.words(friend);
        let said = self.state.problem.as_ref().map(|problem| &problem.text);
        // The picture's own trouble takes its place, and then goes.
        if let Some(broken) = broken.filter(|_| self.broken != broken || said.is_none()) {
            if self.broken != Some(broken) {
                crate::omoio_log::line(&format!("with a friend in the game, a press doesn't get to it: {broken:?}"));
            }
            self.state.problem = Some(Problem { text: says(broken), can: Vec::new() });
        } else if broken.is_none() && self.broken.is_some_and(|before| said == Some(&says(before))) {
            self.state.problem = None;
        }
        self.broken = broken;
    }

    fn look_at_friend(&mut self, now: Instant) {
        let playing = self.playing();
        let Stage::Linked(linked) = &mut self.stage else { return };
        if !linked.ever && now.saturating_duration_since(linked.since) >= GIVE_UP {
            let why = if linked.epoch == 0 {
                linked.no_way.clone()
            } else {
                Problem { text: format!("{}'s Omoio didn't finish connecting. Try again with a new code.", linked.name), can: vec![Can::Again] }
            };
            if linked.keeps && playing {
                let text = format!("{}'s Omoio didn't finish connecting. The game goes on.", linked.name);
                return self.rest(text, now);
            }
            return self.over(None, Some(why));
        }
        // A line that is silent for long is gone, though the connection over
        // it may still be good when it is back.
        let gone = if linked.ever { linked.gone.or(linked.down) } else { None };
        if let Some(gone) = gone {
            let waits = if linked.keeps && playing { WAITS_IN_GAME } else { WAITS };
            let left = waits.saturating_sub(now.saturating_duration_since(gone));
            if left.is_zero() {
                let name = &linked.name;
                let text = if playing { format!("{name} is gone. The game goes on.") } else { format!("{name} is gone.") };
                if linked.keeps && playing {
                    return self.rest(text, now);
                }
                return self.over(None, Some(Problem { text, can: vec![Can::Again] }));
            }
            self.state.seconds_left = Some(seconds(left));
            self.state.line = Some(Line::Lost);
            self.state.delay_ms = None;
            self.state.asked = false;
            // The host has the controller again, and keeps it when the friend
            // is back.
            hold(&self.turns).pass(Turn::Host);
        } else {
            self.state.seconds_left = None;
            self.state.line = linked.ever.then_some(if linked.slow { Line::Slow } else { Line::Good });
        }

        let (phase, on) = match self.game {
            Game::NotOn | Game::Starting => (Phase::Waiting, None),
            Game::On { window, pid, phase } => (phase, Some((window, pid))),
        };
        self.state.step = match (linked.ever, gone, on) {
            (false, ..) => Step::Connecting,
            (true, Some(_), _) => Step::Waiting,
            (true, None, Some(_)) => Step::Playing,
            (true, None, None) => Step::Ready,
        };
        // Before the game is on, the friend tries the pad.
        self.pad.hush(on.is_some() && phase != Phase::Playing);

        let turn = {
            let mut turns = hold(&self.turns);
            // A pad that says nothing is one nobody plays with, though the
            // line is up. It is the host's from then on.
            if turns.now() == Turn::Friend && self.pad.quiet_for(now).is_none_or(|quiet| quiet >= TAKEN_BACK_AFTER) {
                turns.pass(Turn::Host);
            }
            turns.now()
        };
        let turns = self.about.way == Way::Turns && on.is_some();
        self.state.turn = turns.then_some(turn);
        if turn == Turn::Friend || linked.asked.is_some_and(|asked| now.saturating_duration_since(asked) >= ASKS_AGAIN) {
            self.state.asked = false;
        }
        if !linked.here {
            return;
        }
        let again = self.captured.again.is_some_and(|at| now >= at);
        if let Some((window, pid)) = on.filter(|(window, _)| again || self.captured.window != Some(*window)) {
            self.captured = Captured { window: Some(window), began: Some(now), again: None, tries: self.captured.tries };
            self.parts.capture(window, pid);
        }
        if linked.told_phase != Some(phase) {
            linked.told_phase = Some(phase);
            self.parts.say(&FromHost::Phase { now: phase });
        }
        if turns && linked.told_turn != Some(turn) {
            linked.told_turn = Some(turn);
            self.parts.say(&FromHost::Turn { now: turn });
        }
    }

    fn show(&mut self) {
        if self.shown.as_ref() != Some(&self.state) {
            self.parts.show(&self.state);
            self.shown = Some(self.state.clone());
        }
    }

    /// Ends the session, with a last word to a friend who is here, and leaves
    /// `problem` for the host to read. The friend's pad is at rest first, and
    /// what they brought into the game goes home before the word.
    fn over(&mut self, why: Option<Why>, problem: Option<Problem>) {
        if self.ending.is_some() {
            return;
        }
        let here = why.is_some() && matches!(&self.stage, Stage::Linked(linked) if linked.here && linked.up);
        let stopping = why == Some(Why::GameEnded);
        self.ending = Some(Ending { why, problem, done: Vec::new(), until: None });
        if let (true, Stage::Linked(linked)) = (self.brought, &self.stage) {
            let name = linked.name.clone();
            self.parts.figures(&name, Job::End { stopping, hears: here });
            if here {
                self.pad.hush(true);
                hold(&self.turns).pass(Turn::Host);
                self.state.step = Step::Ending;
                return self.show();
            }
        }
        self.finish();
    }

    fn finish(&mut self) {
        let Some(Ending { why, problem, done, .. }) = self.ending.take() else { return };
        let stage = std::mem::replace(&mut self.stage, Stage::Over);
        if matches!(stage, Stage::Over) {
            return;
        }
        self.pad.hush(true);
        hold(&self.turns).pass(Turn::Host);
        let here = matches!(&stage, Stage::Linked(linked) if linked.here);
        let last = why.filter(|_| here);
        if let Some(why) = last {
            self.state.step = Step::Ending;
            self.show();
            self.parts.say(&FromHost::Bye { why });
        }
        self.parts.end(last.is_some());
        self.state = CoopState { side: problem.is_some().then_some(Who::Host), problem, ..CoopState::default() };
        self.show();
        for done in done {
            let _ = done.send(());
        }
    }
}

fn seconds(left: Duration) -> u32 {
    left.as_millis().div_ceil(1000) as u32
}

/// What is said, and can be done, when the two PCs don't reach each other.
fn no_way(invite: &Invite, reply: &Reply, name: &str) -> Problem {
    let why = NoWay::why(invite.place, (invite.router, &invite.at), (reply.router, &reply.at));
    let mut text = why.words(name);
    let may_share = invite.place == Place::Elsewhere && why != NoWay::SameNetwork;
    if may_share {
        text += " If you both use the same VPN, such as Tailscale, choose Play over your own network.";
    }
    let mut can = match why {
        NoWay::SameNetwork => vec![Can::Home],
        NoWay::Unknown => vec![Can::Swap, Can::Again],
        _ => vec![Can::Again],
    };
    if may_share {
        can.push(Can::Home);
    }
    Problem { text, can }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]
mod tests;
