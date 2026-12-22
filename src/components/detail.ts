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
  getFirmwareVersion,
  getSettings,
  launchGame,
  launchWarning,
  listGames,
  listLanguages,
  makeShortcut,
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
import { fitCovers, placeholderArt } from "./art";
import { firmwareActions } from "./firmware";
import { nameOf } from "./padNames";
import type { CatalogueSelection } from "../state";
import { openGameSettings } from "./gameSettingsSheet";
import { noticeStarting } from "./playingBar";
import { openImportSheet } from "./importSheet";
import { rawgCredit } from "./rawgCredit";
import { knownCover } from "./catalogueCovers";
import { openPacks, packCount } from "./packsSheet";
import { openSaves } from "./savesSheet";
import { hasTrophies, openTrophies, trophyProgress } from "./trophiesSheet";
import { openUpdates } from "./updatesSheet";
import { closeToyGuide, openToyGuide, toyGuideDue } from "./toyGuide";
import { playedText } from "../playTime";
import { skylanderElement, skylanderFacts, skylanderNote, skylanderPicture, skylanderUpgrades } from "../skylanders";
import { isStarting, whileStarting } from "../starts";
import { store } from "../state";
import { openGameLanguage } from "../views/settings";

function formatSize(bytes: number): string {
  if (bytes <= 0) return "unknown";
  const gb = bytes / 1024 ** 3;
  return gb >= 1 ? `${gb.toFixed(1)} GB` : `${Math.round(bytes / 1024 ** 2)} MB`;
}

/// Both parts come from lists off the internet or from the player, so never
/// through innerHTML.
function row(label: string, value: string, tone = ""): HTMLElement {
  const line = document.createElement("div");
  line.className = "row";
  const [name, said] = [document.createElement("span"), document.createElement("span")];
  name.className = "row-k";
  name.textContent = label;
  said.className = `row-v ${tone}`;
  said.textContent = value;
  line.append(name, said);
  return line;
}

/// Line icons for the panel's rows, on the sidebar's 16-unit grid.
const ICON = {
  version: '<path d="M13.5 8a5.5 5.5 0 1 1-1.9-4.2M13 2v3.5h-3.5"/>',
  saves: '<path d="M3 2.5h7.8l2.7 2.7v8.3H3z"/><path d="M5.5 2.5v3h4.5v-3M5.3 13.5V9.5h5.4v4"/>',
  trophies: '<path d="M5 2.5h6v4a3 3 0 0 1-6 0zM5 4H2.8c0 2.2.9 3.4 2.6 3.6M11 4h2.2c0 2.2-.9 3.4-2.6 3.6M8 9.5v4M5.5 13.5h5"/>',
  settings:
    '<path d="M2.5 4.5h1.4M7.1 4.5h6.4M2.5 8h5.9M11.6 8h1.9M2.5 11.5h2.4M8.1 11.5h5.4"/><circle cx="5.5" cy="4.5" r="1.6"/><circle cx="10" cy="8" r="1.6"/><circle cx="6.5" cy="11.5" r="1.6"/>',
  language: '<circle cx="8" cy="8" r="6"/><path d="M2 8h12M8 2c2.2 1.8 2.2 10.2 0 12M8 2c-2.2 1.8-2.2 10.2 0 12"/>',
  packs: '<rect x="1.6" y="5.7" width="12.8" height="4.6" rx="2.3" transform="rotate(-45 8 8)"/><path d="M6.6 6.6l2.8 2.8"/>',
  portal: '<ellipse cx="8" cy="6.5" rx="5.5" ry="2.3"/><path d="M2.5 6.5v3c0 1.3 2.5 2.3 5.5 2.3s5.5-1 5.5-2.3v-3"/>',
  pictures: '<rect x="2" y="3" width="12" height="10" rx="1.5"/><circle cx="6" cy="6.5" r="1.2"/><path d="M2.5 12l3.5-3.5 2.5 2.5 2-2 3 3"/>',
  folder: '<path d="M2 4.5a1 1 0 0 1 1-1h3l1.5 1.5H13a1 1 0 0 1 1 1V12a1 1 0 0 1-1 1H3a1 1 0 0 1-1-1z"/>',
  chevron: '<path d="M6 3.5L10.5 8 6 12.5"/>',
};

function icon(paths: string, className = "d-ico"): string {
  return `<svg class="${className}" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round">${paths}</svg>`;
}

