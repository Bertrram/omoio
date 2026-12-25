import { icon } from "../components/icons";
import { section } from "../components/settingRow";
import { openPage, RAIL, type Entry } from "../components/sidebar";
import { plural, t } from "../language";
import { store } from "../state";
import { renderEmulators } from "./emulators";
import { logSettings, settingsCards } from "./settings";
import { emptyState, type View } from "./view";

/// The rows of a page that work here just as they do there. A page that isn't
/// made of rows is found by its name and the words people use for it.
async function rowsOf(entry: Entry): Promise<HTMLElement[]> {
  if (entry.view === "logs") return logSettings();
  const cards =
    entry.view === "emulators" ? [(await renderEmulators()).content] : entry.page ? await settingsCards(entry.page) : [];
  return cards.flatMap((card) => [...card.querySelectorAll<HTMLElement>(".setting")]);
}

function pageRow(entry: Entry): HTMLElement {
  const link = document.createElement("button");
  link.className = "d-row";
  link.dataset.words = entry.words;
  link.dataset.page = entry.label;
  link.innerHTML = `
    ${icon(entry.icon)}
    <span class="d-words"><span class="d-row-k"></span><span class="d-row-h"></span></span>
    ${icon("chevron-right")}
  `;
  link.querySelector(".d-row-k")!.textContent = entry.label;
  link.querySelector(".d-row-h")!.textContent = entry.hint;
  link.onclick = () => openPage(entry);
  return link;
}

async function build(): Promise<HTMLElement> {
  const entries = RAIL.flatMap(([, list]) => list);
  const content = document.createElement("div");
  content.className = "hw";
  content.append(section(t("Pages"), ...entries.map(pageRow)));
  const pages = await Promise.all(
    entries.map(async (entry) => ({
      entry,
      // One page that can't be read leaves the others to look through.
      rows: await rowsOf(entry).catch((err: unknown): HTMLElement[] => {
        console.warn(`Couldn't search ${entry.label}:`, err);
        return [];
      }),
    }))
  );
  for (const { entry, rows } of pages) {
    if (rows.length === 0) continue;
    const card = section(entry.label, ...rows);
    card.dataset.page = entry.label;
    const open = document.createElement("button");
    open.className = "set-link";
    open.textContent = entry.label;
    open.title = t("Open {page}", { page: entry.label });
    open.onclick = () => openPage(entry);
    card.querySelector("h2")!.replaceChildren(open);
    content.append(card);
  }
  content.append(emptyState("", t("Try another word, or look under Controllers or Emulators.")));
  return content;
}

/// Kept while the search is on screen, so a row being used stays the same row
/// as the words change around it. `content` comes once it is built, and words
/// typed until then wait for the same one.
let shown: { from: unknown[]; built: Promise<HTMLElement>; content?: HTMLElement } | null = null;

export async function renderSettingsSearch(): Promise<View> {
  const { settingsSearch, emulators, rpcs3Version, firmwareVersion } = store.get();
  const from = [emulators, rpcs3Version, firmwareVersion, store.redraws];
  if (!shown || shown.content?.isConnected === false || from.some((value, at) => value !== shown!.from[at])) {
    shown = { from, built: build() };
  }
  const asked = shown;
  const content = (asked.content = await asked.built);

  const words = settingsSearch.toLowerCase().split(/\s+/).filter(Boolean);
  let found = 0;
  // The card of pages is first on screen and last looked through, since a page
  // whose rows were found has a heading that opens it already.
  const [links, ...cards] = content.querySelectorAll<HTMLElement>(".set");
  const opened = new Set<string | undefined>();
  for (const card of [...cards, links]) {
    let here = 0;
    for (const each of card.querySelectorAll<HTMLElement>(".setting, .d-row")) {
      const written = [...each.querySelectorAll(".setting-k, .setting-hint, .d-row-k, .d-row-h")].map((part) => part.textContent);
      const text = [...written, each.dataset.words].join(" ").toLowerCase();
      each.hidden = !words.every((word) => text.includes(word)) || (card === links && opened.has(each.dataset.page));
      if (!each.hidden && !each.classList.contains("gone")) here++;
    }
    card.hidden = here === 0;
    if (here > 0) opened.add(card.dataset.page);
    found += here;
  }
  const none = content.querySelector<HTMLElement>(".empty")!;
  none.hidden = found > 0;
  none.querySelector(".empty-t")!.textContent = t('No setting matches "{words}"', { words: settingsSearch.trim() });
  return { title: t("Search"), subtitle: found === 0 ? "" : plural(found, "1 found", "{n} found"), content };
}
