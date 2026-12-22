import { convertFileSrc } from "@tauri-apps/api/core";
import type { UsedSkylander } from "./api";
import { image, node, svg } from "./menu/dom";
import { ELEMENT_MARKS, ELEMENT_NAMES, ELEMENTS } from "./menu/elements";
import { playTimeText, whenText } from "./playTime";

/// What the desktop's Skylanders page and Big Picture's both show of the
/// Skylanders the player has used.

export type SkylanderSort = "time" | "level" | "used" | "name" | "element";

export const SKYLANDER_SORTS: [SkylanderSort, string][] = [
  ["time", "Time played"],
  ["level", "Level"],
  ["used", "Last used"],
  ["name", "Name"],
  ["element", "Element"],
];

const ORDER = ELEMENTS.map(([element]) => element);

/// The best first, and by name where two are the same or neither is known.
export function sortSkylanders(all: UsedSkylander[], sort: SkylanderSort): UsedSkylander[] {
  const rank = (each: UsedSkylander): number => {
    if (sort === "time") return -(each.seconds ?? -1);
    if (sort === "level") return -(each.experience ?? -1);
    if (sort === "used") return each.last_used ? -dayOf(each.last_used).getTime() : 0;
    if (sort === "element") return each.element && ORDER.includes(each.element) ? ORDER.indexOf(each.element) : ORDER.length;
    return 0;
  };
  return [...all].sort((a, b) => rank(a) - rank(b) || a.name.localeCompare(b.name));
}

function dayOf([year, month, day]: [number, number, number]): Date {
  return new Date(year, month - 1, day);
}

/// Its own picture from the player's game, or else Omoio's drawing of its
/// element, in the element's colour.
export function skylanderPicture(figure: UsedSkylander): HTMLElement {
  const spot = node("span", `sky-art tint-${figure.element ?? "none"}`);
  const drawing = svg(ELEMENT_MARKS[figure.kind === "crystal" ? "crystal" : (figure.element ?? "figure")]);
  if (!figure.picture) {
    spot.innerHTML = drawing;
    return spot;
  }
  const picture = image(convertFileSrc(figure.picture));
  picture.loading = "lazy";
  picture.onerror = () => (spot.innerHTML = drawing);
  spot.appendChild(picture);
  return spot;
}

/// Its element's symbol, the game's own when Omoio has it, and its name.
export function skylanderElement(figure: UsedSkylander): HTMLElement {
  const line = node("span", `sky-element tint-${figure.element ?? "none"}`);
  if (figure.symbol) {
    const shape = node("span", "sky-symbol");
    shape.style.maskImage = `url("${convertFileSrc(figure.symbol)}")`;
    line.appendChild(shape);
  } else {
    line.innerHTML = svg(ELEMENT_MARKS[figure.element ?? "figure"]);
  }
  line.append(figure.element ? (ELEMENT_NAMES.get(figure.element) ?? "") : "No element");
  return line;
}

/// Everything its own data says, a line each. What isn't known isn't there.
export function skylanderFacts(figure: UsedSkylander): [string, string][] {
  const facts: [string, string | null][] = [
    [figure.kind === "crystal" ? "Name" : "Nickname", figure.nickname],
    ["Level", figure.level?.toString() ?? null],
    ["Experience", figure.experience?.toLocaleString() ?? null],
    ["Gold", figure.gold?.toLocaleString() ?? null],
    ["Time played", figure.seconds === null ? null : playTimeText(figure.seconds)],
    ["Last used", figure.last_used && whenText(dayOf(figure.last_used))],
    ["Hat", figure.hat],
    ["Hero points", figure.hero_points?.toString() ?? null],
  ];
  return facts.filter((fact): fact is [string, string] => fact[1] !== null);
}

/// The upgrades it can buy and whether each is bought, by the order the
/// game's own list has them in: the figure keeps no names.
export function skylanderUpgrades(figure: UsedSkylander): [string, string][] {
  const { upgrades, path } = figure;
  if (!upgrades) return [];
  const list = (label: string, bought: boolean[]): [string, string][] =>
    bought.map((has, at) => [`${label} ${at + 1}`, has ? "Bought" : "Not bought"]);
  const side = { left: "Left path", right: "Right path" };
  const wowPow = figure.class === "sensei" || figure.class === "villain_sensei" ? "Sky-Chi" : "Wow Pow";
  return [
    ["Upgrade path", path ? side[path] : "Not chosen yet"],
    ...list("Upgrade", upgrades.basic),
    ...(path ? list(`${side[path]} upgrade`, upgrades.path) : []),
    ...(path && upgrades.other_path.includes(true)
      ? list(`${side[path === "left" ? "right" : "left"]} upgrade`, upgrades.other_path)
      : []),
    ["Soul Gem", upgrades.soul_gem ? "Bought" : "Not bought"],
    // Only the later games sell it, so not having one says nothing.
    ...(upgrades.wow_pow ? [[wowPow, "Bought"] as [string, string]] : []),
  ];
}

/// Why something a player would look for isn't there.
export function skylanderNote(figure: UsedSkylander): string | null {
  if (figure.half === "bottom") return "A SWAP Force Skylander's level, gold and time are kept in its top half.";
  if (figure.kind === "crystal") return "Omoio can't read an Imaginator's level or upgrades yet.";
  return null;
}

export const NO_SKYLANDERS = [
  "No Skylanders used yet",
  "Start a Skylanders game and put one on the portal. It shows here once the game has saved to it.",
] as const;
