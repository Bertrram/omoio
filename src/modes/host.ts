import { convertFileSrc } from "@tauri-apps/api/core";
import {
  runDo,
  runHere,
  runPictures,
  type Character,
  type Figure,
  type FigureClass,
  type FigureElement,
  type FigureKind,
  type Here,
  type Member,
  type Offer,
  type Run,
  type RunAction,
  type RunMember,
} from "../api";
import { lines } from "../components/icons";
import { image, node, shapeTo, svg } from "../menu/dom";
import { hintRow } from "../menu/input";
import type { Notice } from "../menu/notices";
import { ELEMENT_NAMES } from "../menu/elements";
import { t } from "../language";

/// What the game modes borrow from the portal menu they are part of
/// (src/portal.ts), and what their own pages share: the run that is on, its
/// Skylanders' pictures, and the page that is up over the menu.

/// A figure picked in the menu: the character, and its saved figure when
/// there is one, otherwise what the emulator makes it from.
export interface Pick {
  id: number;
  name: string;
  figure?: Figure;
  offer?: Offer;
}

export interface Host {
  /// Draws the menu again.
  draw(): void;
  /// What the portal holds, by slot. Empty before it has been read.
  names(): string[];
  change(saying: Notice, job: () => Promise<{ names: string[] }>, said: () => Notice): Promise<boolean>;
  takeOffSlot(slot: number, name: string): Promise<boolean>;
  /// Puts the player's own saved figures of a Skylander on, and gives the
  /// slots they went in: those `picked`, or the ones used last.
  putSaved(one: RunMember, picked: Pick[]): Promise<number[] | null>;
  /// What the emulator makes a picked figure from, by the name it shows.
  characterOf(pick: Pick): Character;
  /// Says how player 2 joins, when a Skylander just put on may be theirs.
  /// Whether it did.
  tellJoining(): boolean;
  /// Whether a slot holds a Skylander that plays, and not a trap, an item or
  /// a Sidekick that only follows.
  plays(slot: number): boolean;
  /// The player's own Skylanders on the portal that play, a swapper once.
  skylanders(): { slots: number[]; name: string }[];
  /// Whether a friend has one of their own on.
  friendOn(): boolean;
  /// Takes every Skylander off, or everything there is. `false` when one
  /// didn't come off.
  clearPortal(everything: boolean): Promise<boolean>;
  /// Reads what the portal holds if that isn't known yet. `false` when it
  /// can't be read, and the notice says so.
  portalKnown(): Promise<boolean>;
  /// Reads again what the portal holds.
  read(): Promise<void>;
  emblem(into: HTMLElement, element: FigureElement | null, kind: FigureKind | null): void;
  /// Omoio's own drawing of an element, as an SVG.
  drawing(element: FigureElement | null): string;
  /// The mark of a marked kind, such as Giant, for a picture's corner.
  classCorner(kind: FigureClass): HTMLElement | null;
  elementOf(id: number): FigureElement | null;
  /// Goes up to the row of figures on the portal.
  up(): void;
  /// Goes to the game modes' tab.
  show(): void;
  /// Goes to the player's own figures, as the menu opens with no mode on.
  showOwn(): void;
  close(): void;
}

export let host: Host;

export function borrow(from: Host) {
  host = from;
}

const NOTHING: Here = { run: null, slots: [], others: [], unread: 0, two: false };

export let here: Here = NOTHING;

/// Takes in what Omoio says of the runs, and gets the pictures it doesn't
/// have yet.
export function take(now: Here) {
  here = now;
  const run = now.run;
  if (run) void getFaces([...run.members, ...(run.pack?.cards ?? [])]);
}

export async function reload() {
  take(await runHere().catch(() => NOTHING));
}

/// Does `action` to the run that is on, and gives the run as it was before.
export async function does(action: RunAction): Promise<Run> {
  const before = here.run!;
  take(await runDo(before.id, action));
  return before;
}

/// The slots a figure of the run is in now. One that shows another name has
/// been changed since.
export function slotsOf(id: number): number[] {
  return here.slots.filter(([slot, held, name]) => held === id && name && host.names()[slot] === name).map(([slot]) => slot);
}

// ---- pictures ----

/// Each Skylander's largest picture among the player's games, bottom half
/// first as they lie over each other. Empty for one without.
const faces = new Map<string, { src: string; width: number }[]>();

