import "./styles/tokens.css";
import "./styles/elements.css";
import "./styles/app.css";
import "./styles/collection.css";
import "./styles/finds.css";
import "./styles/howFar.css";

import {
  askedGame,
  bigPicture,
  coopJoining,
  emulatorVersions,
  fetchCovers,
  getFirmwareVersion,
  getRpcs3Version,
  getSettings,
  libraryDrawn,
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
  showsSkylanders,
} from "./api";
import { askOverBigPicture, playAsked, renderBigPicture, sayOverBigPicture } from "./bigpicture/bigPicture";
import { watchForHeldUp } from "./components/heldUpSheet";
import { watchPadBatteries } from "./components/padBattery";
import { showButtonsAs } from "./components/padNames";
import { dropFirstStart, noticeStarting, showPlayingNote } from "./components/playingBar";
import { openSetupIfNeeded } from "./components/setupSheet";
import { updateEmulatorsInBackground } from "./components/emulatorUpdates";
import { startUpdateChecks } from "./components/omoioUpdate";
import { watchForRealPortal } from "./components/realPortal";
import { showWhatsNewOnce } from "./components/whatsNew";
import { offerLanguageOnce } from "./components/languageOffer";
import { askForSupportOnce } from "./components/support";
import { watchForDroppedGames } from "./components/dropZone";
import { friendScreen } from "./coop/screen";
import { watchForOffline } from "./offline";
import { whileStarting } from "./starts";
import { getPicturesByThemselves } from "./components/picturesByItself";
import { store, type AppState, type ViewId } from "./state";
import { clearSearch, keepFocus } from "./components/place";
import { renderTitlebar } from "./components/titlebar";
import { isSettings, RAIL, renderSidebar } from "./components/sidebar";
import { gameOnPage, playSelected, renderDetail, renderGamePage } from "./components/detail";
import { renderLibraryRail } from "./components/libraryRail";
import { renderCatalogueRail } from "./components/catalogueRail";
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
import { reopenAfterLanguage, renderSettings } from "./views/settings";
import { renderSettingsSearch } from "./views/settingsSearch";
import { emptyState, type View } from "./views/view";
import { said, t } from "./language";

