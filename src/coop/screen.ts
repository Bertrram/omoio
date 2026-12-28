import "../styles/friend.css";
import { coopStartGame, padsConnected, portalButton, type Game } from "../api";
import { fitCovers, pictureOf, placeholderArt, showBehind } from "../components/art";
import { icon, MARK, type IconName } from "../components/icons";
import { modeLine } from "../components/modeLine";
import { capFace } from "../components/padArt";
import { rawgCredit } from "../components/rawgCredit";
import { clearSearch, keepFocus } from "../components/place";
import { asksFirst } from "../components/settingRow";
import { startsWith } from "../components/startGame";
import { node } from "../menu/dom";
import { store } from "../state";
import { linux } from "../system";
import { withButton } from "./button";
import * as s from "./session";
import { BRING, brings } from "./toyFigures";
import { toyLine } from "./toy";
import type { Way } from "./types";
import * as w from "./words";
import { t } from "../language";

/// Playing with a friend on the desktop: five steps on one screen for the
/// host, from how the two play to trying both controllers, and the friend's
/// side of the same. The game's picture is beside them.

const root = node("main", "friend gone");
const side = node("aside", "fr-side");
const right = node("div", "fr-right");
root.append(side, right);

/// The screen, for main.ts to put in the window.
export const friendScreen = root;

export function openHost(game: Game): void {
  s.host(game);
  store.setView("friend");
}

export function openJoin(): void {
  s.openJoin();
  store.setView("friend");
}

let shown = false;
let drawnAsks = "";
let menuFace = "";

// ---- small parts ----

function button(label: string, run: (b: HTMLButtonElement) => unknown, look = "", mark?: IconName): HTMLButtonElement {
  const made = node("button", `btn${look ? ` ${look}` : ""}`);
  if (mark) made.innerHTML = icon(mark);
  made.append(label);
  made.disabled = s.isBusy();
  made.onclick = () => run(made);
  return made;
}

function link(label: string, run: () => unknown): HTMLButtonElement {
  const made = node("button", "link-btn", label);
  made.onclick = () => run();
  return made;
}

function actions(...buttons: (HTMLElement | null)[]): HTMLElement {
  const row = node("div", "fr-actions");
  row.append(...buttons.filter((each) => each !== null));
  return row;
}

function line(text: string, className = "fr-line"): HTMLElement {
  return node("p", className, text);
}

function working(text: string): HTMLElement {
  const made = node("div", "fr-working");
  made.setAttribute("role", "status");
  made.append(node("span", "fr-spin"), text);
  return made;
}

/// What went wrong with the last press.
function saidLine(): HTMLElement[] {
  if (!s.problemSaid()) return [];
  const made = line(s.problemSaid(), "fr-said");
  made.setAttribute("role", "alert");
  return [made];
}

/// What hasn't come home from the last time.
function waitsLine(): HTMLElement[] {
  return s.waitsSaid() ? [line(s.waitsSaid(), "fr-said")] : [];
}

interface Step {
  title: string;
  /// Under the title of a step that is done or still to come.
  line?: string;
  body?: HTMLElement[];
  change?: () => void;
}

/// The steps with a number each: those before `at` are done.
function steps(list: Step[], at: number): HTMLElement {
  const made = node("ol", "fr-steps");
  list.forEach((step, index) => {
    const state = index < at ? "done" : index === at ? "now" : "later";
    const item = node("li", `fr-step ${state}`);
    if (state === "now") item.setAttribute("aria-current", "step");
    const mark = node("span", "fr-n");
    if (state === "done") mark.innerHTML = icon("check");
    else mark.textContent = String(index + 1);
    const words = node("div", "fr-words");
    words.append(node("h2", "", step.title));
    if (step.line && state !== "now") words.append(line(step.line));
    if (state === "now") words.append(...(step.body ?? []));
    item.append(mark, words);
    if (state === "done" && step.change) item.append(link(t("Change"), step.change));
    made.append(item);
  });
  return made;
}

