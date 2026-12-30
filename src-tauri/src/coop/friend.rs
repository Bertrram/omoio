//! The friend's side of a session, as host.rs is the host's: one thread hears
//! everything and says what follows, and what reaches out of it is behind
//! `Parts` (friend/real.rs).
//!
//! The picture is a page in a window of its own (src/visit.ts). It makes the
//! certificate this side is known by, holds the connection and passes the
//! host's words on to here, so the window is there, hidden, from the start.

mod real;

pub(super) use real::{close_window, left_by_window, player, start, Code, Page};

use super::away::Trip;
use super::path::Heard;
use super::{INVITE_LASTS, KEPT_WITHOUT_A_LINE, SLOW_MS, WAITS, WAITS_IN_GAME};
use crate::core::console::Console;
use crate::core::coop::address::GIVE_UP;
use crate::core::coop::code::{Fingerprint, Name};
use crate::core::coop::packet::What;
use crate::core::coop::state::{CoopState, DuelShown, How, Line, Problem, Stands, Step, ToPage, Who};
use crate::core::coop::turns::{Turn, Way};
use crate::core::coop::words::{self, Bytes256, FromFriend, FromHost, Phase, Why, VERSION};
use crate::core::duel_draw::Side;
use crate::core::duel_table::{Press as DuelPress, Table};
use crate::core::figures::{Character, Game};
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender};
use std::time::{Duration, Instant};

/// How often the thread looks at what time alone changes.
const LOOK_EVERY: Duration = Duration::from_millis(100);

/// The host is told how long a press takes to show no more often than this.
/// The page says it every second.
const DELAY_EVERY: Duration = Duration::from_millis(900);

/// How long the session waits for what this player has in the game to come
/// back, before it leaves. Within `ENDS_IN`, which whoever asked waits.
const HOME_IN: Duration = Duration::from_millis(2_200);

/// What reaches the thread.
pub(super) enum Told {
    /// The short code was right, and the host is asked.
    Waiting,
    /// This PC's way out is open and the host's PC is reached for.
    Linked(Box<Linked>),
    /// The code, or this PC, can't get there, with why when the player didn't
    /// do it.
    Stopped(Option<Problem>),
    Heard(Heard),
    /// The page's own name and password for a connection.
    Answer { epoch: u16, ufrag: String, pass: String },
    /// Something the host said, from the page.
    Word(String),
    Delay(u32),
    /// The host's picture stands still, or moves again.
    Stands(Stands),
    AskTurn,
    GiveBack,
    /// Puts something of this player's own in the game, by its file here, or
    /// takes it back.
    Put(PathBuf),
    /// Asks the host for a new one to keep, and puts it in the game.
    Make(Character),
    Off(PathBuf),
    /// What this player pressed in the duel, and where to say why it can't
    /// be.
    Duel(DuelPress, Sender<Result<(), String>>),
    /// The player goes for now. The session rests when the host's Omoio can
    /// hold it, and ends otherwise. Says when that is done.
    Leave(Sender<()>),
    /// Asks the host to come back into a session at rest, or not any more.
    Again,
    NotNow,
    /// Ends the session, and says when that is done.
    End(Sender<()>),
}

pub(super) struct Linked {
    pub host: Fingerprint,
    pub name: Name,
    pub console: Console,
    pub title: String,
    /// Where the page finds the way to the host (relay.rs).
    pub port: u16,
    /// The long code to send back.
    pub code: Option<String>,
    /// What is said if the two never reach each other.
    pub no_way: Problem,
}

