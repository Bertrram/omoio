//! What a run draws, and the code that lets a friend draw the same. All of
//! it follows from one number, the seed, so the same code gives the same
//! Skylanders in the same order on every computer. draw_vectors.json holds
//! what it must give, made by a separate program.

use crate::core::figure_data::crc16;
use crate::core::figures::{element, half, Element, Game, Half};
use crate::core::roster;
use crate::core::runs::{Falls, Mode, Players, Setup};
use serde::{Deserialize, Serialize};

/// The numbers a draw is made from: splitmix64, started from the seed and
/// what is drawn with it, so one draw never shifts another.
pub struct Stream(u64);

#[derive(Clone, Copy)]
pub enum Part {
    Order = 1,
    Bottoms = 2,
    Element = 3,
    DailyRule = 4,
    Luck = 5,
}

impl Stream {
    pub fn new(seed: u32, part: Part) -> Self {
        Self(u64::from(seed) << 8 | part as u64)
    }

    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    /// A number from 0 up to but not `n`.
    pub fn below(&mut self, n: usize) -> usize {
        ((u128::from(self.next()) * n as u128) >> 64) as usize
    }
}

/// Each of `items` once, though a player may have saved the same one twice.
fn shuffled(seed: u32, part: Part, mut items: Vec<u16>) -> Vec<u16> {
    items.sort_unstable();
    items.dedup();
    let mut stream = Stream::new(seed, part);
    for last in (1..items.len()).rev() {
        items.swap(last, stream.below(last + 1));
    }
    items
}

/// One Skylander drawn, a swapper with the bottom half it got.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Drawn {
    pub id: u16,
    pub bottom: Option<u16>,
}

/// `pool` in the order it is drawn: no element comes twice until every one
/// has been. A swapper takes the next of the shuffled `bottoms`, and one
/// left without is not drawn.
pub fn drawn_from(seed: u32, pool: Vec<u16>, bottoms: Vec<u16>) -> Vec<Drawn> {
    let mut left = shuffled(seed, Part::Order, pool);
    let mut bottoms = shuffled(seed, Part::Bottoms, bottoms).into_iter();
    let mut drawn = Vec::with_capacity(left.len());
    let mut used: Vec<Option<Element>> = Vec::new();
    while !left.is_empty() {
        let Some(next) = left.iter().position(|&id| !used.contains(&element(id))) else {
            used.clear();
            continue;
        };
        let id = left.remove(next);
        used.push(element(id));
        if half(id) != Some(Half::Top) {
            drawn.push(Drawn { id, bottom: None });
        } else if let Some(bottom) = bottoms.next() {
            drawn.push(Drawn { id, bottom: Some(bottom) });
        }
    }
    drawn
}

/// Everyone in `game`, or everyone of one element, in the order drawn.
pub fn drawn(seed: u32, game: Game, only: Option<Element>) -> Vec<Drawn> {
    let fits = |id: &u16| only.is_none_or(|only| element(*id) == Some(only));
    let pool = roster::pool(game).into_iter().map(|one| one.id).filter(fits).collect();
    drawn_from(seed, pool, (1000..1016).filter(fits).collect())
}

/// The elements in the order the menu has them, which is also how a code
/// numbers them, from 1. Kaos is left out, being alone in his.
pub const ELEMENTS: [Element; 10] = [
    Element::Air,
    Element::Earth,
    Element::Fire,
    Element::Water,
    Element::Life,
    Element::Undead,
    Element::Magic,
    Element::Tech,
    Element::Light,
    Element::Dark,
];

/// The elements with a Skylander in `game`: Light and Dark came with Trap
/// Team.
pub fn elements(game: Game) -> &'static [Element] {
    if game >= Game::TrapTeam { &ELEMENTS } else { &ELEMENTS[..8] }
}

pub fn drawn_element(seed: u32, game: Game) -> Element {
    let elements = elements(game);
    elements[Stream::new(seed, Part::Element).below(elements.len())]
}

/// What the day asks for besides its three Skylanders. Omoio holds every
/// one of them, so none is a promise the player has to keep.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DailyRule {
    InOrder,
    NoGoingBack,
    Blind,
    TakeTurns,
    SecondChance,
    HalfHour,
}

/// The three of a day, counted from 1 January 1970, and its rule. Drawn from
/// Spyro's Adventure, whose Skylanders every game reads.
pub fn daily(day: u32) -> (Vec<Drawn>, DailyRule) {
    use DailyRule::*;
    let rules = [InOrder, NoGoingBack, Blind, TakeTurns, SecondChance, HalfHour];
    let mut three = drawn(day, Game::Spyro, None);
    three.truncate(3);
    (three, rules[Stream::new(day, Part::DailyRule).below(rules.len())])
}

/// How many seeds there are: what a code has room for.
pub const SEEDS: u32 = 1 << 19;

const VERSION: u64 = 1;
const GAMES: [Game; 6] =
    [Game::Spyro, Game::Giants, Game::SwapForce, Game::TrapTeam, Game::SuperChargers, Game::Imaginators];