function copyButton(label: string, code: string): HTMLButtonElement {
  return button(
    label,
    async (made) => {
      try {
        await navigator.clipboard.writeText(code);
        made.lastChild!.textContent = t("Copied");
      } catch {
        made.lastChild!.textContent = t("Couldn't copy. Select it instead");
      }
    },
    "solid",
    "copy",
  );
}

/// A code as it is read out, or the start of a long one. All of it can be
/// selected.
function codeBox(code: string): HTMLElement {
  const box = node("div", s.isLong(code) ? "fr-code long" : "fr-code", code);
  box.setAttribute("aria-label", t("The code"));
  return box;
}

function field(label: string, value: string, longest: number, typing: (text: string) => void, enter: () => void): HTMLElement {
  const box = node("label", "fr-field");
  // Finds the field again when the screen is drawn while something is typed.
  box.dataset.key = label;
  const input = node("input", "text-in");
  input.type = "text";
  input.value = value;
  input.maxLength = longest;
  input.spellcheck = false;
  input.autocomplete = "off";
  input.oninput = () => typing(input.value);
  input.onkeydown = (event) => {
    if (event.key !== "Enter") return;
    // The same press would go on to press whatever has the keyboard next.
    event.preventDefault();
    enter();
  };
  box.append(node("span", "", label), input);
  return box;
}

/// "7:42 left to join", counted here once a second.
function countdown(): HTMLElement {
  const made = node("span", "fr-left mono");
  made.dataset.left = "";
  made.textContent = w.joinLeft(s.secondsLeft() ?? 0);
  return made;
}

window.setInterval(() => {
  const left = s.secondsLeft();
  if (!shown || left === undefined) return;
  for (const each of root.querySelectorAll<HTMLElement>("[data-left]")) each.textContent = w.joinLeft(left);
}, 1000);

// ---- the host's steps ----

const WAY_ICON: Record<Way, IconName> = { two: "gamepad-2", turns: "refresh-cw" };

function wayBody(game: Game): HTMLElement[] {
  const friend = game.friend;
  if (!friend) return [line(t("This game can't be played with a friend yet."))];
  const last = s.lastWay(game);
  const choices = node("div", "fr-ways");
  for (const way of friend.ways) {
    const { name, line: about } = w.WAYS[way];
    const choice = node("button", "fr-way");
    if (way === last) choice.dataset.first = "";
    choice.innerHTML = icon(WAY_ICON[way]);
    const words = node("span", "fr-words");
    words.append(node("span", "fr-way-name", name));
    for (const each of [about, toyLine(game, friend, way), w.triedLine(friend, way)]) {
      if (each) words.append(node("span", "fr-line", each));
    }
    choice.append(words);
    choice.onclick = () => s.chooseWay(way);
    choices.append(choice);
  }
  return [choices, ...w.gameLines(friend).map((each) => line(each))];
}

function driverBody(): HTMLElement[] {
  const driver = s.hostingNow()!.driver!;
  const now = w.driverLine(driver);
  const notNow = link(t("Not now"), () => void s.changeWay());
  if (driver.state === "fetching") {
    const track = node("div", "progress");
    const fill = node("div", "progress-fill");
    fill.style.width = `${driver.total ? (driver.done / driver.total) * 100 : 0}%`;
    track.append(fill);
    return [line(now), track, actions(button(t("Cancel"), s.stopDriver))];
  }
  if (driver.state === "checking" || driver.state === "installing" || driver.state === "ready") return [working(now)];
  if (driver.state === "restart") return [line(now, "fr-said"), actions(button(t("Close"), () => store.setView("library")))];

  const card = node("div", "fr-driver");
  card.append(node("h3", "", w.DRIVER.title), line(w.DRIVER.what), line(w.DRIVER.facts, "fr-line mono"), line(w.DRIVER.how), line(w.DRIVER.old), line(w.DRIVER.heard));
  const get = button(w.driverMissing(driver) ? w.DRIVER.get : t("Try again"), s.getDriver, "solid", "download");
  return [...(now ? [line(now, "fr-said")] : []), card, ...saidLine(), actions(get, notNow)];
}

