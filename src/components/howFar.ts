import type { SkylandersGame } from "../api";
import { list, t } from "../language";
import { node } from "../menu/dom";
import { SKYLANDER_GAMES } from "../skylanders";
import { icon } from "./icons";

/// How complete the player's collection is, a line for each game whose saves
/// tell. A press on a count opens that list at what is missing.

export interface Far {
  name: string;
  had: number;
  all: number;
  open: () => void;
}

/// Null while no game tells anything, so that is never taken for nothing had.
export function howFar(games: { game: SkylandersGame; counts: Far[] }[]): HTMLElement | null {
  const told = games.filter(({ counts }) => counts.length > 0);
  if (told.length === 0) return null;
  const all = node("section", "far");
  all.append(node("h2", "fig-label", t("How far you are")));
  for (const { game, counts } of told) {
    const line = node("div", "far-game");
    const cells = node("div", "far-counts");
    cells.append(...counts.map((count) => cell(game, count)));
    line.append(node("h3", "", SKYLANDER_GAMES[game]), cells);
    all.append(line);
  }
  const untold = games.filter(({ counts }) => counts.length === 0).map(({ game }) => SKYLANDER_GAMES[game]);
  if (untold.length > 0) all.append(node("p", "far-note", t("Omoio can't see it in your saves from {games}.", { games: list(untold) })));
  return all;
}

function cell(game: SkylandersGame, { name, had, all, open }: Far): HTMLElement {
  const made = node("button", "far-count");
  made.dataset.key = `far-${game}-${name}`;
  const count = node("span", "far-n", t("{n} of {all}", { n: had, all }));
  if (had >= all) count.insertAdjacentHTML("afterbegin", icon("check"));
  const bar = node("span", "tro-bar");
  const fill = node("span", "");
  fill.style.width = `${(had / all) * 100}%`;
  bar.append(fill);
  made.append(node("span", "far-name", name), count, bar);
  made.setAttribute("aria-label", `${SKYLANDER_GAMES[game]}, ${name}: ${count.textContent}`);
  made.onclick = open;
  return made;
}
