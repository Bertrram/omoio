import type { Game } from "./api";

/// Play time and when a game was last played, in the words a person would
/// use, and the library's two orders by them.

export function playTimeText(seconds: number): string {
  const minutes = Math.floor(seconds / 60);
  if (minutes < 1) return "under a minute";
  if (minutes < 60) return `${minutes} min`;
  return `${(minutes / 60).toFixed(1)} h`;
}

/// "today", "Sunday" or "4 October", to go after "Played". In English like
/// the rest of Omoio, whatever Windows speaks.
export function whenText(then: Date): string {
  const today = new Date();
  const days = Math.round(
    (new Date(today.toDateString()).getTime() - new Date(then.toDateString()).getTime()) / 86_400_000
  );
  if (days <= 0) return "today";
  if (days === 1) return "yesterday";
  if (days < 7) return then.toLocaleDateString("en-GB", { weekday: "long" });
  const year = then.getFullYear() === today.getFullYear() ? undefined : "numeric";
  return then.toLocaleDateString("en-GB", { day: "numeric", month: "long", year });
}

/// "Today", standing on its own.
export function whenLabel(seconds: number): string {
  const text = whenText(new Date(seconds * 1000));
  return text[0].toUpperCase() + text.slice(1);
}

/// "4 Nov, 22:43": a session or a copy among others of the same day, with
/// the year when it isn't this one.
export function momentText(seconds: number): string {
  if (Number.isNaN(seconds)) return "";
  const then = new Date(seconds * 1000);
  return then.toLocaleString("en-GB", {
    day: "numeric",
    month: "short",
    year: then.getFullYear() === new Date().getFullYear() ? undefined : "numeric",
    hour: "2-digit",
    minute: "2-digit",
  });
}

/// When a game was last played, standing on its own. Play time brought over
/// from an old emulator comes without a day.
export function lastLabel(game: Game, never: string): string {
  if (game.last_played) return whenLabel(game.last_played);
  return game.played_seconds >= 60 ? "Before Omoio" : never;
}

/// `null` for a game never played.
export function playedText(game: Game): string | null {
  if (!game.last_played) return game.played_seconds >= 60 ? `Play time ${playTimeText(game.played_seconds)}` : null;
  return `Play time ${playTimeText(game.played_seconds)} · Last played ${whenText(new Date(game.last_played * 1000))}`;
}

export type LibrarySort = "last" | "most" | "name" | "added";

export const LIBRARY_SORTS: { value: LibrarySort; label: string }[] = [
  { value: "last", label: "Last played" },
  { value: "most", label: "Most played" },
  { value: "name", label: "Name" },
  { value: "added", label: "Added" },
];

/// Games never played come last, by name, as do ties. "added" leaves them as
/// the library has them, the order they came in.
export function byPlay(sort: LibrarySort): (a: Game, b: Game) => number {
  if (sort === "added") return () => 0;
  return (a, b) => {
    const played =
      sort === "last" ? b.last_played - a.last_played : sort === "most" ? b.played_seconds - a.played_seconds : 0;
    return played || a.title.localeCompare(b.title);
  };
}
