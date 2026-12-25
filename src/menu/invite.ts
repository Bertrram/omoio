import { coopCard, coopForFriends, coopOpenInvite, coopState, onCoop } from "../api";
import type { CoopState } from "../coop/types";
import { friendName, INVITE } from "../coop/words";
import { t } from "../language";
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
    const before = inviteHint()[0]?.[1];
    now = state;
    if (inviteHint()[0]?.[1] !== before) changed();
  });
}

export function inviteHint(): Hint[] {
  if (!offered) return [];
  const words = nobody() ? INVITE : now!.step === "asked" ? t("{name} wants to join", { name: friendName(now!) }) : now!.name ? t("Playing with {name}", { name: now!.name }) : t("Your invite");
  return [["Back", words, openInvite]];
}

export function openInvite(): void {
  if (offered) void (nobody() ? coopOpenInvite() : coopCard(true)).catch(() => {});
}
