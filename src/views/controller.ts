import {
  controllerView,
  forgetController,
  CONSOLE_SHORT,
  getSettings,
  padInput,
  padsConnected,
  padsHeld,
  portalButton,
  saveController,
  setButtonsShownAs,
  setOwnRemote,
  setUpController,
  steamRunning,
  type ControllerView,
  type Game,
  type Pad,
  type PlayerSetup,
} from "../api";
import { icon } from "../components/icons";
import { asksFirst, row, toggle } from "../components/settingRow";
import { capFace, partOf } from "../components/padArt";
import {
  BUTTONS_AS,
  BUTTONS_AS_HELP,
  keyNames,
  keyboardLayout,
  nameOf,
  pressName,
  showButtonsAs,
  type KeyLayout,
} from "../components/padNames";
import { STEAM, TWO_PLAYERS, cantPlayAlone, openPadStep } from "../components/padStep";
import {
  DIRECTION,
  FACE,
  GROUPS,
  KEY_GROUPS,
  MIDDLE,
  SHOULDERS,
  assignInput,
  consoleWords,
  stickPress,
  groupTitle,
  padStage,
  type Callout,
} from "../components/padStage";
import { asksAboutPortal, onPortalChange, portalNow, realPortalRows } from "../components/realPortal";
import { section } from "../components/settingRow";
import { store } from "../state";
import type { View } from "./view";
import { orList, parts, plural, said, t } from "../language";

/// The player whose buttons are on screen, and whether the directions are
/// open. Kept across redraws, so a change does not jump back to player 1.
let shownPlayer = 0;
let directionsOpen = false;
/// What had the keyboard's focus before a change drew the screen again.
let refocus: string | null = null;

/// How long a label waits for a press before giving up.
const LISTEN_MS = 6000;

/// No controller, chosen for a player so no pad is given to them by itself.
/// Kept in the layout as Omoio keeps it (core/pad_layout.rs, `Pad::none`):
/// no device, and a handler of its own.
const NO_PAD: Pad = { device: "", name: "No controller", handler: "None", family: "generic" };

function isNoPad(pad: Pad): boolean {
  return pad.handler === NO_PAD.handler;
}

/// The keyboard and mouse have a handler of their own in the layout
/// (core/pad_layout.rs, `KEYBOARD`).
function isKeyboard(pad: Pad): boolean {
  return pad.handler === "Keyboard";
}

/// Something to say once the screen is drawn again, such as why a change was
/// not saved, as a change draws the whole screen anew.
let told: string | null = null;

/// The mouse moving each way, for the right stick's directions, which can
/// have it back after a key was put there.
const MOUSE_MOVE: Record<string, string> = {
  "RS Y+": "MouseMoveUp",
  "RS Y-": "MouseMoveDown",
  "RS X-": "MouseMoveLeft",
  "RS X+": "MouseMoveRight",
};

/// The mouse's buttons by `MouseEvent.button`, named as core/keys.rs names
/// them.
const MOUSE_BUTTON = ["MouseLeft", "MouseMiddle", "MouseRight", "MouseBack", "MouseForward"];

/// A second press soon after the click that started a wait is that click
/// made double, not an answer. Windows' own double-click time is 500 ms by
/// default.
const DOUBLE_CLICK_MS = 500;

/// A place as the first console with it calls it, for a line about it:
/// "Cross on PS3". The directions and the sticks' presses by their own
/// names, such as "Left stick up".
function placeName(view: ControllerView, place: string): string {
  if (DIRECTION[place]) return nameOf("keyboard", place);
  const named = view.consoles.find((each) => each.buttons[place]);
  return named ? t("{button} on {console}", { button: said(named.buttons[place]), console: named.name }) : place;
}

/// Whether a place does anything on the consoles shown. For one game that is
/// only its own, and the GameCube's pad, for one, has a single shoulder.
function used(view: ControllerView, place: string): boolean {
  return view.consoles.some((each) => each.buttons[place]);
}

/// What a button does, or pressing a stick, which is a button of its own on
/// some consoles, the Wii's 2 among them.
function pressWords(view: ControllerView, place: string): HTMLElement {
  const words = consoleWords(view.consoles, place);
  if (DIRECTION[place] && view.consoles.length > 1) words.prepend(`${DIRECTION[place]} `);
  return words;
}

/// Gives a keyboard player's `place` this one input. Another place that had
/// it loses it, so no key ever does two things by accident, and one left
/// with nothing takes what `place` had, as a pad's buttons swap. The mouse
/// moving only ever turns a stick, so it is not handed on. Returns a place
/// left with nothing even so.
function giveKey(buttons: Record<string, string>, place: string, input: string): string | null {
  const was = (buttons[place] ?? "")
    .split(" ")
    .filter((each) => each && !Object.values(MOUSE_MOVE).includes(each))
    .join(" ");
  let emptied: string | null = null;
  for (const other of Object.keys(buttons)) {
    if (other === place) continue;
    const inputs = buttons[other].split(" ").filter((each) => each);
    if (!inputs.includes(input)) continue;
    buttons[other] = inputs.filter((each) => each !== input).join(" ") || was;
    if (!buttons[other]) emptied = other;
  }
  buttons[place] = input;
  return emptied;
}

