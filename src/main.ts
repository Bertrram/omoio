import "./styles/tokens.css";
import "./styles/elements.css";
import "./styles/app.css";
import "./styles/collection.css";

import {
  bigPicture,
  emulatorVersions,
  fetchCovers,
  getFirmwareVersion,
  getRpcs3Version,
  libraryNotice,
  listGames,
  onBigPicture,
  onGameFullscreen,
  onGameRefused,
  onGameStarted,
  onGameStopped,
  onPadNotFound,
  onSessionKept,
  playingGame,
} from "./api";
import { renderBigPicture } from "./bigpicture/bigPicture";
import { showPlayingNote } from "./components/playingBar";
import { openSetupIfNeeded } from "./components/setupSheet";
import { updateEmulatorsInBackground } from "./components/emulatorUpdates";
import { startUpdateChecks } from "./components/omoioUpdate";
import { watchForDroppedGames } from "./components/dropZone";
import { store, type ViewId } from "./state";
import { renderTitlebar } from "./components/titlebar";
import { isSettings, renderSidebar } from "./components/sidebar";
import { gameOnPage, renderDetail, renderGamePage } from "./components/detail";
import { renderLibraryRail } from "./components/libraryRail";
import { renderLibrary } from "./views/library";
import { skylandersPlace } from "./views/skylanders";
import { trophiesPlace } from "./views/trophies";
import { renderCatalogue } from "./views/catalogue";
import { renderHomebrew } from "./views/homebrew";
import { renderController } from "./views/controller";
import { renderEmulators } from "./views/emulators";
import { renderUpdates } from "./views/updates";
import { renderSystem } from "./views/system";
import { renderLogs } from "./views/logs";
import { renderSettings } from "./views/settings";
import { renderSettingsSearch } from "./views/settingsSearch";
import type { View } from "./views/view";

/// Every view drawn afresh when something changes. Skylanders and trophies
/// are places of their own, which keep themselves up to date.
const VIEWS: Partial<Record<ViewId, () => View | Promise<View>>> = {
  library: renderLibrary,
  catalogue: renderCatalogue,
  homebrew: renderHomebrew,
  controller: renderController,
  emulators: renderEmulators,
  updates: renderUpdates,
  system: renderSystem,
  logs: renderLogs,
  settings: renderSettings,
};

const app = document.getElementById("app")!;

const stageHead = document.createElement("div");
stageHead.className = "stage-h";
stageHead.innerHTML = `
  <h1 class="view-title"></h1>
  <div class="view-sub"></div>
  <div class="search">
    <svg viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.5" aria-hidden="true"><circle cx="7" cy="7" r="4.5"/><path d="M10.5 10.5L14 14"/></svg>
    <input type="text" />
  </div>
`;
const viewTitle = stageHead.querySelector<HTMLElement>(".view-title")!;
const viewSub = stageHead.querySelector<HTMLElement>(".view-sub")!;
const searchBox = stageHead.querySelector<HTMLInputElement>(".search input")!;

// The catalogue holds thousands of games and is asked once you pause, so the
// grid does not rebuild faster than it can be read.
searchBox.placeholder = "Search every game";
searchBox.setAttribute("aria-label", searchBox.placeholder);
let searchDelay: number | undefined;
searchBox.oninput = () => {
  window.clearTimeout(searchDelay);
  searchDelay = window.setTimeout(() => store.setCatalogueQuery(searchBox.value), 200);
};

const content = document.createElement("div");
content.className = "content";

const main = document.createElement("main");
main.className = "main";
main.append(stageHead, content, renderGamePage());

const shell = document.createElement("div");
shell.className = "shell";
shell.append(renderSidebar(), renderLibraryRail(), main, skylandersPlace, trophiesPlace, renderDetail());

app.append(renderTitlebar(), shell, renderBigPicture());

let renderToken = 0;
let pageShown: string | null = null;

