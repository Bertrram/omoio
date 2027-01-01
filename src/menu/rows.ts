/// How each tab lays its figures out in rows and columns.

import { type BattleClass, type Edition, type FigureElement, type Terrain, type Villain } from "../api";
import { t } from "../language";
import { tab, tabs, toBringBack, upToRow, villainList, zone } from "../portal";
import { ELEMENT_NAMES, ELEMENTS } from "./elements";
import {
  BATTLE_CLASSES,
  BATTLE_ORDER,
  CLASSES,
  EDITIONS,
  KIND_NAMES,
  MOVEMENT_NAMES,
  SHELF,
  TERRAIN_NAMES,
  TERRAINS,
  TRAY,
  type Entry,
  type Tab,
} from "./figureWords";
import { battleOf, classOf, placed, terrainOf } from "./onPortal";
import { onPicturesLine, toPicturesLine } from "./pictures";

export function editionOf(entry: Entry): Edition | null {
  return (entry.offer ?? entry.swap?.top)?.edition ?? null;
}

/// The words a figure is found by beside its name: what its tile says of
/// it, and the occasion of a special edition.
export function wordsOf(entry: Entry): (string | null | undefined)[] {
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
export function garage(vehicles: Entry[]): Tab {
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

export function variantOf(entry: Entry): number {
  return entry.offer?.variant ?? entry.figure?.variant ?? 0;
}

/// The garage's columns, one to each terrain in the game's order, keeping
/// the order the vehicles come in. A vehicle Omoio has no terrain for gets
/// a column of its own rather than going missing.
export function garageColumns(entries: Entry[]): { terrain: Terrain | null; label: string; entries: Entry[] }[] {
  const columns = [...TERRAINS, [null, t("Other")] as const].map(([terrain, label]) => ({
    terrain,
    label,
    entries: entries.filter((entry) => terrainOf(entry) === terrain),
  }));
  return columns.filter((column) => column.entries.length > 0);
}

/// Where a Sensei's class comes in the game's order, one without a class
/// last.
export function battleRank(entry: Entry): number {
  const battle = battleOf(entry);
  return battle ? BATTLE_ORDER.indexOf(battle) : BATTLE_ORDER.length;
}

/// The Imaginators tab's rows, as moving through it counts them: the saved
/// crystals `SHELF` to a row, then a row of blank ones to each element, in
/// the order the tab lists them.
export function crystalRows(entries: Entry[]): { element: FigureElement | null; entries: Entry[] }[] {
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
export function senseiColumns(entries: Entry[]): { battle: BattleClass | null; entries: Entry[] }[] {
  const columns: { battle: BattleClass | null; entries: Entry[] }[] = BATTLE_ORDER.map((battle) => ({
    battle,
    entries: entries.filter((each) => battleOf(each) === battle),
  }));
  columns.push({ battle: null, entries: entries.filter((each) => !battleOf(each)) });
  return columns.filter((column) => column.entries.length > 0);
}

/// The tray's columns with the villains in each, in the game's order.
export function trayColumns(): { element: FigureElement | null; label: string; villains: Villain[] }[] {
  return TRAY.map(([element, label]) => ({ element, label, villains: ofElement(element) }));
}

/// An element's villains, without the traps the game has moved one out of.
export function ofElement(element: FigureElement | null): Villain[] {
  return villainList.filter((villain) => villain.element === element && !villain.trap?.older);
}

/// Every villain in the tray, column by column: what the selection counts in.
export function trayOrder(): Villain[] {
  return trayColumns().flatMap((column) => column.villains);
}

/// How many things the selection can be on in the open tab.
export function count(): number {
  const current = tabs[tab];
  return current?.tray ? trayOrder().length : (current?.entries.length ?? 0);
}

/// How many things the selection can be on in the portal row: the figures
/// on it, and the one to bring back.
export function rowLength(): number {
  return placed().length + Number(toBringBack() !== null);
}

/// The same through the button that gets the pictures, where there is one.
export function upFrom(column: number) {
  if (!toPicturesLine()) upToRow(column);
}

/// Whether the selection is on what the open tab lists.
export function onTiles(): boolean {
  return zone === "grid" && !onPicturesLine();
}
