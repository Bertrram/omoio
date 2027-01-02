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
  setPlaceLine,
  setHideSpecialEditions,
  setOwnFiguresOnly,
  setKeepSessions,
  setLanguage,
  setRawgKey,
  setRegion,
  setShowSkylanders,
  setStartFullscreen,
  setStartInBigPicture,
  setUsername,
  showsSkylanders,
} from "../api";
import { pickFigureFiles, tellAdded } from "../components/addedFigures";
import { menuButtonName, pickMenuButton } from "../components/menuButton";
import { rename } from "../coop/session";
import { updateControls } from "../components/omoioUpdate";
import { openReleases, openWhatsNew } from "../components/whatsNew";
import { button, confirming, factRow, row, savesTo, section, select, toggle, value, type SettingRow } from "../components/settingRow";
import { language, LANGUAGES, plural, said, searchWords, t } from "../language";
import { ON_LINUX } from "../linux";
import lucideLicence from "../icons/LUCIDE-LICENSE.txt?raw";
import { store, type SettingsPage } from "../state";
import { whereCredit } from "../where/credit";
import type { View } from "./view";

/// The list of languages the General page opens at, if any.
let toLanguage: "omoio" | "game" | null = null;

/// Opens Settings at the game language, from a game's own page.
export function openGameLanguage(): void {
  toLanguage = "game";
  store.openSettings("general");
}

const RELOADED = "language-changed";

/// Opens Settings where it was before a new language loaded the page again.
export function reopenAfterLanguage(): void {
  if (!sessionStorage.getItem(RELOADED)) return;
  sessionStorage.removeItem(RELOADED);
  toLanguage = "omoio";
  store.openSettings("general");
}

/// The language Omoio is in. The page has its texts from when it loaded, so
/// it loads again.
function omoiosLanguage(picked: string): SettingRow {
  const made = row(t("Omoio's language"), t("For Omoio itself. Games have their own, below."), searchWords("language ## search words"));
  // The page can be in English although another was picked (language.ts). The
  // list says so then, as a pick can't be picked again.
  if (picked in LANGUAGES) picked = language;
  const field = select(
    [{ value: "windows", label: t("Same as Windows") }, ...Object.entries(LANGUAGES).map(([value, label]) => ({ value, label }))],
    picked
  );
  field.onchange = async () => {
    try {
      await setLanguage(field.value);
    } catch (err) {
      field.value = picked;
      return made.say(typeof err === "string" ? err : t("Couldn't change the language."), field);
    }
    sessionStorage.setItem(RELOADED, "1");
    location.reload();
  };
  made.right.append(field);
  return made;
}

/// Brings a list of languages into sight with the keyboard on it. While Omoio
/// starts the page is drawn more than once, and only one of them is shown.
function openAt({ row, right }: SettingRow): void {
  requestAnimationFrame(() => {
    if (!row.isConnected) return;
    toLanguage = null;
    row.scrollIntoView({ block: "center" });
    right.querySelector("select")!.focus({ preventScroll: true });
  });
}

