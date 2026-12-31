import { sizeText } from "../sizeText";
import { CONSOLE_SHORT, EMULATOR_OF, launchGame, stopGame, useOpenGl, type Game } from "../api";
import { fitCovers, pictureOf, showBehind } from "../components/art";
import { openGame } from "../components/detail";
import { EMULATORS, installer } from "../components/emulatorInstall";
import { firmwareActions } from "../components/firmware";
import { openImportSheet } from "../components/importSheet";
import { libraryGames } from "../components/libraryRail";
import { modeLine } from "../components/modeLine";
import { button, row, section } from "../components/settingRow";
import { PLAY, startsWith } from "../components/startGame";
import { openJoin } from "../coop/screen";
import { JOIN } from "../coop/words";
import { playTimeText, lastLabel, whenText } from "../playTime";
import { isStarting, whileStarting } from "../starts";
import { store } from "../state";
import { emptyState, type View } from "./view";
import { plural, t } from "../language";

/// Under a minute is no play time worth a figure.
function playedFor(game: Game): string {
  return game.played_seconds < 60 ? "" : playTimeText(game.played_seconds);
}

/// Vulkan failed for this game, so it is put on OpenGL and started again.
function openGlButton(titleId: string): HTMLButtonElement {
  const button = document.createElement("button");
  button.className = "link-btn";
  button.textContent = t("Try OpenGL");
  button.onclick = async () => {
    button.disabled = true;
    try {
      await useOpenGl(titleId);
      await whileStarting(() => launchGame(titleId));
    } catch (err) {
      if (err !== "cancelled") store.setNotice(typeof err === "string" ? err : t("Couldn't start this game."));
    }
  };
  return button;
}

function closeButton(): HTMLButtonElement {
  const button = document.createElement("button");
  button.className = "link-btn";
  button.textContent = t("Close");
  button.onclick = () => store.setNotice(null);
  return button;
}

/// Stops a game that is starting. The notice goes once it has stopped.
function stopButton(title: string): HTMLButtonElement {
  const button = document.createElement("button");
  button.className = "link-btn";
  button.textContent = t("Stop {title}", { title });
  button.onclick = () => {
    button.disabled = true;
    button.textContent = t("Stopping…");
    void stopGame();
  };
  return button;
}

