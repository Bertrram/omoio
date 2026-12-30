import { convertFileSrc } from "@tauri-apps/api/core";
import { visitFigures, visitMake, visitOff, visitOffers, visitPut, type FigureKind, type OfferedFigure, type OwnFigure } from "../api";
import { lines } from "../components/icons";
import { centreHalf, image, node, svg } from "../menu/dom";
import { ELEMENT_MARKS, ELEMENT_NAMES, ELEMENTS } from "../menu/elements";
import { KIND_MARKS } from "../menu/kinds";
import { matches } from "../menu/search";
import { needsSecond } from "./toySecond";
import type { CoopState, FromHost, ToPage } from "./types";
import type { Visit } from "./visitWords";
import { list, said, t } from "../language";

/// A friend's own figures in the host's game: the portal menu in the window
/// with the picture, and what the other screens say of them. Beside the saved
/// ones it has every character the host's emulator makes a new figure of, once
/// the host's Omoio has said which: one from before this never does, and then
/// the saved ones are all there is. The rest of playing with a friend speaks of
/// any game.

export const MENU = t("Portal menu");

/// Under the friend's own steps, while they wait for the game to start.
export const BRING = t("Your saved figures can come along. Once the game is on, open the menu in its window and choose Portal menu.");

/// Added to the question whether to leave.
export const HOME_FIRST = t("Your figures come home first.");

/// Whether this player can bring any, as the host has said.
export function brings(state: CoopState): boolean {
  return state.side === "friend" && state.figures;
}

export type Figures = Extract<ToPage, { t: "figures" }>;

export const NONE: Figures = { t: "figures", on: [], mine: [], said: null };

type Characters = Extract<FromHost, { t: "characters" }>;

/// More than all the games together have, so a host can't fill this PC with them.
const MOST_CHARACTERS = 6_000;

/// The characters the host's emulator makes. The host says them once on a
/// connection, in parts and in order, and that may be before the game is on
/// here. So which game it is comes from the host's welcome, which is always
/// before them.
export class Offers {
  private list: Characters["list"] = [];
  /// Those this player can pick, with what Omoio knows of them.
  all: OfferedFigure[] = [];

  /// True once the whole list is there to pick from.
  async hear({ part, of, list }: Characters, { console, title }: Pick<Visit, "console" | "title">): Promise<boolean> {
    if (!Array.isArray(list) || (part !== 1 && this.list.length > MOST_CHARACTERS)) return false;
    const now = part === 1 ? list : [...this.list, ...list];
    this.list = now;
    if (part !== of || !console) return false;
    const all = await visitOffers(console, title, now).catch(() => []);
    // Another list has begun.
    if (this.list !== now) return false;
    this.all = all;
    return true;
  }
}

/// Who puts the figures on, for a player who can bring none into this game.
/// `null` where they can, before the game, and in a game without figures.
export function hostPuts(visit: Visit): string | null {
  if (visit.figures || !visit.way || visit.phase === "waiting" || !/skylanders|disney infinity|lego dimensions/i.test(visit.title)) return null;
  return t("{host} puts the figures on for both of you. Say which one you want.", { host: visit.host ?? t("Your friend") });
}

/// How this player gets into the game, where pressing any button isn't how.
/// `button` is what the right face button is called on what they play with.
/// Trap Team and SWAP Force on the Wii U take only the Wii U's A for it, show
/// only now and then that they do, and turn a second Skylander away before it
/// (tried 25 and 30 December 2026). In the others player 2 is
/// in once there is a Skylander for them, and no story answers them before a
/// level. Imaginators and SuperChargers have races too, where that isn't so.
export function joinWords(visit: Visit, button: string | null): string | null {
  if (visit.way === "two" && visit.console === "wiiu" && /trap team|swap force/i.test(visit.title)) {
    return button && t("In the game, press {button} when it shows Join. Your Skylander goes on after that.", { button });
  }
  if (!needsSecond(visit)) return null;
  const host = visit.host ?? t("Your friend");
  if (visit.figures) return t("In the story, your buttons work once {host} is in a level and your own Skylander is on. Choose one in the portal menu.", { host });
  return t("In the story, your buttons work once {host} is in a level and has put a second Skylander on.", { host });
}

/// What the host has on the portal, in a line. `none` when this player has no
/// figure to put on after it.
function hostHas(now: Figures, host: string, none: boolean): string {
  const names = now.on.filter((slot) => slot.owner === "host").map((slot) => slot.name);
  if (names.length === 0 && none) return t("{host} has nothing on the portal yet.", { host });
  if (names.length === 0) return t("{host} puts a Skylander on first. Then yours can go on.", { host });
  return t("{host} has {names} on the portal.", { host, names: list(names) });
}

