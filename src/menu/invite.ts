import { coopCard, coopForFriends, coopOpenInvite, coopState, onCoop } from "../api";
import type { CoopState } from "../coop/types";
import { friendName, INVITE } from "../coop/words";
import { t } from "../language";
import { linux } from "../system";
import type { Hint } from "./input";

/// The way to a friend from a toy's menu over a game: the same button invites
/// one while nobody is there, and opens the card about the one who is.

let now: CoopState | null = null;
let offered = false;

const nobody = () => !now || now.side !== "host" || now.step === "idle" || now.step === "away";

/// Looked at each time the menu opens, since the game may be another.
export async function lookForFriends(changed: () => void): Promise<void> {
  const [state, can] = await Promise.all([coopState().catch(() => null), coopForFriends().catch(() => false)]);
  now = state;
  offered = can;
  if (can) changed();
}

/// Draws again when a friend comes, goes or asks to be let in.
export function followFriends(changed: () => void): void {
  void onCoop((state) => {
    const before = inviteWords();
    now = state;
    if (inviteWords() !== before) changed();
  });
}

/// What the button says, or `null` where the game can't be played together.
export function inviteWords(): string | null {
  if (!offered) return null;
  return nobody() ? INVITE : now!.step === "asked" ? t("{name} wants to join", { name: friendName(now!) }) : now!.name ? t("Playing with {name}", { name: now!.name }) : t("Your invite");
}

/// Whether there is a friend, or somebody waiting, to say something about.
export const friendThere = (): boolean => offered && !nobody();

/// On Linux the same button opens the Game sheet, which holds this
/// (menu/game.ts), so there is no hint of its own.
export function inviteHint(): Hint[] {
  const words = inviteWords();
  return linux || words === null ? [] : [["Back", words, openInvite]];
}

export function openInvite(): void {
  if (offered) void (nobody() ? coopOpenInvite() : coopCard(true)).catch(() => {});
}
