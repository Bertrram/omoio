import { slowChange, slowSteps, soundChange, soundSteps, type Slow } from "../api";
import { store } from "../state";
import { button, row, value } from "./settingRow";
import { openSheet } from "./sheet";
import { t } from "../language";

/// What a page of help for one game says itself. The rest is worked out in
/// Rust, for Big Picture too.
export interface Help {
  title: string;
  about: string;
  failed: string;
  steps: (titleId: string) => Promise<Slow>;
  change: (titleId: string, id: string) => Promise<Slow>;
}

/// "Runs slowly?": what is set now, one button for each thing that can be
/// lighter, and one that puts it back (src-tauri/src/slow.rs).
export const SLOW: Help = {
  title: t("Runs slowly?"),
  about: t("Try one thing, play for a while, and come back if it didn't help."),
  failed: t("Couldn't read this game's settings."),
  steps: slowSteps,
  change: slowChange,
};

/// "No sound?": whether Windows lets the game be heard
/// (src-tauri/src/no_sound.rs).
export const SOUND: Help = {
  title: t("No sound?"),
  about: t("What Windows says about the sound of this game."),
  failed: t("Couldn't look at the sound."),
  steps: soundSteps,
  change: soundChange,
};

export function openHelp(help: Help, titleId: string, openSettings: () => void, onChanged: () => void): void {
  const { sheet, close } = openSheet(help.title, () => close(), "wide");
  sheet.innerHTML = `
    <div class="sheet-h">${help.title}</div>
    <div class="sheet-p">${help.about}</div>
    <div class="sheet-p" data-part="running" hidden>${t("Changes take effect the next time the game starts.")}</div>
    <div class="settings-scroll slow-rows" data-part="rows"></div>
    <div class="sheet-foot">
      <span class="setting-said" role="status"></span>
      <div class="sheet-actions"><button class="btn solid">${t("Done")}</button></div>
    </div>
  `;
  const part = (name: string) => sheet.querySelector<HTMLElement>(`[data-part="${name}"]`)!;
  const said = sheet.querySelector<HTMLElement>(".setting-said")!;
  const done = sheet.querySelector<HTMLButtonElement>(".btn")!;
  done.onclick = close;

  function say(text: string, bad = false): void {
    said.textContent = text;
    said.classList.toggle("bad", bad);
  }

  /// `pressed` is the row whose button had the focus before it was drawn anew.
  function draw({ about, rows, note }: Slow, pressed?: string): void {
    part("running").hidden = help !== SLOW || store.get().playing?.title_id !== titleId;
    let next = done;
    const lines = rows.map((each) => {
      const line = row(each.name, each.text);
      if (each.now) line.right.append(value(each.now));
      if (each.button) {
        const does = button(each.button, () => press(each.id, each.opens));
        if (each.id === pressed) next = does;
        line.right.append(does);
      }
      return line.row;
    });
    const last = document.createElement("div");
    last.className = "sheet-p";
    last.textContent = note;
    part("rows").replaceChildren(...(about ? [row(t("Short stutters"), about).row] : []), ...lines, ...(note ? [last] : []));
    if (pressed) next.focus();
  }

  async function press(id: string, opens: string): Promise<void> {
    if (opens) {
      close();
      if (opens === "settings") openSettings();
      else store.setSelected(opens);
      return;
    }
    const buttons = [...part("rows").querySelectorAll("button")];
    for (const each of buttons) each.disabled = true;
    try {
      const slow = await help.change(titleId, id);
      draw(slow, id);
      say(slow.said);
      onChanged();
    } catch (err) {
      say(typeof err === "string" ? err : t("Couldn't change that. Try again."), true);
      for (const each of buttons) each.disabled = false;
    }
  }

  say(t("Looking at this game…"));
  help
    .steps(titleId)
    .then((slow) => {
      draw(slow);
      say("");
    })
    .catch((err) => say(typeof err === "string" ? err : help.failed, true));
}
