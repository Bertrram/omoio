import type { Mode, Run } from "../api";
import { MODES } from "../modes/names";

/// The game modes of a Skylanders game, from its page: the run that is on,
/// and the modes to start one with.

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
    sheet.querySelector(".sheet-p")!.textContent = "Play the game with Skylanders that are drawn for you. Your own figures stay as they are.";
    const list = sheet.querySelector(".d-list")!;
    const row = (words: string, about: string, picked: Mode | null) => {
      const button = document.createElement("button");
      button.className = "d-row mode-row";
      const name = document.createElement("span");
      name.className = "setting-k";
      name.textContent = words;
      const line = document.createElement("span");
      line.className = "setting-hint";
      line.textContent = about;
      button.append(name, line);
      button.onclick = () => close(picked);
      list.appendChild(button);
    };
    if (on) row(`Continue ${on.title}`, on.count, null);
    // One run at a time is on in a game, so a new one starts from the menu,
    // where the one that is on can be paused or ended first.
    else for (const { mode, name, line } of MODES) row(name, line, mode);
    sheet.querySelector<HTMLButtonElement>(".btn")!.onclick = () => close();

    scrim.appendChild(sheet);
    document.body.appendChild(scrim);
    requestAnimationFrame(() => scrim.classList.add("on"));
    list.querySelector("button")!.focus();
  });
}
