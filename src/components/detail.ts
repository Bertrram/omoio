import { convertFileSrc } from "@tauri-apps/api/core";
import { open } from "@tauri-apps/plugin-dialog";
import {
  addToLibrary,
  findGame,
  figurePictures,
  gameCompatibility,
  communityPacks,
  gameSaves,
  gameSettings,
  gameTrophies,
  gameUpdates,
  listGames,
  padsHeld,
  portalButton,
  refreshCompatibility,
  getFigurePictures,
  onFigurePictures,
  removeGame,
  revealFolder,
  setPortalButton,
  stopFigurePictures,
  CONSOLE_SHORT,
  EMULATOR_OF,
  type Game,
  type Played,
  type Toy,
  type UsedSkylander,
} from "../api";
import { fitCovers, pictureOf, placeholderArt, showBehind } from "./art";
import { icon as barIcon } from "./icons";
import { nameOf } from "./padNames";
import type { CatalogueSelection } from "../state";
import { openGameSettings } from "./gameSettingsSheet";
import { openImportSheet } from "./importSheet";
import { rawgCredit } from "./rawgCredit";
import { knownCover } from "./catalogueCovers";
import { openPacks, packCount } from "./packsSheet";
import { openSaves } from "./savesSheet";
import { PLAY, startsWith } from "./startGame";
import { openTrophies, TROPHIES_WAITING, trophyPicture, trophyProgress } from "./trophiesSheet";
import { openUpdates } from "./updatesSheet";
import { playTimeText, whenLabel } from "../playTime";
import { skylanderElement, skylanderFacts, skylanderNote, skylanderPicture, skylanderUpgrades } from "../skylanders";
import { store, type AppState } from "../state";

function formatSize(bytes: number): string {
  if (bytes <= 0) return "unknown";
  const gb = bytes / 1024 ** 3;
  return gb >= 1 ? `${gb.toFixed(1)} GB` : `${Math.round(bytes / 1024 ** 2)} MB`;
}

function row(label: string, value: string, tone = ""): string {
  return `<div class="row"><span class="row-k">${label}</span><span class="row-v ${tone}">${value}</span></div>`;
}

/// Line icons for the page's rows, on the same 16-unit grid as icons.ts.
const ICON = {
  version: '<path d="M13.5 8a5.5 5.5 0 1 1-1.9-4.2M13 2v3.5h-3.5"/>',
  saves: '<path d="M3 2.5h7.8l2.7 2.7v8.3H3z"/><path d="M5.5 2.5v3h4.5v-3M5.3 13.5V9.5h5.4v4"/>',
  trophies: '<path d="M5 2.5h6v4a3 3 0 0 1-6 0zM5 4H2.8c0 2.2.9 3.4 2.6 3.6M11 4h2.2c0 2.2-.9 3.4-2.6 3.6M8 9.5v4M5.5 13.5h5"/>',
  settings:
    '<path d="M2.5 4.5h1.4M7.1 4.5h6.4M2.5 8h5.9M11.6 8h1.9M2.5 11.5h2.4M8.1 11.5h5.4"/><circle cx="5.5" cy="4.5" r="1.6"/><circle cx="10" cy="8" r="1.6"/><circle cx="6.5" cy="11.5" r="1.6"/>',
  packs: '<rect x="1.6" y="5.7" width="12.8" height="4.6" rx="2.3" transform="rotate(-45 8 8)"/><path d="M6.6 6.6l2.8 2.8"/>',
  portal: '<ellipse cx="8" cy="6.5" rx="5.5" ry="2.3"/><path d="M2.5 6.5v3c0 1.3 2.5 2.3 5.5 2.3s5.5-1 5.5-2.3v-3"/>',
  pictures: '<rect x="2" y="3" width="12" height="10" rx="1.5"/><circle cx="6" cy="6.5" r="1.2"/><path d="M2.5 12l3.5-3.5 2.5 2.5 2-2 3 3"/>',
  folder: '<path d="M2 4.5a1 1 0 0 1 1-1h3l1.5 1.5H13a1 1 0 0 1 1 1V12a1 1 0 0 1-1 1H3a1 1 0 0 1-1-1z"/>',
  remove: '<circle cx="8" cy="8" r="5.8"/><path d="M5.4 8h5.2"/>',
  chevron: '<path d="M6 3.5L10.5 8 6 12.5"/>',
};

function icon(paths: string, className = "d-ico"): string {
  return `<svg class="${className}" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round">${paths}</svg>`;
}

/// A row's name, and under it what pressing it is for.
function rowWords(label: string, hint = ""): string {
  return `<span class="d-words"><span class="d-row-k">${label}</span>${hint ? `<span class="d-row-h">${hint}</span>` : ""}</span>`;
}

/// A row that opens a sheet, with where things stand on its right.
function listRow(id: string, paths: string, label: string, hint?: string): string {
  return `<button class="d-row" id="detail-${id}">${icon(paths)}${rowWords(label, hint)}<span class="d-row-v"></span>${icon(ICON.chevron, "d-chev")}</button>`;
}

/// For a game played in Omoio, the line under its list's rating. The rating
/// stays, since anyone can look it up; this says why it plays well all the
/// same. The same on a library game's page and a catalogue listing's.
function playedNote(played: Played): HTMLElement {
  const note = document.createElement("div");
  note.className = "note plain";
  const mark = document.createElement("span");
  mark.className = "status go tiny";
  mark.textContent = played.label;
  note.append(mark, " ", played.reason);
  return note;
}

