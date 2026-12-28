import { openUrl } from "@tauri-apps/plugin-opener";
import { playingGame, whatsNewDue, whatsNewSeen } from "../api";
import { said, t } from "../language";
import { startWaits } from "../starts";
import { store } from "../state";
import { icon } from "./icons";
import { openSheet } from "./sheet";
import { linux } from "../system";
import news from "../whats-new.json";

/// What the running version of Omoio brought. The words ship with it, so
/// someone who downloaded it by hand reads them too.
// Nothing to someone on Linux: a line about Windows, and the faster Cemu,
// which is built for Windows alone.
const forThisSystem = (lines: string[]) => (linux ? lines.filter((line) => !/Windows|faster Cemu/.test(line)) : lines).map(said);

export const WHATS_NEW = { title: t("New in Omoio {version}", { version: news.version }), lines: forThisSystem(news.lines) };

/// The version before, for someone who went past it.
export const NEW_BEFORE = { title: t("New in {version}", { version: news.earlier.version }), lines: forThisSystem(news.earlier.lines) };

const RELEASES = "https://github.com/Bertrram/omoio/releases";

export function openReleases(): void {
  void openUrl(RELEASES);
}

export function openWhatsNew(): void {
  const { sheet, close: takeAway } = openSheet(WHATS_NEW.title, () => close(), "wide");
  sheet.innerHTML = `
    <div class="sheet-h"></div>
    <div class="settings-scroll">
      <ul class="news"></ul>
      <details class="more"><summary>${icon("chevron-right")}<span></span></summary><ul class="news"></ul></details>
    </div>
    <div class="sheet-actions">
      <button class="btn ghost" id="whats-new-all">${t("All releases")}</button>
      <button class="btn solid" id="whats-new-done">${t("Done")}</button>
    </div>
  `;
  sheet.querySelector(".sheet-h")!.textContent = WHATS_NEW.title;
  sheet.querySelector(".more span")!.textContent = NEW_BEFORE.title;
  const lists = sheet.querySelectorAll(".news");
  [WHATS_NEW, NEW_BEFORE].forEach(({ lines }, at) =>
    lists[at].append(
      ...lines.map((words) => {
        const line = document.createElement("li");
        line.textContent = words;
        return line;
      })
    )
  );

  const close = () => {
    void whatsNewSeen().catch((err) => console.warn("Couldn't keep that the news was read:", err));
    takeAway();
  };
  sheet.querySelector<HTMLButtonElement>("#whats-new-all")!.onclick = openReleases;
  const done = sheet.querySelector<HTMLButtonElement>("#whats-new-done")!;
  done.onclick = close;
  done.focus();
}

/// Shown once after an update. With a game running or starting, or another
/// sheet up, it waits for the next time Omoio opens. `say` tells it over Big
/// Picture, where it is one line.
export async function showWhatsNewOnce(say: (words: string) => void): Promise<void> {
  if (!(await whatsNewDue().catch(() => false))) return;
  if (startWaits() || store.get().playing || (await playingGame().catch(() => null)) || document.querySelector(".scrim")) return;
  if (!store.get().bigPicture) return openWhatsNew();
  say(t("Omoio is updated. See what's new under Settings, System."));
  await whatsNewSeen().catch((err) => console.warn("Couldn't keep that the news was told:", err));
}
