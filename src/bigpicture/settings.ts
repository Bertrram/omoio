import { getVersion } from "@tauri-apps/api/app";
import {
  backUpSaves,
  clearPreparedGraphics,
  controllerView,
  emulatorVersions,
  fetchCovers,
  communityPacks,
  gameSaves,
  gameSettings,
  getAccount,
  getHardwareInfo,
  getSettings,
  listGames,
  keepBackup,
  listLanguages,
  listRegions,
  portalButton,
  preparedGraphics,
  cancelCommunity,
  onCommunityProgress,
  onSavesCopied,
  ADDED_BY_YOU,
  refreshCommunity,
  removeCommunityPack,
  restoreSaves,
  setBigPictureText,
  setButtonsShownAs,
  setCopySavesAfterPlay,
  setCovers,
  setGameLanguage,
  setGameSettings,
  setCommunityPack,
  setHideMenuFromCapture,
  setPlaceLine,
  setHideSpecialEditions,
  setOwnFiguresOnly,
  setPicture,
  setPortalButton,
  setRegion,
  setShowFps,
  setSmooth,
  setStartInBigPicture,
  startSavesOver,
  settingsToCome,
  EMULATOR_OF,
  OWN_PORTAL,
  type Account,
  type BigPictureText,
  type ControllerView,
  type EmulatorVersion,
  type Game,
  type GameOption,
  type GameSettings,
  type HardwareInfo,
  type LanguageChoice,
  type Packs,
  type Picture,
  type RegionChoice,
  type SaveBackup,
  type Settings,
  type Smooth,
  type Toy,
  type Trophies,
} from "../api";
import { icon } from "../components/icons";
import { shownInGames } from "../components/gameButtons";
import { changedCount, putAllBack, GRAPHICS_COME_BACK, GROUP_TITLES, nothingFaster, nothingLarger, OMOIOS_CHOICE, PICTURE_AND_RATE, PICTURE_NAMES, pictureNow, pictureWords, SIXTY, FRAMES, onlySixty, ownRate, pastScreen, rateWords } from "../components/gameSettingsSheet";
import {
  ASK_HINT,
  ASK_LABEL,
  askAboutPortal,
  asksAboutPortal,
  changePortal,
  GAMES_HINT,
  GAMES_LABEL,
  gamesForPortal,
  lookForPortal,
  onPortalChange,
  playOnOwnPortal,
  PORTAL_NAME,
  portalButtonLabel,
  portalNow,
  portalWordsInFull,
} from "../components/realPortal";
import { aboutCopies, aboutStartingOver, copiedWhen } from "../components/savesSheet";
import { fileSize } from "../sizeText";
import { NEW_BEFORE, WHATS_NEW } from "../components/whatsNew";
import { BUTTONS_AS, BUTTONS_AS_HELP, showButtonsAs } from "../components/padNames";
import {
  HIDDEN_TROPHY,
  trophyBar,
  trophyGrade,
  trophyGrades,
  trophyGroups,
  trophyNote,
  trophyPicture,
  trophyProgress,
  trophyWhen,
} from "../trophies";
import { momentText } from "../playTime";
import { store } from "../state";
import { h, heading, listPage, navButton, row, switchRow, type Choice, type Kit, type Screen, type Section } from "./kit";
import { padScreen } from "./pad";
import { TEXT_SIZES } from "../menu/text";
import { LANGUAGES, language, number, plural, said, t } from "../language";
import { ON_LINUX } from "../linux";

/// Settings in Big Picture: the ones a controller can change. Anything that
/// needs typing, a folder or a file stays on the desktop, and says so rather
/// than being left out without a word.

/// What the button opens, for each toy, in the order they are named together.
const TOY_MENUS: { toy: Toy; opens: string }[] = [
  { toy: "skylanders", opens: t("It opens the portal menu during a Skylanders game.") },
  { toy: "infinity", opens: t("It opens the base menu during a Disney Infinity game.") },
  { toy: "toypad", opens: t("It opens the Toy Pad menu during a LEGO Dimensions game.") },
];

/// The button setting's name, by the toys in the library.
const MENUS_LABEL: Record<string, string> = {
  skylanders: t("Skylanders portal menu"),
  infinity: t("Disney Infinity base menu"),
  toypad: t("LEGO Dimensions Toy Pad menu"),
  "skylanders+infinity": t("Portal and base menus"),
  "skylanders+toypad": t("Portal and Toy Pad menus"),
  "infinity+toypad": t("Base and Toy Pad menus"),
  "skylanders+infinity+toypad": t("Portal, base and Toy Pad menus"),
};

function problem(err: unknown, fallback: string): string {
  return typeof err === "string" ? err : fallback;
}

function gigabytes(bytes: number): string {
  return t("{n} GB", { n: number(bytes / 1024 ** 3) });
}

/// The language every game starts in, on the Settings screen and on a game's
/// own. `settings` is the caller's copy, kept as it is saved.
function languageRow(kit: Kit, screen: Screen, settings: Settings, languages: LanguageChoice[]): HTMLElement {
  const chosen = languages.find((choice) => choice.id === settings.game_language);
  const unset = t("As each emulator has it");
  return row(
    "gen:language",
    t("Game language"),
    chosen?.name ?? unset,
    async () => {
      const choices: Choice[] = [
        { value: "", label: unset },
        ...languages.map((choice) => ({ value: choice.id, label: choice.name })),
      ];
      const picked = await kit.pick(t("Game language"), choices, chosen?.id ?? "");
      if (picked === null || picked === (chosen?.id ?? "")) return;
      try {
        await setGameLanguage(picked || null);
        settings.game_language = picked || undefined;
      } catch (err) {
        kit.say(problem(err, t("Couldn't change the game language.")));
      }
      kit.redraw(screen);
    },
    [
      t("For PS3, Wii U, Wii and GameCube games, when your copy has it. A disc often has only the languages of the region it was sold in. 3DS games keep the language set in Azahar."),
      said(chosen?.note ?? ""),
    ].join(" ").trim()
  );
}