/// What the session does outside itself.
pub(super) trait Parts: Send {
    fn page(&mut self, message: ToPage);
    /// Tells the host the page's name and password.
    fn answer(&mut self, epoch: u16, ufrag: &str, pass: &str);
    /// Says over and over that the session is at rest, or asks back into it.
    fn call(&mut self, what: Option<What>);
    /// Hides the window with the picture. Its page stays, since the host
    /// knows this side by the certificate in it.
    fn hide_window(&mut self);
    /// Shows the window with the picture.
    fn show_window(&mut self, console: Console, title_id: &str, title: &str);
    fn show(&mut self, state: &CoopState);
    /// Whether anything was pressed a moment ago on what this player plays
    /// with.
    fn pad_held(&self) -> bool;
    /// Ends the code and the line. A window that was shown stays, to say why.
    /// With `said`, a last word gets a moment to go out.
    fn end(&mut self, said: bool);
}

pub(super) struct Friend<P> {
    parts: P,
    me: Name,
    linked: Option<Linked>,
    since: Instant,
    epoch: Option<u16>,
    down: Option<Instant>,
    /// The host has said what is played, which is when the two are together.
    welcome: bool,
    title_id: String,
    watching: bool,
    /// The host's Omoio can hold a session at rest.
    keeps: bool,
    away: Option<Away>,
    /// It was at rest before, so there is a game to come back into, also
    /// before the host has said again that it is on.
    rested: bool,
    told_delay: Option<Instant>,
    state: CoopState,
    shown: Option<CoopState>,
    trip: Option<Trip>,
    duel: Table,
    told_duel: Option<DuelShown>,
    leaving: Option<Leaving>,
    over: bool,
}

/// The session is at rest.
struct Away {
    /// Since when the host is asked.
    asks: Option<Instant>,
}

/// This side ends the session once everything of this player's is home.
struct Leaving {
    /// It only rests, and the player may come back.
    rests: bool,
    problem: Option<Problem>,
    done: Vec<Sender<()>>,
    until: Option<Instant>,
}

impl<P: Parts> Friend<P> {
    pub fn new(parts: P, me: Name, trip: Option<Trip>, now: Instant) -> Friend<P> {
        let state = CoopState { side: Some(Who::Friend), step: Step::Connecting, ..CoopState::default() };
        let mut friend = Friend {
            parts,
            me,
            linked: None,
            since: now,
            epoch: None,
            down: None,
            welcome: false,
            title_id: String::new(),
            watching: false,
            keeps: false,
            away: None,
            rested: false,
            told_delay: None,
            state,
            shown: None,
            trip,
            duel: Table::new(Side::Guest),
            told_duel: None,
            leaving: None,
            over: false,
        };
        friend.look(now);
        friend
    }

    /// Hears what is told until the session is over.
    pub fn go_on(mut self, told: &Receiver<Told>) {
        while !self.over {
            match told.recv_timeout(LOOK_EVERY) {
                Ok(told) => self.hear(told, Instant::now()),
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => self.over(true, None),
            }
            self.look(Instant::now());
        }
    }