/// Keeps the rest of a mouse press that answered a wait from doing anything
/// else: its release, the click after it, and the menu a right click opens,
/// which Windows sends a moment after the release.
function swallowRestOfPress(): void {
  const kinds = ["mouseup", "click", "auxclick", "contextmenu"];
  const done = () => {
    for (const kind of kinds) window.removeEventListener(kind, eat, true);
  };
  function eat(event: Event): void {
    event.preventDefault();
    event.stopPropagation();
    if (event.type === "mouseup") window.setTimeout(done, 250);
  }
  for (const kind of kinds) window.addEventListener(kind, eat, true);
  window.setTimeout(done, LISTEN_MS);
}

/// A wheel turned one notch sends several events. Once the first has
/// answered a wait, the rest don't scroll the screen.
function swallowRestOfWheel(): void {
  const eat = (event: Event) => event.preventDefault();
  window.addEventListener("wheel", eat, { capture: true, passive: false });
  window.setTimeout(() => window.removeEventListener("wheel", eat, true), 300);
}

function subtitleOf(view: ControllerView): string {
  return view.connected.length === 0
    ? view.unread > 0
      ? t("Windows has a controller Omoio can't read. Omoio's log on the Logs page says which")
      : t("Nothing plugged in right now")
    : plural(view.connected.length, "1 controller plugged in", "{n} controllers plugged in");
}

const scopeName = (game: Game) => `${game.title} (${CONSOLE_SHORT[game.console]})`;

/// Those of these games that are among the picker's.
const scopeNames = (ids: string[]) =>
  (store.get().games ?? []).filter((game) => game.set_up && ids.includes(game.title_id)).map(scopeName);

function scopePicker(scope: string): HTMLElement {
  const games = (store.get().games ?? []).filter((game) => game.set_up);
  const label = document.createElement("label");
  label.className = "pad-scope";
  label.append(t("Layout for"));
  const select = document.createElement("select");
  select.className = "select";
  select.add(new Option(t("Every game"), ""));
  for (const game of games) select.add(new Option(scopeName(game), game.title_id));
  select.value = scope;
  select.onchange = () => store.setControllerScope(select.value);
  label.append(select);
  return label;
}

/// Which kind of pad every pad's buttons are named and drawn as.
function shownAsPicker(chosen: string, failed: (words: string) => void): HTMLElement {
  const label = document.createElement("label");
  label.className = "pad-scope";
  label.title = BUTTONS_AS_HELP;
  label.append(t("Buttons shown as"));
  const select = document.createElement("select");
  select.className = "select";
  for (const each of BUTTONS_AS) select.add(new Option(each.label, each.value));
  select.value = chosen;
  select.onchange = async () => {
    try {
      await setButtonsShownAs(select.value);
      store.redraw();
    } catch (err) {
      select.value = chosen;
      failed(typeof err === "string" ? err : t("Couldn't save that setting."));
    }
  };
  label.append(select);
  return label;
}

/// The remote's moves a Wii game asks for, on the buttons that make them
/// (backends/dolphin/controllers.rs, `WII`), which `draw` puts on a keycap
/// as this player has them.
function wiiMoves(draw: (cap: HTMLElement, place: string) => void): HTMLElement {
  const line = document.createElement("p");
  line.className = "pad-moves";
  const key = (place: string) => {
    const el = document.createElement("span");
    el.className = "cap";
    draw(el, place);
    return el;
  };
  line.append(...parts("When the game asks you to move the remote, press {shake} to shake it or {push} to push it forward.", { shake: key("RB"), push: key("RT") }), " ");
  line.append(...parts("For the Wii's Home menu, press {left} and {right} at the same time.", { left: key("LS"), right: key("RS") }));
  return line;
}

/// One player as a tab: their number, their pad, and whether it is in.
function playerTab(view: ControllerView, index: number): HTMLButtonElement {
  const player = view.players[index];
  const tab = document.createElement("button");
  tab.className = index === shownPlayer ? "player-tab on" : "player-tab";
  tab.setAttribute("role", "tab");
  tab.setAttribute("aria-selected", String(index === shownPlayer));
  tab.dataset.key = `player:${index}`;
  tab.innerHTML = `
    <span class="player-num">${index + 1}</span>
    <span class="player-tab-words">
      <span class="player-tab-name">${t("Player {n}", { n: index + 1 })}</span>
      <span class="player-tab-pad"><span class="dot"></span><span class="player-tab-pad-name"></span></span>
    </span>
  `;
  tab.querySelector<HTMLElement>(".player-tab-pad-name")!.textContent = said(player.pad.name);
  tab.querySelector(".dot")!.classList.toggle("on", player.connected);
  tab.onclick = () => {
    shownPlayer = index;
    refocus = tab.dataset.key!;
    store.redraw();
  };
  return tab;
}

/// The player's own Skylanders portal, for one who plays those games, has a
/// portal plugged in or said not to be asked about it.
function portalSection(): HTMLElement {
  const made = section(null, ...realPortalRows());
  const show = () =>
    (made.hidden =
      !store.get().showsSkylanders && asksAboutPortal() && ["not-plugged-in", undefined].includes(portalNow()?.state));
  onPortalChange(made, show);
  show();
  return made;
}

