import "./styles/tokens.css";
import "./styles/elements.css";
import "./styles/portal.css";
import "./styles/modes.css";
import { convertFileSrc } from "@tauri-apps/api/core";
import {
  cancelCommunity,
  closePortalMenu,
  deleteFigure,
  favouriteFigure,
  figureCharacters,
  figureCopies,
  figures as listFigures,
  forgetPair,
  lastFigure,
  latePadNote,
  notePair,
  onCommunityProgress,
  onPortalMenu,
  playingGame,
  portalClear,
  portalCreate,
  onPortalGuests,
  portalFigures,
  portalGuests,
  portalLoad,
  portalLoadHalves,
  portalMake,
  portalGame,
  portalMadeFigures,
  portalMenuFamily,
  portalMenuNote,
  refreshCommunity,
  renameFigure,
  restoreFigure,
  runTraps,
  startFigureOver,
  swapperPairs,
  villains as listVillains,
  type BattleClass,
  type Character,
  type Casing,
  type Edition,
  type Figure,
  type FigureClass,
  type FigureElement,
  type FigureKind,
  type LastFigure,
  type MadeFigures,
  type Movement,
  type Offer,
  type RunMember,
  type SkylandersGame,
  type SwapperPair,
  type Terrain,
  type Villain,
} from "./api";
import { availableTrap, fits, soldIn } from "./availableTrap";
import { figureLayers, image, node, svg } from "./menu/dom";
import { icon, lines } from "./components/icons";
import { playersButton } from "./components/playersButton";
import { couldChange, couldMakeWay, pairHalves, type Half } from "./halves";
import { ask, asking as questionUp, attachAsk, closeAsk, pressAsk } from "./menu/ask";
import { chooseCopy } from "./menu/earlier";
import { ELEMENT_MARKS, ELEMENT_NAMES, ELEMENTS, withKaos } from "./menu/elements";
import { followFriends, inviteHint, lookForFriends, openInvite } from "./menu/invite";
import { KIND_MARKS } from "./menu/kinds";
import { bumper, drive, hintRow, HOLD, keyHeld, MOVES, named, openedBy, opener, readButtons, skipHeld, VIEW, type Hint, type Move } from "./menu/input";
import { notice, NOTICE_SHAPES, notify, problem, type Notice } from "./menu/notices";
import { noSpecialEditions, ownFiguresOnly, ownFiguresRow, readFigureChoices, specialEditionsRow } from "./menu/ownFigures";
import { getPicturesLine, onPicturesLine, pressPicturesLine, readPictures, toPicturesLine } from "./menu/pictures";
import { attachRename, pressRename, renaming, startRename, stopRename } from "./menu/rename";
import { matches } from "./menu/search";
import { columns, mostColumns, textSize } from "./menu/text";
import { act, acting, inTurn } from "./menu/turns";
import { openView, VIEW_WORDS, type ViewRow } from "./menu/view";
import { lockBadge, type Pick } from "./modes/host";
import * as modes from "./modes/modes";
import { GAME_NAMES } from "./modes/names";
import { byGame, FIRST_GAME, gameOfAll, isBefore, isOf } from "./ofGame";
import { list, parts, plural, searchWords, t } from "./language";

/// The Skylanders menu, drawn by Omoio over the running game and used with
/// the pad alone. The shoulder buttons go through the tabs, in the order the
/// game wants them: Saved, traps and the villains they hold, then one tab to
/// each element, then swappers, items such as the treasure chest and the
/// swords, and adventure packs. SuperChargers puts its garage of vehicles
/// next to Saved instead, and the older pieces last. Imaginators puts its
/// Creation Crystals and its Senseis there, the Senseis by battle class, and
/// SWAP Force its swappers. The special editions sit right before the
/// elements. The d-pad or left stick moves, the bottom face button puts a
/// figure on the portal, the left one takes it off, the right one closes, and
/// in SuperChargers the top one puts a SuperCharger and its vehicle on
/// together. Mouse and keyboard work as well, and the menu names the keys
/// when it was opened with one or one was pressed last. F3 or the pad's
/// right trigger opens a box to find a figure in by typing. Start, F2 or a
/// right click on a tile lists what else there is to do with its figure.
///
/// A character is made by the emulator's own figure maker the first time it
/// is chosen, and saved. After that the saved figure goes on, so it keeps
/// what it has earned, and a vehicle the mods bought for it.

/// How many tiles sit side by side (`columns`): fewer with larger text, so the
/// names under them can be read from a sofa.
mostColumns(9, 7);

/// What the sheet of how the menu looks has besides the size of its text.
const viewRows = (): ViewRow[] => {
  const again = () => (buildTabs(), render());
  return [...(game && game !== FIRST_GAME ? [ownFiguresRow(again)] : []), specialEditionsRow(again)];
};

const KINDS: [FigureKind, string][] = [
  ["item", t("Items")],
  ["trap", t("Traps")],
  ["adventure", t("Adventure packs")],
  ["vehicle", t("Vehicles")],
  ["trophy", t("Trophies")],
];

