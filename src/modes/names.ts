import type { DailyRule, Mode, RunEnd, SkylandersGame } from "../api";
import type { IconName } from "../components/icons";

/// The game modes in words, for the menu, a game's page and Big Picture.
export const MODES: { mode: Mode; name: string; line: string; icon: IconName }[] = [
  {
    mode: "unboxing",
    name: "Unboxing",
    line: "Start with three. Each chapter opens a pack to pick one more from.",
    icon: "package",
  },
  {
    mode: "last_standing",
    name: "Last one standing",
    line: "A drawn team plays the game. Whoever falls is out.",
    icon: "shield",
  },
  {
    mode: "surprise",
    name: "Surprise",
    line: "You never know who is next. Nobody is lost.",
    icon: "gift",
  },
  {
    mode: "one_element",
    name: "One element",
    line: "The whole game with one element only.",
    icon: "flame",
  },
  {
    mode: "daily",
    name: "Daily three",
    line: "Three Skylanders and a rule, the same for everyone today.",
    icon: "calendar-days",
  },
];

/// What starting the game without the mode that is on does to it.
export const MODE_KEEPS = "Play normally and it waits for you, with nothing lost.";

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
  return new Date(day * 86_400_000).toLocaleDateString("en-GB", { day: "numeric", month: "long", year: "numeric", timeZone: "UTC" });
}