/// A real Wii Remote for each player, for one who has a Wii game. Dolphin
/// connects it through Windows' own Bluetooth
/// (backends/dolphin/controllers.rs, `look_for_remotes`).
function ownRemotesSection(own: boolean[], bluetooth: boolean): HTMLElement {
  const about = row(
    t("Your own Wii Remote"),
    t("Needs Bluetooth on this PC. Switch it on for a player, start a Wii game, then press 1 and 2 on the remote at the same time. Do that each time you play. To point at the screen you also need a sensor bar with its own power. We haven't tried this ourselves yet.")
  );
  if (!bluetooth) about.say(t("Windows had no Bluetooth when this page opened. Switch it on in Windows, or plug in a Bluetooth adapter."));
  const players = own.map((on, index) => {
    const player = row(t("Player {n}", { n: index + 1 }));
    const words = (next: boolean) =>
      next ? t("Uses a real Wii Remote in Wii games. Their other controller does nothing there.") : "";
    player.say(words(on));
    player.right.append(
      toggle(on, async (next) => {
        try {
          await setOwnRemote(index + 1, next);
          player.say(words(next));
        } catch (err) {
          player.say(typeof err === "string" ? err : t("Couldn't save the controller settings."));
          throw err;
        }
      })
    );
    return player.row;
  });
  return section(null, about.row, ...players);
}

const PADS_EVERY_MS = 1000;
/// What a new drawing of the page would cut short. An older WebView2 can't
/// say that a list is open, only that it has the keyboard.
const IN_USE = `.listening, [data-waits], .pad-choose, ${CSS.supports("selector(select:open)") ? "select:open" : "select:focus"}`;

/// Draws the page again when a pad is plugged in or pulled out while it is
/// up, whoever has it. Not while it waits for a press or a list is open,
/// which would go with it.
function followPads(content: HTMLElement, view: ControllerView): void {
  const names = (pads: Pad[]) => pads.map((pad) => pad.device).sort().join("\n");
  const drawn = names(view.connected);
  const timer = window.setInterval(async () => {
    if (!content.isConnected) return window.clearInterval(timer);
    if (content.querySelector(IN_USE)) return;
    const now = await padsConnected().catch(() => null);
    if (now === null || names(now) === drawn || !content.isConnected) return;
    window.clearInterval(timer);
    store.redraw();
  }, PADS_EVERY_MS);
}

/// Puts the keyboard's focus back where it was before a change drew the
/// screen again.
function restoreFocus(content: HTMLElement): void {
  if (!refocus) return;
  const again = refocus;
  refocus = null;
  requestAnimationFrame(() => content.querySelector<HTMLElement>(`[data-key="${again}"]`)?.focus());
}

