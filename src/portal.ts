import "./styles/tokens.css";
import "./styles/elements.css";
import "./styles/portal.css";
import "./styles/modes.css";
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
  onPortalGuests,
  onPortalMenu,
  playingGame,
  portalClear,
  portalCreate,
  portalFigures,
  portalGame,
  portalGuests,
  portalLoad,
  portalLoadHalves,
  portalMadeFigures,
  portalMake,
  portalMenuFamily,
  portalMenuNote,
  refreshCommunity,
  renameFigure,
  restoreFigure,
  runTraps,
  startFigureOver,
  swapperPairs,
  villains as listVillains,
  type Figure,
  type FigureElement,
  type FigureKind,
  type LastFigure,
  type MadeFigures,
  type Offer,
  type RunMember,
  type SkylandersGame,
  type SwapperPair,
  type Villain,
} from "./api";
import { soldIn } from "./availableTrap";
import { couldChange, couldMakeWay, pairHalves, type Half } from "./halves";
import { list, parts, plural, t } from "./language";
import { ask, asking as questionUp, attachAsk, closeAsk, pressAsk } from "./menu/ask";
import { patchWords, renderCrystals } from "./menu/crystals";
import { band, renderSenseis } from "./menu/dojo";
import { image, node, svg } from "./menu/dom";
import { chooseCopy } from "./menu/earlier";
import { ELEMENT_NAMES, ELEMENTS, withKaos } from "./menu/elements";
import {
  BADGES,
  CLASSES,
  EDITION_ORDER,
  KIND_NAMES,
  KINDS,
  MARKS,
  MOVEMENT_NAMES,
  SEARCH,
  TAB_BADGES,
  TERRAIN_NAMES,
  TERRAIN_VEHICLES,
  TERRAINS,
  type Entry,
  type Tab,
} from "./menu/figureWords";
import { endRows, fitRows, showPickedTab, trimTabs, wholePieces, wholeRows } from "./menu/fit";
import { renderGarage } from "./menu/garage";
import {
  bumper,
  drive,
  hintRow,
  HOLD,
  keyHeld,
  MOVES,
  named,
  openedBy,
  opener,
  readButtons,
  skipHeld,
  VIEW,
  type Hint,
  type Move,
} from "./menu/input";
import { followFriends, inviteHint, lookForFriends, openInvite } from "./menu/invite";
import { notice, notify, problem, type Notice } from "./menu/notices";
import {
  baseName,
  calledIn,
  characterIn,
  characterOf,
  classCorner,
  classOf,
  driverOn,
  fileOf,
  filled,
  gameOf,
  halvesOf,
  holds,
  isOn,
  keyOf,
  mixedName,
  offerOf,
  partnerOf,
  placed,
  rank,
  refused,
  savedFor,
  signed,
  slotOf,
  slotOfFile,
  slotWith,
  superCharged,
  terrainOf,
  turnedAway,
  vehiclesOn,
} from "./menu/onPortal";
import { noSpecialEditions, ownFiguresOnly, ownFiguresRow, readFigureChoices, specialEditionsRow } from "./menu/ownFigures";
import { getPicturesLine, onPicturesLine, pressPicturesLine, readPictures, toPicturesLine } from "./menu/pictures";
import {
  badgeOf,
  battleLine,
  drawing,
  drivesLine,
  emblem,
  firstPictures,
  follows,
  goesOn,
  isFavourite,
  lock,
  lockedOut,
  mark,
  mixLine,
  movesOf,
  nameUnder,
  notes,
  picture,
  pictureOf,
  renderPicked,
  symbol,
  terrainPart,
  tintOf,
} from "./menu/pieces";
import { attachRename, pressRename, renaming, startRename, stopRename } from "./menu/rename";
import {
  battleRank,
  count,
  crystalRows,
  editionOf,
  garage,
  garageColumns,
  onTiles,
  rowLength,
  senseiColumns,
  trayColumns,
  trayOrder,
  upFrom,
  variantOf,
  wordsOf,
} from "./menu/rows";
import { matches } from "./menu/search";
import { columns, mostColumns } from "./menu/text";
import { act, acting, inTurn } from "./menu/turns";
import { openView, VIEW_WORDS, type ViewRow } from "./menu/view";
import {
  cardHead,
  catchWith,
  elementWords,
  heldIn,
  planKey,
  renderTray,
  runTrap,
  trapFigure,
  trapIn,
  trapName,
  trapOn,
  trapPlan,
  trapSlot,
  villainPicture,
  type TrapPlan,
} from "./menu/villainTray";
import { type Pick } from "./modes/host";
import * as modes from "./modes/modes";
import { GAME_NAMES } from "./modes/names";
import { byGame, FIRST_GAME, isBefore, isOf } from "./ofGame";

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

export const root = document.getElementById("portal")!;

