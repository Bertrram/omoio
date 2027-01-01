import { open } from "@tauri-apps/plugin-dialog";
import {
  addCommunityPack,
  beginImport,
  cancelCommunity,
  cancelImport,
  droppedKind,
  droppedPack,
  extrasLast,
  gameWarning,
  getGamesFolder,
  importArchive,
  importCheck,
  importConsole,
  importGame,
  importRoom,
  listGames,
  onCommunityProgress,
  onImportProgress,
  onScanProgress,
  scanFolder,
  setGamesFolder,
  type AddedPack,
  type Console,
  type DroppedPack,
  type ImportCheck,
  type Imported,
  type ImportProgress,
  type ImportWarning,
  type ScanProgress,
  type ScanResult,
} from "../api";
import { store } from "../state";
import { answeredAtImport, firstToOffer, gigabytes, readOnPage } from "./figureRead";
import { openPacks, packsChanged } from "./packsSheet";
import { helpFor, importHelp, onlyConsole } from "./importHelp";
import { showRun } from "./runProgress";
import { openSheet } from "./sheet";
import { fileSize } from "../sizeText";
import { number, plural, said, t } from "../language";
import { endings } from "../fileEndings";

/// Disc images, which are played where they are: the PS3's, which RPCS3
/// boots, the Wii U's, which Cemu reads with the user's keys, and the Wii's
/// and GameCube's, which Dolphin reads (backends/dolphin/disc.rs). A .bin
/// picked here is one only when its header says so.
const DISC_IMAGES = ["wud", "wux", "iso", "gcm", "wbfs", "rvz", "wia", "gcz", "ciso", "tgc", "bin"];
/// 3DS games Azahar plays where they are. A .cia is unpacked like an archive.
const CARD_IMAGES = ["3ds", "cci", "cxi", "3dsx"];
/// A file that stands for the unpacked game it is in (backends/mod.rs,
/// `game_around`), for a player who can't pick a folder in the same window.
const INSIDE_A_GAME = ["sfb", "rpx"];
const PLAYED_IN_PLACE = ["wua", ...DISC_IMAGES, ...CARD_IMAGES];

/// Whether a game is one file rather than a folder, by its path. A folder may
/// have a dot in its name ("Spyro.USA"), so only the endings of the one-file
/// games Omoio takes count, an .app among them, as a 3DS names its programs.
export function isOneFile(path: string): boolean {
  return new RegExp(`\\.(${[...PLAYED_IN_PLACE, "app"].join("|")})$`, "i").test(path);
}

/// A file or folder that couldn't be imported, by its own name.
interface Missed {
  file: string;
  why: string;
}

/// Set while an import or a scan runs, which shares one progress and one
/// Cancel with the next, so nothing else is taken on until it is done.
let busy = false;

export function importing(): boolean {
  return busy;
}

function formatGB(bytes: number): string {
  return t("{n} GB", { n: number(bytes / 1024 ** 3, 1) });
}

/// Room there is, rounded down, where `gigabytes` rounds up what is needed.
function wholeGB(bytes: number): string {
  return t("{floor} GB", { floor: Math.floor(bytes / 1024 ** 3) });
}

export function openImportSheet(): void {
  sheet();
}

/// Paths dropped on the window skip the choices: the user has already said what
/// they want imported.
///
/// Kept separate from `openImportSheet` so neither can be wired to `onclick`
/// by mistake, which would hand a PointerEvent in as a list of paths.
export function importDropped(paths: string[]): void {
  sheet(paths);
}

