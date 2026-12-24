//! Special editions of the Skylanders figures: the holiday ones, the
//! Legendary ones, the alternate looks, and the chase variants, which are an
//! ordinary Skylander in gold, glitter, glow in the dark or clear plastic.
//!
//! Most have a look of their own in the games, and Cemu's and RPCS3's lists
//! have those. The chase variants and a few others are in neither list
//! (Cemu 5b8d5133, RPCS3 as of 22 December 2026), so players missed them.
//! Every number here is in two places: Texthead1's Skylander-IDs, made from
//! real figures (README, f093cbc6, 11 December 2026), and either Dolphin's
//! list (Skylander.cpp, fd7d53a7) or the games' own toy data, as
//! omoio-portraits reads it. Read 22 December 2026.
//!
//! Left out: figures whose chip is the ordinary one's, such as the gold and
//! silver ones of Spyro's Adventure and the Easter traps, since there is
//! nothing else to load, and numbers the sources disagree on, mark
//! unreleased or aren't sure of.

use crate::core::figures::{kind, Character, Game, Kind};
use crate::core::imaginators;
use serde::Serialize;

/// Why a figure is special, in the order the menu groups them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Edition {
    Christmas,
    Halloween,
    Easter,
    Valentines,
    Birthday,
    Legendary,
    /// Another look, in the figure and in the game.
    Alternate,
    /// Another plastic or paint, with the ordinary look in the game.
    Chase,
}

/// The editions neither Cemu's list nor RPCS3's has: name, id, variant.
/// Named in the lists' style, after the plastic the Skylanders wiki's "Chase
/// Variants" (revision 170054) gives them. Imaginators' Senseis are in
/// `imaginators::SENSEI_VARIANTS`. Gear Head VVind Up is on Cemu's list, and
/// missing from RPCS3's.
const UNLISTED: [(&str, u16, u16); 55] = [
    // Giants
    ("Stone Whirlwind", 0, 0x1812),
    ("Glow in the Dark Sonic Boom", 1, 0x1811),
    ("Sparkle Sonic Boom", 1, 0x1813),
    ("Iridescent Lightning Rod", 3, 0x1814),
    ("Snow Flocked LightCore Prism Break", 7, 0x1214),
    ("Snow Flocked Eruptor", 9, 0x1814),
    ("Golden Flameslinger", 11, 0x1802),
    ("Color Shift Gill Grunt", 14, 0x1817),
    ("Iridescent Wrecking Ball", 23, 0x1814),
    ("Stone Zook", 25, 0x1812),
    ("Snow Flocked Stump Smash", 27, 0x1814),
    ("Metallic Blue Chop Chop", 30, 0x1804),
    ("Glow in the Dark Cynder", 32, 0x1811),
    ("Sparkle Hot Head", 104, 0x1213),
    ("Bronze Hot Dog", 105, 0x1015),
    ("Sparkle Sprocket", 111, 0x1013),
    ("Color Shift Shroomboom", 113, 0x1017),
    ("Iridescent Eye-Brawl", 114, 0x1214),
    ("Pumpkin Eye-Brawl", 114, 0x1215),
    ("Glow in the Dark Fright Rider", 115, 0x1011),
    ("Halloween Fright Rider", 115, 0x1015),
    // SWAP Force
    ("Clear Green Twin Blade Chop Chop", 30, 0x2816),
    ("Red Flame Fire Bone Hot Dog", 105, 0x281A),
    ("Green Flame Fire Bone Hot Dog", 105, 0x281B),
    ("Purple Flame Fire Bone Hot Dog", 105, 0x281C),
    ("Heavy Metal Sprocket", 111, 0x2819),
    ("Gold and Copper Doom Stone (Bottom)", 1003, 0x2016),
    ("Gold and Copper Doom Stone (Top)", 2003, 0x2016),
    ("Gold Fire Kraken (Bottom)", 1005, 0x2004),
    ("Gold Fire Kraken (Top)", 2005, 0x2004),
    ("Silver and Gold Stink Bomb (Bottom)", 1006, 0x2016),
    ("Silver and Gold Stink Bomb (Top)", 2006, 0x2016),
    ("Copper and Silver Trap Shadow (Bottom)", 1009, 0x2016),
    ("Copper and Silver Trap Shadow (Top)", 2009, 0x2016),
    ("Color Shift Wash Buckler (Bottom)", 1015, 0x2018),
    ("Color Shift Wash Buckler (Top)", 2015, 0x2018),
    ("Clear Green Scorp", 3003, 0x2016),
    ("Snowderdash", 3005, 0x2219),
    ("Metallic Red Dune Bug", 3008, 0x2004),
    ("Gear Head VVind Up", 3011, GEAR_HEAD),
    ("Clear Green Rip Tide", 3014, 0x2016),
    // Trap Team
    ("Clear Thunderbolt", 451, 0x301D),
    ("Clear Tuff Luck", 475, 0x301D),
    ("Clear Short Cut", 479, 0x301D),
    // SuperChargers
    ("Dark Bronze Tomb Buggy", 3221, 0x401E),
    ("Patina Burn Cycle", 3223, 0x401E),
    ("Patina Shield Striker", 3235, 0x401E),
    ("Patina High Volt", 3401, 0x411E),
    ("Snow-Brite Stormblade", 3406, 0x410E),
    ("Dark Bronze Bone Bash Roller Brawl", 3417, 0x411E),
    ("Patina Lava Lance Eruptor", 3421, 0x411E),
    // Never sold as toys: the tablet versions gave them out. The console
    // games' own toy data has these four with looks of their own.
    ("Instant Spitfire", 3412, 0x450F),
    ("Instant Hot Streak", 3224, INSTANT),
    ("Instant Sky Slicer", 3232, INSTANT),
    ("Instant Sea Shadow", 3237, INSTANT),
];

