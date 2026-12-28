//! Dolphin's list of Skylanders figures by their numbers, to put beside the
//! names its Skylanders Manager shows. The manager's list gives each name
//! alone (portal.rs, `characters`), in the order of `list_skylanders`, a map
//! sorted by id and variant (`RefreshList`, SkylanderPortalWindow.cpp lines
//! 745 to 766; Core/IOS/USB/Emulated/Skylanders/Skylander.cpp lines 18 to
//! 609, Dolphin 2609a, read 25 December 2026). So the first name belongs to
//! the first number, and so on down. Only the numbers are kept here: the
//! names are Dolphin's.

use crate::core::figures::{self, Character, Game};

/// Each figure's id and variant, in Dolphin's order.
const LISTED: [(u16, u16); 517] = [
    (0, 0x0000), (0, 0x1801), (0, 0x1812), (0, 0x1C02), (0, 0x2805), (0, 0x3810), (1, 0x0000), (1, 0x1801), (1, 0x1811),
    (1, 0x1813), (2, 0x0000), (2, 0x2206), (3, 0x0000), (3, 0x1801), (3, 0x1814), (4, 0x0000), (4, 0x1801), (5, 0x0000),
    (5, 0x1801), (5, 0x2805), (5, 0x3810), (6, 0x0000), (6, 0x4810), (7, 0x0000), (7, 0x1206), (7, 0x1214), (7, 0x1801),
    (7, 0x2805), (8, 0x0000), (9, 0x0000), (9, 0x1206), (9, 0x1801), (9, 0x1814), (9, 0x2805), (9, 0x2C02), (9, 0x3810),
    (10, 0x0000), (10, 0x1801), (10, 0x1C03), (11, 0x0000), (11, 0x1801), (11, 0x1802), (12, 0x0000), (12, 0x1801),
    (13, 0x0000), (13, 0x2206), (14, 0x0000), (14, 0x1801), (14, 0x1817), (14, 0x2805), (14, 0x3809), (14, 0x3810),
    (15, 0x0000), (15, 0x1801), (15, 0x1C03), (15, 0x3810), (16, 0x0000), (16, 0x1801), (16, 0x2805), (16, 0x2C02),
    (16, 0x3810), (17, 0x0000), (17, 0x3810), (18, 0x0000), (18, 0x1801), (18, 0x1C02), (19, 0x0000), (19, 0x1801),
    (19, 0x2805), (19, 0x2C02), (19, 0x3810), (20, 0x0000), (20, 0x1206), (20, 0x1801), (21, 0x0000), (21, 0x1801),
    (22, 0x0000), (22, 0x4810), (23, 0x0000), (23, 0x1801), (23, 0x1814), (24, 0x0000), (24, 0x2805), (25, 0x0000),
    (25, 0x1801), (25, 0x1812), (25, 0x3810), (26, 0x0000), (26, 0x1801), (26, 0x1C03), (26, 0x2805), (26, 0x2C02),
    (26, 0x3810), (27, 0x0000), (27, 0x1801), (27, 0x1814), (28, 0x0000), (29, 0x0000), (29, 0x1206), (29, 0x1801),
    (30, 0x0000), (30, 0x1801), (30, 0x1804), (30, 0x2805), (30, 0x2816), (30, 0x3810), (31, 0x0000), (31, 0x4810),
    (32, 0x0000), (32, 0x1801), (32, 0x1811), (32, 0x2805), (100, 0x1000), (100, 0x1206), (100, 0x1403), (100, 0x2805),
    (100, 0x3805), (101, 0x1206), (102, 0x1206), (102, 0x1602), (103, 0x1000), (103, 0x1402), (103, 0x2206),
    (104, 0x1206), (104, 0x1213), (105, 0x1000), (105, 0x1015), (105, 0x1402), (105, 0x2805), (105, 0x281A),
    (105, 0x281B), (105, 0x281C), (106, 0x1000), (106, 0x1206), (106, 0x1603), (106, 0x2805), (107, 0x1206),
    (108, 0x1000), (108, 0x1206), (108, 0x1402), (108, 0x2805), (108, 0x3805), (108, 0x3C02), (109, 0x1206),
    (109, 0x1602), (110, 0x1206), (110, 0x1603), (111, 0x1000), (111, 0x1013), (111, 0x2805), (111, 0x2819),
    (112, 0x1206), (112, 0x1602), (113, 0x1000), (113, 0x1017), (113, 0x1206), (113, 0x3801), (114, 0x1206),
    (114, 0x1214), (114, 0x1215), (115, 0x1000), (115, 0x1011), (115, 0x1015), (200, 0x0000), (201, 0x0000),
    (201, 0x0002), (202, 0x0000), (203, 0x0000), (204, 0x0000), (205, 0x0000), (206, 0x0000), (207, 0x0000),
    (208, 0x1206), (208, 0x1602), (209, 0x1206), (210, 0x3002), (210, 0x3008), (210, 0x300B), (210, 0x300E),
    (210, 0x3012), (210, 0x3015), (211, 0x3001), (211, 0x3002), (211, 0x3006), (211, 0x3007), (211, 0x300B),
    (211, 0x3016), (211, 0x3406), (212, 0x3003), (212, 0x3006), (212, 0x300E), (212, 0x3010), (212, 0x3011),
    (212, 0x3018), (213, 0x3004), (213, 0x3008), (213, 0x300B), (213, 0x300C), (213, 0x3010), (213, 0x3017),
    (213, 0x3404), (213, 0x3408), (214, 0x3001), (214, 0x3007), (214, 0x3009), (214, 0x300C), (214, 0x3016),
    (214, 0x301A), (215, 0x3005), (215, 0x3009), (215, 0x3011), (215, 0x3012), (215, 0x3017), (215, 0x301B),
    (216, 0x3003), (216, 0x3004), (216, 0x300A), (216, 0x300E), (216, 0x3012), (216, 0x301A), (217, 0x3001),
    (217, 0x3005), (217, 0x300A), (217, 0x3010), (217, 0x3018), (217, 0x301B), (218, 0x3014), (218, 0x3018),
    (218, 0x301A), (219, 0x300F), (219, 0x3015), (219, 0x301B), (220, 0x301E), (220, 0x351F), (230, 0x3000),
    (230, 0x3403), (231, 0x3000), (232, 0x3000), (233, 0x3000), (300, 0x0000), (301, 0x0000), (302, 0x0000),
    (303, 0x0000), (304, 0x0000), (305, 0x3000), (306, 0x3000), (307, 0x3206), (308, 0x3206), (404, 0x0000),
    (416, 0x0000), (419, 0x0000), (430, 0x0000), (450, 0x3000), (451, 0x3000), (451, 0x301D), (452, 0x3000),
    (453, 0x3000), (453, 0x3403), (454, 0x3000), (455, 0x3000), (455, 0x3402), (456, 0x3000), (457, 0x3000),
    (458, 0x3000), (458, 0x3402), (459, 0x3000), (460, 0x3000), (461, 0x3000), (462, 0x3000), (462, 0x3402),
    (462, 0x450F), (463, 0x3000), (463, 0x3402), (464, 0x3000), (465, 0x3000), (466, 0x3000), (467, 0x3000),
    (468, 0x3000), (468, 0x3403), (469, 0x3000), (469, 0x3402), (470, 0x3000), (470, 0x3403), (471, 0x3000),
    (472, 0x3000), (473, 0x3000), (474, 0x3000), (474, 0x3403), (475, 0x3000), (475, 0x301D), (476, 0x3000),
    (476, 0x3402), (476, 0x450F), (477, 0x3000), (478, 0x3000), (478, 0x3402), (479, 0x3000), (479, 0x301D),
    (480, 0x3000), (481, 0x3000), (482, 0x3000), (483, 0x3000), (484, 0x3000), (485, 0x3000), (502, 0x3000),
    (503, 0x3000), (504, 0x3000), (505, 0x0000), (505, 0x3000), (506, 0x3000), (507, 0x3000), (507, 0x3402),
    (508, 0x3000), (508, 0x3402), (509, 0x3000), (510, 0x3000), (514, 0x0000), (514, 0x3000), (519, 0x0000),
    (519, 0x3000), (526, 0x0000), (526, 0x3000), (540, 0x1000), (540, 0x3000), (540, 0x3402), (541, 0x1000),
    (541, 0x3000), (542, 0x1000), (542, 0x3000), (543, 0x1000), (543, 0x3000), (1000, 0x2000), (1001, 0x2000),
    (1001, 0x2403), (1002, 0x2000), (1003, 0x2000), (1003, 0x2016), (1004, 0x2000), (1004, 0x2402), (1005, 0x2000),
    (1005, 0x2004), (1005, 0x2402), (1006, 0x2000), (1006, 0x2016), (1007, 0x2000), (1008, 0x2000), (1008, 0x2402),
    (1009, 0x2000), (1009, 0x2016), (1010, 0x2000), (1010, 0x2402), (1011, 0x2000), (1012, 0x2000), (1012, 0x2403),
    (1013, 0x2000), (1013, 0x2402), (1014, 0x2000), (1014, 0x2402), (1015, 0x2000), (1015, 0x2018), (1015, 0x2402),
    (2000, 0x2000), (2001, 0x2000), (2001, 0x2403), (2002, 0x2000), (2003, 0x2000), (2003, 0x2016), (2004, 0x2000),
    (2004, 0x2402), (2005, 0x2000), (2005, 0x2004), (2005, 0x2402), (2006, 0x2000), (2006, 0x2016), (2007, 0x2000),
    (2008, 0x2000), (2008, 0x2402), (2009, 0x2000), (2009, 0x2016), (2010, 0x2000), (2010, 0x2402), (2011, 0x2000),
    (2012, 0x2000), (2012, 0x2403), (2013, 0x2000), (2013, 0x2402), (2014, 0x2000), (2014, 0x2402), (2015, 0x2000),
    (2015, 0x2018), (2015, 0x2402), (3000, 0x2000), (3001, 0x2000), (3002, 0x2000), (3002, 0x2402), (3003, 0x2000),
    (3003, 0x2016), (3004, 0x2000), (3004, 0x3801), (3005, 0x2000), (3005, 0x2206), (3005, 0x2219), (3006, 0x2000),
    (3006, 0x2206), (3006, 0x2402), (3007, 0x2000), (3007, 0x2403), (3008, 0x2000), (3008, 0x2004), (3009, 0x2000),
    (3009, 0x2206), (3009, 0x2602), (3010, 0x2000), (3010, 0x2206), (3010, 0x2402), (3011, 0x2000), (3011, 0x2404),
    (3012, 0x2000), (3013, 0x2000), (3013, 0x2206), (3013, 0x2603), (3014, 0x2000), (3014, 0x2016), (3015, 0x2000),
    (3200, 0x2000), (3201, 0x2000), (3202, 0x2000), (3203, 0x2000), (3204, 0x2000), (3220, 0x4000), (3221, 0x4000),
    (3221, 0x401E), (3222, 0x4000), (3223, 0x4000), (3223, 0x401E), (3224, 0x4000), (3224, 0x4004), (3224, 0x411F),
    (3224, 0x4402), (3224, 0x441E), (3224, 0x450F), (3225, 0x4000), (3226, 0x4000), (3227, 0x4000), (3228, 0x4000),
    (3228, 0x4402), (3228, 0x450F), (3231, 0x4000), (3231, 0x4402), (3231, 0x450F), (3232, 0x4000), (3233, 0x4000),
    (3233, 0x4402), (3234, 0x4000), (3234, 0x4402), (3235, 0x4000), (3235, 0x401E), (3236, 0x4000), (3236, 0x4403),
    (3237, 0x4000), (3237, 0x4402), (3238, 0x4000), (3238, 0x4402), (3239, 0x4000), (3239, 0x4402), (3240, 0x4000),
    (3240, 0x4402), (3241, 0x4000), (3300, 0x2000), (3301, 0x2000), (3302, 0x2206), (3303, 0x2206), (3400, 0x4100),
    (3400, 0x4515), (3401, 0x4100), (3401, 0x411E), (3402, 0x4100), (3402, 0x4502), (3406, 0x4100), (3406, 0x410E),
    (3411, 0x4100), (3411, 0x4502), (3412, 0x4100), (3412, 0x4502), (3412, 0x450F), (3413, 0x4100), (3413, 0x4503),
    (3414, 0x4100), (3414, 0x4502), (3415, 0x4100), (3415, 0x4502), (3415, 0x450F), (3416, 0x4100), (3417, 0x4100),
    (3417, 0x411E), (3417, 0x4503), (3420, 0x4100), (3420, 0x450E), (3421, 0x4100), (3421, 0x411E), (3422, 0x4100),
    (3423, 0x4100), (3423, 0x4502), (3424, 0x4100), (3424, 0x4502), (3425, 0x4100), (3425, 0x450E), (3425, 0x450F),
    (3426, 0x4100), (3426, 0x4503), (3427, 0x4100), (3428, 0x4100), (3428, 0x450D), (3500, 0x4000), (3501, 0x4000),
    (3502, 0x4000), (3503, 0x4000),
];

