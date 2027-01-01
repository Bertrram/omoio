import { padInput, type Game, type GameAction, type GameButtons } from "../api";
import { said, t } from "../language";
import { node } from "../menu/dom";
import {
  ButtonsOf,
  GAME_BUTTONS,
  SHOW_MINE,
  USE_SETTINGS,
  onKeyboard,
  otherPadWords,
  picturesWords,
  signImage,
  whenWords,
} from "./gameButtons";
import { segmented } from "./place";
import { row, toggle } from "./settingRow";
import { openSheet } from "./sheet";
import { waitForKey, waitForPad } from "./waitForPress";

/// The buttons a player picks for one game's own actions: a row for each,
/// pressed and then answered with the button wanted.
export async function openGameButtons(game: Pick<Game, "title_id" | "title">): Promise<void> {
  const leave = () => {
    stop();
    close();
  };
  const { sheet, close } = openSheet(GAME_BUTTONS, leave, "wide");
  const when = node("div", "sheet-p");
  const who = node("div", "act-who");
  const other = node("div", "sheet-p");
  const list = node("div", "settings-scroll acts");
  const foot = node("div", "sheet-foot");
  const live = node("span", "setting-said");
  live.setAttribute("role", "status");
  const undoAll = linkButton(t("Undo"), "undo-all", () => void buttons.takeBack());
  const actions = node("div", "sheet-actions");
  const reset = node("button", "btn ghost", t("Reset buttons"));
  reset.onclick = () => {
    stop();
    void buttons.putAllBack();
  };
  const done = node("button", "btn", t("Close"));
  done.onclick = leave;
  actions.append(reset, done);
  foot.append(live, undoAll, actions);
  sheet.append(node("div", "sheet-h", GAME_BUTTONS), when, who, other, list, foot);

  /// The action waiting for its button, and what it says meanwhile.
  let waiting: { id: string; words: string } | null = null;
  let stop = () => {};

  const buttons = new ButtonsOf(game, draw);

  function draw(): void {
    const { now } = buttons;
    when.textContent = whenWords(game.title, now?.running ?? false);
    live.textContent = buttons.failed || buttons.told.get("") || "";
    live.classList.toggle("bad", buttons.failed !== "");
    undoAll.classList.toggle("gone", !buttons.undo || buttons.undoAt !== "");
    reset.classList.toggle("gone", !now?.changed);
    if (!now) return;
    who.replaceChildren(...pickers(now));
    other.textContent = otherPadWords(now);
    other.classList.toggle("gone", !other.textContent);
    list.replaceChildren(...now.actions.map(line), pictures(now));
  }

  function pickers(now: GameButtons): HTMLElement[] {
    const made: HTMLElement[] = [];
    if (now.players.length > 1) {
      const players = now.players.map((n): [string, string] => [String(n), t("Player {n}", { n })]);
      made.push(segmented(t("Players"), players, String(now.player), (n) => read(Number(n), null)));
    }
    if (now.devices.length > 1) {
      const pads = now.devices.map((pad): [string, string] => [pad.device, said(pad.name)]);
      made.push(segmented(t("Controller"), pads, now.pad.device, (device) => read(now.player, device)));
    }
    return made;
  }

  function read(number: number, device: string | null): void {
    stop();
    void buttons.read(number, device);
  }

  function line(action: GameAction): HTMLElement {
    const made = node("div", "key-row");
    const pick = node(action.fixed ? "div" : "button", "key-place");
    pick.dataset.key = `act:${action.id}`;
    const words = node("span", "act-words");
    words.append(node("span", "act-name", said(action.name)));
    const changed = action.at.some((each) => each.changed);
    words.append(node("span", buttons.told.has(action.id) ? "act-under told" : "act-under", buttons.under(action)));
    pick.append(words, inputsOf(action));
    pick.classList.toggle("listening", waiting?.id === action.id);
    if (!action.fixed) pick.onclick = () => void change(action);
    made.append(pick);
    if (buttons.undo && buttons.undoAt === action.id) {
      made.append(linkButton(t("Undo"), `undo:${action.id}`, () => {
        pick.focus({ preventScroll: true });
        void buttons.takeBack();
      }));
    } else if (changed) {
      made.append(linkButton(USE_SETTINGS, `back:${action.id}`, () => {
        stop();
        // This button goes, and the keyboard would start over at the top.
        list.querySelector<HTMLElement>(`[data-key="act:${action.id}"]`)?.focus({ preventScroll: true });
        void buttons.putBack(action);
      }));
    }
    return made;
  }

  function inputsOf(action: GameAction): HTMLElement {
    const box = node("span", "key-inputs");
    if (waiting?.id === action.id) {
      box.append(node("span", "pad-asking", waiting.words));
      return box;
    }
    const signs = buttons.signs(action);
    if (signs.length === 0) box.append(node("span", "key-or", t("Nothing")));
    signs.forEach(([sign, name], at) => {
      if (at > 0) box.append(node("span", "key-or", t("or ## between two keys")));
      box.append(signImage(sign, name));
    });
    return box;
  }

  async function change(action: GameAction): Promise<void> {
    stop();
    const pad = buttons.now!.pad;
    if (!onKeyboard(buttons.now!) && (await padInput(pad.device).catch(() => null)) === null) return choose(action);
    await buttons.change(action, (words) => ask(action.id, words));
  }

  function ask(id: string, words: string): Promise<string | null> {
    return new Promise((resolve) => {
      const now = buttons.now!;
      const finish = (input: string | null) => {
        waiting = null;
        stop = () => {};
        resolve(input);
        draw();
      };
      waiting = { id, words };
      draw();
      const over = () => finish(null);
      const took = (input: string) => finish(input);
      let end: () => void;
      if (onKeyboard(now)) {
        live.textContent = t("Press a key or click. Escape stops.");
        // A click beside the sheet is an answer too, rather than closing it.
        end = waitForKey({
          area: sheet.parentElement!,
          keys: now.choices.map(({ input }) => input),
          refused: now.refused,
          took,
          refuses: (why) => (live.textContent = why ? said(why) : t("That key belongs to Windows or the emulators, so it can't be a button.")),
          over,
        });
      } else {
        live.textContent = t("Press a button on {name}. Escape stops.", { name: said(now.pad.name) });
        end = waitForPad({ device: now.pad.device, took, over });
      }
      stop = () => {
        end();
        over();
      };
    });
  }

  /// Without the pad to press, its buttons are in a list.
  function choose(action: GameAction): void {
    const now = buttons.now!;
    const box = list.querySelector<HTMLElement>(`[data-key="act:${action.id}"]`)!;
    const select = document.createElement("select");
    select.className = "select pad-choose";
    select.setAttribute("aria-label", said(action.name));
    for (const { input } of now.choices) select.add(new Option(buttons.name(input), input));
    select.value = action.at[0].inputs[0] ?? "";
    select.onchange = () => void buttons.change(action, async () => select.value);
    select.onblur = draw;
    // Beside the row, as a list inside a button can't be opened.
    box.after(select);
    select.focus();
    try {
      select.showPicker();
    } catch {
      // The list opens on the next press where it can't be opened from here.
    }
  }

  function pictures(now: GameButtons): HTMLElement {
    const made = row(SHOW_MINE, picturesWords(now.pictures, now.player));
    const on = toggle(now.pictures.on, (next) => buttons.showMine(next));
    on.setAttribute("aria-label", SHOW_MINE);
    made.right.append(on);
    return made.row;
  }

  draw();
  await buttons.read();
}

function linkButton(words: string, key: string, run: () => void): HTMLButtonElement {
  const made = node("button", "link-btn", words);
  made.dataset.key = key;
  made.onclick = run;
  return made;
}