    fn hear(&mut self, told: Told, now: Instant) {
        match told {
            Told::Waiting => self.state.step = Step::Asked,
            Told::Linked(linked) => {
                self.state.name = Some(linked.name.as_str().to_string());
                self.state.console = Some(linked.console);
                self.state.title = Some(linked.title.clone());
                // With a long code the host has yet to get the one going back.
                self.state.step = if linked.code.is_some() { Step::Asked } else { Step::Connecting };
                self.state.code = linked.code.clone();
                self.since = now;
                self.linked = Some(*linked);
            }
            Told::Stopped(problem) => self.over(false, problem),
            Told::Heard(heard) => self.heard(heard, now),
            Told::Answer { epoch, ufrag, pass } if self.epoch == Some(epoch) => self.parts.answer(epoch, &ufrag, &pass),
            Told::Answer { .. } => {}
            Told::Word(text) => {
                if let Some(word) = words::from_host(&text) {
                    self.word(word);
                }
            }
            Told::Delay(ms) => {
                let slow = ms > SLOW_MS || (self.state.line == Some(Line::Slow) && ms > SLOW_MS * 4 / 5);
                self.state.delay_ms = Some(ms);
                self.state.line = Some(if slow { Line::Slow } else { Line::Good });
                if self.told_delay.is_none_or(|told| now.saturating_duration_since(told) >= DELAY_EVERY) {
                    self.told_delay = Some(now);
                    self.say(&FromFriend::Delay { ms });
                }
            }
            Told::Stands(stands) => {
                crate::omoio_log::line(&stands.words());
                if stands.how == How::None {
                    self.say(&FromFriend::NoPicture {});
                }
            }
            Told::AskTurn => self.say(&FromFriend::AskTurn {}),
            Told::GiveBack => self.say(&FromFriend::GiveBack {}),
            Told::Put(path) => {
                // Only what the host said can be there, and only in a game
                // that is on.
                if self.state.figures && self.state.step == Step::Playing && self.leaving.is_none() {
                    let word = self.trip.as_mut().and_then(|trip| trip.put(&path));
                    self.answer(word);
                }
            }
            Told::Make(character) => {
                if self.state.figures && self.state.step == Step::Playing && self.leaving.is_none() {
                    let word = self.trip.as_mut().and_then(|trip| trip.make(character));
                    self.answer(word);
                }
            }
            Told::Off(path) => {
                let word = self.trip.as_mut().and_then(|trip| trip.off(&path));
                self.answer(word);
            }
            Told::Duel(press, answer) => {
                // The host's offer named the game.
                let done = if self.state.step == Step::Playing {
                    self.duel.press(Game::Spyro, press).map(|words| self.say_duel(words))
                } else {
                    Err("The game has to be on for a duel.".to_string())
                };
                let _ = answer.send(done);
            }
            Told::Leave(done) => {
                if self.can_rest() && self.away.is_none() {
                    self.go(true, true, None);
                } else {
                    self.over(true, None);
                }
                self.once_gone(done);
            }
            Told::Again => {
                if let Some(away) = self.away.as_mut().filter(|away| away.asks.is_none()) {
                    away.asks = Some(now);
                    self.state.problem = None;
                    self.parts.call(Some(What::Again));
                }
            }
            Told::NotNow if self.away.is_some() => self.ask_no_more(None),
            // Let in a moment ago, and not in the game yet.
            Told::NotNow if self.keeps && !self.watching => self.go(true, true, None),
            Told::NotNow => {}
            Told::End(done) => {
                // One that was to rest ends for good instead.
                if let Some(leaving) = &mut self.leaving {
                    leaving.rests = false;
                }
                self.over(true, None);
                self.once_gone(done);
            }
        }
    }

    /// Whether the player can come back without a new code.
    fn can_rest(&self) -> bool {
        self.keeps && (self.watching || self.rested)
    }

    fn once_gone(&mut self, done: Sender<()>) {
        match self.leaving.as_mut() {
            Some(leaving) => leaving.done.push(done),
            None => {
                let _ = done.send(());
            }
        }
    }

    fn ask_no_more(&mut self, why: Option<String>) {
        if let Some(away) = self.away.as_mut().filter(|away| away.asks.is_some()) {
            away.asks = None;
            self.state.problem = why.map(|text| Problem { text, can: Vec::new() });
            self.parts.call(Some(What::Rests));
        }
    }

    fn say(&mut self, word: &FromFriend) {
        if let Ok(text) = serde_json::to_string(word) {
            self.parts.page(ToPage::Say { text });
        }
    }

    fn say_duel(&mut self, words: Vec<Bytes256>) {
        for b in words {
            self.say(&FromFriend::Duel { b });
        }
    }

    /// Says `word`, when there is one, and shows how things are now.
    fn answer(&mut self, word: Option<FromFriend>) {
        if let Some(word) = word {
            self.say(&word);
        }
        if let Some(trip) = &self.trip {
            self.parts.page(trip.shown());
        }
    }

