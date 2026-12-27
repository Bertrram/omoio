//! Trap Team's 46 villains, by the number the game's own files give each,
//! 1001 to 1046; a trap keeps the same number less 1000. The names are the
//! ones the game writes when a villain is beaten. The element is that of the
//! traps that hold the villain, which is also the colour of its picture's
//! frame. Kaos has none: only the Kaos trap holds him.
//!
//! Every villain has one quest, played as the villain, which evolves it. A
//! place is here only when two sources name it, and so is who gives the
//! quest (read 27 December 2026, for the facts only): darkSpyro's list of
//! villains and its page for each level, SkylandersCharacterList's quest
//! locations, and the villain quest pages of the two Skylanders wikis. Who
//! gives it is left out where only one does, or they differ.

use crate::core::figures::Element;
use serde::Serialize;

/// Where a villain's quest is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Quest {
    /// `None` for the Academy and the levels sold apart from the story.
    pub chapter: Option<u8>,
    pub place: &'static str,
    /// Who to talk to, where that is sure.
    pub giver: Option<&'static str>,
}

const fn chapter(number: u8, place: &'static str, giver: Option<&'static str>) -> Quest {
    Quest { chapter: Some(number), place, giver }
}

const fn place(place: &'static str, giver: Option<&'static str>) -> Quest {
    Quest { chapter: None, place, giver }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Villain {
    pub id: u16,
    pub name: &'static str,
    /// `None` for Kaos.
    pub element: Option<Element>,
    pub quest: Quest,
}

const fn villain(id: u16, name: &'static str, element: Option<Element>, quest: Quest) -> Villain {
    Villain { id, name, element, quest }
}

use Element::*;

pub const VILLAINS: [Villain; 46] = [
    villain(1001, "Chompy Mage", Some(Life), chapter(5, "Chef Zeppelin", Some("Cookie"))),
    villain(1002, "Dr. Krankcase", Some(Tech), chapter(12, "Time Town", Some("Leyland"))),
    villain(1003, "Wolfgang", Some(Undead), chapter(13, "The Future of Skylands", Some("Q.U.I.G.L.E.Y."))),
    villain(1004, "Chef Pepper Jack", Some(Fire), chapter(6, "Rainfish Riviera", Some("Galley"))),
    villain(1005, "Night Shade", Some(Dark), place("Midnight Museum", Some("Tessa"))),
    villain(1006, "Luminous", Some(Light), place("Sunscraper Spire", Some("Buzz"))),
    villain(1007, "Golden Queen", Some(Earth), chapter(18, "The Ultimate Weapon", Some("Dr. Noobry"))),
    villain(1008, "Dreamcatcher", Some(Air), chapter(11, "Wilikin Workshop", Some("Rochester"))),
    villain(1009, "The Gulper", Some(Water), chapter(2, "Know-It-All Island", Some("Mags"))),
    villain(1010, "Kaos", None, place("Skylanders Academy", None)),
    villain(1011, "Cuckoo Clocker", Some(Life), chapter(4, "Phoenix Psanctuary", Some("Da Pinchy"))),
    villain(1012, "Buzzer Beak", Some(Air), chapter(4, "Phoenix Psanctuary", Some("Buzz"))),
    villain(1013, "Shield Shredder", Some(Life), chapter(11, "Wilikin Workshop", None)),
    villain(1014, "Cross Crow", Some(Water), chapter(12, "Time Town", Some("Tessa"))),
    villain(1015, "Bone Chompy", Some(Undead), chapter(14, "Operation: Troll Rocket Steal", Some("Buzz"))),
    villain(1016, "Brawl and Chain", Some(Water), chapter(8, "Telescope Towers", Some("Hawk"))),
    villain(1017, "Bomb Shell", Some(Magic), chapter(9, "Mystic Mill", Some("Rizzo"))),
    villain(1018, "Masker Mind", Some(Undead), chapter(8, "Telescope Towers", None)),
    villain(1019, "Chill Bill", Some(Water), chapter(3, "Chompy Mountain", None)),
    villain(1020, "Sheep Creep", Some(Life), chapter(3, "Chompy Mountain", Some("Gumbus"))),
    villain(1021, "Shrednaught", Some(Tech), chapter(9, "Mystic Mill", Some("Loggins"))),
    villain(1022, "Chomp Chest", Some(Earth), chapter(10, "Secret Sewers of Supreme Stink", Some("Flam Bam"))),
    villain(1023, "Broccoli Guy", Some(Life), chapter(5, "Chef Zeppelin", Some("Bernie"))),
    villain(1024, "Rage Mage", Some(Magic), chapter(13, "The Future of Skylands", Some("Noobman"))),
    villain(1025, "Lob Goblin", Some(Light), place("Nightmare Express", Some("Peebs"))),
    villain(1026, "Chompy", Some(Life), place("Mirror of Mystery", Some("Butterfly"))),
    villain(1027, "Fisticuffs", Some(Dark), chapter(7, "Monster Marsh", Some("Smeekens"))),
    villain(1028, "Trolling Thunder", Some(Tech), place("Nightmare Express", Some("Da Pinchy"))),
    villain(1029, "Hood Sickle", Some(Undead), place("Skylanders Academy", Some("Hatterson"))),
    villain(1030, "Bruiser Cruiser", Some(Tech), chapter(3, "Chompy Mountain", Some("Brady"))),
    villain(1031, "Brawlrus", Some(Tech), chapter(6, "Rainfish Riviera", Some("Argle Bargle"))),
    villain(1032, "Tussle Sprout", Some(Earth), chapter(4, "Phoenix Psanctuary", Some("Arbo"))),
    villain(1033, "Krankenstein", Some(Air), chapter(14, "Operation: Troll Rocket Steal", Some("Wooster"))),
    villain(1034, "Scrap Shooter", Some(Fire), chapter(11, "Wilikin Workshop", Some("Yoho"))),
    villain(1035, "Slobber Trap", Some(Water), chapter(2, "Know-It-All Island", Some("Gumbus"))),
    villain(1036, "Grinnade", Some(Fire), chapter(15, "Skyhighlands", Some("Diggs"))),
    villain(1037, "Bad Juju", Some(Air), chapter(17, "Lair of the Golden Queen", Some("Glumshanks"))),
    villain(1038, "Blaster-Tron", Some(Light), chapter(16, "The Golden Desert", Some("Diggs"))),
    villain(1039, "Tae Kwon Crow", Some(Dark), chapter(16, "The Golden Desert", Some("Tessa"))),
    villain(1040, "Pain-yatta", Some(Magic), chapter(10, "Secret Sewers of Supreme Stink", Some("Bag O' Bones"))),
    villain(1041, "Smoke Scream", Some(Fire), chapter(18, "The Ultimate Weapon", None)),
    villain(1042, "Eye Five", Some(Light), chapter(6, "Rainfish Riviera", Some("Doublooney"))),
    villain(1043, "Grave Clobber", Some(Earth), chapter(17, "Lair of the Golden Queen", Some("Cali"))),
    villain(1044, "Threatpack", Some(Water), chapter(15, "Skyhighlands", None)),
    villain(1045, "Mab Lobs", Some(Tech), place("Mirror of Mystery", Some("Kaos"))),
    villain(1046, "Eye Scream", Some(Dark), chapter(7, "Monster Marsh", Some("Cali"))),
];

/// The villain's variant form, for the six that have one. The first word is
/// the game's own, from its table of figures (the English text in
/// `init_setup.bld`: "16,Outlaw"), put before the name as the game does.
pub fn variant_name(id: u16) -> Option<&'static str> {
    Some(match id {
        1013 => "Riot Shield Shredder",
        1016 => "Outlaw Brawl and Chain",
        1021 => "Steampunk Shrednaught",
        1023 => "Steamed Broccoli Guy",
        1025 => "Rebel Lob Goblin",
        1032 => "Red Hot Tussle Sprout",
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::figures;

    #[test]
    fn every_villain_is_numbered_in_order() {
        for (at, each) in VILLAINS.iter().enumerate() {
            assert_eq!(each.id, 1001 + at as u16, "{}", each.name);
        }
    }

    #[test]
    fn a_chapter_has_one_name_and_a_quest_one_place() {
        let mut names = std::collections::BTreeMap::new();
        for Villain { name, quest, .. } in VILLAINS {
            assert!(!quest.place.is_empty(), "{name}");
            if let Some(chapter) = quest.chapter {
                assert!((1..=18).contains(&chapter), "{name}");
                assert_eq!(*names.entry(chapter).or_insert(quest.place), quest.place, "{name}");
            }
        }
        let gulper = VILLAINS[8].quest;
        assert_eq!((gulper.chapter, gulper.place, gulper.giver), (Some(2), "Know-It-All Island", Some("Mags")));
    }

    #[test]
    fn a_variants_name_ends_in_its_villains() {
        let variants: Vec<_> = VILLAINS.iter().filter_map(|v| Some((v.name, variant_name(v.id)?))).collect();
        assert_eq!(variants.len(), 6);
        for (name, variant) in variants {
            assert!(variant.ends_with(name), "{variant}");
        }
    }

    #[test]
    fn a_villain_fits_the_traps_of_its_element() {
        // The trap ids, one to an element, give the same elements.
        let trap = |id: u16| figures::element(id);
        let of = |id: u16| VILLAINS[usize::from(id - 1001)].element;
        assert_eq!(of(1001), trap(217)); // Chompy Mage, Life
        assert_eq!(of(1017), trap(210)); // Bomb Shell, Magic
        assert_eq!(of(1005), trap(218)); // Night Shade, Dark
        assert_eq!(of(1006), trap(219)); // Luminous, Light
        assert_eq!(of(1010), None); // Kaos, only in his own trap
        let count = |element| VILLAINS.iter().filter(|v| v.element == element).count();
        assert_eq!([count(Some(Air)), count(Some(Water)), count(Some(Magic)), count(None)], [4, 6, 3, 1]);
    }
}