/// Giants' sidekicks, which RPCS3's list has only as the Minis Trap Team made
/// of them, a variant no older game reads, so a player of Giants on the PS3
/// missed them (a player on Discord, 28 November 2026). Cemu's has them with
/// 0x0000. Named as in Dolphin's list.
const SIDEKICKS: [(&str, u16, u16); 4] = [
    ("Whisper Elf (Sidekick)", 526, 0x0000),
    ("Barkley (Sidekick)", 540, 0x1000),
    ("Thumpling (Sidekick)", 541, 0x1000),
    ("Mini-Jini (Sidekick)", 542, 0x1000),
];

/// A Wind Up for the makers' own staff. Its variant has the bit for a look of
/// its own, but SWAP Force and later games show the ordinary Wind Up.
const GEAR_HEAD: u16 = 0x2404;
const INSTANT: u16 = 0x440F;

/// The bit in a variant that gives a figure a look of its own in the games
/// (Runes, `SkylanderFormat.md`, "Variant ID", read 22 December 2026).
const OWN_LOOK: u16 = 0x0400;

/// The special editions made for a day of the year (the Skylanders wiki's
/// "Festive Edition Skylanders", revision 149222, and "Chase Variants").
const OCCASIONS: [(u16, u16, Edition); 20] = [
    (463, 0x3402, Edition::Christmas),  // Winterfest Lob-Star
    (608, 0x5004, Edition::Christmas),  // Dec-Ember
    (621, 0x540E, Edition::Christmas),  // Jingle Bell Chompy Mage
    (3005, 0x2219, Edition::Christmas), // Snowderdash
    (3006, 0x2402, Edition::Christmas), // Jolly Bumble Blast
    (3406, 0x410E, Edition::Christmas), // Snow-Brite Stormblade
    (3425, 0x450E, Edition::Christmas), // Missile-Tow Dive-Clops
    (114, 0x1215, Edition::Halloween),  // Pumpkin Eye-Brawl
    (115, 0x1015, Edition::Halloween),  // Halloween Fright Rider
    (603, 0x5415, Edition::Halloween),  // Candy-Coated Chopscotch
    (3400, 0x4515, Edition::Halloween), // Frightful Fiesta
    (19, 0x2C02, Edition::Easter),      // Springtime Trigger Happy
    (507, 0x3402, Edition::Easter),     // Eggcellent Weeruptor
    (508, 0x3402, Edition::Easter),     // Power Punch Pet Vac
    (607, 0x540D, Edition::Easter),     // Egg Bomber Air Strike
    (620, 0x540D, Edition::Easter),     // Hard-Boiled Flare Wolf
    (3231, 0x4402, Edition::Easter),    // Spring Ahead Dive Bomber
    (3428, 0x450D, Edition::Easter),    // Eggcited Thrillipede
    (108, 0x3C02, Edition::Valentines), // Love Potion Pop Fizz
    (3420, 0x450E, Edition::Birthday),  // Birthday Bash Big Bubble Pop Fizz
];

