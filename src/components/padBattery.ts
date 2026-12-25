import { padBatteries } from "../api";
import { batteriesInBigPicture } from "../bigpicture/bigPicture";
import { store } from "../state";
import { t } from "../language";

const LOOK_EVERY_MS = 60_000;

/// Says once when a pad is low on battery. Nothing is drawn over a game, and
/// on the desktop nothing another notice is saying is taken away, so then the
/// look waits for the next one.
async function look(): Promise<void> {
  const { playing, suspended, bigPicture, notice } = store.get();
  if ((playing && !suspended) || (!bigPicture && notice)) return;
  const { low, news } = await padBatteries();
  const words = news.map((name) => t("{name} is low on battery.", { name })).join(" ");
  if (store.get().bigPicture) batteriesInBigPicture(low, words);
  else if (words) store.setNotice(words);
}

export function watchPadBatteries(): void {
  window.setInterval(() => void look().catch((err) => console.warn("Couldn't read the pads' batteries:", err)), LOOK_EVERY_MS);
}