async function generalPage(): Promise<HTMLElement[]> {
  const [places, settings, account, regions, languages] = await Promise.all([
    getPlaces(),
    getSettings(),
    getAccount(),
    listRegions(),
    listLanguages(),
  ]);

  const fullscreen = row(t("Start games in fullscreen"), t("Otherwise the game fills Omoio's window. F11 switches while playing."));
  fullscreen.right.append(toggle(settings.start_fullscreen, setStartFullscreen));

  const bigPicture = row(t("Open Omoio in Big Picture"), t("For a PC under a TV. It fills the screen and works with a controller."));
  bigPicture.right.append(toggle(settings.start_in_big_picture, setStartInBigPicture));

  const copies = row(t("Copy saves after playing"), t("Omoio keeps the newest 10 for each game, and the last one from each of the latest 4 days you played it. Copies you make yourself are never removed."));
  copies.right.append(toggle(settings.copy_saves_after_play, setCopySavesAfterPlay));

  const frames = row(t("Show frames per second"), t("A small counter in the corner of the game. Counts from the next start. Not for 3DS games."), searchWords("fps framerate frame rate ## search words"));
  frames.right.append(toggle(settings.show_fps, setShowFps));

  const games = row(t("Games folder"), t("Where archives are unpacked. Other games stay where they are."));
  const folder = value(places.games_folder ?? t("Not chosen yet"));
  folder.classList.add("path");
  folder.title = folder.textContent!;
  games.right.append(
    folder,
    button(t("Change"), async () => {
      const picked = await open({
        directory: true,
        multiple: false,
        title: t("Choose where to keep your games"),
      });
      if (typeof picked !== "string") return;
      try {
        await setGamesFolder(picked);
        folder.textContent = folder.title = picked;
        games.say("");
      } catch (err) {
        games.say(typeof err === "string" ? err : t("Couldn't save that folder."));
      }
    })
  );

  const name = row(t("Username"), t("The name PS3 games show for you. Use A to Z, numbers, spaces, - and _."));
  const nameField = document.createElement("input");
  nameField.className = "text-in";
  nameField.maxLength = 16;
  nameField.spellcheck = false;
  nameField.value = account.username;
  savesTo(name, nameField, async () => {
    nameField.value = await setUsername(nameField.value);
  }, t("Couldn't save that name."));

  const forFriends = row(t("Name friends see"), t("What a friend sees you called when you play together online."));
  const friendsField = document.createElement("input");
  friendsField.className = "text-in";
  friendsField.maxLength = 24;
  friendsField.spellcheck = false;
  friendsField.value = settings.friends_see ?? "";
  savesTo(forFriends, friendsField, async () => {
    friendsField.value = await rename(friendsField.value);
  }, t("Couldn't keep that name. Try another."));

  const region = row(t("Region"), t("For PS3 games. Also their language, unless you pick one below."));
  const regionField = select(
    regions.map((choice) => ({ value: choice.id, label: `${said(choice.name)} · ${said(choice.language)}` })),
    account.region
  );
  savesTo(region, regionField, () => setRegion(regionField.value), t("Couldn't change the region."));

  const language = row(
    t("Game language"),
    t("The language PS3, Wii U, Wii and GameCube games start in, when your copy has it. A disc often has only the languages of the region it was sold in. 3DS games keep the language set in Azahar.")
  );
  const languageField = select(
    [
      { value: "", label: t("As each emulator has it") },
      ...languages.map((choice) => ({ value: choice.id, label: said(choice.name) })),
    ],
    settings.game_language ?? ""
  );
  // Which consoles don't have the language picked, under the hint.
  const note = document.createElement("div");
  note.className = "setting-hint";
  language.row.querySelector(".setting-hint")!.after(note);
  const showNote = () => {
    note.textContent = said(languages.find((choice) => choice.id === languageField.value)?.note ?? "");
  };
  showNote();
  savesTo(language, languageField, () => {
    showNote();
    return setGameLanguage(languageField.value || null);
  }, t("Couldn't change the game language."));
  const ours = omoiosLanguage(settings.omoio_language ?? "en");
  if (toLanguage) openAt(toLanguage === "omoio" ? ours : language);

  return [
    section(t("Playing"), fullscreen.row, bigPicture.row, copies.row, frames.row, games.row),
    section(t("Name, region and language"), name.row, forFriends.row, region.row, ours.row, language.row),
  ];
}

