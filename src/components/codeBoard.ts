import { h, navButton } from "../bigpicture/kit";
import { t } from "../language";

/// Codes as they are written and typed, and the letters to pick one from
/// with a pad.

/// The letters a code is made of (LETTERS in src-tauri/src/core/draws.rs).
export const LETTERS = "0123456789ABCDEFGHJKMNPQRSTVWXYZ";
export const ACROSS = 8;
export const LONGEST = 9;

/// The letters in what was typed or pasted.
export function codeLetters(text: string): string {
  return text.replace(/[^0-9a-z]/gi, "").toUpperCase();
}

/// "KHQ-4MP-2X1".
export function writtenCode(letters: string): string {
  return letters.slice(0, LONGEST).replace(/(...)(?=.)/g, "$1-");
}

export interface BoardOf {
  /// Tells one board from another when the screen is drawn again.
  key: string;
  label: string;
  value: string;
  /// Said in place of a value too long to read.
  shows?: string;
  placeholder: string;
  /// Letters of a name, with a space, or of a code.
  kind: "name" | "code";
  done: string;
  change(value: string): void;
  enter(): void;
}

const NAME_LETTERS = "ABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789";
const NAME_LONGEST = 24;

let board: { of: BoardOf; element: HTMLElement } | null = null;

/// Big Picture's letters. The value over them is typed or pasted at a
/// keyboard too.
export function letterBoard(of: BoardOf): HTMLElement {
  const element = h("div", `bp-board ${of.kind}`);
  const field = h("div", "bp-board-field", of.shows || of.value || of.placeholder);
  field.classList.toggle("empty", !of.value);
  field.setAttribute("role", "status");
  field.setAttribute("aria-label", `${of.label} ${of.shows ?? of.value}`);
  const letters = h("div", "bp-letters");
  for (const letter of of.kind === "code" ? LETTERS : NAME_LETTERS) {
    const key = navButton("bp-letter", `${of.key}:${letter}`, () => add(of, letter));
    key.dataset.hint = t("Add");
    key.textContent = letter;
    letters.append(key);
  }
  const under = h("div", "bp-page-actions");
  const button = (id: string, words: string, run: () => void, look = "") => {
    const made = navButton(`bp-btn${look}`, `${of.key}:${id}`, run);
    made.textContent = words;
    return made;
  };
  const enter = button("enter", of.done, of.enter, " primary");
  if (!of.value.trim()) enter.setAttribute("aria-disabled", "true");
  under.append(
    enter,
    button("remove", t("Remove a letter"), () => of.change(without(of))),
    ...(of.kind === "name" ? [button("space", t("Space"), () => add(of, " "))] : []),
  );
  element.append(h("div", "bp-board-label", of.label), field, letters, under);
  board = { of, element };
  return element;
}

function add(of: BoardOf, letter: string): void {
  // A letter after a long code begins a short one.
  if (of.kind === "code") return of.change(writtenCode((isPasted(of) ? "" : codeLetters(of.value)) + letter));
  // A name is written the way names are, as the board has one case.
  const starts = !of.value || of.value.endsWith(" ");
  if (letter === " " && starts) return;
  of.change((of.value + (starts ? letter : letter.toLowerCase())).slice(0, NAME_LONGEST));
}

/// Whether the value is a long code, which only comes from the clipboard.
function isPasted(of: BoardOf): boolean {
  return of.value.length > 16;
}

function without(of: BoardOf): string {
  // A long code was pasted, so it goes the same way.
  if (of.kind === "code") return isPasted(of) ? "" : writtenCode(codeLetters(of.value).slice(0, -1));
  return of.value.slice(0, -1);
}

function onShow(): BoardOf | null {
  if (!board?.element.isConnected || !board.element.offsetParent || document.querySelector(".bp-dialog.open, .bp-menu.open")) return null;
  return board.of;
}

// Before Big Picture's own keys, of which some are letters.
document.addEventListener(
  "keydown",
  (event) => {
    const of = onShow();
    if (!of || event.ctrlKey || event.altKey || event.metaKey) return;
    if (event.key === "Backspace") of.change(without(of));
    else if (of.kind === "code" && /^[0-9a-z]$/i.test(event.key)) add(of, event.key.toUpperCase());
    else if (of.kind === "code" && (event.key === "-" || event.key === " ")) {
      // Part of how a code is written, and no letter of it.
    } else if (of.kind === "name" && event.key.length === 1) of.change((of.value + event.key).trimStart().slice(0, NAME_LONGEST));
    else return;
    event.preventDefault();
    event.stopPropagation();
  },
  true,
);
document.addEventListener("paste", (event) => {
  const of = onShow();
  const text = event.clipboardData?.getData("text").trim();
  if (!of || !text) return;
  event.preventDefault();
  const long = of.kind === "code" && text.length > 16;
  of.change(long ? text : of.kind === "code" ? writtenCode(codeLetters(text)) : text.slice(0, NAME_LONGEST));
});
