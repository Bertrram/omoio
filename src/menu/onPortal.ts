/// What is on the portal, and which figure an entry stands for.

import { convertFileSrc } from "@tauri-apps/api/core";
import {
  type BattleClass,
  type Casing,
  type Character,
  type Figure,
  type FigureClass,
  type FigureKind,
  type Offer,
  type SkylandersGame,
  type SwapperPair,
  type Terrain,
} from "../api";
import { type Pick } from "../modes/host";
import * as modes from "../modes/modes";
import { gameOfAll } from "../ofGame";
import { broken, made, mine, offers, onPortal, pairsUp, pictures, playing, slotFiles } from "../portal";
import { image, node } from "./dom";
import { CLASSES, type Entry } from "./figureWords";

/// One of the pictures Omoio read out of the game, by name, when it has it,
/// or out of another of the user's games. `null` for one that wouldn't load.
export function fileOf(name: string): string | null {
  const file = pictures?.names.has(name) ? `${pictures.folder}\\${name}.png` : pictures?.elsewhere[name];
  const source = file && convertFileSrc(file);
  return source && !broken.has(source) ? source : null;
}

export function filled(): { name: string; slot: number }[] {
  return onPortal.map((name, slot) => ({ name, slot })).filter((figure) => figure.name);
}

/// The figures on the portal in the order the row shows them: by slot,
/// except that a SuperCharged vehicle sits right after its driver, so the
/// two show together.
export function placed(): { name: string; slot: number }[] {
  const on = filled();
  for (const pair of superCharged()) {
    const vehicle = on.findIndex((figure) => figure.slot === pair.vehicle);
    const [moved] = on.splice(vehicle, 1);
    on.splice(on.findIndex((figure) => figure.slot === pair.driver) + 1, 0, moved);
  }
  return on;
}

/// What the figure in `slot` is called: as its tile is, by the saved figure
/// Omoio put there, or else as the emulator names it. Two of one Skylander
/// have the same name there, whatever their files are called.
export function calledIn(slot: number): string {
  const path = slotFiles[slot]?.path;
  return mine.find((figure) => figure.path === path)?.name ?? onPortal[slot];
}

/// The slot Omoio put the file at `path` in, or -1.
export function slotOfFile(path: string | undefined): number {
  return path ? slotFiles.findIndex((file) => file?.path === path) : -1;
}

/// The name the portal shows for a tile's figure, which is the emulator's
/// name for the character rather than the file's.
export function portalName(entry: Entry): string {
  const madeAs = entry.figure && offerOf(entry.figure);
  return entry.offer?.name ?? madeAs?.name ?? entry.name;
}

/// A swapper half's character, without the "(Top)" or "(Bottom)" the
/// emulator's list adds.
export function baseName(name: string): string {
  return name.replace(/\s*\((Top|Bottom)\)\s*$/i, "").trim();
}

/// The halves a kept pair is made of here, by the same rule as `offerOf`.
export function halvesOf(pair: SwapperPair): { top?: Offer; bottom?: Offer } {
  const half = ([id, variant]: [number, number]) => {
    const same = offers.filter((offer) => offer.id === id);
    return same.find((offer) => offer.variant === variant) ?? same.find((offer) => offer.plain);
  };
  return { top: half(pair.top), bottom: half(pair.bottom) };
}

/// A swapper made of two Skylanders goes by the first word of its top and the
/// last of its bottom, "Blast Buckler", whatever edition each is
/// (`mixed_name` in src-tauri/src/core/roster.rs).
export function mixedName(top: Offer, bottom: Offer): string {
  const words = ({ id, name }: Offer) => baseName(nameOfId(id) ?? name).split(" ");
  return `${words(top)[0]} ${words(bottom).slice(-1)[0]}`;
}

/// The saved figure of a character. One emulator's list numbers a plain
/// figure otherwise than another's, so failing the same number, a plain
/// figure saved under the other one is it.
export function savedFor(offer: Offer): Figure | undefined {
  const same = mine.filter((figure) => figure.id === offer.id);
  return same.find((figure) => figure.variant === offer.variant) ?? (offer.plain ? same.find((figure) => figure.plain) : undefined);
}

/// The character a saved figure is, the same way.
export function offerOf(figure: Figure): Offer | undefined {
  const same = offers.filter((offer) => offer.id === figure.id);
  return same.find((offer) => offer.variant === figure.variant) ?? (figure.plain ? same.find((offer) => offer.plain) : undefined);
}

/// What a picked figure is made from, by the name the portal shows it under.
export function characterOf({ id, name, figure, offer }: Pick): Character {
  return offer ?? (figure && offerOf(figure)) ?? { name, id, variant: figure?.variant ?? 0 };
}

