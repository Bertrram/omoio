import { getVersion } from "@tauri-apps/api/app";
import { open } from "@tauri-apps/plugin-dialog";
import { openUrl } from "@tauri-apps/plugin-opener";
import {
  addFigures,
  clearSessionLogs,
  fetchCovers,
  figures,
  forgetAllGames,
  getAccount,
  getPlaces,
  getSettings,
  listGames,
  listLanguages,
  listRegions,
  revealFolder,
  setAutoUpdate,
  setCopySavesAfterPlay,
  setShowFps,
  setCovers,
  setGameLanguage,
  setGamesFolder,
  setHideMenuFromCapture,
  setKeepSessions,
  setRawgKey,
  setRegion,
  setShowSkylanders,
  setStartFullscreen,
  setStartInBigPicture,
  setUsername,
  showsSkylanders,
} from "../api";
import { menuButtonName, pickMenuButton } from "../components/menuButton";
import { updateControls } from "../components/omoioUpdate";
import { openReleases, openWhatsNew } from "../components/whatsNew";
import { button, confirming, factRow, row, savesTo, section, select, toggle, value } from "../components/settingRow";
import lucideLicence from "../icons/LUCIDE-LICENSE.txt?raw";
import { store, type SettingsPage } from "../state";
import type { View } from "./view";

let toLanguage = false;

/// Opens Settings at the game language, from a game's own page.
export function openGameLanguage(): void {
  toLanguage = true;
  store.openSettings("general");
}

async function generalPage(): Promise<HTMLElement[]> {
  const [places, settings, account, regions, languages] = await Promise.all([
    getPlaces(),
    getSettings(),
    getAccount(),
    listRegions(),
    listLanguages(),
  ]);

  const fullscreen = row("Start games in fullscreen", "Otherwise the game fills Omoio's window. F11 switches while playing.");
  fullscreen.right.append(toggle(settings.start_fullscreen, setStartFullscreen));

  const bigPicture = row("Open Omoio in Big Picture", "For a PC under a TV. It fills the screen and works with a controller.");
  bigPicture.right.append(toggle(settings.start_in_big_picture, setStartInBigPicture));

  const copies = row("Copy saves after playing", "Omoio keeps the newest 10 for each game. Copies you make yourself are never removed.");
  copies.right.append(toggle(settings.copy_saves_after_play, setCopySavesAfterPlay));

  const frames = row("Show frames per second", "A small counter in the corner of the game. Counts from the next start. Not for 3DS games.", "fps framerate frame rate");
  frames.right.append(toggle(settings.show_fps, setShowFps));

  const games = row("Games folder", "Where archives are unpacked. Other games stay where they are.");
  const folder = value(places.games_folder ?? "Not chosen yet");
  folder.classList.add("path");
  folder.title = folder.textContent!;
  games.right.append(
    folder,
    button("Change", async () => {
      const picked = await open({
        directory: true,
        multiple: false,
        title: "Choose where to keep your games",
      });
      if (typeof picked !== "string") return;
      try {
        await setGamesFolder(picked);
        folder.textContent = folder.title = picked;
        games.say("");
      } catch (err) {
        games.say(typeof err === "string" ? err : "Couldn't save that folder.");
      }
    })
  );

  const name = row("Username", "The name PS3 games show for you. Use A to Z, numbers, spaces, - and _.");
  const nameField = document.createElement("input");
  nameField.className = "text-in";
  nameField.maxLength = 16;
  nameField.spellcheck = false;
  nameField.value = account.username;
  savesTo(name, nameField, async () => {
    nameField.value = await setUsername(nameField.value);
  }, "Couldn't save that name.");

  const region = row("Region", "For PS3 games. Also their language, unless you pick one below.");
  const regionField = select(
    regions.map((choice) => ({ value: choice.id, label: `${choice.name} · ${choice.language}` })),
    account.region
  );
  savesTo(region, regionField, () => setRegion(regionField.value), "Couldn't change the region.");

  const language = row(
    "Game language",
    "The language PS3, Wii U, Wii and GameCube games start in, when your copy has it. A disc often has only the languages of the region it was sold in. 3DS games keep the language set in Azahar."
  );
  const languageField = select(
    [
      { value: "", label: "As each emulator has it" },
      ...languages.map((choice) => ({ value: choice.id, label: choice.name })),
    ],
    settings.game_language ?? ""
  );
  // Which consoles don't have the language picked, under the hint.
  const note = document.createElement("div");
  note.className = "setting-hint";
  language.row.querySelector(".setting-hint")!.after(note);
  const showNote = () => {
    note.textContent = languages.find((choice) => choice.id === languageField.value)?.note ?? "";
  };
  showNote();
  savesTo(language, languageField, () => {
    showNote();
    return setGameLanguage(languageField.value || null);
  }, "Couldn't change the game language.");
  if (toLanguage) {
    toLanguage = false;
    requestAnimationFrame(() => {
      language.row.scrollIntoView({ block: "center" });
      languageField.focus({ preventScroll: true });
    });
  }

  return [
    section("Playing", fullscreen.row, bigPicture.row, copies.row, frames.row, games.row),
    section("Name, region and language", name.row, region.row, language.row),
  ];
}

