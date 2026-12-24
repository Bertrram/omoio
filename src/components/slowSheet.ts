import { slowChange, slowSteps, type Slow } from "../api";
import { store } from "../state";
import { button, row } from "./settingRow";
import { openSheet } from "./sheet";

/// "Runs slowly?" on a game's page: what is set now, one button for each
/// thing that can be lighter, and one that puts it all back. What there is
/// to say is worked out in Rust (src-tauri/src/slow.rs), for Big Picture too.
export function openSlow(titleId: string, openSettings: () => void, onChanged: () => void): void {
  const { sheet, close } = openSheet("Runs slowly?", () => close(), "wide");
  sheet.innerHTML = `
    <div class="sheet-h">Runs slowly?</div>
    <div class="sheet-p">Try one thing, play for a while, and come back if it didn't help.</div>
    <div class="sheet-p" data-part="about"></div>
    <div class="settings-scroll" data-part="rows"></div>
    <div class="sheet-foot">
      <span class="setting-said" role="status"></span>
      <div class="sheet-actions"><button class="btn solid">Done</button></div>
    </div>
  `;
  const part = (name: string) => sheet.querySelector<HTMLElement>(`[data-part="${name}"]`)!;
  const said = sheet.querySelector<HTMLElement>(".setting-said")!;
  sheet.querySelector<HTMLButtonElement>(".btn")!.onclick = close;

  function say(text: string, bad = false): void {
    said.textContent = text;
    said.classList.toggle("bad", bad);
  }

  function draw({ about, rows, note }: Slow): void {
    part("about").textContent = about;
    const lines = rows.map((each) => {
      const line = row(each.now ? `${each.name} · ${each.now}` : each.name, each.text);
      if (each.button) line.right.append(button(each.button, () => press(each.id, each.opens)));
      return line.row;
    });
    const last = document.createElement("div");
    last.className = "sheet-p";
    last.textContent = note;
    part("rows").replaceChildren(...lines, ...(note ? [last] : []));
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
      const slow = await slowChange(titleId, id);
      draw(slow);
      say(slow.said);
      onChanged();
    } catch (err) {
      say(typeof err === "string" ? err : "Couldn't change that. Try again.", true);
      for (const each of buttons) each.disabled = false;
    }
  }

  say("Looking at this game…");
  slowSteps(titleId)
    .then((slow) => {
      draw(slow);
      say("");
    })
    .catch((err) => say(typeof err === "string" ? err : "Couldn't read this game's settings.", true));
}
