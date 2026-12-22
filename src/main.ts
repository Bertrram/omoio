import "./styles/tokens.css";
import "./styles/elements.css";
import "./styles/app.css";

import {
  askedGame,
  bigPicture,
  fetchCovers,
  getFirmwareVersion,
  getRpcs3Version,
  getSettings,
  libraryNotice,
  listGames,
  onBigPicture,
  onGameFullscreen,
  onGameRefused,
  onGameStarted,
  onGameStopped,
  onLibraryChanged,
  onPadNotFound,
  onSessionKept,
  onStartAsked,
  playingGame,
  setGameFullscreen,
} from "./api";
import { playAsked, renderBigPicture } from "./bigpicture/bigPicture";
import { showButtonsAs } from "./components/padNames";
import { dropFirstStart, noticeStarting, renderPlayingBar, showPlayingNote } from "./components/playingBar";
import { openSetupIfNeeded } from "./components/setupSheet";
import { updateEmulatorsInBackground } from "./components/emulatorUpdates";
import { startUpdateChecks } from "./components/omoioUpdate";
import { watchForDroppedGames } from "./components/dropZone";
import { whileStarting } from "./starts";
import { store, type ViewId } from "./state";
import { renderTitlebar } from "./components/titlebar";
import { renderSidebar } from "./components/sidebar";
import { playSelected, renderDetail } from "./components/detail";
import { renderLibrary } from "./views/library";
import { renderSkylanders } from "./views/skylanders";
import { renderCatalogue } from "./views/catalogue";
import { renderHomebrew } from "./views/homebrew";
import { renderController } from "./views/controller";
import { renderEmulators } from "./views/emulators";
import { renderUpdates } from "./views/updates";
import { renderSystem } from "./views/system";
import { renderLogs } from "./views/logs";
import { renderSettings } from "./views/settings";
import type { View } from "./views/view";