/// Every view drawn afresh when something changes. Skylanders, trophies and
/// playing with a friend are on screens of their own, which keep themselves
/// up to date.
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
`;
const viewTitle = stageHead.querySelector<HTMLElement>(".view-title")!;
const viewSub = stageHead.querySelector<HTMLElement>(".view-sub")!;

const content = document.createElement("div");
content.className = "content";

const main = document.createElement("main");
main.className = "main";
main.append(stageHead, content, renderGamePage());

const shell = document.createElement("div");
shell.className = "shell";
shell.append(
  renderSidebar(),
  renderLibraryRail(),
  renderCatalogueRail(),
  main,
  skylandersPlace,
  trophiesPlace,
  friendScreen,
  renderDetail(),
);

app.append(renderTitlebar(), shell, renderBigPicture());
reopenAfterLanguage();

let renderToken = 0;
let pageShown: string | null = null;
/// What the page of settings on screen was drawn from. Games coming in change
/// none but Files, and drawing the others again would take what is being
/// typed in them.
let settingsFrom: unknown[] | null = null;
/// The log has been told that the library is there.
let libraryTold = false;
/// The game just left, whose tile gets the keyboard back.
let gameLeft: string | null = null;
/// Where the keyboard was when Big Picture opened.
let beforeBigPicture: HTMLElement | null = null;

/// A page that couldn't be drawn, with the way to try again.
function failedPage({ view, settingsPage }: AppState): View {
  const entry = RAIL.flatMap(([, entries]) => entries).find((one) => one.view === view && (!one.page || one.page === settingsPage));
  const content = emptyState(t("Couldn't show this page"), t("Something it needs didn't answer."));
  const again = document.createElement("button");
  again.className = "btn";
  again.textContent = t("Try again");
  again.onclick = () => store.redraw();
  content.append(again);
  return { title: entry?.label ?? t("Catalogue"), subtitle: "", content };
}

store.subscribe((state) => {
  // Big Picture draws its own screens over all of this, so the desktop is
  // left as it was and picked up again when Big Picture closes.
  document.body.classList.toggle("bp-on", state.bigPicture);
  if (state.bigPicture) {
    renderToken++;
    settingsFrom = null;
    beforeBigPicture ??= document.activeElement as HTMLElement | null;
    return;
  }
  // Only from Big Picture itself, which is hidden by now.
  if (beforeBigPicture && !state.playing && (document.activeElement === document.body || document.activeElement?.closest(".bp"))) {
    beforeBigPicture.focus({ preventScroll: true });
  }
  beforeBigPicture = null;

  // While a game runs, its picture covers everything below the bar at the
  // top, which holds the controls for it.
  const draw = VIEWS[state.view];
  main.classList.toggle("gone", state.playing !== null || !draw);
  if (state.playing || !draw) {
    renderToken++;
    settingsFrom = null;
    if (state.playing) gameLeft = state.playing.title_id;
    content.replaceChildren();
    return;
  }

  // A game's own page takes the place of the library, which stays as it was
  // underneath, scrolled where it was left.
  content.classList.toggle("gone", gameOnPage(state) !== undefined);

  const search = isSettings(state.view) ? state.settingsSearch.trim() : "";
  const token = ++renderToken;
  const from =
    state.view === "settings" && !search
      ? [state.settingsPage, store.redraws, state.settingsPage === "files" && state.games]
      : null;
  if (from && settingsFrom?.every((value, at) => value === from[at])) return;
  const show = (view: View) => {
    if (token !== renderToken || store.get().playing) return;
    settingsFrom = from;
    viewTitle.textContent = view.title;
    viewSub.textContent = view.subtitle;
    stageHead.classList.toggle("gone", Boolean(view.bare));
    content.classList.toggle("bare", Boolean(view.bare));
    // The library hands back the same page when nothing in it changed.
    if (content.firstChild !== view.content) keepFocus(content, () => content.replaceChildren(view.content));
    if (gameLeft && document.activeElement === document.body) {
      content.querySelector<HTMLElement>(`.card[data-game="${CSS.escape(gameLeft)}"]`)?.focus({ preventScroll: true });
    }
    gameLeft = null;
    // A page opens at its top, and so does the catalogue narrowed another
    // way. Redrawing the one on screen leaves it where it was scrolled to.
    const page = search
      ? `search ${search}`
      : state.view === "settings"
        ? state.settingsPage
        : state.view === "catalogue"
          ? JSON.stringify([state.catalogueQuery, { ...state.catalogueFilter, limit: 0 }])
          : state.view;
    if (page !== pageShown) content.scrollTop = 0;
    pageShown = page;
    if (!libraryTold && state.view === "library" && state.games) {
      libraryTold = true;
      requestAnimationFrame(() => void libraryDrawn());
    }
  };
  Promise.resolve()
    .then(() => (search ? renderSettingsSearch() : draw()))
    .then(show)
    .catch((err: unknown) => {
      console.error(`Couldn't draw ${state.view}:`, err);
      show(failedPage(state));
    });
});

function searchShown(): HTMLInputElement | null {
  return [...app.querySelectorAll<HTMLInputElement>(".search input")].find((box) => box.offsetParent) ?? null;
}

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
    const search = searchShown();
    if (!search) return;
    event.preventDefault();
    search.select();
  } else if (event.key === "Escape" && !clearSearch() && !(isSettings(view) && clearSearch(searchShown()))) {
    // What a search in Settings found is the whole page, so it is left from
    // anywhere on it.
    if (view === "library") store.setSelected(null);
    if (view === "catalogue") store.setCatalogueSelected(null);
  }
});

