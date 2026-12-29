import type { Console } from "../api";
import type { CoopState, Way } from "./types";
import { t } from "../language";

/// The second Skylander, which player 2 plays with. Apart from toy.ts, since
/// the window with a friend's game in it says this too and may call none of
/// Omoio's commands.

/// Whether player 2 gets into this game only with a second Skylander on, and
/// the host is the one to put it there. SuperChargers on the Wii is a game of
/// its own, of races only, with no level to wait for.
export function hostPutsSecond({ way, figures, title, console }: { way?: Way | null; figures: boolean; title?: string; console?: Console | null }): boolean {
  const racesOnly = console === "wii" && /superchargers/i.test(title ?? "");
  return way === "two" && !figures && /skylanders/i.test(title ?? "") && !racesOnly;
}

/// Told to the host as the friend comes in, or nothing where the friend needs
/// no second Skylander from them.
export function putSecond(state: CoopState, name: string): string | null {
  return hostPutsSecond(state) ? t("{name} is here as player 2. If only one Skylander is on, put one on for them.", { name }) : null;
}
