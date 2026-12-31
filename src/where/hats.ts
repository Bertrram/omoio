import type { SkylandersGame } from "../api";
import type { Listed, Place } from "./places.ts";

/// The hats, by the number on the figure (core/hats.rs).

type Hats = [number, ...Place[]][];

const AURIC = "Auric";
const HATTERSON = "Hatterson";
const WEARING = "Put a figure that already wears it on the portal.";
const NIGHTMARE = "Beat Kaos on Nightmare.";

/// Five are missing: 9, 18, 43, 44 and 45 were each in one console's version
/// only, and no source says how they were got.
const SPYRO: Hats = [
  [1, { level: "Battlefield", area: "No Man's Land", gate: ["undead"] }],
  [2, { level: "Leviathan Lagoon", area: "Plank Walk", gate: ["water"] }],
  [3, { level: "Troll Warehouse", area: "Isolation Cells", gate: ["life"] }],
  [4, { level: "Molekin Mine", area: "The Secret Claim", gate: ["tech"] }],
  [5, { level: "Goo Factory", area: "Potato Farm", gate: ["air"] }],
  [7, { level: "Sky Schooner Docks", area: "Propeller Farm", gate: ["undead"] }],
  [8, { level: "Falling Forest", area: "The Acorn Stash", gate: ["earth"] }],
  [10, { level: "Stormy Stronghold", area: "Sky Ramparts", gate: ["air"] }],
  [11, { level: "Stonetown", area: "Wayward Town", gate: ["life"] }],
  [12, { level: "Shattered Island", area: "Turtle Hideout", gate: ["magic"] }],
  [13, { level: "Goo Factory", area: "Twenty Stone Defense", gate: ["fire"] }],
  [14, { level: "Shattered Island", area: "Floating Mills", gate: ["tech"] }],
  [15, { level: "Crawling Catacombs", area: "Chamber of Eyes", gate: ["undead"] }],
  [16, { level: "Perilous Pastures", area: "Ancient Stones", gate: ["water"] }],
  [17, { level: "Cadaverous Crypt", area: "The Dark Retreat", gate: ["earth"] }],
  [19, { level: "Lair of Kaos", area: "Alternate Ends", gate: ["magic"] }],
  [20, { level: "Dark Water Cove", area: "Watery Graves", gate: ["water"] }],
  [22, { level: "Perilous Pastures", area: "Bleating Highlands", gate: ["tech"] }],
  [23, { level: "Creepy Citadel", area: "Tomb of Stones", gate: ["air"] }],
  [25, { level: "Lava Lakes Railway", area: "Fiery Depths", gate: ["fire"] }],
  [26, { level: "Crystal Eye Castle", area: "Secret Tower", gate: ["undead"] }],
  [27, { level: "Stormy Stronghold", gate: ["life"], spot: "Near the start of the level." }],
  [28, { level: "Cadaverous Crypt", area: "Maze of Skulls", gate: ["tech"] }],
  [29, { level: "Sky Schooner Docks", area: "Kaw's Islands", gate: ["earth"] }],
  [31, { level: "Treetop Terrace", area: "Ancient Trunk", gate: ["magic"] }],
  [32, { level: "Oilspill Island", area: "The Refinery", gate: ["fire"] }],
  [33, { level: "Shattered Island", area: "Whirlpool Falls", gate: ["water"] }],
  [34, { level: "Troll Warehouse", area: "Lava Refuge", gate: ["fire"] }],
  [36, { level: "Dark Water Cove", area: "Lost Rigger's Cove", gate: ["magic"] }],
  [37, { level: "Crystal Eye Castle", area: "Puzzle Pit", gate: ["earth"] }],
  [38, { level: "Quicksilver Vault", area: "Dimensional Rifts", gate: ["life"] }],
  [39, { level: "Arkeyan Armory", area: "Pandoran Gift Shop", gate: ["air"] }],
];

