import type { PadFamily } from "../api";
import { PAD_BOX, padArt, padSpots, partOf } from "./padArt";
import { shownFamily } from "./padNames";
import { said, t } from "../language";

/// A label, or a box of labels, beside the drawing with one line to a place
/// on it, or to each of the middle buttons where `at` is "Middle". Each row may carry `data-part`, the part of the drawing it lights
/// while pointed at.
export interface Callout {
  key: string;
  /// The place on the drawing the line points at.
  at: string;
  side: "left" | "right" | "below";
  rows: HTMLElement[];
}

/// The labels around the drawing. The shoulders get one each, the face
/// buttons and the middle buttons a box each with one line, so lines don't
/// cross the pad to reach them.
export const SHOULDERS: [string, "left" | "right"][] = [
  ["LT", "left"],
  ["LB", "left"],
  ["RT", "right"],
  ["RB", "right"],
];
export const FACE = ["South", "East", "West", "North"];
export const MIDDLE = ["Back", "Guide", "Start"];

/// The d-pad and each stick get one label that opens their directions,
/// which are rarely changed. The right stick's goes under the pad, since the
/// face buttons' box fills the side.
export const GROUPS: { key: string; title: string; side: Callout["side"]; places: string[] }[] = [
  { key: "Dpad", title: t("D-pad"), side: "left", places: ["Up", "Down", "Left", "Right"] },
  { key: "LS", title: t("Left stick"), side: "left", places: ["LS", "LS Y+", "LS Y-", "LS X-", "LS X+"] },
  { key: "RS", title: t("Right stick"), side: "below", places: ["RS", "RS Y+", "RS Y-", "RS X-", "RS X+"] },
];

/// Every place as a list in groups, as the labels around the drawing group
/// them, for a player on the keyboard, which has no drawing.
export const KEY_GROUPS: { title: string; places: string[] }[] = [
  { title: t("Face buttons"), places: FACE },
  { title: t("Shoulders and triggers"), places: ["LB", "RB", "LT", "RT"] },
  { title: t("Middle buttons"), places: MIDDLE },
  ...GROUPS.map(({ title, places }) => ({ title, places })),
];

/// Within a group, the direction alone says enough.
export const DIRECTION: Record<string, string> = {
  Up: t("Up"),
  Down: t("Down"),
  Left: t("Left"),
  Right: t("Right"),
  LS: t("Press"),
  RS: t("Press"),
  "LS Y+": t("Up"),
  "LS Y-": t("Down"),
  "LS X-": t("Left"),
  "LS X+": t("Right"),
  "RS Y+": t("Up"),
  "RS Y-": t("Down"),
  "RS X-": t("Left"),
  "RS X+": t("Right"),
};

/// Gives `place` this input. An input another place had is swapped over,
/// so no button ever does two things by accident.
export function assignInput(buttons: Record<string, string>, place: string, input: string): void {
  const was = buttons[place];
  for (const other of Object.keys(buttons)) {
    if (other !== place && buttons[other] === input) buttons[other] = was;
  }
  buttons[place] = input;
}

const SVG = "http://www.w3.org/2000/svg";
/// How far before its label a line is level again after a turn, in pixels.
const TURN = 12;
/// How far from the corners of a box of labels its line may come in, in
/// pixels.
const INSET = 14;
/// How far off a label's middle a line may come in to stay level, in pixels.
/// A smaller step than this looks like a mistake rather than a turn.
const LEVEL = 8;
/// A line to several buttons at once leaves between two of them, this far
/// out and down before it runs level, in the drawing's units.
const BETWEEN = 10;
const SEVERAL = ["Dpad", "Face"];
/// The size of the dot a line ends in, in the drawing's units.
const DOT = 1.1;
/// How far under a touchpad the middle buttons' line runs, in the same.
const PLATE_GAP = 2.2;

/// Where a column's labels go: each where it wants to be, and where they
/// would overlap, all of those moved the same way as little as it takes.
function settle(wanted: number[], heights: number[], gap: number, room: number): number[] {
  const above = heights.map((_, i) => heights.slice(0, i).reduce((sum, each) => sum + each + gap, 0));
  // With the labels above taken off, labels that overlap are the ones in the
  // wrong order, and those share their average.
  const runs: { at: number; count: number }[] = [];
  wanted.forEach((top, i) => {
    let run = { at: top - above[i], count: 1 };
    while (runs.length > 0 && runs[runs.length - 1].at > run.at) {
      const last = runs.pop()!;
      const count = last.count + run.count;
      run = { at: (last.at * last.count + run.at * run.count) / count, count };
    }
    runs.push(run);
  });
  const spare = room - heights.reduce((sum, each) => sum + each + gap, -gap);
  const shifts = runs.flatMap(({ at, count }) => Array<number>(count).fill(Math.max(0, Math.min(at, spare))));
  return shifts.map((shift, i) => shift + above[i]);
}

