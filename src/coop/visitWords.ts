import type { Console } from "../api";
import type { FromHost, Phase, Turn, Way, Why } from "./types";
import { t } from "../language";
import { clock } from "./words";

/// What the friend's window knows of the game on the host's PC, and every
/// sentence it says about it. Nothing in here touches the page.

export type Ended = Why | "lost" | "stranger" | "broken";

export interface Visit {
  /// Names as they may be shown, once the host has said them.
  host: string | null;
  title: string;
  console: Console | null;
  way: Way | null;
  /// This player can bring what they have saved into the game.
  figures: boolean;
  turn: Turn;
  phase: Phase;
  /// Whether there is a picture, and whether the connection ever was.
  picture: boolean;
  met: boolean;
  /// The host's Omoio has given up on the picture, though the game goes on.
  gaveUp: boolean;
  /// Seconds left of waiting for a line that is gone.
  back: number | null;
  /// Whether this window is in front, and a pad or keyboard is there to play
  /// with.
  front: boolean;
  pad: boolean;
  ended: Ended | null;
  /// The player can leave and come back without a new code.
  keeps: boolean;
}

export const start: Visit = {
  host: null,
  title: "",
  console: null,
  way: null,
  figures: false,
  turn: "host",
  phase: "waiting",
  picture: false,
  met: false,
  gaveUp: false,
  back: null,
  front: true,
  pad: true,
  ended: null,
  keeps: false,
};

/// The visit after the host has said `word`. What isn't for this window
/// leaves it as it was.
export function after(visit: Visit, word: FromHost): Visit {
  switch (word.t) {
    case "welcome":
      return { ...visit, met: true, host: shownText(word.name, 24) || t("Friend"), title: shownText(word.title, 120), console: word.console };
    case "plays":
      return word.way === "two" || word.way === "turns" ? { ...visit, way: word.way, figures: word.figures === true } : visit;
    case "phase":
      return ["waiting", "playing", "menu", "hidden", "away", "ending"].includes(word.now) ? { ...visit, phase: word.now, gaveUp: visit.gaveUp && word.now !== "waiting" } : visit;
    case "no-picture":
      return { ...visit, gaveUp: true };
    case "turn":
      return word.now === "host" || word.now === "friend" ? { ...visit, turn: word.now } : visit;
    case "bye":
      return { ...visit, ended: word.why };
    default:
      return visit;
  }
}

/// Text from the host's PC as it may be shown, by the rules of `shown` and
/// `unseen` in src-tauri/src/core/coop/mod.rs: nothing that can't be seen or
/// turns the writing round.
function shownText(text: unknown, most: number): string {
  if (typeof text !== "string") return "";
  const clean = text
    .slice(0, most * 16)
    .replace(/[\p{Cc}\p{Default_Ignorable_Code_Point}\u2028\u2029\u2800\ufff9-\ufffb]/gu, "")
    .trimStart();
  return [...clean].slice(0, most).join("").trimEnd();
}

/// What stands over the picture, and the button under it.
export interface Over {
  title: string;
  line?: string;
  button?: string;
}

export function over(visit: Visit): Over | null {
  if (visit.ended) return { title: endedWords(visit.ended, visit.host), button: t("Close") };
  if (visit.back !== null) return { title: visit.back > 60 ? t("Lost the connection. Trying again, {time}", { time: clock(visit.back) }) : t("Lost the connection. Trying again, {back} s", { back: visit.back }), button: t("Leave") };
  if (!visit.met) return { title: t("Connecting") };
  const host = visit.host ?? t("Your friend");
  if (visit.phase === "ending") return { title: t("{host} is stopping the game", { host }) };
  if (visit.phase === "waiting") return { title: t("Waiting for {host} to start the game", { host }), line: placeWords(visit.way) };
  if (visit.gaveUp) return { title: t("{host}'s PC can't send the picture any more", { host }), line: t("Ask {host} to start the game again.", { host }) };
  if (!visit.picture) return { title: t("{host} is starting the game", { host }), line: placeWords(visit.way) };
  if (!visit.front) return { title: t("Click here to play") };
  if (visit.phase === "menu") return { title: t("{host} is in a menu", { host }) };
  if (visit.phase === "hidden") return { title: t("{host} has the game off the screen for now", { host }) };
  if (visit.phase === "away") return { title: t("{host} is in another window for now", { host }) };
  if (!visit.pad) return { title: t("Your controller is out. Plug it in again.") };
  return null;
}