/// The slot holding what a tile stands for, or -1: its saved figure's file
/// when Omoio put that on, or a figure the portal names as it. A character
/// is on whichever file brought it; a saved file goes by its name only in a
/// slot whose file Omoio doesn't know.
export function slotOf(entry: Entry): number {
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

export function isOn(entry: Entry): boolean {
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
export function holds(slot: number, kind: FigureKind): boolean {
  const file = slotFiles[slot];
  const figure = file ? mine.find((each) => each.path === file.path) : undefined;
  if (figure?.kind) return figure.kind === kind;
  return offers.some((offer) => offer.kind === kind && offer.name === onPortal[slot]);
}

/// The character in `slot`, the same way: by its file when Omoio put it
/// there and knows it, otherwise by the name the portal gives it.
export function characterIn(slot: number): { id: number; kind: FigureKind; partner: number | null } | null {
  const file = slotFiles[slot];
  const figure = file ? mine.find((each) => each.path === file.path) : undefined;
  if (figure?.id != null && figure.kind) return { id: figure.id, kind: figure.kind, partner: figure.partner };
  const offer = offers.find((each) => each.name === onPortal[slot]);
  return offer ? { id: offer.id, kind: offer.kind, partner: offer.partner } : null;
}

/// The slot of a figure of the character `id`, whichever variant, or -1.
export function slotWith(id: number): number {
  return filled().find((figure) => characterIn(figure.slot)?.id === id)?.slot ?? -1;
}

export function vehiclesOn(): { name: string; slot: number }[] {
  return filled().filter((figure) => holds(figure.slot, "vehicle"));
}

/// Whether a Skylander is on the portal to drive a vehicle. Any of them can.
export function driverOn(): boolean {
  return filled().some((figure) => holds(figure.slot, "character"));
}

/// Each vehicle on the portal with its own SuperCharger on too, which the
/// game calls SuperCharged, by slot. None in a game that makes nothing of
/// the two together.
export function superCharged(): { driver: number; vehicle: number }[] {
  if (!pairsUp()) return [];
  return vehiclesOn().flatMap((vehicle) => {
    const partner = characterIn(vehicle.slot)?.partner;
    const driver = partner == null ? -1 : slotWith(partner);
    return driver >= 0 ? [{ driver, vehicle: vehicle.slot }] : [];
  });
}

export function terrainOf(entry: Entry): Terrain | null {
  return entry.offer?.terrain ?? entry.figure?.terrain ?? null;
}

export function partnerOf(entry: Entry): number | null {
  return entry.offer?.partner ?? entry.figure?.partner ?? null;
}

/// The emulator's name for a character, by id: its plain version's.
export function nameOfId(id: number): string | null {
  return offers.filter((offer) => offer.id === id).sort((a, b) => a.variant - b.variant)[0]?.name ?? null;
}

/// The marked kind a tile's figure is, if any.
export function classOf(entry: Entry): FigureClass | null {
  return entry.offer?.class ?? entry.figure?.class ?? null;
}

/// A kind's mark: the game's own badge when Omoio has read it out of the
/// game, an icon when not, or nothing.
export function classMark(kind: FigureClass): HTMLElement | null {
  const badge = fileOf(`class-${kind}`);
  if (badge) return image(badge);
  const shape = CLASSES[kind].shape;
  if (!shape) return null;
  const drawn = node("span", "portal-class-shape");
  drawn.innerHTML = `<svg viewBox="0 0 24 24" aria-hidden="true">${shape}</svg>`;
  return drawn;
}

/// A kind's mark for the corner of a picture.
export function classCorner(kind: FigureClass): HTMLElement | null {
  const mark = classMark(kind);
  if (!mark) return null;
  const corner = node("span", `portal-class-corner ${kind}`);
  corner.appendChild(mark);
  return corner;
}

/// Where a tile sorts among its element: Giants and Trap Masters first and
/// Minis last, as on the game's own checklist. SuperChargers come before
/// them all, as the Skylanders their game was made for.
export function rank(entry: Entry): number {
  const kind = classOf(entry);
  return kind ? CLASSES[kind].order : 1;
}

/// What a tile stands for, to find it again once the lists are made anew.
export function keyOf(entry: Entry | undefined): string | null {
  if (entry?.fresh && entry.offer) return `new-${entry.offer.id}-${entry.offer.variant}`;
  if (entry?.pair && entry.swap) return `pair-${[entry.swap.top, entry.swap.bottom].map((half) => `${half.id}-${half.variant}`).join("-")}`;
  if (entry?.swap) return `swapper-${entry.swap.top.id}-${entry.swap.top.variant}`;
  if (entry?.offer) return `${entry.offer.id}-${entry.offer.variant}`;
  return entry?.figure ? `file-${entry.figure.path}` : null;
}

/// A Sensei's battle class.
export function battleOf(entry: Entry | undefined): BattleClass | null {
  return entry?.offer?.battle_class ?? entry?.figure?.battle_class ?? null;
}

export function casingOf(entry: Entry | undefined): Casing | null {
  return entry?.offer?.casing ?? entry?.figure?.casing ?? null;
}

/// Whether a tile is one of Imaginators' own figures, a Sensei or a
/// Creation Crystal, which the game checks for a factory signature.
export function signed(entry: Entry): boolean {
  const kind = classOf(entry);
  return (entry.offer?.kind ?? entry.figure?.kind) === "crystal" || kind === "sensei" || kind === "villain_sensei";
}

/// Whether the game would turn away a Sensei or crystal made now, since
/// Cemu's Signature Patch isn't on in it.
export function refused(offer: Offer): boolean {
  const check = made?.check ?? "none";
  return signed({ name: offer.name, element: offer.element, kind: offer.kind, offer }) && check !== "none" && check !== "passed";
}

/// Whether putting a tile on makes such a one.
export function turnedAway(entry: Entry | undefined): boolean {
  return Boolean(entry?.offer && !entry.figure && refused(entry.offer));
}

/// The game a tile's figure was made for, `null` when Omoio doesn't know or
/// it goes on from game to game, as the minis, magic items and adventure
/// packs do: those are never put away as an earlier game's.
export function gameOf(entry: Entry): SkylandersGame | null {
  if (classOf(entry) === "mini" || entry.kind === "item" || entry.kind === "adventure") return null;
  return gameOfAll(entry.swap ? [entry.swap.top.game, entry.swap.bottom.game] : [(entry.offer ?? entry.figure)?.game]);
}
