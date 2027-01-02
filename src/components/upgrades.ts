import "../styles/upgrades.css";
import { convertFileSrc } from "@tauri-apps/api/core";
import {
  skylanderUpgrades,
  type SkylanderUpgrade,
  type SkylanderUpgrades,
  type UsedSkylander,
} from "../api";
import { nearest } from "../bigpicture/focus";
import { image, node } from "../menu/dom";
import { playTimeText } from "../playTime";
import type { Side } from "../figureDraft";
import { skylanderElement, skylanderPicture } from "../skylanders";
import { copyOffered, figureRead, followRead, gigabytes, readFigures, stopFigures } from "./figureRead";
import { icon } from "./icons";
import { locale, said, t } from "../language";

/// A Skylander's upgrades as a page of their own, as the game's upgrade menu
/// has them: what every one can buy on top, the Wow Pow and the Soul Gem to
/// each side, and the two paths below, the chosen one lit. Their names,
/// texts, prices and icons come from the player's own copy of a game. While
/// Omoio has none, they are numbered.

/// What is told of an upgrade once it is landed on.
const about = new WeakMap<HTMLElement, SkylanderUpgrade>();
/// The same for anything else on the page.
const notes = new WeakMap<HTMLElement, { name: string; text: string }>();

/// Has the foot of the page tell of `el` once it is landed on.
export function tells(el: HTMLElement, name: string, text: string): void {
  notes.set(el, { name, text });
}

/// The one the page opens on.
const FIRST = ".every .up-one";

const KINDS = { soul_gem: t("Soul Gem"), wow_pow: "Wow Pow" };

/// A Sensei's goes by a name of its own.
function powName(figure: UsedSkylander): string {
  return figure.class?.endsWith("sensei") ? t("Sky-Chi") : KINDS.wow_pow;
}

/// The upgrades by number, from what the figure's own file says.
function numbered(figure: UsedSkylander): SkylanderUpgrades {
  const { upgrades, path } = figure;
  const { basic, path: chosen, other_path: other, soul_gem: gem, wow_pow: pow } = upgrades!;
  const one = (kind: SkylanderUpgrade["kind"], name: string, bought: boolean, order = 1, side: Side | null = null): SkylanderUpgrade => ({
    kind,
    path: side,
    order,
    name,
    description: "",
    price: null,
    icon: null,
    bought,
  });
  const on = (side: Side) =>
    chosen.map((has, at) => one("path", t("Upgrade {n}", { n: at + 1 }), path === side ? has : path !== null && other[at] === true, at + 1, side));
  return {
    paths: [t("Left path"), t("Right path")].map((name) => ({ name, description: "" })),
    upgrades: [
      ...basic.map((has, at) => one("basic", t("Upgrade {n}", { n: at + 1 }), has, at + 1)),
      ...on("left"),
      ...on("right"),
      one("soul_gem", KINDS.soul_gem, gem),
      // Only some figures can have one, and the file doesn't say which.
      ...(pow ? [one("wow_pow", powName(figure), true)] : []),
    ],
    read_from: null,
  };
}

function gold(price: number): string {
  return t("{gold} gold", { gold: price.toLocaleString(locale) });
}

/// A text with the pad's buttons as keys, by what they do: which button is
/// which depends on the console and the pad.
function worded(text: string): (Node | string)[] {
  return text.split(/(\{(?:attack[123]|jump)\}|\n)/).map((part) => {
    if (part === "\n") return node("br", "");
    const button = /^\{(?:attack(\d)|jump)\}$/.exec(part);
    return button ? node("kbd", "up-key", button[1] ? t("Attack {n}", { n: button[1] }) : t("Jump")) : part;
  });
}

/// A Wow Pow's name without the words "Wow Pow", which the label over it
/// has. The games' languages write them with a space or a hyphen, and then
/// a hyphen, a dash or a colon.
function powOwnName(name: string): string {
  const own = name.replace(/^Wow[ -]Pow!?\s*[-–:]\s*/i, "");
  return own.charAt(0).toUpperCase() + own.slice(1);
}