function seatBody(): HTMLElement[] {
  const plan = s.hostingNow()!;
  if (plan.refused) {
    return [line(plan.refused, "fr-said"), actions(button(t("Look again"), s.lookAgain, "solid"), link(t("Back"), () => void s.changeWay()))];
  }
  if (plan.driver && plan.driver.state !== "ready") return driverBody();
  if (!plan.seat) return [working(t("Looking at the controllers"))];
  return [
    line(plan.seat.plays_with),
    ...(plan.way === "two" && s.hasSecondPad() ? [line(w.SECOND_PAD)] : []),
    ...(plan.driver ? [line(w.DRIVER.heard)] : []),
    ...(s.friendIsAway() ? awayBody() : []),
    ...saidLine(),
    actions(button(w.INVITE, () => s.invite(), "solid", "user-round")),
  ];
}

/// Who has gone from the running game.
function awayBody(): HTMLElement[] {
  const problem = s.problem();
  return [...(problem ? [line(problem.text, "fr-lead")] : []), line(w.canAsk(s.session()))];
}

function nameBody(): HTMLElement[] {
  const keep = async () => {
    if (s.typed.name.trim() && (await s.keepName(s.typed.name))) void s.invite();
  };
  return [
    field(w.NAME_ASK, s.typed.name, 24, (text) => (s.typed.name = text), () => void keep()),
    ...saidLine(),
    actions(button(t("Continue"), keep, "solid"), link(t("Cancel"), () => void s.cancel())),
  ];
}

function problemButtons(can: readonly string[]): (HTMLElement | null)[] {
  const first = (at: number) => (at === 0 ? "solid" : "");
  const does: Record<string, () => unknown> = {
    code: () => s.invite("short"),
    long: () => s.invite("long"),
    again: () => s.invite("short"),
    home: () => s.inviteOver("home"),
  };
  return can.filter((each) => each in does).map((each, at) => button(w.CAN[each as keyof typeof w.CAN], does[each], first(at)));
}

function inviteBody(): HTMLElement[] {
  const now = s.session();
  const problem = s.problem();
  const cancel = link(t("Cancel"), () => void s.cancel());
  if (problem) return [line(problem.text, "fr-said"), ...saidLine(), actions(...problemButtons(problem.can), cancel)];
  if (s.problemSaid() && !now.code && s.ownName()) {
    return [...saidLine(), actions(button(t("Try again"), () => s.invite(), "solid"), button(w.CAN.long, () => s.invite("long")), cancel)];
  }
  if (s.ownName() === null) return nameBody();
  if (!now.code) return [working(w.GETTING_CODE), actions(button(t("Cancel"), () => s.cancel()))];

  const place = s.hostingNow()?.place;
  const home = node("p", "fr-line");
  if (place === "home") home.append(`${w.HOME_ON} `, link(w.ELSEWHERE, () => s.inviteOver("elsewhere")));
  else home.append(`${w.HOME_ASK} `, link(w.HOME, () => s.inviteOver("home")));
  const note = now.codeNote ? [line(now.codeNote, "fr-said")] : [];

  if (s.isLong(now.code)) {
    return [
      ...note,
      line(place === "home" ? w.LONG_NOTE_HOME : w.LONG_NOTE),
      codeBox(now.code),
      actions(copyButton(t("Copy code"), now.code), countdown()),
      line(w.LONG_BACK),
      ...saidLine(),
      actions(button(t("Paste the code"), s.pasteReply, "", "clipboard-paste"), cancel),
      home,
      line(w.BETA_NOTE, "fr-line quiet"),
    ];
  }
  const row = node("div", "fr-code-row");
  row.append(codeBox(now.code), countdown());
  return [
    ...note,
    row,
    line(w.SHORT_NOTE),
    actions(copyButton(t("Copy code"), now.code), button(w.CAN.long, () => s.invite("long")), cancel),
    home,
    line(`${w.SERVER_NOTE} ${w.BETA_NOTE}`, "fr-line quiet"),
  ];
}

