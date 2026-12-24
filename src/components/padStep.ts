import { controllerView, padInput, padsConnected, saveController, steamRunning, type Console, type ControllerView, type Pad } from "../api";
import { store } from "../state";
import { capFace } from "./padArt";
import { PadJoin, isPress } from "./padJoin";
import { keyNames, keyboardLayout, type KeyLayout } from "./padNames";
import { consoleWords } from "./padStage";
import { openSheet } from "./sheet";

export const PAD_STEP = "Press a button on your controller";
export const PAD_STEP_LINE = "It becomes player 1. For two players, press a button on the second controller after that.";

export const TWO_PLAYERS =
  "For two players, have both controllers in before you press Play. In a Skylanders game, player 2 joins once a second figure is on the portal.";
export const STEAM = "Steam is open and can keep a controller to itself. Close Steam, then try again.";
export const SWITCH_2 =
  "Your Switch 2 controller is plugged in, but Omoio doesn't support Switch 2 controllers yet. Use another controller or the keyboard and mouse.";

/// Whether a Switch 2 controller is all there is. Steam can stand an Xbox
/// pad in for one, and that pad plays.
export function onlySwitch2(view: ControllerView): boolean {
  return view.switch_2 && !view.connected.some((pad) => pad.handler === "XInput");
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
/// are named for. `changed` is told whether anyone is in. It listens for as
/// long as it is on the page.
export function padStep(consoles: ReadonlySet<Console>, changed: (anyone: boolean) => void): HTMLElement {
  const step = document.createElement("div");
  step.className = "pad-step";
  step.innerHTML = `
    <div class="pad-seats"></div>
    <div class="sheet-p gone" role="status"></div>
    <div class="row-actions">
      <button class="small-btn">Use keyboard and mouse</button>
      <button class="small-btn gone">Start over</button>
    </div>
    <div class="pad-keys gone"></div>
    <div class="pad-help gone" role="status"></div>
  `;
  const said = step.querySelector<HTMLElement>(".sheet-p")!;
  const [useKeys, startOver] = step.querySelectorAll<HTMLButtonElement>("button");
  const keys = step.querySelector<HTMLElement>(".pad-keys")!;
  const help = step.querySelector<HTMLElement>(".pad-help")!;

  const cards = ["Player 1", "Player 2"].map((name, at) => {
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
  let seats: (Pad | null)[] = [null, null];
  let plugged: Pad[] = [];
  let saving = false;
  let failed = "";

  const isKeyboard = (pad: Pad) => pad.handler === "Keyboard";
  const anyone = () => seats.some((pad) => pad);
  /// Only writes what is new, so a screen reader hears a change once.
  const write = (el: HTMLElement, words: string) => {
    if (el.textContent !== words) el.textContent = words;
  };

  const draw = () => {
    const waiting =
      plugged.length === 1 ? `${plugged[0].name} is plugged in. Press any button on it.` : "Waiting for a button";
    write(cards[0].pad, seats[0]?.name ?? waiting);
    write(cards[1].pad, seats[1]?.name ?? "Waiting for a second controller");
    cards.forEach(({ cap }, at) => {
      if (!seats[at] || isKeyboard(seats[at])) cap.classList.add("gone");
    });

    const pads = seats.filter((pad) => pad && !isKeyboard(pad)).length;
    write(
      said,
      failed || (pads === 2 ? TWO_PLAYERS : pads === 1 ? "Have it plugged in or switched on before you press Play." : "")
    );
    said.classList.toggle("gone", !said.textContent);

    const keyboardIn = seats.some((pad) => pad && isKeyboard(pad));
    const hide = (button: HTMLButtonElement, hidden: boolean) => {
      // The keyboard's focus is kept in the sheet when its button goes.
      if (hidden && button === document.activeElement) button.closest<HTMLElement>(".sheet")?.focus({ preventScroll: true });
      button.classList.toggle("gone", hidden);
    };
    hide(useKeys, keyboardIn || !seats.includes(null));
    hide(startOver, !anyone());
    keys.classList.toggle("gone", !keyboardIn);
    if (anyone()) help.classList.add("gone");
  };

  /// Gives `pad` the next free place, and keeps that unless the player has it
  /// already. Resolves to the layout as it is then, or null when it couldn't
  /// be kept.
  const seat = async (pad: Pad): Promise<ControllerView | null> => {
    const at = seats.indexOf(null);
    saving = true;
    try {
      let view = await controllerView("");
      const player = view.players[at];
      if (!view.saved || player.pad.device !== pad.device) {
        await saveController("", at + 1, pad, player.buttons);
        view = await controllerView("");
      }
      seats[at] = pad;
      failed = "";
      return view;
    } catch (err) {
      failed = typeof err === "string" ? err : "Couldn't save the controller settings.";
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
      if (kept && player) keys.replaceChildren(...keyRows(kept, player.buttons, layout, consoles));
    } catch {
      failed = "Couldn't save the controller settings.";
      draw();
    } finally {
      useKeys.disabled = false;
    }
  };

  startOver.onclick = () => {
    if (saving) return;
    seats = [null, null];
    failed = "";
    join.startOver();
    quietSince = Date.now();
    draw();
    changed(false);
  };

  let quietSince = Date.now();
  let helpAt = 0;
  const showHelp = async () => {
    const [view, steam] = await Promise.all([controllerView(""), steamRunning().catch(() => false)]);
    if (anyone() || Date.now() - quietSince < QUIET_MS) return;
    const switch2 = onlySwitch2(view);
    const lines = [
      view.connected.length === 0 && view.unread > 0
        ? "Windows has a controller Omoio can't read. Omoio's log on the Logs page says which."
        : "",
      switch2 ? SWITCH_2 : "",
      // A Switch 2 controller plays only through Steam, so Steam stays.
      steam && !view.switch_2 ? STEAM : "",
      "If DS4Windows or another controller program is open, close it and try again.",
      "On a cable, try another cable or Bluetooth. On Bluetooth, try a cable.",
      // The Switch 2 line says so already.
      switch2 ? "" : "You can also play on keyboard and mouse, and change to a controller later.",
    ].filter((line) => line);
    help.classList.remove("gone");
    const shown = [...help.querySelectorAll("li")].map((line) => line.textContent);
    if (shown.join("\n") === lines.join("\n")) return;
    help.innerHTML = `<div class="sec-h">If nothing happens</div><ul></ul>`;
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
      plugged = await padsConnected();
      draw();
    }
    const heard = await Promise.all(plugged.map(async (pad) => ({ pad, held: await padInput(pad.device) })));
    const answering = heard.flatMap(({ pad, held }) => (held ? [{ device: pad.device, held }] : []));

    // With both places taken a press only lights its card.
    const joining = !saving && seats.includes(null) ? join.look(answering, Date.now()) : null;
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

    if (!anyone() && now - quietSince >= QUIET_MS && now - helpAt >= HELP_MS) {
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

/// The keys to start a game with. The rest are on the Controllers page.
function keyRows(
  view: ControllerView,
  buttons: Record<string, string>,
  layout: KeyLayout,
  consoles: ReadonlySet<Console>
): HTMLElement[] {
  const named = view.consoles.filter((one) => consoles.has(one.console));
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
      or.textContent = "or";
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
    row("Move", ["LS Y+", "LS X-", "LS Y-", "LS X+"].flatMap((way) => keyNames(buttons[way] ?? "", layout))),
    ...["South", "East", "Start"].map(place),
  ];
  if (TOY_CONSOLES.some((one) => consoles.has(one))) {
    const menus = either(["Insert", "Tab"]);
    menus.querySelector(".row-k")!.append("Portal, base and Toy Pad menus");
    rows.push(menus);
  }
  const more = document.createElement("div");
  more.className = "sheet-p";
  more.textContent = "The other keys are in Settings, under Controllers. You can change them there.";
  return [...rows, more];
}

/// The same step from the Controllers page, for later.
export function openPadStep(closed: () => void): void {
  const { sheet, close } = openSheet(PAD_STEP, leave, "wide");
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
      <div class="sheet-actions"><button class="btn solid">Done</button></div>
    </div>
  `;
  sheet.querySelector(".sheet-h")!.textContent = PAD_STEP;
  sheet.querySelector(".sheet-p")!.textContent = PAD_STEP_LINE;
  sheet.querySelector(".note")!.textContent = "Changes take effect the next time a game starts.";
  sheet.querySelector<HTMLButtonElement>(".btn")!.onclick = leave;
  const installed = (store.get().emulators ?? []).filter((one) => one.version).map((one) => one.console);
  sheet.querySelector(".settings-scroll")!.append(padStep(new Set(installed), () => {}));
}
