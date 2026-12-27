import { modesOpening, modesSetup, onRunChanged, runMoveHere, runPutOther, type Character, type FigureKind, type Mode, type Run } from "../api";
import { lines } from "../components/icons";
import { ask } from "../menu/ask";
import { node } from "../menu/dom";
import { MOVES, named, type Hint } from "../menu/input";
import { notify, problem } from "../menu/notices";
import { act } from "../menu/turns";
import { enterCode } from "./code";
import { duelRow, duelWaits, loadDuel, showDuel } from "./duel";
import { does, duration, forgetFaces, here, host, reload, shape, take, turnTo, type Pick } from "./host";
import { GAME_NAMES, MODES } from "./names";
import { openPack } from "./pack";
import { showResult } from "./result";
import { leave, madeWay, playersFor, putOn, runBody, runHints, runPress, selectMember, standing, tookOff } from "./run";
import { setUp } from "./setup";
import { plural, said, saidAs, t } from "../language";

/// The game modes' tab in the Skylanders menu: the run that is on, or the
/// five modes to start one with and the runs from before.

export { borrow, page, turnTo, type Host } from "./host";
export { tookOff };

export function running(): boolean {
  return here.run !== null;
}

/// Asks what is on. Before the menu first draws itself, so it opens where
/// it is to be.
export async function load() {
  forgetFaces();
  selectMember(null);
  await Promise.all([reload(), loadDuel()]);
}

/// Once the menu is up: goes where a game's page asked for, or to what the
/// run is waiting for.
export async function opened() {
  const asked = await modesOpening().catch(() => null);
  const run = here.run;
  if (duelWaits()) return showDuel();
  // The question waits for its answer with the menu up.
  if (asked?.leave && run && !run.ended) void act(leave);
  else if (asked?.mode) await begin(asked.mode);
  else if (run?.ended) showResult(run.id, true);
  else if (run?.pack) openPack(false);
  if (asked) host.show();
}

/// Someone new came in by the timer with the menu away.
void onRunChanged(() => void Promise.all([reload(), host.read()]).then(() => host.draw()));

// ---- the tab without a run ----

let at = 0;

async function begin(mode: Mode) {
  try {
    setUp(mode, await modesSetup());
  } catch (err) {
    notify(problem(err, t("Couldn't set that up. Try again.")));
  }
}

async function askForCode() {
  try {
    enterCode(await modesSetup(), null);
  } catch (err) {
    notify(problem(err, t("Couldn't open that. Try again.")));
  }
}

interface Row {
  words: string;
  line: string;
  mark: string;
  press: () => Promise<unknown>;
}

function rows(): Row[] {
  return [
    ...duelRow(),
    ...MODES.map(({ mode, name, line, icon }) => ({ words: name, line, mark: lines(icon), press: () => begin(mode) })),
    { words: t("Enter a code"), line: t("Play the draw a friend is playing."), mark: lines("clipboard-paste"), press: askForCode },
  ];
}

function runLine(run: Run): string {
  const game = run.games[run.games.length - 1]?.game;
  return [game && GAME_NAMES[game], saidAs(run.count, "run"), duration(run.seconds), run.ended ? t("Ended") : t("Paused")].filter(Boolean).join(" · ");
}

async function openOther(run: Run) {
  if (run.ended) return showResult(run.id);
  const picked = await ask(said(run.title), runLine(run), [t("Go on in this game"), t("How it went")], t("Choose"));
  if (picked === 1) return showResult(run.id);
  if (picked !== 0) return;
  notify(null);
  try {
    if (!(await host.clearPortal(!run.own))) return;
    let moved = await runMoveHere(run.id, false);
    if (!moved) {
      const sure = await ask(t("Nobody in this game mode can play here"), t("They need a later game, and wait until you go on in one."), [t("Leave it paused"), t("Go on anyway")], t("Choose"));
      if (sure !== 1) return;
      moved = await runMoveHere(run.id, true);
    }
    if (moved) take(moved);
  } catch (err) {
    return notify(problem(err, t("Couldn't go on with that game mode.")));
  }
  selectMember(null);
  host.show();
  if (here.run?.pack) openPack(false);
}

export function body(): HTMLElement {
  if (here.run) return runBody();
  const made = node("div", "portal-body modes-start");
  const all = rows();
  const heading = (title: string) => node("div", "modes-column-h", title);
  const column = (title: string) => {
    const each = node("div", "modes-column");
    each.appendChild(heading(title));
    made.appendChild(each);
    return each;
  };
  const row = (into: HTMLElement, index: number, words: string, line: string, mark: string | null) => {
    const button = node("button", index === at ? "modes-choice sel" : "modes-choice");
    if (mark) button.appendChild(shape("modes-choice-mark", mark));
    const text = node("span", "modes-choice-words");
    text.append(node("b", "", words), node("span", "", line));
    button.appendChild(text);
    button.onclick = () => {
      at = index;
      press("South");
    };
    into.appendChild(button);
  };
  const duels = all.length - MODES.length - 1;
  const start = column(duels > 0 ? t("With a friend") : t("Start a game mode"));
  all.forEach((each, index) => {
    if (duels > 0 && index === duels) start.appendChild(heading(t("Start a game mode")));
    row(start, index, each.words, each.line, each.mark);
  });
  const past = column(t("Paused and finished"));
  if (here.others.length === 0 && here.unread === 0) past.appendChild(node("p", "portal-quiet", t("A game mode you pause or finish shows here.")));
  here.others.forEach((run, index) => row(past, all.length + index, said(run.title), runLine(run), null));
  if (here.unread > 0) {
    past.appendChild(node("p", "portal-quiet", plural(
      here.unread,
      "1 game mode can't be read. A newer Omoio may have made it. Nothing is deleted.",
      "{n} game modes can't be read. A newer Omoio may have made them. Nothing is deleted."
    )));
  }
  return made;
}