const versionsRead = Promise.allSettled([
  getRpcs3Version().then((version) => store.setRpcs3Version(version)),
  getFirmwareVersion().then((version) => store.setFirmwareVersion(version)),
  emulatorVersions().then((versions) => store.setEmulators(versions)),
]);
const askSkylanders = () => void showsSkylanders().then((shown) => store.setShowsSkylanders(shown));
askSkylanders();
void coopJoining().then((joining) => store.setJoining(joining));
// Omoio's own updates wait for the library, so the first moments after the
// window opens go to showing it.
const gamesRead = listGames()
  .then((games) => store.setGames(games))
  .finally(startUpdateChecks);

void onLibraryChanged(() => void listGames().then((games) => store.setGames(games)));
watchForOffline();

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
// ones already asked about, and nothing is asked while covers are off. The
// list comes in again by itself as covers are found (onLibraryChanged).
const coversAskedFor = new Set<string>();
/// After RAWG didn't answer it is left alone for a while, or every change to
/// the list would ask a dead connection again.
const COVERS_AGAIN = 10 * 60 * 1000;
let coversWaitUntil = 0;
store.subscribe(({ games }) => {
  if (!games || Date.now() < coversWaitUntil) return;
  const fresh = games.map((game) => game.title_id).filter((id) => !coversAskedFor.has(id));
  if (fresh.length === 0) return;
  fresh.forEach((id) => coversAskedFor.add(id));
  fetchCovers().catch(() => {
    coversWaitUntil = Date.now() + COVERS_AGAIN;
    fresh.forEach((id) => coversAskedFor.delete(id));
  });
});

/// Starts the game a desktop shortcut asked for, the way pressing Play on its
/// page does.
async function playAskedGame(): Promise<void> {
  let titleId: string | null = null;
  let problem = "";
  try {
    titleId = await askedGame();
  } catch (err) {
    problem = typeof err === "string" ? err : t("Couldn't start that game.");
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
    const title = games?.find((game) => game.title_id === titleId)?.title;
    if (store.get().playing) {
      // The bar with the answer and Stop is behind a game that fills the
      // screen, and whether one started that way isn't told here.
      await setGameFullscreen(false);
      store.setGameFullscreen(false);
      return showPlayingNote(said(problem) || (title ? t("Stop {playing} first, then start {title}.", { playing: playing.title, title }) : t("Stop {playing} first, then start the other one.", { playing: playing.title })));
    }
    store.setView("library");
    return noticeStarting(said(problem) || (title ? t("To play {title} instead, stop {playing} first.", { title, playing: playing.title }) : t("To play the other one instead, stop {playing} first.", { playing: playing.title })));
  }
  store.setView("library");
  if (!titleId) return store.setNotice(said(problem));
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
  .then(() => showWhatsNewOnce(sayOverBigPicture))
  .catch((err) => console.warn("Couldn't show what's new:", err))
  .then(offerLanguageOnce)
  .catch((err) => console.warn("Couldn't offer Windows' language:", err))
  .then(askForSupportOnce)
  .catch((err) => console.warn("Couldn't ask for support:", err))
  .then(() => updateEmulatorsInBackground());

getPicturesByThemselves();
watchPadBatteries();
watchForRealPortal({ say: sayOverBigPicture, ask: askOverBigPicture });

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
void onSessionKept(() => {
  void listGames().then((games) => store.setGames(games));
  askSkylanders();
});
onGameFullscreen((on) => store.setGameFullscreen(on));
onPadNotFound(showPlayingNote);
// Said over the library, which is what shows once the emulator has gone,
// until the next game starts.
onGameRefused(({ message, opengl }) => store.setNotice(message, opengl));
watchForHeldUp();
onGameStopped((ended) => {
  // The game before this one, stopped to make room for it.
  const { playing } = store.get();
  if (playing && playing.title_id !== ended.title_id) return;
  store.setGameFullscreen(false);
  dropFirstStart();
  store.setPlaying(null);
  // A game quit from behind Big Picture is no longer waiting there.
  store.setBigPicture({ on: store.get().bigPicture, suspended: false });
  askForSupportOnce().catch((err) => console.warn("Couldn't ask for support:", err));
});
