import { modesOpening, modesSetup, onRunChanged, runMoveHere, type FigureKind, type Mode, type Run } from "../api";
import { ask } from "../menu/ask";
import { node } from "../menu/dom";
import { MOVES, named } from "../menu/input";
import { notify, problem } from "../menu/notices";
import { act } from "../menu/turns";
import { enterCode } from "./code";
import { does, duration, forgetFaces, here, host, reload, shape, take, turnTo } from "./host";
import { GAME_NAMES, MODES } from "./names";
import { openPack } from "./pack";
import { showResult } from "./result";
import { putOn, runBody, runHints, runPress, selectMember, tookOff } from "./run";
import { setUp } from "./setup";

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
  await reload();
}

/// Once the menu is up: goes where a game's page asked for, or to what the
/// run is waiting for.
export async function opened() {
  const asked = await modesOpening().catch(() => null);
  const run = here.run;
  if (asked?.mode && !run) await begin(asked.mode);
  else if (run?.ended) showResult(run.id);
  else if (run?.pack) openPack(false);
  if (asked) host.show();
}

/// Someone new came in by the timer with the menu away.
void onRunChanged(() => void reload().then(() => host?.draw()));

// ---- the tab without a run ----

let at = 0;

async function begin(mode: Mode) {
  try {
    setUp(mode, await modesSetup());
  } catch (err) {
    notify(problem(err, "Couldn't set that up. Try again."));
  }
}

interface Row {
  words: string;
  line: string;
  mark: string;
  press: () => Promise<unknown>;
}

const CODE_MARK = `<path d="M9 7 4 12l5 5M15 7l5 5-5 5" fill="none" stroke="currentColor" stroke-width="2.4" stroke-linecap="round" stroke-linejoin="round"/>`;

function rows(): Row[] {
  return [
    ...MODES.map(({ mode, name, line, shape }) => ({ words: name, line, mark: shape, press: () => begin(mode) })),
    { words: "Enter a code", line: "Play the draw a friend is playing.", mark: CODE_MARK, press: async () => enterCode(await modesSetup(), null) },
  ];
}

function runLine(run: Run): string {
  const game = run.games[run.games.length - 1]?.game;
  return [game && GAME_NAMES[game], run.count, duration(run.seconds), run.ended ? "Ended" : "Paused"].filter(Boolean).join(" · ");
}

async function openOther(run: Run) {
  if (run.ended) return showResult(run.id);
  const picked = await ask(run.title, runLine(run), ["Go on in this game", "How it went"], "Choose");
  if (picked === 1) return showResult(run.id);
  if (picked !== 0) return;
  try {
    take(await runMoveHere(run.id));
  } catch (err) {
    return notify(problem(err, "Couldn't go on with that run."));
  }
  await host.clearSkylanders();
  selectMember(null);
  host.show();
  if (here.run?.pack) openPack(false);
}

export function body(): HTMLElement {
  if (here.run) return runBody();
  const made = node("div", "portal-body modes-start");
  const all = rows();
  const column = (title: string) => {
    const each = node("div", "modes-column");
    each.appendChild(node("div", "modes-column-h", title));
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
  const start = column("Start a run");
  all.forEach((each, index) => row(start, index, each.words, each.line, each.mark));
  const past = column("Your runs");
  if (here.others.length === 0) past.appendChild(node("p", "portal-quiet", "A run you pause or finish shows here."));
  here.others.forEach((run, index) => row(past, all.length + index, run.title, runLine(run), null));
  return made;
}

export function hints(): [string, string][] {
  if (here.run) return runHints();
  return [["South", at < rows().length ? "Choose" : "Open"]];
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

/// The guest being asked about: brought with a second press.
let guest: string | null = null;

/// Whether `slot` holds one of the run's own new figures, which isn't the
/// saved one of its name.
export function holds(slot: number): boolean {
  return Boolean(here.run && !here.run.own && here.slots.some(([each]) => each === slot));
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
/// Skylander goes on as the run has it, one outside it only as a guest, and
/// only with a second press of `place`. `true` when that is done here,
/// `false` for the menu to go on as usual.
export async function claims(ids: number[], kind: FigureKind | null | undefined, name: string, place = "South"): Promise<boolean> {
  const run = here.run;
  if (!run || run.ended || !LOCKED.includes(kind)) return false;
  const one = run.members.find((each) => ids.some((id) => each.versions.includes(id)) && (each.bottom === null || ids.includes(each.bottom)));
  if (one?.state === "ready") {
    await putOn(one);
    return true;
  }
  if (!run.guests_allowed) {
    notify({ kind: "info", title: `${name} can't play in this run`, detail: one?.words ?? "It takes no guests." });
    return true;
  }
  const key = ids.join("-");
  if (guest === key) return false;
  guest = key;
  notify({ kind: "hint", title: `${name} isn't in this run`, detail: `${named(place)} again brings it as a guest.` });
  return true;
}

/// Counts the guest who has gone on, if one was asked about.
export async function arrived() {
  if (guest === null || !here.run) return;
  const id = Number(guest.split("-")[0]);
  guest = null;
  await does({ guest: { id } }).catch(() => null);
}

/// The menu went away: a page with something under way stops.
export function closed() {
  guest = null;
  turnTo(null);
}
