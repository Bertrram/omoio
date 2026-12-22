import { convertFileSrc } from "@tauri-apps/api/core";
import { CONSOLE_SHORT, launchGame, stopGame, useOpenGl, type Console, type Game } from "../api";
import { fitCovers, placeholderArt } from "../components/art";
import { rawgCredit } from "../components/rawgCredit";
import { openImportSheet } from "../components/importSheet";
import { byPlay, type LibrarySort } from "../playTime";
import { whileStarting } from "../starts";
import { store } from "../state";
import { chips, emptyState, type View } from "./view";

function formatSize(bytes: number): string {
  if (bytes <= 0) return "";
  const gb = bytes / 1024 ** 3;
  return gb >= 1 ? `${gb.toFixed(1)} GB` : `${Math.round(bytes / 1024 ** 2)} MB`;
}

/// Vulkan failed for this game, so it is put on OpenGL and started again.
function openGlButton(titleId: string): HTMLButtonElement {
  const button = document.createElement("button");
  button.className = "link-btn";
  button.textContent = "Try OpenGL";
  button.onclick = async () => {
    button.disabled = true;
    try {
      await useOpenGl(titleId);
      await whileStarting(() => launchGame(titleId));
    } catch (err) {
      if (err !== "cancelled") store.setNotice(typeof err === "string" ? err : "Couldn't start this game.");
    }
  };
  return button;
}

/// Stops a game that is starting. The notice goes once it has stopped.
function stopButton(title: string): HTMLButtonElement {
  const button = document.createElement("button");
  button.className = "link-btn";
  button.textContent = `Stop ${title}`;
  button.onclick = () => {
    button.disabled = true;
    button.textContent = "Stopping…";
    void stopGame();
  };
  return button;
}

function gameCard(game: Game, mixed: boolean, selected: boolean): HTMLElement {
  const card = document.createElement("button");
  card.title = game.title;

  // The pictures games have are wide: a dump's ICON0 is 320x176 and RAWG's
  // art is landscape too. So the tile is wide and the picture fills it,
  // where a portrait tile left a letterbox around every one of them. The
  // odd square one is shown whole instead (fitCovers).
  const art = game.cover
    ? `<img class="cover" src="${convertFileSrc(game.cover)}" alt="" loading="lazy">`
    : placeholderArt(game.title_id, game.title);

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
  card.className = `card${game.set_up && game.available ? "" : " ghost"}${selected ? " on" : ""}`;
  card.innerHTML = `
    <div class="art">
      ${art}
      ${mark}
      ${consoleTag}
    </div>
    <div class="card-name"></div>
    <div class="meta">
      <span class="id"></span>
      <span>${game.set_up ? formatSize(game.size_bytes) : "no files yet"}</span>
    </div>
  `;
  // Set through textContent so a game's own title or id can never be markup.
  card.querySelector<HTMLElement>(".card-name")!.textContent = game.title;
  card.querySelector<HTMLElement>(".id")!.textContent = game.title_id;
  fitCovers(card);

  // Opens the game rather than starting it: what it is, whether it can run,
  // and a Play button live in the panel.
  card.onclick = () => store.setSelected(game.title_id);
  return card;
}

export function renderLibrary(): View {
  const { games, search, notice, noticeOpenGl, noticeStop, selected, libraryConsole, librarySort } = store.get();

  // The library has not been read yet. Showing "No games yet" here would tell
  // someone with a shelf full of games that they have none, for a moment, every
  // time the window opens.
  if (games === undefined) {
    return { title: "Library", subtitle: "", content: document.createElement("div") };
  }

  // In the same order every time, whichever game came in first.
  const consoles = (Object.keys(CONSOLE_SHORT) as Console[]).filter((kind) =>
    games.some((game) => game.console === kind)
  );
  // The console is only worth saying once there is more than one.
  const mixed = consoles.length > 1;
  // A console picked earlier whose last game has gone shows every game again,
  // rather than an empty library with no way back to the others.
  const only = libraryConsole && consoles.includes(libraryConsole) ? libraryConsole : null;

  const query = search.trim().toLowerCase();
  const shown = games.filter(
    (g) =>
      (!only || g.console === only) &&
      (!query || g.title.toLowerCase().includes(query) || g.title_id.toLowerCase().includes(query))
  );
  shown.sort(byPlay(librarySort));

  const content = document.createElement("div");

  if (notice) {
    const banner = document.createElement("div");
    banner.className = "notice";
    banner.textContent = notice;
    if (noticeOpenGl) banner.append(" ", openGlButton(noticeOpenGl));
    if (noticeStop) banner.append(" ", stopButton(noticeStop));
    content.appendChild(banner);
  }

  const bar = document.createElement("div");
  bar.className = "filter-bar";
  if (mixed) {
    const options: [Console | null, string][] = [
      [null, "All"],
      ...consoles.map((kind): [Console, string] => [kind, CONSOLE_SHORT[kind]]),
    ];
    bar.appendChild(chips("Console", options, only, (kind) => store.setLibraryConsole(kind)));
  }
  if (games.length > 1) {
    const sorts: [LibrarySort, string][] = [
      ["usual", "Added"],
      ["last", "Last played"],
      ["most", "Most played"],
    ];
    bar.appendChild(chips("Sort", sorts, librarySort, (sort) => store.setLibrarySort(sort)));
    content.appendChild(bar);
  }

  if (games.length === 0) {
    const empty = emptyState("No games yet", "Import a game to add it to your library.");
    const button = document.createElement("button");
    button.className = "small-btn";
    button.textContent = "Import game";
    button.style.marginTop = "14px";
    button.onclick = openImportSheet;
    empty.appendChild(button);
    content.appendChild(empty);
  } else if (shown.length === 0) {
    content.appendChild(
      emptyState(`No games match "${search.trim()}"`, "Try a different name or title ID.")
    );
  } else {
    const grid = document.createElement("div");
    grid.className = "grid";
    shown.forEach((game) => grid.appendChild(gameCard(game, mixed, game.title_id === selected)));
    content.appendChild(grid);
    if (shown.some((game) => game.cover_source === "rawg")) content.appendChild(rawgCredit());
  }

  const total = games.reduce((sum, g) => sum + g.size_bytes, 0);
  const subtitle =
    games.length === 0
      ? "0 games"
      : `${games.length} ${games.length === 1 ? "game" : "games"}${total > 0 ? ` · ${formatSize(total)}` : ""}`;

  return { title: "Library", subtitle, content };
}