/// By the source Rust gives, which stays English.
function madeBy(source: string): string {
  switch (source) {
    case "the RPCS3 community":
      return t("Fixes and changes to the game, made by the RPCS3 community or Omoio.");
    case "the Cemu community":
      return t("Fixes and changes to the game, made by the Cemu community.");
    case "the Dolphin community":
      return t("Fixes and changes to the game, made by the Dolphin community.");
    default:
      return t("Fixes and changes to the game, made by the emulator's community.");
  }
}

// ---- the Settings screen ----

export type Category = "general" | "controllers" | "system";

const CATEGORIES: [Category, string][] = [
  ["general", t("General")],
  ["controllers", t("Controllers")],
  ["system", t("System")],
];

interface General {
  settings: Settings;
  account: Account;
  regions: RegionChoice[];
  languages: LanguageChoice[];
}

interface Controllers {
  view: ControllerView;
  portal: string;
  /// A value of BUTTONS_AS.
  shownAs: string;
  /// Which games show the buttons chosen here, or nothing.
  inGames: string;
}

interface System {
  hardware: HardwareInfo;
  emulators: EmulatorVersion[];
  version: string;
}

export function settingsScreen(kit: Kit, cap: (input: string) => string, start: Category = "general"): Screen {
  let category = start;
  let general: General | null = null;
  let controllers: Controllers | null = null;
  let system: System | null = null;
  const asked = new Set<Category>();
  const failed = new Map<Category, string>();
  let pane: HTMLElement | null = null;

  const screen: Screen = {
    section: "settings",
    first: () => `cat:${category}`,
    draw() {
      const page = h("div", "bp-screen bp-settings");
      const cats = h("nav", "bp-cats");
      cats.setAttribute("aria-label", t("Settings"));
      cats.append(h("h1", "bp-page-title", t("Settings")));
      for (const [id, label] of CATEGORIES) {
        const button = navButton(`bp-cat${id === category ? " on" : ""}`, `cat:${id}`, () => {}, "cats");
        button.textContent = label;
        button.dataset.hint = "";
        button.dataset.category = id;
        cats.append(button);
      }
      pane = h("div", "bp-cat-pane bp-scroll");
      page.append(cats, pane);
      fill();
      return page;
    },
    // Landing on a category shows it; there is nothing to press.
    landed(el) {
      const id = el.dataset.category as Category | undefined;
      if (!id || id === category) return;
      category = id;
      el.parentElement?.querySelectorAll(".bp-cat").forEach((each) => each.classList.toggle("on", each === el));
      fill();
    },
    /// The players are read again under what is on show, which stays until
    /// they have been.
    padsChanged() {
      const known = controllers;
      if (!known) return;
      void controllerView("").then(
        (view) => {
          known.view = view;
          kit.redraw(screen);
        },
        () => {}
      );
    },
  };

  function fill(): void {
    if (!pane) return;
    const list = h("div", "bp-list");
    const shown = category === "general" ? drawGeneral() : category === "controllers" ? drawControllers() : drawSystem();
    list.append(...shown);
    pane.replaceChildren(list);
  }

  function load(which: Category, job: () => Promise<void>): HTMLElement[] {
    if (!asked.has(which)) {
      asked.add(which);
      job()
        .catch((err) => failed.set(which, problem(err, t("Couldn't read these settings."))))
        .finally(() => kit.redraw(screen));
    }
    const why = failed.get(which);
    if (why) return [row("opt:none", why, "")];
    return [h("div", "bp-quiet", t("Reading…"))];
  }

  function drawGeneral(): HTMLElement[] {
    if (!general) {
      return load("general", async () => {
        const [settings, account, regions, languages] = await Promise.all([
          getSettings(),
          getAccount(),
          listRegions(),
          listLanguages(),
        ]);
        general = { settings, account, regions, languages };
      });
    }
    const { settings, account, regions, languages } = general;
    const rows: HTMLElement[] = [heading(t("Big Picture"))];
    rows.push(
      switchRow(
        "gen:start",
        t("Open Omoio in Big Picture"),
        settings.start_in_big_picture,
        async (next) => {
          await setStartInBigPicture(next);
          settings.start_in_big_picture = next;
        },
        t("Starts on this screen, for a PC under a TV.")
      ),
      row(
        "gen:text",
        t("Text size"),
        (TEXT_SIZES.find((size) => size.value === settings.big_picture_text) ?? TEXT_SIZES[0]).label,
        async () => {
          const picked = await kit.pick(t("Text size"), TEXT_SIZES, settings.big_picture_text);
          if (picked === null || picked === settings.big_picture_text) return;
          try {
            await setBigPictureText(picked as BigPictureText);
            settings.big_picture_text = picked as BigPictureText;
            kit.resize(settings.big_picture_text);
          } catch (err) {
            kit.say(problem(err, t("Couldn't save that setting.")));
          }
          kit.redraw(screen);
        },
        t("For a small screen, or a TV far away.")
      ),
      row("gen:omoio-language", t("Omoio's language"), LANGUAGES[language], undefined, t("Changed in Settings on the desktop."))
    );

    rows.push(
      heading(t("Games")),
      switchRow(
        "gen:copies",
        t("Copy saves after playing"),
        settings.copy_saves_after_play,
        async (next) => {
          await setCopySavesAfterPlay(next);
          settings.copy_saves_after_play = next;
        },
        t("Omoio keeps the newest 10 for each game, and the last one from each of the latest 4 days you played it. Copies you make yourself are never removed.")
      ),
      switchRow(
        "gen:fps",
        t("Show frames per second"),
        settings.show_fps,
        async (next) => {
          await setShowFps(next);
          settings.show_fps = next;
        },
        t("A small counter in the corner of the game. Counts from the next start. Not for 3DS games.")
      )
    );
    if (settings.rawg_key) {
      rows.push(
        switchRow(
          "gen:covers",
          t("Real covers from RAWG"),
          settings.covers,
          async (next) => {
            await setCovers(next);
            settings.covers = next;
            if (next) await fetchCovers().catch(() => 0);
            store.setGames(await listGames());
          },
          t("A picture from RAWG in place of the game's own.")
        )
      );
    } else {
      rows.push(
        row("gen:covers", t("Real covers from RAWG"), t("Off"), undefined, t("Needs a free RAWG key, added in Settings on the desktop."))
      );
    }
    rows.push(
      placeLine(settings),
      switchRow(
        "gen:capture",
        t("Hide the figure menus from streams"),
        settings.hide_menu_from_capture,
        async (next) => {
          await setHideMenuFromCapture(next);
          settings.hide_menu_from_capture = next;
        },
        t("Leaves the menus out of streams and recordings. Leave it off if you play this PC over a stream.")
      ),
      switchRow(
        "gen:own-figures",
        t("Only the game's own figures"),
        settings.own_figures_only,
        async (next) => {
          await setOwnFiguresOnly(next);
          settings.own_figures_only = next;
        },
        t("The portal menu keeps to the figures made for the Skylanders game you play. Those from earlier games are in one tab of their own, and nothing is deleted.")
      ),
      switchRow(
        "gen:special-editions",
        t("Hide special editions"),
        settings.hide_special_editions,
        async (next) => {
          await setHideSpecialEditions(next);
          settings.hide_special_editions = next;
        },
        t("Leaves the Legendary, holiday and other special editions out of the portal menu. The ones you've saved stay under Saved, and nothing is deleted.")
      )
    );
    const region = regions.find((choice) => choice.id === account.region);
    rows.push(
      row(
        "gen:region",
        t("Region"),
        region ? `${region.name} · ${region.language}` : t("Not set"),
        async () => {
          const choices: Choice[] = regions.map((choice) => ({ value: choice.id, label: t("{name} · {language}", { name: choice.name, language: choice.language }) }));
          const picked = await kit.pick(t("Region"), choices, account.region);
          if (picked === null || picked === account.region) return;
          try {
            await setRegion(picked);
            account.region = picked;
          } catch (err) {
            kit.say(problem(err, t("Couldn't change the region.")));
          }
          kit.redraw(screen);
        },
        t("The PS3's region, and the language its games start in unless a game language is picked.")
      ),
      languageRow(kit, screen, settings, languages),
      row("gen:name", t("Username"), account.username || t("Not set"), undefined, t("Changed in Settings on the desktop, where there is a keyboard.")),
      row("gen:friends-see", t("Name friends see"), settings.friends_see || t("Not set"), undefined, t("Changed in Settings on the desktop, where there is a keyboard."))
    );
    return rows;
  }

  function drawControllers(): HTMLElement[] {
    if (!controllers) {
      return load("controllers", async () => {
        const [view, portal, settings, inGames] = await Promise.all([controllerView(""), portalButton(), getSettings(), shownInGames()]);
        controllers = { view, portal, shownAs: settings.buttons_shown_as ?? "", inGames };
      });
    }
    const { view } = controllers;
    const rows: HTMLElement[] = [heading(t("Players"))];
    view.players.forEach((player, at) => {
      const none = player.pad.handler === "None";
      const state = h("span", `bp-row-value${player.connected ? " live" : ""}`, player.connected || none ? said(player.pad.name) : t("Not plugged in"));
      const line = row(
        `pad:${at}`,
        t("Player {n}", { n: at + 1 }),
        state,
        // Read again on the way back, since the pad screen may change it.
        () => {
          controllers = null;
          asked.delete("controllers");
          kit.open(padScreen(kit, cap, at));
        },
        none ? t("Pick a pad") : player.connected ? t("Buttons and pad") : t("{name}, buttons and pad", { name: said(player.pad.name) })
      );
      line.dataset.hint = t("Open");
      rows.push(line);
    });

    rows.push(
      row(
        "pad:press",
        t("Set up by pressing a button"),
        t("On the desktop"),
        undefined,
        t("In Settings, under Controllers. The first controller you press there becomes player 1.")
      )
    );

    rows.push(heading(t("Buttons")));
    const buttons = controllers;
    rows.push(
      row(
        "pad:shown",
        t("Buttons shown as"),
        BUTTONS_AS.find((each) => each.value === buttons.shownAs)?.label ?? BUTTONS_AS[0].label,
        async () => {
          const picked = await kit.pick(t("Buttons shown as"), BUTTONS_AS, buttons.shownAs);
          if (picked === null || picked === buttons.shownAs) return;
          try {
            await setButtonsShownAs(picked);
            buttons.shownAs = picked;
            showButtonsAs(picked);
          } catch (err) {
            kit.say(problem(err, t("Couldn't save that setting.")));
          }
          kit.redraw(screen);
        },
        BUTTONS_AS_HELP
      )
    );
    if (buttons.inGames) rows.push(row("pad:in-games", t("Buttons for one game"), t("On the game's page"), undefined, buttons.inGames));
    const chord = h("span", "bp-row-value bp-caps");
    chord.innerHTML = `${cap("Back")}<span>+</span>${cap("Start")}`;
    rows.push(row("pad:chord", t("Back to Big Picture from a game"), chord, undefined, t("Press both together while playing.")));

    // One button opens every toy's menu, so the row names the menus of the
    // games in the library.
    const games = store.get().games ?? [];
    const menus = TOY_MENUS.filter(({ toy }) => games.some((game) => game.toy_menu && game.toy === toy));
    if (menus.length > 0 && controllers) {
      const known = controllers;
      const current = h("span", "bp-row-value bp-caps");
      current.innerHTML = cap(known.portal);
      // "Portal and base menus" for a library with more than one.
      const label = MENUS_LABEL[menus.map((menu) => menu.toy).join("+")];
      rows.push(
        row("pad:portal", label, current, async () => {
          const pressed = await kit.record(
            t("Press a button"),
            [...menus.map((menu) => menu.opens), t("The Home button is the best choice, since games don't use it.")].join(" ")
          );
          if (!pressed) return;
          try {
            await setPortalButton(pressed);
            known.portal = pressed;
          } catch (err) {
            kit.say(problem(err, t("Couldn't save that button.")));
          }
          kit.redraw(screen);
        }, t("The button that opens it while playing. Insert or Tab on the keyboard does too."))
      );
    }
    if (store.get().showsSkylanders || !asksAboutPortal() || !["not-plugged-in", undefined].includes(portalNow()?.state)) {
      rows.push(portalRow(kit, screen));
      const counted = gamesForPortal();
      if (counted) rows.push(switchRow("portal:games", GAMES_LABEL, counted.own === counted.all, playOnOwnPortal, GAMES_HINT));
      rows.push(switchRow("portal:ask", ASK_LABEL, asksAboutPortal(), askAboutPortal, ASK_HINT));
    }
    rows.push(row("pad:games", t("A game's own layout"), t("On the desktop"), undefined, t("Set in Settings, under Controllers, with Layout for.")));
    return rows;
  }

  function drawSystem(): HTMLElement[] {
    if (!system) {
      return load("system", async () => {
        const [hardware, emulators, version] = await Promise.all([getHardwareInfo(), emulatorVersions(), getVersion()]);
        system = { hardware, emulators, version };
      });
    }
    const { hardware, emulators, version } = system;
    const rows: HTMLElement[] = [heading(t("This computer"))];
    const cores = hardware.cpu.physical_cores
      ? t("{cores} cores, {threads} threads", { cores: hardware.cpu.physical_cores, threads: hardware.cpu.logical_cores })
      : t("{n} threads", { n: hardware.cpu.logical_cores });
    rows.push(
      row("sys:cpu", t("Processor"), hardware.cpu.brand, undefined, cores),
      row(
        "sys:gpu",
        t("Graphics"),
        hardware.gpu?.name ?? t("Not detected"),
        undefined,
        hardware.gpu ? t("{gigabytes} of its own memory", { gigabytes: gigabytes(hardware.gpu.dedicated_memory_bytes) }) : undefined
      ),
      row("sys:ram", t("Memory"), gigabytes(hardware.memory.total_bytes)),
      row(
        "sys:display",
        t("Display"),
        hardware.display ? `${hardware.display.width} × ${hardware.display.height}` : t("Not detected"),
        undefined,
        hardware.display ? `${hardware.display.refresh_hz} Hz` : undefined
      )
    );
    rows.push(heading(t("Emulators")));
    // Dolphin answers for both of its consoles; it is one emulator.
    const listed = new Set<string>();
    for (const emulator of emulators) {
      const name = EMULATOR_OF[emulator.console];
      if (listed.has(name)) continue;
      listed.add(name);
      rows.push(row(`sys:${emulator.console}`, name, emulator.version ?? t("Not installed")));
    }
    rows.push(row("sys:firmware", t("PS3 firmware"), store.get().firmwareVersion ?? t("Not installed")));
    rows.push(heading("Omoio"), row("sys:omoio", t("Version"), version));
    const news = row("sys:news", t("What's new"), "", () => kit.open(newsScreen()), t("In this version of Omoio."));
    news.dataset.hint = t("Open");
    rows.push(news);
    return rows;
  }

  return screen;
}

