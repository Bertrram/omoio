import { runMakeAhead, runPutOn, runWentOn, type Run, type RunMember } from "../api";
import { ask } from "../menu/ask";
import { node } from "../menu/dom";
import { MOVES, named, opener, type Hint } from "../menu/input";
import { notify, problem } from "../menu/notices";
import { act, inTurn } from "../menu/turns";
import { startDraw } from "./draw";
import { does, duration, elementLine, face, here, host, layers, LOCK, MOON, shape, slotsOf, take, type Pick } from "./host";
import { RULES } from "./names";
import { showFall } from "./fall";
import { openPack } from "./pack";
import { showResult } from "./result";
import { list, plural, said, saidAs, t } from "../language";

/// The run that is on: its Skylanders, who is on the portal, who is out,
/// and the buttons for what no emulator tells Omoio, that one fell or that
/// a chapter is done.

const ACROSS = 6;

/// The Skylander selected, by id, and the button when one of those is.
let chosen: number | null = null;
let button: number | null = null;

export function selectMember(id: number | null) {
  chosen = id;
  button = null;
}

/// The run's Skylanders in the order they show: Surprise's current ones
/// first and then the last met, everyone else's as drawn.
function team(run: Run): RunMember[] {
  if (run.setup.mode !== "surprise") return run.members;
  const now = run.members.filter((one) => one.state !== "met");
  return [...now, ...run.members.filter((one) => one.state === "met").reverse()];
}

function selected(run: Run): RunMember | undefined {
  const all = team(run);
  return all.find((one) => one.id === chosen) ?? all.find((one) => one.on) ?? all.find((one) => one.id === run.last && one.state === "ready") ?? all.find((one) => one.state === "ready") ?? all[0];
}

function playing(run: Run): RunMember[] {
  return run.members.filter((one) => one.state === "ready" && slotsOf(one.id).length > 0);
}

/// One Skylander of a run: its picture, its name, and its element or what
/// became of it. State is said in words as well as shown.
export function tileOf(one: RunMember, plain = false): HTMLElement {
  const tile = node(plain ? "div" : "button", `portal-item modes-member ${one.state}${one.on && !plain ? " on" : ""}`);
  const art = face(one, "portal-art");
  const corner = one.class && host.classCorner(one.class);
  if (corner) art.appendChild(corner);
  if (one.state === "rests") art.appendChild(shape("modes-moon", MOON));
  if (one.state === "later" || one.state === "waits") art.appendChild(shape("modes-moon", LOCK));
  tile.append(art, node("span", "portal-name", one.name));
  tile.appendChild(one.words && one.state !== "met" && !(plain && one.on) ? node("span", "modes-state", saidAs(one.words, "run")) : elementLine(one.element));
  return tile;
}

/// What moves the run on: the chapter, or the pack it opened that was put
/// aside to see the team.
function onward(run: Run): { words: string; press: () => Promise<unknown> } {
  return run.pack ? { words: t("Open the pack"), press: async () => openPack(false) } : { words: t("Chapter done"), press: chapter };
}

/// The buttons under the team, with what each does.
function buttons(run: Run): { words: string; press: () => Promise<unknown>; off?: boolean }[] {
  return [
    ...(run.can_fall ? [{ words: t("It fell"), press: fell }] : []),
    onward(run),
    { words: t("Undo last"), press: undo, off: !run.undo },
    { words: t("More"), press: more },
    { words: t("Leave {title}", { title: said(run.title) }), press: leave },
  ];
}