function letInBody(): HTMLElement[] {
  const now = s.session();
  const cancel = link(t("Cancel"), () => void s.cancel());
  if (now.step === "connecting") return [working(w.sessionLine(now)), actions(button(t("Cancel"), () => s.cancel()))];
  const [first, second] = w.asksLines(now);
  // The question comes by itself, so an Enter meant for something else must
  // not be the yes.
  const dont = button(t("Don't let in"), s.dontLetIn);
  dont.dataset.first = "";
  const lead = line(first, "fr-lead");
  lead.setAttribute("role", "alert");
  return [
    lead,
    line(second),
    ...saidLine(),
    actions(button(w.STEP.letIn(now), s.letIn, "solid"), dont, cancel),
  ];
}

function padBox(words: w.PadWords, lit: boolean, ready: boolean, state: HTMLElement | string): HTMLElement {
  const box = node("div", `fr-pad${lit ? " lit" : ""}${ready ? " ready" : ""}`);
  const head = node("div", "fr-pad-h");
  head.innerHTML = icon("gamepad-2");
  head.append(node("span", "fr-pad-name", words.name));
  const says = node("span", "fr-pad-state");
  says.setAttribute("role", "status");
  says.append(state);
  head.append(says);
  box.append(head, line(words.line));
  return box;
}

function ownPadState(): HTMLElement | string {
  if (s.holding() === "keys") return w.KEYS;
  if (s.holding() !== "none") return w.PRESS;
  const none = node("span", "", `${w.NO_PAD}. `);
  none.append(link(t("Controllers"), () => store.setView("controller")));
  return none;
}

/// Kept while both controllers are tried: every press on one draws the step
/// again, and a question asked before the start must outlive that.
let starter: { play: HTMLButtonElement; note: HTMLElement; mode: HTMLElement; remove: HTMLButtonElement } | null = null;

function startParts(game: Game): NonNullable<typeof starter> {
  if (starter) return starter;
  const play = node("button", "play fr-start");
  play.innerHTML = `${icon("play")}<span></span>`;
  const note = node("div", "note");
  note.setAttribute("role", "status");
  const says = node("div", "start-says");
  says.append(note);
  const press = startsWith(play, note, game, false, { words: t("Start game"), launch: coopStartGame });
  const { confirm, title } = w.removeAsk(s.session());
  const remove = node("button", "btn", confirm);
  asksFirst(remove, title, t("Removing…"), async () => {
    if (!(await s.remove())) throw new Error("the friend is still here");
  });
  return (starter = { play, note: says, mode: modeLine(game, play, press), remove });
}

function padsBody(game: Game): HTMLElement[] {
  const now = s.session();
  const { host, friend } = s.pressedOnce();
  const ready = host || s.holding() === "keys";
  const pads = node("div", "fr-pads");
  pads.append(
    padBox(w.hostPad(now, s.ownName() ?? ""), now.hostPad, ready, host ? w.PAD_READY : ownPadState()),
    padBox(w.friendPad(now), now.friendPad, friend, friend ? w.PAD_READY : w.PRESS),
  );
  const { play: start, note: says, mode, remove } = startParts(game);
  return [
    line(t("Press a button on each. They light up here.")),
    pads,
    ...(now.way === "turns" ? w.turnsLines(now).map((each) => withButton(node("p", "fr-line"), each, menuFace)) : []),
    ...saidLine(),
    actions(start, remove),
    mode,
    says,
    ...(friend ? [] : [line(w.notPressed(now), "fr-line quiet")]),
  ];
}

const HOST_AT: Record<s.HostStep, number> = { way: 0, seat: 1, invite: 2, "let-in": 3, pads: 4, playing: 5 };

