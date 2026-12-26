import { onGameHeldUp, onGameStarted, onGameStopped, stopGame, type HeldUp } from "../api";
import { store } from "../state";
import { openSheet } from "./sheet";
import { t } from "../language";

/// Asks over the library whether to wait for a game whose emulator is stuck
/// before it. The question goes by itself when the game starts or ends. Big
/// Picture asks in its own way (bigPicture.ts, `askToWait`).
export function watchForHeldUp(): void {
  let asked: { titleId: string; close: () => void } | null = null;
  const done = ({ title_id }: { title_id: string }) => {
    if (asked?.titleId !== title_id) return;
    asked.close();
    asked = null;
  };
  void onGameStarted(done);
  void onGameStopped(done);
  void onGameHeldUp((heldUp) => {
    if (store.get().bigPicture || asked) return;
    asked = { titleId: heldUp.title_id, close: openHeldUp(heldUp, () => (asked = null)) };
  });
}

/// Returns what takes the question away again.
function openHeldUp({ title, emulator, message }: HeldUp, left: () => void): () => void {
  const heading = t("{title} hasn't started yet", { title });
  const wait = () => {
    close();
    left();
  };
  const { sheet, close } = openSheet(heading, wait);
  sheet.setAttribute("role", "alertdialog");
  sheet.innerHTML = `
    <div class="sheet-h"></div>
    <div class="sheet-p" id="held-up-text"></div>
    <div class="sheet-actions">
      <button class="btn ghost" id="held-up-close"></button>
      <button class="btn solid" id="held-up-wait">${t("Keep waiting")}</button>
    </div>
  `;
  sheet.setAttribute("aria-describedby", "held-up-text");
  sheet.querySelector(".sheet-h")!.textContent = heading;
  sheet.querySelector(".sheet-p")!.textContent = message;
  const waiting = sheet.querySelector<HTMLButtonElement>("#held-up-wait")!;
  waiting.onclick = wait;
  const stop = sheet.querySelector<HTMLButtonElement>("#held-up-close")!;
  stop.textContent = t("Close {emulator}", { emulator });
  stop.onclick = () => {
    // A stuck emulator is asked to close first, which takes a few seconds.
    stop.disabled = waiting.disabled = true;
    stop.textContent = t("Stopping…");
    void stopGame();
  };
  waiting.focus();
  return close;
}
