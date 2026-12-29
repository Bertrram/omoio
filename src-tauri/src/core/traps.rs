//! The names on the traps' boxes. Dolphin's list names a trap by its element
//! and shape, "Air Hourglass" for the one sold as Tempest Timer, and the
//! menu shows the name on the box.

/// Id, variant and name, from Cemu's list (Skylander.cpp, v2.6) with the
/// variants it has wrong put right (`figures::game_variant`). Dolphin's has
/// Oak Eagle as 0x3001 (Skylander.cpp, 2609a) and Cemu's as 0x3003, so it is
/// here as both. Kaos's traps have his name in every list.
const TRAPS: [(u16, u16, &str); 58] = [
    (210, 0x3002, "Biter's Bane"),
    (210, 0x3008, "Sorcerous Skull"),
    (210, 0x300B, "Axe of Illusion"),
    (210, 0x300E, "Arcane Hourglass"),
    (210, 0x3012, "Spell Slapper"),
    (210, 0x3015, "Rune Rocket"),
    (211, 0x3001, "Tidal Tiki"),
    (211, 0x3002, "Wet Walter"),
    (211, 0x3006, "Flood Flask"),
    (211, 0x3007, "Soaking Staff"),
    (211, 0x300B, "Aqua Axe"),
    (211, 0x3016, "Frost Helm"),
    (211, 0x3406, "Legendary Flood Flask"),
    (212, 0x3003, "Breezy Bird"),
    (212, 0x3006, "Drafty Decanter"),
    (212, 0x300E, "Tempest Timer"),
    (212, 0x3010, "Cloudy Cobra"),
    (212, 0x3011, "Storm Warning"),
    (212, 0x3018, "Cyclone Saber"),
    (213, 0x3004, "Spirit Sphere"),
    (213, 0x3008, "Spectral Skull"),
    (213, 0x300B, "Haunted Hatchet"),
    (213, 0x300C, "Grim Gripper"),
    (213, 0x3010, "Spooky Snake"),
    (213, 0x3017, "Dream Piercer"),
    (213, 0x3404, "Legendary Spirit Sphere"),
    (213, 0x3408, "Legendary Spectral Skull"),
    (214, 0x3001, "Tech Totem"),
    (214, 0x3007, "Automatic Angel"),
    (214, 0x3009, "Factory Flower"),
    (214, 0x300C, "Grabbing Gadget"),
    (214, 0x3016, "Makers Mana"),
    (214, 0x301A, "Topsy Techy"),
    (215, 0x3005, "Eternal Flame"),
    (215, 0x3009, "Fire Flower"),
    (215, 0x3011, "Scorching Stopper"),
    (215, 0x3012, "Searing Spinner"),
    (215, 0x3017, "Spark Spear"),
    (215, 0x301B, "Blazing Belch"),
    (216, 0x3003, "Rock Hawk"),
    (216, 0x3004, "Banded Boulder"),
    (216, 0x300A, "Slag Hammer"),
    (216, 0x300E, "Dust Of Time"),
    (216, 0x3012, "Spinning Sandstorm"),
    (216, 0x301A, "Rubble Trouble"),
    (217, 0x3001, "Oak Eagle"),
    (217, 0x3003, "Oak Eagle"),
    (217, 0x3005, "Emerald Energy"),
    (217, 0x300A, "Weed Whacker"),
    (217, 0x3010, "Seed Serpent"),
    (217, 0x3018, "Jade Blade"),
    (217, 0x301B, "Shrub Shrieker"),
    (218, 0x3014, "Shadow Spider"),
    (218, 0x3018, "Dark Dagger"),
    (218, 0x301A, "Ghastly Grimace"),
    (219, 0x300F, "Heavenly Hawk"),
    (219, 0x3015, "Shining Ship"),
    (219, 0x301B, "Beam Scream"),
];

pub fn box_name(id: u16, variant: u16) -> Option<&'static str> {
    TRAPS.iter().find(|&&(trap, shape, _)| (trap, shape) == (id, variant)).map(|&(.., name)| name)
}
