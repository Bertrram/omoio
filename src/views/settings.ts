import { getVersion } from "@tauri-apps/api/app";
import { open } from "@tauri-apps/plugin-dialog";
import { openUrl } from "@tauri-apps/plugin-opener";
import {
  addFigures,
  cancelRpcs3Install,
  clearSessionLogs,
  forgetAllGames,
  getAccount,
  getPlaces,
  getSettings,
  installFirmware,
  installRpcs3,
  listGames,
  listLanguages,
  listRegions,
  onRpcs3InstallProgress,
  revealFolder,
  setAutoUpdate,
  setAutoUpdateEmulators,
  setGameLanguage,
  setGamesFolder,
  setKeepSessions,
  setRegion,
  setStartFullscreen,
  setStartInBigPicture,
  setCovers,
  setRawgKey,
  fetchCovers,
  figures,
  setUsername,
  type InstallProgress,
  type Places,
  type Settings,
} from "../api";
import { updateEmulators } from "../components/emulatorUpdates";
import { updateControls } from "../components/omoioUpdate";
import { store, type SettingsPage } from "../state";
import type { View } from "./view";

const SONY_FIRMWARE_PAGE =
  "https://www.playstation.com/en-us/support/hardware/ps3/system-software/";

function row(label: string, hint?: string): { row: HTMLElement; right: HTMLElement } {
  const row = document.createElement("div");
  row.className = "setting";
  const left = document.createElement("div");
  const name = document.createElement("div");
  name.className = "setting-k";
  name.textContent = label;
  left.appendChild(name);
  if (hint) {
    const sub = document.createElement("div");
    sub.className = "setting-hint";
    sub.textContent = hint;
    left.appendChild(sub);
  }
  const right = document.createElement("div");
  right.className = "row-actions";
  row.append(left, right);
  return { row, right };
}

export function toggle(on: boolean, onChange: (next: boolean) => Promise<void>): HTMLButtonElement {
  const button = document.createElement("button");
  button.className = on ? "switch on" : "switch";
  button.setAttribute("role", "switch");
  button.setAttribute("aria-checked", String(on));
  button.innerHTML = `<span class="switch-dot"></span>`;
  let state = on;
  button.onclick = async () => {
    state = !state;
    button.className = state ? "switch on" : "switch";
    button.setAttribute("aria-checked", String(state));
    await onChange(state);
  };
  return button;
}

function value(text: string): HTMLElement {
  const el = document.createElement("span");
  el.className = "cfg-v";
  el.textContent = text;
  return el;
}

function button(label: string, run: (b: HTMLButtonElement) => Promise<void> | void): HTMLButtonElement {
  const b = document.createElement("button");
  b.className = "small-btn";
  b.textContent = label;
  b.onclick = () => run(b);
  return b;
}

/// Anything that undoes something asks once more in the same button, so a
/// misplaced click never costs anything.
function confirming(label: string, confirm: string, run: () => Promise<void>): HTMLButtonElement {
  const b = document.createElement("button");
  b.className = "small-btn danger";
  b.textContent = label;
  let armed = false;
  b.onclick = async () => {
    if (!armed) {
      armed = true;
      b.textContent = confirm;
      setTimeout(() => {
        if (armed) {
          armed = false;
          b.textContent = label;
        }
      }, 4000);
      return;
    }
    armed = false;
    b.disabled = true;
    await run();
    b.textContent = "Done";
  };
  return b;
}

/// Rows in a card. A page with one card has said its name already, so that
/// card has no heading of its own.
function section(title: string | null, ...children: HTMLElement[]): HTMLElement {
  const sec = document.createElement("section");
  sec.className = "set";
  if (title) {
    const heading = document.createElement("h2");
    heading.textContent = title;
    sec.appendChild(heading);
  }
  const card = document.createElement("div");
  card.className = "set-card";
  card.append(...children);
  // A switch, a list or a box is announced by the name of its row.
  for (const each of card.querySelectorAll<HTMLElement>(".setting")) {
    const name = each.querySelector(".setting-k")!.textContent!;
    each.querySelector(".switch, select, input")?.setAttribute("aria-label", name);
  }
  sec.appendChild(card);
  return sec;
}