export function runBody(): HTMLElement {
  const run = here.run!;
  const body = node("div", "portal-body modes-run");
  const facts = [said(run.title), run.setup.players === "one" ? t("One player") : t("Two players"), t("Chapter {n}", { n: run.chapters + 1 }), duration(run.seconds)];
  if (run.guests > 0) facts.push(plural(run.guests, "1 guest", "{n} guests"));
  const line = node("div", "modes-count", saidAs(run.count, "run"));
  line.appendChild(node("small", "", facts.join(" · ")));
  body.appendChild(line);
  body.appendChild(
    node(
      "p",
      "modes-rule",
      run.guests_allowed
        ? t("{title} is on, so these Skylanders play. Anyone else, in the tabs above, can join as a guest.", { title: said(run.title) })
        : t("{title} is on, so only these Skylanders play. Leave it to play with anyone.", { title: said(run.title) }),
    ),
  );
  if (run.rule) body.appendChild(node("p", "modes-rule", RULES[run.rule]));
  const all = team(run);
  const picked = selected(run);
  const rows = node("div", `modes-team${run.setup.players === "team_each" && run.setup.mode === "last_standing" && all.length > 2 ? " two" : ""}`);
  rows.dataset.scroll = "team";
  all.forEach((one, index) => {
    if (rows.classList.contains("two") && index % (all.length / 2) === 0) {
      rows.appendChild(node("b", "modes-player", t("Player {seat}", { seat: (one.seat ?? 0) + 1 })));
    }
    const tile = tileOf(one);
    if (one === picked && button === null) tile.classList.add("sel");
    tile.onclick = () => {
      selectMember(one.id);
      void act(async () => void (slotsOf(one.id).length > 0 ? await takeOff(one) : (await putOn(one)) && host.tellJoining()));
    };
    rows.appendChild(tile);
  });
  body.appendChild(rows);
  const row = node("div", "modes-acts");
  buttons(run).forEach((each, index) => {
    const made = node("button", index === button ? "sel" : "", each.words);
    made.disabled = Boolean(each.off);
    made.onclick = () => {
      button = index;
      void act(each.press);
    };
    row.appendChild(made);
  });
  body.appendChild(row);
  return body;
}

/// Leaving has a button of its own from anywhere on the page, unless that is
/// the one that opens and closes the menu.
const leaves = () => opener !== "LT" || named("LT") === "L";

export function runHints(): Hint[] {
  const run = here.run!;
  const one = selected(run);
  const on = playing(run);
  const hints: Hint[] = [];
  if (button !== null) hints.push(["South", buttons(run)[button]?.words ?? ""]);
  else if (one && slotsOf(one.id).length === 0 && one.state === "ready") hints.push(["South", t("Put on")]);
  if (on.length > 0) hints.push(["West", t("Take off")]);
  if (run.can_fall && on.length > 0) hints.push(["North", on.length === 1 ? t("{name} fell", { name: on[0].name }) : t("One fell")]);
  hints.push(["Start", onward(run).words]);
  if (leaves()) hints.push(["LT", t("Leave {title}", { title: said(run.title) }), () => void act(leave)]);
  return hints;
}

export function runPress(input: string) {
  const run = here.run!;
  const move = MOVES[input];
  const all = team(run);
  const row = buttons(run);
  const at = Math.max(0, all.indexOf(selected(run)!));
  if (move) {
    if (button !== null) {
      if (move === "up") button = null;
      else button = Math.max(0, Math.min(row.length - 1, button + (move === "right" ? 1 : move === "left" ? -1 : 0)));
      return host.draw();
    }
    let to = at;
    if (move === "left" && at % ACROSS > 0) to = at - 1;
    else if (move === "right" && at % ACROSS < ACROSS - 1) to = Math.min(all.length - 1, at + 1);
    else if (move === "up") {
      if (at < ACROSS) return host.up();
      to = at - ACROSS;
    } else if (move === "down") {
      if (Math.floor(at / ACROSS) < Math.floor((all.length - 1) / ACROSS)) to = Math.min(all.length - 1, at + ACROSS);
      else button = 0;
    }
    chosen = all[to]?.id ?? null;
    return host.draw();
  }
  if (input === "South") {
    if (button !== null) {
      if (!row[button]?.off) void act(row[button].press);
      return;
    }
    const one = selected(run);
    if (one) void act(async () => void ((await putOn(one)) && host.tellJoining()));
  } else if (input === "West") {
    const on = playing(run);
    const one = on.find((each) => each === selected(run)) ?? on[0];
    if (one) void act(() => takeOff(one));
  } else if (input === "North") {
    if (run.can_fall) void act(fell);
  } else if (input === "Start") void act(onward(run).press);
  else if (input === "LT" && leaves()) void act(leave);
}

