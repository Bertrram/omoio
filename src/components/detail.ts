import { convertFileSrc } from "@tauri-apps/api/core";
import { open } from "@tauri-apps/plugin-dialog";
import {
  findGame,
  figurePictures,
  type FigurePictures,
  filesMissing,
  gameCompatibility,
  gameModes,
  communityPacks,
  gameSaves,
  gameSettings,
  clearPreparedGraphics,
  extrasThere,
  removeExtras,
  preparedGraphics,
  gameTrophies,
  gameUpdates,
  getSettings,
  listGames,
  listLanguages,
  makeShortcut,
  onSavesCopied,
  pendingUpdates,
  refreshCompatibility,
  removeGame,
  revealFolder,
  startModes,
  gameVolume,
  setGameVolume,
  reportGame,
  CONSOLE_SHORT,
  EMULATOR_OF,
  type Game,
  type Advice,
  type Played,
  type Toy,
} from "../api";
import { addListing } from "./addListing";
import { fitCovers, pictureOf, placeholderArt, showBehind } from "./art";
import { copyOffered, figureRead, followRead, gigabytes, readFigures, stopFigures } from "./figureRead";
import { picturesWords, unreadableWords } from "./pictureChoices";
import { filesCheck, pressFilesCheck } from "./filesCheck";
import { icon, type IconName } from "./icons";
import { openHost } from "../coop/screen";
import { PLAY_WITH } from "../coop/words";
import type { CatalogueSelection } from "../state";
import { changedCount, GRAPHICS_COME_BACK, openGameSettings, PICTURE_AND_RATE, pictureAndRate } from "./gameSettingsSheet";
import { asksFirst, button } from "./settingRow";
import { isOneFile, openImportSheet } from "./importSheet";
import { rawgCredit } from "./rawgCredit";
import { knownCover } from "./catalogueCovers";
import { menuButton, pickMenuButton } from "./menuButton";
import { modeLine } from "./modeLine";
import { pickMode } from "./modesSheet";
import { openPacks, packCount } from "./packsSheet";
import { GAME_BUTTONS } from "./gameButtons";
import { openGameButtons } from "./gameButtonsSheet";
import { openSaves } from "./savesSheet";
import { openHelp, SLOW, SOUND } from "./slowSheet";
import { PLAY, startsWith } from "./startGame";
import { hasTrophies, TROPHIES_UNREAD, trophyNote, trophyPicture, trophyProgress } from "../trophies";
import { openToyGuide } from "./toyGuide";
import { openUpdates } from "./updatesSheet";
import { playTimeText, lastLabel, whenLabel, whenText } from "../playTime";
import { fileSize, sizeText } from "../sizeText";
import { isStarting } from "../starts";
import { store, type AppState } from "../state";
import { openGameLanguage } from "../views/settings";
import { openTrophies } from "../views/trophies";
import { plural, said, saidAs, t } from "../language";

/// Both parts come from lists off the internet, so never through innerHTML.
function row(label: string, value: string): HTMLElement {
  const line = document.createElement("div");
  line.className = "row";
  const [name, said] = [document.createElement("span"), document.createElement("span")];
  name.className = "row-k";
  name.textContent = label;
  said.className = "row-v";
  said.textContent = value;
  line.append(name, said);
  return line;
}

/// "2021-05-01" in a compatibility list, as Omoio writes every other day.
function reportedOn(day: string): string {
  const then = new Date(`${day}T00:00`);
  return Number.isNaN(then.getTime()) ? day : whenText(then);
}

/// A row's name, and under it what pressing it is for.
function rowWords(label: string, hint = ""): string {
  return `<span class="d-words"><span class="d-row-k">${label}</span>${hint ? `<span class="d-row-h">${hint}</span>` : ""}</span>`;
}

/// A row that opens a sheet, with where things stand on its right.
function listRow(id: string, name: IconName, label: string, hint?: string): string {
  return `<button class="d-row" id="detail-${id}">${icon(name, "d-ico")}${rowWords(label, hint)}<span class="d-row-v"></span>${icon("chevron-right", "d-chev")}</button>`;
}

/// For a game played in Omoio, the line under its list's rating. The rating
/// stays, since anyone can look it up; this says why it plays well all the
/// same. The same on a library game's page and a catalogue listing's.
function playedNote(played: Played): HTMLElement {
  return markedNote(said(played.label), "go", said(played.reason));
}

function markedNote(label: string, tone: string, says: string): HTMLElement {
  const note = document.createElement("div");
  note.className = "note plain";
  const mark = document.createElement("span");
  mark.className = `status ${tone} tiny`;
  mark.textContent = label;
  note.append(mark, " ", says);
  return note;
}

/// What a toy game's version is known to do wrong, and whether it is the one
/// to play. In the ink of the page, as in Big Picture, since it is what to act
/// on among the lines that only tell. The same on a library game's page and a catalogue listing's.
function adviceNotes({ pick, badge, tone, problem, says }: Advice): HTMLElement[] {
  const plain = (text: string): HTMLElement => {
    const note = document.createElement("div");
    note.className = "note plain";
    note.textContent = text;
    return note;
  };
  const notes = problem ? [plain(said(problem))] : [];
  if (says) notes.push(pick ? markedNote(said(badge), tone || "mute", said(says)) : plain(said(says)));
  for (const note of notes) note.classList.add("advice");
  return notes;
}