/// The player's own Skylanders portal, with what can be done about it now.
function portalRow(kit: Kit, screen: Screen): HTMLElement {
  const label = portalButtonLabel();
  const line = row(
    "portal:own",
    PORTAL_NAME,
    portalNow()?.short ?? "",
    label
      ? () =>
          kit.ask({
            title: portalNow()?.can === "get-ready" ? t("Get your portal ready?") : `${label}?`,
            text: t("Windows asks for permission first, and says the publisher is unknown. You need a mouse or keyboard for that."),
            confirm: label,
            run: () => void changePortal(),
          })
      : undefined,
    portalWordsInFull()
  );
  if (label) line.dataset.hint = label;
  onPortalChange(line, () => kit.redraw(screen));
  void lookForPortal();
  return line;
}

/// Each line is a row, so the highlight brings the whole list into view.
/// The line that names the menu's button in Trap Team, which isn't shown on Linux.
function placeLine(settings: Settings): HTMLElement {
  const label = t("Name the menu button in Trap Team");
  const hint = t("When Trap Team on the Wii U asks for a Skylander, a line on the screen says which button opens the menu.");
  if (ON_LINUX) return row("gen:place-line", label, t("Not on Linux yet"), undefined, hint);
  return switchRow(
    "gen:place-line",
    label,
    settings.place_line,
    async (next) => {
      await setPlaceLine(next);
      settings.place_line = next;
    },
    hint
  );
}

