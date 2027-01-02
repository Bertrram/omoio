import {
  controllerView,
  padInput,
  padsToPress,
  saveController,
  steamRunning,
  undoControllers,
  type Console,
  type ControllerView,
  type Pad,
  type PlayerSetup,
} from "../api";
import { store } from "../state";
import { capFace } from "./padArt";
import { PadJoin, isPress } from "./padJoin";
import { keyNames, keyboardLayout, type KeyLayout } from "./padNames";
import { consoleWords } from "./padStage";
import { openSheet } from "./sheet";
import { list, said, t } from "../language";
import { ON_LINUX } from "../linux";

export const PAD_STEP = t("Press a button on your controller");

/// Whether 3DS games are all there is to play, which take one player.
const isOnePlayer = (consoles: ReadonlySet<Console>) => consoles.size > 0 && [...consoles].every((kind) => kind === "n3ds");

export const padStepLine = (consoles: ReadonlySet<Console>): string =>
  isOnePlayer(consoles)
    ? t("It plays your 3DS games, which take one player.")
    : t("It becomes player 1. The next controller you press becomes player 2.");

export const TWO_PLAYERS =
  t("For two players, have both controllers in before you press Play. In a Skylanders game, player 2 joins once a second figure is on the portal.");
export const STEAM = t("Steam is open and can keep a controller to itself. In Steam, choose Steam, then Exit, and try again. Closing its window leaves it running.");
const SWITCH_2 =
  t("Your Switch 2 controller is plugged in, but Omoio doesn't support Switch 2 controllers yet. Use another controller or the keyboard and mouse.");

const JOY_CONS = ON_LINUX
  ? t("Joy-Cons don't work on Linux yet.")
  : t("Joy-Cons work as a pair, with both connected over Bluetooth. Switch 2 Joy-Cons don't work yet.");

const PAD_LATER =
  t("To play on a controller later, open Settings, Controllers, and choose Set up by pressing a button.");

/// What is wrong with a controller that is here and can't play, or nothing.
function cantPlay(view: ControllerView): string {
  if (view.lone_joy_con === "left")
    return t("Only your left Joy-Con is connected. Connect the right one over Bluetooth too, and they work as one controller.");
  if (view.lone_joy_con === "right")
    return t("Only your right Joy-Con is connected. Connect the left one over Bluetooth too, and they work as one controller.");
  return view.switch_2 ? SWITCH_2 : "";
}

/// `cantPlay` unless an Xbox pad is there too. Steam can stand one in for it,
/// and that pad plays.
export function cantPlayAlone(view: ControllerView): string {
  return view.connected.some((pad) => pad.handler === "XInput") ? "" : cantPlay(view);
}

const LOOK_MS = 60;
const PADS_MS = 1000;
/// How long nobody is heard before the step says what to try, and how often
/// it looks again at what that is.
const QUIET_MS = 6000;
const HELP_MS = 2000;

/// The consoles whose toys have a menu over the game (core/toys.rs).
const TOY_CONSOLES: Console[] = ["ps3", "wiiu", "wii"];

