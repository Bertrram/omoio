//! The duel two friends in a session are in, as one of their PCs has it: what
//! that PC's player presses, what it says to the other one, and what a page
//! shows. The session on each PC holds one (coop/host.rs, coop/friend.rs), and
//! the rules are in duel.rs.
//!
//! The host offers a duel and names it. From then on each PC sends its own
//! player's moves, counted from 0, so one heard twice is known as such and a
//! missing one is asked for. After a lost line both say how many they have of
//! the other's, and are sent the rest.

use super::coop::code;
use super::coop::words::{Bytes, Bytes256};
use super::duel::{Answer, Duel, Move, Outcome, Phase};
use super::duel_draw::{Format, Secret, Side, Terms, RULES};
use super::figure_data::{Path, SIZE};
use super::figures::{self, Element, Game};
use super::vehicles::Vehicle;
use super::{loan, roster};
use serde::{Deserialize, Serialize};
use std::time::{Duration, Instant};

/// How long an offer waits for the friend's answer. Nobody is taken into a
/// duel by saying nothing.
const OFFER_LASTS: Duration = Duration::from_secs(60);

/// How long a player may think once the other has chosen. Then it is no ban,
/// or the first card.
const CHOOSES_IN: Duration = Duration::from_secs(20);

/// Each PC holds its own player to the times above, so one that says nothing
/// for this long isn't following the rules, and the duel is given up.
const SILENT: Duration = Duration::from_secs(90);

/// How long the figures lent for a match stay on without a word on who lost
/// it. They are for the fight and nothing else, and the games' own matches are
/// over in a few minutes. The host's PC keeps this time, since they are there.
const FIGHT_LASTS: Duration = Duration::from_secs(15 * 60);

const ELEMENTS: u8 = 8;

const NOT_NOW: &str = "That can't be done right now.";

/// What a player presses.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Press {
    /// Offers a duel. The host's only.
    Start(Format),
    /// 0 for none, else an element by its place from 1.
    Ban(u8),
    Pick { card: u8, path: Path },
    Answer(Answer),
    Rematch,
    /// Leaves the duel, or puts one that is over away.
    Leave,
}

/// One word between the two, in `Bytes256`: its kind, the duel it is about,
/// and the rest, with zeros after it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Word {
    /// The host's, for a duel that begins, and again on every new connection.
    Offer { id: [u8; 16], game: Game, format: Format },
    /// There is no such duel here.
    None { id: [u8; 16] },
    /// How many of the other's moves are here.
    Have { id: [u8; 16], moves: u16 },
    Made { id: [u8; 16], at: u16, step: Move },
}

/// Takes a word apart, or puts one together, from its first byte on.
struct Reader<'a>(&'a [u8]);

impl Reader<'_> {
    fn take<const N: usize>(&mut self) -> Option<[u8; N]> {
        let (taken, left) = self.0.split_first_chunk::<N>()?;
        self.0 = left;
        Some(*taken)
    }

    fn byte(&mut self) -> Option<u8> {
        self.take::<1>().map(|[byte]| byte)
    }

    fn number(&mut self) -> Option<u16> {
        self.take().map(u16::from_le_bytes)
    }
}

impl Word {
    fn write(&self) -> Bytes256 {
        let mut out = Vec::with_capacity(256);
        let mut start = |kind: u8, id: &[u8; 16]| {
            out.push(kind);
            out.extend(id);
        };
        match self {
            Word::Offer { id, game, format } => {
                start(1, id);
                out.extend(RULES.to_le_bytes());
                out.extend([*game as u8, *format as u8]);
            }
            Word::None { id } => start(2, id),
            Word::Have { id, moves } => {
                start(3, id);
                out.extend(moves.to_le_bytes());
            }
            Word::Made { id, at, step } => {
                start(4, id);
                out.extend(at.to_le_bytes());
                write_move(step, &mut out);
            }
        }
        let mut bytes = Box::new([0; 256]);
        bytes.iter_mut().zip(out).for_each(|(to, byte)| *to = byte);
        Bytes(bytes)
    }