/// The name of a figure above, which an emulator calls unknown in its slot.
pub fn name(id: u16, variant: u16) -> Option<&'static str> {
    UNLISTED.iter().chain(&SIDEKICKS).find(|&&(_, figure, form)| (figure, form) == (id, variant)).map(|&(name, ..)| name)
}

/// An emulator's list with the figures it is missing after it, for `offers`
/// to keep those the game reads. The two Instant vehicles only Imaginators
/// has in its data stay out of SuperChargers.
pub fn completed(mut characters: Vec<Character>, game: Option<Game>) -> Vec<Character> {
    let missing: Vec<Character> = UNLISTED
        .iter()
        .filter(|&&(_, id, variant)| {
            !(matches!(id, 3232 | 3237) && variant == INSTANT && game == Some(Game::SuperChargers))
        })
        .chain(SIDEKICKS.iter().filter(|_| matches!(game, Some(Game::Giants | Game::SwapForce))))
        .filter(|&&(_, id, variant)| {
            let sidekick = SIDEKICKS.iter().any(|&(_, figure, _)| figure == id);
            !characters.iter().any(|c| c.id == id && (c.variant == variant || (sidekick && c.variant == 0x0000)))
        })
        .map(|&(name, id, variant)| Character { name: name.to_string(), id, variant })
        .collect();
    characters.extend(missing);
    characters
}

/// The SuperChargers figures the Wii's SuperChargers Racing doesn't have: the
/// ones the tablet versions gave out, which Dolphin's list calls Instant,
/// Virtual or Mobile, and the Hot Streak given out at E3 (the Skylanders
/// wiki's page for the game, revision 174858, read 25 December 2026).
pub fn not_in_racing(id: u16, variant: u16) -> bool {
    (variant >> 12 == 4 && matches!(variant & 0x00FF, 0x000F | 0x001F)) || (id, variant) == (3224, 0x4004)
}

/// Why a figure is a special edition, or `None` for an ordinary one. Traps
/// and Creation Crystals have tabs of their own, and a trap's variant is its
/// shape.
pub fn edition(id: u16, variant: u16) -> Option<Edition> {
    if matches!(kind(id), Kind::Trap | Kind::Crystal) {
        return None;
    }
    if let Some(&(.., occasion)) = OCCASIONS.iter().find(|&&(figure, form, _)| (figure, form) == (id, variant)) {
        return Some(occasion);
    }
    // Spyro's Adventure gave its four Legendary ones ids of their own.
    if matches!(id, 404 | 416 | 419 | 430) || variant & (OWN_LOOK | 0x00FF) == OWN_LOOK | 0x0003 {
        return Some(Edition::Legendary);
    }
    if same_look(id, variant) {
        return Some(Edition::Chase);
    }
    (variant & OWN_LOOK != 0 || own_picture(id, variant)).then_some(Edition::Alternate)
}

/// The special editions with a look of their own and no `OWN_LOOK` bit: Dark
/// Spyro, with an id of his own in the first game, Eon's Elite, whose
/// variants end in 0x10, and the Hot Streak given out at E3. The games' toy
/// data has a picture of its own for each (read from Bertram's copies of
/// Trap Team, SuperChargers and Imaginators, 22 December 2026).
fn own_picture(id: u16, variant: u16) -> bool {
    id == 28 || variant & 0x00FF == 0x0010 || (id, variant) == (3224, 0x4004)
}

