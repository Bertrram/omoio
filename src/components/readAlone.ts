import { mayReadByItself } from "../api";
import { beforeStart, startWaits } from "../starts";
import { store } from "../state";
import { anyReading, giveWay } from "./figureRead";

/// When a game's pictures may be read with nobody waiting for them (`readAlone`
/// in figureRead.ts). Such a read gives way as soon as a game is started, and
/// is begun again after it.

/// Whether one can begin now, with nothing it would be in the way of.
export async function mayReadNow(): Promise<boolean> {
  return !anyReading() && !startWaits() && (await mayReadByItself().catch(() => false)) && !startWaits();
}

beforeStart(() => void giveWay());
store.subscribe(({ playing }) => {
  if (playing) void giveWay();
});