function hostSteps(game: Game): HTMLElement[] {
  const plan = s.hostingNow();
  const now = s.sessionOf("host");
  const way = now.way ?? plan?.way ?? null;
  const step = s.hostStep();
  const list: Step[] = [
    {
      title: w.STEP.way,
      line: way ? w.WAYS[way].name : undefined,
      body: step === "way" ? wayBody(game) : [],
      // Nothing to change to, and not once the friend is in.
      change: (game.friend?.ways.length ?? 0) > 1 && HOST_AT[step] < 3 ? () => void s.changeWay() : undefined,
    },
    { title: w.STEP.seat(way), line: now.seat ?? plan?.seat?.plays_with, body: step === "seat" ? seatBody() : [] },
    { title: w.STEP.invite, body: step === "invite" ? inviteBody() : [] },
    { title: w.STEP.letIn(now), body: step === "let-in" ? letInBody() : [] },
    { title: w.STEP.pads, body: step === "pads" ? padsBody(game) : [] },
  ];
  const made = [...waitsLine(), steps(list, HOST_AT[step])];
  if (step === "playing") made.push(line(w.sessionLine(now, s.secondsLeft()), "fr-lead"));
  return made;
}

// ---- the friend's steps ----

function codeBody(): HTMLElement[] {
  const go = () => {
    if (s.typed.code.trim() && (s.ownName() || s.typed.name.trim())) void s.join();
  };
  const code = field(w.JOIN_ASK, s.typed.code, 4000, (text) => (s.typed.code = text), go);
  code.classList.add("fr-code-field");
  const input = code.querySelector("input")!;
  input.placeholder = t("KHQ-4MP-2X1");
  input.dataset.first = "";
  // The field takes both kinds, and only the short one is big enough to read.
  const size = () => input.classList.toggle("long", s.typed.code.length > 16);
  input.addEventListener("input", size);
  size();
  const problem = s.problem();
  return [
    code,
    ...(s.ownName() === null ? [field(w.NAME_ASK, s.typed.name, 24, (text) => (s.typed.name = text), go)] : []),
    ...(s.problemSaid() ? saidLine() : problem ? [line(problem.text, "fr-said")] : []),
    ...waitsLine(),
    line(w.JOIN_NOTE),
    actions(button(t("Join"), go, "solid")),
    line(`${w.SERVER_NOTE} ${w.BETA_NOTE}`, "fr-line quiet"),
  ];
}

const FRIEND_AT: Record<s.FriendStep, number> = { away: 3, code: 0, joining: 0, waiting: 1, connecting: 1, ready: 2, playing: 3, after: 3 };

