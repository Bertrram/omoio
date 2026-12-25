import { icon, type IconName } from "./icons";
import { searchWords, t } from "../language";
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
    t("Setup"),
    [
      {
        view: "settings",
        page: "general",
        label: t("General"),
        icon: "sliders-horizontal",
        hint: t("Fullscreen, games folder, name, region and language"),
        words: searchWords("start window account country nickname big picture ## search words"),
      },
      {
        view: "controller",
        label: t("Controllers"),
        icon: "gamepad-2",
        hint: t("Who plays with what, and what each button does"),
        words: searchWords("pad gamepad joystick buttons vibration layout mapping keyboard mouse speed sensitivity aim player xbox playstation nintendo shown as home menu steam ## search words"),
      },
      {
        view: "emulators",
        label: t("Emulators"),
        icon: "layers",
        hint: t("Install and update them, PS3 firmware, Wii U disc keys"),
        words: searchWords("rpcs3 cemu dolphin azahar ps3 wii gamecube 3ds download pup reinstall official older version go back ## search words"),
      },
      {
        view: "settings",
        page: "toys",
        label: t("Toys and figures"),
        icon: "toy-brick",
        hint: t("The button that opens the menus, and your figure files"),
        words: searchWords("portal base toy pad skylanders disney infinity lego dimensions guide home stream recording screenshot ## search words"),
      },
      {
        view: "settings",
        page: "covers",
        label: t("Covers"),
        icon: "image",
        hint: t("Pictures from RAWG for your games"),
        words: searchWords("box art images artwork ## search words"),
      },
    ],
  ],
  [
    t("Games"),
    [
      {
        view: "updates",
        label: t("Game updates"),
        icon: "refresh-cw",
        hint: t("Official updates waiting for your PS3 games"),
        words: searchWords("patch version new ## search words"),
      },
      {
        view: "homebrew",
        label: t("Homebrew"),
        icon: "package-open",
        hint: t("Packages installed on the emulated PS3"),
        words: searchWords("pkg demo add-on dlc ## search words"),
      },
      {
        view: "settings",
        page: "files",
        label: t("Files"),
        icon: "folder",
        hint: t("Where Omoio keeps things on this computer"),
        words: searchWords("folder location path delete forget library ## search words"),
      },
    ],
  ],
  [
    t("Help"),
    [
      {
        view: "logs",
        label: t("Logs"),
        icon: "scroll-text",
        hint: t("What happened each time you played"),
        words: searchWords("crash error problem bug report session help ## search words"),
      },
      {
        view: "system",
        label: t("This computer"),
        icon: "cpu",
        hint: t("Processor, graphics card, memory and display"),
        words: searchWords("hardware cpu gpu ram screen system resolution scale picture ## search words"),
      },
      {
        view: "settings",
        page: "about",
        label: t("About and updates"),
        icon: "info",
        hint: t("Which Omoio this is, and newer ones"),
        words: searchWords("version release icons licence lucide ## search words"),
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
  rail.setAttribute("aria-label", t("Settings"));
  rail.innerHTML = `
    <div class="rail-head">
      <div class="search">${icon("search")}<input type="text" placeholder="${t("Search every setting")}" aria-label="${t("Search every setting")}" /></div>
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
