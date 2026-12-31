import { figureCopies, restoreFigure, type FigureCopy } from "../api";
import { t } from "../language";
import { node } from "../menu/dom";
import { momentText } from "../playTime";
import { copyText } from "./figureEditor";
import { asksFirst, row } from "./settingRow";
import { openSheet } from "./sheet";

/// The copies Omoio kept of a saved figure, to put one back.

export const aboutCopies = t("Omoio keeps one before you change it, and each time a changed figure goes on the portal.");

/// `changed` is run once one is back.
export async function openCopies(name: string, file: string, changed: () => Promise<void>): Promise<void> {
  const title = t("Earlier copies of {name}", { name });
  let busy = false;
  const { sheet, close: takeAway } = openSheet(title, close, "wide");
  function close(): void {
    if (!busy) takeAway();
  }
  const list = node("div", "settings-scroll");
  const actions = node("div", "sheet-actions");
  const done = node("button", "btn solid", t("Done"));
  done.onclick = close;
  actions.append(done);
  sheet.append(node("div", "sheet-h", title), node("div", "sheet-p", aboutCopies), list, actions);

  function line(copy: FigureCopy): HTMLElement {
    const made = row(momentText(copy.taken), copyText(copy));
    const back = node("button", "small-btn", t("Put it back"));
    asksFirst(back, t("Replace {name}?", { name }), t("Putting it back…"), async () => {
      busy = true;
      try {
        await restoreFigure(file, copy.path);
        busy = false;
        await changed();
        await show(t("{name} is back as it was then. The one you had is at the top here.", { name }));
      } catch (err) {
        busy = false;
        await show(typeof err === "string" ? err : t("Couldn't put that copy back."));
      }
    });
    made.right.append(back);
    return made.row;
  }

  async function show(said = ""): Promise<void> {
    const copies = await figureCopies(file).catch((err: unknown) => (typeof err === "string" ? err : t("Couldn't find that figure's copies.")));
    const note = node("div", "notice plain", said || (typeof copies === "string" ? copies : ""));
    note.setAttribute("role", "status");
    const found = typeof copies === "string" ? [] : copies;
    const none = typeof copies !== "string" && copies.length === 0 && !said;
    list.replaceChildren(...(note.textContent ? [note] : []), ...(none ? [node("div", "sheet-p", t("No earlier copies of {name}", { name }))] : []), ...found.map(line));
  }

  await show();
}
