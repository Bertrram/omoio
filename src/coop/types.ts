import type { Console, FigureElement, PadFamily, Terrain } from "../api";

/// The friend is player 2, or the two pass player 1's controller between
/// them. `Way` in src-tauri/src/core/coop/turns.rs.
export type Way = "two" | "turns";
export type Turn = "host" | "friend";

/// Where the two play: in one home, on its own network, or not.
export type Place = "home" | "elsewhere";

/// What a game's page says about playing it with a friend. Null on a game
/// that can't be (src-tauri/src/core/coop/shown.rs).
export interface WithFriend {
  ways: Way[];
  /// The ways it was really played, each with its date, "23 December 2026".
  tried: [Way, string][];
  /// The friend can bring figures of their own, with two players.
  figures: boolean;
}

/// What a friend's place in a game plays with, in words for the host.
export interface Seat {
  plays_with: string;
}

/// The driver a PS3 game needs for a friend (src-tauri/src/pad_driver.rs), as
/// `driver_state` gives it and with each `driver` event.
export type Driver =
  | { state: "fetching"; done: number; total: number }
  | { state: "ready" | "missing" | "checking" | "installing" | "declined" | "wrong-file" | "no-connection" | "restart" | "silent" };

/// The session as Rust says it with each `coop` event and `coop_state`. The
/// same as in src-tauri/src/core/coop/state.rs.
export interface CoopState {
  side: "host" | "friend" | null;
  step: "idle" | "inviting" | "asked" | "connecting" | "ready" | "playing" | "waiting" | "away" | "ending";
  /// Set on the host from the start, on the friend once the host has said.
  way?: Way;
  /// The other player's name.
  name?: string;
  console?: Console;
  title?: string;
  /// The code to give the other player, short or long. While inviting
  /// without one, it is still being made.
  code?: string;
  /// Why the code before this one went, in words.
  codeNote?: string;
  /// What the friend's place in the game plays with, in words.
  seat?: string;
  /// Who has the controller, when taking turns and once the game runs.
  turn?: Turn;
  /// The friend asks for the controller.
  asked: boolean;
  /// The friend can bring figures of their own.
  figures: boolean;
  /// The host can offer a duel in the running game.
  duels: boolean;
  /// The duel on the host's PC. The friend's comes to its page (`ToPage`).
  duel?: Duel;
  line?: "good" | "slow" | "lost";
  /// From a press on the friend's pad to the picture that shows it.
  delayMs?: number;
  /// Whether a pad is held on each side right now, for its light.
  friendPad: boolean;
  hostPad: boolean;
  /// What the host will play on, by its name, while the two try theirs.
  hostOn?: string;
  /// How long an invite still works, or how long a lost line is waited for.
  secondsLeft?: number;
  problem?: { text: string; can: ("swap" | "home" | "again" | "code" | "long")[] };
}

// What the two sides say on the ordered channel. The same as FromFriend and
// FromHost in src-tauri/src/core/coop/words.rs, which refuses anything with a
// field more or less. Figures and duel steps are base64.

export type Why =
  | "portal-full"
  | "host-first"
  | "hosts-trap"
  | "hosts-vehicle"
  | "not-a-figure"
  | "busy"
  | "duel-on"
  | "too-fast"
  | "removed"
  | "game-ended"
  | "failed";

export type Phase = "waiting" | "playing" | "menu" | "hidden" | "away" | "ending";

export interface Slot {
  slot: number;
  owner: "host" | "friend";
  id: number;
  variant: number;
  name: string;
}

export type FromFriend =
  | { t: "hello"; v: number; name: string }
  | { t: "ping"; n: number; at: number }
  | { t: "put"; ask: number; trip: string; figure: string }
  | { t: "make"; ask: number; id: number; variant: number }
  | { t: "off"; trip: string }
  | { t: "have"; trip: string; version: number }
  | { t: "owed"; mark: string }
  | { t: "ask-turn" }
  | { t: "give-back" }
  | { t: "delay"; ms: number }
  | { t: "duel"; b: string }
  | { t: "swap"; code: string }
  | { t: "keeps" }
  | { t: "takes"; fps: 30 | 60 }
  | { t: "no-picture" }
  | { t: "bye" };

