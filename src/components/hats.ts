import { convertFileSrc } from "@tauri-apps/api/core";
import type { CollectedHats, HatBonuses, SkylanderHats, SkylandersGame, UsedSkylander } from "../api";
import { image, node } from "../menu/dom";
import { bonusText, HAT_STATS, SKYLANDER_GAMES, skylanderPicture, type HatStat } from "../skylanders";
import { inOneVersion, isGivenIn } from "../where/hats";
import { whereFound } from "../where/where";
import { icon } from "./icons";
import { whereParts } from "./whereParts";
import { list, plural, t } from "../language";

/// Every hat Omoio knows of, a tile each: what it looks like, whether the
/// player has it, what it adds and who wears it.

export type HatSort = "have" | "worn" | "name" | HatStat;

export const HAT_SORTS: [HatSort, string][] = [["have", t("Collected first")], ["name", t("Name")], ["worn", t("Worn by yours")], ...HAT_STATS];

/// What stands for the hats in the rail, in the manner of icons.ts. Never in
/// a hat's own place, where it would be taken for the hat.
export const HAT_ICON =
  '<svg class="ico" viewBox="0 0 24 24" aria-hidden="true"><g fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M2 17.5c2.2 2.3 6 3.3 10 3.3s7.8-1 10-3.3"/><path d="M6.3 18.6 5.5 5.2c-.1-1.2 2.8-2 6.5-2s6.6.8 6.5 2l-.8 13.4"/><path d="M5.9 13.2c1.5.8 3.7 1.2 6.1 1.2s4.6-.4 6.1-1.2"/></g></svg>';

/// Unknown where no save says and none of the player's wears it.
export type Have = "yes" | "no" | "unknown";

export interface HatRow {
  id: number;
  name: string;
  picture: string | null;
  have: Have;
  /// Whether each game's saves have it, null for a game that may have it and
  /// whose saves can't tell.
  saves: { game: SkylandersGame; has: boolean | null }[];
  /// What it adds in each game that says so, the one shown first.
  adds: { game: SkylandersGame; bonuses: HatBonuses }[];
  worn: UsedSkylander[];
  /// The game's own sentence on where it is found, for the games that have one.
  where: Partial<Record<SkylandersGame, string>>;
}

/// The last hat each game has, by number. A later one has never been in it
/// (core/hat_saves.rs, and core/hats.rs for the names).
const LAST: Partial<Record<SkylandersGame, number>> = { spyro: 45, giants: 96, swapforce: 154, trapteam: 253 };

/// Whether a hat of that number can be in the game.
export const isHatOf = (game: SkylandersGame, hat: number) => hat <= (LAST[game] ?? Infinity);

/// Whether the game gives that hat. Imaginators gives none.
const givesHat = (game: SkylandersGame, hat: number) => game !== "imaginators" && isHatOf(game, hat) && isGivenIn(game, hat);

export interface HatsFound {
  hats: SkylanderHats;
  collected: CollectedHats[];
}

export const NO_HATS: SkylanderHats = { hats: [], names: {}, read_from: [], locked: null };

/// Whether it is known which hats `game` has.
export function knowsHatsOf({ hats, collected }: HatsFound, game: SkylandersGame): boolean {
  return hats.hats.some(({ games }) => games.includes(game)) || collected.some((each) => each.game === game && each.collected);
}

