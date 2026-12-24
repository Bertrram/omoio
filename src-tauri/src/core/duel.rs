//! A duel: two players in a Skylanders game's own versus mode or race, with
//! Skylanders Omoio lends them, best of three.
//!
//! A duel is the two lists of moves its players made, and everything else is
//! worked out from them. Each PC keeps both lists and sends the other its own
//! player's moves. A player's moves say only what that player did, so it
//! doesn't matter in which order the two PCs hear of what happened at once:
//! with the same moves, both come to the same duel.
//!
//! No emulator tells Omoio who won, so the players do. The loser says "I
//! lost" and the other's PC agrees by itself.
//!
//! duel_table.rs holds one on each PC: it carries the moves between them,
//! holds each player to a time to choose in, and says what a page shows. The
//! session (coop/host.rs) has the figures put on the portal.
//!
//! What a changed Omoio can still do: see the other player's pick, which is
//! sent openly and only hidden by `view`, and the hands to come; leave on
//! seeing the roll; and, as the host, start a fight over. Duels are for
//! friends, and nothing is ranked.

use super::duel_draw::{commitment, hands, seed, vehicle, Format, Secret, Side, Terms};
use super::figure_data::{Path, SIZE};
use super::figures::Element;
use super::loan;
use super::vehicles::Vehicle;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

/// How many matches win a duel.
const WINS: usize = 2;

/// How many times the players may disagree in one match. At the second the
/// match is played again, and at this one the duel ends with no winner.
const DISAGREEMENTS: u8 = 3;

/// The most moves kept from one side, so a broken Omoio on the other PC
/// can't fill this one's memory. A duel takes about ten.
const MOST_MOVES: usize = 200;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Answer {
    Won,
    Lost,
    Draw,
}

/// `round` is the match, from 1. `again` counts the times it was started
/// over, and `asked` the times the players disagreed in it, both from 0.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Move {
    /// The SHA-256 that ties a player to a secret nobody has seen yet.
    Commit([u8; 32]),
    Reveal(Secret),
    /// The Skylander to fight with, by its place in the hand.
    Pick { round: u8, card: u8, path: Path },
    /// The host's only: both players' figures are on the portal. Made during
    /// a fight nobody has settled, it starts that match over, as after a lost
    /// connection.
    Placed { round: u8, again: u8 },
    Result { round: u8, again: u8, asked: u8, answer: Answer },
    Rematch,
    Leave,
}

impl Move {
    /// What the move settles. A player settles each thing once.
    fn settles(&self) -> (u8, u8, u8, u8) {
        match *self {
            Move::Commit(_) => (0, 0, 0, 0),
            Move::Reveal(_) => (1, 0, 0, 0),
            Move::Pick { round, .. } => (2, round, 0, 0),
            Move::Placed { round, again } => (3, round, again, 0),
            Move::Result { round, again, asked, .. } => (4, round, again, asked),
            Move::Rematch => (5, 0, 0, 0),
            Move::Leave => (6, 0, 0, 0),
        }
    }
}

/// Why a move isn't taken. Two PCs that follow the rules never refuse each
/// other's, so one refused from the other PC means the duel can't go on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refused {
    AlreadyMade,
    NotNow,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    Won(Side),
    /// The players never agreed on a match, or both left.
    NoWinner,
    Left(Side),
    /// This side's secret didn't fit its commitment, so the roll can't be
    /// trusted.
    Broken(Side),
    /// This PC gave up on the other one. Nobody left.
    Lost,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Phase {
    /// Choosing an element to ban, up to the roll.
    Banning,
    Picking,
    /// The host has yet to put the figures on the portal.
    Placing,
    Fighting,
    Over(Outcome),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Fighter {
    /// A swapper goes by its top.
    pub id: u16,
    pub path: Path,
}

/// A match with a winner. Pairs here and below are the host's, then the
/// guest's.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Played {
    pub fighters: [Fighter; 2],
    pub winner: Side,
}

/// What a player may see of the duel.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct View {
    pub phase: Phase,
    pub round: u8,
    pub again: u8,
    pub asked: u8,
    /// The host started this fight over, and an answer to the one before
    /// counts for nothing. The guest is told.
    pub started_over: bool,
    /// Whose ban is in. What they banned shows with the roll.
    pub banned: [bool; 2],
    pub bans: Option<[Option<Element>; 2]>,
    /// The hands dealt so far, the last one this match's. Empty before the
    /// roll.
    pub hands: Vec<[Vec<u16>; 2]>,
    /// What both drive in this match, in a game with races.
    pub vehicle: Option<&'static Vehicle>,
    /// Who has picked for this match, and what, which stays hidden from the
    /// other player until both have.
    pub picked: [bool; 2],
    pub fighters: [Option<Fighter>; 2],
    /// What each has said of this fight since they last disagreed.
    pub answers: [Option<Answer>; 2],
    pub played: Vec<Played>,
    pub rematch: [bool; 2],
    /// Who has left, also after the end, when no rematch will come.
    pub left: [bool; 2],
}

/// How far the moves bring the duel, leaving aside.
struct Standing {
    phase: Phase,
    round: u8,
    again: u8,
    asked: u8,
    started_over: bool,
    /// The seed and every hand, once both secrets are in.
    roll: Option<([u8; 32], Vec<[Vec<u16>; 2]>)>,
    played: Vec<Played>,
}

