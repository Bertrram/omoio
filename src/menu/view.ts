import { setBigPictureText } from "../api";
import { ask } from "./ask";
import { notify, problem } from "./notices";
import { showText, TEXT_SIZES, textSize } from "./text";
import { t } from "../language";

/// How a menu over a game looks, changed from inside it with the pad. Every
/// toy's menu opens it with the same button (VIEW in input.ts).

export interface ViewRow {
  label: string;
  value: () => string;
  press: () => Promise<void>;
}

/// The sheet's name, and what the button that opens it says.
export const VIEW_WORDS = t("Display ## how a menu over a game looks");

const textRow: ViewRow = {
  label: t("Text size"),
  value: () => TEXT_SIZES.find((size) => size.value === textSize)!.label,
  async press() {
    const at = TEXT_SIZES.findIndex((size) => size.value === textSize);
    const next = TEXT_SIZES[(at + 1) % TEXT_SIZES.length].value;
    showText(next);
    // Not waited for: the text is larger already, and the sheet stays up.
    void setBigPictureText(next).catch((err: unknown) => notify(problem(err, t("Couldn't save the text size."))));
  },
};

/// Opens the sheet: the size of the text, then the menu's own `rows`. A
/// press changes the row picked, and the sheet stays until the player leaves.
/// `changed` draws the menu again beneath it.
export async function openView(rows: ViewRow[], changed: () => void): Promise<void> {
  const all = [textRow, ...rows];
  let at: number | null = 0;
  while (at !== null) {
    at = await ask(VIEW_WORDS, null, all.map((row) => `${row.label}: ${row.value()}`), t("Change"), at, t("Close"));
    if (at === null) return;
    await all[at].press();
    changed();
  }
}