async function generalPage(places: Places, settings: Settings): Promise<HTMLElement[]> {
  const fullscreen = row("Start games in fullscreen", "Otherwise the game fills Omoio's window. F11 switches either way while playing.");
  fullscreen.right.appendChild(
    toggle(settings.start_fullscreen, (next) => setStartFullscreen(next))
  );

  const bigPicture = row(
    "Open Omoio in Big Picture",
    "For a PC under a TV. Big Picture fills the screen and works with a controller. View and Menu together bring it back during a game."
  );
  bigPicture.right.appendChild(
    toggle(settings.start_in_big_picture, (next) => setStartInBigPicture(next))
  );

  const games = row("Games folder", "Where archives are unpacked. Games imported as folders or disc images stay where they are.");
  const folderValue = value(places.games_folder ?? "Not chosen yet");
  folderValue.classList.add("path");
  games.right.append(
    folderValue,
    button("Change", async () => {
      const picked = await open({
        directory: true,
        multiple: false,
        title: "Choose where to keep your games",
      });
      if (typeof picked !== "string") return;
      await setGamesFolder(picked);
      folderValue.textContent = picked;
    })
  );

  const account = await getAccount();
  const regions = await listRegions();
  const languages = await listLanguages();

  const nameRow = row("Username", "The name games show for you.");
  const nameInput = document.createElement("input");
  nameInput.className = "text-in";
  nameInput.maxLength = 16;
  nameInput.spellcheck = false;
  nameInput.value = account.username;
  const nameSaid = document.createElement("span");
  nameSaid.className = "cfg-v";
  nameInput.onchange = async () => {
    try {
      nameInput.value = await setUsername(nameInput.value);
      nameSaid.textContent = "Saved";
    } catch (err) {
      nameSaid.textContent = typeof err === "string" ? err : "Couldn't save that name.";
    }
  };
  nameRow.right.append(nameSaid, nameInput);

  const regionRow = row(
    "Region",
    "Sets the PS3's region, and the language its games start in unless a game language is picked. It doesn't change games for other consoles."
  );
  const regionSelect = document.createElement("select");
  regionSelect.className = "select";
  for (const choice of regions) {
    const option = document.createElement("option");
    option.value = choice.id;
    option.textContent = `${choice.name} · ${choice.language}`;
    option.selected = choice.id === account.region;
    regionSelect.appendChild(option);
  }
  const regionSaid = document.createElement("span");
  regionSaid.className = "cfg-v";
  regionSelect.onchange = async () => {
    try {
      await setRegion(regionSelect.value);
      regionSaid.textContent = "Saved";
    } catch (err) {
      regionSaid.textContent = typeof err === "string" ? err : "Couldn't change the region.";
    }
  };
  regionRow.right.append(regionSaid, regionSelect);

  const languageRow = row("Game language", "The language games start in, on every console, when the game has it.");
  // Which consoles don't have the language picked, under the hint.
  const languageNote = document.createElement("div");
  languageNote.className = "setting-hint";
  languageRow.row.firstElementChild?.appendChild(languageNote);
  const languageSelect = document.createElement("select");
  languageSelect.className = "select";
  const asEach = document.createElement("option");
  asEach.value = "";
  asEach.textContent = "As each emulator has it";
  languageSelect.appendChild(asEach);
  for (const choice of languages) {
    const option = document.createElement("option");
    option.value = choice.id;
    option.textContent = choice.name;
    option.selected = choice.id === settings.game_language;
    languageSelect.appendChild(option);
  }
  const showNote = () => {
    const note = languages.find((choice) => choice.id === languageSelect.value)?.note;
    languageNote.textContent = note ?? "";
    languageNote.classList.toggle("gone", !note);
  };
  showNote();
  const languageSaid = document.createElement("span");
  languageSaid.className = "cfg-v";
  languageSelect.onchange = async () => {
    showNote();
    try {
      await setGameLanguage(languageSelect.value || null);
      languageSaid.textContent = "Saved";
    } catch (err) {
      languageSaid.textContent = typeof err === "string" ? err : "Couldn't change the game language.";
    }
  };
  languageRow.right.append(languageSaid, languageSelect);

  return [
    section("Playing", fullscreen.row, bigPicture.row, games.row),
    section("Console", nameRow.row, regionRow.row, languageRow.row),
  ];
}

function coversPage(settings: Settings): HTMLElement[] {
  const rawgRow = row(
    "Real covers from RAWG",
    "Box art in place of the generated tiles. Needs a free RAWG key, which stays on this computer."
  );
  const keyRow = row("RAWG key");
  const keyInput = document.createElement("input");
  keyInput.className = "text-in";
  keyInput.type = "password";
  keyInput.spellcheck = false;
  keyInput.placeholder = "Paste your key";
  keyInput.value = settings.rawg_key ?? "";
  const coversSaid = document.createElement("span");
  coversSaid.className = "cfg-v";
  const getKey = document.createElement("button");
  getKey.className = "link-btn";
  getKey.textContent = "Get a free key";
  getKey.onclick = () => void openUrl("https://rawg.io/apidocs");
  const lookUp = async () => {
    coversSaid.textContent = "Looking up covers…";
    try {
      const found = await fetchCovers();
      coversSaid.textContent = found === 1 ? "1 cover" : `${found} covers`;
    } catch (err) {
      coversSaid.textContent = typeof err === "string" ? err : "Couldn't reach RAWG.";
    }
    store.setGames(await listGames());
  };
  keyInput.onchange = async () => {
    await setRawgKey(keyInput.value.trim());
    if (settings.covers && keyInput.value.trim()) await lookUp();
  };
  rawgRow.right.appendChild(
    toggle(settings.covers, async (next) => {
      await setCovers(next);
      settings.covers = next;
      keyRow.row.classList.toggle("gone", !next);
      if (next && keyInput.value.trim()) await lookUp();
      else store.setGames(await listGames());
    })
  );
  keyRow.right.append(coversSaid, getKey, keyInput);
  keyRow.row.classList.toggle("gone", !settings.covers);
  return [section(null, rawgRow.row, keyRow.row)];
}