/// The hats of `game`, or of every game when none is chosen or which the
/// chosen one has isn't known. Whether they are had goes by the chosen game's
/// own saves all the same.
export function hatRows(found: HatsFound, used: UsedSkylander[], game: SkylandersGame | ""): HatRow[] {
  const { hats, collected } = found;
  const only = game && knowsHatsOf(found, game) ? game : "";
  const naming = collected.filter((each) => !only || each.game === only);
  const saves = collected.filter((each) => !game || each.game === game);
  const read = new Map(hats.hats.map((hat) => [hat.id, hat]));
  const listed = hats.hats.filter(({ games }) => !only || games.includes(only)).map(({ id }) => id);
  const ids = new Set([...listed, ...naming.flatMap(({ collected: told }) => (told ? [...told.has, ...told.lacks] : []))]);
  // One a figure wears is there also when no game read has it. With a game
  // chosen, only where nothing but its saves says which it has: they leave a
  // worn one out.
  const wearing = used.filter((figure) => figure.hat_id !== null);
  const last = Math.max(0, ...ids);
  for (const { hat_id: id } of wearing) if (!only || (listed.length === 0 && id! <= last)) ids.add(id!);

  return [...ids].flatMap((id): HatRow[] => {
    const worn = wearing.filter((figure) => figure.hat_id === id);
    const name = read.get(id)?.name ?? hats.names[id] ?? worn[0]?.hat;
    if (!name) return [];
    const told = saves.flatMap(({ game: of, collected: says, whole }): HatRow["saves"] => {
      if (says?.has.includes(id)) return [{ game: of, has: true }];
      if (says?.lacks.includes(id)) return [{ game: of, has: false }];
      return (says && whole) || !isHatOf(of, id) ? [] : [{ game: of, has: null }];
    });
    const adds = read.get(id)?.read ?? [];
    // The save of a game that never gives it says nothing while one that does
    // give it can't tell.
    const untold = told.some(({ game: of, has }) => has === null && givesHat(of, id));
    const lacks = told.some(({ game: of, has }) => has === false && (!untold || givesHat(of, id)));
    return [
      {
        id,
        name,
        picture: read.get(id)?.picture ?? null,
        have: worn.length > 0 || told.some(({ has }) => has) ? "yes" : lacks ? "no" : "unknown",
        saves: told,
        adds: [...adds.filter((each) => each.game === only), ...adds.filter((each) => each.game !== only)],
        worn,
        where: Object.fromEntries((read.get(id)?.where ?? []).map((says) => [says.game, says.text])),
      },
    ];
  });
}

/// How many of the hats the player has, or null while no save says.
export function hatsHad(rows: HatRow[]): number | null {
  return rows.some(({ saves }) => saves.some(({ has }) => has !== null)) ? rows.filter(({ have }) => have === "yes").length : null;
}

/// "22 of 118 collected", or how many there are and how many are worn.
export function hatsCount(rows: HatRow[]): string {
  if (rows.length === 0) return "";
  const had = hatsHad(rows);
  if (had !== null) return t("{n} of {all} collected ## hats", { n: had, all: rows.length });
  const worn = rows.filter((row) => row.worn.length > 0).length;
  return [plural(rows.length, "1 hat", "{n} hats"), worn > 0 && t("{n} worn", { n: worn })].filter(Boolean).join(" · ");
}

/// The hats of `game`, or of all of `mine`, that count towards having them
/// all, and those that are known there and never given, which no one could
/// finish. `counted` are the ones to say a number of: of one game whose saves
/// were all read, only those they tell of. Giants' leave out three top hats.
export function hatsIn(found: HatsFound, used: UsedSkylander[], mine: SkylandersGame[], game: SkylandersGame | ""): { rows: HatRow[]; counted: HatRow[]; never: HatRow[] } {
  const all = hatRows(found, used, game);
  // With Imaginators alone they are all worn from an earlier game.
  const giving = (game ? [game] : mine).filter((each) => each !== "imaginators");
  if (giving.length === 0 || (game && !knowsHatsOf(found, game))) return { rows: all, counted: all, never: [] };
  const given = ({ id }: HatRow) => giving.some((each) => givesHat(each, id));
  const rows = all.filter(given);
  const only = game || (mine.length === 1 ? mine[0] : null);
  const tells = found.collected.some((each) => each.game === only && each.collected && each.whole);
  return { rows, counted: tells ? rows.filter(({ have }) => have !== "unknown") : rows, never: all.filter((row) => !given(row)) };
}

/// The title over those never given, and what to know about them.
export function neverWords(mine: SkylandersGame[], game: SkylandersGame | ""): [string, string] {
  const only = game || (mine.length === 1 ? mine[0] : null);
  if (only && inOneVersion(only)) return [t("In one version only"), t("Each of these was in only one console's version of the game. They don't count towards having every hat.")];
  return [
    only ? t("Not found in {game}", { game: SKYLANDER_GAMES[only] }) : t("Not found in your games"),
    t("You get one of these with a figure that already wears it. They don't count towards having every hat."),
  ];
}

/// The ones of `mine` to say where a hat is found in: the chosen one, then
/// the newest that gives it. Imaginators gives none, so it is there only when
/// it is all there is to say.
export function gamesWith({ id }: HatRow, mine: SkylandersGame[], chosen: SkylandersGame | ""): SkylandersGame[] {
  const having = (Object.keys(SKYLANDER_GAMES) as SkylandersGame[]).reverse().filter((each) => mine.includes(each) && isHatOf(each, id));
  const rank = (each: SkylandersGame) => (each === chosen ? 0 : isGivenIn(each, id) ? 1 : 2);
  const giving = having.filter((each) => each !== "imaginators" || each === chosen);
  return (giving.length > 0 ? giving : having).sort((a, b) => rank(a) - rank(b));
}