/// The names the list starts and ends with.
pub const FIRST: &str = "Whirlwind";
pub const LAST: &str = "Kaos Trophy";

/// Figures whose names say the two lists stand right beside each other.
const KNOWN: [(&str, u16, u16); 4] =
    [(FIRST, 0, 0x0000), ("Spyro", 16, 0x0000), ("Knight Light", 482, 0x3000), (LAST, 3503, 0x4000)];

/// Hidden Treasure in platinum, which Texthead1's list of real figures marks
/// unreleased, so it isn't offered.
const UNRELEASED: (u16, u16) = (201, 0x0002);

/// The figures the manager's names stand for. `None` when they can't be the
/// list Omoio knows: a wrong name would put the wrong toy on the portal.
pub fn paired(names: &[String]) -> Option<Vec<Character>> {
    if names.len() != LISTED.len() {
        return None;
    }
    let listed: Vec<Character> =
        names.iter().zip(LISTED).map(|(name, (id, variant))| Character { name: name.clone(), id, variant }).collect();
    let right = |&(name, id, variant): &(&str, u16, u16)| listed.iter().any(|c| c.name == name && (c.id, c.variant) == (id, variant));
    KNOWN.iter().all(right).then(|| listed.into_iter().filter(|c| (c.id, c.variant) != UNRELEASED).collect())
}

