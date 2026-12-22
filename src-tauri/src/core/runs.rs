//! The game modes for the Skylanders games: what a run is and what each
//! press does to it. No emulator tells Omoio that a Skylander fell or that a
//! chapter ended, so the player says both, and every such press can be
//! undone.
//!
//! A run is a list of steps, and everything the menu shows is worked out
//! from them (`view`). Undo marks a step undone and the rest follows. "Out"
//! is only ever a step here: no figure is changed, reset or deleted.
//! Who was drawn is written into the steps, so a saved run never depends on
//! the lists it was drawn from (core/draws.rs, core/roster.rs).

use crate::core::draws::{self, DailyRule, Drawn, Part, Stream};
use crate::core::figures::{class, element, reads, Class, Element, Game};
use crate::core::roster::{self, family};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Mode {
    /// Start with three, and pick one more from a pack after each chapter.
    Unboxing,
    /// A drawn team, and who falls is out.
    LastStanding,
    /// Nobody knows who is next, and nobody is lost.
    Surprise,
    /// The Skylanders of one element only.
    OneElement,
    /// The same three and the same rule for everyone, each day.
    Daily,
}

/// What a fall does.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Falls {
    Out,
    Rests,
    Nothing,
}

/// Who picks from a pack.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Picks {
    #[default]
    You,
    Friend,
    Luck,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Players {
    One,
    OneTeam,
    TeamEach,
}

/// What a run is drawn from, which is also what its code holds.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Setup {
    pub mode: Mode,
    /// Whose Skylanders are drawn, which may be an earlier game than the one
    /// played.
    pub game: Game,
    pub element: Option<Element>,
    pub team: u8,
    pub falls: Falls,
    /// How often Surprise brings someone new by itself.
    pub minutes: Option<u8>,
    pub players: Players,
    pub seed: u32,
}

impl Setup {
    /// The setup with only what its mode can have, so one run has one code.
    pub fn tidy(&self) -> Self {
        let mode = self.mode;
        let pick = |fits: bool, own, otherwise| if fits { own } else { otherwise };
        Self {
            mode,
            game: if mode == Mode::Daily { Game::Spyro } else { self.game },
            element: self.element.filter(|_| mode == Mode::OneElement),
            team: match mode {
                Mode::LastStanding => if matches!(self.team, 1 | 3 | 6) { self.team } else { 6 },
                Mode::Daily => 3,
                _ => 1,
            },
            falls: match mode {
                Mode::Unboxing => pick(self.falls != Falls::Nothing, self.falls, Falls::Rests),
                Mode::LastStanding | Mode::Daily => Falls::Out,
                Mode::Surprise => Falls::Nothing,
                Mode::OneElement => pick(self.falls != Falls::Rests, self.falls, Falls::Nothing),
            },
            minutes: self.minutes.filter(|minutes| mode == Mode::Surprise && matches!(minutes, 3 | 5 | 10)),
            players: match (mode, self.players) {
                (_, Players::One) => Players::One,
                (Mode::Surprise, _) => Players::TeamEach,
                (Mode::LastStanding, players) => players,
                _ => Players::OneTeam,
            },
            seed: self.seed % draws::SEEDS,
        }
    }

    fn seats(&self) -> usize {
        if self.players == Players::One { 1 } else { 2 }
    }

    pub fn title(&self) -> &'static str {
        match self.mode {
            Mode::Unboxing => "Unboxing",
            Mode::LastStanding if self.team == 1 => "One life",
            Mode::LastStanding => "Last one standing",
            Mode::Surprise => "Surprise",
            Mode::OneElement => "One element",
            Mode::Daily => "Daily three",
        }
    }
}

/// A Skylander in a run. A swapper goes by its top half's id.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Member {
    pub id: u16,
    #[serde(default)]
    pub bottom: Option<u16>,
    /// Whose team, where each player has one.
    #[serde(default)]
    pub seat: Option<u8>,
}

impl Member {
    fn new(drawn: Drawn, seat: Option<u8>) -> Self {
        Self { id: drawn.id, bottom: drawn.bottom, seat }
    }

    /// The figures it is, in the order they go on.
    pub fn figures(&self) -> Vec<u16> {
        std::iter::once(self.id).chain(self.bottom).collect()
    }

    pub fn name(&self) -> String {
        self.bottom.map_or_else(|| roster::name(self.id).to_string(), |bottom| roster::mixed_name(self.id, bottom))
    }
}

