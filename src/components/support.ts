import { openUrl } from "@tauri-apps/plugin-opener";
import { playingGame, supportOffer } from "../api";
import { t } from "../language";
import { store } from "../state";

const KOFI = "https://ko-fi.com/omoio";

/// A quiet card in the corner, once, for somebody who has played for some
/// hours. Never over a game, Big Picture or a sheet, and either answer ends it.
export async function askForSupportOnce(): Promise<void> {
  // Asking uses it up, so with no room for it now it waits for the next
  // start or the end of the next game.
  const away = () => !!store.get().playing || store.get().bigPicture;
  if (away() || document.querySelector(".scrim, .omoio-update:not([hidden])") || (await playingGame())) return;
  if (!(await supportOffer())) return;

  const box = document.createElement("div");
  box.className = "omoio-update language-offer";
  box.setAttribute("role", "status");
  box.innerHTML = `
    <div class="omoio-update-h">${t("Enjoying Omoio?")}</div>
    <div class="omoio-update-p">${t("Consider supporting its development on Ko-fi. Omoio stays free either way.")}</div>
    <div class="sheet-actions">
      <button class="btn solid">${t("Open Ko-fi")}</button>
      <button class="btn ghost">${t("No thanks")}</button>
    </div>
  `;
  const stop = store.subscribe(() => (box.hidden = away()));
  const close = () => {
    stop();
    box.remove();
  };
  const [open, no] = box.querySelectorAll<HTMLButtonElement>("button");
  open.onclick = () => {
    void openUrl(KOFI);
    close();
  };
  no.onclick = close;
  document.body.appendChild(box);
}
