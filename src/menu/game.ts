import { closePortalMenu, gameFillsScreen, setBigPicture, setGameFullscreen, stopGame } from "../api";
import { t } from "../language";
import { linux } from "../system";
import { ask, asking } from "./ask";
import type { Hint } from "./input";
import { friendThere, inviteWords, openInvite } from "./invite";

/// Big Picture, leaving fullscreen and stopping the game from a menu over it,
/// for a player on the sofa with only a pad. The game hears nothing while the
/// menu is up, unlike View and Menu together, which it hears as they are
/// pressed. On Linux alone: the menus on Windows stay as upstream has them,
/// where the same button invites a friend. Here that is the sheet's first
/// answer.

/// The pad's View, Share or Minus button, and G on the keyboard.
export const GAME = "Back";

/// What the menu's row of buttons says about it: the friend, where one is
/// there or waiting to be let in.
export function gameHint(shown: () => boolean): Hint[] {
  if (!linux) return [];
  return [[GAME, (friendThere() && inviteWords()) || t("Game"), () => void openGame(shown)]];
}

/// Whether the answer about fullscreen is still awaited, so a second press
/// doesn't ask twice.
let opening = false;

/// Asks what to do with the game. `shown` says whether the menu is still up,
/// as it may have closed by the time Omoio has answered.
export async function openGame(shown: () => boolean): Promise<void> {
  if (!linux || opening || asking()) return;
  opening = true;
  const fills = await gameFillsScreen().catch(() => false);
  opening = false;
  if (!shown()) return;
  const invite = inviteWords();
  const choices: [words: string, take: () => Promise<void>][] = [];
  if (invite !== null) choices.push([invite, async () => openInvite()]);
  if (fills) {
    choices.push([
      t("Leave fullscreen"),
      async () => {
        await setGameFullscreen(false);
        await closePortalMenu();
      },
    ]);
  }
  // It closes the menu itself, with the game already off the screen.
  choices.push([t("Big Picture"), () => setBigPicture(true)]);
  choices.push([t("Stop game"), stop]);
  const picked = await ask(t("Game"), null, choices.map(([words]) => words), t("Choose"));
  if (picked !== null) await choices[picked][1]();
}

async function stop(): Promise<void> {
  const sure = await ask(t("Stop the game?"), t("Anything the game hasn't saved is lost."), [t("Cancel"), t("Stop game")], t("Choose"));
  if (sure !== 1) return;
  // The game has the front again before it is asked to close.
  await closePortalMenu();
  await stopGame();
}
