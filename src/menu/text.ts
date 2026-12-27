import type { BigPictureText } from "../api";
import { t } from "../language";

/// How large the text is in Big Picture and in the menus over a game: one
/// setting for both, since both are read from the same sofa.

export const TEXT_SIZES: { value: BigPictureText; label: string }[] = [
  { value: "standard", label: t("Standard") },
  { value: "large", label: t("Large") },
  { value: "larger", label: t("Larger") },
];

/// How many tiles sit side by side in a menu's list, at the size of text it
/// is drawn in: fewer where the text is larger. The menu moves by this
/// number and the page lays out by it (--columns), so the two always agree.
export let columns = 0;
let most = 0;
let fewest = 0;
export let textSize: BigPictureText = "standard";

/// Told once by each menu: how many tiles it has side by side at the most,
/// and with the largest text.
export function mostColumns(count: number, larger = count - 1) {
  most = count;
  fewest = larger;
  showText(textSize);
}

export function showText(size: BigPictureText) {
  textSize = size;
  columns = size === "standard" ? most : size === "larger" ? fewest : most - 1;
  const page = document.documentElement;
  page.dataset.text = size;
  page.style.setProperty("--columns", String(columns));
}
