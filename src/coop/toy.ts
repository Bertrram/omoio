import { openPortalMenu, portalGame, portalMenuNote, toyGame, type Game, type Toy } from "../api";
import type { Way, WithFriend } from "./types";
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

/// Whether the emulator puts a friend's figure on, or makes it, in a window of
/// its own. It is out of sight, but the game hears no controller while that
/// window has the keyboard. RPCS3 needs one for a new figure only.
const windowed = (game: Game) => game.toy === "skylanders" && (game.console === "ps3" || game.console === "wii");

/// Who puts the figures on, under each way to play.
export function toyLine(game: Game, friend: WithFriend, way: Way): string {
  if (!game.toy || !game.toy_menu) return "";
  if (way === "turns") return TURNS[game.toy];
  if (!friend.figures) return t("You put on the figures for both of you.");
  return windowed(game) ? `${THEIR_OWN[game.toy]} ${t("The game may not hear your controller for a second as one goes on.")}` : THEIR_OWN[game.toy];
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
