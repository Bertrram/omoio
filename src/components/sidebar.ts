import { icon, type IconName } from "./icons";
import { store, type SettingsPage, type ViewId } from "../state";

interface Entry {
  view: ViewId;
  /// Which page, for the ones views/settings.ts draws.
  page?: SettingsPage;
  label: string;
  icon: IconName;
}

const RAIL: [string, Entry[]][] = [
  [
    "Setup",
    [
      { view: "settings", page: "general", label: "General", icon: "person" },
      { view: "controller", label: "Controllers", icon: "pad" },
      { view: "emulators", label: "Emulators", icon: "layers" },
      { view: "settings", page: "toys", label: "Toys and figures", icon: "portal" },
      { view: "settings", page: "covers", label: "Covers", icon: "pictures" },
    ],
  ],
  [
    "Games",
    [
      { view: "updates", label: "Game updates", icon: "version" },
      { view: "homebrew", label: "Homebrew", icon: "down" },
      { view: "settings", page: "files", label: "Files", icon: "folder" },
    ],
  ],
  [
    "Help",
    [
      { view: "logs", label: "Logs", icon: "logs" },
      { view: "system", label: "This computer", icon: "chip" },
      { view: "settings", page: "about", label: "About and updates", icon: "settings" },
    ],
  ],
];

const SETTINGS_VIEWS = new Set(RAIL.flatMap(([, entries]) => entries.map((entry) => entry.view)));

/// Whether a view is one of the pages under Settings.
export function isSettings(view: ViewId): boolean {
  return SETTINGS_VIEWS.has(view);
}

/// One Tab stop for a whole rail list, with the arrows moving inside it. The
/// item the list is on is the stop, which is up to the list.
export function moveWithArrows(list: HTMLElement): void {
  list.onkeydown = (event) => {
    const items = [...list.querySelectorAll<HTMLButtonElement>(".rail-item")];
    const at = items.findIndex((item) => item === document.activeElement);
    const to = { ArrowDown: at + 1, ArrowUp: at - 1, Home: 0, End: items.length - 1 }[event.key];
    if (at < 0 || to === undefined) return;
    event.preventDefault();
    items[to]?.focus();
  };
}

/// The rail down the left of every page under Settings.
export function renderSidebar(): HTMLElement {
  const rail = document.createElement("nav");
  rail.className = "rail";
  rail.setAttribute("aria-label", "Settings");
  const list = document.createElement("div");
  list.className = "rail-list";
  rail.appendChild(list);

  const items: [Entry, HTMLButtonElement][] = [];
  for (const [heading, entries] of RAIL) {
    const h = document.createElement("div");
    h.className = "rail-h";
    h.textContent = heading;
    list.appendChild(h);
    for (const entry of entries) {
      const button = document.createElement("button");
      button.className = "rail-item";
      button.innerHTML = `${icon(entry.icon)}<span></span>`;
      button.querySelector("span")!.textContent = entry.label;
      button.onclick = () => (entry.page ? store.openSettings(entry.page) : store.setView(entry.view));
      list.appendChild(button);
      items.push([entry, button]);
    }
  }

  moveWithArrows(list);

  store.subscribe(({ view, settingsPage, playing }) => {
    rail.classList.toggle("gone", playing !== null || !isSettings(view));
    for (const [entry, button] of items) {
      const here = entry.view === view && (!entry.page || entry.page === settingsPage);
      button.tabIndex = here ? 0 : -1;
      if (here) button.setAttribute("aria-current", "page");
      else button.removeAttribute("aria-current");
    }
  });

  return rail;
}