async function coversPage(): Promise<HTMLElement[]> {
  const settings = await getSettings();
  const covers = row("Real covers from RAWG", "A picture from RAWG in place of the game's own. Needs a free RAWG key.");
  const key = row("RAWG key", "Stays on this computer.");
  const field = document.createElement("input");
  field.className = "text-in";
  field.type = "password";
  field.spellcheck = false;
  field.placeholder = "Paste your key";
  field.value = settings.rawg_key ?? "";
  const getKey = document.createElement("button");
  getKey.className = "link-btn";
  getKey.textContent = "Get a free key";
  getKey.onclick = () => void openUrl("https://rawg.io/apidocs");

  const lookUp = async () => {
    key.say("Looking up covers…");
    try {
      const found = await fetchCovers();
      key.say(found === 1 ? "1 cover" : `${found} covers`);
    } catch (err) {
      key.say(typeof err === "string" ? err : "Couldn't reach RAWG.", field);
    }
    store.setGames(await listGames());
  };
  field.onchange = async () => {
    try {
      await setRawgKey(field.value.trim());
    } catch (err) {
      return key.say(typeof err === "string" ? err : "Couldn't save the key.", field);
    }
    if (settings.covers && field.value.trim()) await lookUp();
  };
  covers.right.append(
    toggle(settings.covers, async (next) => {
      await setCovers(next);
      settings.covers = next;
      key.row.classList.toggle("gone", !next);
      if (next && field.value.trim()) await lookUp();
      else store.setGames(await listGames());
    })
  );
  key.right.append(getKey, field);
  key.row.classList.toggle("gone", !settings.covers);
  return [section(null, covers.row, key.row)];
}

/// What the menus over a game need: the button that opens them, and figure
/// files the user already has.
async function toysPage(): Promise<HTMLElement[]> {
  const [places, had, name, settings] = await Promise.all([getPlaces(), figures(), menuButtonName(), getSettings()]);

  const menu = row("Menu button", "Opens the portal, base and Toy Pad menus while playing. So do Insert and Tab.");
  const key = document.createElement("span");
  key.className = "d-key";
  key.textContent = name;
  menu.right.append(
    key,
    button("Change", async () => menu.say((await pickMenuButton(key)) ?? ""))
  );

  const counted = (n: number) => (n === 1 ? "1 figure" : `${n} figures`);
  const toys = row("Toy figures", "Figure files you already have. You don't need any, the menus make new ones.");
  const count = value(counted(had.length));
  toys.right.append(
    count,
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
        count.textContent = counted((await figures()).length);
        toys.say(added < paths.length ? "Some were already there." : "");
      } catch (err) {
        toys.say(typeof err === "string" ? err : "Couldn't add those files.");
      }
    }),
    button("Open folder", () => revealFolder(places.figures))
  );

  const place = row("Show Skylanders at the top", "And in Big Picture, once you have played a Skylanders game.");
  place.right.append(
    toggle(settings.show_skylanders, async (on) => {
      await setShowSkylanders(on);
      store.setShowsSkylanders(await showsSkylanders());
    })
  );
  const capture = row(
    "Hide the figure menus from streams",
    "Leaves the portal, base and Toy Pad menus out of streams, recordings and screenshots of your screen. Leave it off if you play this PC over a stream, or you won't see them yourself."
  );
  capture.right.append(toggle(settings.hide_menu_from_capture, setHideMenuFromCapture));
  return [section(null, menu.row, toys.row, place.row, capture.row)];
}