function card(one: SkylanderUpgrade, nav: boolean): HTMLButtonElement {
  const made = node("button", `up-one ${one.bought ? "on" : ""}${one.kind in KINDS ? " rare" : ""}${nav ? " nav" : ""}`);
  made.dataset.key = `upgrade:${one.kind}:${one.path ?? ""}:${one.order}`;
  made.tabIndex = -1;
  const spot = node("span", "up-pic");
  const number = () => node("span", "up-number", one.kind in KINDS ? "" : String(one.order));
  if (one.icon) {
    const picture = image(convertFileSrc(one.icon));
    picture.onerror = () => picture.replaceWith(number());
    spot.append(picture);
  } else {
    spot.append(number());
  }
  spot.append(node("span", "up-mark"));
  const name = one.kind === "wow_pow" ? powOwnName(one.name) : one.name;
  made.append(spot, node("b", "", name), node("small", ""));
  about.set(made, one);
  paintCard(made);
  return made;
}

/// `was` is whether the figure has it, while it is being changed.
function paintCard(made: HTMLElement, was?: boolean): void {
  const one = about.get(made)!;
  const changed = was !== undefined && was !== one.bought;
  made.classList.toggle("on", one.bought);
  made.classList.toggle("changed", changed);
  // A lock says it can't be had.
  made.querySelector(".up-mark")!.innerHTML = icon(one.bought ? "check" : was === undefined || one.kind === "wow_pow" ? "lock" : "plus");
  const bought = one.bought ? t("Bought") : one.price === null ? t("Not bought") : gold(one.price);
  made.querySelector("small")!.textContent = !changed ? bought : one.bought ? t("Added ## an upgrade, not saved yet") : t("Taken away ## an upgrade, not saved yet");
  if (was === undefined || one.kind === "wow_pow") return;
  made.setAttribute("aria-pressed", String(one.bought));
  made.setAttribute("aria-label", one.bought ? t("{upgrade}, bought", { upgrade: one.name }) : t("{upgrade}, not bought", { upgrade: one.name }));
  made.dataset.hint = one.bought ? t("Take away") : t("Add");
}

/// Tells of what `el` is, at the foot of the page. Big Picture calls
/// it as its highlight lands, since a pad moves that without the page's own
/// focus.
export function upgradeLanded(el: HTMLElement): void {
  const [one, note] = [about.get(el), notes.get(el)];
  const page = el.closest(".up");
  if (!page || !(one || note)) return;
  page.querySelector(".up-one.shown")?.classList.remove("shown");
  const told = page.querySelector(".up-told")!;
  if (!one) {
    const head = node("p", "up-say-h");
    head.append(node("b", "", note!.name));
    return told.replaceChildren(head, ...(note!.text ? [node("p", "", note!.text)] : []));
  }
  el.classList.add("shown");
  const kind = one.kind === "basic" ? t("Basic upgrade") : el.closest(".up-group")!.querySelector("h2")!.textContent!;
  const head = node("p", "up-say-h");
  head.append(node("b", "", one.name));
  if (kind !== one.name) head.append(node("span", "", kind));
  const bought = one.bought ? t("Bought") : one.price === null ? t("Not bought") : t("Not bought, {gold}", { gold: gold(one.price) });
  head.append(node("span", one.bought ? "on" : "", el.classList.contains("changed") ? el.querySelector("small")!.textContent! : bought));
  const text = node("p", "");
  text.append(...worded(one.description));
  told.replaceChildren(head, ...(one.description ? [text] : []));
}