/// The eight in Spyro's Adventure's four extra levels, which Giants has too.
const EXTRA_LEVELS: Hats = [
  [6, { level: "Pirate Seas", area: "Pirate Training Grounds" }],
  [21, { level: "Darklight Crypt", area: "Forest Walk" }],
  [24, { level: "Dragon's Peak", area: "Elder Dragon Throne" }],
  [30, { level: "Dragon's Peak", area: "Obstacle Course" }],
  [35, { level: "Empire of Ice", area: "Ice Crater Lake", gate: ["undead"] }],
  [40, { level: "Darklight Crypt", area: "Beyond the Maze" }],
  [41, { level: "Pirate Seas", area: "Fountain Square" }],
  [42, { level: "Empire of Ice", area: "The Pits" }],
];

const GIANTS: Hats = [
  [48, { level: "The Oracle", area: "Titan's Digs", spot: "Pick the Reward of Knowledge at the end of the trials." }],
  [49, { level: "Secret Vault of Secrets", area: "Vault Inner Workings", gate: ["tech"] }],
  [50, { level: "Glacier Gully", area: "Phoenix Rising", gate: ["fire"] }],
  [51, { level: "Kaos' Kastle", area: "The Ethereal Ballroom", gate: ["magic"] }],
  [52, { level: "Cutthroat Carnival", area: "Swirling Vista", gate: ["air"] }],
  [53, { level: "Cutthroat Carnival", area: "Undead Wastes", gate: ["undead"] }],
  [55, { level: "Time of the Giants", area: "Cursed Construction", gate: ["undead"], spot: "Past the floor spikes." }],
  [56, { level: "Rumbletown", area: "Stink Breeze Point", gate: ["undead"], spot: "A Giant breaks the wall in front of it." }],
  [57, { level: "Junkyard Isles", area: "Under Mines", gate: ["earth"], spot: "The key further in opens the gate off the first room." }],
  [58, { level: "Glacier Gully", area: "Magical Happening", gate: ["magic"] }],
  [59, { level: "Secret Vault of Secrets", area: "Vault Access Area" }],
  [61, { level: "Drill-X's Big Rig", area: "Spore Works", gate: ["life"] }],
  [62, { level: "Aerial Attack!", area: "Fishy River Grotto", gate: ["water"] }],
  [65, { level: "Drill-X's Big Rig", area: "Rock Works", gate: ["earth"] }],
  [66, { level: "Time of the Giants", area: "Windy Work Site", gate: ["air"], spot: "Bounce up, pass the air jets and drop off the far side." }],
  [67, { level: "Molekin Mountain", area: "The Cleft of Bone", gate: ["undead"] }],
  [68, { level: "Autogyro Adventure", area: "Neverending Falls", gate: ["water"] }],
  [70, { level: "Rumbletown", area: "Shadow Grove", gate: ["life"], spot: "At the far end." }],
  [73, { level: "Wilikin Village", area: "Evie's Puzzle Place" }],
  [74, { level: "Autogyro Adventure", area: "Hidden Crypt" }],
  [75, { level: "Aerial Attack!", area: "Freewind Flats", gate: ["air"] }],
  [77, { level: "Troll Home Security", area: "Secret Cave" }],
  [78, { level: "Kaos' Kastle", area: "Forgotten Sepulcher" }],
  [79, { level: "Wilikin Village", area: "The Mud Flats", gate: ["earth"] }],
  [80, { level: "Molekin Mountain", area: "Mechinarium", gate: ["tech"] }],
  [81, { level: "The Oracle", area: "Trial of Strength: Power" }],
  [84, { level: "Time of the Giants", area: "Zucchini Grotto", gate: ["life"], spot: "Take the left path and cross on the turtle." }],
  [85, { level: "Lost City of Arkus", area: "Water Cliff Terrace", gate: ["water"] }],
  [86, { level: "Bringing Order to Kaos!", area: "Golem's Retreat", gate: ["earth"] }],
  [87, { level: "Junkyard Isles", area: "Boiling Cavern", gate: ["fire"], spot: "Across the lava." }],
  [88, { level: "Lost City of Arkus", area: "Batterson's Stovetop" }],
  [89, { level: "Troll Home Security", area: "Circle Run House" }],
  [90, { level: "Bringing Order to Kaos!", area: "Magician's Lighthouse", gate: ["magic"] }],
  [92, { task: NIGHTMARE }],
  [94, { quests: 3 }],
  [95, { quests: 6 }],
  [96, { quests: 9 }],
];

