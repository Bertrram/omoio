import type { Game } from "./api";
import { capital, locale, number, t } from "./language";

/// Play time and when a game was last played, in the words a person would
/// use, and the library's two orders by them.

export function playTimeText(seconds: number): string {
  const minutes = Math.floor(seconds / 60);
  if (minutes < 1) return t("under a minute");
  if (minutes < 60) return t("{n} min", { n: minutes });
  return t("{n} h", { n: number(minutes / 60, 1) });
}

/// "today", "Sunday" or "4 October", to go after "Played", in Omoio's own
/// language, whatever Windows speaks.
export function whenText(then: Date): string {
  const today = new Date();
  const days = Math.round(
    (new Date(today.toDateString()).getTime() - new Date(then.toDateString()).getTime()) / 86_400_000
  );
  if (days <= 0) return t("today");
  if (days === 1) return t("yesterday");
  if (days < 7) return then.toLocaleDateString(locale, { weekday: "long" });
  const year = then.getFullYear() === today.getFullYear() ? undefined : "numeric";
  return then.toLocaleDateString(locale, { day: "numeric", month: "long", year });
}

/// "Today", standing on its own.
export function whenLabel(seconds: number): string {
  return capital(whenText(new Date(seconds * 1000)));
}

/// "4 Nov, 22:43": a session or a copy among others of the same day, with
/// the year when it isn't this one.
export function momentText(seconds: number): string {
  if (Number.isNaN(seconds)) return "";
  const then = new Date(seconds * 1000);
  return then.toLocaleString(locale, {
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
  return game.played_seconds >= 60 ? t("Before Omoio") : never;
}

/// `null` for a game never played.
export function playedText(game: Game): string | null {
  if (!game.last_played) return game.played_seconds >= 60 ? t("Play time {time}", { time: playTimeText(game.played_seconds) }) : null;
  return t("Play time {time} · Last played {when}", { time: playTimeText(game.played_seconds), when: whenText(new Date(game.last_played * 1000)) });
}

export type LibrarySort = "last" | "most" | "name" | "added";

export const LIBRARY_SORTS: { value: LibrarySort; label: string }[] = [
  { value: "last", label: t("Last played") },
  { value: "most", label: t("Most played") },
  { value: "name", label: t("Name") },
  { value: "added", label: t("Added") },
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
