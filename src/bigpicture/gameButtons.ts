import { padInput, type Game, type GameAction } from "../api";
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
} from "../components/gameButtons";
import { said, t } from "../language";
import { h, listPage, navButton, row, switchRow, type Kit, type Screen, type Section } from "./kit";

/// The buttons a player picks for one game's own actions, as on the desktop
/// (components/gameButtonsSheet.ts).
export function gameButtonsScreen(kit: Kit, game: Game, section: Section): Screen {
  let asked = false;
  /// The action whose small button was pressed last. That button goes as it
  /// is used, and the highlight then goes to its action.
  let beside = "";
  const buttons = new ButtonsOf(game, () => kit.redraw(screen));

  async function change(action: GameAction): Promise<void> {
    const now = buttons.now!;
    const title = said(action.name);
    const keyboard = onKeyboard(now);
    const isIn = keyboard || (await padInput(now.pad.device).catch(() => null)) !== null;
    await buttons.change(action, (words) => {
      if (keyboard) return kit.recordKey(title, words, now.choices.map(({ input }) => input), now.refused);
      if (isIn) return kit.record(title, t("Press a button on {name}.", { name: said(now.pad.name) }), now.pad.device);
      const choices = now.choices.map(({ input }) => ({ value: input, label: buttons.name(input) }));
      return kit.pick(title, choices, action.at[0].inputs[0] ?? "");
    });
  }

  function line(action: GameAction): HTMLElement {
    const value = h("span", "bp-row-value bp-caps");
    const signs = buttons.signs(action);
    if (signs.length === 0) value.append(t("Nothing"));
    signs.forEach(([sign, name], at) => {
      if (at > 0) value.append(t("or ## between two keys"));
      value.append(signImage(sign, name));
    });
    const changed = action.at.some((each) => each.changed);
    const made = row(`act:${action.id}`, said(action.name), value, action.fixed ? undefined : () => void change(action), buttons.under(action));
    if (!action.fixed) made.dataset.hint = t("Change");
    const both = h("div", "bp-act");
    both.append(made);
    if (buttons.undo && buttons.undoAt === action.id) both.append(small(action, "undo", t("Undo"), () => void buttons.takeBack()));
    else if (changed) both.append(small(action, "back", USE_SETTINGS, () => void buttons.putBack(action)));
    return both;
  }

  function small({ id }: GameAction, what: string, words: string, run: () => void): HTMLElement {
    const press = () => {
      beside = id;
      run();
    };
    const made = navButton("bp-btn", `${what}:${id}`, press, "rows");
    made.textContent = words;
    return made;
  }

  /// Whose buttons are shown, and on what, where there is more than one.
  function pickers(): HTMLElement[] {
    const now = buttons.now!;
    const made: HTMLElement[] = [];
    if (now.players.length > 1) {
      made.push(
        row("act-player", t("Player"), t("Player {n}", { n: now.player }), async () => {
          const choices = now.players.map((n) => ({ value: String(n), label: t("Player {n}", { n }) }));
          const picked = await kit.pick(t("Player"), choices, String(now.player));
          if (picked !== null) await buttons.read(Number(picked), null);
        })
      );
    }
    if (now.devices.length > 1) {
      made.push(
        row(
          "act-pad",
          t("Controller"),
          said(now.pad.name),
          async () => {
            const choices = now.devices.map((pad) => ({ value: pad.device, label: said(pad.name) }));
            const picked = await kit.pick(t("Controller"), choices, now.pad.device);
            if (picked !== null) await buttons.read(now.player, picked);
          },
          otherPadWords(now) || undefined
        )
      );
    }
    return made;
  }

  const screen: Screen = {
    section,
    first: () => (buttons.now ? `act:${beside || buttons.now.actions[0].id}` : "act:none"),
    padsChanged: () => void buttons.read(),
    draw() {
      const { page, list } = listPage(game.title, GAME_BUTTONS);
      list.classList.add("bp-acts");
      const { now, failed } = buttons;
      if (!asked) {
        asked = true;
        void buttons.read();
      }
      if (!now) {
        list.append(failed ? row("act:none", failed, "") : h("div", "bp-quiet", t("Reading…")));
        return page;
      }
      list.append(h("p", "bp-list-note", whenWords(game.title, now.running)));
      if (failed) {
        const why = h("p", "bp-list-note", failed);
        why.setAttribute("role", "alert");
        list.append(why);
      }
      list.append(...pickers(), ...now.actions.map(line));
      list.append(switchRow("act-pictures", SHOW_MINE, now.pictures.on, (on) => buttons.showMine(on), picturesWords(now.pictures, now.player)));
      const all = buttons.told.get("");
      if (all) list.append(row("act-reset", t("Undo"), "", () => void buttons.takeBack(), all));
      else if (now.changed) list.append(row("act-reset", t("Reset buttons"), "", () => void buttons.putAllBack()));
      return page;
    },
  };
  return screen;
}