const keyOf = (one: Member) => `${one.id}-${one.bottom ?? ""}`;

export async function getFaces(members: Member[]) {
  const wanted = members.filter((one) => one.id && !faces.has(keyOf(one)));
  if (wanted.length === 0) return;
  const found = await runPictures(wanted.map(({ id, bottom, seat }) => ({ id, bottom, seat }))).catch(() => []);
  wanted.forEach((one, index) =>
    faces.set(keyOf(one), (found[index] ?? []).map((each) => ({ src: convertFileSrc(each.file), width: each.width })).reverse()),
  );
  host.draw();
}

/// Pictures can be got while the game runs, so they are asked for anew each
/// time the menu opens.
export function forgetFaces() {
  faces.clear();
}

export function layers(one: Member): string[] {
  return (faces.get(keyOf(one)) ?? []).map((each) => each.src);
}

/// A Skylander's picture over its element's colour, or the element's shape
/// when Omoio has none or it won't load. Never drawn above twice its size,
/// where it blurs.
export function face(one: RunMember, className: string): HTMLElement {
  const spot = node("span", `modes-face ${className} tint-${one.element ?? "none"}`);
  const found = faces.get(keyOf(one)) ?? [];
  if (one.state === "hidden") spot.appendChild(node("b", "modes-hidden", "?"));
  else if (found.length === 0) host.emblem(spot, one.element, "character");
  for (const { src, width } of found) {
    const layer = image(src);
    layer.style.width = layer.style.height = `min(100%, ${width * 2}px)`;
    layer.onerror = () => {
      faces.set(keyOf(one), []);
      host.draw();
    };
    spot.appendChild(layer);
    shapeTo(layer, spot);
  }
  return spot;
}

/// An element's name with its shape, in its colour.
export function elementLine(element: FigureElement | null): HTMLElement {
  const line = node("span", `portal-kind tint-${element ?? "none"}`);
  if (element) {
    host.emblem(line, element, null);
    line.append(elementName(element));
  }
  return line;
}

export function elementName(element: FigureElement): string {
  return ELEMENT_NAMES.get(element) ?? "";
}

// ---- the page up over the menu ----

/// A page of its own in place of the whole menu, such as the draw. It keeps
/// its own element, so the menu drawing itself again never cuts an
/// animation short.
export interface Page {
  element: HTMLElement;
  press(input: string): void;
  /// Draws what a new name for a button or a picture that came changes.
  refresh(): void;
  /// Told when it goes away, to stop what it has under way.
  left?(): void;
}

export let page: Page | null = null;

export function turnTo(next: Page | null) {
  page?.left?.();
  page = next;
  next?.refresh();
  host.draw();
}

/// The parts every page has: a title with a line beside it, its own
/// middle, and what the buttons do.
export function frame(title: string, className: string) {
  const element = node("div", `portal-panel modes-panel ${className}`);
  element.setAttribute("role", "dialog");
  element.setAttribute("aria-label", title);
  const head = node("div", "portal-head");
  const beside = node("div", "modes-beside");
  head.append(node("div", "portal-title", title), beside);
  const middle = node("div", "modes-middle");
  const foot = node("div", "portal-foot");
  element.append(head, middle, foot);
  return {
    element,
    beside,
    middle,
    hints: (hints: [string, string][]) => foot.replaceChildren(hintRow(hints, false)),
  };
}

/// "2 h 14 min".
export function duration(seconds: number): string {
  const minutes = Math.floor(seconds / 60);
  return minutes < 60 ? t("{n} min", { n: minutes }) : t("{hours} h {minutes} min", { hours: Math.floor(minutes / 60), minutes: minutes % 60 });
}

export const LOCK = lines("lock");
export const MOON = lines("moon");

export function shape(className: string, path: string): HTMLElement {
  const made = node("span", className);
  made.innerHTML = svg(path);
  return made;
}

/// On the picture of a Skylander outside the run that is on.
export function lockBadge(): HTMLElement {
  const badge = shape("modes-lock", LOCK);
  badge.setAttribute("role", "img");
  badge.setAttribute("aria-label", t("Not in this game mode"));
  return badge;
}

/// Whether less motion was asked for.
export function still(): boolean {
  return matchMedia("(prefers-reduced-motion: reduce)").matches;
}