/// RPCS3 and its firmware, put right here when either breaks, and whether
/// emulators update by themselves. On the Emulators page.
export async function emulatorSettings(): Promise<HTMLElement[]> {
  const settings = await getSettings();
  const { rpcs3Version, firmwareVersion } = store.get();
  const rpcs3Row = row("RPCS3", "Reinstalling replaces the emulator. Your games and saves are untouched.");
  const rpcs3Value = value(rpcs3Version ?? "Not installed");
  const rpcs3Progress = document.createElement("span");
  rpcs3Progress.className = "cfg-v";
  // Only there while something is running, so there is nothing to press by
  // mistake when nothing is happening.
  const cancel = button("Cancel", () => cancelRpcs3Install());
  cancel.hidden = true;

  const reinstall = button(rpcs3Version ? "Reinstall" : "Install", async (b) => {
    b.disabled = true;
    cancel.hidden = false;
    const unlisten = await onRpcs3InstallProgress((p: InstallProgress) => {
      rpcs3Progress.textContent =
        p.stage === "downloading" && p.total > 0
          ? `Downloading ${Math.round((p.bytes / p.total) * 100)}%`
          : p.stage === "runtime"
            ? "Installing Microsoft's Visual C++ runtime…"
            : `${p.stage}…`;
    });
    try {
      const installed = await installRpcs3();
      store.setRpcs3Version(installed);
      rpcs3Value.textContent = installed;
      rpcs3Progress.textContent = "";
      b.textContent = "Reinstall";
    } catch (err) {
      rpcs3Progress.textContent = err === "cancelled" ? "" : "Couldn't install RPCS3.";
    } finally {
      unlisten();
      cancel.hidden = true;
      b.disabled = false;
    }
  });
  rpcs3Row.right.append(rpcs3Progress, rpcs3Value, cancel, reinstall);

  const firmwareRow = row("PS3 firmware", "Sony publishes it free. Download it yourself, then point Omoio at the file.");
  const firmwareValue = value(firmwareVersion ?? "Not installed");
  firmwareRow.right.append(
    firmwareValue,
    button("Sony's page", () => {
      openUrl(SONY_FIRMWARE_PAGE);
    }),
    button(firmwareVersion ? "Replace" : "Install", async (b) => {
      const picked = await open({
        multiple: false,
        directory: false,
        title: "Choose a PS3 firmware file",
        filters: [{ name: "PS3 firmware", extensions: ["pup"] }],
      });
      if (typeof picked !== "string") return;
      b.disabled = true;
      firmwareValue.textContent = "Installing…";
      try {
        const version = await installFirmware(picked);
        store.setFirmwareVersion(version);
        firmwareValue.textContent = version;
      } catch (err) {
        firmwareValue.textContent = typeof err === "string" ? err : "Couldn't install that firmware.";
      } finally {
        b.disabled = false;
      }
    })
  );

  const autoEmulatorsRow = row(
    "Update emulators automatically",
    "Installs new versions when Omoio starts. When off, they stay as they are until you press Update now."
  );
  const emulatorsSaid = value("");
  autoEmulatorsRow.right.append(
    emulatorsSaid,
    button("Update now", async (b) => {
      b.disabled = true;
      emulatorsSaid.textContent = "Checking…";
      try {
        emulatorsSaid.textContent = (await updateEmulators()) ? "" : "No newer versions found";
      } catch {
        emulatorsSaid.textContent = "Couldn't check for updates. Try again.";
      }
      b.disabled = false;
    }),
    toggle(settings.auto_update_emulators, setAutoUpdateEmulators)
  );

  return [section("PS3", rpcs3Row.row, firmwareRow.row), section("Updates", autoEmulatorsRow.row)];
}