// ---- the portal ----

/// The run whose player said that only one plays, so they aren't asked again.
let alone: string | null = null;

/// The Skylanders a new one would take the portal from in a run for one. One
/// that has fallen or made way comes off anyway, whoever plays.
export function standing(): string[] {
  const done = here.run!.members.filter((one) => one.state !== "ready").flatMap((one) => slotsOf(one.id));
  return host.skylanders().filter(({ slots }) => !slots.some((slot) => done.includes(slot))).map(({ name }) => name);
}

/// Told of a run that was set to one player though two seem to play.
export function playsAlone(run: Run) {
  alone = run.id;
}

/// For how many the run is as `name` goes on. With one player it would take
/// the place of whoever is on, so when two seem to play Omoio asks first. A
/// friend with a figure of their own on has a place already.
/// `null` when the player leaves the question.
export async function playersFor(name: string): Promise<"one" | "two" | null> {
  const run = here.run!;
  if (run.setup.players !== "one") return "two";
  if (standing().length === 0 || alone === run.id || !here.two || host.friendOn()) return "one";
  const picked = await ask(
    t("Is {name} for player 2?", { name }),
    t("{mode} is set to one player, so one Skylander is on at a time.", { mode: said(run.title) }),
    [t("Yes, play as two"), t("No, swap them")],
    t("Choose"),
  );
  if (picked === 0) return (await tell("for_two")) ? "two" : null;
  if (picked === 1) alone = run.id;
  return picked === 1 ? "one" : null;
}

/// Why `gone` came off for another, and what to do when two play.
export function madeWay(gone: string[]): string | null {
  if (gone.length === 0) return null;
  const { id, title } = here.run!;
  const why = t("{names} came off, as {mode} is set to one player.", { names: list(gone), mode: said(title) });
  return alone === id || host.friendOn() ? why : `${why} ${t("For two, choose More under Game modes, then Two players.")}`;
}

/// Puts a Skylander of the run on. With one player whoever is on comes off
/// for it, a guest too; two players have two on, a friend's own among them,
/// and a third asks which it replaces. `picked` is the version to put on, such
/// as its second series, and takes the place of another version of it.
export async function putOn(one: RunMember, picked: Pick[] = []): Promise<boolean> {
  const picture = layers(one);
  const versions = picked.map((pick) => host.characterOf(pick));
  const name = versions.length === 1 ? versions[0].name : one.name;
  const there = slotsOf(one.id).map((slot) => host.names()[slot]);
  if (there.length > 0 && versions.every((version) => there.includes(version.name))) {
    notify({ kind: "done", title: t("{name} is already on the portal", { name }), picture });
    return true;
  }
  if (one.state !== "ready") {
    notify({ kind: "info", title: t("{name} can't go on now", { name: one.name }), detail: (one.words ? saidAs(one.words, "run") : undefined), picture });
    return false;
  }
  if (there.length > 0 && !(await takeOff(one))) return false;
  const players = await playersFor(one.name);
  if (players === null) return false;
  const run = here.run!;
  const on = playing(run);
  const swaps = players === "one";
  const gone = swaps ? standing() : [];
  let leaving = swaps ? on : one.seat === null ? [] : on.filter((each) => each.seat === one.seat);
  if (run.setup.players === "one_team" && on.length >= (host.friendOn() ? 1 : 2)) {
    const which = await ask(t("Who comes off for {name}?", { name: one.name }), null, on.map((each) => each.name), t("Take off"));
    if (which === null) return false;
    leaving = [on[which]];
  }
  if (swaps) {
    if (!(await host.clearPortal(false))) return false;
  } else for (const each of leaving) if (!(await takeOff(each))) return false;
  const seat = one.seat ?? Math.min(1, on.length - leaving.length);
  if (run.own) {
    const slots = await host.putSaved(one, picked);
    if (!slots) return false;
    take(await runWentOn(run.id, one.id, seat, slots, host.names()));
    const why = madeWay(gone);
    if (why) notify({ kind: "info", title: t("{name} is on the portal", { name }), detail: why, picture });
    host.draw();
    return true;
  }
  const needs = one.bottom === null ? 1 : 2;
  const names = host.names();
  const free = names.length === 0 ? [0, 1] : names.flatMap((name, slot) => (name ? [] : [slot]));
  if (free.length < needs) {
    notify({ kind: "problem", title: t("The portal is full"), detail: t("Take a figure off first.") });
    return false;
  }
  const slots = free.slice(0, needs);
  let note: string | null = null;
  const done = await host.change(
    { kind: "working", title: t("Putting {name} on the portal…", { name }), picture },
    async () => {
      const put = await runPutOn(run.id, one.id, seat, slots, versions);
      take(put.here);
      note = put.note;
      return put;
    },
    () => {
      const why = madeWay(gone);
      return { kind: why ? "info" : "done", title: t("{name} is on the portal", { name }), detail: [why, note].filter(Boolean).join(" ") || undefined, picture };
    },
  );
  if (done) {
    chosen = one.id;
    host.draw();
  }
  return done;
}

