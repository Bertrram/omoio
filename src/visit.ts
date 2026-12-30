import { convertFileSrc } from "@tauri-apps/api/core";
import "./styles/tokens.css";
import "./styles/elements.css";
import "./styles/visit.css";
import { visitAnswer, visitAskTurn, visitDuel, visitGiveBack, visitHeard, visitKey, visitLeave, visitLine, visitOffers, visitOpen, visitPictures, visitStands, type OfferedFigure, type PadFamily } from "./api";
import { MARK } from "./components/icons";
import { capFace } from "./components/padArt";
import { keyboardLayout, keyNames, nameOf, type KeyLayout } from "./components/padNames";
import { duelPage, duelSays, type DuelPage } from "./coop/toyDuel";
import { figureMenu, HOME_FIRST, hostPuts, joinWords, MENU, NONE, type FigureMenu, type Figures } from "./coop/toyFigures";
import { Hand } from "./coop/hand";
import { link } from "./coop/link";
import { Still } from "./coop/still";
import type { Duel, FromHost, ToPage } from "./coop/types";
import { after, barWords, cardLines, delayWords, leaveWords, over, SLOW, start, turnNote, turnWords, type Pick, type Visit } from "./coop/visitWords";
import { node } from "./menu/dom";
import { t } from "./language";

/// The game on a friend's PC, in a window of its own: the picture under a bar
/// that says whose PC it is and is always there, and a card with what the
/// player can do. What it shows comes from another PC, so it can call nothing
/// of Omoio's but the `visit_` commands, and names are only ever text.
///
/// Omoio reads the pad and the menu button and tells them to this page
/// (`ToPage`), which passes the pad on to the host. Nothing is read from the
/// pad here, so what the card does with it is what the host doesn't get.

/// A line that is silent this long is gone, and is waited for this long. The
/// same as in src-tauri/src/coop/path.rs and the session's own count.
const GONE = 3_000;
const WAITS = 60_000;
/// How long a note stays, and how long until the host can be asked again.
const NOTE = 4_000;
/// For what the player has to do something about later.
const READ = 10_000;
const ASK_AGAIN = 30_000;
/// A held direction goes on through the card, as in the menus over a game.
const REPEAT_AFTER = 380;
const REPEAT_EVERY = 140;
/// A press meant for the game doesn't take away the words that it is over.
const READ_FIRST = 1_000;
/// The pointer hides over the picture once it has been still this long.
const POINTER = 2_000;
/// How many seconds in a row the line is slow before it is said. The first
/// moments of a connection always are.
const SLOW_FOR = 5;
/// Pictures come for this long before no sound means there is none.
const SOUND_BY = 10_000;

const find = <T extends Element>(what: string) => document.querySelector<T>(what)!;
const video = find<HTMLVideoElement>("video");
const last = find<HTMLCanvasElement>(".visit-last");
const audio = find<HTMLAudioElement>("audio");
const view = find<HTMLElement>(".visit-view");
const overBox = find<HTMLElement>(".visit-over");
const noteBox = find<HTMLElement>(".visit-note");

let visit: Visit = { ...start, front: document.hasFocus() };
let family: PadFamily | null = null;
let opener = "";
/// What the right face button is on, and what the keys print here.
let east: string | null = null;
let keys: KeyLayout = null;
/// How long a lost line is waited for in a game, once Omoio has said.
let waits = WAITS;
let noteUntil = 0;
let askedAt = -Infinity;
let endedAt = 0;
let height = 0;
let slowFor = 0;
let firstPicture = 0;
let soundKnown = false;
let figures: Figures = NONE;
let duel: Duel | null = null;
/// More than all the games together have, so a host can't fill this PC with them.
const MOST_CHARACTERS = 6_000;
/// The characters the host's emulator makes, as far as they have come, and
/// what Omoio knows of them.
let characters: Extract<FromHost, { t: "characters" }>["list"] = [];
let offers: OfferedFigure[] = [];

const hand = new Hand();
const line = link(video, last, audio, hand, {
  word: heard,
  stranger: () => end("stranger"),
  picture(now) {
    if (!visit.picture) {
      firstPicture = performance.now();
      change({ picture: true });
      const joins = joinWords(visit, eastName());
      note(turnNote(visit, joins), joins ? READ : NOTE);
    }
    if (visit.gaveUp) change({ gaveUp: false });
    if (now < height) note(t("Lower picture quality, to keep up"));
    height = now;
  },
});

// ---- what Omoio and the host say ----