pub struct Duel {
    id: [u8; 16],
    terms: Terms,
    moves: [Vec<Move>; 2],
    lost: bool,
}

impl Duel {
    /// `id` names the duel on both PCs.
    pub fn new(id: [u8; 16], terms: Terms) -> Self {
        Self { id, terms, moves: [Vec::new(), Vec::new()], lost: false }
    }

    pub fn id(&self) -> &[u8; 16] {
        &self.id
    }

    pub fn terms(&self) -> &Terms {
        &self.terms
    }

    /// Takes a move of `side`'s, made here or on the other PC.
    pub fn act(&mut self, side: Side, step: Move) -> Result<(), Refused> {
        if self.lost {
            return Err(Refused::NotNow);
        }
        let made = self.moves(side);
        // Heard twice when it was carried over from the duel before.
        if step == Move::Leave && made.contains(&step) {
            return Ok(());
        }
        // Nothing follows leaving.
        if made.iter().any(|made| *made == Move::Leave || made.settles() == step.settles()) {
            return Err(Refused::AlreadyMade);
        }
        let now = self.standing();
        // A move from the other PC may have been made before it heard of the
        // latest ones here. Each rule holds just as well then: nothing that
        // was allowed there stops being so for what this side did since.
        let allowed = match step {
            Move::Leave => true,
            _ if made.len() >= MOST_MOVES => false,
            Move::Commit(_) => true,
            Move::Reveal(_) => self.both_committed(),
            Move::Pick { round, card, .. } => {
                now.phase == Phase::Picking
                    && round == now.round
                    && self.hand(&now).is_some_and(|hand| usize::from(card) < hand[side as usize].len())
            }
            Move::Placed { round, again } => side == Side::Host && self.next_placed(&now) == Some((round, again)),
            Move::Result { round, again, asked, .. } => {
                let (of, this) = ((round, again, asked), (now.round, now.again, now.asked));
                // The guest may answer for a fight the host has just started
                // over. It is kept, so both lists stay alike, and counts for
                // nothing.
                now.phase == Phase::Fighting && of == this || side == Side::Guest && of < this
            }
            Move::Rematch => matches!(now.phase, Phase::Over(Outcome::Won(_) | Outcome::NoWinner)),
        };
        if !allowed {
            return Err(Refused::NotNow);
        }
        self.moves[side as usize].push(step);
        Ok(())
    }

    /// Gives up on the other PC, when the connection stays lost or it stays
    /// silent. Not a move: neither player left, and the other PC finds out
    /// for itself. A duel that is over stays as it ended.
    pub fn lose(&mut self) {
        self.lost = self.outcome().is_none();
    }

    /// The move `side`'s PC makes by itself: committing to the secret once
    /// the player has chosen a ban, revealing it once both have committed,
    /// and agreeing with an opponent who says they lost.
    pub fn due(&self, side: Side, secret: &Secret) -> Option<Move> {
        if self.outcome().is_some() {
            return None;
        }
        if !self.committed(side) {
            return Some(Move::Commit(commitment(&self.id, side, &self.terms, secret)));
        }
        if self.both_committed() && self.revealed(side).is_none() {
            return Some(Move::Reveal(*secret));
        }
        let now = self.standing();
        let agrees = now.phase == Phase::Fighting
            && self.answer(side, &now).is_none()
            && self.answer(side.other(), &now) == Some(Answer::Lost);
        agrees.then_some(Move::Result { round: now.round, again: now.again, asked: now.asked, answer: Answer::Won })
    }

    /// Every move of `side`'s, oldest first. After a lost connection each PC
    /// says how many of the other's it has, and is sent the ones past those.
    pub fn moves(&self, side: Side) -> &[Move] {
        &self.moves[side as usize]
    }

    /// What `viewer` may see. `None` is for two players at one screen, who
    /// see each other choose anyway.
    pub fn view(&self, viewer: Option<Side>) -> View {
        let now = self.standing();
        let chosen = Side::BOTH.map(|side| self.chosen(side, &now));
        View {
            phase: self.outcome().map_or(now.phase, Phase::Over),
            round: now.round,
            again: now.again,
            asked: now.asked,
            started_over: now.started_over,
            banned: Side::BOTH.map(|side| self.committed(side)),
            bans: now.roll.as_ref().map(|_| Side::BOTH.map(|side| self.revealed(side).and_then(Secret::banned))),
            hands: now.roll.as_ref().map_or_else(Vec::new, |(_, hands)| {
                hands.iter().take(now.round.into()).cloned().collect()
            }),
            vehicle: now.roll.as_ref().and_then(|(seed, _)| vehicle(&self.terms, seed, now.round)),
            picked: chosen.map(|fighter| fighter.is_some()),
            fighters: Side::BOTH.map(|side| {
                let hidden = now.phase == Phase::Picking && viewer == Some(side.other());
                chosen[side as usize].filter(|_| !hidden)
            }),
            answers: Side::BOTH.map(|side| self.answer(side, &now)),
            rematch: Side::BOTH.map(|side| self.moves(side).contains(&Move::Rematch)),
            left: Side::BOTH.map(|side| self.moves(side).contains(&Move::Leave)),
            played: now.played,
        }
    }