/// Taking a figure off tells the run (`tookOff`), which takes a swapper's
/// other half with it. `false` when some of it is still on.
async function takeOff({ id }: { id: number }): Promise<boolean> {
  const slot = slotsOf(id)[0];
  return slot === undefined || ((await host.takeOffSlot(slot, host.names()[slot])) && slotsOf(id).length === 0);
}

/// Told by the menu when the slot that held `name` was emptied, from here or
/// from its row. The run is told once all of the Skylander is off, so half a
/// swapper left on is still known as the run's.
export async function tookOff(slot: number, name: string) {
  const id = here.slots.find(([each, , held]) => each === slot && held === name)?.[1];
  if (id === undefined || !here.run) return;
  const [other] = slotsOf(id);
  if (other === undefined) await does({ off: { id } });
  else if (await host.takeOffSlot(other, host.names()[other])) {
    // Both halves are off, so it says the Skylander's name and not a half's.
    const one = here.run.members.find((each) => each.id === id);
    if (one) notify({ kind: "done", title: t("{name} is off the portal", { name: one.name }), picture: layers(one) });
  }
  host.draw();
}

/// The run's figures on the portal, by id.
const held = () => [...new Set(here.slots.map(([, id]) => id))];

/// Takes all of the run's figures off. `false` when one didn't come off, and
/// the notice says so. What is on has to be known, or none of them would seem
/// to be there.
export async function takeAllOff(): Promise<boolean> {
  if (held().length > 0 && !(await host.portalKnown())) return false;
  for (const id of held()) if (!(await takeOff({ id }))) return false;
  return true;
}

/// Takes off whoever is on and shouldn't be any more.
async function sweep(): Promise<boolean> {
  for (const id of held()) {
    const slot = slotsOf(id)[0];
    const stays = here.run?.members.some((one) => one.id === id && one.state === "ready");
    if (slot !== undefined && host.plays(slot) && !stays && !(await takeOff({ id }))) return false;
  }
  return true;
}

// ---- what happened in the game ----

/// Does something to the run and says why not when it couldn't.
async function tell(action: Parameters<typeof does>[0]): Promise<Run | null> {
  try {
    return await does(action);
  } catch (err) {
    notify(problem(err, t("That didn't work. Try again.")));
    return null;
  }
}

