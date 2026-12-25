import type { Mode, Run } from "../api";
import { MODES } from "../modes/names";
import { icon, type IconName } from "./icons";
import { openSheet } from "./sheet";
import { said, saidAs, t } from "../language";

/// The game modes of a Skylanders game, from its page: the one that is on,
/// and those to start.

export const PAUSES_THE_OTHER = t("Starting another one pauses the one that is on. You find it again in the portal menu, under Game modes.");

/// Resolves to the mode picked, `null` for the run that is on, or
/// `undefined` when the sheet is closed.
export function pickMode(on: Run | null): Promise<Mode | null | undefined> {
  return new Promise((resolve) => {
    const { sheet, close: takeAway } = openSheet(t("Game modes"), () => close());
    const close = (picked?: Mode | null) => {
      takeAway();
      resolve(picked);
    };

    sheet.innerHTML = `<div class="sheet-h">${t("Game modes")}</div><div class="sheet-p"></div><div class="d-list"></div>
      <div class="sheet-actions"><button class="btn ghost">${t("Close")}</button></div>`;
    sheet.querySelector(".sheet-p")!.textContent = on
      ? PAUSES_THE_OTHER
      : t("Play the game with Skylanders that are drawn for you. Your saved figures stay as they are, unless you choose to play with them.");
    const list = sheet.querySelector(".d-list")!;
    const row = (words: string, about: string, drawn: IconName, picked: Mode | null) => {
      const button = document.createElement("button");
      button.className = "d-row";
      button.innerHTML = `${icon(drawn, "d-ico")}<span class="d-words"><span class="d-row-k"></span><span class="d-row-h"></span></span>${icon("chevron-right", "d-chev")}`;
      button.querySelector(".d-row-k")!.textContent = words;
      button.querySelector(".d-row-h")!.textContent = about;
      button.onclick = () => close(picked);
      list.appendChild(button);
    };
    if (on) row(t("Continue {title}", { title: said(on.title) }), saidAs(on.count, "run"), "play", null);
    for (const { mode, name, line, icon: drawn } of MODES) row(name, line, drawn, mode);
    sheet.querySelector<HTMLButtonElement>(".btn")!.onclick = () => close();
    list.querySelector("button")!.focus();
  });
}