const TEAMS: [u8; 3] = [1, 3, 6];
const FALLS: [Falls; 3] = [Falls::Out, Falls::Rests, Falls::Nothing];
const MINUTES: [Option<u8>; 4] = [None, Some(3), Some(5), Some(10)];
const PLAYERS: [Players; 3] = [Players::One, Players::OneTeam, Players::TeamEach];
/// Without I, L, O and U, which are read as digits or misheard.
const LETTERS: &[u8; 32] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";

fn place<T: PartialEq>(list: &[T], one: &T) -> u64 {
    list.iter().position(|each| each == one).unwrap_or(0) as u64
}

fn check(value: u64) -> u64 {
    u64::from(crc16(&value.to_be_bytes()[3..]) & 31)
}

/// The code of a run, such as `562-001-6JP`. The daily three has none, being
/// the same for everyone already.
pub fn code(setup: &Setup) -> Option<String> {
    let mode = match setup.mode {
        Mode::Unboxing => 1,
        Mode::LastStanding => 2,
        Mode::Surprise => 3,
        Mode::OneElement => 4,
        Mode::Daily => return None,
    };
    let mut value = VERSION;
    for (part, bits) in [
        (mode, 3),
        (place(&GAMES, &setup.game), 3),
        (setup.element.map_or(0, |one| 1 + place(&ELEMENTS, &one)), 4),
        (place(&TEAMS, &setup.team), 2),
        (place(&FALLS, &setup.falls), 2),
        (place(&MINUTES, &setup.minutes), 2),
        (place(&PLAYERS, &setup.players), 2),
        (u64::from(setup.seed), 19),
    ] {
        value = value << bits | part;
    }
    value = value << 5 | check(value);
    let letters: String = (0..9).rev().map(|at| char::from(LETTERS[(value >> (5 * at) & 31) as usize])).collect();
    Some(format!("{}-{}-{}", &letters[..3], &letters[3..6], &letters[6..]))
}

#[derive(Debug, PartialEq, Eq)]
pub enum BadCode {
    Wrong,
    /// Made by a later Omoio.
    Newer,
}

impl BadCode {
    pub fn words(&self) -> &'static str {
        match self {
            Self::Wrong => "That code isn't right. Check it once more.",
            Self::Newer => "That code was made by a newer Omoio. Update Omoio to play it.",
        }
    }
}

