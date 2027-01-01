import {
  gameButtons,
  resetGameButton,
  resetGameButtons,
  setGameButton,
  showGameButtons,
  undoGameButtons,
  type ButtonsChanged,
  type ButtonSign,
  type Game,
  type GameAction,
  type GameButtons,
  type GamePictures,
  type UndoButtons,
} from "../api";
import { list, said, t } from "../language";
import { store } from "../state";
import { keyName, keyboardLayout, nameOf, type KeyLayout } from "./padNames";
import { DIRECTION } from "./padStage";

/// What the page on a game's buttons says and does, the same on the desktop
/// (gameButtonsSheet.ts) and in Big Picture (bigpicture/gameButtons.ts).

export const GAME_BUTTONS = t("Buttons in this game");
export const SHOW_MINE = t("Show my buttons in the game");
export const ONLY_HERE = t("Only in this game");
export const FROM_SETTINGS = t("From your controller settings");
export const USE_SETTINGS = t("Use controller settings");
export const BY_STICK = t("Always the stick on a controller");

export const onKeyboard = (now: GameButtons) => now.pad.family === "keyboard";

/// What the game shows, and from when.
export function picturesWords({ why }: GamePictures, player: number): string {
  const words = {
    off: t("The game shows its own buttons. Yours still work."),
    emulator: t("The emulator installed can't show them, so the game shows its own buttons. Yours still work."),
    edition: t("Omoio doesn't know this edition's pictures, so the game shows its own buttons. Yours still work."),
    no_controller: t("Player 1 has no controller, so the game shows its own buttons."),
    portal: t("This game is set to your own portal, so it shows its own buttons. Yours still work."),
    set_there: t("The game shows its own buttons."),
    first_start: t("The first time you play, the game shows its own buttons until yours are ready."),
  };
  const says = why ? words[why] : t("The game shows them from the next time it starts.");
  const shows = why === null || why === "first_start";
  return player > 1 && shows ? `${says} ${t("It has one sign for both players, and shows player 1's buttons.")}` : says;
}

/// When a change counts.
export function whenWords(title: string, running: boolean): string {
  return running
    ? t("Only for {title}. It runs now with the buttons it started with, and a change counts from the next start.", { title })
    : t("Only for {title}. It counts from the next time the game starts.", { title });
}

/// Said when the buttons shown aren't the ones this player would start with:
/// they are for another controller, or the emulator has its own.
export function otherPadWords({ player, pad, plays_with, pictures }: GameButtons): string {
  if (player === 1 && pictures.why === "set_there") {
    return t("Player 1 has a controller profile of their own in the emulator for this game, and that one counts. Take it away there to use these buttons.");
  }
  if (pad.device === plays_with.device) return "";
  const name = said(pad.name);
  return plays_with.handler === "None"
    ? t("Player {n} has no controller now. These count when they play with {name}.", { n: player, name })
    : t("Player {n} plays with {other} now. These count when they play with {name}.", { n: player, other: said(plays_with.name), name });
}

/// Which games show in their own hints and menus what is chosen under
/// Controllers, for the line there. Empty when none does. `scope` is
/// the game whose own layout is open, if one is.
export async function shownInGames(scope = ""): Promise<string> {
  const games = (store.get().games ?? []).filter((game) => game.set_up && game.features.actions && (!scope || game.title_id === scope));
  const found = await Promise.all(games.map((game) => gameButtons(game.title_id, 1, null).catch(() => null)));
  const shows = games.filter((_, at) => found[at] && [null, "first_start"].includes(found[at].pictures.why));
  const words = [];
  if (shows.length > 0) {
    words.push(t("The buttons you choose here are also the ones you see inside {games}.", { games: list(shows.map((game) => game.title)) }));
  }
  if (scope && found[0]?.changed) words.push(t("Some are chosen only for this game, and those count first."));
  return words.join(" ");
}

/// A button as the game will show it. The drawing is Omoio's own.
export function signImage({ svg }: ButtonSign, name: string): HTMLImageElement {
  const image = document.createElement("img");
  image.className = "act-sign";
  image.src = `data:image/svg+xml,${encodeURIComponent(svg)}`;
  image.alt = name;
  image.title = name;
  return image;
}

/// The buttons of one game as they are read and changed. `draw` is called
/// each time there is something new to show.
export class ButtonsOf {
  now: GameButtons | null = null;
  /// Why they couldn't be read or changed.
  failed = "";
  /// What came of the last change, by the action it is said at, and under ""
  /// for all of them.
  told = new Map<string, string>();
  /// Takes the last change back, offered at `undoAt`.
  undo: UndoButtons | null = null;
  undoAt = "";
  private layout: KeyLayout = null;
  private device: string | null = null;
  private asked = 0;

  constructor(
    readonly game: Pick<Game, "title_id" | "title">,
    private readonly draw: () => void
  ) {}

  /// Reads them, for another player or controller when given. That player's
  /// own controller is shown until one is picked.
  async read(number = this.now?.player ?? 1, device = this.device): Promise<void> {
    const mine = ++this.asked;
    try {
      const [now, layout] = await Promise.all([gameButtons(this.game.title_id, number, device), keyboardLayout()]);
      if (mine !== this.asked) return;
      if (number !== this.now?.player || device !== this.device) this.forget();
      Object.assign(this, { now, layout, device, failed: "" });
    } catch (err) {
      if (mine !== this.asked) return;
      this.fails(err, t("Omoio couldn't open your buttons for this game. Try again."));
    }
    this.draw();
  }

