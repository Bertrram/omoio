import { figurePictures, getFigurePictures, onFigurePictures, stopFigurePictures, type Game } from "../api";
import { store } from "../state";
import { t } from "../language";
import { copyAgreed, forgetCopy, gigabytes, stopKey, wasStopped } from "./pictureChoices";

export { gigabytes, wasStopped };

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

/// Stopped by Omoio itself, for a game that starts.
const paused = new Set<string>();

export function figureRead(titleId: string): FigureRead {
  return reads.get(titleId) ?? IDLE;
}

/// The read nobody waits for (`readAlone`), until it has ended.
let alone: { titleId: string; ended: Promise<void> } | null = null;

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

export function stopFigures(titleId: string): void {
  localStorage.setItem(stopKey(titleId), "yes");
  tellReads();
  if (figureRead(titleId).running) void stopFigurePictures();
}

/// Stops the read nobody waits for, as if it hadn't begun.
export async function giveWay(): Promise<void> {
  if (!alone) return;
  paused.add(alone.titleId);
  void stopFigurePictures();
  await alone.ended;
}

/// Whether a button offers to make the copy.
export function copyOffered({ copy }: FigureRead): boolean {
  return copy !== null && copy.free >= copy.need;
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
export function readFigures(titleId: string, copy = false): Promise<void> {
  return figureRead(titleId).running ? Promise.resolve() : read(titleId, copy, true);
}

/// The same with nobody waiting for it: it gives way to a game that starts
/// (readAlone.ts), and to a read the player asks for. `copy` is for a game
/// whose large copy the player has said yes to.
export async function readAlone(titleId: string, copy = false): Promise<void> {
  // Two that asked at once: the later one asks again.
  if (anyReading()) return;
  alone = { titleId, ended: read(titleId, copy, false) };
  await alone.ended;
  alone = null;
}

async function read(titleId: string, copy: boolean, asked: boolean): Promise<void> {
  localStorage.removeItem(stopKey(titleId));
  const change = (next: Partial<FigureRead>) => {
    reads.set(titleId, { ...IDLE, ...next });
    tellReads();
  };
  change({ running: true, step: copy ? "copy" : "read" });
  if (asked && alone) await giveWay();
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