const DREAD_YACHT = "The Dread-Yacht";

/// Auric's shop in each level of Giants: the hat and its price.
const GIANTS_SHOPS: [level: string, ...hats: [number, number][]][] = [
  [DREAD_YACHT, [18, 120], [44, 120], [45, 120]],
  ["Junkyard Isles", [22, 125], [32, 125], [91, 125]],
  ["Rumbletown", [10, 250], [16, 250], [72, 250]],
  ["Cutthroat Carnival", [12, 350], [27, 320]],
  ["Glacier Gully", [7, 400], [11, 450]],
  ["Secret Vault of Secrets", [3, 500], [20, 550]],
  ["Wilikin Village", [23, 600], [26, 600]],
  ["Troll Home Security", [31, 850], [37, 750]],
  ["Kaos' Kastle", [64, 900]],
  ["Aerial Attack!", [5, 1000], [13, 1000]],
  ["Drill-X's Big Rig", [1, 1000], [15, 1000]],
  ["Molekin Mountain", [34, 1100], [93, 1300]],
  ["The Oracle", [28, 1200], [36, 800]],
  ["Autogyro Adventure", [14, 1200]],
  ["Lost City of Arkus", [2, 1000], [19, 1200]],
  ["Bringing Order to Kaos!", [38, 2500], [39, 2000], [83, 1800]],
];

/// Sold in the ship's own shop. No source has the prices.
const ON_THE_SHIP = [4, 8, 9, 17, 25, 29, 33, 43, 46, 82];

const WOODBURROW = "Woodburrow";
export const TUK = "Tuk's Emporium";