/// Players one and two, each given the pad that is pressed or the keyboard,
/// with what to try when no pad is heard. `consoles` are the ones the keys
/// are named for, every one when it is empty. `changed` is told whether anyone is in. It listens for as
/// long as it is on the page.
export function padStep(consoles: ReadonlySet<Console>, changed: (anyone: boolean) => void): HTMLElement {
  const step = document.createElement("div");
  step.className = "pad-step";
  step.innerHTML = `
    <div class="pad-seats"></div>
    <div class="sheet-p gone" role="status"></div>
    <div class="row-actions">
      <button class="small-btn">${t("Use keyboard and mouse")}</button>
      <button class="small-btn gone" aria-expanded="false">${t("Controller not showing?")}</button>
      <button class="small-btn gone">${t("Start over")}</button>
    </div>
    <div class="pad-keys gone"></div>
    <div class="pad-help gone" role="status"></div>
  `;
  const said = step.querySelector<HTMLElement>(".sheet-p")!;
  const [useKeys, notShowing, startOver] = step.querySelectorAll<HTMLButtonElement>("button");
  const keys = step.querySelector<HTMLElement>(".pad-keys")!;
  const help = step.querySelector<HTMLElement>(".pad-help")!;

  const names = isOnePlayer(consoles) ? [t("Player 1")] : [t("Player 1"), t("Player 2")];
  const cards = names.map((name, at) => {
    const card = document.createElement("div");
    card.className = "player-tab pad-seat";
    card.innerHTML = `
      <span class="player-num">${at + 1}</span>
      <span class="player-tab-words" aria-live="polite" aria-atomic="true">
        <span class="player-tab-name">${name}</span>
        <span class="player-tab-pad"><span class="dot"></span><span class="player-tab-pad-name"></span></span>
      </span>
      <span class="cap gone" aria-hidden="true"></span>
    `;
    step.querySelector(".pad-seats")!.append(card);
    return {
      card,
      pad: card.querySelector<HTMLElement>(".player-tab-pad-name")!,
      dot: card.querySelector<HTMLElement>(".dot")!,
      cap: card.querySelector<HTMLElement>(".cap")!,
    };
  });

  const join = new PadJoin();
  const nobody = (): (Pad | null)[] => names.map(() => null);
  let seats = nobody();
  let plugged: Pad[] = [];
  let saving = false;
  let failed = "";
  /// The players as they were before anyone was given a place here, for
  /// starting over.
  let had: PlayerSetup[] | null = null;
  /// Whether that took keys or buttons a player had changed.
  let tookLayout = false;
  /// Whether help was asked for with someone in already.
  let asked = false;

  const anyone = () => seats.some((pad) => pad);
  const full = () => !seats.includes(null);
  /// Whether a press is meant for this page. In a game, or in Big Picture
  /// over the page, it is not.
  const inFront = () => document.hasFocus() && !store.get().bigPicture;
  /// Only writes what is new, so a screen reader hears a change once.
  const write = (el: HTMLElement, words: string) => {
    if (el.textContent !== words) el.textContent = words;
  };

  const draw = () => {
    const waiting =
      plugged.length === 1 ? t("{pad} is plugged in", { pad: nameOf(plugged[0]) }) : t("Waiting for a button");
    write(cards[0].pad, seats[0] ? nameOf(seats[0]) : waiting);
    if (cards[1]) write(cards[1].pad, seats[1] ? nameOf(seats[1]) : t("Waiting for a second controller"));
    cards.forEach(({ cap }, at) => {
      if (!seats[at] || isKeyboard(seats[at])) cap.classList.add("gone");
    });

    const pads = seats.filter((pad) => pad && !isKeyboard(pad)).length;
    let words = "";
    if (failed) words = failed;
    else if (!full() && !inFront()) words = t("Omoio listens only while its window is in front. Click it, then press a button.");
    else if (pads === 2) words = TWO_PLAYERS;
    // A pad plugged in later never takes a place from the keyboard by itself.
    else if (seats[0] && isKeyboard(seats[0])) words = PAD_LATER;
    else if (pads === 1) words = t("Have the controller plugged in or switched on before you press Play.");
    // The pads that light up here don't press this page's buttons.
    if (pads > 0 && !seats.some((pad) => pad && isKeyboard(pad))) words += ` ${t("Use the mouse to go on.")}`;
    if (tookLayout) words = `${t("This replaced the keys or buttons you had changed. Start over brings them back.")} ${words}`;
    write(said, words);
    said.classList.toggle("gone", !said.textContent);

    const keyboardIn = seats.some((pad) => pad && isKeyboard(pad));
    const hide = (button: HTMLButtonElement, hidden: boolean) => {
      // The keyboard's focus is kept in the sheet when its button goes.
      if (hidden && button === document.activeElement) button.closest<HTMLElement>(".sheet")?.focus({ preventScroll: true });
      button.classList.toggle("gone", hidden);
    };
    write(useKeys, seats[0] ? t("Keyboard and mouse for player 2") : t("Use keyboard and mouse"));
    hide(useKeys, keyboardIn || full());
    hide(notShowing, !anyone() || full());
    notShowing.setAttribute("aria-expanded", String(asked));
    hide(startOver, !anyone());
    keys.classList.toggle("gone", !keyboardIn);
    if (full() || (anyone() && !asked)) help.classList.add("gone");
  };

  /// Gives `pad` the next free place and keeps that, though the player seems
  /// to have it already: a lone PlayStation pad is only shown as player 1
  /// until then (controllers.rs, `current`). Resolves to the layout as it is then, or null when it couldn't
  /// be kept.
  const seat = async (pad: Pad): Promise<ControllerView | null> => {
    const at = seats.indexOf(null);
    saving = true;
    try {
      const { players } = await controllerView("");
      had ??= players;
      await saveController("", at + 1, pad, players[at].buttons);
      const view = await controllerView("");
      tookLayout = had.some((player) => isChanged(player, view) && !view.players.some((now) => sameLayout(now, player)));
      seats[at] = pad;
      asked = false;
      failed = "";
      return view;
    } catch (err) {
      failed = typeof err === "string" ? err : t("Couldn't save the controller settings.");
      return null;
    } finally {
      saving = false;
      draw();
      changed(anyone());
    }
  };

  useKeys.onclick = async () => {
    if (saving) return;
    useKeys.disabled = true;
    try {
      const [view, layout] = await Promise.all([controllerView(""), keyboardLayout()]);
      const kept = saving || !seats.includes(null) ? null : await seat(view.keyboard.pad);
      const player = kept?.players.find((one) => isKeyboard(one.pad));
      if (kept && player) keys.replaceChildren(...keyRows(kept, player, layout, consoles));
    } catch {
      failed = t("Couldn't save the controller settings.");
      draw();
    } finally {
      useKeys.disabled = false;
    }
  };

  startOver.onclick = async () => {
    if (saving) return;
    saving = true;
    try {
      if (had) await undoControllers(had);
      had = null;
      tookLayout = false;
      asked = false;
      seats = nobody();
      failed = "";
      join.startOver();
      quietSince = Date.now();
    } catch {
      failed = t("Couldn't save the controller settings.");
    } finally {
      saving = false;
      draw();
      changed(anyone());
    }
  };

  notShowing.onclick = () => {
    asked = !asked;
    helpAt = 0;
    draw();
  };

  let quietSince = Date.now();
  let helpAt = 0;
  const showHelp = async () => {
    const [view, steam] = await Promise.all([controllerView(""), steamRunning().catch(() => false)]);
    if (full() || (anyone() && !asked)) return;
    // With someone in and Steam open, their pad may be Steam's for it.
    const unfit = anyone() ? (steam ? "" : cantPlay(view)) : cantPlayAlone(view);
    const quiet = anyone() || Date.now() - quietSince >= QUIET_MS;
    // Such a controller is never heard, so that is said at once.
    if (!quiet && !unfit) return;
    const lines = [
      view.unread > 0
        ? t("Windows has a controller Omoio can't read. Try another controller, or use the keyboard and mouse.")
        : "",
      unfit,
      quiet && !unfit ? JOY_CONS : "",
      // A Switch 2 controller plays only through Steam, so Steam stays.
      quiet && steam && !view.switch_2 ? STEAM : "",
      quiet ? t("If DS4Windows or another controller program is open, close it and try again.") : "",
      quiet ? t("On a cable, try another cable or Bluetooth. On Bluetooth, try a cable.") : "",
      // The Switch 2 line says so already.
      unfit === SWITCH_2 || anyone() ? "" : `${t("You can also play on keyboard and mouse.")} ${PAD_LATER}`,
    ].filter((line) => line);
    help.classList.remove("gone");
    const shown = [...help.querySelectorAll("li")].map((line) => line.textContent);
    if (shown.join("\n") === lines.join("\n")) return;
    help.innerHTML = `<div class="sec-h">${t("If nothing happens")}</div><ul></ul>`;
    help.querySelector("ul")!.append(
      ...lines.map((line) => {
        const item = document.createElement("li");
        item.textContent = line;
        return item;
      })
    );
  };

  let padsAt = 0;
  const look = async () => {
    const now = Date.now();
    if (now - padsAt >= PADS_MS) {
      padsAt = now;
      plugged = await padsToPress();
      draw();
    }
    const heard = await Promise.all(plugged.map(async (pad) => ({ pad, held: await padInput(pad.device) })));
    const answering = heard.flatMap(({ pad, held }) => (held ? [{ device: pad.device, held }] : []));

    // With both places taken a press only lights its card. Seen as unplugged
    // while the page isn't in front, a pad has to let go of what is held then.
    const joining = !saving && !full() ? join.look(inFront() ? answering : [], Date.now()) : null;
    const pad = plugged.find((one) => one.device === joining);
    if (pad && !(await seat(pad))) join.leave(pad.device);

    seats.forEach((pad, at) => {
      const { card, dot, cap } = cards[at];
      const held = answering.find((one) => one.device === pad?.device)?.held;
      const pressed = held?.find(isPress);
      dot.classList.toggle("on", pad !== null && (isKeyboard(pad) || held !== undefined));
      card.classList.toggle("flash", pressed !== undefined);
      if (!pad || !pressed) return;
      const face = capFace(pad.family, pressed);
      if (cap.innerHTML !== face) cap.innerHTML = face;
      cap.classList.remove("gone");
    });

    if (!full() && (asked || !anyone()) && now - helpAt >= HELP_MS) {
      helpAt = now;
      await showHelp();
    }
  };

  let busy = false;
  const timer = window.setInterval(async () => {
    if (!step.isConnected) return window.clearInterval(timer);
    if (busy) return;
    busy = true;
    try {
      await look();
    } catch (err) {
      console.warn("Couldn't look at the controllers:", err);
    } finally {
      busy = false;
    }
  }, LOOK_MS);

  draw();
  return step;
}

