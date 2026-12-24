import { pendingUpdates, refreshCompatibility, type PendingUpdate } from "../api";
import { button, factRow, section } from "../components/settingRow";
import { store } from "../state";
import { emptyState, type View } from "./view";

function updateRow(update: PendingUpdate): HTMLElement {
  const { row: line, right } = factRow(update.title, `${update.title_id} · ${update.installed} to ${update.newest}`);
  // Installing happens on the game's own page, where its saves and settings
  // are, rather than in a second place that does the same thing differently.
  right.append(
    button("Open the game", () => {
      store.setView("library");
      store.setSelected(update.title_id);
    })
  );
  return line;
}

export async function renderUpdates(): Promise<View> {
  const [haveList, waiting] = await pendingUpdates();

  if (!haveList) {
    const content = emptyState(
      "Nothing checked yet",
      "Omoio checks your games against the list RPCS3 publishes. Get it once and this works offline."
    );
    const get = document.createElement("button");
    get.className = "small-btn";
    get.textContent = "Get the list";
    get.onclick = async () => {
      get.disabled = true;
      get.textContent = "Getting…";
      try {
        await refreshCompatibility();
        // The page is the one on screen already, unless it was left meanwhile.
        if (get.isConnected) store.redraw();
      } catch {
        get.textContent = "Couldn't get it";
        get.disabled = false;
      }
    };
    content.appendChild(get);
    return { title: "Game updates", subtitle: "No list yet", content };
  }

  if (waiting.length === 0) {
    return {
      title: "Game updates",
      subtitle: "Nothing waiting",
      content: emptyState(
        "Everything is up to date",
        "None of your games has a newer version published."
      ),
    };
  }

  const content = document.createElement("div");
  content.className = "hw";
  content.append(section(null, ...waiting.map(updateRow)));

  return {
    title: "Game updates",
    subtitle: waiting.length === 1 ? "1 game" : `${waiting.length} games`,
    content,
  };
}