/// The most first, and by name where two are the same.
export function sortHats(rows: HatRow[], sort: HatSort): HatRow[] {
  const rank = ({ have, worn, adds }: HatRow) => {
    if (sort === "name") return 0;
    if (sort === "worn") return worn.length;
    if (sort === "have") return ["no", "unknown", "yes"].indexOf(have);
    return adds[0]?.bonuses[sort] ?? -1;
  };
  return [...rows].sort((a, b) => rank(b) - rank(a) || a.name.localeCompare(b.name));
}

/// What isn't known of the hats the player has, once for the page.
export function hatsNote({ hats, collected }: HatsFound, game: SkylandersGame | ""): string {
  const said: string[] = [];
  const known = !game || knowsHatsOf({ hats, collected }, game);
  if (!known) said.push(t("Omoio can't tell which hats are in {game}, so these are from all your games.", { game: SKYLANDER_GAMES[game as SkylandersGame] }));
  const here = collected.filter((each) => !game || each.game === game);
  const names = (some: CollectedHats[]) => list(some.map((each) => SKYLANDER_GAMES[each.game]));
  const none = here.filter((each) => !each.collected);
  const part = here.filter((each) => each.collected && !each.whole);
  if (none.length > 0) said.push(t("Omoio can't see which hats you've collected in {games}, only the ones your Skylanders wear.", { games: names(none) }));
  if (part.length > 0) said.push(t("Not every save from {games} could be read, so you may have more hats there.", { games: names(part) }));
  return said.join(" ");
}

/// The hat on its own ground: its picture, or else in words that there is
/// none. Nothing is ever drawn in its place.
export function hatArt({ picture, have }: Pick<HatRow, "picture" | "have">, className: string): HTMLElement {
  const spot = node("span", `${className} hat-art${have === "no" ? " not" : ""}`);
  const without = () => {
    spot.classList.add("none");
    spot.prepend(node("span", "hat-none", t("No picture ## of a hat")));
  };
  if (!picture) {
    without();
    return spot;
  }
  const shown = image(convertFileSrc(picture));
  shown.loading = "lazy";
  shown.onerror = () => {
    shown.remove();
    without();
  };
  spot.append(shown);
  return spot;
}

const WEARERS = 3;

/// A hat, trinket or Legendary Treasure as its tile shows it.
export interface Thing {
  key: string;
  name: string;
  picture: string | null;
  have: Have;
  worn: UsedSkylander[];
  /// What stands under its name, and what a screen reader says of it.
  facts: string;
  says: string;
}

/// The Skylanders that wear it, small in the corner of its picture.
export function facesOn(worn: UsedSkylander[]): HTMLElement {
  const who = node("span", "hat-on");
  who.append(...worn.slice(0, WEARERS).map(skylanderPicture));
  if (worn.length > WEARERS) who.append(node("span", "hat-more", `+${worn.length - WEARERS}`));
  return who;
}

/// Who wears it, and all of the tile in words, as the tick and the faces are
/// only seen.
export function inWords({ name, worn, says }: Thing): { by: string; label: string } {
  const names = worn.map((figure) => figure.nickname ?? figure.name).join(", ");
  const by = names && t("Worn by {names}", { names });
  return { by, label: [name, says, by].filter(Boolean).join(". ") };
}

/// With `pictured` false it is a line of a plain list, for as long as none of
/// them has a picture.
export function thingTile(thing: Thing, on: boolean, pictured: boolean, open: () => void): HTMLButtonElement {
  const { key, name, have, worn, facts } = thing;
  const made = node("button", `fig${have === "no" ? " not" : ""}${pictured ? "" : " hat-line"}`);
  made.tabIndex = -1;
  made.dataset.key = key;
  made.setAttribute("aria-pressed", String(on));
  const art = pictured ? hatArt(thing, "fig-art") : node("span", "hat-tick");
  if (have === "yes") art.insertAdjacentHTML("beforeend", `<span class="fig-have">${icon("check")}</span>`);
  if (pictured && worn.length > 0) art.append(facesOn(worn));
  made.append(art, node("span", "fig-name", name), node("span", "fig-facts", facts));
  const { by, label } = inWords(thing);
  made.setAttribute("aria-label", label);
  made.title = [name, by].filter(Boolean).join("\n");
  made.onclick = open;
  return made;
}

