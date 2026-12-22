import type { Game } from "./api";

/// Play time and when a game was last played, in the words a person would
/// use, and the library's two orders by them.

export function playTimeText(seconds: number): string {
  const minutes = Math.floor(seconds / 60);
  if (minutes < 1) return "under a minute";
  if (minutes < 60) return `${minutes} min`;
  const over = minutes % 60;
  return `${Math.floor(minutes / 60)} h${over ? ` ${over} min` : ""}`;
}

/// "today", "3 days ago" or "4 October", to go after "Played".
export function whenText(then: Date): string {
  const today = new Date();
  const days = Math.round(
    (new Date(today.toDateString()).getTime() - new Date(then.toDateString()).getTime()) / 86_400_000
  );
  if (days <= 0) return "today";
  if (days === 1) return "yesterday";
  if (days < 7) return `${days} days ago`;
  const year = then.getFullYear() === today.getFullYear() ? undefined : "numeric";
  return then.toLocaleDateString(undefined, { day: "numeric", month: "long", year });
}

/// `null` for a game never played in Omoio.
export function playedText(game: Game): string | null {
  if (!game.last_played) return null;
  return `Play time ${playTimeText(game.played_seconds)} · Last played ${whenText(new Date(game.last_played * 1000))}`;
}

/// How the library is sorted: as it always was, or by play.
export type LibrarySort = "usual" | "last" | "most";

export function byPlay(sort: LibrarySort): (a: Game, b: Game) => number {
  return (a, b) => {
    if (sort === "last") return b.last_played - a.last_played;
    if (sort === "most") return b.played_seconds - a.played_seconds;
    return 0;
  };
}
