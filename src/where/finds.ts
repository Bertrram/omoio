import type { SkylandersGame } from "../api";
import { ACADEMY, TUK } from "./hats.ts";
import type { Listed, Place } from "./places.ts";

/// Trap Team's trinkets and the Legendary Treasures of four games, by the
/// numbers omoio-portraits gives them in `trinkets.json` and
/// `treasures.json`. They have no names here on purpose: those are the
/// player's own copy's to say.

type Finds = [number, Place][];

const auric = (price: number, after: number): Place => ({ level: ACADEMY, shop: "Auric", price, after });

/// By the trinket's place in the game's own list, the number the save has.
const TRAP_TEAMS_TRINKETS: Finds = [
  [0, { rank: 26 }],
  [1, { rank: 4 }],
  [2, { rank: 20 }],
  [3, auric(100, 2)],
  [4, { rank: 16 }],
  [5, { level: ACADEMY, area: "Courtyard Tower", after: 2, spot: "The button on the red carpet by the purple gate opens it." }],
  [6, { rank: 31 }],
  [7, { rank: 12 }],
  [8, auric(350, 9)],
  [9, { level: ACADEMY, area: "The Archives", after: 9, spot: "Drop down the second gap and take the two bounce pads." }],
  [10, { level: ACADEMY, area: "The Reading Room", after: 9, spot: "On top of a tall stack of books. Only a Mini gets in." }],
  [11, auric(100, 2)],
  [12, { level: ACADEMY, area: "Academy Defense Tower", after: 7, spot: "On the boxes to the left." }],
  [13, auric(100, 2)],
  [14, auric(100, 2)],
  [15, auric(100, 4)],
  [16, auric(600, 13)],
  [17, auric(100, 4)],
  [18, auric(350, 9)],
  [19, auric(350, 9)],
  [20, { rank: 23 }],
  [21, auric(100, 4)],
  [22, { rank: 7 }],
  [23, auric(100, 4)],
  [24, auric(350, 9)],
  [25, { rank: 33 }],
  [26, { level: ACADEMY, spot: "On the top floor of Persephone's Treehouse." }],
  [27, { rank: 38 }],
  [28, { level: ACADEMY, area: "Crystal Caverns", spot: "It opens once the treasure from Skyhighlands is in the Kitchen. Look by the waterfall." }],
  [29, { rank: 35 }],
  [30, { level: ACADEMY, after: 2, spot: "Through the fireplace next to Auric, which a button beside it opens." }],
  [31, { rank: 29 }],
  [32, { level: ACADEMY, spot: "Place the treasure from The Future of Skylands in the Game Room and use it." }],
];

/// By the place in the save, which goes by the game's own list of levels and
/// not by the story's.
const GIANTS: Finds = [
  [0, { level: "Drill-X's Big Rig", area: "Triple Piston Trouble", spot: "Drop from the moving platforms onto both buttons, then cross." }],
  [1, { level: "Kaos' Kastle", area: "East Gallery", spot: "Through the door next to Conlan." }],
  [2, { level: "Lost City of Arkus", area: "Hidden Ledge", spot: "Jump off where the big barrels fall." }],
  [3, { level: "Wilikin Village", area: "The Cliffside Path", spot: "A Giant rides on top of the moving blocks and lifts a boulder away." }],
  [4, { level: "Autogyro Adventure", area: "Cold Storage Area Z", spot: "Beat the Blaze Brewer." }],
  [5, { level: "Bringing Order to Kaos!", area: "Arkeyan Vault", spot: "Roll a Roboto-ball into the barrier across from the steps." }],
  [6, { level: "Cutthroat Carnival", area: "Batson's Summer House" }],
  [7, { level: "Molekin Mountain", area: "Trappe Hut", spot: "Behind Auric. The way round starts outside." }],
  [8, { level: "Time of the Giants", area: "The Planks", spot: "Drop off behind the barrels in the bottom right corner." }],
  [9, { level: "Glacier Gully", area: "Frozen Cactus Shrine", spot: "Take a bomb to the teleporter under the vases, for the building." }],
  [10, { level: "Secret Vault of Secrets", area: "Vault Approach", spot: "A teleporter is hidden under the vases on the right." }],
  [11, { level: "Troll Home Security", area: "Secret Cave", gate: ["water"], spot: "Beat Gurglefin at Skystones." }],
  [12, { level: "Junkyard Isles", area: "Forger's Basement", spot: "Behind the wall a bomb breaks." }],
  [13, { level: "The Oracle", spot: "In a reward room at the end of the trials." }],
  [14, { level: "Aerial Attack!", area: "Freewind Flats", gate: ["air"], spot: "Drop off the right side of the second island." }],
  [15, { level: "Rumbletown", area: "Watching Tower", spot: "Push the blocks into the gap and walk across." }],
];

