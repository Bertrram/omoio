import { figurePictures, getFigurePictures, onFigurePictures, stopFigurePictures, type FigurePictures, type Game, type Toy } from "../api";
import { store } from "../state";
import { t } from "../language";

/// How far reading a game's figure pictures has come, or how the last read
/// ended. Kept here rather than with a button, since a read goes on while
/// pages come and go, and two pages offer the same one.
export interface FigureRead {
  running: boolean;
  step: "copy" | "read";
  percent: number;
  /// What a large temporary copy would take, in bytes, when the pictures can't be
  /// read without one.
  copy: { need: number; free: number } | null;
  said: string;
  /// How many were read, once a read has ended well.
  got: number | null;
}

const IDLE: FigureRead = { running: false, step: "read", percent: 0, copy: null, said: "", got: null };
const reads = new Map<string, FigureRead>();
const listeners = new Set<() => void>();
const readers = new Set<() => void>();

/// The player pressed Stop, which outlives Omoio: that game's pictures aren't
/// read again without being asked for.
const stopKey = (titleId: string) => `pictures-stopped-${titleId}`;
/// Stopped by Omoio itself, for a game that starts.
const paused = new Set<string>();

export function figureRead(titleId: string): FigureRead {
  return reads.get(titleId) ?? IDLE;
}

/// Whether this game has been read, or tried, since Omoio started.
export function wasTried(titleId: string): boolean {
  return reads.has(titleId);
}

export function anyReading(): boolean {
  return [...reads.values()].some(({ running }) => running);
}

/// Calls `then` each time a game's pictures have been read.
export function onceRead(then: () => void): void {
  readers.add(then);
}

/// Has every place that follows a read draw it again.
export function tellReads(): void {
  for (const listener of [...listeners]) listener();
}

export function wasStopped(titleId: string): boolean {
  return localStorage.getItem(stopKey(titleId)) !== null;
}

export function stopFigures(titleId: string): void {
  localStorage.setItem(stopKey(titleId), "yes");
  tellReads();
  if (figureRead(titleId).running) void stopFigurePictures();
}

/// Stops a read for now, as if it hadn't begun.
export function pauseFigures(titleId: string): void {
  if (!figureRead(titleId).running) return;
  paused.add(titleId);
  void stopFigurePictures();
}

/// Said yes to a large copy in the menu over the game, which is another
/// window. It is made once the game is closed, or when Omoio opens next.
const copyKey = (titleId: string) => `pictures-copy-${titleId}`;

export function agreeToCopy(titleId: string): void {
  localStorage.setItem(copyKey(titleId), "yes");
  localStorage.removeItem(stopKey(titleId));
}

export function copyAgreed(titleId: string): boolean {
  return localStorage.getItem(copyKey(titleId)) !== null;
}

function forgetCopy(titleId: string): void {
  localStorage.removeItem(copyKey(titleId));
}

/// What to say of a game whose own pictures Omoio can't read, whose menu
/// works all the same. Three players had to be told where they come from
/// (GitHub issue 48, December 2026).
export function unreadableWords(toy: Toy | null): string {
  return toy === "skylanders"
    ? t("Omoio can't read the pictures from this version of the game. The menu takes them from your other Skylanders games in Omoio, and shows Omoio's own drawings where those have none.")
    : t("Omoio can't read the pictures from this game yet. The menu shows Omoio's own drawings.");
}

/// What a game's page says of its pictures while none are there and nothing
/// has been asked for.
export function picturesWords(titleId: string, { by_itself, unreadable }: FigurePictures): string {
  // The reader knows the game, or its page would have no button.
  if (unreadable) return t("Pictures can't be read from an encrypted PS3 disc image. A decrypted image or the game's folder gives them.");
  if (copyAgreed(titleId)) return t("Omoio makes the copy and gets the pictures once no game or emulator is open.");
  return by_itself && !wasStopped(titleId) ? t("Omoio gets them by itself while no game or emulator is open.") : "";
}

