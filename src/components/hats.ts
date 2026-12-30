import type { HatBonuses, SkylanderHats, SkylandersGame, UsedSkylander } from "../api";
import { node } from "../menu/dom";
import { bonusText, HAT_STATS, SKYLANDER_GAMES, skylanderPicture, type HatStat } from "../skylanders";
import { t } from "../language";

/// Every hat Omoio has read, a line each: what it adds, a stat to a column,
/// and which of the player's figures wear it.

export type HatSort = "worn" | "name" | HatStat;

export const HAT_SORTS: [HatSort, string][] = [["worn", t("Worn by yours")], ["name", t("Name")], ...HAT_STATS];

/// Omoio's own drawing, in the manner of icons.ts. The games' hats have no
/// pictures here.
export const HAT_ICON =
  '<svg class="ico" viewBox="0 0 24 24" aria-hidden="true"><g fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M2 17.5c2.2 2.3 6 3.3 10 3.3s7.8-1 10-3.3"/><path d="M6.3 18.6 5.5 5.2c-.1-1.2 2.8-2 6.5-2s6.6.8 6.5 2l-.8 13.4"/><path d="M5.9 13.2c1.5.8 3.7 1.2 6.1 1.2s4.6-.4 6.1-1.2"/></g></svg>';

export interface HatRow {
  id: number;
  name: string;
  /// What it adds, and in which game. Null for one worn and not read.
  bonuses: HatBonuses | null;
  from: SkylandersGame | null;
  /// Where another game gives it something else.
  others: { game: SkylandersGame; bonuses: HatBonuses }[];
  worn: UsedSkylander[];
}

/// The hats of `game`, or of every game when none is chosen or none of the
/// chosen one's have been read.
export function hatRows({ hats }: SkylanderHats, used: UsedSkylander[], game: SkylandersGame | ""): HatRow[] {
  const only = hats.some(({ read }) => read.some((each) => each.game === game)) ? game : "";
  const wearing = (id: number) => used.filter((figure) => figure.hat_id === id);
  const rows = hats.flatMap(({ id, name, read }): HatRow[] => {
    const shown = only ? read.find((each) => each.game === only) : read[0];
    if (!shown) return [];
    const others = read.filter(({ bonuses }) => HAT_STATS.some(([stat]) => bonuses[stat] !== shown.bonuses[stat]));
    return [{ id, name, bonuses: shown.bonuses, from: shown.game, others, worn: wearing(id) }];
  });
  // One a figure wears is there also when no game read has it.
  const unread = new Map(used.flatMap(({ hat_id: id, hat }) => (id !== null && hat !== null && !hats.some((each) => each.id === id) ? [[id, hat] as const] : [])));
  return [...rows, ...[...unread].map(([id, name]): HatRow => ({ id, name, bonuses: null, from: null, others: [], worn: wearing(id) }))];
}

/// The most first, and by name where two are the same.
export function sortHats(rows: HatRow[], sort: HatSort): HatRow[] {
  const rank = ({ worn, bonuses }: HatRow) => (sort === "name" ? 0 : sort === "worn" ? worn.length : (bonuses?.[sort] ?? -1));
  return [...rows].sort((a, b) => rank(b) - rank(a) || a.name.localeCompare(b.name));
}

/// The games the numbers are from, the newest first.
export function hatsFrom(rows: HatRow[], games: SkylandersGame[]): string {
  return games.filter((game) => rows.some(({ from }) => from === game)).reverse().map((game) => SKYLANDER_GAMES[game]).join(", ");
}

function wearer(figure: UsedSkylander, on: boolean, open: () => void): HTMLElement {
  const made = node("button", "hat-who");
  made.setAttribute("aria-pressed", String(on));
  made.dataset.file = figure.name;
  made.append(skylanderPicture(figure), node("span", "", figure.nickname ?? figure.name));
  made.title = figure.name;
  made.onclick = open;
  return made;
}

export function hatTable(rows: HatRow[], sort: HatSort, opened: (figure: UsedSkylander) => boolean, open: (figure: UsedSkylander) => void): HTMLElement {
  const table = node("table", "hats");
  const columns = rows.some(({ bonuses }) => bonuses) ? HAT_STATS : [];
  const head = node("tr", "");
  const column = (label: string, on: boolean, order: "ascending" | "descending") => {
    const cell = node("th", on ? "on" : "", label);
    cell.scope = "col";
    if (on) cell.setAttribute("aria-sort", order);
    head.append(cell);
  };
  column(t("Hat"), false, "ascending");
  for (const [stat, label] of columns) column(label, sort === stat, "descending");
  const top = node("thead", "");
  top.append(head);

  const body = node("tbody", "");
  for (const { id, name, bonuses, from, others, worn } of rows) {
    const line = node("tr", "");
    line.dataset.key = `hat-${id}`;
    const about = node("th", "");
    about.scope = "row";
    about.append(node("span", "hat-name", name));
    if (from && others.length > 0) {
      const said = [t("From {game}", { game: SKYLANDER_GAMES[from] }), ...others.map((other) => t("In {game}: {bonuses}", { game: SKYLANDER_GAMES[other.game], bonuses: bonusText(other.bonuses) }))];
      about.append(node("span", "hat-other", said.join(" · ")));
    }
    if (worn.length > 0) {
      const who = node("span", "hat-worn");
      who.append(...worn.map((figure) => wearer(figure, opened(figure), () => open(figure))));
      about.append(who);
    }
    line.append(about);
    for (const [stat] of columns) {
      const adds = bonuses?.[stat];
      line.append(node("td", `${adds ? "" : "none"}${sort === stat ? " on" : ""}`, adds ? `+${adds}` : bonuses ? "–" : ""));
    }
    body.append(line);
  }
  table.append(top, body);
  return table;
}