store.subscribe((state) => {
  // Big Picture draws its own screens over all of this, so the desktop is
  // left as it was and picked up again when Big Picture closes.
  document.body.classList.toggle("bp-on", state.bigPicture);
  if (state.bigPicture) {
    renderToken++;
    return;
  }

  // While a game runs, its picture covers everything below the bar at the
  // top, which holds the controls for it.
  const draw = VIEWS[state.view];
  main.classList.toggle("gone", state.playing !== null || !draw);
  if (state.playing || !draw) {
    renderToken++;
    content.replaceChildren();
    return;
  }

  // Nothing else has a search here, so the box goes away rather than sitting
  // there doing nothing.
  searchBox.parentElement!.classList.toggle("gone", state.view !== "catalogue");
  // A game's own page takes the place of the library, which stays as it was
  // underneath, scrolled where it was left.
  content.classList.toggle("gone", gameOnPage(state) !== undefined);

  const search = isSettings(state.view) ? state.settingsSearch.trim() : "";
  const token = ++renderToken;
  Promise.resolve(search ? renderSettingsSearch() : draw()).then((view) => {
    if (token !== renderToken || store.get().playing) return;
    viewTitle.textContent = view.title;
    viewSub.textContent = view.subtitle;
    stageHead.classList.toggle("gone", Boolean(view.bare));
    content.classList.toggle("bare", Boolean(view.bare));
    // The library hands back the same page when nothing in it changed.
    if (content.firstChild !== view.content) content.replaceChildren(view.content);
    // A page opens at its top. Redrawing the one on screen leaves it where
    // it was scrolled to.
    const page = search ? `search ${search}` : state.view === "settings" ? state.settingsPage : state.view;
    if (page !== pageShown) content.scrollTop = 0;
    pageShown = page;
  });
});

// The keys leave a game, Big Picture and an open sheet alone, and a page
// that is itself waiting for a key has taken it before it gets here.
document.addEventListener("keydown", (event) => {
  const { playing, bigPicture: inBigPicture, view } = store.get();
  if (event.defaultPrevented || playing || inBigPicture || document.querySelector(".scrim")) return;
  const ctrl = event.ctrlKey && !event.altKey && !event.shiftKey;
  if (ctrl && event.key === ",") {
    event.preventDefault();
    store.openSettings("general");
  } else if (ctrl && event.key.toLowerCase() === "f") {
    const search = [...app.querySelectorAll<HTMLInputElement>(".search input")].find((box) => box.offsetParent);
    if (!search) return;
    event.preventDefault();
    search.select();
  } else if (event.key === "Escape") {
    if (view === "library") store.setSelected(null);
    if (view === "catalogue") store.setCatalogueSelected(null);
  }
});

getRpcs3Version().then((version) => store.setRpcs3Version(version));
getFirmwareVersion().then((version) => store.setFirmwareVersion(version));
emulatorVersions().then((versions) => store.setEmulators(versions));
// Omoio's own updates wait for the library, so the first moments after the
// window opens go to showing it.
listGames()
  .then((games) => store.setGames(games))
  .finally(startUpdateChecks);

// Whatever a load of the game list had to keep or couldn't open is said
// each time the list comes in, not only at start-up, so a problem met while
// Omoio is open isn't lost.
let gamesAsked: unknown = null;
store.subscribe(({ games }) => {
  if (!games || games === gamesAsked) return;
  gamesAsked = games;
  libraryNotice()
    .then((notice) => {
      if (notice) store.setNotice(notice);
    })
    .catch(() => {});
});
playingGame().then((playing) => store.setPlaying(playing));
bigPicture().then((state) => store.setBigPicture(state));
void onBigPicture((state) => store.setBigPicture(state));

// Covers for games that appeared since the last look, however they came in.
// RAWG is asked about each game once, so looking again costs nothing for the
// ones already asked about, and nothing is asked while covers are off.
const coversAskedFor = new Set<string>();
store.subscribe(({ games }) => {
  if (!games || games.every((game) => coversAskedFor.has(game.title_id))) return;
  games.forEach((game) => coversAskedFor.add(game.title_id));
  const shown = games.filter((game) => game.cover_source === "rawg").length;
  fetchCovers()
    .then(async (found) => {
      if (found > shown) store.setGames(await listGames());
    })
    .catch(() => {});
});

// Asked once, before anything else is worth doing. Emulator updates wait for
// it, so a first run never downloads the same emulator twice.
void openSetupIfNeeded().then(() => updateEmulatorsInBackground());

// Dragging a game onto the window imports it, the same as the Import button.
void watchForDroppedGames();

onGameStarted((playing) => {
  store.setNotice(null);
  store.setPlaying(playing);
  // A Wii U disc image can take its game's name from its own product code as
  // it starts, so its tile says the same as the bar.
  const shown = store.get().games?.find((game) => game.title_id === playing.title_id);
  if (shown && shown.title !== playing.title) void listGames().then((games) => store.setGames(games));
});
// The ended game's play time is kept by then.
void onSessionKept(() => void listGames().then((games) => store.setGames(games)));
onGameFullscreen((on) => store.setGameFullscreen(on));
onPadNotFound(showPlayingNote);
// Said over the library, which is what shows once the emulator has gone,
// until the next game starts.
onGameRefused((message) => store.setNotice(message));
onGameStopped(() => {
  store.setGameFullscreen(false);
  store.setPlaying(null);
  // A game quit from behind Big Picture is no longer waiting there.
  store.setBigPicture({ on: store.get().bigPicture, suspended: false });
});
