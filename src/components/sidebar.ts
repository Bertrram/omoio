import { icon, type IconName } from "./icons";
import { store, type SettingsPage, type ViewId } from "../state";

export interface Entry {
  view: ViewId;
  /// Which page, for the ones views/settings.ts draws.
  page?: SettingsPage;
  label: string;
  icon: IconName;
  /// What is on the page, said where a search finds it.
  hint: string;
  /// Other words people look for it by.
  words: string;
}

export const RAIL: [string, Entry[]][] = [
  [
    "Setup",
    [
      {
        view: "settings",
        page: "general",
        label: "General",
        icon: "sliders-horizontal",
        hint: "Fullscreen, games folder, name, region and language",
        words: "start window account country nickname big picture",
      },
      {
        view: "controller",
        label: "Controllers",
        icon: "gamepad-2",
        hint: "Who plays with what, and what each button does",
        words: "pad gamepad joystick buttons vibration layout mapping keyboard mouse speed sensitivity aim player xbox playstation nintendo shown as home menu steam",
      },
      {
        view: "emulators",
        label: "Emulators",
        icon: "layers",
        hint: "Install and update them, PS3 firmware, Wii U disc keys",
        words: "rpcs3 cemu dolphin azahar ps3 wii gamecube 3ds download pup reinstall official older version go back",
      },
      {
        view: "settings",
        page: "toys",
        label: "Toys and figures",
        icon: "toy-brick",
        hint: "The button that opens the menus, and your figure files",
        words: "portal base toy pad skylanders disney infinity lego dimensions guide home stream recording screenshot",
      },
      {
        view: "settings",
        page: "covers",
        label: "Covers",
        icon: "image",
        hint: "Pictures from RAWG for your games",
        words: "box art images artwork",
      },
    ],
  ],
  [
    "Games",
    [
      {
        view: "updates",
        label: "Game updates",
        icon: "refresh-cw",
        hint: "Official updates waiting for your PS3 games",
        words: "patch version new",
      },
      {
        view: "homebrew",
        label: "Homebrew",
        icon: "package-open",
        hint: "Packages installed on the emulated PS3",
        words: "pkg demo add-on dlc",
      },
      {
        view: "settings",
        page: "files",
        label: "Files",
        icon: "folder",
        hint: "Where Omoio keeps things on this computer",
        words: "folder location path delete forget library",
      },
    ],
  ],
  [
    "Help",
    [
      {
        view: "logs",
        label: "Logs",
        icon: "scroll-text",
        hint: "What happened each time you played",
        words: "crash error problem bug report session help",
      },
      {
        view: "system",
        label: "This computer",
        icon: "cpu",
        hint: "Processor, graphics card, memory and display",
        words: "hardware cpu gpu ram screen system resolution scale picture",
      },
      {
        view: "settings",
        page: "about",
        label: "About and updates",
        icon: "info",
        hint: "Which Omoio this is, and newer ones",
        words: "version release icons licence lucide",
      },
    ],
  ],
];

const SETTINGS_VIEWS = new Set(RAIL.flatMap(([, entries]) => entries.map((entry) => entry.view)));

/// Whether a view is one of the pages under Settings.
export function isSettings(view: ViewId): boolean {
  return SETTINGS_VIEWS.has(view);
}

export function openPage({ view, page }: Entry): void {
  if (page) store.openSettings(page);
  else store.setView(view);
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

/// The rail down the left of every page under Settings. Built once, since
/// rebuilding it would take the focus out of the search box.
export function renderSidebar(): HTMLElement {
  const rail = document.createElement("nav");
  rail.className = "rail settings-rail";
  rail.setAttribute("aria-label", "Settings");
  rail.innerHTML = `
    <div class="rail-head">
      <div class="search">${icon("search")}<input type="text" placeholder="Search every setting" aria-label="Search every setting" /></div>
    </div>
    <div class="rail-list"></div>
  `;
  const list = rail.querySelector<HTMLElement>(".rail-list")!;
  const search = rail.querySelector<HTMLInputElement>("input")!;
  search.oninput = () => store.setSettingsSearch(search.value);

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
      button.onclick = () => openPage(entry);
      list.appendChild(button);
      items.push([entry, button]);
    }
  }

  moveWithArrows(list);

  store.subscribe(({ view, settingsPage, settingsSearch, playing }) => {
    rail.classList.toggle("gone", playing !== null || !isSettings(view));
    // Going to a page ends the search.
    if (search.value !== settingsSearch) search.value = settingsSearch;
    const searching = settingsSearch.trim() !== "";
    for (const [entry, button] of items) {
      const here = entry.view === view && (!entry.page || entry.page === settingsPage);
      button.tabIndex = here ? 0 : -1;
      if (here && !searching) button.setAttribute("aria-current", "page");
      else button.removeAttribute("aria-current");
    }
  });

  return rail;
}