    /// The loan figures the host puts on next, each side's, and the move to
    /// make once they are on. During a fight they are for starting it over,
    /// which the host can't do once the guest has said how it went, or a loss
    /// could be wiped out. `act` still takes that move, since the guest's
    /// answer may have crossed it on the way.
    pub fn loans(&self) -> Option<(Move, [Vec<[u8; SIZE]>; 2])> {
        if self.outcome().is_some() {
            return None;
        }
        let now = self.standing();
        if now.phase == Phase::Fighting && self.answer(Side::Guest, &now).is_some() {
            return None;
        }
        let (round, again) = self.next_placed(&now)?;
        let (seed, _) = now.roll.as_ref()?;
        let [Some(host), Some(guest)] = Side::BOTH.map(|side| self.chosen(side, &now)) else {
            return None;
        };
        let files = |side, fighter: Fighter| loan::files(fighter.id, fighter.path, seed, round, again, side);
        let mut hosts = files(Side::Host, host);
        hosts.extend(vehicle(&self.terms, seed, round).map(|vehicle| loan::vehicle(vehicle.id, seed, round, again)));
        Some((Move::Placed { round, again }, [hosts, files(Side::Guest, guest)]))
    }

    /// The next duel, once both have asked for it. Its roll is new, bans and
    /// all. It starts on both PCs even when a player left after asking, since
    /// the other may have started it before hearing so.
    pub fn rematch(&self) -> Option<Duel> {
        if !Side::BOTH.iter().all(|&side| self.moves(side).contains(&Move::Rematch)) {
            return None;
        }
        let digest = Sha256::new().chain_update(b"omoio-duel-again-1").chain_update(self.id).finalize();
        let mut next = Duel::new(digest[..16].try_into().expect("16 bytes"), self.terms);
        self.carry_leave(&mut next);
        Some(next)
    }

    /// Whoever left this duel leaves `next`, its rematch, too. For each move
    /// heard for this one after `next` started here.
    pub fn carry_leave(&self, next: &mut Duel) {
        for side in Side::BOTH {
            if self.moves(side).contains(&Move::Leave) {
                let _ = next.act(side, Move::Leave);
            }
        }
    }

    /// How the duel ended, if it has. One that was settled stays so when a
    /// player leaves after it, or at the same moment.
    fn outcome(&self) -> Option<Outcome> {
        if let Phase::Over(outcome) = self.standing().phase {
            return Some(outcome);
        }
        if self.lost {
            return Some(Outcome::Lost);
        }
        match Side::BOTH.map(|side| self.moves(side).contains(&Move::Leave)) {
            [true, true] => Some(Outcome::NoWinner),
            [true, false] => Some(Outcome::Left(Side::Host)),
            [false, true] => Some(Outcome::Left(Side::Guest)),
            [false, false] => None,
        }
    }

    fn standing(&self) -> Standing {
        let mut now = Standing {
            phase: Phase::Banning,
            round: 1,
            again: 0,
            asked: 0,
            started_over: false,
            roll: None,
            played: Vec::new(),
        };
        let secrets = Side::BOTH.map(|side| self.revealed(side));
        for (side, secret) in Side::BOTH.into_iter().zip(secrets) {
            let fits = |secret: &Secret| {
                let made = Move::Commit(commitment(&self.id, side, &self.terms, secret));
                self.moves(side).contains(&made) && (secret.ban == 0 || secret.banned().is_some())
            };
            if secret.is_some_and(|secret| !fits(secret)) {
                now.phase = Phase::Over(Outcome::Broken(side));
                return now;
            }
        }
        let [Some(host), Some(guest)] = secrets else {
            return now;
        };
        let seed = seed(&self.id, &self.terms, [host, guest]);
        now.roll = Some((seed, hands(&self.terms, [host, guest], &seed)));
        loop {
            let [Some(host), Some(guest)] = Side::BOTH.map(|side| self.chosen(side, &now)) else {
                now.phase = Phase::Picking;
                return now;
            };
            let Some(winner) = self.fight(&mut now) else {
                return now;
            };
            now.played.push(Played { fighters: [host, guest], winner });
            if now.played.iter().filter(|played| played.winner == winner).count() == WINS {
                now.phase = Phase::Over(Outcome::Won(winner));
                return now;
            }
            (now.round, now.again, now.asked, now.started_over) = (now.round + 1, 0, 0, false);
        }
    }

    /// Follows the match at hand, through every time it was started over, to
    /// its winner, or to what it waits for.
    fn fight(&self, now: &mut Standing) -> Option<Side> {
        loop {
            if !self.placed(now.round, now.again) {
                now.phase = Phase::Placing;
                return None;
            }
            match Side::BOTH.map(|side| self.answer(side, now)) {
                [None, _] if self.placed(now.round, now.again + 1) => {
                    (now.again, now.started_over) = (now.again + 1, true);
                }
                [None, _] | [_, None] => {
                    now.phase = Phase::Fighting;
                    return None;
                }
                [Some(Answer::Won), Some(Answer::Lost)] => return Some(Side::Host),
                [Some(Answer::Lost), Some(Answer::Won)] => return Some(Side::Guest),
                [Some(Answer::Draw), Some(Answer::Draw)] => {
                    (now.again, now.started_over) = (now.again + 1, false);
                }
                _ => {
                    now.asked += 1;
                    if now.asked == DISAGREEMENTS {
                        now.phase = Phase::Over(Outcome::NoWinner);
                        return None;
                    }
                    if now.asked == DISAGREEMENTS - 1 {
                        (now.again, now.started_over) = (now.again + 1, false);
                    }
                }
            }
        }
    }