/// The words of a game's toy menu card, by its toy. `pick` is the last of its
/// three steps and `about` the rest of what there is to know.
const MENU_CARD: Record<Toy, { name: string; pick: string; about: string; pictures: string }> = {
  skylanders: {
    name: "portal menu",
    pick: "Pick a Skylander. It goes on the portal and is saved.",
    pictures: "Each figure's own picture, read from your copy of the game",
    about:
      "Skylanders games need a toy portal, and the emulator pretends one is plugged in. Tab on the keyboard opens and closes the menu too, and so does Portal menu in the bar over the game. Characters are under their element, with items and adventure packs beside them. What you pick keeps its progress, and several can be on at once. It all works with the pad. The home button is the best choice, since games don't use it.",
  },
  infinity: {
    name: "base menu",
    pick: "Pick a character, a play set or a power disc. It goes where it fits on the base and is saved.",
    pictures: "Each character's and Power Disc's own picture, read from your copy of the game",
    about:
      "Disney Infinity games need an Infinity Base, and the emulator pretends one is plugged in. Tab on the keyboard opens and closes the menu too, and so does Base menu in the bar over the game. What you pick keeps its progress. It all works with the pad. The same button opens the portal menu in a Skylanders game. The home button is the best choice, since games don't use it.",
  },
  toypad: {
    name: "Toy Pad menu",
    pick: "Pick a minifigure and the place it goes on. Move it to another pad when the game asks.",
    pictures: "Each minifigure's and vehicle's own picture, read from your copy of the game",
    about:
      "LEGO Dimensions games need a Toy Pad, and the emulator pretends one is plugged in. Tab on the keyboard opens and closes the menu too, and so does Toy Pad menu in the bar over the game. For a vehicle or gadget, put a Blank Tag on the centre pad and build it in the game, which writes it to the tag. It all works with the pad. The same button opens the portal menu in a Skylanders game. The home button is the best choice, since games don't use it.",
  },
};

/// What to press when a Wii game asks you to move the remote.
const WII_MOVES = "When a Wii game asks you to move the remote, press RB to shake it or RT to push it forward.";

/// The library game whose page is open, if one is.
export function gameOnPage({ view, selected, playing, games }: AppState): Game | undefined {
  if (view !== "library" || playing) return undefined;
  return games?.find((game) => game.title_id === selected);
}

let slidesIn = false;

/// Opens a game's page from a tile. With the pointer it slides up into
/// place; from the keyboard, which is quicker still, it is there at once.
export function openGame(titleId: string, { detail }: MouseEvent): void {
  slidesIn = detail > 0;
  store.setSelected(titleId);
  slidesIn = false;
}

/// A game's own page, in place of the library's tiles. Drawn again only when
/// something about the game changed, so the page keeps its scroll and its
/// focus while the rest of Omoio goes on.
export function renderGamePage(): HTMLElement {
  const page = document.createElement("div");
  page.className = "game-page gone";
  page.innerHTML = `
    <section class="game-hero">
      <div class="hero-behind"></div>
      <div class="hero-art"></div>
      <div class="hero-words"></div>
    </section>
    <div class="game-body"></div>
  `;
  const behind = page.querySelector<HTMLElement>(".hero-behind")!;
  const art = page.querySelector<HTMLElement>(".hero-art")!;
  const words = page.querySelector<HTMLElement>(".hero-words")!;
  const body = page.querySelector<HTMLElement>(".game-body")!;

  let open: Game | undefined;
  let drawn = "";
  store.subscribe((state) => {
    const game = gameOnPage(state);
    const last = open;
    open = game;
    page.classList.toggle("gone", !game);
    if (!game) {
      // Back to every game, on the tile this one was opened from. Pressing
      // the rail's "All games" leaves the focus there instead. The tiles are
      // on show again once every part of the window has heard.
      if (last && state.view === "library" && !state.playing) {
        queueMicrotask(() => {
          const at = document.activeElement;
          if (at !== document.body && !page.contains(at)) return;
          document.querySelector<HTMLElement>(`.card[data-game="${CSS.escape(last.title_id)}"]`)?.focus();
        });
      }
      return;
    }

    const from = JSON.stringify([game, state.rpcs3Version, state.firmwareVersion, new Date().toDateString()]);
    if (from !== drawn) {
      const another = !drawn || JSON.parse(drawn)[0].title_id !== game.title_id;
      drawn = from;
      const focused = page.contains(document.activeElement) ? document.activeElement!.id : "";
      const { scrollTop } = page;
      fill(body, words, game);
      if (another) {
        showBehind(behind, game);
        art.innerHTML = pictureOf(game);
        fitCovers(art);
      }
      page.scrollTop = another ? 0 : scrollTop;
      if (focused) document.getElementById(focused)?.focus({ preventScroll: true });
    }
    if (last) return;
    body.classList.toggle("enter", slidesIn);
    // The tile that was pressed is off the screen now. Someone going down
    // the rail stays in it.
    if (!document.activeElement?.closest(".rail")) {
      words.querySelector<HTMLElement>(".hero-name")!.focus({ preventScroll: true });
    }
  });
  return page;
}

