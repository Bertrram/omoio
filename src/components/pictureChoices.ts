import type { FigurePictures, Toy } from "../api";
import { t } from "../language";

/// What the player has said of a game's figure pictures, and what to say of
/// them. The menus over a game share this with Omoio's own window, and can't
/// read a game's pictures themselves (figureRead.ts).

/// The player pressed Stop, which outlives Omoio: that game's pictures aren't
/// read again without being asked for.
export const stopKey = (titleId: string) => `pictures-stopped-${titleId}`;

export function wasStopped(titleId: string): boolean {
  return localStorage.getItem(stopKey(titleId)) !== null;
}

/// Said yes to a large copy in the menu over the game, which is another
/// window. It is made once the game is closed, or when Omoio opens next.
const copyKey = (titleId: string) => `pictures-copy-${titleId}`;

export function agreeToCopy(titleId: string): void {
  localStorage.setItem(copyKey(titleId), "yes");
  localStorage.removeItem(stopKey(titleId));
}

export function copyAgreed(titleId: string): boolean {
  return localStorage.getItem(copyKey(titleId)) !== null;
}

export function forgetCopy(titleId: string): void {
  localStorage.removeItem(copyKey(titleId));
}

/// What to say of a game whose own pictures Omoio can't read, whose menu
/// works all the same. Three players had to be told where they come from
/// (GitHub issue 48, December 2026).
export function unreadableWords(toy: Toy | null): string {
  return toy === "skylanders"
    ? t("Omoio can't read the figures' pictures from this version of the game. The menu takes them from your other Skylanders games in Omoio, and shows Omoio's own drawings where those have none.")
    : t("Omoio can't read the figures' pictures from this game yet. The menu shows Omoio's own drawings.");
}

/// What a game's page says of its pictures while none are there and nothing
/// has been asked for.
export function picturesWords(titleId: string, { by_itself, unreadable }: FigurePictures): string {
  // The reader knows the game, or its page would have no button.
  if (unreadable) return t("Pictures can't be read from an encrypted PS3 disc image. A decrypted image or the game's folder gives them.");
  if (copyAgreed(titleId)) return t("Omoio makes the copy and gets the figures' pictures once no game or emulator is open.");
  return by_itself && !wasStopped(titleId) ? t("Omoio gets the figures' pictures by itself while no game or emulator is open.") : "";
}

export function gigabytes(bytes: number): string {
  return t("{ceil} GB", { ceil: Math.ceil(bytes / 2 ** 30) });
}
