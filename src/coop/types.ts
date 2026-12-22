import type { Console } from "../api";

/// The session as Rust says it with each `coop` event and `coop_state`.
export interface CoopState {
  side: "host" | "friend" | null;
  step: "idle" | "inviting" | "asked" | "connecting" | "ready" | "playing" | "waiting" | "ending";
  /// The other player's name.
  name?: string;
  title?: string;
  /// From a press on the friend's pad to the picture that shows it.
  delayMs?: number;
  /// Whether a pad is held on each side right now, for its light.
  friendPad: boolean;
  hostPad: boolean;
  /// How long an invite still works, or how long a lost line is waited for.
  secondsLeft?: number;
  problem?: { text: string; can: ("swap" | "home" | "again")[] };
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

export type Phase = "waiting" | "playing" | "menu" | "hidden" | "ending";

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
  | { t: "put"; ask: number; figure: string }
  | { t: "make"; ask: number; id: number; variant: number }
  | { t: "off"; slot: number }
  | { t: "have"; slot: number; version: number }
  | { t: "duel"; b: string }
  | { t: "swap"; code: string }
  | { t: "bye" };

export type FromHost =
  | { t: "welcome"; v: number; name: string; console: Console; title_id: string; title: string }
  | { t: "pong"; n: number; at: number; host_at: number }
  | { t: "phase"; now: Phase }
  | { t: "portal"; slots: Slot[] }
  | { t: "characters"; part: number; of: number; list: { name: string; id: number; variant: number }[] }
  | { t: "done"; ask: number; slot: number }
  | { t: "no"; ask: number; why: Why }
  | { t: "version"; slot: number; version: number; last: boolean; figure: string }
  | { t: "made"; ask: number; figure: string }
  | { t: "duel"; b: string }
  | { t: "swap"; code: string }
  | { t: "bye"; why: Why };

/// What Rust tells the friend's page over its channel.
export type ToPage =
  | { t: "open"; port: number; epoch: number; ufrag: string; pass: string; fingerprint: string }
  | { t: "say"; text: string }
  | { t: "pad"; bytes: number[] };
