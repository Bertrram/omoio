import type { DailyRule, Group, Mode, RunEnd, SkylandersGame } from "../api";
import type { IconName } from "../components/icons";
import { locale, t } from "../language";

/// The game modes in words, for the menu, a game's page and Big Picture.
export const MODES: { mode: Mode; name: string; line: string; icon: IconName }[] = [
  {
    mode: "unboxing",
    name: t("Unboxing"),
    line: t("Start with three. Each chapter opens a pack to pick one more from."),
    icon: "package",
  },
  {
    mode: "last_standing",
    name: t("Last one standing"),
    line: t("A team you draw or pick plays the game. Whoever falls is out."),
    icon: "shield",
  },
  {
    mode: "surprise",
    name: t("Surprise"),
    line: t("You never know who is next. Nobody is lost."),
    icon: "gift",
  },
  {
    mode: "one_element",
    name: t("One element"),
    line: t("The whole game with one element only."),
    icon: "flame",
  },
  {
    mode: "daily",
    name: t("Daily three"),
    line: t("Three Skylanders and a rule, the same for everyone today."),
    icon: "calendar-days",
  },
];

/// What starting the game without the mode that is on does to it.
export const MODE_KEEPS = t("Play normally and it waits for you, with nothing lost.");

export const RULES: Record<DailyRule, string> = {
  in_order: t("Play them in the order they were drawn."),
  no_going_back: t("No going back. Once another is on, the one before waits until the chapter is done."),
  blind: t("Blind. You see the next one only when you need it."),
  take_turns: t("Take turns. Whoever finished a chapter sits out the next."),
  second_chance: t("Second chance. The first fall doesn't count."),
  half_hour: t("Half an hour. Most chapters in 30 minutes."),
};

/// Who can be drawn, as a clause of its own in the sentence that sets a mode up.
export const ONLY: Record<Group, string> = {
  giants: t("Only Giants are drawn"),
  swappers: t("Only swappers are drawn"),
  trap_masters: t("Only Trap Masters are drawn"),
  superchargers: t("Only SuperChargers are drawn"),
  senseis: t("Only Senseis are drawn"),
};

export const ENDS: Record<RunEnd, string> = {
  nobody_left: t("Nobody left"),
  finished: t("Finished the game"),
  stopped: t("Ended"),
  time_up: t("Time's up"),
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
  return new Date(day * 86_400_000).toLocaleDateString(locale, { day: "numeric", month: "long", year: "numeric", timeZone: "UTC" });
}