/// Figure files, for the portal menu over a game.
async function toysPage(places: Places): Promise<HTMLElement[]> {
  const counted = (n: number) => (n === 1 ? "1 figure" : `${n} figures`);
  const figuresRow = row(
    "Toy figures",
    "Figure files you already have. You don't need any: the portal menu makes a new figure of any character. Press the pad's home button (Guide, PS or Home) while playing a Skylanders game to open it."
  );
  const figuresSaid = value(counted((await figures()).length));
  figuresRow.right.append(
    figuresSaid,
    button("Add figures", async () => {
      const picked = await open({
        multiple: true,
        directory: false,
        title: "Choose your figure files",
        filters: [{ name: "Figure files", extensions: ["sky", "bin", "dump", "dmp"] }],
      });
      const paths = Array.isArray(picked) ? picked : typeof picked === "string" ? [picked] : [];
      if (paths.length === 0) return;
      try {
        const added = await addFigures(paths);
        const total = counted((await figures()).length);
        figuresSaid.textContent = added < paths.length ? `${total} · some were already there` : total;
      } catch (err) {
        figuresSaid.textContent = typeof err === "string" ? err : "Couldn't add those files.";
      }
    }),
    button("Open folder", () => revealFolder(places.figures))
  );
  return [section(null, figuresRow.row)];
}

/// How long session logs are kept and where, at the foot of the Logs page.
export async function logSettings(): Promise<HTMLElement> {
  const [places, settings] = await Promise.all([getPlaces(), getSettings()]);
  const keep = row("Keep logs for", "Older sessions and their logs are deleted to save space.");
  const keepValue = document.createElement("select");
  keepValue.className = "select";
  for (const n of [5, 10, 20, 50, 100]) {
    const option = document.createElement("option");
    option.value = String(n);
    option.textContent = `${n} sessions`;
    option.selected = n === settings.keep_sessions;
    keepValue.appendChild(option);
  }
  keepValue.onchange = () => setKeepSessions(Number(keepValue.value));
  keep.right.appendChild(keepValue);

  const logsRow = row("Session logs", places.logs);
  logsRow.right.append(
    button("Open folder", () => revealFolder(places.logs)),
    confirming("Delete all", "Click again to delete", async () => {
      await clearSessionLogs();
      store.redraw();
    })
  );

  return section("Session logs", keep.row, logsRow.row);
}

function aboutPage(settings: Settings, version: string): HTMLElement[] {
  const versionRow = row("Omoio", "Checking downloads a newer version if there is one. It installs when you restart.");
  const [updateSaid, updateButton] = updateControls();
  versionRow.right.append(updateSaid, value(version), updateButton);
  const autoRow = row(
    "Update Omoio automatically",
    "Looks for a new version when it starts and every few hours after. When off, Omoio only looks when you press the button above."
  );
  autoRow.right.appendChild(toggle(settings.auto_update, setAutoUpdate));
  return [section(null, versionRow.row, autoRow.row)];
}

function filesPage(places: Places): HTMLElement[] {
  const count = store.get().games?.length ?? 0;
  const libraryRow = row(
    "Library",
    `${count} ${count === 1 ? "game" : "games"} · ${places.library}`
  );
  libraryRow.right.append(
    button("Open folder", () => revealFolder(places.library)),
    confirming("Forget all games", "Click again to forget", async () => {
      await forgetAllGames();
      store.setGames(await listGames());
    })
  );

  const coversRow = row("Cover art", places.covers);
  coversRow.right.appendChild(button("Open folder", () => revealFolder(places.covers)));

  const emulatorFolder = row("RPCS3 folder", places.rpcs3);
  emulatorFolder.right.appendChild(button("Open folder", () => revealFolder(places.rpcs3)));

  const note = document.createElement("div");
  note.className = "note plain";
  note.textContent =
    "Forgetting games empties the list only. Omoio never deletes the game files themselves.";
  return [section(null, libraryRow.row, coversRow.row, emulatorFolder.row), note];
}

const TITLES: Record<SettingsPage, string> = {
  general: "General",
  toys: "Toys and figures",
  covers: "Covers",
  files: "Files",
  about: "About and updates",
};

export async function renderSettings(): Promise<View> {
  const page = store.get().settingsPage;
  const [places, settings, version] = await Promise.all([getPlaces(), getSettings(), getVersion()]);
  const pages: Record<SettingsPage, () => HTMLElement[] | Promise<HTMLElement[]>> = {
    general: () => generalPage(places, settings),
    toys: () => toysPage(places),
    covers: () => coversPage(settings),
    files: () => filesPage(places),
    about: () => aboutPage(settings, version),
  };

  const content = document.createElement("div");
  content.className = "hw";
  content.append(...(await pages[page]()));
  return { title: TITLES[page], subtitle: page === "about" ? `Omoio ${version}` : "", content };
}
