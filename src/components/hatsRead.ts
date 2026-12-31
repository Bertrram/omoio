import { EMULATOR_OF, mayReadByItself, type Game, type SkylanderHats } from "../api";
import { node } from "../menu/dom";
import { store } from "../state";
import { said, t } from "../language";
import { anyReading, copyOffered, figureRead, followRead, gigabytes, pauseFigures, readFigures, stopFigures, tellReads, wasStopped, wasTried, type FigureRead } from "./figureRead";

/// Gets the pictures of the hats, trinkets and Legendary Treasures by itself
/// while the Skylanders page is open, one game at a time, and says on the page
/// how that goes. The same read brings the figures' pictures and the upgrades.

type Source = SkylanderHats["read_from"][number];

/// The read that wasn't asked for.
let own: string | null = null;
/// The player pressed Stop, so nothing else starts by itself either until
/// they ask for one or open Omoio again.
let halted = false;
let busy = false;
let again = false;
/// A game, an emulator or an install is in the way.
let waiting = false;
let later: number | undefined;
const LOOK_AGAIN_MS = 5_000;

const gameOf = ({ title_id: id }: Source): Game | undefined => store.get().games?.find((game) => game.title_id === id);
const here = (source: Source) => gameOf(source)?.available ?? false;
/// Each game is tried once from when Omoio starts, wherever that was asked
/// for. After that it is the player's to ask for.
const dueIn = (sources: Source[]) => sources.find((source) => !halted && here(source) && !wasTried(source.title_id) && !wasStopped(source.title_id));
const onPage = () => {
  const { view, playing, bigPicture } = store.get();
  return view === "skylanders" && !playing && !bigPicture;
};

function setWaiting(now: boolean): void {
  if (waiting === now) return;
  waiting = now;
  tellReads();
}

/// Reads the first of the games `sources` names, and the next should that one
/// not be read. Once one has been, the page looks again and asks anew. A game
/// that needs a copy is only asked how large.
export async function readHatsByItself(sources: () => Source[]): Promise<void> {
  again = true;
  if (busy) return;
  busy = true;
  clearTimeout(later);
  try {
    while (again) {
      again = false;
      for (let next = dueIn(sources()); next && onPage(); next = dueIn(sources())) {
        const free = !anyReading() && (await mayReadByItself().catch(() => false));
        setWaiting(!free);
        if (!free) {
          later = window.setTimeout(() => void readHatsByItself(sources), LOOK_AGAIN_MS);
          return;
        }
        const id = next.title_id;
        // Stop can be pressed, or the page left, during the look.
        if (wasStopped(id) || !onPage()) continue;
        own = id;
        await readFigures(id);
        own = null;
        halted ||= wasStopped(id);
        if (figureRead(id).got !== null) break;
      }
    }
  } finally {
    busy = false;
  }
}

// A read that wasn't asked for gives way to a game, and starts over after it.
store.subscribe(({ playing }) => {
  if (!playing || !own) return;
  pauseFigures(own);
});

/// Being read, or about to be.
const taking = (source: Source) => figureRead(source.title_id).running || (dueIn([source]) !== undefined && !waiting && onPage());

/// Those to tell of: the one being read, or the next to be. Else the first
/// that went wrong or was stopped, and the first that waits for the player's
/// word on a copy, since neither says anything of the other.
function telling(sources: Source[]): Source[] {
  const read = ({ title_id: id }: Source) => figureRead(id);
  const now = sources.find((source) => read(source).running) ?? dueIn(sources);
  if (now) return [now];
  const stopped = (source: Source) => wasStopped(source.title_id);
  const ended = sources.find((source) => read(source).said && !stopped(source)) ?? sources.find(stopped);
  const copy = sources.find((source) => read(source).copy && source !== ended);
  const waits = sources.filter((source) => source === ended || source === copy);
  return waits.length > 0 ? waits : [sources[0]];
}

interface Says {
  title: string;
  text: string;
  button: string | null;
  /// How far it is, while it is under way.
  percent: number | null;
}