const SWAP_FORCE: Hats = [
  [97, { level: "Cascade Glade", zone: "sneak", zoneName: "Area Fifty Tree" }],
  [98, { level: "Cascade Glade", zone: "bounce", zoneName: "Sunny Heights" }],
  [99, { level: "Mount Cloudbreak", area: "Tangled Thicket", zone: "rocket", zoneName: "Forest Flyby" }],
  [100, { task: "Finish the story on Nightmare." }],
  [101, { level: "Mudwater Hollow", area: "Froghollow Fishin' Pond", zone: "rocket", zoneName: "Tree Scraping", spot: "The zone is on the path round the water." }],
  [102, { level: "Mudwater Hollow", zone: "spin", zoneName: "Marbled Gardens" }],
  [103, { level: "Mount Cloudbreak", gate: ["life"], spot: "Near the start of the level." }],
  [104, { level: "Rampant Ruins", gate: ["earth"], spot: "To the right as you enter Simian Throne Room." }],
  [105, { level: "Rampant Ruins", zone: "bounce", zoneName: "Lonely Springs" }],
  [106, { level: "Iron Jaw Gulch", zone: "teleport", zoneName: "Hourglass Blink" }],
  [107, { level: "Iron Jaw Gulch", gate: ["air", "tech"], spot: "In Impenetrable Fort, after the first airship." }],
  [108, { level: "Motleyville", gate: ["fire"], spot: "Left of the first ledge after the mine cart ride." }],
  [109, { level: "Motleyville", zone: "spin", zoneName: "Twisted Towers" }],
  [110, { level: "Twisty Tunnels", zone: "bounce", zoneName: "Parched Heights" }],
  [111, { level: "Twisty Tunnels", gate: ["water"], spot: "To the left as you enter Serene Walkway." }],
  [112, { level: "Boney Islands", zone: "rocket", zoneName: "Ice Cold Flying", spot: "The zone is outside the Security Hutch." }],
  [113, { level: "Boney Islands", gate: ["magic"], spot: "After the fight with the Loose Cannons." }],
  [114, { level: "Winter Keep", gate: ["air", "life"], spot: "To the left at Hibernal Harbor." }],
  [115, { level: "Winter Keep", zone: "speed", zoneName: "Wind Whipped!" }],
  [116, { level: "Frostfest Mountains", zone: "dig", zoneName: "Glacial Descent" }],
  [117, { level: "Frostfest Mountains", gate: ["air"], spot: "Across the ice floes at Ice Break Atolls." }],
  [118, { level: "Fantasm Forest", gate: ["tech"], spot: "At Fantasm Beach, after the Missile Mauler." }],
  [119, { level: "Sheep Wreck Island", gate: ["undead"] }],
  [120, { level: "Sheep Wreck Island", zone: "sneak", zoneName: "Wool Over Their Eyes" }],
  [121, { level: "Kaos' Fortress", gate: ["water"], spot: "Up the steps in Flooded Containments, where the goo rises. Mister Chompy guards it." }],
  [123, { level: "Sheep Wreck Island", gate: ["fire", "undead"] }],
  [126, { level: "Tower of Time", gate: ["water", "life"] }],
  [127, { level: "Tower of Time", gate: ["tech"] }],
  [129, { level: "Mount Cloudbreak", zone: "dig", zoneName: "Spiky Pit" }],
  [130, { level: "Cascade Glade", gate: ["undead"], spot: "After Spelunk Shallow. Win Skully's top hat back." }],
  [133, { figure: "UFO Hat" }],
  [143, { level: WOODBURROW, spot: "On the short path behind you at the start, away from Rufus." }],
  [147, { level: WOODBURROW, spot: "Climb the mushroom stairs and jump into the pool. On the Wii it's at the top of the tree." }],
  [152, { figure: "Springtime Trigger Happy" }],
  [153, { figure: "Jolly Bumble Blast" }],
  [154, { figure: "Kickoff Countdown" }],
];

/// SWAP Force's shop: the hat, its price and the rank it takes, 0 for none.
const TUKS: [number, number, number][] = [
  [1, 1000, 26], [2, 1000, 26], [3, 500, 12], [4, 550, 16], [5, 1100, 32], [6, 900, 24], [7, 400, 12], [8, 600, 16],
  [9, 200, 2], [10, 250, 6], [11, 700, 18], [12, 250, 6], [13, 1000, 28], [14, 200, 4], [15, 500, 12], [16, 300, 8],
  [17, 550, 14], [18, 250, 6], [19, 1200, 32], [20, 550, 14], [21, 1000, 26], [22, 200, 2], [23, 600, 16], [24, 1100, 28],
  [25, 1800, 40], [26, 700, 18], [27, 320, 10], [28, 1200, 32], [29, 200, 2], [30, 2500, 44], [31, 850, 22], [32, 200, 4],
  [33, 200, 4], [34, 1100, 28], [35, 1600, 40], [36, 800, 22], [37, 750, 20], [38, 2500, 60], [39, 2000, 40], [40, 750, 20],
  [41, 750, 22], [42, 750, 20], [43, 200, 2], [44, 200, 4], [45, 200, 2], [46, 1500, 38], [48, 1100, 28], [49, 750, 20],
  [50, 1000, 28], [51, 1300, 34], [52, 250, 6], [53, 750, 22], [55, 300, 10], [56, 300, 8], [57, 300, 10], [58, 200, 0],
  [59, 900, 30], [61, 600, 16], [62, 1500, 38], [64, 900, 24], [65, 1200, 34], [66, 300, 8], [67, 1000, 24], [68, 1200, 32],
  [70, 750, 18], [72, 250, 6], [73, 500, 14], [74, 2000, 40], [75, 1500, 38], [77, 2200, 42], [78, 1000, 24], [79, 500, 14],
  [80, 2100, 40], [81, 1600, 40], [82, 2500, 50], [83, 1800, 40], [84, 350, 10], [85, 900, 24], [86, 1500, 38], [87, 400, 12],
  [88, 300, 8], [89, 650, 18], [90, 1000, 26], [91, 200, 4], [92, 4700, 65], [93, 1300, 34], [94, 1500, 34], [95, 1500, 38],
  [96, 2200, 42], [122, 3500, 55], [124, 400, 5], [125, 500, 0], [128, 1200, 36], [131, 9500, 80], [132, 2000, 30], [134, 3500, 60],
  [135, 3500, 17], [136, 3500, 18], [137, 3500, 50], [138, 4500, 55], [139, 4000, 75], [140, 4000, 70], [141, 3500, 56], [142, 3000, 42],
  [144, 3000, 46], [145, 3200, 47], [146, 6000, 75], [148, 2500, 36], [149, 1900, 30], [150, 3500, 48], [151, 2800, 42],
];

