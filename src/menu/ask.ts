import { node } from "./dom";
import { hintRow, MOVES } from "./input";
import { t } from "../language";

/// A question over the menu with a list of answers to pick one from.

let open: {
  box: HTMLElement;
  rows: HTMLElement[];
  at: number;
  answer: (picked: number | null) => void;
} | null = null;

export function asking(): boolean {
  return open !== null;
}

/// Asks, with the answer at `at` chosen to begin with. Resolves to the
/// answer's place in the list, or `null` when the player leaves.
export function ask(title: string, note: string | null, answers: string[], picks: string, at = 0, leaves = t("Cancel")): Promise<number | null> {
  closeAsk();
  return new Promise((answer) => {
    const box = node("div", "portal-rename");
    // The box covers the menu, so a click can't change the menu beneath it.
    const card = node("div", "portal-rename-card");
    card.setAttribute("role", "dialog");
    card.setAttribute("aria-label", title);
    const list = node("div", "portal-copies");
    const rows = answers.map((words, index) => {
      const row = node("button", "portal-copy", words);
      row.onclick = (event) => {
        // The second click of the double-click that brought the question up.
        if (!open || event.detail > 1) return;
        open.at = index;
        pressAsk("South");
      };
      list.appendChild(row);
      return row;
    });
    card.append(node("div", "portal-rename-title", title));
    if (note) card.append(node("p", "portal-copies-note", note));
    card.append(
      list,
      hintRow(
        [
          ["South", picks],
          ["East", leaves],
        ],
        false,
      ),
    );
    box.appendChild(card);
    open = { box, rows, at, answer };
    attachAsk(document.getElementById("portal")!);
  });
}

/// A press while the question is up: up and down move, the bottom face
/// button picks and the right one leaves.
export function pressAsk(input: string) {
  if (!open) return;
  const move = MOVES[input];
  if (move === "up" || move === "down") {
    open.at = Math.max(0, Math.min(open.rows.length - 1, open.at + (move === "down" ? 1 : -1)));
    select();
  } else if (input === "South") finish(open.at);
  else if (input === "East") closeAsk();
}

/// Takes the question away unanswered.
export function closeAsk() {
  finish(null);
}

function finish(picked: number | null) {
  const asked = open;
  open = null;
  asked?.box.remove();
  asked?.answer(picked);
}

/// Puts the question back over the menu after the menu has drawn itself
/// again.
export function attachAsk(root: HTMLElement) {
  if (!open) return;
  if (open.box.parentElement !== root) root.appendChild(open.box);
  select();
}

function select() {
  open?.rows.forEach((row, index) => row.classList.toggle("sel", index === open?.at));
  open?.rows[open.at]?.scrollIntoView({ block: "nearest" });
}
