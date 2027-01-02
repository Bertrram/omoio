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
use crate::core::figures::{class, element, half, reads, Character, Class, Element, Game, Half};
use crate::core::roster::{self, family};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Mode {
    /// Start with three, and pick one more from a pack after each chapter.
    Unboxing,
    /// A team drawn or picked by the player, and who falls is out.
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

/// The Skylanders a run can be drawn from alone, by what their games made of
/// them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Group {
    Giants,
    Swappers,
    TrapMasters,
    #[serde(rename = "superchargers")]
    SuperChargers,
    /// The villains among them too.
    Senseis,
}

/// What a run is drawn from, which is also what its code holds.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Setup {
    pub mode: Mode,
    /// Whose Skylanders are drawn, which may be an earlier game than the one
    /// played.
    pub game: Game,
    pub element: Option<Element>,
    /// `None` for everyone, as in every run from before 0.6.2.
    #[serde(default)]
    pub group: Option<Group>,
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
        let group = self.group.filter(|_| matches!(mode, Mode::Unboxing | Mode::LastStanding | Mode::Surprise));
        Self {
            mode,
            game: if mode == Mode::Daily { Game::Spyro } else { self.game },
            element: self.element.filter(|_| mode == Mode::OneElement),
            group,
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
            // The timer never brings a swapper, whose two halves would have to
            // go on unseen.
            minutes: self
                .minutes
                .filter(|minutes| mode == Mode::Surprise && group != Some(Group::Swappers) && matches!(minutes, 3 | 5 | 10)),
            players: match (mode, self.players) {
                (_, Players::One) => Players::One,
                (Mode::Surprise, _) => Players::TeamEach,
                (Mode::LastStanding, players) => players,
                _ => Players::OneTeam,
            },
            seed: self.seed % draws::SEEDS,
        }
    }

    /// The setup of a one-player run once a second player is in it. In a
    /// Surprise each has a Skylander of their own, in the rest one team.
    fn for_two(&self) -> Self {
        Self { players: Players::OneTeam, ..self.clone() }.tidy()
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
    /// The player picked its team, so nobody in it is drawn and it has no
    /// code. `false` in every run from before 0.6.4.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub own_team: bool,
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
    /// The versions of its Skylanders it has been played with, the one picked
    /// last at the end. Empty while only plain ones have been.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub versions: Vec<Version>,
}

/// A figure a run has of a Skylander in it, or of half a swapper. What is
/// drawn is a Skylander; which version of it plays, such as its second
/// series, is the player's to pick.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Version {
    /// The figure's id as it was drawn.
    pub of: u16,
    /// `None` for the emulator's plain figure of it.
    pub figure: Option<Character>,
}

/// What tells one version from another. Emulators name the same one apart.
fn numbers(figure: Option<&Character>) -> Option<(u16, u16)> {
    figure.map(|one| (one.id, one.variant))
}

/// The version of `of` that goes on: the one picked last of those `game`
/// reads, and `None` for the plain one.
pub fn version(run: &Run, of: u16, game: Game) -> Option<&Character> {
    let reads = |one: &&Version| one.figure.as_ref().is_none_or(|figure| reads(game, figure.id, figure.variant));
    run.versions.iter().rev().filter(|one| one.of == of).find(reads)?.figure.as_ref()
}

/// Every version of `of` the run has been played with, once it has been.
pub fn versions_played(run: &Run, of: u16) -> Vec<Option<&Character>> {
    let played: Vec<_> = run.versions.iter().filter(|one| one.of == of).map(|one| one.figure.as_ref()).collect();
    if played.is_empty() { vec![None] } else { played }
}

/// Whether `figure` of `of` has been on, `of` being the Skylander `id` or
/// half of it.
pub fn had_on(run: &Run, id: u16, of: u16, figure: Option<&Character>) -> bool {
    run.steps.iter().any(|step| matches!(step.did, Did::On { id: on, .. } if on == id))
        && versions_played(run, of).into_iter().any(|played| numbers(played) == numbers(figure))
}

