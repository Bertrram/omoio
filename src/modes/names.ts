import type { DailyRule, Mode, RunEnd, SkylandersGame } from "../api";

/// The game modes in words, for the menu, a game's page and Big Picture.
export const MODES: { mode: Mode; name: string; line: string; shape: string }[] = [
  {
    mode: "unboxing",
    name: "Unboxing",
    line: "Start with three. Each chapter opens a pack to pick one more from.",
    shape: `<path d="M12 2.5 21 7v10l-9 4.5L3 17V7z" fill="currentColor" opacity=".35"/><path d="M12 2.5 21 7v10l-9 4.5L3 17V7zM3 7l9 4.5L21 7M12 11.5v10M7.5 4.8l9 4.5v4" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linejoin="round"/>`,
  },
  {
    mode: "last_standing",
    name: "Last one standing",
    line: "A drawn team plays the game. Who falls is out.",
    shape: `<path d="M6 2.5v19" stroke="currentColor" stroke-width="2.4" stroke-linecap="round"/><path d="M6 4h13l-3.4 4.5L19 13H6z" fill="currentColor"/>`,
  },
  {
    mode: "surprise",
    name: "Surprise",
    line: "You never know who is next. Nobody is lost.",
    shape: `<path d="M7.5 8.2a4.6 4.6 0 1 1 6.9 4c-1.6 1-2.4 1.8-2.4 3.6" fill="none" stroke="currentColor" stroke-width="2.8" stroke-linecap="round"/><circle cx="12" cy="20" r="1.9" fill="currentColor"/>`,
  },
  {
    mode: "one_element",
    name: "One element",
    line: "The whole game with one element only.",
    shape: `<path d="M12 2c1 4 6 6.5 6 12a6 6 0 0 1-12 0c0-2.6 1.3-4 2.5-5 0 2 .8 3.3 2 3.8C10 9 10.8 5 12 2z" fill="currentColor"/>`,
  },
  {
    mode: "daily",
    name: "Daily three",
    line: "Three Skylanders and a rule, the same for everyone today.",
    shape: `<rect x="3.5" y="5" width="17" height="15.5" rx="2" fill="none" stroke="currentColor" stroke-width="2"/><path d="M3.5 10h17M8 2.5v4M16 2.5v4" stroke="currentColor" stroke-width="2" stroke-linecap="round"/><circle cx="8" cy="15" r="1.5" fill="currentColor"/><circle cx="12" cy="15" r="1.5" fill="currentColor"/><circle cx="16" cy="15" r="1.5" fill="currentColor"/>`,
  },
];

export const RULES: Record<DailyRule, string> = {
  in_order: "Play them in the order they were drawn.",
  no_going_back: "No going back. Once another is on, the one before waits until the chapter is done.",
  blind: "Blind. You see the next one only when you need it.",
  take_turns: "Take turns. Whoever finished a chapter sits out the next.",
  second_chance: "Second chance. The first fall doesn't count.",
  half_hour: "Half an hour. Most chapters in 30 minutes.",
};

export const ENDS: Record<RunEnd, string> = {
  nobody_left: "Nobody left",
  finished: "Finished the game",
  stopped: "Ended",
  time_up: "Time's up",
};

export const GAME_NAMES: Record<SkylandersGame, string> = {
  spyro: "Spyro's Adventure",
  giants: "Giants",
  swapforce: "SWAP Force",
  trapteam: "Trap Team",
  superchargers: "SuperChargers",
  imaginators: "Imaginators",
};

/// A day counted from 1 January 1970, as people write it.
export function dayWords(day: number): string {
  return new Date(day * 86_400_000).toLocaleDateString(undefined, { day: "numeric", month: "long", year: "numeric", timeZone: "UTC" });
}