function isKeyboard(pad: Pad): boolean {
  return pad.handler === "Keyboard";
}

/// An Xbox-style pad is known only by its slot, "Controller 2", which beside
/// "Player 1" would say two things.
function nameOf(pad: Pad): string {
  return pad.handler === "XInput" ? t("Xbox-style controller") : said(pad.name);
}

/// Whether the player has keys, buttons or a mouse speed of their own.
function isChanged({ pad, buttons, mouse }: PlayerSetup, view: ControllerView): boolean {
  const starts = (place: string) => (isKeyboard(pad) ? view.keyboard.defaults[place] : place);
  return (isKeyboard(pad) && mouse !== 100) || Object.entries(buttons).some(([place, input]) => input !== starts(place));
}

function sameLayout(a: PlayerSetup, b: PlayerSetup): boolean {
  return (
    isKeyboard(a.pad) === isKeyboard(b.pad) &&
    (!isKeyboard(a.pad) || a.mouse === b.mouse) &&
    Object.entries(a.buttons).every(([place, input]) => b.buttons[place] === input)
  );
}

/// The keys to start a game with. The rest are on the Controllers page.
function keyRows(
  view: ControllerView,
  player: PlayerSetup,
  layout: KeyLayout,
  consoles: ReadonlySet<Console>
): HTMLElement[] {
  const { buttons } = player;
  const named = view.consoles.filter((one) => consoles.size === 0 || consoles.has(one.console));
  const row = (words: string | HTMLElement, inputs: string[]) => {
    const line = document.createElement("div");
    line.className = "row";
    const what = document.createElement("span");
    what.className = "row-k";
    what.append(words);
    const caps = document.createElement("span");
    caps.className = "key-inputs";
    caps.append(
      ...inputs.map((name) => {
        const cap = document.createElement("span");
        cap.className = "cap";
        cap.textContent = name;
        return cap;
      })
    );
    line.append(what, caps);
    return line;
  };
  const either = (inputs: string[]) => {
    const line = row("", inputs);
    line.querySelectorAll(".cap + .cap").forEach((cap) => {
      const or = document.createElement("span");
      or.className = "key-or";
      or.textContent = t("or ## between two keys");
      cap.before(or);
    });
    return line;
  };
  const place = (at: string) => {
    const line = either(keyNames(buttons[at] ?? "", layout));
    line.querySelector(".row-k")!.append(consoleWords(named, at));
    return line;
  };

  const rows = [
    row(t("Move"), ["LS Y+", "LS X-", "LS Y-", "LS X+"].flatMap((way) => keyNames(buttons[way] ?? "", layout))),
    ...["South", "West", "North", "East", "Start"].map(place),
  ];
  if (named.some((one) => TOY_CONSOLES.includes(one.console))) {
    const menus = either([t("Insert"), "Tab"]);
    menus.querySelector(".row-k")!.append(t("Portal, base and Toy Pad menus"));
    rows.push(menus);
  }
  const more = document.createElement("div");
  more.className = "sheet-p";
  more.textContent = t("The other keys are in Settings, under Controllers. You can change them there.");
  return [...rows, more];
}

