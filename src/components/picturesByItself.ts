import { figurePictures } from "../api";
import { store } from "../state";
import { figureRead, readAlone, wasTried } from "./figureRead";
import { copyAgreed, wasStopped } from "./pictureChoices";
import { mayReadNow } from "./readAlone";

/// Gets the figures' pictures of every game in the library that has none yet,
/// one game at a time, where that takes no large copy, or the player has said
/// yes to one in the menu over the game. Players kept asking how to get them
/// (Discord, December 2026).

/// Not in the first moments after Omoio opens or a game ends.
const FIRST_LOOK_MS = 15_000;
const LOOK_AGAIN_MS = 30_000;

/// Those with nothing to get, so a change to the library doesn't ask of every
/// game again.
const settled = new Set<string>();
/// The player pressed Stop on one, so no other starts until Omoio is opened
/// again.
let halted = false;
let busy = false;
let later: number | undefined;

function lookIn(ms: number): void {
  clearTimeout(later);
  later = window.setTimeout(() => void look(), ms);
}

/// The next game to read, and whether with the copy agreed to.
async function next(): Promise<{ id: string; copy: boolean } | null> {
  for (const { title_id: id, figure_pictures: known, available, set_up: ready } of store.get().games ?? []) {
    if (!known || !available || !ready) {
      // Its drive may come back, or its files.
      settled.delete(id);
      continue;
    }
    if (copyAgreed(id)) return { id, copy: true };
    if (halted || settled.has(id) || wasTried(id) || wasStopped(id)) continue;
    const found = await figurePictures(id).catch(() => null);
    if (found?.by_itself) return { id, copy: false };
    settled.add(id);
  }
  return null;
}

async function look(): Promise<void> {
  // Once the game ends it looks again.
  if (busy || store.get().playing) return;
  busy = true;
  try {
    // Asked before a game's files are looked at, and again after it, since a
    // slow drive takes its time.
    while (await mayReadNow()) {
      const one = await next();
      if (!one) return;
      if (!(await mayReadNow())) break;
      const { id, copy } = one;
      await readAlone(id, copy);
      // Made way for a game, so it is still to do.
      if (!wasTried(id)) break;
      if (wasStopped(id)) halted = true;
      if (figureRead(id).got === null) settled.add(id);
    }
    lookIn(LOOK_AGAIN_MS);
  } finally {
    busy = false;
  }
}

/// `soon` is how long after Omoio opens, or a game ends, the first look is.
export function getPicturesByThemselves(soon = FIRST_LOOK_MS): void {
  let games: unknown;
  let playing = false;
  store.subscribe((now) => {
    const ended = playing && !now.playing;
    if (!ended && now.games === games) return void (playing = Boolean(now.playing));
    games = now.games;
    playing = Boolean(now.playing);
    if (!playing) lookIn(soon);
  });
}