function friendSteps(): HTMLElement[] {
  const now = s.sessionOf("friend");
  const step = s.friendStep();
  if (step === "after") {
    const done = node("div", "fr-after");
    const problem = s.problem();
    done.append(node("h2", "", s.visitSaid()));
    if (problem) done.append(line(problem.text));
    done.append(...waitsLine());
    done.append(actions(button(w.JOIN, s.closeVisit, "solid"), button(t("Close"), () => (s.closeVisit(), store.setView("library")))));
    return [done];
  }
  if (step === "away") {
    const out = node("div", "fr-after");
    const [lead, about] = w.awayLines(now);
    const problem = s.problem();
    const again = button(w.JOIN_AGAIN, s.joinAgain, "solid");
    again.dataset.first = "";
    out.append(node("h2", "", lead), ...(problem ? [line(problem.text, "fr-said")] : []), line(about), ...saidLine(), ...waitsLine());
    out.append(actions(again, button(w.OTHER_CODE, s.leave)));
    return [out];
  }
  const cancel = () => actions(button(t("Cancel"), () => (s.isComingBack() ? s.notNow() : s.cancel())));
  const wait: HTMLElement[] = [];
  if (step === "waiting") wait.push(working(w.WAITING_IN), cancel());
  else if (now.code) {
    wait.push(
      line(t("Send this code back in the same chat. The game goes on from there.")),
      codeBox(now.code),
      actions(copyButton(t("Copy code"), now.code), button(t("Cancel"), () => s.cancel())),
      working(w.waitingFor(now)),
    );
  } else wait.push(working(w.sessionLine(now)), cancel());

  const pressed = s.pressedOnce().friend;
  const keys = s.holding() === "keys";
  const none = s.holding() === "none";
  const pads = node("div", "fr-pads one");
  pads.append(
    padBox(
      { name: s.ownName() || t("You"), line: now.way === "turns" ? t("You take turns") : t("Player 2") },
      now.friendPad,
      pressed || keys,
      pressed ? w.PAD_READY : keys ? w.KEYS : none ? w.NO_PAD : w.PRESS,
    ),
  );
  const list: Step[] = [
    { title: t("Type the code"), body: step === "joining" ? [working(t("Joining")), cancel()] : codeBody() },
    { title: now.name ? t("Join {name}", { name: now.name }) : t("Wait to be let in"), body: wait },
    {
      title: t("Try your controller"),
      body: [
        line(none && !pressed ? w.PLUG_IN : keys ? w.TRY_KEYS : w.TRY_PAD),
        pads,
        ...(brings(now) ? [line(BRING, "fr-line quiet")] : []),
        working(w.waitingFor(now, true)),
        ...saidLine(),
        actions(button(t("Leave"), s.leave)),
      ],
    },
  ];
  const made: HTMLElement[] = [];
  if (now.title) {
    const invite = node("div", "fr-invite");
    invite.append(node("h2", "", w.invitedTo(now)), line(w.wayLine(now)));
    made.push(invite);
  }
  made.push(steps(list, FRIEND_AT[step]));
  if (step === "playing") made.push(line(t("The game is in a window of its own."), "fr-lead"), actions(button(t("Leave"), s.leave)));
  return made;
}

// ---- the picture beside the steps ----

let sideShows = "";

/// Shown sharp from this many pixels across. A console's own small icon would
/// be a blur this large, so it is shown at its size over one.
const SHARP = 1000;

function drawSide(game: Game | undefined, title: string | undefined, words: string): void {
  const key = JSON.stringify([game?.title_id, game?.cover, title]);
  if (key !== sideShows) {
    sideShows = key;
    side.replaceChildren();
    if (game) {
      const behind = node("div", "hero-behind");
      const art = node("div", "fr-art");
      art.innerHTML = pictureOf(game);
      const img = art.querySelector("img");
      side.append(behind, art);
      if (img) {
        img.loading = "eager";
        showBehind(behind, game);
        const fit = () => {
          const sharp = img.naturalWidth >= SHARP;
          side.classList.toggle("sharp", sharp);
          if (!sharp) fitCovers(art);
        };
        if (img.complete && img.naturalWidth) fit();
        else img.addEventListener("load", fit, { once: true });
      } else side.classList.add("sharp");
    } else if (title) {
      const art = node("div", "fr-art");
      art.innerHTML = placeholderArt(title, title);
      side.append(art);
      side.classList.add("sharp");
    } else {
      side.classList.remove("sharp");
      side.insertAdjacentHTML("beforeend", MARK);
    }
    const under = node("div", "fr-side-words");
    under.append(node("div", "fr-side-title", title ?? game?.title ?? t("Play a friend's game")), node("p", "fr-side-line"));
    if (game?.cover_source === "rawg") under.append(rawgCredit());
    side.append(under);
  }
  side.querySelector(".fr-side-line")!.textContent = words;
}

// ---- drawing ----

