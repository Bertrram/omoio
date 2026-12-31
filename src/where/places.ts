import type { FigureElement, Movement, SkylandersGame } from "../api";
import { HATS } from "./hats.ts";
import { TREASURES, TRINKETS } from "./finds.ts";

/// Where the Skylanders games keep their hats, trinkets and Legendary
/// Treasures. Facts only, by the number each game gives a thing: what a
/// trinket or treasure is called comes from the player's own copy. NOTICE.md
/// says who the facts are from. It imports no page and no language, so
/// scripts/texts.mjs and the tests can read it as it is.

export type Kind = "hat" | "trinket" | "treasure";

/// One way to get a thing. Names in the games stay English. `task` and `spot`
/// are sentences of ours, which where.ts shows in Omoio's language.
export interface Place {
  /// The level, or the hub its shop is in.
  level?: string;
  /// The part of the level, by the name the game shows as you walk in.
  area?: string;
  /// The elements of the gate it is behind.
  gate?: FigureElement[];
  /// The SWAP Zone to finish, by how the swapper it lets in gets about.
  zone?: Movement;
  zoneName?: string;
  /// A villain's quest that gives it, and where the hat then lies when it
  /// isn't handed over.
  quest?: { name: string; villain: string; giver: string; hatIn?: string };
  arena?: string;
  /// A figure that brings it.
  figure?: string;
  /// How many of one Skylander's quests it takes.
  quests?: number;
  shop?: string;
  /// In gold, and only for what is sold.
  price?: number;
  /// The Portal Master rank that gives it, or that the shop asks for.
  rank?: number;
  /// The chapter that has to be done first.
  after?: number;
  /// What to do for it, where the game's own sentence would say the same.
  task?: string;
  /// Where exactly, or what else to know.
  spot?: string;
}

/// What is known of one kind of thing in one game: the ways to get each, the
/// best first, and those to get any other.
export interface Listed {
  each: Map<number, Place[]>;
  rest: Place[];
}

export const LISTS: Record<Kind, Partial<Record<SkylandersGame, Listed>>> = { hat: HATS, trinket: TRINKETS, treasure: TREASURES };

/// None where it isn't known for certain.
export function placesOf(kind: Kind, game: SkylandersGame, id: number): Place[] {
  const listed = LISTS[kind][game];
  return listed?.each.get(id) ?? listed?.rest ?? [];
}

/// Every sentence of ours, for scripts/texts.mjs: no call to `t` has them.
export function sentences(): string[] {
  const listed = Object.values(LISTS).flatMap((games) => Object.values(games));
  const places = listed.flatMap(({ each, rest }) => [...[...each.values()].flat(), ...rest]);
  return [...new Set(places.flatMap(({ task, spot }) => [task, spot]))].filter((text) => text !== undefined);
}

const CHAPTERS: Partial<Record<SkylandersGame, string[]>> = {
  spyro: [
    "Shattered Island", "Perilous Pastures", "Sky Schooner Docks", "Stormy Stronghold", "Oilspill Island", "Dark Water Cove",
    "Leviathan Lagoon", "Crystal Eye Castle", "Stonetown", "Treetop Terrace", "Falling Forest", "Troll Warehouse", "Goo Factory",
    "Battlefield", "Crawling Catacombs", "Cadaverous Crypt", "Creepy Citadel", "Molekin Mine", "Lava Lakes Railway",
    "Quicksilver Vault", "Arkeyan Armory", "Lair of Kaos",
  ],
  giants: [
    "Time of the Giants", "Junkyard Isles", "Rumbletown", "Cutthroat Carnival", "Glacier Gully", "Secret Vault of Secrets",
    "Wilikin Village", "Troll Home Security", "Kaos' Kastle", "Aerial Attack!", "Drill-X's Big Rig", "Molekin Mountain", "The Oracle",
    "Autogyro Adventure", "Lost City of Arkus", "Bringing Order to Kaos!",
  ],
  trapteam: [
    "Soda Springs", "Know-It-All Island", "Chompy Mountain", "Phoenix Psanctuary", "Chef Zeppelin", "Rainfish Riviera", "Monster Marsh",
    "Telescope Towers", "Mystic Mill", "Secret Sewers of Supreme Stink", "Wilikin Workshop", "Time Town", "The Future of Skylands",
    "Operation: Troll Rocket Steal", "Skyhighlands", "The Golden Desert", "Lair of the Golden Queen", "The Ultimate Weapon",
  ],
};

/// The number of the level in the story. Null for a hub, a level sold apart
/// and SWAP Force's, whose numbers skip the bosses.
export function chapterOf(game: SkylandersGame, level: string): number | null {
  return (CHAPTERS[game]?.indexOf(level) ?? -1) + 1 || null;
}

/// The levels that were sold apart, each with a figure of the same name.
export const ADVENTURE_PACKS = [
  "Empire of Ice", "Pirate Seas", "Darklight Crypt", "Dragon's Peak",
  "Tower of Time", "Sheep Wreck Island",
  "Midnight Museum", "Sunscraper Spire", "Nightmare Express", "Mirror of Mystery",
];