/// The words of a game's toy menu card, by its toy. `pick` is the last of its
/// three steps and `about` the rest of what there is to know.
const MENU_CARD: Record<Toy, { name: string; more: string; pick: string; about: string; pictures: string }> = {
  skylanders: {
    name: t("Portal menu"),
    more: t("More about the portal menu"),
    pick: t("Pick a Skylander. It goes on the portal and is saved."),
    pictures: t("Each figure's own picture, read from your copy of the game"),
    about:
      t("Skylanders games need a toy portal, and the emulator pretends one is plugged in. Tab on the keyboard opens and closes the menu too, and so does Portal menu in the bar over the game. Characters are under their element, with items and adventure packs beside them. What you pick keeps its progress, and several can be on at once. For two players, have both controllers in before you press Play, then put a second figure on for player 2. It all works with the pad. The home button is the best choice, since games don't use it."),
  },
  infinity: {
    name: t("Base menu"),
    more: t("More about the base menu"),
    pick: t("Pick a character, a play set or a power disc. It goes where it fits on the base and is saved."),
    pictures: t("Each character's and Power Disc's own picture, read from your copy of the game"),
    about:
      t("Disney Infinity games need an Infinity Base, and the emulator pretends one is plugged in. Tab on the keyboard opens and closes the menu too, and so does Base menu in the bar over the game. What you pick keeps its progress. It all works with the pad. The same button opens the portal menu in a Skylanders game. The home button is the best choice, since games don't use it."),
  },
  toypad: {
    name: t("Toy Pad menu"),
    more: t("More about the Toy Pad menu"),
    pick: t("Pick a minifigure and the place it goes on. Move it to another pad when the game asks."),
    pictures: t("Each minifigure's and vehicle's own picture, read from your copy of the game"),
    about:
      t("LEGO Dimensions games need a Toy Pad, and the emulator pretends one is plugged in. Tab on the keyboard opens and closes the menu too, and so does Toy Pad menu in the bar over the game. For a vehicle or gadget, put a Blank Tag on the centre pad and build it in the game, which writes it to the tag. It all works with the pad. The same button opens the portal menu in a Skylanders game. The home button is the best choice, since games don't use it."),
  },
};

/// What to press when a Wii game asks you to move the remote.
const WII_MOVES = t("When a Wii game asks you to move the remote, press the right bumper to shake it or the right trigger to push it forward. If a game is played with the remote alone, held sideways, or by shaking the Nunchuk, choose that in Game settings.");
const WII_HOME = t("For the Wii's Home menu, press both sticks in at the same time.");

/// The library game whose page is open, if one is.
export function gameOnPage({ view, selected, playing, games }: AppState): Game | undefined {
  if (view !== "library" || playing) return undefined;
  return games?.find((game) => game.title_id === selected);
}

let pressPlay: () => Promise<void> = async () => {};

/// Presses Play on the page that is open, for a game started from its desktop
/// shortcut, so it goes through the same questions. With a game mode on, the
/// player says first which way to play, since a shortcut can't.
export async function playSelected(): Promise<void> {
  const game = gameOnPage(store.get());
  const on = game?.set_up && game.available && (await gameModes(game.title_id).catch(() => null))?.on;
  if (!on) return pressPlay();
  const asks = document.createElement("span");
  asks.dataset.startWaits = "";
  asks.textContent = t("Press Play {title} to go on with it, or Play normally.", { title: on.title });
  document.getElementById("detail-note")!.replaceChildren(asks);
  document.getElementById("detail-play")!.focus();
}

