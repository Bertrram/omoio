import type { CollectedHats, Find, InSaves, SkylanderFinds, SkylandersGame, UsedSkylander } from "../api";
import { list, plural, t } from "../language";
import { node } from "../menu/dom";
import { HAT_STATS, SKYLANDER_GAMES } from "../skylanders";
import { placeName, placeWords, whereFound } from "../where/where";
import { hatArt, wearers, type Have, type Thing } from "./hats";
import { icon } from "./icons";
import { whereParts } from "./whereParts";

/// Trap Team's trinkets and the Legendary Treasures of the games that have
/// them. Each belongs to one game, so they stand by game. The names and
/// pictures are the player's own copy's, and where each is found is
/// src/where's.

export type FindKind = "trinket" | "treasure";
export const FIND_KINDS: FindKind[] = ["trinket", "treasure"];
export type FindSort = "have" | "worn" | "name";

/// What stands for them in the rail, a bow and a chest, as HAT_ICON does.
export const FIND_ICONS: Record<FindKind, string> = {
  trinket:
    '<svg class="ico" viewBox="0 0 24 24" aria-hidden="true"><g fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><circle cx="12" cy="9" r="2.4"/><path d="M9.8 8 4.6 4.3C3.4 3.5 2 4.3 2 5.7v6.6c0 1.4 1.4 2.2 2.6 1.4L9.8 10"/><path d="m14.2 8 5.2-3.7C20.6 3.5 22 4.3 22 5.7v6.6c0 1.4-1.4 2.2-2.6 1.4L14.2 10"/><path d="M10.5 11 7 20.5"/><path d="m13.5 11 3.5 9.5"/></g></svg>',
  treasure:
    '<svg class="ico" viewBox="0 0 24 24" aria-hidden="true"><g fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M3 11V9a5 5 0 0 1 5-5h8a5 5 0 0 1 5 5v2"/><path d="M3 11h18v8a1 1 0 0 1-1 1H4a1 1 0 0 1-1-1Z"/><path d="M12 9.5v5"/></g></svg>',
};

interface Words {
  name: string;
  one: string;
  search: string;
  have: string;
  havent: string;
  yes: string;
  no: string;
  unknown: string;
  counted: (n: number, all: number) => string;
  many: (n: number) => string;
  /// What a save can't tell, for the games that is so of.
  untold: (games: string) => string;
  unsure: (games: string) => string;
  unread: (games: string) => string;
  noMatch: (query: string) => string;
  noneYet: string;
  noneMissing: string;
  cantTell: string;
  /// The games whose saves tell it.
  readFrom: string;
}

export const FIND_WORDS: Record<FindKind, Words> = {
  trinket: {
    name: t("Trinkets"),
    one: t("Trinket"),
    search: t("Try a trinket's name, a Skylander's or a shop."),
    have: t("Have ## the trinkets you have"),
    havent: t("Missing ## the trinkets you don't have"),
    yes: t("Collected ## a trinket"),
    no: t("Not collected yet ## a trinket"),
    unknown: t("Omoio can't tell if you have it"),
    counted: (n, all) => t("{n} of {all} collected ## trinkets", { n, all }),
    many: (n) => plural(n, "1 trinket", "{n} trinkets"),
    untold: (games) => t("Omoio can't see which trinkets you've collected in {games}, only the ones your Skylanders wear.", { games }),
    unsure: (games) => t("Omoio can't tell which trinkets are missing in {games}.", { games }),
    unread: (games) => t("Not every save from {games} could be read, so you may have more trinkets there.", { games }),
    noMatch: (query) => t("No trinkets match \"{query}\"", { query }),
    noneYet: t("No trinkets collected yet"),
    noneMissing: t("No trinket is missing"),
    cantTell: t("Omoio can't tell which trinkets you're missing"),
    readFrom: t("Omoio reads it from your saves in Trap Team."),
  },
  treasure: {
    name: t("Legendary Treasures"),
    one: t("Legendary Treasure"),
    search: t("Try a treasure's name, a level or a shop."),
    have: t("Found ## the treasures you have"),
    havent: t("Missing ## the treasures you don't have"),
    yes: t("Found ## a treasure"),
    no: t("Not found yet ## a treasure"),
    unknown: t("Omoio can't tell if you've found it"),
    counted: (n, all) => t("{n} of {all} found ## treasures", { n, all }),
    many: (n) => plural(n, "1 treasure", "{n} treasures"),
    untold: (games) => t("Omoio can't see which treasures you've found in {games}.", { games }),
    unsure: (games) => t("Omoio can't tell which treasures are missing in {games}.", { games }),
    unread: (games) => t("Not every save from {games} could be read, so you may have more treasures there.", { games }),
    noMatch: (query) => t("No treasures match \"{query}\"", { query }),
    noneYet: t("No treasures found yet"),
    noneMissing: t("No treasure is missing"),
    cantTell: t("Omoio can't tell which treasures you're missing"),
    readFrom: t("Omoio reads it from your saves in Trap Team, and in Giants on PS3."),
  },
};