/// Why the logs didn't all go, for the row that takes the place of the one
/// that was pressed.
let notDeleted = "";

/// How long session logs are kept and where, at the top of the Logs page.
export async function logSettings(): Promise<HTMLElement[]> {
  const [places, settings] = await Promise.all([getPlaces(), getSettings()]);
  const keep = row("Keep logs for", "Older sessions and their logs are deleted to save space.");
  const field = select(
    [5, 10, 20, 50, 100].map((n) => ({ value: String(n), label: `${n} sessions` })),
    String(settings.keep_sessions)
  );
  savesTo(keep, field, () => setKeepSessions(Number(field.value)), "Couldn't save that.");

  const logs = factRow("Session logs", places.logs);
  logs.say(notDeleted);
  notDeleted = "";
  logs.right.append(
    button("Open folder", () => revealFolder(places.logs)),
    confirming("Delete all", "Click again to delete", "Deleting…", async () => {
      try {
        await clearSessionLogs();
      } catch (err) {
        notDeleted = String(err);
        throw err;
      } finally {
        // Some may be gone even when one wouldn't go.
        store.redraw();
      }
    })
  );
  return [keep.row, logs.row];
}

async function aboutPage(): Promise<HTMLElement[]> {
  const [settings, version] = await Promise.all([getSettings(), getVersion()]);
  const omoio = row("Omoio", "A newer version is downloaded here and installs when you restart.");
  omoio.right.append(...updateControls(), value(version));
  // The button last, as on every row.
  omoio.right.append(omoio.right.querySelector(".small-btn")!);
  const auto = row("Update Omoio automatically", "Looks when it starts and every few hours. When off, only when you check.");
  auto.right.append(toggle(settings.auto_update, setAutoUpdate));

  const news = row("What's new", "In this version, and in every one before it.");
  news.right.append(button("All releases", openReleases), button("See what's new", openWhatsNew));

  const icons = row("Icons", "The icons are Lucide's, used under the ISC licence.");
  const licence = document.createElement("pre");
  licence.className = "session-list licence";
  licence.textContent = lucideLicence;
  licence.hidden = true;
  const read = button("Read the licence", (b) => {
    licence.hidden = !licence.hidden;
    b.textContent = licence.hidden ? "Read the licence" : "Hide the licence";
  });
  icons.right.append(read);
  // In the row itself, so it opens in a search too.
  icons.row.append(licence);
  return [section(null, omoio.row, auto.row, news.row, icons.row)];
}

async function filesPage(): Promise<HTMLElement[]> {
  const places = await getPlaces();
  const count = store.get().games?.length ?? 0;
  const library = factRow("Library", places.library);
  library.right.append(
    value(`${count} ${count === 1 ? "game" : "games"}`),
    button("Open folder", () => revealFolder(places.library)),
    confirming("Forget all games", "Click again to forget", "Forgetting…", async () => {
      await forgetAllGames();
      store.setGames(await listGames());
    })
  );

  const covers = factRow("Cover art", places.covers);
  covers.right.append(button("Open folder", () => revealFolder(places.covers)));
  const rpcs3 = factRow("RPCS3 folder", places.rpcs3);
  rpcs3.right.append(button("Open folder", () => revealFolder(places.rpcs3)));

  const note = document.createElement("div");
  note.className = "note";
  note.textContent = "Forgetting games empties the list only. Omoio never deletes the game files themselves.";
  return [section(null, library.row, covers.row, rpcs3.row, note)];
}

const PAGES: Record<SettingsPage, { title: string; draw: () => Promise<HTMLElement[]> }> = {
  general: { title: "General", draw: generalPage },
  toys: { title: "Toys and figures", draw: toysPage },
  covers: { title: "Covers", draw: coversPage },
  files: { title: "Files", draw: filesPage },
  about: { title: "About and updates", draw: aboutPage },
};

/// The cards of one of these pages, for the page and for the search.
export function settingsCards(page: SettingsPage): Promise<HTMLElement[]> {
  return PAGES[page].draw();
}

export async function renderSettings(): Promise<View> {
  const page = store.get().settingsPage;
  const content = document.createElement("div");
  content.className = "hw";
  content.append(...(await settingsCards(page)));
  return { title: PAGES[page].title, subtitle: "", content };
}