    /// `None` for anything `write` doesn't make.
    fn read(bytes: &[u8; 256]) -> Option<Word> {
        let mut from = Reader(bytes);
        let (kind, id) = (from.byte()?, from.take()?);
        let word = match kind {
            1 => {
                (from.number()? == RULES).then_some(())?;
                let game = match from.byte()? {
                    0 => Game::Spyro,
                    1 => Game::Giants,
                    2 => Game::SwapForce,
                    4 => Game::SuperChargers,
                    5 => Game::Imaginators,
                    _ => return None,
                };
                let format = match from.byte()? {
                    0 => Format::TwoRandom,
                    1 => Format::OneOfThree,
                    _ => return None,
                };
                Word::Offer { id, game, format }
            }
            2 => Word::None { id },
            3 => Word::Have { id, moves: from.number()? },
            4 => Word::Made { id, at: from.number()?, step: read_move(&mut from)? },
            _ => return None,
        };
        from.0.iter().all(|byte| *byte == 0).then_some(word)
    }
}

fn write_move(step: &Move, out: &mut Vec<u8>) {
    match *step {
        Move::Commit(sum) => {
            out.push(0);
            out.extend(sum);
        }
        Move::Reveal(Secret { ban, number }) => {
            out.extend([1, ban]);
            out.extend(number);
        }
        Move::Pick { round, card, path } => out.extend([2, round, card, path as u8]),
        Move::Placed { round, again } => out.extend([3, round, again]),
        Move::Result { round, again, asked, answer } => out.extend([4, round, again, asked, answer as u8]),
        Move::Rematch => out.push(5),
        Move::Leave => out.push(6),
    }
}

fn read_move(from: &mut Reader) -> Option<Move> {
    Some(match from.byte()? {
        0 => Move::Commit(from.take()?),
        1 => Move::Reveal(Secret { ban: from.byte()?, number: from.take()? }),
        2 => {
            let (round, card) = (from.byte()?, from.byte()?);
            let path = match from.byte()? {
                0 => Path::Left,
                1 => Path::Right,
                _ => return None,
            };
            Move::Pick { round, card, path }
        }
        3 => Move::Placed { round: from.byte()?, again: from.byte()? },
        4 => {
            let (round, again, asked) = (from.byte()?, from.byte()?, from.byte()?);
            let answer = match from.byte()? {
                0 => Answer::Won,
                1 => Answer::Lost,
                2 => Answer::Draw,
                _ => return None,
            };
            Move::Result { round, again, asked, answer }
        }
        5 => Move::Rematch,
        6 => Move::Leave,
        _ => return None,
    })
}

/// A Skylander as a page shows it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Card {
    pub id: u16,
    /// A swapper's other half, for its picture.
    pub bottom: Option<u16>,
    pub name: &'static str,
    pub element: Option<Element>,
}

impl Card {
    fn new(id: u16) -> Card {
        Card { id, bottom: loan::bottom(id), name: roster::name(id), element: figures::element(id) }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Match {
    pub cards: [Card; 2],
    /// By its place in every pair here: 0 for the host, 1 for the friend.
    pub winner: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Stage {
    Banning,
    Picking,
    Placing,
    Fighting,
    Over,
}

/// How a duel ended. The same in src/coop/types.ts.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum End {
    Won,
    NoWinner,
    Left,
    /// The roll didn't add up.
    Broken,
    Lost,
}

/// The duel for a page, which hides what this player may not see yet. Pairs
/// are the host's, then the friend's. The same in src/coop/types.ts.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Shown {
    pub game: Game,
    pub format: Format,
    /// This player's place in the pairs.
    pub me: usize,
    pub stage: Stage,
    pub end: Option<End>,
    /// Who won, or who left or whose roll was wrong.
    pub who: Option<usize>,
    pub round: u8,
    /// How often the two didn't agree on this match.
    pub asked: u8,
    pub started_over: bool,
    pub banned: [bool; 2],
    pub bans: Option<[Option<Element>; 2]>,
    /// This match's.
    pub hands: Option<[Vec<Card>; 2]>,
    /// What both drive in this match, in a game with races.
    pub vehicle: Option<&'static Vehicle>,
    pub picked: [bool; 2],
    pub fighters: [Option<Card>; 2],
    pub answers: [Option<Answer>; 2],
    pub played: Vec<Match>,
    pub rematch: [bool; 2],
    pub left: [bool; 2],
    /// How long this player still has to choose.
    pub seconds_left: Option<u32>,
}

/// One PC's side of the duels in a session.
pub struct Table {
    me: Side,
    duel: Option<Duel>,
    /// Set once this player has chosen what to ban.
    secret: Option<Secret>,
    /// How many of this player's moves have been said.
    told: usize,
    /// Since when it is as it is, for the times to choose in.
    since: Option<Instant>,
    /// What there was to choose then.
    waits: Option<(Stage, u8, [bool; 2])>,
    /// Since when the figures lent for this round are on.
    lent: Option<(u8, Instant)>,
}

impl Table {
    pub fn new(me: Side) -> Table {
        Table { me, duel: None, secret: None, told: 0, since: None, waits: None, lent: None }
    }