/// Offers to get a game's pictures, for what `why` says, and calls `again`
/// once they are there.
export function picturesOffer({ title_id: id, again: older }: NonNullable<SkylanderUpgrades["read_from"]>, why: string, again: () => void, nav = false): HTMLElement {
  const line = node("div", "up-offer");
  const words = node("p", "");
  words.setAttribute("role", "status");
  const button = node("button", `small-btn${nav ? " nav" : ""}`);
  button.dataset.key = "upgrade:get";
  line.append(words, button);
  let was = figureRead(id).got;
  followRead(line, () => {
    const read = figureRead(id);
    if (read.got !== null && was === null) return again();
    was = read.got;
    const label = older ? t("Get pictures again") : t("Get pictures");
    button.textContent = read.running ? t("Stop") : copyOffered(read) ? t("Make a copy") : label;
    words.textContent = read.running
      ? read.step === "copy"
        ? t("Making a temporary copy of the game… {percent}%", { percent: read.percent })
        : t("Reading the pictures from your game… {percent}%", { percent: read.percent })
      : read.copy
        ? t("The pictures can't be read from the game as it's stored. A temporary copy needs {need} for a few minutes, and {free} is free.", { need: gigabytes(read.copy.need), free: gigabytes(read.copy.free) })
        : read.said
          ? said(read.said)
          : why;
  });
  button.onclick = () => void (figureRead(id).running ? stopFigures(id) : readFigures(id, copyOffered(figureRead(id))));
  return line;
}

export interface Found {
  figure: UsedSkylander;
  known: SkylanderUpgrades;
}

/// What the page needs, asked before it is drawn. Null for a figure with no
/// upgrades to show.
export async function findUpgrades(figure: UsedSkylander): Promise<Found | null> {
  if (!figure.upgrades) return null;
  const found = await skylanderUpgrades(figure.file).catch(() => null);
  const byNumber = numbered(figure);
  if (!found?.upgrades.length) return { figure, known: { ...byNumber, read_from: found?.read_from ?? null } };
  const pow = (one: SkylanderUpgrade) => one.kind === "wow_pow";
  const { path } = figure;
  const upgrades = found.upgrades.map((one) =>
    // The games read here sell nothing on the path not taken.
    path && one.path && one.path !== path ? { ...one, price: null } : one
  );
  // One is bought, and the game read can't say which it is.
  if (!upgrades.some(pow)) upgrades.push(...byNumber.upgrades.filter(pow));
  return { figure, known: { ...found, upgrades } };
}

/// Whether nothing is known of them but their numbers.
export const onlyNumbered = ({ upgrades }: SkylanderUpgrades): boolean => upgrades.every((one) => !one.description);

function offer(from: NonNullable<SkylanderUpgrades["read_from"]>, numbered: boolean, again: () => void, nav: boolean): HTMLElement {
  const { title } = from;
  const why = !numbered
    ? t("Some of these upgrades are missing their picture. Get the pictures from {title} again to add them.", { title })
    : from.again
      ? t("Get the pictures from {title} again to see what these upgrades are.", { title })
      : t("Get the pictures from {title} to see what these upgrades are.", { title });
  return picturesOffer(from, why, again, nav);
}

/// How the page differs while the figure is being changed.
export interface Changing {
  /// In place of the facts at the top.
  head: HTMLElement;
  /// Under what the upgrade landed on does.
  foot: HTMLElement;
  /// False leaves the upgrades out, for a figure that can't have them changed.
  upgrades: boolean;
  press(one: SkylanderUpgrade, card: HTMLElement): void;
  choose(path: Side): void;
  /// Why it can't be put on another path, if it can't.
  keepsPath: string | null;
}