/// The pad with its labels around it. The labels are laid out by the page,
/// in columns either side and a row under it, then moved to where their
/// lines leave the pad. A line to the side runs level, and one that has to
/// move up or down does it on a slant close to its label, so lines side by
/// side stay as far apart. One from below runs straight up. All of it is done
/// again whenever something changes size. `press` lights what is held.
export function padStage(
  pad: PadFamily,
  callouts: Callout[]
): { stage: HTMLElement; press: (inputs: Iterable<string>) => void } {
  const family = shownFamily(pad);
  const stage = document.createElement("div");
  stage.className = "pad-stage";
  const left = document.createElement("div");
  left.className = "pad-col left";
  const right = document.createElement("div");
  right.className = "pad-col right";
  const holder = document.createElement("div");
  holder.className = "pad-art-holder";
  holder.innerHTML = padArt(family);
  const art = holder.querySelector("svg")!;
  const below = document.createElement("div");
  below.className = "pad-below";
  const lines = document.createElementNS(SVG, "svg");
  lines.setAttribute("class", "pad-lines");
  lines.setAttribute("aria-hidden", "true");
  stage.append(left, holder, right, below, lines);

  const spots = padSpots(family);
  /// The height a callout's line runs at across the pad.
  const levelOf = ({ at }: Callout) => spots[at][1] + (SEVERAL.includes(at) ? BETWEEN : 0);
  const partsOf = (part: string) => art.querySelectorAll(part === "Dpad" ? ".pad-dpad" : `[data-part="${part}"]`);
  // Top to bottom by where each line runs, so none crosses another.
  const beside = callouts.filter(({ side }) => side !== "below").sort((a, b) => levelOf(a) - levelOf(b));
  const under = callouts.filter(({ side }) => side === "below");
  const boxes = new Map<Callout, HTMLElement>();
  /// Every line, with the rows it belongs to and the dot it ends in. The
  /// middle buttons' box has a line for each of its rows, which end at the
  /// buttons' edges since most are no bigger than a dot.
  const leads: { callout: Callout; rows: HTMLElement[]; line: SVGPathElement; dot: SVGCircleElement | null }[] = [];
  const mark = ({ line, dot }: (typeof leads)[number], how: "lit" | "down", on: boolean) => {
    if (line.classList.contains(how) === on) return;
    line.classList.toggle(how, on);
    dot?.classList.toggle(how, on);
    // The middle buttons' lines share a stretch, where a lit one must show.
    const bright = line.classList.contains("lit") || line.classList.contains("down");
    lines[bright ? "append" : "prepend"](line, ...(dot ? [dot] : []));
  };
  for (const callout of [...beside, ...under]) {
    const box = document.createElement("div");
    box.className = `pad-callout ${callout.side}${callout.rows.length > 1 ? " box" : ""}`;
    box.append(...callout.rows);
    ({ left, right, below })[callout.side].append(box);
    boxes.set(callout, box);
    for (const rows of callout.at === "Middle" ? callout.rows.map((row) => [row]) : [callout.rows]) {
      const line = document.createElementNS(SVG, "path");
      line.setAttribute("class", "pad-lead");
      const dot = callout.at === "Middle" ? null : document.createElementNS(SVG, "circle");
      dot?.setAttribute("class", "pad-lead-dot");
      lines.append(line, ...(dot ? [dot] : []));
      leads.push({ callout, rows, line, dot });
    }

    // A row lights its line and its part of the drawing while pointed at.
    for (const row of callout.rows) {
      const lit = (on: boolean) => {
        for (const lead of leads.filter(({ rows }) => rows.includes(row))) mark(lead, "lit", on);
        const part = row.dataset.part;
        if (part) for (const el of partsOf(part)) el.classList.toggle("hot", on);
      };
      const still = () => document.activeElement === row || row.classList.contains("focused");
      row.addEventListener("mouseenter", () => lit(true));
      row.addEventListener("mouseleave", () => lit(still()));
      row.addEventListener("focus", () => lit(true));
      row.addEventListener("blur", () => lit(false));
    }
  }

  const draw = () => {
    const room = stage.getBoundingClientRect();
    const pic = art.getBoundingClientRect();
    if (room.width === 0 || pic.width === 0) return;
    lines.setAttribute("viewBox", `0 0 ${room.width} ${room.height}`);
    const scale = pic.width / PAD_BOX.width;
    const across = (x: number) => pic.left - room.left + (x - PAD_BOX.x) * scale;
    const along = (y: number) => pic.top - room.top + (y - PAD_BOX.y) * scale;
    /// How far down a label its line would come in if it could choose: the
    /// middle, or the middle of a box's first row.
    const entry = (callout: Callout) => {
      const [first] = callout.rows;
      return first ? first.offsetTop + first.offsetHeight / 2 : 0;
    };
    for (const column of [left, right]) {
      const gap = parseFloat(getComputedStyle(column).rowGap) || 0;
      const own = beside.filter((callout) => boxes.get(callout)!.parentElement === column);
      const labels = own.map((callout) => boxes.get(callout)!);
      const heights = labels.map((box) => box.offsetHeight);
      const tops = settle(own.map((callout) => along(levelOf(callout)) - entry(callout)), heights, gap, room.height);
      let flow = 0;
      labels.forEach((box, i) => {
        box.style.top = `${tops[i] - flow}px`;
        flow += heights[i] + gap;
      });
    }
    settleBelow(room, across);
    for (const { callout, rows, line, dot } of leads) {
      const r = boxes.get(callout)!.getBoundingClientRect();
      const top = r.top - room.top;
      if (!dot) {
        // On a whole pixel, or the stretch they share is drawn heavier.
        const middle = Math.floor(across(0) + room.left) + 0.5 - room.left;
        line.setAttribute("d", branch(rows[0].dataset.part, room, middle, top, scale));
        continue;
      }
      const [sx, sy] = spots[callout.at];
      dot.setAttribute("cx", String(across(sx)));
      dot.setAttribute("cy", String(along(sy)));
      dot.setAttribute("r", String(DOT * scale));
      if (callout.side === "below") {
        line.setAttribute("d", `M${across(sx)} ${along(sy)}V${top}`);
        continue;
      }
      const way = callout.side === "left" ? -1 : 1;
      const level = along(levelOf(callout));
      // Level into a box anywhere along its side and into a single label
      // near its middle, or else over to where it would come in by choice.
      const inset = callout.rows.length > 1 ? INSET : r.height / 2 - LEVEL;
      const by = level >= top + inset && level <= top + r.height - inset ? level : top + entry(callout);
      const edge = (way < 0 ? r.right : r.left) - room.left;
      const turn = edge - way * TURN;
      const from = across(sx + way * (levelOf(callout) - sy));
      const slant = Math.min(Math.abs(by - level), Math.abs(turn - from));
      line.setAttribute("d", `M${across(sx)} ${along(sy)}L${from} ${level}H${turn - way * slant}L${turn} ${by}H${edge}`);
    }
  };

  /// Under the pad, the right stick's label goes where its key is straight
  /// below the stick, and the middle buttons' box beside it with the pad's
  /// middle still above it. Where there isn't the width for both, the box
  /// goes under the label.
  const settleBelow = (room: DOMRect, across: (x: number) => number) => {
    const middle = under.find(({ at }) => at === "Middle");
    const stick = under.find(({ at }) => at !== "Middle");
    if (!middle || !stick) return;
    const box = boxes.get(middle)!;
    const label = boxes.get(stick)!;
    const key = label.querySelector<HTMLElement>(".cap")!;
    const gap = parseFloat(getComputedStyle(below).columnGap) || 0;
    const own = below.getBoundingClientRect();
    const start = own.left - room.left;
    // The row may reach past the pad to the edge of the page's room, or up to
    // a side's labels where those come down this far.
    const free = (column: HTMLElement) => (column.lastElementChild?.getBoundingClientRect().bottom ?? 0) + gap <= own.top;
    const least = free(left) ? 0 : left.getBoundingClientRect().right - room.left + gap;
    const most = free(right) ? room.width : right.getBoundingClientRect().left - room.left - gap;
    const move = (el: HTMLElement, to: number) => {
      const was = parseFloat(el.style.left) || 0;
      el.style.left = `${to - start - (el.getBoundingClientRect().left - room.left - start - was)}px`;
    };
    below.classList.remove("stacked");
    label.style.maxWidth = "";
    const from = across(spots[stick.at][0]) - (key.getBoundingClientRect().left - label.getBoundingClientRect().left) - key.offsetWidth / 2;
    const end = from - gap;
    const clear = end - box.offsetWidth >= least && from + label.offsetWidth <= most;
    const stacked = !clear || end - across(0) < INSET;
    below.classList.toggle("stacked", stacked);
    if (stacked) label.style.maxWidth = `${most - from}px`;
    move(label, from);
    move(box, stacked ? across(0) - box.offsetWidth / 2 : end - box.offsetWidth);
  };

  /// The line to one of the middle buttons: up the middle of the pad, round
  /// any button in its way, then out to this one's edge. A button beside a
  /// touchpad is reached from under the touchpad. An input that isn't one of
  /// the middle buttons has no line from here.
  const branch = (part: string | undefined, room: DOMRect, x: number, from: number, scale: number): string => {
    if (!part || !MIDDLE.includes(part)) return "";
    const place = (selector: string) => {
      const r = art.querySelector(selector)?.getBoundingClientRect();
      return r && { left: r.left - room.left, right: r.right - room.left, top: r.top - room.top, foot: r.bottom - room.top };
    };
    const to = place(`[data-part="${part}"]`)!;
    if (to.left < x && to.right > x) return `M${x} ${from}V${to.foot}`;
    const plate = place(".pad-plate");
    const level = plate ? plate.foot + PLATE_GAP * scale : (to.top + to.foot) / 2;
    const guide = place('[data-part="Guide"]')!;
    const round = guide.left < x && guide.right > x && guide.top > level ? `V${guide.foot}M${x} ${guide.top}` : "";
    const out = plate ? `H${(to.left + to.right) / 2}V${to.foot}` : `H${to.left > x ? to.left : to.right}`;
    return `M${x} ${from}${round}V${level}${out}`;
  };

  const press = (inputs: Iterable<string>) => {
    const parts = new Set([...inputs].map(partOf));
    for (const el of art.querySelectorAll("[data-part]")) el.classList.toggle("down", parts.has(el.getAttribute("data-part")!));
    const held = (part: string) => (part === "Dpad" ? ["Up", "Down", "Left", "Right"].some((way) => parts.has(way)) : parts.has(part));
    for (const lead of leads) mark(lead, "down", held(lead.dot ? lead.callout.at : (lead.rows[0].dataset.part ?? "")));
  };

  const watch = new ResizeObserver(draw);
  watch.observe(stage);
  for (const box of boxes.values()) watch.observe(box);
  return { stage, press };
}