async function coversPage(): Promise<HTMLElement[]> {
  const settings = await getSettings();
  const covers = row(t("Real covers from RAWG"), t("A picture from RAWG in place of the game's own. Needs a free RAWG key."));
  const key = row(t("RAWG key"), t("Stays on this computer."));
  const field = document.createElement("input");
  field.className = "text-in";
  field.type = "password";
  field.spellcheck = false;
  field.placeholder = t("Paste your key");
  field.value = settings.rawg_key ?? "";
  const getKey = document.createElement("button");
  getKey.className = "link-btn";
  getKey.textContent = t("Get a free key");
  getKey.onclick = () => void openUrl("https://rawg.io/apidocs");

  const lookUp = async () => {
    key.say(t("Looking up covers…"));
    try {
      const found = await fetchCovers();
      key.say(plural(found, "{n} cover", "{n} covers"));
    } catch (err) {
      key.say(typeof err === "string" ? err : t("Couldn't reach RAWG."), field);
    }
    store.setGames(await listGames());
  };
  field.onchange = async () => {
    try {
      await setRawgKey(field.value.trim());
    } catch (err) {
      return key.say(typeof err === "string" ? err : t("Couldn't save the key."), field);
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

  const menu = row(t("Menu button"), t("Opens the portal, base and Toy Pad menus while playing. So do Insert and Tab."));
  const key = document.createElement("span");
  key.className = "d-key";
  key.textContent = name;
  menu.right.append(
    key,
    button(t("Change"), async () => menu.say((await pickMenuButton(key)) ?? ""))
  );

  const counted = (n: number) => plural(n, "{n} figure", "{n} figures");
  const toys = row(t("Toy figures"), t("Figure files you already have. You don't need any, the menus make new ones."));
  const count = value(counted(had.length));
  toys.right.append(
    count,
    button(t("Add figures"), async () => {
      const paths = await pickFigureFiles();
      if (paths.length === 0) return;
      const recount = async () => void (count.textContent = counted((await figures()).length));
      try {
        const answers = await addFigures(paths);
        await recount();
        await tellAdded(answers, paths, recount);
      } catch (err) {
        toys.say(typeof err === "string" ? err : t("Couldn't add those files."));
      }
    }),
    button(t("Open folder"), () => revealFolder(places.figures))
  );

  const place = row(t("Show Skylanders at the top"), t("And in Big Picture, once you have played a Skylanders game."));
  place.right.append(
    toggle(settings.show_skylanders, async (on) => {
      await setShowSkylanders(on);
      store.setShowsSkylanders(await showsSkylanders());
    })
  );
  const capture = row(
    t("Hide the figure menus from streams"),
    t("Leaves the portal, base and Toy Pad menus out of streams, recordings and screenshots of your screen. Leave it off if you play this PC over a stream, or you won't see them yourself.")
  );
  capture.right.append(toggle(settings.hide_menu_from_capture, setHideMenuFromCapture));
  const own = row(
    t("Only the game's own figures"),
    t("The portal menu keeps to the figures made for the Skylanders game you play. Those from earlier games are in one tab of their own, and nothing is deleted.")
  );
  own.right.append(toggle(settings.own_figures_only, setOwnFiguresOnly));
  const line = row(
    t("Name the menu button in Trap Team"),
    t("When Trap Team on the Wii U asks for a Skylander, a line on the screen says which button opens the menu.")
  );
  line.right.append(ON_LINUX ? value(t("Not on Linux yet")) : toggle(settings.place_line, setPlaceLine));
  const special = row(
    t("Hide special editions"),
    t("Leaves the Legendary, holiday and other special editions out of the portal menu. The ones you've saved stay under Saved, and nothing is deleted.")
  );
  special.right.append(toggle(settings.hide_special_editions, setHideSpecialEditions));
  return [section(null, menu.row, line.row, toys.row, own.row, special.row, place.row, capture.row)];
}

/// Why the logs didn't all go, for the row that takes the place of the one
/// that was pressed.
let notDeleted = "";

/// How long session logs are kept and where, at the top of the Logs page.
export async function logSettings(): Promise<HTMLElement[]> {
  const [places, settings] = await Promise.all([getPlaces(), getSettings()]);
  const keep = row(t("Keep logs for"), t("Older sessions and their logs are deleted to save space."));
  const field = select(
    [5, 10, 20, 50, 100].map((n) => ({ value: String(n), label: plural(n, "{n} session", "{n} sessions") })),
    String(settings.keep_sessions)
  );
  savesTo(keep, field, () => setKeepSessions(Number(field.value)), t("Couldn't save that."));

  const logs = factRow(t("Session logs"), places.logs);
  logs.say(notDeleted);
  notDeleted = "";
  logs.right.append(
    button(t("Open folder"), () => revealFolder(places.logs)),
    confirming(t("Delete all"), t("Click again to delete"), t("Deleting…"), async () => {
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
  const omoio = row("Omoio", ON_LINUX ? "" : t("A newer version is downloaded here and installs when you restart."));
  omoio.right.append(...updateControls(), value(version));
  // The button last, as on every row.
  omoio.right.append(...omoio.right.querySelectorAll(".small-btn"));
  const auto = row(t("Update Omoio automatically"), t("Looks when it starts and every few hours. When off, only when you check."));
  auto.right.append(toggle(settings.auto_update, setAutoUpdate));

  const news = row(t("What's new"), t("In this version, and in every one before it."));
  news.right.append(button(t("All releases"), openReleases), button(t("See what's new"), openWhatsNew));

  const icons = row(t("Icons"), t("The icons are Lucide's, used under the ISC licence."));
  const licence = document.createElement("pre");
  licence.className = "session-list licence";
  licence.textContent = lucideLicence;
  licence.hidden = true;
  const read = button(t("Read the licence"), (b) => {
    licence.hidden = !licence.hidden;
    b.textContent = licence.hidden ? t("Read the licence") : t("Hide the licence");
  });
  icons.right.append(read);
  // In the row itself, so it opens in a search too.
  icons.row.append(licence);
  const places = row(t("Places in Skylanders"));
  places.row.querySelector(".setting-hint")!.append(whereCredit());
  return [section(null, omoio.row, ...(ON_LINUX ? [] : [auto.row]), news.row, icons.row, places.row)];
}

async function filesPage(): Promise<HTMLElement[]> {
  const places = await getPlaces();
  const count = store.get().games?.length ?? 0;
  const library = factRow(t("Library"), places.library);
  library.right.append(
    value(plural(count, "{n} game", "{n} games")),
    button(t("Open folder"), () => revealFolder(places.library)),
    confirming(t("Forget all games"), t("Click again to forget"), t("Forgetting…"), async () => {
      await forgetAllGames();
      store.setGames(await listGames());
    })
  );

  const covers = factRow(t("Cover art"), places.covers);
  covers.right.append(button(t("Open folder"), () => revealFolder(places.covers)));
  const rpcs3 = factRow(t("RPCS3 folder"), places.rpcs3);
  rpcs3.right.append(button(t("Open folder"), () => revealFolder(places.rpcs3)));

  const note = document.createElement("div");
  note.className = "note";
  note.textContent = t("Forgetting games empties the list only. Omoio never deletes the game files themselves.");
  return [section(null, library.row, covers.row, rpcs3.row, note)];
}

const PAGES: Record<SettingsPage, { title: string; draw: () => Promise<HTMLElement[]> }> = {
  general: { title: t("General"), draw: generalPage },
  toys: { title: t("Toys and figures"), draw: toysPage },
  covers: { title: t("Covers"), draw: coversPage },
  files: { title: t("Files"), draw: filesPage },
  about: { title: t("About and updates"), draw: aboutPage },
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
