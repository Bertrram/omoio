import type { Mode, Run } from "../api";
import { MODES } from "../modes/names";
import { icon, type IconName } from "./icons";

/// The game modes of a Skylanders game, from its page: the run that is on,
/// and the modes to start one with.

export const PAUSES_THE_RUN = "Starting another one pauses the run you have on. You find it again in the menu.";

/// Resolves to the mode picked, `null` for the run that is on, or
/// `undefined` when the sheet is closed.
export function pickMode(on: Run | null): Promise<Mode | null | undefined> {
  return new Promise((resolve) => {
    const scrim = document.createElement("div");
    scrim.className = "scrim";
    const sheet = document.createElement("div");
    sheet.className = "sheet";
    sheet.setAttribute("role", "dialog");
    sheet.setAttribute("aria-label", "Game modes");
    const close = (picked?: Mode | null) => {
      document.removeEventListener("keydown", leave);
      scrim.classList.remove("on");
      setTimeout(() => scrim.remove(), 200);
      resolve(picked);
    };
    const leave = (event: KeyboardEvent) => {
      if (event.key === "Escape") close();
    };
    document.addEventListener("keydown", leave);
    scrim.onclick = (event) => {
      if (event.target === scrim) close();
    };

    sheet.innerHTML = `<div class="sheet-h">Game modes</div><div class="sheet-p"></div><div class="d-list"></div>
      <div class="sheet-actions"><button class="btn ghost">Close</button></div>`;
    sheet.querySelector(".sheet-p")!.textContent = on
      ? PAUSES_THE_RUN
      : "Play the game with Skylanders that are drawn for you. Your saved figures stay as they are, unless you choose to play with them.";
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
    if (on) row(`Continue ${on.title}`, on.count, "play", null);
    for (const { mode, name, line, icon: drawn } of MODES) row(name, line, drawn, mode);
    sheet.querySelector<HTMLButtonElement>(".btn")!.onclick = () => close();

    scrim.appendChild(sheet);
    document.body.appendChild(scrim);
    requestAnimationFrame(() => scrim.classList.add("on"));
    list.querySelector("button")!.focus();
  });
}
