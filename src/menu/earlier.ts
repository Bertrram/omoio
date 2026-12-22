import type { FigureCopy } from "../api";
import { node } from "./dom";
import { hintRow, MOVES } from "./input";

/// The box a player picks an earlier copy of a saved figure in, over the
/// Skylanders menu, for a figure that has lost what it earned.

let open: {
  box: HTMLElement;
  rows: HTMLElement[];
  at: number;
  pick: (copy: FigureCopy) => void;
  copies: FigureCopy[];
} | null = null;

export function choosingCopy(): boolean {
  return open !== null;
}

/// Opens the box on the copies of the figure called `name`, newest first.
/// `pick` is given the one chosen.
export function chooseCopy(name: string, copies: FigureCopy[], pick: (copy: FigureCopy) => void) {
  const box = node("div", "portal-rename");
  // The box covers the menu, so a click can't change the menu beneath it.
  const card = node("div", "portal-rename-card");
  card.setAttribute("role", "dialog");
  card.setAttribute("aria-label", `Put back an earlier copy of ${name}`);
  const list = node("div", "portal-copies");
  const rows = copies.map((copy, index) => {
    const row = node("button", "portal-copy", when(copy.taken));
    row.onclick = () => {
      if (!open) return;
      open.at = index;
      pressCopy("South");
    };
    list.appendChild(row);
    return row;
  });
  card.append(
    node("div", "portal-rename-title", `Put back an earlier copy of ${name}`),
    node("p", "portal-copies-note", "Omoio kept these before the figure went on the portal. The figure as it is now is kept too."),
    list,
    hintRow(
      [
        ["South", "Put this copy back"],
        ["East", "Cancel"],
      ],
      false,
    ),
  );
  box.appendChild(card);
  open = { box, rows, at: 0, pick, copies };
  attachCopies(document.getElementById("portal")!);
}

/// A press while the box is open: up and down move, the bottom face button
/// picks and the right one leaves.
export function pressCopy(input: string) {
  if (!open) return;
  const move = MOVES[input];
  if (move === "up" || move === "down") {
    open.at = Math.max(0, Math.min(open.rows.length - 1, open.at + (move === "down" ? 1 : -1)));
    select();
  } else if (input === "South") {
    const { pick, copies, at } = open;
    closeCopies();
    pick(copies[at]);
  } else if (input === "East") closeCopies();
}

export function closeCopies() {
  open?.box.remove();
  open = null;
}

/// Puts the box back over the menu after the menu has drawn itself again.
export function attachCopies(root: HTMLElement) {
  if (!open) return;
  if (open.box.parentElement !== root) root.appendChild(open.box);
  select();
}

function select() {
  open?.rows.forEach((row, index) => row.classList.toggle("sel", index === open?.at));
  open?.rows[open.at]?.scrollIntoView({ block: "nearest" });
}

function when(seconds: number): string {
  return new Date(seconds * 1000).toLocaleString(undefined, {
    weekday: "short",
    day: "numeric",
    month: "long",
    hour: "2-digit",
    minute: "2-digit",
    second: "2-digit",
  });
}