function draw(): void {
  if (!shown) return;
  const joining = s.side() === "friend";
  const now = s.sessionOf(joining ? "friend" : "host");
  const plan = s.hostingNow();
  const games = store.get().games ?? [];
  // On the friend's PC it is their own picture of the same game, if they have
  // it. The host's is never sent.
  const game = joining
    ? games.find((each) => each.console === now.console && each.title === now.title)
    : games.find((each) => each.title_id === plan?.titleId);
  drawSide(
    game,
    joining ? now.title : game?.title,
    joining
      ? (now.name ? t("The game runs on {name}'s PC. You see it here and play along.", { name: now.name }) : t("The game runs on your friend's PC. You see it here and play along."))
      : t("The game runs on this PC. Your friend sees it and plays along."),
  );

  const step = joining ? s.friendStep() : s.hostStep();
  if (step !== "pads") starter = null;
  const head = node("header", "fr-head");
  const back = node("button", "fr-back");
  back.innerHTML = icon("arrow-left");
  back.append(joining ? t("Library") : t("Back to the game's page"));
  back.onclick = () => store.setView("library");
  const title = node("h1", "fr-title", joining ? w.JOIN : w.PLAY_WITH);
  title.append(node("span", "fr-beta", t("Beta")));
  head.append(back, title);
  if (joining) head.append(line(t("No account needed.")));

  const body = joining ? friendSteps() : game ? hostSteps(game) : [line(t("This game isn't in your library any more."))];
  // The code there, or what went wrong, asks for something else too.
  const asks = JSON.stringify([step, Boolean(now.code), s.problem()?.text]);
  const another = asks !== drawnAsks;
  drawnAsks = asks;
  const had = root.contains(document.activeElement) || document.activeElement === document.body;
  const { scrollTop } = right;
  keepFocus(right, () => right.replaceChildren(head, ...body));
  right.scrollTop = scrollTop;
  // To what is asked for now, or when what had the keyboard is gone.
  if (had && (another || !right.contains(document.activeElement))) focusFirst(another);
}

function focusFirst(reveal: boolean): void {
  const now = right.querySelector<HTMLElement>(".fr-step.now") ?? right;
  // Linux: a friend on the keyboard tries their keys here, and Space or Enter
  // would press Cancel or Leave if one of those had the keyboard.
  const rest = linux && s.side() === "friend" ? null : now.querySelector<HTMLElement>("button");
  const first = now.querySelector<HTMLElement>("[data-first]") ?? now.querySelector<HTMLElement>("input, .solid, .fr-start") ?? rest;
  first?.focus({ preventScroll: true });
  if (reveal) now.scrollIntoView({ block: "nearest" });
}

/// How the menu button is drawn, for the pad in hand.
async function readFace(): Promise<void> {
  const [place, pads] = await Promise.all([portalButton(), padsConnected()]).catch(() => ["Guide", []] as const);
  menuFace = pads[0] ? capFace(pads[0].family, place) : "Tab";
  draw();
}

store.subscribe((state) => {
  const here = state.view === "friend" && !state.playing && !state.bigPicture;
  const arriving = here && !shown;
  const games = here && !arriving;
  shown = here;
  s.onShow("desktop", here);
  root.classList.toggle("gone", !here);
  if (arriving) {
    drawnAsks = "";
    // Nothing was asked for, as after a session begun in Big Picture ended.
    if (!s.side()) return store.setView("library");
    draw();
    right.scrollTop = 0;
    focusFirst(false);
    void readFace();
  } else if (games && !right.contains(document.activeElement)) draw();
});

let wasLeft = false;
s.follow(() => {
  // The game has the screen, and its page is what to come back to.
  if (store.get().view === "friend" && s.inGame() && store.get().playing) store.setView("library");
  // The window with the game has gone, and this is the way back into it.
  const left = s.isAway() && s.session().side === "friend";
  if (left && !wasLeft && !store.get().playing && !store.get().bigPicture) store.setView("friend");
  wasLeft = left;
  draw();
});

document.addEventListener("keydown", (event) => {
  if (!shown || event.key !== "Escape" || event.defaultPrevented || document.querySelector(".scrim") || clearSearch()) return;
  store.setView("library");
});