/// Counts the copies again on the page that is open.
let copiesChanged: { titleId: string; show: () => void } | null = null;
void onSavesCopied((titleId) => {
  if (copiesChanged?.titleId === titleId) copiesChanged.show();
});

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
/// focus while the rest of Omoio goes on, and never while the game is being
/// started: a question or an error between Play and the game would be gone.
/// What changes by itself, the cover as it is found and the play time seconds
/// after a game ended, is written in on its own.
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
  let shown: { title_id: string; from: string; cover: string } | null = null;
  store.subscribe((state) => {
    const game = gameOnPage(state);
    const last = open;
    open = game;
    page.classList.toggle("gone", !game);
    // What the page says of the settings can have changed elsewhere.
    if (state.view !== "library" && shown) shown.from = "";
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

    const { cover: file, cover_source, played_seconds, last_played, ...rest } = game;
    const from = JSON.stringify([rest, state.rpcs3Version, state.firmwareVersion, store.redraws]);
    const cover = JSON.stringify([file, cover_source, game.title]);
    const another = shown?.title_id !== game.title_id;
    if (another || shown?.cover !== cover) {
      showBehind(behind, game);
      art.innerHTML = pictureOf(game);
      fitCovers(art);
    }
    if (another || (shown?.from !== from && !isStarting())) {
      const focused = page.contains(document.activeElement) ? document.activeElement!.id : "";
      const { scrollTop } = page;
      fill(body, words, game);
      page.scrollTop = another ? 0 : scrollTop;
      if (focused) document.getElementById(focused)?.focus({ preventScroll: true });
      shown = { title_id: game.title_id, from, cover };
    }
    shown!.cover = cover;
    showPlayed(body, game);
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

function showPlayed(body: HTMLElement, game: Game): void {
  const last = body.querySelector<HTMLElement>("#detail-last .fact-v")!;
  last.textContent = lastLabel(game, t("Not yet"));
  const time = body.querySelector<HTMLElement>("#detail-time")!;
  time.classList.toggle("gone", !game.last_played && game.played_seconds < 60);
  time.querySelector(".fact-v")!.textContent = playTimeText(game.played_seconds);
}

function fill(body: HTMLElement, words: HTMLElement, game: Game): void {
  const offers = game.features;
  words.innerHTML = `
    <h1 class="hero-name" tabindex="-1"></h1>
    <div class="hero-meta">
      <span>${CONSOLE_SHORT[game.console]}</span>
      <span class="mono" id="detail-id"></span>
      <span class="mono">${game.available || game.drive_away ? sizeText(game.size_bytes) : ""}</span>
      <span class="mono" id="detail-version"></span>
      <span class="status gone" id="detail-compat-badge"></span>
    </div>
  `;
  // Set through textContent so a game's own name or id is never treated as
  // markup.
  words.querySelector<HTMLElement>(".hero-name")!.textContent = game.title;
  words.querySelector<HTMLElement>("#detail-id")!.textContent = game.title_id;
  // A game without an update list has its version nowhere else.
  words.querySelector<HTMLElement>("#detail-version")!.textContent =
    !offers.updates && game.running_version ? t("version {version}", { version: game.running_version }) : "";

  body.innerHTML = `
    <div class="playbar">
      <button class="play" id="detail-play">${PLAY}</button>
      <div class="fact" id="detail-last"><span class="fact-k">${t("Last played")}</span><span class="fact-v"></span></div>
      <div class="fact" id="detail-time"><span class="fact-k">${t("Play time")}</span><span class="fact-v mono"></span></div>
      <div class="fact gone" id="detail-trophies-fact"><span class="fact-k">${t("Trophies")}</span><span class="fact-v mono"></span></div>
      <button class="btn gone" id="detail-friend">${icon("user-round")}<span>${PLAY_WITH}</span></button>
      <div class="playbar-end">
        <button class="btn" id="detail-settings-top">${icon("settings-2")}${t("Game settings")}</button>
        <button class="btn" id="detail-controls">${icon("gamepad-2")}${t("Controls")}</button>
        <button class="btn gone" id="detail-buttons">${icon("keyboard")}${GAME_BUTTONS}</button>
      </div>
    </div>
    <div class="start-says">
      <div class="note files-missing gone" id="detail-files-missing" role="status">${icon("triangle-alert")}<span></span></div>
      <div class="note" id="detail-note" role="status"></div>
    </div>
    <div class="game-cols">
      <div>
        <section class="set-card gone" id="detail-portal">
          <h2 class="card-h">${icon("toy-brick", "d-ico")}<span id="detail-portal-h"></span></h2>
          <div class="note plain gone" id="detail-no-portal"></div>
          <div class="note plain gone" id="detail-figures"></div>
          <div class="gone" id="detail-menu">
            <ol class="steps">
              <li>${t("Press Play and wait for the game to ask for a figure.")}</li>
              <li>${t("Press {button} on the pad, or {key} on the keyboard.", { button: '<span class="d-key menu-key"></span>', key: `<span class="d-key">${t("Insert ## the key")}</span>` })}</li>
              <li id="detail-portal-pick"></li>
            </ol>
            <div class="d-list">
              <button class="d-row gone" id="detail-modes">
                ${icon("dices", "d-ico")}${rowWords(t("Game modes"), t("Play with Skylanders drawn for you"))}${icon("chevron-right", "d-chev")}
              </button>
              ${listRow("toy-guide", "circle-question-mark", t("How to play without the toys"))}
              <button class="d-row" id="detail-portal-button">
                ${icon("gamepad-2")}${rowWords(t("Button that opens it"), t("The same one in every toy game. Press here, then the button you want."))}<span class="d-key menu-key"></span>
              </button>
              <button class="d-row" id="detail-pictures">
                ${icon("image", "d-ico")}${rowWords(t("Figure pictures"), " ")}<span class="d-row-v"></span>
                <span class="d-row-bar gone"><span class="d-row-fill"></span></span>
              </button>
            </div>
            <div class="note plain" id="detail-pictures-note" role="status"></div>
            <div class="note plain gone" id="detail-game-bar">${t("If Windows' Game Bar opens instead, switch off its controller button in Windows Settings, under Gaming, Xbox Game Bar.")}</div>
            <details class="more"><summary>${icon("chevron-right")}<span></span></summary><p id="detail-portal-about"></p></details>
          </div>
        </section>
        <section class="set-card" id="detail-list-card">
          <h2 class="card-h">${t("This game")}</h2>
          <div class="d-list" id="detail-list">
            ${listRow("picture", "tv", PICTURE_AND_RATE, t("How sharp and how smooth this game is"))}
            ${listRow("settings", "settings-2", t("Game settings"), t("Picture, sound and speed, for this game only"))}
            ${listRow("slow", "gauge", t("Runs slowly?"), t("What can make it lighter on this PC"))}
            <div class="d-row still" id="detail-volume">
              ${icon("sliders-horizontal", "d-ico")}${rowWords(t("Volume"), t("For this game only. The PC's own volume stays as it is"))}
              <input class="slider" type="range" min="0" max="100" step="5" value="100" aria-label="${t("Volume")}"><span class="d-row-v mono"></span>
            </div>
            ${listRow("sound", "volume-2", t("No sound?"), t("Whether Windows lets this game be heard"))}
            ${listRow("report", "circle-question-mark", t("Something wrong?"), t("Puts a report about this game on the desktop, to share when you ask for help. Nothing is sent"))}
            ${listRow("language", "languages", t("Game language"), t("One choice for every game, in Settings"))}
            ${listRow("packs", "puzzle", t("Community packs"), t("Fixes and extras other players made"))}
            ${listRow("update", "refresh-cw", t("Game version"), t("Look for official updates"))}
            <div class="d-row still gone" id="detail-extras">
              ${icon("download", "d-ico")}${rowWords(t("Updates and add-ons"), t("Kept in the emulator's storage. A save made with an update may not load without it"))}<span class="d-row-v"></span>
            </div>
            ${listRow("saves", "save", t("Saved games"), t("Copy them, or put a copy back"))}
            <div class="d-row still gone" id="detail-prepared">
              ${icon("brush-cleaning", "d-ico")}${rowWords(t("Prepared graphics"), t("Clear them if the picture is wrong or the game crashes while loading"))}<span class="d-row-v"></span>
            </div>
          </div>
          <div class="note plain" id="detail-list-note" role="status"></div>
        </section>
      </div>
      <div>
        <section class="set-card gone" id="detail-runs">
          <h2 class="card-h">${t("How well it runs")}</h2>
          <div class="card-b">
            <div class="note plain gone" id="detail-compat">
              <span id="detail-compat-note"></span>
              <button class="link-btn gone" id="detail-compat-get"></button>
            </div>
            <div class="note plain gone" id="detail-wii-moves"></div>
          </div>
        </section>
        <section class="set-card gone" id="detail-trophies">
          <h2 class="card-h"><span>${t("Trophies")}</span><button class="link-btn" id="detail-trophies-all">${t("See all")}</button></h2>
          <div class="card-b"></div>
        </section>
        <section class="set-card">
          <div class="d-list">
            <button class="d-row" id="detail-files">
              ${icon("disc", "d-ico")}${rowWords(t("Check the game's files"), " ")}<span class="d-row-v"></span>
              <span class="d-row-bar gone"><span class="d-row-fill"></span></span>
            </button>
            <button class="d-row" id="detail-reveal">${icon("folder-open", "d-ico")}${rowWords(t("Show files"))}</button>
            <button class="d-row" id="detail-shortcut">${icon("external-link", "d-ico")}${rowWords(t("Make a desktop shortcut"), t("Starts this game straight from the desktop"))}</button>
            <button class="d-row" id="detail-remove">${icon("trash-2", "d-ico")}${rowWords(t("Remove from library"), game.set_up ? t("The game's files stay where they are") : "")}</button>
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
  // An answer can come once another game's page is up in this one's place.
  body.dataset.game = game.title_id;
  const left = () => body.dataset.game !== game.title_id;
  const valueOf = (id: string) => body.querySelector<HTMLElement>(`#detail-${id} .d-row-v`)!;

  // Only what this game's emulator can do. A row with nothing behind it is
  // left out rather than shown as a button that does nothing.
  for (const [on, id] of [
    [offers.updates, "update"],
    [offers.saves, "saves"],
    [offers.settings, "settings"],
    [offers.settings, "picture"],
    [offers.settings, "slow"],
    [offers.packs, "packs"],
    [offers.language, "language"],
  ] as const) {
    if (!on) body.querySelector(`#detail-${id}`)?.classList.add("gone");
  }
  const settingsTop = body.querySelector<HTMLButtonElement>("#detail-settings-top")!;
  const controls = body.querySelector<HTMLButtonElement>("#detail-controls")!;
  settingsTop.classList.toggle("gone", !offers.settings || !game.set_up);
  controls.classList.toggle("gone", !game.set_up);
  const actions = body.querySelector<HTMLButtonElement>("#detail-buttons")!;
  actions.classList.toggle("gone", !offers.actions || !game.set_up);
  actions.onclick = () => void openGameButtons(game);
  const friend = body.querySelector<HTMLButtonElement>("#detail-friend")!;
  friend.classList.toggle("gone", !game.friend || !game.set_up || !game.available);
  friend.onclick = () => openHost(game);
  controls.onclick = () => {
    store.setView("controller");
    store.setControllerScope(game.title_id);
  };

  if (!game.set_up) {
    // Noted from the catalogue and never imported. It says what to do and
    // gives you the way to do it, rather than reporting a fault.
    note.textContent = t("Import this game's files to play it.");
    const importIt = document.createElement("button");
    importIt.className = "btn solid";
    importIt.textContent = t("Import game");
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
    note.textContent = !game.looked_in
      ? t("Omoio can't find this game. Reconnect its drive, or show Omoio where the game is now.")
      : game.drive_away
        ? t("Omoio can't find this game on {place}. Reconnect that drive, or show Omoio where the game is now.", { place: saidAs(game.looked_in, "drive") })
        : t("Omoio can't find this game on {place}. If you moved it, show Omoio where it is now.", { place: saidAs(game.looked_in, "drive") });
    reveal.classList.add("gone");
    const findIt = document.createElement("button");
    findIt.className = "btn solid";
    findIt.textContent = t("Find game");
    findIt.onclick = async () => {
      const picked = await open({ directory: !isOneFile(game.path), multiple: false, title: t("Show Omoio where this game is") });
      if (typeof picked !== "string") return;
      findIt.disabled = true;
      try {
        await findGame(game.title_id, picked);
        store.setGames(await listGames());
      } catch (err) {
        note.textContent = typeof err === "string" ? err : t("Couldn't find this game there.");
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
    moves.textContent = `${WII_MOVES} ${WII_HOME}`;
    moves.classList.remove("gone");
    runs.classList.remove("gone");
  }

  reveal.onclick = async () => {
    try {
      await revealFolder(game.path);
    } catch {
      listNote.textContent = t("Couldn't open the game's folder.");
    }
  };

  const files = body.querySelector<HTMLButtonElement>("#detail-files")!;
  if (game.set_up && game.available) {
    void filesMissing(game.title_id)
      .then((why) => {
        if (left() || !why) return;
        const missing = body.querySelector<HTMLElement>("#detail-files-missing")!;
        missing.querySelector("span")!.textContent = why;
        missing.classList.remove("gone");
      })
      .catch(() => {});

    const says = files.querySelector<HTMLElement>(".d-row-h")!;
    says.setAttribute("aria-live", "polite");
    const value = files.querySelector<HTMLElement>(".d-row-v")!;
    followRead(files, () => {
      const { running, percent, said: how } = filesCheck(game.title_id);
      const words = running
        ? t("Reading every file. A large game can take a while.")
        : how || t("Reads all of them once, to find a damaged file or a failing drive");
      if (says.textContent !== words) says.textContent = words;
      says.classList.toggle("told", !!how);
      files.querySelector(".d-row-bar")!.classList.toggle("gone", !running);
      files.querySelector<HTMLElement>(".d-row-fill")!.style.width = `${percent}%`;
      value.classList.toggle("ask", !running);
      if (running) value.innerHTML = `<span class="pct">${t("{percent}%", { percent })}</span><span class="d-key">${t("Stop")}</span>`;
      else value.textContent = t("Check");
    });
    files.onclick = () => void pressFilesCheck(game.title_id);
  } else files.classList.add("gone");

  const shortcut = body.querySelector<HTMLButtonElement>("#detail-shortcut")!;
  shortcut.classList.toggle("gone", !game.set_up);
  shortcut.onclick = async () => {
    const says = shortcut.querySelector<HTMLElement>(".d-row-h")!;
    try {
      await makeShortcut(game.title_id);
      says.textContent = t("Shortcut made");
    } catch (err) {
      says.textContent = typeof err === "string" ? err : t("Couldn't put a shortcut on the desktop.");
    }
  };

  // The toy's own card: how its menu is used, or why there is none.
  const card = body.querySelector<HTMLElement>("#detail-portal")!;
  const menu = MENU_CARD[game.toy ?? "skylanders"];
  body.querySelector<HTMLElement>("#detail-portal-h")!.textContent = menu.name;

  // A game played with a toy says when the toy's menu doesn't work in it,
  // and which version it works in, since without figures on the toy it
  // can't be played. A Skylanders game's line is its own.
  const menuNote = said(game.portal_note ?? game.toy_note ?? "");
  if (menuNote) {
    const noPortal = body.querySelector<HTMLElement>("#detail-no-portal")!;
    noPortal.textContent = menuNote;
    noPortal.classList.remove("gone");
    card.classList.remove("gone");
  }
  if (game.figures_note) {
    const figures = body.querySelector<HTMLElement>("#detail-figures")!;
    figures.textContent = said(game.figures_note);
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
    body.querySelector<HTMLElement>("#detail-menu summary span")!.textContent = menu.more;
    body.querySelector<HTMLButtonElement>("#detail-toy-guide")!.onclick = () => void openToyGuide(game.toy ?? "skylanders");
    const keyRow = body.querySelector<HTMLButtonElement>("#detail-portal-button")!;
    const key = keyRow.querySelector<HTMLElement>(".d-key")!;
    const picturesNote = body.querySelector<HTMLElement>("#detail-pictures-note")!;
    // Only for a game whose figures' pictures Omoio can read.
    if (!game.figure_pictures) {
      body.querySelector("#detail-pictures")!.classList.add("gone");
      picturesNote.textContent = unreadableWords(game.toy);
    }

    const showKey = async () => {
      const { place, name } = await menuButton();
      for (const shown of body.querySelectorAll(".menu-key")) shown.textContent = name;
      // Windows takes only the home button for itself.
      body.querySelector("#detail-game-bar")!.classList.toggle("gone", place !== "Guide");
    };
    void showKey();

    keyRow.onclick = async () => {
      const failed = await pickMenuButton(key);
      if (failed) picturesNote.textContent = failed;
      await showKey();
    };
  }

  // Runs with Skylanders drawn for the player, played from the portal menu.
  // Picking one starts the game like Play, and the menu opens at it.
  if (game.portal_menu && game.set_up && game.available) {
    const modes = body.querySelector<HTMLButtonElement>("#detail-modes")!;
    void gameModes(game.title_id)
      .then(({ offered }) => {
        if (left()) return;
        modes.classList.toggle("gone", !offered);
        modes.onclick = async () => {
          try {
            // Asked now, since one can have been started or left meanwhile.
            const mode = await pickMode((await gameModes(game.title_id)).on);
            if (mode === undefined) return;
            if (!(await startModes(game.title_id, mode))) await pressPlay();
          } catch (err) {
            note.textContent = typeof err === "string" ? err : t("Couldn't open the game modes.");
          }
        };
      })
      .catch(() => {});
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
    // On the PS3 Omoio copies a disc image's few files itself; elsewhere the
    // emulator's own tool makes the copy.
    const copier = game.console === "ps3" ? "Omoio" : EMULATOR_OF[game.console];
    let count = 0;
    let found: FigurePictures | null = null;
    // A disc image can't be read as it is. The first press says what a
    // temporary copy would take; pressing again makes it, and it is gone
    // again once the pictures are read.
    const draw = () => {
      const read = figureRead(game.title_id);
      const offered = copyOffered(read);
      if (read.got !== null) count = read.got;
      picturesBar.classList.toggle("gone", !read.running);
      picturesFill.style.width = `${read.percent}%`;
      picturesValue.className = read.running || (count > 0 && !offered) ? "d-row-v" : "d-row-v ask";
      picturesValue.textContent = offered ? t("Make a copy") : count > 0 ? t("{count} pictures", { count }) : t("Get pictures");
      pictures.title = count > 0 && !read.running && !offered ? t("Read them again") : "";
      picturesNote.textContent = read.said || (found && count === 0 ? picturesWords(game.title_id, found) : "");
      if (read.running) {
        picturesValue.innerHTML = `<span class="pct">${t("{percent}%", { percent: read.percent })}</span><span class="d-key">${t("Stop")}</span>`;
        picturesNote.textContent =
          read.step === "copy" ? t("{copier} is making a temporary copy of the game…", { copier }) : t("Reading the pictures from your game…");
      } else if (read.copy) {
        const [need, free] = [gigabytes(read.copy.need), gigabytes(read.copy.free)];
        picturesNote.textContent = offered
          ? t("One more step. The pictures are packed inside the disc image, so {copier} copies out what holds them first. The copy needs {need} for a few minutes, and {free} is free. Omoio deletes it afterwards, and your game stays as it is. Press Make a copy to go on.", { copier, need, free })
          : t("Reading the pictures needs {need} free for a few minutes, and {free} is free. Free some room first.", { need, free });
      }
    };
    followRead(pictures, draw);
    void figurePictures(game.title_id)
      .then((now) => {
        found = now;
        count = now.names.length;
        draw();
      })
      .catch(() => {});
    pictures.onclick = () => void (figureRead(game.title_id).running ? stopFigures(game.title_id) : readFigures(game.title_id, copyOffered(figureRead(game.title_id))));
  }
  pressPlay = startsWith(play, note, game);
  body.querySelector(".playbar")!.after(modeLine(game, play, pressPlay, true));

  // The sheet asks Sony when it opens. Opening a game should not quietly
  // make that request, so the row only shows the version it runs.
  const running = game.running_version;
  const updateValue = valueOf("update");
  updateValue.classList.add("mono");
  updateValue.textContent = running ?? t("Unknown");
  if (offers.updates) {
    void pendingUpdates()
      .then(([, waiting]) => {
        const newer = waiting.find((each) => each.title_id === game.title_id);
        if (newer && !left()) body.querySelector("#detail-update .d-row-h")!.textContent = t("Version {newest} is out", { newest: newer.newest });
      })
      .catch(() => {});
  }
  const reload = async () => store.setGames(await listGames());
  body.querySelector<HTMLButtonElement>("#detail-update")!.onclick = () =>
    openUpdates(game.title_id, game.title, running, () => {
      void reload();
      void showPackCount();
    });

  const showSaves = async () => {
    const found = await gameSaves(game.title_id).catch(() => null);
    if (left()) return;
    const [hasSaves, backups] = found ?? [true, []];
    valueOf("saves").textContent = !found
      ? t("Couldn't be read")
      : !hasSaves
      ? t("None yet")
      : backups.length === 0
        ? t("Not backed up")
        : plural(backups.length, "1 copy", "{n} copies");
  };
  if (offers.saves && game.set_up) void showSaves();
  copiesChanged = { titleId: game.title_id, show: () => void showSaves() };
  body.querySelector<HTMLButtonElement>("#detail-saves")!.onclick = () =>
    openSaves(game, showSaves);

  // Out until some were added.
  const extras = body.querySelector<HTMLElement>("#detail-extras")!;
  const showExtras = async () => {
    const there = await extrasThere(game.title_id).catch(() => null);
    if (left() || !there) return;
    extras.classList.remove("gone");
    extras.querySelector(".d-row-v")!.textContent = fileSize(there.bytes);
    const files = body.querySelector<HTMLElement>("#detail-remove .d-row-h")!;
    if (there.elsewhere) {
      extras.querySelector(".d-row-h")!.textContent = said(there.elsewhere);
      files.textContent = t("The game's files, updates and add-ons stay where they are");
      return;
    }
    const plain = files.textContent;
    files.textContent = t("The game's files stay where they are, and so do its updates and add-ons. Remove those first if you don't want them");
    const remove = button(t("Remove"), () => {});
    remove.setAttribute("aria-label", t("Remove updates and add-ons"));
    asksFirst(remove, t("Delete them for good?"), t("Removing…"), async () => {
      try {
        await removeExtras(game.title_id);
        extras.classList.add("gone");
        files.textContent = plain;
        await reload();
        // The page may have been drawn anew with the version it runs now.
        if (!left()) body.querySelector("#detail-list-note")!.textContent = t("Removed. The game runs as you imported it.");
      } catch (err) {
        listNote.textContent = typeof err === "string" ? err : t("Couldn't remove them. Restart Omoio, then try again.");
        throw err;
      }
    });
    extras.append(remove);
  };
  if (game.set_up) void showExtras();

  // Out until the emulator has made some.
  const prepared = body.querySelector<HTMLElement>("#detail-prepared")!;
  const showPrepared = async () => {
    const bytes = await preparedGraphics(game.title_id).catch(() => 0);
    if (left() || bytes === 0) return;
    prepared.classList.remove("gone");
    prepared.querySelector(".d-row-v")!.textContent = fileSize(bytes);
    const clear = button(t("Clear"), () => {});
    clear.setAttribute("aria-label", t("Clear prepared graphics"));
    asksFirst(clear, t("Click again to clear"), t("Clearing…"), async () => {
      try {
        const cleared = await clearPreparedGraphics(game.title_id);
        listNote.textContent = `${t("Cleared {size}.", { size: fileSize(cleared) })} ${GRAPHICS_COME_BACK}`;
        prepared.classList.add("gone");
      } catch (err) {
        listNote.textContent = typeof err === "string" ? err : t("Couldn't clear the prepared graphics.");
        throw err;
      }
    });
    prepared.append(clear);
  };
  if (game.set_up) void showPrepared();

  // Out until the game turns out to have any, which not every PS3 game does
  // and no Nintendo game does.
  const trophyCard = body.querySelector<HTMLElement>("#detail-trophies")!;
  const showTrophies = async () => {
    const trophies = await gameTrophies(game.title_id).catch(() => null);
    if (left() || (trophies && !hasTrophies(trophies))) return;
    trophyCard.classList.remove("gone");
    const inside = trophyCard.querySelector<HTMLElement>(".card-b")!;
    const all = trophyCard.querySelector<HTMLButtonElement>("#detail-trophies-all")!;
    all.onclick = () => openTrophies(game.title_id);
    if (!trophies?.sets.length) {
      all.classList.add("gone");
      inside.innerHTML = `<div class="note plain"></div>`;
      inside.querySelector(".note")!.textContent = trophies ? trophyNote(trophies) : TROPHIES_UNREAD;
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
      inside.insertAdjacentHTML("beforeend", `<div class="note plain">${t("None earned yet. Play the game and they show up here.")}</div>`);
    }
  };
  if (game.set_up) void showTrophies();

  const compat = body.querySelector<HTMLElement>("#detail-compat")!;
  const badge = words.querySelector<HTMLElement>("#detail-compat-badge")!;
  const compatNote = body.querySelector<HTMLElement>("#detail-compat-note")!;
  const getList = body.querySelector<HTMLButtonElement>("#detail-compat-get")!;
  const showCompat = async () => {
    const result = await gameCompatibility(game.title_id);
    if (left()) return;
    badge.textContent = said(result.label);
    badge.className = `status ${result.tone}`;
    compat.classList.remove("gone");
    runs.classList.remove("gone");
    compatNote.textContent = said(result.explanation);
    if (result.checked) compatNote.append(` ${t("Last reported {date}.", { date: reportedOn(result.checked) })}`);
    // Only offered when it would do something: the list is missing, or old
    // enough that a game's result may have moved on.
    getList.classList.toggle("gone", !result.stale);
    getList.textContent = result.have_list ? t("Check for newer results") : t("Get the list");
  };
  getList.onclick = async () => {
    getList.disabled = true;
    getList.textContent = t("Getting…");
    try {
      await refreshCompatibility(game.console);
      await showCompat();
    } catch (err) {
      compatNote.textContent =
        typeof err === "string" ? err : t("Couldn't get the compatibility list.");
    } finally {
      getList.disabled = false;
    }
  };
  if (offers.compatibility) void showCompat();
  // Said whether or not the page shows a rating. Only RPCS3's shows here, so
  // a Wii U game played in Omoio has this line on its own.
  if (game.advice) {
    // Where the menu doesn't work, that is the reason to play another version,
    // so the one to play stands right under it.
    const notes = adviceNotes(menuNote ? { ...game.advice, says: "" } : game.advice);
    if (menuNote) body.querySelector("#detail-no-portal")!.after(...adviceNotes({ ...game.advice, problem: "" }));
    compat.before(...notes);
    if (notes.length > 0) runs.classList.remove("gone");
  }
  if (game.tested) {
    compat.after(playedNote(game.tested));
    runs.classList.remove("gone");
  }

  const showPackCount = async () => {
    const packs = await communityPacks(game.title_id).catch(() => null);
    if (!packs || left()) return;
    const value = valueOf("packs");
    // Not downloaded yet, the row offers it rather than reporting a lack.
    // Packs that come with the emulator can't be downloaded on their own.
    const offer = !packs.have_list && !packs.with_emulator && packs.packs.length === 0;
    value.classList.toggle("ask", offer);
    value.textContent = offer ? t("Download") : packCount(packs);
  };
  if (offers.packs && game.set_up) void showPackCount();
  body.querySelector<HTMLButtonElement>("#detail-packs")!.onclick = () =>
    openPacks(game.title_id, game.title, game.console, showPackCount);

  const settingsRow = body.querySelector<HTMLButtonElement>("#detail-settings")!;
  const pictureRow = body.querySelector<HTMLButtonElement>("#detail-picture")!;
  const showSettingsCount = async () => {
    try {
      const settings = await gameSettings(game.title_id);
      const changed = changedCount(settings);
      if (left()) return;
      settingsRow.disabled = settingsTop.disabled = pictureRow.disabled = false;
      valueOf("picture").textContent = pictureAndRate(settings);
      valueOf("settings").textContent = changed === 0 ? t("Default") : t("{changed} changed", { changed });
    } catch (err) {
      if (left()) return;
      // A Wii U disc image's settings are filed under an id only known once
      // the game has run, which the message says.
      settingsRow.disabled = settingsTop.disabled = pictureRow.disabled = true;
      valueOf("settings").textContent = valueOf("picture").textContent = "";
      listNote.textContent = typeof err === "string" ? err : t("Couldn't read this game's settings.");
    }
  };
  if (offers.settings && game.set_up) void showSettingsCount();
  const settingsSaved = async () => {
    void showSettingsCount();
    // The picture and the frame rate can be a pack's.
    if (offers.packs) void showPackCount();
    // Which portal the game uses decides what its page says.
    store.setGames(await listGames());
  };
  const openSettings = () => openGameSettings(game.title_id, game.title, settingsSaved);
  pictureRow.onclick = () => openGameSettings(game.title_id, game.title, settingsSaved, { packs: offers.packs });
  settingsRow.onclick = settingsTop.onclick = openSettings;
  body.querySelector<HTMLButtonElement>("#detail-slow")!.onclick = () =>
    openHelp(SLOW, game.title_id, openSettings, () => {
      void showSettingsCount();
      if (offers.packs) void showPackCount();
    });
  const volume = body.querySelector<HTMLInputElement>("#detail-volume input")!;
  const showLoud = (percent: number | null) => (valueOf("volume").textContent = percent === null ? t("Not set") : t("{percent}%", { percent }));
  const showVolume = async () => {
    const percent = await gameVolume(game.title_id).catch(() => null);
    if (left()) return;
    volume.value = String(percent ?? 100);
    showLoud(percent);
  };
  if (game.set_up) void showVolume();
  volume.oninput = () => showLoud(Number(volume.value));
  let saving = false;
  volume.onchange = async () => {
    // An arrow key held down changes it faster than it is saved, and two
    // saved at once could end on the older.
    if (saving) return;
    saving = true;
    try {
      let saved: string;
      do {
        saved = volume.value;
        await setGameVolume(game.title_id, Number(saved));
      } while (volume.value !== saved);
    } catch (err) {
      listNote.textContent = typeof err === "string" ? err : t("Couldn't change the volume. Try again.");
      void showVolume();
    }
    saving = false;
  };
  body.querySelector<HTMLButtonElement>("#detail-sound")!.onclick = () => openHelp(SOUND, game.title_id, openSettings, () => void showVolume());

  const reportRow = body.querySelector<HTMLButtonElement>("#detail-report")!;
  const reportSays = reportRow.querySelector<HTMLElement>(".d-row-h")!;
  reportSays.setAttribute("role", "status");
  reportRow.onclick = async () => {
    reportRow.disabled = true;
    valueOf("report").textContent = t("Saving…");
    try {
      const name = await reportGame(game.title_id);
      reportSays.textContent = t("It's on the desktop, called {name}. Share it on Omoio's Discord if you want help", { name });
    } catch (err) {
      reportSays.textContent = typeof err === "string" ? err : t("Couldn't save the report.");
    }
    valueOf("report").textContent = "";
    reportRow.disabled = false;
    // Only where the wait took the focus away, not from where someone is now.
    if (document.activeElement === document.body) reportRow.focus({ preventScroll: true });
  };

  // One choice for every game, so the row shows it and opens it in Settings.
  const showLanguage = async () => {
    const [{ game_language }, languages] = await Promise.all([getSettings(), listLanguages()]);
    if (left()) return;
    valueOf("language").textContent = languages.find((choice) => choice.id === game_language)?.name ?? t("Default");
  };
  if (offers.language && game.set_up) void showLanguage();
  body.querySelector<HTMLButtonElement>("#detail-language")!.onclick = openGameLanguage;

  body.querySelector<HTMLButtonElement>("#detail-remove")!.onclick = async (event) => {
    const remove = event.currentTarget as HTMLButtonElement;
    remove.disabled = true;
    try {
      await removeGame(game.title_id);
    } catch (err) {
      const says =
        remove.querySelector<HTMLElement>(".d-row-h") ??
        remove.querySelector(".d-words")!.appendChild(Object.assign(document.createElement("span"), { className: "d-row-h" }));
      says.textContent = typeof err === "string" ? err : t("Couldn't remove this game from the library.");
      return;
    } finally {
      remove.disabled = false;
    }
    store.setSelected(null);
    store.setGames(await listGames());
  };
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
      <div class="sec-h">${t("How well it runs")}</div>
      <div class="compat"><span class="status" id="listing-compat"></span></div>
      <div class="note plain" id="listing-compat-note"></div>
      <div class="note plain gone" id="listing-no-portal"></div>
      <div class="note plain gone" id="listing-figures"></div>
    </div>
    <div class="sec gone" id="listing-updates-sec">
      <div class="sec-h">${t("Official updates")}</div>
      <button class="small-btn wide" id="listing-updates">${t("Check for updates")}</button>
      <div class="note plain" id="listing-updates-note"></div>
    </div>
    <div class="sec gone" id="listing-packs-sec">
      <div class="sec-h">${t("Community packs")}</div>
      <div class="note plain" id="listing-packs"></div>
    </div>
    <div class="sec gone" id="listing-releases">
      <div class="sec-h">${t("Releases")}</div>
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
    add.textContent = t("In your library");
    add.disabled = true;
  } else if (release) {
    add.textContent = t("Add to library");
    add.onclick = async () => {
      add.disabled = true;
      try {
        await addListing(listing);
        add.textContent = t("In your library");
        note.textContent = t("Import its files from the library to play it.");
      } catch (err) {
        note.textContent = typeof err === "string" ? err : t("Couldn't add that game.");
        add.disabled = false;
      }
    };
  } else {
    // Without a title id there is nothing to note it down by, so the way in is
    // its own files.
    add.textContent = t("Import game");
    add.onclick = () => openImportSheet();
  }

  const badge = body.querySelector<HTMLElement>("#listing-compat")!;
  const compatNote = body.querySelector<HTMLElement>("#listing-compat-note")!;
  badge.textContent = said(listing.status.label) || t("No result");
  badge.className = `status ${listing.status.tone || "mute"}`;
  compatNote.textContent = said(listing.status.explanation) || t("Nobody has reported on this game yet.");
  if (listing.tested) compatNote.after(playedNote(listing.tested));
  const menuNote = said(listing.portal_note ?? listing.toy_note ?? "");
  if (menuNote) {
    const noPortal = body.querySelector<HTMLElement>("#listing-no-portal")!;
    noPortal.textContent = menuNote;
    noPortal.classList.remove("gone");
  }
  // After the menu's line, which is the reason to play another version.
  if (listing.advice) body.querySelector("#listing-no-portal")!.after(...adviceNotes(listing.advice));
  if (listing.figures_note) {
    const figures = body.querySelector<HTMLElement>("#listing-figures")!;
    figures.textContent = said(listing.figures_note);
    figures.classList.remove("gone");
  }
  // Some lists also say when a release's result was last reported.
  if (release && listing.features.compatibility) {
    void gameCompatibility(release.title_id).then((compat) => {
      if (compat.checked && compat.label === listing.status.label) {
        compatNote.textContent = t("{explanation} Last reported {date}.", { explanation: said(listing.status.explanation), date: reportedOn(compat.checked) });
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
      updates.textContent = t("Checking…");
      try {
        const found = await gameUpdates(release.title_id);
        updatesNote.textContent =
          found.length === 0
            ? t("Sony never published an update for this game.")
            : found.length === 1
              ? t("Sony published one update, version {version}.", { version: found[0].version })
              : t("Sony published {n} updates, up to version {version}.", { n: found.length, version: found[0].version });
      } catch (err) {
        updatesNote.textContent = typeof err === "string" ? err : t("Couldn't reach Sony's update service.");
      } finally {
        updates.disabled = false;
        updates.textContent = t("Check for updates");
      }
    };
  }

  if (release && listing.features.packs) {
    body.querySelector("#listing-packs-sec")!.classList.remove("gone");
    const packsNote = body.querySelector<HTMLElement>("#listing-packs")!;
    void communityPacks(release.title_id, listing.console).then(({ have_list, waiting, packs }) => {
      packsNote.textContent = !have_list
        ? (waiting ? said(waiting) : t("Not downloaded yet. Open the game from your library to get them."))
        : waiting
          ? said(waiting)
          : packs.length === 0
            ? t("Nobody has made one for this game yet.")
            : packs.length === 1
              ? t("One made for this game.")
              : t("{n} made for this game.", { n: packs.length });
    });
  }

  if (listing.releases.length > 0) {
    body.querySelector("#listing-releases")!.classList.remove("gone");
    const rows = body.querySelector<HTMLElement>("#listing-releases-rows")!;
    rows.replaceChildren(...listing.releases.map((r) => row(r.region || t("Other"), r.title_id)));
  }
}

/// The panel on the right for a catalogue title.
export function renderDetail(): HTMLElement {
  const detail = document.createElement("aside");
  detail.className = "detail hidden";
  detail.innerHTML = `
    <div class="d-hero">
      <div class="d-art"></div>
      <button class="d-close" aria-label="${t("Close")}">
        ${icon("x")}
      </button>
    </div>
    <div class="d-body"></div>
  `;
  const hero = detail.querySelector<HTMLElement>(".d-art")!;
  const body = detail.querySelector<HTMLElement>(".d-body")!;

  detail.querySelector<HTMLButtonElement>(".d-close")!.onclick = () => store.setCatalogueSelected(null);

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
      // The game can have come in since the panel was filled, from its tile
      // or as an import.
      const { owned, releases } = state.catalogueSelected.listing;
      if (owned || state.games?.some((game) => releases.some((release) => release.title_id === game.title_id))) {
        const add = body.querySelector<HTMLButtonElement>("#listing-add")!;
        add.textContent = t("In your library");
        add.disabled = true;
      }
      return;
    }
    shownListing = null;

    show(false);
  });

  return detail;
}