    fn heard(&mut self, heard: Heard, now: Instant) {
        let Some(linked) = &self.linked else { return };
        let asks = self.away.as_ref().map(|away| away.asks.is_some());
        match heard {
            // Made by a host who didn't know yet that this side has gone.
            Heard::Setup { .. } if asks == Some(false) => {}
            Heard::Setup { epoch, ufrag, pass } if self.epoch != Some(epoch) => {
                if self.away.take().is_some() {
                    self.parts.call(None);
                }
                self.epoch = Some(epoch);
                self.state.code = None;
                if !self.welcome {
                    self.state.step = Step::Connecting;
                    self.since = now;
                }
                let print: Vec<_> = linked.host.0.iter().map(|byte| format!("{byte:02X}")).collect();
                self.parts.page(ToPage::Open { port: linked.port, epoch, ufrag, pass, fingerprint: print.join(":") });
                // The page keeps it until the connection is open.
                let hello = FromFriend::Hello { v: VERSION, name: self.me.as_str().into() };
                self.say(&hello);
            }
            Heard::Up { .. } => self.down = None,
            Heard::Down => self.down = Some(now),
            // Said on the way out by the host's side of the line, after the
            // word that says why, if that got here.
            Heard::Bye => {
                let name = linked.name.as_str();
                let text = match asks {
                    Some(true) => format!("{name} didn't let you in, or the game is over. Ask for a new code to play again."),
                    Some(false) => format!("{name}'s game is over, or someone else was invited. Ask for a new code to play again."),
                    None => format!("{name} ended it."),
                };
                self.over(false, Some(Problem { text, can: Vec::new() }));
            }
            Heard::Rests if asks.is_none() && self.keeps => {
                let text = format!("Lost the connection to {}.", linked.name.as_str());
                self.go(false, true, Some(Problem { text, can: Vec::new() }));
            }
            _ => {}
        }
    }

    fn word(&mut self, word: FromHost) {
        let Some(linked) = &self.linked else { return };
        let (name, key) = (linked.name.as_str().to_string(), linked.host);
        match word {
            FromHost::Welcome { v, .. } if v != VERSION => {
                let text = "You and your friend have different versions of Omoio. Update both, then try again.".into();
                self.over(true, Some(Problem { text, can: Vec::new() }));
            }
            FromHost::Welcome { pc, console, title_id, title, .. } => {
                self.state.console = Some(console);
                self.state.title = Some(title);
                self.title_id = title_id;
                if !self.welcome {
                    self.welcome = true;
                    self.state.step = Step::Ready;
                    self.state.line = Some(Line::Good);
                }
                for word in self.trip.as_mut().map(|trip| trip.meet(&pc, &name, key)).unwrap_or_default() {
                    self.say(&word);
                }
            }
            FromHost::Plays { way, figures } => {
                self.state.way = Some(way);
                self.state.figures = figures;
                self.state.turn = (way == Way::Turns).then_some(Turn::Host);
            }
            FromHost::Keeps {} => {
                self.keeps = true;
                self.say(&FromFriend::Keeps {});
                self.parts.page(ToPage::Waits { seconds: WAITS_IN_GAME.as_secs() as u32 });
            }
            FromHost::Phase { now } if self.welcome => {
                let on = !matches!(now, Phase::Waiting | Phase::Ending);
                self.state.step = if on { Step::Playing } else { Step::Ready };
                if on && !self.watching {
                    self.watching = true;
                    let (console, title) = (self.state.console.unwrap_or(linked.console), self.state.title.clone().unwrap_or_default());
                    self.parts.show_window(console, &self.title_id, &title);
                }
            }
            FromHost::Duel { b } => {
                let words = self.duel.hear(&b.0);
                self.say_duel(words);
            }
            FromHost::Turn { now } => self.state.turn = Some(now),
            // The page says it to the player.
            FromHost::NoPicture {} => crate::omoio_log::line("the picture of a friend's game: their Omoio can't send it any more"),
            FromHost::Bye { why } => {
                let text = match why {
                    Why::Removed => format!("{name} ended it for you."),
                    Why::GameEnded => format!("{name} stopped the game."),
                    _ => format!("{name} ended it."),
                };
                self.over(false, Some(Problem { text, can: Vec::new() }));
            }
            word => {
                let answer = self.trip.as_mut().and_then(|trip| trip.hear(&word, &name));
                self.answer(answer);
            }
        }
    }

