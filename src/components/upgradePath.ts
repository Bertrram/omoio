import type { UsedSkylander } from "../api";
import { node } from "../menu/dom";
import { lines } from "./icons";
import { t } from "../language";

/// A Skylander's upgrades as the path they are: what every one can buy
/// along the top, then the way it took, to the left or the right as the
/// game shows them. The figure keeps no names, so each is a stop on the way.

const WIDTH = 318;
const MIDDLE = WIDTH / 2;
const TOP = 20;
const FORK = 58;
const BELOW = 96;
const STEP = 43;

/// Along the top, evenly to both sides of the middle.
function along(count: number): number[] {
  return Array.from({ length: count }, (_, at) => MIDDLE + (at - (count - 1) / 2) * STEP);
}

/// Out from the fork, the first to buy nearest it.
function out(count: number, side: -1 | 1): number[] {
  return Array.from({ length: count }, (_, at) => MIDDLE + side * (52 + at * STEP));
}

function stops(at: number[], y: number, bought: boolean[]): string {
  return at
    .map(
      (x, n) =>
        `<g class="${bought[n] ? "on" : ""}"><circle cx="${x}" cy="${y}" r="12"/>${
          bought[n] ? `<g class="tick" transform="translate(${x - 7.5} ${y - 7.5}) scale(.625)">${lines("check")}</g>` : ""
        }</g>`
    )
    .join("");
}

/// A line between two stops is lit once the second is bought.
function links(at: number[], y: number, bought: boolean[]): string {
  return at
    .slice(1)
    .map((x, n) => `<path class="${bought[n + 1] && bought[n] ? "on" : ""}" d="M${at[n]} ${y}H${x}"/>`)
    .join("");
}

/// "2 of 3".
function share(bought: boolean[]): string {
  return t("{n} of {all}", { n: bought.filter(Boolean).length, all: bought.length });
}

/// Left out for a figure whose upgrades couldn't be read.
export function upgradePath({ upgrades, path }: UsedSkylander): HTMLElement | null {
  if (!upgrades) return null;
  const { basic, soul_gem: gem } = upgrades;
  // The way not taken keeps what was bought on it since SuperChargers.
  const none = upgrades.path.map(() => false);
  const other = upgrades.other_path.length > 0 ? upgrades.other_path : none;
  const left = path === "left" ? upgrades.path : path ? other : none;
  const right = path === "right" ? upgrades.path : path ? other : none;
  const [top, lefts, rights] = [along(basic.length), out(left.length, -1), out(right.length, 1)];

  const way = (side: "left" | "right", first: number) => {
    const to = side === "left" ? -14 : 14;
    return `<path class="way ${path === side ? "on" : ""}" d="M${MIDDLE} ${FORK}q0 ${BELOW - FORK} ${to} ${BELOW - FORK}H${first}"/>`;
  };
  const box = node("div", "path");
  // What it draws is said in words under it.
  box.innerHTML = `
    <svg viewBox="0 0 ${WIDTH} 118" aria-hidden="true">
      ${links(top, TOP, basic)}
      <path class="way ${path ? "on" : ""}" d="M${MIDDLE} ${TOP}V${FORK}"/>
      ${path === "left" ? way("right", rights[0]) + way("left", lefts[0]) : way("left", lefts[0]) + way("right", rights[0])}
      ${links(lefts, BELOW, left)}${links(rights, BELOW, right)}
      ${stops(top, TOP, basic)}${stops(lefts, BELOW, left)}${stops(rights, BELOW, right)}
    </svg>
    <div class="path-names"></div>
  `;
  const names = box.querySelector(".path-names")!;
  for (const [side, bought] of [
    ["left", left],
    ["right", right],
  ] as const) {
    const name = node("span", path === side ? "on" : "", side === "left" ? t("Left path") : t("Right path"));
    if (path === side) name.append(node("b", "", share(bought)));
    names.append(name);
  }
  const said = [
    t("{n} of {all} upgrades", { n: basic.filter(Boolean).length, all: basic.length }),
    path ? null : t("no path chosen yet"),
    gem ? t("Soul Gem bought") : t("Soul Gem not bought"),
  ];
  box.append(node("p", "path-said", said.filter(Boolean).join(" · ")));
  return box;
}