/// Whether a special edition looks like the ordinary figure in the game.
pub fn same_look(id: u16, variant: u16) -> bool {
    let unlisted = UNLISTED.iter().any(|&(_, figure, form)| (figure, form) == (id, variant));
    let known = unlisted || imaginators::sensei_variant(id, variant).is_some();
    known && (variant & OWN_LOOK == 0 || variant == GEAR_HEAD)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::console::Console;
    use crate::core::figures::{element, offers, unlisted_name};

    fn offered(list: Vec<Character>, game: Game, console: Console) -> Vec<(u16, u16)> {
        offers(completed(list, Some(game)), Some(game), console).iter().map(|o| (o.character.id, o.character.variant)).collect()
    }

    #[test]
    fn each_game_gets_the_editions_it_reads() {
        let made = |game| offered(Vec::new(), game, Console::Ps3);
        assert!(made(Game::Spyro).is_empty());
        let giants = made(Game::Giants);
        assert!(giants.contains(&(9, 0x1814)) && !giants.contains(&(3005, 0x2219)));
        assert!(made(Game::SwapForce).contains(&(3005, 0x2219)));
        assert!(made(Game::TrapTeam).contains(&(451, 0x301D)));
        let superchargers = made(Game::SuperChargers);
        assert!(superchargers.contains(&(3406, 0x410E)) && superchargers.contains(&(3224, INSTANT)));
        assert!(!superchargers.contains(&(3237, INSTANT)));
        let imaginators = offered(Vec::new(), Game::Imaginators, Console::WiiU);
        assert!(imaginators.contains(&(3237, INSTANT)) && imaginators.contains(&(608, 0x5004)));
    }

    #[test]
    fn racing_has_none_of_the_tablets_figures() {
        let racing = offered(Vec::new(), Game::SuperChargers, Console::Wii);
        assert!(racing.contains(&(3406, 0x410E)), "Snow-Brite Stormblade");
        assert!(!racing.contains(&(3224, INSTANT)) && !racing.contains(&(3412, 0x450F)));
        assert!(not_in_racing(3224, 0x4004) && not_in_racing(462, 0x450F) && !not_in_racing(220, 0x351F), "Ultimate Kaos is a trap");
    }

    #[test]
    fn a_figure_a_list_has_is_offered_once_under_its_name() {
        let list = vec![Character { name: "Gear Head VVind Up".into(), id: 3011, variant: GEAR_HEAD }];
        let made = offered(list, Game::SwapForce, Console::WiiU);
        assert_eq!(made.iter().filter(|&&figure| figure == (3011, GEAR_HEAD)).count(), 1);
    }

    #[test]
    fn sidekicks_are_added_only_where_they_are_missing() {
        let mini = Character { name: "Barkley".into(), id: 540, variant: 0x3000 };
        let sidekick = Character { name: "Barkley".into(), id: 540, variant: 0x0000 };
        let barkleys = |list, game| offered(list, game, Console::Ps3).iter().filter(|figure| figure.0 == 540).count();
        assert_eq!(barkleys(vec![mini.clone()], Game::Giants), 1);
        assert_eq!(barkleys(vec![mini.clone(), sidekick], Game::Giants), 1);
        assert_eq!(barkleys(vec![mini], Game::TrapTeam), 1);
    }

    #[test]
    fn every_unlisted_edition_is_named_and_filed() {
        let mut names = std::collections::HashSet::new();
        for (name, id, variant) in UNLISTED {
            assert_eq!(unlisted_name(id, variant).as_deref(), Some(name));
            assert!(names.insert(name) && element(id).is_some(), "{name}");
            assert!(edition(id, variant).is_some(), "{name}");
        }
        // Both halves of a swapper, so the menu can pair them.
        for (name, id, _) in UNLISTED.iter().filter(|figure| (1000..2000).contains(&figure.1)) {
            let top = name.replace("(Bottom)", "(Top)");
            assert!(UNLISTED.iter().any(|&(other, half, _)| other == top && half == id + 1000), "{name}");
        }
    }

    #[test]
    fn an_edition_goes_by_its_occasion_then_its_look() {
        assert_eq!(edition(3006, 0x2402), Some(Edition::Christmas));
        assert_eq!(edition(404, 0x0000), Some(Edition::Legendary));
        for (id, variant) in [(28, 0x0000), (16, 0x3810), (15, 0x4810), (3224, 0x4004)] {
            assert_eq!(edition(id, variant), Some(Edition::Alternate), "{id} {variant:#06X}");
            assert!(!same_look(id, variant));
        }
        assert_eq!(edition(100, 0x1403), Some(Edition::Legendary));
        assert_eq!(edition(601, 0x5402), Some(Edition::Alternate));
        assert_eq!(edition(617, 0x5021), Some(Edition::Chase));
        assert_eq!(edition(3224, 0x441E), Some(Edition::Alternate));
        for (id, variant) in [(0, 0x0000), (0, 0x1801), (112, 0x1206), (601, 0x5000), (213, 0x3404), (213, 0x3010), (540, 0x1000)] {
            assert_eq!(edition(id, variant), None, "{id} {variant:#06X}");
        }
        assert!(same_look(3005, 0x2219) && same_look(3011, GEAR_HEAD) && same_look(608, 0x5004));
        assert!(!same_look(3412, 0x450F) && !same_look(601, 0x5402) && !same_look(0, 0x0000));
    }
}