const VIEWS: Record<ViewId, () => View | Promise<View>> = {
  library: renderLibrary,
  skylanders: renderSkylanders,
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

const topbar = document.createElement("div");
topbar.className = "topbar";
topbar.innerHTML = `
  <div>
    <div class="view-title"></div>
    <div class="view-sub"></div>
  </div>
  <div class="search">
    <svg viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.5"><circle cx="7" cy="7" r="4.5"/><path d="M10.5 10.5L14 14"/></svg>
    <input type="text" placeholder="Search your games…" />
  </div>
`;
const viewTitle = topbar.querySelector<HTMLElement>(".view-title")!;
const viewSub = topbar.querySelector<HTMLElement>(".view-sub")!;

const searchBox = topbar.querySelector<HTMLInputElement>(".search input")!;

// One box, searching whatever is on screen. The library holds a handful of
// games and filters as you type; the catalogue holds thousands and is asked
// once you pause, so the grid does not rebuild faster than it can be read.
let searchDelay: number | undefined;
searchBox.oninput = () => {
  window.clearTimeout(searchDelay);
  if (store.get().view === "catalogue") {
    searchDelay = window.setTimeout(() => store.setCatalogueQuery(searchBox.value), 200);
  } else {
    store.setSearch(searchBox.value);
  }
};

const content = document.createElement("div");
content.className = "content";

const main = document.createElement("main");
main.className = "main";
main.append(topbar, content);

const shell = document.createElement("div");
shell.className = "shell";
shell.append(renderSidebar(), main, renderDetail());

app.append(renderTitlebar(), shell, renderBigPicture());

const topbarNormal = [...topbar.children];

let renderToken = 0;
let searchingIn: ViewId | null = null;
// What the top bar is currently showing. Putting the same children back is not
// free: it takes the search box out of the document and returns it, which drops
// focus, so typing a second letter was impossible.
let barShowing: string | null = null;

store.subscribe((state) => {
  // Big Picture draws its own screens over all of this, so the desktop is
  // left as it was and picked up again when Big Picture closes.
  document.body.classList.toggle("bp-on", state.bigPicture);
  if (state.bigPicture) {
    renderToken++;
    return;
  }

  // While a game runs, its picture covers the content area, so the top bar
  // becomes the controls for it and the view underneath is left alone.
  if (state.playing) {
    if (barShowing !== state.playing.title_id) {
      barShowing = state.playing.title_id;
      topbar.replaceChildren(renderPlayingBar(state.playing));
    }
    content.replaceChildren();
    return;
  }
  if (barShowing !== null) {
    barShowing = null;
    topbar.replaceChildren(...topbarNormal);
  }

  // Only when the view changes, so what is being typed is never overwritten.
  if (state.view !== searchingIn) {
    searchingIn = state.view;
    const catalogue = state.view === "catalogue";
    searchBox.placeholder = catalogue ? "Search every game…" : "Search your games…";
    searchBox.value = catalogue ? state.catalogueQuery : state.search;
    // Nothing else has a search, so the box goes away rather than sitting
    // there doing nothing.
    searchBox.parentElement!.classList.toggle(
      "gone",
      state.view !== "catalogue" && state.view !== "library"
    );
  }

  const token = ++renderToken;
  Promise.resolve(VIEWS[state.view]()).then((view) => {
    if (token !== renderToken || store.get().playing) return;
    viewTitle.textContent = view.title;
    viewSub.textContent = view.subtitle;
    content.replaceChildren(view.content);
  });
});

const versionsRead = Promise.allSettled([
  getRpcs3Version().then((version) => store.setRpcs3Version(version)),
  getFirmwareVersion().then((version) => store.setFirmwareVersion(version)),
]);
// Omoio's own updates wait for the library, so the first moments after the
// window opens go to showing it.
const gamesRead = listGames()
  .then((games) => store.setGames(games))
  .finally(startUpdateChecks);

void onLibraryChanged(() => void listGames().then((games) => store.setGames(games)));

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
const stateRead = Promise.allSettled([
  playingGame().then((playing) => store.setPlaying(playing)),
  bigPicture().then((state) => store.setBigPicture(state)),
]);
void onBigPicture((state) => store.setBigPicture(state));

// A game's page names the menu's button.
void getSettings().then((settings) => showButtonsAs(settings.buttons_shown_as));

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

/// Starts the game a desktop shortcut asked for, the way pressing Play on its
/// page does.
async function playAskedGame(): Promise<void> {
  let titleId: string | null = null;
  let problem = "";
  try {
    titleId = await askedGame();
  } catch (err) {
    problem = typeof err === "string" ? err : "Couldn't start that game.";
  }
  if (!titleId && !problem) return;
  if (store.get().bigPicture) return playAsked(titleId, problem);
  const { games } = store.get();
  // The store hears of a game only once its window is there.
  const playing = store.get().playing ?? (await playingGame());
  if (playing) {
    // The game running may hold progress nobody has saved, so it is never
    // ended for a shortcut.
    if (playing.title_id === titleId) return;
    const title = games?.find((game) => game.title_id === titleId)?.title ?? "the other one";
    if (store.get().playing) {
      // The bar with the answer and Stop is behind a game that fills the
      // screen, and whether one started that way isn't told here.
      await setGameFullscreen(false);
      store.setGameFullscreen(false);
      return showPlayingNote(problem || `Stop ${playing.title} first, then start ${title}.`);
    }
    store.setView("library");
    return noticeStarting(problem || `To play ${title} instead, stop ${playing.title} first.`);
  }
  store.setView("library");
  if (!titleId) return store.setNotice(problem);
  // Imported or added since the list was read.
  if (!games?.some((game) => game.title_id === titleId)) store.setGames(await listGames());
  store.setSelected(titleId);
  await playSelected();
}

// Asked once, before anything else is worth doing. Emulator updates wait for
// it, so a first run never downloads the same emulator twice. A game asked for
// starts before them, so it doesn't meet its own emulator being replaced.
void openSetupIfNeeded()
  .then(() => Promise.allSettled([versionsRead, gamesRead, stateRead]))
  .then(() => {
    // One after another, so a shortcut pressed twice finds its game starting.
    const play = () => whileStarting(playAskedGame);
    let turn = play();
    void onStartAsked(() => (turn = turn.then(play, play)));
    return turn;
  })
  .catch((err) => console.warn("Couldn't start the game asked for:", err))
  .then(() => updateEmulatorsInBackground());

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
onGameRefused(({ message, opengl }) => store.setNotice(message, opengl));
onGameStopped((ended) => {
  // The game before this one, stopped to make room for it.
  const { playing } = store.get();
  if (playing && playing.title_id !== ended.title_id) return;
  store.setGameFullscreen(false);
  dropFirstStart();
  store.setPlaying(null);
  // A game quit from behind Big Picture is no longer waiting there.
  store.setBigPicture({ on: store.get().bigPicture, suspended: false });
});
