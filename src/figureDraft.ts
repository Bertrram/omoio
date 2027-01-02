import type { FigureChange } from "./api";

/// What a Skylander is to be once it is changed, worked out before anything is
/// written. The rules are the ones core/figure_edit.rs holds a change to.

export type Side = "left" | "right";

export interface Draft {
  /// Null for a swapper's bottom half, as is `gold`.
  level: number | null;
  gold: number | null;
  path: Side | null;
  basic: boolean[];
  /// Those bought on the path it is on.
  way: boolean[];
  gem: boolean;
}

export function draftOf({ level, gold, path, upgrades }: FigureChange["now"]): Draft {
  return { level, gold, path, basic: [...upgrades!.basic], way: [...upgrades!.path], gem: upgrades!.soul_gem };
}

/// Adds an upgrade, or takes it away. Without a change it says why: the path
/// it is on isn't the chosen one, a path needs all the basic ones, or it is a
/// Wow Pow.
export function press(draft: Draft, { kind, path, order }: { kind: string; path: Side | null; order: number }): Draft | "path" | "basic" | "pow" {
  const turned = (all: boolean[]) => all.map((has, at) => (at === order - 1 ? !has : has));
  if (kind === "soul_gem") return { ...draft, gem: !draft.gem };
  if (kind === "path") return path === draft.path ? { ...draft, way: turned(draft.way) } : "path";
  if (kind !== "basic") return "pow";
  return draft.path && draft.basic[order - 1] ? "basic" : { ...draft, basic: turned(draft.basic) };
}

/// As many upgrades are on the new path as were on the old, since the figure
/// keeps them by number. No game leaves out a basic one before a path.
export function choosePath(draft: Draft, path: Side): Draft {
  return { ...draft, path, basic: draft.basic.map(() => true) };
}

/// Everything there is on the path it is on, or only the level and the gold of
/// one whose upgrades can't be changed.
export function maxOut(draft: Draft, { most_level: level, most_gold: gold, can_change_upgrades: upgrades }: Pick<FigureChange, "most_level" | "most_gold" | "can_change_upgrades">): Draft {
  if (!upgrades) return { ...draft, level, gold };
  return { ...draft, level, gold, basic: draft.basic.map(() => true), way: draft.way.map(() => draft.path !== null), gem: true };
}

const same = (a: boolean[], b: boolean[]) => a.every((has, at) => has === b[at]);

/// How many upgrades came and went from `from` to `to`.
export function upgradesTurned(from: Draft, to: Draft): { added: number; taken: number } {
  const [had, has] = [from, to].map(({ basic, way, gem }) => [...basic, ...way, gem]);
  return { added: has.filter((on, at) => on && !had[at]).length, taken: has.filter((on, at) => !on && had[at]).length };
}

export interface Wanted {
  level?: number;
  gold?: number;
  path?: Side;
  upgrades?: { basic: boolean[]; path: boolean[]; soul_gem: boolean };
}

/// Only what was changed, so a level that wasn't touched keeps its exact
/// experience. Null when nothing was.
export function wantedOf(from: Draft, to: Draft): Wanted | null {
  const wanted: Wanted = {};
  if (to.level !== null && to.level !== from.level) wanted.level = to.level;
  if (to.gold !== null && to.gold !== from.gold) wanted.gold = to.gold;
  if (to.path && to.path !== from.path) wanted.path = to.path;
  if (!same(from.basic, to.basic) || !same(from.way, to.way) || from.gem !== to.gem) wanted.upgrades = { basic: to.basic, path: to.way, soul_gem: to.gem };
  return Object.keys(wanted).length > 0 ? wanted : null;
}