/// A game the run has been played in.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlayedIn {
    pub title_id: String,
    pub title: String,
    pub game: Game,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Run {
    /// When it was started, in milliseconds, which also names its folder.
    pub id: String,
    pub setup: Setup,
    /// The day of a daily three, counted from 1 January 1970.
    #[serde(default)]
    pub day: Option<u32>,
    #[serde(default)]
    pub picks: Picks,
    /// Played with the player's own saved figures rather than new ones.
    #[serde(default)]
    pub own: bool,
    /// The saved Skylanders such a run is drawn from.
    #[serde(default)]
    pub saved: Vec<u16>,
    #[serde(default)]
    pub guests: bool,
    /// The game it is on in, by title id. `None` while paused.
    #[serde(default)]
    pub on_in: Option<String>,
    #[serde(default)]
    pub games: Vec<PlayedIn>,
    /// Time played.
    #[serde(default)]
    pub seconds: u64,
    /// Whether its figures were copied to the player's own.
    #[serde(default)]
    pub kept: bool,
    #[serde(default)]
    pub steps: Vec<Step>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Step {
    pub at: u64,
    pub seconds: u64,
    #[serde(default)]
    pub undone: bool,
    pub did: Did,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Did {
    Drew(Vec<Member>),
    /// One drawn again before the first chapter.
    Again { out: u16, member: Member },
    /// A chapter finished, and the pack it opened.
    Chapter { pack: Vec<Member> },
    Picked { id: u16, seat: u8 },
    Fell { id: u16 },
    On { id: u16, seat: u8 },
    Off { id: u16 },
    /// The portal emptied without the player taking anything off, as when
    /// the game closes.
    Emptied { ids: Vec<u16> },
    Next(Member),
    Guest { id: u16 },
    Moved { title_id: String, game: Game },
    Ended(How),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum How {
    NobodyLeft,
    Finished,
    Stopped,
    TimeUp,
}

/// Everything the player can do to a run.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Action {
    Again { id: u16 },
    Pick { id: u16 },
    Fell { id: u16 },
    Chapter,
    Undo,
    On { id: u16, seat: u8 },
    Off { id: u16 },
    Guest { id: u16 },
    Pause,
    End(How),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum State {
    Ready,
    Out,
    /// Out until the chapter is done.
    Rests,
    /// The running game doesn't read it.
    Waits,
    /// Its turn hasn't come.
    Later,
    /// Its turn hasn't come, and who it is isn't said.
    Hidden,
    /// Surprise's earlier ones.
    Met,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct MemberView {
    #[serde(flatten)]
    pub member: Member,
    pub name: String,
    /// The ids its other versions go by, and its own.
    pub versions: Vec<u16>,
    pub element: Option<Element>,
    pub class: Option<Class>,
    pub state: State,
    /// The state in words, where it isn't simply ready.
    pub words: Option<String>,
    pub on: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct PackView {
    pub cards: Vec<MemberView>,
    /// The ids picked so far.
    pub picked: Vec<u16>,
    /// Whose pick it is, 0 or 1.
    pub seat: u8,
}

/// A run as the menu and the game's page show it.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct RunView {
    pub id: String,
    pub title: &'static str,
    /// "4 of 6 left".
    pub count: String,
    pub setup: Setup,
    pub code: Option<String>,
    pub day: Option<u32>,
    pub rule: Option<DailyRule>,
    pub picks: Picks,
    pub own: bool,
    pub guests_allowed: bool,
    pub on_in: Option<String>,
    pub games: Vec<PlayedIn>,
    pub kept: bool,
    pub members: Vec<MemberView>,
    pub chapters: u32,
    pub seconds: u64,
    pub guests: usize,
    pub pack: Option<PackView>,
    /// The one put on last, picked first when the run opens again.
    pub last: Option<u16>,
    pub undo: Option<Undo>,
    pub can_fall: bool,
    pub can_redraw: bool,
    pub ended: Option<How>,
    /// Not the first try of its day.
    pub practice: bool,
}

/// What Undo would take back.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Undo {
    Fall,
    Chapter,
    Pick,
    End,
}

/// How long the half hour of a daily three is.
const HALF_HOUR: u64 = 30 * 60;

/// How many cards a pack holds.
const PACK: usize = 3;

struct Slot {
    member: Member,
    state: State,
    fell_in: u32,
    on: bool,
}

struct Pack {
    cards: Vec<Member>,
    picked: Vec<u16>,
}

/// Where the steps have brought a run.
struct Now {
    slots: Vec<Slot>,
    chapters: u32,
    pack: Option<Pack>,
    packs: usize,
    /// Everyone rested and came back, so the next chapter gives no pack.
    no_pack: bool,
    /// How often each Skylander has been shown, by family.
    shown: HashMap<u16, u32>,
    redrawn: bool,
    falls: usize,
    guests: usize,
    last: Option<u16>,
    game: Game,
    ended: Option<How>,
}

impl Now {
    fn slot(&mut self, id: u16) -> Option<&mut Slot> {
        self.slots.iter_mut().find(|slot| slot.member.id == id)
    }

    fn add(&mut self, member: Member) {
        *self.shown.entry(family(member.id)).or_default() += 1;
        self.slots.retain(|slot| slot.member.id != member.id);
        self.slots.push(Slot { member, state: State::Ready, fell_in: 0, on: false });
    }

    fn come_back(&mut self) {
        for slot in self.slots.iter_mut().filter(|slot| slot.state == State::Rests) {
            slot.state = State::Ready;
        }
    }

    /// With everyone still in resting, nobody could play, so all come back.
    fn never_all_resting(&mut self) -> bool {
        let stuck = self.slots.iter().any(|slot| slot.state == State::Rests)
            && !self.slots.iter().any(|slot| slot.state == State::Ready);
        if stuck {
            self.come_back();
        }
        stuck
    }
}

fn rule(run: &Run) -> Option<DailyRule> {
    run.day.map(|day| draws::daily(day).1)
}

fn now(run: &Run) -> Now {
    let rule = rule(run);
    let mut now = Now {
        slots: Vec::new(),
        chapters: 0,
        pack: None,
        packs: 0,
        no_pack: false,
        shown: HashMap::new(),
        redrawn: false,
        falls: 0,
        guests: 0,
        last: None,
        game: run.setup.game,
        ended: None,
    };
    for step in run.steps.iter().filter(|step| !step.undone) {
        match &step.did {
            Did::Drew(members) => members.iter().for_each(|&member| now.add(member)),
            Did::Again { out, member } => {
                now.redrawn = true;
                *now.shown.entry(family(member.id)).or_default() += 1;
                if let Some(slot) = now.slot(*out) {
                    *slot = Slot { member: *member, state: State::Ready, fell_in: 0, on: false };
                }
            }
            Did::Chapter { pack } => {
                now.chapters += 1;
                now.no_pack = false;
                now.come_back();
                if rule == Some(DailyRule::TakeTurns) {
                    // Whoever is on finished it, or was last on if the
                    // portal is empty.
                    let last = now.last.filter(|_| !now.slots.iter().any(|slot| slot.on));
                    for slot in &mut now.slots {
                        if slot.state == State::Ready && (slot.on || Some(slot.member.id) == last) {
                            slot.state = State::Rests;
                        }
                    }
                    now.never_all_resting();
                }
                if !pack.is_empty() {
                    now.packs += 1;
                    for card in pack {
                        *now.shown.entry(family(card.id)).or_default() += 1;
                    }
                    now.pack = Some(Pack { cards: pack.clone(), picked: Vec::new() });
                }
            }
            Did::Picked { id, .. } => {
                let Some(pack) = &mut now.pack else { continue };
                let Some(&card) = pack.cards.iter().find(|card| card.id == *id) else { continue };
                pack.picked.push(*id);
                if pack.picked.len() >= run.setup.seats().min(pack.cards.len()) {
                    now.pack = None;
                }
                if !now.slots.iter().any(|slot| slot.member.id == *id) {
                    now.slots.push(Slot { member: card, state: State::Ready, fell_in: 0, on: false });
                }
            }
            Did::Fell { id } => {
                now.falls += 1;
                if rule == Some(DailyRule::SecondChance) && now.falls == 1 {
                    continue;
                }
                let chapter = now.chapters + 1;
                let falls = run.setup.falls;
                let Some(slot) = now.slot(*id) else { continue };
                match falls {
                    Falls::Out => (slot.state, slot.fell_in) = (State::Out, chapter),
                    Falls::Rests => slot.state = State::Rests,
                    Falls::Nothing => {}
                }
                now.no_pack |= now.never_all_resting();
            }
            Did::On { id, .. } => {
                now.last = Some(*id);
                if let Some(slot) = now.slot(*id) {
                    slot.on = true;
                }
            }
            Did::Off { id } => {
                let Some(slot) = now.slot(*id) else { continue };
                slot.on = false;
                if rule == Some(DailyRule::NoGoingBack) && slot.state == State::Ready {
                    slot.state = State::Rests;
                    now.never_all_resting();
                }
            }
            Did::Emptied { ids } => {
                for slot in now.slots.iter_mut().filter(|slot| ids.contains(&slot.member.id)) {
                    slot.on = false;
                }
            }
            Did::Next(member) => {
                for slot in now.slots.iter_mut().filter(|slot| slot.member.seat == member.seat) {
                    slot.state = State::Met;
                }
                now.add(*member);
            }
            Did::Guest { .. } => now.guests += 1,
            Did::Moved { game, .. } => now.game = *game,
            Did::Ended(how) => now.ended = Some(*how),
        }
    }
    // In order, only the first of those still in, or the first two for two.
    if matches!(rule, Some(DailyRule::InOrder | DailyRule::Blind)) {
        let later = if rule == Some(DailyRule::Blind) { State::Hidden } else { State::Later };
        for slot in now.slots.iter_mut().filter(|slot| slot.state == State::Ready).skip(run.setup.seats()) {
            slot.state = later;
        }
    }
    now.ended = now.ended.or_else(|| {
        if rule == Some(DailyRule::HalfHour) && run.seconds >= HALF_HOUR {
            Some(How::TimeUp)
        } else if !now.slots.is_empty() && now.pack.is_none() && now.slots.iter().all(|slot| slot.state == State::Out) {
            Some(How::NobodyLeft)
        } else {
            None
        }
    });
    now
}

/// Everyone a run draws from, in the order drawn.
fn order(run: &Run, game: Game) -> Vec<Drawn> {
    if !run.own || run.saved.is_empty() {
        return draws::drawn(run.setup.seed, game, run.setup.element);
    }
    let has = |id: u16| run.saved.iter().any(|&saved| family(saved) == family(id));
    draws::drawn_from(
        run.setup.seed,
        roster::pool(game).into_iter().map(|one| one.id).filter(|&id| has(id)).collect(),
        run.saved.iter().copied().filter(|id| (1000..1016).contains(id)).collect(),
    )
}

/// The first `size` of `order` that `taken` lets through, each of another
/// element than the `with` they join, as far as that goes.
fn team(order: &[Drawn], size: usize, with: &[u16], taken: impl Fn(u16) -> bool) -> Vec<Drawn> {
    let mut elements: Vec<Option<Element>> = with.iter().map(|&id| element(id)).collect();
    let mut left: Vec<Drawn> = order.iter().copied().filter(|one| !taken(one.id)).collect();
    let mut team = Vec::new();
    while team.len() < size && !left.is_empty() {
        let next = left.iter().position(|one| !elements.contains(&element(one.id))).unwrap_or(0);
        let one = left.remove(next);
        elements.push(element(one.id));
        team.push(one);
    }
    team
}

/// Those who haven't been shown for longest, in the order drawn: everyone is
/// shown once before anyone comes back.
fn unseen<'a>(now: &'a Now, order: Vec<Drawn>, may: impl Fn(&Drawn) -> bool + 'a) -> impl Iterator<Item = Drawn> + 'a {
    let mut left: Vec<Drawn> = order.into_iter().filter(|one| may(one)).collect();
    left.sort_by_key(|one| now.shown.get(&family(one.id)).copied().unwrap_or(0));
    left.into_iter()
}

/// How many saved Skylanders a run needs to be drawn from them alone.
pub fn needs_saved(setup: &Setup) -> Option<usize> {
    match setup.mode {
        Mode::LastStanding => Some(usize::from(setup.team) * if setup.players == Players::TeamEach { 2 } else { 1 }),
        // Fewer would hardly be a surprise.
        Mode::Surprise => Some(6),
        _ => None,
    }
}

/// How many Skylanders can be drawn from the player's `saved` figures.
pub fn drawable(saved: &[u16], game: Game) -> usize {
    let has = |id: u16| saved.iter().any(|&one| family(one) == family(id));
    let (tops, whole): (Vec<u16>, Vec<u16>) =
        roster::pool(game).into_iter().map(|one| one.id).filter(|&id| has(id)).partition(|id| (2000..2016).contains(id));
    let mut bottoms: Vec<u16> = saved.iter().copied().filter(|id| (1000..1016).contains(id)).collect();
    bottoms.sort_unstable();
    bottoms.dedup();
    whole.len() + tops.len().min(bottoms.len())
}

/// Starts a run in `game`: draws its first Skylanders.
pub fn start(mut run: Run, game: PlayedIn, at: u64) -> Result<Run, &'static str> {
    run.setup = run.setup.tidy();
    let setup = &mut run.setup;
    if setup.mode == Mode::OneElement {
        let element = setup.element.unwrap_or_else(|| draws::drawn_element(setup.seed, setup.game));
        if !draws::elements(setup.game).contains(&element) {
            return Err("This game has no Skylanders of that element.");
        }
        setup.element = Some(element);
    }
    if run.own && needs_saved(&run.setup).is_some_and(|needs| drawable(&run.saved, run.setup.game) < needs) {
        return Err("You don't have enough saved Skylanders for that.");
    }
    let order = order(&run, run.setup.game);
    let members = match run.setup.mode {
        Mode::Unboxing => order[..PACK].iter().map(|&one| Member::new(one, None)).collect(),
        Mode::OneElement => order.iter().map(|&one| Member::new(one, None)).collect(),
        Mode::Daily => draws::daily(run.day.ok_or("A daily three needs its day.")?).0.into_iter().map(|one| Member::new(one, None)).collect(),
        Mode::LastStanding | Mode::Surprise => {
            let mut members: Vec<Member> = Vec::new();
            for seat in 0..if run.setup.players == Players::TeamEach { 2 } else { 1 } {
                let drawn = team(&order, usize::from(run.setup.team), &[], |id| members.iter().any(|member| member.id == id));
                let seat = (run.setup.players == Players::TeamEach).then_some(seat);
                members.extend(drawn.into_iter().map(|one| Member::new(one, seat)));
            }
            members
        }
    };
    run.on_in = Some(game.title_id.clone());
    run.games = vec![game];
    push(&mut run, Did::Drew(members), at);
    Ok(run)
}

fn push(run: &mut Run, did: Did, at: u64) {
    let seconds = run.seconds;
    run.steps.push(Step { at, seconds, undone: false, did });
}

/// Goes on with the run in another game, or in the same one again. The
/// Skylanders of a later game join what is still to be drawn.
pub fn go_on_in(run: &mut Run, game: PlayedIn, pool: Game, at: u64) {
    let same = run.games.last().is_some_and(|last| last.title_id == game.title_id);
    run.on_in = Some(game.title_id.clone());
    if same {
        return;
    }
    push(run, Did::Moved { title_id: game.title_id.clone(), game: pool }, at);
    run.games.retain(|played| played.title_id != game.title_id);
    run.games.push(game);
    if run.setup.mode == Mode::OneElement {
        let now = now(run);
        let known: Vec<u16> = now.slots.iter().map(|slot| family(slot.member.id)).collect();
        let joining: Vec<Member> = order(run, pool)
            .into_iter()
            .filter(|one| !known.contains(&family(one.id)))
            .map(|one| Member::new(one, None))
            .collect();
        if !joining.is_empty() {
            push(run, Did::Drew(joining), at);
        }
    }
}

/// Who comes next in a Surprise, for the player at `seat`, among those `may`
/// lets through.
pub fn next_for(run: &Run, seat: Option<u8>, may: impl Fn(&Drawn) -> bool) -> Option<Member> {
    let now = now(run);
    let playing: Vec<u16> = now.slots.iter().filter(|slot| slot.state == State::Ready).map(|slot| slot.member.id).collect();
    let order = order(run, now.game);
    let next = unseen(&now, order, |one| !playing.contains(&one.id) && may(one)).next();
    next.map(|one| Member::new(one, seat))
}

/// Records that `member` came in for the one before it.
pub fn came_in(run: &mut Run, member: Member, at: u64) {
    push(run, Did::Next(member), at);
}

/// Records what is no longer on the portal though nobody took it off, as
/// when the game closed.
pub fn emptied(run: &mut Run, at: u64) -> bool {
    let ids: Vec<u16> = now(run).slots.iter().filter(|slot| slot.on).map(|slot| slot.member.id).collect();
    if ids.is_empty() {
        return false;
    }
    push(run, Did::Emptied { ids }, at);
    true
}

/// The step Undo takes back. A pick luck made goes with its chapter.
fn undoable(run: &Run) -> Option<(usize, Undo)> {
    run.steps.iter().enumerate().rev().filter(|(_, step)| !step.undone).find_map(|(at, step)| {
        let what = match step.did {
            Did::Fell { .. } => Undo::Fall,
            Did::Chapter { .. } => Undo::Chapter,
            Did::Picked { .. } if run.picks != Picks::Luck => Undo::Pick,
            Did::Ended(_) => Undo::End,
            _ => return None,
        };
        Some((at, what))
    })
}

fn undo(run: &mut Run, at: u64) -> Result<(), &'static str> {
    let (first, what) = undoable(run).ok_or("There is nothing to undo.")?;
    let fallen = match run.steps[first].did {
        Did::Fell { id } => Some(id),
        _ => None,
    };
    run.steps[first].undone = true;
    let mut came_off = false;
    for step in &mut run.steps[first + 1..] {
        // What the step brought with it goes too. The one who fell came off
        // because of it, which must not count as having been taken off.
        let follows = match step.did {
            Did::Picked { .. } => what == Undo::Chapter,
            Did::Next(_) => matches!(what, Undo::Chapter | Undo::Fall),
            Did::Off { id } if Some(id) == fallen => {
                came_off = true;
                true
            }
            _ => false,
        };
        step.undone |= follows;
    }
    if let (Some(id), true) = (fallen, came_off) {
        push(run, Did::Emptied { ids: vec![id] }, at);
    }
    Ok(())
}

/// Does what the player pressed, or says why not.
pub fn act(run: &mut Run, action: Action, at: u64) -> Result<(), &'static str> {
    let now = now(run);
    if now.ended.is_some() && !matches!(action, Action::Undo | Action::Off { .. } | Action::Pause) {
        return Err("This run is over.");
    }
    let state = |id: u16| now.slots.iter().find(|slot| slot.member.id == id).map(|slot| slot.state);
    let mode = run.setup.mode;
    match action {
        Action::Again { id } => {
            let old = now.slots.iter().find(|slot| slot.member.id == id).ok_or("That Skylander isn't in this run.")?;
            if mode != Mode::LastStanding || now.redrawn || now.chapters > 0 || now.falls > 0 {
                return Err("One Skylander can be drawn again, once, before the first chapter is done.");
            }
            if old.on {
                return Err("Take it off the portal first.");
            }
            let with: Vec<u16> = now
                .slots
                .iter()
                .filter(|slot| slot.member.seat == old.member.seat && slot.member.id != id)
                .map(|slot| slot.member.id)
                .collect();
            let next = team(&order(run, now.game), 1, &with, |id| now.shown.contains_key(&family(id)));
            let &next = next.first().ok_or("There is nobody else to draw.")?;
            let member = Member::new(next, old.member.seat);
            push(run, Did::Again { out: id, member }, at);
        }
        Action::Pick { id } => {
            let pack = now.pack.as_ref().ok_or("There is no pack to pick from.")?;
            if !pack.cards.iter().any(|card| card.id == id) || pack.picked.contains(&id) {
                return Err("That card isn't there to pick.");
            }
            let seat = picker(run, &now, pack.picked.len());
            push(run, Did::Picked { id, seat }, at);
        }
        Action::Fell { id } => {
            if mode != Mode::Surprise && run.setup.falls == Falls::Nothing {
                return Err("Nothing happens to those who fall in this run.");
            }
            if state(id) != Some(State::Ready) {
                return Err("That Skylander isn't playing.");
            }
            let seat = now.slots.iter().find(|slot| slot.member.id == id).and_then(|slot| slot.member.seat);
            push(run, Did::Fell { id }, at);
            if mode == Mode::Surprise {
                let next = next_for(run, seat, |_| true).ok_or("There is nobody else to draw.")?;
                came_in(run, next, at);
            }
        }
        Action::Chapter => chapter(run, &now, at)?,
        Action::Undo => undo(run, at)?,
        Action::On { id, seat } => {
            if state(id) != Some(State::Ready) {
                return Err("That Skylander can't go on now.");
            }
            push(run, Did::On { id, seat }, at);
        }
        Action::Off { id } => {
            if now.slots.iter().any(|slot| slot.member.id == id && slot.on) {
                push(run, Did::Off { id }, at);
            }
        }
        Action::Guest { id } => {
            if !run.guests {
                return Err("This run takes no guests.");
            }
            push(run, Did::Guest { id }, at);
        }
        Action::Pause => {
            emptied(run, at);
            run.on_in = None;
        }
        Action::End(how @ (How::Finished | How::Stopped)) => push(run, Did::Ended(how), at),
        Action::End(_) => return Err("A run can't be ended like that."),
    }
    Ok(())
}