/// A keyboard-and-mouse player: every place in a list with the keys and
/// mouse inputs on it, each changed by picking it and then pressing a key
/// or a mouse button, and how fast the mouse turns a stick. `said` is a line
/// left from before the screen was drawn again.
function keyboardBoard(
  view: ControllerView,
  scope: string,
  player: PlayerSetup,
  layout: KeyLayout,
  head: HTMLElement,
  content: HTMLElement,
  said: string | null
): { parts: HTMLElement[]; how: HTMLElement } {
  const number = shownPlayer + 1;
  const buttons: Record<string, string> = { ...player.buttons };

  // Says what a wait for a key wants, and why a key was refused, to screen
  // readers as well.
  const live = document.createElement("div");
  live.className = "note plain key-live";
  live.setAttribute("aria-live", "polite");
  live.textContent = said ?? "";

  const save = async (next: Record<string, string>, mouse = player.mouse) => {
    try {
      await saveController(scope, number, player.pad, next, mouse);
    } catch (err) {
      told = typeof err === "string" ? err : t("Couldn't save the controller settings.");
    }
    store.redraw();
  };

  // Only once a key differs from the layout the keyboard starts with, so it
  // is there exactly when it would do something. No keys saved is that
  // layout (core/pad_layout.rs, `Player::with_buttons`).
  if (view.inputs.some((place) => (buttons[place] ?? "") !== (view.keyboard.defaults[place] ?? ""))) {
    const undo = document.createElement("button");
    undo.className = "small-btn";
    undo.dataset.key = "reset-keys";
    undo.textContent = t("Reset keys");
    undo.onclick = () => {
      refocus = `player:${shownPlayer}`;
      void save({});
    };
    head.append(undo);
  }

  const [slowest, fastest] = view.keyboard.mouse_range;
  const speed = document.createElement("label");
  speed.className = "key-speed";
  const range = document.createElement("input");
  range.className = "slider";
  range.type = "range";
  range.min = String(slowest);
  range.max = String(fastest);
  range.step = "10";
  range.value = String(player.mouse);
  range.dataset.key = "mouse-speed";
  const percent = document.createElement("span");
  percent.className = "key-speed-value";
  percent.textContent = t("{mouse}%", { mouse: player.mouse });
  range.oninput = () => (percent.textContent = t("{percent}%", { percent: range.value }));
  range.onchange = () => {
    refocus = "mouse-speed";
    void save(buttons, Number(range.value));
  };
  speed.append(t("Mouse speed"), range, percent);

  const rows = new Map<string, { el: HTMLButtonElement; inputs: HTMLElement }>();
  let listening: { place: string; since: number; timer: number } | null = null;

  const paint = () => {
    for (const [place, row] of rows) {
      const waiting = listening?.place === place;
      row.el.classList.toggle("listening", waiting);
      row.inputs.replaceChildren();
      if (waiting) {
        const asking = document.createElement("span");
        asking.className = "pad-asking";
        asking.textContent = t("Press a key or click");
        row.inputs.append(asking);
        continue;
      }
      const names = keyNames(buttons[place] ?? "", layout);
      if (names.length === 0) {
        const nothing = document.createElement("span");
        nothing.className = "key-or";
        nothing.textContent = t("Nothing");
        row.inputs.append(nothing);
      }
      names.forEach((name, at) => {
        if (at > 0) {
          const or = document.createElement("span");
          or.className = "key-or";
          or.textContent = t("or ## between two keys");
          row.inputs.append(or);
        }
        const cap = document.createElement("span");
        cap.className = "cap";
        cap.textContent = name;
        row.inputs.append(cap);
      });
    }
  };

  // While a place waits, the next key pressed anywhere, or the next mouse
  // button or wheel turn on this screen, is its answer. The press or click
  // that picked the place is over by then, as a button is picked once it is
  // let go, and a key held down repeating is not a new press.
  const stop = () => {
    if (!listening) return;
    window.clearTimeout(listening.timer);
    listening = null;
    window.removeEventListener("keydown", onKey, true);
    window.removeEventListener("mousedown", onMouse, true);
    window.removeEventListener("wheel", onWheel, true);
    paint();
  };
  const giveUpLater = () =>
    window.setTimeout(() => {
      stop();
      live.textContent = "";
    }, LISTEN_MS);

  const take = (input: string) => {
    const place = listening!.place;
    stop();
    live.textContent = "";
    if (buttons[place] === input) return;
    refocus = `key:${place}`;
    const next = { ...buttons };
    const emptied = giveKey(next, place, input);
    if (emptied && used(view, emptied)) told = t("{name} has nothing on it now. Pick it to give it a key.", { name: placeName(view, emptied) });
    void save(next);
  };

  function onKey(event: KeyboardEvent): void {
    if (!listening) return;
    if (!content.isConnected) return stop();
    // Tab, Space and Backspace would otherwise move the focus, press the
    // button or scroll while the key is meant for the game.
    event.preventDefault();
    event.stopPropagation();
    if (event.repeat) return;
    if (event.code === "Escape") {
      stop();
      live.textContent = "";
      return;
    }
    const refused = view.keyboard.refused.find(([code]) => code === event.code);
    if (refused || !view.keyboard.keys.includes(event.code)) {
      live.textContent = refused ? refused[1] : t("That key belongs to Windows or the emulators, so it can't be a button.");
      window.clearTimeout(listening.timer);
      listening.timer = giveUpLater();
      return;
    }
    take(event.code);
  }

  function onMouse(event: MouseEvent): void {
    if (!listening) return;
    if (!content.isConnected) return stop();
    // A click elsewhere, such as on the rail, does what it was meant to
    // and stops the wait.
    if (!(event.target instanceof Node) || !content.contains(event.target)) {
      stop();
      live.textContent = "";
      return;
    }
    event.preventDefault();
    event.stopPropagation();
    swallowRestOfPress();
    if (event.detail > 1 && Date.now() - listening.since < DOUBLE_CLICK_MS) return;
    const input = MOUSE_BUTTON[event.button];
    if (input) take(input);
  }

  function onWheel(event: WheelEvent): void {
    if (!listening) return;
    if (!content.isConnected) return stop();
    if (!(event.target instanceof Node) || !content.contains(event.target) || event.deltaY === 0) return;
    event.preventDefault();
    swallowRestOfWheel();
    take(event.deltaY < 0 ? "WheelUp" : "WheelDown");
  }

  const listen = (place: string) => {
    stop();
    listening = { place, since: Date.now(), timer: giveUpLater() };
    window.addEventListener("keydown", onKey, true);
    window.addEventListener("mousedown", onMouse, true);
    window.addEventListener("wheel", onWheel, { capture: true, passive: false });
    live.textContent = t("Press a key or click. Escape stops.");
    paint();
  };

  const row = (place: string, words: HTMLElement): HTMLElement => {
    const line = document.createElement("div");
    line.className = "key-row";
    const el = document.createElement("button");
    el.className = "key-place";
    el.dataset.key = `key:${place}`;
    const inputs = document.createElement("span");
    inputs.className = "key-inputs";
    el.append(words, inputs);
    el.onclick = () => listen(place);
    rows.set(place, { el, inputs });
    line.append(el);
    const move = MOUSE_MOVE[place];
    if (move && !(buttons[place] ?? "").split(" ").includes(move)) {
      const mouse = document.createElement("button");
      mouse.className = "link-btn key-mouse";
      mouse.dataset.key = `mouse:${place}`;
      mouse.textContent = t("Use the mouse");
      mouse.onclick = () => {
        const next = { ...buttons };
        giveKey(next, place, move);
        refocus = `key:${place}`;
        void save(next);
      };
      line.append(mouse);
    }
    return line;
  };

  const groups = document.createElement("div");
  groups.className = "key-groups";
  for (const group of KEY_GROUPS) {
    const box = document.createElement("div");
    box.className = "key-group";
    const heading = document.createElement("div");
    heading.className = "sec-h";
    heading.textContent = groupTitle(view.consoles, group);
    box.append(heading);
    for (const place of group.places.filter((each) => used(view, each))) {
      // Within a direction group the direction alone says enough, and a
      // stick's press says what it is on each console, as on a pad's list.
      const pressed = place === "LS" || place === "RS";
      let words: HTMLElement;
      if (DIRECTION[place] && !pressed) {
        words = document.createElement("span");
        words.className = "pad-words";
        words.textContent = DIRECTION[place];
      } else {
        words = pressWords(view, place);
      }
      box.append(row(place, words));
    }
    groups.append(box);
  }
  paint();

  // Players look for Start by name, and the list says it by what it is on
  // each console.
  const startKeys = keyNames(buttons.Start ?? "", layout);
  const how = document.createElement("div");
  how.className = "note plain";
  how.textContent =
    [
      startKeys.length > 0 ? t("Start is {keys}.", { keys: orList(startKeys) }) : "",
      t("The mouse aims on PS3, Wii and Wii U. On Wii U, what it turns can be changed in a game's settings. Insert or Tab opens the portal menu, and changes take effect the next time a game starts."),
      TWO_PLAYERS,
    ].join(" ").trim();

  return { parts: [speed, live, groups], how };
}