/// A row that opens a sheet, with where things stand on its right.
function listRow(id: string, paths: string, label: string): string {
  return `<button class="d-row" id="detail-${id}">${icon(paths)}<span class="d-row-k">${label}</span><span class="d-row-v"></span>${icon(ICON.chevron, "d-chev")}</button>`;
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

/// The words of a game's toy menu section, by its toy. Skylanders' are the
/// ones it has always had. `pictures` says what the figure pictures are for
/// while the game has none.
const MENU_SECTION: Record<Toy, { heading: string; help: string; button: string; about: string; pictures: string }> = {
  skylanders: {
    heading: "Skylanders",
    help: "How the portal menu works",
    button: "Portal menu button",
    pictures: "Shows each figure's own picture in the portal menu, read from your copy of the game.",
    about:
      "Skylanders games need a toy portal, and the emulator pretends one is plugged in. While playing, press this button to open the portal menu over the game. Insert or Tab on the keyboard opens and closes it too, and Portal in the bar over the game opens it. Pick any character under its element, or an item or adventure pack, and it goes on the portal and is saved with its progress. Several can be on at once. For two players, have both controllers in before you press Play, then put a second figure on for player 2. It all works with the pad. The home button is the best choice, since games don't use it. If Windows' Game Bar opens instead, switch off its controller button in Windows Settings, under Gaming, Xbox Game Bar.",
  },
  infinity: {
    heading: "Disney Infinity",
    help: "How the base menu works",
    button: "Base menu button",
    pictures: "Shows each character's and Power Disc's own picture in the base menu, read from your copy of the game.",
    about:
      "Disney Infinity games need an Infinity Base, and the emulator pretends one is plugged in. While playing, press this button to open the base menu over the game. Insert or Tab on the keyboard opens and closes it too, and Infinity Base in the bar over the game opens it. Pick a character, a play set or a power disc, and it goes where it fits on the base and is saved with its progress. It all works with the pad. The same button opens the portal menu in a Skylanders game. The home button is the best choice, since games don't use it. If Windows' Game Bar opens instead, switch off its controller button in Windows Settings, under Gaming, Xbox Game Bar.",
  },
  toypad: {
    heading: "LEGO Dimensions",
    help: "How the Toy Pad menu works",
    button: "Toy Pad menu button",
    pictures: "Shows each minifigure's and vehicle's own picture in the Toy Pad menu, read from your copy of the game.",
    about:
      "LEGO Dimensions games need a Toy Pad, and the emulator pretends one is plugged in. While playing, press this button to open the Toy Pad menu over the game. Insert or Tab on the keyboard opens and closes it too, and Toy Pad in the bar over the game opens it. Pick a minifigure and the place it goes on, and move it to another pad when the game asks. For a vehicle or gadget, put a Blank Tag on the centre pad and build it in the game, which writes it to the tag. It all works with the pad. The same button opens the portal menu in a Skylanders game. The home button is the best choice, since games don't use it. If Windows' Game Bar opens instead, switch off its controller button in Windows Settings, under Gaming, Xbox Game Bar.",
  },
};

/// What to press when a Wii game asks you to move the remote.
const WII_MOVES = "When a Wii game asks you to move the remote, press RB to shake it or RT to push it forward. If a game is played with the remote alone, held sideways, or by shaking the Nunchuk, choose that under Settings.";

let pressPlay: () => Promise<void> = async () => {};

/// Presses Play on the game the panel shows, for one started from its
/// desktop shortcut, so it goes through the same questions.
export function playSelected(): Promise<void> {
  return whileStarting(() => pressPlay());
}

function fillCover(hero: HTMLElement, game: Game): void {
  hero.innerHTML = game.cover
    ? `<img class="cover" src="${convertFileSrc(game.cover)}" alt="">`
    : placeholderArt(game.title_id, game.title);
  fitCovers(hero);
  if (game.cover_source === "rawg") hero.appendChild(rawgCredit());
}

function fill(body: HTMLElement, game: Game): void {
  body.innerHTML = `
    <div class="d-head">
      <div class="d-name"><div class="d-title"></div><div class="d-sub"></div><div class="d-played"></div></div>
      <span class="status gone" id="detail-compat-badge"></span>
    </div>
    <button class="play" id="detail-play">
      <svg viewBox="0 0 12 14" fill="currentColor"><path d="M1 1l10 6-10 6z"/></svg>Play
    </button>
    <div class="note" id="detail-note"></div>
    <div class="d-list" id="detail-list">
      ${listRow("update", ICON.version, "Game version")}
      ${listRow("saves", ICON.saves, "Saved games")}
      ${listRow("trophies", ICON.trophies, "Trophies")}
      ${listRow("settings", ICON.settings, "Settings")}
      ${listRow("language", ICON.language, "Game language")}
      ${listRow("packs", ICON.packs, "Community packs")}
    </div>
    <div class="note plain" id="detail-list-note"></div>
    <div class="note plain gone" id="detail-compat">
      <span id="detail-compat-note"></span>
      <button class="link-btn gone" id="detail-compat-get"></button>
    </div>
    <div class="note plain gone" id="detail-wii-moves"></div>
    <div class="note plain gone" id="detail-no-portal"></div>
    <div class="note plain gone" id="detail-figures"></div>
    <div class="gone" id="detail-portal">
      <div class="d-group-h">
        <span class="sec-h" id="detail-portal-h">Skylanders</span>
        <button class="help-dot" id="detail-portal-help" aria-label="How the portal menu works" aria-expanded="false">?</button>
      </div>
      <div class="note plain gone" id="detail-portal-about"></div>
      <div class="d-list">
        ${listRow("toy-guide", ICON.portal, "How to play without the toys")}
        <button class="d-row" id="detail-portal-button">
          ${icon(ICON.portal)}<span class="d-row-k">Portal menu button</span><span class="d-key"></span>
        </button>
        <button class="d-row" id="detail-pictures">
          ${icon(ICON.pictures)}<span class="d-row-k">Figure pictures</span><span class="d-row-v"></span>
          <span class="d-row-bar gone"><span class="d-row-fill"></span></span>
        </button>
      </div>
      <div class="note plain" id="detail-pictures-note"></div>
    </div>
    <div class="d-foot">
      <button class="link-btn" id="detail-reveal">${icon(ICON.folder, "")}Show files</button>
      <button class="link-btn" id="detail-shortcut">Make a desktop shortcut</button>
      <button class="link-btn" id="detail-remove">Remove from library</button>
    </div>
  `;
  // Set through textContent so a game's own name is never treated as markup.
  body.querySelector<HTMLElement>(".d-title")!.textContent = game.title;
  const offers = game.features;
  body.querySelector<HTMLElement>(".d-sub")!.textContent = [
    CONSOLE_SHORT[game.console],
    game.title_id,
    game.size_bytes > 0 ? formatSize(game.size_bytes) : "",
    // A game without an update list has its version nowhere else.
    !offers.updates && game.version ? `version ${game.version}` : "",
  ]
    .filter(Boolean)
    .join(" · ");

  const note = body.querySelector<HTMLElement>("#detail-note")!;
  const play = body.querySelector<HTMLButtonElement>("#detail-play")!;
  const list = body.querySelector<HTMLElement>("#detail-list")!;
  const listNote = body.querySelector<HTMLElement>("#detail-list-note")!;
  const reveal = body.querySelector<HTMLButtonElement>("#detail-reveal")!;
  const valueOf = (id: string) => body.querySelector<HTMLElement>(`#detail-${id} .d-row-v`)!;
  play.disabled = !game.available;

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

  if (!game.set_up) {
    // Noted from the catalogue and never imported. It says what to do and
    // gives you the way to do it, rather than reporting a fault.
    note.textContent = "Import this game's files to play it.";
    const importIt = document.createElement("button");
    importIt.className = "small-btn wide";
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
    findIt.className = "small-btn wide";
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

  // A PS3 game won't start without the firmware, so the panel says so before
  // Play is pressed and offers the way to add it right here. Only once RPCS3
  // is there, since it is what unpacks the file, and only once the version
  // has been read: undefined means not known yet, not missing.
  let askedForFirmware = false;
  const askForFirmware = () => {
    if (askedForFirmware) return;
    askedForFirmware = true;
    note.textContent = "Add PS3 firmware first, then you can play. Sony publishes it free: download the file, then choose it here.";
    note.after(firmwareActions());
  };
  const { rpcs3Version, firmwareVersion } = store.get();
  if (game.console === "ps3" && game.set_up && game.available && rpcs3Version && firmwareVersion === null) {
    askForFirmware();
  }

  // A pad has no motion, so the moves a Wii game asks of the remote are on
  // buttons (backends/dolphin/controllers.rs, `WII`). Said for every Wii
  // game, since a game asking for one shows only the remote, not a button.
  if (game.console === "wii") {
    const moves = body.querySelector<HTMLElement>("#detail-wii-moves")!;
    moves.textContent = WII_MOVES;
    moves.classList.remove("gone");
  }

  reveal.onclick = async () => {
    try {
      await revealFolder(game.path);
    } catch {
      listNote.textContent = "Couldn't open the game's folder.";
    }
  };

  const shortcut = body.querySelector<HTMLButtonElement>("#detail-shortcut")!;
  if (!game.set_up) shortcut.classList.add("gone");
  shortcut.onclick = async () => {
    try {
      await makeShortcut(game.title_id);
      shortcut.textContent = "Shortcut made";
    } catch (err) {
      listNote.textContent = typeof err === "string" ? err : "Couldn't put a shortcut on the desktop.";
    }
  };

  // A game played with a toy says when the toy's menu doesn't work in it,
  // and which version it works in, since without figures on the toy it
  // can't be played. A Skylanders game's line is its own.
  const menuNote = game.portal_note ?? game.toy_note;
  if (menuNote) {
    const noPortal = body.querySelector<HTMLElement>("#detail-no-portal")!;
    noPortal.textContent = menuNote;
    noPortal.classList.remove("gone");
  }
  if (game.figures_note) {
    const figures = body.querySelector<HTMLElement>("#detail-figures")!;
    figures.textContent = game.figures_note;
    figures.classList.remove("gone");
  }

  // The button that opens the toy's menu over the game, the portal menu over
  // a Skylanders game, shown only for a game the menu works in. One button
  // opens every toy's menu, so each game's page sets the same one.
  if (game.toy_menu && game.set_up) {
    const words = MENU_SECTION[game.toy ?? "skylanders"];
    body.querySelector("#detail-portal")!.classList.remove("gone");
    body.querySelector<HTMLElement>("#detail-portal-h")!.textContent = words.heading;
    const keyRow = body.querySelector<HTMLButtonElement>("#detail-portal-button")!;
    keyRow.querySelector<HTMLElement>(".d-row-k")!.textContent = words.button;
    const key = keyRow.querySelector<HTMLElement>(".d-key")!;
    const help = body.querySelector<HTMLButtonElement>("#detail-portal-help")!;
    help.setAttribute("aria-label", words.help);
    body.querySelector<HTMLButtonElement>("#detail-toy-guide")!.onclick = () => void openToyGuide(game.toy ?? "skylanders");
    const about = body.querySelector<HTMLElement>("#detail-portal-about")!;
    const picturesNote = body.querySelector<HTMLElement>("#detail-pictures-note")!;
    about.textContent = words.about;
    // Only for a game whose figures' pictures Omoio can read.
    if (!game.figure_pictures) body.querySelector("#detail-pictures")!.classList.add("gone");
    help.onclick = () => {
      const open = !about.classList.toggle("gone");
      help.setAttribute("aria-expanded", String(open));
    };

    const label = (place: string) => (place === "Guide" ? "Home button" : nameOf("generic", place));
    const showKey = async () => {
      key.textContent = label(await portalButton());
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
    const forMenu = MENU_SECTION[game.toy ?? "skylanders"].pictures;
    const picturesNote = body.querySelector<HTMLElement>("#detail-pictures-note")!;
    const pictures = body.querySelector<HTMLButtonElement>("#detail-pictures")!;
    const picturesValue = pictures.querySelector<HTMLElement>(".d-row-v")!;
    const picturesBar = pictures.querySelector<HTMLElement>(".d-row-bar")!;
    const picturesFill = pictures.querySelector<HTMLElement>(".d-row-fill")!;
    const showPictures = (count: number) => {
      picturesValue.className = count > 0 ? "d-row-v" : "d-row-v ask";
      picturesValue.textContent = count > 0 ? `${count} pictures` : "Get pictures";
      pictures.title = count > 0 ? "Read them again" : "";
      picturesNote.textContent = count > 0 ? "" : forMenu;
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
              `One more step. The pictures are packed inside the disc image, so ${copier} copies out what holds them first. The copy needs `,
              need,
              " for a few minutes, and ",
              free,
              " is free. Omoio deletes it afterwards, and your game stays as it is. Press Make a copy to go on.",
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
  const start = async () => {
    play.disabled = true;
    note.textContent = "Starting…";
    try {
      await launchGame(game.title_id);
      store.setSelected(null);
      void noticeStarting();
    } catch (err) {
      play.disabled = false;
      // Stop was pressed on the game before it, which stops this one too.
      note.textContent = err === "cancelled" ? "" : typeof err === "string" ? err : "Couldn't start this game.";
      if (err === "cancelled") return;
      // The firmware can go missing or be removed outside Omoio, which leaves
      // the version read at startup behind. Asking again after a failed start
      // still shows the way to add it.
      if (game.console === "ps3" && store.get().rpcs3Version && (await getFirmwareVersion()) === null) {
        askForFirmware();
        if (store.get().firmwareVersion !== null) store.setFirmwareVersion(null);
      }
    }
  };
  const playNow = async () => {
    play.disabled = true;
    // A game nobody can answer says so first, and starts only if asked to.
    const warning = await launchWarning(game.title_id).catch(() => null);
    if (!warning) return start();
    note.textContent = warning;
    const anyway = document.createElement("button");
    anyway.className = "link-btn";
    anyway.dataset.startWaits = "";
    anyway.textContent = "Start anyway";
    anyway.onclick = () => void whileStarting(start);
    note.append(" ", anyway);
    play.disabled = false;
  };

  // Players missed the row below, so a game whose menu would open without
  // the pictures says so at its first Play, once. A game on the player's own
  // portal has no menu.
  const offerPictures = async (): Promise<boolean> => {
    const offered = `pictures-offered-${game.title_id}`;
    const row = body.querySelector<HTMLButtonElement>("#detail-pictures")!;
    if (!game.toy_menu || !game.figure_pictures || localStorage.getItem(offered) || !row.querySelector(".d-row-bar.gone")) return false;
    const found = await figurePictures(game.title_id).catch(() => null);
    if (!found?.to_get) return false;
    const choice = (words: string, run: () => void) => {
      const button = document.createElement("button");
      button.className = "link-btn";
      button.dataset.startWaits = "";
      button.textContent = words;
      button.onclick = () => {
        // Only once answered: a second press on Play asks again.
        localStorage.setItem(offered, "yes");
        run();
      };
      return button;
    };
    note.replaceChildren(
      "Get the figures' pictures first? Omoio reads them from your copy of the game. Without them the menu shows Omoio's own drawings. ",
      choice("Get pictures", () => {
        note.textContent = "";
        row.scrollIntoView({ block: "center" });
        row.click();
      }),
      " ",
      choice("Start without them", () => void whileStarting(playNow))
    );
    return true;
  };
  pressPlay = async () => {
    if (play.disabled) return;
    play.disabled = true;
    closeToyGuide();
    if (game.toy_menu && (await toyGuideDue(game.toy ?? "skylanders"))) {
      play.disabled = false;
      return openToyGuide(game.toy ?? "skylanders", () => void playSelected());
    }
    if (!(await offerPictures())) return playNow();
    play.disabled = false;
  };
  play.onclick = () => void playSelected();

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
  const trophiesRow = body.querySelector<HTMLButtonElement>("#detail-trophies")!;
  trophiesRow.classList.add("gone");
  const showTrophies = async () => {
    const trophies = await gameTrophies(game.title_id);
    if (!hasTrophies(trophies)) return;
    trophiesRow.classList.remove("gone");
    trophiesRow.onclick = () => openTrophies(game, trophies);
    if (trophies.sets.length === 0) {
      valueOf("trophies").textContent = trophies.missing ? "Files not found" : "After first run";
      return;
    }
    const { text, percent } = trophyProgress(trophies);
    valueOf("trophies").textContent = text;
    trophiesRow.insertAdjacentHTML(
      "beforeend",
      `<span class="d-row-bar"><span class="d-row-fill" style="width:${percent}%"></span></span>`
    );
  };
  if (game.set_up) void showTrophies();

  const compat = body.querySelector<HTMLElement>("#detail-compat")!;
  const badge = body.querySelector<HTMLElement>("#detail-compat-badge")!;
  const compatNote = body.querySelector<HTMLElement>("#detail-compat-note")!;
  const getList = body.querySelector<HTMLButtonElement>("#detail-compat-get")!;
  const showCompat = async () => {
    const result = await gameCompatibility(game.title_id);
    badge.textContent = result.label;
    badge.className = `status ${result.tone}`;
    compat.classList.remove("gone");
    compatNote.textContent = result.checked
      ? `${result.explanation} Last reported ${result.checked}.`
      : result.explanation;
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
  if (game.tested) compat.after(playedNote(game.tested));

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
      settingsRow.disabled = false;
      valueOf("settings").textContent = changed === 0 ? "Default" : `${changed} changed`;
    } catch (err) {
      // A Wii U disc image's settings are filed under an id only known once
      // the game has run, which the message says.
      settingsRow.disabled = true;
      valueOf("settings").textContent = "";
      listNote.textContent = typeof err === "string" ? err : "Couldn't read this game's settings.";
    }
  };
  if (offers.settings && game.set_up) void showSettingsCount();
  settingsRow.onclick = () => openGameSettings(game.title_id, game.title, async () => {
    void showSettingsCount();
    // Which portal the game uses decides what its page says.
    store.setGames(await listGames());
  });

  // One choice for every game, so the row shows it and opens it in Settings.
  const showLanguage = async () => {
    const [{ game_language }, languages] = await Promise.all([getSettings(), listLanguages()]);
    valueOf("language").textContent = languages.find((choice) => choice.id === game_language)?.name ?? "Default";
  };
  if (game.set_up) void showLanguage();
  body.querySelector<HTMLButtonElement>("#detail-language")!.onclick = openGameLanguage;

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
    <div class="sec"></div>
    <div class="sec${upgrades.length > 0 ? "" : " gone"}">
      <div class="sec-h">Upgrades</div>
    </div>
  `;
  const [facts, bought] = body.querySelectorAll(".sec");
  facts.append(...skylanderFacts(figure).map(([label, value]) => row(label, value)));
  bought.append(...upgrades.map(([label, value]) => row(label, value, "words")));
  body.querySelector(".d-title")!.textContent = figure.name;
  body.querySelector(".d-sub")!.append(skylanderElement(figure));
  body.querySelector(".note")!.textContent = skylanderNote(figure);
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
    rows.replaceChildren(...listing.releases.map((r) => row(r.region || "Other", r.title_id)));
  }
}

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
    store.setSelected(null);
    store.setCatalogueSelected(null);
    store.setSkylander(null);
  };

  let shownListing: string | null = null;
  let shownGame: { title_id: string; cover: string; from: string } | null = null;

  /// Fills the panel only when what it shows has changed, and never while
  /// the game is being started: a question or an error between Play and the
  /// game would be gone, and Play could be pressed again. What changes by
  /// itself, the cover as it is found and the play time seconds after a game
  /// ended, is written in on its own.
  const showGame = (game: Game) => {
    const { rpcs3Version, firmwareVersion, redraws } = store.get();
    const { cover, cover_source, played_seconds, last_played, ...rest } = game;
    const next = {
      title_id: game.title_id,
      cover: JSON.stringify([cover, cover_source, game.title]),
      from: JSON.stringify([rest, rpcs3Version, firmwareVersion, redraws]),
    };
    const same = shownGame?.title_id === next.title_id ? shownGame : null;
    if (same?.cover !== next.cover) fillCover(hero, game);
    if (same && (same.from === next.from || isStarting())) next.from = same.from;
    else fill(body, game);
    body.querySelector<HTMLElement>(".d-played")!.textContent = playedText(game) ?? "";
    shownGame = next;
  };

  // The content makes room for the panel at once, and the panel slides over
  // the gap, so the grid is laid out once rather than on every frame.
  const show = (open: boolean) => {
    detail.classList.toggle("hidden", !open);
    detail.parentElement?.classList.toggle("with-detail", open);
  };

  store.subscribe((state) => {
    if (!state.playing && state.view === "catalogue" && state.catalogueSelected) {
      show(true);
      shownGame = null;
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
      shownGame = null;
      fillSkylander(body, hero, state.skylander);
      return;
    }

    // This panel belongs to the library. It stays out of the way while a game
    // runs, since the picture covers this side of the window, and while any
    // other screen is up, where a game selected earlier is not what you are
    // looking at.
    const game =
      state.playing || state.view !== "library"
        ? undefined
        : state.games?.find((g) => g.title_id === state.selected);
    show(Boolean(game));
    if (game) showGame(game);
    else shownGame = null;
  });

  return detail;
}