function newsScreen(): Screen {
  return {
    section: "settings",
    first: () => "news:0",
    draw() {
      const { page, list } = listPage(t("Settings"), WHATS_NEW.title);
      const rows = (name: string, lines: string[]) => lines.map((line, at) => row(`${name}:${at}`, line, ""));
      list.append(...rows("news", WHATS_NEW.lines), heading(NEW_BEFORE.title), ...rows("before", NEW_BEFORE.lines));
      return page;
    },
  };
}

// ---- a game's own settings ----

/// The values a number can be set to from a list. The step is the smallest
/// of a few round ones that keeps the list short enough to scroll.
function numberChoices(option: GameOption): string[] {
  const span = option.max - option.min;
  const step = [1, 2, 5, 10, 25, 50, 100, 250, 500, 1000].find((each) => span / each <= 40) ?? Math.ceil(span / 40);
  const values: string[] = [];
  for (let value = Math.ceil(option.min / step) * step; value <= option.max; value += step) values.push(String(value));
  if (!values.includes(String(option.min))) values.unshift(String(option.min));
  if (!values.includes(String(option.max))) values.push(String(option.max));
  return values;
}

/// Whether a setting can be changed with the pad: a choice, a switch or a
/// number with bounds. Text needs a keyboard.
function padFriendly(option: GameOption): boolean {
  return option.kind === "choice" || option.kind === "switch" || (option.kind === "number" && option.max > option.min);
}