/// What a figure without an element is called under its name.
const KIND_NAMES: Partial<Record<FigureKind, string>> = {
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
const TERRAINS: [Terrain, string][] = [
  ["land", t("Land")],
  ["sea", t("Sea")],
  ["sky", t("Sky")],
];

const TERRAIN_NAMES = new Map(TERRAINS);
const TERRAIN_VEHICLES: Record<Terrain, string> = { land: t("Land vehicle"), sea: t("Sea vehicle"), sky: t("Sky vehicle") };

const MOVEMENT_NAMES: Record<Movement, string> = {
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
const MARKS: Record<string, string> = {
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
const BATTLE_CLASSES: Record<BattleClass, { words: string; shape: string }> = {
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

const BATTLE_ORDER = Object.keys(BATTLE_CLASSES) as BattleClass[];

/// The casings of the Creation Crystals, by the names collectors give them,
/// since Activision named none (Texthead1's Skylander-IDs list, read 7
/// October 2026).
const CASINGS: Record<Casing, string> = {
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
const EDITIONS: Record<Edition, { line?: string; found: string }> = {
  christmas: { line: t("Christmas edition"), found: searchWords("Christmas Xmas holiday winter special edition ## search words") },
  halloween: { line: t("Halloween edition"), found: searchWords("Halloween holiday special edition ## search words") },
  easter: { line: t("Easter edition"), found: searchWords("Easter holiday spring special edition ## search words") },
  valentines: { line: t("Valentine's Day edition"), found: searchWords("Valentine's Day holiday special edition ## search words") },
  birthday: { line: t("Birthday edition"), found: searchWords("Birthday special edition ## search words") },
  legendary: { found: searchWords("Legendary special edition ## search words") },
  alternate: { found: searchWords("variant special edition ## search words") },
  chase: { found: searchWords("chase variant special edition ## search words") },
};

const EDITION_ORDER = Object.keys(EDITIONS) as Edition[];

/// The tab the search box fills.
const SEARCH = t("Search");

/// How many saved crystals sit side by side in the Imaginators tab, next to
/// the card of the one picked.
const SHELF = 4;

/// Tabs the game has a badge of its own for, once Omoio has read it:
/// Imaginators' for a Sensei, and for an Imaginator, a crystal lantern.
const TAB_BADGES: Partial<Record<keyof typeof MARKS, string>> = { sensei: "class-sensei", crystal: "class-imaginator" };

/// The kinds the games' checklists mark apart, with their names, where they
/// sort in an element, and an icon where the game may give none:
/// Imaginators' Senseis first, then SuperChargers, then Giants and Trap
/// Masters, and Minis last.
const CLASSES: Record<FigureClass, { words: string; order: number; shape: string | null }> = {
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
const BADGES = {
  on: [t("On the portal"), lines("check")],
  saved: [t("Saved"), lines("bookmark")],
  picked: [t("Top picked"), lines("thumbs-up")],
  new: [t("New"), lines("sparkle")],
} as const;

/// One tile: a saved figure, a character the emulator can make, or both when
/// the character has been made before.
interface Entry {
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

interface Tab {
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
const TRAY: [FigureElement | null, string][] = [...ELEMENTS, [null, "Kaos"]];

const root = document.getElementById("portal")!;

/// The game running, which decides the order of the tabs.
let game: SkylandersGame | null = null;
/// Whether the game is SuperChargers Racing, the game SuperChargers is on
/// the Wii.
let racing = false;
let onWiiU = false;
/// What player 2 presses to join a game on the Wii U, as it is called on what
/// they play with.
let joinButton = "";
let onWii = false;
/// Whether the player was told how player 2 joins Trap Team, once until the
/// menu opens over an empty portal.
let toldJoining = false;
let shown = false;
let asking = false;
let onPortal: string[] = [];
/// The file Omoio put in each slot, with the name the portal gave it then.
/// A figure on the portal is known by its file: two files can carry one
/// name, and the emulator names a file the user brought by its character.
let slotFiles: ({ path: string; name: string } | null)[] = [];
/// A friend's figures on the portal, by slot, for their pictures. Omoio
/// calls them by the friend's name too, "Mia's Spyro", so none of them is
/// taken for a figure of the player's own, and only the row takes them off.
let guests = new Map<number, { id: number; variant: number }>();
let mine: Figure[] = [];
/// The files of the swapper halves put on as one, the newest pair first.
let mates: string[][] = [];
/// The swappers the user has put together of two, the last one first.
let pairs: SwapperPair[] = [];
/// The Skylanders to offer to bring back, the best first: each by its file
/// or a swapper's two, with the files that were on beside it.
let lately: LastFigure[] = [];
let offers: Offer[] = [];
/// Trap Team's villains, which the user has caught and which trap holds each.
let villainList: Villain[] = [];
/// The traps of the game mode that is on, while it brings its own. `null`
/// when they couldn't be read.
let modeTraps: Figure[] | null = [];
/// The villains caught when the menu was last open, so one caught since
/// stands out once. `null` until the menu has been open.
let caughtBefore: Set<number> | null = null;
let caughtNew = new Set<number>();
let tabs: Tab[] = [];
let tab = 0;
/// The selection: a tile in the grid, or a figure in the row of those on
/// the portal.
let zone: "grid" | "portal" = "grid";
let at = 0;
let chip = 0;
/// Whether the menu has been filled once. Until then the page keeps the
/// "Loading the portal" it was written with.
let ready = false;
/// Over a Skylanders game the menu isn't offered in, the line the game's
/// page says it with, shown in place of the menu (portal_menu::note in
/// src-tauri/src/portal_menu.rs). `null` where the menu works.
let unavailable: string | null = null;
/// The top half picked for a swapper, while waiting for its bottom.
let pickedTop: { name: string; top: Offer } | null = null;
/// Whether the search box is open, the tab to go back to from it, and
/// whether the keyboard is in it. The box itself is kept while the menu is
/// drawn again around it, with what is typed in it.
let searching = false;
let searchedFrom = "";
let typing = false;
const field = node("input", "portal-search-field");
/// Whether the running game takes the figures the emulator makes: in
/// Imaginators, whether Cemu's Signature Patch is on. Asked each time the
/// menu opens.
let made: MadeFigures | null = null;
/// Whether Cemu's packs are being downloaded from the menu, which East
/// stops.
let gettingPacks = false;
/// The figures' pictures Omoio has read out of this game, by name, for each
/// figure id the picture of its lowest variant, and those this game lacks
/// that another of the user's games had.
let pictures: {
  folder: string;
  names: Set<string>;
  firstOf: Map<number, string>;
  elsewhere: Record<string, string>;
  firstElsewhere: Map<number, string>;
} | null = null;
/// Pictures that wouldn't load. Omoio's own drawings stand in for them until
/// the menu opens again.
const broken = new Set<string>();
let redraw = 0;
// An image's error doesn't bubble, so it is caught on the way down. Several
// at once are one redraw.
root.addEventListener(
  "error",
  (event) => {
    const source = event.target instanceof HTMLImageElement && event.target.getAttribute("src");
    if (!source || broken.has(source)) return;
    broken.add(source);
    console.warn("A picture in the portal menu wouldn't load:", source);
    window.clearTimeout(redraw);
    redraw = window.setTimeout(render, 50);
  },
  true
);

/// A figure's picture, or its plain version's when its variant has none of
/// its own, or failing that any version's: Trap Team names its pictures by
/// the game's own variants, which Cemu's list doesn't give its Trap Masters.
/// One this game has no picture of, such as an item of a later game, gets
/// another game's the same way. `null` when Omoio has none. A Creation Crystal's variant is
/// its casing, so another variant's picture would show the wrong one.
function pictureOf(id: number | null | undefined, variant: number | null | undefined): string | null {
  if (id == null) return null;
  const four = (value: number) => value.toString(16).padStart(4, "0");
  const own = `${id}-${four(variant ?? 0)}`;
  if (offers.some((offer) => offer.id === id && offer.kind === "crystal")) return fileOf(own);
  const plain = `${id}-0000`;
  const here = [own, plain].find((name) => pictures?.names.has(name)) ?? pictures?.firstOf.get(id);
  if (here) return fileOf(here);
  // Trap Team has no picture of a swapper's bottom half and shows the swapper
  // by its top, whose id is 1,000 higher. Another game's would stand out among
  // its own, and look out from behind its top.
  const top = id >= 1000 && id <= 1015 ? id + 1000 : null;
  if (top && pictures?.firstOf.has(top)) return pictureOf(top, variant);
  return fileOf(own) ?? fileOf(plain) ?? fileOf(pictures?.firstElsewhere.get(id) ?? "") ?? pictureOf(top, variant);
}

/// For each figure id, the name of its picture with the lowest variant.
function firstPictures(names: string[]): Map<number, string> {
  const first = new Map<number, string>();
  for (const name of [...names].sort()) {
    const match = /^(\d+)-[0-9a-f]{4}$/.exec(name);
    if (match && !first.has(Number(match[1]))) first.set(Number(match[1]), name);
  }
  return first;
}

/// One of the pictures Omoio read out of the game, by name, when it has it,
/// or out of another of the user's games. `null` for one that wouldn't load.
function fileOf(name: string): string | null {
  const file = pictures?.names.has(name) ? `${pictures.folder}\\${name}.png` : pictures?.elsewhere[name];
  const source = file && convertFileSrc(file);
  return source && !broken.has(source) ? source : null;
}

function filled(): { name: string; slot: number }[] {
  return onPortal.map((name, slot) => ({ name, slot })).filter((figure) => figure.name);
}

/// The figures on the portal in the order the row shows them: by slot,
/// except that a SuperCharged vehicle sits right after its driver, so the
/// two show together.
function placed(): { name: string; slot: number }[] {
  const on = filled();
  for (const pair of superCharged()) {
    const vehicle = on.findIndex((figure) => figure.slot === pair.vehicle);
    const [moved] = on.splice(vehicle, 1);
    on.splice(on.findIndex((figure) => figure.slot === pair.driver) + 1, 0, moved);
  }
  return on;
}

/// Takes in the portal as just read. A slot that has emptied, or holds
/// another figure than the one Omoio put there, no longer holds that file.
function readPortal(names: string[]) {
  onPortal = names;
  for (const slot of guests.keys()) if (!names[slot]) guests.delete(slot);
  slotFiles = names.map((name, slot) => (name && slotFiles[slot]?.name === name ? slotFiles[slot] : null));
}

/// What the figure in `slot` is called: as its tile is, by the saved figure
/// Omoio put there, or else as the emulator names it. Two of one Skylander
/// have the same name there, whatever their files are called.
function calledIn(slot: number): string {
  const path = slotFiles[slot]?.path;
  return mine.find((figure) => figure.path === path)?.name ?? onPortal[slot];
}

async function readGuests() {
  guests = new Map((await portalGuests().catch(() => [])).map(({ slot, ...figure }) => [slot, figure]));
}

/// The slot Omoio put the file at `path` in, or -1.
function slotOfFile(path: string | undefined): number {
  return path ? slotFiles.findIndex((file) => file?.path === path) : -1;
}

/// The name the portal shows for a tile's figure, which is the emulator's
/// name for the character rather than the file's.
function portalName(entry: Entry): string {
  const madeAs = entry.figure && offerOf(entry.figure);
  return entry.offer?.name ?? madeAs?.name ?? entry.name;
}

/// A swapper half's character, without the "(Top)" or "(Bottom)" the
/// emulator's list adds.
function baseName(name: string): string {
  return name.replace(/\s*\((Top|Bottom)\)\s*$/i, "").trim();
}

/// The halves a kept pair is made of here, by the same rule as `offerOf`.
function halvesOf(pair: SwapperPair): { top?: Offer; bottom?: Offer } {
  const half = ([id, variant]: [number, number]) => {
    const same = offers.filter((offer) => offer.id === id);
    return same.find((offer) => offer.variant === variant) ?? same.find((offer) => offer.plain);
  };
  return { top: half(pair.top), bottom: half(pair.bottom) };
}

/// A swapper made of two Skylanders goes by the first word of its top and the
/// last of its bottom, "Blast Buckler", whatever edition each is
/// (`mixed_name` in src-tauri/src/core/roster.rs).
function mixedName(top: Offer, bottom: Offer): string {
  const words = ({ id, name }: Offer) => baseName(nameOfId(id) ?? name).split(" ");
  return `${words(top)[0]} ${words(bottom).slice(-1)[0]}`;
}

/// The saved figure of a character. One emulator's list numbers a plain
/// figure otherwise than another's, so failing the same number, a plain
/// figure saved under the other one is it.
function savedFor(offer: Offer): Figure | undefined {
  const same = mine.filter((figure) => figure.id === offer.id);
  return same.find((figure) => figure.variant === offer.variant) ?? (offer.plain ? same.find((figure) => figure.plain) : undefined);
}

/// The character a saved figure is, the same way.
function offerOf(figure: Figure): Offer | undefined {
  const same = offers.filter((offer) => offer.id === figure.id);
  return same.find((offer) => offer.variant === figure.variant) ?? (figure.plain ? same.find((offer) => offer.plain) : undefined);
}

/// What a picked figure is made from, by the name the portal shows it under.
function characterOf({ id, name, figure, offer }: Pick): Character {
  return offer ?? (figure && offerOf(figure)) ?? { name, id, variant: figure?.variant ?? 0 };
}

/// The slot holding what a tile stands for, or -1: its saved figure's file
/// when Omoio put that on, or a figure the portal names as it. A character
/// is on whichever file brought it; a saved file goes by its name only in a
/// slot whose file Omoio doesn't know.
function slotOf(entry: Entry): number {
  // A blank crystal is never on: one on the portal of the same casing is
  // another crystal, holding its own Imaginator.
  if (entry.fresh) return -1;
  const byFile = slotOfFile(entry.figure?.path);
  if (byFile >= 0) return byFile;
  // A crystal goes by its file only: the crystals of one casing share a
  // name, each holding an Imaginator of its own.
  if (entry.kind === "crystal") return -1;
  const name = portalName(entry);
  return onPortal.findIndex((held, slot) => held === name && (Boolean(entry.offer) || !(slotFiles[slot] || modes.holds(slot))));
}

function isOn(entry: Entry): boolean {
  if (entry.swap) {
    const names = [entry.swap.top.name, entry.swap.bottom.name];
    // A kept pair is on when its halves stand together, not in two swappers.
    if (entry.pair || entry.whole) return playing().some(({ slots }) => slots.length === 2 && slots.every((slot, half) => onPortal[slot] === names[half]));
    return names.some((name) => onPortal.includes(name));
  }
  return slotOf(entry) >= 0;
}

/// Whether the figure in `slot` is of a kind, such as a trap or a vehicle:
/// by its file when Omoio put it there, otherwise by the name the portal
/// gives it.
function holds(slot: number, kind: FigureKind): boolean {
  const file = slotFiles[slot];
  const figure = file ? mine.find((each) => each.path === file.path) : undefined;
  if (figure?.kind) return figure.kind === kind;
  return offers.some((offer) => offer.kind === kind && offer.name === onPortal[slot]);
}

/// The character in `slot`, the same way: by its file when Omoio put it
/// there and knows it, otherwise by the name the portal gives it.
function characterIn(slot: number): { id: number; kind: FigureKind; partner: number | null } | null {
  const file = slotFiles[slot];
  const figure = file ? mine.find((each) => each.path === file.path) : undefined;
  if (figure?.id != null && figure.kind) return { id: figure.id, kind: figure.kind, partner: figure.partner };
  const offer = offers.find((each) => each.name === onPortal[slot]);
  return offer ? { id: offer.id, kind: offer.kind, partner: offer.partner } : null;
}

/// The slot of a figure of the character `id`, whichever variant, or -1.
function slotWith(id: number): number {
  return filled().find((figure) => characterIn(figure.slot)?.id === id)?.slot ?? -1;
}

function vehiclesOn(): { name: string; slot: number }[] {
  return filled().filter((figure) => holds(figure.slot, "vehicle"));
}

/// Whether a Skylander is on the portal to drive a vehicle. Any of them can.
function driverOn(): boolean {
  return filled().some((figure) => holds(figure.slot, "character"));
}

/// Each vehicle on the portal with its own SuperCharger on too, which the
/// game calls SuperCharged, by slot. None in a game that makes nothing of
/// the two together.
function superCharged(): { driver: number; vehicle: number }[] {
  if (!pairsUp()) return [];
  return vehiclesOn().flatMap((vehicle) => {
    const partner = characterIn(vehicle.slot)?.partner;
    const driver = partner == null ? -1 : slotWith(partner);
    return driver >= 0 ? [{ driver, vehicle: vehicle.slot }] : [];
  });
}

function terrainOf(entry: Entry): Terrain | null {
  return entry.offer?.terrain ?? entry.figure?.terrain ?? null;
}

function partnerOf(entry: Entry): number | null {
  return entry.offer?.partner ?? entry.figure?.partner ?? null;
}

/// The emulator's name for a character, by id: its plain version's.
function nameOfId(id: number): string | null {
  return offers.filter((offer) => offer.id === id).sort((a, b) => a.variant - b.variant)[0]?.name ?? null;
}

/// The marked kind a tile's figure is, if any.
function classOf(entry: Entry): FigureClass | null {
  return entry.offer?.class ?? entry.figure?.class ?? null;
}

/// A kind's mark: the game's own badge when Omoio has read it out of the
/// game, an icon when not, or nothing.
function classMark(kind: FigureClass): HTMLElement | null {
  const badge = fileOf(`class-${kind}`);
  if (badge) return image(badge);
  const shape = CLASSES[kind].shape;
  if (!shape) return null;
  const drawn = node("span", "portal-class-shape");
  drawn.innerHTML = `<svg viewBox="0 0 24 24" aria-hidden="true">${shape}</svg>`;
  return drawn;
}

/// A kind's mark for the corner of a picture.
function classCorner(kind: FigureClass): HTMLElement | null {
  const mark = classMark(kind);
  if (!mark) return null;
  const corner = node("span", `portal-class-corner ${kind}`);
  corner.appendChild(mark);
  return corner;
}

/// Where a tile sorts among its element: Giants and Trap Masters first and
/// Minis last, as on the game's own checklist. SuperChargers come before
/// them all, as the Skylanders their game was made for.
function rank(entry: Entry): number {
  const kind = classOf(entry);
  return kind ? CLASSES[kind].order : 1;
}

/// What a tile stands for, to find it again once the lists are made anew.
function keyOf(entry: Entry | undefined): string | null {
  if (entry?.fresh && entry.offer) return `new-${entry.offer.id}-${entry.offer.variant}`;
  if (entry?.pair && entry.swap) return `pair-${[entry.swap.top, entry.swap.bottom].map((half) => `${half.id}-${half.variant}`).join("-")}`;
  if (entry?.swap) return `swapper-${entry.swap.top.id}-${entry.swap.top.variant}`;
  if (entry?.offer) return `${entry.offer.id}-${entry.offer.variant}`;
  return entry?.figure ? `file-${entry.figure.path}` : null;
}

/// A Sensei's battle class.
function battleOf(entry: Entry | undefined): BattleClass | null {
  return entry?.offer?.battle_class ?? entry?.figure?.battle_class ?? null;
}

function casingOf(entry: Entry | undefined): Casing | null {
  return entry?.offer?.casing ?? entry?.figure?.casing ?? null;
}

/// Whether a tile is one of Imaginators' own figures, a Sensei or a
/// Creation Crystal, which the game checks for a factory signature.
function signed(entry: Entry): boolean {
  const kind = classOf(entry);
  return (entry.offer?.kind ?? entry.figure?.kind) === "crystal" || kind === "sensei" || kind === "villain_sensei";
}

/// Whether the game would turn away a Sensei or crystal made now, since
/// Cemu's Signature Patch isn't on in it.
function refused(offer: Offer): boolean {
  const check = made?.check ?? "none";
  return signed({ name: offer.name, element: offer.element, kind: offer.kind, offer }) && check !== "none" && check !== "passed";
}

/// Whether putting a tile on makes such a one.
function turnedAway(entry: Entry | undefined): boolean {
  return Boolean(entry?.offer && !entry.figure && refused(entry.offer));
}

/// The game a tile's figure was made for, `null` when Omoio doesn't know or
/// it goes on from game to game, as the minis, magic items and adventure
/// packs do: those are never put away as an earlier game's.
function gameOf(entry: Entry): SkylandersGame | null {
  if (classOf(entry) === "mini" || entry.kind === "item" || entry.kind === "adventure") return null;
  return gameOfAll(entry.swap ? [entry.swap.top.game, entry.swap.bottom.game] : [(entry.offer ?? entry.figure)?.game]);
}

/// Leaves only the figures of `playing` in `all`, and gives those of the
/// games before it as a tab: the saved ones first, then the rest by game, a
/// Giant at the top of its own.
function takeEarlier(playing: SkylandersGame, all: Tab[]): Tab {
  const earlier = all.flatMap((each) => each.entries).filter((entry) => isBefore(playing, gameOf(entry)));
  for (const each of all) each.entries = each.entries.filter((entry) => isOf(playing, gameOf(entry)));
  const saved = earlier.filter((entry) => entry.pair || (entry.figure && !entry.offer));
  const there = new Set(saved.map((entry) => entry.figure?.path));
  // A character is in the special editions' tab as well as its element's.
  const rest = new Map(
    earlier.filter((entry) => !saved.includes(entry) && !(entry.figure && there.has(entry.figure.path))).map((entry) => [keyOf(entry), entry])
  );
  const kinds: (FigureKind | null)[] = ["character", ...KINDS.map(([kind]) => kind)];
  const elements: (FigureElement | null)[] = ELEMENTS.map(([element]) => element);
  const sorted = [...rest.values()].sort(
    (a, b) =>
      kinds.indexOf(a.kind) - kinds.indexOf(b.kind) ||
      rank(a) - rank(b) ||
      elements.indexOf(a.element) - elements.indexOf(b.element) ||
      a.name.localeCompare(b.name)
  );
  const groups = byGame(sorted, gameOf).map((group) => ({ label: GAME_NAMES[group.game], entries: group.all }));
  if (saved.length > 0) groups.unshift({ label: t("Saved"), entries: saved });
  return { label: t("From earlier games"), mark: "earlier", entries: groups.flatMap((group) => group.entries), groups };
}

function buildTabs() {
  const kept = tabs[tab]?.label;
  // The garage puts saved vehicles first, so a vehicle made moves up its
  // column, a crystal made goes in front of the blank ones, and a favourite
  // or a figure put on goes in front of the other saved ones. The selection
  // stays on what it was on.
  const follows = tabs[tab]?.garage || tabs[tab]?.crystals || tabs[tab]?.senseis || tabs[tab]?.mine || tabs[tab]?.groups;
  const selected = zone === "grid" && follows ? tabs[tab]?.entries[at] : undefined;
  const picked = keyOf(selected);
  const byName = (a: Entry, b: Entry) => rank(a) - rank(b) || a.name.localeCompare(b.name);
  const entry = (offer: Offer): Entry => ({
    name: offer.name,
    element: offer.element,
    kind: offer.kind,
    offer,
    figure: savedFor(offer),
  });
  // A special edition that looks like the ordinary figure in the game would
  // fill the other tabs with the same picture over and over, so those are in
  // the special editions' own tab, and in the search.
  // For a player who never uses them they are left out of both, and only the
  // ones saved are still there, under Saved.
  const shown = noSpecialEditions ? offers.filter((offer) => !offer.edition) : offers;
  const usualLook = shown.filter((offer) => !offer.same_look);
  const characters = usualLook.filter((offer) => offer.kind === "character" && !offer.half);
  const own = (figures: Figure[]): Entry[] => figures.map((figure) => ({ name: figure.name, element: figure.element, kind: figure.kind, figure }));
  // One is there where this game offers both halves, and once, though two
  // emulators number its plain halves each their own way.
  const mixed = pairs
    .flatMap((pair): Entry[] => {
      const { top, bottom } = halvesOf(pair);
      return top && bottom ? [{ name: mixedName(top, bottom), element: top.element, kind: top.kind, swap: { top, bottom }, pair: true }] : [];
    })
    .filter((each, index, all) => all.findIndex((other) => keyOf(other) === keyOf(each)) === index);
  // The favourites first, also in a tab of their own: the first of a character in `mine`
  // is the one its tile puts on, the one used last.
  const saved: Tab = {
    label: t("Saved"),
    mine: true,
    entries: [...own(mine.filter((figure) => figure.favourite)), ...mixed, ...own(mine.filter((figure) => !figure.favourite))],
  };
  const traps = shown.filter((offer) => offer.kind === "trap").map(entry).sort(byName);
  const trapTab: Tab = { label: t("Traps"), mark: "trap", entries: traps };
  const villainTab: Tab | null =
    traps.length > 0 && villainList.length > 0 ? { label: t("Villains"), mark: "villain", entries: [], tray: true } : null;
  const elementTabs: Tab[] = ELEMENTS.map(([element, label]) => ({
    label,
    element,
    entries: characters.filter((offer) => offer.element === element).map(entry).sort(byName),
  }));
  const otherTab: Tab = { label: t("Other"), entries: characters.filter((offer) => !offer.element).map(entry).sort(byName) };
  const halves = shown.filter((offer) => offer.half);
  const swappers: Entry[] = halves
    .filter((offer) => offer.half === "top")
    .flatMap((top) => {
      const bottom = halves.find((offer) => offer.half === "bottom" && baseName(offer.name) === baseName(top.name));
      return bottom ? [{ name: baseName(top.name), element: top.element, kind: top.kind, swap: { top, bottom } }] : [];
    })
    .sort(byName);
  const swapperTab: Tab = { label: t("Swappers"), mark: "swapper", entries: swappers.filter((each) => !each.swap?.top.same_look) };
  const editionRank = (each: Entry) => EDITION_ORDER.indexOf(editionOf(each)!);
  const specialTab: Tab = {
    label: t("Special editions"),
    mark: "special",
    entries: [...shown.filter((offer) => !offer.half).map(entry), ...swappers]
      .filter(editionOf)
      .sort((a, b) => editionRank(a) - editionRank(b) || a.name.localeCompare(b.name)),
  };
  const kindTab = (kind: FigureKind): Tab => ({
    label: KINDS.find(([each]) => each === kind)?.[1] ?? "",
    mark: kind,
    entries: usualLook.filter((offer) => offer.kind === kind).map(entry).sort(byName),
  });
  // SuperChargers' trophies in the order of the terrains, and Kaos's last.
  const trophies = kindTab("trophy");
  const races = (each: Entry) => {
    const at = TERRAINS.findIndex(([terrain]) => terrain === terrainOf(each));
    return at < 0 ? TERRAINS.length : at;
  };
  trophies.entries.sort((a, b) => races(a) - races(b));
  // Imaginators' crystals: the user's own, the one used last first, then
  // the blank ones, a row to each element. A version that turns away every
  // made one has none to make, and the user's own are under Saved.
  const crystalTab: Tab | null = made?.check === "never" ? null : {
    label: "Imaginators",
    mark: "crystal",
    crystals: true,
    entries: [
      ...own(mine.filter((figure) => figure.kind === "crystal")),
      ...ELEMENTS.flatMap(([element]) =>
        shown
          .filter((offer) => offer.kind === "crystal" && offer.element === element)
          .map((offer) => ({ name: offer.name, element, kind: offer.kind, offer, fresh: true as const }))
      ),
    ],
  };
  const byBattle = (a: Entry, b: Entry) => battleRank(a) - battleRank(b) || a.name.localeCompare(b.name);
  const senseiTab: Tab = {
    label: t("Senseis"),
    mark: "sensei",
    senseis: true,
    entries: usualLook
      .filter((offer) => offer.class === "sensei" || offer.class === "villain_sensei")
      .map(entry)
      .sort(byBattle),
  };
  // The game decides the order. SuperChargers wants a vehicle at every Land,
  // Sea and Sky gate (Game Informer, "21 Things You Need To Know", read 7
  // October 2026), so its garage sits next to Saved, and the pieces from the
  // games before, which do smaller things in it, come last. Imaginators is
  // about the Imaginators made in its Creation Crystals and the Senseis who
  // teach them, so those come next to Saved, and the older pieces last as
  // well; it catches no villains. SWAP Force is about its swappers, whose
  // bottom halves' ways of getting about are what open its side areas, the
  // Swap Zone Challenges (Wikipedia's "Skylanders: Swap Force", read 4
  // November 2026), so they come next to Saved there, and the rest follow
  // in the usual order. After the elements and Other they sat past the
  // window's edge, and a player looking for them found "they just aren't
  // there" (SCAREalth on Omoio's Discord, passed on 4 November 2026). In
  // the usual order traps sit next to Saved, since they go on and off all
  // through a Trap Team game, with the villains they hold right after.
  const usual: (Tab | null)[] = [
    trapTab,
    villainTab,
    specialTab,
    ...elementTabs,
    otherTab,
    swapperTab,
    kindTab("item"),
    kindTab("adventure"),
    kindTab("vehicle"),
    kindTab("trophy"),
  ];
  const orders: Partial<Record<SkylandersGame, (Tab | null)[]>> = {
    superchargers: [garage(usualLook.filter((offer) => offer.kind === "vehicle").map(entry)), specialTab, ...elementTabs, otherTab, swapperTab, trophies, trapTab, kindTab("item"), kindTab("adventure")],
    imaginators: [crystalTab, senseiTab, specialTab, ...elementTabs, otherTab, swapperTab, trapTab, kindTab("item"), kindTab("adventure"), kindTab("vehicle"), trophies],
    swapforce: [swapperTab, ...usual.filter((each) => each !== swapperTab)],
  };
  const order: (Tab | null)[] = (game && orders[game]) || usual;
  if (ownFiguresOnly && game && game !== FIRST_GAME) order.push(takeEarlier(game, [saved, ...order.filter((each) => each !== null)]));
  // Made after the earlier games' figures are taken out: a favourite is there
  // whichever game it is from.
  // A swapper with both halves starred is one tile there, where its first is.
  const starred = mine.filter((figure) => figure.favourite);
  const whole = swappers.filter(isFavourite).map((each): Entry => ({ ...each, whole: true }));
  const favourites: Tab = {
    label: t("Favourites"),
    mark: "favourite",
    mine: true,
    entries: starred
      .map((figure) => whole.find((each) => goesOn(each).includes(figure)) ?? own([figure])[0])
      .filter((each, index, all) => all.indexOf(each) === index),
  };
  tabs = [saved, ...[favourites, ...order].filter((each): each is Tab => Boolean(each && (each.tray || each.entries.length > 0)))];
  // Last, out of the way of everyone who doesn't use them, and first while
  // a run is on. The modes go by chapters, and Racing has none.
  const modesTab: Tab = { label: t("Game modes"), mark: "modes", entries: [], modes: true };
  if (modes.running()) tabs.unshift(modesTab);
  else if (game && !racing) tabs.push(modesTab);
  if (searching) {
    // Everything the menu can put on, and the user's files that no character
    // stands for: one they brought goes by the name they gave it, and a
    // character's tile holds only one file.
    const held = new Set(shown.map((offer) => savedFor(offer)?.path));
    const loose = mine.filter((figure) => figure.brought || figure.kind === "crystal" || !held.has(figure.path));
    const all: Entry[] = [
      ...own(loose),
      ...shown
        .filter((offer) => !offer.half)
        .map((offer) => (offer.kind === "crystal" ? { name: offer.name, element: offer.element, kind: offer.kind, offer, fresh: true as const } : entry(offer))),
      ...swappers,
    ];
    // One whose own name has it comes before one found by its other words.
    const byOtherWords = (each: Entry) => Number(!matches(field.value, [each.name]));
    const found = all
      .filter((each) => matches(field.value, wordsOf(each)))
      .sort((a, b) => byOtherWords(a) - byOtherWords(b) || a.name.localeCompare(b.name));
    tabs.push({ label: SEARCH, entries: found });
  }
  const again = tabs.findIndex((each) => each.label === kept);
  // A tab that has gone, as when the earlier games' figures go back among the
  // others, leaves the selection at the start.
  if (again < 0) at = 0;
  tab = Math.max(0, again);
  let found = again >= 0 && picked ? tabs[tab].entries.findIndex((entry) => keyOf(entry) === picked) : -1;
  // Made just now, an earlier game's character is among the saved ones.
  if (found < 0 && again >= 0 && selected?.offer && tabs[tab].groups) {
    const file = savedFor(selected.offer)?.path;
    found = tabs[tab].entries.findIndex((entry) => file && entry.figure?.path === file);
  }
  if (found >= 0) at = found;
}

function editionOf(entry: Entry): Edition | null {
  return (entry.offer ?? entry.swap?.top)?.edition ?? null;
}

/// The words a figure is found by beside its name: what its tile says of
/// it, and the occasion of a special edition.
function wordsOf(entry: Entry): (string | null | undefined)[] {
  const edition = editionOf(entry);
  const kind = classOf(entry);
  const battle = battleOf(entry);
  const terrain = terrainOf(entry);
  const moves = entry.swap?.bottom.movement;
  return [
    entry.name,
    entry.element && ELEMENT_NAMES.get(entry.element),
    entry.kind && KIND_NAMES[entry.kind],
    kind && CLASSES[kind].words,
    battle && BATTLE_CLASSES[battle].words,
    terrain && TERRAIN_NAMES.get(terrain),
    entry.swap && t("Swapper"),
    moves && MOVEMENT_NAMES[moves],
    edition && EDITIONS[edition].found,
  ];
}

/// The vehicles tab: a column to each terrain, and in each, the vehicles
/// with a saved figure first, each followed by its variants. The plain one
/// leads its variants, unless only a variant is saved.
function garage(vehicles: Entry[]): Tab {
  const plain = (group: Entry[]) => group.reduce((first, each) => (variantOf(each) < variantOf(first) ? each : first));
  const kept = (group: Entry[]) => group.some((each) => each.figure);
  const byId = new Map<number, Entry[]>();
  for (const each of vehicles) byId.set(each.offer?.id ?? -1, [...(byId.get(each.offer?.id ?? -1) ?? []), each]);
  const groups = [...byId.values()].map((group) =>
    group.sort((a, b) => Number(Boolean(b.figure)) - Number(Boolean(a.figure)) || variantOf(a) - variantOf(b))
  );
  groups.sort((a, b) => Number(kept(b)) - Number(kept(a)) || plain(a).name.localeCompare(plain(b).name));
  const entries = garageColumns(groups.flat()).flatMap((column) => column.entries);
  return { label: t("Vehicles"), mark: "vehicle", entries, garage: true };
}

function variantOf(entry: Entry): number {
  return entry.offer?.variant ?? entry.figure?.variant ?? 0;
}

/// The garage's columns, one to each terrain in the game's order, keeping
/// the order the vehicles come in. A vehicle Omoio has no terrain for gets
/// a column of its own rather than going missing.
function garageColumns(entries: Entry[]): { terrain: Terrain | null; label: string; entries: Entry[] }[] {
  const columns = [...TERRAINS, [null, t("Other")] as const].map(([terrain, label]) => ({
    terrain,
    label,
    entries: entries.filter((entry) => terrainOf(entry) === terrain),
  }));
  return columns.filter((column) => column.entries.length > 0);
}

/// Where a Sensei's class comes in the game's order, one without a class
/// last.
function battleRank(entry: Entry): number {
  const battle = battleOf(entry);
  return battle ? BATTLE_ORDER.indexOf(battle) : BATTLE_ORDER.length;
}

/// The Imaginators tab's rows, as moving through it counts them: the saved
/// crystals `SHELF` to a row, then a row of blank ones to each element, in
/// the order the tab lists them.
function crystalRows(entries: Entry[]): { element: FigureElement | null; entries: Entry[] }[] {
  const saved = entries.filter((each) => !each.fresh);
  const rows: { element: FigureElement | null; entries: Entry[] }[] = [];
  for (let first = 0; first < saved.length; first += SHELF) rows.push({ element: null, entries: saved.slice(first, first + SHELF) });
  for (const [element] of ELEMENTS) {
    const blank = entries.filter((each) => each.fresh && each.element === element);
    if (blank.length > 0) rows.push({ element, entries: blank });
  }
  return rows;
}

/// The Senseis tab's columns, one to each battle class in the game's order,
/// so finding a Knight takes one look. A Sensei Omoio has no class for gets
/// a column of its own rather than going missing.
function senseiColumns(entries: Entry[]): { battle: BattleClass | null; entries: Entry[] }[] {
  const columns: { battle: BattleClass | null; entries: Entry[] }[] = BATTLE_ORDER.map((battle) => ({
    battle,
    entries: entries.filter((each) => battleOf(each) === battle),
  }));
  columns.push({ battle: null, entries: entries.filter((each) => !battleOf(each)) });
  return columns.filter((column) => column.entries.length > 0);
}

/// The tray's columns with the villains in each, in the game's order.
function trayColumns(): { element: FigureElement | null; label: string; villains: Villain[] }[] {
  return TRAY.map(([element, label]) => ({ element, label, villains: ofElement(element) }));
}

/// An element's villains, without the traps the game has moved one out of.
function ofElement(element: FigureElement | null): Villain[] {
  return villainList.filter((villain) => villain.element === element && !villain.trap?.older);
}

/// Every villain in the tray, column by column: what the selection counts in.
function trayOrder(): Villain[] {
  return trayColumns().flatMap((column) => column.villains);
}

/// How many things the selection can be on in the open tab.
function count(): number {
  const current = tabs[tab];
  return current?.tray ? trayOrder().length : (current?.entries.length ?? 0);
}

/// How many things the selection can be on in the portal row: the figures
/// on it, and the one to bring back.
function rowLength(): number {
  return placed().length + Number(toBringBack() !== null);
}

/// Moves the selection up from the grid's `column` to the portal row, onto
/// a figure rather than the one to bring back where there is one.
function upToRow(column: number) {
  if (rowLength() === 0) return;
  zone = "portal";
  chip = Math.max(0, Math.min(column, placed().length - 1));
}

/// The same through the button that gets the pictures, where there is one.
function upFrom(column: number) {
  if (!toPicturesLine()) upToRow(column);
}

/// Whether the selection is on what the open tab lists.
function onTiles(): boolean {
  return zone === "grid" && !onPicturesLine();
}

/// Keeps the selection on something that is there. An empty portal row
/// hands it back to the grid.
function settle() {
  at = Math.max(0, Math.min(at, count() - 1));
  const on = rowLength();
  if (on === 0) zone = "grid";
  chip = Math.max(0, Math.min(chip, on - 1));
}

function drawing(element: FigureElement | null, kind: FigureKind | null): string {
  const shape = element ?? (kind && kind in MARKS ? kind : "figure");
  return `<svg viewBox="0 0 24 24" aria-hidden="true">${MARKS[shape]}</svg>`;
}

/// The colour a figure is shown in: its element's, or its kind's icon's. A
/// trophy has the colour of the races it is for, and the Kaos Trophy Kaos's.
function tintOf(element: FigureElement | null, kind: FigureKind | null, terrain: Terrain | null = null): string {
  if (!element && kind === "trophy") return `tint-${terrain ?? "kaos"}`;
  return `tint-${element ?? (kind === "item" || kind === "adventure" ? kind : "none")}`;
}

/// A terrain's icon, in the terrain's colour.
function terrainMark(terrain: Terrain): string {
  return `<svg class="portal-terrain-mark tint-${terrain}" viewBox="0 0 24 24" aria-hidden="true">${MARKS[terrain]}</svg>`;
}

/// A terrain's own symbol from the game when Omoio has read it, an
/// icon when not.
function terrainShape(into: HTMLElement, terrain: Terrain) {
  const source = fileOf(`terrain-${terrain}`);
  if (source) into.appendChild(painted(source, `tint-${terrain}`));
  else into.insertAdjacentHTML("beforeend", terrainMark(terrain));
}

/// A terrain with its name, in its colour: "Land".
function terrainPart(terrain: Terrain, words = TERRAIN_NAMES.get(terrain) ?? ""): HTMLElement {
  const part = node("span", `portal-terrain tint-${terrain}`);
  terrainShape(part, terrain);
  part.append(words);
  return part;
}

/// A vehicle's driver in the bottom corner of its picture, as a villain's
/// tile has its trap: the driver's own picture when Omoio has it, otherwise
/// a figure in the driver's colour. The element's own shape would repeat
/// the vehicle's, which nearly every driver shares.
function cornerFace(id: number, className: string): HTMLElement {
  const offer = offers.find((each) => each.id === id);
  const corner = node("span", `${className} ${tintOf(offer?.element ?? null, offer?.kind ?? null)}`);
  const face = pictureOf(id, 0);
  if (face) corner.appendChild(image(face));
  else corner.innerHTML = svg(MARKS.figure);
  return corner;
}

/// A shape painted in a colour through it, as the game's element symbols are.
function painted(source: string, tint: string): HTMLElement {
  const shape = node("span", `portal-symbol ${tint}`);
  const mask = `url("${source}")`;
  shape.style.maskImage = mask;
  shape.style.webkitMaskImage = mask;
  return shape;
}

/// The game's own symbol for an element, a white shape read out of the
/// game. `null` until Omoio has it.
function symbol(element: FigureElement | null): HTMLElement | null {
  const source = element && fileOf(`element-${element}`);
  return source ? painted(source, `tint-${element}`) : null;
}

/// An element's shape: the game's own symbol when Omoio has it, an icon
/// when not. A figure with no element gets its kind's.
function emblem(into: HTMLElement, element: FigureElement | null, kind: FigureKind | null) {
  const shape = symbol(element);
  if (shape) into.appendChild(shape);
  else into.insertAdjacentHTML("beforeend", drawing(element, kind));
}

function mark(element: FigureElement | null, kind: FigureKind | null, source: string | null): HTMLElement {
  const badge = node("span", `portal-mark ${tintOf(element, kind)}`);
  if (source) badge.append(...figureLayers([source]));
  else emblem(badge, element, kind);
  return badge;
}

/// How a swapper moves: the game's own Swap Zone badge when Omoio has it,
/// with the word, which a badge alone doesn't give someone new to them.
function movement(moves: Movement): HTMLElement {
  const part = node("span", "portal-move");
  const badge = fileOf(`movement-${moves}`);
  if (badge) part.appendChild(image(badge));
  part.append(MOVEMENT_NAMES[moves]);
  return part;
}

/// What stands in for a figure's picture until Omoio has the game's: a
/// Creation Crystal's cut gem in its element's colour, which tells it apart
/// from the element's Skylanders, and for anything else its element's shape.
function artless(into: HTMLElement, entry: Entry) {
  if (entry.kind === "crystal") into.insertAdjacentHTML("beforeend", svg(MARKS.crystal));
  else emblem(into, entry.element, entry.kind);
}

/// The picture spot at the top of a tile, with its corner badge: the
/// figure's own picture from the game when Omoio has it, its element's
/// icon when not. A swapper is its bottom with a top laid over it: its
/// own, or while a top is picked, that one, so each bottom shows the mix.
function picture(entry: Entry, badge: keyof typeof BADGES | null): HTMLElement {
  const spot = node("span", `portal-art ${tintOf(entry.element, entry.kind, terrainOf(entry))}`);
  const sources = entry.swap
    ? [entry.swap.bottom, pickedTop?.top ?? entry.swap.top].map((half) => pictureOf(half.id, half.variant))
    : [pictureOf(entry.offer?.id ?? entry.figure?.id, entry.offer?.variant ?? entry.figure?.variant)];
  if (sources.every((source) => source)) {
    const drawn = figureLayers(sources.map((source) => source!));
    spot.append(...drawn);
    untilDrawn(spot, drawn);
  } else {
    artless(spot, entry);
  }
  const kind = classOf(entry);
  const corner = kind && classCorner(kind);
  // A swapper's tile has the badge of how it moves there, since that is what
  // a player looks through them for.
  const moves = movesOf(entry);
  const way = moves && fileOf(`movement-${moves}`);
  if (corner) spot.appendChild(corner);
  else if (way) spot.appendChild(node("span", "portal-class-corner")).appendChild(image(way));
  if (badge) {
    const mark = node("span", `portal-badge ${badge}`);
    mark.innerHTML = svg(BADGES[badge][1]);
    spot.appendChild(mark);
  }
  const partner = partnerOf(entry);
  if (partner != null && (entry.offer?.kind ?? entry.figure?.kind) === "vehicle") {
    spot.appendChild(cornerFace(partner, "portal-art-face"));
  }
  return spot;
}

/// Keeps a plain shape in a picture's place until it can be drawn whole. One
/// that can't be read has the menu drawn again without it.
function untilDrawn(spot: HTMLElement, pictures: HTMLImageElement[]) {
  const ready = () => spot.classList.toggle("waiting", !pictures.every((each) => each.complete));
  ready();
  for (const each of pictures) each.addEventListener("load", ready);
}

/// The saved figures a tile puts on: one, or a swapper's two.
function goesOn(entry: Entry): Figure[] {
  const figures = entry.swap ? [savedFor(entry.swap.top), savedFor(entry.swap.bottom)] : [entry.figure];
  return figures.filter((figure) => figure !== undefined);
}

/// A swapper is one when both its halves are.
function isFavourite(entry: Entry): boolean {
  const figures = goesOn(entry);
  return figures.length === (entry.swap ? 2 : 1) && figures.every((figure) => figure.favourite);
}

function starMark(): HTMLElement {
  const star = node("span", "portal-star");
  star.innerHTML = svg(lines("star"));
  star.setAttribute("role", "img");
  star.setAttribute("aria-label", t("Favourite"));
  return star;
}

function movesOf(entry: Entry): Movement | null | undefined {
  return entry.swap ? entry.swap.bottom.movement : (entry.offer?.movement ?? entry.figure?.movement);
}

/// The line under a figure's name: the element in its colour and shape, or
/// the kind of figure when it has no element, the series where the name
/// doesn't give it, how a swapper moves, which its bottom decides, and
/// where a vehicle goes or what races a trophy is for.
function kindLine(entry: Entry): HTMLElement {
  const line = node("span", `portal-kind ${tintOf(entry.element, entry.kind, terrainOf(entry))}`);
  if (entry.element) {
    emblem(line, entry.element, null);
    line.append(ELEMENT_NAMES.get(entry.element) ?? "");
  } else if (entry.kind) {
    if (entry.kind in MARKS) line.insertAdjacentHTML("beforeend", svg(MARKS[entry.kind]));
    line.append(KIND_NAMES[entry.kind] ?? "");
  }
  const kind = classOf(entry);
  if (kind) {
    const named = node("span", `portal-class ${kind}`);
    const mark = classMark(kind);
    if (mark) named.appendChild(mark);
    named.append(CLASSES[kind].words);
    line.appendChild(named);
  }
  const series = entry.offer?.series ?? entry.figure?.series;
  if (series) line.appendChild(node("span", "portal-series", t("Series {series}", { series })));
  const moves = movesOf(entry);
  if (moves) line.appendChild(movement(moves));
  const terrain = terrainOf(entry);
  if (terrain) line.appendChild(terrainPart(terrain));
  return line;
}

/// What a SuperCharger drives, under its name, the way a swapper's tile
/// says how it moves: its vehicle's name with the vehicle's terrain.
function drivesLine(entry: Entry): HTMLElement | null {
  const partner = partnerOf(entry);
  if (classOf(entry) !== "supercharger" || partner == null) return null;
  const vehicle = offers.find((offer) => offer.id === partner);
  const name = nameOfId(partner);
  if (!name) return null;
  const line = node("span", "portal-drives");
  if (vehicle?.terrain) terrainShape(line, vehicle.terrain);
  line.append(t("Drives {name}", { name }));
  return line;
}

/// Whose halves a mixed swapper has, or while a top is picked, what it makes
/// with this bottom.
function mixLine({ swap, pair }: Entry): HTMLElement | null {
  if (!swap) return null;
  if (pair) return node("span", "portal-drives", `${baseName(swap.top.name)}, ${baseName(swap.bottom.name)}`);
  if (!pickedTop || pickedTop.top.id === swap.top.id) return null;
  return node("span", "portal-drives", t("Makes {name}", { name: mixedName(pickedTop.top, swap.bottom) }));
}

/// A battle class's symbol: the game's own white shape when Omoio has read
/// it, painted in the text's colour, an icon when not.
function battleMark(battle: BattleClass): HTMLElement {
  const source = fileOf(`class-${battle}`);
  if (source) return painted(source, "tint-ink portal-battle-shape");
  const drawn = node("span", "portal-battle-shape");
  drawn.innerHTML = svg(BATTLE_CLASSES[battle].shape);
  return drawn;
}

/// A battle class with its name: "Knight".
function battlePart(battle: BattleClass): HTMLElement {
  const part = node("span", "portal-battle");
  part.append(battleMark(battle), BATTLE_CLASSES[battle].words);
  return part;
}

/// A Sensei's battle class under its element, the way a SuperCharger's tile
/// says what it drives.
function battleLine(entry: Entry): HTMLElement | null {
  const battle = battleOf(entry);
  if (!battle) return null;
  const line = node("span", "portal-drives");
  line.appendChild(battlePart(battle));
  return line;
}

/// What a trophy unlocks in SuperChargers, and what a piece from an earlier
/// game does in it, a line to each thing. A saved trap that holds a villain
/// names it.
function doesInSuperChargers(entry: Entry): string[] {
  const kind = entry.offer?.kind ?? entry.figure?.kind;
  const id = entry.offer?.id ?? entry.figure?.id;
  if (kind === "trophy") {
    const unlocks = entry.offer?.unlocks ?? offers.find((offer) => offer.id === id)?.unlocks;
    if (!unlocks) return [];
    if (unlocks.tracks.length === 0) return [t("Race as {names} in Sky races", { names: list(unlocks.villains) })];
    return [
      t("Race as {names}, once caught in Boss Pursuit", { names: list(unlocks.villains) }),
      t("Opens {tracks}, and the Mirror and SuperVillain Cups", { tracks: list(unlocks.tracks) }),
    ];
  }
  if (kind === "trap") {
    const held = entry.figure && villainList.find((villain) => villain.trap?.path === entry.figure!.path);
    if (held) return [t("Opens {name}'s Skystones card, and gives a special attack", { name: held.name })];
  }
  const words = kind ? OLDER_PIECES[kind] : undefined;
  return words ? [words] : [];
}

/// What a trophy or a trap does in SuperChargers Racing, which has no story,
/// Academy or Skystones, and where three of the trophies' villains are
/// others, so none are named. Its Kaos Trophy does what it does in
/// SuperChargers (the Skylanders wiki's "Trap", revision 170825, and
/// "Trophies", revision 157833).
function doesInRacing(entry: Entry): string[] {
  const kind = entry.offer?.kind ?? entry.figure?.kind;
  if (kind === "trap") return [t("Gives your vehicle a boost")];
  if (kind !== "trophy") return [];
  return terrainOf(entry) ? [t("Opens a new tour with two more tracks")] : doesInSuperChargers(entry);
}

/// What a piece from an earlier game does in SuperChargers. A magic item and
/// an adventure pack's pieces each add a Legendary Treasure to Skylanders
/// Academy (Activision's "Characters and Magic Items Issues FAQ", question
/// 6, and the Skylanders wiki's "Magic Item" and "Adventure Pack", read 7
/// October 2026). A trap gives the Skylander or the vehicle a special attack
/// of its element, and a villain in it opens the villain's Skystones
/// Overdrive card, since SuperChargers catches no villains (Activision's
/// Characters FAQ, question 1, and the wiki's "Trap", read the same day).
const OLDER_PIECES: Partial<Record<FigureKind, string>> = {
  item: t("Adds a Legendary Treasure to the Academy"),
  adventure: t("Adds a Legendary Treasure to the Academy"),
  trap: t("Gives a special attack. A villain in it opens its Skystones card"),
};

/// What a piece from an earlier game does in Imaginators, where every older
/// toy works (Activision's "Skylanders Imaginators Toy FAQ", question 1,
/// read 7 October 2026). A magic item gives the Skylander on the portal
/// gold, over 500 (the Skylanders wiki's "Magic Item"), a trap 500 and
/// nothing else in the story (its "Traps"), and an adventure pack's piece
/// goes into the collection with a little treasure the first time it goes
/// on (its "Adventure Pack"). SuperChargers' vehicles race in Skylanders Racing,
/// which the map opens, and traps work there as in SuperChargers
/// (Activision's Imaginators FAQ, questions 6 and 7), and a trophy opens its
/// villains' vehicles for racing (readers' answers on
/// skylanderscharacterlist.com), all read the same day.
const IMAGINATORS_PIECES: Partial<Record<FigureKind, string>> = {
  item: t("Gives the Skylander on the portal gold"),
  adventure: t("Goes in the collection, with a little treasure the first time"),
  trap: t("Gives 500 gold, and a special attack in racing"),
  vehicle: t("Races in Skylanders Racing, from the map"),
  trophy: t("Opens its villains' vehicles for racing"),
};

function doesInImaginators(entry: Entry): string[] {
  const kind = entry.offer?.kind ?? entry.figure?.kind;
  const words = kind ? IMAGINATORS_PIECES[kind] : undefined;
  return words ? [words] : [];
}

/// What an older piece does in the game running, in the games where it does
/// something else than in its own.
const NOTES: Partial<Record<SkylandersGame, (entry: Entry) => string[]>> = {
  superchargers: (entry) => (racing ? doesInRacing(entry) : doesInSuperChargers(entry)),
  imaginators: doesInImaginators,
};

/// What there is to say of a figure beyond its kind: what an older piece
/// does, what a special edition was made for, and that one looks like any
/// other.
function notes(entry: Entry): string[] {
  const lines = [...((game && NOTES[game]?.(entry)) || [])];
  const edition = editionOf(entry);
  if (edition && EDITIONS[edition].line) lines.push(EDITIONS[edition].line);
  if ((entry.offer ?? entry.swap?.top)?.same_look) lines.push(t("Looks like the ordinary one in the game"));
  return lines;
}

/// The state of a tile's figure, as its corner shows it.
function badgeOf(entry: Entry): keyof typeof BADGES | null {
  if (entry.swap && pickedTop?.name === entry.name) return "picked";
  if (isOn(entry)) return "on";
  return entry.offer && entry.figure ? "saved" : null;
}

/// What the selection is on: a tile, or a figure in the portal row.
function pickedEntry(): Entry | undefined {
  if (zone === "grid") return tabs[tab]?.entries[at];
  const figure = placed()[chip];
  if (!figure) {
    const last = toBringBack();
    return last ? { name: nameOf(last), element: last[0].element, kind: last[0].kind, figure: last[0] } : undefined;
  }
  const guest = guests.get(figure.slot);
  const offer = offers.find((each) => (guest ? each.id === guest.id && each.variant === guest.variant : each.name === figure.name));
  return { name: calledIn(figure.slot), element: offer?.element ?? null, kind: offer?.kind ?? null, offer };
}

/// The line over the buttons that says what is picked, so the tiles can keep
/// to a picture and a name: its name, element and kind, what else there is to
/// know of it, and whether it is on the portal.
function renderPicked(entry: Entry): HTMLElement {
  const line = node("div", "portal-picked");
  line.append(node("span", "portal-picked-name", entry.name), kindLine(entry));
  const more = drivesLine(entry) ?? battleLine(entry) ?? mixLine(entry);
  if (more) line.appendChild(more);
  const said = notes(entry).join(". ");
  const note = node("span", "portal-picked-note", said);
  note.title = said;
  line.appendChild(note);
  const badge = zone === "portal" && placed()[chip] ? "on" : badgeOf(entry);
  if (badge) {
    const state = node("span", `portal-picked-state ${badge}`);
    state.innerHTML = svg(BADGES[badge][1]);
    state.append(BADGES[badge][0]);
    line.appendChild(state);
  }
  return line;
}

/// Whether a tab is a wall of tiles, with the line that says what is picked,
/// rather than one with a card beside its list.
function isWall(shown: Tab | undefined): boolean {
  return Boolean(shown && !shown.tray && !shown.garage && !shown.crystals && !shown.senseis && !shown.modes);
}

function renderHead(): HTMLElement {
  const head = node("div", "portal-head");
  head.appendChild(node("div", "portal-title", t("Portal")));
  const row = node("div", "portal-on");
  const on = placed();
  if (on.length === 0) row.appendChild(node("span", "portal-quiet", t("Nothing on the portal.")));
  const pairs = superCharged();
  const unmanned = pairsUp() && !driverOn();
  // A SuperCharged pair sits in one frame, its driver first, with the mark
  // the game's lightning stands for.
  let frame: HTMLElement | null = null;
  on.forEach((figure, index) => {
    const guest = guests.get(figure.slot);
    const known = offers.find((offer) => (guest ? offer.id === guest.id && offer.variant === guest.variant : offer.name === figure.name));
    const called = calledIn(figure.slot);
    // Two that go by one name are told apart by their files' names.
    const twins = on.filter((other) => calledIn(other.slot) === called).length > 1;
    const file = slotFiles[figure.slot];
    const button = node("button", zone === "portal" && index === chip ? "portal-chip sel" : "portal-chip");
    button.append(
      mark(known?.element ?? null, known?.kind ?? null, pictureOf(guest?.id ?? known?.id, guest?.variant ?? known?.variant)),
      node("span", "", twins && file ? fileName(file.path) : called)
    );
    if (unmanned && holds(figure.slot, "vehicle")) {
      const alone = node("span", "portal-chip-alone");
      alone.innerHTML = svg(MARKS.figure);
      alone.append(t("Needs a driver"));
      button.appendChild(alone);
    }
    // A trap says which villain it brings with it.
    const villain = heldIn(figure.slot);
    if (villain) {
      button.append(...parts("with {villain} ## a trap with a villain in it", { villain: node("span", "", villain.name) }).map((piece) => (typeof piece === "string" ? node("span", "portal-with", piece.trim()) : piece)));
      const face = fileOf(`villain-${villain.id}`);
      if (face) {
        const picture = image(face);
        picture.className = "portal-chip-villain";
        button.appendChild(picture);
      }
    }
    button.onclick = () => {
      zone = "portal";
      chip = index;
      void act(takeOff);
    };
    if (pairs.some((pair) => pair.driver === figure.slot)) {
      frame = node("span", "portal-pair");
      frame.setAttribute("role", "group");
      frame.setAttribute("aria-label", t("SuperCharged"));
      const label = node("span", "portal-pair-mark");
      label.innerHTML = svg(MARKS.supercharged);
      label.append(t("SuperCharged"));
      frame.append(label, button);
      row.appendChild(frame);
    } else if (frame && pairs.some((pair) => pair.vehicle === figure.slot)) {
      frame.appendChild(button);
      frame = null;
    } else {
      row.appendChild(button);
    }
  });
  const last = toBringBack();
  if (last) row.appendChild(backChip(last, zone === "portal" && chip === on.length));
  head.appendChild(row);
  return head;
}

/// The last thing in the portal row: the Skylander that was on last, to
/// swap back for.
function backChip(figures: Figure[], selected: boolean): HTMLElement {
  const button = node("button", `portal-chip portal-back${selected ? " sel" : ""}`);
  const [first] = figures;
  button.append(mark(first.element, first.kind, pictureOf(first.id, first.variant)), node("span", "", t("Bring back {name}", { name: nameOf(figures) })));
  // The pad's button that closes the menu can't do this too. The key can.
  if (opener !== "LT" || named("LT") === "L") button.appendChild(node("kbd", "", named("LT")));
  button.onclick = () => void act(bringBack);
  return button;
}

/// The search box, in the tabs' place while it is open.
function renderSearch(): HTMLElement {
  const nav = node("div", "portal-nav portal-search");
  nav.insertAdjacentHTML("beforeend", svg(MARKS.search));
  const close = node("button", "portal-bumper", t("Close search"));
  close.tabIndex = -1;
  close.onclick = closeSearch;
  nav.append(field, close);
  return nav;
}

function renderTabs(): HTMLElement {
  if (searching) return renderSearch();
  const nav = node("div", "portal-nav");
  const bar = node("div", "portal-tabs");
  bar.onscroll = trimTabs;
  bar.setAttribute("role", "tablist");
  tabs.forEach((each, index) => {
    const button = node("button", index === tab ? "portal-tab sel" : "portal-tab");
    button.setAttribute("role", "tab");
    button.setAttribute("aria-selected", String(index === tab));
    // An element without the game's own symbol yet gets an icon for
    // it, as its figures' tiles do, so every tab has a shape to go by.
    if (each.element) {
      const own = symbol(each.element);
      if (own) button.appendChild(own);
      else button.insertAdjacentHTML("beforeend", `<svg class="portal-tab-mark tint-${each.element}" viewBox="0 0 24 24" aria-hidden="true">${MARKS[each.element]}</svg>`);
    } else if (each.mark) {
      const badge = TAB_BADGES[each.mark];
      const own = badge ? fileOf(badge) : null;
      if (own) button.appendChild(image(own)).className = "portal-tab-badge";
      else button.insertAdjacentHTML("beforeend", `<svg class="portal-tab-mark ${each.mark} tint-${each.mark}" viewBox="0 0 24 24" aria-hidden="true">${MARKS[each.mark]}</svg>`);
    }
    button.append(each.label);
    button.onclick = () => showTab(index);
    bar.appendChild(button);
  });
  const search = node("button", "portal-bumper portal-search-open");
  search.tabIndex = -1;
  search.innerHTML = svg(MARKS.search);
  search.append(t("Search"), node("kbd", "", named("RT")));
  search.onclick = openSearch;
  nav.append(bumper("LB", t("Previous tab")), bar, bumper("RB", t("Next tab")), search);
  return nav;
}

function renderBody(): HTMLElement {
  if (tabs[tab]?.tray) return renderTray();
  if (tabs[tab]?.garage) return renderGarage();
  if (tabs[tab]?.crystals) return renderCrystals();
  if (tabs[tab]?.senseis) return renderSenseis();
  if (tabs[tab]?.modes) return modes.body();
  const body = node("div", "portal-body portal-wall");
  const current = tabs[tab];
  if (!current || current.entries.length === 0) {
    body.appendChild(
      node(
        "div",
        "portal-quiet",
        asking
          ? t("Getting the characters…")
          : searching
            ? field.value.trim()
              ? t("No figure found. Try fewer letters.")
              : t("Type a name, an element or an occasion, such as Christmas.")
            : offers.length === 0
              ? t("No saved figures yet.")
              : mine.length > 0
                ? t("No saved figures made for this game yet. Your others are under From earlier games.")
                : t("No saved figures yet. Choose a character under its element and it is saved here.")
      )
    );
    return body;
  }
  const grid = node("div", "portal-grid portal-figures");
  const heads = new Map(current.groups?.map((group) => [group.entries[0], group]));
  current.entries.forEach((entry, index) => {
    const group = heads.get(entry);
    if (group) {
      const head = node("div", "portal-shelf-head");
      head.append(node("b", "", group.label), node("span", "", plural(group.entries.length, "1 figure", "{n} figures")));
      grid.appendChild(head);
    }
    const badge = badgeOf(entry);
    const tile = node("button", `portal-item${onTiles() && index === at ? " sel" : ""}${badge ? ` ${badge}` : ""}`);
    const kind = classOf(entry);
    const series = entry.offer?.series ?? entry.figure?.series;
    const moves = movesOf(entry);
    const terrain = terrainOf(entry);
    // As the line over the buttons says it, for a screen reader on the tile.
    const said = [
      entry.name,
      (entry.element && ELEMENT_NAMES.get(entry.element)) ?? (entry.kind && KIND_NAMES[entry.kind]),
      kind && CLASSES[kind].words,
      series && t("Series {series}", { series }),
      moves && MOVEMENT_NAMES[moves],
      terrain && TERRAIN_NAMES.get(terrain),
      (drivesLine(entry) ?? battleLine(entry) ?? mixLine(entry))?.textContent,
      ...notes(entry),
      badge && BADGES[badge][0],
      isFavourite(entry) && t("Favourite"),
    ];
    tile.setAttribute("aria-label", said.filter(Boolean).join(", "));
    tile.title = entry.name;
    tile.append(picture(entry, badge), nameUnder(entry));
    lock(tile, entry);
    pressed(tile, index);
    grid.appendChild(tile);
  });
  body.appendChild(grid);
  return body;
}

/// What stands under a figure's picture: its element's symbol, its name and
/// a favourite's star. The place is the same height whatever the name, so
/// the rows are even.
function nameUnder(entry: Entry): HTMLElement {
  const name = node("span", `portal-name ${tintOf(entry.element, entry.kind, terrainOf(entry))}`);
  if (entry.element || (entry.kind && entry.kind in MARKS)) emblem(name, entry.element, entry.kind);
  name.append(entry.name);
  if (isFavourite(entry)) name.appendChild(starMark());
  const place = node("span", "portal-under");
  place.appendChild(name);
  return place;
}

/// A click on a tile does what the bottom face button does, and a right
/// click lists the rest.
function pressed(tile: HTMLElement, index: number) {
  const pick = () => {
    zone = "grid";
    at = index;
  };
  tile.onclick = () => {
    pick();
    void act(choose);
  };
  tile.oncontextmenu = (event) => {
    event.preventDefault();
    if (questionUp() || renaming()) return;
    pick();
    render();
    void act(more);
  };
}

/// Whether a tile's figure only follows a Skylander, as a Sidekick does in
/// the games before Trap Team, where it counts as nobody.
function follows(kind: FigureClass | null): boolean {
  return kind === "mini" && (game === "spyro" || game === "giants" || game === "swapforce");
}

function lockedOut(entry: Entry): boolean {
  const half = pickedTop ? entry.swap?.bottom : entry.swap?.top;
  const id = half?.id ?? entry.offer?.id ?? entry.figure?.id;
  return id != null && modes.locked(id, entry.kind, follows(classOf(entry)));
}

/// Marks a tile whose Skylander isn't in the run that is on. It can still
/// go on, as a guest.
function lock(tile: HTMLElement, entry: Entry) {
  if (!lockedOut(entry)) return;
  tile.classList.add("locked");
  // A tile's own label is said in place of what is on its picture.
  tile.setAttribute("aria-label", `${tile.getAttribute("aria-label")}, ${t("Not in this game mode")}`);
  tile.firstElementChild!.appendChild(lockBadge());
}

// ---- the villains ----

/// A villain's name of three words kept to two lines, however narrow its
/// column, so the rows line up across the tray: the shorter two stay together.
function inTwoLines(name: string): string {
  const words = name.split(" ");
  if (words.length !== 3) return name;
  const [first, middle, last] = words;
  return first.length <= last.length ? `${first}\u00a0${middle} ${last}` : `${first} ${middle}\u00a0${last}`;
}

/// A villain not caught yet: the shape the villains go by, empty.
const SLOT = icon("hexagon", "portal-slot");

/// The shapes the tally's three counts go by, as well as by their words.
const TALLY_SHAPES = {
  trapped: lines("gem"),
  loose: lines("circle"),
  none: lines("circle-dashed"),
};

/// The saved trap figure that holds a villain.
function trapFigure(villain: Villain): Figure | undefined {
  return mine.find((figure) => figure.path === villain.trap?.path);
}

/// The offer a game mode's trap was made from.
function runTrap(villain: Villain): Offer | undefined {
  const trap = villain.trap;
  return trap?.of_run ? offers.find((offer) => offer.id === trap.id && offer.variant === trap.variant) : undefined;
}

/// The name the portal gives the trap holding a villain.
function trapName(villain: Villain): string {
  const own = runTrap(villain);
  if (own) return own.name;
  const figure = trapFigure(villain);
  return figure ? portalName({ name: figure.name, element: null, kind: null, figure }) : (villain.trap?.name ?? "");
}

/// The slot the trap holding a villain is in, or -1: by its file when Omoio
/// put it on, by its name in a slot whose file Omoio doesn't know.
function trapSlot(villain: Villain): number {
  if (!villain.trap) return -1;
  const byFile = slotOfFile(villain.trap.path);
  if (byFile >= 0) return byFile;
  const name = trapName(villain);
  if (villain.trap.of_run) return onPortal.findIndex((held, slot) => held === name && modes.holds(slot));
  return onPortal.findIndex((held, slot) => held === name && !slotFiles[slot] && !modes.holds(slot));
}

function trapOn(villain: Villain): boolean {
  return trapSlot(villain) >= 0;
}

/// The villain the figure in `slot` holds: the one in its file when Omoio
/// knows which file it is, otherwise the one in the only saved trap of its
/// name.
function heldIn(slot: number): Villain | undefined {
  const file = slotFiles[slot];
  if (file) return villainList.find((villain) => villain.trap?.path === file.path);
  if (modes.holds(slot)) return villainList.find((villain) => villain.trap?.of_run && trapName(villain) === onPortal[slot]);
  const holding = villainList.filter((villain) => villain.trap && !villain.trap.of_run && trapName(villain) === onPortal[slot]);
  return holding.length === 1 ? holding[0] : undefined;
}

/// A villain's picture: in its trap's frame when caught, or as it escaped
/// when caught before and in no trap now.
function villainPicture(villain: Villain): string | null {
  if (!villain.caught) return null;
  const own = fileOf(`villain-${villain.id}`);
  return villain.trap ? own : (fileOf(`villain-${villain.id}-loose`) ?? own);
}

function elementWords(element: FigureElement | null): string {
  return element ? (ELEMENT_NAMES.get(element) ?? "") : "Kaos";
}

/// How to catch a villain not caught yet: with a trap of its element, and
/// Kaos with his own.
function catchWith(villain: Villain): string {
  if (!villain.element) return t("Only the Kaos trap can hold it.");
  const element = elementWords(villain.element);
  return /^[aeiou]/.test(villain.element) ? t("Catch it with an {element} trap.", { element }) : t("Catch it with a {element} trap.", { element });
}

/// How many different villains these are: one in two traps counts once.
function countVillains(villains: Villain[]): number {
  return new Set(villains.map((villain) => villain.id)).size;
}

/// How many villains are caught, how many of those sit in a trap, and a bar
/// that fills as the collection does.
function renderTally(): HTMLElement {
  const total = countVillains(villainList);
  const trapped = countVillains(villainList.filter((villain) => villain.trap));
  const caught = countVillains(villainList.filter((villain) => villain.caught));
  const tally = node("div", "portal-tally");
  const said = node("div", "portal-count");
  said.append(...parts("{caught} of {total} villains caught", { caught: node("b", "", String(caught)), total: String(total) }).map((piece) => (typeof piece === "string" ? node("span", "", piece.trim()) : piece)));
  const bar = node("div", "portal-bar");
  bar.setAttribute("aria-hidden", "true");
  for (const [part, share] of [["trapped", trapped], ["loose", caught - trapped]] as const) {
    const fill = node("i", part);
    fill.style.width = `${(share / total) * 100}%`;
    bar.appendChild(fill);
  }
  const legend = node("div", "portal-legend");
  const counts: [keyof typeof TALLY_SHAPES, string, number][] = [
    ["trapped", t("In a trap"), trapped],
    ["loose", t("Caught, not in a trap"), caught - trapped],
    ["none", t("Not caught yet"), total - caught],
  ];
  for (const [part, words, number] of counts) {
    const item = node("span", part);
    item.insertAdjacentHTML("beforeend", `<svg viewBox="0 0 24 24" aria-hidden="true">${TALLY_SHAPES[part]}</svg>`);
    item.append(words, node("b", "", String(number)));
    legend.appendChild(item);
  }
  tally.append(said, bar, legend);
  return tally;
}

/// One villain in its column: its picture in the slot once caught, with the
/// trap that holds it in the corner.
function villainTile(villain: Villain, index: number): HTMLElement {
  const state = villain.trap ? "trapped" : villain.caught ? "loose" : "none";
  const fresh = caughtNew.has(villain.id);
  const tile = node("button", `portal-villain ${state}${onTiles() && index === at ? " sel" : ""}${fresh ? " new" : ""}`);
  const name = villain.name;
  tile.setAttribute(
    "aria-label",
    villain.trap
      ? t("{villain}, in {trap}", { villain: name, trap: trapName(villain) })
      : villain.caught
        ? t("{villain}, caught, not in a trap", { villain: name })
        : t("{villain}, not caught yet", { villain: name })
  );
  const art = node("span", "portal-villain-art");
  art.insertAdjacentHTML("beforeend", SLOT);
  const face = villainPicture(villain);
  if (face) art.appendChild(image(face));
  if (villain.trap) {
    const badge = node("span", "portal-villain-trap");
    const trap = pictureOf(villain.trap.id, villain.trap.variant);
    if (trap) badge.appendChild(image(trap));
    else badge.insertAdjacentHTML("beforeend", `<svg viewBox="0 0 24 24" aria-hidden="true">${MARKS.trap}</svg>`);
    art.appendChild(badge);
  }
  if (fresh) art.appendChild(node("span", "portal-villain-new", t("New")));
  else if (villain.trap?.variant_form) art.appendChild(node("span", "portal-villain-new", t("Variant")));
  tile.append(art, node("span", "portal-villain-name", inTwoLines(villain.name)));
  pressed(tile, index);
  return tile;
}

/// What a card beside a list begins with: the picture, the name and what kind
/// it is. With larger text or on a low screen the picture stands beside the
/// words, which leaves the rest of the card its room.
function cardHead(art: HTMLElement, name: string, kind: HTMLElement): HTMLElement {
  const head = node("div", "portal-card-head");
  const words = node("div", "portal-card-words");
  words.append(node("div", "portal-villain-card-name", name), kind);
  head.append(art, words);
  return head;
}

/// The villain picked in the tray: its picture, its element, the trap that
/// holds it, and the rest of its element.
function renderVillain(villain: Villain | undefined): HTMLElement {
  const card = node("div", `portal-villain-card tint-${villain?.element ?? "kaos"}`);
  if (!villain) return card;
  const art = node("div", "portal-villain-card-art");
  const face = villainPicture(villain);
  if (face) art.appendChild(image(face));
  else art.insertAdjacentHTML("beforeend", SLOT);
  const line = node("div", "portal-kind");
  if (villain.element) emblem(line, villain.element, null);
  const kind = villain.element ? t("{element} villain", { element: elementWords(villain.element) }) : "Kaos";
  line.append(villain.trap?.variant_form ? t("{villain}, variant", { villain: kind }) : kind);
  card.append(cardHead(art, villain.name, line));
  if (villain.trap) {
    card.appendChild(node("div", "portal-label", t("In this trap")));
    const held = node("div", "portal-held");
    const picture = node("span", "portal-held-art");
    const trap = pictureOf(villain.trap.id, villain.trap.variant);
    if (trap) picture.appendChild(image(trap));
    const words = node("div", "portal-held-words");
    words.append(node("b", "", trapName(villain)), node("span", "", t("{element} trap", { element: elementWords(villain.trap.element) })));
    if (trapOn(villain)) {
      const on = node("span", "portal-held-on");
      on.innerHTML = `<svg viewBox="0 0 24 24" aria-hidden="true">${BADGES.on[1]}</svg>`;
      on.append(BADGES.on[0]);
      words.appendChild(on);
    }
    held.append(picture, words);
    card.appendChild(held);
  } else {
    card.appendChild(
      node("p", "portal-villain-note", villain.caught ? t("Not in one of your traps now.") : `${t("Not caught yet.")} ${catchWith(villain)}`)
    );
  }
  const plan = trapPlan(villain);
  if (plan) {
    card.classList.add("with-trap");
    if (!face) card.classList.add("no-face");
    card.append(...renderPlan(villain, plan));
  }
  if (onWii && plan?.does !== "unsure" && filled().some(({ slot }) => holds(slot, "trap"))) {
    card.appendChild(node("p", "portal-villain-note", t("A villain you catch shows here once its trap is off the portal.")));
  }
  const kin = ofElement(villain.element);
  if (kin.length > 1) {
    card.appendChild(node("div", "portal-label portal-element-villains", t("{element} villains", { element: elementWords(villain.element) })));
    const row = node("div", "portal-kin portal-element-villains");
    for (const other of kin) {
      const spot = node("span", other === villain ? "portal-kin-villain me" : "portal-kin-villain");
      const face = villainPicture(other);
      if (face) spot.appendChild(image(face));
      else spot.insertAdjacentHTML("beforeend", SLOT);
      row.appendChild(spot);
    }
    card.appendChild(row);
  }
  return card;
}

/// What there is to do about a trap for a villain that is in none: one to
/// put on, with the traps it takes the place of, or none, since the portal
/// has an empty one that fits, one Omoio can't tell is empty, or a friend's.
type TrapPlan =
  | { does: "put"; name: string; figure?: Figure; offer?: Offer; id: number | null; variant: number | null; leaves: number[] }
  | { does: "on" | "unsure" | "friends"; slot: number };

/// The trap in `slot`, as its file says when Omoio knows which file it is.
function trapIn(slot: number): { figure?: Figure; offer?: Offer } {
  const offer = offers.find((each) => each.kind === "trap" && each.name === onPortal[slot]);
  const file = slotFiles[slot];
  if (file) return { figure: mine.find((figure) => figure.path === file.path), offer };
  return { figure: modes.holds(slot) ? modeTraps?.find((trap) => trap.id === offer?.id && trap.variant === offer?.variant) : undefined, offer };
}

/// The trap to put on for a villain, picked by `availableTrap`. `null` for a
/// villain in a trap, which that trap brings along, and when none can be made.
function trapPlan(villain: Villain): TrapPlan | null {
  const makes = offers.filter((offer) => fits(villain, offer));
  if (villain.trap || makes.length === 0) return null;
  for (const [slot, guest] of guests) {
    if (offers.some((offer) => offer.kind === "trap" && offer.id === guest.id)) return { does: "friends", slot };
  }
  const leaves = filled().map(({ slot }) => slot).filter((slot) => holds(slot, "trap"));
  let unsure = -1;
  for (const slot of leaves) {
    const { figure, offer } = trapIn(slot);
    const trap = figure ?? offer;
    if (!trap || !fits(villain, trap)) continue;
    if (figure?.empty) return { does: "on", slot };
    if (!(figure ? figure.holds : heldIn(slot))) unsure = slot;
  }
  if (unsure >= 0) return { does: "unsure", slot: unsure };
  // A game mode with new figures takes only its own traps, one of each.
  const own = modes.bringsOwn(makes[0].id);
  if (own && !modeTraps) return null;
  const saved = own ? modeTraps! : mine;
  const picked = availableTrap(villain, saved, own ? makes.filter((offer) => !saved.some((trap) => trap.id === offer.id && trap.variant === offer.variant)) : makes);
  if (!picked) return null;
  if ("offer" in picked) return { does: "put", name: picked.offer.name, offer: picked.offer, id: picked.offer.id, variant: picked.offer.variant, leaves };
  const { name, id, variant } = picked.saved;
  return { does: "put", name, figure: picked.saved, id, variant, leaves };
}

/// What a plan comes to, to tell whether it is still the one on the screen.
function planKey(plan: TrapPlan | null): string {
  if (plan?.does !== "put") return plan ? `${plan.does} ${plan.slot}` : "";
  return [plan.figure?.path ?? "new", plan.id, plan.variant, ...plan.leaves.map((slot) => onPortal[slot])].join("|");
}

/// Which trap it is before anything happens, what comes off for it, and the
/// button that puts it on.
function renderPlan(villain: Villain, plan: TrapPlan): HTMLElement[] {
  if (plan.does === "friends") return [node("p", "portal-villain-note", t("A friend's trap is on the portal. The game takes one at a time."))];
  const element = elementWords(villain.element);
  const on = plan.does !== "put";
  const trap = on ? (trapIn(plan.slot).figure ?? trapIn(plan.slot).offer) : plan;
  const held = node("div", "portal-held");
  const picture = node("span", "portal-held-art");
  const source = pictureOf(trap?.id, trap?.variant);
  if (source) picture.appendChild(image(source));
  else {
    picture.classList.add("drawn");
    picture.innerHTML = svg(MARKS.trap);
  }
  const words = node("div", "portal-held-words");
  const state = plan.does === "unsure" ? t("{element} trap", { element }) : !on && plan.offer ? t("New {element} trap", { element }) : t("Empty {element} trap", { element });
  words.append(node("b", "", on ? calledIn(plan.slot) : plan.name), node("span", "", state));
  if (on) {
    const mark = node("span", "portal-held-on");
    mark.innerHTML = svg(BADGES.on[1]);
    mark.append(BADGES.on[0]);
    words.appendChild(mark);
  } else if (soldIn(villain, { ...plan, element: null, kind: "trap" })) {
    words.appendChild(node("span", "", t("The one {villain} was sold in", { villain: villain.name })));
  }
  held.append(picture, words);
  const shown: HTMLElement[] = [node("div", "portal-label", on ? t("Trap") : t("Available trap")), held];
  if (plan.does === "unsure") shown.push(node("p", "portal-villain-note", t("Omoio can't tell if it is empty while it is on. Take it off to use another.")));
  if (plan.does !== "put") return shown;
  // What comes off stays in sight with the button, however low the screen.
  const foot = node("div", "portal-card-foot");
  if (plan.leaves.length > 0) foot.append(node("p", "portal-villain-note", t("Takes {names} off the portal.", { names: list(plan.leaves.map(calledIn)) })));
  const put = node("button", "portal-card-action");
  if (zone === "grid") put.append(node("kbd", "", named("North")));
  put.append(t("Put available trap on"));
  put.onclick = (event) => {
    // The second click of a double-click.
    if (event.detail > 1) return;
    zone = "grid";
    void act(putAvailableTrap);
  };
  foot.append(put);
  shown.push(foot);
  return shown;
}

/// The villains tab, laid out as a collector's tray: a column to each
/// element, every villain in it, caught or not, and the one picked beside.
function renderTray(): HTMLElement {
  const body = node("div", "portal-body portal-tray");
  const order = trayOrder();
  const main = node("div", "portal-tray-main");
  main.dataset.scroll = "villains";
  const columns = node("div", "portal-tray-columns");
  // The name, the count and the longest column's villains.
  columns.style.setProperty("--rows", String(2 + Math.max(...trayColumns().map((column) => column.villains.length))));
  for (const column of trayColumns()) {
    const tint = `tint-${column.element ?? "kaos"}`;
    const shown = node("div", `portal-tray-column ${tint}`);
    const name = node("div", "portal-tray-column-name");
    emblem(name, column.element ?? "kaos", null);
    name.append(column.label);
    const got = countVillains(column.villains.filter((villain) => villain.caught));
    const all = countVillains(column.villains);
    shown.append(name, node("div", got === all ? "portal-tray-column-n full" : "portal-tray-column-n", t("{got} of {all}", { got, all })));
    for (const villain of column.villains) shown.appendChild(villainTile(villain, order.indexOf(villain)));
    columns.appendChild(shown);
  }
  main.append(renderTally(), columns);
  body.append(main, renderVillain(order[at]));
  return body;
}

// ---- the garage ----

/// SuperChargers' vehicles as a garage: a column to each terrain, so Land,
/// Sea and Sky tell apart at a glance as the tray's elements do, what drives
/// now above them, and the vehicle picked beside. Each column scrolls on its
/// own, so the other two stay in view.
function renderGarage(): HTMLElement {
  const body = node("div", "portal-body portal-tray portal-garage");
  const entries = tabs[tab]?.entries ?? [];
  const main = node("div", "portal-garage-main");
  const columns = node("div", "portal-garage-columns");
  let index = 0;
  for (const column of garageColumns(entries)) {
    const shown = node("div", `portal-garage-column tint-${column.terrain ?? "none"}`);
    shown.dataset.scroll = column.label;
    const head = node("div", "portal-garage-column-head");
    const name = node("div", "portal-tray-column-name");
    if (column.terrain) terrainShape(name, column.terrain);
    name.append(column.label);
    const saved = column.entries.filter((entry) => entry.figure).length;
    const all = column.entries.length;
    head.append(name, node("div", saved === all ? "portal-tray-column-n full" : "portal-tray-column-n", t("{saved} of {all} saved", { saved, all })));
    shown.appendChild(head);
    // A vehicle's variants follow it in one group, set in under it.
    let group: HTMLElement | null = null;
    let groupOf: number | null = null;
    for (const entry of column.entries) {
      const id = entry.offer?.id ?? null;
      if (!group || id !== groupOf) {
        group = node("div", "portal-car-group");
        shown.appendChild(group);
        groupOf = id;
      }
      group.appendChild(vehicleTile(entry, index, group.childElementCount > 0));
      index += 1;
    }
    columns.appendChild(shown);
  }
  main.append(renderGarageStatus(), columns);
  body.append(main, renderVehicle(entries[at]));
  return body;
}

/// One vehicle in its column: its picture with its driver's face in the
/// corner, its name, and whether it is on the portal, saved or new.
function vehicleTile(entry: Entry, index: number, variant: boolean): HTMLElement {
  const on = isOn(entry);
  const charged = on && superCharged().some((pair) => pair.vehicle === slotOf(entry));
  const tile = node(
    "button",
    `portal-car${onTiles() && index === at ? " sel" : ""}${on ? " on" : ""}${variant ? " variant" : ""}`
  );
  const driver = partnerOf(entry);
  const driverName = driver == null ? null : nameOfId(driver);
  const terrain = terrainOf(entry);
  const state = charged ? t("SuperCharged") : on ? t("On the portal") : entry.figure ? t("Saved ## a vehicle, crystal or Sensei you have") : t("New ## a vehicle");
  tile.setAttribute(
    "aria-label",
    [entry.name, terrain && TERRAIN_VEHICLES[terrain], driverName && t("{name} SuperCharges it", { name: driverName }), state]
      .filter(Boolean)
      .join(", ")
  );
  const art = node("span", `portal-car-art ${tintOf(entry.element, entry.kind)}`);
  const source = pictureOf(entry.offer?.id ?? entry.figure?.id, variantOf(entry));
  if (source) art.appendChild(image(source));
  else emblem(art, entry.element, entry.kind);
  if (driver != null) art.appendChild(cornerFace(driver, "portal-car-face"));
  if (entry.figure?.favourite) art.appendChild(starMark());
  const line = node("span", `portal-car-state ${charged ? "charged" : on ? "on" : entry.figure ? "saved" : "new"}`);
  if (charged) line.innerHTML = svg(MARKS.supercharged);
  else if (on) line.innerHTML = svg(BADGES.on[1]);
  else if (entry.figure) line.innerHTML = svg(BADGES.saved[1]);
  else line.innerHTML = svg(BADGES.new[1]);
  line.append(charged ? t("SuperCharged") : on ? t("On the portal") : entry.figure ? t("Saved ## a vehicle, crystal or Sensei you have") : t("New ## a vehicle"));
  const words = node("span", "portal-car-words");
  words.append(node("span", "portal-car-name", entry.name), line);
  tile.append(art, words);
  lock(tile, entry);
  pressed(tile, index);
  return tile;
}

/// What drives now, above the garage: the vehicle on the portal and who is
/// at its wheel, or that none is on.
function renderGarageStatus(): HTMLElement {
  const status = node("div", "portal-garage-status");
  const art = node("span", "portal-garage-status-art");
  const words = node("div", "portal-garage-status-words");
  const vehicle = vehiclesOn()[0];
  if (!vehicle) {
    art.innerHTML = svg(MARKS.vehicle);
    words.append(node("b", "", t("No vehicle on the portal")), node("span", "", t("The game uses one vehicle at a time.")));
  } else {
    const face = pictureNamed(vehicle.name)[0];
    if (face) art.appendChild(image(face));
    else art.innerHTML = svg(MARKS.vehicle);
    const pair = superCharged().find((each) => each.vehicle === vehicle.slot);
    const partner = characterIn(vehicle.slot)?.partner;
    const partnerName = partner == null ? null : nameOfId(partner);
    if (pair) {
      status.classList.add("charged");
      words.append(node("b", "", t("{name} is SuperCharged", { name: calledIn(vehicle.slot) })), node("span", "", t("{name} is driving it.", { name: calledIn(pair.driver) })));
    } else if (!driverOn()) {
      status.classList.add("alone");
      words.append(
        node("b", "", t("{name} needs a driver", { name: calledIn(vehicle.slot) })),
        node("span", "", partnerName ? t("Put a Skylander on. {name} would SuperCharge it.", { name: partnerName }) : t("Put a Skylander on to drive it."))
      );
    } else {
      words.append(
        node("b", "", t("{name} is on the portal", { name: calledIn(vehicle.slot) })),
        node("span", "", partnerName ? t("{name} would SuperCharge it.", { name: partnerName }) : t("A Skylander on the portal drives it."))
      );
    }
  }
  status.append(art, words);
  return status;
}

/// The vehicle picked in the garage: its picture, where it goes, its
/// element, the SuperCharger it was made for, and whether its figure is
/// saved and on the portal. A button puts it on with its SuperCharger, for
/// the mouse; the pad has the top face button for that.
function renderVehicle(entry: Entry | undefined): HTMLElement {
  const card = node("div", `portal-villain-card portal-car-card ${tintOf(entry?.element ?? null, "vehicle")}`);
  if (!entry) return card;
  const art = node("div", "portal-villain-card-art");
  const source = pictureOf(entry.offer?.id ?? entry.figure?.id, variantOf(entry));
  if (source) art.appendChild(image(source));
  else emblem(art, entry.element, entry.kind);
  const line = node("div", "portal-kind");
  const terrain = terrainOf(entry);
  if (terrain) line.appendChild(terrainPart(terrain, TERRAIN_VEHICLES[terrain]));
  if (entry.element) {
    const element = node("span", `portal-card-element tint-${entry.element}`);
    emblem(element, entry.element, null);
    element.append(ELEMENT_NAMES.get(entry.element) ?? "");
    line.appendChild(element);
  }
  card.append(cardHead(art, entry.name, line));
  const pair = pairOf(entry);
  const on = isOn(entry);
  if (pair) {
    const driver = pair.driver;
    const driverOnNow = slotWith(driver.id) >= 0;
    const charged = on && driverOnNow;
    card.appendChild(node("div", "portal-label", t("Its SuperCharger")));
    const held = node("div", `portal-held${charged ? " charged" : ""}`);
    const face = node("span", `portal-held-art ${tintOf(driver.offer?.element ?? null, "character")}`);
    const picture = pictureOf(driver.id, driver.offer?.variant ?? driver.figure?.variant);
    if (picture) face.appendChild(image(picture));
    else emblem(face, driver.offer?.element ?? null, "character");
    const words = node("div", "portal-held-words");
    words.append(node("b", "", driver.name), node("span", "", driver.figure ? t("Saved ## a vehicle, crystal or Sensei you have") : t("New, made the first time it goes on")));
    if (driverOnNow) {
      const state = node("span", charged ? "portal-held-on charged" : "portal-held-on");
      state.innerHTML = svg(charged ? MARKS.supercharged : BADGES.on[1]);
      state.append(charged ? t("SuperCharged") : BADGES.on[0]);
      words.appendChild(state);
    }
    held.append(face, words);
    card.appendChild(held);
  }
  card.appendChild(node("div", "portal-label", t("This figure")));
  const kept = node("div", `portal-car-kept ${entry.figure ? "saved" : "new"}`);
  kept.innerHTML = svg(entry.figure ? BADGES.saved[1] : BADGES.new[1]);
  kept.append(entry.figure ? t("Saved, keeps its mods") : t("New, made the first time it goes on"));
  card.appendChild(kept);
  if (on) {
    const state = node("div", "portal-car-kept on");
    state.innerHTML = svg(BADGES.on[1]);
    state.append(BADGES.on[0]);
    card.appendChild(state);
  }
  if (pair && !pairOn(entry)) {
    const both = node("button", "portal-card-action");
    both.append(node("kbd", "", named("North")), pairWords(entry, pair.other));
    both.onclick = () => {
      zone = "grid";
      void act(pairUp);
    };
    const foot = node("div", "portal-card-foot");
    foot.appendChild(both);
    card.appendChild(foot);
  }
  card.appendChild(node("p", "portal-villain-note", t("Any Skylander can drive it.")));
  return card;
}

// ---- Imaginators: Creation Crystals and Senseis ----

/// An element's name, its shape in front, in its colour.
function elementPart(element: FigureElement, words = ELEMENT_NAMES.get(element) ?? ""): HTMLElement {
  const part = node("span", `portal-card-element tint-${element}`);
  emblem(part, element, null);
  part.append(words);
  return part;
}

/// Whether a crystal is a Legendary one, which its variant marks.
function legendary(entry: Entry): boolean {
  return (variantOf(entry) & 0x0400) !== 0;
}

/// A blank crystal's casing as its tile and card name it.
function casingWords(entry: Entry): string {
  const casing = casingOf(entry);
  const words = casing ? CASINGS[casing] : t("Crystal");
  return legendary(entry) ? t("Legendary {casing}", { casing: words }) : words;
}

/// What the game does when a Sensei or a crystal made now goes on, when the
/// Signature Patch isn't on in it, and what to do: a box over the crystals
/// and the Senseis, and the same words as the notice when one is tried.
function patchWords(): { title: string; detail: string } | null {
  const pack = made?.pack || t("Signature Patch");
  switch (made?.check) {
    case "not_downloaded":
      return {
        title: t("Cemu's packs aren't here yet"),
        detail: t("Imaginators checks a factory signature that the Senseis and crystals Omoio makes can't carry. Cemu's {pack}, one of its community packs, takes that check away. {button} on a new Sensei or crystal gets them.", { pack, button: named("South") }),
      };
    case "missing":
      return {
        title: t("Cemu's packs have no {pack}", { pack }),
        detail: t("Imaginators won't take a Sensei or crystal Omoio makes without it. Download the packs again in this game's Community packs in Omoio, then start the game again."),
      };
    case "off":
      return {
        title: t("The {pack} is off", { pack }),
        detail: t("Imaginators won't take a Sensei or crystal Omoio makes without it. Turn it on in this game's Community packs in Omoio, then start the game again."),
      };
    case "next_start":
      return {
        title: t("The {pack} counts from the next start", { pack }),
        detail: t("Close the game and start it again, then make Senseis and crystals here."),
      };
    case "never":
      return {
        title: t("Imaginators might turn this one away"),
        detail: t("Senseis and Creation Crystals made in an emulator don't work in the PS3 version. The game checks for a factory signature only real figures have."),
      };
    default:
      return null;
  }
}

function patchBox(): HTMLElement | null {
  const words = patchWords();
  if (!words) return null;
  const box = node("div", "portal-patch");
  box.innerHTML = svg(NOTICE_SHAPES.problem);
  const text = node("div", "portal-patch-words");
  text.append(node("b", "", words.title), node("span", "", words.detail));
  box.appendChild(text);
  return box;
}

/// Imaginators' Creation Crystals: the user's own first, each holding the
/// Imaginator made in it, the one used last first; then a row of blank
/// crystals to each element, a tile to each casing; and the crystal picked
/// beside. A blank one always makes a new crystal in a new file, since a
/// crystal keeps its Imaginator for good: "There are no options to reset a
/// Creation Crystal or change a Battle Class" (Activision's "Skylanders
/// Imaginators Toy FAQ", read 7 October 2026).
function renderCrystals(): HTMLElement {
  const body = node("div", "portal-body portal-tray portal-crystals");
  const entries = tabs[tab]?.entries ?? [];
  const main = node("div", "portal-tray-main portal-shelf-main");
  main.dataset.scroll = "crystals";
  const saved = entries.filter((each) => !each.fresh);
  const yours = node("div", "portal-shelf-head");
  yours.append(
    node("b", "", t("Your Imaginators")),
    node("span", "", saved.length === 0 ? t("None yet. Pick a blank crystal below to make one.") : plural(saved.length, "1 crystal", "{n} crystals"))
  );
  main.appendChild(yours);
  if (saved.length > 0) {
    const shelf = node("div", "portal-shelf portal-figures");
    saved.forEach((entry, index) => shelf.appendChild(crystalTile(entry, index)));
    main.appendChild(shelf);
  }
  const blank = node("div", "portal-shelf-head");
  blank.append(node("b", "", t("Blank crystals")), node("span", "", t("Each one makes a new crystal in a new file.")));
  main.appendChild(blank);
  const box = patchBox();
  if (box) main.appendChild(box);
  const forge = node("div", "portal-forge");
  if (entries.length === saved.length) forge.appendChild(node("div", "portal-quiet", asking ? t("Getting the characters…") : t("None to make here.")));
  let index = saved.length;
  for (const row of crystalRows(entries)) {
    if (!row.element) continue;
    const line = node("div", `portal-forge-row tint-${row.element}`);
    const label = node("div", "portal-forge-element");
    emblem(label, row.element, null);
    label.append(ELEMENT_NAMES.get(row.element) ?? "");
    line.appendChild(label);
    for (const entry of row.entries) line.appendChild(blankTile(entry, index++));
    forge.appendChild(line);
  }
  main.appendChild(forge);
  body.append(main, renderCrystal(entries[at]));
  return body;
}

/// One of the user's crystals: its picture, its file's name, and the
/// element of the Imaginator in it. Omoio doesn't read the Imaginator's own
/// name out of the crystal.
function crystalTile(entry: Entry, index: number): HTMLElement {
  const on = isOn(entry);
  const tile = node("button", `portal-item${onTiles() && index === at ? " sel" : ""}${on ? " on" : ""}`);
  const element = entry.element ? ELEMENT_NAMES.get(entry.element) : null;
  tile.setAttribute("aria-label", [entry.name, element && t("{element} Imaginator", { element }), on ? t("On the portal") : t("Saved ## a vehicle, crystal or Sensei you have")].filter(Boolean).join(", "));
  tile.append(picture(entry, on ? "on" : null), nameUnder(entry));
  pressed(tile, index);
  return tile;
}

/// A blank crystal of one casing, in its element's row.
function blankTile(entry: Entry, index: number): HTMLElement {
  const tile = node("button", `portal-blank${onTiles() && index === at ? " sel" : ""}`);
  const element = (entry.element && ELEMENT_NAMES.get(entry.element)) ?? "";
  tile.setAttribute("aria-label", t("New {element} crystal, {casing}", { element, casing: casingWords(entry) }));
  const art = node("span", `portal-blank-art ${tintOf(entry.element, entry.kind)}`);
  const source = pictureOf(entry.offer?.id, entry.offer?.variant);
  if (source) art.appendChild(image(source));
  else artless(art, entry);
  const words = node("span", "portal-car-words");
  const state = node("span", "portal-car-state new");
  state.innerHTML = svg(BADGES.new[1]);
  state.append(t("New"));
  words.append(node("span", "portal-car-name", casingWords(entry)), state);
  tile.append(art, words);
  lock(tile, entry);
  pressed(tile, index);
  return tile;
}

/// The crystal picked: a blank one says what happens when it goes on, one
/// of the user's that it keeps its Imaginator.
function renderCrystal(entry: Entry | undefined): HTMLElement {
  const card = node("div", `portal-villain-card portal-car-card ${tintOf(entry?.element ?? null, "crystal")}`);
  if (!entry) return card;
  const element = entry.element ? (ELEMENT_NAMES.get(entry.element) ?? "") : "";
  const art = node("div", "portal-villain-card-art");
  const source = pictureOf(entry.offer?.id ?? entry.figure?.id, variantOf(entry));
  if (source) art.appendChild(image(source));
  else artless(art, entry);
  const line = node("div", "portal-kind");
  if (entry.element) line.appendChild(elementPart(entry.element, entry.fresh ? element : t("{element} Imaginator", { element })));
  if (casingOf(entry)) line.appendChild(node("span", "portal-casing", casingWords(entry)));
  card.append(cardHead(art, entry.fresh ? t("New {element} crystal", { element }) : entry.name, line));
  if (entry.fresh) {
    card.appendChild(node("div", "portal-label", t("When it goes on")));
    card.appendChild(node("p", "portal-card-note", t("The game asks you to make an Imaginator in it. Its battle class is picked then, and stays for good.")));
    card.appendChild(node("div", "portal-label", t("This figure")));
    const kept = node("div", "portal-car-kept new");
    kept.innerHTML = svg(BADGES.new[1]);
    kept.append(t("A new crystal in a new file"));
    card.append(kept, node("p", "portal-villain-note", t("Your other crystals stay as they are.")));
    return card;
  }
  card.appendChild(node("div", "portal-label", t("This figure")));
  const kept = node("div", "portal-car-kept saved");
  kept.innerHTML = svg(BADGES.saved[1]);
  kept.append(t("Saved, keeps its Imaginator"));
  card.appendChild(kept);
  if (isOn(entry)) {
    const state = node("div", "portal-car-kept on");
    state.innerHTML = svg(BADGES.on[1]);
    state.append(BADGES.on[0]);
    card.appendChild(state);
  }
  return card;
}

/// How many classes sit side by side in the Senseis tab. Eleven columns in
/// one row would each be too narrow to read from a sofa, so they go in rows
/// of six, or five with larger text, and the last place shows the Senseis on
/// the portal.
const band = () => (textSize === "standard" ? 6 : 5);

/// Imaginators' Senseis, a column to each battle class, so "I need a
/// Knight" takes one look, and the Sensei picked beside.
function renderSenseis(): HTMLElement {
  const body = node("div", "portal-body portal-tray portal-dojo");
  const entries = tabs[tab]?.entries ?? [];
  const main = node("div", "portal-tray-main portal-dojo-main");
  main.dataset.scroll = "senseis";
  const box = patchBox();
  if (box) main.appendChild(box);
  const classes = node("div", "portal-dojo-classes");
  classes.style.setProperty("--band", String(band()));
  let index = 0;
  for (const column of senseiColumns(entries)) {
    const shown = node("div", `portal-dojo-class${column.battle === "kaos" ? " tint-kaos" : ""}`);
    const head = node("div", "portal-dojo-class-head");
    if (column.battle) head.appendChild(battlePart(column.battle));
    else head.append(t("Other"));
    shown.appendChild(head);
    for (const entry of column.entries) shown.appendChild(senseiTile(entry, index++));
    classes.appendChild(shown);
  }
  classes.appendChild(renderDojoStatus());
  main.appendChild(classes);
  body.append(main, renderSensei(entries[at]));
  return body;
}

/// One Sensei in its class's column: its picture, a mark when it is a
/// villain, its name and its element.
function senseiTile(entry: Entry, index: number): HTMLElement {
  const on = isOn(entry);
  const tile = node("button", `portal-sensei${onTiles() && index === at ? " sel" : ""}${on ? " on" : ""}`);
  const element = entry.element ? (ELEMENT_NAMES.get(entry.element) ?? "") : "";
  const battle = battleOf(entry);
  const villain = classOf(entry) === "villain_sensei";
  const state = on ? t("On the portal") : entry.figure ? t("Saved ## a vehicle, crystal or Sensei you have") : t("New");
  // Kaos's class and element are both his own, said once.
  const kind = [element, battle && battle !== entry.element ? BATTLE_CLASSES[battle].words : "", villain ? t("Villain Sensei") : t("Sensei")];
  tile.setAttribute("aria-label", [entry.name, kind.filter(Boolean).join(", "), state].join(", "));
  const art = node("span", `portal-car-art ${tintOf(entry.element, entry.kind)}`);
  const source = pictureOf(entry.offer?.id ?? entry.figure?.id, variantOf(entry));
  if (source) art.appendChild(image(source));
  else emblem(art, entry.element, entry.kind);
  if (villain) {
    const horns = node("span", "portal-sensei-villain");
    horns.innerHTML = svg(CLASSES.villain_sensei.shape!);
    art.appendChild(horns);
  }
  if (entry.figure) {
    const kept = node("span", "portal-sensei-saved");
    kept.innerHTML = svg(BADGES.saved[1]);
    art.appendChild(kept);
  }
  if (entry.figure?.favourite) art.appendChild(starMark());
  const words = node("span", "portal-car-words");
  const line = node("span", `portal-sensei-element ${tintOf(entry.element, entry.kind)}`);
  emblem(line, entry.element, null);
  line.append(element);
  words.append(node("span", "portal-car-name", entry.name), line);
  tile.append(art, words);
  lock(tile, entry);
  pressed(tile, index);
  return tile;
}

/// The Senseis on the portal now, in the place after the last class.
function renderDojoStatus(): HTMLElement {
  const status = node("div", "portal-dojo-status");
  const on = filled().filter((figure) =>
    offers.some((offer) => offer.name === figure.name && (offer.class === "sensei" || offer.class === "villain_sensei"))
  );
  status.appendChild(node("div", "portal-label", t("On the portal")));
  if (on.length === 0) {
    status.append(node("b", "", t("No Sensei")), node("span", "", t("A Sensei opens its element's realms on the map.")));
    return status;
  }
  for (const figure of on) {
    const known = offers.find((offer) => offer.name === figure.name);
    const row = node("span", "portal-dojo-on");
    row.append(mark(known?.element ?? null, known?.kind ?? null, pictureOf(known?.id, known?.variant)), calledIn(figure.slot));
    status.appendChild(row);
  }
  return status;
}

/// What a Sensei does besides being played, a line to each thing. Its
/// element's Sensei Realms on the map open to a Sensei of that element
/// only (Activision's "Skylanders Imaginators Gameplay FAQ", question 1).
/// Adding one teaches the Imaginators of its class one of their four Secret
/// Techniques, its class's Sensei Shrine gives it Sky-Chi, its super move,
/// and each new Sensei raises the level the Imaginators can reach by one
/// (the Skylanders wiki's "Battle Classes", "Sky-Chi" and "Imaginators").
/// Kaos has a class of his own and no Shrine. Crash and Cortex open
/// Thumpin' Wumpa Islands (the wiki's "Senseis"). All read 7 October 2026.
function senseiDoes(entry: Entry): string[] {
  const battle = battleOf(entry);
  const element = entry.element && entry.element !== "kaos" ? ELEMENT_NAMES.get(entry.element) : null;
  const lines: string[] = [];
  if (element) lines.push(t("Opens the {element} Sensei Realms on the map", { element }));
  if (battle && battle !== "kaos") {
    const words = BATTLE_CLASSES[battle].words;
    lines.push(t("Teaches {class} Imaginators a Secret Technique", { class: words }));
    lines.push(t("Learns Sky-Chi at the {class} Sensei Shrine", { class: words }));
  }
  lines.push(t("The first time on, your Imaginators can go up one more level"));
  const id = entry.offer?.id ?? entry.figure?.id;
  if (id === 630 || id === 631) lines.push(t("Opens Thumpin' Wumpa Islands"));
  return lines;
}

/// The Sensei picked: its element and class, what it does in the game, and
/// whether its figure is saved and on the portal.
function renderSensei(entry: Entry | undefined): HTMLElement {
  const card = node("div", `portal-villain-card portal-car-card ${tintOf(entry?.element ?? null, entry?.kind ?? null)}`);
  if (!entry) return card;
  const art = node("div", "portal-villain-card-art");
  const source = pictureOf(entry.offer?.id ?? entry.figure?.id, variantOf(entry));
  if (source) art.appendChild(image(source));
  else emblem(art, entry.element, entry.kind);
  const line = node("div", "portal-kind");
  if (entry.element) line.appendChild(elementPart(entry.element));
  // Kaos's element and class are both his own, and saying so twice says
  // nothing more.
  const battle = battleOf(entry);
  if (battle && battle !== entry.element) line.appendChild(battlePart(battle));
  const kind = classOf(entry);
  if (kind) {
    const named = node("span", `portal-class ${kind}`);
    const shape = classMark(kind);
    if (shape) named.appendChild(shape);
    named.append(CLASSES[kind].words);
    line.appendChild(named);
  }
  card.append(cardHead(art, entry.name, line));
  card.appendChild(node("div", "portal-label", t("What it does")));
  const does = node("ul", "portal-does");
  for (const words of senseiDoes(entry)) does.appendChild(node("li", "", words));
  card.appendChild(does);
  card.appendChild(node("div", "portal-label", t("This figure")));
  const kept = node("div", `portal-car-kept ${entry.figure ? "saved" : "new"}`);
  kept.innerHTML = svg(entry.figure ? BADGES.saved[1] : BADGES.new[1]);
  kept.append(entry.figure ? t("Saved, keeps its levels") : t("New, made the first time it goes on"));
  card.appendChild(kept);
  if (isOn(entry)) {
    const state = node("div", "portal-car-kept on");
    state.innerHTML = svg(BADGES.on[1]);
    state.append(BADGES.on[0]);
    card.appendChild(state);
  }
  return card;
}

/// The figure to put on for a character: its saved figure when there is
/// one, the one used last first, otherwise the emulator's plain version.
function pickFor(id: number): Pick | null {
  const figure = mine.find((each) => each.id === id);
  if (figure) {
    const offer = offerOf(figure);
    return { id, name: offer?.name ?? figure.name, figure, offer };
  }
  const offer = offers.filter((each) => each.id === id).sort((a, b) => a.variant - b.variant)[0];
  return offer ? { id, name: offer.name, offer } : null;
}

/// Whether the game running makes anything of a SuperCharger with its own
/// vehicle. Imaginators races SuperChargers' vehicles, and nothing found
/// says the two do anything together there, so the top button stays free.
function pairsUp(): boolean {
  return game !== "imaginators";
}

/// The pair a tile stands in: a SuperCharger and its own vehicle, the tile's
/// own figure as one of them and `other` as the one to go with it.
function pairOf(entry: Entry | undefined): { driver: Pick; vehicle: Pick; other: Pick } | null {
  if (!entry || entry.swap || !pairsUp()) return null;
  const id = entry.offer?.id ?? entry.figure?.id;
  const partner = partnerOf(entry);
  if (id == null || partner == null) return null;
  const own: Pick = { id, name: entry.name, figure: entry.figure, offer: entry.offer };
  const other = pickFor(partner);
  if (!other) return null;
  const vehicle = (entry.offer?.kind ?? entry.figure?.kind) === "vehicle";
  return vehicle ? { driver: other, vehicle: own, other } : { driver: own, vehicle: other, other };
}

/// What the top face button does on a tile: puts its pair on, or adds the
/// other one when the tile's character, in any variant, is on already.
function pairWords(entry: Entry, other: Pick): string {
  const own = entry.offer?.id ?? entry.figure?.id;
  return own != null && slotWith(own) >= 0 ? t("Add {name}", { name: other.name }) : t("Put on with {name}", { name: other.name });
}

/// Whether both of a tile's pair are on the portal, whichever variants.
function pairOn(entry: Entry | undefined): boolean {
  const pair = pairOf(entry);
  return Boolean(pair && slotWith(pair.driver.id) >= 0 && slotWith(pair.vehicle.id) >= 0);
}

/// What the bottom face button does on a tile.
function southWords(entry: Entry | undefined): string {
  if (entry?.swap && !entry.pair && !entry.whole) return pickedTop ? t("Pick bottom") : t("Pick top");
  if (turnedAway(entry)) return made?.check === "not_downloaded" ? t("Get Cemu's packs") : t("See why");
  return entry?.fresh ? t("Make crystal") : t("Put on");
}

function renderFoot(): HTMLElement {
  const foot = node("div", "portal-foot");
  const entry = tabs[tab]?.entries[at];
  const hints: Hint[] = [];
  if (onPicturesLine()) {
    hints.push(["South", t("Get pictures")]);
  } else if (zone === "portal") {
    hints.push(["South", placed()[chip] ? t("Take off") : t("Bring back")]);
  } else if (tabs[tab]?.modes) {
    hints.push(...modes.hints());
  } else if (tabs[tab]?.tray) {
    const villain = trayOrder()[at];
    if (villain?.trap && trapOn(villain)) hints.push(["West", t("Take {name} off", { name: trapName(villain) })]);
    else if (villain?.trap) hints.push(["South", t("Put {name} on", { name: trapName(villain) })]);
    else if (villain && trapPlan(villain)?.does === "put") hints.push(["North", t("Put available trap on"), () => press("North")]);
  } else if (entry) {
    hints.push(["South", southWords(entry)]);
    if (isOn(entry)) hints.push(["West", t("Take off")]);
    const pair = pairOf(entry);
    if (deletable(entry)) hints.push([HOLD, t("Hold to delete")]);
    else if (pair && !pairOn(entry)) hints.push(["North", pairWords(entry, pair.other)]);
  }
  if (!onPicturesLine() && moreEntry()) hints.push(["Start", t("More"), () => press("Start")]);
  if (!gettingPacks && !pickedTop && !searching) hints.push(...inviteHint());
  hints.push([VIEW, VIEW_WORDS, () => press(VIEW)]);
  const closing = !gettingPacks && !pickedTop && !searching;
  hints.push(["East", gettingPacks ? t("Stop") : pickedTop ? t("Back") : searching ? t("Close search") : t("Close")]);
  foot.append(hintRow(hints, closing));
  return foot;
}

/// Over a game the menu isn't offered in, only why, and how to close.
function renderUnavailable(note: string) {
  const panel = node("div", "portal-panel portal-unavailable");
  panel.setAttribute("role", "dialog");
  panel.setAttribute("aria-label", t("Portal"));
  const head = node("div", "portal-head");
  head.appendChild(node("div", "portal-title", t("Portal")));
  const foot = node("div", "portal-foot");
  foot.appendChild(hintRow([["East", t("Close")]], true));
  panel.append(head, node("p", "portal-unavailable-note", note), foot);
  root.replaceChildren(panel);
}

/// The least of a picture that is worth showing of the row below.
const PEEK = 0.4;

/// Fits the rows of a wall to its height: whole ones, or whole ones and
/// enough of the next to see what is in it. The pictures give up a little for
/// that, and what is left goes between the rows.
function fitRows() {
  const wall = root.querySelector<HTMLElement>(".portal-wall");
  const grid = wall?.querySelector<HTMLElement>(".portal-grid");
  const tile = grid?.querySelector<HTMLElement>(".portal-item");
  const art = tile?.querySelector<HTMLElement>(".portal-art")?.offsetHeight;
  if (!wall || !grid || !tile || !art) return;
  const gap = parseFloat(getComputedStyle(grid).rowGap);
  const pitch = tile.offsetHeight + gap;
  const height = wall.clientHeight - parseFloat(getComputedStyle(wall).paddingTop);
  let rows = Math.floor(height / pitch);
  if (rows === 0) return;
  let left = height - rows * pitch;
  let less = 0;
  let more = 0;
  const forPeek = (art * PEEK - left) / (rows + PEEK);
  if (left > art) {
    rows += 1;
    less = pitch - height / rows;
    left = 0;
  } else if (forPeek > 0 && forPeek <= art * 0.1) {
    less = forPeek;
    left += rows * less;
  } else if (forPeek > 0) {
    more = left / rows;
    left = 0;
  }
  if (less > 0) grid.style.setProperty("--art", `${art - less}px`);
  grid.style.rowGap = `${gap + more}px`;
  // Room for the last rows to stand where any others do.
  wall.style.paddingBottom = `${gap + more + left}px`;
}

/// Moves a scrolled wall of figures on to where a whole row, or its heading,
/// is the first thing in view.
function wholeRows() {
  const wall = root.querySelector<HTMLElement>(".portal-wall");
  const grid = wall?.querySelector<HTMLElement>(".portal-grid");
  if (!wall || !grid) return;
  if (wall.scrollTop > 0) {
    const zoom = grid.currentCSSZoom ?? 1;
    const top = wall.getBoundingClientRect().top + parseFloat(getComputedStyle(wall).paddingTop) * zoom;
    const first = [...grid.children].find((each) => each.getBoundingClientRect().top >= top - 1);
    if (first) wall.scrollTop += (first.getBoundingClientRect().top - top) / zoom;
  }
  endRows(wall, grid);
}

/// Ends a wall at a whole row or under a good part of the next one's
/// pictures, never through a name.
function endRows(wall: HTMLElement, grid: HTMLElement) {
  const zoom = grid.currentCSSZoom ?? 1;
  const inView = [...grid.children];
  const end = wall.getBoundingClientRect().bottom;
  const last = inView.findIndex((each) => each.getBoundingClientRect().bottom > end + 1);
  if (last < 0) {
    wall.style.setProperty("--cut", "0px");
    wall.style.setProperty("--fade", "0px");
    return;
  }
  const row = inView[last];
  const picture = row.querySelector(".portal-art")?.getBoundingClientRect();
  const seen = picture ? (end - picture.top) / picture.height : 0;
  // A heading goes with the row under it.
  const from = last > 0 && inView[last - 1].matches(".portal-shelf-head") ? inView[last - 1] : row;
  const until = !picture || seen < PEEK - 0.02 ? from.getBoundingClientRect().top : Math.min(end, picture.bottom);
  wall.style.setProperty("--cut", `${Math.max(0, end - until) / zoom}px`);
  wall.style.setProperty("--fade", picture && until > picture.top && seen < 1 ? `${((until - picture.top) / zoom) * 0.6}px` : "0px");
}

/// The pieces of the lists beside a card, and of the card.
const PIECES =
  ".portal-tally, .portal-tray-column > *, .portal-car, .portal-shelf-head, .portal-shelf > *, .portal-forge-element, .portal-blank, .portal-dojo-class-head, .portal-sensei, .portal-dojo-status";
const CARD_PIECES = ":scope > :not(.portal-card-head, .portal-card-foot, .portal-does), .portal-does > li";

/// Leaves out what is only partly in a list or a card, rather than cutting it
/// through its words, as the tab bar does.
function wholePieces() {
  for (const list of root.querySelectorAll<HTMLElement>(".portal-tray-main, .portal-garage-column, .portal-villain-card")) {
    const card = list.matches(".portal-villain-card");
    const { top, bottom } = list.getBoundingClientRect();
    // A column's name stays over what scrolls under it, and the card's button
    // over what doesn't fit above it.
    const start = card ? -Infinity : (list.querySelector(":scope > .portal-garage-column-head")?.getBoundingClientRect().bottom ?? top);
    const foot = list.querySelector(".portal-card-foot");
    const button = foot?.getBoundingClientRect().top ?? bottom;
    const pieces = [...list.querySelectorAll<HTMLElement>(card ? CARD_PIECES : PIECES)];
    const cut = pieces.map((piece) => {
      const at = piece.getBoundingClientRect();
      const end = foot && foot.compareDocumentPosition(piece) & Node.DOCUMENT_POSITION_PRECEDING ? button : bottom;
      return at.top < start - 1 || at.bottom > end + 1;
    });
    // A heading goes with what it is over, and an element's count with its name.
    const goes = (piece: HTMLElement, index: number) =>
      cut[index] || (piece.matches(".portal-label") && cut[index + 1]) || (piece.matches(".portal-tray-column-n") && cut[index - 1]);
    pieces.forEach((piece, index) => piece.classList.toggle("cut", Boolean(goes(piece, index))));
  }
}

/// Leaves out a tab that is only partly in the bar, rather than cutting it
/// mid-word. The label for the next tab stands right after the last whole
/// one, and an arrow by a label says there are more tabs that way. The search
/// has its field in the bar's place.
function trimTabs() {
  const bar = root.querySelector<HTMLElement>(".portal-tabs");
  if (!bar) return;
  const start = bar.scrollLeft - 1;
  const end = bar.scrollLeft + bar.clientWidth + 1;
  let before = false;
  let after = false;
  let last = end;
  for (const each of bar.querySelectorAll<HTMLElement>(".portal-tab")) {
    const early = each.offsetLeft < start;
    const late = each.offsetLeft + each.offsetWidth > end;
    each.classList.toggle("cut", early || late);
    before ||= early;
    after ||= late;
    if (!early && !late) last = each.offsetLeft + each.offsetWidth;
  }
  const [previous, next] = bar.parentElement!.querySelectorAll<HTMLElement>(".portal-bumper:not(.portal-search-open)");
  previous.classList.toggle("more", before);
  next.classList.toggle("more", after);
  next.style.transform = `translateX(${Math.min(0, last - end)}px)`;
}

/// Brings the picked tab into the bar, with a whole tab at its start.
function showPickedTab(scrolled: number) {
  const bar = root.querySelector<HTMLElement>(".portal-tabs");
  const picked = bar?.querySelector<HTMLElement>(".portal-tab.sel");
  if (!bar || !picked) return;
  bar.classList.toggle("full", bar.scrollWidth > bar.clientWidth + 1);
  bar.scrollLeft = scrolled;
  picked.scrollIntoView({ block: "nearest", inline: "nearest" });
  const first = [...bar.querySelectorAll<HTMLElement>(".portal-tab")].find((each) => each.offsetLeft >= bar.scrollLeft - 1);
  if (first) bar.scrollLeft = first.offsetLeft;
  trimTabs();
}

/// Draws the whole menu again, keeping where the grid and tabs were
/// scrolled so moving doesn't make the list jump.
function render() {
  if (!ready) return;
  if (unavailable) return renderUnavailable(unavailable);
  const { page } = modes;
  if (page) {
    // It keeps its own element, so what moves on it isn't cut short.
    if (page.element.parentElement !== root) root.replaceChildren(page.element);
    page.refresh();
    return attachAsk(root);
  }
  settle();
  const scrolled = root.querySelector(".portal-body")?.scrollTop ?? 0;
  // The search takes the tabs' place while it is open.
  const tabsScrolled = root.querySelector(".portal-tabs")?.scrollLeft ?? 0;
  // The garage's columns scroll on their own, each kept by its name, and the
  // villains' tray sideways as well with larger text.
  const columnsScrolled = new Map(
    [...root.querySelectorAll<HTMLElement>("[data-scroll]")].map((column) => [column.dataset.scroll, { top: column.scrollTop, left: column.scrollLeft }])
  );
  const panel = node("div", "portal-panel");
  panel.setAttribute("role", "dialog");
  panel.setAttribute("aria-label", t("Portal"));
  const picked = isWall(tabs[tab]) && count() > 0 && pickedEntry();
  panel.append(renderHead(), getPicturesLine(render, "skylanders"), renderTabs(), renderBody(), picked ? renderPicked(picked) : "", renderFoot());
  root.replaceChildren(panel);
  fitRows();
  panel.querySelector<HTMLElement>(".portal-body")!.scrollTop = scrolled;
  if (typing) field.focus();
  for (const column of panel.querySelectorAll<HTMLElement>("[data-scroll]")) {
    column.scrollTo(columnsScrolled.get(column.dataset.scroll) ?? {});
  }
  panel
    .querySelector(".portal-item.sel, .portal-villain.sel, .portal-car.sel, .portal-blank.sel, .portal-sensei.sel, .modes-choice.sel")
    ?.scrollIntoView({ block: "nearest" });
  wholeRows();
  wholePieces();
  showPickedTab(tabsScrolled);
  drawHold();
  attachAsk(root);
  attachRename(root);
}

// The rows and the tabs are fitted to the window as they are drawn.
window.addEventListener("resize", render);
// The mouse wheel and the scrollbar move a list without drawing it again.
root.addEventListener(
  "scroll",
  () => {
    const wall = root.querySelector<HTMLElement>(".portal-wall");
    const grid = wall?.querySelector<HTMLElement>(".portal-grid");
    if (wall && grid) endRows(wall, grid);
    else wholePieces();
  },
  { capture: true, passive: true }
);

/// The picture of a figure on the portal, by the name the portal gives it.
function pictureNamed(name: string): (string | null)[] {
  const known = offers.find((offer) => offer.name === name);
  return [pictureOf(known?.id, known?.variant)];
}

// ---- the search ----

field.type = "text";
field.placeholder = t("Find a figure");
field.spellcheck = false;
field.setAttribute("aria-label", t("Find a figure"));
field.addEventListener("focus", () => (typing = true));
field.addEventListener("input", () => {
  at = 0;
  zone = "grid";
  buildTabs();
  render();
  root.querySelector(".portal-body")!.scrollTop = 0;
});
field.addEventListener("keydown", (event) => {
  if (event.key === "Escape") {
    event.preventDefault();
    // Not to the menu's own keys too, where Esc closes the menu.
    event.stopPropagation();
    closeSearch();
  } else if (event.key === "ArrowDown") {
    // Out of the box and onto the first figure found.
    event.preventDefault();
    event.stopPropagation();
    stopTyping();
  } else if (event.key === "Enter") {
    event.preventDefault();
    if (!event.repeat) press("South");
  } else if (event.key === "F3") {
    // The box is open already, and the browser would open its own.
    event.preventDefault();
  }
});

function openSearch() {
  if (searching) {
    typing = true;
    return render();
  }
  searchedFrom = tabs[tab]?.label ?? "";
  searching = true;
  typing = true;
  field.value = "";
  buildTabs();
  showTab(tabs.length - 1);
}

function closeSearch() {
  stopTyping();
  searching = false;
  buildTabs();
  showTab(Math.max(0, tabs.findIndex((each) => each.label === searchedFrom)));
}

/// Gives the keys back to the menu, so they move through what was found.
function stopTyping() {
  typing = false;
  field.blur();
}

function showTab(index: number) {
  if (tabs.length === 0) return;
  tab = (index + tabs.length) % tabs.length;
  at = 0;
  zone = "grid";
  // Leaving a tab drops a picked top, and the notice asking for its bottom.
  if (pickedTop) notify(null);
  pickedTop = null;
  render();
}

/// How many tiles are in each row of a grid of `total`.
function rowsOf(total: number): number[] {
  return Array.from({ length: Math.ceil(total / columns) }, (_, row) => Math.min(columns, total - row * columns));
}

function moveGrid(move: Move) {
  const total = tabs[tab]?.entries.length ?? 0;
  const lastRow = Math.floor((total - 1) / columns);
  if (move === "left" && at % columns > 0) at -= 1;
  else if (move === "right" && at % columns < columns - 1 && at + 1 < total) at += 1;
  else if (move === "down" && at + columns < total) at += columns;
  else if (move === "down" && Math.floor(at / columns) < lastRow) at = total - 1;
  else if (move === "up" && at >= columns) at -= columns;
  else if (move === "up") upFrom(at);
  render();
}

/// Up and down a column of the tray, across to the next column at the same
/// height or its last villain, and up off the top to the portal row.
function moveTray(move: Move) {
  moveColumns(
    move,
    trayColumns().map((column) => column.villains.length)
  );
}

/// The same through the garage: across goes straight to the next terrain,
/// so a Sea vehicle is one press from a Land one.
function moveGarage(move: Move) {
  moveColumns(
    move,
    garageColumns(tabs[tab]?.entries ?? []).map((column) => column.entries.length)
  );
}

/// Moves through columns of `sizes` things each, counted as one list.
function moveColumns(move: Move, sizes: number[]) {
  let column = 0;
  let row = at;
  while (column < sizes.length - 1 && row >= sizes[column]) row -= sizes[column++];
  const first = (index: number) => sizes.slice(0, index).reduce((sum, size) => sum + size, 0);
  if (move === "left" && column > 0) at = first(column - 1) + Math.min(row, sizes[column - 1] - 1);
  else if (move === "right" && column < sizes.length - 1) at = first(column + 1) + Math.min(row, sizes[column + 1] - 1);
  else if (move === "down" && row + 1 < sizes[column]) at += 1;
  else if (move === "up" && row > 0) at -= 1;
  else if (move === "up") upFrom(column);
  render();
}

/// Through rows of `sizes` things each, counted as one list: across a row,
/// and up or down to the same place in the next row, or its last one, and up
/// off the top to the portal row.
function moveRows(move: Move, sizes: number[]) {
  let row = 0;
  let column = at;
  while (row < sizes.length - 1 && column >= sizes[row]) column -= sizes[row++];
  const first = (index: number) => sizes.slice(0, index).reduce((sum, size) => sum + size, 0);
  if (move === "left" && column > 0) at -= 1;
  else if (move === "right" && column < sizes[row] - 1) at += 1;
  else if (move === "down" && row < sizes.length - 1) at = first(row + 1) + Math.min(column, sizes[row + 1] - 1);
  else if (move === "up" && row > 0) at = first(row - 1) + Math.min(column, sizes[row - 1] - 1);
  else if (move === "up") upFrom(column);
  render();
}

/// Through the Senseis: up and down a class's column, across to the next
/// class at the same height, and on from the bottom of a column in the first
/// row of classes to the top of the one under it.
function moveDojo(move: Move) {
  const sizes = senseiColumns(tabs[tab]?.entries ?? []).map((column) => column.entries.length);
  let column = 0;
  let row = at;
  while (column < sizes.length - 1 && row >= sizes[column]) row -= sizes[column++];
  const first = (index: number) => sizes.slice(0, index).reduce((sum, size) => sum + size, 0);
  const to = (target: number, height: number) => {
    at = first(target) + Math.min(height, sizes[target] - 1);
  };
  const across = band();
  const start = column - (column % across);
  const end = Math.min(start + across, sizes.length) - 1;
  if (move === "left" && column > start) to(column - 1, row);
  else if (move === "right" && column < end) to(column + 1, row);
  else if (move === "down" && row + 1 < sizes[column]) at += 1;
  else if (move === "down" && start + across < sizes.length) to(Math.min(column + across, sizes.length - 1), 0);
  else if (move === "up" && row > 0) at -= 1;
  else if (move === "up" && start > 0) to(column - across, sizes[column - across] - 1);
  else if (move === "up") upFrom(column);
  render();
}

function movePortal(move: Move) {
  if (move === "left") chip -= 1;
  else if (move === "right") chip += 1;
  else if (move === "down") {
    zone = "grid";
    toPicturesLine();
  }
  render();
}

/// What the change under way says, said again if the menu opens again
/// before it is done. The calls to the portal go one at a time, in their
/// turn (src/menu/turns.ts).
let working: Notice | null = null;

/// What a change gives back: the portal afterwards, and the file put in a
/// slot when one was.
interface Outcome {
  names: string[];
  slot?: number;
  path?: string;
  /// The files of two that went on at once.
  both?: { slot: number; path: string }[];
}

/// One change to the portal, in its turn. Says whether it went through.
/// When it didn't, the portal is read again, since the emulator may have
/// done part of it.
async function change(saying: Notice, job: () => Promise<Outcome>, said: (names: string[]) => Notice): Promise<boolean> {
  working = saying;
  notify(saying);
  let done = false;
  try {
    const outcome = await inTurn(job);
    readPortal(outcome.names);
    for (const { slot, path } of outcome.both ?? []) {
      if (onPortal[slot]) slotFiles[slot] = { path, name: onPortal[slot] };
    }
    if (outcome.slot !== undefined && outcome.path && onPortal[outcome.slot]) {
      slotFiles[outcome.slot] = { path: outcome.path, name: onPortal[outcome.slot] };
    }
    done = true;
    working = null;
    notify(said(onPortal.map((_, slot) => calledIn(slot))));
  } catch (err) {
    working = null;
    notify(problem(err, t("That didn't work. Try again.")));
    const names = await inTurn(portalFigures).catch(() => null);
    if (names) readPortal(names);
  }
  await readSaved();
  return done;
}

/// Reads the portal when it hasn't been read yet, as after a read that failed
/// when the menu opened: a figure already on it would be replaced by one put
/// in the first slot. Says why when it can't be read.
async function portalKnown(): Promise<boolean> {
  if (onPortal.length > 0) return true;
  try {
    readPortal(await inTurn(portalFigures));
    return true;
  } catch (err) {
    notify(problem(err, t("Couldn't read the portal.")));
    return false;
  }
}

/// The first empty slot, or -1 when the portal is full.
function freeSlot(): number {
  return onPortal.length === 0 ? 0 : onPortal.indexOf("");
}

async function takeOffSlot(slot: number, name: string): Promise<boolean> {
  const picture = pictureNamed(name);
  const called = calledIn(slot) || name;
  const trap = holds(slot, "trap");
  const done = await change(
    { kind: "working", title: t("Taking {called} off…", { called }), picture },
    async () => ({ names: await portalClear(slot) }),
    () => ({ kind: "done", title: t("{called} is off the portal", { called }), picture })
  );
  // A figure that couldn't be saved is a problem to tell of, and off all the same.
  if (done || onPortal[slot] === "") await modes.tookOff(slot, name);
  if (trap) await readVillains();
  return done;
}

/// Takes off the figure picked in the portal row, or the one the selected
/// tile stands for when it is on the portal.
async function takeOff() {
  settle();
  if (zone === "portal") {
    const figure = placed()[chip];
    if (!figure) return;
    await takeOffSlot(figure.slot, figure.name);
    // On to the next figure, not to the one to bring back: pressed again and
    // again, the button empties the portal.
    chip = Math.min(chip, placed().length - 1);
    if (chip < 0) zone = "grid";
    return render();
  }
  if (tabs[tab]?.tray) {
    const villain = trayOrder()[at];
    const slot = villain ? trapSlot(villain) : -1;
    if (slot >= 0) await takeOffSlot(slot, onPortal[slot]);
    return;
  }
  const entry = tabs[tab]?.entries[at];
  if (!entry) return;
  if (!entry.swap) {
    const slot = slotOf(entry);
    if (slot >= 0) await takeOffSlot(slot, onPortal[slot]);
    return;
  }
  for (const name of [entry.swap.top.name, entry.swap.bottom.name]) {
    const slot = onPortal.indexOf(name);
    if (slot >= 0 && !(await takeOffSlot(slot, name))) return;
  }
}

/// Puts one figure on the portal in the first free slot: the saved one when
/// there is one, otherwise a new one the emulator makes. The real portal has
/// one place for a trap, so a trap already on comes off first, as it would
/// by hand; how a game takes two at once is unknown. SuperChargers uses one
/// vehicle at a time, also with two players, one driving and one firing
/// (Wikipedia, Activision's SuperChargers FAQ, question 12, and Co-Optimus'
/// co-op review, read 7 October 2026), and two vehicles on a portal can
/// leave it showing the figure going on for ever (Activision's Gameplay FAQ,
/// question 1). So a vehicle already on comes off first too, and the notice
/// says so. Imaginators races SuperChargers' vehicles (its FAQ, question 6),
/// and the same is taken to hold there. `another` is one more of a character
/// already saved. Says whether the figure is on now.
async function putOn(name: string, figure: Figure | undefined, offer: Offer | undefined, another = false): Promise<boolean> {
  const kind = offer?.kind ?? figure?.kind;
  const id = offer?.id ?? figure?.id;
  const own = id != null && modes.bringsOwn(id) ? characterOf({ id, name, figure, offer }) : null;
  const there = own ? onPortal.findIndex((held, slot) => held === own.name && modes.holds(slot)) : -1;
  if (there >= 0) {
    already(there);
    return true;
  }
  const leavingNames = kind === "vehicle" ? vehiclesOn().map((each) => calledIn(each.slot)) : [];
  const slot = await makeRoom(kind);
  if (slot < 0) return false;
  const picture = [pictureOf(offer?.id ?? figure?.id, offer?.variant ?? figure?.variant)];
  const blank = !figure && kind === "crystal";
  const detail = cameOff(leavingNames) ?? (blank ? t("The game asks you to make an Imaginator in it.") : undefined);
  let done = false;
  if (own) {
    done = await change(
      { kind: "working", title: t("Putting {name} on the portal…", { name: own.name }), picture },
      () => modes.putOther(own, slot),
      (names) => ({ kind: "done", title: t("{name} is on the portal", { name: names[slot] || own.name }), detail: detail ?? t("This game mode has its own. Your saved ones stay as they are."), picture })
    );
    // One that had no file until now is told from one that can't be read.
    if (done && kind === "trap") {
      modeTraps = await ownModeTraps();
      render();
    }
  } else if (figure) {
    const called = fileName(figure.path);
    done = await change(
      { kind: "working", title: t("Putting {called} on the portal…", { called }), picture },
      async () => ({ names: await portalLoad(slot, figure.path), slot, path: figure.path }),
      () => ({ kind: "done", title: t("{called} is on the portal", { called }), detail, picture })
    );
  } else if (offer) {
    let file = "";
    done = await change(
      { kind: "working", title: another ? t("Making another {name}…", { name: offer.name }) : t("Making {name}…", { name: offer.name }), detail: t("A new figure, kept for next time."), picture },
      async () => {
        const made = await portalCreate(slot, offer);
        file = made.path;
        return { ...made, slot };
      },
      (names) => ({ kind: "done", title: t("{name} is on the portal", { name: names[slot] || offer.name }), detail: another ? t("Saved as {name}.", { name: fileName(file) }) : detail, picture })
    );
  }
  return done && Boolean(onPortal[slot]);
}

/// Has the emulator make a swapper's half and leaves it off the portal, for
/// `putBothHalves`. True as well when this emulator can't, and then nothing
/// is made.
async function makeHalf(offer: Offer): Promise<boolean> {
  const slot = await makeRoom(offer.kind);
  if (slot < 0) return false;
  const making: Notice = {
    kind: "working",
    title: t("Making {name}…", { name: offer.name }),
    detail: t("A new figure, kept for next time."),
    picture: [pictureOf(offer.id, offer.variant)],
  };
  // Going on is what's told of, and it follows at once.
  return change(making, async () => ({ names: (await portalMake(slot, offer))?.names ?? [...onPortal] }), () => making);
}

/// Puts a swapper's saved halves on in one go: SWAP Force takes two that reach
/// it a moment apart for one half and no Skylander. Says whether both are on.
async function putBothHalves(figures: Figure[], called: string): Promise<boolean> {
  const free = onPortal.flatMap((name, slot) => (name ? [] : [slot]));
  const both = figures.map(({ path }, at) => ({ slot: free[at], path }));
  const picture = figures.map((half) => pictureOf(half.id, half.variant)).reverse();
  const done = await change(
    { kind: "working", title: t("Putting {called} on the portal…", { called }), picture },
    async () => ({ names: await portalLoadHalves(both.map(({ slot, path }) => [slot, path])), both }),
    () => ({ kind: "done", title: t("{called} is on the portal", { called }), picture })
  );
  if (!done) {
    // The first may have gone on before the second failed.
    figures.forEach((figure, at) => {
      const { slot, path } = both[at];
      if (onPortal[slot] && onPortal[slot] === offerOf(figure)?.name) slotFiles[slot] = { path, name: onPortal[slot] };
    });
  }
  return done && both.every(({ slot }) => onPortal[slot]);
}

/// Takes off what a figure of `kind` stands in for, a trap for a trap and a
/// vehicle for a vehicle. Gives the slot it can go in, or -1, having said
/// why, when there is none.
async function makeRoom(kind: FigureKind | null | undefined): Promise<number> {
  if (!(await portalKnown())) return -1;
  const others = kind === "trap" ? placed().filter((each) => holds(each.slot, "trap")) : kind === "vehicle" ? vehiclesOn() : [];
  for (const other of others) {
    if (!(await takeOffSlot(other.slot, other.name))) return -1;
  }
  const slot = freeSlot();
  if (slot < 0) notify({ kind: "problem", title: t("The portal is full"), detail: t("Take a figure off first.") });
  return slot;
}

/// What a figure's file is called, as Saved shows it.
function fileName(path: string): string {
  return path.replace(/^.*[\\/]/, "").replace(/\.[^.]*$/, "");
}

/// "A came off." or "A and B came off."
function wentOff(names: string[]): string {
  return plural(names.length, "{names} came off.", "{names} came off.", { names: list(names) });
}

/// Says which vehicles came off to make way for another.
function cameOff(names: string[]): string | undefined {
  return names.length > 0 ? `${wentOff(names)} ${t("The game uses one vehicle at a time.")}` : undefined;
}

/// Once the vehicle or SuperCharger `id` has gone on: cheers when that makes
/// a vehicle SuperCharged, and says when the vehicle has nobody on the
/// portal to drive it, which the top face button fixes from its tile. Any
/// other pair on the portal, such as another player's, leaves the notice
/// about this figure as it is.
function tellDriving(id: number, leaving: string[]) {
  const ours = (slot: number) => characterIn(slot)?.id === id;
  const pair = superCharged().find((each) => ours(each.driver) || ours(each.vehicle));
  if (pair) {
    const vehicle = onPortal[pair.vehicle];
    return notify({
      kind: "done",
      cheer: MARKS.supercharged,
      title: t("{name} is SuperCharged with {driver}", { name: calledIn(pair.vehicle), driver: calledIn(pair.driver) }),
      detail: wentOff(leaving),
      picture: pictureNamed(vehicle),
    });
  }
  const vehicle = vehiclesOn().find((each) => ours(each.slot));
  if (!vehicle || driverOn()) return;
  const partner = characterIn(vehicle.slot)?.partner;
  const driver = partner == null ? null : pickFor(partner)?.name;
  const words = [
    leaving.length > 0 ? wentOff(leaving) : "",
    t("Put a Skylander on with it."),
    driver ? t("{button} puts {driver} on.", { button: named("North"), driver }) : "",
  ];
  notify({
    kind: "hint",
    title: t("{name} needs a driver", { name: calledIn(vehicle.slot) }),
    detail: words.filter(Boolean).join(" "),
    picture: pictureNamed(vehicle.name),
  });
}

/// Puts a SuperCharger and its own vehicle on together, so the vehicle is
/// SuperCharged: the driver first, then the vehicle, taking off the vehicle
/// already on. Each is the saved figure when there is one, so a vehicle
/// keeps its mods; one of either already on, whatever its variant, stays.
async function pairUp() {
  settle();
  if (zone !== "grid" || tabs[tab]?.tray) return;
  const pair = pairOf(tabs[tab]?.entries[at]);
  if (!pair || !(await portalKnown())) return;
  const driverIn = slotWith(pair.driver.id) >= 0;
  const vehicleIn = slotWith(pair.vehicle.id) >= 0;
  if (driverIn && vehicleIn) return tellDriving(pair.vehicle.id, []);
  const leaving = vehicleIn ? [] : vehiclesOn().map((each) => calledIn(each.slot));
  const needed = Number(!driverIn) + Number(!vehicleIn);
  const free = onPortal.length === 0 ? needed : onPortal.filter((name) => !name).length + leaving.length;
  if (free < needed) {
    return notify({
      kind: "problem",
      title: t("The portal is full"),
      detail: needed > 1 ? t("{driver} and {vehicle} need two places. Take a figure off first.", { driver: pair.driver.name, vehicle: pair.vehicle.name }) : t("Take a figure off first."),
    });
  }
  let why: string | null = null;
  if (!driverIn) {
    if (await modes.claims([pair.driver.id], "character", pair.driver.name, "North")) {
      if (slotWith(pair.driver.id) < 0) return;
    } else {
      if (!(await putOn(pair.driver.name, pair.driver.figure, pair.driver.offer))) return;
      why = await modes.arrived([pair.driver.id]);
    }
  }
  if (!vehicleIn && !(await putOn(pair.vehicle.name, pair.vehicle.figure, pair.vehicle.offer))) return;
  tellDriving(pair.vehicle.id, leaving);
  addWhy(why);
}

/// Says in the notice that is up why another Skylander came off, if one did.
function addWhy(why: string | null) {
  if (why && notice) notify({ ...notice, kind: notice.kind === "done" ? "info" : notice.kind, detail: [why, notice.detail].filter(Boolean).join(" ") });
}

/// Both halves of a swapper, at once where they can be, each the saved figure
/// when there is one. The top and bottom may be of different characters, and then
/// they are kept as a pair in the Saved tab. From there one press asked for
/// both (`together`), so a first half without its second comes off again. A
/// half that is on already keeps its place, and the one it stood with makes
/// way. With another Skylander on as well, which may be another player's, the
/// player says who makes way, if anyone.
async function putSwapper(top: Offer, bottom: Offer, together = false) {
  if (!(await portalKnown())) return;
  const called = baseName(top.name) === baseName(bottom.name) ? baseName(top.name) : `${baseName(top.name)} on ${baseName(bottom.name)}`;
  const picked = [top, bottom].map((half) => ({ id: half.id, name: half.name, figure: savedFor(half), offer: half }));
  if (await modes.claims([top.id, bottom.id], top.kind, called, "South", picked)) return;
  const wanted = [top, bottom];
  const swappers = playing().filter(({ slots }) => slots.some(halfIn));
  const has = (slots: number[], half: Offer) => slots.some((slot) => onPortal[slot] === half.name);
  // One of the two is on already: the swapper it stands in changes its other
  // half, as by hand, and one alone gets the half it lacks.
  let changing =
    swappers.find(({ slots }) => wanted.every((half) => has(slots, half))) ??
    swappers.find(({ slots }) => slots.length === 1 && wanted.some((half) => has(slots, half)));
  if (!changing && swappers.some(({ slots }) => wanted.some((half) => has(slots, half)))) {
    changing = swappers[0];
    if (playing().length > 1) {
      const name = baseName(top.name) === baseName(bottom.name) ? baseName(top.name) : mixedName(top, bottom);
      const answer = await ask(t("Which one makes way for {name}?", { name }), null, [...swappers.map((each) => each.name), t("Keep them all on")], t("Choose"));
      if (answer === null) return;
      changing = swappers[answer];
    }
  }
  const stands = changing?.slots ?? [];
  const leaving = stands.filter((slot) => !wanted.some((half) => half.name === onPortal[slot]));
  const halves = wanted.filter((half) => !has(stands, half));
  const free = onPortal.length === 0 ? halves.length : onPortal.filter((name) => !name).length + leaving.length;
  if (free < halves.length) {
    return notify({ kind: "problem", title: t("A swapper needs two free places"), detail: t("Take a figure off first.") });
  }
  const off: { name: string; called: string; figure?: Figure }[] = [];
  let before = new Set(filled().map(({ slot }) => slot));
  const swap = async () => {
    for (const slot of leaving) {
      const one = { name: onPortal[slot], called: calledIn(slot), figure: mine.find((figure) => figure.path === slotFiles[slot]?.path) };
      const done = await takeOffSlot(slot, one.name);
      if (!onPortal[slot]) off.push(one);
      if (!done) return false;
    }
    before = new Set(filled().map(({ slot }) => slot));
    // One standing in another swapper stays there, and this one gets its own.
    const fileFor = (half: Offer) =>
      onPortal.includes(half.name) ? mine.find((figure) => offerOf(figure)?.name === half.name && !isSavedOn(figure)) : savedFor(half);
    if (halves.length === 2 && !halves.some((half) => modes.bringsOwn(half.id))) {
      // Made in its place, a new half would stand alone beside the others until
      // the second is made: a third half where a swapper is on (halves.ts).
      if (filled().length > 0) {
        for (const half of halves) if (!fileFor(half) && !(await makeHalf(half))) return false;
      }
      const files = halves.flatMap((half) => fileFor(half) ?? []);
      if (files.length === 2) return putBothHalves(files, called);
    }
    for (const half of halves) {
      const second = onPortal.includes(half.name);
      const saved = fileFor(half);
      if (!(await putOn(half.name, saved, half, second))) return false;
    }
    return true;
  };
  if (!(await swap())) {
    const why = notice;
    // Only a half put on here: another player may have put one on meanwhile.
    const alone =
      (together || off.length > 0) && filled().find((on) => !before.has(on.slot) && !guests.has(on.slot) && halves.some((half) => half.name === on.name));
    if (alone) await takeOffSlot(alone.slot, alone.name);
    // What made way goes back.
    const gone: string[] = [];
    for (const { name, called, figure } of off) {
      if (!figure || !(await putOn(name, figure, offerOf(figure)))) gone.push(called);
    }
    const words = gone.length > 0 ? wentOff(gone) : "";
    return notify(why && words ? { ...why, detail: why.detail ? `${why.detail} ${words}` : words } : why);
  }
  noteMates(filled().map(({ slot }) => slot).filter((slot) => stands.includes(slot) || !before.has(slot)));
  const why = await modes.arrived([top.id, bottom.id]);
  const same = baseName(top.name) === baseName(bottom.name);
  if (!same) {
    await notePair({ top: [top.id, top.variant], bottom: [bottom.id, bottom.variant] }).catch(() => undefined);
    pairs = await swapperPairs().catch(() => pairs);
    buildTabs();
    render();
  }
  notify({
    kind: why ? "info" : "done",
    title: t("{bottom} is on the portal", { bottom: same ? baseName(top.name) : mixedName(top, bottom) }),
    detail: [why, same ? "" : t("{top} on {bottom}.", { top: baseName(top.name), bottom: baseName(bottom.name) }), off.length > 0 ? wentOff(off.map(({ called }) => called)) : ""].filter(Boolean).join(" ") || undefined,
    picture: [bottom, top].map((half) => pictureOf(half.id, half.variant)),
  });
  tellJoining();
}

/// Puts one half of a swapper on by itself. Beside a whole swapper it can take
/// the place of that one's own half, which goes back when it doesn't go on.
/// That swapper may be another player's, and this half the first of a second
/// one, so the player says which.
async function putHalf(entry: Entry, half: Half): Promise<boolean> {
  if (!(await portalKnown())) return false;
  const could = couldChange(playing().map(({ slots }) => slots), half, halfIn);
  let changing: number[] | undefined;
  if (could.length > 0) {
    const names = playing().filter(({ slots }) => could.some((each) => each[0] === slots[0])).map((each) => each.name);
    const answer = await ask(t("Which one makes way for {name}?", { name: entry.name }), null, [...names, t("Keep them all on")], t("Choose"));
    if (answer === null) return false;
    changing = could[answer];
  }
  if (!changing) return putOn(entry.name, entry.figure, entry.offer);
  const slot = changing.find((each) => halfIn(each) === half)!;
  const stays = changing.filter((each) => each !== slot);
  const old = mine.find((figure) => figure.path === slotFiles[slot]?.path);
  const left = calledIn(slot);
  const saved = await takeOffSlot(slot, onPortal[slot]);
  if (!saved && onPortal[slot]) return false;
  const before = new Set(filled().map((each) => each.slot));
  if (saved && (await putOn(entry.name, entry.figure, entry.offer))) {
    noteMates([...stays, ...filled().map((each) => each.slot).filter((each) => !before.has(each))]);
    if (notice) notify({ ...notice, detail: [notice.detail, wentOff([left])].filter(Boolean).join(" ") });
    return true;
  }
  const why = notice;
  const back = old !== undefined && (await putOn(old.name, old, offerOf(old)));
  const words = back ? "" : wentOff([left]);
  notify(why && words ? { ...why, detail: why.detail ? `${why.detail} ${words}` : words } : why);
  return false;
}

/// On the Wii U, Trap Team and SWAP Force turn a second Skylander away as one
/// too many until player 2 has joined, and show only now and then how to (tried
/// 25 and 30 December 2026). SWAP Force hears nobody join while it is on, so it
/// comes off first. Omoio can't see whether they have. Told once a whole second
/// Skylander has gone on, and it stays up until the next notice, since what it
/// waits for comes later in the game.
function tellJoining(): boolean {
  if (!notice || toldJoining || (game !== "trapteam" && game !== "swapforce") || !onWiiU) return false;
  const players = playing();
  if (players.length !== 2 || players.some(({ slots }) => slots.length === 1 && halfIn(slots[0]))) return false;
  toldJoining = true;
  notify({
    ...notice,
    kind: "hint",
    detail: t("For player 2? Take this Skylander off. They press {button} when the game shows Join, even if another button stands there. Then put it on again.", { button: joinButton }),
  });
  return true;
}

// ---- the last Skylander again ----

/// The Skylander that was on the portal last, or a swapper's halves: the
/// first of `lately` that this game reads and that isn't on. A run decides
/// who plays, so none while one is on.
function toBringBack(): Figure[] | null {
  if (modes.running()) return null;
  for (const { files } of lately) {
    const figures = files.map((path) => mine.find((figure) => figure.path === path));
    const there = figures.filter((figure) => figure !== undefined && !follows(figure.class) && !isSavedOn(figure)) as Figure[];
    if (there.length > 0 && there.length === files.length) return there;
  }
  return null;
}

function isSavedOn(figure: Figure): boolean {
  return slotOf({ name: figure.name, element: figure.element, kind: figure.kind, figure }) >= 0;
}

/// What a saved Skylander, or a swapper in two files, is called.
function nameOf(figures: Figure[]): string {
  const [one, other] = figures;
  if (!other) return one.name;
  const [top, bottom] = [one, other].map(offerOf).sort((a, b) => (b?.id ?? 0) - (a?.id ?? 0));
  if (!top || !bottom) return list([one.name, other.name]);
  return top.id === bottom.id + 1000 ? baseName(top.name) : mixedName(top, bottom);
}

/// Which half of a swapper is in `slot`, if it is one.
function halfIn(slot: number) {
  return offers.find((offer) => offer.name === onPortal[slot])?.half ?? null;
}

/// Remembers that the halves in `slots` were put on as one.
function noteMates(slots: number[]) {
  const files = slots.flatMap((slot) => slotFiles[slot]?.path ?? []);
  if (files.length !== 2) return;
  mates = [files, ...mates.filter((known) => !files.every((file) => known.includes(file)))].slice(0, 20);
}

/// The Skylanders playing now, each by its slots: one, or a swapper's two.
function playing(): { slots: number[]; name: string }[] {
  const on = filled()
    .filter(({ slot }) => playsIn(slot))
    .map(({ slot }) => ({ slot, half: halfIn(slot), file: slotFiles[slot]?.path }));
  return pairHalves(on, mates).map((slots) => {
    const [top, bottom] = slots.map((each) => offers.find((offer) => offer.name === onPortal[each]));
    const both = top && bottom && (top.id === bottom.id + 1000 ? baseName(top.name) : mixedName(top, bottom));
    return { slots, name: both || calledIn(slots[0]) };
  });
}

/// Swaps the Skylander on the portal for the one that was on last. That one
/// is the last then, so once more swaps them back. One it stood beside, such as
/// another player's, stays (`couldMakeWay`), and so does the other half of a
/// swapper that only one half came off.
async function bringBack() {
  if (!(await portalKnown())) return;
  const figures = toBringBack();
  if (!figures) return;
  const name = nameOf(figures);
  const picked = zone === "portal";
  const half = figures.length === 1 ? (offerOf(figures[0])?.half ?? null) : null;
  const beside = lately.find(({ files }) => files.includes(figures[0].path))?.beside ?? [];
  const all = playing();
  const could = couldMakeWay(all.map(({ slots }) => slots), half, halfIn, (slot) => beside.includes(slotFiles[slot]?.path ?? ""));
  const on = all.filter(({ slots }) => could.includes(slots));
  let leaving = on[0]?.slots ?? [];
  if (on.length > 1) {
    const answer = await ask(t("Which one makes way for {name}?", { name }), null, on.map((each) => each.name), t("Choose"));
    if (answer === null) return;
    leaving = on[answer].slots;
  }
  if (half && leaving.some(halfIn)) leaving = leaving.filter((slot) => halfIn(slot) === half);
  const free = onPortal.filter((held) => !held).length + leaving.length;
  if (onPortal.length > 0 && free < figures.length) {
    return notify({ kind: "problem", title: free > 0 ? t("A swapper needs two free places") : t("The portal is full"), detail: t("Take a figure off first.") });
  }
  for (const slot of leaving) {
    if (!(await takeOffSlot(slot, onPortal[slot]))) return;
  }
  if (figures.length === 2) {
    if (!(await putBothHalves(figures, name))) return;
  } else {
    for (const figure of figures) {
      if (!(await putOn(figure.name, figure, offerOf(figure)))) return;
    }
  }
  noteMates(figures.map(({ path }) => slotOfFile(path)));
  if (picked) {
    // Still on the place it was asked from, which has the other one now.
    zone = "portal";
    chip = placed().length;
    render();
  }
  const [one] = figures;
  if (figures.length > 1) {
    notify({ kind: "done", title: t("{name} is on the portal", { name }), picture: figures.sort((a, b) => (a.id ?? 0) - (b.id ?? 0)).map((half) => pictureOf(half.id, half.variant)) });
  } else if (one.id !== null && one.class === "supercharger" && pairsUp()) tellDriving(one.id, []);
}

/// Puts the trap that holds the picked villain on the portal, which brings
/// the villain into the game with it. A villain in no trap says why.
async function chooseVillain() {
  const villain = trayOrder()[at];
  if (!villain) return;
  if (!villain.trap) {
    return notify(
      villain.caught
        ? { kind: "info", title: t("{name} isn't in one of your traps", { name: villain.name }), picture: [villainPicture(villain)] }
        : { kind: "info", title: t("{name} isn't caught yet", { name: villain.name }), detail: catchWith(villain) }
    );
  }
  const slot = trapSlot(villain);
  if (slot >= 0) return already(slot);
  if (villain.trap.of_run) {
    // Once the game mode is over, its trap would be made as a saved one.
    const own = modes.bringsOwn(villain.trap.id) ? runTrap(villain) : undefined;
    if (own) return void (await putOn(own.name, undefined, own));
    return notify({ kind: "info", title: t("{name} is in the game mode's own trap", { name: villain.name }), picture: [villainPicture(villain)] });
  }
  if (modes.bringsOwn(trapFigure(villain)?.id)) {
    return notify({ kind: "info", title: t("{name} is in your own trap", { name: villain.name }), detail: t("This game mode has traps of its own. Put one on from Traps."), picture: [villainPicture(villain)] });
  }
  await putOn(trapName(villain), trapFigure(villain), undefined);
}

/// Puts on the trap the card shows for a villain that is in none. The traps
/// are read again first, and when that makes it another trap than the one
/// shown, nothing goes on: the card shows the new one, to be pressed again.
async function putAvailableTrap() {
  settle();
  const villain = trayOrder()[at];
  if (zone !== "grid" || !tabs[tab]?.tray || !villain || villain.trap) return;
  const seen = planKey(trapPlan(villain));
  if (!(await portalKnown())) return;
  try {
    const [files, found, ofMode] = await Promise.all([ownFigures(), listVillains(), ownModeTraps()]);
    [mine, modeTraps] = [files, ofMode];
    setVillains(found);
  } catch (err) {
    return notify(problem(err, t("Couldn't read your traps. Nothing on the portal has changed.")));
  }
  buildTabs();
  render();
  // The selection may be on another villain or tab by now.
  const pressed = () => villainList.find((each) => each.id === villain.id) ?? villain;
  const now = pressed();
  const plan = trapPlan(now);
  if (planKey(plan) !== seen) {
    if (now.trap) return notify({ kind: "info", title: t("{villain}, in {trap}", { villain: now.name, trap: trapName(now) }) });
    return notify({ kind: "hint", title: t("Your traps have changed"), detail: t("Look at which one it is now, and press again.") });
  }
  if (plan?.does === "on") return already(plan.slot);
  if (plan?.does === "unsure") {
    return notify({ kind: "info", title: t("{name} is already on the portal", { name: calledIn(plan.slot) }), detail: t("Omoio can't tell if it is empty while it is on. Take it off to use another.") });
  }
  if (plan?.does !== "put") return;
  const old = plan.leaves.map((slot) => ({ slot, name: onPortal[slot], called: calledIn(slot), ofMode: modes.holds(slot), ...trapIn(slot) }));
  const { name, figure, offer } = plan;
  const another = Boolean(offer && !modes.bringsOwn(offer.id) && savedFor(offer));
  // On Dolphin a trap says what was caught in it only once it is off. When
  // that is this villain, its trap goes back on rather than an empty one.
  const room = (await makeRoom("trap")) >= 0;
  const caught = pressed();
  if (room && !caught.trap && (await putOn(name, figure, offer, another))) {
    if (old.length > 0 && notice) notify({ ...notice, detail: [notice.detail, wentOff(old.map(({ called }) => called))].filter(Boolean).join(" ") });
    return;
  }
  // It didn't go on, so what made way for it goes back.
  const why: Notice | null = room && caught.trap ? { kind: "info", title: t("{villain}, in {trap}", { villain: caught.name, trap: trapName(caught) }) } : notice;
  const gone: string[] = [];
  for (const each of old) {
    if (onPortal[each.slot] === each.name) continue;
    const back = (each.figure || each.ofMode) && (await putOn(each.name, each.figure, each.offer));
    if (!back) gone.push(each.called);
  }
  const words = gone.length > 0 ? wentOff(gone) : "";
  notify(why && words ? { ...why, detail: [why.detail, words].filter(Boolean).join(" ") } : why);
}

/// Takes in the villains as read again. The selection stays on the villain it
/// was on, where one caught in another trap since has a tile more.
function setVillains(found: Villain[]) {
  const on = tabs[tab]?.tray ? trayOrder()[at] : undefined;
  villainList = found;
  if (!on) return;
  const order = trayOrder();
  const same = order.findIndex((villain) => villain.id === on.id && villain.trap?.path === on.trap?.path);
  const index = same >= 0 ? same : order.findIndex((villain) => villain.id === on.id);
  if (index >= 0) at = index;
}

async function ownModeTraps(): Promise<Figure[] | null> {
  return modes.running() ? runTraps().then((traps) => traps.map(withKaos), () => null) : [];
}

/// Says the figure in `slot` is on the portal already.
function already(slot: number) {
  notify({ kind: "done", title: t("{name} is already on the portal", { name: calledIn(slot) }), picture: pictureNamed(onPortal[slot]) });
}

/// Puts the selected figure on the portal: the saved one when there is one,
/// otherwise a new one the emulator makes.
async function choose() {
  settle();
  if (zone === "portal") return placed()[chip] ? takeOff() : bringBack();
  if (tabs[tab]?.tray) return chooseVillain();
  const entry = tabs[tab]?.entries[at];
  if (!entry) return;
  if (entry.swap && (entry.pair || entry.whole)) {
    const { top, bottom } = entry.swap;
    if (isOn(entry)) return notify({ kind: "done", title: t("{name} is already on the portal", { name: entry.name }), picture: [bottom, top].map((half) => pictureOf(half.id, half.variant)) });
    return putSwapper(top, bottom, true);
  }
  if (entry.swap) {
    if (!pickedTop) {
      const top = entry.swap.top;
      pickedTop = { name: entry.name, top };
      notify({ kind: "hint", title: t("Now pick the bottom"), detail: t("Top: {name}", { name: entry.name }), picture: [pictureOf(top.id, top.variant)] });
      return render();
    }
    const top = pickedTop.top;
    pickedTop = null;
    return putSwapper(top, entry.swap.bottom);
  }
  const slot = slotOf(entry);
  if (slot >= 0) return already(slot);
  if (turnedAway(entry)) return explainPatch();
  const id = entry.offer?.id ?? entry.figure?.id;
  const vehicle = (entry.offer?.kind ?? entry.figure?.kind) === "vehicle";
  const leaving = vehicle ? vehiclesOn().map((each) => calledIn(each.slot)) : [];
  if (id != null && !follows(classOf(entry))) {
    const picked = { id, name: entry.name, figure: entry.figure, offer: entry.offer };
    if (await modes.claims([id], entry.kind, entry.name, "South", [picked])) return;
  }
  const kept = new Set(mine.map((figure) => figure.path));
  const half = (entry.offer ?? (entry.figure && offerOf(entry.figure)))?.half;
  const done = half ? await putHalf(entry, half) : await putOn(entry.name, entry.figure, entry.offer);
  const why = done ? await modes.arrived(id == null ? [] : [id]) : null;
  if (done && entry.kind === "character" && !follows(classOf(entry))) tellJoining();
  if (done && id != null && pairsUp() && (vehicle || classOf(entry) === "supercharger")) tellDriving(id, leaving);
  addWhy(why);
  if (!done && entry.fresh) findLostCrystal(kept);
  // A Sensei or crystal made before goes on whatever the patch, and the
  // game turns it away the same, so the menu says why.
  // A Sensei the user brought can carry a factory signature.
  const theirs = entry.figure?.brought && entry.figure.kind !== "crystal";
  const words = done && signed(entry) && !theirs ? patchWords() : null;
  if (words) notify({ kind: "hint", ...words });
}

/// After making a crystal didn't work: the emulator may have written it
/// before running into the problem, and then it is under Your Imaginators,
/// to be put on from there rather than made again.
function findLostCrystal(kept: Set<string>) {
  const lost = mine.find((figure) => figure.kind === "crystal" && !kept.has(figure.path));
  if (!lost) return;
  notify({
    kind: "hint",
    title: t("{name} was made, but isn't on the portal", { name: lost.name }),
    detail: t("It's first under Your Imaginators. Put it on from there rather than make another."),
  });
}

/// Says why Imaginators would turn away a Sensei or a crystal made now, and
/// what to do about it, before one is made. Without Cemu's packs, gets
/// them, outside the turn of the press, so other figures still go on while
/// they come.
function explainPatch() {
  if (made?.check === "not_downloaded") return void getPacks();
  const words = patchWords();
  if (words) notify({ kind: "hint", ...words });
}

/// Downloads Cemu's community packs, which bring the Signature Patch, with
/// the share done in the notice. East stops it.
async function getPacks() {
  if (gettingPacks) return;
  gettingPacks = true;
  const getting: Notice = { kind: "working", title: t("Getting Cemu's packs…"), detail: t("Imaginators needs the Signature Patch from them.") };
  notify(getting);
  render();
  const stopListening = await onCommunityProgress((progress) => {
    if (notice?.kind === "working" && progress.total > 0) {
      notify({ ...getting, detail: t("{total}% done", { total: Math.round((progress.bytes / progress.total) * 100) }) });
    }
  }).catch(() => null);
  try {
    await refreshCommunity("wiiu");
    made = await portalMadeFigures().catch(() => made);
    const words = patchWords();
    notify(
      made?.check === "next_start" || !words
        ? { kind: "hint", title: t("Cemu's packs are here"), detail: t("Close the game and start it again, and Imaginators takes the Senseis and crystals made here.") }
        : { kind: "hint", ...words }
    );
  } catch (err) {
    // Stopped with East: the packs on the computer are as they were.
    notify(
      err === "cancelled"
        ? { kind: "info", title: t("Stopped"), detail: t("The packs you had are as they were.") }
        : problem(err, t("Couldn't get Cemu's packs. Try again."))
    );
  } finally {
    stopListening?.();
    gettingPacks = false;
    render();
  }
}

/// The characters come from the emulator's own figure maker the first time
/// only; Omoio keeps the list after that, so later openings are instant.
async function loadOffers() {
  if (offers.length > 0 || asking) return;
  asking = true;
  const getting: Notice = { kind: "working", title: t("Getting the characters…") };
  // While the page still says it is loading, that says enough.
  if (ready) notify(getting);
  render();
  try {
    offers = (await inTurn(figureCharacters)).map(withKaos);
    if (notice === getting) notify(null);
  } catch (err) {
    notify(problem(err, t("Couldn't get the characters.")));
  } finally {
    asking = false;
    buildTabs();
    if (tab === 0 && !tabs[0].modes) tab = firstTab();
    render();
  }
}

/// The tab the menu opens on. With nothing saved yet that is the first
/// element, not an empty tab. In SuperChargers that isn't the garage, the
/// second tab there: a vehicle needs a Skylander on the portal to drive it
/// (Stevivor's review of the game, read 7 October 2026), so a Skylander comes
/// first. Nothing found says what Imaginators asks for first, a Skylander, a
/// Sensei or a crystal, so it opens there too. So does SWAP Force, as it did
/// before its swappers moved next to Saved: a swapper takes two places on the
/// portal and a pick of each half (`putSwapper`), a Skylander of an element
/// one place and one press.
function firstTab(): number {
  if (tabs[0]?.entries.length > 0 || offers.length === 0) return 0;
  const firstElement = tabs.findIndex((each) => each.element);
  // The special editions come before the elements, and aren't where anyone
  // starts either.
  const elementFirst = game === "superchargers" || game === "imaginators" || game === "swapforce" || tabs[1]?.mark === "special";
  return elementFirst && firstElement > 0 ? firstElement : 1;
}

/// Reads what is on the portal, after any change under way. Usually quick,
/// so the notice only comes up when the emulator takes its time. The saved
/// figures and the villains show at once, and are read again once the portal
/// is, in case a change under way made a figure meanwhile. The menu is only
/// drawn again for something new: a game runs under it.
async function refresh() {
  const looking: Notice = { kind: "working", title: t("Reading the portal…") };
  const slow = window.setTimeout(() => ready && !working && notify(looking), 400);
  const reading = inTurn(portalFigures).catch((err: unknown) => {
    notify(problem(err, t("Couldn't read the portal.")));
    return null;
  });
  // A villain caught since the menu was last open stands out until the next time.
  const before = caughtBefore;
  await takeLists(before);
  buildTabs();
  render();
  const drawn = drawnFrom();
  const names = await reading;
  window.clearTimeout(slow);
  if (names) {
    await readGuests();
    readPortal(names);
    if (filled().length === 0) toldJoining = false;
    if (notice === looking) notify(null);
  }
  await takeLists(before);
  if (drawnFrom() === drawn) return;
  buildTabs();
  render();
}

/// What `refresh` reads, as it is now.
function drawnFrom(): string {
  return JSON.stringify([mine, modeTraps, pairs, lately, villainList, onPortal, slotFiles, [...guests], toldJoining]);
}

/// Reads the saved figures and the villains, marking those caught since
/// `before`.
async function takeLists(before: Set<number> | null) {
  const [files, found, mixed, last, ofMode] = await Promise.all([
    ownFigures(),
    listVillains().catch(() => [] as Villain[]),
    swapperPairs().catch(() => pairs),
    lastFigure().catch(() => lately),
    ownModeTraps(),
  ]);
  mine = files;
  modeTraps = ofMode;
  pairs = mixed;
  lately = last;
  villainList = found;
  const caught = new Set(found.filter((villain) => villain.caught).map((villain) => villain.id));
  caughtNew = before ? new Set([...caught].filter((id) => !before.has(id))) : new Set();
  caughtBefore = caught;
}

// ---- the pad ----

function press(input: string) {
  // Over a game the menu isn't offered in, only closing does anything.
  if (unavailable) {
    if (input === "East") void closePortalMenu();
    return;
  }
  if (questionUp()) return pressAsk(input);
  if (input === "Back" && !gettingPacks && !pickedTop && !searching) return openInvite();
  if (renaming()) return pressRename(input);
  if (input === VIEW) {
    if (holding) stopHold();
    return void openView(viewRows(), render);
  }
  const { page } = modes;
  if (page) return page.press(input);
  // Anything else pressed lets go of a figure being held to delete it.
  if (holding && input !== "North") stopHold();
  if (input !== "South" && input !== "North") modes.forgetGuest();
  if (pressPicturesLine(input, render, () => upToRow(0))) return;
  if (input === "RT") return openSearch();
  // A pad moves through what was found while the box still has the keyboard.
  if (typing) stopTyping();
  const move = MOVES[input];
  if (move) {
    if (zone === "portal") return movePortal(move);
    const current = tabs[tab];
    if (current?.tray) return moveTray(move);
    if (current?.garage) return moveGarage(move);
    if (current?.crystals) return moveRows(move, crystalRows(current.entries).map((row) => row.entries.length));
    if (current?.groups) return moveRows(move, current.groups.flatMap((group) => rowsOf(group.entries.length)));
    if (current?.senseis) return moveDojo(move);
    if (current?.modes) return modes.press(input);
    return moveGrid(move);
  }
  if (searching && (input === "LB" || input === "RB")) return closeSearch();
  if (input === "LB") return showTab(tab - 1);
  if (input === "RB") return showTab(tab + 1);
  if (input === "East") {
    if (gettingPacks) return void cancelCommunity();
    if (!pickedTop) return searching ? closeSearch() : void closePortalMenu();
    pickedTop = null;
    notify(null);
    return render();
  }
  if (tabs[tab]?.modes && zone === "grid") return modes.press(input);
  if (input === "South") void act(choose);
  else if (input === "West") void act(takeOff);
  else if (input === "Start") void act(more);
  else if (input === "LT") void act(bringBack);
  else if (input === "Favourite") void act(turnFavourite);
  else if (input === "North") {
    if (deletable(tabs[tab]?.entries[at])) startHold("pad");
    else void act(tabs[tab]?.tray ? putAvailableTrap : pairUp);
  }
}

// ---- deleting a saved figure ----

/// How long the top face button is held on a saved figure to delete it:
/// long enough that it never happens by chance, as a child pressing every
/// button would otherwise make it.
const HOLD_TO_DELETE = 5000;

/// A saved figure being held to be deleted: its file, since when, and what
/// holds it, the pad or the keyboard's Y.
let holding: { path: string; name: string; since: number; by: "pad" | "key" } | null = null;

/// Whether holding the top face button deletes the selected tile's figure:
/// one of the user's own, in the Saved tab, among their crystals or among
/// those from earlier games, where the button has nothing else to do.
function deletable(entry: Entry | undefined): entry is Entry & { figure: Figure } {
  const current = tabs[tab];
  return onTiles() && Boolean(entry?.figure && !entry.offer && (current?.mine || current?.crystals || current?.groups));
}

/// Starts the hold, unless the figure is on the portal: the emulator writes
/// to a figure's file while it is on.
function startHold(by: "pad" | "key") {
  const entry = tabs[tab]?.entries[at];
  if (!deletable(entry) || holding || acting) return;
  if (isOn(entry)) {
    notify({ kind: "info", title: t("Take {name} off the portal first", { name: entry.name }), detail: t("Then hold {named} on it to delete it.", { named: named(HOLD) }) });
    return;
  }
  holding = { path: entry.figure.path, name: entry.name, since: Date.now(), by };
  drawHold();
}

/// Let go before the time is up: nothing happens.
function stopHold() {
  holding = null;
  drawHold();
}

/// The bar over the selected tile's picture that fills while its figure is
/// held, and runs back when let go.
function drawHold() {
  const art = root.querySelector<HTMLElement>(".portal-item.sel .portal-art");
  if (!art) return;
  let bar = art.querySelector<HTMLElement>(".portal-hold");
  if (!bar) {
    bar = node("span", "portal-hold");
    bar.append(node("i", ""), node("b", "", t("Keep holding to delete")));
    art.appendChild(bar);
  }
  const share = holding ? Math.min(1, (Date.now() - holding.since) / HOLD_TO_DELETE) : 0;
  bar.classList.toggle("held", Boolean(holding));
  bar.querySelector<HTMLElement>("i")!.style.transform = `scaleX(${share})`;
}

/// Held long enough: the figure goes to the Recycle Bin, from where it can
/// be put back.
async function finishHold() {
  if (!holding) return;
  const { path, name } = holding;
  holding = null;
  await act(async () => {
    try {
      await deleteFigure(path);
      await readSaved();
      // A deleted trap may have held a villain.
      await readVillains();
      notify({ kind: "done", title: t("{name} is in the Recycle Bin", { name }), detail: t("Restore it from there to get it back. If yours is off, there is a copy in your figures folder, under Backups.") });
    } catch (err) {
      render();
      notify(problem(err, t("Couldn't delete that figure.")));
    }
  });
}

// ---- the rest there is to do with a figure ----

/// What the selected tile stands for, when there may be more to do with it.
/// A villain is in the trap that holds it.
function moreEntry(): Entry | undefined {
  const current = tabs[tab];
  if (zone === "portal" || !current || current.modes) return undefined;
  if (!current.tray) return current.entries[at];
  const villain = trayOrder()[at];
  const figure = villain && trapFigure(villain);
  return figure && { name: trapName(villain), element: figure.element, kind: figure.kind, figure };
}

/// Every saved figure a tile stands for, the one it puts on first: one from
/// the Saved tab, and all there are of a character.
function filesOf(entry: Entry): Figure[] {
  const made = entry.swap ? [entry.swap.top, entry.swap.bottom] : entry.offer && !entry.fresh ? [entry.offer] : [];
  const first = goesOn(entry);
  return [...first, ...mine.filter((figure) => !first.includes(figure) && made.some((offer) => offerOf(figure) === offer))];
}

/// Which of a tile's saved figures is meant, asked when there are several.
async function whichOf(entry: Entry, files: Figure[]): Promise<Figure | null> {
  if (files.length < 2) return files[0] ?? null;
  const note = entry.swap ? null : t("The one put on last is first.");
  const picked = await ask(t("Which {name}?", { name: entry.name }), note, files.map((file) => file.name), t("Choose"));
  return picked === null ? null : files[picked];
}

/// What a tile's list offers, in order. Only what can be done now is in it.
function thingsToDo(entry: Entry): [string, () => unknown][] {
  if (entry.pair) return [[t("Forget this pair"), () => forget(entry)]];
  const files = filesOf(entry);
  const things: [string, () => unknown][] = [];
  const add = (words: string, some: Figure[], what: (figure: Figure) => unknown) => {
    if (some.length === 0) return;
    things.push([
      words,
      async () => {
        const figure = await whichOf(entry, some);
        if (figure) await what(figure);
      },
    ]);
  };
  if (entry.swap) {
    if (goesOn(entry).length === 2) things.push([isFavourite(entry) ? t("Take out of favourites") : t("Add to favourites"), () => favouriteSwapper(entry)]);
  } else {
    add(t("Add to favourites"), files.filter((file) => !file.favourite), (file) => favourite([file], true));
    add(t("Take out of favourites"), files.filter((file) => file.favourite), (file) => favourite([file], false));
  }
  const offer = entry.offer ?? (entry.figure && offerOf(entry.figure));
  const twice = offer?.kind === "character" || offer?.kind === "trap";
  if (offer && twice && files.length > 0 && !modes.running()) {
    things.push([t("Make another"), () => (refused(offer) ? explainPatch() : putOn(offer.name, undefined, offer, true))]);
  }
  // A run decides who plays and how, so its figures are left as they are.
  if (lockedOut(entry) || modes.holds(slotOf(entry))) return things;
  add(t("Rename"), files, rename);
  add(t("Earlier copies"), files, earlierCopies);
  if (!modes.running()) add(t("Start over"), files.filter(canStartOver), startOver);
  return things;
}

/// What goes with a figure that is started over. The other kinds keep
/// nothing worth starting over for.
const LOSES: Partial<Record<FigureKind, string>> = {
  character: t("Its level, gold and upgrades go with the old figure, to the Recycle Bin."),
  trap: t("A villain in it goes with the old figure, to the Recycle Bin."),
  vehicle: t("Its mods go with the old figure, to the Recycle Bin."),
};

/// Whether a saved figure can be made anew in its place: one Omoio had made,
/// of a character this game's emulator makes, that this game hasn't had on
/// its portal, since it may still know the old one. A crystal's Imaginator
/// can't be made again.
function canStartOver(figure: Figure): boolean {
  const offer = offerOf(figure);
  return !figure.brought && !figure.been_on && offer !== undefined && offer.kind in LOSES && !isSavedOn(figure);
}

async function startOver(figure: Figure) {
  const offer = offerOf(figure);
  if (!offer) return;
  if (refused(offer)) return explainPatch();
  const { name } = figure;
  const note = `${LOSES[offer.kind]} ${t("A new {name} is made and put on the portal.", { name: offer.name })}`;
  if ((await ask(t("Start {name} over?", { name }), note, [t("Cancel"), t("Start over")], t("Choose"))) !== 1) return;
  const slot = await makeRoom(offer.kind);
  if (slot < 0) return;
  const picture = [pictureOf(offer.id, offer.variant)];
  let old = { name: "", binned: true };
  await change(
    { kind: "working", title: t("Starting {name} over…", { name }), picture },
    async () => {
      const over = await startFigureOver(figure.path, slot, offer);
      old = over.old;
      return { names: over.names ?? (await portalFigures()), slot, path: over.path };
    },
    (names) => {
      if (!old.binned) return { kind: "hint", title: t("The new {name} is ready", { name }), detail: t("The old one couldn't go to the Recycle Bin, so it is still in Saved as {file}.", { file: old.name }), picture };
      // Windows deletes for good where the Recycle Bin is off, and doesn't say so.
      const where = t("The old one is in the Recycle Bin. If yours is off, there is a copy in your figures folder, under Backups, called {file}.", { file: old.name });
      if (!names[slot]) return { kind: "hint", title: t("{name} starts over, but isn't on the portal", { name }), detail: `${t("Put it on from Saved.")} ${where}`, picture };
      return { kind: "hint", title: t("{name} starts over", { name }), detail: where, picture };
    }
  );
}

async function more() {
  settle();
  const entry = moreEntry();
  if (!entry) return;
  if (typing) stopTyping();
  const things = thingsToDo(entry);
  if (things.length === 0) return notify({ kind: "info", title: t("Nothing more to do with {name}", { name: entry.name }) });
  const picked = await ask(entry.name, null, things.map(([words]) => words), t("Choose"));
  if (picked !== null) await things[picked][1]();
}

async function ownFigures(): Promise<Figure[]> {
  return (await listFigures(true)).map(withKaos);
}

/// Lists the villains again. A game mode's own traps, and the villains in
/// them, are there only while it is on, and Dolphin lets a trap's file be
/// read only once the trap is off, with the villain caught in it.
async function readVillains() {
  const [found, ofMode] = await Promise.all([listVillains().catch(() => villainList), ownModeTraps()]);
  modeTraps = ofMode;
  setVillains(found);
  const caught = villainList.filter((villain) => villain.caught).map((villain) => villain.id);
  for (const id of caught) if (caughtBefore && !caughtBefore.has(id)) caughtNew.add(id);
  if (caughtBefore) caughtBefore = new Set(caught);
  buildTabs();
  render();
}

/// Lists the saved figures again after one of them changed.
async function readSaved() {
  [mine, lately] = await Promise.all([ownFigures().catch(() => mine), lastFigure().catch(() => lately)]);
  buildTabs();
  render();
}

/// One figure, or a swapper's two under the swapper's name.
async function favourite(figures: Figure[], on: boolean, name = figures[0].name) {
  try {
    for (const figure of figures) await favouriteFigure(figure.path, on);
    await readSaved();
    notify({
      kind: "done",
      title: on ? t("{name} is first among your saved figures now", { name }) : t("{name} is in its usual place again", { name }),
      picture: figures.map((figure) => pictureOf(figure.id, figure.variant)),
    });
  } catch (err) {
    // The first half may have been saved before the second failed.
    if (figures.length > 1) await readSaved();
    notify(problem(err, t("Couldn't save that. Try again.")));
  }
}

function favouriteSwapper(entry: Entry) {
  return favourite(goesOn(entry), !isFavourite(entry), entry.name);
}

/// F stars the selected tile's figure, or takes the star away.
async function turnFavourite() {
  settle();
  const entry = moreEntry();
  if (!entry || entry.pair) return;
  if (entry.swap && goesOn(entry).length === 2) return favouriteSwapper(entry);
  const figure = entry.swap ? null : (entry.figure ?? (await whichOf(entry, filesOf(entry))));
  if (figure) return favourite([figure], !figure.favourite);
  notify({ kind: "info", title: t("{name} isn't saved yet", { name: entry.name }), detail: t("Put it on the portal once, and it can be a favourite.") });
}

/// Says a saved figure has to come off the portal first, when it is on:
/// the emulator has its file open.
function isBusy(figure: Figure, then: string): boolean {
  const on = isSavedOn(figure);
  if (on) notify({ kind: "info", title: t("Take {name} off the portal first", { name: figure.name }), detail: then });
  return on;
}

function rename(figure: Figure) {
  if (isBusy(figure, t("Then it can be renamed."))) return;
  startRename(
    figure,
    "figure",
    async (path) => {
      await readSaved();
      const { name } = mine.find((each) => each.path === path) ?? figure;
      const again = tabs[tab]?.entries.findIndex((entry) => entry.figure?.path === path) ?? -1;
      if (zone === "grid" && again >= 0) at = again;
      render();
      notify({ kind: "done", title: t("Renamed to {name}", { name }) });
    },
    renameFigure,
  );
}

async function forget({ swap }: Entry) {
  try {
    for (const pair of pairs) {
      const { top, bottom } = halvesOf(pair);
      if (top === swap!.top && bottom === swap!.bottom) await forgetPair(pair);
    }
    pairs = await swapperPairs();
    buildTabs();
    render();
    notify({ kind: "done", title: t("That pair is gone from Saved"), detail: t("The figures stay.") });
  } catch (err) {
    notify(problem(err, t("Couldn't save that. Try again.")));
  }
}

/// Lists the copies Omoio kept of a saved figure, to put one back when the
/// figure has lost what it earned.
async function earlierCopies(figure: Figure) {
  if (isBusy(figure, t("Then an earlier copy can be put back."))) return;
  const { name, path } = figure;
  try {
    const copies = await figureCopies(path);
    if (copies.length === 0) {
      return notify({ kind: "info", title: t("No earlier copies of {name}", { name }), detail: t("Omoio keeps one before you change it, and each time a changed figure goes on the portal.") });
    }
    const copy = await chooseCopy(name, copies);
    if (copy) await putBack(name, path, copy.path);
  } catch (err) {
    notify(problem(err, t("Couldn't find that figure's copies.")));
  }
}

async function putBack(name: string, path: string, copy: string) {
  try {
    await restoreFigure(path, copy);
    notify({ kind: "done", title: t("The earlier copy of {name} is back", { name }), detail: t("Put it on the portal to use it.") });
    // A trap's earlier copy can hold another villain.
    const [files, found] = await Promise.all([ownFigures(), listVillains()]);
    mine = files;
    setVillains(found);
    buildTabs();
    render();
  } catch (err) {
    notify(problem(err, t("Couldn't put that copy back.")));
  }
}

// ---- the game modes ----

function showModes() {
  buildTabs();
  tab = tabs.findIndex((each) => each.modes);
  zone = "grid";
  render();
}

/// Where the menu opens with no mode on.
function showOwn() {
  buildTabs();
  tab = firstTab();
  at = 0;
  zone = "grid";
  render();
}

/// Whether a Skylander that plays is in `slot`, and not one that follows.
function playsIn(slot: number): boolean {
  const kind = offers.find((offer) => offer.name === onPortal[slot])?.class ?? null;
  return (holds(slot, "character") || holds(slot, "crystal")) && !follows(kind);
}

/// Takes the Skylanders off, or everything, for a run to start with nothing
/// but its own.
async function clearPortal(everything: boolean): Promise<boolean> {
  for (const { slot, name } of filled()) {
    // A swapper's other half has come off with the first.
    // A friend's own stay: a run decides only who the player plays with.
    if (onPortal[slot] !== name || guests.has(slot) || !(everything || playsIn(slot))) continue;
    if (!(await takeOffSlot(slot, name))) return false;
  }
  return true;
}

/// Puts the player's own figures of a run's Skylander on, those `picked`,
/// otherwise whichever version of it they have, or has the plain one made as
/// from any other tab. Gives the slots they are in.
async function putSaved(one: RunMember, picked: Pick[]): Promise<number[] | null> {
  if (!(await portalKnown())) return null;
  const slots: number[] = [];
  for (const ids of one.bottom === null ? [one.versions] : [[one.id], [one.bottom]]) {
    const picks = ids.map(pickFor);
    const pick = picked.find((each) => ids.includes(each.id)) ?? picks.find((each) => each?.figure) ?? picks.find(Boolean);
    if (!pick) {
      notify({ kind: "problem", title: t("{name} can't be made in this game", { name: one.name }) });
      return null;
    }
    const there = slotWith(pick.id);
    const slot = there >= 0 ? there : freeSlot();
    if (there < 0 && !(await putOn(pick.name, pick.figure, pick.offer))) return null;
    slots.push(slot);
  }
  return slots;
}

modes.borrow({
  draw() {
    buildTabs();
    render();
  },
  names: () => onPortal,
  change: (saying, job, said) => change(saying, job, said),
  takeOffSlot,
  plays: playsIn,
  skylanders: () => playing().filter(({ slots }) => !slots.some((slot) => guests.has(slot))),
  friendOn: () => guests.size > 0,
  clearPortal,
  async read() {
    const names = await inTurn(portalFigures).catch(() => null);
    if (names) readPortal(names);
  },
  portalKnown,
  putSaved,
  characterOf,
  tellJoining,
  emblem,
  drawing: (element) => drawing(element, null),
  classCorner,
  className: (kind) => CLASSES[kind].words,
  elementOf: (id) => offers.find((offer) => offer.id === id)?.element ?? null,
  up() {
    upToRow(chip);
    render();
  },
  show() {
    showModes();
    void readVillains();
  },
  showOwn() {
    showOwn();
    void readVillains();
  },
  close: () => void closePortalMenu(),
});

drive({
  press,
  render,
  shown: () => shown,
  tick(now, time) {
    if (holding) {
      const still = holding.by === "pad" ? now.has("North") : keyHeld;
      if (!still) stopHold();
      else if (time - holding.since >= HOLD_TO_DELETE) void finishHold();
      else drawHold();
    }
  },
  hold() {
    if (!questionUp() && !renaming() && !modes.page && deletable(tabs[tab]?.entries[at])) startHold("key");
  },
});

/// Shown again: what is already held down, such as the button that opened
/// the menu, is not taken as a press, and a change still under way says so.
async function show() {
  closeAsk();
  stopRename();
  notify(working);
  try {
    openedBy(await portalMenuFamily());
    await readButtons();
    // Nothing is asked of the portal over a game the menu isn't offered in.
    unavailable = await portalMenuNote().catch(() => null);
    if (unavailable) {
      await skipHeld();
      shown = true;
      ready = true;
      render();
      return;
    }
    game = await portalGame().catch(() => null);
    const playing = await playingGame().catch(() => null);
    const console = playing?.console;
    onWii = console === "wii";
    racing = game === "superchargers" && onWii;
    onWiiU = console === "wiiu";
    if (playing && onWiiU) joinButton = await playersButton(playing.title_id, 2, "East");
    const wasOn = modes.running();
    await modes.load();
    made = await portalMadeFigures().catch(() => null);
    await readFigureChoices();
    await skipHeld();
    zone = "grid";
    shown = true;
    // Read again each time, since pictures can be got while the game runs.
    broken.clear();
    const found = await readPictures();
    pictures = found && {
      folder: found.folder,
      names: new Set(found.names),
      firstOf: firstPictures(found.names),
      elsewhere: found.elsewhere,
      firstElsewhere: firstPictures(Object.keys(found.elsewhere)),
    };
    if (modes.running()) showModes();
    // Left from the game's page meanwhile.
    else if (wasOn) showOwn();
    await refresh();
    await loadOffers();
    await modes.opened();
    const late = await latePadNote().catch(() => null);
    if (late) notify({ kind: "info", title: late, detail: t("Choose who plays on it in Settings, under Controllers.") });
  } finally {
    // Filled once, the menu draws itself from then on, a problem or not.
    if (!ready) {
      ready = true;
      render();
    }
  }
}

/// A friend put one of theirs on or took it off while the menu is open.
void onPortalGuests(async () => {
  if (!shown || unavailable) return;
  await readGuests();
  const names = await inTurn(portalFigures).catch(() => null);
  if (names) readPortal(names);
  render();
});

followFriends(render);
void onPortalMenu((state) => {
  if (state.open) void lookForFriends(render);
  openedBy(state.family);
  if (state.open) void show();
  else {
    shown = false;
    holding = null;
    closeAsk();
    stopRename();
    modes.closed();
    if (searching) closeSearch();
  }
});
void lookForFriends(render);
void show();
