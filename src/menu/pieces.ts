/// The parts a figure is drawn from: its picture, marks, lines and notes.

import {
  type BattleClass,
  type Figure,
  type FigureClass,
  type FigureElement,
  type FigureKind,
  type Movement,
  type SkylandersGame,
  type Terrain,
} from "../api";
import { icon, lines } from "../components/icons";
import { list, t } from "../language";
import { lockBadge } from "../modes/host";
import * as modes from "../modes/modes";
import { chip, game, offers, pickedTop, pictures, racing, villainList, zone } from "../portal";
import { figureLayers, image, node, svg } from "./dom";
import { ELEMENT_NAMES } from "./elements";
import { BADGES, BATTLE_CLASSES, CASINGS, CLASSES, EDITIONS, KIND_NAMES, MARKS, MOVEMENT_NAMES, TERRAIN_NAMES, type Entry } from "./figureWords";
import {
  baseName,
  battleOf,
  casingOf,
  classCorner,
  classMark,
  classOf,
  fileOf,
  isOn,
  mixedName,
  nameOfId,
  partnerOf,
  placed,
  savedFor,
  terrainOf,
} from "./onPortal";
import { editionOf, variantOf } from "./rows";

/// A figure's picture, or its plain version's when its variant has none of
/// its own, or failing that any version's: Trap Team names its pictures by
/// the game's own variants, which Cemu's list doesn't give its Trap Masters.
/// One this game has no picture of, such as an item of a later game, gets
/// another game's the same way. `null` when Omoio has none. A Creation Crystal's variant is
/// its casing, so another variant's picture would show the wrong one.
export function pictureOf(id: number | null | undefined, variant: number | null | undefined): string | null {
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
export function firstPictures(names: string[]): Map<number, string> {
  const first = new Map<number, string>();
  for (const name of [...names].sort()) {
    const match = /^(\d+)-[0-9a-f]{4}$/.exec(name);
    if (match && !first.has(Number(match[1]))) first.set(Number(match[1]), name);
  }
  return first;
}

export function drawing(element: FigureElement | null, kind: FigureKind | null): string {
  const shape = element ?? (kind && kind in MARKS ? kind : "figure");
  return `<svg viewBox="0 0 24 24" aria-hidden="true">${MARKS[shape]}</svg>`;
}

/// The colour a figure is shown in: its element's, or its kind's icon's. A
/// trophy has the colour of the races it is for, and the Kaos Trophy Kaos's.
export function tintOf(element: FigureElement | null, kind: FigureKind | null, terrain: Terrain | null = null): string {
  if (!element && kind === "trophy") return `tint-${terrain ?? "kaos"}`;
  return `tint-${element ?? (kind === "item" || kind === "adventure" ? kind : "none")}`;
}

/// A terrain's icon, in the terrain's colour.
function terrainMark(terrain: Terrain): string {
  return `<svg class="portal-terrain-mark tint-${terrain}" viewBox="0 0 24 24" aria-hidden="true">${MARKS[terrain]}</svg>`;
}

/// A terrain's own symbol from the game when Omoio has read it, an
/// icon when not.
export function terrainShape(into: HTMLElement, terrain: Terrain) {
  const source = fileOf(`terrain-${terrain}`);
  if (source) into.appendChild(painted(source, `tint-${terrain}`));
  else into.insertAdjacentHTML("beforeend", terrainMark(terrain));
}

/// A terrain with its name, in its colour: "Land".
export function terrainPart(terrain: Terrain, words = TERRAIN_NAMES.get(terrain) ?? ""): HTMLElement {
  const part = node("span", `portal-terrain tint-${terrain}`);
  terrainShape(part, terrain);
  part.append(words);
  return part;
}

/// A vehicle's driver in the bottom corner of its picture, as a villain's
/// tile has its trap: the driver's own picture when Omoio has it, otherwise
/// a figure in the driver's colour. The element's own shape would repeat
/// the vehicle's, which nearly every driver shares.
export function cornerFace(id: number, className: string): HTMLElement {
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
export function symbol(element: FigureElement | null): HTMLElement | null {
  const source = element && fileOf(`element-${element}`);
  return source ? painted(source, `tint-${element}`) : null;
}

/// An element's shape: the game's own symbol when Omoio has it, an icon
/// when not. A figure with no element gets its kind's.
export function emblem(into: HTMLElement, element: FigureElement | null, kind: FigureKind | null) {
  const shape = symbol(element);
  if (shape) into.appendChild(shape);
  else into.insertAdjacentHTML("beforeend", drawing(element, kind));
}

export function mark(element: FigureElement | null, kind: FigureKind | null, source: string | null): HTMLElement {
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
export function artless(into: HTMLElement, entry: Entry) {
  if (entry.kind === "crystal") into.insertAdjacentHTML("beforeend", svg(MARKS.crystal));
  else emblem(into, entry.element, entry.kind);
}

/// The picture spot at the top of a tile, with its corner badge: the
/// figure's own picture from the game when Omoio has it, its element's
/// icon when not. A swapper is its bottom with a top laid over it: its
/// own, or while a top is picked, that one, so each bottom shows the mix.
export function picture(entry: Entry, badge: keyof typeof BADGES | null): HTMLElement {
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
export function goesOn(entry: Entry): Figure[] {
  const figures = entry.swap ? [savedFor(entry.swap.top), savedFor(entry.swap.bottom)] : [entry.figure];
  return figures.filter((figure) => figure !== undefined);
}

/// A swapper is one when both its halves are.
export function isFavourite(entry: Entry): boolean {
  const figures = goesOn(entry);
  return figures.length === (entry.swap ? 2 : 1) && figures.every((figure) => figure.favourite);
}

export function starMark(): HTMLElement {
  const star = node("span", "portal-star");
  star.innerHTML = svg(lines("star"));
  star.setAttribute("role", "img");
  star.setAttribute("aria-label", t("Favourite"));
  return star;
}

export function movesOf(entry: Entry): Movement | null | undefined {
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
export function drivesLine(entry: Entry): HTMLElement | null {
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
export function mixLine({ swap, pair }: Entry): HTMLElement | null {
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
export function battlePart(battle: BattleClass): HTMLElement {
  const part = node("span", "portal-battle");
  part.append(battleMark(battle), BATTLE_CLASSES[battle].words);
  return part;
}

/// A Sensei's battle class under its element, the way a SuperCharger's tile
/// says what it drives.
export function battleLine(entry: Entry): HTMLElement | null {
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
export function notes(entry: Entry): string[] {
  const lines = [...((game && NOTES[game]?.(entry)) || [])];
  const edition = editionOf(entry);
  if (edition && EDITIONS[edition].line) lines.push(EDITIONS[edition].line);
  if ((entry.offer ?? entry.swap?.top)?.same_look) lines.push(t("Looks like the ordinary one in the game"));
  return lines;
}

/// The state of a tile's figure, as its corner shows it.
export function badgeOf(entry: Entry): keyof typeof BADGES | null {
  if (entry.swap && pickedTop?.name === entry.name) return "picked";
  if (isOn(entry)) return "on";
  return entry.offer && entry.figure ? "saved" : null;
}

/// The line over the buttons that says what is picked, so the tiles can keep
/// to a picture and a name: its name, element and kind, what else there is to
/// know of it, and whether it is on the portal.
export function renderPicked(entry: Entry): HTMLElement {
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

/// What stands under a figure's picture: its element's symbol, its name and
/// a favourite's star. The place is the same height whatever the name, so
/// the rows are even.
export function nameUnder(entry: Entry): HTMLElement {
  const name = node("span", `portal-name ${tintOf(entry.element, entry.kind, terrainOf(entry))}`);
  if (entry.element || (entry.kind && entry.kind in MARKS)) emblem(name, entry.element, entry.kind);
  name.append(entry.name);
  if (isFavourite(entry)) name.appendChild(starMark());
  const place = node("span", "portal-under");
  place.appendChild(name);
  return place;
}

/// Whether a tile's figure only follows a Skylander, as a Sidekick does in
/// the games before Trap Team, where it counts as nobody.
export function follows(kind: FigureClass | null): boolean {
  return kind === "mini" && (game === "spyro" || game === "giants" || game === "swapforce");
}

export function lockedOut(entry: Entry): boolean {
  const half = pickedTop ? entry.swap?.bottom : entry.swap?.top;
  const id = half?.id ?? entry.offer?.id ?? entry.figure?.id;
  return id != null && modes.locked(id, entry.kind, follows(classOf(entry)));
}

/// Marks a tile whose Skylander isn't in the run that is on. It can still
/// go on, as a guest.
export function lock(tile: HTMLElement, entry: Entry) {
  if (!lockedOut(entry)) return;
  tile.classList.add("locked");
  // A tile's own label is said in place of what is on its picture.
  tile.setAttribute("aria-label", `${tile.getAttribute("aria-label")}, ${t("Not in this game mode")}`);
  tile.firstElementChild!.appendChild(lockBadge());
}

/// A villain's name of three words kept to two lines, however narrow its
/// column, so the rows line up across the tray: the shorter two stay together.
export function inTwoLines(name: string): string {
  const words = name.split(" ");
  if (words.length !== 3) return name;
  const [first, middle, last] = words;
  return first.length <= last.length ? `${first}\u00a0${middle} ${last}` : `${first} ${middle}\u00a0${last}`;
}

/// A villain not caught yet: the shape the villains go by, empty.
export const SLOT = icon("hexagon", "portal-slot");

/// An element's name, its shape in front, in its colour.
export function elementPart(element: FigureElement, words = ELEMENT_NAMES.get(element) ?? ""): HTMLElement {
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
export function casingWords(entry: Entry): string {
  const casing = casingOf(entry);
  const words = casing ? CASINGS[casing] : t("Crystal");
  return legendary(entry) ? t("Legendary {casing}", { casing: words }) : words;
}