function endedWords(ended: Ended, host: string | null): string {
  switch (ended) {
    case "game-ended":
      return host ? t("{host} stopped the game.", { host }) : t("Your friend stopped the game.");
    case "failed":
      return host ? t("The game stopped on {host}'s PC.", { host }) : t("The game stopped on your friend's PC.");
    case "lost":
      return host ? t("Lost the connection to {host}. Ask for a new code.", { host }) : t("Lost the connection to your friend. Ask for a new code.");
    case "stranger":
      return t("The PC that answered isn't your friend's. Ask for a new code.");
    case "broken":
      return t("Omoio couldn't open the picture. Ask for a new code and join again.");
    default:
      return host ? t("{host} ended your visit.", { host }) : t("Your friend ended your visit.");
  }
}

function placeWords(way: Way | null): string | undefined {
  if (way === "two") return t("You are player 2.");
  if (way === "turns") return t("You take turns with one controller.");
}

export function barWords(visit: Visit): string {
  if (!visit.host) return t("Playing on a friend's PC");
  return [t("Playing on {host}'s PC", { host: visit.host ?? t("Your friend") }), visit.title].filter(Boolean).join(" · ");
}

/// Whose turn it is, or which player this one is, once the game is there.
export function turnWords(visit: Visit): string {
  if (visit.ended || visit.phase === "waiting" || visit.phase === "ending" || !visit.way) return "";
  if (visit.way === "two") return t("Player 2");
  return visit.turn === "friend" ? t("Your turn") : t("{host} has the controller", { host: visit.host ?? t("Your friend") });
}

/// What is said for a moment when the turn changes or play begins. `joins` is
/// how player 2 gets into this game, where that takes more than any button.
export function turnNote(visit: Visit, joins: string | null): string {
  if (visit.way === "two") return joins ? `${t("You are player 2.")} ${joins}` : t("You are player 2. Press a button to join in.");
  return visit.turn === "friend" ? t("Your turn") : t("{host} has the controller.", { host: visit.host ?? t("Your friend") });
}

/// Over this it is said, since it is felt.
export const SLOW = 100;

export function delayWords(ms: number | null): string {
  if (ms === null) return "";
  return ms > SLOW ? t("Slow, {ms} ms", { ms }) : `${ms} ms`;
}

/// Under the question whether to leave.
export function leaveWords({ host, keeps, phase }: Visit): string {
  // Before the game there is nothing to come back into yet.
  if (phase === "waiting") return t("You need a new code to come back.");
  const goesOn = host ? t("{host} plays on.", { host }) : t("Your friend plays on.");
  return `${goesOn} ${keeps ? t("You can ask to join again while the game runs.") : t("You need a new code to come back.")}`;
}

export type Pick = "back" | "own" | "duel" | "ask" | "give" | "leave" | "stay";

/// The card's lines, the first highlighted. `own` is what the line is called
/// that opens what this player can bring, and `duel` the line to the duel, if
/// one is on.
export function cardLines(visit: Visit, own: string, duel: string | null): [Pick, string][] {
  const lines: [Pick, string][] = [
    ["back", t("Back to the game")],
    ["leave", t("Leave")],
  ];
  if (visit.way === "turns" && visit.phase !== "waiting") {
    lines.unshift(visit.turn === "friend" ? ["give", t("Give it back")] : ["ask", t("Ask for the controller")]);
  }
  if (visit.figures && visit.phase !== "waiting") lines.unshift(["own", own]);
  if (duel && visit.phase !== "waiting") lines.unshift(["duel", duel]);
  return lines;
}