/// Every figure's numbers but the unreleased one's.
#[cfg(test)]
pub fn offered() -> impl Iterator<Item = (u16, u16)> {
    LISTED.into_iter().filter(|&figure| figure != UNRELEASED)
}

/// The figures that came out with Giants: those Giants reads and the first
/// game doesn't.
pub fn of_giants() -> impl Iterator<Item = (u16, u16)> {
    LISTED.into_iter().filter(|&(id, variant)| {
        figures::reads(Game::Giants, id, variant) && !figures::reads(Game::Spyro, id, variant)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The manager's list as Omoio would read it, with a made-up name for
    /// every figure but the known ones.
    fn names() -> Vec<String> {
        LISTED
            .iter()
            .map(|&(id, variant)| {
                let known = KNOWN.iter().find(|&&(_, figure, form)| (figure, form) == (id, variant));
                known.map_or_else(|| format!("{id} {variant}"), |&(name, ..)| name.to_string())
            })
            .collect()
    }

    #[test]
    fn the_numbers_are_in_dolphins_order_and_each_there_once() {
        assert!(LISTED.windows(2).all(|two| two[0] < two[1]));
        let read_by = |game| LISTED.iter().filter(|&&(id, variant)| figures::reads(game, id, variant)).count();
        assert_eq!([Game::SwapForce, Game::TrapTeam, Game::SuperChargers].map(read_by), [274, 428, 517]);
    }

    #[test]
    fn the_numbers_are_those_of_the_dolphin_omoio_gets() {
        // 2612, which Linux gets, has the same list_skylanders as 2609a
        // (the two files compared on 28 December 2026).
        let checked = if cfg!(windows) { "2609a" } else { "2612" };
        assert_eq!(super::super::release::VERSION, checked, "check LISTED against the new release's list_skylanders");
    }

    #[test]
    fn each_name_goes_with_its_number() {
        let read = paired(&names()).unwrap();
        assert_eq!(read.len(), 516);
        assert!(read.iter().all(|c| KNOWN.iter().any(|&(name, ..)| name == c.name) || c.name == format!("{} {}", c.id, c.variant)));
        assert!(!read.iter().any(|c| (c.id, c.variant) == UNRELEASED));
    }

    #[test]
    fn a_list_that_isnt_the_known_one_is_refused() {
        let mut short = names();
        short.remove(100);
        assert!(paired(&short).is_none());
        let mut long = names();
        long.push("One more".into());
        assert!(paired(&long).is_none());
        let mut moved = names();
        let row = moved.remove(5);
        moved.insert(400, row);
        assert!(paired(&moved).is_none(), "the right count, one row out of place");
        assert!(paired(&[]).is_none());
    }

    #[test]
    fn every_trap_dolphin_lists_has_the_name_on_its_box() {
        let traps: Vec<_> = LISTED.into_iter().filter(|(id, _)| (210..220).contains(id)).collect();
        assert_eq!(traps.len(), 57);
        assert!(traps.iter().all(|&(id, variant)| crate::core::traps::box_name(id, variant).is_some()));
    }

    #[test]
    fn giants_figures_are_giants_own() {
        let giants: Vec<(u16, u16)> = of_giants().collect();
        assert_eq!(giants.len(), 94);
        assert!(giants.contains(&(112, 0x1206)), "Tree Rex");
        assert!(giants.contains(&(505, 0x0000)), "Terrabite, one of the four sidekicks given out with variant 0");
    }
}
