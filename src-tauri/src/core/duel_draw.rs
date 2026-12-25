//! The roll of a duel: which Skylanders each player gets. Both PCs draw for
//! themselves and get the same, and neither player can steer it. Each PC
//! first sends a commitment, a SHA-256 over a secret number and the element
//! its player bans, and only once both are in does it send the two
//! themselves. The seed is made from both numbers, and a number changed on
//! the way no longer fits its commitment.

use super::figures::{self, Class, Element, Game};
use super::vehicles::{self, Vehicle, VEHICLES};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

/// Raised when a duel would be drawn or played another way, so two versions
/// of Omoio never draw differently without noticing: the commitments of one
/// don't fit in the other.
pub const RULES: u16 = 1;

/// Matches in a duel at most. Whoever wins two first has won it.
const BEST_OF: u8 = 3;

/// Host is player 1, whose PC runs the game. Guest is player 2.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    Host,
    Guest,
}

impl Side {
    pub const BOTH: [Side; 2] = [Side::Host, Side::Guest];

    pub fn other(self) -> Side {
        match self {
            Side::Host => Side::Guest,
            Side::Guest => Side::Host,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Format {
    /// Two each. The player chooses who opens, the other fights the second
    /// match, and either may fight a third.
    TwoRandom,
    /// Three new ones each before every match, to pick one from.
    OneOfThree,
}

/// What the two agree on before the roll.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Terms {
    game: Game,
    format: Format,
}

impl Terms {
    /// `None` for Trap Team, the one game where two players can't meet: the
    /// first without the Battle Mode the three before it have (the Skylanders
    /// wiki's page on it, and Kotaku's review names Story, Arena and Kaos
    /// modes only, read 24 December 2026).
    pub fn new(game: Game, format: Format) -> Option<Terms> {
        (game != Game::TrapTeam).then_some(Terms { game, format })
    }

    pub fn game(&self) -> Game {
        self.game
    }

    pub fn format(&self) -> Format {
        self.format
    }

    fn digest(&self) -> [u8; 32] {
        Sha256::new()
            .chain_update(b"omoio-duel-terms-1")
            .chain_update(RULES.to_le_bytes())
            .chain_update([self.game as u8, self.format as u8, BEST_OF])
            .finalize()
            .into()
    }
}

/// The elements a player may ban, in the order the portal menu lists them.
const BANNABLE: [Element; 8] = [
    Element::Air,
    Element::Earth,
    Element::Fire,
    Element::Water,
    Element::Life,
    Element::Undead,
    Element::Magic,
    Element::Tech,
];

/// What a player keeps to themselves until both have committed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Secret {
    /// 0 for none, else 1 to 8, an element by its place in the menu.
    pub ban: u8,
    /// From the system's random numbers, new for every duel.
    pub number: [u8; 32],
}

impl Secret {
    pub fn banned(&self) -> Option<Element> {
        BANNABLE.get(usize::from(self.ban).checked_sub(1)?).copied()
    }
}

pub(super) fn commitment(id: &[u8; 16], side: Side, terms: &Terms, secret: &Secret) -> [u8; 32] {
    Sha256::new()
        .chain_update(b"omoio-duel-commit-1")
        .chain_update(id)
        .chain_update([side as u8])
        .chain_update(terms.digest())
        .chain_update([secret.ban])
        .chain_update(secret.number)
        .finalize()
        .into()
}

pub(super) fn seed(id: &[u8; 16], terms: &Terms, [host, guest]: [&Secret; 2]) -> [u8; 32] {
    Sha256::new()
        .chain_update(b"omoio-duel-seed-1")
        .chain_update(id)
        .chain_update(terms.digest())
        .chain_update([host.ban, guest.ban])
        .chain_update(host.number)
        .chain_update(guest.number)
        .finalize()
        .into()
}

/// Every Skylander a duel in `game` may draw, by id: the ones that came out
/// up to that game, once each. Variants and new poses are left out, so one
/// player never gets a Wow Pow the other can't, and a swapper is its top,
/// lent with its own bottom. A race has no swappers, whose halves would take
/// a place each beside the vehicle, and nobody newer: a SuperCharger's
/// own vehicle goes SuperCharged, and the two share one.
pub(super) fn pool(game: Game) -> Vec<u16> {
    // 28 is Dark Spyro, a variant with an id of its own.
    let mut ids: Vec<u16> = (0..=32).filter(|&id| id != 28).collect();
    if game >= Game::Giants {
        ids.extend(100..=115);
    }
    if game == Game::SwapForce {
        ids.extend(2000..=2015);
    }
    if game >= Game::SwapForce {
        ids.extend(3000..=3015);
    }
    ids
}

/// SuperChargers and Imaginators have no Battle Mode, and both have races for
/// two on a split screen (SuperChargers' manual, page 13, and Activision's
/// "Skylanders Imaginators Racing FAQ", read 24 December 2026).
///
/// The vehicle both players race match `round` in, or `None` where none is
/// lent. In the story of SuperChargers they share one. The sources disagree
/// on whether a race there does too: Co-Optimus' review has two Skylanders
/// and one vehicle, Gaming Trend's has each player put on a vehicle of their
/// own. A real race has to settle it before the game goes into `DUELS`. Each
/// match has another one. Nintendo's own are left out.
///
/// Imaginators gives a vehicle to whoever is choosing as it is put on, so one
/// of a pair would go to player 1 twice. It has plain ones of its own, the
/// same for both, and they race in those (seen 25 December 2026).
pub(super) fn vehicle(terms: &Terms, seed: &[u8; 32], round: u8) -> Option<&'static Vehicle> {
    if terms.game != Game::SuperChargers {
        return None;
    }
    let mut left: Vec<&Vehicle> = VEHICLES.iter().filter(|vehicle| !vehicles::nintendo_only(vehicle.id)).collect();
    // Other bytes of the seed than the hands are drawn from.
    let mut stream = Stream(u64::from_le_bytes(seed[8..16].try_into().expect("8 bytes")));
    (0..round).map(|_| left.remove(stream.below(left.len()))).last()
}