export const ACADEMY = "Skylanders Academy";

const TRAP_TEAM: Hats = [
  [133, { figure: "UFO Hat" }],
  [155, { level: "Lair of the Golden Queen", quest: { name: "Remote Location", villain: "Bad Juju", giver: "Glumshanks" }, spot: "He is past the falling tiles by Cali." }],
  [156, { level: "The Ultimate Weapon", area: "Power Re-Router", gate: ["dark"] }],
  [157, { level: "The Ultimate Weapon", area: "The Balloon Return", gate: ["tech"] }],
  [158, { level: "Soda Springs", area: "Zero Calorie Cavern", gate: ["tech"] }],
  [159, { level: "The Golden Desert", area: "The Earthen Alcove", gate: ["earth"] }],
  [160, { level: "Phoenix Psanctuary", area: "Fan Wing Thermals", gate: ["air"] }],
  [161, { level: "Rainfish Riviera", area: "Barnacle Shoal", gate: ["earth"] }],
  [162, { level: "Monster Marsh", area: "Sleepy Village", quest: { name: "Outhouse Back In-House", villain: "Fisticuffs", giver: "Smeekens" } }],
  [163, { level: "Wilikin Workshop", area: "Toy Returns", gate: ["undead"], spot: "Clear three rooms of enemies." }],
  [164, { level: "Chef Zeppelin", area: "Oven", gate: ["fire"] }],
  [165, { level: "Operation: Troll Rocket Steal", quest: { name: "Onward Wilikin Soldiers", villain: "Krankenstein", giver: "Wooster" }, spot: "He is up the ramp by the Earth gate." }],
  [166, { level: "Mirror of Mystery", area: "Lazy Lookout", gate: ["life"] }],
  [167, { level: "Operation: Troll Rocket Steal", area: "Factory Power Plant", gate: ["tech"] }],
  [168, { level: "Nightmare Express", quest: { name: "Statue of Limitations", villain: "Trolling Thunder", giver: "Da Pinchy", hatIn: "Suspended Island Ruin" } }],
  [169, { level: "Phoenix Psanctuary", area: "Rain Flower Grotto", gate: ["water"] }],
  [170, { level: "Monster Marsh", area: "Spirestone Crypt", gate: ["undead"] }],
  [171, { level: "Nightmare Express", area: "Vertical Challenge", gate: ["tech"] }],
  [172, { level: "Wilikin Workshop", area: "Safe Toy Disposal", gate: ["magic"] }],
  [174, { level: "Mystic Mill", quest: { name: "Mission: Demolition", villain: "Bomb Shell", giver: "Rizzo" } }],
  [175, { level: "Mirror of Mystery", area: "Contemplation Cascades", gate: ["water"] }],
  [176, { level: "Chompy Mountain", area: "Undead Vista", gate: ["undead"], spot: "Solve the lock puzzle." }],
  [177, { level: "Chef Zeppelin", area: "Peculiarity of Light", gate: ["light"] }],
  [178, { level: "The Future of Skylands", area: "Museum of Important Rockers", gate: ["light"] }],
  [179, { level: "Nightmare Express", area: "Mystical Recess", gate: ["magic"] }],
  [180, { level: "Soda Springs", area: "Melon Flavor Farm", gate: ["life"] }],
  [181, { level: "Mystic Mill", gate: ["life"], spot: "In the plant processing building." }],
  [182, { level: "Operation: Troll Rocket Steal", area: "Mabu Main Base", quest: { name: "Paging Dr. Bone Chompy", villain: "Bone Chompy", giver: "Buzz" } }],
  [183, { level: ACADEMY, shop: AURIC, price: 200, after: 7 }],
  [184, { level: "Chompy Mountain", area: "Overgrown Ramparts", quest: { name: "Need More Than Singing", villain: "Bruiser Cruiser", giver: "Brady" } }],
  [185, { level: "Phoenix Psanctuary", area: "Paradise Highway", quest: { name: "Family Reunion", villain: "Buzzer Beak", giver: "Buzz" } }],
  [186, { level: "Telescope Towers", area: "Grinding Gears", gate: ["tech"] }],
  [187, { level: "Lair of the Golden Queen", area: "Cradle of the Four Winds", gate: ["air"] }],
  [188, { level: "Skyhighlands", area: "The Waterworks", gate: ["water"], spot: "Raise the water with the buttons." }],
  [189, { level: "Lair of the Golden Queen", area: "The Evershifting Abyss", gate: ["magic"] }],
  [190, { level: "Secret Sewers of Supreme Stink", quest: { name: "I'm With the Band", villain: "Pain-yatta", giver: "Bag O' Bones" } }],
  [191, { level: "Telescope Towers", area: "The Magic Frame Game", gate: ["magic"] }],
  [192, { level: "Rainfish Riviera", area: "Fish Bone's Retreat", gate: ["undead"] }],
  [193, { level: "Know-It-All Island", area: "The Weighting Room", gate: ["earth"] }],
  [194, { level: "Secret Sewers of Supreme Stink", area: "Aqua Deck", gate: ["water"] }],
  [195, { level: "Time Town", quest: { name: "Diorama Drama", villain: "Dr. Krankcase", giver: "Leyland", hatIn: "Wayward Cog Storage" } }],
  [196, { level: "Know-It-All Island", area: "Enchanted Forest", gate: ["life"] }],
  [197, { level: "Rainfish Riviera", quest: { name: "Submarine Bros 4 Life", villain: "Brawlrus", giver: "Argle Bargle" }, spot: "The hat is inside the submarine." }],
  [198, { level: ACADEMY, shop: AURIC, price: 50, after: 2 }],
  [199, { level: "Operation: Troll Rocket Steal", area: "Crawler Canyon", gate: ["earth"] }],
  [200, { level: ACADEMY, shop: AURIC, price: 500, after: 13 }],
  [201, { level: "Secret Sewers of Supreme Stink", area: "Inner Headworks", gate: ["fire"], spot: "Collect two keys." }],
  [202, { level: "Soda Springs", area: "Carbonated Plant", gate: ["water"] }],
  [203, { level: "The Future of Skylands", area: "Mini Sun", gate: ["fire"] }],
  [204, { level: "Chef Zeppelin", area: "Tail Winds", gate: ["air"] }],
  [205, { level: "Mystic Mill", area: "Fire Falls", gate: ["fire"] }],
  [206, { level: "Telescope Towers", area: "Waterfall Fall", gate: ["water"] }],
  [207, { level: "Skyhighlands", area: "Greenhouse", gate: ["life"] }],
  [208, { level: ACADEMY, shop: AURIC, price: 500, after: 13 }],
  [209, { level: ACADEMY, shop: AURIC, price: 200, after: 7 }],
  [210, { level: ACADEMY, shop: AURIC, price: 200, after: 7 }],
  [211, { level: "Time Town", area: "Broken Toe Plateau", gate: ["earth"], spot: "Dig past the waterfall with the pickaxe." }],
  [212, { level: "The Golden Desert", area: "The Windy Watch", gate: ["air"] }],
  [213, { level: "Chompy Mountain", area: "Crystal Caves", gate: ["magic"] }],
  [214, { level: ACADEMY, shop: AURIC, price: 500, after: 13 }],
  [
    215,
    { level: "Soda Springs", area: "Secret Ingredients", spot: "Behind Traptanium crystals, which only a Trap Master breaks." },
    { level: ACADEMY, shop: AURIC, price: 500, after: 13 },
  ],
  [216, { level: "The Ultimate Weapon", task: NIGHTMARE }],
  [217, { level: "Midnight Museum", area: "Aylis' Arcane Archive", gate: ["magic"] }],
  [218, { level: "Midnight Museum", quest: { name: "Crown Without a King", villain: "Night Shade", giver: "Tessa" } }],
  [219, { level: "Sunscraper Spire", area: "Crystal Cavern", gate: ["earth"] }],
  [220, { level: "Midnight Museum", area: "The Lantern Bower", gate: ["light"] }],
  [221, { level: "Monster Marsh", area: "Dark Hollow", gate: ["dark"] }],
  [222, { level: "Sunscraper Spire", area: "First Quarter Island", quest: { name: "Buzz Has a Hat?", villain: "Luminous", giver: "Buzz" } }],
  [223, { level: "The Future of Skylands", area: "Containment Corner", quest: { name: "An Inconvenience of Imps", villain: "Wolfgang", giver: "Q.U.I.G.L.E.Y." } }],
  [224, { level: ACADEMY, arena: "Dreamquake" }],
  [225, { level: ACADEMY, shop: AURIC, price: 25000, after: 2 }],
  [226, { level: "The Ultimate Weapon", task: "Beat Kaos on Hard or Nightmare." }],
  [227, { level: ACADEMY, shop: AURIC, price: 500, after: 13 }],
  [228, { level: ACADEMY, arena: "Quicksand Coliseum" }],
  [229, { level: ACADEMY, shop: AURIC, price: 200, after: 7 }],
  [230, { level: ACADEMY, arena: "Brock's Rumble Clubhouse" }],
  [232, { level: ACADEMY, task: "Finish all 100 waves of the Kaos Doom Challenge." }],
  [233, { level: ACADEMY, arena: "Phoenix Nest" }],
  [234, { level: ACADEMY, arena: "Drain of Sorrows" }],
  [235, { level: "Sunscraper Spire", area: "Chamber of Dark Energy", gate: ["dark"] }],
  [236, { level: ACADEMY, arena: "Exhaust Junction" }],
  [237, { level: ACADEMY, shop: AURIC, price: 50, after: 2 }],
  [238, { level: "The Ultimate Weapon", task: "Beat Kaos on any difficulty." }],
  [239, { level: "The Ultimate Weapon", task: "Beat Kaos on Medium or harder." }],
  [240, { rank: 10 }],
  [241, { rank: 14 }],
  [242, { rank: 25 }],
  [243, { level: "Know-It-All Island", area: "Shadowy Sanctum", gate: ["dark"] }],
  [244, { rank: 22 }],
  [245, { rank: 5 }],
  [246, { level: "Mirror of Mystery", area: "Pawn Shop", spot: "Beat Strawberry at Skystones Smash." }],
  [247, { level: "Nightmare Express", quest: { name: "Grand Theft Plan", villain: "Lob Goblin", giver: "Peebs", hatIn: "Underground Ruins" } }],
  [248, { rank: 30 }],
  [249, { rank: 40 }],
  [250, { level: ACADEMY, shop: AURIC, price: 1000, after: 15 }],
  [251, { rank: 37 }],
  [252, { rank: 18 }],
  [253, { rank: 34 }],
];