    /// Does what this player pressed, and gives what is said of it.
    pub fn press(&mut self, game: Game, press: Press) -> Result<Vec<Bytes256>, String> {
        if let Press::Start(format) = press {
            if self.me != Side::Host || self.is_on() {
                return Err(NOT_NOW.into());
            }
            let terms = Terms::new(game, format).ok_or(NOT_NOW)?;
            let mut words = self.leave();
            self.begin(Duel::new(code::secret()?, terms));
            words.extend(self.offer());
            return Ok(words);
        }
        if press == Press::Leave {
            return Ok(self.leave());
        }
        let duel = self.duel.as_mut().ok_or(NOT_NOW)?;
        let now = duel.view(Some(self.me));
        let step = match press {
            Press::Ban(ban) if ban <= ELEMENTS && self.secret.is_none() && now.phase == Phase::Banning => {
                let mut number = [0; 32];
                number[..16].copy_from_slice(&code::secret()?);
                number[16..].copy_from_slice(&code::secret()?);
                self.secret = Some(Secret { ban, number });
                return Ok(self.settle());
            }
            Press::Pick { card, path } => Move::Pick { round: now.round, card, path },
            Press::Answer(answer) => Move::Result { round: now.round, again: now.again, asked: now.asked, answer },
            Press::Rematch if !now.left[self.me.other() as usize] => Move::Rematch,
            _ => return Err(NOT_NOW.into()),
        };
        duel.act(self.me, step).map_err(|_| NOT_NOW)?;
        Ok(self.settle())
    }

    /// Hears a word of the other PC's, and gives the answers. One that makes
    /// no sense is nothing.
    pub fn hear(&mut self, bytes: &[u8; 256]) -> Vec<Bytes256> {
        let Some(word) = Word::read(bytes) else { return Vec::new() };
        let other = self.me.other();
        let mine = |duel: &&mut Duel, id: [u8; 16]| *duel.id() == id;
        match word {
            Word::Offer { id, game, format } if self.me == Side::Guest => {
                if self.duel.as_ref().is_none_or(|duel| *duel.id() != id) {
                    let Some(terms) = Terms::new(game, format) else { return vec![Word::None { id }.write()] };
                    // A player who asked for a rematch and then left has left
                    // the rematch too.
                    let next = self.duel.as_ref().and_then(Duel::rematch).filter(|next| *next.id() == id);
                    self.begin(next.unwrap_or_else(|| Duel::new(id, terms)));
                }
                let have = self.have();
                have.into_iter().chain(self.settle()).collect()
            }
            Word::Offer { .. } => Vec::new(),
            Word::None { id } => {
                // On the friend's PC any duel is meant, since the host names
                // them all.
                if let Some(duel) = self.duel.as_mut().filter(|duel| self.me == Side::Guest || *duel.id() == id) {
                    duel.lose();
                }
                Vec::new()
            }
            Word::Have { id, moves } => {
                if self.duel.as_mut().filter(|duel| mine(duel, id)).is_none() {
                    return Vec::new();
                }
                self.told = moves.into();
                self.settle()
            }
            Word::Made { id, at, step } => {
                let Some(duel) = self.duel.as_mut().filter(|duel| mine(duel, id)) else { return Vec::new() };
                match usize::from(at).cmp(&duel.moves(other).len()) {
                    std::cmp::Ordering::Less => return Vec::new(),
                    std::cmp::Ordering::Greater => return self.have().into_iter().collect(),
                    std::cmp::Ordering::Equal => {}
                }
                // Two that follow the rules never refuse each other's.
                if duel.act(other, step).is_err() {
                    duel.lose();
                }
                self.settle()
            }
        }
    }

