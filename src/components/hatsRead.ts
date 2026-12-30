import { EMULATOR_OF, mayReadByItself, type Game, type SkylanderHats } from "../api";
import { node } from "../menu/dom";
import { store } from "../state";
import { said, t } from "../language";
import { anyReading, copyOffered, figureRead, followRead, gigabytes, pauseFigures, readFigures, stopFigures, tellReads, wasStopped, type FigureRead } from "./figureRead";

/// Gets the hats' pictures by itself while the Skylanders page is open, one
/// game at a time, and says on the page how that goes. The same read brings
/// the figures' pictures and the upgrades.

type Source = SkylanderHats["read_from"][number];

/// Each game is tried once from when Omoio starts. After that it is the
/// player's to ask for.
const tried = new Set<string>();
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
const dueIn = (sources: Source[]) => sources.find((source) => !halted && here(source) && !tried.has(source.title_id) && !wasStopped(source.title_id));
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
        tried.add(id);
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
  tried.delete(own);
  pauseFigures(own);
});

/// The one of them to tell of: the one being read, then the next to be, then
/// one that waits for the player's word on a copy.
function telling(sources: Source[]): Source {
  const read = ({ title_id: id }: Source) => figureRead(id);
  return sources.find((source) => read(source).running) ?? dueIn(sources) ?? sources.find((source) => read(source).copy) ?? sources[0];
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
  const notYet = t("The hat pictures haven't been taken from {game} yet", { game });
  const inLibrary = gameOf(source);
  const due = dueIn([source]) !== undefined;
  if (read.running && read.step === "copy") {
    return { title: t("Making a temporary copy of {game}", { game }), text: t("The hat pictures are taken from it, and then Omoio deletes it."), button: t("Stop"), percent: read.percent };
  }
  if (read.running || (due && !waiting)) {
    return {
      title: t("Taking the hat pictures from {game}", { game }),
      text: t("They show here when it's done. Your Skylanders get their pictures and upgrades from it too."),
      button: t("Stop"),
      percent: read.percent,
    };
  }
  if (!inLibrary?.available) return { title: notYet, text: t("The game isn't where Omoio last found it. Connect its drive, and Omoio takes them then."), button: null, percent: null };
  if (due) return { title: notYet, text: t("Omoio does it once no game or emulator is open and nothing is being installed."), button: null, percent: null };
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
  if (read.said) return { title: t("Couldn't take the hat pictures from {game}", { game }), text: said(read.said), button: t("Try again"), percent: null };
  return { title: notYet, text: t("Do you want them here?"), button: t("Get pictures"), percent: null };
}

/// Which games give hat pictures, where none in the library has any to give.
export function noHatPictures(): HTMLElement {
  const box = node("div", "hats-read alone");
  box.append(
    node("h2", "", t("No hat pictures yet")),
    node("p", "", t("Omoio takes them from your own copy of Imaginators or Trap Team on Wii U, Trap Team or Giants on PS3, or Spyro's Adventure on Wii."))
  );
  return box;
}

/// `alone` stands in the middle in place of the hats while none has a
/// picture. Else it is a line over them.
export function hatsRead(sources: Source[], alone: boolean): HTMLElement {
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
  button.dataset.key = "hats:read";
  box.append(words, far, button);

  // Only what changed is written, or a screen reader says it all at every
  // percent.
  const write = (on: HTMLElement, next: string) => {
    if (on.textContent !== next) on.textContent = next;
  };
  followRead(box, () => {
    const now = says(telling(sources), figureRead(telling(sources).title_id));
    write(title, now.title);
    write(text, now.text);
    far.classList.toggle("gone", now.percent === null);
    fill.style.width = `${now.percent ?? 0}%`;
    bar.setAttribute("aria-label", now.title);
    bar.setAttribute("aria-valuenow", String(now.percent ?? 0));
    write(percent, t("{percent}%", { percent: now.percent ?? 0 }));
    button.classList.toggle("gone", now.button === null);
    write(button, now.button ?? "");
  });
  button.onclick = () => {
    const { title_id: id } = telling(sources);
    const under = figureRead(id).running || (dueIn([telling(sources)]) !== undefined && !waiting);
    halted = under;
    if (under) stopFigures(id);
    else void readFigures(id);
  };
  return box;
}