function told(message: ToPage) {
  switch (message.t) {
    case "open":
      line
        .open(message)
        .then((own) => (own ? visitAnswer(message.epoch, own.ufrag, own.pass) : undefined))
        .catch(() => end("broken"));
      break;
    case "say":
      line.say(message.text);
      break;
    case "pad":
      if (!hand.hear(message.bytes, performance.now())) break;
      if (card || visit.ended) readCard();
      else line.pad();
      break;
    case "menu":
      if (card) closeCard();
      else if (!visit.ended) openCard();
      break;
    case "hands": {
      if (family && message.family && visit.picture && (family === "keyboard") !== (message.family === "keyboard")) {
        note(message.family === "keyboard" ? t("You play on the keyboard and mouse now") : t("You play on the controller now"));
      }
      const caps = family !== (message.family ?? family) || east !== message.east;
      family = message.family ?? family;
      opener = message.opener;
      east = message.east;
      change({ pad: message.family !== null });
      // An open card names the buttons of what they play on.
      if (caps && card && !card.menu && !card.duel && !card.leaving) openCard(card.picks[card.at]);
      drawBar();
      break;
    }
    case "figures": {
      // Comes again with every version of a figure, in the middle of play.
      const said = message.said !== figures.said;
      figures = message;
      if (card?.menu) card.menu.told(message);
      else if (said && message.said && !visit.ended) note(message.said);
      if (visit.ended) draw();
      break;
    }
    case "duel":
      toldDuel(message.now);
      break;
    case "waits":
      waits = message.seconds * 1000;
      change({ keeps: true });
      break;
    case "rest":
      rest();
      break;
  }
}

const rival = () => visit.host ?? t("Your friend");

function toldDuel(now: Duel | null) {
  const was = duel;
  duel = now;
  if (visit.ended) return;
  const looks = Boolean(card?.duel);
  // The card's lines are others now, and in a fight the pad is the game's.
  if (card?.duel) {
    if (!now) closeCard();
    else {
      card.duel.told(now);
      if (was?.stage === "picking" && now.stage === "placing") closeCard();
    }
  } else if (card && !card.menu && !card.leaving && Boolean(was) !== Boolean(now)) openCard("back");
  const says = duelSays(was, now, rival(), t("Open the menu."));
  if (says && !(looks && card)) note(says.text);
}

function heard(word: FromHost, text: string) {
  visitHeard(text).catch(() => {});
  if (word.t === "characters") return void hearCharacters(word);
  const before = visit;
  visit = after(visit, word);
  if (visit.ended !== before.ended && visit.ended) end(visit.ended);
  if (visit.turn !== before.turn) {
    askedAt = -Infinity;
    if (visit.picture) note(turnNote(visit, null));
  }
  // The card's first line is now another, and a press on its way to the old
  // one must not land on it.
  if (card && (visit.turn !== before.turn || visit.way !== before.way) && !card.leaving && !card.menu && !card.duel) openCard("back");
  draw();
}

/// The list comes in parts, in order, and once more on a new connection.
async function hearCharacters({ part, of, list }: Extract<FromHost, { t: "characters" }>) {
  if (!Array.isArray(list) || (part !== 1 && characters.length > MOST_CHARACTERS)) return;
  characters = part === 1 ? list : [...characters, ...list];
  if (part !== of) return;
  offers = await visitOffers(characters).catch(() => []);
  card?.menu?.offer(offers);
}

function change(what: Partial<Visit>) {
  visit = { ...visit, ...what };
  draw();
}

/// The line that was gone is there again.
function isBack() {
  if (visit.back === null) return;
  note(t("Connected again"));
  change({ back: null });
}

/// It is over, and stays so until the player closes the window or Omoio does.
function end(why: NonNullable<Visit["ended"]>) {
  if (endedAt) return;
  endedAt = performance.now();
  closeCard();
  held = hand.held(endedAt);
  line.close();
  change({ ended: why, back: null });
}

/// Back to how the page began, for the next time: Omoio hides the window, and
/// shows it again when the player is let in once more.
function rest() {
  closeCard();
  line.rest();
  noteBox.classList.remove("shown");
  figures = NONE;
  duel = null;
  characters = offers = [];
  soundKnown = false;
  waits = WAITS;
  noteUntil = askedAt = -Infinity;
  endedAt = firstPicture = height = slowFor = 0;
  visit = { ...start, front: visit.front, pad: visit.pad };
  video.srcObject = audio.srcObject = null;
  last.width = last.height = 0;
  draw();
}

function leave() {
  visitLeave().catch(() => note(t("Omoio couldn't leave. Close this window instead.")));
}

// ---- the page ----