/// Notes which version of `of` goes on now. Before the step that it is on.
pub fn goes_on_as(run: &mut Run, id: u16, of: u16, figure: Option<Character>) {
    if !run.versions.iter().any(|one| one.of == of) {
        if figure.is_none() {
            return;
        }
        // On before any version was picked, so it was the plain one.
        if had_on(run, id, of, None) {
            run.versions.push(Version { of, figure: None });
        }
    }
    run.versions.retain(|one| one.of != of || numbers(one.figure.as_ref()) != numbers(figure.as_ref()));
    run.versions.push(Version { of, figure });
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
    /// Someone new without a press: by the timer, or in a game that doesn't
    /// read the one before.
    Swapped(Member),
    Guest { id: u16 },
    /// A second player came into a run for one, with the Skylander they
    /// start on in a Surprise.
    Joined { member: Option<Member> },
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
    /// Two play on in a run set up for one.
    ForTwo,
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

impl MemberView {
    fn new(member: Member, state: State, words: Option<String>, on: bool) -> Self {
        Self {
            member,
            name: member.name(),
            versions: roster::versions(member.id),
            element: element(member.id),
            class: class(member.id),
            state,
            words,
            on,
        }
    }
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
    /// Came off since it was last on.
    left: bool,
    /// The chapter it last sat out for having had its turn.
    sat_out: u32,
}

impl Slot {
    fn new(member: Member) -> Self {
        Self { member, state: State::Ready, fell_in: 0, on: false, left: false, sat_out: 0 }
    }
}

/// Whether a Skylander can be played in `game`. A Mini only follows another
/// in the games before Trap Team.
fn plays(game: Game, member: &Member) -> bool {
    member.figures().into_iter().all(|id| reads(game, id, 0) && (game >= Game::TrapTeam || class(id) != Some(Class::Mini)))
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
    /// For how many it is, which a second player can change on the way.
    players: Players,
    ended: Option<How>,
}

impl Now {
    /// How many play at once.
    fn seats(&self) -> usize {
        if self.players == Players::One { 1 } else { 2 }
    }

    fn slot(&mut self, id: u16) -> Option<&mut Slot> {
        self.slots.iter_mut().find(|slot| slot.member.id == id)
    }

    fn add(&mut self, member: Member) {
        *self.shown.entry(family(member.id)).or_default() += 1;
        self.slots.retain(|slot| slot.member.id != member.id);
        self.slots.push(Slot::new(member));
    }

    /// How many could go on in the game it is in.
    fn ready(&self) -> usize {
        self.slots.iter().filter(|slot| slot.state == State::Ready && plays(self.game, &slot.member)).count()
    }

    fn come_back(&mut self) {
        for slot in self.slots.iter_mut().filter(|slot| slot.state == State::Rests) {
            slot.state = State::Ready;
        }
    }

    /// With too few left for everyone to play, those resting come back.
    fn enough_to_play(&mut self) -> bool {
        let stuck = self.ready() < self.seats()
            && self.slots.iter().any(|slot| slot.state == State::Rests && plays(self.game, &slot.member));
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
        players: run.setup.players,
        ended: None,
    };
    for step in run.steps.iter().filter(|step| !step.undone) {
        match &step.did {
            Did::Drew(members) => members.iter().for_each(|&member| now.add(member)),
            Did::Again { out, member } => {
                now.redrawn = true;
                *now.shown.entry(family(member.id)).or_default() += 1;
                if let Some(slot) = now.slot(*out) {
                    *slot = Slot::new(*member);
                }
            }
            Did::Chapter { pack } => {
                now.chapters += 1;
                now.no_pack = false;
                now.come_back();
                now.slots.iter_mut().for_each(|slot| slot.left = false);
                if rule == Some(DailyRule::TakeTurns) {
                    // Whoever is on finished it, or was last on if the
                    // portal is empty.
                    let last = now.last.filter(|_| !now.slots.iter().any(|slot| slot.on));
                    // With two playing, as many sit out as leaves two, those
                    // first whose last time is longest ago.
                    let spare = now.ready().saturating_sub(now.seats());
                    let mut played: Vec<&mut Slot> = now
                        .slots
                        .iter_mut()
                        .filter(|slot| slot.state == State::Ready && (slot.on || Some(slot.member.id) == last))
                        .collect();
                    played.sort_by_key(|slot| slot.sat_out);
                    for slot in played.into_iter().take(spare) {
                        (slot.state, slot.sat_out) = (State::Rests, now.chapters);
                    }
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
                let seats = now.seats();
                let Some(pack) = &mut now.pack else { continue };
                let Some(&card) = pack.cards.iter().find(|card| card.id == *id) else { continue };
                pack.picked.push(*id);
                if pack.picked.len() >= seats.min(pack.cards.len()) {
                    now.pack = None;
                }
                if !now.slots.iter().any(|slot| slot.member.id == *id) {
                    now.slots.push(Slot::new(card));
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
                now.no_pack |= now.enough_to_play();
            }
            Did::On { id, .. } => {
                now.last = Some(*id);
                if let Some(slot) = now.slot(*id) {
                    (slot.on, slot.left) = (true, false);
                }
                // Coming off alone costs nobody their turn, as for a pause or
                // when the next one doesn't load. Another in its place does.
                if rule == Some(DailyRule::NoGoingBack) && now.slots.iter().filter(|slot| slot.on).count() >= now.seats() {
                    for slot in now.slots.iter_mut().filter(|slot| slot.left && slot.state == State::Ready) {
                        slot.state = State::Rests;
                    }
                    now.enough_to_play();
                }
            }
            Did::Off { id } => {
                if let Some(slot) = now.slot(*id) {
                    (slot.on, slot.left) = (false, slot.on);
                }
            }
            Did::Emptied { ids } => {
                for slot in now.slots.iter_mut().filter(|slot| ids.contains(&slot.member.id)) {
                    slot.on = false;
                }
            }
            Did::Next(member) | Did::Swapped(member) => {
                for slot in now.slots.iter_mut().filter(|slot| slot.member.seat == member.seat) {
                    slot.state = State::Met;
                }
                now.add(*member);
            }
            Did::Guest { .. } => now.guests += 1,
            Did::Joined { member } => {
                now.players = run.setup.for_two().players;
                if let &Some(member) = member {
                    now.slots.iter_mut().for_each(|slot| slot.member.seat = Some(0));
                    now.add(member);
                }
                now.enough_to_play();
            }
            Did::Moved { game, .. } => {
                now.game = *game;
                now.enough_to_play();
            }
            Did::Ended(how) => now.ended = Some(*how),
        }
    }
    // In order, only the first of those still in, or the first two for two.
    if matches!(rule, Some(DailyRule::InOrder | DailyRule::Blind)) {
        let later = if rule == Some(DailyRule::Blind) { State::Hidden } else { State::Later };
        let seats = now.seats();
        for slot in now.slots.iter_mut().filter(|slot| slot.state == State::Ready).skip(seats) {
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
    let game = now.game;
    for slot in now.slots.iter_mut().filter(|slot| matches!(slot.state, State::Ready | State::Rests)) {
        if !plays(game, &slot.member) {
            slot.state = State::Waits;
        }
    }
    now
}

/// Everyone a run draws from, in the order drawn: the saved ones alone only
/// in the modes that need enough of them.
fn order(run: &Run, game: Game) -> Vec<Drawn> {
    if !run.own || run.saved.is_empty() || needs_saved(&run.setup).is_none() {
        return draws::drawn(run.setup.seed, game, run.setup.element, run.setup.group);
    }
    let has = |id: u16| run.saved.iter().any(|&saved| family(saved) == family(id));
    draws::drawn_from(
        run.setup.seed,
        draws::pool(game, run.setup.group).into_iter().filter(|&id| has(id)).collect(),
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

/// How many Skylanders a run drawn from one group needs.
pub fn needs(setup: &Setup) -> usize {
    needs_saved(setup).unwrap_or(PACK)
}

/// How many Skylanders can be drawn from the player's `saved` figures.
pub fn drawable(saved: &[u16], game: Game, group: Option<Group>) -> usize {
    let has = |id: u16| saved.iter().any(|&one| family(one) == family(id));
    let (tops, whole): (Vec<u16>, Vec<u16>) =
        draws::pool(game, group).into_iter().filter(|&id| has(id)).partition(|id| (2000..2016).contains(id));
    let mut bottoms: Vec<u16> = saved.iter().copied().filter(|id| (1000..1016).contains(id)).collect();
    bottoms.sort_unstable();
    bottoms.dedup();
    whole.len() + tops.len().min(bottoms.len())
}

/// One the player can pick for a team of their own, and whether they have it
/// saved.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Pickable {
    #[serde(flatten)]
    pub one: MemberView,
    pub saved: bool,
}

/// Everyone who can be picked in `game`. A swapper is picked whole, its own
/// two halves, so it is saved only when both are.
pub fn pickable(game: Game, saved: &[u16]) -> Vec<Pickable> {
    let has = |id: u16| saved.iter().any(|&one| family(one) == family(id));
    draws::pool(game, None)
        .into_iter()
        .map(|id| {
            let bottom = (half(id) == Some(Half::Top)).then(|| id - 1000);
            let member = Member { id, bottom, seat: None };
            Pickable { one: MemberView::new(member, State::Ready, None, false), saved: member.figures().into_iter().all(has) }
        })
        .collect()
}

/// The team the player picked for `run`, or why it can't be. With a team
/// each, the first half of it is player 1's.
fn picked_team(run: &Run, team: &[Member]) -> Result<Vec<Member>, &'static str> {
    let can = pickable(run.setup.game, &run.saved);
    let fits = |one: &Member| can.iter().any(|can| (can.one.member.id, can.one.member.bottom) == (one.id, one.bottom) && (can.saved || !run.own));
    let twice = team.iter().enumerate().any(|(at, one)| team[..at].iter().any(|before| before.id == one.id));
    if run.setup.mode != Mode::LastStanding || needs_saved(&run.setup) != Some(team.len()) || twice || !team.iter().all(fits) {
        return Err("That team can't play this. Pick it again.");
    }
    let seat = |at: usize| (run.setup.players == Players::TeamEach).then_some((at / usize::from(run.setup.team)) as u8);
    Ok(team.iter().enumerate().map(|(at, &one)| Member { seat: seat(at), ..one }).collect())
}

/// Starts a run in `game` with the `team` the player picked for it.
pub fn start_with(mut run: Run, team: &[Member], game: PlayedIn, at: u64) -> Result<Run, &'static str> {
    run.setup = Setup { group: None, ..run.setup.tidy() };
    let members = picked_team(&run, team)?;
    run.own_team = true;
    Ok(begin(run, members, game, at))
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
    if run.own && needs_saved(&run.setup).is_some_and(|needs| drawable(&run.saved, run.setup.game, run.setup.group) < needs) {
        return Err("You don't have enough saved Skylanders for that.");
    }
    if run.setup.group.is_some() && draws::pool(run.setup.game, run.setup.group).len() < needs(&run.setup) {
        return Err("This game has too few of those Skylanders for that. Let anyone be drawn, or pick a smaller team.");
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
    Ok(begin(run, members, game, at))
}

fn begin(mut run: Run, members: Vec<Member>, game: PlayedIn, at: u64) -> Run {
    run.on_in = Some(game.title_id.clone());
    run.games = vec![game];
    push(&mut run, Did::Drew(members), at);
    run
}

fn push(run: &mut Run, did: Did, at: u64) {
    let seconds = run.seconds;
    run.steps.push(Step { at, seconds, undone: false, did });
}

/// Goes on with the run in another game, or in the same one again. The
/// Skylanders of a later game join what is still to be drawn, and a Surprise
/// whose Skylander the game doesn't read brings another.
pub fn go_on_in(run: &mut Run, game: PlayedIn, pool: Game, at: u64) {
    let same = run.games.last().is_some_and(|last| last.title_id == game.title_id);
    run.on_in = Some(game.title_id.clone());
    run.kept = false;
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
    if run.setup.mode == Mode::Surprise {
        let waiting: Vec<Option<u8>> =
            now(run).slots.iter().filter(|slot| slot.state == State::Waits).map(|slot| slot.member.seat).collect();
        for seat in waiting {
            if let Some(next) = next_for(run, seat, |_| true) {
                came_in(run, next, at);
            }
        }
    }
}

/// Whether anybody in the run can go on now.
pub fn can_play(run: &Run) -> bool {
    now(run).slots.iter().any(|slot| slot.state == State::Ready)
}

/// Whether anybody in the run has been on the portal, which is when its time
/// starts: until then the game may still be starting.
pub fn begun(run: &Run) -> bool {
    run.steps.iter().any(|step| matches!(step.did, Did::On { .. }))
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

/// Records that `member` came in for the one before it without a press.
pub fn came_in(run: &mut Run, member: Member, at: u64) {
    push(run, Did::Swapped(member), at);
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

/// The step Undo takes back. A pick luck made goes with its chapter. What
/// came before someone new by the timer stays, as it is their turn that
/// would be taken back.
fn undoable(run: &Run) -> Option<(usize, Undo)> {
    let since = run.steps.iter().enumerate().rev().filter(|(_, step)| !step.undone);
    since.take_while(|(_, step)| !matches!(step.did, Did::Swapped(_))).find_map(|(at, step)| {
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
    run.kept = false;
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
        return Err("This game mode is over.");
    }
    let state = |id: u16| now.slots.iter().find(|slot| slot.member.id == id).map(|slot| slot.state);
    let mode = run.setup.mode;
    match action {
        Action::Again { id } => {
            let old = now.slots.iter().find(|slot| slot.member.id == id).ok_or("That Skylander isn't in this game mode.")?;
            if run.own_team {
                return Err("You picked this team yourself, so nobody in it is drawn again.");
            }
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
            let seat = picker(&now, pack.picked.len());
            push(run, Did::Picked { id, seat }, at);
        }
        Action::Fell { id } => {
            if mode != Mode::Surprise && run.setup.falls == Falls::Nothing {
                return Err("Nothing happens to those who fall in this game mode.");
            }
            if state(id) != Some(State::Ready) {
                return Err("That Skylander isn't playing.");
            }
            let seat = now.slots.iter().find(|slot| slot.member.id == id).and_then(|slot| slot.member.seat);
            push(run, Did::Fell { id }, at);
            if mode == Mode::Surprise {
                let next = next_for(run, seat, |_| true).ok_or("There is nobody else to draw.")?;
                push(run, Did::Next(next), at);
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
                return Err("This game mode takes no guests.");
            }
            push(run, Did::Guest { id }, at);
        }
        Action::ForTwo => {
            if now.players != Players::One {
                return Err("This game mode is for two players already.");
            }
            let member = if mode == Mode::Surprise {
                Some(next_for(run, Some(1), |_| true).ok_or("There is nobody else to draw.")?)
            } else {
                None
            };
            push(run, Did::Joined { member }, at);
        }
        Action::Pause => {
            emptied(run, at);
            run.on_in = None;
        }
        Action::End(how @ (How::Finished | How::Stopped)) => push(run, Did::Ended(how), at),
        Action::End(_) => return Err("A game mode can't be ended like that."),
    }
    Ok(())
}

/// Whose pick it is, with `picked` cards gone from the pack: who picks first
/// changes with each pack.
fn picker(now: &Now, picked: usize) -> u8 {
    ((now.packs.saturating_sub(1) + picked) % now.seats()) as u8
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
        for _ in 0..before.packs * before.seats() {
            luck.below(PACK);
        }
        for picked in 0..before.seats().min(left.len()) {
            let card = left.remove(luck.below(left.len()));
            let seat = ((before.packs + picked) % before.seats()) as u8;
            push(run, Did::Picked { id: card.id, seat }, at);
        }
    }
    if run.setup.mode == Mode::Surprise {
        let playing: Vec<Option<u8>> =
            before.slots.iter().filter(|slot| slot.state != State::Met).map(|slot| slot.member.seat).collect();
        for seat in playing {
            let next = next_for(run, seat, |_| true).ok_or("There is nobody else to draw.")?;
            push(run, Did::Next(next), at);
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

/// A run worked out from its steps.
pub fn view(run: &Run) -> RunView {
    let now = now(run);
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
            State::Out => Some(format!("Fell in chapter {fell_in}")),
            _ if on => Some("On the portal".to_string()),
            State::Rests => Some("Back next chapter".to_string()),
            State::Later => Some(format!("After {}", before.unwrap_or("the others"))),
            State::Met => Some("Met".to_string()),
            State::Waits => {
                let first = [Game::Giants, Game::SwapForce, Game::TrapTeam, Game::SuperChargers, Game::Imaginators]
                    .into_iter()
                    .find(|&game| plays(game, &member));
                Some(format!("Waits for {}", first.map_or("another game", short)))
            }
            State::Ready | State::Hidden => None,
        };
        MemberView::new(member, state, words, on)
    };
    let mut members: Vec<MemberView> = Vec::new();
    for slot in &now.slots {
        let before = members.iter().rev().find(|one| one.state != State::Out).map(|one| one.name.clone());
        members.push(show(slot.member, slot.state, slot.fell_in, slot.on, before.as_deref()));
    }
    let left = now.slots.iter().filter(|slot| slot.state != State::Out).count();
    let count = match run.setup.mode {
        // An earlier game can have fewer to draw than are in the run already.
        Mode::Unboxing => format!("{} of {}", now.slots.len(), draws::pool(now.game, run.setup.group).len().max(now.slots.len())),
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
        seat: picker(&now, pack.picked.len()),
    });
    let over = now.ended.is_some();
    let setup = if now.players == run.setup.players { run.setup.clone() } else { run.setup.for_two() };
    RunView {
        id: run.id.clone(),
        title: run.setup.title(),
        count,
        code: if run.own_team || (run.own && needs_saved(&run.setup).is_some()) { None } else { draws::code(&setup) },
        setup,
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
        can_redraw: !over && !run.own_team && run.setup.mode == Mode::LastStanding && !now.redrawn && now.chapters == 0 && now.falls == 0,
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
        Setup { mode, game, element: None, group: None, team: 6, falls: Falls::Out, minutes: None, players: Players::One, seed: 1234 }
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
            own_team: false,
            on_in: None,
            games: Vec::new(),
            seconds: 0,
            kept: false,
            steps: Vec::new(),
            versions: Vec::new(),
        }
    }

    #[test]
    fn the_version_picked_last_is_the_one_that_goes_on() {
        let mut run = started(setup(Mode::Unboxing, Game::Giants));
        let id = ids(&run)[0];
        let series_2 = Character { name: "Series 2".to_string(), id, variant: 0x1801 };
        let drawn = run.steps.clone();
        put_on(&mut run, id);
        assert_eq!(version(&run, id, Game::Giants), None);
        assert!(had_on(&run, id, id, None) && !had_on(&run, id, id, Some(&series_2)));

        goes_on_as(&mut run, id, id, Some(series_2.clone()));
        put_on(&mut run, id);
        assert_eq!(version(&run, id, Game::Giants), Some(&series_2));
        assert_eq!(versions_played(&run, id), [None, Some(&series_2)], "the plain one was played with first");
        assert_eq!(version(&run, id, Game::Spyro), None, "Spyro's Adventure doesn't read the second series");
        assert_eq!(run.steps[..drawn.len()], drawn[..], "nobody else is drawn for it");

        goes_on_as(&mut run, id, id, None);
        assert_eq!(version(&run, id, Game::Giants), None);
        assert_eq!(run.versions.len(), 2);
    }

    #[test]
    fn a_run_with_only_plain_figures_is_kept_as_before() {
        let mut run = started(setup(Mode::Unboxing, Game::Giants));
        let id = ids(&run)[0];
        goes_on_as(&mut run, id, id, None);
        put_on(&mut run, id);
        assert!(serde_json::to_value(&run).unwrap().get("versions").is_none());
        assert_eq!(versions_played(&run, id), [None]);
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

    fn for_two(rule: DailyRule) -> Run {
        let one = on_a_day_with(rule);
        let setup = Setup { players: Players::OneTeam, ..one.setup };
        start(Run { day: one.day, ..blank(setup) }, played(Game::Giants), 0).unwrap()
    }

    fn all(run: &Run) -> RunView {
        view(run)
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
    fn a_run_for_one_goes_on_for_two_with_the_same_skylanders() {
        for mode in [Mode::Unboxing, Mode::LastStanding, Mode::OneElement] {
            let mut run = started(Setup { falls: Falls::Rests, ..setup(mode, Game::TrapTeam) });
            let before = ids(&run);
            act(&mut run, Action::On { id: before[0], seat: 0 }, 0).unwrap();
            act(&mut run, Action::ForTwo, 0).unwrap();
            act(&mut run, Action::On { id: before[1], seat: 1 }, 0).unwrap();
            let now = view(&run);
            assert_eq!(now.setup.players, Players::OneTeam, "{mode:?}");
            assert_eq!(ids(&run), before, "{mode:?}");
            assert_eq!(now.members.iter().filter(|one| one.on).count(), 2, "{mode:?}");
            assert_eq!(draws::read_code(&now.code.unwrap()).unwrap(), now.setup, "{mode:?}");
            assert!(act(&mut run, Action::ForTwo, 0).is_err(), "only once");
            let kept: Run = serde_json::from_str(&serde_json::to_string(&run).unwrap()).unwrap();
            assert_eq!(view(&kept), view(&run), "read back from its file");
        }
    }

    #[test]
    fn a_pack_opened_for_one_stays_picked_once_two_play() {
        let mut run = started(Setup { falls: Falls::Rests, ..setup(Mode::Unboxing, Game::TrapTeam) });
        act(&mut run, Action::Chapter, 0).unwrap();
        let first = view(&run).pack.unwrap().cards[0].member.id;
        act(&mut run, Action::Pick { id: first }, 0).unwrap();
        act(&mut run, Action::ForTwo, 0).unwrap();
        assert!(view(&run).pack.is_none(), "the pack before was for one");
        act(&mut run, Action::Chapter, 0).unwrap();
        for _ in 0..2 {
            let pack = view(&run).pack.expect("each picks one");
            let next = pack.cards.iter().map(|card| card.member.id).find(|id| !pack.picked.contains(id)).unwrap();
            act(&mut run, Action::Pick { id: next }, 0).unwrap();
        }
        assert!(view(&run).pack.is_none());
        assert_eq!(ids(&run).len(), 6);
    }

    #[test]
    fn a_surprise_for_one_draws_the_second_player_their_own() {
        let mut run = started(setup(Mode::Surprise, Game::TrapTeam));
        let first = ids(&run)[0];
        act(&mut run, Action::Fell { id: first }, 0).unwrap();
        act(&mut run, Action::ForTwo, 0).unwrap();
        let ready = |run: &Run| -> Vec<(u16, Option<u8>)> {
            let members = view(run).members.into_iter().filter(|one| one.state == State::Ready);
            members.map(|one| (one.member.id, one.member.seat)).collect()
        };
        let [(one, Some(0)), (two, Some(1))] = ready(&run)[..] else { panic!("{:?}", ready(&run)) };
        act(&mut run, Action::Fell { id: one }, 0).unwrap();
        assert_eq!(ready(&run).len(), 2);
        assert!(ready(&run).contains(&(two, Some(1))), "a fall changes only the one who fell");
        // The fall from before the second player came can be undone too, and
        // they stay.
        act(&mut run, Action::Undo, 0).unwrap();
        act(&mut run, Action::Undo, 0).unwrap();
        assert_eq!(ready(&run), [(first, Some(0)), (two, Some(1))]);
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
        assert_eq!(act(&mut run, Action::Chapter, 0), Err("This game mode is over."));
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

    fn picks(ids: &[u16]) -> Vec<Member> {
        ids.iter().map(|&id| Member { id, bottom: (2000..2016).contains(&id).then(|| id - 1000), seat: None }).collect()
    }

    #[test]
    fn a_team_the_player_picked_plays_by_the_same_rules() {
        let team = [16, 2015, 112, 9, 4, 26];
        let group = Some(Group::Giants);
        let run = blank(Setup { group, ..setup(Mode::LastStanding, Game::SwapForce) });
        let mut run = start_with(run, &picks(&team), played(Game::SwapForce), 0).unwrap();
        assert_eq!(ids(&run), team, "in the order picked");
        let shown = all(&run);
        assert_eq!((shown.count.as_str(), shown.members[1].name.as_str()), ("6 of 6 left", "Wash Buckler"));
        assert_eq!((shown.code, shown.can_redraw, shown.setup.group), (None, false, None), "nothing in it was drawn");
        assert!(act(&mut run, Action::Again { id: 16 }, 0).is_err());
        put_on(&mut run, 2015);
        does(&mut run, Action::Fell { id: 2015 });
        assert!(act(&mut run, Action::On { id: 2015, seat: 0 }, 0).is_err(), "who is out stays out");
        assert_eq!(all(&run).count, "5 of 6 left");
        does(&mut run, Action::ForTwo);
        does(&mut run, Action::Pause);
        let kept: Run = serde_json::from_str(&serde_json::to_string(&run).unwrap()).unwrap();
        assert_eq!(view(&kept), view(&run), "read back from its file");
        does(&mut run, Action::Undo);
        assert_eq!(all(&run).count, "6 of 6 left");
    }

    #[test]
    fn a_picked_team_is_whole_and_of_the_games_own() {
        let try_with = |setup: Setup, team: &[Member]| start_with(blank(setup), team, played(Game::Giants), 0);
        let three = Setup { team: 3, ..setup(Mode::LastStanding, Game::Giants) };
        assert!(try_with(three.clone(), &picks(&[16, 112, 9])).is_ok());
        for (wrong, why) in [
            (picks(&[16, 112]), "one too few"),
            (picks(&[16, 112, 9, 4]), "one too many"),
            (picks(&[16, 112, 16]), "one twice"),
            (picks(&[16, 112, 2015]), "a swapper in Giants"),
            (picks(&[16, 112, 416]), "a version, which is picked as the Skylander it is"),
            (Vec::new(), "nobody"),
        ] {
            assert!(try_with(three.clone(), &wrong).is_err(), "{why}");
        }
        let swap = Setup { game: Game::SwapForce, team: 1, ..three.clone() };
        for bottom in [None, Some(1004)] {
            assert!(try_with(swap.clone(), &[Member { id: 2015, bottom, seat: None }]).is_err(), "{bottom:?} is not its own bottom");
        }
        for mode in [Mode::Unboxing, Mode::Surprise, Mode::OneElement, Mode::Daily] {
            assert!(try_with(Setup { mode, ..three.clone() }, &picks(&[16, 112, 9])).is_err(), "{mode:?} draws its own");
        }
        let each = Setup { players: Players::TeamEach, ..three };
        assert!(try_with(each.clone(), &picks(&[16, 112, 9])).is_err(), "three for two teams");
        let run = try_with(each, &picks(&[16, 112, 9, 4, 26, 100])).unwrap();
        let seats: Vec<Option<u8>> = all(&run).members.iter().map(|one| one.member.seat).collect();
        assert_eq!(seats, [Some(0), Some(0), Some(0), Some(1), Some(1), Some(1)]);
    }

    #[test]
    fn a_team_of_saved_ones_has_only_those() {
        // Legendary Bash counts as Bash, and half a swapper as nobody.
        let saved = vec![404, 9, 2004, 2015, 1015];
        let can: Vec<u16> = pickable(Game::SwapForce, &saved).iter().filter(|one| one.saved).map(|one| one.one.member.id).collect();
        assert_eq!(can, [4, 9, 2015]);
        let run = Run { own: true, saved, ..blank(Setup { team: 3, ..setup(Mode::LastStanding, Game::SwapForce) }) };
        assert!(start_with(run.clone(), &picks(&[4, 9, 2015]), played(Game::SwapForce), 0).is_ok());
        for other in [2004, 16] {
            assert!(start_with(run.clone(), &picks(&[4, 9, other]), played(Game::SwapForce), 0).is_err(), "{other} isn't saved");
        }
    }

    #[test]
    fn a_drawn_run_is_kept_as_before_teams_could_be_picked() {
        let run = started(setup(Mode::LastStanding, Game::Giants));
        let kept = serde_json::to_value(&run).unwrap();
        assert!(kept.get("own_team").is_none());
        assert_eq!(serde_json::from_value::<Run>(kept).unwrap(), run);
        assert!(all(&run).can_redraw && all(&run).code.is_some());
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
    fn giants_alone_fill_five_packs_and_then_none_comes() {
        for (players, chapters) in [(Players::One, 5), (Players::OneTeam, 3)] {
            let mut run = started(Setup { group: Some(Group::Giants), players, ..setup(Mode::Unboxing, Game::Imaginators) });
            for _ in 0..chapters {
                does(&mut run, Action::Chapter);
                while let Some(card) = all(&run).pack.and_then(|pack| pack.cards.iter().map(|card| card.member.id).find(|id| !pack.picked.contains(id))) {
                    does(&mut run, Action::Pick { id: card });
                }
            }
            assert_eq!(all(&run).count, "8 of 8", "{players:?}");
            assert!(ids(&run).into_iter().all(|id| class(id) == Some(Class::Giant)));
            does(&mut run, Action::Chapter);
            assert!(all(&run).pack.is_none());
        }
    }

    #[test]
    fn a_group_an_earlier_game_lacks_waits_there_and_is_drawn_again_after() {
        let unboxing = started(Setup { group: Some(Group::TrapMasters), ..setup(Mode::Unboxing, Game::TrapTeam) });
        let mut run = unboxing.clone();
        go_on_in(&mut run, played(Game::Giants), Game::Giants, 0);
        assert!(!can_play(&run));
        assert_eq!(all(&run).count, "3 of 3");
        does(&mut run, Action::Chapter);
        assert!(all(&run).pack.is_none());
        go_on_in(&mut run, played(Game::TrapTeam), Game::TrapTeam, 0);
        assert_eq!(all(&run).count, "3 of 18");
        does(&mut run, Action::Chapter);
        assert_eq!(pack(&run).len(), 3);

        let mut run = started(Setup { group: Some(Group::TrapMasters), ..setup(Mode::Surprise, Game::TrapTeam) });
        go_on_in(&mut run, played(Game::Giants), Game::Giants, 0);
        assert!(!can_play(&run));
        go_on_in(&mut run, played(Game::TrapTeam), Game::TrapTeam, 0);
        assert!(can_play(&run));
    }

    #[test]
    fn a_surprise_of_giants_comes_round_again_after_all_eight() {
        let mut run = started(Setup { group: Some(Group::Giants), ..setup(Mode::Surprise, Game::TrapTeam) });
        let mut met = Vec::new();
        for _ in 0..9 {
            let on = all(&run).members.last().unwrap().member.id;
            met.push(on);
            does(&mut run, Action::Fell { id: on });
        }
        let first: std::collections::HashSet<u16> = met[..8].iter().copied().collect();
        assert_eq!(first.len(), 8);
        assert!(first.contains(&met[8]));
    }

    #[test]
    fn a_group_goes_only_with_a_mode_and_a_team_it_fits() {
        let of = |group, setup: Setup| Setup { group: Some(group), ..setup };
        let swappers = of(Group::Swappers, Setup { minutes: Some(3), ..setup(Mode::Surprise, Game::SwapForce) });
        assert_eq!(swappers.tidy().minutes, None, "the timer brings no swapper");
        assert_eq!(of(Group::Giants, setup(Mode::Daily, Game::Giants)).tidy().group, None);
        assert_eq!(of(Group::Giants, setup(Mode::OneElement, Game::Giants)).tidy().group, None);
        let two_teams = of(Group::Giants, Setup { players: Players::TeamEach, ..setup(Mode::LastStanding, Game::Giants) });
        assert!(start(blank(two_teams.clone()), played(Game::Giants), 0).is_err(), "twelve Giants");
        assert_eq!(ids(&started(Setup { team: 3, ..two_teams })).len(), 6);
        assert!(start(blank(of(Group::Senseis, setup(Mode::Unboxing, Game::Giants))), played(Game::Giants), 0).is_err());
    }

    #[test]
    fn saved_figures_of_a_group_alone_are_drawn() {
        let run = Run { own: true, saved: vec![101, 102, 104, 9, 16, 5], ..blank(Setup { group: Some(Group::Giants), team: 3, ..setup(Mode::LastStanding, Game::Giants) }) };
        let mut drawn = ids(&start(run.clone(), played(Game::Giants), 0).unwrap());
        drawn.sort_unstable();
        assert_eq!(drawn, [101, 102, 104]);
        let six = Run { setup: Setup { team: 6, ..run.setup.clone() }, ..run };
        assert!(start(six, played(Game::Giants), 0).is_err());
    }

    #[test]
    fn a_run_from_before_there_were_groups_is_read_and_goes_on_the_same() {
        let run = started(setup(Mode::Unboxing, Game::Giants));
        let mut old = serde_json::to_value(&run).unwrap();
        old["setup"].as_object_mut().unwrap().remove("group").unwrap();
        let read: Run = serde_json::from_value(old).unwrap();
        assert_eq!(read, run);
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
        let back = view(&run);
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
        assert_eq!(states(&run), [State::Ready; 3], "nobody has taken its place");
        does(&mut run, Action::Pause);
        go_on_in(&mut run, played(Game::Giants), Game::Giants, 0);
        put_on(&mut run, team[0]);
        does(&mut run, Action::Off { id: team[0] });
        put_on(&mut run, team[1]);
        assert_eq!(states(&run), [State::Rests, State::Ready, State::Ready]);
        does(&mut run, Action::Off { id: team[1] });
        does(&mut run, Action::Chapter);
        assert_eq!(states(&run), [State::Ready; 3]);
        put_on(&mut run, team[0]);
        assert_eq!(states(&run), [State::Ready; 3], "a new chapter forgets the one before");
        does(&mut run, Action::Off { id: team[0] });
        // A wrong press of "It fell" doesn't cost the figure its turn.
        put_on(&mut run, team[1]);
        does(&mut run, Action::Fell { id: team[1] });
        does(&mut run, Action::Off { id: team[1] });
        does(&mut run, Action::Undo);
        assert_eq!(states(&run), [State::Rests, State::Ready, State::Ready]);
        // The game closing takes nobody's turn either.
        put_on(&mut run, team[2]);
        assert!(emptied(&mut run, 0));
        assert!(!emptied(&mut run, 0));
        put_on(&mut run, team[1]);
        assert_eq!(states(&run), [State::Rests, State::Ready, State::Ready]);
        // With all three used up the last goes on, and its fall lets the
        // others back.
        does(&mut run, Action::Chapter);
        for id in &team {
            put_on(&mut run, *id);
            does(&mut run, Action::Off { id: *id });
        }
        assert_eq!(states(&run), [State::Rests, State::Rests, State::Ready]);
        does(&mut run, Action::Fell { id: team[2] });
        assert_eq!(states(&run), [State::Ready, State::Ready, State::Out]);
    }

    #[test]
    fn two_players_both_go_back_on_after_a_pause_whatever_the_rule() {
        let mut run = for_two(DailyRule::NoGoingBack);
        let team = ids(&run);
        for id in &team[..2] {
            put_on(&mut run, *id);
        }
        for id in &team[..2] {
            does(&mut run, Action::Off { id: *id });
        }
        put_on(&mut run, team[0]);
        assert_eq!(states(&run), [State::Ready; 3], "the second is on its way back");
        put_on(&mut run, team[2]);
        assert_eq!(states(&run), [State::Ready, State::Rests, State::Ready]);
    }

    #[test]
    fn two_players_take_turns_with_two_left_to_play() {
        let mut run = for_two(DailyRule::TakeTurns);
        let team = ids(&run);
        let mut sat_out = Vec::new();
        for _ in 0..6 {
            let ready: Vec<u16> = all(&run).members.iter().filter(|one| one.state == State::Ready).map(|one| one.member.id).collect();
            for id in &ready[..2] {
                put_on(&mut run, *id);
            }
            does(&mut run, Action::Chapter);
            let resting: Vec<u16> = all(&run).members.iter().filter(|one| one.state == State::Rests).map(|one| one.member.id).collect();
            assert_eq!(resting.len(), 1, "one of three sits out");
            sat_out.push(resting[0]);
            for id in &ready {
                does(&mut run, Action::Off { id: *id });
            }
        }
        assert!(team.iter().all(|id| sat_out.iter().filter(|out| *out == id).count() == 2), "{sat_out:?} of {team:?}");
        let playing = team.iter().copied().find(|id| Some(id) != sat_out.last()).unwrap();
        does(&mut run, Action::Fell { id: playing });
        assert_eq!(states(&run).iter().filter(|state| **state == State::Ready).count(), 2);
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
        assert_eq!(drawable(&saved, Game::SwapForce, None), 7);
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
    fn one_element_draws_only_it_with_saved_figures_too() {
        let fire = Setup { element: Some(Element::Fire), falls: Falls::Nothing, ..setup(Mode::OneElement, Game::Giants) };
        let mut run = Run { own: true, saved: vec![9, 16, 26, 4, 12], ..blank(fire.clone()) };
        run = start(run, played(Game::Giants), 0).unwrap();
        assert!(all(&run).members.iter().all(|one| one.element == Some(Element::Fire)));
        assert_eq!(ids(&run), ids(&started(fire)), "the same as a friend with its code");
        go_on_in(&mut run, played(Game::TrapTeam), Game::TrapTeam, 0);
        assert!(all(&run).members.iter().all(|one| one.element == Some(Element::Fire)));
    }

    #[test]
    fn a_bottom_half_saved_twice_goes_to_one_swapper() {
        for seed in 0..200 {
            let setup = Setup { team: 3, seed, ..setup(Mode::LastStanding, Game::SwapForce) };
            let run = Run { own: true, saved: vec![2004, 2015, 9, 16, 1015, 1015], ..blank(setup) };
            let run = start(run, played(Game::SwapForce), 0).unwrap();
            assert!(all(&run).members.iter().filter(|one| one.member.bottom.is_some()).count() <= 1, "seed {seed}");
        }
    }

    #[test]
    fn an_earlier_game_always_has_somebody_to_play() {
        for seed in 0..300 {
            let mut run = started(Setup { players: Players::TeamEach, seed, ..setup(Mode::Surprise, Game::TrapTeam) });
            go_on_in(&mut run, played(Game::Giants), Game::Giants, 0);
            let now = all(&run);
            let ready: Vec<Option<u8>> = now.members.iter().filter(|one| one.state == State::Ready).map(|one| one.member.seat).collect();
            assert!(ready.len() == 2 && ready[0] != ready[1], "seed {seed}");
            assert!(can_play(&run));

            let mut run = started(Setup { falls: Falls::Rests, seed, ..setup(Mode::Unboxing, Game::TrapTeam) });
            go_on_in(&mut run, played(Game::Giants), Game::Giants, 0);
            let could = can_play(&run);
            for one in all(&run).members.iter().filter(|one| one.state == State::Ready) {
                does(&mut run, Action::Fell { id: one.member.id });
            }
            assert_eq!(can_play(&run), could, "seed {seed}");
        }
    }

    #[test]
    fn a_mini_waits_for_trap_team() {
        let mut run = started(setup(Mode::LastStanding, Game::TrapTeam));
        let Did::Drew(members) = &mut run.steps[0].did else { panic!() };
        members[0] = Member { id: 540, bottom: None, seat: None };
        assert_eq!(states(&run)[0], State::Ready);
        go_on_in(&mut run, played(Game::SwapForce), Game::SwapForce, 0);
        let barkley = &all(&run).members[0];
        assert_eq!((barkley.state, barkley.words.as_deref()), (State::Waits, Some("Waits for Trap Team")));
        assert!(act(&mut run, Action::On { id: 540, seat: 0 }, 0).is_err());
    }

    #[test]
    fn undo_never_reaches_past_someone_new_by_the_timer() {
        let mut run = started(setup(Mode::Surprise, Game::Giants));
        let first = ids(&run)[0];
        does(&mut run, Action::Fell { id: first });
        assert_eq!(all(&run).undo, Some(Undo::Fall));
        let next = next_for(&run, None, |_| true).unwrap();
        came_in(&mut run, next, 0);
        assert_eq!(all(&run).undo, None);
        does(&mut run, Action::End(How::Finished));
        assert_eq!(all(&run).undo, Some(Undo::End));
        does(&mut run, Action::Undo);
        assert_eq!(all(&run).undo, None);
    }

    #[test]
    fn a_run_that_goes_on_can_be_kept_again() {
        let mut run = started(setup(Mode::LastStanding, Game::Giants));
        does(&mut run, Action::End(How::Finished));
        run.kept = true;
        does(&mut run, Action::Undo);
        assert!(!run.kept);
        run.kept = true;
        does(&mut run, Action::Pause);
        assert!(run.kept);
        go_on_in(&mut run, played(Game::Giants), Game::Giants, 0);
        assert!(!run.kept);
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