function shown(option: GameOption, value: string | undefined, fallback: string): string {
  if (value === undefined) return fallback;
  if (option.kind === "switch") return value === "true" ? t("On") : t("Off");
  return said(value);
}

/// `only` leaves the picture and the frame rate alone on the screen.
export function gameOptionsScreen(kit: Kit, game: Game, section: Section, only?: "picture"): Screen {
  let data: GameSettings | null = null;
  /// How many bytes of prepared graphics can be cleared.
  let graphics = 0;
  let language: { settings: Settings; languages: LanguageChoice[] } | null = null;
  let failed = "";
  let asked = false;

  const screen: Screen = {
    section,
    first: () => {
      if (only) return "opt:picture";
      if (data && common(data).length > 0 && language) return "gen:language";
      if (data?.picture) return "opt:picture";
      const option = data && common(data)[0];
      return option ? `opt:${option.key}` : "opt:none";
    },
    draw() {
      const { page, list } = listPage(game.title, only ? PICTURE_AND_RATE : t("Settings"));
      if (failed) {
        list.append(row("opt:none", failed, ""));
        return page;
      }
      if (!data) {
        if (!asked) {
          asked = true;
          const made = preparedGraphics(game.title_id).catch(() => 0);
          Promise.all([gameSettings(game.title_id), getSettings(), listLanguages(), made])
            .then(([found, settings, languages, bytes]) => {
              data = found;
              graphics = bytes;
              language = { settings, languages };
            })
            .catch((err) => (failed = problem(err, t("Couldn't read this game's settings."))))
            .finally(() => kit.redraw(screen));
        }
        list.append(h("div", "bp-quiet", t("Reading…")));
        return page;
      }
      const known = data;
      const options = common(known);
      if (options.length === 0 && !only) {
        list.append(row("opt:none", t("Nothing to change yet"), "", undefined, t("Start the game once and its settings appear here.")));
        return page;
      }
      if (settingsToCome(known) && !only) {
        list.append(h("p", "bp-list-note", t("Start the game once and the rest of its settings appear here.")));
      }
      const fallback = t("{emulator} default", { emulator: known.emulator });
      if (store.get().playing?.title_id === game.title_id) {
        list.append(h("p", "bp-list-note", t("Changes take effect the next time the game starts.")));
      }
      if (language && !only) list.append(languageRow(kit, screen, language.settings, language.languages));
      const picture = known.picture;
      if (picture) {
        const now = pictureNow(picture, known.chosen);
        const { name, hint } = pictureWords(picture, now);
        list.append(
          row(
            "opt:picture",
            t("Picture"),
            name,
            async () => {
              const choices = picture.choices.map(({ id, value, hint }) => ({ value, label: PICTURE_NAMES[id], about: said(hint) }));
              const picked = await kit.pick(t("Picture"), choices, now);
              if (picked === null || picked === now) return;
              if (picture.key !== null) await save(known, picture.key, picked === picture.standard ? "" : picked);
              else await drawAt(picture, picked);
            },
            hint
          )
        );
      } else if (only) {
        list.append(row("opt:picture", t("Picture"), "", undefined, nothingLarger(game.features.packs)));
      }
      const smooth = known.smooth;
      if (smooth) {
        const words = `${said(smooth.about)} ${rateWords(smooth, smooth.now)}`;
        if (onlySixty(smooth)) {
          const on = smooth.now !== null;
          list.append(row("opt:smooth", SIXTY, on ? t("On") : t("Off"), () => (on ? runAt(smooth, null) : askSixty(smooth)), words));
        } else {
          list.append(row("opt:smooth", FRAMES, smooth.now === null ? ownRate(smooth) : String(smooth.now), () => pickRate(smooth), words));
        }
      } else if (only) {
        list.append(row("opt:smooth", FRAMES, "", undefined, nothingFaster(game.features.packs)));
      }
      if (only) return page;
      let group = "";
      for (const option of options) {
        if (option.group !== group) {
          group = option.group;
          list.append(heading(GROUP_TITLES[group] ?? said(group)));
        }
        const value = known.chosen[option.key];
        const why = known.reasons[option.key];
        const untouched = known.omoio_defaults.includes(option.key) ? OMOIOS_CHOICE : fallback;
        const line = row(
          `opt:${option.key}`,
          said(option.label),
          shown(option, value, untouched),
          () => void change(known, option, untouched),
          why ? t("Omoio sets this for this game. {why}", { why: said(why) }) : said(option.hint) || undefined
        );
        line.classList.toggle("changed", value !== undefined);
        list.append(line);
        if (option.key === OWN_PORTAL) list.append(portalRow(kit, screen));
      }
      if (changedCount(known) > 0) {
        list.append(
          row("opt:reset", t("Put everything back to {fallback}", { fallback }), "", () =>
            kit.ask({
              title: t("Put every setting back?"),
              text:
                known.omoio_defaults.length > 0
                  ? t("{title} goes back to {emulator}'s own settings and what Omoio sets for it.", { title: game.title, emulator: known.emulator })
                  : t("{title} goes back to {emulator}'s own settings.", { title: game.title, emulator: known.emulator }),
              confirm: t("Put back"),
              run: async () => {
                try {
                  await putAllBack(game.title_id, known);
                  store.setGames(await listGames());
                } catch (err) {
                  kit.say(problem(err, t("Couldn't put the settings back.")));
                }
                kit.redraw(screen);
              },
            })
          )
        );
      }
      if (graphics > 0) {
        list.append(
          row(
            "opt:graphics",
            t("Prepared graphics"),
            fileSize(graphics),
            clearGraphics,
            t("Clear them if the picture is wrong or the game crashes while loading.")
          )
        );
      }
      return page;
    },
  };

  function clearGraphics(): void {
    kit.ask({
      title: t("Clear prepared graphics?"),
      text: GRAPHICS_COME_BACK,
      confirm: t("Clear"),
      run: async () => {
        try {
          kit.say(t("Cleared {size}.", { size: fileSize(await clearPreparedGraphics(game.title_id)) }));
          graphics = 0;
        } catch (err) {
          kit.say(problem(err, t("Couldn't clear the prepared graphics.")));
        }
        kit.redraw(screen);
      },
    });
  }

  /// The settings the desktop shows under Common, in the emulator's order of
  /// groups, less those that need a keyboard.
  function common(settings: GameSettings): GameOption[] {
    return settings.common_groups.flatMap((group) =>
      settings.options.filter((option) => option.common && option.group === group && padFriendly(option))
    );
  }

  async function change(settings: GameSettings, option: GameOption, fallback: string): Promise<void> {
    const values =
      option.kind === "switch"
        ? [
            ["true", t("On")],
            ["false", t("Off")],
          ]
        : (option.kind === "choice" ? option.choices : numberChoices(option)).map((value) => [value, said(value)]);
    const choices: Choice[] = [{ value: "", label: fallback }, ...values.map(([value, label]) => ({ value, label }))];
    const current = settings.chosen[option.key] ?? "";
    const picked = await kit.pick(said(option.label), choices, current);
    if (picked === null || picked === current) return;
    await save(settings, option.key, picked);
  }

  /// What its makers say goes wrong with it comes first.
  function askSixty(smooth: Smooth): void {
    kit.ask({ title: t("Run it at 60 frames a second?"), text: said(smooth.about), confirm: t("Switch on"), run: () => runAt(smooth, 60) });
  }

  async function pickRate(smooth: Smooth): Promise<void> {
    const rates = smooth.rates.map((rate) => ({ value: String(rate), label: String(rate), about: pastScreen(smooth, rate) ? t("Won't look smoother on this screen.") : undefined }));
    const now = String(smooth.now ?? "");
    const picked = await kit.pick(FRAMES, [{ value: "", label: ownRate(smooth) }, ...rates], now);
    if (picked === null || picked === now) return;
    await runAt(smooth, picked === "" ? null : Number(picked));
  }

  async function runAt(smooth: Smooth, rate: number | null): Promise<void> {
    try {
      await setSmooth(game.title_id, rate);
      smooth.now = rate;
    } catch (err) {
      kit.say(problem(err, t("Couldn't switch that pack.")));
    }
    kit.redraw(screen);
  }

  /// For a picture that isn't one of the settings.
  async function drawAt(picture: Picture, value: string): Promise<void> {
    try {
      await setPicture(game.title_id, value);
      picture.now = value;
    } catch (err) {
      kit.say(problem(err, t("Couldn't set the picture.")));
    }
    kit.redraw(screen);
  }

  async function save(settings: GameSettings, key: string, picked: string): Promise<void> {
    // Choosing the default removes the setting rather than writing a value,
    // so Omoio never states a preference the user did not express.
    const next = { ...settings.chosen };
    if (picked === "") delete next[key];
    else next[key] = picked;
    try {
      await setGameSettings(game.title_id, next);
      settings.chosen = next;
      // Which portal the game uses decides what its page says.
      store.setGames(await listGames());
    } catch (err) {
      kit.say(problem(err, t("Couldn't save that setting.")));
    }
    kit.redraw(screen);
  }

  return screen;
}

