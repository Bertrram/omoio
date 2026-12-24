//! The Skylanders a run can draw (docs in core/runs.rs), game by game. The
//! emulators' own lists differ, and two players who type the same code must
//! draw the same team, so this list is Omoio's own.
//!
//! Left out: the Sidekicks before Trap Team, which only follow a Skylander;
//! Nintendo's two, which play on one console; Creation Crystals, which are
//! made in the game; and variants, which are the same Skylander.
//!
//! Version 1 of the codes (core/draws.rs) is drawn from this list, so once
//! Omoio 0.5.0 is out neither the list nor its order changes. A change makes
//! a version 2 beside it.

use crate::core::figures::Game;
use crate::core::imaginators;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Skylander {
    pub id: u16,
    /// As the emulators' lists name it, so a slot reads the same as the menu.
    pub name: &'static str,
}

const SPYRO: &[(u16, &str)] = &[
    (0, "Whirlwind"), (1, "Sonic Boom"), (2, "Warnado"), (3, "Lightning Rod"), (4, "Bash"), (5, "Terrafin"),
    (6, "Dino Rang"), (7, "Prism Break"), (8, "Sunburn"), (9, "Eruptor"), (10, "Ignitor"), (11, "Flameslinger"),
    (12, "Zap"), (13, "Wham Shell"), (14, "Gill Grunt"), (15, "Slam Bam"), (16, "Spyro"), (17, "Voodood"),
    (18, "Double Trouble"), (19, "Trigger Happy"), (20, "Drobot"), (21, "Drill Sergeant"), (22, "Boomer"),
    (23, "Wrecking Ball"), (24, "Camo"), (25, "Zook"), (26, "Stealth Elf"), (27, "Stump Smash"), (29, "Hex"),
    (30, "Chop Chop"), (31, "Ghost Roaster"), (32, "Cynder"),
];

const GIANTS: &[(u16, &str)] = &[
    (100, "Jet Vac"), (101, "Swarm"), (102, "Crusher"), (103, "Flashwing"), (104, "Hot Head"), (105, "Hot Dog"),
    (106, "Chill"), (107, "Thumpback"), (108, "Pop Fizz"), (109, "Ninjini"), (110, "Bouncer"), (111, "Sprocket"),
    (112, "Tree Rex"), (113, "Shroomboom"), (114, "Eye Brawl"), (115, "Fright Rider"),
];

const SWAP_FORCE: &[(u16, &str)] = &[
    (2000, "Boom Jet"), (2001, "Free Ranger"), (2002, "Rubble Rouser"), (2003, "Doom Stone"), (2004, "Blast Zone"),
    (2005, "Fire Kraken"), (2006, "Stink Bomb"), (2007, "Grilla Drilla"), (2008, "Hoot Loop"),
    (2009, "Trap Shadow"), (2010, "Magna Charge"), (2011, "Spy Rise"), (2012, "Night Shift"),
    (2013, "Rattle Shake"), (2014, "Freeze Blade"), (2015, "Wash Buckler"), (3000, "Scratch"), (3001, "Pop Thorn"),
    (3002, "Slobber Tooth"), (3003, "Scorp"), (3004, "Fryno"), (3005, "Smolderdash"), (3006, "Bumble Blast"),
    (3007, "Zoo Lou"), (3008, "Dune Bug"), (3009, "Star Strike"), (3010, "Countdown"), (3011, "Wind Up"),
    (3012, "Roller Brawl"), (3013, "Grim Creeper"), (3014, "Rip Tide"), (3015, "Punk Shock"),
];

const TRAP_TEAM: &[(u16, &str)] = &[
    (450, "Gusto"), (451, "Thunderbolt"), (452, "Fling Kong"), (453, "Blades"), (454, "Wallop"), (455, "Head Rush"),
    (456, "Fist Bump"), (457, "Rocky Roll"), (458, "Wildfire"), (459, "Ka Boom"), (460, "Trail Blazer"),
    (461, "Torch"), (462, "Snap Shot"), (463, "Lob Star"), (464, "Flip Wreck"), (465, "Echo"), (466, "Blastermind"),
    (467, "Enigma"), (468, "Deja Vu"), (469, "Cobra Candabra"), (470, "Jawbreaker"), (471, "Gearshift"),
    (472, "Chopper"), (473, "Tread Head"), (474, "Bushwack"), (475, "Tuff Luck"), (476, "Food Fight"),
    (477, "High Five"), (478, "Krypt King"), (479, "Short Cut"), (480, "Bat Spin"), (481, "Funny Bone"),
    (482, "Knight Light"), (483, "Spotlight"), (484, "Knight Mare"), (485, "Blackout"), (502, "Bop"), (503, "Spry"),
    (504, "Hijinx"), (505, "Terrabite"), (506, "Breeze"), (507, "Weeruptor"), (508, "Pet Vac"), (509, "Small Fry"),
    (510, "Drobit"), (514, "Gill Runt"), (519, "Trigger Snappy"), (526, "Whisper Elf"), (540, "Barkley"),
    (541, "Thumpling"), (542, "Mini-Jini"), (543, "Eye Small"),
];