interface Named {
  name: string;
  buttons: Record<string, string>;
}

/// What a group of places is called: the d-pad and the sticks by the
/// console's own name where there is one console, such as the Wii's
/// "Pointer".
export function groupTitle(consoles: Named[], { title, places }: { title: string; places: string[] }): string {
  const up = places.find((place) => place === "Up" || place.endsWith(" Y+"));
  const named = up && consoles.length === 1 ? consoles[0].buttons[up] : undefined;
  // "Pointer up" without its last word, which is the direction in every language.
  return named?.endsWith(" up") ? said(named).replace(/ \S+$/, "") : (named ?? title);
}

/// What a place does on each console, as short tagged words: "PS3 Cross
/// Wii U B". A console without that place is left out, and one console on
/// its own goes without its tag.
export function consoleWords(consoles: Named[], place: string): HTMLElement {
  const words = document.createElement("span");
  words.className = "pad-words";
  for (const console of consoles) {
    const name = console.buttons[place];
    if (!name) continue;
    const part = document.createElement("span");
    part.className = "pad-word";
    part.textContent = said(name);
    if (consoles.length > 1) {
      const tag = document.createElement("span");
      tag.className = "pad-console";
      tag.textContent = console.name;
      part.prepend(tag, " ");
    }
    words.append(part);
  }
  return words;
}

/// What pressing a stick does, for the label its directions share.
export function stickPress(consoles: Named[], stick: string): HTMLElement {
  const words = consoleWords(consoles, stick);
  const press = document.createElement("span");
  press.className = "pad-console";
  press.textContent = DIRECTION[stick];
  words.prepend(press);
  return words;
}