/// The page itself. `nav` marks what a pad can land on, for Big Picture;
/// without it the arrow keys move among the upgrades. `again` is called when
/// their names have been read from a game, to find and draw them anew.
export function upgradesPage({ figure, known }: Found, again: () => void, nav = false, changing?: Changing): HTMLElement {
  const page = node("section", "up");
  const tree = changing?.upgrades !== false;
  page.setAttribute("aria-label", t("{name}'s upgrades", { name: figure.name }));
  const of = (kind: SkylanderUpgrade["kind"], side: Side | null = null) => known.upgrades.filter((one) => one.kind === kind && one.path === side);
  const { path } = figure;

  // What it can have: the other path is only for it if it was bought.
  const its = known.upgrades.filter((one) => one.path === null || one.path === (path ?? "left") || one.bought);
  const head = node("header", "up-head");
  const words = node("div", "up-title");
  const line = skylanderElement(figure);
  if (figure.half && !figure.name.toLowerCase().includes(figure.half)) line.append(node("span", "up-half", figure.half === "top" ? t("Top half") : t("Bottom half")));
  words.append(node("h1", "", figure.name), line);
  const facts = node("dl", "up-facts");
  for (const [label, value] of [
    [t("Level"), figure.level?.toString()],
    [t("Gold"), figure.gold?.toLocaleString(locale)],
    [t("Played"), figure.seconds === null ? undefined : playTimeText(figure.seconds)],
    [t("Upgrades"), t("{n} of {all}", { n: its.filter((one) => one.bought).length, all: its.length })],
  ]) {
    if (!value) continue;
    const fact = node("div", "");
    fact.append(node("dt", "", label), node("dd", "", value));
    facts.append(fact);
  }
  head.append(skylanderPicture(figure), words, changing?.head ?? facts);

  const group = (className: string, label: string, all: SkylanderUpgrade[]) => {
    const box = node("div", `up-group ${className}`);
    box.setAttribute("role", "group");
    box.setAttribute("aria-label", label);
    const row = node("div", "up-row");
    row.append(...all.map((one) => card(one, nav)));
    box.append(node("h2", "", label), row);
    return box;
  };
  const top = node("div", "up-top");
  // An empty place keeps the rest in the middle.
  const side = (kind: "wow_pow" | "soul_gem") => (of(kind).length > 0 ? group("", kind === "wow_pow" ? powName(figure) : KINDS[kind], of(kind)) : node("div", ""));
  top.append(side("wow_pow"), group("every", t("Basic upgrades"), of("basic")), side("soul_gem"));

  const fork = node("div", "up-fork");
  const ways = node("div", "up-ways");
  for (const [at, which] of (["left", "right"] as const).entries()) {
    fork.append(node("span", which));
    const { name, description } = known.paths[at];
    const box = group(`up-way-card ${which}`, name, of("path", which));
    const state = node("div", "up-chosen");
    state.append(node("span", ""));
    if (changing) {
      const choose = node("button", nav ? "bp-btn nav" : "small-btn", t("Choose this path"));
      choose.dataset.key = `path:${which}`;
      choose.setAttribute("aria-label", t("Choose this path: {path}", { path: name }));
      choose.setAttribute("aria-disabled", String(changing.keepsPath !== null));
      choose.onclick = () => changing.choose(which);
      tells(choose, name, changing.keepsPath ?? description);
      state.append(choose);
    }
    box.querySelector("h2")!.after(state);
    ways.append(box);
  }

  const say = node("div", "up-say");
  say.dataset.foot = "";
  const told = node("div", "up-told");
  told.setAttribute("aria-live", "polite");
  say.append(told, ...(changing ? [changing.foot] : []));
  const body = node("div", "up-tree");
  body.append(top, fork, ways);
  page.append(head, ...(known.read_from && tree ? [offer(known.read_from, onlyNumbered(known), again, nav)] : []), ...(tree ? [body] : []), say);

  const cards = [...body.querySelectorAll<HTMLElement>(".up-one")];
  const first = body.querySelector<HTMLElement>(FIRST)!;
  if (!nav) {
    // One Tab stop, moved in with the arrows.
    first.tabIndex = 0;
    page.addEventListener("focusin", (event) => {
      const at = event.target as HTMLElement;
      if (about.has(at)) for (const each of cards) each.tabIndex = each === at ? 0 : -1;
      upgradeLanded(at);
    });
    body.addEventListener("keydown", (event) => {
      const move = ({ ArrowUp: "up", ArrowDown: "down", ArrowLeft: "left", ArrowRight: "right" } as const)[event.key];
      const next = move && nearest(event.target as HTMLElement, cards, move);
      if (!next) return;
      event.preventDefault();
      next.focus();
    });
  }
  for (const each of cards) {
    each.addEventListener("pointerdown", () => upgradeLanded(each));
    if (changing) each.onclick = () => changing.press(about.get(each)!, each);
  }
  paintPaths(page, path);
  upgradeLanded(first);
  return page;
}