const SUPER_CHARGERS: &[(u16, &str)] = &[
    (3400, "Fiesta"), (3401, "High Volt"), (3402, "Splat"), (3406, "Stormblade"), (3411, "Smash Hit"),
    (3412, "Spitfire"), (3413, "Hurricane Jet Vac"), (3414, "Double Dare Trigger Happy"),
    (3415, "Super Shot Stealth Elf"), (3416, "Shark Shooter Terrafin"), (3417, "Bone Bash Roller Brawl"),
    (3420, "Big Bubble Pop Fizz"), (3421, "Lava Lance Eruptor"), (3422, "Deep Dive Gill Grunt"),
    (3425, "Dive-Clops"), (3426, "Astroblast"), (3427, "Nightfall"), (3428, "Thrillipede"),
];

/// The rereleases with an id of their own, and the Skylander each is: the
/// first game's Legendaries and Dark Spyro, and SuperChargers' new forms.
const SAME: [(u16, u16); 13] = [
    (28, 16), (404, 4), (416, 16), (419, 19), (430, 30),
    (3413, 100), (3414, 19), (3415, 26), (3416, 5), (3417, 3012), (3420, 108), (3421, 9), (3422, 14),
];

/// Every Skylander that can be drawn in `game`, by id. From SuperChargers on
/// one that came back is there in its new form only, which drives a vehicle.
pub fn pool(game: Game) -> Vec<Skylander> {
    let lists = [
        (Game::Spyro, SPYRO),
        (Game::Giants, GIANTS),
        (Game::SwapForce, SWAP_FORCE),
        (Game::TrapTeam, TRAP_TEAM),
        (Game::SuperChargers, SUPER_CHARGERS),
    ];
    let mut pool: Vec<Skylander> = lists
        .iter()
        .filter(|(from, _)| *from <= game)
        .flat_map(|(_, list)| list.iter().map(|&(id, name)| Skylander { id, name }))
        .filter(|one| game < Game::SuperChargers || !SAME.iter().any(|&(new, old)| new >= 3400 && old == one.id))
        .collect();
    if game == Game::Imaginators {
        pool.extend(imaginators::SENSEIS.iter().map(|sensei| Skylander { id: sensei.id, name: sensei.name }));
    }
    pool.sort_by_key(|one| one.id);
    pool
}

/// The number all of a Skylander's versions share, its first one's id, so a
/// Legendary or a rerelease is locked with the rest of them.
pub fn family(id: u16) -> u16 {
    SAME.iter().find(|&&(new, _)| new == id).map_or(id, |&(_, old)| old)
}

/// Every id one Skylander goes by, itself first.
pub fn versions(id: u16) -> Vec<u16> {
    let first = family(id);
    let others = SAME.iter().filter(|&&(_, old)| old == first).map(|&(new, _)| new);
    std::iter::once(id).chain(std::iter::once(first).chain(others).filter(|&other| other != id)).collect()
}

/// What one none of the lists has is called.
pub const NOBODY: &str = "Skylander";

/// A Skylander's name by id, a swapper's bottom half by its character's.
pub fn name(id: u16) -> &'static str {
    let id = if (1000..1016).contains(&id) { id + 1000 } else { id };
    [SPYRO, GIANTS, SWAP_FORCE, TRAP_TEAM, SUPER_CHARGERS]
        .into_iter()
        .flatten()
        .find(|&&(known, _)| known == id)
        .map(|&(_, name)| name)
        .or_else(|| imaginators::sensei(id).map(|sensei| sensei.name))
        .unwrap_or(NOBODY)
}

/// The name of a swapper made of two: the first word of its top and the last
/// of its bottom, such as Blast Buckler.
pub fn mixed_name(top: u16, bottom: u16) -> String {
    let first = name(top).split(' ').next().unwrap_or_default();
    let last = name(bottom).rsplit(' ').next().unwrap_or_default();
    format!("{first} {last}")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::figures::{class, element, half, kind, reads, Class, Half, Kind};
    use crate::core::vehicles::NINTENDO_ONLY;

    const GAMES: [Game; 6] =
        [Game::Spyro, Game::Giants, Game::SwapForce, Game::TrapTeam, Game::SuperChargers, Game::Imaginators];

    #[test]
    fn everyone_drawn_is_a_skylander_their_game_reads() {
        for game in GAMES {
            let pool = pool(game);
            for one in &pool {
                assert!(element(one.id).is_some(), "{}", one.name);
                assert_eq!(kind(one.id), Kind::Character, "{}", one.name);
                assert!(reads(game, one.id, 0), "{} in {game:?}", one.name);
                assert_ne!(half(one.id), Some(Half::Bottom));
                assert!(!NINTENDO_ONLY.contains(&one.id));
                assert!(game >= Game::TrapTeam || class(one.id) != Some(Class::Mini), "{} only follows", one.name);
                assert_eq!(name(one.id), one.name);
            }
            let mut families: Vec<u16> = pool.iter().map(|one| family(one.id)).collect();
            families.sort_unstable();
            families.dedup();
            assert_eq!(families.len(), pool.len(), "a Skylander twice in {game:?}");
        }
    }

    #[test]
    fn a_rerelease_is_the_skylander_it_was() {
        for (new, old) in SAME {
            assert_eq!(family(new), old);
            assert_eq!(element(new), element(old));
            let old_name = name(old);
            assert!(new < 3400 || name(new).ends_with(old_name), "{} is {old_name}", name(new));
        }
        assert_eq!(family(16), 16);
        assert_eq!(versions(404), [404, 4]);
        assert_eq!(versions(16), [16, 28, 416]);
    }

    #[test]
    fn a_mixed_swapper_takes_a_word_from_each() {
        assert_eq!(mixed_name(2004, 1015), "Blast Buckler");
        assert_eq!(mixed_name(2015, 1015), "Wash Buckler");
    }
}