export function hints(): Hint[] {
  if (here.run) return runHints();
  return [["South", at < rows().length ? t("Choose") : t("Open")]];
}

export function press(input: string) {
  if (here.run) return runPress(input);
  const all = rows();
  const total = all.length + here.others.length;
  const move = MOVES[input];
  const first = at < all.length ? 0 : all.length;
  if (move === "up") {
    if (at === first) return host.up();
    at -= 1;
  } else if (move === "down") at = Math.min(first === 0 ? all.length - 1 : total - 1, at + 1);
  else if (move === "right" && first === 0 && here.others.length > 0) at = all.length + Math.min(at, here.others.length - 1);
  else if (move === "left" && first > 0) at = Math.min(at - all.length, all.length - 1);
  else if (input === "South") {
    at = Math.min(at, total - 1);
    return void act(() => (at < all.length ? all[at].press() : openOther(here.others[at - all.length])));
  }
  host.draw();
}

// ---- the other tabs, while a run is on ----

/// The guest being asked about, brought with a second press: its figures'
/// ids with dashes between.
let guest: string | null = null;
/// Who came off for the guest, in a run for one.
let gone: string[] = [];

/// Anything else was pressed, so the next press asks again.
export function forgetGuest() {
  guest = null;
}

/// Whether `slot` holds one of the run's own new figures, which isn't the
/// saved one of its name.
export function holds(slot: number): boolean {
  return Boolean(here.run && !here.run.own && here.slots.some(([each, , name]) => each === slot && host.names()[slot] === name));
}

/// Whether what goes on now is to be one of the run's own, as in every run
/// with new figures: a game writes to a trap or a vehicle too, and what is in
/// the player's own must not change. A guest is the player's own.
export function bringsOwn(id: number | null | undefined): boolean {
  const run = here.run;
  return Boolean(run && !run.ended && !run.own && id != null && !guest?.split("-").includes(String(id)));
}

/// Puts the run's own `character`, anything but a Skylander, in `slot`.
export async function putOther(character: Character, slot: number): Promise<{ names: string[] }> {
  const put = await runPutOther(here.run!.id, character, slot);
  take(put.here);
  return put;
}

/// The kinds a run is made of. Traps, items and the rest always go on.
const LOCKED: (FigureKind | null | undefined)[] = ["character", "crystal"];

/// Whether a run is on that a Skylander can't play in now. One that only
/// follows another counts as nobody.
export function locked(id: number, kind: FigureKind | null | undefined, follows: boolean): boolean {
  const run = here.run;
  if (!run || run.ended || follows || !LOCKED.includes(kind)) return false;
  return !run.members.some((one) => one.state === "ready" && (one.versions.includes(id) || one.bottom === id));
}

/// Told of a figure picked in another tab before it goes on. The run's own
/// Skylander goes on in the version `picked`, one outside it only as a guest, and
/// only with a second press of `place`. `true` when that is done here,
/// `false` for the menu to go on as usual.
export async function claims(ids: number[], kind: FigureKind | null | undefined, name: string, place = "South", picked: Pick[] = []): Promise<boolean> {
  const run = here.run;
  if (!run || run.ended || !LOCKED.includes(kind)) return false;
  const one = run.members.find((each) => ids.some((id) => each.versions.includes(id)) && (each.bottom === null || ids.includes(each.bottom)));
  if (one?.state === "ready") {
    if (await putOn(one, picked)) host.tellJoining();
    return true;
  }
  // Someone who is out or resting is no guest. One met before in a Surprise
  // lost nothing and may visit.
  if (!run.guests_allowed || (one && one.state !== "met")) {
    notify({ kind: "info", title: t("{name} can't play now", { name }), detail: (one?.words && saidAs(one.words, "run")) || t("{title} takes no guests. Leave it under Game modes to play with anyone.", { title: said(run.title) }) });
    return true;
  }
  const key = ids.join("-");
  if (guest === key) {
    // One player has one Skylander on, a guest too.
    const players = await playersFor(name);
    if (players === null) return true;
    gone = players === "one" ? standing() : [];
    return players === "one" && !(await host.clearPortal(false));
  }
  guest = key;
  notify({ kind: "hint", title: t("{name} isn't in {mode}", { name, mode: said(run.title) }), detail: t("{named} again brings it as a guest.", { named: named(place) }) });
  return true;
}

/// Told of the figures that have gone on, and counts them when they are the
/// guest asked about. Gives why another came off for that guest, if one did.
export async function arrived(ids: number[]): Promise<string | null> {
  const visits = guest !== null && guest === ids.join("-");
  guest = null;
  if (!visits || !here.run) return null;
  await does({ guest: { id: ids[0] } }).catch(() => null);
  return madeWay(gone);
}

/// The menu went away: a page with something under way stops.
export function closed() {
  guest = null;
  turnTo(null);
}