  name(input: string): string {
    return onKeyboard(this.now!) ? keyName(input, this.layout) : nameOf(this.now!.pad.family, input);
  }

  /// What is on an action, each sign with its name. A stick or four keys have
  /// one sign between them.
  signs({ at, sign }: GameAction): [ButtonSign, string][] {
    if (at.length > 1) return sign ? [[sign, at.flatMap(({ inputs }) => inputs.slice(0, 1)).map((input) => this.name(input)).join(", ")]] : [];
    return at[0].signs.map((each, n) => [each, this.name(at[0].inputs[n])]);
  }

  /// What stands under an action: what the last change did to it, or where
  /// its button comes from.
  under(action: GameAction): string {
    const told = this.told.get(action.id);
    if (told) return told;
    if (action.fixed) return BY_STICK;
    const from = this.source(action.id);
    // Two can meet on one button when it is changed in the settings later.
    const on = (other: GameAction) => other.at.flatMap(({ inputs }) => inputs);
    const same = this.now!.actions.find((other) => other.id !== action.id && on(other).some((input) => on(action).includes(input)));
    return same ? `${from}. ${t("{action} has the same button.", { action: said(same.name) })}` : from;
  }

  private source(id: string): string {
    return this.now!.actions.find((each) => each.id === id)!.at.some((each) => each.changed) ? ONLY_HERE : FROM_SETTINGS;
  }

  /// Gives an action the button `ask` comes back with, or one for each way of
  /// a stick. `ask` is given what to say meanwhile.
  async change(action: GameAction, ask: (words: string) => Promise<string | null>): Promise<void> {
    let undo: UndoButtons | null = null;
    const swapped = new Map<string, string>();
    this.forget();
    for (const { place } of action.at) {
      const input = await ask(
        action.at.length > 1
          ? t("{direction}: press a key", { direction: DIRECTION[place] })
          : onKeyboard(this.now!) ? t("Press a key or click") : t("Press a button")
      );
      if (!input) break;
      const has = this.now!.actions.find(({ id }) => id === action.id)!.at.find((each) => each.place === place)!.inputs;
      if (has.length === 1 && has[0] === input) continue;
      const done = await this.make((device) => setGameButton(this.game.title_id, this.now!.player, device, place, input));
      if (!done) break;
      undo ??= done.undo;
      for (const moved of done.moved) {
        if (moved.action === null) {
          const buttons = moved.inputs.map((each) => this.name(each)).join(", ");
          swapped.set(action.id, t("The game's {button} button is on {buttons} now.", { button: moved.button, buttons }));
        } else if (moved.action !== action.id) {
          // A button no longer taken goes back to the action it was from.
          const words = this.source(moved.action) === ONLY_HERE ? t("Swapped with {action}.", { action: said(action.name) }) : `${FROM_SETTINGS}.`;
          swapped.set(moved.action, words);
        }
      }
    }
    if (swapped.size) Object.assign(this, { told: swapped, undo, undoAt: [...swapped.keys()][0] });
    this.draw();
  }

  /// Puts one action back on the controller settings.
  async putBack(action: GameAction): Promise<void> {
    this.forget();
    const done = await this.make((device) => resetGameButton(this.game.title_id, this.now!.player, device, action.at[0].place));
    if (done) {
      this.told = new Map([action.id, ...done.moved.flatMap((moved) => moved.action ?? [])].map((id) => [id, `${this.source(id)}.`]));
      Object.assign(this, { undo: done.undo, undoAt: action.id });
    }
    this.draw();
  }

  async putAllBack(): Promise<void> {
    this.forget();
    const done = await this.make((device) => resetGameButtons(this.game.title_id, this.now!.player, device));
    if (done) {
      this.told.set("", t("Every button follows your controller settings."));
      this.undo = done.undo;
    }
    this.draw();
  }

  async takeBack(): Promise<void> {
    const undo = this.undo!;
    this.forget();
    try {
      this.now = await undoGameButtons(this.game.title_id, this.device, undo);
    } catch (err) {
      this.fails(err, t("Couldn't save your buttons for this game."));
    }
    this.draw();
  }

  /// Fails when it can't be kept, so the switch goes back.
  async showMine(on: boolean): Promise<void> {
    try {
      this.now = await showGameButtons(this.game.title_id, this.now!.player, this.device, on);
      this.failed = "";
    } catch (err) {
      this.fails(err, t("Couldn't save your buttons for this game."));
      throw err;
    } finally {
      this.draw();
    }
  }

  private async make(change: (device: string | null) => Promise<ButtonsChanged>): Promise<ButtonsChanged | null> {
    try {
      const done = await change(this.device);
      this.now = done.buttons;
      return done;
    } catch (err) {
      this.fails(err, t("Couldn't save your buttons for this game."));
      return null;
    }
  }

  private fails(err: unknown, otherwise: string): void {
    this.failed = typeof err === "string" ? said(err) : otherwise;
  }

  private forget(): void {
    this.failed = "";
    this.told = new Map();
    this.undo = null;
    this.undoAt = "";
  }
}
