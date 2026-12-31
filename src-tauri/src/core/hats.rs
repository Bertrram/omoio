//! The hats a Skylander can wear, by the number the games keep on its
//! figure. The numbers and names are facts two independent notes on the
//! figures agree on: NefariousTechSupport's Runes and the SkylanderEditor
//! (both read 22 December 2026). They name 152 to 154 and 230 differently, so
//! those go by SWAP Force's and SuperChargers' own lists (read 31 December
//! 2026). Trap Team calls 230 Wizard Hat, as it does 39. The numbers no game
//! uses are left out, so such a hat isn't shown.

pub fn name(hat: u16) -> Option<&'static str> {
    HATS.iter().find(|(number, _)| *number == hat).map(|(_, name)| *name)
}

/// Every hat in the list, by number.
pub fn all() -> impl Iterator<Item = (u16, &'static str)> {
    HATS.iter().copied()
}

#[rustfmt::skip]
const HATS: &[(u16, &str)] = &[
    (1, "Combat Hat"), (2, "Napoleon Hat"), (3, "Spy Gear"), (4, "Miner Hat"), (5, "General's Hat"),
    (6, "Pirate Hat"), (7, "Propeller Cap"), (8, "Coonskin Cap"), (9, "Straw Hat"), (10, "Fancy Hat"),
    (11, "Top Hat"), (12, "Viking Helmet"), (13, "Spiked Hat"), (14, "Anvil Hat"), (15, "Beret"),
    (16, "Birthday Hat"), (17, "Bone Head"), (18, "Bowler Hat"), (19, "Wabbit Ears"), (20, "Tropical Turban"),
    (21, "Chef Hat"), (22, "Cowboy Hat"), (23, "Rocker Hair"), (24, "Royal Crown"), (25, "Lil' Devil"),
    (26, "Eye Hat"), (27, "Fez"), (28, "Crown of Light"), (29, "Jester Hat"), (30, "Winged Hat"),
    (31, "Moose Hat"), (32, "Plunger Head"), (33, "Pan Hat"), (34, "Rocket Hat"), (35, "Santa Hat"),
    (36, "Tiki Hat"), (37, "Trojan Helmet"), (38, "Unicorn Hat"), (39, "Wizard Hat"), (40, "Pumpkin Hat"),
    (41, "Pirate Doo Rag"), (42, "Cossack Hat"), (43, "Flower Hat"), (44, "Balloon Hat"),
    (45, "Happy Birthday!"), (46, "Vintage Baseball Cap"), (48, "Bowling Pin Hat"), (49, "Officer Cap"),
    (50, "Firefighter Helmet"), (51, "Graduation Hat"), (52, "Lampshade Hat"), (53, "Mariachi Hat"),
    (55, "Paper Fast Food Hat"), (56, "Pilgrim Hat"), (57, "Police Siren Hat"), (58, "Purple Fedora"),
    (59, "Archer Hat"), (61, "Safari Hat"), (62, "Sailor Hat"), (64, "Dancer Hat"), (65, "Traffic Cone Hat"),
    (66, "Turban"), (67, "Battle Helmet"), (68, "Bottle Cap Hat"), (70, "Carrot Hat"), (72, "Elf Hat"),
    (73, "Fishing Hat"), (74, "Future Hat"), (75, "Nefertiti"), (77, "Pants Hat"), (78, "Princess Hat"),
    (79, "Toy Soldier Hat"), (80, "Trucker Hat"), (81, "Umbrella Hat"), (82, "Showtime Hat"),
    (83, "Caesar Hat"), (84, "Flower Fairy Hat"), (85, "Funnel Hat"), (86, "Scrumshanks Hat"),
    (87, "Biter Hat"), (88, "Atom Hat"), (89, "Sombrero"), (90, "Rasta Hat"), (91, "Kufi Hat"),
    (92, "Knight Helm"), (93, "Dangling Carrot Hat"), (94, "Bronze Top Hat"), (95, "Silver Top Hat"),
    (96, "Gold Top Hat"), (97, "Rain Hat"), (98, "The Outsider"), (99, "Greeble Hat"), (100, "Volcano Hat"),
    (101, "Boater Hat"), (102, "Stone Hat"), (103, "Stovepipe Hat"), (104, "Boonie Hat"),
    (105, "Sawblade Hat"), (106, "Zombeanie Hat"), (107, "Gaucho Hat"), (108, "Roundlet Hat"),
    (109, "Capuchon"), (110, "Tricorn Hat"), (111, "Peacock Hat"), (112, "Bearskin Cap"),
    (113, "Fishbone Hat"), (114, "Ski Cap"), (115, "Crown of Frost"), (116, "Four Winds Hat"),
    (117, "Beacon Hat"), (118, "Flower Garland"), (119, "Tree Branch"), (120, "Aviator's Cap"),
    (121, "Asteroid Hat"), (122, "Crystal Hat"), (123, "Creepy Helm"), (124, "Fancy Ribbon"),
    (125, "Deely Boppers"), (126, "Beanie"), (127, "Leprechaun Hat"), (128, "Shark Hat"),
    (129, "Life Preserver Hat"), (130, "Glittering Tiara"), (131, "Great Helm"), (132, "Space Helmet"),
    (133, "UFO Hat"), (134, "Whirlwind Diadem"), (135, "Obsidian Helm"), (136, "Lilypad Hat"),
    (137, "Crown of Flames"), (138, "Runic Headband"), (139, "Clockwork Hat"), (140, "Cactus Hat"),
    (141, "Skullhelm"), (142, "Gloop Hat"), (143, "Puma Hat"), (144, "Elephant Hat"), (145, "Tiger Skin Cap"),
    (146, "Teeth Top Hat"), (147, "Turkey Hat"), (148, "Eyefro"), (149, "Bacon Bandana"),
    (150, "Awesome Hat"), (151, "Card Shark Hat"), (152, "Springtime Hat"), (153, "Jolly Hat"),
    (154, "Kickoff Hat"), (155, "Beetle Hat"), (156, "Brain Hat"),
    (157, "Brainiac Hat"), (158, "Bucket Hat"), (159, "Desert Crown"), (160, "Ceiling Fan Hat"),
    (161, "Imperial Hat"), (162, "Clown Classic Hat"), (163, "Clown Bowler Hat"), (164, "Colander Hat"),
    (165, "Kepi Hat"), (166, "Cornucopia Hat"), (167, "Cubano Hat"), (168, "Cycling Hat"),
    (169, "Daisy Crown"), (170, "Dragon Skull"), (171, "Outback Hat"), (172, "Lil' Elf Hat"),
    (173, "Generalissimo"), (174, "Garrison Hat"), (175, "Gondolier Hat"), (176, "Hunting Hat"),
    (177, "Juicer Hat"), (178, "Kokoshnik"), (179, "Medic Hat"), (180, "Melon Hat"), (181, "Mountie Hat"),
    (182, "Nurse Hat"), (183, "Palm Hat"), (184, "Paperboy Hat"), (185, "Parrot Nest"),
    (186, "Old-Time Movie Hat"), (187, "Classic Pot Hat"), (188, "Radar Hat"), (189, "Crazy Light Bulb Hat"),
    (190, "Rubber Glove Hat"), (191, "Rugby Hat"), (192, "Metal Fin Hat"), (193, "Sleuth Hat"),
    (194, "Shower Cap"), (195, "Bobby"), (196, "Hedgehog Hat"), (197, "Steampunk Hat"),
    (198, "Flight Attendant Hat"), (199, "Monday Hat"), (200, "Sherpa Hat"), (201, "Trash Lid"),
    (202, "Turtle Hat"), (203, "Extreme Viking Hat"), (204, "Scooter Hat"), (205, "Volcano Island Hat"),
    (206, "Synchronized Swimming Cap"), (207, "William Tell Hat"), (208, "Tribal Hat"), (209, "Rude Boy Hat"),
    (210, "Pork Pie Hat"), (211, "Alarm Clock Hat"), (212, "Batter Up Hat"), (213, "Horns Be With You"),
    (214, "Croissant Hat"), (215, "Weather Vane Hat"), (216, "Rainbow Hat"), (217, "Eye of Kaos Hat"),
    (218, "Bat Hat"), (219, "Light Bulb"), (220, "Firefly Jar"), (221, "Shadow Ghost Hat"),
    (222, "Lighthouse Beacon Hat"), (223, "Tin Foil Hat"), (224, "Night Cap"), (225, "Storm Hat"),
    (226, "Gold Arkeyan Helm"), (227, "Toucan Hat"), (228, "Pyramid Hat"), (229, "Miniature Skylands Hat"),
    (230, "Sorcerer Hat"),
    (232, "Candy Cane Hat"), (233, "Eggshell Hat"), (234, "Candle Hat"), (235, "Dark Helm"),
    (236, "Planet Hat"), (237, "Bellhop Hat"), (238, "Bronze Arkeyan Helm"), (239, "Silver Arkeyan Helm"),
    (240, "Raver Hat"), (241, "Shire Hat"), (242, "Mongol Hat"), (243, "Skipper Hat"),
    (244, "Medieval Bard Hat"), (245, "Wooden Hat"), (246, "Carnival Hat"), (247, "Coconut Hat"),
    (248, "Model Home Hat"), (249, "Ice Cream Hat"), (250, "Molekin Mountain Hat"), (251, "Sheepwrecked Hat"),
    (252, "Core of Light Hat"), (253, "Octavius Cloptimus Hat"), (260, "Dive Bomber Hat"),
    (261, "Sea Shadow Hat"), (262, "Burn-Cycle Header"), (263, "Reef Ripper Helmet"),
    (264, "Jet Stream Helmet"), (265, "Soda Skimmer Shower Cap"), (266, "Tomb Buggy Skullcap"),
    (267, "Stealth Stinger Beanie"), (268, "Shark Tank Topper"), (269, "Gold Rusher Cog Cap"),
    (270, "Splatter Splasher Spires"), (271, "Thump Trucker's Hat"), (272, "Buzz Wing Hat"),
    (273, "Shield Striker Helmet"), (274, "Sun Runner Spikes"), (275, "Hot Streak Headpiece"),
    (276, "Sky Slicer Hat"), (277, "Crypt Crusher Cap"), (278, "Mags Hat"), (279, "Kaos Krown"),
    (280, "Eon's Helm"),
];