/// SplitMix64, whose numbers are the same on every PC and in every version.
pub(super) struct Stream(pub(super) u64);

impl Stream {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    /// A number from 0 up to `end`, `end` left out.
    pub(super) fn below(&mut self, end: usize) -> usize {
        ((u128::from(self.next()) * end as u128) >> 64) as usize
    }
}

/// What each side is dealt, the host's first: one hand for the whole duel, or
/// one for each match. Nobody is dealt twice in a duel, and a Giant only ever
/// meets Giants, so in Giants they come up a little less in later hands of
/// three, for both players alike: one such hand leaves too few for another.
pub(super) fn hands(terms: &Terms, secrets: [&Secret; 2], seed: &[u8; 32]) -> Vec<[Vec<u16>; 2]> {
    let bans = secrets.map(Secret::banned);
    let mut left: Vec<u16> =
        pool(terms.game).into_iter().filter(|&id| !bans.contains(&figures::element(id))).collect();
    let mut stream = Stream(u64::from_le_bytes(seed[..8].try_into().expect("8 bytes")));
    let (hands, each) = match terms.format {
        Format::TwoRandom => (1, 2),
        Format::OneOfThree => (BEST_OF, 3),
    };
    (0..hands)
        .map(|_| {
            let is_giant = |id: &u16| figures::class(*id) == Some(Class::Giant);
            let giants = left.iter().filter(|id| is_giant(id)).count();
            let of_giants = giants >= 2 * each && stream.below(left.len()) < giants;
            let mut from: Vec<u16> = left.iter().copied().filter(|id| is_giant(id) == of_giants).collect();
            let mut hand = [Vec::new(), Vec::new()];
            for card in 0..2 * each {
                hand[card % 2].push(from.remove(stream.below(from.len())));
            }
            left.retain(|id| !hand.iter().flatten().any(|dealt| dealt == id));
            hand
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::{BTreeMap, BTreeSet};

    const ID: [u8; 16] = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15];

    fn hex(bytes: &[u8]) -> String {
        bytes.iter().map(|byte| format!("{byte:02x}")).collect()
    }

    fn secrets(host_ban: u8, guest_ban: u8) -> [Secret; 2] {
        [Secret { ban: host_ban, number: [0x11; 32] }, Secret { ban: guest_ban, number: [0x22; 32] }]
    }

    struct Row {
        terms: (Game, Format),
        bans: (u8, u8),
        host: &'static str,
        guest: &'static str,
        seed: &'static str,
        hands: Vec<[Vec<u16>; 2]>,
    }

    /// Made by a separate program in Python (22 December 2026).
    #[test]
    fn the_roll_is_the_reference_one() {
        let rows = [
            Row {
                terms: (Game::Giants, Format::TwoRandom),
                bans: (3, 4),
                host: "a1916a096595ea2824065b47071a268bbc4458214cb8bf7fd89c263f9053ab76",
                guest: "cfa7e50af76672d3a1d56bb36228a1a6008531ece734224e8ff060b4fa74fd0e",
                seed: "ef825a144a9fb7bc4178b756611b823fb117ec1d8c4c7694cbac4425e4892480",
                hands: vec![[vec![19, 6], vec![115, 23]]],
            },
            Row {
                terms: (Game::Giants, Format::OneOfThree),
                bans: (0, 0),
                host: "bc721d30d75a0624b1829b03dee58c8ff8771e6345d03019cf836025555a87a7",
                guest: "41a3641934096b7f2b2b56b6f1dd2be7f22a39dd75e8ba86ac106eb6fdcae594",
                seed: "ef9a6d28cb1d073e1cc0d19b0586e5d182b64c6d239108876d6bf7cf6d0e3b36",
                hands: vec![
                    [vec![9, 32, 21], vec![26, 111, 29]],
                    [vec![13, 20, 14], vec![115, 15, 105]],
                    [vec![109, 101, 112], vec![104, 107, 114]],
                ],
            },
            Row {
                terms: (Game::SwapForce, Format::OneOfThree),
                bans: (3, 3),
                host: "e59d916abd0b0ae99bc0d7bfc5061b74a45f98e84ad57c95ba06cfa8d863e525",
                guest: "4b19e0e67d4efb9d9fa48017324d0790cfa53573fd3a92cd9028bc0757d20942",
                seed: "b0517314a8e5a0f590fe92b4d91558be01265acab6ea9ff01e27e94f8102cd69",
                hands: vec![
                    [vec![13, 23, 3015], vec![19, 2011, 2002]],
                    [vec![2009, 31, 3006], vec![6, 2014, 2007]],
                    [vec![3010, 24, 3007], vec![3009, 3011, 3012]],
                ],
            },
            Row {
                terms: (Game::Spyro, Format::TwoRandom),
                bans: (0, 7),
                host: "40a33de079353271498912649525577461ab3ab9855921e1d827faac95c7718d",
                guest: "bb64477d1704212b6ec31f47a1f40326f8b8c293ace25062473fc4100232681b",
                seed: "e21da5771827d9a982731dd70f4b364105815482fd88b64eac03e4262a3a64bc",
                hands: vec![[vec![5, 26], vec![7, 27]]],
            },
        ];
        for row in rows {
            let terms = Terms::new(row.terms.0, row.terms.1).unwrap();
            let [host, guest] = secrets(row.bans.0, row.bans.1);
            assert_eq!(hex(&commitment(&ID, Side::Host, &terms, &host)), row.host);
            assert_eq!(hex(&commitment(&ID, Side::Guest, &terms, &guest)), row.guest);
            let seed = seed(&ID, &terms, [&host, &guest]);
            assert_eq!(hex(&seed), row.seed);
            assert_eq!(hands(&terms, [&host, &guest], &seed), row.hands);
        }
    }

    #[test]
    fn a_commitment_fits_nothing_but_what_it_was_made_from() {
        let terms = Terms::new(Game::Giants, Format::TwoRandom).unwrap();
        let [secret, _] = secrets(3, 0);
        let made = commitment(&ID, Side::Host, &terms, &secret);
        let mut other_id = ID;
        other_id[0] ^= 1;
        let mut other_number = secret;
        other_number.number[31] ^= 1;
        let others = [
            commitment(&other_id, Side::Host, &terms, &secret),
            commitment(&ID, Side::Guest, &terms, &secret),
            commitment(&ID, Side::Host, &Terms::new(Game::Giants, Format::OneOfThree).unwrap(), &secret),
            commitment(&ID, Side::Host, &Terms::new(Game::Spyro, Format::TwoRandom).unwrap(), &secret),
            commitment(&ID, Side::Host, &terms, &Secret { ban: 4, ..secret }),
            commitment(&ID, Side::Host, &terms, &other_number),
        ];
        assert!(!others.contains(&made));
    }

    #[test]
    fn every_race_in_superchargers_has_another_vehicle_and_no_other_game_has_one() {
        let mut seen = BTreeSet::new();
        for game in [Game::Spyro, Game::Giants, Game::SwapForce, Game::SuperChargers, Game::Imaginators] {
            let terms = Terms::new(game, Format::TwoRandom).unwrap();
            for n in 0..300u32 {
                let seed: [u8; 32] = Sha256::digest(n.to_le_bytes()).into();
                let drawn: BTreeSet<u16> = (1..=BEST_OF).filter_map(|round| vehicle(&terms, &seed, round)).map(|one| one.id).collect();
                assert_eq!(drawn.len(), if game == Game::SuperChargers { 3 } else { 0 }, "{game:?}");
                seen.extend(drawn);
            }
        }
        assert_eq!(seen.len(), 18, "all but Nintendo's two");
    }

    #[test]
    fn only_trap_team_has_no_duels() {
        assert_eq!(Terms::new(Game::TrapTeam, Format::TwoRandom), None);
        assert_eq!([Game::SuperChargers, Game::Imaginators].map(|game| pool(game).len()), [64, 64]);
        assert_eq!([Game::Spyro, Game::Giants, Game::SwapForce].map(|game| pool(game).len()), [32, 48, 80]);
        for id in pool(Game::SwapForce) {
            assert!(figures::element(id).is_some_and(|element| BANNABLE.contains(&element)), "{id}");
        }
    }

    #[test]
    fn every_roll_is_fair() {
        for game in [Game::Spyro, Game::Giants, Game::SwapForce, Game::SuperChargers, Game::Imaginators] {
            for format in [Format::TwoRandom, Format::OneOfThree] {
                let terms = Terms::new(game, format).unwrap();
                let mut dealt: BTreeMap<u16, [u32; 2]> = BTreeMap::new();
                for n in 0..3_000u32 {
                    let [host, guest] = secrets((n % 9) as u8, (n / 9 % 9) as u8);
                    let seed: [u8; 32] = Sha256::digest(n.to_le_bytes()).into();
                    let hands = hands(&terms, [&host, &guest], &seed);
                    let mut seen = BTreeSet::new();
                    for hand in &hands {
                        let giants = hand.iter().flatten().filter(|&&id| figures::class(id) == Some(Class::Giant)).count();
                        assert!(giants == 0 || giants == hand.iter().flatten().count(), "a Giant meets Giants");
                        assert_eq!(hand[0].len(), hand[1].len());
                        for (side, cards) in hand.iter().enumerate() {
                            for &id in cards {
                                assert!(seen.insert(id), "nobody twice");
                                let element = figures::element(id);
                                assert!(element != host.banned() && element != guest.banned());
                                dealt.entry(id).or_default()[side] += 1;
                            }
                        }
                    }
                }
                assert_eq!(dealt.len(), pool(game).len(), "everyone is drawn some time");
                if format == Format::OneOfThree {
                    for (id, [host, guest]) in dealt {
                        let skew = f64::from(host.abs_diff(guest)) / f64::from(host + guest);
                        assert!(skew < 0.15, "{id} goes to one side more: {host} and {guest}");
                    }
                }
            }
        }
    }
}