function fill(body: HTMLElement, words: HTMLElement, game: Game): void {
  const offers = game.features;
  words.innerHTML = `
    <h1 class="hero-name" tabindex="-1"></h1>
    <div class="hero-meta">
      <span>${CONSOLE_SHORT[game.console]}</span>
      <span class="mono">${game.title_id}</span>
      <span class="mono">${game.size_bytes > 0 ? formatSize(game.size_bytes) : ""}</span>
      <span class="mono" id="detail-version"></span>
      <span class="status gone" id="detail-compat-badge"></span>
    </div>
  `;
  // Set through textContent so a game's own name is never treated as markup.
  words.querySelector<HTMLElement>(".hero-name")!.textContent = game.title;
  // A game without an update list has its version nowhere else.
  words.querySelector<HTMLElement>("#detail-version")!.textContent =
    !offers.updates && game.version ? `version ${game.version}` : "";

  body.innerHTML = `
    <div class="playbar">
      <button class="play" id="detail-play">${PLAY}</button>
      <div class="fact"><span class="fact-k">Last played</span><span class="fact-v">${game.last_played ? whenLabel(game.last_played) : "Not yet"}</span></div>
      <div class="fact${game.last_played ? "" : " gone"}"><span class="fact-k">Play time</span><span class="fact-v mono">${playTimeText(game.played_seconds)}</span></div>
      <div class="fact gone" id="detail-trophies-fact"><span class="fact-k">Trophies</span><span class="fact-v mono"></span></div>
      <div class="playbar-end">
        <button class="btn" id="detail-settings-top">${barIcon("settings")}Game settings</button>
        <button class="btn" id="detail-controls">${barIcon("pad")}Controls</button>
      </div>
    </div>
    <div class="start-says"><div class="note" id="detail-note" role="status"></div></div>
    <div class="game-cols">
      <div>
        <section class="set-card gone" id="detail-portal">
          <h2 class="card-h">${icon(ICON.portal)}<span id="detail-portal-h"></span></h2>
          <div class="note plain gone" id="detail-no-portal"></div>
          <div class="note plain gone" id="detail-figures"></div>
          <div class="gone" id="detail-menu">
            <ol class="steps">
              <li>Press Play and wait for the game to ask for a figure.</li>
              <li>Press <span class="d-key menu-key"></span> on the pad, or <span class="d-key">Insert</span> on the keyboard.</li>
              <li id="detail-portal-pick"></li>
            </ol>
            <div class="d-list">
              <button class="d-row" id="detail-portal-button">
                ${barIcon("pad")}${rowWords("Button that opens it", "The same one in every toy game. Press here, then the button you want.")}<span class="d-key menu-key"></span>
              </button>
              <button class="d-row" id="detail-pictures">
                ${icon(ICON.pictures)}${rowWords("Figure pictures", " ")}<span class="d-row-v"></span>
                <span class="d-row-bar gone"><span class="d-row-fill"></span></span>
              </button>
            </div>
            <div class="note plain" id="detail-pictures-note" role="status"></div>
            <div class="note plain">If Windows' Game Bar opens instead, switch off its controller button in Windows Settings, under Gaming, Xbox Game Bar.</div>
            <details class="more"><summary></summary><p id="detail-portal-about"></p></details>
          </div>
        </section>
        <section class="set-card" id="detail-list-card">
          <h2 class="card-h">This game</h2>
          <div class="d-list" id="detail-list">
            ${listRow("settings", ICON.settings, "Game settings", "Picture, sound and speed, for this game only")}
            ${listRow("packs", ICON.packs, "Community packs", "Fixes and extras other players made")}
            ${listRow("update", ICON.version, "Game version", "Look for official updates")}
            ${listRow("saves", ICON.saves, "Saved games", "Copy them, or put a copy back")}
          </div>
          <div class="note plain" id="detail-list-note" role="status"></div>
        </section>
      </div>
      <div>
        <section class="set-card gone" id="detail-trophies">
          <h2 class="card-h"><span>Trophies</span><button class="link-btn" id="detail-trophies-all">See all</button></h2>
          <div class="card-b"></div>
        </section>
        <section class="set-card gone" id="detail-runs">
          <h2 class="card-h">How well it runs</h2>
          <div class="card-b">
            <div class="note plain gone" id="detail-compat">
              <span id="detail-compat-note"></span>
              <button class="link-btn gone" id="detail-compat-get"></button>
            </div>
            <div class="note plain gone" id="detail-wii-moves"></div>
          </div>
        </section>
        <section class="set-card">
          <div class="d-list">
            <button class="d-row" id="detail-reveal">${icon(ICON.folder)}${rowWords("Show files")}</button>
            <button class="d-row" id="detail-remove">${icon(ICON.remove)}${rowWords("Remove from library", game.set_up ? "The game's files stay where they are" : "")}</button>
          </div>
        </section>
      </div>
    </div>
  `;

  const note = body.querySelector<HTMLElement>("#detail-note")!;
  const play = body.querySelector<HTMLButtonElement>("#detail-play")!;
  const list = body.querySelector<HTMLElement>("#detail-list-card")!;
  const listNote = body.querySelector<HTMLElement>("#detail-list-note")!;
  const reveal = body.querySelector<HTMLButtonElement>("#detail-reveal")!;
  const valueOf = (id: string) => body.querySelector<HTMLElement>(`#detail-${id} .d-row-v`)!;

  // Only what this game's emulator can do. A row with nothing behind it is
  // left out rather than shown as a button that does nothing.
  for (const [on, id] of [
    [offers.updates, "update"],
    [offers.saves, "saves"],
    [offers.settings, "settings"],
    [offers.packs, "packs"],
  ] as const) {
    if (!on) body.querySelector(`#detail-${id}`)?.classList.add("gone");
  }
  if (!offers.updates && !offers.saves && !offers.settings && !offers.packs) list.classList.add("gone");
  const settingsTop = body.querySelector<HTMLButtonElement>("#detail-settings-top")!;
  const controls = body.querySelector<HTMLButtonElement>("#detail-controls")!;
  settingsTop.classList.toggle("gone", !offers.settings || !game.set_up);
  controls.classList.toggle("gone", !game.set_up);
  controls.onclick = () => {
    store.setControllerScope(game.title_id);
    store.setView("controller");
  };

  if (!game.set_up) {
    // Noted from the catalogue and never imported. It says what to do and
    // gives you the way to do it, rather than reporting a fault.
    note.textContent = "Import this game's files to play it.";
    const importIt = document.createElement("button");
    importIt.className = "btn solid";
    importIt.textContent = "Import game";
    importIt.onclick = openImportSheet;
    note.after(importIt);

    // Nothing about a version, saves or the emulator means anything until
    // the files are here. How well it runs still does: it says whether this
    // is worth setting up at all. Remove stays, since taking the note back
    // off the list has to stay possible.
    list.classList.add("gone");
    reveal.classList.add("gone");
  } else if (!game.available) {
    // Players were told to reconnect a drive with nothing unplugged that
    // they knew of, so the page says where Omoio looked, and takes the game
    // where it is now instead of a second import.
    note.textContent = game.looked_in
      ? `Omoio can't find this game on ${game.looked_in}. Reconnect that drive, or show Omoio where the game is now.`
      : "Omoio can't find this game. Reconnect its drive, or show Omoio where the game is now.";
    reveal.classList.add("gone");
    const findIt = document.createElement("button");
    findIt.className = "btn solid";
    findIt.textContent = "Find game";
    findIt.onclick = async () => {
      // A disc image or a .wua is one file; any other game is its folder.
      // A folder may have a dot in its name ("Spyro.USA"), so only the
      // endings of the one-file games Omoio imports count.
      const oneFile = /\.(iso|wua|wud|wux|rvz|wbfs|gcz|ciso|wia|gcm|tgc)$/i.test(game.path);
      const picked = await open({ directory: !oneFile, multiple: false, title: "Show Omoio where this game is" });
      if (typeof picked !== "string") return;
      findIt.disabled = true;
      try {
        await findGame(game.title_id, picked);
        store.setGames(await listGames());
      } catch (err) {
        note.textContent = typeof err === "string" ? err : "Couldn't find this game there.";
        findIt.disabled = false;
      }
    };
    note.after(findIt);
  }

  const runs = body.querySelector<HTMLElement>("#detail-runs")!;

  // A pad has no motion, so the moves a Wii game asks of the remote are on
  // buttons (backends/dolphin/controllers.rs, `WII`). Said for every Wii
  // game, since a game asking for one shows only the remote, not a button.
  if (game.console === "wii") {
    const moves = body.querySelector<HTMLElement>("#detail-wii-moves")!;
    moves.textContent = WII_MOVES;
    moves.classList.remove("gone");
    runs.classList.remove("gone");
  }

  reveal.onclick = async () => {
    try {
      await revealFolder(game.path);
    } catch {
      listNote.textContent = "Couldn't open the game's folder.";
    }
  };

  // The toy's own card: how its menu is used, or why there is none.
  const card = body.querySelector<HTMLElement>("#detail-portal")!;
  const menu = MENU_CARD[game.toy ?? "skylanders"];
  body.querySelector<HTMLElement>("#detail-portal-h")!.textContent = menu.name[0].toUpperCase() + menu.name.slice(1);

  // A game played with a toy says when the toy's menu doesn't work in it,
  // and which version it works in, since without figures on the toy it
  // can't be played. A Skylanders game's line is its own.
  const menuNote = game.portal_note ?? game.toy_note;
  if (menuNote) {
    const noPortal = body.querySelector<HTMLElement>("#detail-no-portal")!;
    noPortal.textContent = menuNote;
    noPortal.classList.remove("gone");
    card.classList.remove("gone");
  }
  if (game.figures_note) {
    const figures = body.querySelector<HTMLElement>("#detail-figures")!;
    figures.textContent = game.figures_note;
    figures.classList.remove("gone");
    card.classList.remove("gone");
  }

  // The button that opens the toy's menu over the game, the portal menu over
  // a Skylanders game, shown only for a game the menu works in. One button
  // opens every toy's menu, so each game's page sets the same one.
  if (game.toy_menu && game.set_up) {
    card.classList.remove("gone");
    body.querySelector("#detail-menu")!.classList.remove("gone");
    body.querySelector<HTMLElement>("#detail-portal-pick")!.textContent = menu.pick;
    body.querySelector<HTMLElement>("#detail-portal-about")!.textContent = menu.about;
    body.querySelector<HTMLElement>("#detail-menu summary")!.textContent = `More about the ${menu.name}`;
    const keyRow = body.querySelector<HTMLButtonElement>("#detail-portal-button")!;
    const key = keyRow.querySelector<HTMLElement>(".d-key")!;
    const picturesNote = body.querySelector<HTMLElement>("#detail-pictures-note")!;
    // Only for a game whose figures' pictures Omoio can read.
    if (!game.figure_pictures) body.querySelector("#detail-pictures")!.classList.add("gone");

    const label = (place: string) => (place === "Guide" ? "Home" : nameOf("generic", place));
    const showKey = async () => {
      const name = label(await portalButton());
      for (const shown of body.querySelectorAll(".menu-key")) shown.textContent = name;
    };
    void showKey();

    // Waits a few seconds for a press on any pad. A stick pushed a little
    // is not a press, so a pad resting off centre never records.
    let recording = false;
    keyRow.onclick = async () => {
      if (recording) return;
      recording = true;
      key.classList.add("on");
      key.textContent = "Press a button…";
      const down = new Set(await padsHeld());
      const until = Date.now() + 6000;
      let pressed: string | undefined;
      while (!pressed && Date.now() < until) {
        await new Promise((resolve) => setTimeout(resolve, 60));
        const now = await padsHeld();
        pressed = now.find((input) => !down.has(input) && !/^(LS|RS) [XY][+-]$/.test(input));
        for (const input of [...down]) if (!now.includes(input)) down.delete(input);
      }
      if (pressed) {
        try {
          await setPortalButton(pressed);
        } catch (err) {
          picturesNote.textContent = typeof err === "string" ? err : "Couldn't save that button.";
        }
      }
      recording = false;
      key.classList.remove("on");
      await showKey();
    };
  }

  // Each figure's own picture, read out of the user's copy of the game by
  // a small program Omoio fetches the first time. The menu works without
  // them, so the row only offers. Skylanders games, and the Disney Infinity
  // and LEGO Dimensions games the program knows.
  if (game.figure_pictures && game.set_up) {
    const picturesNote = body.querySelector<HTMLElement>("#detail-pictures-note")!;
    const pictures = body.querySelector<HTMLButtonElement>("#detail-pictures")!;
    const picturesValue = pictures.querySelector<HTMLElement>(".d-row-v")!;
    pictures.querySelector<HTMLElement>(".d-row-h")!.textContent = menu.pictures;
    const picturesBar = pictures.querySelector<HTMLElement>(".d-row-bar")!;
    const picturesFill = pictures.querySelector<HTMLElement>(".d-row-fill")!;
    const showPictures = (count: number) => {
      picturesValue.className = count > 0 ? "d-row-v" : "d-row-v ask";
      picturesValue.textContent = count > 0 ? `${count} pictures` : "Get pictures";
      pictures.title = count > 0 ? "Read them again" : "";
      picturesNote.textContent = "";
    };
    const countPictures = () =>
      figurePictures(game.title_id)
        .then((found) => found.names.length)
        .catch(() => 0);
    void countPictures().then(showPictures);

    // A disc image can't be read as it is. The first press says what a
    // temporary copy would take; pressing again makes it, and it is gone
    // again once the pictures are read.
    const gigabytes = (bytes: number) => `${Math.ceil(bytes / 2 ** 30)} GB`;
    const sayWithSizes = (parts: (string | number)[]) => {
      picturesNote.replaceChildren(
        ...parts.map((part) => {
          if (typeof part === "string") return document.createTextNode(part);
          const size = document.createElement("span");
          size.className = "n";
          size.textContent = gigabytes(part);
          return size;
        })
      );
    };
    let reading = false;
    let copyAgreed = false;
    pictures.onclick = async () => {
      if (reading) {
        await stopFigurePictures();
        return;
      }
      reading = true;
      const copy = copyAgreed;
      copyAgreed = false;
      picturesValue.className = "d-row-v";
      picturesValue.innerHTML = `<span class="pct"></span><span class="d-key">Stop</span>`;
      const pct = picturesValue.querySelector<HTMLElement>(".pct")!;
      // On the PS3 Omoio copies a disc image's few files itself; elsewhere the
      // emulator's own tool makes the copy.
      const copier = game.console === "ps3" ? "Omoio" : EMULATOR_OF[game.console];
      picturesNote.textContent = copy ? `${copier} is making a temporary copy of the game…` : "Reading the pictures from your game…";
      picturesFill.style.width = "0%";
      picturesBar.classList.remove("gone");
      const unlisten = onFigurePictures((progress) => {
        if (progress.title_id !== game.title_id || progress.of === 0) return;
        const done = Math.round((progress.done / progress.of) * 100);
        picturesFill.style.width = `${done}%`;
        pct.textContent = `${done}%`;
        picturesNote.textContent =
          progress.step === "copy" ? `${copier} is making a temporary copy of the game…` : "Reading the pictures from your game…";
      });
      try {
        const got = await getFigurePictures(game.title_id, copy);
        if ("pictures" in got) {
          showPictures(got.pictures);
        } else {
          showPictures(await countPictures());
          const { need, free } = got.copy;
          if (free >= need) {
            copyAgreed = true;
            picturesValue.className = "d-row-v ask";
            picturesValue.textContent = "Make a copy";
            sayWithSizes([
              `Make a temporary copy to read the pictures from? The pictures can't be read from the game as it's stored, so ${copier} copies what holds them. That needs `,
              need,
              " for a few minutes, and ",
              free,
              " is free. Omoio deletes the copy afterwards, and your game stays as it is.",
            ]);
          } else {
            sayWithSizes(["Reading the pictures needs ", need, " free for a few minutes, and ", free, " is free. Free some room first."]);
          }
        }
      } catch (err) {
        showPictures(await countPictures());
        picturesNote.textContent = typeof err === "string" ? err : "Couldn't read the pictures. Try again.";
      } finally {
        reading = false;
        picturesBar.classList.add("gone");
        void unlisten.then((stopListening) => stopListening());
      }
    };
  }
  startsWith(play, note, game);

  // The sheet asks Sony when it opens. Opening a game should not quietly
  // make that request, so the row only shows the version it runs.
  const running = game.running_version;
  const updateValue = valueOf("update");
  updateValue.classList.add("mono");
  updateValue.textContent = running ?? "unknown";
  const reload = async () => store.setGames(await listGames());
  body.querySelector<HTMLButtonElement>("#detail-update")!.onclick = () =>
    openUpdates(game.title_id, game.title, running, () => {
      void reload();
      void showPackCount();
    });

  const showSaves = async () => {
    const [hasSaves, backups] = await gameSaves(game.title_id);
    valueOf("saves").textContent = !hasSaves
      ? "None yet"
      : backups.length === 0
        ? "Not backed up"
        : backups.length === 1
          ? "1 copy"
          : `${backups.length} copies`;
  };
  if (offers.saves && game.set_up) void showSaves();
  body.querySelector<HTMLButtonElement>("#detail-saves")!.onclick = () =>
    openSaves(game, showSaves);

  // Out until the game turns out to have any, which not every PS3 game does
  // and no Nintendo game does.
  const trophyCard = body.querySelector<HTMLElement>("#detail-trophies")!;
  const showTrophies = async () => {
    const trophies = await gameTrophies(game.title_id);
    if (trophies.sets.length === 0 && !trophies.waiting) return;
    trophyCard.classList.remove("gone");
    const inside = trophyCard.querySelector<HTMLElement>(".card-b")!;
    const all = trophyCard.querySelector<HTMLButtonElement>("#detail-trophies-all")!;
    all.onclick = () => openTrophies(game, trophies);
    if (trophies.sets.length === 0) {
      all.classList.add("gone");
      inside.innerHTML = `<div class="note plain"></div>`;
      inside.querySelector(".note")!.textContent = TROPHIES_WAITING;
      return;
    }
    const { text, percent } = trophyProgress(trophies);
    const fact = body.querySelector<HTMLElement>("#detail-trophies-fact")!;
    fact.classList.remove("gone");
    fact.querySelector(".fact-v")!.textContent = text;
    inside.innerHTML = `<div class="bar"><span class="bar-track"><span style="width:${percent}%"></span></span><span class="mono">${text}</span></div>`;
    const earned = trophies.sets
      .flatMap((set) => set.trophies.map((trophy) => ({ set: set.id, trophy })))
      .filter(({ trophy }) => trophy.unlocked)
      .sort((a, b) => (b.trophy.unlocked_at ?? 0) - (a.trophy.unlocked_at ?? 0));
    for (const { set, trophy } of earned.slice(0, 3)) {
      const line = document.createElement("div");
      line.className = "last-trophy";
      line.innerHTML = `<span class="d-words"><span class="d-row-k"></span><span class="d-row-h"></span></span>`;
      line.prepend(trophyPicture(game.title_id, set, trophy));
      line.querySelector(".d-row-k")!.textContent = trophy.name;
      line.querySelector(".d-row-h")!.textContent = trophy.unlocked_at ? whenLabel(trophy.unlocked_at) : "";
      inside.append(line);
    }
    if (earned.length === 0) {
      inside.insertAdjacentHTML("beforeend", `<div class="note plain">None earned yet. Play the game and they show up here.</div>`);
    }
  };
  if (game.set_up) void showTrophies();

  const compat = body.querySelector<HTMLElement>("#detail-compat")!;
  const badge = words.querySelector<HTMLElement>("#detail-compat-badge")!;
  const compatNote = body.querySelector<HTMLElement>("#detail-compat-note")!;
  const getList = body.querySelector<HTMLButtonElement>("#detail-compat-get")!;
  const showCompat = async () => {
    const result = await gameCompatibility(game.title_id);
    badge.textContent = result.label;
    badge.className = `status ${result.tone}`;
    compat.classList.remove("gone");
    runs.classList.remove("gone");
    compatNote.textContent = result.explanation;
    if (result.checked) {
      const checked = document.createElement("span");
      checked.className = "mono";
      checked.textContent = result.checked;
      compatNote.append(" Last reported ", checked, ".");
    }
    // Only offered when it would do something: the list is missing, or old
    // enough that a game's result may have moved on.
    getList.classList.toggle("gone", !result.stale);
    getList.textContent = result.have_list ? "Check for newer results" : "Get the list";
  };
  getList.onclick = async () => {
    getList.disabled = true;
    getList.textContent = "Getting…";
    try {
      await refreshCompatibility(game.console);
      await showCompat();
    } catch (err) {
      compatNote.textContent =
        typeof err === "string" ? err : "Couldn't get the compatibility list.";
    } finally {
      getList.disabled = false;
    }
  };
  if (offers.compatibility) void showCompat();
  // Said whether or not the page shows a rating. Only RPCS3's shows here, so
  // a Wii U game played in Omoio has this line on its own.
  if (game.tested) {
    compat.after(playedNote(game.tested));
    runs.classList.remove("gone");
  }

  const showPackCount = async () => {
    const packs = await communityPacks(game.title_id);
    const value = valueOf("packs");
    // Not downloaded yet, the row offers it rather than reporting a lack.
    // Packs that come with the emulator can't be downloaded on their own.
    const offer = !packs.have_list && !packs.with_emulator;
    value.classList.toggle("ask", offer);
    value.textContent = offer ? "Download" : packCount(packs);
  };
  if (offers.packs && game.set_up) void showPackCount();
  body.querySelector<HTMLButtonElement>("#detail-packs")!.onclick = () =>
    openPacks(game.title_id, game.title, game.console, showPackCount);

  const settingsRow = body.querySelector<HTMLButtonElement>("#detail-settings")!;
  const showSettingsCount = async () => {
    try {
      const { chosen } = await gameSettings(game.title_id);
      const changed = Object.keys(chosen).length;
      settingsRow.disabled = settingsTop.disabled = false;
      valueOf("settings").textContent = changed === 0 ? "Default" : `${changed} changed`;
    } catch (err) {
      // A Wii U disc image's settings are filed under an id only known once
      // the game has run, which the message says.
      settingsRow.disabled = settingsTop.disabled = true;
      valueOf("settings").textContent = "";
      listNote.textContent = typeof err === "string" ? err : "Couldn't read this game's settings.";
    }
  };
  if (offers.settings && game.set_up) void showSettingsCount();
  settingsRow.onclick = settingsTop.onclick = () => openGameSettings(game.title_id, game.title, showSettingsCount);

  body.querySelector<HTMLButtonElement>("#detail-remove")!.onclick = async () => {
    await removeGame(game.title_id);
    store.setSelected(null);
    store.setGames(await listGames());
  };
}

