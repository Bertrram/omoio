import type { SkylandersGame } from "./api";

/// Which figures are of the Skylanders game being played and which of the
/// ones before it, for a player who wants the two apart in the portal menu.

/// In the order they came out (`Game` in src-tauri/src/core/figures.rs).
const YEARS: SkylandersGame[] = ["spyro", "giants", "swapforce", "trapteam", "superchargers", "imaginators"];

/// The game that has none before it, so nothing to tell apart.
export const FIRST_GAME = YEARS[0];

/// The game something made of several figures counts as: the oldest of
/// theirs, so a swapper is of this game only when both halves are. `null`
/// when Omoio doesn't know one of them.
export function gameOfAll(games: (SkylandersGame | null | undefined)[]): SkylandersGame | null {
  const years = games.map((game) => (game ? YEARS.indexOf(game) : -1));
  return years.includes(-1) ? null : (YEARS[Math.min(...years)] ?? null);
}

/// Whether a figure is of `playing`. One Omoio doesn't know is, so it never
/// goes missing.
export function isOf(playing: SkylandersGame, game: SkylandersGame | null): boolean {
  return game === null || game === playing;
}

export function isBefore(playing: SkylandersGame, game: SkylandersGame | null): boolean {
  return game !== null && YEARS.indexOf(game) < YEARS.indexOf(playing);
}

/// `all` by game, the newest game first, each in the order they came in.
export function byGame<T>(all: T[], gameOf: (each: T) => SkylandersGame | null): { game: SkylandersGame; all: T[] }[] {
  return [...YEARS]
    .reverse()
    .map((game) => ({ game, all: all.filter((each) => gameOf(each) === game) }))
    .filter((group) => group.all.length > 0);
}