    fn committed(&self, side: Side) -> bool {
        self.moves(side).iter().any(|made| matches!(made, Move::Commit(_)))
    }

    fn both_committed(&self) -> bool {
        Side::BOTH.iter().all(|&side| self.committed(side))
    }

    fn revealed(&self, side: Side) -> Option<&Secret> {
        self.moves(side).iter().find_map(|made| match made {
            Move::Reveal(secret) => Some(secret),
            _ => None,
        })
    }

    /// The cards of the match at hand.
    fn hand<'a>(&self, now: &'a Standing) -> Option<&'a [Vec<u16>; 2]> {
        let (_, hands) = now.roll.as_ref()?;
        match self.terms.format() {
            Format::TwoRandom => hands.first(),
            Format::OneOfThree => hands.get(usize::from(now.round) - 1),
        }
    }

    /// Who `side` fights the match at hand with. With two random ones the
    /// second match is for the one that didn't open, on the path its player
    /// chose then.
    fn chosen(&self, side: Side, now: &Standing) -> Option<Fighter> {
        let second = self.terms.format() == Format::TwoRandom && now.round == 2;
        let from = if second { 1 } else { now.round };
        let (card, path) = self.moves(side).iter().find_map(|made| match *made {
            Move::Pick { round, card, path } if round == from => Some((card, path)),
            _ => None,
        })?;
        let card = if second { 1 - card } else { card };
        let id = *self.hand(now)?[side as usize].get(usize::from(card))?;
        Some(Fighter { id, path })
    }

    fn placed(&self, round: u8, again: u8) -> bool {
        self.moves(Side::Host).contains(&Move::Placed { round, again })
    }

    /// The fight the host may put figures on for now: the one that waits for
    /// them, or the one under way once more while the host hasn't said how it
    /// went.
    fn next_placed(&self, now: &Standing) -> Option<(u8, u8)> {
        match now.phase {
            Phase::Placing => Some((now.round, now.again)),
            Phase::Fighting if self.answer(Side::Host, now).is_none() => Some((now.round, now.again + 1)),
            _ => None,
        }
    }

    fn answer(&self, side: Side, now: &Standing) -> Option<Answer> {
        self.moves(side).iter().find_map(|made| match *made {
            Move::Result { round, again, asked, answer }
                if (round, again, asked) == (now.round, now.again, now.asked) =>
            {
                Some(answer)
            }
            _ => None,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::duel_draw::Stream;
    use crate::core::figure_data;
    use crate::core::figures::Game;
    use crate::core::loan::is_loan;
    use std::collections::VecDeque;
    use Side::{Guest, Host};

    const SECRETS: [Secret; 2] = [Secret { ban: 3, number: [0x11; 32] }, Secret { ban: 0, number: [0x22; 32] }];

    fn new(format: Format) -> Duel {
        Duel::new([9; 16], Terms::new(Game::Giants, format).unwrap())
    }

    /// Makes every move the two PCs make by themselves.
    fn settle(duel: &mut Duel) {
        while let Some((side, step)) = Side::BOTH.into_iter().find_map(|s| Some((s, duel.due(s, &SECRETS[s as usize])?))) {
            duel.act(side, step).unwrap();
        }
    }

    fn rolled(format: Format) -> Duel {
        let mut duel = new(format);
        settle(&mut duel);
        duel
    }

    fn pick(duel: &mut Duel, side: Side, card: u8) {
        let round = duel.view(None).round;
        duel.act(side, Move::Pick { round, card, path: Path::Left }).unwrap();
    }

    fn place(duel: &mut Duel) {
        let (placed, _) = duel.loans().expect("figures to put on");
        duel.act(Host, placed).unwrap();
    }

    fn say(duel: &mut Duel, side: Side, answer: Answer) {
        let View { round, again, asked, .. } = duel.view(None);
        duel.act(side, Move::Result { round, again, asked, answer }).unwrap();
        settle(duel);
    }

    /// Up to the first fight.
    fn fighting(format: Format) -> Duel {
        let mut duel = rolled(format);
        pick(&mut duel, Host, 0);
        pick(&mut duel, Guest, 1);
        place(&mut duel);
        assert_eq!(duel.view(None).phase, Phase::Fighting);
        duel
    }

    #[test]
    fn two_straight_wins_end_it() {
        let mut duel = fighting(Format::TwoRandom);
        let hands = duel.view(None).hands;
        assert_eq!(hands.len(), 1);
        say(&mut duel, Guest, Answer::Lost);
        // The others fight the second match, with nothing to choose.
        let view = duel.view(None);
        assert_eq!((view.phase, view.round), (Phase::Placing, 2));
        assert_eq!(view.fighters.map(|fighter| fighter.unwrap().id), [hands[0][0][1], hands[0][1][0]]);
        place(&mut duel);
        say(&mut duel, Guest, Answer::Lost);
        let view = duel.view(None);
        assert_eq!(view.phase, Phase::Over(Outcome::Won(Host)));
        assert_eq!(view.played.iter().map(|played| played.winner).collect::<Vec<_>>(), [Host, Host]);
        assert_eq!(duel.act(Host, Move::Placed { round: 3, again: 0 }), Err(Refused::NotNow));
        assert!(duel.loans().is_none());
    }

    #[test]
    fn a_race_lends_each_a_skylander_and_both_one_vehicle() {
        let mut duel = Duel::new([9; 16], Terms::new(Game::SuperChargers, Format::TwoRandom).unwrap());
        assert_eq!(duel.view(None).vehicle, None, "not before the roll");
        settle(&mut duel);
        let mut driven = Vec::new();
        for round in 1..=2 {
            if round == 1 {
                pick(&mut duel, Host, 0);
                pick(&mut duel, Guest, 0);
            }
            let (_, [host, guest]) = duel.loans().unwrap();
            let shown = duel.view(None).vehicle.unwrap().id;
            assert_eq!((host.len(), guest.len()), (2, 1));
            assert_eq!(figure_data::id(&host[1]), shown);
            assert!(host.iter().chain(&guest).all(|file| is_loan(file)));
            driven.push(shown);
            place(&mut duel);
            say(&mut duel, Guest, Answer::Lost);
        }
        assert_ne!(driven[0], driven[1]);
        assert_eq!(duel.view(None).phase, Phase::Over(Outcome::Won(Host)));
    }

    #[test]
    fn at_one_all_either_skylander_may_fight_again() {
        let mut duel = fighting(Format::TwoRandom);
        say(&mut duel, Guest, Answer::Lost);
        place(&mut duel);
        say(&mut duel, Host, Answer::Lost);
        assert_eq!(duel.view(None).phase, Phase::Picking);
        pick(&mut duel, Host, 0);
        pick(&mut duel, Guest, 1);
        place(&mut duel);
        say(&mut duel, Host, Answer::Lost);
        let view = duel.view(None);
        assert_eq!(view.phase, Phase::Over(Outcome::Won(Guest)));
        assert_eq!(view.played.len(), 3);
        assert_eq!(view.played[0].fighters, view.played[2].fighters);
    }

    #[test]
    fn one_of_three_shows_a_new_hand_for_each_match_and_no_later_one() {
        let mut duel = fighting(Format::OneOfThree);
        assert_eq!(duel.view(None).hands.len(), 1);
        say(&mut duel, Host, Answer::Lost);
        let view = duel.view(None);
        assert_eq!((view.phase, view.hands.len()), (Phase::Picking, 2));
        assert_eq!(duel.act(Host, Move::Pick { round: 2, card: 3, path: Path::Left }), Err(Refused::NotNow));
        assert_eq!(duel.act(Host, Move::Pick { round: 3, card: 0, path: Path::Left }), Err(Refused::NotNow));
        pick(&mut duel, Host, 2);
        assert_eq!(duel.view(None).fighters[0].unwrap().id, view.hands[1][0][2]);
    }

    #[test]
    fn a_choice_is_hidden_from_the_other_player_until_both_are_made() {
        for (first, second) in [(Host, Guest), (Guest, Host)] {
            let mut duel = rolled(Format::OneOfThree);
            pick(&mut duel, first, 1);
            let seen = duel.view(Some(second));
            assert!(seen.picked[first as usize]);
            assert_eq!(seen.fighters, [None, None]);
            assert!(duel.view(Some(first)).fighters[first as usize].is_some());
            assert!(duel.view(None).fighters[first as usize].is_some());
            pick(&mut duel, second, 1);
            assert!(duel.view(Some(second)).fighters.iter().all(Option::is_some));
        }
    }

    #[test]
    fn a_ban_is_hidden_until_the_roll() {
        let mut duel = new(Format::TwoRandom);
        duel.act(Host, duel.due(Host, &SECRETS[0]).unwrap()).unwrap();
        let seen = duel.view(Some(Guest));
        assert_eq!((seen.banned, seen.bans), ([true, false], None));
        settle(&mut duel);
        assert_eq!(duel.view(Some(Guest)).bans, Some([Some(Element::Fire), None]));
    }

    #[test]
    fn a_draw_plays_the_match_again_with_the_same_two_and_new_serial_numbers() {
        let mut duel = rolled(Format::TwoRandom);
        pick(&mut duel, Host, 0);
        pick(&mut duel, Guest, 0);
        let (_, first) = duel.loans().unwrap();
        place(&mut duel);
        let before = duel.view(None);
        say(&mut duel, Host, Answer::Draw);
        say(&mut duel, Guest, Answer::Draw);
        let view = duel.view(None);
        assert_eq!((view.phase, view.round, view.again), (Phase::Placing, 1, 1));
        assert_eq!(view.fighters, before.fighters);
        let (_, second) = duel.loans().unwrap();
        assert_eq!(first[0][0][0x10..0x12], second[0][0][0x10..0x12]);
        assert_ne!(first[0][0][..4], second[0][0][..4]);
    }

    #[test]
    fn a_third_disagreement_in_a_match_ends_the_duel_with_no_winner() {
        let mut duel = fighting(Format::TwoRandom);
        // Both saying they lost is one too.
        duel.act(Host, Move::Result { round: 1, again: 0, asked: 0, answer: Answer::Lost }).unwrap();
        duel.act(Guest, Move::Result { round: 1, again: 0, asked: 0, answer: Answer::Lost }).unwrap();
        let view = duel.view(None);
        assert_eq!((view.phase, view.again, view.asked), (Phase::Fighting, 0, 1), "asked again");
        assert_eq!(view.answers, [None, None]);
        say(&mut duel, Host, Answer::Won);
        say(&mut duel, Guest, Answer::Won);
        let view = duel.view(None);
        assert_eq!((view.phase, view.again, view.asked), (Phase::Placing, 1, 2), "played again");
        place(&mut duel);
        say(&mut duel, Host, Answer::Draw);
        say(&mut duel, Guest, Answer::Won);
        assert_eq!(duel.view(None).phase, Phase::Over(Outcome::NoWinner));
    }

    #[test]
    fn disagreements_are_forgotten_with_the_match_they_were_in() {
        let mut duel = fighting(Format::TwoRandom);
        say(&mut duel, Host, Answer::Won);
        say(&mut duel, Guest, Answer::Won);
        say(&mut duel, Host, Answer::Lost);
        let view = duel.view(None);
        assert_eq!((view.round, view.asked, view.played.len()), (2, 0, 1));
    }

    #[test]
    fn a_player_who_says_they_won_waits_for_the_other() {
        let mut duel = fighting(Format::TwoRandom);
        say(&mut duel, Host, Answer::Won);
        assert_eq!(duel.view(None).phase, Phase::Fighting);
        say(&mut duel, Guest, Answer::Lost);
        assert_eq!(duel.view(None).played[0].winner, Host);
    }

    #[test]
    fn the_host_can_start_a_fight_over_until_they_say_how_it_went() {
        let mut duel = fighting(Format::TwoRandom);
        place(&mut duel);
        let view = duel.view(None);
        assert_eq!((view.phase, view.again, view.started_over), (Phase::Fighting, 1, true));
        // The guest had already answered for the first go. It counts for nothing.
        duel.act(Guest, Move::Result { round: 1, again: 0, asked: 0, answer: Answer::Lost }).unwrap();
        settle(&mut duel);
        assert_eq!(duel.view(None), view);
        // The host can't go back to it.
        let late = Move::Result { round: 1, again: 0, asked: 0, answer: Answer::Won };
        assert_eq!(duel.act(Host, late), Err(Refused::NotNow));
        say(&mut duel, Host, Answer::Won);
        assert!(duel.loans().is_none());
        assert_eq!(duel.act(Host, Move::Placed { round: 1, again: 2 }), Err(Refused::NotNow));
        say(&mut duel, Guest, Answer::Lost);
        assert!(!duel.view(None).started_over, "the next match is a new fight");
    }

    #[test]
    fn the_host_cant_start_over_a_fight_the_guest_says_they_won() {
        let mut duel = fighting(Format::TwoRandom);
        say(&mut duel, Guest, Answer::Won);
        assert!(duel.loans().is_none());
        // A start that crossed the answer on the way is taken, and shows.
        duel.act(Host, Move::Placed { round: 1, again: 1 }).unwrap();
        assert!(duel.view(Some(Guest)).started_over && duel.loans().is_some());
        // A host who says something else gets to play it again in the end.
        for _ in 0..2 {
            say(&mut duel, Guest, Answer::Won);
            say(&mut duel, Host, Answer::Won);
        }
        let view = duel.view(None);
        assert_eq!((view.phase, view.started_over), (Phase::Placing, false));
        assert!(duel.loans().is_some());
    }

    #[test]
    fn a_lost_connection_is_nobodys_leaving_and_changes_no_ending() {
        for mut duel in [new(Format::TwoRandom), fighting(Format::TwoRandom)] {
            duel.lose();
            let view = duel.view(None);
            assert_eq!((view.phase, view.left), (Phase::Over(Outcome::Lost), [false, false]));
            assert!(duel.loans().is_none() && duel.due(Host, &SECRETS[0]).is_none());
            for step in [Move::Leave, Move::Rematch, Move::Commit([0; 32])] {
                assert_eq!(duel.act(Host, step), Err(Refused::NotNow));
            }
        }
        let mut left = fighting(Format::TwoRandom);
        left.act(Guest, Move::Leave).unwrap();
        left.lose();
        assert_eq!(left.view(None).phase, Phase::Over(Outcome::Left(Guest)));
    }

    #[test]
    fn leaving_ends_it_at_any_point_and_settles_nothing() {
        let mut stages = vec![new(Format::TwoRandom), rolled(Format::TwoRandom), fighting(Format::TwoRandom)];
        let mut placing = rolled(Format::TwoRandom);
        pick(&mut placing, Host, 0);
        pick(&mut placing, Guest, 0);
        stages.push(placing);
        let mut ahead = fighting(Format::TwoRandom);
        say(&mut ahead, Guest, Answer::Lost);
        stages.push(ahead);
        for mut duel in stages {
            let played = duel.view(None).played;
            duel.act(Guest, Move::Leave).unwrap();
            let view = duel.view(None);
            assert_eq!((view.phase, view.played), (Phase::Over(Outcome::Left(Guest)), played));
            assert!(duel.loans().is_none() && duel.due(Host, &SECRETS[0]).is_none());
            assert_eq!(duel.act(Guest, Move::Rematch), Err(Refused::AlreadyMade));
            assert_eq!(duel.act(Host, Move::Rematch), Err(Refused::NotNow));
            duel.act(Host, Move::Leave).unwrap();
            assert_eq!(duel.view(None).phase, Phase::Over(Outcome::NoWinner));
        }
    }

    #[test]
    fn leaving_after_the_end_changes_nothing() {
        let mut duel = fighting(Format::TwoRandom);
        say(&mut duel, Guest, Answer::Lost);
        place(&mut duel);
        say(&mut duel, Guest, Answer::Lost);
        duel.act(Guest, Move::Leave).unwrap();
        assert_eq!(duel.view(None).phase, Phase::Over(Outcome::Won(Host)));
    }

    #[test]
    fn a_rematch_takes_both_and_rolls_anew() {
        let mut duel = fighting(Format::TwoRandom);
        assert_eq!(duel.act(Host, Move::Rematch), Err(Refused::NotNow));
        say(&mut duel, Guest, Answer::Lost);
        place(&mut duel);
        say(&mut duel, Guest, Answer::Lost);
        duel.act(Host, Move::Rematch).unwrap();
        assert!(duel.rematch().is_none());
        duel.act(Guest, Move::Rematch).unwrap();
        let mut next = duel.rematch().expect("a new duel");
        assert_ne!(next.id(), duel.id());
        assert_eq!(next.view(None).phase, Phase::Banning);
        settle(&mut next);
        assert_ne!(next.view(None).hands, duel.view(None).hands);
        // The guest leaves the old one, not having heard that the host agreed.
        duel.act(Guest, Move::Leave).unwrap();
        duel.carry_leave(&mut next);
        assert_eq!(next.view(None).phase, Phase::Over(Outcome::Left(Guest)));
        // On the guest's PC the new one starts so.
        let theirs = duel.rematch().expect("it starts all the same");
        assert_eq!((theirs.id(), theirs.view(None).phase), (next.id(), Phase::Over(Outcome::Left(Guest))));
    }

    #[test]
    fn nobody_reveals_before_both_have_committed() {
        let mut duel = new(Format::TwoRandom);
        assert_eq!(duel.act(Host, Move::Reveal(SECRETS[0])), Err(Refused::NotNow));
        duel.act(Host, duel.due(Host, &SECRETS[0]).unwrap()).unwrap();
        assert_eq!(duel.due(Host, &SECRETS[0]), None);
        assert_eq!(duel.act(Host, Move::Reveal(SECRETS[0])), Err(Refused::NotNow));
        assert_eq!(duel.act(Host, Move::Commit([0; 32])), Err(Refused::AlreadyMade));
    }

    #[test]
    fn a_secret_that_doesnt_fit_its_commitment_breaks_the_duel() {
        let mut number = SECRETS[1];
        number.number[0] ^= 1;
        for changed in [number, Secret { ban: 5, ..SECRETS[1] }] {
            let mut duel = new(Format::TwoRandom);
            duel.act(Host, duel.due(Host, &SECRETS[0]).unwrap()).unwrap();
            duel.act(Guest, duel.due(Guest, &SECRETS[1]).unwrap()).unwrap();
            duel.act(Guest, Move::Reveal(changed)).unwrap();
            assert_eq!(duel.view(None).phase, Phase::Over(Outcome::Broken(Guest)));
            assert_eq!(duel.due(Host, &SECRETS[0]), None);
        }
        // Sending back the other player's own commitment and secret.
        let mut duel = new(Format::TwoRandom);
        let copied = duel.due(Host, &SECRETS[0]).unwrap();
        duel.act(Host, copied).unwrap();
        duel.act(Guest, copied).unwrap();
        duel.act(Host, Move::Reveal(SECRETS[0])).unwrap();
        duel.act(Guest, Move::Reveal(SECRETS[0])).unwrap();
        assert_eq!(duel.view(None).phase, Phase::Over(Outcome::Broken(Guest)));
        // A ban there is no element for.
        let mut duel = new(Format::TwoRandom);
        let odd = Secret { ban: 9, ..SECRETS[1] };
        duel.act(Host, duel.due(Host, &SECRETS[0]).unwrap()).unwrap();
        duel.act(Guest, duel.due(Guest, &odd).unwrap()).unwrap();
        duel.act(Guest, Move::Reveal(odd)).unwrap();
        assert_eq!(duel.view(None).phase, Phase::Over(Outcome::Broken(Guest)));
    }

    #[test]
    fn only_the_host_puts_figures_on() {
        let mut duel = rolled(Format::TwoRandom);
        assert!(duel.loans().is_none());
        pick(&mut duel, Host, 0);
        pick(&mut duel, Guest, 1);
        let (placed, files) = duel.loans().unwrap();
        assert_eq!(placed, Move::Placed { round: 1, again: 0 });
        for (files, fighter) in files.iter().zip(duel.view(None).fighters) {
            assert!(is_loan(&files[0]));
            assert_eq!(figure_data::id(&files[0]), fighter.unwrap().id);
        }
        assert_eq!(duel.act(Guest, placed), Err(Refused::NotNow));
        let early = Move::Result { round: 1, again: 0, asked: 0, answer: Answer::Won };
        assert_eq!(duel.act(Guest, early), Err(Refused::NotNow));
        assert_eq!(duel.act(Host, early), Err(Refused::NotNow));
    }

    #[test]
    fn a_side_that_never_stops_is_cut_off_but_can_still_leave() {
        let mut duel = fighting(Format::TwoRandom);
        while let Some((placed, _)) = duel.loans() {
            if duel.act(Host, placed).is_err() {
                break;
            }
        }
        assert_eq!(duel.moves(Host).len(), MOST_MOVES);
        duel.act(Host, Move::Leave).unwrap();
        assert_eq!(duel.view(None).phase, Phase::Over(Outcome::Left(Host)));
    }

    /// Takes a move for the duel at `at` of those a PC has played in a row,
    /// as duel_link.rs will.
    fn take(duels: &mut Vec<Duel>, at: usize, side: Side, step: Move) -> Result<(), Refused> {
        duels[at].act(side, step)?;
        if let [old, next, ..] = &mut duels[at..] {
            old.carry_leave(next);
        } else {
            let next = duels[at].rematch();
            duels.extend(next);
        }
        Ok(())
    }

    /// Two PCs with a slow line between them: moves are made on both at
    /// once, heard late, and lost when the line drops, which happens at any
    /// moment. Both must take every move the other made, and end alike,
    /// through up to two rematches.
    #[test]
    fn two_pcs_end_with_the_same_duel_whatever_order_they_hear_things_in() {
        let mut ends = [0; 4];
        let (mut rematches, mut left_asking) = (0, 0);
        for run in 0..200u64 {
            let mut dice = Stream(run);
            let format = if run % 2 == 0 { Format::TwoRandom } else { Format::OneOfThree };
            let mut pcs = [vec![new(format)], vec![new(format)]];
            // What is on its way from each side, and for which duel.
            let mut line = [VecDeque::new(), VecDeque::new()];
            let mut steps = 0;
            loop {
                steps += 1;
                assert!(steps < 100_000, "run {run}: a player waits for ever");
                let over = || pcs.iter().all(|duels| duels.last().unwrap().outcome().is_some());
                let same = || pcs[0].iter().map(|duel| &duel.moves).eq(pcs[1].iter().map(|duel| &duel.moves));
                // Some stay a while after the end, to ask for a rematch.
                if line.iter().all(VecDeque::is_empty) && same() && over() && dice.below(8) == 0 {
                    break;
                }
                let side = Side::BOTH[dice.below(2)];
                let (here, there) = (side as usize, side.other() as usize);
                match dice.below(40) {
                    // The line drops. Once back, each is sent what it hasn't got.
                    0 => {
                        for side in Side::BOTH {
                            let (from, to) = (&pcs[side as usize], &pcs[side.other() as usize]);
                            line[side as usize].clear();
                            for (at, duel) in from.iter().enumerate() {
                                let heard = to.get(at).map_or(0, |duel| duel.moves(side).len());
                                line[side as usize].extend(duel.moves(side)[heard..].iter().map(|&step| (at, step)));
                            }
                        }
                    }
                    1..=19 => {
                        if let Some((at, step)) = line[here].pop_front() {
                            take(&mut pcs[there], at, side, step)
                                .unwrap_or_else(|why| panic!("run {run}: {step:?} was refused, {why:?}"));
                        }
                    }
                    _ => {
                        let duels = &mut pcs[here];
                        let at = duels.len() - 1;
                        let step = duels[at].due(side, &SECRETS[here]).or_else(|| press(&duels[at], side, &mut dice));
                        let step = step.filter(|&step| at < 2 || step != Move::Rematch);
                        // Leaving twice is taken, and changes nothing to send.
                        let made = duels[at].moves(side).len();
                        if let Some(step) = step.filter(|&step| take(duels, at, side, step).is_ok()) {
                            if duels[at].moves(side).len() > made {
                                line[here].push_back((at, step));
                            }
                        }
                    }
                }
            }
            for (host, guest) in pcs[0].iter().zip(&pcs[1]) {
                assert_eq!((host.id(), host.view(None)), (guest.id(), guest.view(None)), "run {run}");
            }
            rematches += pcs[0].len() - 1;
            left_asking += pcs[0][..pcs[0].len() - 1].iter().filter(|duel| duel.view(None).left != [false; 2]).count();
            ends[match pcs[0].last().unwrap().view(None).phase {
                Phase::Over(Outcome::Won(_)) => 0,
                Phase::Over(Outcome::NoWinner) => 1,
                Phase::Over(Outcome::Left(_)) => 2,
                _ => 3,
            }] += 1;
        }
        assert!(ends[..3].iter().all(|&count| count > 10) && ends[3] == 0, "every way to end came up: {ends:?}");
        assert!(rematches > 10 && left_asking > 5, "{rematches} rematches, {left_asking} left after asking");
    }

    /// Something a player might press, going by what their own PC shows.
    fn press(pc: &Duel, side: Side, dice: &mut Stream) -> Option<Move> {
        let View { phase, round, again, asked, .. } = pc.view(Some(side));
        if dice.below(60) == 0 {
            return Some(Move::Leave);
        }
        match phase {
            Phase::Picking => Some(Move::Pick { round, card: dice.below(2) as u8, path: Path::Right }),
            Phase::Placing if side == Host => Some(Move::Placed { round, again }),
            // Now and then the host starts over.
            Phase::Fighting if side == Host && dice.below(8) == 0 => Some(Move::Placed { round, again: again + 1 }),
            Phase::Fighting => {
                let answer = [Answer::Won, Answer::Lost, Answer::Lost, Answer::Draw][dice.below(4)];
                Some(Move::Result { round, again, asked, answer })
            }
            Phase::Over(_) => match dice.below(8) {
                0 | 1 => Some(Move::Rematch),
                // Asks, and then won't wait for the other.
                2 if pc.moves(side).contains(&Move::Rematch) => Some(Move::Leave),
                _ => None,
            },
            _ => None,
        }
    }
}