/// What to do about a pad whose buttons may come out as others. How an 8BitDo
/// gets to XInput is 8BitDo's own word: the Ultimate 2C Wireless manual
/// (Windows: mode switch to 2.4G with the adapter, or a cable; Bluetooth is for
/// Android), support.8bitdo.com, read 26 December 2026. Other models each have
/// their own way, a switch or buttons held as it turns on.
function doubtText(pad: { name: string; eight_bit_do: boolean }): string {
  return pad.eight_bit_do
    ? t("Your 8BitDo controller isn't in XInput mode. Its buttons can come out wrong here, and Wii U, Wii and GameCube games can't use it. For an Ultimate 2C Wireless, 8BitDo's manual says to set the switch on the back to 2.4G and use the USB adapter, or to use a cable. For another model, look for X-input in its manual.")
    : t("Omoio doesn't know {name}, so its buttons can come out wrong or not at all. If it has an XInput or Xbox mode, switch it to that and connect it again.", { name: pad.name });
}

/// Whether the button that opens a toy's menu reaches Omoio, asked for by
/// pressing it. Windows' Game Bar and Steam both use the home button, and
/// neither says so. What it found goes in `said`.
function menuButtonCheck(said: HTMLElement, switch2: boolean): HTMLButtonElement {
  const check = document.createElement("button");
  check.className = "small-btn";
  check.textContent = t("Check the menu button");
  check.onclick = async () => {
    check.disabled = true;
    check.dataset.waits = "";
    try {
      const wanted = await portalButton();
      said.textContent = t("Press {button} on the controller now.", { button: pressName(wanted) });
      const down = new Set(await padsHeld());
      const until = Date.now() + LISTEN_MS;
      let pressed: string | undefined;
      while (!pressed && Date.now() < until && check.isConnected) {
        await new Promise((resolve) => setTimeout(resolve, 60));
        const now = await padsHeld();
        pressed = now.find((input) => !down.has(input) && !/^(LS|RS) [XY][+-]$/.test(input));
        for (const input of [...down]) if (!now.includes(input)) down.delete(input);
      }
      if (pressed === wanted) {
        said.textContent = t("Omoio sees it. It opens the menu while you play.");
      } else if (pressed) {
        said.textContent = t("Omoio saw {pressed}, but the menu opens with {wanted}. Change that on the game's page.", { pressed: pressName(pressed), wanted: pressName(wanted) });
      } else {
        const steam = !switch2 && (await steamRunning().catch(() => false));
        said.textContent = [
          t("Omoio saw nothing."),
          steam ? STEAM : t("If Windows' Game Bar opened, switch off its controller button in Windows Settings, under Gaming, Xbox Game Bar."),
          t("Insert or Tab on the keyboard opens the menu too."),
        ].join(" ");
      }
    } catch {
      said.textContent = t("Couldn't check the button. Try again.");
    } finally {
      check.disabled = false;
      delete check.dataset.waits;
    }
  };
  return check;
}