// ---- patches ----

export function packsScreen(kit: Kit, game: Game, section: Section): Screen {
  let found: Packs | null = null;
  let asked: Promise<Packs> | null = null;
  let failed: string | null = null;
  /// What the download is doing, while it runs.
  let getting: string | null = null;

  const screen: Screen = {
    section,
    first: () => {
      const first = found?.packs.find((pack) => pack.applies);
      if (first) return `pack:${first.id}`;
      return !found || found.with_emulator ? "pack:none" : "pack:get";
    },
    draw() {
      const { page, list } = listPage(game.title, t("Community packs"));
      if (!found) {
        if (!asked) void read();
        list.append(failed ? row("pack:none", failed, "") : h("div", "bp-quiet", t("Reading…")));
        return page;
      }
      const { have_list, waiting, with_emulator, packs, source } = found;
      list.append(
        h(
          "p",
          "bp-list-note",
          `${madeBy(source)} ${t("Most games play without them. A pack that is on without being asked says why; the rest stay off until you turn them on.")}`
        )
      );
      if (!have_list && packs.length > 0) {
        // The player's own, and Omoio's, are there without the download.
      } else if (!have_list && with_emulator) {
        list.append(row("pack:none", t("Not installed"), "", undefined, waiting ? said(waiting) : undefined));
      } else if (!have_list) {
        list.append(row("pack:none", t("Not downloaded yet"), "", undefined, t("Download them to see what has been made for this game.")));
      } else if (waiting) {
        list.append(row("pack:none", said(waiting), ""));
      } else if (packs.length === 0) {
        list.append(row("pack:none", t("No packs for this game"), "", undefined, t("Nobody has made one yet.")));
      }
      const kinds = [...new Set(packs.map((pack) => pack.kind))];
      for (const kind of kinds) {
        const those = packs.filter((each) => each.kind === kind);
        if (kinds.length > 1 || kind === ADDED_BY_YOU) list.append(heading(said(kind)));
        for (const pack of those) {
          if (!pack.applies) {
            const line = row(`pack:${pack.id}`, pack.name, t("Other version"), undefined, pack.needs ? said(pack.needs) : undefined);
            line.classList.add("spare");
            list.append(line);
            continue;
          }
          const picked = Object.fromEntries(pack.choices.map((choice) => [choice.name, choice.chosen]));
          list.append(
            switchRow(
              `pack:${pack.id}`,
              pack.name,
              pack.on,
              async (next) => {
                try {
                  await setCommunityPack(game.title_id, { id: pack.id, on: next, choices: picked });
                } catch (err) {
                  kit.say(problem(err, t("Couldn't change that pack.")));
                  throw err;
                }
                await read();
              },
              (pack.warning && said(pack.warning)) ?? (pack.on_because && said(pack.on_because)) ?? (pack.about || pack.by || undefined)
            )
          );
          if (pack.added) {
            const line = row(`pack:${pack.id}:remove`, t("Remove"), "", async () => {
              const keep: Choice = { value: "keep", label: t("Keep it") };
              const picked = await kit.pick(t("Remove {name}?", { name: pack.name }), [keep, { value: "remove", label: t("Remove") }], "keep");
              if (picked !== "remove") return;
              try {
                await removeCommunityPack(game.title_id, pack.id);
              } catch (err) {
                kit.say(problem(err, t("Couldn't remove that pack.")));
              }
              await read();
            });
            line.classList.add("sub");
            list.append(line);
          }
          // A pack's own choices, such as its frame rate, while it is on.
          if (!pack.on) continue;
          for (const choice of pack.choices) {
            const name = choice.name.replace(/:$/, "") || t("Preset");
            const line = row(`pack:${pack.id}:${choice.name}`, name, choice.chosen, async () => {
              const options: Choice[] = choice.options.map((option) => ({ value: option, label: option }));
              const next = await kit.pick(`${pack.name}: ${name}`, options, choice.chosen);
              if (next === null || next === choice.chosen) return;
              try {
                await setCommunityPack(game.title_id, { id: pack.id, on: true, choices: { ...picked, [choice.name]: next } });
              } catch (err) {
                kit.say(problem(err, t("Couldn't change that pack.")));
              }
              await read();
            });
            line.classList.add("sub");
            list.append(line);
          }
        }
      }
      // Packs that come with the emulator have nothing to download.
      if (with_emulator) return page;
      // Pressed again while it runs, it stops.
      const get = row(
        "pack:get",
        have_list ? t("Check for new packs") : t("Download packs"),
        getting ?? "",
        async () => {
          if (getting) {
            await cancelCommunity();
            return;
          }
          getting = t("Starting…");
          kit.redraw(screen);
          const unlisten = onCommunityProgress((progress) => {
            getting =
              progress.stage === "downloading" && progress.total > 0
                ? t("{percent}%", { percent: Math.min(100, Math.round((progress.bytes / progress.total) * 100)) })
                : progress.stage === "verifying"
                  ? t("Checking…")
                  : progress.stage === "extracting"
                    ? t("Unpacking…")
                    : t("Starting…");
            kit.redraw(screen);
          });
          try {
            await refreshCommunity(game.console);
            await read();
          } catch (err) {
            if (err !== "cancelled") kit.say(problem(err, t("Couldn't download the packs.")));
          } finally {
            getting = null;
            void unlisten.then((stop) => stop());
            kit.redraw(screen);
          }
        },
        getting ? t("Press again to stop.") : undefined
      );
      list.append(get);
      if (found.can_add) list.append(h("p", "bp-list-note", t("A pack of your own is added on the desktop: drop it onto Omoio's window, or use Community packs on the game's page.")));
      return page;
    },
  };

  async function read(): Promise<void> {
    const mine = (asked = communityPacks(game.title_id));
    try {
      const packs = await mine;
      // A newer read shows what has changed since.
      if (mine !== asked) return;
      found = packs;
    } catch (err) {
      failed = problem(err, t("Couldn't read this game's packs."));
      if (found) kit.say(failed);
    }
    kit.redraw(screen);
  }

  return screen;
}