export type FromHost =
  | { t: "welcome"; v: number; pc: string; name: string; console: Console; title_id: string; title: string }
  | { t: "plays"; way: Way; figures: boolean }
  | { t: "pong"; n: number; at: number; host_at: number }
  | { t: "phase"; now: Phase }
  | { t: "turn"; now: Turn }
  | { t: "portal"; slots: Slot[] }
  | { t: "characters"; part: number; of: number; list: { name: string; id: number; variant: number }[] }
  | { t: "done"; ask: number; slot: number }
  | { t: "no"; ask: number; why: Why }
  | { t: "version"; trip: string; version: number; last: boolean; figure: string }
  | { t: "gone"; trip: string }
  | { t: "unknown"; mark: string }
  | { t: "made"; ask: number; figure: string }
  | { t: "duel"; b: string }
  | { t: "swap"; code: string }
  | { t: "keeps" }
  | { t: "no-picture" }
  | { t: "bye"; why: Why };

/// What Rust tells the friend's page over its channel.
export type ToPage =
  | { t: "open"; port: number; epoch: number; ufrag: string; pass: string; fingerprint: string }
  | { t: "say"; text: string }
  | { t: "pad"; bytes: number[] }
  /// The menu button: the card opens, or closes.
  | { t: "menu" }
  /// What is in the player's hands, null once the controller is out, and the
  /// place of the menu button on it. `east` is what the right face button is
  /// on: a place on the pad, or keys separated by spaces.
  | { t: "hands"; family: PadFamily | null; opener: string; east: string | null }
  /// The figures in the game, and this player's own among them by their files
  /// here: without a slot while on the way in, `leaving` on the way home.
  /// `said` is what came of the last thing asked, and `making` the id and
  /// variant of a new one that is on its way.
  | { t: "figures"; on: Slot[]; mine: { path: string; slot: number | null; leaving: boolean }[]; said: string | null; making?: [number, number] }
  /// A line that is gone is waited for this long from now on, and the player
  /// can come back after it without a new code.
  | { t: "waits"; seconds: number }
  /// The player has gone for now. Nothing is left of the visit but this page,
  /// out of sight, for when they come back.
  | { t: "rest" }
  /// The duel this player is in, at each change, or none.
  | { t: "duel"; now: Duel | null };

// ---- a duel ----

export interface DuelCard {
  id: number;
  /// A swapper's other half, for its picture.
  bottom: number | null;
  name: string;
  element: FigureElement | null;
}

export type DuelAnswer = "won" | "lost" | "draw";

/// A duel as one player may see it, `DuelShown` in
/// src-tauri/src/core/coop/state.rs with `Shown` in duel_table.rs. Every pair
/// is the host's, then the friend's.
export interface Duel {
  game: "spyro" | "giants" | "swapforce" | "superchargers" | "imaginators";
  format: "two-random" | "one-of-three";
  /// This player's place in the pairs.
  me: number;
  stage: "banning" | "picking" | "placing" | "fighting" | "over";
  end: "won" | "no-winner" | "left" | "broken" | "lost" | null;
  /// Who won, or who left or whose roll was wrong.
  who: number | null;
  round: number;
  /// How often the two didn't agree on this match.
  asked: number;
  startedOver: boolean;
  banned: boolean[];
  bans: (FigureElement | null)[] | null;
  hands: DuelCard[][] | null;
  /// What both drive in this match, in a game with races.
  vehicle: { name: string; terrain: Terrain } | null;
  picked: boolean[];
  fighters: (DuelCard | null)[];
  answers: (DuelAnswer | null)[];
  played: { cards: DuelCard[]; winner: number }[];
  rematch: boolean[];
  left: boolean[];
  secondsLeft: number | null;
  /// The Skylanders are on their way on, and what went wrong with that.
  placing: boolean;
  said: string | null;
}

/// What a player presses, `Press` in duel_table.rs.
export type DuelPress =
  | { start: Duel["format"] }
  | { ban: number }
  | { pick: { card: number; path: "left" | "right" } }
  | { answer: DuelAnswer }
  | "rematch"
  | "leave";