/// Whose pick it is, with `picked` cards gone from the pack: who picks first
/// changes with each pack.
fn picker(run: &Run, now: &Now, picked: usize) -> u8 {
    ((now.packs.saturating_sub(1) + picked) % run.setup.seats()) as u8
}

fn chapter(run: &mut Run, before: &Now, at: u64) -> Result<(), &'static str> {
    if before.pack.is_some() {
        return Err("Pick from the pack first.");
    }
    let mut pack = Vec::new();
    if run.setup.mode == Mode::Unboxing && !before.no_pack {
        let owned = |id: u16| before.slots.iter().any(|slot| family(slot.member.id) == family(id));
        pack = unseen(before, order(run, before.game), |one| !owned(one.id)).take(PACK).map(|one| Member::new(one, None)).collect();
    }
    let cards = pack.clone();
    push(run, Did::Chapter { pack }, at);
    if run.picks == Picks::Luck && !cards.is_empty() {
        let mut luck = Stream::new(run.setup.seed, Part::Luck);
        let mut left = cards;
        for _ in 0..before.packs * run.setup.seats() {
            luck.below(PACK);
        }
        for picked in 0..run.setup.seats().min(left.len()) {
            let card = left.remove(luck.below(left.len()));
            let seat = ((before.packs + picked) % run.setup.seats()) as u8;
            push(run, Did::Picked { id: card.id, seat }, at);
        }
    }
    if run.setup.mode == Mode::Surprise {
        let playing: Vec<Option<u8>> =
            before.slots.iter().filter(|slot| slot.state == State::Ready).map(|slot| slot.member.seat).collect();
        for seat in playing {
            let next = next_for(run, seat, |_| true).ok_or("There is nobody else to draw.")?;
            came_in(run, next, at);
        }
    }
    Ok(())
}