export interface FindRow {
  kind: FindKind;
  game: SkylandersGame;
  find: Find;
  have: Have;
  worn: UsedSkylander[];
}

export interface FindGroup {
  kind: FindKind;
  game: SkylandersGame;
  rows: FindRow[];
  /// How many the player has, or null while any of them isn't known: half a
  /// count would read as the rest missing.
  had: number | null;
  saves: InSaves | null;
}

export const NO_FINDS: SkylanderFinds = { games: [], read_from: [], locked: [] };

const SETS = { trinket: "trinkets", treasure: "treasures" } as const;

export const findKey = ({ kind, game, find }: FindRow) => `${kind}-${game}-${find.id}`;

/// The games with any that were read, or the chosen one: those whose saves
/// tell most first, and then the newest.
export function findGroups(kind: FindKind, finds: SkylanderFinds, collected: CollectedHats[], used: UsedSkylander[], game: SkylandersGame | ""): FindGroup[] {
  const groups = finds.games.flatMap((each): FindGroup[] => {
    const all = each[SETS[kind]];
    if (!all?.length || (game && each.game !== game)) return [];
    const saves = collected.find((one) => one.game === each.game)?.[SETS[kind]] ?? null;
    const rows = all.map((find): FindRow => {
      const worn = kind === "trinket" ? used.filter((figure) => figure.trinket_id === find.id) : [];
      const have = worn.length > 0 || saves?.collected?.has.includes(find.id) ? "yes" : saves?.collected?.lacks.includes(find.id) ? "no" : "unknown";
      return { kind, game: each.game, find, have, worn };
    });
    // With a save unread there may be more of them.
    const had = !saves?.whole || rows.some(({ have }) => have === "unknown") ? null : rows.filter(({ have }) => have === "yes").length;
    return [{ kind, game: each.game, rows, had, saves }];
  });
  const tells = ({ had, saves }: FindGroup) => (had !== null ? 2 : saves?.collected ? 1 : 0);
  return groups.sort((a, b) => tells(b) - tells(a));
}

/// The games to read some from, for the chosen one or all. One that is
/// `missing` some may have them all of the other kind.
export function findSources(kind: FindKind, finds: SkylanderFinds, game: SkylandersGame | ""): SkylanderFinds["read_from"] {
  const lacks = (found: Find[] | null, missing: boolean) => found !== null && (missing ? found.some(({ picture }) => !picture) : found.length === 0);
  return finds.read_from.filter(({ title, missing }) => finds.games.some((each) => (!game || each.game === game) && isNamed(title, each.game) && lacks(each[SETS[kind]], missing)));
}

/// The newest game left out of those for its encrypted disc image.
export function findLocked(kind: FindKind, { games, locked }: SkylanderFinds, game: SkylandersGame | ""): string | null {
  return locked.find((title) => games.some((each) => each[SETS[kind]]?.length === 0 && (!game || each.game === game) && isNamed(title, each.game))) ?? null;
}

/// By Omoio's own name for each, "Skylanders Giants" (figures.rs), never the
/// title on the disc.
const isNamed = (title: string, game: SkylandersGame) => title.endsWith(SKYLANDER_GAMES[game]);

export function sortFinds(rows: FindRow[], sort: FindSort): FindRow[] {
  const rank = ({ have, worn }: FindRow) => (sort === "name" ? 0 : sort === "worn" ? worn.length : ["no", "unknown", "yes"].indexOf(have));
  return [...rows].sort((a, b) => rank(b) - rank(a) || a.find.name.localeCompare(b.find.name));
}