/// The earlier games' hats Hatterson sells at Trap Team's Academy.
const HATTERSONS: [number, number][] = [
  [6, 250], [7, 100], [8, 100], [10, 25], [19, 500], [22, 25], [24, 100], [32, 25], [34, 250], [38, 500],
  [50, 500], [53, 100], [58, 25], [59, 100], [65, 250], [66, 25], [74, 500], [78, 250], [79, 100], [87, 25],
];

/// The hats Trap Team knows and never gives: these runs of numbers, and 173,
/// which only its 3DS version has.
const NEVER_GIVEN: [first: number, last: number][] = [
  [1, 5], [9, 9], [11, 18], [20, 21], [23, 23], [25, 31], [33, 33], [35, 37], [39, 46], [48, 49], [51, 52], [55, 57], [61, 62], [64, 64],
  [67, 68], [70, 70], [72, 73], [75, 75], [77, 77], [80, 86], [88, 132], [134, 151], [173, 173],
];
const NOT_HERE: Place = { task: `Not found in this game. ${WEARING}` };

const RANDOM: Place = { task: "Mostly luck: chests and presents in any level, the Wishing Well or the Academy's store." };

/// The few of SuperChargers' that aren't left to luck.
const SUPERCHARGERS: Hats = [
  [133, { figure: "UFO Hat" }, RANDOM],
  [152, { figure: "Springtime Trigger Happy" }],
  [153, { figure: "Jolly Bumble Blast" }],
  [154, { figure: "Kickoff Countdown" }],
  [279, { task: "Beat Kaos at Skystones." }],
];

