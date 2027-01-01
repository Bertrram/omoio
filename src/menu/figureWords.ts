/// What each kind, element, class and edition of figure is called and drawn with.

import {
  type BattleClass,
  type Casing,
  type Edition,
  type Figure,
  type FigureClass,
  type FigureElement,
  type FigureKind,
  type Movement,
  type Offer,
  type Terrain,
} from "../api";
import { lines } from "../components/icons";
import { searchWords, t } from "../language";
import { ELEMENT_MARKS, ELEMENTS } from "./elements";
import { KIND_MARKS } from "./kinds";

export const KINDS: [FigureKind, string][] = [
  ["item", t("Items")],
  ["trap", t("Traps")],
  ["adventure", t("Adventure packs")],
  ["vehicle", t("Vehicles")],
  ["trophy", t("Trophies")],
];

/// What a figure without an element is called under its name.
export const KIND_NAMES: Partial<Record<FigureKind, string>> = {
  item: t("Item"),
  trap: t("Trap"),
  adventure: t("Adventure pack"),
  vehicle: t("Vehicle"),
  trophy: t("Trophy"),
  crystal: t("Creation Crystal"),
};

/// SuperChargers' three terrains, Land first, since the game's own path
/// needs only a Land vehicle (Game Informer and the Skylanders wiki's
/// "Vehicles", read 7 October 2026). A vehicle goes on one, and a trophy is
/// for its races.
export const TERRAINS: [Terrain, string][] = [
  ["land", t("Land")],
  ["sea", t("Sea")],
  ["sky", t("Sky")],
];

export const TERRAIN_NAMES = new Map(TERRAINS);
export const TERRAIN_VEHICLES: Record<Terrain, string> = { land: t("Land vehicle"), sea: t("Sea vehicle"), sky: t("Sky vehicle") };

export const MOVEMENT_NAMES: Record<Movement, string> = {
  bounce: t("Bounce"),
  climb: t("Climb"),
  dig: t("Dig"),
  rocket: t("Rocket"),
  sneak: t("Sneak"),
  speed: t("Speed"),
  spin: t("Spin"),
  teleport: t("Teleport"),
};

/// The icons for the kinds of figure and for SuperChargers' terrains, beside
/// those of the elements (elements.ts).
export const MARKS: Record<string, string> = {
  modes: lines("dices"),
  ...ELEMENT_MARKS,
  ...KIND_MARKS,
  land: lines("road"),
  sea: lines("waves"),
  sky: lines("plane"),
  supercharged: lines("zap"),
  sensei: lines("graduation-cap"),
  swapper: lines("shuffle"),
  special: lines("tag"),
  earlier: lines("history"),
  favourite: lines("star"),
  search: lines("search"),
};

/// Imaginators' battle classes in the game's order, which it numbers 1 to
/// 11 on an Imaginator (NefariousTechSupport's Runes notes on the figure
/// format, read 7 October 2026), each with an icon until the game's
/// symbol is read.
export const BATTLE_CLASSES: Record<BattleClass, { words: string; shape: string }> = {
  knight: {
    words: t("Knight"),
    shape: lines("sword"),
  },
  bowslinger: {
    words: t("Bowslinger"),
    shape: lines("bow-arrow"),
  },
  quickshot: {
    words: t("Quickshot"),
    shape: lines("crosshair"),
  },
  ninja: {
    words: t("Ninja"),
    shape: lines("venetian-mask"),
  },
  brawler: {
    words: t("Brawler"),
    shape: lines("hand-fist"),
  },
  smasher: {
    words: t("Smasher"),
    shape: lines("hammer"),
  },
  sorcerer: {
    words: t("Sorcerer"),
    shape: lines("wand"),
  },
  swashbuckler: {
    words: t("Swashbuckler"),
    shape: lines("anchor"),
  },
  sentinel: {
    words: t("Sentinel"),
    shape: lines("shield-half"),
  },
  bazooker: {
    words: t("Bazooker"),
    shape: lines("bomb"),
  },
  kaos: {
    words: "Kaos",
    shape: lines("crown"),
  },
};

export const BATTLE_ORDER = Object.keys(BATTLE_CLASSES) as BattleClass[];

/// The casings of the Creation Crystals, by the names collectors give them,
/// since Activision named none (Texthead1's Skylander-IDs list, read 7
/// October 2026).
export const CASINGS: Record<Casing, string> = {
  angel: t("Angel"),
  pyramid: t("Pyramid"),
  lantern: t("Lantern"),
  rune: t("Rune"),
  reactor: t("Reactor"),
  acorn: t("Acorn"),
  armor: t("Armor"),
  fanged: t("Fanged"),
  claw: t("Claw"),
  rocket: t("Rocket"),
};