/// The same step from the Controllers page, for later. `ownLayouts` are the
/// games it changes nothing for.
export function openPadStep(closed: () => void, ownLayouts: string[] = []): void {
  const { sheet, close } = openSheet(PAD_STEP, leave, "wide");
  const installed = new Set((store.get().emulators ?? []).filter((one) => one.version).map((one) => one.console));
  function leave(): void {
    close();
    closed();
  }
  sheet.innerHTML = `
    <div class="sheet-h"></div>
    <div class="sheet-p"></div>
    <div class="settings-scroll"></div>
    <div class="sheet-foot">
      <span class="note"></span>
      <div class="sheet-actions"><button class="btn solid">${t("Done")}</button></div>
    </div>
  `;
  sheet.querySelector(".sheet-h")!.textContent = PAD_STEP;
  const kept = ownLayouts.length > 0 ? t("Games with a layout of their own keep it: {games}. To change one, pick it under Layout for.", { games: list(ownLayouts) }) : "";
  sheet.querySelector(".sheet-p")!.textContent = `${padStepLine(installed)} ${kept}`.trim();
  sheet.querySelector(".note")!.textContent = t("Changes take effect the next time a game starts.");
  sheet.querySelector<HTMLButtonElement>(".btn")!.onclick = leave;
  sheet.querySelector(".settings-scroll")!.append(padStep(installed, () => {}));
}