function says(source: Source, read: FigureRead): Says {
  const { title: game } = source;
  const notYet = t("The pictures haven't been taken from {game} yet", { game });
  const inLibrary = gameOf(source);
  if (read.running && read.step === "copy") {
    return { title: t("Making a temporary copy of {game}", { game }), text: t("The pictures are taken from it, and then Omoio deletes it."), button: t("Stop"), percent: read.percent };
  }
  if (taking(source)) {
    return {
      title: t("Taking the pictures from {game}", { game }),
      text: t("They show here when it's done. Your Skylanders get their pictures and upgrades from it too."),
      button: t("Stop"),
      percent: read.percent,
    };
  }
  if (!inLibrary?.available) return { title: notYet, text: t("The game isn't where Omoio last found it. Connect its drive, and Omoio takes them then."), button: null, percent: null };
  if (dueIn([source])) return { title: notYet, text: t("Omoio does it once no game or emulator is open and nothing is being installed."), button: null, percent: null };
  if (read.copy) {
    const [need, free] = [gigabytes(read.copy.need), gigabytes(read.copy.free)];
    if (!copyOffered(read)) return { title: notYet, text: t("It takes a temporary copy that needs {need} free for a few minutes, and only {free} is free. Free some room first.", { need, free }), button: t("Try again"), percent: null };
    const text =
      inLibrary.console === "ps3"
        ? t("Do you want them here? Omoio has to make a temporary copy first. It needs {need} for a few minutes, and {free} is free. Omoio deletes it afterwards.", { need, free })
        : t("Do you want them here? {emulator} has to make a temporary copy of the game first, and can't run a game meanwhile. It needs {need} for a few minutes, and {free} is free. Omoio deletes it afterwards.", { emulator: EMULATOR_OF[inLibrary.console], need, free });
    return { title: notYet, text, button: t("Make a copy"), percent: null };
  }
  if (wasStopped(source.title_id)) return { title: notYet, text: t("You stopped it. Do you want them here?"), button: t("Get pictures"), percent: null };
  if (read.said) return { title: t("Couldn't take the pictures from {game}", { game }), text: said(read.said), button: t("Try again"), percent: null };
  return { title: notYet, text: t("Do you want them here?"), button: t("Get pictures"), percent: null };
}

/// Which games give hat pictures, where none in the library has any to give.
/// `locked` is one that would, were its disc image not encrypted.
export function noHatPictures(locked: string | null): HTMLElement {
  const box = node("div", "hats-read alone");
  box.append(
    node("h2", "", locked ? t("Couldn't take the pictures from {game}", { game: locked }) : t("No hat pictures yet")),
    node("p", "", locked ? t("Pictures can't be read from an encrypted PS3 disc image. A decrypted image or the game's folder gives them.") : t("Omoio takes them from your own copy of Imaginators, SuperChargers, SWAP Force or Trap Team on Wii U, SWAP Force, Trap Team or Giants on PS3, or Spyro's Adventure on Wii."))
  );
  return box;
}

/// `alone` stands in the middle in place of the hats while none has a
/// picture. Else it is a line over them.
export function hatsRead(sources: Source[], alone: boolean): HTMLElement {
  const all = node("div", "hats-reads");
  const lines = sources.map((source) => ({ source, ...lineOf(source, sources, alone) }));
  all.append(...lines.map(({ box }) => box));
  followRead(all, () => {
    const at = document.activeElement;
    const told = telling(sources);
    for (const { source, box, draw } of lines) {
      box.classList.toggle("gone", !told.includes(source));
      if (told.includes(source)) draw();
    }
    // The button pressed can have gone with its line.
    if (at instanceof HTMLElement && all.contains(at) && at.closest(".gone")) all.querySelector<HTMLElement>(".hats-read:not(.gone) > button:not(.gone)")?.focus();
  });
  return all;
}

function lineOf(source: Source, sources: Source[], alone: boolean): { box: HTMLElement; draw: () => void } {
  const id = source.title_id;
  const box = node("div", `hats-read${alone ? " alone" : ""}`);
  const words = node("div", "hats-read-words");
  words.setAttribute("role", "status");
  const [title, text] = [node("h2", ""), node("p", "")];
  words.append(title, text);
  const far = node("div", "hats-read-far");
  const bar = node("div", "hats-read-bar");
  const fill = node("span", "");
  bar.append(fill);
  bar.setAttribute("role", "progressbar");
  const percent = node("span", "hats-read-pct");
  far.append(bar, percent);
  const button = node("button", "small-btn");
  button.dataset.key = `hats:read:${id}`;
  box.append(words, far, button);

  // Only what changed is written, or a screen reader says it all at every
  // percent.
  const write = (on: HTMLElement, next: string) => {
    if (on.textContent !== next) on.textContent = next;
  };
  const draw = () => {
    const now = says(source, figureRead(id));
    write(title, now.title);
    write(text, now.text);
    far.classList.toggle("gone", now.percent === null);
    fill.style.width = `${now.percent ?? 0}%`;
    bar.setAttribute("aria-label", now.title);
    bar.setAttribute("aria-valuenow", String(now.percent ?? 0));
    write(percent, t("{percent}%", { percent: now.percent ?? 0 }));
    button.classList.toggle("gone", now.button === null);
    write(button, now.button ?? "");
  };
  button.onclick = async () => {
    halted = taking(source);
    if (halted) return stopFigures(id);
    await readFigures(id, copyOffered(figureRead(id)));
    halted ||= wasStopped(id);
    // Once it has been read the page looks again by itself.
    if (figureRead(id).got === null) void readHatsByItself(() => sources);
  };
  return { box, draw };
}