    /// What is said on a new connection.
    pub fn again(&mut self) -> Vec<Bytes256> {
        match (self.me, &self.duel) {
            (Side::Host, None) => vec![Word::None { id: [0; 16] }.write()],
            // Given up while the line was gone.
            (Side::Host, Some(duel)) if duel.view(None).phase == Phase::Over(Outcome::Lost) => vec![Word::None { id: *duel.id() }.write()],
            (Side::Host, Some(_)) => self.offer().into_iter().chain(self.have()).collect(),
            // The host speaks first.
            (Side::Guest, _) => Vec::new(),
        }
    }

    /// What time alone brings. While the line isn't `up` nobody's time runs,
    /// but for the lent figures', which are on all the same.
    pub fn look(&mut self, now: Instant, up: bool) -> Vec<Bytes256> {
        let waits = self.duel.as_ref().map(|duel| {
            let view = duel.view(Some(self.me));
            let stage = stage(view.phase);
            (stage, view.round, if stage == Stage::Banning { view.banned } else { view.picked })
        });
        self.lent = match waits {
            Some((Stage::Fighting, round, _)) if self.me == Side::Host => self.lent.filter(|(lent, _)| *lent == round).or(Some((round, now))),
            _ => None,
        };
        if self.lent.is_some_and(|(_, since)| now.saturating_duration_since(since) >= FIGHT_LASTS) {
            let Some(duel) = &mut self.duel else { return Vec::new() };
            duel.lose();
            return vec![Word::None { id: *duel.id() }.write()];
        }
        if waits != self.waits || !up || self.since.is_none() {
            (self.waits, self.since) = (waits, Some(now));
            return Vec::new();
        }
        let (Some((stage, ..)), Some(limit)) = (waits, self.limit()) else { return Vec::new() };
        let waited = now.saturating_duration_since(self.since.unwrap_or(now));
        if waited < limit {
            return Vec::new();
        }
        let press = match stage {
            _ if limit == SILENT => {
                if let Some(duel) = &mut self.duel {
                    duel.lose();
                }
                return Vec::new();
            }
            Stage::Banning if self.me == Side::Guest => Press::Leave,
            Stage::Banning => Press::Ban(0),
            _ => Press::Pick { card: 0, path: Path::Left },
        };
        // The game counts only as a duel begins.
        self.press(Game::Spyro, press).unwrap_or_default()
    }

    /// How long what is waited for now may take, or `None` for as long as it
    /// takes: the host on the way to a fight.
    fn limit(&self) -> Option<Duration> {
        let (stage, _, done) = self.waits?;
        let [mine, theirs] = [self.me, self.me.other()].map(|side| done[side as usize]);
        match (stage, mine, theirs) {
            (Stage::Banning, false, _) if self.me == Side::Guest => Some(OFFER_LASTS),
            (Stage::Banning | Stage::Picking, false, true) => Some(CHOOSES_IN),
            (Stage::Banning | Stage::Picking, true, false) => Some(SILENT),
            _ => None,
        }
    }

    /// Whether the two are past the roll and not done, so nothing but the
    /// duel's own figures goes on the portal.
    pub fn is_fought(&self) -> bool {
        self.duel.as_ref().is_some_and(|duel| matches!(duel.view(None).phase, Phase::Picking | Phase::Placing | Phase::Fighting))
    }

    /// Which duel this is, since the next may begin while something is still
    /// done for the last.
    pub fn id(&self) -> Option<[u8; 16]> {
        self.duel.as_ref().map(|duel| *duel.id())
    }

    pub fn is_fighting(&self) -> bool {
        self.duel.as_ref().is_some_and(|duel| duel.view(None).phase == Phase::Fighting)
    }

    /// Whether a duel is begun and not over.
    fn is_on(&self) -> bool {
        self.duel.as_ref().is_some_and(|duel| !matches!(duel.view(None).phase, Phase::Over(_)))
    }

    /// The figures the host puts on next, and the move for `placed` once they
    /// are.
    pub fn loans(&self) -> Option<(Move, [Vec<[u8; SIZE]>; 2])> {
        self.duel.as_ref().filter(|_| self.me == Side::Host)?.loans()
    }

    /// They are on. `None` when the duel went on without them meanwhile.
    pub fn placed(&mut self, step: Move) -> Option<Vec<Bytes256>> {
        self.duel.as_mut()?.act(self.me, step).ok()?;
        Some(self.settle())
    }