/// The game running, which decides the order of the tabs.
export let game: SkylandersGame | null = null;
/// Whether the game is SuperChargers Racing, the game SuperChargers is on
/// the Wii.
export let racing = false;
let onWiiU = false;
export let onWii = false;
/// Whether the player was told how player 2 joins Trap Team, once until the
/// menu opens over an empty portal.
let toldJoining = false;
let shown = false;
export let asking = false;
export let onPortal: string[] = [];
/// The file Omoio put in each slot, with the name the portal gave it then.
/// A figure on the portal is known by its file: two files can carry one
/// name, and the emulator names a file the user brought by its character.
export let slotFiles: ({ path: string; name: string } | null)[] = [];
/// A friend's figures on the portal, by slot, for their pictures. Omoio
/// calls them by the friend's name too, "Mia's Spyro", so none of them is
/// taken for a figure of the player's own, and only the row takes them off.
export let guests = new Map<number, { id: number; variant: number }>();
export let mine: Figure[] = [];
/// The files of the swapper halves put on as one, the newest pair first.
let mates: string[][] = [];
/// The swappers the user has put together of two, the last one first.
let pairs: SwapperPair[] = [];
/// The Skylanders to offer to bring back, the best first: each by its file
/// or a swapper's two, with the files that were on beside it.
let lately: LastFigure[] = [];
export let offers: Offer[] = [];
/// Trap Team's villains, which the user has caught and which trap holds each.
export let villainList: Villain[] = [];
/// The traps of the game mode that is on, while it brings its own. `null`
/// when they couldn't be read.
export let modeTraps: Figure[] | null = [];
/// The villains caught when the menu was last open, so one caught since
/// stands out once. `null` until the menu has been open.
let caughtBefore: Set<number> | null = null;
export let caughtNew = new Set<number>();
export let tabs: Tab[] = [];
export let tab = 0;
/// The selection: a tile in the grid, or a figure in the row of those on
/// the portal.
export let zone: "grid" | "portal" = "grid";
export let at = 0;
export let chip = 0;
/// Whether the menu has been filled once. Until then the page keeps the
/// "Loading the portal" it was written with.
let ready = false;
/// Over a Skylanders game the menu isn't offered in, the line the game's
/// page says it with, shown in place of the menu (portal_menu::note in
/// src-tauri/src/portal_menu.rs). `null` where the menu works.
let unavailable: string | null = null;
/// The top half picked for a swapper, while waiting for its bottom.
export let pickedTop: { name: string; top: Offer } | null = null;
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
export let made: MadeFigures | null = null;
/// Whether Cemu's packs are being downloaded from the menu, which East
/// stops.
let gettingPacks = false;
/// The figures' pictures Omoio has read out of this game, by name, for each
/// figure id the picture of its lowest variant, and those this game lacks
/// that another of the user's games had.
export let pictures: {
  folder: string;
  names: Set<string>;
  firstOf: Map<number, string>;
  elsewhere: Record<string, string>;
  firstElsewhere: Map<number, string>;
} | null = null;
/// Pictures that wouldn't load. Omoio's own drawings stand in for them until
/// the menu opens again.
export const broken = new Set<string>();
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

/// Takes in the portal as just read. A slot that has emptied, or holds
/// another figure than the one Omoio put there, no longer holds that file.
function readPortal(names: string[]) {
  onPortal = names;
  for (const slot of guests.keys()) if (!names[slot]) guests.delete(slot);
  slotFiles = names.map((name, slot) => (name && slotFiles[slot]?.name === name ? slotFiles[slot] : null));
}

async function readGuests() {
  guests = new Map((await portalGuests().catch(() => [])).map(({ slot, ...figure }) => [slot, figure]));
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

/// Moves the selection up from the grid's `column` to the portal row, onto
/// a figure rather than the one to bring back where there is one.
export function upToRow(column: number) {
  if (rowLength() === 0) return;
  zone = "portal";
  chip = Math.max(0, Math.min(column, placed().length - 1));
}

/// Keeps the selection on something that is there. An empty portal row
/// hands it back to the grid.
function settle() {
  at = Math.max(0, Math.min(at, count() - 1));
  const on = rowLength();
  if (on === 0) zone = "grid";
  chip = Math.max(0, Math.min(chip, on - 1));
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

/// A click on a tile does what the bottom face button does, and a right
/// click lists the rest.
export function pressed(tile: HTMLElement, index: number) {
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

/// Which trap it is before anything happens, what comes off for it, and the
/// button that puts it on.
export function renderPlan(villain: Villain, plan: TrapPlan): HTMLElement[] {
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

/// The vehicle picked in the garage: its picture, where it goes, its
/// element, the SuperCharger it was made for, and whether its figure is
/// saved and on the portal. A button puts it on with its SuperCharger, for
/// the mouse; the pad has the top face button for that.
export function renderVehicle(entry: Entry | undefined): HTMLElement {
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
export function pairsUp(): boolean {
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
export function pictureNamed(name: string): (string | null)[] {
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
    detail: t("For player 2? Take this Skylander off. They press B, Circle on PlayStation or E on the keyboard, when the game shows Join. Then put it on again."),
  });
  return true;
}

// ---- the last Skylander again ----

/// The Skylander that was on the portal last, or a swapper's halves: the
/// first of `lately` that this game reads and that isn't on. A run decides
/// who plays, so none while one is on.
export function toBringBack(): Figure[] | null {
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
export function playing(): { slots: number[]; name: string }[] {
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
    const console = (await playingGame().catch(() => null))?.console;
    onWii = console === "wii";
    racing = game === "superchargers" && onWii;
    onWiiU = console === "wiiu";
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