    fn look(&mut self, now: Instant) {
        if self.over {
            return;
        }
        if let Some(leaving) = &mut self.leaving {
            let late = now >= *leaving.until.get_or_insert(now + HOME_IN);
            let home = self.trip.as_ref().is_none_or(Trip::is_home);
            if !home && (late || self.down.is_some()) {
                let why = if late { "the host didn't answer in time" } else { "the line is gone" };
                crate::omoio_log::line(&format!("Left without the last of this player's own: {why}"));
            }
            if late || self.down.is_some() || home {
                self.leave(true);
            }
            return;
        }
        if self.away.is_some() {
            return self.look_away(now);
        }
        if let Some(linked) = &self.linked {
            let name = linked.name.as_str();
            let waited = now.saturating_duration_since(self.since);
            let (text, can) = match (self.welcome, self.epoch, &linked.code) {
                (true, ..) => (None, Vec::new()),
                // The host's PC answered, but the page and it never met.
                (_, Some(_), _) if waited >= GIVE_UP && self.keeps => {
                    let text = format!("Couldn't finish connecting to {name}. Try again.");
                    return self.go(false, true, Some(Problem { text, can: Vec::new() }));
                }
                (_, Some(_), _) if waited >= GIVE_UP => {
                    (Some(format!("Couldn't finish connecting to {name}. Ask for a new code.")), Vec::new())
                }
                (_, None, Some(_)) if waited >= INVITE_LASTS + GIVE_UP => {
                    (Some(format!("{name} didn't connect in time. Ask for a new code.")), Vec::new())
                }
                // A little longer than the host waits, who then says bye.
                (_, None, None) if waited >= GIVE_UP + Duration::from_secs(5) => {
                    (Some(linked.no_way.text.clone()), linked.no_way.can.clone())
                }
                _ => (None, Vec::new()),
            };
            if let Some(text) = text {
                return self.over(true, Some(Problem { text, can }));
            }
            if let Some(down) = self.down.filter(|_| self.welcome) {
                let rests = self.can_rest();
                let left = if self.keeps && self.watching { WAITS_IN_GAME } else { WAITS }.saturating_sub(now.saturating_duration_since(down));
                if left.is_zero() && rests {
                    let text = format!("Lost the connection to {name}.");
                    return self.go(false, true, Some(Problem { text, can: Vec::new() }));
                }
                if left.is_zero() {
                    let text = format!("Lost the connection to {name}. Ask for a new code to go on.");
                    return self.over(true, Some(Problem { text, can: Vec::new() }));
                }
                self.state.step = Step::Waiting;
                self.state.seconds_left = Some(left.as_millis().div_ceil(1000) as u32);
                (self.state.line, self.state.delay_ms) = (Some(Line::Lost), None);
            } else if self.state.step == Step::Waiting {
                self.state.step = if self.watching { Step::Playing } else { Step::Ready };
                self.state.seconds_left = None;
                self.state.line = Some(Line::Good);
            }
        }
        let words = self.duel.look(now, self.state.step == Step::Playing);
        self.say_duel(words);
        let duel = self.duel.shown(now).map(|table| DuelShown { table, placing: false, said: None });
        if duel != self.told_duel {
            self.parts.page(ToPage::Duel { now: duel.clone().map(Box::new) });
            self.told_duel = duel;
        }
        self.state.friend_pad = self.state.step == Step::Ready && self.parts.pad_held();
        self.show();
    }

