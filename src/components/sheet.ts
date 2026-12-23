import { store } from "../state";
import { findFocus, focusName } from "./place";

/// What every sheet over the page has in common: nothing behind it can be
/// reached meanwhile, Escape and a press outside leave it, and the keyboard
/// stays in it until it closes and then goes back to where it was.
export interface Sheet {
  sheet: HTMLElement;
  /// Takes it off the screen.
  close(): void;
}

interface Open {
  scrim: HTMLElement;
  leave: () => void;
}

/// The sheets on the screen, the one on top last.
const open: Open[] = [];

/// Big Picture draws over the sheets, and is used while one waits under it.
function coverPage(): void {
  const top = store.get().bigPicture ? undefined : open[open.length - 1];
  document.getElementById("app")!.inert = top !== undefined;
  for (const { scrim } of open) scrim.inert = scrim !== top?.scrim;
}
store.subscribe(coverPage);

document.addEventListener("keydown", (event) => {
  const top = open[open.length - 1];
  if (event.key !== "Escape" || event.repeat || event.defaultPrevented || !top || store.get().bigPicture) return;
  // In a search with words in it, Escape empties that first.
  if (event.target instanceof HTMLInputElement && event.target.type === "search" && event.target.value) return;
  event.preventDefault();
  top.leave();
});

/// Opens an empty sheet named `name`, with `look` beside its class. `leave`
/// is what Escape and a press outside do, which is nothing while the sheet
/// can't be left. The focus is on the sheet itself until something in it is
/// given it, so Tab goes to the first thing in it.
export function openSheet(name: string, leave: () => void, look = ""): Sheet {
  const from = document.activeElement as HTMLElement | null;
  const fromName = from && focusName(from);
  const scrim = document.createElement("div");
  scrim.className = "scrim";
  const sheet = document.createElement("div");
  sheet.className = `sheet ${look}`.trim();
  sheet.setAttribute("role", "dialog");
  sheet.setAttribute("aria-modal", "true");
  sheet.setAttribute("aria-label", name);
  sheet.tabIndex = -1;
  scrim.append(sheet);
  scrim.onclick = (event) => {
    if (event.target === scrim) leave();
  };
  document.body.append(scrim);
  requestAnimationFrame(() => scrim.classList.add("on"));

  // Sheets are drawn anew as things in them change, and a button is off
  // while it works. Either drops the focus, which is then put back on the
  // same button, or on the one that took its place.
  let last: HTMLElement | null = null;
  let lastName = { of: "", says: "" };
  sheet.addEventListener("focusin", (event) => {
    if (event.target === sheet) return;
    last = event.target as HTMLElement;
    lastName = focusName(last);
  });
  const redrawn = new MutationObserver(() => {
    const at = document.activeElement;
    if (!last || scrim.inert || (at && at !== document.body && at !== sheet)) return;
    (last.isConnected ? last : findFocus(sheet, lastName))?.focus({ preventScroll: true });
    if (!sheet.contains(document.activeElement)) sheet.focus({ preventScroll: true });
  });
  redrawn.observe(sheet, { childList: true, subtree: true, attributeFilter: ["disabled"] });

  const own = { scrim, leave };
  open.push(own);
  coverPage();
  sheet.focus({ preventScroll: true });

  const close = () => {
    const at = open.indexOf(own);
    if (at < 0) return;
    redrawn.disconnect();
    const onTop = at === open.length - 1;
    open.splice(at, 1);
    scrim.inert = true;
    coverPage();
    scrim.classList.remove("on");
    setTimeout(() => scrim.remove(), 200);
    if (!onTop || !from || !fromName) return;
    // The page may have been drawn anew under the sheet.
    (from.isConnected ? from : findFocus(document.getElementById("app")!, fromName))?.focus({ preventScroll: true });
  };
  return { sheet, close };
}
