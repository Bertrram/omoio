import { listGames } from "./api";
import { startWaits } from "./starts";
import { store } from "./state";

/// When the list is looked at again after the start, in seconds. A USB or
/// network drive can wake after Omoio, as when both start with Windows, and
/// nothing else tells Omoio it came. Then only when the player comes back to
/// Omoio, or a drive that sleeps would be kept awake.
const AFTER_START = [5, 15, 30, 60, 120];
const APART_MS = 5000;

let looking = false;
let lookedAt = -APART_MS;

/// Reads the list again while a game in it is Offline, and shows it only if
/// a game went or came back: every new list draws the pages again.
async function look(): Promise<void> {
  const busy = () => store.get().playing !== null || startWaits();
  const before = store.get().games;
  const away = before?.some((game) => game.set_up && !game.available);
  if (!away || looking || busy() || performance.now() - lookedAt < APART_MS) return;
  looking = true;
  try {
    const games = await listGames();
    // A drive that is gone can take many seconds to say so. A list set
    // meanwhile, as by Find game or an import, is newer than this one.
    if (store.get().games !== before) return;
    const was = new Map(before?.map((game) => [game.title_id, game.available]));
    const changed = games.some((game) => was.has(game.title_id) && was.get(game.title_id) !== game.available);
    if (changed && !busy()) store.setGames(games);
  } catch {
    // The list on screen stays, and the next look asks again.
  } finally {
    looking = false;
    lookedAt = performance.now();
  }
}

export function watchForOffline(): void {
  const onDesktop = () => {
    if (!store.get().bigPicture) void look();
  };
  for (const seconds of AFTER_START) window.setTimeout(onDesktop, seconds * 1000);
  window.addEventListener("focus", onDesktop);
  // Big Picture shows the same list, and is looked at once as it opens.
  let was = store.get().bigPicture;
  store.subscribe(({ bigPicture }) => {
    const opened = bigPicture && !was;
    was = bigPicture;
    if (opened) void look();
  });
}