function gameCard(game: Game, mixed: boolean): HTMLElement {
  const card = document.createElement("button");
  card.title = game.title;
  card.dataset.game = game.title_id;

  // Three states, and only one of them is a problem. A game with no files yet
  // is waiting to be imported; a game whose drive is out is fine and will come
  // back. Saying "Offline" for both would make the first look broken.
  const mark = !game.set_up
    ? `<span class="badge">${t("Not set up")}</span>`
    : game.available
      ? ""
      : `<span class="badge warn">${t("Offline")}</span>`;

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
      <span class="card-when">${lastLabel(game, t("Not played yet"))}</span>
      ${playedFor(game) && `<span class="card-time">· ${playedFor(game)}</span>`}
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
/// game, so what it says of a start that failed isn't lost to a new list, and
/// kept as it is while that game is being started.
let carryOn: { titleId: string; key: string; element: HTMLElement } | null = null;

/// `waits` is when the card above asks for something the game needs, which is
/// then what to press first.
function hero(game: Game, setUp: boolean, waits: boolean): HTMLElement {
  const { rpcs3Version, firmwareVersion } = store.get();
  const key = JSON.stringify([game, setUp, waits, firmwareVersion === null && Boolean(rpcs3Version), new Date().toDateString()]);
  if (carryOn && (carryOn.key === key || (carryOn.titleId === game.title_id && isStarting()))) return carryOn.element;

  const element = document.createElement("div");
  element.innerHTML = `
    <section class="game-hero" aria-label="${t("Carry on playing")}">
      <div class="hero-behind"></div>
      <div class="hero-art">${pictureOf(game)}</div>
      <div class="hero-words">
        <div class="hero-meta">${t("Carry on playing")}</div>
        <h2 class="hero-name"></h2>
        <div class="hero-meta">
          <span>${CONSOLE_SHORT[game.console]}</span>
          <span>${t("Played {when}", { when: whenText(new Date(game.last_played * 1000)) })}</span>
          <span class="mono">${playedFor(game)}</span>
        </div>
        <div class="hero-go">
          <button class="play${waits ? " quiet" : ""}">${PLAY}</button>
          <button class="btn hero-open">${t("Open game page")}</button>
        </div>
      </div>
    </section>
    <div class="start-says"><div class="note" role="status"></div></div>
  `;
  element.querySelector(".hero-name")!.textContent = game.title;
  showBehind(element.querySelector<HTMLElement>(".hero-behind")!, game);
  fitCovers(element.querySelector(".hero-art")!);
  const play = element.querySelector<HTMLButtonElement>(".play")!;
  const press = startsWith(play, element.querySelector<HTMLElement>(".note")!, game, setUp);
  element.querySelector(".game-hero")!.after(modeLine(game, play, press));
  element.querySelector<HTMLButtonElement>(".hero-open")!.onclick = (event) => openGame(game.title_id, event);
  carryOn = { titleId: game.title_id, key, element };
  return element;
}

function installed(runs: string): boolean {
  return store.get().emulators?.some((one) => EMULATOR_OF[one.console] === runs && one.version) ?? false;
}

/// Whether `game` can't start before something is set up.
function waitsForSetUp(game: Game): boolean {
  return !installed(EMULATOR_OF[game.console]) || (game.console === "ps3" && store.get().firmwareVersion === null);
}

/// What still has to be there before a game can be played, or null when
/// nothing is missing. The emulators are asked about at start, and until they
/// answer there is nothing to say. `leads` when nothing else on the page is
/// to be pressed first.
function setUpCard(games: Game[], leads: boolean): HTMLElement | null {
  const { emulators, firmwareVersion } = store.get();
  if (!emulators) return null;
  const rows: HTMLElement[] = [];

  for (const { console: kind, needIt } of EMULATORS) {
    const name = EMULATOR_OF[kind];
    if (installed(name) || !games.some((game) => EMULATOR_OF[game.console] === name)) continue;
    const get = row(name, needIt);
    get.right.append(installer(kind, t("Install")));
    rows.push(get.row);
  }
  if (games.length === 0 && !EMULATORS.some((one) => installed(EMULATOR_OF[one.console]))) {
    const choose = row(t("An emulator"), t("Pick the consoles you want to play, and Omoio gets the emulator for each."));
    choose.right.append(button(t("Choose emulators"), () => store.setView("emulators")));
    rows.push(choose.row);
  }
  if (
    installed("RPCS3") &&
    firmwareVersion === null &&
    (games.length === 0 || games.some((game) => game.console === "ps3"))
  ) {
    const firmware = row(t("PS3 firmware"), t("PS3 games need it, free from Sony. Omoio installs it from your Downloads folder, and opens Sony's page if it isn't there yet."));
    firmware.right.append(firmwareActions());
    rows.push(firmware.row);
  }
  // With only a game missing, the page itself says so.
  if (rows.length === 0) return null;
  if (games.length === 0) {
    const first = row(t("Your first game"), t("A folder, a disc image, a decrypted 3DS game, or a .7z or .zip archive."));
    first.right.append(button(t("Import game"), openImportSheet));
    rows.push(first.row);
  }
  // What comes first is the one to press.
  const next = rows[0].querySelector(".small-btn");
  if (next && leads) next.className = "btn solid";
  const card = section(t("Finish setting up"), ...rows);
  card.classList.add("set-up");
  card.classList.toggle("alone", games.length === 0);
  return card;
}

/// What the page was drawn from, and the page. Handed back as it is while
/// nothing in it changed, so opening a game and coming back finds the same
/// tiles, scrolled and focused where they were. Not with something left to set
/// up: how far an install has come is only followed while it is on screen.
let drawn: { from: unknown[]; view: View } | null = null;

export function renderLibrary(): View {
  const state = store.get();
  const from = [
    state.games,
    state.search,
    state.notice,
    state.noticeOpenGl,
    state.noticeStop,
    state.libraryConsole,
    state.librarySort,
    // Only what the page says of them. Their answers come one by one while
    // Omoio starts, and each would draw every tile again.
    state.firmwareVersion === null,
    state.firmwareVersion === null && Boolean(state.rpcs3Version),
    state.emulators,
    state.games?.length === 0 && state.joining,
    new Date().toDateString(),
  ];
  const stale = drawn && !drawn.view.content.isConnected && drawn.view.content.querySelector(".set-up");
  if (!drawn || stale || from.some((value, at) => value !== drawn!.from[at])) drawn = { from, view: draw() };
  return drawn.view;
}

function draw(): View {
  const { games, search, notice, noticeOpenGl, noticeStop } = store.get();
  const content = document.createElement("div");
  const view: View = { title: t("Library"), subtitle: "", content, bare: true };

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
    banner.setAttribute("role", "status");
    banner.textContent = notice;
    if (noticeOpenGl) banner.append(" ", openGlButton(noticeOpenGl));
    // That one goes by itself once the game has started or stopped.
    if (noticeStop) banner.append(" ", stopButton(noticeStop));
    else banner.append(" ", closeButton());
    content.appendChild(banner);
  }

  const last = games
    .filter((game) => game.last_played && game.available)
    .reduce<Game | null>((best, game) => (best && best.last_played >= game.last_played ? best : game), null);
  const waits = last !== null && waitsForSetUp(last);
  const setUp = query || only ? null : setUpCard(games, !last || waits);
  if (setUp) content.append(setUp);
  if (last && !query && !only) content.append(hero(last, setUp !== null, setUp !== null && waits));

  if (games.length === 0) {
    if (setUp) return view;
    const empty = emptyState(t("No games yet"), t("Import a game to add it to your library."));
    const first = document.createElement("button");
    first.className = "btn solid";
    first.textContent = t("Import game");
    first.onclick = openImportSheet;
    empty.append(first);
    if (store.get().joining) {
      const join = document.createElement("button");
      join.className = "btn";
      join.textContent = JOIN;
      join.onclick = openJoin;
      empty.append(" ", join);
    }
    page.append(empty);
  } else if (games.length === 1 && last && !query) {
    // It has the whole page above to itself.
    return view;
  } else if (shown.length === 0) {
    page.append(emptyState(t("No games match \"{query}\"", { query }), t("Try a different name or title ID.")));
  } else {
    const head = document.createElement("div");
    head.className = "library-h";
    head.innerHTML = `<h1></h1><span class="view-sub"></span>`;
    head.querySelector("h1")!.textContent = only ? t("{only} games", { only: CONSOLE_SHORT[only] }) : t("All games");
    // What a game took before its files went is no room it takes now.
    const size = sizeText(shown.reduce((sum, game) => sum + (game.available || game.drive_away ? game.size_bytes : 0), 0));
    head.querySelector(".view-sub")!.textContent = [
      query ? plural(shown.length, "1 match", "{n} matches") : plural(shown.length, "1 game", "{n} games"),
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
