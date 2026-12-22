import { CONSOLE_SHORT, type Game } from "../api";
import { fitCovers, pictureOf, showBehind } from "../components/art";
import { openGame } from "../components/detail";
import { openImportSheet } from "../components/importSheet";
import { libraryGames } from "../components/libraryRail";
import { PLAY, startsWith } from "../components/startGame";
import { playTimeText, whenLabel, whenText } from "../playTime";
import { store } from "../state";
import { emptyState, type View } from "./view";

function formatSize(bytes: number): string {
  if (bytes <= 0) return "";
  const gb = bytes / 1024 ** 3;
  return gb >= 1 ? `${gb.toFixed(1)} GB` : `${Math.round(bytes / 1024 ** 2)} MB`;
}

/// Under a minute is no play time worth a figure.
function playedFor(game: Game): string {
  return game.played_seconds < 60 ? "" : playTimeText(game.played_seconds);
}

function gameCard(game: Game, mixed: boolean): HTMLElement {
  const card = document.createElement("button");
  card.title = game.title;
  card.dataset.game = game.title_id;

  // Three states, and only one of them is a problem. A game with no files yet
  // is waiting to be imported; a game whose drive is out is fine and will come
  // back. Saying "Offline" for both would make the first look broken.
  const mark = !game.set_up
    ? `<span class="badge">Not set up</span>`
    : game.available
      ? ""
      : `<span class="badge warn">Offline</span>`;

  // A game owned on two consoles is in twice, often under the same cover, so
  // the console goes on the picture in a colour of its own, where the eye
  // lands before it reads the name.
  const consoleTag = mixed
    ? `<span class="console-tag ${game.console}">${CONSOLE_SHORT[game.console]}</span>`
    : "";

  // Dimmed either way: neither can be played right now.
  card.className = `card${game.set_up && game.available ? "" : " ghost"}`;
  // The pictures games have are wide, a dump's ICON0 and RAWG's art alike, so
  // the tile is wide and they fill it. The odd square one is shown whole.
  card.innerHTML = `
    <div class="art">
      ${pictureOf(game)}
      ${mark}
      ${consoleTag}
    </div>
    <div class="card-name"></div>
    <div class="card-facts">
      <span class="card-when">${game.last_played ? whenLabel(game.last_played) : "Not played yet"}</span>
      <span class="card-time">${playedFor(game)}</span>
    </div>
  `;
  // Set through textContent so a game's own title can never be markup.
  card.querySelector<HTMLElement>(".card-name")!.textContent = game.title;
  fitCovers(card);

  // Opens the game rather than starting it: what it is, whether it can run,
  // and a Play button live on its page.
  card.onclick = (event) => openGame(game.title_id, event);
  return card;
}

/// The game played last, ready to go on with. Kept while it stays the same
/// game, so what it says of a start that failed isn't lost to a new list.
let carryOn: { key: string; element: HTMLElement } | null = null;

function hero(game: Game): HTMLElement {
  const { rpcs3Version, firmwareVersion } = store.get();
  const key = JSON.stringify([game, rpcs3Version, firmwareVersion, new Date().toDateString()]);
  if (carryOn?.key === key) return carryOn.element;

  const element = document.createElement("div");
  element.innerHTML = `
    <section class="game-hero" aria-label="Carry on playing">
      <div class="hero-behind"></div>
      <div class="hero-art">${pictureOf(game)}</div>
      <div class="hero-words">
        <div class="hero-meta">Carry on playing</div>
        <h2 class="hero-name"></h2>
        <div class="hero-meta">
          <span>${CONSOLE_SHORT[game.console]}</span>
          <span>Played ${whenText(new Date(game.last_played * 1000))}</span>
          <span class="mono">${playedFor(game)}</span>
        </div>
        <div class="hero-go">
          <button class="play">${PLAY}</button>
          <button class="btn hero-open">Open game page</button>
        </div>
      </div>
    </section>
    <div class="start-says"><div class="note" role="status"></div></div>
  `;
  element.querySelector(".hero-name")!.textContent = game.title;
  showBehind(element.querySelector<HTMLElement>(".hero-behind")!, game);
  fitCovers(element.querySelector(".hero-art")!);
  startsWith(element.querySelector<HTMLButtonElement>(".play")!, element.querySelector<HTMLElement>(".note")!, game);
  element.querySelector<HTMLButtonElement>(".hero-open")!.onclick = (event) => openGame(game.title_id, event);
  carryOn = { key, element };
  return element;
}

/// What the page was drawn from, and the page. Handed back as it is while
/// nothing in it changed, so opening a game and coming back finds the same
/// tiles, scrolled and focused where they were.
let drawn: { from: unknown[]; view: View } | null = null;

export function renderLibrary(): View {
  const state = store.get();
  const from = [
    state.games,
    state.search,
    state.notice,
    state.libraryConsole,
    state.librarySort,
    state.rpcs3Version,
    state.firmwareVersion,
    new Date().toDateString(),
  ];
  if (!drawn || from.some((value, at) => value !== drawn!.from[at])) drawn = { from, view: draw() };
  return drawn.view;
}

function draw(): View {
  const { games, search, notice } = store.get();
  const content = document.createElement("div");
  const view: View = { title: "Library", subtitle: "", content, bare: true };

  // The library has not been read yet. Showing "No games yet" here would tell
  // someone with a shelf full of games that they have none, for a moment, every
  // time the window opens.
  if (games === undefined) return view;

  const { consoles, only, shown } = libraryGames();
  const query = search.trim();
  const page = document.createElement("div");
  page.className = "library";

  if (notice) {
    const banner = document.createElement("div");
    banner.className = "notice";
    banner.textContent = notice;
    content.appendChild(banner);
  }

  const last = games
    .filter((game) => game.last_played && game.available)
    .reduce<Game | null>((best, game) => (best && best.last_played >= game.last_played ? best : game), null);
  if (last && !query && !only) content.append(hero(last));

  if (games.length === 0) {
    const empty = emptyState("No games yet", "Import a game to add it to your library.");
    const button = document.createElement("button");
    button.className = "btn solid";
    button.textContent = "Import game";
    button.onclick = openImportSheet;
    empty.appendChild(button);
    page.append(empty);
  } else if (shown.length === 0) {
    page.append(emptyState(`No games match "${query}"`, "Try a different name or title ID."));
  } else {
    const head = document.createElement("div");
    head.className = "library-h";
    head.innerHTML = `<h1></h1><span class="view-sub"></span>`;
    head.querySelector("h1")!.textContent = only ? `${CONSOLE_SHORT[only]} games` : "All games";
    const size = formatSize(shown.reduce((sum, game) => sum + game.size_bytes, 0));
    head.querySelector(".view-sub")!.textContent = [
      `${shown.length} ${shown.length === 1 ? "game" : "games"}`,
      size,
    ]
      .filter(Boolean)
      .join(" · ");
    const grid = document.createElement("div");
    grid.className = "grid";
    // The console is only worth saying once there is more than one.
    grid.append(...shown.map((game) => gameCard(game, consoles.length > 1)));
    page.append(head, grid);
  }
  content.append(page);
  return view;
}