    pub fn shown(&self, now: Instant) -> Option<Shown> {
        let duel = self.duel.as_ref()?;
        let view = duel.view(Some(self.me));
        let (end, who) = match view.phase {
            Phase::Over(outcome) => match outcome {
                Outcome::Won(side) => (Some(End::Won), Some(side)),
                Outcome::NoWinner => (Some(End::NoWinner), None),
                Outcome::Left(side) => (Some(End::Left), Some(side)),
                Outcome::Broken(side) => (Some(End::Broken), Some(side)),
                Outcome::Lost => (Some(End::Lost), None),
            },
            _ => (None, None),
        };
        let cards = |hand: &Vec<u16>| hand.iter().copied().map(Card::new).collect();
        let left = self.limit().filter(|limit| *limit != SILENT).zip(self.since);
        Some(Shown {
            game: duel.terms().game(),
            format: duel.terms().format(),
            me: self.me as usize,
            stage: stage(view.phase),
            end,
            who: who.map(|side| side as usize),
            round: view.round,
            asked: view.asked,
            started_over: view.started_over,
            banned: view.banned,
            bans: view.bans,
            hands: view.hands.last().map(|[host, guest]| [cards(host), cards(guest)]),
            vehicle: view.vehicle,
            picked: view.picked,
            fighters: view.fighters.map(|fighter| fighter.map(|fighter| Card::new(fighter.id))),
            answers: view.answers,
            played: view
                .played
                .iter()
                .map(|played| Match { cards: played.fighters.map(|fighter| Card::new(fighter.id)), winner: played.winner as usize })
                .collect(),
            rematch: view.rematch,
            left: view.left,
            seconds_left: left.map(|(limit, since)| limit.saturating_sub(now.saturating_duration_since(since)).as_millis().div_ceil(1000) as u32),
        })
    }

    fn begin(&mut self, duel: Duel) {
        *self = Table { duel: Some(duel), ..Table::new(self.me) };
    }

    fn offer(&self) -> Option<Bytes256> {
        let duel = self.duel.as_ref()?;
        Some(Word::Offer { id: *duel.id(), game: duel.terms().game(), format: duel.terms().format() }.write())
    }

    fn have(&self) -> Option<Bytes256> {
        let duel = self.duel.as_ref()?;
        Some(Word::Have { id: *duel.id(), moves: duel.moves(self.me.other()).len() as u16 }.write())
    }

    /// Leaves the duel and puts it away.
    fn leave(&mut self) -> Vec<Bytes256> {
        if let Some(duel) = &mut self.duel {
            // Given up already, which the other PC finds out for itself.
            let _ = duel.act(self.me, Move::Leave);
        }
        let words = self.say();
        *self = Table::new(self.me);
        words
    }

    /// Makes the moves this PC makes by itself, and says all there is to say.
    fn settle(&mut self) -> Vec<Bytes256> {
        if let (Some(duel), Some(secret)) = (&mut self.duel, &self.secret) {
            while let Some(step) = duel.due(self.me, secret) {
                if duel.act(self.me, step).is_err() {
                    break;
                }
            }
        }
        let mut words = self.say();
        if self.me == Side::Host {
            words.extend(self.rematch());
        }
        words
    }

    /// This player's moves that haven't been said.
    fn say(&mut self) -> Vec<Bytes256> {
        let Some(duel) = &self.duel else { return Vec::new() };
        let moves = duel.moves(self.me);
        let words = moves.iter().enumerate().skip(self.told).map(|(at, step)| Word::Made { id: *duel.id(), at: at as u16, step: *step }.write()).collect();
        self.told = moves.len();
        words
    }

    /// The host begins the next duel once both have asked for it.
    fn rematch(&mut self) -> Option<Bytes256> {
        let next = self.duel.as_ref()?.rematch()?;
        self.begin(next);
        self.offer()
    }
}

fn stage(phase: Phase) -> Stage {
    match phase {
        Phase::Banning => Stage::Banning,
        Phase::Picking => Stage::Picking,
        Phase::Placing => Stage::Placing,
        Phase::Fighting => Stage::Fighting,
        Phase::Over(_) => Stage::Over,
    }
}

#[cfg(test)]
mod tests;
