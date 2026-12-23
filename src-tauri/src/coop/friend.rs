//! The friend's side of a session, as host.rs is the host's: one thread hears
//! everything and says what follows, and what reaches out of it is behind
//! `Parts` (friend/real.rs).
//!
//! The picture is a page in a window of its own (src/visit.ts). It makes the
//! certificate this side is known by, holds the connection and passes the
//! host's words on to here, so the window is there, hidden, from the start.

mod real;

pub(super) use real::{close_window, left_by_window, player, start, Code, Page};

use super::path::Heard;
use super::{INVITE_LASTS, SLOW_MS, WAITS};
use crate::core::console::Console;
use crate::core::coop::address::GIVE_UP;
use crate::core::coop::code::{Fingerprint, Name};
use crate::core::coop::state::{CoopState, Line, Problem, Step, ToPage, Who};
use crate::core::coop::turns::{Turn, Way};
use crate::core::coop::words::{self, FromFriend, FromHost, Phase, Why, VERSION};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender};
use std::time::{Duration, Instant};

/// How often the thread looks at what time alone changes.
const LOOK_EVERY: Duration = Duration::from_millis(100);

/// The host is told how long a press takes to show no more often than this.
/// The page says it every second.
const DELAY_EVERY: Duration = Duration::from_millis(900);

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
    AskTurn,
    GiveBack,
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
    told_delay: Option<Instant>,
    state: CoopState,
    shown: Option<CoopState>,
    over: bool,
}

impl<P: Parts> Friend<P> {
    pub fn new(parts: P, me: Name, now: Instant) -> Friend<P> {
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
            told_delay: None,
            state,
            shown: None,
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
            Told::AskTurn => self.say(&FromFriend::AskTurn {}),
            Told::GiveBack => self.say(&FromFriend::GiveBack {}),
            Told::End(done) => {
                self.over(true, None);
                let _ = done.send(());
            }
        }
    }

    fn say(&mut self, word: &FromFriend) {
        if let Ok(text) = serde_json::to_string(word) {
            self.parts.page(ToPage::Say { text });
        }
    }

    fn heard(&mut self, heard: Heard, now: Instant) {
        let Some(linked) = &self.linked else { return };
        match heard {
            Heard::Setup { epoch, ufrag, pass } if self.epoch != Some(epoch) => {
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
                let text = format!("{} ended it.", linked.name.as_str());
                self.over(false, Some(Problem { text, can: Vec::new() }));
            }
            _ => {}
        }
    }

    fn word(&mut self, word: FromHost) {
        let Some(linked) = &self.linked else { return };
        let name = linked.name.as_str().to_string();
        match word {
            FromHost::Welcome { v, .. } if v != VERSION => {
                let text = "You and your friend have different versions of Omoio. Update both, then try again.".into();
                self.over(true, Some(Problem { text, can: Vec::new() }));
            }
            FromHost::Welcome { console, title_id, title, .. } => {
                self.state.console = Some(console);
                self.state.title = Some(title);
                self.title_id = title_id;
                if !self.welcome {
                    self.welcome = true;
                    self.state.step = Step::Ready;
                    self.state.line = Some(Line::Good);
                }
            }
            FromHost::Plays { way, figures } => {
                self.state.way = Some(way);
                self.state.figures = figures;
                self.state.turn = (way == Way::Turns).then_some(Turn::Host);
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
            FromHost::Turn { now } => self.state.turn = Some(now),
            FromHost::Bye { why } => {
                let text = match why {
                    Why::Removed => format!("{name} ended it for you."),
                    Why::GameEnded => format!("{name} stopped the game."),
                    _ => format!("{name} ended it."),
                };
                self.over(false, Some(Problem { text, can: Vec::new() }));
            }
            // The rest is about what is in the game, which the page shows.
            _ => {}
        }
    }

    fn look(&mut self, now: Instant) {
        if self.over {
            return;
        }
        if let Some(linked) = &self.linked {
            let name = linked.name.as_str();
            let waited = now.saturating_duration_since(self.since);
            let (text, can) = match (self.welcome, self.epoch, &linked.code) {
                (true, ..) => (None, Vec::new()),
                // The host's PC answered, but the page and it never met.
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
                let left = WAITS.saturating_sub(now.saturating_duration_since(down));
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
        self.state.friend_pad = self.state.step == Step::Ready && self.parts.pad_held();
        self.show();
    }

    fn show(&mut self) {
        if self.shown.as_ref() != Some(&self.state) {
            self.parts.show(&self.state);
            self.shown = Some(self.state.clone());
        }
    }

    /// Ends the session. `mine` when this side ends it, and says so.
    fn over(&mut self, mine: bool, problem: Option<Problem>) {
        if std::mem::replace(&mut self.over, true) {
            return;
        }
        let say = mine && self.welcome;
        if say {
            self.say(&FromFriend::Bye {});
        }
        self.parts.end(say);
        self.state = CoopState { side: problem.is_some().then_some(Who::Friend), problem, ..CoopState::default() };
        self.show();
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]
mod tests;