    /// What time alone changes while the session is at rest.
    fn look_away(&mut self, now: Instant) {
        let (Some(away), Some(linked)) = (&self.away, &self.linked) else { return };
        let name = linked.name.as_str().to_string();
        let gone = self.down.map(|down| now.saturating_duration_since(down));
        if gone.is_some_and(|gone| gone >= KEPT_WITHOUT_A_LINE) {
            let text = format!("Lost the connection to {name}. Ask for a new code to go on.");
            return self.over(false, Some(Problem { text, can: Vec::new() }));
        }
        let asked = away.asks.map(|since| now.saturating_duration_since(since));
        if gone.is_some() && asked.is_some_and(|asked| asked >= GIVE_UP) {
            self.ask_no_more(Some(format!("{name}'s PC doesn't answer. Try again in a moment, or ask for a new code.")));
        } else if asked.is_some_and(|asked| asked >= INVITE_LASTS) {
            self.ask_no_more(Some(format!("{name} hasn't answered. Try again in a moment.")));
        }
        self.state.step = match (&self.away, self.down) {
            (Some(Away { asks: Some(_) }), None) => Step::Asked,
            (Some(Away { asks: Some(_) }), Some(_)) => Step::Connecting,
            _ => Step::Away,
        };
        self.show();
    }

    fn show(&mut self) {
        if self.shown.as_ref() != Some(&self.state) {
            self.parts.show(&self.state);
            self.shown = Some(self.state.clone());
        }
    }

    /// Ends the session. `mine` when this side ends it, and says so once what
    /// this player has in the game is back.
    fn over(&mut self, mine: bool, problem: Option<Problem>) {
        self.go(mine, false, problem);
    }

    /// Ends the session, or lets it rest.
    fn go(&mut self, mine: bool, rests: bool, problem: Option<Problem>) {
        if self.over || (self.leaving.is_some() && mine) {
            return;
        }
        let reached = mine && self.welcome && self.down.is_none();
        let away = self.trip.as_ref().is_some_and(|trip| !trip.is_home());
        let done = self.leaving.take().map(|leaving| leaving.done).unwrap_or_default();
        self.leaving = Some(Leaving { rests, problem, done, until: None });
        if reached && away {
            for word in self.trip.as_mut().map(Trip::leave).unwrap_or_default() {
                self.say(&word);
            }
            return;
        }
        self.leave(mine);
    }

    fn leave(&mut self, mine: bool) {
        let Some(Leaving { rests, problem, done, .. }) = self.leaving.take() else { return };
        if let Some(trip) = &mut self.trip {
            trip.end();
            self.parts.page(trip.shown());
        }
        if rests {
            self.rest(problem);
            for done in done {
                let _ = done.send(());
            }
            return;
        }
        self.over = true;
        let say = mine && self.welcome;
        if say {
            self.say(&FromFriend::Bye {});
        }
        self.parts.end(say);
        self.state = CoopState { side: problem.is_some().then_some(Who::Friend), problem, ..CoopState::default() };
        self.show();
        for done in done {
            let _ = done.send(());
        }
    }

    /// Nobody plays for now, and the player may ask to come back. Nothing of
    /// the visit is left but the way to the host and the certificate.
    fn rest(&mut self, problem: Option<Problem>) {
        self.parts.call(Some(What::Rests));
        self.parts.page(ToPage::Rest {});
        self.parts.hide_window();
        self.trip = self.trip.as_ref().map(Trip::afresh);
        (self.duel, self.told_duel) = (Table::new(Side::Guest), None);
        (self.welcome, self.watching, self.told_delay) = (false, false, None);
        self.away = Some(Away { asks: None });
        self.rested = true;
        let before = std::mem::take(&mut self.state);
        self.state = CoopState {
            side: before.side,
            step: Step::Away,
            way: before.way,
            name: before.name,
            console: before.console,
            title: before.title,
            problem,
            ..CoopState::default()
        };
        self.show();
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]
mod tests;
