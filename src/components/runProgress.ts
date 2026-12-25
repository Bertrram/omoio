import { t } from "../language";

/// How far a run in a sheet has come, with its Cancel.
export interface Run {
  title: string;
  /// A line under the title, left out when empty.
  about?: string;
  doing: string;
  /// How far, as it is said beside the bar: "40%" or "3 of 12".
  far?: string;
  /// Null while how far isn't known.
  percent: number | null;
  /// A line under the bar.
  left?: string;
}

/// Built once and changed in place after that. The steps come faster than a
/// click, and a Cancel drawn anew between press and release is never clicked.
export function showRun(sheet: HTMLElement, run: Run, cancel: () => void): void {
  if (!sheet.querySelector("#cancel-run")) {
    sheet.innerHTML = `
      <div class="sheet-h"></div>
      <div class="sheet-p" id="run-about"></div>
      <div class="progress-row" style="margin-top:14px">
        <div class="progress-label"><span id="run-doing"></span><span class="pct"></span></div>
        <div class="progress"><div class="progress-fill"></div></div>
      </div>
      <div class="note plain" id="run-left"></div>
      <div class="sheet-actions">
        <button class="btn ghost" id="cancel-run">${t("Cancel")}</button>
      </div>
    `;
    sheet.querySelector<HTMLButtonElement>("#cancel-run")!.onclick = cancel;
  }
  // By text, as a game's own name can be in any of them.
  const say = (where: string, text = "") => {
    const line = sheet.querySelector<HTMLElement>(where)!;
    line.textContent = text;
    return line;
  };
  say(".sheet-h", run.title);
  say("#run-about", run.about).classList.toggle("gone", !run.about);
  say("#run-doing", run.doing);
  say(".pct", run.far);
  say("#run-left", run.left).classList.toggle("gone", !run.left);
  const fill = sheet.querySelector<HTMLElement>(".progress-fill")!;
  fill.classList.toggle("indeterminate", run.percent === null);
  fill.style.width = run.percent === null ? "" : `${run.percent}%`;
}