/// By the number of the level.
const TRAP_TEAM: Finds = [
  [300, { level: "Phoenix Psanctuary", area: "Rump Feather Roost", spot: "After the Shrednaught, stand on the cage in the bottom right corner." }],
  [301, { level: "The Ultimate Weapon", area: "The Balloon Return", gate: ["tech"], spot: "Leave the circling platform at its lowest, onto the balloon towards the screen." }],
  [302, { level: "The Golden Desert", area: "The Dust Bowl", spot: "After the Chompy Worm, jump off the left edge." }],
  [303, { level: "Operation: Troll Rocket Steal", area: "Troll Base Entrance", spot: "Right of the catapult lever, through the wooden barricades." }],
  [304, { level: "Rainfish Riviera", area: "Bluster Squall Island", spot: "In the Traptanium crystal past the bridge you move." }],
  [305, { level: "Wilikin Workshop", area: "End of the Line" }],
  [306, { level: "Chef Zeppelin", area: "Main Counter Top", spot: "Jump off straight ahead, where there's no barrier." }],
  [307, { level: "Time Town", area: "Tower Approach", spot: "Ride the moving platform to the lower ledge." }],
  [308, { level: "Midnight Museum", area: "The Garden Tower", spot: "Go round the back before you use the door." }],
  [309, { level: "Secret Sewers of Supreme Stink", area: "Digestion Deck", spot: "Behind the green dots, past Flam Bam." }],
  [310, { level: "Telescope Towers", area: "Library Lock Out", spot: "Break every pile of books, and a platform comes up at the back." }],
  [311, { level: "Monster Marsh", area: "The Misty Marshes", spot: "Push the blocks off to the right and jump across them." }],
  [312, { level: "Skyhighlands", area: "Middle Defenses", spot: "On the platform next to Hawkmongous." }],
  [314, { level: "Know-It-All Island", area: "Windbag Woods", spot: "Where you fight Buzzer Beak." }],
  [316, { level: "Chompy Mountain", area: "Nort's Rescue", spot: "Through the fence on the right as you come in." }],
  [318, { level: "Mystic Mill", area: "Nature Bridges - West", spot: "At the end of the bridge puzzle." }],
  [319, { level: "Lair of the Golden Queen", area: "The Secret Vault" }],
  [320, { level: "Sunscraper Spire", area: "Crystal Chasm", spot: "Fall back down with a lit bomb and throw it at the cracked wall." }],
  [325, { level: "Nightmare Express", area: "Underground Ruins", spot: "In the cage. Throw a bomb at it." }],
  [326, { level: "The Future of Skylands", area: "Containment Corner", spot: "Put the metal bridge across from Q.U.I.G.L.E.Y. and take the super bounce pad." }],
  [327, { level: "Mirror of Mystery", area: "Rainbow Rockside", spot: "Jump off the edge to the left of the farm." }],
];

const tuk = (price: number, rank: number): Place => ({ level: "Woodburrow", shop: TUK, price, rank });
const NO_GATE_ON_WII = "On the Wii there is no gate.";