/// The special editions in the order their tab shows them, with the line a
/// tile has for one, and more words it is found by: a player looks for
/// "Christmas" and "holiday", which no figure has in its name.
export const EDITIONS: Record<Edition, { line?: string; found: string }> = {
  christmas: { line: t("Christmas edition"), found: searchWords("Christmas Xmas holiday winter special edition ## search words") },
  halloween: { line: t("Halloween edition"), found: searchWords("Halloween holiday special edition ## search words") },
  easter: { line: t("Easter edition"), found: searchWords("Easter holiday spring special edition ## search words") },
  valentines: { line: t("Valentine's Day edition"), found: searchWords("Valentine's Day holiday special edition ## search words") },
  birthday: { line: t("Birthday edition"), found: searchWords("Birthday special edition ## search words") },
  legendary: { found: searchWords("Legendary special edition ## search words") },
  alternate: { found: searchWords("variant special edition ## search words") },
  chase: { found: searchWords("chase variant special edition ## search words") },
};

export const EDITION_ORDER = Object.keys(EDITIONS) as Edition[];

/// The tab the search box fills.
export const SEARCH = t("Search");

/// How many saved crystals sit side by side in the Imaginators tab, next to
/// the card of the one picked.
export const SHELF = 4;

/// Tabs the game has a badge of its own for, once Omoio has read it:
/// Imaginators' for a Sensei, and for an Imaginator, a crystal lantern.
export const TAB_BADGES: Partial<Record<keyof typeof MARKS, string>> = { sensei: "class-sensei", crystal: "class-imaginator" };

/// The kinds the games' checklists mark apart, with their names, where they
/// sort in an element, and an icon where the game may give none:
/// Imaginators' Senseis first, then SuperChargers, then Giants and Trap
/// Masters, and Minis last.
export const CLASSES: Record<FigureClass, { words: string; order: number; shape: string | null }> = {
  sensei: {
    words: t("Sensei"),
    order: -2,
    shape: MARKS.sensei,
  },
  villain_sensei: {
    words: t("Villain Sensei"),
    order: -2,
    shape: lines("angry"),
  },
  supercharger: {
    words: t("SuperCharger"),
    order: -1,
    shape: MARKS.supercharged,
  },
  giant: {
    words: t("Giant"),
    order: 0,
    shape: null,
  },
  trap_master: {
    words: t("Trap Master"),
    order: 0,
    shape: lines("axe"),
  },
  mini: {
    words: t("Mini"),
    order: 2,
    shape: lines("shrink"),
  },
};

/// The corner of a tile says when its figure is on the portal, saved, or
/// picked as a swapper's top, with a shape as well as words.
export const BADGES = {
  on: [t("On the portal"), lines("check")],
  saved: [t("Saved"), lines("bookmark")],
  picked: [t("Top picked"), lines("thumbs-up")],
  new: [t("New"), lines("sparkle")],
} as const;

/// One tile: a saved figure, a character the emulator can make, or both when
/// the character has been made before.
export interface Entry {
  name: string;
  element: FigureElement | null;
  kind: FigureKind | null;
  figure?: Figure;
  offer?: Offer;
  /// A Swap Force swapper: both halves of one character.
  swap?: { top: Offer; bottom: Offer };
  /// A swapper of two Skylanders' halves put together before, in the Saved
  /// tab: both go on at once.
  pair?: true;
  /// A swapper in the Favourites tab: both halves go on at once.
  whole?: true;
  /// A blank Creation Crystal: always made new, never a saved one, since a
  /// crystal holds one Imaginator for good.
  fresh?: true;
}

export interface Tab {
  label: string;
  element?: FigureElement;
  /// The icon of a tab without an element.
  mark?: keyof typeof MARKS;
  entries: Entry[];
  /// The villains tab, laid out as a collector's tray rather than a grid.
  tray?: true;
  /// SuperChargers' vehicles, laid out as a garage with a column to each
  /// terrain.
  garage?: true;
  /// Imaginators' Creation Crystals: the user's own, then a row of blank
  /// ones to each element.
  crystals?: true;
  /// Imaginators' Senseis, a column to each battle class.
  senseis?: true;
  /// The user's saved figures.
  mine?: true;
  /// The figures from the games before this one, while the other tabs keep
  /// to its own: the entries under a heading each, in the same order.
  groups?: { label: string; entries: Entry[] }[];
  /// The game modes: the run that is on, or the modes to start one with.
  modes?: true;
}

/// The tray's columns, one to each element, as the villains fit the traps,
/// and one for Kaos, who has a trap of his own.
export const TRAY: [FigureElement | null, string][] = [...ELEMENTS, [null, "Kaos"]];