const bar = {
  words: node("span", "visit-where"),
  turn: node("span", "visit-turn"),
  delay: node("span", "visit-delay"),
  menu: node("button", "visit-button"),
  leave: node("button", "visit-button", t("Leave")),
};
{
  const mark = node("span", "visit-mark");
  mark.innerHTML = MARK;
  find(".visit-bar").append(mark, bar.words, bar.turn, bar.delay, bar.menu, bar.leave);
  for (const button of [bar.menu, bar.leave]) {
    // The keys belong to the game, and a button with the focus would take
    // Space and Enter from it. Everything here is in the card too.
    button.tabIndex = -1;
    button.onpointerdown = (event) => event.preventDefault();
  }
  bar.menu.onclick = () => (card ? closeCard() : openCard());
  bar.leave.onclick = () => (visit.ended ? leave() : openCard("back", true));
}

function drawBar() {
  bar.menu.replaceChildren();
  if (family && opener) {
    const cap = node("kbd", "visit-cap");
    // The keyboard's key for it, on every keyboard (`MENU_KEY` in
    // src/menu/input.ts).
    if (family === "keyboard") cap.textContent = "Tab";
    else cap.innerHTML = capFace(family, opener);
    bar.menu.append(cap);
  }
  bar.menu.append(t("Menu"));
}

let overNow = "";

function draw() {
  bar.words.textContent = barWords(visit);
  bar.turn.textContent = turnWords(visit);
  bar.turn.classList.toggle("mine", visit.way === "turns" && visit.turn === "friend");
  bar.menu.hidden = visit.ended !== null;
  // Before the game this window is hidden, and the pad is tried in front of
  // Omoio's own, which Omoio sees to.
  hand.quiet(card !== null || (!visit.front && visit.phase !== "waiting") || visit.ended !== null);

  const stands = over(visit);
  view.classList.toggle("covered", stands !== null);
  const home = visit.ended ? figures.said : null;
  const key = JSON.stringify([stands, visit.ended, home]);
  if (key === overNow) return;
  overNow = key;
  overBox.hidden = stands === null;
  overBox.replaceChildren();
  if (!stands) return;
  overBox.append(node("p", "visit-over-title", stands.title));
  for (const line of [stands.line, home]) if (line) overBox.append(node("p", "visit-over-line", line));
  if (stands.button) {
    const button = node("button", visit.ended ? "visit-line sel" : "visit-line", stands.button);
    button.onclick = () => (visit.ended ? leave() : openCard("back", true));
    overBox.append(button);
  }
}

/// Says `words` for a moment, at the foot of the picture.
function note(words: string, stays = NOTE) {
  noteBox.textContent = words;
  noteBox.classList.add("shown");
  noteUntil = performance.now() + stays;
}

// ---- the card ----

let card: { box: HTMLElement; rows: HTMLElement[]; picks: Pick[]; at: number; leaving: boolean; menu?: FigureMenu; duel?: DuelPage } | null = null;
let held = new Set<string>();
let movedAt = 0;
let repeats = false;

/// Opens the card with `first` highlighted, or its first line. `leaving` asks
/// whether to leave.
function openCard(first?: Pick, leaving = false) {
  card?.box.remove();
  const lines: [Pick, string][] = leaving
    ? [
        ["leave", t("Leave")],
        ["stay", t("Cancel")],
      ]
    : cardLines(visit, MENU, duel ? t("Duel with {rival}", { rival: rival() }) : null);
  const host = visit.host;
  const title = leaving ? t("Leave the game?") : host ? t("On {host}'s PC", { host }) : t("On a friend's PC");
  const box = node("div", "visit-card-back");
  const inner = node("div", "visit-card");
  inner.setAttribute("role", "dialog");
  inner.setAttribute("aria-modal", "true");
  inner.setAttribute("aria-label", title);
  inner.append(node("h1", "visit-card-title", title));
  if (leaving) inner.append(node("p", "visit-card-line", `${leaveWords(visit)}${figures.mine.length > 0 ? ` ${HOME_FIRST}` : ""}`));
  const says = leaving || visit.phase === "waiting" ? [] : [hostPuts(visit), joinWords(visit, eastName())];
  for (const words of says) if (words) inner.append(node("p", "visit-card-line", words));
  const rows = lines.map(([, words], at) => {
    const row = node("button", "visit-line", words);
    row.onclick = (event) => {
      // The second click of the double-click that opened the card.
      if (event.detail > 1) return;
      select(at);
      pick();
    };
    inner.append(row);
    return row;
  });
  const hints = node("p", "visit-hints");
  hints.append(node("kbd", "visit-cap", named("South")), t("Choose"), node("kbd", "visit-cap", named("East")), leaving ? t("Cancel") : t("Close"));
  inner.append(hints);
  box.append(inner);
  view.append(box);
  const picks = lines.map(([what]) => what);
  card = { box, rows, picks, at: 0, leaving };
  // What is down now was pressed for something else.
  held = hand.held(performance.now());
  repeats = false;
  select(Math.max(0, picks.indexOf(leaving ? "stay" : (first ?? picks[0]))));
  draw();
}