export async function renderController(): Promise<View> {
  const scope = store.get().controllerScope ?? "";
  const [view, settings] = await Promise.all([controllerView(scope), getSettings()]);
  showButtonsAs(settings.buttons_shown_as);
  // With one game chosen, a button says only what it does there.
  const game = (store.get().games ?? []).find((each) => each.title_id === scope);
  if (game) view.consoles = view.consoles.filter((each) => each.console === game.console);
  const shown = (content: HTMLElement): View => {
    content.append(portalSection());
    const wii = game ? game.console === "wii" : (store.get().games ?? []).some((each) => each.console === "wii");
    if (view.own_remotes && (wii || view.own_remotes.includes(true))) content.append(ownRemotesSection(view.own_remotes, view.bluetooth));
    followPads(content, view);
    return { title: game ? t("Controls for {title}", { title: game.title }) : t("Controllers"), subtitle: subtitleOf(view), content };
  };
  if (shownPlayer >= view.players.length) shownPlayer = 0;
  const content = document.createElement("div");
  content.className = "controller";

  const note = document.createElement("div");
  note.className = "note plain";
  const line = told;
  told = null;

  // What to choose on the left and what to do on the right, the same whether
  // or not there is anything to say under them.
  const head = document.createElement("div");
  head.className = "pad-top";
  const status = document.createElement("div");
  status.className = "pad-status";
  status.textContent = view.made_in
    ? t("This game uses a controller setup made in {emulator}, not these players. Changing a button here gives it a layout of Omoio's.", { emulator: view.made_in })
    : !view.saved
      ? t("Nothing saved yet. Pressing Play sets up these four players.")
      : scope && !view.own
        ? t("This game uses the layout for every game. Changing a button gives it its own.")
        : "";

  const choices = document.createElement("div");
  choices.className = "row-actions";
  const change = async (job: () => Promise<void>, failed: string) => {
    try {
      await job();
    } catch (err) {
      note.textContent = typeof err === "string" ? err : failed;
      throw err;
    }
    store.redraw();
  };
  choices.append(shownAsPicker(settings.buttons_shown_as ?? "", (words) => (note.textContent = words)), scopePicker(scope));
  if (scope && view.own) {
    const back = document.createElement("button");
    back.className = "link-btn";
    back.textContent = t("Use the layout for every game");
    asksFirst(back, t("Delete this game's layout?"), t("Deleting…"), () =>
      change(() => forgetController(scope), t("Couldn't delete this game's layout."))
    );
    status.append(t("This game has a layout of its own."), " ", back);
  }
  const actions = document.createElement("div");
  actions.className = "row-actions";
  const reset = document.createElement("button");
  reset.className = "small-btn";
  // What Omoio says about a setup made in the emulator names this button.
  const replaces = view.saved || view.made_in !== null;
  reset.textContent = replaces ? t("Reset all players") : t("Save these players");
  const setUp = () => change(() => setUpController(scope), t("Couldn't set up the controllers."));
  // Saving the players shown takes nothing away.
  if (replaces) asksFirst(reset, t("Replace all four players?"), t("Resetting…"), setUp);
  else reset.onclick = () => void setUp().catch(() => {});
  actions.append(reset);
  // The step changes the layout for every game, so it is offered with that.
  if (!scope) {
    const press = document.createElement("button");
    press.className = "small-btn";
    press.dataset.key = "pad-step";
    press.textContent = t("Set up by pressing a button");
    press.onclick = () =>
      openPadStep(() => {
        refocus = press.dataset.key!;
        store.redraw();
      }, scopeNames(view.own_layouts));
    actions.append(press);
  }
  const checked = document.createElement("div");
  checked.className = "pad-status";
  checked.setAttribute("role", "status");
  if ((store.get().games ?? []).some((game) => game.toy_menu)) actions.append(menuButtonCheck(checked, view.switch_2));
  head.append(choices, actions);
  // The library still has the game's page open when this was opened from it.
  if (game && store.get().selected === scope) {
    const back = document.createElement("button");
    back.className = "back";
    back.innerHTML = t("{icon}Back to the game", { icon: icon("arrow-left") });
    back.onclick = () => store.setView("library");
    content.append(back);
  }
  content.append(head, status, checked, note);
  const unfit = cantPlayAlone(view);
  if (unfit) {
    const unsupported = document.createElement("div");
    unsupported.className = "note plain";
    unsupported.textContent = unfit;
    content.append(unsupported);
  }
  for (const text of new Set(view.in_doubt.map(doubtText))) {
    const doubt = document.createElement("div");
    doubt.className = "note plain";
    doubt.textContent = text;
    content.append(doubt);
  }
  if (view.dropping) {
    const loose = document.createElement("div");
    loose.className = "note plain";
    loose.textContent = t("Windows has lost a controller several times since Omoio opened. Try another cable or another USB port, and charge it if it is wireless. If it goes when you press the button for the portal menu, choose another button on the game's page.");
    content.append(loose);
  }
  const steam = document.createElement("div");
  steam.className = "note plain";
  content.append(steam);
  // Steam and Omoio get along on most PCs, so this asks rather than warns. A
  // Switch 2 controller plays only through Steam, so it is never told to go.
  const trouble =
    view.connected.length === 0
      ? t("Plugged in a controller that isn't shown?")
      : t("Does a button do nothing, or only work sometimes?");
  void steamRunning().then(
    (open) => (steam.textContent = open && !view.switch_2 ? `${trouble} ${STEAM}` : ""),
    () => {}
  );

  const tabs = document.createElement("div");
  tabs.className = "player-tabs";
  tabs.setAttribute("role", "tablist");
  tabs.setAttribute("aria-label", t("Players"));
  view.players.forEach((_, index) => tabs.appendChild(playerTab(view, index)));
  content.appendChild(tabs);

  // The chosen player: their pad drawn with what each button does around
  // it, and the pad they have.
  const player = view.players[shownPlayer];
  const pad = player.pad;
  const none = isNoPad(pad);
  const family = pad.family;
  const buttons: Record<string, string> = { ...player.buttons };

  const board = document.createElement("div");
  board.className = "pad-board";
  const boardHead = document.createElement("div");
  boardHead.className = "pad-board-head";
  const boardTitle = document.createElement("div");
  boardTitle.className = "pad-board-title";
  boardTitle.textContent = t("Player {n}", { n: shownPlayer + 1 });
  const picker = document.createElement("select");
  picker.className = "select";
  picker.setAttribute("aria-label", t("Pad for player {n}", { n: shownPlayer + 1 }));
  for (const option of view.pads) {
    if (isNoPad(option) || isKeyboard(option)) continue;
    const isIn = view.connected.some((c) => c.device === option.device);
    picker.add(new Option(isIn ? t("{name} (plugged in)", { name: said(option.name) }) : said(option.name), option.device));
  }
  picker.add(new Option(said(view.keyboard.pad.name), view.keyboard.pad.device));
  picker.add(new Option(said(NO_PAD.name), NO_PAD.device));
  picker.value = none ? NO_PAD.device : pad.device;
  picker.onchange = async () => {
    const chosen =
      picker.value === NO_PAD.device
        ? NO_PAD
        : picker.value === view.keyboard.pad.device
          ? view.keyboard.pad
          : view.pads.find((p) => p.device === picker.value);
    if (!chosen) return;
    // Between the keyboard and a pad, the buttons go with the device
    // (core/pad_layout.rs, `give`).
    try {
      await saveController(scope, shownPlayer + 1, chosen, player.buttons);
    } catch (err) {
      told = typeof err === "string" ? err : t("Couldn't save the controller settings.");
    }
    store.redraw();
  };
  const state = document.createElement("span");
  state.className = "pad-board-state";
  state.innerHTML = `<span class="dot${player.connected ? " on" : ""}"></span>`;
  state.append(none ? t("No controller") : player.connected ? t("Plugged in") : t("Waiting for this pad"));
  boardHead.append(boardTitle, picker, state);

  const how = document.createElement("div");
  how.className = "note plain";
  how.textContent =
    `${t("One layout works in every emulator. A pad plugged in that no player has takes the place of the first player whose pad is missing when you press Play. A player set to No controller keeps none. A virtual joystick such as vJoy only plays once you pick it. Changes take effect the next time a game starts.")} ${TWO_PLAYERS}`;

  if (isKeyboard(pad)) {
    const layout = await keyboardLayout();
    const { parts, how } = keyboardBoard(view, scope, player, layout, boardHead, content, line);
    board.append(boardHead);
    if (game?.console === "wii") {
      board.append(
        wiiMoves((cap, place) => (cap.textContent = keyNames(player.buttons[place] ?? "", layout).join(" or ") || t("Nothing")))
      );
    }
    board.append(...parts);
    content.append(board, how);
    restoreFocus(content);
    return shown(content);
  }
  note.textContent = line ?? "";

  // A player with no controller has no buttons to show or test, and the
  // layout they had is kept for when they get a pad again.
  if (none) {
    const empty = document.createElement("div");
    empty.className = "note plain";
    empty.textContent = t("Player {n} has no controller, so games see no one there. Pick a pad above to give them one.", { n: shownPlayer + 1 });
    board.append(boardHead, empty);
    content.append(board, how);
    return shown(content);
  }

  const save = async () => {
    try {
      await saveController(scope, shownPlayer + 1, pad, buttons);
    } catch (err) {
      told = typeof err === "string" ? err : t("Couldn't save the controller settings.");
    }
    store.redraw();
  };

  const assign = (place: string, input: string) => assignInput(buttons, place, input);

  // Only once this player's buttons differ from the pad's own, so it is
  // there exactly when it would do something.
  if (Object.entries(buttons).some(([place, input]) => place !== input)) {
    const undo = document.createElement("button");
    undo.className = "small-btn";
    undo.dataset.key = "reset-buttons";
    undo.textContent = t("Reset buttons");
    undo.onclick = () => {
      for (const place of Object.keys(buttons)) buttons[place] = place;
      refocus = `player:${shownPlayer}`;
      void save();
    };
    boardHead.append(undo);
  }

  // Everything that can be given a button, by place: the labels around the
  // drawing and the rows of directions.
  const targets = new Map<string, { el: HTMLButtonElement; key: HTMLElement; words: HTMLElement }>();
  let listening: { place: string; until: number } | null = null;

  const paint = () => {
    for (const [place, target] of targets) {
      const waiting = listening?.place === place;
      target.el.classList.toggle("listening", waiting);
      target.key.innerHTML = waiting ? "…" : capFace(family, buttons[place]);
      target.words.classList.toggle("gone", waiting);
      target.el.querySelector(".pad-asking")?.remove();
      if (waiting) {
        const asking = document.createElement("span");
        asking.className = "pad-asking";
        asking.textContent = t("Press a button");
        target.words.after(asking);
      }
    }
  };
  const stopListening = () => {
    listening = null;
    paint();
  };

  /// Without the pad to press, a label opens a list of every input instead.
  const choose = (place: string, target: { el: HTMLButtonElement; key: HTMLElement }) => {
    const select = document.createElement("select");
    select.className = "select pad-choose";
    select.setAttribute("aria-label", t("Button"));
    for (const input of view.inputs) select.add(new Option(nameOf(family, input), input));
    select.value = buttons[place];
    select.onchange = () => {
      assign(place, select.value);
      refocus = target.el.dataset.key ?? null;
      void save();
    };
    select.onblur = () => {
      if (select.isConnected) select.replaceWith(target.key);
    };
    select.onclick = (event) => event.stopPropagation();
    target.key.replaceWith(select);
    select.focus();
    // Opens the list at once where the browser allows it; where it doesn't,
    // the focused list opens on the next click or key.
    try {
      select.showPicker();
    } catch {
      return;
    }
  };

  const target = (place: string, className: string, words: HTMLElement): HTMLButtonElement => {
    const el = document.createElement("button");
    el.className = className;
    el.dataset.key = `place:${place}`;
    el.dataset.part = partOf(buttons[place]);
    const key = document.createElement("span");
    key.className = "cap";
    el.append(key, words);
    const entry = { el, key, words };
    targets.set(place, entry);
    el.onclick = () => {
      if (!player.connected) return choose(place, entry);
      listening = listening?.place === place ? null : { place, until: Date.now() + LISTEN_MS };
      paint();
    };
    el.onkeydown = (event) => {
      if (event.key === "Escape" && listening?.place === place) stopListening();
    };
    return el;
  };

  const dirs = document.createElement("div");
  dirs.className = directionsOpen ? "pad-dirs" : "pad-dirs gone";
  const openDirections = (group: string) => {
    directionsOpen = true;
    dirs.classList.remove("gone");
    dirsToggle.setAttribute("aria-expanded", "true");
    const first = dirs.querySelector<HTMLElement>(`[data-group="${group}"] button`);
    first?.scrollIntoView({ block: "nearest" });
    first?.focus({ preventScroll: true });
  };

  const callouts: Callout[] = SHOULDERS.filter(([place]) => used(view, place)).map(([place, side]) => ({
    key: place,
    at: partOf(buttons[place]),
    side,
    rows: [target(place, "pad-place", consoleWords(view.consoles, place))],
  }));
  callouts.push(
    { key: "face", at: "Face", side: "right", rows: FACE.filter((place) => used(view, place)).map((place) => target(place, "pad-place", consoleWords(view.consoles, place))) },
    { key: "middle", at: "Middle", side: "below", rows: MIDDLE.filter((place) => used(view, place)).map((place) => target(place, "pad-place", consoleWords(view.consoles, place))) }
  );
  for (const group of GROUPS) {
    const el = document.createElement("button");
    el.className = "pad-group";
    el.dataset.key = `group:${group.key}`;
    el.dataset.part = group.key;
    el.innerHTML = `<span class="cap">${capFace(family, group.key === "Dpad" ? "Dpad" : buttons[group.key])}</span>`;
    const words = document.createElement("span");
    words.className = "pad-words";
    words.innerHTML = `<span class="pad-word"></span><span class="pad-console">${t("Directions")}</span>`;
    words.querySelector(".pad-word")!.textContent = groupTitle(view.consoles, group);
    // A stick's press sits behind this label, where nobody looked for it.
    if (used(view, group.key)) {
      words.append(stickPress(view.consoles, group.key));
    }
    el.append(words);
    el.onclick = () => openDirections(group.key);
    callouts.push({ key: group.key, at: group.key, side: group.side, rows: [el] });
  }
  const { stage, press } = padStage(family, callouts);

  const foot = document.createElement("div");
  foot.className = "pad-board-foot";
  const test = document.createElement("span");
  test.textContent = player.connected
    ? t("Press anything on {name} and it lights up. Pick a label to give it another button.", { name: said(pad.name) })
    : t("Switch on {name} to test it and press new buttons. Until then, labels choose from a list.", { name: said(pad.name) });
  const dirsToggle = document.createElement("button");
  dirsToggle.className = "link-btn";
  dirsToggle.textContent = t("D-pad and stick directions");
  dirsToggle.setAttribute("aria-expanded", String(directionsOpen));
  dirsToggle.onclick = () => {
    directionsOpen = !directionsOpen;
    dirs.classList.toggle("gone", !directionsOpen);
    dirsToggle.setAttribute("aria-expanded", String(directionsOpen));
  };
  foot.append(test, dirsToggle);

  for (const group of GROUPS) {
    const box = document.createElement("div");
    box.className = "pad-dir-group";
    box.dataset.group = group.key;
    const heading = document.createElement("div");
    heading.className = "sec-h";
    heading.textContent = groupTitle(view.consoles, group);
    box.append(heading);
    for (const place of group.places.filter((each) => used(view, each))) {
      // A stick's press is a button of its own on some consoles, the Wii's 2
      // among them, so it says what it is on each.
      const pressed = place === "LS" || place === "RS";
      const words = pressed ? pressWords(view, place) : document.createElement("span");
      words.className = "pad-words";
      if (!pressed) words.textContent = DIRECTION[place];
      box.append(target(place, "pad-dir", words));
    }
    dirs.append(box);
  }
  paint();

  board.append(boardHead);
  if (game?.console === "wii") board.append(wiiMoves((cap, place) => (cap.innerHTML = capFace(family, buttons[place]))));
  board.append(stage, foot, dirs);
  content.appendChild(board);

  content.appendChild(how);
  restoreFocus(content);

  // While this screen is up, the pad is read several times a second: what is
  // held lights on the drawing and on its label, and a label waiting for a
  // press takes the first button that goes down. A pad switched on or off
  // draws the screen again. It all stops once the screen is replaced. A pad
  // that is not there is asked about less often.
  let held = new Set<string>();
  let busy = false;
  const timer = window.setInterval(async () => {
    if (!content.isConnected) {
      window.clearInterval(timer);
      return;
    }
    if (busy) return;
    busy = true;
    try {
      const answer = await padInput(pad.device);
      if ((answer !== null) !== player.connected) {
        window.clearInterval(timer);
        store.redraw();
        return;
      }
      if (answer === null) return;
      const now = new Set(answer);
      press(now);
      for (const [place, entry] of targets) entry.el.classList.toggle("flash", now.has(buttons[place]));
      if (listening) {
        const pressed = [...now].find((input) => !held.has(input));
        if (pressed) {
          const place = listening.place;
          listening = null;
          assign(place, pressed);
          refocus = targets.get(place)?.el.dataset.key ?? null;
          void save();
        } else if (Date.now() > listening.until) {
          stopListening();
        }
      }
      held = now;
    } finally {
      busy = false;
    }
  }, player.connected ? 60 : 500);

  return shown(content);
}

