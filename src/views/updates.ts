import { pendingUpdates, refreshCompatibility, type PendingUpdate } from "../api";
import { button, factRow, section } from "../components/settingRow";
import { store } from "../state";
import { emptyState, type View } from "./view";
import { plural, t } from "../language";

function updateRow(update: PendingUpdate): HTMLElement {
  const { row: line, right } = factRow(update.title, t("{title_id} · {installed} to {newest}", { title_id: update.title_id, installed: update.installed, newest: update.newest }));
  // Installing happens on the game's own page, where its saves and settings
  // are, rather than in a second place that does the same thing differently.
  right.append(
    button(t("Open the game"), () => {
      store.setView("library");
      store.setSelected(update.title_id);
    })
  );
  return line;
}

/// The page can be left or drawn again while the list is fetched, so what it
/// says of that is kept here.
let getting = false;
let failed = false;

async function getList(): Promise<void> {
  getting = true;
  failed = false;
  redraw();
  try {
    await refreshCompatibility();
  } catch {
    failed = true;
  }
  getting = false;
  redraw();
}

/// Left alone when another page is up, which it tells nothing.
function redraw(): void {
  if (store.get().view === "updates") store.redraw();
}

export async function renderUpdates(): Promise<View> {
  const [haveList, waiting] = await pendingUpdates();

  if (!haveList) {
    const content = emptyState(
      t("Nothing checked yet"),
      t("Omoio checks your games against the list RPCS3 publishes. Get it once and this works offline.")
    );
    const get = document.createElement("button");
    get.className = "small-btn";
    get.textContent = getting ? t("Getting…") : failed ? t("Couldn't get it. Try again") : t("Get the list");
    get.disabled = getting;
    get.onclick = () => void getList();
    content.appendChild(get);
    return { title: t("Game updates"), subtitle: t("No list yet"), content };
  }

  if (waiting.length === 0) {
    return {
      title: t("Game updates"),
      subtitle: t("Nothing waiting"),
      content: emptyState(
        t("Everything is up to date"),
        t("None of your games has a newer version published.")
      ),
    };
  }

  const content = document.createElement("div");
  content.className = "hw";
  content.append(section(null, ...waiting.map(updateRow)));

  return {
    title: t("Game updates"),
    subtitle: plural(waiting.length, "1 game", "{n} games"),
    content,
  };
}
