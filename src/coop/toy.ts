import { openPortalMenu, portalGame, portalMenuNote, toyGame, type Game, type Toy } from "../api";
import type { CoopState, Way, WithFriend } from "./types";
import { t } from "../language";

/// What playing with a friend says and does only in a game with a toy: the
/// Skylanders portal, the Infinity Base or the Toy Pad. Every other file for
/// it speaks of any game.

const TURNS: Record<Toy, string> = {
  skylanders: t("You choose the figures. Your friend plays with what is on the portal."),
  infinity: t("You choose the figures. Your friend plays with what is on the base."),
  toypad: t("You choose the figures. Your friend plays with what is on the Toy Pad."),
};
const THEIR_OWN: Record<Toy, string> = {
  skylanders: t("Your friend can put their own figures on the portal."),
  infinity: t("Your friend can put their own figures on the base."),
  toypad: t("Your friend can put their own figures on the Toy Pad."),
};

export const MENU: Record<Toy, string> = { skylanders: t("Portal menu"), infinity: t("Base menu"), toypad: t("Toy Pad menu") };

/// Who puts the figures on, under each way to play.
export function toyLine(game: Game, friend: WithFriend, way: Way): string {
  if (!game.toy || !game.toy_menu) return "";
  if (way === "turns") return TURNS[game.toy];
  return friend.figures ? THEIR_OWN[game.toy] : t("You put on the figures for both of you.");
}

/// Whether player 2 gets into this game only with a second Skylander on, and
/// the host is the one to put it there.
export function hostPutsSecond({ way, figures, title }: { way?: Way | null; figures: boolean; title?: string }): boolean {
  return way === "two" && !figures && /skylanders/i.test(title ?? "");
}

/// Told to the host as the friend comes in, or nothing where the friend needs
/// no second Skylander from them.
export function putSecond(state: CoopState, name: string): string | null {
  return hostPutsSecond(state) ? t("{name} is here as player 2. If only one Skylander is on, put one on for them.", { name }) : null;
}

/// The toy whose menu works over the running game, if one does.
export async function toyMenu(): Promise<Toy | null> {
  const [skylanders, other, note] = await Promise.all([
    portalGame().catch(() => null),
    toyGame().catch(() => null),
    portalMenuNote().catch(() => null),
  ]);
  if (note) return null;
  return other?.toy ?? (skylanders ? "skylanders" : null);
}

export function openToyMenu(): Promise<void> {
  return openPortalMenu();
}
