import type { FromHost, Phase, Turn, Way, Why } from "./types";

/// What the friend's window knows of the game on the host's PC, and every
/// sentence it says about it. Nothing in here touches the page.

export type Ended = Why | "lost" | "stranger" | "broken";

export interface Visit {
  /// Names as they may be shown, once the host has said them.
  host: string | null;
  title: string;
  way: Way | null;
  /// This player can bring what they have saved into the game.
  figures: boolean;
  turn: Turn;
  phase: Phase;
  /// Whether there is a picture, and whether the connection ever was.
  picture: boolean;
  met: boolean;
  /// Seconds left of waiting for a line that is gone.
  back: number | null;
  /// Whether this window is in front, and a pad or keyboard is there to play
  /// with.
  front: boolean;
  pad: boolean;
  ended: Ended | null;
}

export const start: Visit = {
  host: null,
  title: "",
  way: null,
  figures: false,
  turn: "host",
  phase: "waiting",
  picture: false,
  met: false,
  back: null,
  front: true,
  pad: true,
  ended: null,
};

/// The visit after the host has said `word`. What isn't for this window
/// leaves it as it was.
export function after(visit: Visit, word: FromHost): Visit {
  switch (word.t) {
    case "welcome":
      return { ...visit, met: true, host: shownText(word.name, 24) || "Friend", title: shownText(word.title, 120) };
    case "plays":
      return word.way === "two" || word.way === "turns" ? { ...visit, way: word.way, figures: word.figures === true } : visit;
    case "phase":
      return ["waiting", "playing", "menu", "hidden", "away", "ending"].includes(word.now) ? { ...visit, phase: word.now } : visit;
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
  button?: "Leave" | "Close";
}

export function over(visit: Visit): Over | null {
  if (visit.ended) return { title: endedWords(visit.ended, visit.host), button: "Close" };
  if (visit.back !== null) return { title: `Lost the connection. Trying again, ${visit.back} s`, button: "Leave" };
  if (!visit.met) return { title: "Connecting" };
  const host = visit.host;
  if (visit.phase === "ending") return { title: `${host} is stopping the game` };
  if (visit.phase === "waiting") return { title: `Waiting for ${host} to start the game`, line: placeWords(visit.way) };
  if (!visit.picture) return { title: `${host} is starting the game`, line: placeWords(visit.way) };
  if (!visit.front) return { title: "Click here to play" };
  if (visit.phase === "menu") return { title: `${host} is in a menu` };
  if (visit.phase === "hidden") return { title: `${host} has the game off the screen for now` };
  if (visit.phase === "away") return { title: `${host} is in another window for now` };
  if (!visit.pad) return { title: "Your controller is out. Plug it in again." };
  return null;
}

function endedWords(ended: Ended, host: string | null): string {
  switch (ended) {
    case "game-ended":
      return `${host ?? "Your friend"} stopped the game.`;
    case "failed":
      return `The game stopped on ${host ?? "your friend"}'s PC.`;
    case "lost":
      return `Lost the connection to ${host ?? "your friend"}. Ask for a new code.`;
    case "stranger":
      return "The PC that answered isn't your friend's. Ask for a new code.";
    case "broken":
      return "Omoio couldn't open the picture. Ask for a new code and join again.";
    default:
      return `${host ?? "Your friend"} ended your visit.`;
  }
}

function placeWords(way: Way | null): string | undefined {
  if (way === "two") return "You are player 2.";
  if (way === "turns") return "You take turns with one controller.";
}

export function barWords(visit: Visit): string {
  if (!visit.host) return "Playing on a friend's PC";
  return `Playing on ${visit.host}'s PC${visit.title ? ` · ${visit.title}` : ""}`;
}

/// Whose turn it is, or which player this one is, once the game is there.
export function turnWords(visit: Visit): string {
  if (visit.ended || visit.phase === "waiting" || visit.phase === "ending" || !visit.way) return "";
  if (visit.way === "two") return "Player 2";
  return visit.turn === "friend" ? "Your turn" : `${visit.host} has the controller`;
}

/// What is said for a moment when the turn changes or play begins.
export function turnNote(visit: Visit): string {
  if (visit.way === "two") return "You are player 2. Press a button to join in.";
  return visit.turn === "friend" ? "Your turn" : `${visit.host} has the controller.`;
}

/// Over this it is said, since it is felt.
export const SLOW = 100;

export function delayWords(ms: number | null): string {
  if (ms === null) return "";
  return ms > SLOW ? `Slow, ${ms} ms` : `${ms} ms`;
}

export type Pick = "back" | "own" | "duel" | "ask" | "give" | "leave" | "stay";

/// The card's lines, the first highlighted. `own` is what the line is called
/// that opens what this player can bring, and `duel` the line to the duel, if
/// one is on.
export function cardLines(visit: Visit, own: string, duel: string | null): [Pick, string][] {
  const lines: [Pick, string][] = [
    ["back", "Back to the game"],
    ["leave", "Leave"],
  ];
  if (visit.way === "turns" && visit.phase !== "waiting") {
    lines.unshift(visit.turn === "friend" ? ["give", "Give it back"] : ["ask", "Ask for the controller"]);
  }
  if (visit.figures && visit.phase !== "waiting") lines.unshift(["own", own]);
  if (duel && visit.phase !== "waiting") lines.unshift(["duel", duel]);
  return lines;
}