/// The game numbers none of them, so this is the FNV-1a of its own word for
/// each, in small letters.
const SWAP_FORCE: Finds = [
  [3735796, { level: "Tower of Time", spot: "In the building the piston on the right goes up to." }],
  [47959108, { level: "Mudwater Hollow", gate: ["life"] }],
  [227607741, { level: "Sheep Wreck Island", spot: "Up the moving columns, right of the coin door." }],
  [431460074, { level: "Fantasm Forest", gate: ["undead", "life"] }],
  [578517650, { level: "Iron Jaw Gulch", zone: "rocket" }],
  [605676234, tuk(600, 3)],
  [739397778, tuk(600, 7)],
  [744807075, { level: "Fantasm Forest", zone: "teleport" }],
  [792830906, tuk(600, 7)],
  [884272610, { level: "Twisty Tunnels", gate: ["undead", "earth"] }],
  [976300239, tuk(900, 55)],
  [976341250, { level: "Woodburrow", after: 6, spot: "From Tibbet in the Trophy Room." }],
  [1264514935, { level: "Tower of Time", spot: "Ride the windmill's platforms down to the bottom." }],
  [1361788396, tuk(600, 23)],
  [1422934336, { level: "Twisty Tunnels", zone: "sneak" }],
  [1556039165, { level: "Frostfest Mountains", zone: "sneak" }],
  [1685869555, { level: "Boney Islands", gate: ["magic", "life"] }],
  [1733161692, { level: "Winter Keep", gate: ["fire"] }],
  [1760575231, { level: "Mudwater Hollow", gate: ["magic"], spot: NO_GATE_ON_WII }],
  [1811560451, { level: "Cascade Glade", gate: ["fire"] }],
  [1953748536, tuk(600, 27)],
  [2030730108, { level: "Boney Islands", zone: "dig" }],
  [2038821827, tuk(600, 3)],
  [2277418473, { level: "Kaos' Fortress", gate: ["magic", "earth"] }],
  [2351223087, tuk(900, 37)],
  [2398898482, { level: "Rampant Ruins", gate: ["magic", "fire"] }],
  [2542137026, { level: "Sheep Wreck Island", gate: ["air"] }],
  [2685449761, { level: "Sheep Wreck Island", zone: "teleport" }],
  [2689233325, { level: "Motleyville", zone: "climb" }],
  [2731009693, { level: "Kaos' Fortress", zone: "speed" }],
  [2748849903, { level: "Fantasm Forest", zone: "sneak" }],
  [2826902667, tuk(900, 68)],
  [2909641559, tuk(900, 78)],
  [3080585488, tuk(600, 33)],
  [3182198304, { level: "Mount Cloudbreak", gate: ["water", "fire"] }],
  [3216168392, tuk(600, 58)],
  [3238148716, tuk(600, 13)],
  [3294881807, { level: "Winter Keep", zone: "teleport" }],
  [3334632500, tuk(600, 17)],
  [3398872825, tuk(900, 43)],
  [3557892608, { level: "Frostfest Mountains", gate: ["tech", "fire"] }],
  [3654072093, { task: "Finish 36 SWAP Zone challenges on Nightmare." }],
  [3698374046, { level: "Tower of Time", zone: "climb" }],
  [3838480313, { level: "Iron Jaw Gulch", gate: ["tech"] }],
  [3888198219, tuk(900, 45)],
  [3925656859, { level: "Rampant Ruins", zone: "speed" }],
  [3986365454, { level: "Motleyville", gate: ["tech"], spot: NO_GATE_ON_WII }],
  [4194106897, tuk(300, 9)],
];

/// How each one is found isn't known for certain, only that luck is one way.
const IN_SUPERCHARGERS: Place = { task: "Epic Chests can hold one, by luck." };

const listed = (finds: Finds, ...rest: Place[]): Listed => ({ each: new Map(finds.map(([id, place]) => [id, [place]])), rest });

export const TRINKETS: Partial<Record<SkylandersGame, Listed>> = { trapteam: listed(TRAP_TEAMS_TRINKETS) };

/// Spyro's Adventure has 26 that nothing reads yet, and Imaginators none.
export const TREASURES: Partial<Record<SkylandersGame, Listed>> = {
  giants: listed(GIANTS),
  swapforce: listed(SWAP_FORCE),
  trapteam: listed(TRAP_TEAM),
  superchargers: listed([], IN_SUPERCHARGERS),
};
