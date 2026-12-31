/// The Villains tab: each villain, and the trap it sits in or needs.

import { type Figure, type FigureElement, type Offer, type Villain } from "../api";
import { availableTrap, fits } from "../availableTrap";
import { lines } from "../components/icons";
import { parts, t } from "../language";
import * as modes from "../modes/modes";
import { at, caughtNew, guests, mine, modeTraps, offers, onPortal, onWii, pressed, renderPlan, slotFiles, villainList } from "../portal";
import { image, node } from "./dom";
import { ELEMENT_NAMES } from "./elements";
import { BADGES, MARKS } from "./figureWords";
import { fileOf, filled, holds, portalName, slotOfFile } from "./onPortal";
import { emblem, inTwoLines, pictureOf, SLOT } from "./pieces";
import { ofElement, onTiles, trayColumns, trayOrder } from "./rows";

// ---- the villains ----

/// The shapes the tally's three counts go by, as well as by their words.
const TALLY_SHAPES = {
  trapped: lines("gem"),
  loose: lines("circle"),
  none: lines("circle-dashed"),
};

/// The saved trap figure that holds a villain.
export function trapFigure(villain: Villain): Figure | undefined {
  return mine.find((figure) => figure.path === villain.trap?.path);
}

/// The offer a game mode's trap was made from.
export function runTrap(villain: Villain): Offer | undefined {
  const trap = villain.trap;
  return trap?.of_run ? offers.find((offer) => offer.id === trap.id && offer.variant === trap.variant) : undefined;
}

/// The name the portal gives the trap holding a villain.
export function trapName(villain: Villain): string {
  const own = runTrap(villain);
  if (own) return own.name;
  const figure = trapFigure(villain);
  return figure ? portalName({ name: figure.name, element: null, kind: null, figure }) : (villain.trap?.name ?? "");
}

/// The slot the trap holding a villain is in, or -1: by its file when Omoio
/// put it on, by its name in a slot whose file Omoio doesn't know.
export function trapSlot(villain: Villain): number {
  if (!villain.trap) return -1;
  const byFile = slotOfFile(villain.trap.path);
  if (byFile >= 0) return byFile;
  const name = trapName(villain);
  if (villain.trap.of_run) return onPortal.findIndex((held, slot) => held === name && modes.holds(slot));
  return onPortal.findIndex((held, slot) => held === name && !slotFiles[slot] && !modes.holds(slot));
}

export function trapOn(villain: Villain): boolean {
  return trapSlot(villain) >= 0;
}

/// The villain the figure in `slot` holds: the one in its file when Omoio
/// knows which file it is, otherwise the one in the only saved trap of its
/// name.
export function heldIn(slot: number): Villain | undefined {
  const file = slotFiles[slot];
  if (file) return villainList.find((villain) => villain.trap?.path === file.path);
  if (modes.holds(slot)) return villainList.find((villain) => villain.trap?.of_run && trapName(villain) === onPortal[slot]);
  const holding = villainList.filter((villain) => villain.trap && !villain.trap.of_run && trapName(villain) === onPortal[slot]);
  return holding.length === 1 ? holding[0] : undefined;
}

/// A villain's picture: in its trap's frame when caught, or as it escaped
/// when caught before and in no trap now.
export function villainPicture(villain: Villain): string | null {
  if (!villain.caught) return null;
  const own = fileOf(`villain-${villain.id}`);
  return villain.trap ? own : (fileOf(`villain-${villain.id}-loose`) ?? own);
}

export function elementWords(element: FigureElement | null): string {
  return element ? (ELEMENT_NAMES.get(element) ?? "") : "Kaos";
}

/// How to catch a villain not caught yet: with a trap of its element, and
/// Kaos with his own.
export function catchWith(villain: Villain): string {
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
export function cardHead(art: HTMLElement, name: string, kind: HTMLElement): HTMLElement {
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
export type TrapPlan =
  | { does: "put"; name: string; figure?: Figure; offer?: Offer; id: number | null; variant: number | null; leaves: number[] }
  | { does: "on" | "unsure" | "friends"; slot: number };

/// The trap in `slot`, as its file says when Omoio knows which file it is.
export function trapIn(slot: number): { figure?: Figure; offer?: Offer } {
  const offer = offers.find((each) => each.kind === "trap" && each.name === onPortal[slot]);
  const file = slotFiles[slot];
  if (file) return { figure: mine.find((figure) => figure.path === file.path), offer };
  return { figure: modes.holds(slot) ? modeTraps?.find((trap) => trap.id === offer?.id && trap.variant === offer?.variant) : undefined, offer };
}

/// The trap to put on for a villain, picked by `availableTrap`. `null` for a
/// villain in a trap, which that trap brings along, and when none can be made.
export function trapPlan(villain: Villain): TrapPlan | null {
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
export function planKey(plan: TrapPlan | null): string {
  if (plan?.does !== "put") return plan ? `${plan.does} ${plan.slot}` : "";
  return [plan.figure?.path ?? "new", plan.id, plan.variant, ...plan.leaves.map((slot) => onPortal[slot])].join("|");
}

/// The villains tab, laid out as a collector's tray: a column to each
/// element, every villain in it, caught or not, and the one picked beside.
export function renderTray(): HTMLElement {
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
