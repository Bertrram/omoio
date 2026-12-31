import type { SkylandersGame } from "../api";
import { t } from "../language";
import { node } from "../menu/dom";
import { SKYLANDER_GAMES } from "../skylanders";
import type { Found } from "../where/where";

/// "Where to find it" in the drawer: every way to get a thing, by game. The
/// game isn't named for a thing that is in one alone.
export function whereParts(games: { game: SkylandersGame; found: Found[] }[], named = true): HTMLElement[] {
  const known = games.filter(({ found }) => found.length > 0);
  if (known.length === 0) return [];
  const all = node("div", "fig-where");
  for (const { game, found } of known) {
    const one = node("section", "");
    if (named) one.append(node("h4", "", SKYLANDER_GAMES[game]));
    for (const { level, lines } of found) {
      if (level) one.append(node("p", "fig-level", level));
      if (lines.length > 0) one.append(node("p", "", lines.join(" ")));
    }
    all.append(one);
  }
  return [node("h3", "", t("Where to find it")), all];
}