/// Whether a button offers to make the copy.
export function copyOffered({ copy }: FigureRead): boolean {
  return copy !== null && copy.free >= copy.need;
}

export function gigabytes(bytes: number): string {
  return t("{ceil} GB", { ceil: Math.ceil(bytes / 2 ** 30) });
}

/// Draws `el` now and at every step of a read, for as long as it is on the
/// page.
export function followRead(el: HTMLElement, draw: () => void): void {
  let seen = false;
  const refresh = () => {
    if (el.isConnected) seen = true;
    else if (seen) return void listeners.delete(refresh);
    draw();
  };
  listeners.add(refresh);
  refresh();
}

/// The pictures are offered before a game's first start, or as the first
/// such game comes in, and not again once answered.
const offered = (titleId: string) => `pictures-offered-${titleId}`;
const OFFERED_AT_IMPORT = offered("first");

/// Whether a game's menu would open without the pictures it could have, which
/// take a large copy first. The others come by themselves
/// (picturesByItself.ts). A game on the player's own portal has no menu.
export async function picturesToOffer(game: Game): Promise<boolean> {
  if (!game.toy_menu || !game.figure_pictures || figureRead(game.title_id).running) return false;
  if (localStorage.getItem(offered(game.title_id))) return false;
  const found = await figurePictures(game.title_id).catch(() => null);
  return found?.copy != null && !copyAgreed(game.title_id);
}

export function picturesAnswered(titleId: string): void {
  localStorage.setItem(offered(titleId), "yes");
}

/// The first of the games that just came in to offer them for.
export async function firstToOffer(games: Game[]): Promise<Game | null> {
  if (localStorage.getItem(OFFERED_AT_IMPORT)) return null;
  for (const game of games) {
    if (game.available && (await picturesToOffer(game))) return game;
  }
  return null;
}

export function answeredAtImport(titleId: string): void {
  localStorage.setItem(OFFERED_AT_IMPORT, "yes");
  picturesAnswered(titleId);
}

/// Reads them with the game's page open, which says how far it has come.
export function readOnPage(titleId: string): void {
  store.setView("library");
  store.setSelected(titleId);
  document.querySelector("#detail-pictures")?.scrollIntoView({ block: "center" });
  void readFigures(titleId);
}

/// `copy` makes the temporary copy a game may need, which can be large and
/// keeps the emulator busy. Only for a press on a button that says so.
export async function readFigures(titleId: string, copy = false): Promise<void> {
  if (figureRead(titleId).running) return;
  localStorage.removeItem(stopKey(titleId));
  const change = (next: Partial<FigureRead>) => {
    reads.set(titleId, { ...IDLE, ...next });
    tellReads();
  };
  change({ running: true, step: copy ? "copy" : "read" });
  const unlisten = onFigurePictures(({ title_id, step, done, of }) => {
    if (title_id !== titleId || of <= 0 || !figureRead(titleId).running) return;
    change({ running: true, step, percent: Math.round((done / of) * 100) });
    // Asked to stop while the reader itself was on its way, before there was
    // anything to stop.
    if (wasStopped(titleId) || paused.has(titleId)) void stopFigurePictures();
  });
  let ended = true;
  try {
    const got = await getFigurePictures(titleId, copy);
    change("pictures" in got ? { got: got.pictures } : { copy: got.copy });
    if ("pictures" in got) for (const reader of readers) reader();
  } catch (err) {
    if (paused.has(titleId)) {
      ended = false;
      reads.delete(titleId);
      tellReads();
    } else change({ said: typeof err === "string" ? err : t("Couldn't read the pictures. Try again.") });
  } finally {
    // One that made way for a game is still to do.
    if (copy && ended) forgetCopy(titleId);
    paused.delete(titleId);
    void unlisten.then((stop) => stop());
  }
}
