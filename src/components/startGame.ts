import { getFirmwareVersion, launchGame, launchWarning, type Game } from "../api";
import { firmwareActions } from "./firmware";
import { icon } from "./icons";
import { store } from "../state";

/// What goes inside every Play button.
export const PLAY = `${icon("play")}<span>Play</span>`;

/// The game being started, which can take a while with an emulator to set up,
/// and every Play button there is. A page drawn again or left meanwhile has
/// another button for the same game.
let starting: string | null = null;
let plays: WeakRef<HTMLButtonElement>[] = [];

function showStarting(play: HTMLButtonElement): void {
  // One game at a time, so the others wait too.
  play.disabled = starting !== null || play.dataset.ready !== "true";
  play.querySelector("span")!.textContent = starting === play.dataset.starts ? "Starting…" : "Play";
}

function setStarting(titleId: string | null): void {
  starting = titleId;
  plays = plays.filter((each) => each.deref());
  for (const each of plays) showStarting(each.deref()!);
}

/// Makes `play` start a game, with everything that can come before it: a
/// warning when nobody can answer the game, the firmware a PS3 game needs,
/// and what went wrong. All of it is said in `note`. The library and a game's
/// page both start games through here. With `askedAbove` the page asks for the
/// firmware already, so the note does only once a start has failed.
export function startsWith(play: HTMLButtonElement, note: HTMLElement, game: Game, askedAbove = false): void {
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
    note.textContent = "Add PS3 firmware first, then you can play. Sony publishes it free: download the file, then choose it here.";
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
      await launchGame(game.title_id);
      store.setSelected(null);
    } catch (err) {
      const why = typeof err === "string" ? err : "Couldn't start this game.";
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

  play.onclick = async () => {
    play.disabled = true;
    // A game nobody can answer says so first, and starts only if asked to.
    const warning = await launchWarning(game.title_id).catch(() => null);
    if (!warning) return start();
    note.textContent = warning;
    const anyway = document.createElement("button");
    anyway.className = "link-btn";
    anyway.textContent = "Start anyway";
    anyway.onclick = () => void start();
    note.append(" ", anyway);
    play.disabled = false;
  };
}
