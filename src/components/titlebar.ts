import { getCurrentWindow } from "@tauri-apps/api/window";
import { figures, padsConnected, setBigPicture } from "../api";
import { icon, MARK } from "./icons";
import { openImportSheet } from "./importSheet";
import { renderPlayingBar } from "./playingBar";
import { isSettings } from "./sidebar";
import { store, type ViewId } from "../state";

const PLACES: [ViewId, string][] = [
  ["library", "Library"],
  ["skylanders", "Skylanders"],
  ["trophies", "Trophies"],
  ["catalogue", "Catalogue"],
  ["settings", "Settings"],
];

const PAD_CHECK_MS = 4000;

/// The bar across the top: where to go, what is plugged in and the window's
/// own buttons. While a game runs it becomes the controls for that game, as
/// its picture covers everything below.
export function renderTitlebar(): HTMLElement {
  const bar = document.createElement("header");
  bar.className = "top";
  bar.setAttribute("data-tauri-drag-region", "");
  bar.innerHTML = `
    <div class="top-main" data-tauri-drag-region>
      <div class="wordmark" data-tauri-drag-region>${MARK}<span class="wide-only">Omoio</span></div>
      <nav class="places" aria-label="Places"></nav>
      <div class="top-actions" data-tauri-drag-region>
        <button class="top-pad" id="top-pad">${icon("pad")}<span class="wide-only top-pad-name"></span></button>
        <button class="btn top-btn" id="import-game" aria-label="Import game" title="Import game">${icon("plus")}<span class="wide-only">Import game</span></button>
        <button class="btn top-btn" id="tb-big-picture" aria-label="Big Picture" title="Big Picture: full screen, for a TV and a controller. View and Menu together open it too.">${icon("screen")}<span class="wide-only">Big Picture</span></button>
      </div>
    </div>
    <div class="top-win">
      <button class="tb-btn" id="tb-minimize" aria-label="Minimize">
        <svg viewBox="0 0 10 10"><path d="M0 5h10" stroke="currentColor" stroke-width="1.2"/></svg>
      </button>
      <button class="tb-btn" id="tb-maximize" aria-label="Maximize">
        <svg viewBox="0 0 10 10"><rect x="1" y="1" width="8" height="8" fill="none" stroke="currentColor" stroke-width="1.2"/></svg>
      </button>
      <button class="tb-btn close" id="tb-close" aria-label="Close">
        <svg viewBox="0 0 10 10"><path d="M1 1l8 8M9 1l-8 8" stroke="currentColor" stroke-width="1.2"/></svg>
      </button>
    </div>
  `;

  const places = bar.querySelector<HTMLElement>(".places")!;
  const buttons = PLACES.map(([view, label]) => {
    const button = document.createElement("button");
    button.className = "place";
    button.dataset.view = view;
    button.textContent = label;
    button.onclick = () => {
      if (view === "settings") return store.openSettings("general");
      // Library comes back to the game left open, and pressed there it goes
      // back to every game.
      if (view === "library" && store.get().view === view) store.setSelected(null);
      store.setView(view);
    };
    places.appendChild(button);
    return button;
  });

  const win = getCurrentWindow();
  bar.querySelector<HTMLButtonElement>("#import-game")!.onclick = openImportSheet;
  bar.querySelector<HTMLButtonElement>("#tb-big-picture")!.onclick = () => void setBigPicture(true);
  bar.querySelector<HTMLButtonElement>("#tb-minimize")!.onclick = () => win.minimize();
  bar.querySelector<HTMLButtonElement>("#tb-maximize")!.onclick = () => win.toggleMaximize();
  bar.querySelector<HTMLButtonElement>("#tb-close")!.onclick = () => win.close();

  watchPads(bar.querySelector<HTMLButtonElement>("#top-pad")!);

  const normal = bar.querySelector<HTMLElement>(".top-main")!;
  // Drawn once for a game and left alone, so what it says of a problem and
  // the time played aren't lost to the next change of anything else.
  let playingBar: HTMLElement | null = null;
  let playingId: string | null = null;
  let hasFigures = false;
  store.subscribe(({ view, playing, games }) => {
    if ((playing?.title_id ?? null) !== playingId) {
      playingId = playing?.title_id ?? null;
      playingBar?.remove();
      playingBar = playing && renderPlayingBar(playing);
      if (playingBar) normal.after(playingBar);
      normal.classList.toggle("gone", playing !== null);
    }
    // A place that would be empty is left out.
    const empty: Partial<Record<ViewId, boolean>> = {
      skylanders: !hasFigures && !games?.some((game) => game.toy === "skylanders"),
      trophies: !games?.some((game) => game.console === "ps3"),
    };
    for (const button of buttons) {
      const place = button.dataset.view as ViewId;
      button.classList.toggle("gone", empty[place] === true && view !== place);
      const here = place === "settings" ? isSettings(view) : place === view;
      if (here) button.setAttribute("aria-current", "page");
      else button.removeAttribute("aria-current");
    }
  });

  // Figures kept from a game that has left the library are still shown.
  void figures()
    .then((saved) => {
      hasFigures = saved.length > 0;
      store.redraw();
    })
    .catch(() => {});

  return bar;
}

/// Shows the first pad plugged in. Nothing is read while a game runs or Big
/// Picture is up, as this button is off the screen then. What is found stays
/// here: in the store it would redraw the page underneath each time.
function watchPads(button: HTMLButtonElement): void {
  const name = button.querySelector<HTMLElement>(".top-pad-name")!;
  button.onclick = () => store.setView("controller");
  const show = (found: string | undefined) => {
    const words = found ?? "No controller";
    name.textContent = words;
    button.title = found ? `${found}. Opens Controllers.` : "No controller. Opens Controllers.";
    button.setAttribute("aria-label", words);
    button.classList.toggle("none", !found);
  };
  const look = async () => {
    const { playing, bigPicture } = store.get();
    if (document.hidden || playing || bigPicture) return;
    const pads = await padsConnected().catch(() => []);
    show(pads[0]?.name);
  };
  show(undefined);
  void look();
  window.setInterval(look, PAD_CHECK_MS);
}