/// The game's name without "Skylanders", for a short line.
fn short(game: Game) -> &'static str {
    game.name().trim_start_matches("Skylanders ")
}

fn element_name(element: Element) -> String {
    format!("{element:?}")
}

/// A run worked out from its steps. `can_read` says whether the game it is
/// on in reads a figure.
pub fn view(run: &Run, can_read: impl Fn(u16) -> bool) -> RunView {
    let mut now = now(run);
    for slot in &mut now.slots {
        if matches!(slot.state, State::Ready | State::Rests) && !slot.member.figures().into_iter().all(&can_read) {
            slot.state = State::Waits;
        }
    }
    let show = |member: Member, state: State, fell_in: u32, on: bool, before: Option<&str>| {
        if state == State::Hidden {
            let member = Member { id: 0, bottom: None, seat: member.seat };
            return MemberView {
                member,
                name: "Not shown yet".to_string(),
                versions: Vec::new(),
                element: None,
                class: None,
                state,
                words: Some("Comes when you need it".to_string()),
                on: false,
            };
        }
        let words = match state {
            _ if on => Some("On the portal".to_string()),
            State::Out => Some(format!("Fell in chapter {fell_in}")),
            State::Rests => Some("Back next chapter".to_string()),
            State::Later => Some(format!("After {}", before.unwrap_or("the others"))),
            State::Met => Some("Met".to_string()),
            State::Waits => {
                let first = [Game::Giants, Game::SwapForce, Game::TrapTeam, Game::SuperChargers, Game::Imaginators]
                    .into_iter()
                    .find(|&game| member.figures().into_iter().all(|id| reads(game, id, 0)));
                Some(format!("Waits for {}", first.map_or("another game", short)))
            }
            State::Ready | State::Hidden => None,
        };
        MemberView {
            member,
            name: member.name(),
            versions: roster::versions(member.id),
            element: element(member.id),
            class: class(member.id),
            state,
            words,
            on,
        }
    };
    let mut members: Vec<MemberView> = Vec::new();
    for slot in &now.slots {
        let before = members.iter().rev().find(|one| one.state != State::Out).map(|one| one.name.clone());
        members.push(show(slot.member, slot.state, slot.fell_in, slot.on, before.as_deref()));
    }
    let left = now.slots.iter().filter(|slot| slot.state != State::Out).count();
    let count = match run.setup.mode {
        Mode::Unboxing => format!("{} of {}", now.slots.len(), roster::pool(now.game).len()),
        Mode::Surprise => format!("{} met", now.slots.len()),
        Mode::OneElement => format!("{} only", run.setup.element.map_or_else(String::new, element_name)),
        Mode::LastStanding | Mode::Daily => match (now.slots.len(), left) {
            (1, 1) => "Still standing".to_string(),
            (_, 0) => "Nobody left".to_string(),
            (all, left) => format!("{left} of {all} left"),
        },
    };
    let pack = now.pack.as_ref().map(|pack| PackView {
        cards: pack.cards.iter().map(|&card| show(card, State::Ready, 0, false, None)).collect(),
        picked: pack.picked.clone(),
        seat: picker(run, &now, pack.picked.len()),
    });
    let over = now.ended.is_some();
    RunView {
        id: run.id.clone(),
        title: run.setup.title(),
        count,
        code: if run.own && needs_saved(&run.setup).is_some() { None } else { draws::code(&run.setup) },
        setup: run.setup.clone(),
        day: run.day,
        rule: rule(run),
        picks: run.picks,
        own: run.own,
        guests_allowed: run.guests,
        on_in: run.on_in.clone(),
        games: run.games.clone(),
        kept: run.kept,
        members,
        chapters: now.chapters,
        seconds: run.seconds,
        guests: now.guests,
        pack,
        last: now.last,
        undo: undoable(run).map(|(_, what)| what),
        can_fall: !over && (run.setup.mode == Mode::Surprise || run.setup.falls != Falls::Nothing),
        can_redraw: !over && run.setup.mode == Mode::LastStanding && !now.redrawn && now.chapters == 0 && now.falls == 0,
        ended: now.ended,
        practice: false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn played(game: Game) -> PlayedIn {
        PlayedIn { title_id: format!("{game:?}"), title: game.name().to_string(), game }
    }

    fn setup(mode: Mode, game: Game) -> Setup {
        Setup { mode, game, element: None, team: 6, falls: Falls::Out, minutes: None, players: Players::One, seed: 1234 }
    }

    fn blank(setup: Setup) -> Run {
        Run {
            id: "1".to_string(),
            setup,
            day: None,
            picks: Picks::You,
            own: false,
            saved: Vec::new(),
            guests: true,
            on_in: None,
            games: Vec::new(),
            seconds: 0,
            kept: false,
            steps: Vec::new(),
        }
    }

    fn started(setup: Setup) -> Run {
        let game = played(setup.game);
        start(blank(setup), game, 0).unwrap()
    }

    /// The daily three of the first day with `wanted` as its rule.
    fn on_a_day_with(wanted: DailyRule) -> Run {
        let day = (0..).find(|&day| draws::daily(day).1 == wanted).unwrap();
        start(Run { day: Some(day), ..blank(setup(Mode::Daily, Game::Giants)) }, played(Game::Giants), 0).unwrap()
    }

    fn all(run: &Run) -> RunView {
        view(run, |_| true)
    }

    fn ids(run: &Run) -> Vec<u16> {
        all(run).members.iter().map(|one| one.member.id).collect()
    }

    fn states(run: &Run) -> Vec<State> {
        all(run).members.iter().map(|one| one.state).collect()
    }

    fn does(run: &mut Run, action: Action) {
        act(run, action.clone(), 0).unwrap_or_else(|why| panic!("{action:?}: {why}"));
    }

    fn put_on(run: &mut Run, id: u16) {
        does(run, Action::On { id, seat: 0 });
    }

    #[test]
    fn who_falls_is_out_until_it_is_undone() {
        let mut run = started(setup(Mode::LastStanding, Game::TrapTeam));
        let team = ids(&run);
        assert_eq!(team.len(), 6);
        assert_eq!(all(&run).count, "6 of 6 left");
        does(&mut run, Action::Chapter);
        put_on(&mut run, team[2]);
        does(&mut run, Action::Fell { id: team[2] });
        does(&mut run, Action::Off { id: team[2] });
        let shown = all(&run);
        assert_eq!(shown.count, "5 of 6 left");
        assert_eq!(shown.members[2].words.as_deref(), Some("Fell in chapter 2"));
        assert!(act(&mut run, Action::On { id: team[2], seat: 0 }, 0).is_err());
        assert!(act(&mut run, Action::Fell { id: team[2] }, 0).is_err(), "it can't fall twice");
        does(&mut run, Action::Undo);
        assert_eq!(states(&run), [State::Ready; 6]);
        assert!(!all(&run).members[2].on, "it is still off the portal");
        does(&mut run, Action::Undo);
        assert_eq!(all(&run).chapters, 0);
        assert_eq!(act(&mut run, Action::Undo, 0), Err("There is nothing to undo."));
    }

    #[test]
    fn the_last_fall_ends_the_run_and_can_be_undone() {
        let mut run = started(Setup { team: 3, ..setup(Mode::LastStanding, Game::Giants) });
        for id in ids(&run) {
            assert_eq!(all(&run).ended, None);
            does(&mut run, Action::Fell { id });
        }
        assert_eq!(all(&run).ended, Some(How::NobodyLeft));
        assert_eq!(act(&mut run, Action::Chapter, 0), Err("This run is over."));
        does(&mut run, Action::Undo);
        assert_eq!((all(&run).ended, all(&run).count.as_str()), (None, "1 of 3 left"));
        does(&mut run, Action::End(How::Finished));
        assert_eq!(all(&run).ended, Some(How::Finished));
        does(&mut run, Action::Undo);
        assert_eq!(all(&run).ended, None);
    }

    #[test]
    fn one_can_be_drawn_again_once_before_the_first_chapter() {
        let mut run = started(setup(Mode::LastStanding, Game::TrapTeam));
        let team = ids(&run);
        does(&mut run, Action::Again { id: team[1] });
        let after = ids(&run);
        assert_eq!((after[0], after.len()), (team[0], 6));
        assert!(!team.contains(&after[1]));
        let elements: std::collections::HashSet<String> = after.iter().map(|&id| format!("{:?}", element(id))).collect();
        assert_eq!(elements.len(), 6, "still six elements");
        assert!(act(&mut run, Action::Again { id: after[2] }, 0).is_err());
    }

    #[test]
    fn two_teams_never_share_and_each_has_six_elements() {
        for seed in 0..500 {
            let run = started(Setup { players: Players::TeamEach, seed, ..setup(Mode::LastStanding, Game::TrapTeam) });
            let members = all(&run).members;
            assert_eq!(members.len(), 12);
            let who: std::collections::HashSet<u16> = members.iter().map(|one| family(one.member.id)).collect();
            assert_eq!(who.len(), 12, "seed {seed}");
            for seat in [0, 1] {
                let elements: std::collections::HashSet<String> =
                    members.iter().filter(|one| one.member.seat == Some(seat)).map(|one| format!("{:?}", one.element)).collect();
                assert_eq!(elements.len(), 6, "seed {seed}, seat {seat}");
            }
        }
    }

    fn unboxing(falls: Falls) -> Run {
        started(Setup { falls, ..setup(Mode::Unboxing, Game::Giants) })
    }

    fn pack(run: &Run) -> Vec<u16> {
        all(run).pack.map(|pack| pack.cards.iter().map(|card| card.member.id).collect()).unwrap_or_default()
    }

    #[test]
    fn packs_are_the_same_whatever_was_picked_until_everyone_has_been_shown() {
        let play = |pick: fn(usize) -> usize| {
            let mut run = unboxing(Falls::Rests);
            let mut packs = Vec::new();
            for round in 0..15 {
                does(&mut run, Action::Chapter);
                let cards = pack(&run);
                assert_eq!(act(&mut run, Action::Chapter, 0), Err("Pick from the pack first."));
                does(&mut run, Action::Pick { id: cards[pick(round) % cards.len()] });
                packs.push(cards);
            }
            (packs, ids(&run), run)
        };
        let (first, mine, mut run) = play(|_| 0);
        let (second, theirs, _) = play(|round| round);
        assert_eq!(first, second);
        assert_ne!(mine, theirs);
        // 3 and 15 packs of 3 is everyone in Giants: now those not picked.
        let mut seen: Vec<u16> = first.concat();
        seen.extend(&mine[..3]);
        seen.sort_unstable();
        seen.dedup();
        assert_eq!(seen.len(), 48);
        does(&mut run, Action::Chapter);
        let again = pack(&run);
        assert_eq!(again.len(), 3);
        assert!(again.iter().all(|id| !mine.contains(id)));
        assert_eq!(all(&run).count, "18 of 48");
    }

    #[test]
    fn a_pick_and_then_its_chapter_are_undone() {
        let mut run = unboxing(Falls::Rests);
        does(&mut run, Action::Chapter);
        let cards = pack(&run);
        does(&mut run, Action::Pick { id: cards[1] });
        assert_eq!(all(&run).undo, Some(Undo::Pick));
        does(&mut run, Action::Undo);
        assert_eq!((pack(&run), ids(&run).len()), (cards.clone(), 3));
        does(&mut run, Action::Undo);
        assert_eq!((pack(&run).len(), all(&run).chapters), (0, 0));
        does(&mut run, Action::Chapter);
        assert_eq!(pack(&run), cards, "the same pack comes again");
        // Luck picks by itself, so its pick goes with the chapter.
        let mut run = Run { picks: Picks::Luck, ..unboxing(Falls::Rests) };
        does(&mut run, Action::Chapter);
        assert_eq!((pack(&run).len(), ids(&run).len()), (0, 4));
        does(&mut run, Action::Undo);
        assert_eq!((all(&run).chapters, ids(&run).len()), (0, 3));
    }

    #[test]
    fn those_resting_come_back_with_the_next_chapter_or_all_at_once() {
        let mut run = unboxing(Falls::Rests);
        let mine = ids(&run);
        does(&mut run, Action::Fell { id: mine[0] });
        assert_eq!(states(&run), [State::Rests, State::Ready, State::Ready]);
        does(&mut run, Action::Fell { id: mine[1] });
        does(&mut run, Action::Fell { id: mine[2] });
        assert_eq!(states(&run), [State::Ready; 3], "everyone rested, so everyone is back");
        does(&mut run, Action::Chapter);
        assert!(pack(&run).is_empty(), "and that chapter gives no pack");
        does(&mut run, Action::Fell { id: mine[0] });
        does(&mut run, Action::Chapter);
        assert_eq!(states(&run), [State::Ready; 3]);
        assert_eq!(pack(&run).len(), 3);
    }

    #[test]
    fn two_players_take_turns_to_pick_first() {
        let mut run = started(Setup { players: Players::TeamEach, falls: Falls::Rests, ..setup(Mode::Unboxing, Game::Giants) });
        assert_eq!(run.setup.players, Players::OneTeam, "one shared collection");
        let mut firsts = Vec::new();
        for _ in 0..3 {
            does(&mut run, Action::Chapter);
            let shown = all(&run).pack.unwrap();
            firsts.push(shown.seat);
            does(&mut run, Action::Pick { id: shown.cards[0].member.id });
            assert_eq!(all(&run).pack.unwrap().seat, 1 - shown.seat);
            assert!(act(&mut run, Action::Pick { id: shown.cards[0].member.id }, 0).is_err(), "gone already");
            does(&mut run, Action::Pick { id: shown.cards[2].member.id });
            assert!(pack(&run).is_empty());
        }
        assert_eq!(firsts, [0, 1, 0]);
    }

    #[test]
    fn surprise_repeats_nobody_until_all_have_been() {
        let mut run = started(setup(Mode::Surprise, Game::Giants));
        let mut met = vec![ids(&run)[0]];
        for round in 1..48 {
            let playing = *met.last().unwrap();
            does(&mut run, if round % 2 == 0 { Action::Chapter } else { Action::Fell { id: playing } });
            met.push(*ids(&run).last().unwrap());
        }
        let mut each = met.clone();
        each.sort_unstable();
        each.dedup();
        assert_eq!(each.len(), 48);
        assert_eq!(all(&run).count, "48 met");
        assert_eq!(all(&run).members.iter().filter(|one| one.state == State::Ready).count(), 1);
        does(&mut run, Action::Chapter);
        assert_eq!(*ids(&run).last().unwrap(), met[0], "then from the start");
        does(&mut run, Action::Undo);
        assert_eq!(*ids(&run).last().unwrap(), met[47]);
    }

    #[test]
    fn one_each_in_a_surprise_for_two() {
        let mut run = started(Setup { players: Players::OneTeam, ..setup(Mode::Surprise, Game::Giants) });
        let playing = |run: &Run| -> Vec<(u16, Option<u8>)> {
            all(run).members.iter().filter(|one| one.state == State::Ready).map(|one| (one.member.id, one.member.seat)).collect()
        };
        let first = playing(&run);
        assert_eq!(first.len(), 2);
        does(&mut run, Action::Fell { id: first[0].0 });
        let second = playing(&run);
        assert!(second.contains(&first[1]) && !second.contains(&first[0]));
        does(&mut run, Action::Chapter);
        let third = playing(&run);
        assert_eq!(third.len(), 2);
        assert!(third.iter().all(|one| !second.contains(one)));
        assert_ne!(third[0].1, third[1].1);
    }

    #[test]
    fn one_element_lets_only_that_element_in() {
        let mut run = started(Setup { element: Some(Element::Light), falls: Falls::Nothing, ..setup(Mode::OneElement, Game::TrapTeam) });
        assert_eq!(all(&run).count, "Light only");
        assert_eq!(ids(&run).len(), 2);
        let mine = ids(&run);
        assert!(act(&mut run, Action::Fell { id: mine[0] }, 0).is_err());
        let gone = start(blank(run.setup.clone()), played(Game::Giants), 0);
        assert!(gone.is_ok());
        let none = blank(Setup { element: Some(Element::Light), ..setup(Mode::OneElement, Game::Giants) });
        assert!(start(none, played(Game::Giants), 0).is_err(), "Giants has no Light");
        go_on_in(&mut run, played(Game::SuperChargers), Game::SuperChargers, 0);
        assert_eq!(ids(&run).len(), 3, "Astroblast joins");
        let drawn = started(setup(Mode::OneElement, Game::Giants));
        assert!(drawn.setup.element.is_some());
    }

    #[test]
    fn a_run_goes_on_in_another_game_and_back() {
        let mut run = started(Setup { falls: Falls::Rests, ..setup(Mode::Unboxing, Game::Giants) });
        go_on_in(&mut run, played(Game::TrapTeam), Game::TrapTeam, 0);
        assert!(all(&run).count.ends_with("of 132"));
        // Pick somebody only Trap Team reads.
        let newer = loop {
            does(&mut run, Action::Chapter);
            let cards = pack(&run);
            let newer = cards.iter().copied().find(|&id| !reads(Game::Giants, id, 0));
            does(&mut run, Action::Pick { id: newer.unwrap_or(cards[0]) });
            if let Some(id) = newer {
                break id;
            }
        };
        go_on_in(&mut run, played(Game::Giants), Game::Giants, 0);
        assert_eq!(run.games.len(), 2);
        let back = view(&run, |id| reads(Game::Giants, id, 0));
        let waiting = back.members.iter().find(|one| one.member.id == newer).unwrap();
        assert_eq!(waiting.state, State::Waits);
        assert!(waiting.words.as_ref().unwrap().starts_with("Waits for "));
        does(&mut run, Action::Pause);
        assert_eq!(run.on_in, None);
        let steps = run.steps.len();
        go_on_in(&mut run, played(Game::Giants), Game::Giants, 0);
        assert_eq!((run.steps.len(), run.on_in.as_deref()), (steps, Some("Giants")));
    }

    #[test]
    fn in_order_and_blind_open_one_at_a_time() {
        let mut run = on_a_day_with(DailyRule::InOrder);
        let team = ids(&run);
        assert_eq!(states(&run), [State::Ready, State::Later, State::Later]);
        assert_eq!(all(&run).members[1].words.as_deref(), Some(format!("After {}", roster::name(team[0])).as_str()));
        assert!(act(&mut run, Action::On { id: team[1], seat: 0 }, 0).is_err());
        does(&mut run, Action::Fell { id: team[0] });
        assert_eq!(states(&run), [State::Out, State::Ready, State::Later]);
        let mut blind = on_a_day_with(DailyRule::Blind);
        let shown = all(&blind);
        assert_eq!((shown.members[1].state, shown.members[1].member.id), (State::Hidden, 0), "and who isn't said");
        does(&mut blind, Action::Fell { id: shown.members[0].member.id });
        assert_ne!(all(&blind).members[1].member.id, 0);
    }

    #[test]
    fn there_is_no_going_back_until_the_chapter_is_done() {
        let mut run = on_a_day_with(DailyRule::NoGoingBack);
        let team = ids(&run);
        put_on(&mut run, team[0]);
        does(&mut run, Action::Off { id: team[0] });
        assert_eq!(states(&run), [State::Rests, State::Ready, State::Ready]);
        does(&mut run, Action::Chapter);
        assert_eq!(states(&run), [State::Ready; 3]);
        // A wrong press of "It fell" doesn't cost the figure its turn.
        put_on(&mut run, team[1]);
        does(&mut run, Action::Fell { id: team[1] });
        does(&mut run, Action::Off { id: team[1] });
        does(&mut run, Action::Undo);
        assert_eq!(states(&run), [State::Ready; 3]);
        // The game closing takes nobody's turn either.
        put_on(&mut run, team[2]);
        assert!(emptied(&mut run, 0));
        assert!(!emptied(&mut run, 0));
        assert_eq!(states(&run), [State::Ready; 3]);
        // All three used up would leave nobody to play.
        for id in &team {
            put_on(&mut run, *id);
            does(&mut run, Action::Off { id: *id });
        }
        assert_eq!(states(&run), [State::Ready; 3]);
    }

    #[test]
    fn whoever_finished_a_chapter_sits_out_the_next() {
        let mut run = on_a_day_with(DailyRule::TakeTurns);
        let team = ids(&run);
        put_on(&mut run, team[0]);
        does(&mut run, Action::Chapter);
        assert_eq!(states(&run), [State::Rests, State::Ready, State::Ready]);
        does(&mut run, Action::Off { id: team[0] });
        put_on(&mut run, team[1]);
        does(&mut run, Action::Chapter);
        assert_eq!(states(&run), [State::Ready, State::Rests, State::Ready]);
        does(&mut run, Action::Fell { id: team[0] });
        does(&mut run, Action::Fell { id: team[2] });
        assert_eq!(states(&run), [State::Out, State::Ready, State::Out], "the only one left plays on");
    }

    #[test]
    fn the_first_fall_of_a_second_chance_does_not_count() {
        let mut run = on_a_day_with(DailyRule::SecondChance);
        let team = ids(&run);
        does(&mut run, Action::Fell { id: team[0] });
        assert_eq!(states(&run), [State::Ready; 3]);
        does(&mut run, Action::Fell { id: team[0] });
        assert_eq!(states(&run)[0], State::Out);
    }

    #[test]
    fn half_an_hour_is_up_after_half_an_hour() {
        let mut run = on_a_day_with(DailyRule::HalfHour);
        run.seconds = HALF_HOUR - 1;
        does(&mut run, Action::Chapter);
        assert_eq!(all(&run).ended, None);
        run.seconds = HALF_HOUR;
        assert_eq!(all(&run).ended, Some(How::TimeUp));
        assert!(act(&mut run, Action::Chapter, 0).is_err());
    }

    #[test]
    fn a_run_from_saved_figures_draws_only_those() {
        // Legendary Bash counts as Bash; one top has no bottom.
        let saved = vec![404, 9, 12, 16, 24, 30, 2004, 2015, 1015];
        assert_eq!(drawable(&saved, Game::SwapForce), 7);
        let mut run = Run { own: true, saved, ..blank(setup(Mode::LastStanding, Game::SwapForce)) };
        run = start(run, played(Game::SwapForce), 0).unwrap();
        let members = all(&run).members;
        assert_eq!(members.len(), 6);
        for one in &members {
            assert!([4, 9, 12, 16, 24, 30, 2004, 2015].contains(&one.member.id));
            assert!(one.member.bottom.is_none_or(|bottom| bottom == 1015));
        }
        assert_eq!(all(&run).code, None);
        let few = Run { own: true, saved: vec![9], ..blank(setup(Mode::LastStanding, Game::SwapForce)) };
        assert!(start(few, played(Game::SwapForce), 0).is_err());
    }

    #[test]
    fn steps_that_make_no_sense_are_passed_over() {
        let mut run = started(setup(Mode::LastStanding, Game::Giants));
        for did in [Did::Fell { id: 9999 }, Did::Picked { id: 3, seat: 0 }, Did::Off { id: 1 }, Did::Again { out: 8888, member: Member { id: 1, bottom: None, seat: None } }] {
            push(&mut run, did, 0);
        }
        assert_eq!(all(&run).members.len(), 6);
        let empty = blank(setup(Mode::LastStanding, Game::Giants));
        assert_eq!((all(&empty).ended, all(&empty).members.len()), (None, 0));
    }

    #[test]
    fn a_guest_goes_on_only_where_guests_may() {
        let mut run = started(setup(Mode::LastStanding, Game::Giants));
        does(&mut run, Action::Guest { id: 112 });
        assert_eq!(all(&run).guests, 1);
        run.guests = false;
        assert!(act(&mut run, Action::Guest { id: 112 }, 0).is_err());
    }
}
