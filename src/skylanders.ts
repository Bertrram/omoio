import { convertFileSrc } from "@tauri-apps/api/core";
import type { FigureClass, HatBonuses, SkylandersGame, UsedSkylander } from "./api";
import { figureLayers, node, svg } from "./menu/dom";
import { ELEMENT_MARKS, ELEMENT_NAMES, ELEMENTS } from "./menu/elements";
import { playTimeText, whenText } from "./playTime";
import { locale, t } from "./language";

/// What the desktop's Skylanders page and Big Picture's both show of the
/// Skylanders the player has used.

export const SKYLANDER_GAMES: Record<SkylandersGame, string> = {
  spyro: "Spyro's Adventure",
  giants: "Giants",
  swapforce: "SWAP Force",
  trapteam: "Trap Team",
  superchargers: "SuperChargers",
  imaginators: "Imaginators",
};

/// What a figure is besides its element.
export const CLASS_NAMES: Record<FigureClass, string> = {
  giant: t("Giant"),
  trap_master: t("Trap Master"),
  mini: t("Mini"),
  supercharger: t("SuperCharger"),
  sensei: t("Sensei"),
  villain_sensei: t("Villain Sensei"),
};

export type SkylanderSort = "time" | "level" | "used" | "name" | "element";

export const SKYLANDER_SORTS: [SkylanderSort, string][] = [
  ["time", t("Time played")],
  ["level", t("Level")],
  ["used", t("Last used")],
  ["name", t("Name")],
  ["element", t("Element")],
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

export function dayOf([year, month, day]: [number, number, number]): Date {
  return new Date(year, month - 1, day);
}

/// Its own picture from the player's game, or else the icon of its
/// element, in the element's colour.
export function skylanderPicture(figure: UsedSkylander): HTMLElement {
  const spot = node("span", `sky-art tint-${figure.element ?? "none"}`);
  const drawing = svg(ELEMENT_MARKS[figure.kind === "crystal" ? "crystal" : (figure.element ?? "figure")]);
  if (!figure.picture) {
    spot.innerHTML = drawing;
    return spot;
  }
  const [picture] = figureLayers([convertFileSrc(figure.picture)]);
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
  line.append(figure.element ? (ELEMENT_NAMES.get(figure.element) ?? "") : t("No element"));
  return line;
}

export type HatStat = keyof HatBonuses;

/// In the order the games show them.
export const HAT_STATS: [HatStat, string][] = [
  ["critical", t("Critical hit")],
  ["armor", t("Armor")],
  ["speed", t("Speed")],
  ["elemental", t("Elemental power")],
  ["health", t("Health")],
  ["critical_damage", t("Critical damage")],
];

/// "+3 critical hit, +5 armor".
export function bonusText({ critical, armor, speed, elemental, health, critical_damage }: HatBonuses): string {
  const all = [
    critical && t("+{n} critical hit", { n: critical }),
    armor && t("+{n} armor", { n: armor }),
    speed && t("+{n} speed", { n: speed }),
    elemental && t("+{n} elemental power", { n: elemental }),
    health && t("+{n} health", { n: health }),
    critical_damage && t("+{n} critical damage", { n: critical_damage }),
  ];
  return all.filter(Boolean).join(", ") || t("No bonus");
}

function hatDoes({ hat_does: does }: UsedSkylander): string | undefined {
  if (!does) return undefined;
  const bonuses = bonusText(does.bonuses);
  return does.from ? t("{bonuses} in {game}", { bonuses, game: SKYLANDER_GAMES[does.from] }) : bonuses;
}

/// Everything its own data says, a line each, and what more there is to say
/// of it, and the file of a picture of it. What isn't known isn't there.
export type SkylanderFact = [string, string, string?, (string | null)?];

export function skylanderFacts(figure: UsedSkylander): SkylanderFact[] {
  const facts: [string, string | null, string?, (string | null)?][] = [
    [figure.kind === "crystal" ? t("Name") : t("Nickname"), figure.nickname],
    [t("Level"), figure.level?.toString() ?? null],
    [t("Experience"), figure.experience?.toLocaleString(locale) ?? null],
    [t("Gold"), figure.gold?.toLocaleString(locale) ?? null],
    [t("Time played"), figure.seconds === null ? null : playTimeText(figure.seconds)],
    [t("Last used"), figure.last_used && whenText(dayOf(figure.last_used))],
    [t("Hat"), figure.hat, hatDoes(figure), figure.hat_picture],
    [t("Hero points"), figure.hero_points?.toString() ?? null],
  ];
  return facts.filter((fact): fact is SkylanderFact => fact[1] !== null);
}

/// Why something a player would look for isn't there.
export function skylanderNote(figure: UsedSkylander): string | null {
  if (figure.half === "bottom") return t("A SWAP Force Skylander's level, gold and time are kept in its top half.");
  if (figure.kind === "crystal") return t("Omoio can't read an Imaginator's level or upgrades yet.");
  return null;
}

export const SKYLANDERS_UNREAD = t("Couldn't read your Skylanders.");

export const NO_SKYLANDERS = [
  t("No Skylanders used yet"),
  t("Start a Skylanders game and put one on the portal. It shows here once the game has saved to it."),
] as const;