/// The portal menu, in the card's place.
function openMenu() {
  card?.box.remove();
  const box = node("div", "visit-card-back");
  const inner = node("div", "visit-card wide");
  inner.setAttribute("role", "dialog");
  inner.setAttribute("aria-modal", "true");
  inner.setAttribute("aria-label", MENU);
  const cap = node("kbd", "visit-cap", named("South"));
  const does = node("span", "");
  const drawn = () => {
    const words = card?.menu?.does() ?? "";
    cap.hidden = does.hidden = words === "";
    does.textContent = words;
  };
  const menu = figureMenu(figures, visit, offers, named, drawn, note);
  const hints = node("p", "visit-hints");
  hints.append(cap, does, node("kbd", "visit-cap", named("East")), t("Back"));
  inner.append(node("h1", "visit-card-title", MENU), menu.box, hints);
  box.append(inner);
  view.append(box);
  card = { box, rows: [], picks: [], at: 0, leaving: false, menu };
  drawn();
  held = hand.held(performance.now());
  repeats = false;
  draw();
}

/// The duel, in the card's place.
function openDuel() {
  if (!duel) return;
  card?.box.remove();
  const title = t("Duel with {rival}", { rival: rival() });
  const box = node("div", "visit-card-back");
  const inner = node("div", "visit-card wide");
  inner.setAttribute("role", "dialog");
  inner.setAttribute("aria-modal", "true");
  inner.setAttribute("aria-label", title);
  const page = duelPage(duel, rival(), {
    press: visitDuel,
    async pictures(cards) {
      const halves = cards.flatMap(({ id, bottom }) => (bottom === null ? [id] : [bottom, id]));
      const found = new Map((await visitPictures(halves)).map((file, index) => [halves[index], file]));
      return cards.map(({ id, bottom }) => [bottom === null ? null : found.get(bottom), found.get(id)].flatMap((file) => (file ? [convertFileSrc(file)] : [])));
    },
    play: closeCard,
    close: closeCard,
  });
  const hints = node("p", "visit-hints");
  hints.append(node("kbd", "visit-cap", named("South")), t("Choose"), node("kbd", "visit-cap", named("East")), t("Back"));
  inner.append(node("h1", "visit-card-title", title), page.box, hints);
  box.append(inner);
  view.append(box);
  card = { box, rows: [], picks: [], at: 0, leaving: false, duel: page };
  held = hand.held(performance.now());
  repeats = false;
  draw();
}

function closeCard() {
  card?.box.remove();
  card = null;
  draw();
}

function named(place: string): string {
  if (!family || family === "keyboard") return KEY_NAMES[place];
  return nameOf(family, place);
}

/// What the right face button is called in the game, which on the keyboard is
/// another key than the one that closes the card.
function eastName(): string | null {
  if (!family || !east) return null;
  return family === "keyboard" ? (keyNames(east, keys)[0] ?? null) : nameOf(family, east);
}

function select(at: number) {
  if (!card) return;
  card.at = Math.max(0, Math.min(card.rows.length - 1, at));
  card.rows.forEach((row, index) => row.classList.toggle("sel", index === card?.at));
  card.rows[card.at].focus({ preventScroll: true });
}

function pick() {
  if (!card) return;
  const what = card.picks[card.at];
  if (what === "leave") {
    if (card.leaving) leave();
    else openCard("back", true);
    return;
  }
  if (what === "own") return openMenu();
  if (what === "duel") {
    noteBox.classList.remove("shown");
    return openDuel();
  }
  closeCard();
  if (what === "give") visitGiveBack().catch(() => note(t("Omoio couldn't give it back. Try again.")));
  if (what === "ask") ask();
}

function ask() {
  const now = performance.now();
  if (now - askedAt < ASK_AGAIN) return note(t("Asked already. Give {host} a moment.", { host: rival() }));
  askedAt = now;
  visitAskTurn().then(
    () => note(t("Asked. {host} decides.", { host: rival() })),
    () => {
      askedAt = -Infinity;
      note(t("Omoio couldn't ask. Try again."));
    },
  );
}