async function fell() {
  const run = here.run!;
  const on = playing(run);
  let who: RunMember | undefined = on.length > 0 ? on.find((one) => on.length === 1 || one.id === chosen) : selected(run);
  if (!who) {
    const which = await ask(t("Who fell?"), null, on.map((one) => one.name), t("It fell"));
    if (which === null) return;
    who = on[which];
  }
  if (who.state !== "ready") return notify({ kind: "info", title: t("Pick the one who fell"), detail: t("Then say it fell.") });
  const before = await tell({ fell: { id: who.id } });
  if (!before) return;
  const now = here.run!.members.find((one) => one.id === who.id);
  if (now?.state === "ready" && run.setup.mode === "daily") {
    notify({ kind: "info", title: t("{name} gets a second chance", { name: who.name }), detail: t("The first fall doesn't count.") });
    return host.draw();
  }
  const seen = now?.state === "out" || now?.state === "rests" ? showFall(here.run!, now) : null;
  const swept = await sweep();
  await seen;
  selectMember(null);
  const { name } = who;
  const title = now?.state === "out" ? t("{name} is out", { name }) : now?.state === "rests" ? t("{name} rests until the next chapter", { name }) : t("{name} fell", { name });
  notify(
    swept
      ? { kind: "info", title, detail: t("{count}. Undo last takes it back.", { count: saidAs(here.run!.count, "run") }), picture: layers(who) }
      : { kind: "problem", title: t("{name} is still on the portal", { name: who.name }), detail: t("The fall counts. Take it off before you play on."), picture: layers(who) },
  );
  await after(before);
}

async function chapter() {
  const before = await tell("chapter");
  if (!before) return;
  const swept = await sweep();
  // Whoever was selected may have to sit this one out.
  selectMember(null);
  const run = here.run!;
  if (run.pack) {
    notify(null);
    return openPack(true);
  }
  const quiet = run.setup.mode === "unboxing" && run.members.length === before.members.length;
  if (swept) notify({ kind: "done", title: t("Chapter {chapters} is done", { chapters: run.chapters }), detail: quiet ? t("There is no pack this time.") : undefined });
  await after(before);
}

/// What a fall or a chapter brought: the end of the run, or someone new.
async function after(before: Run) {
  const run = here.run!;
  if (run.ended) return showResult(run.id);
  const met = before.members.filter((one) => one.state === "ready").map((one) => one.id);
  const arrived =
    run.setup.mode === "surprise"
      ? run.members.filter((one) => one.state === "ready" && !met.includes(one.id))
      : run.members.filter((one) => one.state === "ready" && !before.members.some((old) => old.id === one.id));
  // A blind daily's next one shows itself now.
  if (run.rule === "blind") {
    arrived.splice(0, arrived.length, ...run.members.filter((one) => one.state === "ready" && !met.includes(one.id)));
  }
  if (arrived.length === 0) return host.draw();
  startDraw(run, arrived, run.setup.mode === "surprise" || run.rule === "blind", (play) =>
    void act(async () => {
      selectMember(arrived[0].id);
      if (play) await playNow(arrived);
      else host.draw();
    }),
  );
}

/// Who goes on first after the first draw: one, or one for each player.
export function starters(): RunMember[] {
  const run = here.run!;
  const ready = run.members.filter((one) => one.state === "ready");
  if (run.setup.players === "team_each") return [0, 1].flatMap((seat) => ready.find((one) => one.seat === seat) ?? []);
  return ready.slice(0, run.setup.players === "one" ? 1 : 2);
}

/// Puts `who` on and gives the game back, unless player 2 has to be told first
/// how to join. With a friend's own figure on there is a place for one, player
/// 1's.
export async function playNow(who: RunMember[]) {
  const going = host.friendOn() ? [who.find((one) => one.seat === 0) ?? who[0]].filter(Boolean) : who;
  for (const one of going) if (!(await putOn(one))) return host.draw();
  if (host.tellJoining()) return host.draw();
  host.close();
}