/// A Skylander's own page: how far it has come and what it has bought.
function fillSkylander(body: HTMLElement, hero: HTMLElement, figure: UsedSkylander): void {
  hero.replaceChildren(skylanderPicture(figure));
  const upgrades = skylanderUpgrades(figure);
  body.innerHTML = `
    <div class="d-title"></div>
    <div class="d-sub"></div>
    <div class="note plain"></div>
    <div class="sec">${skylanderFacts(figure).map(([label]) => row(label, "")).join("")}</div>
    <div class="sec${upgrades.length > 0 ? "" : " gone"}">
      <div class="sec-h">Upgrades</div>
      ${upgrades.map(([label]) => row(label, "", "words")).join("")}
    </div>
  `;
  body.querySelector(".d-title")!.textContent = figure.name;
  body.querySelector(".d-sub")!.append(skylanderElement(figure));
  body.querySelector(".note")!.textContent = skylanderNote(figure);
  // Set through textContent, since the player wrote the nickname.
  const values = [...skylanderFacts(figure), ...upgrades];
  body.querySelectorAll(".row-v").forEach((value, at) => (value.textContent = values[at][1]));
}

/// A game from the catalogue: maybe owned, maybe never seen, so everything
/// here is about whether it is worth getting and what is known about it.
function fillListing(body: HTMLElement, hero: HTMLElement, { listing }: CatalogueSelection): void {
  const cover = knownCover(listing.key);
  if (cover) {
    hero.innerHTML = `<img src="${convertFileSrc(cover)}" alt="">`;
    hero.appendChild(rawgCredit());
  } else {
    hero.innerHTML = placeholderArt(listing.key, listing.name);
  }
  body.innerHTML = `
    <div class="d-title"></div>
    <div class="d-sub"></div>
    <button class="play" id="listing-add"></button>
    <div class="note" id="listing-note"></div>
    <div class="sec">
      <div class="sec-h">How well it runs</div>
      <div class="compat"><span class="status" id="listing-compat"></span></div>
      <div class="note plain" id="listing-compat-note"></div>
      <div class="note plain gone" id="listing-no-portal"></div>
      <div class="note plain gone" id="listing-figures"></div>
    </div>
    <div class="sec gone" id="listing-updates-sec">
      <div class="sec-h">Official updates</div>
      <button class="small-btn wide" id="listing-updates">Check for updates</button>
      <div class="note plain" id="listing-updates-note"></div>
    </div>
    <div class="sec gone" id="listing-packs-sec">
      <div class="sec-h">Community packs</div>
      <div class="note plain" id="listing-packs"></div>
    </div>
    <div class="sec gone" id="listing-releases">
      <div class="sec-h">Releases</div>
      <div id="listing-releases-rows"></div>
    </div>
  `;
  // A game's own name, so never through innerHTML.
  body.querySelector<HTMLElement>(".d-title")!.textContent = listing.name;
  body.querySelector<HTMLElement>(".d-sub")!.textContent = [
    listing.console_name,
    listing.regions.join(" "),
    listing.kind,
  ]
    .filter(Boolean)
    .join(" · ");

  const note = body.querySelector<HTMLElement>("#listing-note")!;
  const add = body.querySelector<HTMLButtonElement>("#listing-add")!;
  // The release a region filter picked, or else the first one listed.
  const release = listing.releases[0];
  if (listing.owned) {
    add.textContent = "In your library";
    add.disabled = true;
  } else if (release) {
    add.textContent = "Add to library";
    add.onclick = async () => {
      add.disabled = true;
      try {
        await addToLibrary(listing.console, release.title_id, listing.name);
        add.textContent = "In your library";
        note.textContent = "Import its files from the library to play it.";
        store.setGames(await listGames());
      } catch (err) {
        note.textContent = typeof err === "string" ? err : "Couldn't add that game.";
        add.disabled = false;
      }
    };
  } else {
    // Without a title id there is nothing to note it down by, so the way in is
    // its own files.
    add.textContent = "Import game";
    add.onclick = () => openImportSheet();
  }

  const badge = body.querySelector<HTMLElement>("#listing-compat")!;
  const compatNote = body.querySelector<HTMLElement>("#listing-compat-note")!;
  badge.textContent = listing.status.label || "No result";
  badge.className = `status ${listing.status.tone || "mute"}`;
  compatNote.textContent = listing.status.explanation || "Nobody has reported on this game yet.";
  if (listing.tested) compatNote.after(playedNote(listing.tested));
  const menuNote = listing.portal_note ?? listing.toy_note;
  if (menuNote) {
    const noPortal = body.querySelector<HTMLElement>("#listing-no-portal")!;
    noPortal.textContent = menuNote;
    noPortal.classList.remove("gone");
  }
  if (listing.figures_note) {
    const figures = body.querySelector<HTMLElement>("#listing-figures")!;
    figures.textContent = listing.figures_note;
    figures.classList.remove("gone");
  }
  // Some lists also say when a release's result was last reported.
  if (release && listing.features.compatibility) {
    void gameCompatibility(release.title_id).then((compat) => {
      if (compat.checked && compat.label === listing.status.label) {
        compatNote.textContent = `${listing.status.explanation} Last reported ${compat.checked}.`;
      }
    });
  }

  if (release && listing.features.updates) {
    body.querySelector("#listing-updates-sec")!.classList.remove("gone");
    // Asked only when pressed, the same as for a game in the library: it is a
    // request to Sony, and opening a title should not quietly make one.
    const updates = body.querySelector<HTMLButtonElement>("#listing-updates")!;
    const updatesNote = body.querySelector<HTMLElement>("#listing-updates-note")!;
    updates.onclick = async () => {
      updates.disabled = true;
      updates.textContent = "Checking…";
      try {
        const found = await gameUpdates(release.title_id);
        updatesNote.textContent =
          found.length === 0
            ? "Sony never published an update for this game."
            : found.length === 1
              ? `Sony published one update, version ${found[0].version}.`
              : `Sony published ${found.length} updates, up to version ${found[0].version}.`;
      } catch (err) {
        updatesNote.textContent = typeof err === "string" ? err : "Couldn't reach Sony's update service.";
      } finally {
        updates.disabled = false;
        updates.textContent = "Check for updates";
      }
    };
  }

  if (release && listing.features.packs) {
    body.querySelector("#listing-packs-sec")!.classList.remove("gone");
    const packsNote = body.querySelector<HTMLElement>("#listing-packs")!;
    void communityPacks(release.title_id, listing.console).then(({ have_list, waiting, packs }) => {
      packsNote.textContent = !have_list
        ? (waiting ?? "Not downloaded yet. Open the game from your library to get them.")
        : waiting
          ? waiting
          : packs.length === 0
            ? "Nobody has made one for this game yet."
            : packs.length === 1
              ? "One made for this game."
              : `${packs.length} made for this game.`;
    });
  }

  if (listing.releases.length > 0) {
    body.querySelector("#listing-releases")!.classList.remove("gone");
    const rows = body.querySelector<HTMLElement>("#listing-releases-rows")!;
    rows.innerHTML = listing.releases.map((r) => row(r.region || "Other", r.title_id)).join("");
  }
}