/// `place` is said in place of what it adds, where a search found it by that.
export function hatThing(row: HatRow, sort: HatSort, place: string | null): Thing {
  const { id, name, picture, have, adds, worn } = row;
  const bonuses = adds[0]?.bonuses;
  // By a stat, only that one counts, for a hat that has it.
  const stat = HAT_STATS.find(([each]) => each === sort)?.[0];
  const said = bonuses && bonusText(stat && bonuses[stat] > 0 ? { critical: 0, armor: 0, speed: 0, elemental: 0, health: 0, critical_damage: 0, [stat]: bonuses[stat] } : bonuses);
  const missing = have === "no" && t("Missing ## a hat");
  const facts = [missing, place ?? said].filter(Boolean).join(" · ");
  const says = [have === "yes" && t("Collected ## a hat"), missing, place ?? said].filter(Boolean).join(". ");
  return { key: `hat-${id}`, name, picture, have, worn, facts, says };
}

/// The Skylanders that wear it, each a way to its own page in the drawer.
export function wearers(worn: UsedSkylander[], open: (figure: UsedSkylander) => void): HTMLElement {
  const who = node("div", "hat-worn");
  who.append(...worn.map((figure) => wearer(figure, () => open(figure))));
  return who;
}

function wearer(figure: UsedSkylander, open: () => void): HTMLElement {
  const made = node("button", "hat-who");
  made.dataset.file = figure.file;
  made.append(skylanderPicture(figure), node("span", "", figure.nickname ?? figure.name));
  made.title = figure.name;
  made.onclick = open;
  return made;
}

/// Whether the player has it, in words.
export function hatState({ have, saves }: HatRow): string {
  if (have === "yes") return t("Collected ## a hat");
  if (have === "unknown") return t("Omoio can't tell if you have it");
  // It may have been collected in a game whose saves can't be read.
  return saves.every(({ has }) => has !== null) ? t("Not collected yet") : t("Not in the saves Omoio can read");
}

/// What it adds, a line each, or by game where they don't agree. Empty for
/// one that adds nothing.
export function hatAdds({ adds }: HatRow): [string, string][] {
  if (adds.length === 0) return [];
  const [{ bonuses }] = adds;
  const same = adds.every((each) => HAT_STATS.every(([stat]) => each.bonuses[stat] === bonuses[stat]));
  if (!same) return adds.map((each) => [SKYLANDER_GAMES[each.game], bonusText(each.bonuses)]);
  return HAT_STATS.filter(([stat]) => bonuses[stat] > 0).map(([stat, label]) => [label, `+${bonuses[stat]}`]);
}

/// What each game's saves say of it, empty where none can tell.
export function hatSaves({ saves }: HatRow): [string, string][] {
  if (saves.every(({ has }) => has === null)) return [];
  const told = (has: boolean | null) => (has === null ? t("Omoio can't tell") : has ? t("Collected ## a hat") : t("Not collected yet"));
  return saves.map(({ game, has }) => [SKYLANDER_GAMES[game], told(has)]);
}

/// All there is to say of one hat, whichever game is chosen. `games` are the
/// ones to say where it is found in, in order. `facts` draws lines as for a
/// figure.
export function hatDetails(row: HatRow, games: SkylandersGame[], facts: (rows: [string, string][]) => HTMLElement, open: (figure: UsedSkylander) => void): HTMLElement[] {
  const { name, have, worn } = row;
  const top = hatArt(row, "fig-big");
  const body = node("div", "fig-body");
  const state = node("p", `fig-about hat-state ${have}`, hatState(row));
  if (have === "yes") state.insertAdjacentHTML("afterbegin", icon("check"));
  const places = games.map((game) => ({ game, found: whereFound("hat", game, row.id, { where: row.where[game] }) }));
  body.append(node("h2", "", name), state, ...whereParts(places));

  if (row.adds.length > 0) {
    const adds = hatAdds(row);
    body.append(node("h3", "", t("What it adds")), adds.length > 0 ? facts(adds) : node("p", "fig-note", t("No bonus")));
  }
  if (worn.length > 0) {
    body.append(node("h3", "", t("Worn by ## the Skylanders that wear a hat")), wearers(worn, open));
  }
  const saves = hatSaves(row);
  if (saves.length > 0) body.append(node("h3", "", t("In your saves")), facts(saves));
  return [top, body];
}