/// Once the first draw is over: a timed Surprise gets the ones that take
/// turns ready, while the game is still starting. `false` when it couldn't.
export async function getAhead(play: boolean): Promise<boolean> {
  const run = here.run;
  if (!run || run.setup.minutes === null) return true;
  const slot = Math.max(0, host.names().indexOf(""));
  notify({ kind: "working", title: t("Getting the next ones ready…") });
  try {
    await inTurn(() => runMakeAhead(run.id, slot));
    notify(play ? null : { kind: "done", title: t("Ready"), detail: t("Put the first one on, and close the menu.") });
    return true;
  } catch (err) {
    notify(problem(err, t("Couldn't make the next ones ahead. Someone new still comes after a chapter or a fall.")));
    return false;
  }
}

async function undo() {
  const before = await tell("undo");
  if (before) await afterUndo(before);
}

export async function afterUndo(before: Run) {
  const swept = await sweep();
  selectMember(null);
  const words = { fall: t("The fall is undone"), chapter: t("The chapter is undone"), pick: t("The pick is undone"), end: t("The game mode goes on") };
  if (swept) notify({ kind: "done", title: words[before.undo!], detail: saidAs(here.run?.count ?? "", "run") });
  if (here.run?.ended) return showResult(here.run.id);
  if (here.run?.pack) return openPack(false);
  host.draw();
}

async function more() {
  const run = here.run!;
  const one = selected(run);
  const all: [string, () => Promise<unknown>][] = [[t("Finished the game"), finished]];
  if (run.setup.players === "one") all.unshift([t("Two players"), forTwo]);
  if (run.can_redraw && one && slotsOf(one.id).length === 0) all.push([t("Draw another for {name}, once", { name: one.name }), () => again(one)]);
  if (run.code) {
    const code = run.code;
    const says = run.setup.group
      ? t("Anyone with Omoio 0.6.2 or later can play the same draw with it, in this game or a later one.")
      : t("Anyone with Omoio 0.5.0 or later can play the same draw with it, in this game or a later one.");
    all.push([t("Show the code"), async () => void (await ask(code, says, [t("Close")], t("Close")))]);
  }
  const picked = await ask(said(run.title), null, all.map(([words]) => words), t("Choose"));
  if (picked !== null) await all[picked][1]();
}

async function forTwo() {
  const before = await tell("for_two");
  if (!before) return;
  const waits = here.run!.members.some((one) => one.state === "ready" && slotsOf(one.id).length === 0);
  notify({ kind: "done", title: t("{mode} is for two players now", { mode: said(before.title) }), detail: waits ? t("Put one on for player 2.") : undefined });
  await after(before);
}

async function again(one: RunMember) {
  const before = await tell({ again: { id: one.id } });
  if (before) await after(before);
}

/// Out of the mode, with the one question whether it waits or is over.
export async function leave() {
  const run = here.run!;
  const picked = await ask(
    t("Leave {title}?", { title: said(run.title) }),
    run.own
      ? t("Its Skylanders come off the portal, and all your own can go on again. Pause it, and it waits under Game modes just as it is. End it, and you can't go on with it, but how it went stays there.")
      : t("Its Skylanders come off the portal, and all your own can go on again. Pause it, and it waits under Game modes just as it is. End it, and you can't go on with it, but how it went stays there, and its Skylanders can still be kept."),
    [t("Pause it"), t("End it for good")],
    t("Choose"),
  );
  if (picked === null || !(await takeAllOff())) return;
  const ends = picked === 1;
  if (ends && !(await tell({ end: "stopped" }))) return;
  // One that has ended and couldn't be left is left from how it went.
  if (!(await tell("pause"))) return ends ? showResult(run.id) : undefined;
  notify(
    ends
      ? { kind: "done", title: t("{title} is over", { title: said(run.title) }), detail: t("Your own Skylanders can go on. How it went is under Game modes.") }
      : { kind: "done", title: t("{title} is paused", { title: said(run.title) }), detail: t("Your own Skylanders can go on. It waits under Game modes.") },
  );
  host.showOwn();
}

async function finished() {
  if ((await takeAllOff()) && (await tell({ end: "finished" }))) showResult(here.run!.id);
}