/// One figure in the menu: a saved one, or a character there may be one of.
interface Item {
  name: string;
  id: number;
  variant: number;
  element: OwnFigure["element"];
  kind: FigureKind;
  picture: string | null;
  half?: OfferedFigure["half"];
  saved?: OwnFigure;
}

interface Tab {
  label: string;
  /// The shape beside the label, and whose colour it has.
  mark?: string;
  tint?: string;
  items: Item[];
}

const MARKS: Record<string, string> = { ...ELEMENT_MARKS, ...KIND_MARKS };
const SWAPPER = lines("shuffle");
const KINDS: [FigureKind, string][] = [
  ["item", t("Items")],
  ["adventure", t("Adventure packs")],
  ["vehicle", t("Vehicles")],
  ["trophy", t("Trophies")],
];

const byName = (a: Item, b: Item) => a.name.localeCompare(b.name);
const keyOf = (item: Item | undefined) => item && (item.saved?.path ?? `${item.id}-${item.variant}`);

export interface FigureMenu {
  box: HTMLElement;
  /// A press of a place on the pad, or of the key for it.
  press(place: string): void;
  /// Goes back out of a search. False with nothing to go back from.
  back(): boolean;
  /// Whether a key is typing for the search, which then gets it.
  types(event: KeyboardEvent): boolean;
  told(now: Figures): void;
  /// The host has said what can be made.
  offer(characters: OfferedFigure[]): void;
  /// What the bottom face button does to the one picked, or nothing with no
  /// figure there.
  does(): string;
}

