import { mayReadByItself } from "../api";
import { beforeStart, startWaits } from "../starts";
import { store } from "../state";
import { anyReading, pauseFigures, readFigures } from "./figureRead";

/// Reads of a game's pictures that nobody waits for. One gives way as soon as
/// a game is started, and is begun again after it.

let own: string | null = null;

/// Whether one can begin now, with nothing it would be in the way of.
export async function mayReadNow(): Promise<boolean> {
  return !anyReading() && !startWaits() && (await mayReadByItself().catch(() => false)) && !startWaits();
}

/// `copy` is for a game whose large copy the player has said yes to.
export async function readAlone(titleId: string, copy = false): Promise<void> {
  // Two that asked at once: the later one asks again.
  if (anyReading()) return;
  own = titleId;
  await readFigures(titleId, copy);
  own = null;
}

const giveWay = () => {
  if (own) pauseFigures(own);
};
beforeStart(giveWay);
store.subscribe(({ playing }) => {
  if (playing) giveWay();
});