/// What a search looks through.
export function findSays({ kind, game, find, worn }: FindRow): string[] {
  return [find.name, ...placeWords(kind, game, find.id, find), ...worn.flatMap((figure) => [figure.name, figure.nickname ?? ""])];
}

/// "5 of 21 found", or how many there are and how many of them the player is
/// known to have.
export function findCount({ kind, rows, had }: FindGroup): string {
  const words = FIND_WORDS[kind];
  return had !== null ? words.counted(had, rows.length) : words.many(rows.length);
}

/// The same for several games, only how many there are, as not every save
/// tells.
export function findsCount(kind: FindKind, groups: FindGroup[]): string {
  if (groups.length === 1) return findCount(groups[0]);
  const all = groups.reduce((sum, { rows }) => sum + rows.length, 0);
  return all > 0 ? FIND_WORDS[kind].many(all) : "";
}

/// What isn't known of them in these games, a sentence for each reason.
export function findNote(kind: FindKind, groups: FindGroup[]): string {
  const { untold, unsure, unread } = FIND_WORDS[kind];
  const left = groups.filter(({ had }) => had === null);
  const said = (which: (group: FindGroup) => boolean, say: (games: string) => string) => {
    const games = left.filter(which).map(({ game }) => SKYLANDER_GAMES[game]);
    return games.length > 0 ? [say(list(games))] : [];
  };
  return [
    ...said(({ saves }) => !saves?.collected, untold),
    ...said(({ saves }) => !!saves?.collected && saves.whole, unsure),
    ...said(({ saves }) => !!saves?.collected && !saves.whole, unread),
  ].join(" ");
}

export function findThing(row: FindRow): Thing {
  const { kind, game, find, have, worn } = row;
  const place = placeName(kind, game, find.id, find);
  const missing = have === "no" && t("Missing ## a trinket or treasure");
  const facts = [missing, place].filter(Boolean).join(" · ");
  const says = [have === "yes" && FIND_WORDS[kind].yes, missing, place].filter(Boolean).join(". ");
  return { key: findKey(row), name: find.name, picture: find.picture, have, worn, facts, says };
}

/// SWAP Force's treasures add to more than its hats do. One the reader has a
/// newer word for is left out.
const STATS = new Map<string, string>([
  ...HAT_STATS,
  ["luck", t("Luck")],
  ["gold", t("Gold")],
  ["experience", t("Experience")],
  ["pickup_range", t("Pickup range")],
  ["food", t("Food")],
  ["ranged_armor", t("Ranged armor")],
  ["melee_armor", t("Melee armor")],
  ["elemental_strength", t("Elemental strength")],
  ["elemental_armor", t("Elemental armor")],
  ["elemental_luck", t("Elemental luck")],
  ["elemental_food", t("Elemental food")],
]);

/// Whether the player has it, in words.
export const findState = ({ kind, have }: FindRow): string => ({ yes: FIND_WORDS[kind].yes, no: FIND_WORDS[kind].no, unknown: FIND_WORDS[kind].unknown })[have];

/// What it adds, a line each.
export const findAdds = ({ find }: FindRow): [string, string][] => find.adds.flatMap(({ stat, amount }) => (STATS.has(stat) ? [[STATS.get(stat)!, `+${amount}`]] : []));

/// All there is to say of one, in the drawer. `facts` draws lines as for a
/// figure.
export function findDetails(row: FindRow, facts: (rows: [string, string][]) => HTMLElement, open: (figure: UsedSkylander) => void): HTMLElement[] {
  const { kind, game, find, have, worn } = row;
  const words = FIND_WORDS[kind];
  const top = hatArt({ picture: find.picture, have }, "fig-big");
  const body = node("div", "fig-body");
  const state = node("p", `fig-about hat-state ${have}`, findState(row));
  if (have === "yes") state.insertAdjacentHTML("afterbegin", icon("check"));
  body.append(
    node("h2", "", find.name),
    node("p", "fig-about", `${words.one} · ${SKYLANDER_GAMES[game]}`),
    state,
    ...whereParts([{ game, found: whereFound(kind, game, find.id, find) }], false)
  );
  const adds = findAdds(row);
  if (adds.length > 0) body.append(node("h3", "", t("What it adds on show")), facts(adds));
  if (worn.length > 0) body.append(node("h3", "", t("Worn by ## the Skylanders that wear a trinket")), wearers(worn, open));
  return [top, body];
}