/// A press of a place on the pad, or of the key that does its job.
function press(place: string) {
  if (visit.ended) {
    if (place === "South" && performance.now() - endedAt > READ_FIRST) leave();
  } else if (card?.duel) {
    if (place === "East") openCard("duel");
    else card.duel.press(place);
  } else if (card?.menu) {
    if (place === "East") card.menu.back() || openCard("own");
    else card.menu.press(place);
  } else if (place === "Up" || place === "Down") select((card?.at ?? 0) + (place === "Up" ? -1 : 1));
  else if (place === "South") pick();
  else if (place === "East") closeCard();
}

/// The pad in the card. A keyboard is read as a pad as well, but in here its
/// keys come as themselves.
function readCard() {
  if (family === "keyboard") return;
  const now = performance.now();
  const down = hand.held(now);
  for (const place of down) {
    if (!held.has(place)) {
      movedAt = now;
      repeats = false;
      press(place);
    } else if (["Up", "Down", "Left", "Right"].includes(place) && now - movedAt > (repeats ? REPEAT_EVERY : REPEAT_AFTER)) {
      movedAt = now;
      repeats = true;
      press(place);
    }
  }
  held = down;
}

const KEYS: Record<string, string> = { ArrowUp: "Up", ArrowDown: "Down", ArrowLeft: "Left", ArrowRight: "Right", Enter: "South", Escape: "East", PageUp: "LB", PageDown: "RB" };
const KEY_NAMES: Record<string, string> = { South: "Enter", East: "Esc", LB: t("Page Up"), RB: t("Page Down") };

document.addEventListener("keydown", (event) => {
  // Windows' own, such as Alt with F4.
  if (event.altKey) return;
  if (card?.menu?.types(event)) return;
  // Every other key is the game's, or the card's. None may load the page
  // again, print it or search it.
  event.preventDefault();
  if (!card && !visit.ended) return;
  const place = KEYS[event.key];
  if (place && !(event.repeat && (place === "South" || place === "East"))) press(place);
});
document.addEventListener("contextmenu", (event) => event.preventDefault());

// ---- what time and the window change ----

window.addEventListener("focus", () => change({ front: true }));
window.addEventListener("blur", () => change({ front: false }));

let pointer = 0;
view.addEventListener("pointermove", () => {
  pointer = performance.now();
  view.classList.remove("still");
});

function look() {
  const now = performance.now();
  if (now > noteUntil) {
    const waits = card || visit.ended ? null : duelSays(duel, duel, rival(), t("Open the menu."));
    if (waits) note(waits.text);
    else noteBox.classList.remove("shown");
  }
  if (now - pointer > POINTER) view.classList.add("still");
  if (visit.ended) return;

  const silence = line.silence(now);
  if (silence !== null && silence >= GONE) {
    // Omoio lets a visit rest that can be come back to, and counts for itself.
    const keeps = visit.keeps && visit.phase !== "waiting";
    const left = Math.max(keeps ? 0 : -1, Math.ceil((GONE + (keeps ? waits : WAITS) - silence) / 1000));
    if (left <= 0 && !keeps) end("lost");
    else if (left !== visit.back) change({ back: left });
  } else isBack();
}
window.setInterval(look, 200);

window.setInterval(() => {
  const delay = visit.picture && !visit.ended && visit.back === null ? line.delay() : null;
  bar.delay.textContent = delayWords(delay);
  bar.delay.classList.toggle("slow", delay !== null && delay > SLOW);
  if (delay === null) return;
  slowFor = delay > SLOW ? slowFor + 1 : 0;
  if (slowFor === SLOW_FOR) note(t("The connection is slow, {delay} ms.", { delay }));
  visitLine(delay).catch(() => {});
}, 1000);

window.setInterval(async () => {
  if (soundKnown || !firstPicture || performance.now() - firstPicture < SOUND_BY || visit.back !== null || visit.ended) return;
  soundKnown = true;
  if (!(await line.sound().catch(() => true))) note(t("No sound from this game"));
}, 1000);

const still = new Still();

/// Pings that are answered keep the line for good, however still the picture
/// stands. Only a connection whose pictures come and aren't decoded is made
/// anew, which the host's side does once this one is closed: where none comes,
/// a new one would bring none either.
window.setInterval(async () => {
  const comes = visit.picture && !visit.ended && visit.back === null && (visit.phase === "playing" || visit.phase === "menu");
  const stands = still.look(comes ? await line.pictures().catch(() => null) : null, performance.now());
  if (!stands) return;
  visitStands(stands).catch(() => {});
  if (stands.how === "undecoded" && !visit.ended) line.close();
}, 1000);

void keyboardLayout().then((layout) => (keys = layout));
drawBar();
draw();
visitOpen(told)
  .then(() => line.fingerprint)
  .then(visitKey)
  .catch(() => end("broken"));