// ---- saved games ----

function formatBytes(bytes: number): string {
  if (bytes < 1024) return `${bytes} B`;
  const mb = bytes / 1024 ** 2;
  return mb >= 1 ? t("{n} MB", { n: number(mb, 1) }) : t("{n} KB", { n: number(bytes / 1024) });
}

/// Reads the copies again on the screen that shows a game's.
let copiesShown: { titleId: string; read: () => Promise<void> } | null = null;
void onSavesCopied((titleId) => {
  if (copiesShown?.titleId === titleId) void copiesShown.read();
});

export function savesScreen(kit: Kit, game: Game, section: Section): Screen {
  let saves: [boolean, SaveBackup[], string | null] | null = null;
  /// Why they couldn't be read, which is not the same as having none.
  let unread = "";
  let afterPlay = false;
  let asked = false;
  let working = false;
  let restoring: number | null = null;
  let clearing = false;

  const screen: Screen = {
    section,
    first: () => "save:now",
    draw() {
      const { page, list } = listPage(game.title, t("Saved games"));
      if (unread) {
        list.append(row("save:again", t("Try again"), "", again, unread));
        return page;
      }
      if (!saves) {
        if (!asked) {
          asked = true;
          void read();
        }
        list.append(h("div", "bp-quiet", t("Reading…")));
        return page;
      }
      const [hasSaves, backups, notTaken] = saves;
      list.append(
        h("p", "bp-list-note", aboutCopies(EMULATOR_OF[game.console], game.features.updates, afterPlay))
      );
      if (notTaken) list.append(h("p", "bp-list-note", notTaken));
      const now = row("save:now", t("Back up now"), working ? t("Copying…") : "", async () => {
        if (working) return;
        if (store.get().playing?.title_id === game.title_id) {
          kit.say(t("Quit the game first, then back up."));
          return;
        }
        working = true;
        kit.redraw(screen);
        try {
          const made = await backUpSaves(game.title_id);
          kit.say(made ? t("Saves copied.") : t("Nothing new to copy."));
          await read();
        } catch (err) {
          kit.say(problem(err, t("Couldn't copy the saves.")));
        } finally {
          working = false;
          kit.redraw(screen);
        }
      }, hasSaves ? undefined : t("Omoio found no saves of this game yet."));
      if (!hasSaves) now.setAttribute("aria-disabled", "true");
      list.append(now);
      if (hasSaves) {
        list.append(
          row("save:over", t("Start over"), clearing ? t("Clearing…") : "", () => {
            if (clearing) return;
            if (store.get().playing?.title_id === game.title_id) {
              kit.say(t("Quit the game first, then start over."));
              return;
            }
            kit.ask({
              title: t("Clear the saves?"),
              text: t("{title} begins as new. Its saves are copied first, so you can put them back here.", { title: game.title }),
              confirm: t("Clear the saves"),
              run: async () => {
                clearing = true;
                kit.redraw(screen);
                try {
                  const kept = await startSavesOver(game.title_id);
                  kit.say(kept ? t("Saves cleared. What you had is the newest copy.") : t("Omoio found no saves of this game yet."));
                } catch (err) {
                  kit.say(problem(err, t("Couldn't clear the saves.")));
                } finally {
                  clearing = false;
                }
                await read();
              },
            });
          }, aboutStartingOver(game))
        );
      }

      list.append(heading(plural(backups.length, "1 copy kept", "{n} copies kept")));
      for (const backup of backups) {
        list.append(
          row(`save:${backup.made}`, momentText(backup.made), restoring === backup.made ? t("Putting it back…") : `${formatBytes(backup.bytes)} · ${plural(backup.saves, "1 save", "{n} saves")}`, async () => {
            if (restoring !== null) return;
            // One Omoio took can also be made the player's.
            if (backup.automatic) {
              const choices: Choice[] = [
                { value: "back", label: t("Put it back") },
                { value: "keep", label: t("Keep"), about: t("Omoio never removes it then.") },
              ];
              const picked = await kit.pick(momentText(backup.made), choices, "");
              if (picked === null) return;
              if (picked === "keep") {
                try {
                  await keepBackup(game.title_id, backup.made);
                } catch (err) {
                  kit.say(problem(err, t("Couldn't keep that copy.")));
                }
                return read();
              }
            }
            if (store.get().playing?.title_id === game.title_id) {
              kit.say(t("Quit the game first, then put the copy back."));
              return;
            }
            kit.ask({
              title: t("Put this copy back?"),
              text: t("The saves {title} has now are copied aside first, so nothing is lost.", { title: game.title }),
              confirm: t("Put it back"),
              run: async () => {
                restoring = backup.made;
                kit.redraw(screen);
                try {
                  await restoreSaves(game.title_id, backup.made);
                  kit.say(t("Saves put back."));
                } catch (err) {
                  kit.say(problem(err, t("Couldn't put that copy back.")));
                } finally {
                  restoring = null;
                }
                await read();
              },
            });
          }, copiedWhen(backup, EMULATOR_OF[game.console]))
        );
      }
      return page;
    },
  };

  /// Goes back to "Reading…", or a second failure would look like a press
  /// that did nothing.
  function again(): void {
    unread = "";
    saves = null;
    kit.redraw(screen);
    void read();
  }

  copiesShown = { titleId: game.title_id, read };
  async function read(): Promise<void> {
    try {
      const [found, settings] = await Promise.all([gameSaves(game.title_id), getSettings()]);
      saves = found;
      afterPlay = settings.copy_saves_after_play;
      unread = "";
    } catch (err) {
      unread = problem(err, t("Couldn't read the saved games."));
    }
    kit.redraw(screen);
  }

  return screen;
}
// ---- trophies ----