/// The menu, with `now` in it. `drawn` is called when what the buttons do has
/// changed, and `named` is what the player's pad or keyboard calls a place.
export function figureMenu(
  first: Figures,
  visit: Pick<Visit, "host">,
  characters: OfferedFigure[],
  named: (place: string) => string,
  drawn: () => void,
  failed: (words: string) => void,
): FigureMenu {
  const host = visit.host ?? t("Your friend");
  let now = first;
  let own: OwnFigure[] | null = null;
  let offers = characters;
  let tabs: Tab[] = [];
  let tab = 0;
  let at = 0;
  /// Whether the tab it opens at has been chosen.
  let opened = false;
  const box = node("div", "visit-figures");
  const line = node("p", "visit-card-line");
  const told = node("p", "visit-said");
  told.setAttribute("role", "status");
  const nav = node("div", "visit-nav");
  const bar = node("div", "visit-tabs");
  bar.setAttribute("role", "tablist");
  const field = node("input", "visit-search");
  field.type = "text";
  field.placeholder = t("Search");
  field.setAttribute("aria-label", t("Search"));
  field.maxLength = 60;
  field.spellcheck = false;
  field.oninput = () => {
    at = 0;
    grid.scrollTop = 0;
    draw();
  };
  const bumpers = (["LB", "RB"] as const).map((place) => {
    const button = node("button", "visit-bumper");
    button.tabIndex = -1;
    button.setAttribute("aria-label", place === "LB" ? t("Previous tab") : t("Next tab"));
    button.append(node("kbd", "visit-cap", named(place)));
    button.onclick = () => press(place);
    return button;
  });
  nav.append(bumpers[0], bar, bumpers[1], field);
  const grid = node("div", "visit-tiles");
  box.append(line, told, nav, grid);

  const searching = () => offers.length > 0 && field.value.trim() !== "";
  const items = () => tabs[tab]?.items ?? [];
  const outOf = (item: Item | undefined) => now.mine.find((one) => one.path === item?.saved?.path);
  const isMaking = (item: Item | undefined) => Boolean(item && now.making?.[0] === item.id && now.making[1] === item.variant);

  function state(item: Item): string {
    const out = outOf(item);
    if (!out) return isMaking(item) && !item.saved ? t("Going on") : "";
    if (out.leaving) return t("Coming home");
    return out.slot === null ? t("Going on") : t("On the portal");
  }

  /// A character's tile puts on the figure of it that is out or was used last,
  /// and gets a new one only when there is none. Every Creation Crystal is a
  /// Skylander of its own, so those are always new.
  function savedFor(offer: OfferedFigure): OwnFigure | undefined {
    if (offer.kind === "crystal") return undefined;
    const same = (own ?? []).filter((figure) => figure.id === offer.id && figure.variant === offer.variant);
    return same.find((figure) => now.mine.some((one) => one.path === figure.path)) ?? same[0];
  }

  function build() {
    const kept = tabs[tab]?.label;
    const picked = keyOf(items()[at]);
    const saved: Item[] = (own ?? []).map((figure) => ({ ...figure, saved: figure }));
    const made = offers.map((offer): Item & OfferedFigure => ({ ...offer, saved: savedFor(offer) }));
    tabs = [{ label: t("Saved"), items: saved }];
    if (searching()) {
      const words = (item: Item) => [item.name, item.element && ELEMENT_NAMES.get(item.element)];
      const shown = new Set(made.map((item) => item.saved?.path));
      const all: Item[] = [...saved.filter((item) => !shown.has(item.saved?.path)), ...made];
      tabs = [{ label: t("Search"), items: all.filter((item) => matches(field.value, words(item))).sort(byName) }];
    } else if (offers.length > 0) {
      // A special edition that looks like the ordinary figure is found by
      // searching, as in the host's menu.
      const usual = made.filter((item) => !item.same_look);
      const whole = usual.filter((item) => item.kind === "character" && !item.half);
      const of = (label: string, mark: string | undefined, tint: string, found: Item[]): Tab => ({ label, mark, tint, items: found.sort(byName) });
      tabs.push(
        of(t("Traps"), MARKS.trap, "none", made.filter((item) => item.kind === "trap")),
        ...ELEMENTS.map(([element, label]) => of(label, MARKS[element], element, whole.filter((item) => item.element === element))),
        of(t("Other"), undefined, "none", whole.filter((item) => !ELEMENTS.some(([element]) => element === item.element))),
        of(t("Swappers"), SWAPPER, "none", usual.filter((item) => item.half)),
        of("Imaginators", MARKS.crystal, "none", usual.filter((item) => item.kind === "crystal")),
        ...KINDS.map(([kind, label]) => of(label, MARKS[kind], "none", usual.filter((item) => item.kind === kind))),
      );
      tabs = tabs.filter((each, index) => index === 0 || each.items.length > 0);
    }
    const again = tabs.findIndex((each) => each.label === kept);
    tab = Math.max(0, again);
    // With nothing saved, it opens at the first element with anyone to pick.
    if (!opened && own !== null && (own.length > 0 || offers.length > 0) && !searching()) {
      opened = true;
      if (own.length === 0 && tabs.length > 1) tab = Math.max(1, tabs.findIndex((each) => each.tint && each.tint !== "none"));
    }
    const found = again < 0 ? -1 : items().findIndex((item) => keyOf(item) === picked);
    at = found >= 0 ? found : Math.max(0, Math.min(at, items().length - 1));
  }

  function drawTabs() {
    nav.hidden = offers.length === 0;
    if (nav.hidden) return;
    bumpers.forEach((button) => (button.hidden = searching()));
    bar.replaceChildren(
      ...tabs.map((each, index) => {
        const button = node("button", index === tab ? "visit-tab sel" : "visit-tab");
        button.tabIndex = -1;
        button.setAttribute("role", "tab");
        button.setAttribute("aria-selected", String(index === tab));
        if (each.mark) {
          const mark = node("span", `visit-tab-mark tint-${each.tint}`);
          mark.innerHTML = svg(each.mark);
          button.append(mark);
        }
        button.append(each.label);
        button.onclick = () => showTab(index);
        return button;
      }),
    );
    bar.querySelector(".sel")?.scrollIntoView({ block: "nearest", inline: "nearest" });
  }

  function tileOf(item: Item, index: number): HTMLElement {
    const says = state(item);
    const tile = node("button", `visit-tile${index === at ? " sel" : ""}${says ? " out" : ""}`);
    const tint = `tint-${item.element ?? "none"}`;
    const shape = MARKS[item.element ?? item.kind] ?? ELEMENT_MARKS.figure;
    const picture = node("span", `visit-tile-picture ${tint}`);
    if (item.picture) {
      const art = image(convertFileSrc(item.picture));
      if (item.half) centreHalf(art, item.half);
      picture.append(art);
    } else picture.innerHTML = svg(shape);
    const name = node("span", `visit-tile-name ${tint}`);
    if (item.element) name.innerHTML = svg(shape);
    name.append(item.name);
    tile.append(picture, name, node("span", "visit-tile-state", says));
    tile.title = item.name;
    tile.setAttribute("aria-pressed", String(says !== ""));
    tile.onclick = (event) => {
      if (event.detail > 1) return;
      select(index);
      choose();
    };
    return tile;
  }

  function empty(): HTMLElement[] {
    const words = (...all: string[]) => all.map((each) => node("p", "visit-card-line", each));
    if (own === null) return words(t("Reading your figures"));
    if (searching()) return words(t("No figure found. Try fewer letters."));
    if (offers.length > 0) return words(t("No saved figures yet. Choose a character under its element and it is saved here."));
    return words(
      t("This menu shows the figures saved on your PC, and there are none for this game yet. {host} puts one on for you in the portal menu on their own PC. Say which one you want.", { host }),
      t("To bring your own next time, play a Skylanders game in Omoio on this PC. The figures you use there are saved."),
    );
  }

  function draw() {
    build();
    line.textContent = hostHas(now, host, own?.length === 0 && offers.length === 0);
    told.textContent = said(now.said ?? "");
    drawTabs();
    const tiles = items().map(tileOf);
    grid.replaceChildren(...(tiles.length > 0 ? tiles : empty()));
    const picked = grid.querySelector<HTMLElement>(".sel");
    if (document.activeElement !== field) picked?.focus({ preventScroll: true });
    picked?.scrollIntoView({ block: "nearest" });
    drawn();
  }

  function showTab(to: number) {
    if (to < 0 || to >= tabs.length || to === tab) return;
    tab = to;
    at = 0;
    field.blur();
    grid.scrollTop = 0;
    draw();
  }

  function select(to: number) {
    const tiles = [...grid.querySelectorAll<HTMLElement>(".visit-tile")];
    if (tiles.length === 0) return;
    tiles[at]?.classList.remove("sel");
    at = Math.max(0, Math.min(tiles.length - 1, to));
    tiles[at].classList.add("sel");
    tiles[at].focus({ preventScroll: true });
    tiles[at].scrollIntoView({ block: "nearest" });
    drawn();
  }

  /// How many tiles are in a row now.
  function across(): number {
    const tiles = [...grid.querySelectorAll<HTMLElement>(".visit-tile")];
    const below = tiles.findIndex((tile) => tile.offsetTop > tiles[0].offsetTop);
    return below < 0 ? Math.max(1, tiles.length) : below;
  }

  function choose() {
    const item = items()[at];
    // Until the saved ones are read, a character may have one already.
    if (!item || own === null) return;
    const out = outOf(item);
    // On its way in or home: it says so, and there is nothing to add.
    if ((out && (out.slot === null || out.leaving)) || (!item.saved && isMaking(item))) return;
    const { name, id, variant } = item;
    const asked = item.saved ? (out ? visitOff : visitPut)(item.saved.path) : visitMake({ name, id, variant });
    asked.catch(() => failed(t("Omoio couldn't do that. Try again.")));
  }

  function press(place: string) {
    if (place === "South") choose();
    else if (place === "Left") select(at - 1);
    else if (place === "Right") select(at + 1);
    else if (place === "Up" && at >= across()) select(at - across());
    else if (place === "Down") select(at + across());
    else if (place === "LB") showTab(tab - 1);
    else if (place === "RB") showTab(tab + 1);
  }

  /// The saved ones are read again once one is out that wasn't among them.
  let reading = false;
  function read() {
    if (reading) return;
    reading = true;
    void visitFigures()
      .then(
        (figures) => {
          // Those that are out come first, so they are there to take back.
          const isOut = (figure: OwnFigure) => now.mine.some((one) => one.path === figure.path);
          own = [...figures.filter(isOut), ...figures.filter((figure) => !isOut(figure))];
          draw();
        },
        () => failed(t("Omoio couldn't read your figures. Try again.")),
      )
      .finally(() => (reading = false));
  }

  read();
  draw();

  return {
    box,
    press,
    back() {
      if (!searching() && document.activeElement !== field) return false;
      field.value = "";
      field.blur();
      opened = false;
      at = 0;
      draw();
      return true;
    },
    types(event) {
      if (nav.hidden || event.ctrlKey || event.metaKey) return false;
      const typing = document.activeElement === field;
      if (event.key.length > 1) return typing && ["Backspace", "Delete", "Home", "End"].includes(event.key);
      if (!typing && event.key === " ") return false;
      field.focus();
      return true;
    },
    told(message) {
      now = message;
      if (own && now.mine.some((one) => !own?.some((figure) => figure.path === one.path))) read();
      draw();
    },
    offer(all) {
      offers = all;
      draw();
    },
    does: () => (items().length === 0 || own === null ? "" : outOf(items()[at]) ? t("Take off") : t("Put on")),
  };
}