const IN_IMAGINATORS: Place = { task: "Hats can't be changed in this game. A figure keeps the one it wore in an earlier game." };

const listed = (hats: Hats, ...rest: Place[]): Listed => ({ each: new Map(hats.map(([hat, ...places]) => [hat, places])), rest });

const spyro = listed([...SPYRO, ...EXTRA_LEVELS]);
const giants = listed([
  ...GIANTS,
  ...EXTRA_LEVELS,
  ...GIANTS_SHOPS.flatMap(([level, ...hats]) => hats.map(([hat, price]): Hats[number] => [hat, { level, shop: AURIC, price }])),
  ...ON_THE_SHIP.map((hat): Hats[number] => [
    hat,
    { level: DREAD_YACHT, shop: HATTERSON, spot: "The shop opens once the treasure from Kaos' Kastle is on the ship." },
  ]),
]);
const swapforce = listed([
  ...SWAP_FORCE,
  ...TUKS.map(([hat, price, rank]): Hats[number] => [hat, { level: WOODBURROW, shop: TUK, price, ...(rank && { rank }) }]),
]);
const trapteam = listed([
  ...TRAP_TEAM,
  ...HATTERSONS.map(([hat, price]): Hats[number] => [
    hat,
    { level: ACADEMY, shop: HATTERSON, price, spot: "The shop opens after Hood Sickle's quest there." },
    { task: WEARING },
  ]),
  ...NEVER_GIVEN.flatMap(([first, last]) => Array.from({ length: last - first + 1 }, (_, at): Hats[number] => [first + at, NOT_HERE])),
]);

/// The one of the five without a place in Spyro's Adventure that is the Wii
/// version's, the only one whose saves Omoio can read.
const THE_WIIS = 45;

/// Whether what the game never gives is in another version of it.
export const inOneVersion = (game: SkylandersGame) => game === "spyro";

/// Whether the game gives the hat at all, by whether there is a place for it.
/// Trap Team knows the hats of the games before it, but only a figure that
/// wears one brings it along.
export function isGivenIn(game: SkylandersGame, hat: number): boolean {
  const { each, rest } = HATS[game];
  const places = each.get(hat) ?? rest;
  return (places.length > 0 && !places.includes(NOT_HERE)) || (inOneVersion(game) && hat === THE_WIIS);
}

export const HATS: Record<SkylandersGame, Listed> = {
  spyro,
  giants,
  swapforce,
  trapteam,
  superchargers: listed(SUPERCHARGERS, RANDOM),
  imaginators: listed([], IN_IMAGINATORS),
};
