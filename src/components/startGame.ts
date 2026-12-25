import { getFirmwareVersion, launchGame, launchWarning, type Game } from "../api";
import { picturesAnswered, picturesToOffer, readOnPage } from "./figureRead";
import { firmwareActions } from "./firmware";
import { icon } from "./icons";
import { noticeStarting } from "./playingBar";
import { closeToyGuide, openToyGuide, toyGuideDue } from "./toyGuide";
import { whileStarting } from "../starts";
import { store } from "../state";
import { said, t } from "../language";

/// What goes inside every Play button.
export const PLAY = `${icon("play")}<span>${t("Play")}</span>`;

/// The game being started, which can take a while with an emulator to set up,
/// and every Play button there is. A page drawn again or left meanwhile has
/// another button for the same game.
let starting: string | null = null;
let plays: WeakRef<HTMLButtonElement>[] = [];

function showStarting(play: HTMLButtonElement): void {
  // One game at a time, so the others wait too.
  play.disabled = starting !== null || play.dataset.ready !== "true";
  play.querySelector("span")!.textContent = starting === play.dataset.starts ? t("Starting…") : (play.dataset.words ?? t("Play"));
}

function setStarting(titleId: string | null): void {
  starting = titleId;
  plays = plays.filter((each) => each.deref());
  for (const each of plays) showStarting(each.deref()!);
}

/// Changes what `play` says while it waits to be pressed.
export function saysOn(play: HTMLButtonElement, words: string): void {
  play.dataset.words = words;
  showStarting(play);
}

/// Makes `play` start a game, with everything that can come before it: how to
/// play without the toys, the figures' pictures, a warning when part of the
/// game is gone or nobody can answer it, the firmware a PS3 game needs, and what went wrong. All of
/// it but the first is said in `note`. The library and a game's page both
/// start games through here. With `askedAbove` the page asks for the firmware
/// already, so the note does only once a start has failed. `other` starts the
/// game another way once the questions are answered, with its own words on
/// the button. Returns what a press on `play` does.
export function startsWith(
  play: HTMLButtonElement,
  note: HTMLElement,
  game: Game,
  askedAbove = false,
  other?: { words: string; launch: () => Promise<void> },
): () => Promise<void> {
  if (other) play.dataset.words = other.words;
  play.dataset.starts = game.title_id;
  play.dataset.ready = String(game.available);
  plays.push(new WeakRef(play));
  showStarting(play);

  // A PS3 game won't start without the firmware, so that is said before Play
  // is pressed, with the way to add it right here. Only once RPCS3 is there,
  // since it is what unpacks the file, and only once the version has been
  // read: undefined means not known yet, not missing.
  let askedForFirmware = false;
  const askForFirmware = () => {
    if (askedForFirmware) return;
    askedForFirmware = true;
    note.textContent = t("Add PS3 firmware first, then you can play. It's free from Sony. Omoio installs it from your Downloads folder, and opens Sony's page if it isn't there yet.");
    note.after(firmwareActions());
  };
  const { rpcs3Version, firmwareVersion } = store.get();
  if (!askedAbove && game.console === "ps3" && game.set_up && game.available && rpcs3Version && firmwareVersion === null) {
    askForFirmware();
  }

  const start = async () => {
    setStarting(game.title_id);
    note.textContent = "";
    try {
      await (other ? other.launch() : launchGame(game.title_id));
      store.setSelected(null);
      void noticeStarting();
    } catch (err) {
      // Stop was pressed on the game before it, which stops this one too.
      if (err === "cancelled") return;
      const why = typeof err === "string" ? err : t("Couldn't start this game.");
      note.textContent = why;
      if (!note.isConnected) store.setNotice(why);
      // The firmware can go missing or be removed outside Omoio, which leaves
      // the version read at startup behind. Asking again after a failed start
      // still shows the way to add it.
      if (game.console === "ps3" && store.get().rpcs3Version && (await getFirmwareVersion()) === null) {
        askForFirmware();
        if (store.get().firmwareVersion !== null) store.setFirmwareVersion(null);
      }
    } finally {
      setStarting(null);
    }
  };

  // A choice in the note, which the next start asks for again unless
  // answered.
  const choice = (words: string, run: () => void) => {
    const button = document.createElement("button");
    button.className = "link-btn";
    button.dataset.startWaits = "";
    button.textContent = words;
    button.onclick = run;
    return button;
  };

  const playNow = async () => {
    play.disabled = true;
    // A game with part of it gone, or that nobody can answer, says so first
    // and starts only if asked to.
    const warning = await launchWarning(game.title_id).catch(() => null);
    if (!warning) return start();
    note.replaceChildren(said(warning.text), " ", choice(t("Start anyway"), () => void whileStarting(start)));
    showStarting(play);
  };

  // Players missed the row on the game's page, so a game whose menu would
  // open without the pictures says so at its first Play, once.
  const offerPictures = async (): Promise<boolean> => {
    if (!(await picturesToOffer(game))) return false;
    // Only once answered: a second press on Play asks again.
    const answered = () => picturesAnswered(game.title_id);
    note.replaceChildren(
      t("Get the figures' pictures first? Omoio reads them from your copy of the game. Without them the menu shows Omoio's own drawings."),
      " ",
      choice(t("Get pictures"), () => {
        answered();
        note.textContent = "";
        readOnPage(game.title_id);
      }),
      " ",
      choice(t("Start without them"), () => {
        answered();
        void whileStarting(playNow);
      })
    );
    return true;
  };

  const press = async () => {
    if (play.disabled) return;
    play.disabled = true;
    closeToyGuide();
    const toy = game.toy ?? "skylanders";
    if (game.toy_menu && (await toyGuideDue(toy))) {
      showStarting(play);
      return openToyGuide(toy, () => void pressed());
    }
    if (!(await offerPictures())) return playNow();
    showStarting(play);
  };
  const pressed = () => whileStarting(press);
  play.onclick = () => void pressed();
  return pressed;
}
