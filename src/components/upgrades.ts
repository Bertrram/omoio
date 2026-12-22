import "../styles/upgrades.css";
import { convertFileSrc } from "@tauri-apps/api/core";
import {
  getFigurePictures,
  onFigurePictures,
  skylanderUpgrades,
  stopFigurePictures,
  type SkylanderUpgrade,
  type SkylanderUpgrades,
  type UsedSkylander,
} from "../api";
import { nearest } from "../bigpicture/focus";
import { image, node } from "../menu/dom";
import { playTimeText } from "../playTime";
import { skylanderElement, skylanderPicture } from "../skylanders";
import { icon } from "./icons";

/// A Skylander's upgrades as a page of their own, as the game's upgrade menu
/// has them: what every one can buy on top, the Wow Pow and the Soul Gem to
/// each side, and the two paths below, the chosen one lit. Their names,
/// texts, prices and icons come from the player's own copy of a game. While
/// Omoio has none, they are numbered.

type Side = "left" | "right";

/// What is told of an upgrade once it is landed on.
const about = new WeakMap<HTMLElement, SkylanderUpgrade>();

/// The one the page opens on.
const FIRST = ".every .up-one";

const KINDS = { soul_gem: "Soul Gem", wow_pow: "Wow Pow" };

/// A Sensei's goes by a name of its own.
function powName(figure: UsedSkylander): string {
  return figure.class?.endsWith("sensei") ? "Sky-Chi" : KINDS.wow_pow;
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
    chosen.map((has, at) => one("path", `Upgrade ${at + 1}`, path === side ? has : path !== null && other[at] === true, at + 1, side));
  return {
    paths: ["Left path", "Right path"].map((name) => ({ name, description: "" })),
    upgrades: [
      ...basic.map((has, at) => one("basic", `Upgrade ${at + 1}`, has, at + 1)),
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
  return `${price.toLocaleString()} gold`;
}

/// A text with the pad's buttons as keys, by what they do: which button is
/// which depends on the console and the pad.
function worded(text: string): (Node | string)[] {
  return text.split(/(\{(?:attack[123]|jump)\}|\n)/).map((part) => {
    if (part === "\n") return node("br", "");
    const button = /^\{(?:attack(\d)|jump)\}$/.exec(part);
    return button ? node("kbd", "up-key", button[1] ? `Attack ${button[1]}` : "Jump") : part;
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
  const mark = node("span", "up-mark");
  mark.innerHTML = icon(one.bought ? "check" : "lock");
  spot.append(mark);
  const name = one.kind === "wow_pow" ? powOwnName(one.name) : one.name;
  const state = one.bought ? "Bought" : one.price === null ? "Not bought" : gold(one.price);
  made.append(spot, node("b", "", name), node("small", "", state));
  about.set(made, one);
  return made;
}

/// Tells of the upgrade `el` is, at the foot of the page. Big Picture calls
/// it as its highlight lands, since a pad moves that without the page's own
/// focus.
export function upgradeLanded(el: HTMLElement): void {
  const one = about.get(el);
  const page = el.closest(".up");
  if (!one || !page) return;
  page.querySelector(".up-one.shown")?.classList.remove("shown");
  el.classList.add("shown");
  const kind = one.kind === "basic" ? "Basic upgrade" : el.closest(".up-group")!.querySelector("h2")!.textContent!;
  const head = node("p", "up-say-h");
  head.append(node("b", "", one.name));
  if (kind !== one.name) head.append(node("span", "", kind));
  head.append(node("span", one.bought ? "on" : "", one.bought ? "Bought" : one.price === null ? "Not bought" : `Not bought, ${gold(one.price)}`));
  const text = node("p", "");
  text.append(...worded(one.description));
  page.querySelector(".up-say")!.replaceChildren(head, ...(one.description ? [text] : []));
}

/// What to do once a game's pictures have been got: draw the page now on
/// show again.
let read: () => void = () => {};
/// The line that offers to get them, one for each game, kept while a read
/// goes on so that a page drawn anew still has it.
const offers = new Map<string, HTMLElement>();

function offer({ title_id: id, title, again }: NonNullable<SkylanderUpgrades["read_from"]>, nav: boolean): HTMLElement {
  const kept = offers.get(id);
  if (kept) return kept;
  const line = node("div", "up-offer");
  const words = node("p", "", again ? `Get the pictures from ${title} again to see what these upgrades are.` : `Get the pictures from ${title} to see what these upgrades are.`);
  words.setAttribute("role", "status");
  const label = again ? "Get pictures again" : "Get pictures";
  const button = node("button", `small-btn${nav ? " nav" : ""}`, label);
  button.dataset.key = "upgrade:get";
  line.append(words, button);

  const size = (bytes: number) => `${Math.ceil(bytes / 2 ** 30)} GB`;
  let reading = false;
  let copy = false;
  button.onclick = async () => {
    if (reading) return stopFigurePictures();
    reading = true;
    offers.set(id, line);
    const agreed = copy;
    copy = false;
    button.textContent = "Stop";
    const say = (step: "copy" | "read", done: string) => {
      words.textContent = `${step === "copy" ? "Making a temporary copy of the game…" : "Reading the pictures from your game…"} ${done}`;
    };
    say(agreed ? "copy" : "read", "");
    const stopListening = onFigurePictures(({ title_id: which, step, done, of }) => {
      if (which === id && of > 0) say(step, `${Math.round((done / of) * 100)}%`);
    });
    try {
      const got = await getFigurePictures(id, agreed);
      if ("pictures" in got) {
        offers.delete(id);
        return read();
      }
      const { need, free } = got.copy;
      copy = free >= need;
      words.textContent = `The pictures can't be read from the game as it's stored. A temporary copy needs ${size(need)} for a few minutes, and ${size(free)} is free.`;
      button.textContent = copy ? "Make a copy" : label;
    } catch (err) {
      words.textContent = typeof err === "string" ? err : "Couldn't read the pictures. Try again.";
      button.textContent = label;
    } finally {
      reading = false;
      void stopListening.then((stop) => stop());
    }
  };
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
  const found = await skylanderUpgrades(figure.name).catch(() => null);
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

/// The page itself. `nav` marks what a pad can land on, for Big Picture;
/// without it the arrow keys move among the upgrades. `again` is called when
/// their names have been read from a game, to find and draw them anew.
export function upgradesPage({ figure, known }: Found, again: () => void, nav = false): HTMLElement {
  const page = node("section", "up");
  page.setAttribute("aria-label", `${figure.name}'s upgrades`);
  read = again;
  const of = (kind: SkylanderUpgrade["kind"], side: Side | null = null) => known.upgrades.filter((one) => one.kind === kind && one.path === side);
  const { path } = figure;

  // What it can have: the other path is only for it if it was bought.
  const its = known.upgrades.filter((one) => one.path === null || one.path === (path ?? "left") || one.bought);
  const head = node("header", "up-head");
  const words = node("div", "up-title");
  const line = skylanderElement(figure);
  if (figure.half && !figure.name.toLowerCase().includes(figure.half)) line.append(node("span", "up-half", figure.half === "top" ? "Top half" : "Bottom half"));
  words.append(node("h1", "", figure.name), line);
  const facts = node("dl", "up-facts");
  for (const [label, value] of [
    ["Level", figure.level?.toString()],
    ["Gold", figure.gold?.toLocaleString()],
    ["Played", figure.seconds === null ? undefined : playTimeText(figure.seconds)],
    ["Upgrades", `${its.filter((one) => one.bought).length} of ${its.length}`],
  ]) {
    if (!value) continue;
    const fact = node("div", "");
    fact.append(node("dt", "", label), node("dd", "", value));
    facts.append(fact);
  }
  head.append(skylanderPicture(figure), words, facts);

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
  top.append(side("wow_pow"), group("every", "Basic upgrades", of("basic")), side("soul_gem"));

  const fork = node("div", "up-fork");
  const ways = node("div", "up-ways");
  for (const [at, which] of (["left", "right"] as const).entries()) {
    const chosen = path === which;
    fork.append(node("span", `${which}${chosen ? " on" : ""}`));
    const all = of("path", which);
    const has = all.filter((one) => one.bought).length;
    const box = group(`up-way-card ${which}${chosen ? " on" : ""}`, known.paths[at].name, all);
    const state = [chosen ? "Chosen path" : path ? "Not chosen" : "Not chosen yet", chosen || has > 0 ? `${has} of ${all.length}` : ""];
    box.querySelector("h2")!.after(node("span", "up-chosen", state.filter(Boolean).join(", ")));
    ways.append(box);
  }

  const say = node("div", "up-say");
  say.setAttribute("aria-live", "polite");
  const body = node("div", "up-tree");
  body.append(top, fork, ways);
  page.append(head, ...(known.read_from ? [offer(known.read_from, nav)] : []), body, say);

  const cards = [...body.querySelectorAll<HTMLElement>(".up-one")];
  const first = body.querySelector<HTMLElement>(FIRST)!;
  if (!nav) {
    // One Tab stop, moved in with the arrows.
    first.tabIndex = 0;
    body.addEventListener("focusin", (event) => {
      for (const each of cards) each.tabIndex = each === event.target ? 0 : -1;
      upgradeLanded(event.target as HTMLElement);
    });
    body.addEventListener("keydown", (event) => {
      const move = ({ ArrowUp: "up", ArrowDown: "down", ArrowLeft: "left", ArrowRight: "right" } as const)[event.key];
      const next = move && nearest(event.target as HTMLElement, cards, move);
      if (!next) return;
      event.preventDefault();
      next.focus();
    });
  }
  for (const each of cards) each.addEventListener("pointerdown", () => upgradeLanded(each));
  upgradeLanded(first);
  return page;
}

/// Opens the page over a whole place on the desktop: `over` is what the
/// place is drawn in. It closes with its button and with Escape, and gives
/// the focus back.
export async function openUpgrades(over: HTMLElement, figure: UsedSkylander): Promise<void> {
  const found = await findUpgrades(figure);
  if (!found || over.querySelector(":scope > .up-over")) return;
  const from = document.activeElement as HTMLElement | null;
  const behind = [...over.children] as HTMLElement[];
  const sheet = node("div", "up-over");
  const back = node("button", "up-back");
  back.innerHTML = icon("close");
  back.setAttribute("aria-label", "Close the upgrades");

  const draw = (next: Found) => {
    sheet.replaceChildren(
      upgradesPage(next, () => {
        if (sheet.isConnected) void findUpgrades(figure).then((read) => read && draw(read));
      }),
      back
    );
    sheet.scrollTop = 0;
    sheet.querySelector<HTMLElement>(FIRST)!.focus({ preventScroll: true });
  };
  const close = () => {
    document.removeEventListener("keydown", onKey, true);
    for (const each of behind) each.inert = false;
    sheet.remove();
    if (from?.isConnected) from.focus();
  };
  // Heard before the place, which would close what is behind.
  const onKey = (event: KeyboardEvent) => {
    if (event.key !== "Escape" || document.querySelector(".scrim") || sheet.getClientRects().length === 0) return;
    event.preventDefault();
    close();
  };
  document.addEventListener("keydown", onKey, true);
  back.onclick = close;
  for (const each of behind) each.inert = true;
  over.append(sheet);
  draw(found);
}
