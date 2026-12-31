import { icon } from "./icons";
import { node } from "../menu/dom";
import { store, type ViewId } from "../state";

/// A place with a rail of its own: what to look for on the left, the stage,
/// and a drawer on the right. Built once and updated in place, so typing in
/// the search, scrolling and the keyboard's place outlive every change of
/// the store.
export interface Place {
  root: HTMLElement;
  head: HTMLElement;
  list: HTMLElement;
  stage: HTMLElement;
  drawer: HTMLElement;
}

/// `arrived` runs each time the place comes on the screen, and again when
/// the library changes under it. `leave` closes what Escape closes. Ctrl+F
/// is main.ts's, as for every page.
export function place(view: ViewId, name: string, arrived: () => void, leave: () => void): Place {
  const root = node("div", `collection ${view} gone`);
  const rail = node("nav", "rail");
  rail.setAttribute("aria-label", name);
  const head = node("div", "rail-head");
  const list = node("div", "rail-list");
  rail.append(head, list);
  const stage = node("main", "stage");
  const drawer = node("aside", "detail fig-drawer hidden");
  root.append(rail, stage, drawer);

  let shown = false;
  let games = store.get().games;
  store.subscribe((state) => {
    const here = state.view === view && !state.playing && !state.bigPicture;
    const changed = here && (!shown || state.games !== games);
    shown = here;
    games = state.games;
    root.classList.toggle("gone", !here);
    if (changed) arrived();
  });

  document.addEventListener("keydown", (event) => {
    if (!shown || event.defaultPrevented || document.querySelector(".scrim")) return;
    if (event.key === "Escape" && !clearSearch()) leave();
  });
  return { root, head, list, stage, drawer };
}

/// Empties the search the keyboard is in, or the one given, and says whether there
/// was anything in it.
export function clearSearch(box: Element | null = document.activeElement): boolean {
  if (!(box instanceof HTMLInputElement) || !box.closest(".search") || !box.value) return false;
  box.value = "";
  box.dispatchEvent(new Event("input"));
  return true;
}

/// Draws something again without the keyboard losing its place: what had the
/// focus is found again by the game, figure or setting it belongs to and by
/// what it says.
export function keepFocus(box: HTMLElement, draw: () => void): void {
  const had = document.activeElement as HTMLElement | null;
  const name = had && had !== box && box.contains(had) ? focusName(had) : null;
  draw();
  if (!name || box.contains(document.activeElement)) return;
  findFocus(box, name)?.focus({ preventScroll: true });
}

/// What `focusName` said of something in `box` before it was drawn anew.
export function findFocus(box: HTMLElement, name: FocusName): HTMLElement | undefined {
  const all = [...box.querySelectorAll<HTMLElement>("button, a, input, select, [tabindex]")].map((each) => ({ each, own: focusName(each) }));
  const again = all.find(({ own }) => own.of === name.of && own.says === name.says) ?? (name.of ? all.find(({ own }) => own.of === name.of) : undefined);
  return again?.each;
}

export interface FocusName {
  of: string;
  says: string;
}

export function focusName(item: HTMLElement): FocusName {
  const near = item.closest<HTMLElement>("[data-key], [data-game], .setting");
  return {
    of: near?.dataset.key ?? near?.dataset.game ?? near?.querySelector(".setting-k")?.textContent ?? "",
    says: item.getAttribute("aria-label") ?? item.textContent ?? "",
  };
}

/// Makes a list or a grid of buttons one Tab stop, with the arrows moving
/// inside it. Returns what says where that stop is, after a redraw.
export function roving(box: HTMLElement): (item: HTMLElement | undefined) => void {
  let stop: HTMLElement | undefined;
  const stopAt = (item: HTMLElement | undefined) => {
    if (stop) stop.tabIndex = -1;
    stop = item;
    if (stop) stop.tabIndex = 0;
  };
  box.addEventListener("focusin", (event) => stopAt(event.target as HTMLElement));
  box.addEventListener("keydown", (event) => {
    const items = [...box.querySelectorAll<HTMLElement>("button")];
    const at = items.indexOf(document.activeElement as HTMLElement);
    if (at < 0) return;
    const across = items.filter((item) => item.offsetTop === items[0].offsetTop).length;
    const step: Record<string, number> = { ArrowDown: at + across, ArrowUp: at - across, Home: 0, End: items.length - 1 };
    if (across > 1) Object.assign(step, { ArrowRight: at + 1, ArrowLeft: at - 1 });
    if (!(event.key in step)) return;
    event.preventDefault();
    items[step[event.key]]?.focus();
  });
  return stopAt;
}

export function searchField(placeholder: string, typed: (text: string) => void): HTMLElement {
  const box = node("div", "search");
  box.innerHTML = icon("search");
  const input = node("input", "");
  input.type = "text";
  input.placeholder = placeholder;
  input.setAttribute("aria-label", placeholder);
  // The list isn't made anew for every letter, only once the typing rests. An
  // emptied box brings everything back at once.
  let pause: number | undefined;
  input.oninput = () => {
    window.clearTimeout(pause);
    if (input.value) pause = window.setTimeout(() => typed(input.value.trim()), 100);
    else typed("");
  };
  box.append(input);
  return box;
}

export function select<T extends string>(label: string, options: [T, string][], now: T, choose: (value: T) => void): HTMLSelectElement {
  const made = node("select", "select");
  made.setAttribute("aria-label", label);
  made.append(...options.map(([value, text]) => new Option(text, value, false, value === now)));
  made.onchange = () => choose(made.value as T);
  return made;
}

/// A few choices side by side, one of them on.
export function segmented<T extends string>(label: string, options: [T, string][], now: T, choose: (value: T) => void): HTMLElement {
  const made = node("div", "seg");
  made.setAttribute("role", "group");
  made.setAttribute("aria-label", label);
  const buttons = options.map(([value, text]) => {
    const button = node("button", "", text);
    button.setAttribute("aria-pressed", String(value === now));
    button.onclick = () => {
      for (const each of buttons) each.setAttribute("aria-pressed", String(each === button));
      choose(value);
    };
    return button;
  });
  made.append(...buttons);
  return made;
}

/// A line in the rail: a mark or a picture, its name, and a count.
export function railItem(mark: HTMLElement | string, label: string, count: string, on: boolean, open: () => void): HTMLButtonElement {
  const item = node("button", "rail-item");
  if (typeof mark === "string") item.innerHTML = mark;
  else item.append(mark);
  item.append(node("span", "rail-name", label), node("span", "rail-n", count));
  item.tabIndex = -1;
  if (on) item.setAttribute("aria-current", "true");
  item.onclick = () => {
    item.parentElement?.querySelector("[aria-current]")?.removeAttribute("aria-current");
    item.setAttribute("aria-current", "true");
    open();
  };
  return item;
}

export function stageHead(title: string, facts: string): HTMLElement {
  const head = node("div", "stage-h");
  head.append(node("h1", "view-title", title), node("div", "view-sub", facts));
  return head;
}