/// Lights the way to the chosen path and says how much of it is bought.
function paintPaths(page: HTMLElement, path: Side | null): void {
  for (const box of page.querySelectorAll<HTMLElement>(".up-way-card")) {
    const chosen = path !== null && box.classList.contains(path);
    box.classList.toggle("on", chosen);
    const all = box.querySelectorAll(".up-one").length;
    const has = box.querySelectorAll(".up-one.on").length;
    const state = [chosen ? t("Chosen path") : path ? t("Not chosen") : t("Not chosen yet"), chosen || has > 0 ? t("{n} of {all}", { n: has, all }) : ""];
    const [says, choose] = box.querySelector(".up-chosen")!.children as unknown as HTMLElement[];
    says.textContent = state.filter(Boolean).join(", ");
    if (!choose) continue;
    says.classList.toggle("gone", !chosen && has === 0);
    choose.classList.toggle("gone", chosen);
  }
  for (const way of page.querySelectorAll(".up-fork span")) way.classList.toggle("on", path !== null && way.classList.contains(path));
}

/// Shows the upgrades of a page that is being changed as they are to be.
/// Its pictures stay where they are, so nothing blinks.
export function paintUpgrades(page: HTMLElement, path: Side | null, has: (one: SkylanderUpgrade) => { was: boolean; is: boolean }): void {
  for (const card of page.querySelectorAll<HTMLElement>(".up-one")) {
    const one = about.get(card)!;
    const { was, is } = has(one);
    one.bought = is;
    paintCard(card, was);
  }
  paintPaths(page, path);
  const shown = page.querySelector<HTMLElement>(".up-one.shown");
  if (shown) upgradeLanded(shown);
}

export interface Cover {
  sheet: HTMLElement;
  /// Puts a page in it, from its top.
  show(page: HTMLElement): void;
  close(): void;
}

/// Whether such a page is over a place already.
export const isCovered = (over: HTMLElement): boolean => over.querySelector(":scope > .up-over") !== null;

/// Lays an empty page over a whole place on the desktop: `over` is what the
/// place is drawn in. Its button and Escape do `leave`. Closing gives the
/// focus back to what had it, if that is still there.
export function coverPlace(over: HTMLElement, label: string, leave: () => void): Cover {
  const from = document.activeElement as HTMLElement | null;
  const behind = [...over.children] as HTMLElement[];
  const sheet = node("div", "up-over");
  const back = node("button", "up-back");
  back.innerHTML = icon("x");
  back.setAttribute("aria-label", label);
  back.onclick = leave;
  // Heard before the place, which would close what is behind.
  const onKey = (event: KeyboardEvent) => {
    if (event.key !== "Escape" || document.querySelector(".scrim") || sheet.getClientRects().length === 0) return;
    event.preventDefault();
    leave();
  };
  document.addEventListener("keydown", onKey, true);
  for (const each of behind) each.inert = true;
  over.append(sheet);
  return {
    sheet,
    show(page) {
      sheet.replaceChildren(page, back);
      sheet.scrollTop = 0;
    },
    close() {
      document.removeEventListener("keydown", onKey, true);
      for (const each of behind) each.inert = false;
      sheet.remove();
      if (from?.isConnected) from.focus();
    },
  };
}

/// Opens the page over a whole place on the desktop.
export async function openUpgrades(over: HTMLElement, figure: UsedSkylander): Promise<void> {
  const found = await findUpgrades(figure);
  if (!found || isCovered(over)) return;
  const cover = coverPlace(over, t("Close the upgrades"), () => cover.close());
  const draw = (next: Found) => {
    cover.show(
      upgradesPage(next, () => {
        if (cover.sheet.isConnected) void findUpgrades(figure).then((read) => read && draw(read));
      })
    );
    cover.sheet.querySelector<HTMLElement>(FIRST)!.focus({ preventScroll: true });
  };
  draw(found);
}
