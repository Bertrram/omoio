import "../styles/friend.css";
import { setBigPicture, type Game } from "../api";
import { letterBoard } from "../components/codeBoard";
import { icon } from "../components/icons";
import * as s from "../coop/session";
import { BRING, brings } from "../coop/toyFigures";
import { toyLine } from "../coop/toy";
import { withButton } from "../coop/button";
import * as w from "../coop/words";
import { store } from "../state";
import { h, navButton, row, type Kit, type Screen, type Section } from "./kit";
import { t } from "../language";

/// Playing with a friend in Big Picture: the same steps as on the desktop
/// (coop/screen.ts), one at a time and all with the pad.

export interface FriendAround {
  /// The menu button's face, or a key's name.
  menuFace(): string;
  /// Starts the game with every question that comes before it.
  start(game: Game): void;
  /// Stops the game and starts it again with a place for a friend, once
  /// asked.
  restart(game: Game): void;
  resume(): void;
}

const STEPS = [t("How you play"), t("Controller"), t("Invite"), t("Let in"), t("Try both")];
const JOINING = [t("Code"), t("Wait"), t("Controller")];

export function friendScreen(kit: Kit, around: FriendAround, section: Section): Screen {
  let first = "friend:0";

  const button = (key: string, words: string, run: () => unknown, look = ""): HTMLButtonElement => {
    const made = navButton(`bp-btn${look ? ` ${look}` : ""}`, `friend:${key}`, () => void run());
    made.textContent = words;
    if (s.isBusy()) made.setAttribute("aria-disabled", "true");
    return made;
  };
  const actions = (...buttons: (HTMLElement | null)[]): HTMLElement => {
    const made = h("div", "bp-page-actions");
    made.append(...buttons.filter((each) => each !== null));
    return made;
  };
  const line = (text: string, className = "bp-fr-line") => h("p", className, text);
  const working = (text: string) => {
    const made = h("div", "bp-fr-working");
    made.setAttribute("role", "status");
    made.append(h("span", "fr-spin"), text);
    return made;
  };
  const said = () => (s.problemSaid() ? [line(s.problemSaid(), "bp-fr-said")] : []);
  const waits = () => (s.waitsSaid() ? [line(s.waitsSaid(), "bp-fr-said")] : []);
  const cancel = () => button("cancel", t("Cancel"), () => (s.isComingBack() ? s.notNow() : s.cancel()));
  const copy = (code: string) => {
    const made = button(
      "copy",
      t("Copy code"),
      async () => {
        try {
          await navigator.clipboard.writeText(code);
          kit.say(t("Code copied."));
        } catch {
          kit.say(t("Couldn't copy the code. It is on the desktop too."));
        }
      },
      "primary",
    );
    return made;
  };
  const time = () => {
    const made = h("span", "bp-fr-left");
    made.dataset.left = "";
    made.textContent = w.joinLeft(s.secondsLeft() ?? 0);
    return made;
  };
  /// What is pressed to try a controller mustn't press something else, so
  /// the highlight waits here.
  const pad = (key: string, words: w.PadWords, lit: boolean, ready: boolean, state: string) => {
    const made = navButton(`bp-fr-pad info${lit ? " lit" : ""}${ready ? " ready" : ""}`, `friend:${key}`, () => {}, "pads");
    made.dataset.hint = "";
    made.innerHTML = icon("gamepad-2");
    const text = h("span", "bp-row-words");
    text.append(h("span", "bp-row-label", words.name), h("span", "bp-row-hint", words.line));
    made.append(text, h("span", "bp-fr-pad-state", state));
    return made;
  };
  const nameBoard = (enter: () => void) =>
    letterBoard({
      key: "name",
      label: w.NAME_ASK,
      value: s.typed.name,
      placeholder: t("Your name"),
      kind: "name",
      done: t("Continue"),
      change: (value) => {
        s.typed.name = value;
        kit.redraw(screen);
      },
      enter,
    });

  // ---- the host ----

  const way = (game: Game): HTMLElement[] => {
    const friend = game.friend;
    if (!friend) return [line(t("This game can't be played with a friend yet."))];
    first = `friend:way-${s.lastWay(game)}`;
    const list = h("div", "bp-list");
    for (const each of friend.ways) {
      const about = [w.WAYS[each].line, toyLine(game, friend, each), w.triedLine(friend, each)].filter(Boolean).join(" ");
      list.append(row(`friend:way-${each}`, w.WAYS[each].name, "", () => s.chooseWay(each), about));
    }
    return [list, ...w.gameLines(friend).map((each) => line(each))];
  };

  const driver = (): HTMLElement[] => {
    const now = s.hostingNow()!.driver!;
    const words = w.driverLine(now);
    if (now.state === "fetching") {
      const bar = h("div", "progress");
      const fill = h("div", "progress-fill");
      fill.style.width = `${now.total ? (now.done / now.total) * 100 : 0}%`;
      bar.append(fill);
      first = "friend:stop";
      return [line(words), bar, actions(button("stop", t("Cancel"), s.stopDriver))];
    }
    if (now.state === "checking" || now.state === "ready") return [working(words)];
    if (now.state === "installing") return [working(words), line(w.DRIVER.hands)];
    if (now.state === "restart") return [line(words, "bp-fr-said")];
    first = "friend:get";
    return [
      ...(words ? [line(words, "bp-fr-said")] : []),
      h("h3", "bp-fr-h", w.DRIVER.title),
      line(w.DRIVER.what),
      line(w.DRIVER.facts, "bp-fr-line bp-mono"),
      line(w.DRIVER.how),
      line(w.DRIVER.old),
      line(w.DRIVER.heard),
      line(w.DRIVER.hands),
      ...said(),
      actions(
        button("get", now.state === "missing" ? w.DRIVER.get : t("Try again"), s.getDriver, "primary"),
        button("not-now", t("Not now"), s.changeWay),
      ),
    ];
  };

  const seat = (game: Game): HTMLElement[] => {
    const plan = s.hostingNow()!;
    const change = (game.friend?.ways.length ?? 0) > 1 ? button("change", t("Change how you play"), s.changeWay) : null;
    if (plan.refused) {
      first = "friend:look";
      return [line(plan.refused, "bp-fr-said"), actions(button("look", t("Look again"), s.lookAgain, "primary"), change)];
    }
    if (plan.driver && plan.driver.state !== "ready") return driver();
    if (!plan.seat) return [working(t("Looking at the controllers"))];
    const gone = s.friendIsAway() ? [...(s.problem() ? [line(s.problem()!.text, "bp-fr-lead")] : []), line(w.canAsk(s.session()))] : [];
    if (plan.restarts) {
      // Asked before the game goes, since the code comes over it.
      if (s.ownName() === null) {
        first = "name:A";
        return [...said(), nameBoard(async () => void (s.typed.name.trim() && (await s.keepName(s.typed.name))))];
      }
      first = "friend:restart";
      return [
        ...gone,
        line(plan.seat.plays_with, "bp-fr-lead"),
        line(w.RESTART_WHY),
        ...said(),
        actions(button("restart", w.restartAsk("").confirm, () => around.restart(game), "primary"), button("resume", t("Back to the game"), around.resume), change),
      ];
    }
    first = "friend:invite";
    return [
      ...gone,
      line(plan.seat.plays_with, "bp-fr-lead"),
      ...(plan.way === "two" && s.hasSecondPad() ? [line(w.SECOND_PAD)] : []),
      ...(plan.driver ? [line(w.DRIVER.heard)] : []),
      ...said(),
      actions(button("invite", w.INVITE, () => s.invite(), "primary"), change),
    ];
  };

  const invite = (): HTMLElement[] => {
    const now = s.session();
    const problem = s.problem();
    const does: Record<string, () => unknown> = {
      code: () => s.invite("short"),
      long: () => s.invite("long"),
      again: () => s.invite("short"),
      home: () => s.inviteOver("home"),
    };
    const offered = (can: readonly string[]) =>
      can.filter((each) => each in does).map((each, at) => button(each, w.CAN[each as keyof typeof w.CAN], does[each], at === 0 ? "primary" : ""));
    if (problem) {
      const buttons = offered(problem.can);
      first = buttons[0]?.dataset.key ?? "friend:cancel";
      return [line(problem.text, "bp-fr-said"), actions(...buttons, cancel())];
    }
    if (s.problemSaid() && !now.code && s.ownName()) {
      first = "friend:again";
      return [...said(), actions(...offered(["again", "long"]), cancel())];
    }
    if (s.ownName() === null) {
      first = "name:A";
      return [
        ...said(),
        nameBoard(async () => {
          if (s.typed.name.trim() && (await s.keepName(s.typed.name))) void s.invite();
        }),
      ];
    }
    if (!now.code) {
      first = "friend:cancel";
      return [working(w.GETTING_CODE), actions(cancel())];
    }
    const home = s.hostingNow()?.place === "home";
    const place = button("place", home ? w.ELSEWHERE : w.HOME, () => s.inviteOver(home ? "elsewhere" : "home"));
    const note = now.codeNote ? [line(now.codeNote, "bp-fr-said")] : [];
    const { playing } = store.get();
    first = "friend:copy";
    if (s.isLong(now.code)) {
      return [
        ...note,
        line(home ? w.LONG_NOTE_HOME : w.LONG_NOTE),
        line(w.LONG_BACK),
        line(w.DRIVER.hands),
        ...said(),
        actions(copy(now.code), button("paste", t("Paste the code"), s.pasteReply), button("exit", t("Exit Big Picture"), () => setBigPicture(false)), cancel()),
        time(),
      ];
    }
    const code = h("div", "bp-fr-code");
    code.append(h("span", "", now.code), time());
    return [
      ...note,
      ...said(),
      code,
      line(w.SHORT_NOTE),
      actions(copy(now.code), playing ? button("resume", t("Back to the game"), around.resume) : null, button("long", w.CAN.long, () => s.invite("long")), place, cancel()),
      line(`${home ? w.HOME_ON : ""} ${w.SERVER_NOTE} ${w.BETA_NOTE}`.trim(), "bp-fr-line quiet"),
    ];
  };

  const letIn = (): HTMLElement[] => {
    const now = s.session();
    if (now.step === "connecting") {
      first = "friend:cancel";
      return [working(w.sessionLine(now)), actions(cancel())];
    }
    // The question comes by itself, so a press meant for the screen before
    // must not be the yes.
    first = "friend:dont";
    const [lead, about] = w.asksLines(now);
    return [
      line(lead, "bp-fr-lead"),
      line(about),
      ...said(),
      actions(button("let-in", w.STEP.letIn(now), s.letIn, "primary"), button("dont", t("Don't let in"), s.dontLetIn)),
    ];
  };

  const ownState = (): string =>
    s.holding() === "keys" ? w.KEYS : s.holding() === "none" ? w.NO_PAD : w.PRESS;

  const pads = (game: Game): HTMLElement[] => {
    const now = s.session();
    const { host, friend } = s.pressedOnce();
    const removing = w.removeAsk(now);
    first = "friend:own";
    const both = h("div", "bp-fr-pads");
    both.append(
      pad("own", w.hostPad(now, s.ownName() ?? ""), now.hostPad, host || s.holding() === "keys", host ? w.PAD_READY : ownState()),
      pad("theirs", w.friendPad(now), now.friendPad, friend, friend ? w.PAD_READY : w.PRESS),
    );
    return [
      line(t("Press a button on each. They light up here.")),
      both,
      ...(now.way === "turns" ? w.turnsLines(now).map((each) => withButton(h("p", "bp-fr-line"), each, around.menuFace())) : []),
      ...said(),
      actions(
        button("start", t("Start game"), () => around.start(game), "primary bp-fr-start"),
        button("remove", removing.confirm, () => kit.ask({ ...removing, run: () => void s.remove() })),
      ),
      ...(friend ? [] : [line(w.notPressed(now), "bp-fr-line quiet")]),
    ];
  };

  const playing = (): HTMLElement[] => {
    const now = s.session();
    const turn = w.turnWords(now);
    first = "friend:resume";
    const removing = w.removeAsk(now);
    return [
      line(w.sessionLine(now, s.secondsLeft()), "bp-fr-lead"),
      line(w.lineWords(now)),
      ...said(),
      actions(
        button("resume", t("Back to the game"), around.resume, "primary"),
        turn ? button("turn", turn.label, () => s.pass(turn.to)) : null,
        button("remove", removing.confirm, () => kit.ask({ ...removing, run: () => void s.remove() })),
      ),
    ];
  };

  // ---- the friend ----

  const code = (): HTMLElement[] => {
    const problem = s.problem();
    const wrong = s.problemSaid() || problem?.text;
    const go = () => void s.join();
    // The name comes after the code, on the same letters.
    if (s.ownName() === null && askName) {
      first = "name:A";
      return [...(wrong ? [line(wrong, "bp-fr-said")] : []), nameBoard(() => s.typed.name.trim() && go())];
    }
    first = s.typed.code ? "code:enter" : "code:0";
    return [
      ...(wrong ? [line(wrong, "bp-fr-said")] : []),
      letterBoard({
        key: "code",
        label: w.JOIN_ASK,
        value: s.typed.code,
        shows: s.isLong(s.typed.code) ? t("Long code pasted, ready to join") : undefined,
        placeholder: t("KHQ-4MP-2X1"),
        kind: "code",
        done: t("Join"),
        change: (value) => {
          s.typed.code = value;
          if (value.replace(/-/g, "").length === 9) screen.left = "code:enter";
          kit.redraw(screen);
        },
        enter: () => {
          if (s.ownName() !== null) return go();
          askName = true;
          screen.left = undefined;
          kit.redraw(screen);
        },
      }),
      line(w.JOIN_NOTE),
      line(`${w.SERVER_NOTE} ${w.BETA_NOTE}`, "bp-fr-line quiet"),
    ];
  };
  let askName = false;

  const wait = (step: s.FriendStep): HTMLElement[] => {
    const now = s.session();
    first = "friend:cancel";
    if (step === "connecting" && now.code) {
      first = "friend:copy";
      return [
        line(t("Send this code back in the same chat. The game goes on from there.")),
        line(w.DRIVER.hands),
        actions(copy(now.code), button("exit", t("Exit Big Picture"), () => setBigPicture(false)), cancel()),
        working(w.waitingFor(now)),
      ];
    }
    return [working(step === "waiting" ? w.WAITING_IN : w.sessionLine(now)), actions(cancel())];
  };

  const ownPad = (): HTMLElement[] => {
    const now = s.session();
    const pressed = s.pressedOnce().friend;
    first = "friend:own";
    const both = h("div", "bp-fr-pads one");
    const name = s.ownName() || t("You");
    both.append(
      pad("own", { name, line: now.way === "turns" ? t("You take turns") : t("Player 2") }, now.friendPad, pressed || s.holding() === "keys", pressed ? w.PAD_READY : ownState()),
    );
    return [
      line(s.holding() === "keys" ? w.TRY_KEYS : s.holding() === "none" && !pressed ? w.PLUG_IN : w.TRY_PAD),
      both,
      ...(brings(now) ? [line(BRING)] : []),
      working(w.waitingFor(now, true)),
      actions(button("leave", t("Leave"), s.leave)),
    ];
  };

  // ---- the screen ----

  const chips = (names: string[], at: number) => {
    const made = h("ol", "bp-fr-steps");
    names.forEach((name, index) => {
      const step = h("li", index < at ? "done" : index === at ? "now" : "");
      const mark = h("span", "fr-n");
      if (index < at) mark.innerHTML = icon("check");
      else mark.textContent = String(index + 1);
      step.append(mark, name);
      if (index === at) step.setAttribute("aria-current", "step");
      made.append(step);
    });
    return made;
  };

  const HOST_AT: Record<s.HostStep, number> = { way: 0, seat: 1, invite: 2, "let-in": 3, pads: 4, playing: 5 };
  const FRIEND_AT: Record<s.FriendStep, number> = { away: 3, code: 0, joining: 0, waiting: 1, connecting: 1, ready: 2, playing: 3, after: 3 };

  let asked = "";
  /// Something else is asked for now, so the highlight goes there. Among the
  /// letters it stays where it is.
  const follow = (page: HTMLElement) => {
    if (first !== asked && first.startsWith("friend:")) screen.left = undefined;
    asked = first;
    return page;
  };

  const screen: Screen = {
    section,
    first: () => first,
    draw: () => follow(draw()),
  };

  function draw(): HTMLElement {
    const page = h("div", "bp-screen bp-scroll bp-fr");
    const joining = s.side() === "friend";
    const now = s.sessionOf(joining ? "friend" : "host");
    const game = store.get().games?.find((each) => each.title_id === s.hostingNow()?.titleId);
    const head = h("div", "bp-listpage-head");
    const over = joining ? (s.friendStep() === "away" ? (now.title ?? "") : now.title ? w.invitedTo(now) : t("No account needed.")) : (game?.title ?? "");
    const title = h("h1", "bp-page-title", joining ? w.JOIN : w.PLAY_WITH);
    title.append(h("span", "fr-beta", t("Beta")));
    head.append(h("div", "bp-listpage-over", over), title);
    page.append(head);
    first = "friend:cancel";

    if (joining) {
      const step = s.friendStep();
      if (step !== "after" && step !== "away") page.append(chips(JOINING, FRIEND_AT[step]));
      if (now.title && step !== "away") page.append(line(w.wayLine(now)));
      if (step === "after") {
        first = "friend:close";
        page.append(
          line(s.visitSaid(), "bp-fr-lead"),
          ...(s.problem() ? [line(s.problem()!.text)] : []),
          ...waits(),
          actions(button("close", w.JOIN, s.closeVisit, "primary")),
        );
      } else if (step === "away") {
        const [lead, about] = w.awayLines(now);
        const problem = s.problem();
        first = "friend:again";
        page.append(
          line(lead, "bp-fr-lead"),
          ...(problem ? [line(problem.text, "bp-fr-said")] : []),
          line(about),
          ...said(),
          ...waits(),
          actions(button("again", w.JOIN_AGAIN, s.joinAgain, "primary"), button("other", w.OTHER_CODE, s.leave)),
        );
      } else if (step === "code") page.append(...waits(), ...code());
      else if (step === "joining") page.append(working(t("Joining")), actions(cancel()));
      else if (step === "ready") page.append(...ownPad());
      else if (step === "playing") {
        first = "friend:leave";
        page.append(line(t("The game is in a window of its own."), "bp-fr-lead"), actions(button("leave", t("Leave"), s.leave)));
      } else page.append(...wait(step));
      return page;
    }

    if (!game) {
      page.append(line(t("This game isn't in your library any more.")));
      return page;
    }
    const step = s.hostStep();
    if (step !== "playing") {
      const { way: chosen } = s.hostingNow()!;
      page.append(chips(STEPS, HOST_AT[step]), h("h2", "bp-fr-h", step === "seat" ? w.STEP.seat(chosen) : step === "let-in" ? w.STEP.letIn(now) : w.STEP[step]));
    }
    const body = { way, seat, invite, "let-in": letIn, pads, playing }[step];
    page.append(...waits(), ...body(game));
    return page;
  }
  return screen;
}
