import { openUrl } from "@tauri-apps/plugin-opener";
import { playingGame, whatsNewDue, whatsNewSeen } from "../api";
import { startWaits } from "../starts";
import { store } from "../state";
import news from "../whats-new.json";

/// What the running version of Omoio brought. The words ship with it, so
/// someone who downloaded it by hand reads them too.
export const WHATS_NEW = { title: `New in Omoio ${news.version}`, lines: news.lines };

const RELEASES = "https://github.com/Bertrram/omoio/releases";

export function openReleases(): void {
  void openUrl(RELEASES);
}

export function openWhatsNew(): void {
  const scrim = document.createElement("div");
  scrim.className = "scrim";
  scrim.innerHTML = `
    <div class="sheet" role="dialog" aria-modal="true" aria-labelledby="whats-new-h">
      <div class="sheet-h" id="whats-new-h"></div>
      <ul class="news"></ul>
      <div class="sheet-actions">
        <button class="btn ghost" id="whats-new-all">All releases</button>
        <button class="btn solid" id="whats-new-done">Done</button>
      </div>
    </div>
  `;
  scrim.querySelector("#whats-new-h")!.textContent = WHATS_NEW.title;
  scrim.querySelector(".news")!.append(
    ...WHATS_NEW.lines.map((words) => {
      const line = document.createElement("li");
      line.textContent = words;
      return line;
    })
  );

  const close = () => {
    document.removeEventListener("keydown", onKey);
    void whatsNewSeen().catch((err) => console.warn("Couldn't keep that the news was read:", err));
    scrim.classList.remove("on");
    setTimeout(() => scrim.remove(), 200);
  };
  const onKey = (event: KeyboardEvent) => {
    if (event.key === "Escape") close();
  };
  document.addEventListener("keydown", onKey);
  scrim.onclick = (event) => {
    if (event.target === scrim) close();
  };
  scrim.querySelector<HTMLButtonElement>("#whats-new-all")!.onclick = openReleases;
  const done = scrim.querySelector<HTMLButtonElement>("#whats-new-done")!;
  done.onclick = close;
  document.body.append(scrim);
  requestAnimationFrame(() => {
    scrim.classList.add("on");
    done.focus();
  });
}

/// Shown once after an update. With a game running or starting, or another
/// sheet up, it waits for the next time Omoio opens. `say` tells it over Big
/// Picture, where it is one line.
export async function showWhatsNewOnce(say: (words: string) => void): Promise<void> {
  if (!(await whatsNewDue().catch(() => false))) return;
  if (startWaits() || store.get().playing || (await playingGame().catch(() => null)) || document.querySelector(".scrim")) return;
  if (!store.get().bigPicture) return openWhatsNew();
  say("Omoio is updated. See what's new under Settings, System.");
  await whatsNewSeen().catch((err) => console.warn("Couldn't keep that the news was told:", err));
}
