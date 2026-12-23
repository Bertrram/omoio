import { openPortalMenu, portalGame, portalMenuNote, toyGame, type Game, type Toy } from "../api";
import type { Way, WithFriend } from "./types";

/// What playing with a friend says and does only in a game with a toy: the
/// Skylanders portal, the Infinity Base or the Toy Pad. Every other file for
/// it speaks of any game.

const WHERE: Record<Toy, string> = { skylanders: "the portal", infinity: "the base", toypad: "the Toy Pad" };

export const MENU: Record<Toy, string> = { skylanders: "Portal menu", infinity: "Base menu", toypad: "Toy Pad menu" };

/// Who puts the figures on, under each way to play.
export function toyLine(game: Game, friend: WithFriend, way: Way): string {
  if (!game.toy || !game.toy_menu) return "";
  if (way === "turns") return `You choose the figures. Your friend plays with what is on ${WHERE[game.toy]}.`;
  return friend.figures ? `Your friend can put their own figures on ${WHERE[game.toy]}.` : `You put on the figures for both of you.`;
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