export function trophiesScreen(kit: Kit, game: Game, section: Section, trophies: Trophies): Screen {
  // The hidden ones pressed, which show until the screen closes.
  const pressed = new Set<string>();
  const groups = trophyGroups(trophies);
  const keyOf = (set: string, id: number) => `trophy:${set}:${id}`;

  const screen: Screen = {
    section,
    first: () => groups[0] && keyOf(groups[0].set, groups[0].trophies[0].id),
    draw() {
      const { page, list } = listPage(game.title, t("Trophies"));
      list.append(h("p", "bp-list-note", trophyNote(trophies)));
      if (groups.length > 0) {
        list.append(trophyBar(trophyProgress(trophies).percent), trophyGrades(trophies.sets.flatMap((set) => set.trophies)));
      }
      for (const group of groups) {
        list.append(heading(said(group.heading)));
        for (const trophy of group.trophies) {
          const key = keyOf(group.set, trophy.id);
          const secret = trophy.hidden && !trophy.unlocked;
          const shown = !secret || pressed.has(key);
          const { name, detail } = shown ? trophy : HIDDEN_TROPHY;
          const press = () => {
            if (!pressed.delete(key)) pressed.add(key);
            kit.redraw(screen);
          };
          const line = row(key, name, trophyWhen(trophy), secret ? press : undefined, detail);
          const art = h("span", "bp-row-art");
          const drawn = () => (art.innerHTML = icon(shown ? "trophy" : "lock"));
          if (shown) {
            const own = trophyPicture(game.title_id, group.set, trophy);
            own.onerror = drawn;
            art.append(own);
          } else {
            drawn();
          }
          line.classList.toggle("locked", !trophy.unlocked);
          line.prepend(art);
          if (trophy.grade) line.lastElementChild!.before(trophyGrade(trophy.grade));
          list.append(line);
        }
      }
      return page;
    },
  };
  return screen;
}