/// What a code stands for. Small letters and dashes don't matter, and the
/// letters left out of the codes are taken for the digits they look like.
pub fn read_code(text: &str) -> Result<Setup, BadCode> {
    let mut value: u64 = 0;
    let mut letters = 0;
    for letter in text.chars().filter(|c| !c.is_whitespace() && *c != '-') {
        let letter = match letter.to_ascii_uppercase() {
            'I' | 'L' => '1',
            'O' => '0',
            other => other,
        };
        let at = LETTERS.iter().position(|&known| char::from(known) == letter).ok_or(BadCode::Wrong)?;
        letters += 1;
        if letters > 9 {
            return Err(BadCode::Wrong);
        }
        value = value << 5 | at as u64;
    }
    if letters != 9 || check(value >> 5) != value & 31 {
        return Err(BadCode::Wrong);
    }
    let mut rest = value >> 5;
    let mut take = |bits: u32| {
        let part = (rest & ((1 << bits) - 1)) as usize;
        rest >>= bits;
        part
    };
    let (seed, players, minutes, falls, team, element, game, mode) =
        (take(19), take(2), take(2), take(2), take(2), take(4), take(3), take(3));
    if take(3) as u64 != VERSION {
        return Err(BadCode::Newer);
    }
    let read = || {
        Some(Setup {
            mode: *[Mode::Unboxing, Mode::LastStanding, Mode::Surprise, Mode::OneElement].get(mode.checked_sub(1)?)?,
            game: *GAMES.get(game)?,
            element: if element == 0 { None } else { Some(*ELEMENTS.get(element - 1)?) },
            team: *TEAMS.get(team)?,
            falls: *FALLS.get(falls)?,
            minutes: *MINUTES.get(minutes)?,
            players: *PLAYERS.get(players)?,
            seed: seed as u32,
        })
    };
    // A code Omoio wouldn't have written isn't one, whatever its check says.
    read()
        .filter(|setup| setup.tidy() == *setup)
        .filter(|setup| setup.mode != Mode::OneElement || setup.element.is_some_and(|one| elements(setup.game).contains(&one)))
        .ok_or(BadCode::Wrong)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Value;
    use std::collections::HashSet;

    fn vectors() -> Value {
        serde_json::from_str(include_str!("draw_vectors.json")).unwrap()
    }

    fn game(name: &Value) -> Game {
        *GAMES.iter().find(|game| serde_json::to_value(game).unwrap() == *name).unwrap()
    }

    #[test]
    fn the_same_seed_draws_the_same_as_the_vectors_say() {
        let vectors = vectors();
        for (name, size) in vectors["pool_sizes"].as_object().unwrap() {
            assert_eq!(drawn(7, game(&Value::from(name.as_str())), None).len() as u64, size.as_u64().unwrap(), "{name}");
        }
        for row in vectors["drawn"].as_array().unwrap() {
            let only = row.get("element").map(|one| serde_json::from_value(one.clone()).unwrap());
            let drawn = drawn(row["seed"].as_u64().unwrap() as u32, game(&row["game"]), only);
            let first = row["first"].as_array().unwrap();
            for (one, wanted) in drawn.iter().zip(first) {
                assert_eq!(serde_json::json!([one.id, one.bottom]), *wanted, "{row}");
            }
            assert!(only.is_none() || drawn.len() == first.len());
        }
        for row in vectors["daily"].as_array().unwrap() {
            let (three, rule) = daily(row["day"].as_u64().unwrap() as u32);
            assert_eq!(serde_json::json!(three.iter().map(|one| one.id).collect::<Vec<_>>()), row["three"]);
            assert_eq!(rule as u64, row["rule"].as_u64().unwrap());
        }
    }

    #[test]
    fn a_code_says_what_the_vectors_say_and_reads_back() {
        for row in vectors()["codes"].as_array().unwrap() {
            let text = row["code"].as_str().unwrap();
            let setup = read_code(text).unwrap();
            assert_eq!(code(&setup).unwrap(), text);
            assert_eq!(u64::from(setup.seed), row["seed"].as_u64().unwrap());
            assert_eq!(place(&GAMES, &setup.game), row["game"].as_u64().unwrap());
            assert_eq!(place(&PLAYERS, &setup.players), row["players"].as_u64().unwrap());
            assert_eq!(place(&MINUTES, &setup.minutes), row["minutes"].as_u64().unwrap());
        }
    }

    /// Every run there is to set up, with a seed of its own each.
    fn setups() -> Vec<Setup> {
        let mut setups = Vec::new();
        let mut seed = 0u32;
        for mode in [Mode::Unboxing, Mode::LastStanding, Mode::Surprise, Mode::OneElement] {
            for game in GAMES {
                for team in TEAMS {
                    for falls in FALLS {
                        for minutes in MINUTES {
                            for players in PLAYERS {
                                for only in elements(game) {
                                    seed = (seed + 7919) % SEEDS;
                                    let element = Some(*only);
                                    setups.push(Setup { mode, game, element, team, falls, minutes, players, seed }.tidy());
                                }
                            }
                        }
                    }
                }
            }
        }
        setups
    }

    #[test]
    fn every_code_reads_back_however_it_is_typed() {
        for setup in setups() {
            let text = code(&setup).unwrap();
            assert_eq!(read_code(&text), Ok(setup.clone()), "{text}");
            let typed = text.to_lowercase().replace('-', " ").replace('0', "o").replace('1', "l");
            assert_eq!(read_code(&typed), Ok(setup), "{typed}");
        }
    }

    #[test]
    fn a_wrong_letter_is_nearly_always_caught() {
        let (mut tried, mut let_through) = (0, 0);
        for setup in setups().iter().step_by(37) {
            let text = code(setup).unwrap().replace('-', "");
            for at in 0..text.len() {
                for &letter in LETTERS {
                    if text.as_bytes()[at] == letter {
                        continue;
                    }
                    let mut wrong = text.clone().into_bytes();
                    wrong[at] = letter;
                    tried += 1;
                    let_through += usize::from(read_code(std::str::from_utf8(&wrong).unwrap()).is_ok());
                }
            }
        }
        assert!(let_through * 20 < tried, "{let_through} of {tried}");
        for text in ["", "562-001-6J", "562-001-6JPP", "562-001-6J!", "Ærøskøbing"] {
            assert_eq!(read_code(text), Err(BadCode::Wrong), "{text}");
        }
    }

    #[test]
    fn a_code_from_a_later_version_says_so() {
        let value = 2u64 << 37;
        let value = value << 5 | check(value);
        let text: String = (0..9).rev().map(|at| char::from(LETTERS[(value >> (5 * at) & 31) as usize])).collect();
        assert_eq!(read_code(&text), Err(BadCode::Newer));
    }

    #[test]
    fn six_drawn_are_of_six_elements_and_nobody_comes_twice() {
        for seed in 0..2000 {
            let drawn = drawn(seed, Game::TrapTeam, None);
            let elements: HashSet<String> = drawn[..6].iter().map(|one| format!("{:?}", element(one.id))).collect();
            assert_eq!(elements.len(), 6, "seed {seed}");
            let who: HashSet<u16> = drawn.iter().map(|one| roster::family(one.id)).collect();
            assert_eq!(who.len(), drawn.len(), "seed {seed}");
        }
    }

    #[test]
    fn a_swapper_without_a_bottom_left_is_not_drawn() {
        let drawn = drawn_from(3, vec![16, 2000, 2001], vec![1015]);
        assert_eq!(drawn.iter().filter(|one| one.bottom == Some(1015)).count(), 1);
        assert_eq!(drawn.len(), 2);
    }
}