function sheet(dropped?: string[]): void {
  const { sheet, close: takeAway } = openSheet(t("Import a game"), close, "import");

  /// What was in the library before, which tells what came in.
  const before = new Set((store.get().games ?? []).map((game) => game.title_id));

  /// Set while the warning waits for an answer, so closing the sheet any
  /// way, Escape or a click outside, answers it as Cancel.
  let answer: ((importIt: boolean) => void) | null = null;

  function close() {
    if (busy) return;
    if (answer) {
      const cancel = answer;
      answer = null;
      cancel(false);
    }
    takeAway();
  }

  /// The last step: the figures' own pictures for a game that came in with a
  /// menu for its toys, asked once and for one game, since they are read one
  /// game at a time. Closing the sheet another way isn't an answer.
  async function offerPictures() {
    const came = (store.get().games ?? []).filter((game) => !before.has(game.title_id));
    const game = await firstToOffer(came);
    if (!game) return close();
    sheet.innerHTML = `
      <div class="sheet-h">${t("Get the figures' own pictures?")}</div>
      <div class="sheet-p">${t("Omoio reads them from your copy of {title}. It downloads a small reader first. Without them the menu shows Omoio's own drawings.", { title: '<span class="offered-game"></span>' })}</div>
      <div class="sheet-actions">
        <button class="btn ghost" id="pictures-no">${t("Not now")}</button>
        <button class="btn solid" id="pictures-yes">${t("Get pictures")}</button>
      </div>
    `;
    sheet.querySelector<HTMLElement>(".offered-game")!.textContent = game.title;
    const get = sheet.querySelector<HTMLButtonElement>("#pictures-yes")!;
    sheet.querySelector<HTMLButtonElement>("#pictures-no")!.onclick = () => {
      answeredAtImport(game.title_id);
      close();
    };
    get.onclick = () => {
      answeredAtImport(game.title_id);
      close();
      readOnPage(game.title_id);
    };
    get.focus();
  }

  /// The console whose help is open: the one what was last refused is for, or
  /// none when nothing says which, or else the one the player opened.
  let helping: Console | undefined = onlyConsole();

  function showChoices(note?: string) {
    busy = false;
    sheet.innerHTML = `
      <div class="sheet-h">${t("Import a game")}</div>
      ${note ? `<div class="notice" id="import-note"></div>` : `<div class="sheet-p">${t("Pick a console to see what it takes, or choose right away. Omoio finds the console by itself.")}</div>`}
      <div class="sheet-p" id="import-zip">${t("A .zip or .7z with the game in it works for every console.")}</div>
      <div class="sheet-actions">
        <button class="btn solid" id="pick-archive"${note ? ` aria-describedby="import-note"` : ""}>${t("Choose a file")}</button>
      </div>
      <div class="sheet-alt">
        <button class="link-btn" id="pick-folder">${t("Choose a folder")}</button>
        <button class="link-btn" id="pick-scan">${t("Scan a folder for games")}</button>
      </div>
    `;
    // It can hold a name out of the player's own files.
    if (note) sheet.querySelector<HTMLElement>("#import-note")!.textContent = note;
    const help = importHelp(helping, (kind) => (helping = kind));
    sheet.querySelector("#import-zip")!.before(help);
    help.querySelector(".pick:has(:checked)")?.scrollIntoView({ block: "nearest" });
    // In a low window the reason must not be scrolled away for the button.
    sheet.querySelector<HTMLButtonElement>("#pick-archive")!.focus({ preventScroll: true });
    sheet.scrollTop = 0;
    sheet.querySelector<HTMLButtonElement>("#pick-folder")!.onclick = pickFolder;
    sheet.querySelector<HTMLButtonElement>("#pick-archive")!.onclick = pickArchive;
    sheet.querySelector<HTMLButtonElement>("#pick-scan")!.onclick = pickScan;
  }

  /// `counter` is set only when more than one thing was dropped, so a single
  /// import does not get a needless "1 of 1".
  /// Whether Cancel was pressed since the last thing was picked or dropped.
  let cancelled = false;

  function showProgress(progress: ImportProgress, counter = "", room = "") {
    const pct =
      progress.stage !== "identifying" && progress.total > 0
        ? Math.min(100, Math.round((progress.bytes / progress.total) * 100))
        : null;
    const label =
      progress.stage === "identifying"
        ? t("Reading the game…")
        : progress.stage === "copying"
          ? progress.bytes > 0
            ? t("Copying… {done} of {total}", { done: fileSize(progress.bytes), total: fileSize(progress.total) })
            : t("Copying…")
          : progress.stage === "checking"
              ? t("Checking the files already unpacked… {done} of {total}", { done: formatGB(progress.bytes), total: formatGB(progress.total) })
              : t("Unpacking… {done} of {total}", { done: formatGB(progress.bytes), total: formatGB(progress.total) });
    const title = counter ? t("Importing {counter}", { counter }) : t("Importing");
    showRun(sheet, { title, about: room, doing: label, far: pct === null ? "" : t("{percent}%", { percent: pct }), percent: pct }, () => {
      cancelled = true;
      void cancelImport();
    });
  }

  /// One game's warning, filled in by text so a game's own name never goes
  /// through innerHTML. A Skylanders game the portal menu doesn't work in
  /// says that first, then how its emulator rates it and any problem it is
  /// known to have, if those are said.
  function warningItem(warning: ImportWarning): HTMLElement {
    const item = document.createElement("li");
    item.className = "warn-item";
    item.innerHTML = `
      <div class="warn-item-h"><span class="warn-item-name"></span><span class="warn-item-console"></span></div>
    `;
    item.querySelector<HTMLElement>(".warn-item-name")!.textContent = warning.title;
    item.querySelector<HTMLElement>(".warn-item-console")!.textContent = warning.console_name;
    for (const words of [warning.files, warning.portal, warning.rating, warning.problem, warning.figures].map(said)) {
      if (!words) continue;
      const line = document.createElement("div");
      line.className = "warn-item-p";
      line.textContent = words;
      item.appendChild(line);
    }
    if (warning.better) {
      const better = document.createElement("div");
      better.className = "warn-item-better";
      better.textContent = said(warning.better);
      item.appendChild(better);
    }
    return item;
  }

  /// By text, like a warning's: a file can be called anything.
  function missedItem({ file, why }: Missed): HTMLElement {
    const item = document.createElement("li");
    item.className = "warn-item";
    item.innerHTML = `<div class="warn-item-h"></div><div class="warn-item-p"></div>`;
    item.querySelector<HTMLElement>(".warn-item-h")!.textContent = file;
    item.querySelector<HTMLElement>(".warn-item-p")!.textContent = why;
    return item;
  }

  /// What a warning, or a list of them, is headed with: a copy that isn't
  /// whole, a game without the portal menu, one that may not run well,
  /// or, for Imaginators on the Wii U, only what its made figures need.
  function kicker(warnings: ImportWarning[]): string {
    if (warnings.some((warning) => warning.files)) return t("Part of the game is missing");
    if (warnings.every((warning) => warning.portal)) return t("No portal menu yet");
    if (warnings.some((warning) => warning.rating || warning.problem)) return t("May not run well");
    if (warnings.some((warning) => warning.portal)) return t("No portal menu yet");
    return t("Good to know");
  }

  /// Asks before a game that may not run well, one with part of it missing,
  /// or a Skylanders game the portal menu doesn't work in, is imported. True
  /// for Import anyway; Cancel, Escape and a click outside the sheet are all
  /// false.
  function confirmWarning(warning: ImportWarning): Promise<boolean> {
    busy = false;
    sheet.setAttribute("role", "alertdialog");
    sheet.setAttribute("aria-labelledby", "warn-title");
    sheet.setAttribute("aria-describedby", "warn-said");
    sheet.innerHTML = `
      <div class="warn-kicker"></div>
      <div class="sheet-h" id="warn-title"></div>
      <div class="warn-console"></div>
      <div id="warn-said"></div>
      ${warning.better ? `<div class="warn-better"></div>` : ""}
      <div class="sheet-actions">
        <button class="btn ghost" id="warn-cancel">${t("Cancel")}</button>
        <button class="btn solid" id="warn-import">${t("Import anyway")}</button>
      </div>
    `;
    sheet.querySelector<HTMLElement>(".warn-kicker")!.textContent = kicker([warning]);
    sheet.querySelector<HTMLElement>("#warn-title")!.textContent = warning.title;
    sheet.querySelector<HTMLElement>(".warn-console")!.textContent = warning.console_name;
    const lines = sheet.querySelector<HTMLElement>("#warn-said")!;
    for (const words of [warning.files, warning.portal, warning.rating, warning.problem, warning.figures].map(said)) {
      if (!words) continue;
      const line = document.createElement("div");
      line.className = "sheet-p warn-rating";
      line.textContent = words;
      lines.appendChild(line);
    }
    const better = sheet.querySelector<HTMLElement>(".warn-better");
    if (better) better.textContent = said(warning.better);

    return new Promise((resolve) => {
      answer = (importIt) => {
        sheet.setAttribute("role", "dialog");
        sheet.removeAttribute("aria-labelledby");
        sheet.removeAttribute("aria-describedby");
        resolve(importIt);
      };
      const choose = (importIt: boolean) => {
        const chosen = answer;
        answer = null;
        chosen?.(importIt);
      };
      sheet.querySelector<HTMLButtonElement>("#warn-cancel")!.onclick = () => {
        choose(false);
        close();
      };
      const importIt = sheet.querySelector<HTMLButtonElement>("#warn-import")!;
      importIt.onclick = () => choose(true);
      importIt.focus();
    });
  }

  /// What came of the import, once it is done: the games that went in and may
  /// not run well, and the files that didn't go in, with why.
  function showDone(heading: string, lines: string[], warnings: ImportWarning[], missed: Missed[] = []) {
    busy = false;
    sheet.innerHTML = `
      <div class="sheet-h"></div>
      ${lines.length > 0 ? `<div class="sheet-p"></div>` : ""}
      <div class="warn-lists"></div>
      <div class="sheet-actions">
        <button class="btn solid" id="warn-done">${t("Done")}</button>
      </div>
    `;
    sheet.querySelector<HTMLElement>(".sheet-h")!.textContent = heading;
    const said = sheet.querySelector<HTMLElement>(".sheet-p");
    if (said) said.textContent = lines.join(" ");
    const list = (title: string, items: HTMLElement[]) => {
      if (items.length === 0) return;
      const head = document.createElement("div");
      head.className = "sec-h warn-list-h";
      head.textContent = title;
      const all = document.createElement("ul");
      all.className = "warn-list";
      all.append(...items);
      sheet.querySelector(".warn-lists")!.append(head, all);
    };
    list(t("Not imported"), missed.map(missedItem));
    list(kicker(warnings), warnings.map(warningItem));
    const done = sheet.querySelector<HTMLButtonElement>("#warn-done")!;
    done.onclick = () => void offerPictures();
    done.focus();
  }

  /// Imports one game, and says first when it may not run well. That comes
  /// before the wait: an archive is told by the small file inside that names
  /// its game. One that can only be told once unpacked is checked after.
  async function importOne(path: string, kind: "archive" | "other") {
    busy = true;
    showProgress({ stage: "identifying", bytes: 0, total: 0 });
    // From here on Cancel is for this import, the check below included.
    await beginImport();
    let check: ImportCheck = { checked: true, warning: null };
    try {
      check = await importCheck(path);
    } catch {
      // Nothing to warn about. The import itself says what is wrong.
    }
    if (check.warning && !(await confirmWarning(check.warning))) return;

    await run(kind === "archive" ? "unpacking" : "identifying", async () => {
      const game = await (kind === "archive" ? importArchive(path) : importGame(path));
      if (game.added || (check.checked && kind === "other")) return { added: game.added, warnings: [] };
      // Whether an archive's game is whole shows only once it is out.
      const later = await gameWarning(game.title_id).catch(() => null);
      return { added: null, warnings: later && (!check.checked || later.files) ? [later] : [] };
    }, async () => {
      const kind = helpFor(path) ?? (await importConsole(path).catch(() => null)) ?? undefined;
      helping = kind === "gamecube" ? "wii" : kind;
    });
  }

  async function pickFolder() {
    const picked = await open({ directory: true, multiple: false, title: t("Choose a game folder") });
    if (typeof picked === "string") await runDropped([picked]);
  }

  /// Unpacking needs somewhere to put 19 GB, so that is settled before an
  /// archive starts rather than after the wait. Null once it is, or else why
  /// not, which is empty when the sheet was closed.
  async function noGamesFolder(): Promise<string | null> {
    if (await getGamesFolder()) return null;
    const wasBusy = busy;
    if (!(await asksForGamesFolder())) return "";
    const chosen = await open({
      directory: true,
      multiple: false,
      title: t("Choose where to keep your games"),
    });
    if (typeof chosen !== "string") return t("Nothing was imported. Omoio needs a folder to unpack games into.");
    busy = wasBusy;
    try {
      await setGamesFolder(chosen);
      return null;
    } catch (err) {
      return typeof err === "string" ? err : t("Couldn't save that folder.");
    }
  }

  /// Says what the folder is for before Windows asks for one: the player has
  /// only now chosen the game, and would take the next window for the same
  /// again. False when the sheet is closed instead.
  function asksForGamesFolder(): Promise<boolean> {
    busy = false;
    sheet.innerHTML = `
      <div class="sheet-h">${t("Where should your games go?")}</div>
      <div class="sheet-p">${t("A .zip, .7z or .cia has to be unpacked before it can be played. Choose a folder with room for your games, and Omoio unpacks them there.")}</div>
      <div class="sheet-actions">
        <button class="btn ghost" id="folder-no">${t("Cancel")}</button>
        <button class="btn solid" id="folder-yes">${t("Choose a folder for your games")}</button>
      </div>
    `;
    return new Promise((resolve) => {
      answer = resolve;
      sheet.querySelector<HTMLButtonElement>("#folder-no")!.onclick = close;
      const choose = sheet.querySelector<HTMLButtonElement>("#folder-yes")!;
      choose.onclick = () => {
        answer = null;
        resolve(true);
      };
      choose.focus();
    });
  }

  async function pickArchive() {
    const picked = await open({
      multiple: false,
      directory: false,
      title: t("Choose a game file"),
      filters: [
        { name: t("Games"), extensions: endings("7z", "zip", "cia", ...INSIDE_A_GAME, ...PLAYED_IN_PLACE) },
        // A file Omoio can't take gets its reason only once it is picked.
        { name: t("All files"), extensions: ["*"] },
      ],
    });
    if (typeof picked === "string") await runDropped([picked]);
  }

  function showScanProgress(progress: ScanProgress) {
    // Finding the games and reading them are two different waits. Counting
    // folders found says something is happening before a total is knowable.
    const label =
      progress.stage === "looking"
        ? t("Looking for games… {done} found", { done: progress.done })
        : t("Reading {title}", { title: progress.title });
    const pct =
      progress.stage === "reading" && progress.total > 0
        ? Math.min(100, Math.round((progress.done / progress.total) * 100))
        : null;
    const far = pct === null ? "" : t("{n} of {all}", { n: progress.done, all: progress.total });
    showRun(sheet, { title: t("Scanning"), doing: label, far, percent: pct }, () => void cancelImport());
  }

  function showScanResult(result: ScanResult) {
    busy = false;
    const lines = [
      result.added === 0 ? "" : plural(result.added, "1 game added.", "{n} games added."),
      result.found_again === 0 ? "" : plural(result.found_again, "1 game found again.", "{n} games found again."),
      result.already_there > 0 ? plural(result.already_there, "1 already in your library.", "{n} already in your library.") : "",
      result.encrypted === 0
        ? ""
        : plural(
            result.encrypted,
            "1 disc image was left out: encrypted, and RPCS3 needs the key file that came with each dump beside it, named like the image and ending .dkey.",
            "{n} disc images were left out: encrypted, and RPCS3 needs the key file that came with each dump beside it, named like the image and ending .dkey."
          ),
      result.without_keys === 0
        ? ""
        : plural(
            result.without_keys,
            "1 Wii U disc image was left out: Cemu needs your keys file for them, which you choose in Settings, under Emulators.",
            "{n} Wii U disc images were left out: Cemu needs your keys file for them, which you choose in Settings, under Emulators."
          ),
      result.same_name === 0
        ? ""
        : plural(
            result.same_name,
            "1 Wii U disc image was left out: another game's file has the same name. Rename it after its game, then scan again.",
            "{n} Wii U disc images were left out: other games' files have the same names. Rename them after their games, then scan again."
          ),
      result.encrypted_3ds === 0
        ? ""
        : plural(
            result.encrypted_3ds,
            "1 3DS game was left out: encrypted, and Omoio takes only decrypted ones.",
            "{n} 3DS games were left out: encrypted, and Omoio takes only decrypted ones."
          ),
      result.packages === 0
        ? ""
        : plural(
            result.packages,
            "1 .cia file was left out: each has to be unpacked, so import them one at a time.",
            "{n} .cia files were left out: each has to be unpacked, so import them one at a time."
          ),
      result.compressed_3ds === 0
        ? ""
        : plural(
            result.compressed_3ds,
            "1 3DS game was left out: compressed, and Omoio takes only uncompressed ones.",
            "{n} 3DS games were left out: compressed, and Omoio takes only uncompressed ones."
          ),
      result.archives === 0
        ? ""
        : plural(
            result.archives,
            "1 .zip, .7z or .rar file wasn't opened. If one is a game, drop it on Omoio to import it. A .rar has to be unpacked first.",
            "{n} .zip, .7z or .rar files weren't opened. If one is a game, drop it on Omoio to import it. A .rar has to be unpacked first."
          ),
      result.not_games === 0
        ? ""
        : plural(
            result.not_games,
            "1 file or folder was left out. Import it by itself to add it or to see why it can't go in.",
            "{n} files or folders were left out. Import them one at a time to add them or to see why they can't go in."
          ),
      result.cancelled ? t("Stopped early.") : "",
      result.added > 0 ? t("Your games stay where they are.") : "",
    ].filter(Boolean);
    if (result.warnings.length > 0) {
      showDone(t("Games added"), lines, result.warnings);
      return;
    }
    sheet.innerHTML = `
      <div class="sheet-h">${result.added > 0 ? t("Games added") : result.found_again > 0 ? t("Games found again") : t("Nothing new")}</div>
      <div class="sheet-p">${
        lines.join(" ") || t("No games were found in that folder.")
      }</div>
      <div class="sheet-actions">
        <button class="btn solid" id="scan-done">${t("Done")}</button>
      </div>
    `;
    sheet.querySelector<HTMLButtonElement>("#scan-done")!.onclick = () => void offerPictures();
  }

  async function pickScan() {
    const picked = await open({
      directory: true,
      multiple: false,
      title: t("Choose a folder to scan"),
    });
    if (typeof picked !== "string") return;

    busy = true;
    showScanProgress({ stage: "looking", done: 0, total: 0, title: "" });
    const unlisten = await onScanProgress(showScanProgress);
    try {
      const result = await scanFolder(picked);
      store.setGames(await listGames());
      showScanResult(result);
    } catch (err) {
      busy = false;
      showChoices(typeof err === "string" ? err : t("Couldn't scan that folder."));
    } finally {
      unlisten();
    }
  }

  /// Runs an import with its progress on screen. `job` hands back the update
  /// or add-ons that went in, and anything to warn about that could only be
  /// known once the game was in. `refused` comes before a reason is shown.
  async function run(
    stage: ImportProgress["stage"],
    job: () => Promise<{ added: Imported["added"]; warnings: ImportWarning[] }>,
    refused: () => Promise<void>
  ) {
    busy = true;
    showProgress({ stage, bytes: 0, total: 0 });
    const unlisten = await onImportProgress(showProgress);
    try {
      const { added, warnings } = await job();
      store.setGames(await listGames());
      busy = false;
      if (added) {
        showDone(said(added.heading), added.said.map(said), []);
      } else if (warnings.length > 0) {
        showDone(t("Game added"), [], warnings);
      } else {
        await offerPictures();
      }
    } catch (err) {
      if (err !== "cancelled") await refused();
      busy = false;
      if (err === "cancelled") {
        showChoices();
      } else {
        showChoices(typeof err === "string" ? err : t("Couldn't import that game."));
      }
    } finally {
      unlisten();
    }
  }

  /// Asked when the archives together need more room than there is. Each one
  /// is still checked by itself, so those that fit go in.
  function importsWhatFits(needed: number, free: number): Promise<boolean> {
    busy = false;
    sheet.innerHTML = `
      <div class="sheet-h">${t("Not enough room for all of them")}</div>
      <div class="sheet-p">${t("These games need {needed} unpacked, and {free} is free.", { needed: gigabytes(needed), free: `<span class="short">${wholeGB(free)}</span>` })}</div>
      <div class="sheet-actions">
        <button class="btn ghost" id="room-back">${t("Back")}</button>
        <button class="btn solid" id="room-go">${t("Import what fits")}</button>
      </div>
    `;
    return new Promise((resolve) => {
      answer = resolve;
      sheet.querySelector<HTMLButtonElement>("#room-back")!.onclick = () => {
        answer = null;
        resolve(false);
        showChoices();
      };
      const go = sheet.querySelector<HTMLButtonElement>("#room-go")!;
      go.onclick = () => {
        answer = null;
        resolve(true);
      };
      go.focus();
    });
  }

  /// Anything that is not an archive goes to the emulators to read, so a file
  /// they cannot take gets their reason rather than a general one.
  async function kindOf(path: string): Promise<"archive" | "other"> {
    return (await droppedKind(path)) === "archive" ? "archive" : "other";
  }

  async function importSingle(path: string) {
    try {
      const kind = await kindOf(path);
      const why = kind === "archive" ? await noGamesFolder() : null;
      if (why === null) return await importOne(path, kind);
      if (why) showChoices(why);
    } catch (err) {
      // The buttons of a question before this are off by now.
      showChoices(typeof err === "string" ? err : t("Couldn't import that game."));
    }
  }

  /// One question or answer of a pack's, filled in by text: its name is its
  /// maker's own.
  function packSheet(title: string, lines: string[], ...actions: (readonly [label: string, look: "ghost" | "solid", run: () => void])[]) {
    busy = false;
    const heading = document.createElement("div");
    heading.className = "sheet-h";
    heading.textContent = title;
    const words = lines.map((text) => {
      const line = document.createElement("div");
      line.className = "sheet-p";
      line.textContent = text;
      return line;
    });
    const row = document.createElement("div");
    row.className = "sheet-actions";
    for (const [label, look, run] of actions) {
      const button = document.createElement("button");
      button.className = `btn ${look}`;
      button.textContent = label;
      // Some look at the file first, with this sheet still up meanwhile.
      button.onclick = () => {
        row.querySelectorAll("button").forEach((each) => (each.disabled = true));
        run();
      };
      row.append(button);
    }
    sheet.replaceChildren(heading, ...words, row);
    row.querySelector<HTMLButtonElement>(".solid")!.focus();
  }

  /// A community pack rather than a game: which game it is for, one question,
  /// and in it goes.
  function offerPack(path: string, pack: DroppedPack) {
    // A game can have a rules.txt of its own that can't be read yet either.
    const orGame = pack.game_unknown ? [[t("Import as a game"), "ghost", () => void importSingle(path)] as const] : [];
    if (pack.why) return packSheet(t("Couldn't add this pack"), [pack.why], ...orGame, [t("Done"), "solid", close]);
    packSheet(
      t("Add this pack?"),
      [
        pack.game_unknown
          ? t("This looks like a community pack for a Wii U game. Which one shows once it is unpacked.")
          : t("{name} is a community pack for {games}.", { name: pack.name, games: pack.games.join(", ") }),
        t("It is off until you turn it on, and you can remove it again. Omoio looks for programs in it, but can't tell what it does to the game."),
      ],
      [t("Cancel"), "ghost", close],
      ...orGame,
      [t("Add pack"), "solid", () => void addPack(path)]
    );
  }

  async function addPack(path: string) {
    busy = true;
    const show = (doing: string, percent: number | null = null) =>
      showRun(sheet, { title: t("Adding the pack"), doing, far: percent === null ? "" : t("{percent}%", { percent }), percent }, () => void cancelCommunity());
    show(t("Looking through the pack…"));
    const unlisten = await onCommunityProgress(({ stage, bytes, total }) => {
      if (stage !== "extracting" && stage !== "copying") return;
      const percent = total > 0 ? Math.min(100, Math.round((bytes / total) * 100)) : null;
      show(stage === "copying" ? t("Copying…") : t("Unpacking…"), percent);
    });
    let added: AddedPack;
    try {
      added = await addCommunityPack(path, null);
    } catch (err) {
      busy = false;
      if (err === "cancelled") return close();
      return packSheet(t("Couldn't add this pack"), [typeof err === "string" ? err : t("Couldn't add that pack.")], [t("Done"), "solid", close]);
    } finally {
      unlisten();
    }
    store.setGames(await listGames().catch(() => store.get().games ?? []));
    await packsChanged().catch(() => {});
    packSheet(
      t("Pack added"),
      [t("{name} is with {game} now, and off until you turn it on under Community packs.", { name: added.name, game: added.title })],
      [t("Done"), "ghost", close],
      [
        t("Open Community packs"),
        "solid",
        () => {
          close();
          void openPacks(added.title_id, added.title, added.console, () => {});
        },
      ]
    );
  }

  /// Imports what was dropped, one at a time so a failure part way through
  /// still leaves everything before it in the library. One game gets its
  /// warning before it is imported; several are not stopped for one by one,
  /// and what may not run well is said once at the end, as a scan does.
  async function runDropped(dropped: string[]): Promise<void> {
    // A PS3 disc image's key file dropped with it is no game of its own: it
    // only has to sit beside the image, which RPCS3 reads it from.
    const keyFile = /\.(dkey|key)$/i;
    let paths = dropped.length > 1 && dropped.some((path) => !keyFile.test(path))
      ? dropped.filter((path) => !keyFile.test(path))
      : dropped;

    if (paths.length === 1) {
      // Nothing is imported yet, but the sheet is taken until it is known
      // what this is.
      busy = true;
      cancelled = false;
      showProgress({ stage: "identifying", bytes: 0, total: 0 });
      const pack = await droppedPack(paths[0]).catch(() => null);
      busy = false;
      if (cancelled) return close();
      if (pack) return offerPack(paths[0], pack);
      return importSingle(paths[0]);
    }

    busy = true;
    showProgress({ stage: "identifying", bytes: 0, total: 0 });
    await beginImport();
    // A pack is asked about by itself, so among games it is only named.
    // One that can't be told for sure is tried as the game it may be.
    const packs = await Promise.all(paths.map((path) => droppedPack(path).then((pack) => pack !== null && !pack.game_unknown, () => false)));
    const leftOut = paths.filter((_, at) => packs[at]);
    paths = paths.filter((_, at) => !packs[at]);
    paths = await extrasLast(paths).catch(() => paths);
    const kinds = await Promise.all(paths.map(kindOf));
    if (kinds.includes("archive")) {
      const why = await noGamesFolder();
      if (why !== null) {
        if (why) showChoices(why);
        return;
      }
      showProgress({ stage: "identifying", bytes: 0, total: 0 });
    }
    const room = await importRoom(paths).catch(() => null);
    const free = room?.free ?? null;
    if (room && free !== null && room.needed > free && !(await importsWhatFits(room.needed, free))) return;
    busy = true;
    const needs = !room || room.needed === 0 ? "" : free === null ? t("{size} needed", { size: gigabytes(room.needed) }) : t("{size} needed, {free} free", { size: gigabytes(room.needed), free: wholeGB(free) });
    const counter = (at: number) => t("{n} of {all}", { n: at + 1, all: paths.length });
    let added = 0;
    const extras: NonNullable<Imported["added"]>[] = [];
    let stopped = false;
    // A drive's path ends in a slash: D:\ is named D:.
    const nameOf = (path: string) => path.replace(/[\\/]+$/, "").split(/[\\/]/).pop()!;
    const missed: Missed[] = leftOut.map((path) => ({ file: nameOf(path), why: t("This is a community pack, not a game. Drop it on Omoio by itself to add it.") }));
    const warnings: ImportWarning[] = [];

    for (const [at, path] of paths.entries()) {
      const kind = kinds[at];
      showProgress({ stage: kind === "archive" ? "unpacking" : "identifying", bytes: 0, total: 0 }, counter(at), needs);
      const unlisten = await onImportProgress((progress) => showProgress(progress, counter(at), needs));
      try {
        const game = await (kind === "archive" ? importArchive(path) : importGame(path));
        if (game.added) {
          extras.push(game.added);
          continue;
        }
        added += 1;
        const warning = await gameWarning(game.title_id).catch(() => null);
        if (warning) warnings.push(warning);
      } catch (err) {
        // Cancelling stops the run rather than moving to the next one: the
        // Cancel button means this, not this one.
        if (err === "cancelled") {
          stopped = true;
          break;
        }
        missed.push({ file: nameOf(path), why: typeof err === "string" ? err : t("Couldn't import that game.") });
      } finally {
        unlisten();
      }
    }

    store.setGames(await listGames());
    busy = false;
    if (added === 0 && extras.length === 0 && missed.length === 0) return showChoices(t("Nothing was imported."));
    if (warnings.length === 0 && extras.length === 0 && missed.length === 0 && !stopped) return offerPictures();
    const count = added === 0 ? "" : plural(added, "1 game added.", "{n} games added.");
    const heading = added === 0 ? (extras[0] ? said(extras[0].heading) : t("Nothing was imported")) : added === 1 ? t("Game added") : t("Games added");
    const others = new Set(extras.flatMap((extra) => extra.said.map(said)));
    showDone(heading, [count, ...others, stopped ? t("Stopped early.") : ""].filter(Boolean), warnings, missed);
  }

  if (dropped && dropped.length > 0) {
    void runDropped(dropped);
  } else {
    showChoices();
  }
}