/// The panel on the right for a catalogue title and for a Skylander.
export function renderDetail(): HTMLElement {
  const detail = document.createElement("aside");
  detail.className = "detail hidden";
  detail.innerHTML = `
    <div class="d-hero">
      <div class="d-art"></div>
      <button class="d-close" aria-label="Close">
        <svg viewBox="0 0 10 10"><path d="M1 1l8 8M9 1l-8 8" stroke="currentColor" stroke-width="1.4"/></svg>
      </button>
    </div>
    <div class="d-body"></div>
  `;
  const hero = detail.querySelector<HTMLElement>(".d-art")!;
  const body = detail.querySelector<HTMLElement>(".d-body")!;

  detail.querySelector<HTMLButtonElement>(".d-close")!.onclick = () => {
    store.setCatalogueSelected(null);
    store.setSkylander(null);
  };

  let shownListing: string | null = null;

  // The content makes room for the panel at once, and the panel slides over
  // the gap, so the grid is laid out once rather than on every frame.
  const show = (open: boolean) => {
    detail.classList.toggle("hidden", !open);
    detail.parentElement?.classList.toggle("with-detail", open);
  };

  store.subscribe((state) => {
    if (!state.playing && state.view === "catalogue" && state.catalogueSelected) {
      show(true);
      // Filled once per pick. Typing in the search box notifies too, and
      // refilling would ask for the same answers again on every letter.
      const picked = state.catalogueSelected.listing.key;
      if (picked !== shownListing) {
        shownListing = picked;
        fillListing(body, hero, state.catalogueSelected);
      }
      return;
    }
    shownListing = null;

    if (!state.playing && state.view === "skylanders" && state.skylander) {
      show(true);
      fillSkylander(body, hero, state.skylander);
      return;
    }

    show(false);
  });

  return detail;
}
