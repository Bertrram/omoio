import { answer, begin, called, send } from "./backend";
import { FINDS } from "./finds";
import { wordsOnWhere } from "./where";
import "../src/styles/tokens.css";
import "../src/styles/elements.css";
import "../src/styles/app.css";
import "../src/styles/bigpicture.css";
import { controllerView } from "../src/api";
import type { Console, CollectedFigure, CollectedHats, Figure, Game, GameSettings, Listing, Mode, ModesSetup, Offer, OfferedFigure, OwnFigure, Run, RunMember, SkylanderHats, UsedSkylander } from "../src/api";
import { askOverBigPicture, playAsked, renderBigPicture, sayOverBigPicture } from "../src/bigpicture/bigPicture";
import "../src/styles/modes.css";
import type { Kit, Screen } from "../src/bigpicture/kit";
import { padScreen } from "../src/bigpicture/pad";
import { gameButtonsScreen } from "../src/bigpicture/gameButtons";
import { friendScreen } from "../src/bigpicture/friend";
import { skylandersScreen } from "../src/bigpicture/skylanders";
import { gameOptionsScreen, packsScreen, savesScreen, settingsScreen } from "../src/bigpicture/settings";
import { renderDetail, renderGamePage } from "../src/components/detail";
import { watchForDroppedGames } from "../src/components/dropZone";
import { openGameButtons } from "../src/components/gameButtonsSheet";
import { firmwareActions } from "../src/components/firmware";
import { openGameSettings, pictureAndRate } from "../src/components/gameSettingsSheet";
import { watchForHeldUp } from "../src/components/heldUpSheet";
import { importDropped, importing, openImportSheet } from "../src/components/importSheet";
import { startUpdateChecks, updateControls } from "../src/components/omoioUpdate";
import { watchForRealPortal } from "../src/components/realPortal";
import { aboutStartingOver, openSaves } from "../src/components/savesSheet";
import { figureRead, readFigures, wasTried } from "../src/components/figureRead";
import { getPicturesByThemselves } from "../src/components/picturesByItself";
import { openSetupIfNeeded } from "../src/components/setupSheet";
import { openPacks } from "../src/components/packsSheet";
import { renderPlayingBar } from "../src/components/playingBar";
import { cantPlayAlone, openPadStep, padStep } from "../src/components/padStep";
import { renderTitlebar } from "../src/components/titlebar";
import { row } from "../src/components/settingRow";
import { openUpdates } from "../src/components/updatesSheet";
import * as friend from "../src/coop/session";
import { watchForOffline } from "../src/offline";
import { whileStarting } from "../src/starts";
import { findUpgrades, upgradesPage } from "../src/components/upgrades";
import { toyLine } from "../src/coop/toy";
import { figureMenu, hostPuts, joinWords, Offers, type Figures } from "../src/coop/toyFigures";
import { after, over, start, turnNote } from "../src/coop/visitWords";
import type { CoopState } from "../src/coop/types";
import { stripSays } from "../src/coop/words";
import { pressAsk } from "../src/menu/ask";
import { figureLayers } from "../src/menu/dom";
import { notify } from "../src/menu/notices";
import { borrow, here, host, page as modePage, reload, turnTo, type Host, type Pick } from "../src/modes/host";
import { arrived, claims, forgetGuest } from "../src/modes/modes";
import { playNow, putOn, runBody, tookOff } from "../src/modes/run";
import { setUp } from "../src/modes/setup";
import { store } from "../src/state";
import { renderCatalogue } from "../src/views/catalogue";
import { renderController } from "../src/views/controller";
import { renderEmulators } from "../src/views/emulators";
import { renderHomebrew } from "../src/views/homebrew";
import { renderLibrary } from "../src/views/library";
import { renderLogs } from "../src/views/logs";
import { settingsCards } from "../src/views/settings";
import { skylanderFacts } from "../src/skylanders";
import { skylandersPlace } from "../src/views/skylanders";
import { renderUpdates } from "../src/views/updates";

const tests: { name: string; run: () => Promise<void> }[] = [];

function test(name: string, run: () => Promise<void>): void {
  tests.push({ name, run });
}

function check(right: boolean, what: string): void {
  if (!right) throw new Error(what);
}

/// Waits for something a page does by itself.
async function until(there: () => unknown, what: string, ms = 3000): Promise<void> {
  const end = Date.now() + ms;
  while (!there()) {
    if (Date.now() > end) throw new Error(`Never came: ${what}`);
    await new Promise((resolve) => setTimeout(resolve, 10));
  }
}

function buttonSaying(text: string, within: ParentNode = document): HTMLButtonElement {
  const found = [...within.querySelectorAll("button")].find((each) => each.textContent!.trim() === text);
  if (!found) throw new Error(`No button says "${text}"`);
  return found;
}

/// A page as the window shows it.
function onScreen(content: HTMLElement): HTMLElement {
  document.getElementById("app")!.replaceChildren(content);
  return content;
}

const PAD = { device: "XInput Pad #1", name: "Xbox controller 1", handler: "XInput", family: "xbox" };
const NOBODY = { device: "", name: "No controller", handler: "None", family: "generic" };

const PLACES = "South East West North Back Guide Start LB RB LT RT LS RS Up Down Left Right".split(" ").concat(
  ["LS", "RS"].flatMap((stick) => ["Y+", "Y-", "X-", "X+"].map((way) => `${stick} ${way}`))
);
/// Every place with its own button on it, as a pad has them before a change.
const PLAIN = Object.fromEntries(PLACES.map((place) => [place, place]));

function controllers(more: object = {}): object {
  const player = (pad: object, connected: boolean) => ({ pad, connected, buttons: PLAIN, mouse: 100 });
  return {
    connected: [PAD],
    players: [player(PAD, true), player(NOBODY, false), player(NOBODY, false), player(NOBODY, false)],
    pads: [PAD],
    saved: true,
    own: false,
    own_layouts: [],
    made_in: null,
    inputs: PLACES,
    consoles: [{ console: "ps3", name: "PS3", buttons: { South: "Cross", East: "Circle" } }],
    keyboard: { pad: { device: "Keyboard", name: "Keyboard and mouse", handler: "Keyboard", family: "keyboard" }, keys: [], refused: [], defaults: {}, mouse_range: [10, 300] },
    unread: 0,
    switch_2: false,
    lone_joy_con: null,
    in_doubt: [],
    own_remotes: null,
    bluetooth: true,
    ...more,
  };
}

async function controllersPage(more: object = {}): Promise<HTMLElement> {
  answer("controller_view", () => controllers(more));
  answer("get_settings", () => ({ buttons_shown_as: "" }));
  answer("steam_running", () => false);
  answer("pads_connected", () => [PAD]);
  return onScreen((await renderController()).content);
}

test("A controller whose buttons may be read wrong is said, with what to do", async () => {
  const notes = (screen: HTMLElement) => [...screen.querySelectorAll(".note.plain")].map((note) => note.textContent).join(" ");
  const name = "HID-compliant game controller";
  check(!notes(await controllersPage()).includes("come out wrong"), "said of a pad that is fine");
  const unknown = notes(await controllersPage({ in_doubt: [{ name, eight_bit_do: false }] }));
  check(unknown.includes(`Omoio doesn't know ${name}`) && unknown.includes("XInput"), "an unknown pad: " + unknown);
  const eightBitDo = notes(await controllersPage({ in_doubt: [{ name, eight_bit_do: true }] }));
  check(eightBitDo.includes("set the switch on the back to 2.4G"), "an 8BitDo: " + eightBitDo);
});

test("A player can use their own Wii Remote, and is told when that can't be saved", async () => {
  check(!(await controllersPage()).textContent!.includes("Your own Wii Remote"), "shown without Dolphin");
  const own = [false, true, false, false];
  const page = await controllersPage({ own_remotes: own });
  const switches = () => [...page.querySelectorAll<HTMLElement>('.set [role="switch"]')].slice(-4);
  check(switches().map((each) => each.getAttribute("aria-checked")).join() === own.join(), "who has one");
  check(!page.textContent!.includes("had no Bluetooth"), "said with Bluetooth on");
  answer("set_own_remote", () => {
    throw "Close Dolphin first. It would write over this as it closes.";
  });
  switches()[0].click();
  await until(() => page.textContent!.includes("Close Dolphin first."), "why not");
  check(switches()[0].getAttribute("aria-checked") === "false", "the switch goes back");
  const without = await controllersPage({ own_remotes: own, bluetooth: false });
  check(without.textContent!.includes("had no Bluetooth"), "not said without Bluetooth");
});

test("A stick's label says what pressing it does", async () => {
  const consoles = [{ console: "ps3", name: "PS3", buttons: { LS: "L3" } }, { console: "wii", name: "Wii", buttons: { LS: "2" } }];
  const page = await controllersPage({ consoles });
  const said = (stick: string) => page.querySelector(`[data-key="group:${stick}"]`)!.textContent!;
  check(said("LS").includes("PressPS3 L3Wii 2"), said("LS"));
  check(!said("RS").includes("Press"), "a press that does nothing: " + said("RS"));
});

test("Support is asked for once, in the library, and either answer closes it", async () => {
  const { askForSupportOnce } = await import("../src/components/support");
  let asked = 0;
  answer("playing_game", () => null);
  answer("support_offer", () => ++asked === 1);
  await askForSupportOnce();
  const card = document.querySelector<HTMLElement>(".language-offer")!;
  check(card.textContent!.includes("Ko-fi") && card.querySelectorAll("button").length === 2, card.textContent!);
  await askForSupportOnce();
  check(asked === 1, "not used up while a card is there");
  card.querySelectorAll("button")[1].click();
  check(!document.querySelector(".language-offer"), "it stays gone");
  await askForSupportOnce();
  check(!document.querySelector(".language-offer"), "and isn't shown twice");
});

test("Reset all in a game's settings asks before it wipes them", async () => {
  let kept: object | null = null;
  answer("game_settings", () => ({
    emulator: "RPCS3", options: [], chosen: { Resolution: "1280x720" }, reasons: {}, omoio_defaults: [], common_groups: [], picture: null, smooth: null,
  }));
  answer("set_game_settings", ({ chosen }) => void (kept = chosen));
  await openGameSettings("BLES00001", "A game", () => {});
  const reset = buttonSaying("Reset all");
  reset.click();
  check(kept === null, "one press wiped the settings");
  reset.click();
  await until(() => kept, "the reset");
  check(Object.keys(kept!).length === 0, "the second press resets them");
});

test("Putting every setting back takes the frame rate and the picture with it", async () => {
  const picture = { key: null, standard: "720", now: "1440", now_size: "2560 x 1440", choices: [{ id: "original", value: "720", size: "1280 x 720", hint: "", what: "" }, { id: "best", value: "1440", size: "2560 x 1440", hint: "", what: "" }] };
  const facts = () => ({
    emulator: "Cemu", options: [FILTERING], chosen: {}, reasons: {}, omoio_defaults: [], common_groups: ["Video"], picture: { ...picture },
    smooth: { now: 244, own: null, rates: [60, 120, 244], screen: 240, about: "" },
  });
  const set: unknown[] = [];
  answer("game_settings", facts);
  answer("set_game_settings", ({ chosen }) => void set.push(chosen));
  answer("set_picture", ({ value }) => void set.push(value));
  answer("set_smooth", ({ rate }) => void set.push(rate));
  await openGameSettings("00050000101F4D00", "A game", () => {});
  const sheet = document.querySelector(".scrim")!;
  check(sheet.querySelector(".sheet-foot .cfg-v")!.textContent === "2 changed", "both count as changed");
  check(!sheet.textContent!.includes("won't look smoother"), "244 is the rate for a screen of 240");
  const reset = buttonSaying("Reset all", sheet);
  reset.click();
  reset.click();
  await until(() => set.length === 3, "all three going back");
  check(JSON.stringify(set) === '[{},"720",null]', JSON.stringify(set));

  const { kit, show } = bigPictureKit();
  kit.ask = ({ run }) => void run?.();
  answer("get_settings", () => ({ game_language: "" }));
  answer("list_languages", () => []);
  answer("list_games", () => []);
  set.length = 0;
  const page = show(gameOptionsScreen(kit, OWNED, "home"));
  const back = () => [...page.querySelectorAll<HTMLElement>("button, [tabindex]")].find((each) => each.textContent!.includes("Put everything back"));
  await until(back, "the row in Big Picture");
  back()!.click();
  await until(() => !back(), "the row going");
  check(JSON.stringify(set) === '[{},"720",null]', `in Big Picture: ${JSON.stringify(set)}`);
});

test("The controller step names the games it changes nothing for, and Big Picture says where it is", async () => {
  answer("controller_view", () => controllers());
  answer("pads_to_press", () => []);
  answer("steam_running", () => false);
  store.setGames([{ ...OWNED, set_up: true }, { ...OWNED, title_id: "BLES00009", title: "Another", set_up: true }] as Game[]);
  const page = await controllersPage({ own_layouts: [OWNED.title_id, "GONE"] });
  buttonSaying("Set up by pressing a button", page).click();
  const line = document.querySelector(".scrim .sheet-p")!.textContent!;
  check(line.includes("keep it: A game (PS3)."), line);

  answer("portal_button", () => "Guide");
  const { show, kit } = bigPictureKit();
  const screen = show(settingsScreen(kit, () => "", "controllers"));
  await until(() => screen.textContent!.includes("The first controller you press there"), "where it is");
  store.setGames([]);
});

test("Big Picture's settings say which language Omoio is in and where to change it", async () => {
  answer("get_settings", () => ({ big_picture_text: "standard" }));
  answer("get_account", () => ({ username: "", region: "" }));
  answer("list_regions", () => []);
  answer("list_languages", () => []);
  const { kit, show } = bigPictureKit();
  const page = show(settingsScreen(kit, () => ""));
  await until(() => page.textContent!.includes("Omoio's language"), "the row");
  check(page.textContent!.includes("English") && page.textContent!.includes("Changed in Settings on the desktop."), "what it is and where");
});

test("A reset of a game's settings that fails says why", async () => {
  answer("game_settings", () => ({
    emulator: "RPCS3", options: [], chosen: {}, reasons: {}, omoio_defaults: [], common_groups: [], picture: null, smooth: null,
  }));
  answer("set_game_settings", () => {
    throw "The drive is full.";
  });
  await openGameSettings("BLES00001", "A game", () => {});
  const reset = buttonSaying("Reset all");
  reset.click();
  reset.click();
  await until(() => document.querySelector('.scrim [role="alert"]')?.textContent === "The drive is full.", "the reason");
  check(!reset.disabled && reset.textContent !== "Done", "it can be tried again");
});

test("Resetting every player and dropping a game's layout ask first", async () => {
  await controllersPage({ own: true });
  answer("set_up_controller", () => null);
  answer("forget_controller", () => null);
  buttonSaying("Reset all players").click();
  check(!called.includes("set_up_controller"), "one press replaced every player");
  document.querySelector<HTMLButtonElement>("#app .pad-top .armed")!.click();
  await until(() => called.includes("set_up_controller"), "the reset");

  store.setControllerScope("BLES00001");
  await controllersPage({ own: true });
  buttonSaying("Use the layout for every game").click();
  check(!called.includes("forget_controller"), "one press deleted the game's layout");
  document.querySelector<HTMLButtonElement>("#app .pad-status .armed")!.click();
  await until(() => called.includes("forget_controller"), "the layout going");
  store.setControllerScope("");
});

test("Saving the first players needs no question", async () => {
  await controllersPage({ saved: false });
  answer("set_up_controller", () => null);
  buttonSaying("Save these players").click();
  check(called.includes("set_up_controller"), "one press saves them");
});

test("A button that couldn't be saved says why on the page drawn after it", async () => {
  const page = await controllersPage({ players: [{ pad: PAD, connected: false, buttons: PLAIN, mouse: 100 }] });
  answer("save_controller", () => {
    throw "The settings file is read-only.";
  });
  const before = store.redraws;
  page.querySelector<HTMLButtonElement>('[data-key="place:South"]')!.click();
  const list = page.querySelector<HTMLSelectElement>(".pad-choose")!;
  list.value = "East";
  list.dispatchEvent(new Event("change"));
  await until(() => store.redraws > before, "the page being drawn again");
  const again = await controllersPage();
  check(again.textContent!.includes("The settings file is read-only."), "the reason is on it");
});

test("Game updates follows the list, also when its page was drawn again meanwhile", async () => {
  let fail = (_: string) => {};
  let done = (_: number) => {};
  let have = false;
  store.setView("updates");
  answer("pending_updates", () => [have, []]);
  answer("refresh_compatibility", () => new Promise((yes, no) => ([done, fail] = [yes, no])));
  const draw = async () => onScreen((await renderUpdates()).content);
  buttonSaying("Get the list", await draw()).click();
  check(buttonSaying("Getting…", await draw()).disabled, "the page drawn meanwhile says it is on its way");

  let before = store.redraws;
  fail("offline");
  await until(() => store.redraws > before, "the page being drawn again after a failure");
  buttonSaying("Couldn't get it. Try again", await draw()).click();
  await draw();

  before = store.redraws;
  have = true;
  done(1);
  await until(() => store.redraws > before, "the page being drawn again");
  check((await draw()).textContent!.includes("Everything is up to date"), "the updates are on it");
  store.setView("library");
});

const LISTING = {
  console: "ps3", console_name: "PS3", key: "ps3:a game", name: "A game", named: true,
  status: { label: "Playable", tone: "go", explanation: "" }, kind: "", regions: ["EU"],
  releases: [{ title_id: "BLES00001", region: "EU" }], demo: false, owned: false,
  features: { updates: false, packs: false, compatibility: false }, portal_menu: null, portal_note: null, figures_note: null,
  toy: null, toy_menu: null, toy_note: null, tested: null,
} as unknown as Listing;

test("The button on a catalogue tile is pressed with the keyboard", async () => {
  answer("get_settings", () => ({ covers: false }));
  answer("catalogue", () => ({ have_list: true, consoles: [], missing: [], total: 1, shown: [LISTING], sources: [] }));
  const page = onScreen((await renderCatalogue()).content);
  const press = (on: Element) => {
    const key = new KeyboardEvent("keydown", { key: "Enter", bubbles: true, cancelable: true });
    on.dispatchEvent(key);
    return key.defaultPrevented;
  };
  check(!press(buttonSaying("Add to library", page)), "the button's own press was taken from it");
  check(store.get().catalogueSelected === null, "the panel opened instead");
  check(press(page.querySelector(".card")!), "the tile still answers");
  check(store.get().catalogueSelected !== null, "the tile still opens the panel");
  store.setCatalogueSelected(null);
});

test("The desktop's bar is gone in Big Picture", async () => {
  const bar = onScreen(renderTitlebar());
  check(getComputedStyle(bar).display !== "none", "the bar is there on the desktop");
  document.body.classList.add("bp-on");
  const shown = getComputedStyle(bar).display;
  document.body.classList.remove("bp-on");
  check(shown === "none", "Tab still reaches the bar behind Big Picture");
});

/// Big Picture around one screen of it, keeping what the screen says.
function bigPictureKit(): { kit: Kit; said: string[]; show(screen: Screen): HTMLElement } {
  const host = document.createElement("div");
  const said: string[] = [];
  const draw = (screen: Screen) => host.replaceChildren(screen.draw());
  const kit: Kit = {
    open: () => {},
    close: () => {},
    redraw: draw,
    ask: () => {},
    pick: async () => null,
    record: async () => null,
    recordKey: async () => null,
    say: (text) => void said.push(text),
    resize: () => {},
  };
  return {
    kit,
    said,
    show(screen) {
      draw(screen);
      return onScreen(host);
    },
  };
}

const STOPS = "Three parts can't be finished with it on.";
const FILTERING = { group: "Video", key: "Video\nAnisotropic Filter Override", name: "Anisotropic Filter Override", label: "Anisotropic filtering", hint: "", kind: "choice", choices: ["0", "2", "16"], default: "", min: 0, max: 0, common: true };

test("The row for 60 frames says what it stops, and a value no longer on offer is still shown", async () => {
  answer("game_settings", () => ({
    emulator: "Cemu", options: [FILTERING], chosen: { [FILTERING.key]: "3" }, reasons: {}, omoio_defaults: [], common_groups: ["Video"], picture: null,
    smooth: { now: null, own: 30, rates: [60], screen: 60, about: STOPS },
  }));
  await openGameSettings("00050000101F4D00", "A game", () => {});
  const sheet = document.querySelector(".scrim")!;
  await until(() => sheet.textContent!.includes(STOPS), "what it stops");
  const lists = [...sheet.querySelectorAll("select")].map((list) => list.value);
  check(lists.includes("3"), `the value the game has: ${lists}`);
  check(sheet.querySelector("[role=switch][aria-label='60 frames a second']") !== null, "a pack with only 60 has a switch");

  const { kit, show } = bigPictureKit();
  answer("get_settings", () => ({ game_language: "" }));
  answer("list_languages", () => []);
  const page = show(gameOptionsScreen(kit, OWNED, "home"));
  await until(() => page.textContent!.includes(STOPS), "the same in Big Picture");
});

test("The rates a pack has are one choice, and one above the screen's says it won't look smoother", async () => {
  const smooth = { now: 75, own: 30, rates: [60, 75, 120, 144], screen: 100, about: "Jumps are lower." };
  answer("game_settings", () => ({
    emulator: "Cemu", options: [FILTERING], chosen: {}, reasons: {}, omoio_defaults: [], common_groups: ["Video"], picture: null, smooth: { ...smooth },
  }));
  const set: unknown[] = [];
  answer("set_smooth", (given) => void set.push(given.rate));
  answer("set_game_settings", () => null);
  await openGameSettings("00050000101F4D00", "A game", () => {});
  const sheet = document.querySelector(".scrim")!;
  const choice = sheet.querySelector('[role=group][aria-label="Frames a second"]')!;
  check(choice.textContent === "Original (30)6075120144", `the choices: ${choice.textContent}`);
  check(choice.querySelector('[aria-pressed="true"]')!.textContent === "75", "the one picked in Community packs");
  check(sheet.textContent!.includes("This screen shows at most 100. Higher rates"), "what the screen shows");
  buttonSaying("144", choice).click();
  check(sheet.textContent!.includes("so 144 won't look smoother"), "above the screen's");
  buttonSaying("Original (30)", choice).click();
  check(sheet.textContent!.includes("This screen shows at most 100. Higher rates"), "and back");
  buttonSaying("Save", sheet).click();
  await until(() => set.length === 1, "saving it");
  check(set[0] === null, `Original is no rate: ${set}`);

  const { kit, show } = bigPictureKit();
  let offered: string[] = [];
  kit.pick = async (_title, choices) => {
    offered = choices.map(({ label, about }) => (about ? `${label}: ${about}` : label));
    return "120";
  };
  answer("get_settings", () => ({ game_language: "" }));
  answer("list_languages", () => []);
  const page = show(gameOptionsScreen(kit, OWNED, "home"));
  await until(() => page.textContent!.includes("Frames a second"), "the row in Big Picture");
  [...page.querySelectorAll<HTMLElement>("button, [tabindex]")].find((each) => each.textContent!.includes("Frames a second"))!.click();
  await until(() => set.length === 2, "picking it there");
  check(set[1] === 120, `the rate picked: ${set}`);
  check(offered.join() === "Original (30),60,75,120: Won't look smoother on this screen.,144: Won't look smoother on this screen.", offered.join());
  await until(() => page.textContent!.includes("so 120 won't look smoother"), "the row after");
});

test("Original says the game's own rate where it is known, on one line with the rest", async () => {
  const { kit, show } = bigPictureKit();
  answer("get_settings", () => ({ game_language: "" }));
  answer("list_languages", () => []);
  for (const [own, says] of [[30, "Original (30)"], [null, "Original"]] as const) {
    answer("game_settings", () => ({
      emulator: "Cemu", options: [FILTERING], chosen: {}, reasons: {}, omoio_defaults: [], common_groups: ["Video"], picture: null,
      smooth: { now: null, own, rates: [60, 120, 144, 165, 244], screen: 60, about: "Jumps are lower." },
    }));
    document.querySelectorAll(".scrim").forEach((each) => each.remove());
    await openGameSettings("00050000101F4D00", "A game", () => {});
    const rates = [...document.querySelectorAll<HTMLElement>('.scrim [aria-label="Frames a second"] button')];
    check(rates[0].textContent === says && rates[0].getAttribute("aria-pressed") === "true", rates[0].textContent!);
    check(new Set(rates.map((each) => each.offsetTop)).size === 1, "the rates are on more than one line");
    const page = show(gameOptionsScreen(kit, OWNED, "home"));
    const row = () => [...page.querySelectorAll<HTMLElement>("button, [tabindex]")].find((each) => each.textContent!.includes("Frames a second"));
    await until(row, "the row in Big Picture");
    check(row()!.textContent!.includes("Original (30)") === (own === 30), row()!.textContent!);
  }
  document.querySelectorAll(".scrim").forEach((each) => each.remove());
});

test("The picture and the frame rate have a row of their own, and say when there is nothing higher", async () => {
  const size = (id: string, value: string, size: string) => ({ id, value, size, hint: "", what: "" });
  const picture = {
    key: "Resolution", standard: "100", now: "100", now_size: "1280 x 720",
    choices: [size("original", "100", "1280 x 720"), size("fits", "200", "2560 x 1440"), size("best", "300", "3840 x 2160")],
  };
  const plain = { emulator: "Cemu", options: [FILTERING], chosen: {}, reasons: {}, omoio_defaults: [], common_groups: ["Video"], picture: null, smooth: null };
  const smooth = { now: 60, own: null, rates: [60, 120], screen: 60, about: "" };
  const words = (more: object) => pictureAndRate({ ...plain, picture, smooth, ...more } as unknown as GameSettings);
  check(words({ chosen: { Resolution: "300" } }) === "4K, 60", words({ chosen: { Resolution: "300" } }));
  check(words({ chosen: { Resolution: "200" }, smooth: null }) === "1440p", "the size of a screen");
  check(words({ smooth: { ...smooth, now: null } }) === "Original", "both the game's own");
  check(words({ chosen: { Resolution: "150" } }) === "Your own, 60", "one set elsewhere");
  const wii = { ...picture, choices: [size("fits", "3x", "1920 x 1584")], now: "3x" };
  check(words({ picture: wii, chosen: { Resolution: "3x" } }) === "Fits your screen, 60", "a size no screen has");
  check(words({ picture: null, smooth: null }) === "Nothing to choose", "neither");

  answer("game_settings", () => plain);
  await openGameSettings(OWNED.title_id, OWNED.title, () => {}, { packs: false });
  const sheet = document.querySelector(".scrim")!;
  check(sheet.textContent!.includes("no larger picture") && sheet.textContent!.includes("no higher frame rate"), sheet.textContent!);
  check(!sheet.textContent!.includes("Community packs") && !sheet.querySelector(".tabs, select"), "nothing else is on it");
  check(buttonSaying("Close", sheet) && !sheet.textContent!.includes("Save"), "nothing to save");
  buttonSaying("Close", sheet).click();

  answer("game_settings", () => ({ ...plain, picture: { ...picture, choices: picture.choices.slice(0, 1) } }));
  await openGameSettings(OWNED.title_id, OWNED.title, () => {}, { packs: false });
  const small = [...document.querySelectorAll(".scrim")].pop()!;
  check(small.textContent!.includes("no larger picture"), "so does a screen that holds nothing larger");
  buttonSaying("Cancel", small).click();
  answer("game_settings", () => plain);

  answer("get_settings", () => ({ game_language: "" }));
  answer("list_languages", () => []);
  const { kit, show } = bigPictureKit();
  const page = show(gameOptionsScreen(kit, { ...OWNED, features: { ...OWNED.features, packs: true } }, "home", "picture"));
  await until(() => page.textContent!.includes("no higher frame rate"), "the same in Big Picture");
  check(page.textContent!.includes("Community packs") && page.querySelectorAll(".nav").length === 2, "the two rows alone");
});

test("The name friends see is changed in Settings", async () => {
  answer("get_places", () => ({ games_folder: null }));
  answer("get_settings", () => ({ friends_see: "Mia" }));
  answer("get_account", () => ({ username: "", region: "" }));
  answer("list_regions", () => []);
  answer("list_languages", () => []);
  answer("coop_set_name", ({ name }) => {
    if (!name) throw "Type a name first.";
    return name.slice(0, 5);
  });
  const page = document.createElement("div");
  page.append(...(await settingsCards("general")));
  onScreen(page);
  const line = [...page.querySelectorAll<HTMLElement>(".setting")].find((each) => each.textContent!.includes("Name friends see"))!;
  const field = line.querySelector("input")!;
  check(field.value === "Mia" && field.getAttribute("aria-label") === "Name friends see", "the one they see now");
  field.value = " ";
  field.dispatchEvent(new Event("change"));
  await until(() => line.textContent!.includes("Type a name first."), "that it needs one");
  field.value = "Miriam";
  field.dispatchEvent(new Event("change"));
  await until(() => field.value === "Miria", "the name as it was kept");
  check(friend.ownName() === "Miria", "a friend invited now sees it too");
});

test("A game that takes textures of the player's own has a button for their folder", async () => {
  let there = 0;
  answer("game_settings", () => ({
    emulator: "Dolphin", options: [{ ...FILTERING, key: "Video_Settings\nHiresTextures", label: "Your own textures", choices: ["Off", "On"] }],
    chosen: {}, reasons: {}, omoio_defaults: [], common_groups: ["Video"], picture: null, smooth: null,
  }));
  answer("own_textures", () => there);
  answer("open_own_textures", () => null);
  await openGameSettings("SSPP52", "A game", () => {});
  const sheet = document.querySelector(".scrim")!;
  await until(() => sheet.textContent!.includes("No textures in it yet."), "an empty folder");
  buttonSaying("Open folder", sheet).click();
  await until(() => called.includes("open_own_textures"), "the folder");
  there = 12;
  dispatchEvent(new Event("focus"));
  await until(() => sheet.textContent!.includes("12 textures in it."), "the files put there meanwhile");
});

test("A pack that can change a figure for good says so before it is on", async () => {
  const WARNING = "That can stay on the figure for good.";
  const pack = { id: "a", name: "Enable Debug Menu", kind: "Cheats", about: "Opens a menu.", by: "", on: false, applies: true, needs: null, on_because: null, warning: WARNING, choices: [] };
  answer("community_packs", () => ({ have_list: true, source: "the Cemu community", waiting: null, with_emulator: false, packs: [pack, { ...pack, id: "b", name: "Another", warning: null }] }));
  await openPacks("0005000010139200", "A game", "wiiu", () => {});
  await until(() => document.querySelector(".scrim .pack"), "the packs");
  const said = [...document.querySelectorAll(".scrim .pack .warn")].map((line) => line.textContent);
  check(said.join() === WARNING, `on the one pack: ${said}`);

  const { kit, show } = bigPictureKit();
  const page = show(packsScreen(kit, OWNED, "home"));
  await until(() => page.textContent!.includes(WARNING), "the same in Big Picture");
});

const ADDED = { id: "mine", name: "Mine & <b>more</b>", kind: "Added by you", about: "", by: "", on: false, applies: true, needs: null, on_because: null, warning: null, added: true, choices: [] };
const packsOf = (packs: object[], rest = {}) => ({ have_list: false, source: "the Cemu community", waiting: null, with_emulator: false, can_add: true, packs, ...rest });

test("A pack of the player's own is added with progress and Cancel, and removed again", async () => {
  let packs: object[] = [];
  let given: unknown;
  let stop = (_: string) => {};
  answer("community_packs", () => packsOf(packs));
  answer("plugin:dialog|open", () => "C:\\Downloads\\mine.7z");
  answer("add_community_pack", (args) => {
    given = args;
    return new Promise((_, fail) => (stop = fail));
  });
  answer("cancel_community", () => stop("cancelled"));
  await openPacks("0005000010139200", "A game", "wiiu", () => {});
  const sheet = document.querySelector(".scrim")!;
  buttonSaying("Choose a file", sheet).click();
  await until(() => called.includes("add_community_pack"), "the pack being added");
  check(JSON.stringify(given) === JSON.stringify({ path: "C:\\Downloads\\mine.7z", titleId: "0005000010139200" }), JSON.stringify(given));
  send("community-progress", { stage: "extracting", bytes: 50, total: 100 });
  check(sheet.textContent!.includes("50%"), "how far it is");
  check(buttonSaying("Choose a folder", sheet).disabled, "a second could be added at once");
  buttonSaying("Cancel", sheet).click();
  await until(() => sheet.textContent!.includes("Nothing was added."), "that it stopped");

  answer("add_community_pack", () => {
    packs = [ADDED];
    return { name: ADDED.name, title_id: "0005000010139200", title: "A game", console: "wiiu" };
  });
  buttonSaying("Choose a file", sheet).click();
  await until(() => sheet.textContent!.includes("Added by you") && sheet.textContent!.includes(ADDED.name), "the pack in the list");
  check(sheet.querySelector(".pack [role=switch]")!.getAttribute("aria-checked") === "false", "it is off");
  await until(() => sheet.textContent!.includes("Turn it on when you want it."), "what to do next");

  answer("remove_community_pack", () => void (packs = []));
  buttonSaying("Remove", sheet).click();
  check(!called.includes("remove_community_pack"), "it is asked first");
  buttonSaying("Delete for good?", sheet).click();
  await until(() => !sheet.querySelector(".pack"), "the pack gone");
});

test("Old packs that were kept aside are told of once, with their folder", async () => {
  let untold = true;
  answer("community_packs", () => packsOf([ADDED], { have_list: true, kept_aside: untold }));
  answer("kept_packs_told", () => void (untold = false));
  answer("open_kept_packs", () => null);
  answer("set_community_pack", () => null);
  await openPacks("0005000010139200", "A game", "wiiu", () => {});
  const sheet = document.querySelector(".scrim")!;
  await until(() => called.includes("kept_packs_told"), "that it is told");
  sheet.querySelector<HTMLElement>(".pack [role=switch]")!.click();
  await until(() => called.filter((each) => each === "community_packs").length === 2, "the packs read again");
  await new Promise((resolve) => setTimeout(resolve));
  buttonSaying("Open folder", sheet).click();
  await until(() => called.includes("open_kept_packs"), "the folder");
  sheet.remove();
  await openPacks("0005000010139200", "A game", "wiiu", () => {});
  check(!document.querySelector(".scrim .pack-kept"), "it is told twice");
});

test("Big Picture shows a pack the player added and removes it once asked", async () => {
  let packs = [ADDED];
  answer("community_packs", () => packsOf(packs));
  answer("remove_community_pack", () => void (packs = []));
  const { kit, show } = bigPictureKit();
  const page = show(packsScreen(kit, OWNED, "home"));
  await until(() => page.textContent!.includes(ADDED.name), "the pack");
  const remove = () => page.querySelector<HTMLElement>('[data-key="pack:mine:remove"]')!;
  remove().click();
  await new Promise((resolve) => setTimeout(resolve));
  check(!called.includes("remove_community_pack"), "it went without a yes");
  kit.pick = async () => "remove";
  remove().click();
  await until(() => !page.textContent!.includes(ADDED.name), "the pack gone");
});

test("A pack dropped on the window goes to its game after one question", async () => {
  answer("dropped_pack", () => ({ name: ADDED.name, games: ["A game"], game_unknown: false, why: null }));
  answer("add_community_pack", ({ titleId }) => {
    check(titleId === null, "the backend finds the game");
    return { name: ADDED.name, title_id: "0005000010139200", title: "A game", console: "wiiu" };
  });
  answer("list_games", () => []);
  answer("community_packs", () => packsOf([ADDED]));
  importDropped(["C:\\Downloads\\mine"]);
  await until(() => document.querySelector(".sheet")?.textContent!.includes(`${ADDED.name} is a community pack for A game.`), "the question");
  check(!called.includes("add_community_pack") && !called.includes("import_game"), "nothing before the yes");
  buttonSaying("Add pack", document.querySelector(".sheet")!).click();
  await until(() => document.querySelector(".sheet")!.textContent!.includes("Pack added"), "that it is in");
  buttonSaying("Open Community packs", document.querySelector(".sheet")!).click();
  await until(() => document.querySelector(".scrim .pack"), "the game's packs");
});

test("What may be a pack or a game is imported as a game on the player's word", async () => {
  answer("dropped_pack", () => ({ name: "", games: [], game_unknown: true, why: null }));
  answer("dropped_kind", () => "other");
  answer("begin_import", () => null);
  answer("import_check", () => ({ checked: true, warning: null }));
  answer("import_game", () => ({ title_id: "GSSE01" }));
  answer("list_games", () => []);
  importDropped(["C:\\Games\\one.7z"]);
  await until(() => document.querySelector(".scrim.on .sheet")?.textContent!.includes("looks like a community pack"), "the question");
  const asGame = buttonSaying("Import as a game", document.querySelector(".scrim.on")!);
  asGame.click();
  asGame.click();
  await until(() => called.includes("import_game"), "the import");
  check(called.filter((each) => each === "begin_import").length === 1, "it is imported twice");
  check(!called.includes("add_community_pack"), "it was added as a pack too");
  await until(() => !document.querySelector(".scrim.on"), "the sheet closing");
});

test("What can't be added as a pack may still be a game", async () => {
  answer("dropped_pack", () => ({ name: "", games: [], game_unknown: true, why: "There is more than one pack in this." }));
  importDropped(["C:\\Games\\one.7z"]);
  await until(() => document.querySelector(".scrim.on .sheet")?.textContent!.includes("more than one pack"), "why not");
  buttonSaying("Import as a game", document.querySelector(".scrim.on")!);
  buttonSaying("Done", document.querySelector(".scrim.on")!).click();
  await until(() => !document.querySelector(".scrim.on"), "the sheet closing");
});

test("An import that can't start says why and can be tried again", async () => {
  answer("dropped_pack", () => ({ name: "", games: [], game_unknown: true, why: null }));
  answer("dropped_kind", () => {
    throw "Couldn't read that file.";
  });
  importDropped(["C:\\Games\\one.7z"]);
  await until(() => document.querySelector(".scrim.on .sheet")?.textContent!.includes("looks like a community pack"), "the question");
  buttonSaying("Import as a game", document.querySelector(".scrim.on")!).click();
  await until(() => document.querySelector("#import-note")?.textContent === "Couldn't read that file.", "why it didn't start");
  check(!document.querySelector<HTMLButtonElement>("#pick-archive")!.disabled, "nothing can be picked");
  document.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true }));
  await until(() => !document.querySelector(".scrim.on"), "the sheet closing");
});

test("Old packs kept aside are not told of on a sheet that is closed", async () => {
  let give = (_: unknown) => {};
  answer("community_packs", () => new Promise((resolve) => (give = resolve)));
  answer("kept_packs_told", () => null);
  const opening = openPacks("0005000010139200", "A game", "wiiu", () => {});
  await until(() => called.includes("community_packs"), "the packs being read");
  buttonSaying("Done", document.querySelector(".scrim")!).click();
  give(packsOf([ADDED], { have_list: true, kept_aside: true }));
  await opening;
  check(!called.includes("kept_packs_told"), "it is told to nobody");
});

test("A dropped pack for no game says which, and one among games is left out by name", async () => {
  const WHY = "This pack is for Another game, and no game in your library fits it.";
  answer("dropped_pack", () => ({ name: "Mine", games: [], game_unknown: false, why: WHY }));
  importDropped(["C:\\Downloads\\mine.zip"]);
  await until(() => document.querySelector(".sheet")?.textContent!.includes(WHY), "why not");
  buttonSaying("Done", document.querySelector(".sheet")!).click();
  await until(() => !document.querySelector(".scrim.on"), "the sheet closing");

  const done = severalDropped({}, ["one", "mine.zip"]);
  answer("dropped_pack", ({ path }) => (path.endsWith("mine.zip") ? { name: "Mine", games: ["A game"], game_unknown: false, why: null } : null));
  await until(() => document.querySelector(done), "what came of it");
  // The first sheet may still be fading out.
  const said = document.querySelector(done)!.closest(".sheet")!.textContent!;
  check(said.includes("1 game added.") && said.includes("mine.zip") && said.includes("not a game"), said);
});

test("Big Picture's list of players follows the pads", async () => {
  answer("portal_button", () => "Guide");
  answer("get_settings", () => ({ buttons_shown_as: "" }));
  answer("controller_view", () => controllers({ players: [{ pad: PAD, connected: false, buttons: {}, mouse: 100 }] }));
  const { kit, show } = bigPictureKit();
  const screen = settingsScreen(kit, () => "", "controllers");
  const page = show(screen);
  await until(() => page.textContent!.includes("Not plugged in"), "the players");
  answer("controller_view", () => controllers());
  screen.padsChanged!();
  await until(() => !page.textContent!.includes("Not plugged in"), "the pad plugged in since");
});

test("Big Picture's page of a player follows the pads", async () => {
  answer("controller_view", () => controllers({ players: [{ pad: PAD, connected: false, buttons: PLAIN, mouse: 100 }] }));
  const { kit, show } = bigPictureKit();
  const screen = padScreen(kit, () => "", 0);
  const page = show(screen);
  await until(() => page.textContent!.includes("isn't plugged in"), "the player's page");
  answer("controller_view", () => controllers());
  screen.padsChanged!();
  await until(() => page.textContent!.includes("lights up"), "the pad plugged in since");
  check(!page.textContent!.includes("Not plugged in"), "it still says the pad isn't in");
});

// The first to draw Big Picture: each time it is drawn a key counts once more.
test("Big Picture asks in place of the wait, and Back keeps waiting", async () => {
  answer("pads_connected", () => [PAD]);
  answer("portal_button", () => "Guide");
  answer("launch_warning", () => null);
  answer("launch_game", () => null);
  answer("first_start", () => null);
  answer("game_modes", () => ({ offered: false, on: null, paused: null }));
  answer("stop_game", () => null);
  const page = onScreen(renderBigPicture());
  store.setPlaying(null);
  store.setGames([{ ...OWNED, title_id: STUCK.title_id, title: STUCK.title, console: "wii", available: true, set_up: true } as Game]);
  store.setBigPicture({ on: true, suspended: false });
  await until(() => page.querySelector(".nav"), "Big Picture");
  void playAsked(STUCK.title_id, "");
  await until(() => called.includes("launch_game"), "the start");
  const wait = page.querySelector<HTMLElement>(".bp-starting")!;
  check(wait.textContent!.includes("Starting the game."), wait.textContent!);
  send("game-held-up", STUCK);
  check(wait.textContent!.includes("Giants hasn't started yet") && wait.textContent!.includes(STUCK.message), "what is asked");
  document.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true, cancelable: true }));
  await until(() => wait.textContent!.includes("Starting the game."), "the wait again");
  check(!called.includes("stop_game"), "Back closed Dolphin");
  send("game-held-up", STUCK);
  buttonSaying("Close Dolphin", wait).click();
  await until(() => called.includes("stop_game"), "Dolphin closed");
  send("game-stopped", STARTED);
  check(!wait.classList.contains("open"), "the wait is over");
  store.setBigPicture({ on: false, suspended: false });
  store.setGames([]);
});

test("Big Picture's Home names a controller switched on since it was drawn", async () => {
  let pads: object[] = [];
  answer("pads_connected", () => pads);
  answer("get_settings", () => ({}));
  answer("portal_button", () => "Guide");
  const page = onScreen(renderBigPicture());
  store.setGames([]);
  store.setBigPicture({ on: true, suspended: false });
  const card = () => page.querySelector('[data-key="more:controllers"]')?.textContent ?? "";
  await until(() => card().includes("None plugged in"), "Home");
  pads = [PAD];
  // Big Picture looks every four seconds.
  await until(() => card().includes(PAD.name), "the controller on its card", 9000);
  store.setBigPicture({ on: false, suspended: false });
});

/// Checks that Cancel is the same button before and after `step`, so a press
/// that began on it still ends on it.
async function cancelStays(step: () => void, words: string): Promise<void> {
  const sheet = document.querySelector(".sheet")!;
  const cancel = buttonSaying("Cancel", sheet);
  step();
  check(sheet.textContent!.includes(words), `the sheet follows: ${words}`);
  check(buttonSaying("Cancel", sheet) === cancel, "Cancel was drawn anew under the mouse");
}

test("Cancel stays the same button while a game is unpacked", async () => {
  let done = (_: object) => {};
  answer("dropped_kind", () => "other");
  answer("begin_import", () => null);
  answer("import_check", () => ({ checked: true, warning: null }));
  answer("import_game", () => new Promise((resolve) => (done = resolve)));
  answer("list_games", () => []);
  importDropped(["C:\\Games\\one.wua"]);
  await until(() => called.includes("import_game"), "the import");
  await cancelStays(() => send("import-progress", { stage: "unpacking", bytes: 1024 ** 3, total: 2 * 1024 ** 3 }), "50%");
  await cancelStays(() => send("import-progress", { stage: "identifying", bytes: 0, total: 0 }), "Reading the game…");
  done({ title_id: "BLES00001" });
  await until(() => !document.querySelector(".scrim.on"), "the sheet closing");
});

test("Cancel stays the same button while a folder is scanned", async () => {
  let stop = (_: string) => {};
  answer("plugin:dialog|open", () => "D:\\Games");
  answer("scan_folder", () => new Promise((_, fail) => (stop = fail)));
  openImportSheet();
  buttonSaying("Scan a folder for games").click();
  await until(() => called.includes("scan_folder"), "the scan");
  await cancelStays(() => send("scan-progress", { stage: "reading", done: 3, total: 12, title: "Tom & <b>Jerry</b>" }), "Reading Tom & <b>Jerry</b>");
  stop("Couldn't scan that folder.");
  await until(() => document.querySelector("#pick-scan"), "the choices again");
});

test("Cancel stays the same button while an update is installed", async () => {
  let stop = (_: string) => {};
  answer("game_updates", () => [{ version: "01.02", size: 100, sha1: "", url: "", firmware: "4.00" }]);
  answer("install_update", () => new Promise((_, fail) => (stop = fail)));
  answer("list_games", () => []);
  await openUpdates("BLES00001", "A game", null, () => {});
  buttonSaying("Install").click();
  await until(() => called.includes("install_update"), "the update");
  const step = { version: "01.02", step: 1, steps: 1, bytes: 40, total: 100, installing: false };
  await cancelStays(() => send("update-progress", step), "40%");
  stop("cancelled");
  await until(() => document.querySelector("#updates-done"), "the list again");
});

function severalDropped(
  refused: Record<string, string>,
  names = ["one", "two", "three", "four & <i>more", "five"]
): string {
  answer("dropped_kind", () => "other");
  answer("begin_import", () => null);
  answer("import_room", () => null);
  answer("game_warning", () => null);
  answer("list_games", () => []);
  answer("import_game", ({ path }) => {
    const name = path.split("\\").pop();
    if (refused[name]) throw refused[name];
    return { title_id: name };
  });
  importDropped(names.map((name) => (name.includes(":") ? name : `C:\\Games\\${name}`)));
  return ".scrim #warn-done";
}

test("Importing several games says how many went in and which didn't", async () => {
  const done = severalDropped({ two: "This one is encrypted.", "four & <i>more": "This one isn't a game." });
  await until(() => document.querySelector(done), "what came of it");
  const said = document.querySelector(".sheet")!.textContent!;
  check(said.includes("3 games added."), said);
  const missed = [...document.querySelectorAll(".warn-item")].map((item) => [...item.children].map((part) => part.textContent).join(": "));
  check(missed.join("|") === "two: This one is encrypted.|four & <i>more: This one isn't a game.", missed.join("|"));
});

test("Done stays on the screen under two long lists", async () => {
  const names = Array.from({ length: 40 }, (_, at) => `game ${at}`);
  const done = severalDropped(Object.fromEntries(names.filter((_, at) => at % 2).map((name) => [name, "This one isn't a game."])), names);
  answer("game_warning", ({ titleId }) => ({
    title: titleId, console: "ps3", console_name: "PS3", portal: "", rating: "It doesn't start yet.", problem: "", figures: "", files: "", better: "",
  }));
  await until(() => document.querySelector(done), "what came of it");
  check(document.querySelectorAll(".warn-list").length === 2, "both lists are there");
  const { top } = document.querySelector(".sheet")!.getBoundingClientRect();
  const { bottom } = document.querySelector(done)!.getBoundingClientRect();
  check(top >= 0 && bottom <= innerHeight, `the sheet runs from ${top} to ${bottom} of ${innerHeight}`);
});

test("A drive that couldn't be imported is named", async () => {
  const done = severalDropped({ "": "This one isn't a game." }, ["D:\\", "one"]);
  await until(() => document.querySelector(done), "what came of it");
  check(document.querySelector(".warn-item-h")!.textContent === "D:", "its letter is on the line");
});

test("Importing several games and stopping says how many went in", async () => {
  const done = severalDropped({ three: "cancelled" });
  await until(() => document.querySelector(done), "what came of it");
  const said = document.querySelector(".sheet")!.textContent!;
  check(said.includes("2 games added. Stopped early.") && !said.includes("Not imported"), said);
});

test("What a console takes stays open under the reason something was refused", async () => {
  answer("dropped_kind", () => "other");
  answer("begin_import", () => null);
  answer("import_check", () => ({ checked: true, warning: null }));
  answer("get_firmware_version", () => "4.93");
  answer("import_game", () => {
    throw "Add your keys for <b>this</b> first.";
  });
  importDropped(["C:\\Games\\one.wux"]);
  await until(() => document.querySelector("#import-note"), "the reason");
  check(document.querySelector("#import-note")!.textContent === "Add your keys for <b>this</b> first.", "the reason is shown as it is written");
  const shown = () => [...document.querySelectorAll<HTMLElement>(".pick-more")].filter((more) => more.offsetHeight > 0).map((more) => more.textContent!);
  check(shown().length === 1 && shown()[0].includes("needs your keys"), shown().join("|"));
  check(document.activeElement!.textContent === "Choose a file", "Choose a file has the focus");
  document.querySelector<HTMLInputElement>(".import-help input")!.click();
  check(shown().length === 1 && shown()[0].includes("PS3_DISC.SFB"), shown().join("|"));
});

test("The help beside a reason is never another console's", async () => {
  answer("dropped_kind", () => "other");
  answer("begin_import", () => null);
  answer("import_check", () => ({ checked: true, warning: null }));
  answer("get_firmware_version", () => "4.93");
  answer("import_console", ({ path }) => (path.endsWith("spyro.iso") ? "ps3" : path.endsWith("cube") ? "gamecube" : null));
  answer("import_game", ({ path }) => {
    throw path;
  });
  const open = () => document.querySelector(".import-help .pick:has(:checked) .setting-k")?.textContent;
  for (const [name, console] of [["one.wux", "Wii U"], ["spyro.iso", "PS3"], ["cube", "Wii and GameCube"], ["one.key", undefined]]) {
    answer("plugin:dialog|open", () => `C:\\Games\\${name}`);
    if (name === "one.wux") importDropped([`C:\\Games\\${name}`]);
    else buttonSaying("Choose a file").click();
    await until(() => document.querySelector("#import-note")?.textContent!.endsWith(name!), name!);
    check(open() === console, `${name} opens ${open()}`);
  }
});

test("A low window keeps the reason and Choose in sight", async () => {
  const low = document.head.appendChild(document.createElement("style"));
  low.textContent = ".sheet.import { max-height: 440px !important; }";
  answer("dropped_kind", () => "other");
  answer("begin_import", () => null);
  answer("import_check", () => ({ checked: true, warning: null }));
  answer("get_firmware_version", () => null);
  answer("import_game", () => {
    throw "This disc image is encrypted. RPCS3 needs the key file that came with the dump, named like the image and ending .dkey, in the same folder.";
  });
  answer("import_console", () => "n3ds");
  importDropped(["C:\\Games\\one.iso"]);
  await until(() => document.querySelector("#import-note"), "the reason");
  const at = (what: string) => document.querySelector(what)!.getBoundingClientRect();
  const sheet = at(".sheet.import");
  const inside = ({ top, bottom }: DOMRect) => top >= sheet.top && bottom <= sheet.bottom;
  check(sheet.height <= 440 && inside(at("#import-note")) && inside(at("#pick-archive")) && inside(at("#pick-scan")), "the reason and the buttons are in sight");
  const [rows, open] = [at(".import-help"), at(".pick:has(:checked)")];
  check(open.top >= rows.top - 1 && open.bottom <= rows.bottom + 1, "and the open row");
  low.remove();
});

test("An update that didn't go in is told, and one Windows refuses says so with a way round", async () => {
  const kept: (string | null)[] = [];
  const noted: string[] = [];
  answer("update_missed", () => "9.9.9");
  answer("update_starts", ({ version }) => void kept.push(version));
  answer("note_update", ({ what }) => void noted.push(what));
  answer("get_settings", () => ({ auto_update: false }));
  answer("playing_game", () => null);
  answer("restart_blocked", () => null);
  answer("plugin:updater|check", () => ({ rid: 1, currentVersion: "9.9.8", version: "9.9.9", body: "", rawJson: {} }));
  answer("plugin:updater|download", () => 2);
  answer("plugin:updater|install", () => {
    throw "An Application Control policy has blocked this file. (os error 4551)";
  });

  startUpdateChecks();
  const card = document.querySelector<HTMLElement>(".omoio-update")!;
  await until(() => !card.hidden, "the card about the missed update");
  check(card.textContent!.includes("9.9.9 wasn't installed") && card.textContent!.includes("omoio.app"), "it says what didn't happen and the way round");

  const settings = onScreen(document.createElement("div"));
  settings.append(...updateControls());
  buttonSaying("Check for updates", settings).click();
  await until(() => settings.textContent!.includes("9.9.9 is ready"), "the update");
  check(card.textContent!.includes("wasn't installed"), "the button under the pointer changed");
  buttonSaying("Close", card).click();
  check(!card.hidden && card.textContent!.includes("9.9.9 is ready"), "the same update is offered again");

  let started = () => {};
  const start = whileStarting(() => new Promise<void>((done) => (started = done)));
  buttonSaying("Restart to update", card).click();
  await until(() => card.textContent!.includes("A game is starting."), "that a game is on its way");
  check(kept.length === 0 && !called.includes("plugin:updater|install"), "the installer started over a game");
  started();
  await start;

  buttonSaying("Restart to update", card).click();
  await until(() => card.textContent!.includes("may have stopped it"), "why it didn't start");
  check(kept.join() === "9.9.9,", `it is remembered, then forgotten: ${kept}`);
  check(noted.some((line) => line.includes("os error 4551")) && noted.some((line) => line.includes("downloaded")), `the log has the steps: ${noted}`);
  check(!buttonSaying("Restart to update", card).disabled, "it can be tried again");
  buttonSaying("Later", card).click();
  check(card.hidden === true, "Later puts it away");
  card.remove();
});

test("An update that went in says so, beside the games it came with", async () => {
  const done = severalDropped({});
  const added = { heading: "Update added", said: ["one is now version 208."] };
  answer("extras_last", ({ paths }) => [...paths].reverse());
  answer("import_game", ({ path }) => ({ title_id: path, added: path.endsWith("one") ? added : null }));
  await until(() => document.querySelector(done), "what came of it");
  const said = document.querySelector(".sheet")!.textContent!;
  check(said.includes("4 games added. one is now version 208."), said);
});

test("A package being installed is still shown after its page was left", async () => {
  let fail = (_: string) => {};
  answer("installed_packages", () => []);
  answer("plugin:dialog|open", () => "C:\\Downloads\\one.pkg");
  answer("install_package", () => new Promise((_, no) => (fail = no)));
  store.setView("homebrew");
  buttonSaying("Install a package", onScreen((await renderHomebrew()).content)).click();
  await until(() => called.includes("install_package"), "the install");
  const back = onScreen((await renderHomebrew()).content);
  check(buttonSaying("Installing…", back).disabled, "a second install could be started");
  store.setView("library");
  fail("That package is damaged.");
  await new Promise((resolve) => setTimeout(resolve));
  const after = onScreen((await renderHomebrew()).content);
  check(after.textContent!.includes("That package is damaged."), "the reason is lost");
  check(!buttonSaying("Install a package", after).disabled, "it can be tried again");
  const later = onScreen((await renderHomebrew()).content);
  check(!later.textContent!.includes("That package is damaged."), "an old reason is told again");
});

test("A notice over the library can be closed, but not the one with Stop", async () => {
  store.setGames([]);
  store.setNotice("Couldn't finish setting up.");
  const page = onScreen(renderLibrary().content);
  check(page.querySelector(".notice")!.getAttribute("role") === "status", "it is read out");
  buttonSaying("Close", page).click();
  check(store.get().notice === null && !renderLibrary().content.querySelector(".notice"), "it is gone");
  store.setStartingNotice("Preparing the game.", "A game");
  const starting = onScreen(renderLibrary().content);
  check(![...starting.querySelectorAll("button")].some((each) => each.textContent === "Close"), "Stop can't be closed away");
  store.setNotice(null);
});

test("Copying a log that is gone says so", async () => {
  answer("get_settings", () => ({}));
  answer("get_places", () => ({ logs: "C:\\Logs" }));
  answer("list_sessions", () => [
    { title_id: "BLES00001", title: "A game", started: "1700000000", seconds: 60, ending: "closed", machine: {}, problems: [], log_file: "one.log" },
  ]);
  answer("read_session_log", () => {
    throw "That log isn't there any more.";
  });
  const page = onScreen((await renderLogs()).content);
  buttonSaying("Copy full log", page).click();
  await until(() => page.querySelector('[data-act="log"]')!.textContent === "That log isn't there any more.", "the reason");
});

test("The catalogue's panel follows a game added from its tile", async () => {
  store.setGames([]);
  store.setView("catalogue");
  const panel = onScreen(renderDetail());
  store.setCatalogueSelected({ listing: LISTING });
  check(!panel.querySelector<HTMLButtonElement>("#listing-add")!.disabled, "it can be added");
  store.setGames([{ title_id: "BLES00001", title: "A game" } as Game]);
  const add = panel.querySelector<HTMLButtonElement>("#listing-add")!;
  check(add.disabled && add.textContent === "In your library", "the panel still offers it");
  store.setCatalogueSelected(null);
  store.setView("library");
  store.setGames([]);
});

test("The catalogue's panel follows an import of a game the list has no ids for", async () => {
  const listing = { ...LISTING, releases: [] };
  store.setGames([]);
  store.setView("catalogue");
  const panel = renderDetail();
  store.setCatalogueSelected({ listing });
  const add = panel.querySelector<HTMLButtonElement>("#listing-add")!;
  check(!add.disabled && add.textContent === "Import game", "it can be imported");
  answer("get_settings", () => ({ covers: false }));
  answer("catalogue", () => ({ have_list: true, consoles: [], missing: [], total: 1, shown: [{ ...listing, owned: true }], sources: [] }));
  store.setGames([{ title_id: "BLES00001", title: "A game" } as Game]);
  await renderCatalogue();
  check(add.disabled && add.textContent === "In your library", "the panel still offers it");
  store.setCatalogueSelected(null);
  store.setView("library");
  store.setGames([]);
});

test("A catalogue answer that comes after a newer one isn't taken for the page on screen", async () => {
  store.setView("catalogue");
  answer("get_settings", () => ({ covers: false }));
  const list = { have_list: true, consoles: [], missing: [], total: 1, shown: [LISTING], sources: [] };
  let late = (_: object) => {};
  answer("catalogue", () => new Promise((resolve) => (late = resolve)));
  store.setCatalogueQuery("zel");
  const older = renderCatalogue();
  answer("catalogue", () => list);
  store.setCatalogueQuery("zelda");
  const page = onScreen((await renderCatalogue()).content);
  late(list);
  await older;
  check((await renderCatalogue()).content === page, "the page is made anew");
  store.setCatalogueQuery("");
  store.setView("library");
});

test("The library isn't drawn again for an answer that changes nothing on it", async () => {
  const { rpcs3Version, firmwareVersion } = store.get();
  store.setGames([{ ...OWNED, available: true, set_up: true, played_seconds: 0, last_played: 1_700_000_000 } as Game]);
  store.setEmulators([{ console: "ps3", version: "1" }] as never);
  const page = onScreen(renderLibrary().content);
  store.setRpcs3Version("0.0.38");
  store.setFirmwareVersion("4.91");
  store.setJoining(true);
  check(renderLibrary().content === page, "drawn again with everything there");
  store.setFirmwareVersion(null);
  check(renderLibrary().content !== page && renderLibrary().content.querySelector(".set-up") !== null, "nothing said of a firmware that is missing");
  store.setJoining(false);
  store.setRpcs3Version(rpcs3Version ?? null);
  store.setFirmwareVersion(firmwareVersion ?? null);
});

const OWNED = { title_id: "BLES00001", title: "A game", console: "ps3", features: { updates: false } } as Game;
const UNREAD = "Omoio couldn't read the copies.";
const CUT = "This game's file is cut short.";
const CUT_WARNING = { title: "one", console: "wii", console_name: "Wii", portal: "", rating: "", problem: "", figures: "", better: "", files: CUT };

const KEYS = { device: "Keyboard", name: "Keyboard and mouse", handler: "Keyboard", family: "keyboard" };

/// A game with three actions, answered as src-tauri/src/game_buttons.rs does:
/// a button in use swaps, and what is the same as the settings is not kept.
function actionsOf(pad: typeof KEYS, settings: Record<string, string>, why: string | null = null): { asked: string[]; picked: Record<string, string> } {
  const names: Record<string, string> = { West: "Attack 1", East: "Attack 2 and confirm", RT: "Interact" };
  const choices = Object.values(settings).concat(pad.family === "keyboard" ? ["KeyT", "MouseLeft"] : ["LS"]);
  const sign = (input: string) => ({ name: input, svg: "<svg xmlns='http://www.w3.org/2000/svg'/>" });
  const kept = { asked: [] as string[], picked: {} as Record<string, string> };
  const view = () => ({
    player: 1, players: [1], pad, devices: [pad], plays_with: pad, running: false,
    actions: Object.entries(names).map(([place, name]) => {
      const input = kept.picked[place] ?? settings[place];
      return { id: place, name, fixed: false, sign: sign(input), at: [{ place, inputs: [input], signs: [sign(input)], changed: place in kept.picked }] };
    }),
    changed: Object.keys(kept.picked).length > 0,
    choices: choices.map((input) => ({ input, sign: sign(input) })),
    refused: pad.family === "keyboard" ? [["Tab", "Tab opens the portal menu, so it can't be a button in the game."]] : [],
    pictures: { on: why === null, yours: why === null, why },
  });
  const change = (next: Record<string, string>, moved: string[] = []) => {
    const undo = { player: 1, picked: kept.picked };
    kept.picked = Object.fromEntries(Object.entries(next).filter(([place, input]) => settings[place] !== input));
    return { buttons: view(), moved: moved.map((place) => ({ action: place, button: place, inputs: [next[place]] })), undo };
  };
  answer("game_buttons", view);
  answer("set_game_button", ({ place, input }) => {
    kept.asked.push(`${place} ${input}`);
    const now: Record<string, string> = { ...settings, ...kept.picked };
    const other = Object.keys(now).find((each) => each !== place && now[each] === input);
    return change({ ...now, ...(other ? { [other]: now[place] } : {}), [place]: input }, other ? [other] : []);
  });
  answer("reset_game_button", ({ place }) => change(Object.fromEntries(Object.entries(kept.picked).filter(([each]) => each !== place))));
  answer("reset_game_buttons", () => change({}));
  answer("undo_game_buttons", ({ undo }) => ((kept.picked = undo.picked), view()));
  answer("show_game_buttons", ({ on }) => ((why = on ? null : "off"), view()));
  return kept;
}

const LETTERS = { West: "KeyJ", East: "KeyE", RT: "KeyG" };
const press = (code: string) => window.dispatchEvent(new KeyboardEvent("keydown", { code, key: code, bubbles: true, cancelable: true }));

test("A game's buttons say when the game can't show them, and when they don't count", async () => {
  const says = async (why: string) => {
    actionsOf(KEYS, LETTERS, why);
    await openGameButtons({ title_id: "TRAP", title: "Trap Team" });
    await until(() => document.querySelector(".scrim.on .sheet"), "the sheet");
    const sheet = document.querySelector<HTMLElement>(".scrim.on .sheet")!;
    const words = sheet.textContent!;
    buttonSaying("Close", sheet).click();
    await until(() => !document.querySelector(".scrim.on"), "the sheet closing");
    return words;
  };
  check((await says("portal")).includes("This game is set to your own portal"), "the own portal");
  const there = await says("set_there");
  check(there.includes("that one counts") && !there.includes("Yours still work"), there);
});

test("A game's buttons are picked with the keyboard alone: one in use swaps, says so and can be undone", async () => {
  const kept = actionsOf(KEYS, LETTERS);
  await openGameButtons({ title_id: "TRAP", title: "Trap Team" });
  const sheet = document.querySelector<HTMLElement>(".sheet")!;
  const row = (id: string) => sheet.querySelector<HTMLElement>(`[data-key="act:${id}"]`)!;
  const shows = (id: string) => row(id).querySelector("img")?.alt;
  check(row("RT").textContent!.includes("From your controller settings"), row("RT").textContent!);

  row("RT").focus();
  row("RT").click();
  check(row("RT").textContent!.includes("Press a key or click"), "the row waits");
  press("Tab");
  check(sheet.textContent!.includes("Tab opens the portal menu"), "why Tab can't be one");
  press("KeyE");
  await until(() => shows("RT") === "E", "E on it");
  check(shows("East") === "G", `the one it took from: ${shows("East")}`);
  check(row("East").textContent!.includes("Swapped with Interact."), row("East").textContent!);
  check(row("RT").textContent!.includes("Only in this game"), "where it comes from");
  await until(() => document.activeElement === row("RT"), "the keyboard stays on the row");

  buttonSaying("Undo", sheet).click();
  await until(() => shows("RT") === "G" && shows("East") === "E", "both as they were");
  await until(() => document.activeElement === row("East"), "the keyboard is on the action, not at the top");

  // Escape ends the wait and nothing else.
  row("RT").click();
  press("Escape");
  await until(() => !row("RT").textContent!.includes("Press a key"), "the wait ends");
  check(document.contains(sheet) && !sheet.closest<HTMLElement>(".scrim")!.inert, "Escape closed the sheet too");

  row("RT").click();
  press("KeyT");
  await until(() => shows("RT") === "T", "a free key");
  buttonSaying("Use controller settings", sheet).click();
  await until(() => shows("RT") === "G", "one back on the settings");
  check(Object.keys(kept.picked).length === 0, "nothing is left for the game");
  check(!sheet.contains(row("RT").parentElement!.querySelector(`[data-key="back:RT"]`)), "nothing to go back from");

  row("West").click();
  press("KeyT");
  await until(() => shows("West") === "T", "another");
  buttonSaying("Reset buttons", sheet).click();
  await until(() => sheet.textContent!.includes("Every button follows your controller settings."), "all back");
  check(kept.asked.join() === "RT KeyE,RT KeyT,West KeyT", kept.asked.join());

  sheet.querySelector<HTMLElement>("[role=switch]")!.click();
  await until(() => sheet.textContent!.includes("The game shows its own buttons. Yours still work."), "what the game shows now");
});

test("Two actions on one button are said, as when the settings changed after the game's choice", async () => {
  actionsOf(KEYS, { ...LETTERS, West: "KeyG" });
  await openGameButtons({ title_id: "TRAP", title: "Trap Team" });
  const row = document.querySelector<HTMLElement>('.sheet [data-key="act:RT"]')!;
  check(row.textContent!.includes("From your controller settings. Attack 1 has the same button."), row.textContent!);
});

test("A game's buttons are picked with a pad alone in Big Picture, and from a list when it is away", async () => {
  const kept = actionsOf(PAD, { West: "West", East: "East", RT: "RT" });
  const { kit, show } = bigPictureKit();
  let recorded = 0;
  kit.record = async (_title, _text, device) => (recorded++, device === PAD.device ? "East" : null);
  answer("pad_input", () => []);
  const page = show(gameButtonsScreen(kit, { ...OWNED, title_id: "TRAP" }, "home"));
  const row = (id: string) => page.querySelector<HTMLElement>(`[data-key="act:${id}"]`)!;
  await until(() => row("RT"), "the actions");
  row("RT").click();
  await until(() => row("East").textContent!.includes("Swapped with Interact."), "the swap");
  check(recorded === 1 && row("RT").querySelector("img")!.alt === "B", "B on it");
  page.querySelector<HTMLElement>('[data-key="undo:East"]')!.click();
  await until(() => !page.querySelector('[data-key^="undo:"]') && row("RT").querySelector("img")!.alt === "RT", "undone");

  answer("pad_input", () => null);
  kit.pick = async (_title, choices) => choices.find(({ value }) => value === "LS")!.value;
  row("RT").click();
  await until(() => kept.picked.RT === "LS", "one from the list");
  check(recorded === 1, "it waited for a pad that isn't there");
});

test("The controller settings say which games show the buttons chosen there", async () => {
  const game = { ...OWNED, title_id: "TRAP", title: "Trap Team", set_up: true, features: { ...OWNED.features, actions: true } };
  store.setGames([game, { ...OWNED, set_up: true }]);
  actionsOf(PAD, { West: "West", East: "East", RT: "RT" });
  const said = "The buttons you choose here are also the ones you see inside Trap Team.";
  const page = await controllersPage();
  await until(() => page.textContent!.includes(said), "the line");
  answer("game_buttons", () => null);
  const other = await controllersPage();
  await new Promise((resolve) => setTimeout(resolve, 50));
  check(!other.textContent!.includes("The buttons you choose here"), "said of a game that doesn't");
  store.setGames([]);
});

test("A copy that is cut short is told of before it goes in, and can go in all the same", async () => {
  answer("dropped_kind", () => "other");
  answer("begin_import", () => null);
  answer("import_check", () => ({ checked: true, warning: CUT_WARNING }));
  answer("import_game", () => ({ title_id: "one" }));
  answer("list_games", () => []);
  importDropped(["C:\\Games\\one.iso"]);
  await until(() => document.querySelector(".sheet")?.textContent!.includes(CUT), "what is wrong");
  check(document.querySelector(".warn-kicker")!.textContent === "Part of the game is missing", "what it is headed with");
  check(!called.includes("import_game"), "it went in unasked");
  buttonSaying("Import anyway", document.querySelector(".sheet")!).click();
  await until(() => called.includes("import_game"), "the import");
  await until(() => !document.querySelector(".scrim.on"), "the sheet closing");
});

test("A cut copy in an archive is told of once it is out, though the game was warned about before", async () => {
  const about = { ...CUT_WARNING, files: "", rating: "It doesn't start yet." };
  answer("dropped_kind", () => "archive");
  answer("get_games_folder", () => "D:\\Games");
  answer("import_room", () => null);
  answer("begin_import", () => null);
  answer("import_check", () => ({ checked: true, warning: about }));
  answer("import_archive", () => ({ title_id: "one" }));
  answer("game_warning", () => ({ ...about, files: CUT }));
  answer("list_games", () => []);
  importDropped(["C:\\Games\\one.zip"]);
  await until(() => document.querySelector(".sheet")?.textContent!.includes(about.rating), "the first warning");
  buttonSaying("Import anyway", document.querySelector(".sheet")!).click();
  await until(() => document.querySelector(".sheet")?.textContent!.includes(CUT), "what is wrong with the copy");
  document.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true }));
  await until(() => !document.querySelector(".scrim.on"), "the sheet closing");
});

test("A game's page says its copy is cut short, and reads its files with progress and Stop", async () => {
  let end = (_: unknown) => {};
  answer("files_missing", () => CUT);
  answer("check_files", () => new Promise((resolve, reject) => (end = (how) => (typeof how === "number" ? resolve(how) : reject(how)))));
  answer("stop_checking_files", () => end("cancelled"));
  const page = onScreen(renderGamePage());
  store.setGames([{ ...OWNED, set_up: true, available: true, size_bytes: 1000, played_seconds: 0 } as Game]);
  store.setSelected(OWNED.title_id);
  const missing = () => page.querySelector<HTMLElement>("#detail-files-missing")!;
  await until(() => missing().textContent === CUT && missing().offsetHeight > 0, "what is wrong with the copy");
  const row = page.querySelector<HTMLButtonElement>("#detail-files")!;
  row.click();
  await until(() => called.includes("check_files") && row.textContent!.includes("Stop"), "the reading");
  send("files-checked", { title_id: "another", done: 999, of: 1000 });
  send("files-checked", { title_id: OWNED.title_id, done: 415, of: 1000 });
  await until(() => row.textContent!.includes("41%"), "how far it is");
  // A page left and opened again shows the same reading.
  store.setSelected(null);
  store.setSelected(OWNED.title_id);
  check(page.querySelector("#detail-files")!.textContent!.includes("41%"), "the page forgot it");
  row.click();
  await until(() => called.includes("stop_checking_files") && !row.textContent!.includes("Stop"), "the stop");
  row.click();
  await until(() => row.textContent!.includes("Stop"), "the second reading");
  end("Windows couldn't read all of a.bin.");
  await until(() => row.textContent!.includes("Windows couldn't read all of a.bin."), "what went wrong");
  row.click();
  await until(() => row.textContent!.includes("Stop"), "the third reading");
  end(5_000_000_000);
  await until(() => row.textContent!.includes("the drive gave no errors"), "that it was read");
  store.setSelected(null);
  store.setGames([]);
});

test("Big Picture says a copy is cut short, and reads the files with Stop", async () => {
  let end = (_: unknown) => {};
  answer("pads_connected", () => [PAD]);
  answer("portal_button", () => "Guide");
  answer("get_settings", () => ({}));
  answer("game_modes", () => ({ offered: false, on: null, paused: null }));
  answer("files_missing", () => CUT);
  answer("check_files", () => new Promise((_, reject) => (end = reject)));
  answer("stop_checking_files", () => end("cancelled"));
  const page = onScreen(renderBigPicture());
  store.setGames([{ ...OWNED, title_id: "BLES00077", set_up: true, available: true, size_bytes: 1000, played_seconds: 0 } as Game]);
  store.setBigPicture({ on: true, suspended: false });
  const button = () => page.querySelector<HTMLButtonElement>('[data-key="game:files"]')!;
  await until(() => page.querySelector('[data-game="BLES00077"]'), "Home");
  page.querySelector<HTMLElement>('[data-game="BLES00077"]')!.click();
  await until(button, "the game's page");
  await until(() => page.querySelector(".bp-page-notes")!.textContent!.startsWith(CUT), "what is wrong with the copy");
  button().click();
  await until(() => button().textContent === "Stop checking files", "the reading");
  send("files-checked", { title_id: "BLES00077", done: 1000, of: 1000 });
  await until(() => page.querySelector(".bp-page-notes")!.textContent!.includes("99%"), "how far it is");
  button().click();
  await until(() => button().textContent === "Check the game's files", "the stop");
  store.setBigPicture({ on: false, suspended: false });
  store.setGames([]);
});

test("Big Picture never says a game has no saves when they couldn't be read", async () => {
  answer("get_settings", () => ({ copy_saves_after_play: true }));
  answer("game_saves", () => {
    throw UNREAD;
  });
  const { kit, show } = bigPictureKit();
  const page = show(savesScreen(kit, OWNED, "home"));
  await until(() => page.textContent!.includes(UNREAD), "the reason");
  check(!/hasn't saved anything|0 copies/.test(page.textContent!), "it says there are none");
  answer("game_saves", () => [true, [{ made: 1_700_000_000, bytes: 8, saves: 1, automatic: false, replaced: false }], null]);
  page.querySelector<HTMLElement>('[data-key="save:again"]')!.click();
  check(page.textContent!.includes("Reading…") && !page.textContent!.includes(UNREAD), "the press shows");
  await until(() => page.textContent!.includes("1 copy kept"), "the copies once they can be read");
});

test("Saved games never says there are none when they couldn't be read", async () => {
  answer("get_settings", () => ({ copy_saves_after_play: true }));
  answer("game_saves", () => {
    throw UNREAD;
  });
  await openSaves(OWNED, () => {});
  const sheet = document.querySelector(".sheet")!;
  check(sheet.textContent!.includes(UNREAD) && !sheet.textContent!.includes("hasn't saved anything"), sheet.textContent!);
  check(buttonSaying("Back up now", sheet).disabled, "there is nothing known to back up");
  answer("game_saves", () => [true, [], null]);
  buttonSaying("Try again", sheet).click();
  await until(() => !buttonSaying("Back up now", sheet).disabled, "the saves once they can be read");
});

test("An archive says what the folder is for before Windows asks for one", async () => {
  let picks: (string | null)[] = [];
  answer("plugin:dialog|open", () => picks.shift() ?? null);
  answer("dropped_kind", () => "archive");
  answer("get_games_folder", () => null);
  answer("set_games_folder", () => null);
  answer("begin_import", () => null);
  answer("import_check", () => ({ checked: true, warning: null }));
  answer("import_archive", () => ({ title_id: "BLES00001" }));
  answer("list_games", () => []);
  openImportSheet();
  const asked = () => until(() => document.querySelector("#folder-yes"), "what the folder is for");
  picks = ["C:\\Games\\one.7z", null];
  buttonSaying("Choose a file").click();
  await asked();
  check(picks.length === 1, "the second window opened by itself");
  buttonSaying("Choose a folder for your games").click();
  await until(() => document.querySelector("#import-note")?.textContent?.startsWith("Nothing was imported."), "why nothing came in");

  picks = ["C:\\Games\\one.7z", "D:\\Games"];
  buttonSaying("Choose a file").click();
  await asked();
  buttonSaying("Choose a folder for your games").click();
  await until(() => called.includes("import_archive"), "the import");
  await until(() => !document.querySelector(".scrim.on"), "the sheet closing");

  importDropped(["C:\\Games\\one.7z"]);
  await asked();
  buttonSaying("Cancel", document.querySelector("#folder-yes")!.parentElement!).click();
  await until(() => !document.querySelector(".scrim.on"), "the sheet closing on Cancel");
  check(!importing(), "it still counts as importing");
});

test("The controller step has one place when only 3DS games are played", async () => {
  answer("controller_view", () => ({ connected: [], unread: 0, switch_2: false, lone_joy_con: null }));
  answer("pads_to_press", () => []);
  answer("steam_running", () => false);
  const names = (...consoles: Console[]) => {
    store.setEmulators(consoles.map((console) => ({ console, version: "1", chosen: false, official: true })) as never);
    openPadStep(() => {});
    const sheet = document.querySelector<HTMLElement>(".scrim.on .sheet, .scrim:last-child .sheet")!;
    const said = [...sheet.querySelectorAll(".player-tab-name")].map((name) => name.textContent).join(", ");
    const line = sheet.querySelector(".sheet-p")!.textContent!;
    buttonSaying("Done", sheet).click();
    sheet.parentElement!.remove();
    return { said, line };
  };
  const one = names("n3ds");
  check(one.said === "Player 1" && !one.line.includes("player 2"), `${one.said}: ${one.line}`);
  const two = names("n3ds", "wii");
  check(two.said === "Player 1, Player 2" && two.line.includes("player 2"), `${two.said}: ${two.line}`);
});

test("The controller step says at once which Joy-Con is missing, unless an Xbox pad stands in", async () => {
  let connected: unknown[] = [];
  answer("controller_view", () => ({ connected, unread: 0, switch_2: false, lone_joy_con: "left" }));
  answer("pads_to_press", () => []);
  answer("steam_running", () => false);
  store.setEmulators([]);
  const step = padStep(new Set(), () => {});
  document.body.append(step);
  const help = step.querySelector(".pad-help")!;
  await until(() => help.textContent!.includes("Only your left Joy-Con is connected."), "what is missing");
  step.remove();

  connected = [{ device: "XInput Pad #1", name: "Controller 1", handler: "XInput", family: "xbox" }];
  const beside = await controllerView("");
  check(cantPlayAlone(beside) === "", cantPlayAlone(beside));
});

test("The faster Cemu is offered only where there is one, with a way back", async () => {
  const FASTER = "Switch to the faster Cemu";
  const BACK = "Switch to Omoio's usual Cemu";
  const asked: unknown[] = [];
  let cemu = {};
  answer("emulator_versions", () => [{ console: "wiiu", version: "2.6-4", chosen: false, official: false, faster: null, earlier: null, ...cemu }]);
  answer("old_emulators", () => []);
  answer("cemu_keys", () => 0);
  answer("get_settings", () => ({ auto_update_emulators: true }));
  answer("install_cemu", ({ build }) => (asked.push(build), "2.6-6"));
  const page = async (now: object) => {
    cemu = now;
    const content = onScreen((await renderEmulators()).content);
    const buttons = [...content.querySelectorAll("button")].map((each) => each.textContent!.trim());
    return { content, buttons, text: content.textContent! };
  };
  const press = async (content: HTMLElement, label: string) => {
    const before = asked.length;
    buttonSaying(label, content).click();
    await until(() => asked.length > before, label);
    await until(() => !buttonSaying(label, content).disabled, "the install ending");
  };

  const hidden = await page({});
  check(!hidden.text.toLowerCase().includes("faster"), "one that isn't out is spoken of");
  check(hidden.buttons.includes("Switch to the official Cemu") && hidden.buttons.includes("Reinstall"), hidden.buttons.join(", "));

  const offered = await page({ faster: false });
  check(offered.text.includes("Faster Cemu, still being tested"), offered.text);
  check(offered.text.includes("controllers may not work") && offered.text.includes("You can switch back here"), offered.text);
  await press(offered.content, FASTER);
  await press(offered.content, "Switch to the official Cemu");

  const using = await page({ version: "2.6-6", faster: true });
  check(using.text.includes("Using the faster Cemu"), using.text);
  check(!using.buttons.includes(FASTER) && !using.buttons.includes("Switch to the official Cemu"), using.buttons.join(", "));
  await press(using.content, BACK);

  const official = await page({ version: "2.6", official: true, chosen: true, faster: false });
  check(official.buttons.includes(FASTER), "from the official one too");
  await press(official.content, "Switch to Omoio's Cemu");
  check(asked.join() === "faster,official,omoio,omoio", asked.join());

  // Once the faster one is what everyone gets, the one before it is offered.
  asked.length = 0;
  const EARLIER = "Switch to the earlier Cemu";
  check(![hidden, offered, using, official].some((each) => each.buttons.includes(EARLIER)), "offered before there is one");
  const usual = await page({ version: "2.6-7", earlier: false });
  check(!usual.text.toLowerCase().includes("faster") && usual.text.includes("Some controllers may work better in it"), usual.text);
  check(usual.buttons.includes("Switch to the official Cemu"), usual.buttons.join(", "));
  await press(usual.content, EARLIER);
  const back = await page({ version: "2.6-4", chosen: true, earlier: true });
  check(back.text.includes("Using the earlier Cemu") && !back.buttons.includes(EARLIER), back.text);
  await press(back.content, "Switch to the official Cemu");
  await press(back.content, BACK);
  check(asked.join() === "earlier,official,omoio", asked.join());
});

test("Set-up can be answered with the games to play", async () => {
  store.setGames([]);
  answer("needs_setup", () => true);
  answer("emulator_versions", () => []);
  answer("toy_versions", () => [
    { name: "Skylanders Giants", console: "ps3", console_name: "PS3", why: "It is tested." },
    { name: "Skylanders Trap Team", console: "wiiu", console_name: "Wii U", why: "It is tested." },
  ]);
  answer("finish_setup", () => null);
  void openSetupIfNeeded();
  const says = (heading: string) => until(() => document.querySelector(".setup-h")?.textContent === heading, heading);
  const boxes = () => [...document.querySelectorAll<HTMLInputElement>(".pick input")];

  await says("What do you want to play?");
  boxes()[2].click();
  buttonSaying("Choose by game").click();
  await says("Which games do you want to play?");
  check(buttonSaying("Continue").disabled, "it goes on without a game");
  buttonSaying("Back").click();
  check(boxes()[2].checked, "the console chosen before is still chosen");

  buttonSaying("Choose by game").click();
  const line = document.querySelector(".setup-body .sheet-p")!.textContent!;
  check(line.includes("Sony's firmware"), "it says that PS3 games need firmware");
  check(line.endsWith("You also chose: Wii and GameCube games."), "a console ticked before isn't dropped without a word");
  boxes()[0].click();
  boxes()[1].click();
  buttonSaying("Back").click();
  const also = document.querySelector(".setup-body .sheet-p")!.textContent!;
  check(also.endsWith("You also chose: Skylanders Giants (PS3), Skylanders Trap Team (Wii U)."), also);
  boxes()[2].click();
  check(!buttonSaying("Continue").disabled, "the games ticked are enough to go on");
  boxes()[2].click();
  buttonSaying("Choose by game").click();
  check(boxes()[0].checked && boxes()[1].checked && !buttonSaying("Continue").disabled, "the ticked games are still ticked");
  boxes()[0].click();
  // From the page before, with the games still ticked.
  buttonSaying("Back").click();
  buttonSaying("Continue").click();
  await says("Getting the emulators");
  const sheet = document.querySelector(".setup")!.textContent!;
  check(sheet.includes("For Wii U games") && sheet.includes("For Wii and GameCube games") && !sheet.includes("For PS3 games"), "it gets what was left ticked");
  check(!sheet.includes("PS3 firmware"), "it asks for firmware nobody needs");

  await until(() => document.querySelector(".setup-foot button")?.textContent === "Continue", "the download ending");
  buttonSaying("Continue").click();
  await says("Press a button on your controller");
  buttonSaying("Skip for now").click();
  await says("Your first game");
  // Dropped on the window, it comes in without the button here.
  store.setGames([OWNED]);
  await until(() => !document.querySelector(".setup-h"), "set-up closing");
});

/// Set-up as far as Bring over, with RPCS3 installed.
async function setUpToBringOver(old: object[]): Promise<{ card: any; row: (id: number, name: string, bytes: number) => any; sheet: () => HTMLElement }> {
  store.setGames([]);
  answer("needs_setup", () => true);
  answer("emulator_versions", () => [{ console: "ps3", version: "0.0.40", chosen: false, official: true }]);
  answer("toy_versions", () => []);
  answer("get_firmware_version", () => null);
  answer("get_account", () => ({ username: "User", region: "eu-en" }));
  answer("list_regions", () => [{ id: "eu-en", name: "Europe", language: "English" }]);
  answer("set_username", ({ name }) => name);
  answer("set_region", () => null);
  answer("old_emulators", () => old);
  const nothing = { keys: [], games: [], saves: [], trophies: [], both_trophies: [], figures: [], time: [], packs: [], users: [], user: null };
  const row = (id: number, name: string, bytes: number) => ({ id, key: String(id), name, place: null, bytes, changed: 0, ours: null, unlocked: null, seconds: 0, before: false, unsure: false });
  const card = { ...RPCS3, installed: true, portal: true, knows_figures: false, no_figures: false, refused: [], left: [], stays: [], problems: [], ...nothing };
  answer("list_games", () => []);
  answer("finish_setup", () => null);
  void openSetupIfNeeded();
  const says = (heading: string) => until(() => document.querySelector(".setup-h")?.textContent === heading, heading);
  const steps = () => [...document.querySelectorAll(".setup-steps li > span:nth-child(2)")].map((step) => step.textContent).join(", ");

  await says("What do you want to play?");
  check(steps() === "What you play, Emulators, PS3 firmware, Name and region, Controller, Bring over, First game", steps());
  buttonSaying("Continue").click();
  await says("PS3 firmware");
  buttonSaying("Skip for now").click();
  await says("Name and region");
  buttonSaying("Continue").click();
  await says("Press a button on your controller");
  buttonSaying("Skip for now").click();
  await says("Bring over what you have");
  check(document.querySelector(".setup-body .sheet-p")!.textContent!.includes("later in Settings, under Emulators"), "it says where to find it later");
  return { card, row, sheet: () => [...document.querySelectorAll<HTMLElement>(".scrim.on .sheet.wide")].pop()! };
}

const RPCS3 = { copy: 0, name: "RPCS3", console: "ps3", folder: "D:\\rpcs3" };
const BROUGHT = { open: null, keys: 0, games: 0, saves: 0, kept: 0, trophies: 0, figures: 0, time: 0, packs: 0, ps3_saves: false, failed: [], stopped: false, why: null, inside: [] };

test("Set-up asks once for each thing and leaves out the first game when games came over", async () => {
  const { card, row, sheet } = await setUpToBringOver([RPCS3]);
  let saves = [row(1, "A Game", 5), row(2, "Another", 5)];
  let games = [row(0, "A Game", 5)];
  answer("look_over", () => ({ open: null, cards: [{ ...card, games, saves }], drive: "C:", free: 2 ** 40 }));
  answer("bring_over", () => ({ ...BROUGHT, games: 1, saves: 1, ps3_saves: true, stopped: true }));
  answer("list_games", () => [OWNED]);
  buttonSaying("Bring over").click();
  await until(() => sheet()?.textContent!.includes("2 games' saves"), "the list");
  buttonSaying("Bring over", sheet()).click();
  await until(() => sheet().textContent!.includes("Press Look again for the rest."), "the summary");
  check(sheet().textContent!.includes("See Settings, under Game updates."), "it says where the updates are");
  // The rest is still within reach.
  [saves, games] = [[saves[1]], []];
  answer("bring_over", () => ({ ...BROUGHT, saves: 1 }));
  buttonSaying("Look again", sheet()).click();
  await until(() => sheet().textContent!.includes("1 game's saves") && sheet().textContent!.includes("Nothing in your old emulators is changed."), "the list again");
  buttonSaying("Bring over", sheet()).click();
  await until(() => sheet().textContent!.includes("1 game's saves copied."), "the second summary");
  check(![...sheet().querySelectorAll("button")].some((each) => each.textContent === "Look again"), "nothing is left to look for");
  check(!sheet().textContent!.includes("Sony's firmware"), "the firmware skipped a moment ago is asked for again");
  buttonSaying("Done", sheet()).click();
  await until(() => !document.querySelector(".setup-h"), "set-up closing without asking for a first game");
});

test("Set-up remembers the old emulator chosen, and goes on when it has nothing new", async () => {
  const { card, row, sheet } = await setUpToBringOver([]);
  const line = () => document.querySelector(".setup-body .sheet-p")!.textContent!;
  check(line().startsWith("If you played with RPCS3 before") && line().includes("If not, skip this."), line());
  check(buttonSaying("Skip for now").classList.contains("solid"), "skipping stands out for a new player");
  answer("plugin:dialog|open", () => "D:\\rpcs3");
  answer("choose_old_emulator", () => RPCS3);
  let saves = [row(0, "A Game", 5)];
  answer("look_over", () => ({ open: null, cards: [{ ...card, saves }], drive: "C:", free: 2 ** 40 }));
  buttonSaying("Choose RPCS3's folder").click();
  await until(() => sheet()?.textContent!.includes("1 game's saves"), "the list");
  buttonSaying("Close", sheet()).click();
  await until(() => line().startsWith("Omoio found RPCS3"), "the step with what was chosen");

  saves = [];
  buttonSaying("Bring over").click();
  await until(() => sheet()?.textContent!.includes("Nothing new to bring over."), "that there is nothing new");
  buttonSaying("Close", sheet()).click();
  await until(() => document.querySelector(".setup-h")?.textContent === "Your first game", "the next step");
  buttonSaying("Skip for now").click();
  await until(() => !document.querySelector(".setup-h"), "set-up closing");
});

/// The portal menu over a game, open. Its page is loaded with the first of
/// these, since it draws in a place of its own, and opens by itself then.
async function portalMenu(game: string, console: string, check: string, saved: Partial<Figure>[], offers: Partial<Offer>[], on = ["", ""], own = false, plain = false): Promise<HTMLElement> {
  answer("get_settings", () => ({ own_figures_only: own, hide_special_editions: plain }));
  answer("portal_menu_family", () => "keyboard");
  answer("pads_held", () => []);
  answer("portal_menu_note", () => null);
  answer("portal_game", () => game);
  answer("playing_game", () => ({ console }));
  answer("portal_made_figures", () => ({ check, pack: "" }));
  answer("portal_figures", () => on);
  answer("figures", () => saved);
  answer("figure_characters", () => offers);
  const openings = () => called.filter((each) => each === "modes_opening").length;
  const before = openings();
  let root = document.getElementById("portal");
  if (!root) {
    root = document.createElement("div");
    root.id = "portal";
    document.body.append(root);
    await import("../src/portal");
  } else {
    send("portal-menu", { open: false, family: "keyboard" });
    send("portal-menu", { open: true, family: "keyboard" });
  }
  await until(() => openings() > before, "the menu");
  return root;
}

const tabsOf = (menu: HTMLElement) => [...menu.querySelectorAll(".portal-tab")].map((tab) => tab.textContent);

test("Imaginators on the PS3 keeps a saved crystal under Saved and says why the game turns it away", async () => {
  const crystal = { name: "My knight", path: "C:/My knight.sky", id: 681, variant: 0x5003, kind: "crystal", element: "fire", brought: false } as const;
  const menu = await portalMenu("imaginators", "ps3", "never", [crystal], []);
  check(tabsOf(menu).join() === "Saved,Game modes", tabsOf(menu).join());
  answer("portal_load", () => ["My knight", ""]);
  menu.querySelector<HTMLButtonElement>(".portal-item")!.click();
  await until(() => document.querySelector(".portal-notice")!.textContent!.includes("don't work in the PS3 version"), "the reason");
});

/// What the emulator makes, for every test after this: the page keeps the
/// first list it gets.
const MADE: Partial<Offer>[] = [
  { name: "Fiesta", game: "superchargers", id: 3400, variant: 0x4100, kind: "character", element: "undead", class: "supercharger" },
  { name: "Tempest Timer", game: "trapteam", id: 212, variant: 0x300e, kind: "trap", element: "air" },
  { name: "Wet Walter", game: "trapteam", id: 211, variant: 0x3002, kind: "trap", element: "water" },
  { name: "Tidal Tiki", game: "trapteam", id: 211, variant: 0x3001, kind: "trap", element: "water" },
  { name: "Land Trophy", game: "superchargers", id: 3501, variant: 0x4000, kind: "trophy", terrain: "land", unlocks: { villains: ["Someone"], tracks: ["Somewhere"] } },
  { name: "Blast Zone (Bottom)", game: "swapforce", id: 1004, variant: 0x2000, kind: "character", element: "fire", half: "bottom" },
  { name: "Blast Zone (Top)", game: "swapforce", id: 2004, variant: 0x2000, kind: "character", element: "fire", half: "top" },
  { name: "Wash Buckler (Top)", game: "swapforce", id: 2015, variant: 0x2000, kind: "character", element: "water", half: "top" },
  { name: "Wash Buckler (Bottom)", game: "swapforce", id: 1015, variant: 0x2000, kind: "character", element: "water", half: "bottom" },
  { name: "Snap Shot", game: "trapteam", id: 455, variant: 0x3000, kind: "character", element: "water" },
  { name: "Wildfire", game: "trapteam", id: 460, variant: 0x3000, kind: "character", element: "fire" },
  { name: "Legendary Jawbreaker", game: "trapteam", id: 462, variant: 0x3402, kind: "character", element: "tech", edition: "legendary" },
];

test("SuperChargers Racing says what its pieces do there, and offers no game modes", async () => {
  const menu = await portalMenu("superchargers", "wii", "none", [], MADE);
  check(!tabsOf(menu).includes("Game modes"), tabsOf(menu).join());
  const under = (tab: string) => {
    [...menu.querySelectorAll<HTMLButtonElement>(".portal-tab")].find((each) => each.textContent === tab)!.click();
    return menu.querySelector(".portal-picked")!.textContent!;
  };
  check(under("Traps").includes("Gives your vehicle a boost"), under("Traps"));
  check(under("Trophies").includes("Opens a new tour with two more tracks") && !under("Trophies").includes("Someone"), under("Trophies"));
  menu.querySelector<HTMLButtonElement>(".portal-search-open")!.click();
  const field = menu.querySelector<HTMLInputElement>(".portal-search-field")!;
  field.value = "tempest";
  field.dispatchEvent(new Event("input"));
  check(menu.querySelector(".portal-item")?.textContent?.includes("Tempest Timer") === true, "a trap is found by its name");
});

test("The portal menu opens without being drawn twice, and shows a figure made meanwhile", async () => {
  const bash = { name: "Bash", path: "C:/Bash.sky", id: 4, variant: 0, kind: "character", element: "earth", brought: false } as const;
  const tileOf = (menu: HTMLElement) => menu.querySelector(".portal-item");
  await portalMenu("giants", "wii", "none", [bash], MADE);
  // Once it has the figures it waits for the portal.
  let read = (_: string[]) => {};
  const open = async (after: Partial<Figure>[]) => {
    const menu = document.getElementById("portal")!;
    const asked = () => called.filter((each) => each === "figures").length;
    const before = asked();
    answer("portal_figures", () => new Promise((resolve) => (read = resolve)));
    send("portal-menu", { open: false, family: "keyboard" });
    send("portal-menu", { open: true, family: "keyboard" });
    await until(() => asked() > before, "the figures");
    await new Promise((resolve) => setTimeout(resolve, 20));
    const first = tileOf(menu);
    answer("figures", () => after);
    read(["", ""]);
    await until(() => asked() > before + 1, "the figures again");
    await new Promise((resolve) => setTimeout(resolve, 20));
    return tileOf(menu) === first;
  };
  check(await open([bash]), "the same menu drawn twice");
  check(!(await open([bash, { ...bash, name: "Zap", path: "C:/Zap.sky", id: 5 }])), "a figure made meanwhile isn't there");
  const menu = document.getElementById("portal")!;
  [...menu.querySelectorAll<HTMLButtonElement>(".portal-tab")].find((tab) => tab.textContent === "Saved")!.click();
  check([...menu.querySelectorAll(".portal-item")].some((tile) => tile.textContent!.includes("Zap")), "it has no tile");
});

test("With only the game's own figures, those from earlier games are in a tab of their own", async () => {
  const older = { ...saved("My Spyro", 16), variant: 0, game: "spyro" as const };
  const loved = { ...saved("My Bash", 4), variant: 0, game: "spyro" as const, favourite: true };
  const figures: Partial<Figure>[] = [older, loved, { ...saved("My Fiesta", 3400), game: "superchargers" }, { ...saved("Mystery", 0), id: null, variant: null, game: null }];
  const open = (menu: HTMLElement, name: string) => [...menu.querySelectorAll<HTMLButtonElement>(".portal-tab")].find((each) => each.textContent === name)!.click();
  const tiles = (menu: HTMLElement) => [...menu.querySelectorAll(".portal-name")].map((name) => name.textContent).join();
  const EARLIER = "From earlier games";

  let menu = await portalMenu("superchargers", "ps3", "none", figures, MADE);
  check(!tabsOf(menu).includes(EARLIER) && tabsOf(menu).includes("Traps"), tabsOf(menu).join());
  open(menu, "Saved");
  check(tiles(menu) === "My Bash,My Spyro,My Fiesta,Mystery", tiles(menu));

  menu = await portalMenu("superchargers", "ps3", "none", figures, MADE, ["", ""], true);
  check(tabsOf(menu).join() === `Saved,Favourites,Undead,Trophies,${EARLIER},Game modes`, tabsOf(menu).join());
  check(tiles(menu) === "My Fiesta,Mystery", tiles(menu));
  open(menu, "Favourites");
  check(tiles(menu) === "My Bash", `a favourite from an earlier game is there too: ${tiles(menu)}`);
  open(menu, EARLIER);
  check(tiles(menu) === "My Bash,My Spyro,Wildfire,Snap Shot,Legendary Jawbreaker,Tempest Timer,Tidal Tiki,Wet Walter,Blast Zone,Wash Buckler", tiles(menu));
  const heads = [...menu.querySelectorAll(".portal-grid .portal-shelf-head b")].map((head) => head.textContent).join();
  check(heads === "Saved,Trap Team,SWAP Force", heads);

  // Down goes to the next heading's row, and a figure made there stays
  // picked among the saved ones.
  const on = workingPortal(["", ""]);
  const key = (name: string) => document.dispatchEvent(new KeyboardEvent("keydown", { key: name, bubbles: true, cancelable: true }));
  const picked = () => menu.querySelector(".portal-item.sel .portal-name")?.textContent;
  key("ArrowDown");
  check(picked() === "Wildfire", `${picked()} is picked`);
  answer("portal_create", () => {
    figures.unshift({ ...saved("Wildfire", 460), variant: 0x3000, game: "trapteam" });
    on[0] = "Wildfire";
    return { names: [...on], path: "C:/Wildfire.sky" };
  });
  menu.querySelector<HTMLButtonElement>(".portal-item.sel")!.click();
  await until(() => tiles(menu) === "My Bash,Wildfire,My Spyro,Snap Shot,Legendary Jawbreaker,Tempest Timer,Tidal Tiki,Wet Walter,Blast Zone,Wash Buckler", "it among the saved ones");
  check(picked() === "Wildfire", `${picked()} is picked after`);
  menu.querySelector<HTMLButtonElement>(".portal-search-open")!.click();
  const field = menu.querySelector<HTMLInputElement>(".portal-search-field")!;
  field.value = "wash";
  field.dispatchEvent(new Event("input"));
  check(tiles(menu) === "Wash Buckler", "the search finds an earlier game's");

  menu = await portalMenu("spyro", "wii", "none", [older], MADE, ["", ""], true);
  check(!tabsOf(menu).includes(EARLIER), "the first game has none before it");
  check(!tabsOf(menu).includes("Favourites"), "no tab for favourites before there is one");
});

test("A whole swapper is one favourite, and goes on in one press", async () => {
  const figures = [saved("Blast Zone (Top)", 2004), saved("Blast Zone (Bottom)", 1004), saved("Wash Buckler (Top)", 2015), saved("Spyro", 16)];
  answer("favourite_figure", ({ path, on }: { path: string; on: boolean }) => {
    figures.find((figure) => figure.path === path)!.favourite = on;
  });
  const menu = await portalMenu("swapforce", "wiiu", "none", figures, MADE);
  const on = workingPortal(["", "", "", ""]);
  answer("portal_load", () => {
    throw "The halves went on one by one.";
  });
  const key = (name: string) => document.dispatchEvent(new KeyboardEvent("keydown", { key: name, bubbles: true, cancelable: true }));
  const open = (name: string) => [...menu.querySelectorAll<HTMLButtonElement>(".portal-tab")].find((each) => each.textContent === name)!.click();
  const tiles = () => [...menu.querySelectorAll(".portal-name")].map((name) => name.textContent).join();
  open("Swappers");
  check(menu.querySelector(".portal-item.sel .portal-name")?.textContent === "Blast Zone", "the first swapper is picked");
  key("f");
  await until(() => tabsOf(menu).includes("Favourites"), "the tab");
  check(figures.map((figure) => Boolean(figure.favourite)).join() === "true,true,false,false", "both halves are starred and no other");
  check(notice().includes("Blast Zone is first"), notice());
  check(menu.querySelectorAll(".portal-item .portal-star").length === 1, "a star on the swapper's own tile");
  open("Favourites");
  check(tiles() === "Blast Zone", `one tile: ${tiles()}`);
  menu.querySelector<HTMLButtonElement>(".portal-item")!.click();
  await until(() => on.includes("Blast Zone (Top)") && on.includes("Blast Zone (Bottom)"), "both halves on the portal");
  figures[1].favourite = false;
  send("portal-menu", { open: false, family: "keyboard" });
  const half = await portalMenu("swapforce", "wiiu", "none", figures, MADE);
  open("Favourites");
  check([...half.querySelectorAll(".portal-name")].map((name) => name.textContent).join() === "Blast Zone (Top)", "a half alone is itself");
});

test("A new swapper's halves are made before either goes on beside another", async () => {
  const there = ["Blast Zone (Top)", "Blast Zone (Bottom)", "", ""];
  for (const windows of [false, true]) {
    const figures = [saved("Blast Zone (Top)", 2004), saved("Blast Zone (Bottom)", 1004)];
    const menu = await portalMenu("swapforce", "ps3", "none", figures, MADE, there);
    const on = workingPortal([...there]);
    const steps: string[] = [];
    const make = ({ character }: { character: { name: string; id: number } }) => {
      figures.push(saved(character.name, character.id));
      return `C:/${character.name}.sky`;
    };
    answer("portal_make", (asked) => {
      steps.push(`make ${asked.slot}`);
      return windows ? null : { path: make(asked), names: [...on] };
    });
    answer("portal_create", (asked) => {
      steps.push(`create ${asked.slot}`);
      on[asked.slot] = asked.character.name;
      return { path: make(asked), names: [...on] };
    });
    const load = ({ halves }: { halves: [number, string][] }) => {
      steps.push("both");
      for (const [slot, figure] of halves) on[slot] = figure.replace(/^.*\/|\.sky$/g, "");
      return [...on];
    };
    answer("portal_load_halves", load);
    [...menu.querySelectorAll<HTMLButtonElement>(".portal-tab")].find((each) => each.textContent === "Swappers")!.click();
    const press = () => [...menu.querySelectorAll<HTMLButtonElement>(".portal-item")].find((each) => each.textContent!.includes("Wash Buckler"))!.click();
    press();
    await until(() => notice().includes("Now pick the bottom"), "the top picked");
    press();
    await until(() => notice().includes("Wash Buckler is on the portal"), "the second swapper on the portal");
    check(on.join() === "Blast Zone (Top),Blast Zone (Bottom),Wash Buckler (Top),Wash Buckler (Bottom)", on.join());
    check(steps.join() === (windows ? "make 2,make 2,create 2,create 3" : "make 2,make 2,both"), steps.join());
  }
});

test("Hidden special editions are only where the player saved them", async () => {
  const mine = [{ ...saved("My Jawbreaker", 462), variant: 0x3402, game: "trapteam" as const }];
  const tiles = (menu: HTMLElement) => [...menu.querySelectorAll(".portal-name")].map((name) => name.textContent).join();
  const search = (menu: HTMLElement) => {
    menu.querySelector<HTMLButtonElement>(".portal-search-open")!.click();
    const field = menu.querySelector<HTMLInputElement>(".portal-search-field")!;
    field.value = "jawbreaker";
    field.dispatchEvent(new Event("input"));
    return tiles(menu);
  };

  let menu = await portalMenu("trapteam", "wiiu", "none", [], MADE);
  check(tabsOf(menu).includes("Special editions") && tabsOf(menu).includes("Tech"), tabsOf(menu).join());
  check(search(menu) === "Legendary Jawbreaker", tiles(menu));

  menu = await portalMenu("trapteam", "wiiu", "none", [], MADE, ["", ""], false, true);
  check(!tabsOf(menu).includes("Special editions") && !tabsOf(menu).includes("Tech") && tabsOf(menu).includes("Fire"), tabsOf(menu).join());
  check(search(menu) === "", `none is found: ${tiles(menu)}`);

  menu = await portalMenu("trapteam", "wiiu", "none", mine, MADE, ["", ""], false, true);
  [...menu.querySelectorAll<HTMLButtonElement>(".portal-tab")].find((each) => each.textContent === "Saved")!.click();
  check(tiles(menu) === "My Jawbreaker", `the saved one stays: ${tiles(menu)}`);
  check(search(menu) === "My Jawbreaker", `and is found: ${tiles(menu)}`);
});

/// A portal that takes figures and gives them up, named by their files.
function workingPortal(on: string[]): string[] {
  answer("portal_figures", () => [...on]);
  answer("portal_load", ({ slot, figure }) => {
    on[slot] = figure.replace(/^.*\/|\.sky$/g, "");
    return [...on];
  });
  answer("portal_load_halves", ({ halves }: { halves: [number, string][] }) => {
    for (const [slot, figure] of halves) on[slot] = figure.replace(/^.*\/|\.sky$/g, "");
    return [...on];
  });
  answer("portal_clear", ({ slot }) => {
    on[slot] = "";
    return [...on];
  });
  return on;
}

const saved = (name: string, id: number): Partial<Figure> => ({ name, path: `C:/${name}.sky`, id, variant: 0x2000, kind: "character", element: "fire", brought: false });
const notice = () => document.querySelector(".portal-notice")!.textContent!;

/// Presses a figure under Saved.
async function pressSaved(menu: HTMLElement, name: string): Promise<void> {
  [...menu.querySelectorAll<HTMLButtonElement>(".portal-tab")].find((each) => each.textContent === "Saved")!.click();
  const tile = () => [...menu.querySelectorAll<HTMLButtonElement>(".portal-item")].find((each) => each.textContent!.includes(name));
  await until(() => Boolean(tile()), `${name} under Saved`);
  tile()!.click();
}

test("Trap Team on the Wii U says how player 2 joins, with the second Skylander and once", async () => {
  const figures = [saved("Snap Shot", 455), saved("Wildfire", 460), saved("Food Fight", 470)];
  for (const console of ["wiiu", "ps3"]) {
    const menu = await portalMenu("trapteam", console, "none", figures, MADE);
    const on = workingPortal(["", "", "", ""]);
    for (const { name } of figures as { name: string }[]) {
      await pressSaved(menu, name);
      await until(() => on.includes(name) && notice().includes(`${name} is on the portal`), `${name} on the portal`);
      await until(() => !notice().includes("Putting"), "the end of it");
      await new Promise((done) => setTimeout(done, 50));
      const told = notice().includes("when the game shows Join,");
      check(told === (console === "wiiu" && name === "Wildfire"), `${console}, ${name}: ${notice()}`);
    }
  }
});

test("The word about player 2 joining names the button they have", async () => {
  const pair = [saved("Snap Shot", 455), saved("Wildfire", 460)];
  const at = (inputs: string[]) => ({ actions: [{ at: [{ place: "East", inputs }] }] });
  const keyboard = { ...PAD, family: "keyboard", handler: "Keyboard" };
  const cases: [string, unknown, unknown, string][] = [
    ["changed for this game", { pad: PAD, ...at(["West"]) }, controllers(), "press X when"],
    ["on the keyboard", { pad: keyboard, ...at(["KeyG", "MouseMiddle"]) }, controllers(), "press G when"],
    ["changed in the settings", null, controllers({ players: [{ pad: PAD, connected: true, buttons: PLAIN, mouse: 100 }, { pad: PAD, connected: true, buttons: { ...PLAIN, East: "North" }, mouse: 100 }] }), "press Y when"],
    ["without a controller", null, controllers({ players: [] }), "press B when"],
  ];
  for (const [what, own, settings, words] of cases) {
    answer("game_buttons", ({ number }: any) => (number === 2 ? own : null));
    answer("controller_view", () => settings);
    const menu = await portalMenu("trapteam", "wiiu", "none", pair, MADE);
    workingPortal(["", "", "", ""]);
    for (const { name } of pair as { name: string }[]) {
      await pressSaved(menu, name);
      await until(() => notice().includes(`${name} is on the portal`), name);
    }
    await until(() => notice().includes("shows Join,"), `${what}: the word about player 2`);
    check(notice().includes(words), `${what}: ${notice()}`);
  }
  answer("game_buttons", () => null);
  answer("controller_view", () => controllers());
});

const water = (name: string, more: Partial<Figure> = {}): Partial<Figure> => ({ ...saved(name, 211), variant: 0x3006, kind: "trap", element: "water", holds: null, empty: true, ...more });

/// The villains tab over a portal that works, with The Gulper picked, who
/// is in no trap.
async function villainsTab(figures: Partial<Figure>[], on = ["", "", "", ""]) {
  const gulper = { id: 1009, name: "The Gulper", element: "water", caught: false, trap: null };
  answer("villains", () => [gulper]);
  const menu = await portalMenu("trapteam", "wiiu", "none", figures, MADE, on);
  const portal = workingPortal([...on]);
  [...menu.querySelectorAll<HTMLButtonElement>(".portal-tab")].find((each) => each.textContent === "Villains")!.click();
  const card = () => menu.querySelector(".portal-villain-card")!.textContent!;
  await until(() => card().includes("The Gulper"), "the villain's card");
  const hinted = () => [...menu.querySelectorAll(".portal-hint")].some((hint) => hint.textContent === "PPut available trap on");
  const press = async () => {
    // The press before is done with first: the menu takes one at a time.
    await new Promise((done) => setTimeout(done, 20));
    document.dispatchEvent(new KeyboardEvent("keydown", { key: "p", bubbles: true }));
    await new Promise((done) => setTimeout(done, 100));
  };
  return { menu, portal, card, hinted, press };
}

test("A villain in no trap gets a new one with one press, and only one", async () => {
  const figures: Partial<Figure>[] = [water("Full one", { empty: false, holds: { villain: 1014, variant: false, evolved: false } })];
  const { menu, portal, card, hinted, press } = await villainsTab(figures);
  check(card().includes("Tidal TikiNew Water trap") && hinted(), card());
  let makes = 0;
  answer("portal_create", ({ slot, character }) => {
    makes += 1;
    figures.unshift(water(character.name, { id: character.id, variant: character.variant }));
    portal[slot] = character.name;
    return { names: [...portal], path: `C:/${character.name}.sky` };
  });
  menu.querySelector<HTMLButtonElement>(".portal-villain")!.click();
  await until(() => notice().includes("isn't caught yet"), "what a press on the villain says");
  check(makes === 0 && !portal.some(Boolean), "looking at a villain puts nothing on");
  await press();
  await until(() => notice().includes("Tidal Tiki is on the portal"), "the trap on the portal");
  await until(() => card().includes("Empty Water trapOn the portal"), "the card saying it is on");
  check(!hinted() && !menu.querySelector(".portal-card-action"), "nothing more to press");
  await press();
  check(makes === 1 && portal.filter(Boolean).length === 1, `made ${makes}: ${portal}`);
  check(notice().includes("already on the portal"), notice());
});

test("An available trap says what it takes off, and puts it back when it fails", async () => {
  const figures = [{ ...water("Hourglass"), id: 212, variant: 0x300e, element: "air", empty: false } as Partial<Figure>, water("My flask")];
  const { menu, portal, card, press } = await villainsTab(figures);
  await pressSaved(menu, "Hourglass");
  await until(() => notice().includes("Hourglass is on the portal"), "the first trap");
  [...menu.querySelectorAll<HTMLButtonElement>(".portal-tab")].find((each) => each.textContent === "Villains")!.click();
  check(card().includes("My flaskEmpty Water trap") && card().includes("Takes Hourglass off the portal."), card());
  answer("portal_load", ({ slot, figure }) => {
    if (figure.includes("flask")) throw "Cemu didn't take the figure.";
    portal[slot] = figure.replace(/^.*\/|\.sky$/g, "");
    return [...portal];
  });
  await press();
  await until(() => notice() === "Cemu didn't take the figure.", "why it failed");
  check(portal.filter(Boolean).join() === "Hourglass", `back as it was: ${portal}`);
  workingPortal(portal);
  answer("portal_load", ({ slot, figure }) => {
    portal[slot] = figure.replace(/^.*\/|\.sky$/g, "");
    return [...portal];
  });
  answer("portal_clear", ({ slot }) => {
    portal[slot] = "";
    return [...portal];
  });
  await press();
  await until(() => notice().includes("My flask is on the portal") && notice().includes("Hourglass came off."), "what went on and off");
  check(portal.filter(Boolean).join() === "My flask", `${portal}`);
});

test("A trap that filled up since it was shown stays off, and one that can't be read isn't called empty", async () => {
  const figures = [water("My flask")];
  const { portal, card, press } = await villainsTab(figures);
  check(card().includes("My flaskEmpty Water trap"), card());
  figures[0] = water("My flask", { empty: false });
  await press();
  check(!portal.some(Boolean) && notice().includes("Your traps have changed"), `${portal} ${notice()}`);
  check(card().includes("Tidal TikiNew Water trap"), card());
  const other = await villainsTab([], ["Tidal Tiki", "", "", ""]);
  check(other.card().includes("can't tell if it is empty") && !other.hinted(), other.card());
  await other.press();
  check(other.portal.join() === "Tidal Tiki,,,", `${other.portal}`);
});

test("Moving on while an available trap goes on keeps the new place, and the trap is the pressed villain's", async () => {
  const chosen = (menu: HTMLElement) => [...menu.querySelectorAll(".portal-villain")].findIndex((each) => each.classList.contains("sel"));
  const key = (name: string) => document.dispatchEvent(new KeyboardEvent("keydown", { key: name, bubbles: true }));
  const pair = [
    { id: 1009, name: "The Gulper", element: "water", caught: false, trap: null },
    { id: 1010, name: "Brawl and Chain", element: "water", caught: false, trap: null },
  ];
  const first = await villainsTab([water("My flask")]);
  // Down to the other villain while the emulator takes the trap.
  answer("villains", () => pair);
  let go = () => {};
  answer("portal_load", async ({ slot }) => {
    await new Promise<void>((done) => (go = done));
    first.portal[slot] = "My flask";
    return [...first.portal];
  });
  await first.press();
  key("ArrowDown");
  await until(() => first.card().includes("Brawl and Chain"), "the other villain");
  go();
  await until(() => notice().includes("My flask is on the portal"), "the trap on");
  await new Promise((done) => setTimeout(done, 50));
  check(chosen(first.menu) === 1 && first.card().includes("Brawl and Chain"), first.card());

  // Off to another tab before the traps are read again.
  const second = await villainsTab([water("My flask")]);
  let read = () => {};
  const air = { id: 1001, name: "Dreamcatcher", element: "air", caught: false, trap: null };
  answer("villains", async () => {
    await new Promise<void>((done) => (read = done));
    return [air, ...pair];
  });
  await second.press();
  [...second.menu.querySelectorAll<HTMLButtonElement>(".portal-tab")].find((each) => each.textContent === "Saved")!.click();
  read();
  await until(() => second.portal.filter(Boolean).join() === "My flask", "the pressed villain's trap on");
});

test("A trap found to hold the villain once it is off goes back on, and no other", async () => {
  const other = { villain: 1014, variant: false, evolved: false };
  const figures = [water("Hourglass", { empty: false, holds: other }), water("My flask")];
  const { menu, portal, card, press } = await villainsTab(figures);
  await pressSaved(menu, "Hourglass");
  await until(() => notice().includes("Hourglass is on the portal"), "the first trap");
  [...menu.querySelectorAll<HTMLButtonElement>(".portal-tab")].find((each) => each.textContent === "Villains")!.click();
  check(card().includes("Takes Hourglass off the portal."), card());
  // Dolphin lets the file be read only now, with the villain caught in it.
  let caught = false;
  answer("portal_clear", ({ slot }) => {
    caught = true;
    portal[slot] = "";
    return [...portal];
  });
  answer("villains", () => [
    { id: 1009, name: "The Gulper", element: "water", caught, trap: caught ? { path: "C:/Hourglass.sky", id: 211, variant: 0x3006, name: "Hourglass", element: "water", of_run: false } : null },
  ]);
  await press();
  await until(() => notice().includes("The Gulper, in"), "where the villain is");
  check(portal.filter(Boolean).join() === "Hourglass", `${portal}`);
});

test("A villain moved to another trap shows only in the one it was moved to", async () => {
  const held = (name: string, older: boolean) => ({
    id: 1009, name: "The Gulper", element: "water", caught: true,
    trap: { path: `C:/${name}.sky`, id: 211, variant: 0x3006, name, element: "water", variant_form: false, evolved: false, of_run: false, older },
  });
  answer("villains", () => [held("Flood Flask", false), held("Hourglass", true)]);
  const menu = await portalMenu("trapteam", "wiiu", "none", [water("Hourglass", { empty: false }), water("Flood Flask", { empty: false })], MADE);
  [...menu.querySelectorAll<HTMLButtonElement>(".portal-tab")].find((each) => each.textContent === "Villains")!.click();
  const card = () => menu.querySelector(".portal-villain-card")!.textContent!;
  await until(() => card().includes("Flood Flask"), "the trap the villain is in");
  const gulpers = [...menu.querySelectorAll(".portal-villain")].length;
  check(gulpers === 1 && !card().includes("Hourglass"), `${gulpers} tiles: ${card()}`);

  // With that trap deleted, the villains are read again without the menu
  // being opened anew.
  answer("delete_figure", () => {
    answer("villains", () => [held("Hourglass", false)]);
    answer("figures", () => []);
  });
  const tab = (name: string) => [...menu.querySelectorAll<HTMLButtonElement>(".portal-tab")].find((each) => each.textContent === name)!.click();
  tab("Saved");
  document.dispatchEvent(new KeyboardEvent("keydown", { key: "y", bubbles: true }));
  await until(() => notice().includes("is in the Recycle Bin"), "the trap deleted", 9000);
  document.dispatchEvent(new KeyboardEvent("keyup", { key: "y", bubbles: true }));
  tab("Villains");
  check(card().includes("Hourglass") && !card().includes("Flood Flask"), card());
});

test("A friend's trap stays, and a game mode with new figures uses only traps of its own", async () => {
  answer("portal_guests", () => [{ slot: 1, id: 212, variant: 0x300e }]);
  const friends = await villainsTab([water("My flask")], ["", "Mia's Tempest Timer", "", ""]);
  check(friends.card().includes("A friend's trap is on the portal") && !friends.hinted(), friends.card());
  await friends.press();
  check(friends.portal.join() === ",Mia's Tempest Timer,,", `${friends.portal}`);

  answer("portal_guests", () => []);
  const run = {
    id: "one", title: "One element", count: "", setup: { mode: "one_element", game: "trapteam", element: "fire", team: 1, falls: "out", minutes: null, players: "one", seed: 1 },
    code: null, day: null, rule: null, picks: "luck", own: false, guests_allowed: false, on_in: null, games: [], kept: false, members: [], chapters: 0, seconds: 0, guests: 0,
    pack: null, last: null, undo: null, can_fall: false, can_redraw: false, ended: null, practice: false,
  };
  let slots: [number, number, string][] = [];
  const now = () => ({ run, slots, others: [], unread: 0 });
  answer("run_here", now);
  answer("run_pictures", () => []);
  const traps = [water("Tidal Tiki", { variant: 0x3001, empty: false })];
  answer("run_traps", () => traps);
  const { portal, card, press } = await villainsTab([water("My flask")]);
  check(card().includes("Wet WalterNew Water trap"), card());
  answer("run_put_other", ({ character, slot }) => {
    slots = [[slot, character.id, character.name]];
    traps.push(water(character.name, { variant: character.variant }));
    portal[slot] = character.name;
    return { names: [...portal], here: now(), note: null };
  });
  await press();
  await until(() => card().includes("Wet WalterEmpty Water trapOn the portal"), "the mode's own trap on");
  check(!called.includes("portal_load") && !called.includes("portal_create"), "none of the player's own");
  answer("run_here", () => ({ run: null, slots: [], others: [], unread: 0 }));
  send("portal-menu", { open: false, family: "keyboard" });
  send("portal-menu", { open: true, family: "keyboard" });
  await until(() => !document.getElementById("portal")!.textContent!.includes("One element"), "the menu without the mode");
});

test("SWAP Force on the Wii U says how player 2 joins once both have a whole Skylander", async () => {
  const half = [saved("Wash Buckler (Top)", 2015), saved("Wash Buckler (Bottom)", 1015)];
  const menu = await portalMenu("swapforce", "wiiu", "none", [...half, saved("Snap Shot", 455)], MADE);
  const on = workingPortal(["", "", "", ""]);
  await pressSaved(menu, "Snap Shot");
  await until(() => notice().includes("Snap Shot is on the portal"), "player 1's");
  await pressSaved(menu, "Wash Buckler (Top)");
  await until(() => on.includes("Wash Buckler (Top)") && notice().includes("is on the portal"), "the first half on");
  await new Promise((done) => setTimeout(done, 50));
  check(!notice().includes("shows Join,"), `half a swapper: ${notice()}`);
  await pressSaved(menu, "Wash Buckler (Bottom)");
  await until(() => on.includes("Wash Buckler (Bottom)") && notice().includes("shows Join,"), "the word about player 2");
});

test("An item put on beside two Skylanders says nothing about player 2", async () => {
  const figures = [saved("Snap Shot", 455), saved("Wildfire", 460), { ...saved("Anvil Rain", 200), kind: "item" } as Partial<Figure>];
  const menu = await portalMenu("trapteam", "wiiu", "none", figures, MADE);
  const on = workingPortal(["", "", "", ""]);
  for (const name of ["Snap Shot", "Wildfire"]) {
    await pressSaved(menu, name);
    await until(() => notice().includes(`${name} is on the portal`), name);
  }
  await until(() => notice().includes("shows Join,"), "the word about player 2");
  // An empty portal has it said again, and then both are back.
  await portalMenu("trapteam", "wiiu", "none", figures, MADE);
  await new Promise((done) => setTimeout(done, 50));
  workingPortal(on);
  send("portal-menu", { open: false, family: "keyboard" });
  send("portal-menu", { open: true, family: "keyboard" });
  await new Promise((done) => setTimeout(done, 50));
  await pressSaved(menu, "Anvil Rain");
  await until(() => notice().includes("Anvil Rain is on the portal"), "the item on the portal");
  await new Promise((done) => setTimeout(done, 50));
  check(!notice().includes("shows Join,"), notice());
});

test("A game mode for two on the Wii U says how player 2 joins too", async () => {
  const member = (name: string, id: number) => ({ name, id, bottom: null, seat: null, versions: [id], element: "fire", class: null, state: "ready", words: null, on: false });
  const run = {
    id: "one", title: "One element", count: "", setup: { mode: "one_element", game: "trapteam", element: "fire", team: 2, falls: "out", minutes: null, players: "one_team", seed: 1 },
    code: null, day: null, rule: null, picks: "luck", own: true, guests_allowed: false, on_in: null, games: [], kept: false,
    members: [member("Snap Shot", 455), member("Wildfire", 460)], chapters: 0, seconds: 0, guests: 0, pack: null, last: null, undo: null, can_fall: false, can_redraw: false, ended: null, practice: false,
  };
  let slots: [number, number, string][] = [];
  const now = () => ({ run, slots, others: [], unread: 0 });
  answer("run_here", now);
  answer("run_pictures", ({ members }) => members.map(() => []));
  answer("run_went_on", ({ id, slots: put, names }) => {
    slots = [...slots, [put[0], id, names[put[0]]]];
    return now();
  });
  const menu = await portalMenu("trapteam", "wiiu", "none", [saved("Snap Shot", 455), saved("Wildfire", 460)], MADE);
  workingPortal(["", "", "", ""]);
  await pressSaved(menu, "Snap Shot");
  await until(() => slots.length === 1, "the first one on");
  await pressSaved(menu, "Wildfire");
  await until(() => slots.length === 2 && notice().includes("shows Join,"), "the word about player 2");
  answer("run_here", () => ({ run: null, slots: [], others: [], unread: 0 }));
  send("portal-menu", { open: false, family: "keyboard" });
  send("portal-menu", { open: true, family: "keyboard" });
  await until(() => !menu.textContent!.includes("One element is on"), "the menu without the mode");
});

/// Picks one of the answers to the portal menu's question.
async function answers(words: string): Promise<void> {
  const row = () => [...document.querySelectorAll<HTMLButtonElement>(".portal-copy")].find((each) => each.textContent === words);
  await until(row, `the answer "${words}"`);
  row()!.click();
}

test("One half put on beside a whole swapper takes that half's place when the player says so", async () => {
  const menu = await portalMenu("swapforce", "wiiu", "none", [saved("Wash Buckler (Top)", 2015)], MADE, ["Blast Zone (Top)", "Blast Zone (Bottom)", "Spyro", ""]);
  const on = workingPortal(["Blast Zone (Top)", "Blast Zone (Bottom)", "Spyro", ""]);
  await pressSaved(menu, "Wash Buckler");
  await answers("Blast Zone");
  await until(() => on.includes("Wash Buckler (Top)"), "the half on the portal");
  check(on.filter(Boolean).sort().join() === "Blast Zone (Bottom),Spyro,Wash Buckler (Top)", `what stands there: ${on}`);
  await until(() => notice().includes("Blast Zone (Top) came off."), "what made way");
});

test("A figure's picture is cut to what is drawn, and a swapper's halves alike", async () => {
  // A picture of 100 pixels with one block drawn in it.
  const drawnAt = (x: number, y: number, wide: number, high: number) => {
    const canvas = document.createElement("canvas");
    canvas.width = canvas.height = 100;
    canvas.getContext("2d")!.fillRect(x, y, wide, high);
    return canvas.toDataURL();
  };
  const cut = (picture: HTMLElement) => picture.style.getPropertyValue("object-view-box").match(/[\d.]+(?=%)/g)?.map((side) => Math.round(Number(side) / 10) * 10);
  const [top, bottom] = [drawnAt(20, 10, 70, 40), drawnAt(40, 50, 20, 30)];
  const [alone] = figureLayers([top]);
  await until(() => cut(alone), "the cut of one half");
  check(cut(alone)!.join() === "10,10,50,20", `a half alone: ${cut(alone)}`);
  const both = figureLayers([bottom, top]);
  await until(() => both.every(cut), "the cut of both");
  check(both.every((each) => cut(each)!.join() === "10,10,20,20"), `the two together: ${both.map(cut).join(" and ")}`);
  const paint = CanvasRenderingContext2D.prototype.drawImage;
  let measured = 0;
  CanvasRenderingContext2D.prototype.drawImage = () => measured++;
  const [again] = figureLayers([top]);
  check(Boolean(cut(again)), "one seen before waits to be read again");
  await new Promise((loaded) => again.addEventListener("load", loaded));
  CanvasRenderingContext2D.prototype.drawImage = paint;
  check(measured === 0, "one seen before is measured again");
});

test("Trap Team shows a bottom half by its own picture of the top, not another game's", async () => {
  const [own, other] = ["#own", "#other"].map((mark) => `data:image/gif;base64,R0lGODlhAQABAAAAACH5BAEKAAEALAAAAAABAAEAAAICTAEAOw==${mark}`);
  answer("figure_pictures", () => ({ folder: "/nowhere", names: ["2004-2000"], elsewhere: { "1004-0000": other, "1015-0000": own }, to_get: false }));
  const menu = await portalMenu("trapteam", "wiiu", "none", [saved("Blast Zone (Bottom)", 1004), saved("Wash Buckler (Bottom)", 1015)], MADE);
  const source = (name: string) => [...menu.querySelectorAll<HTMLElement>(".portal-item")].find((tile) => tile.textContent!.includes(name))?.querySelector("img")?.getAttribute("src");
  await until(() => source("Wash Buckler (Bottom)") === own, "another game's where this one has neither half");
  check(!source("Blast Zone (Bottom)")?.includes("#other"), `Blast Zone's: ${source("Blast Zone (Bottom)")}`);
  answer("figure_pictures", () => ({ folder: "", names: [], elsewhere: {}, to_get: false }));
});

test("A swapper's bottom half without a picture gets its top's", async () => {
  const dot = "data:image/gif;base64,R0lGODlhAQABAAAAACwAAAAAAQABAAA=";
  answer("figure_pictures", () => ({ folder: "/nowhere", names: [], elsewhere: { "2004-2000": dot }, to_get: false }));
  const menu = await portalMenu("trapteam", "wiiu", "none", [saved("Blast Zone (Bottom)", 1004), saved("Wash Buckler (Bottom)", 1015)], MADE);
  const picture = (name: string) => [...menu.querySelectorAll<HTMLElement>(".portal-item")].find((tile) => tile.textContent!.includes(name))?.querySelector("img");
  await until(() => picture("Blast Zone (Bottom)"), "the top's picture");
  check(!picture("Wash Buckler (Bottom)"), "a picture for one whose top has none");
  answer("figure_pictures", () => ({ folder: "", names: [], elsewhere: {}, to_get: false }));
});

test("Two saved halves become a second swapper beside another player's", async () => {
  const theirs = ["Blast Zone (Top)", "Blast Zone (Bottom)", "", ""];
  const menu = await portalMenu("swapforce", "wiiu", "none", [saved("Wash Buckler (Top)", 2015), saved("Wash Buckler (Bottom)", 1015)], MADE, theirs);
  const on = workingPortal([...theirs]);
  await pressSaved(menu, "Wash Buckler (Top)");
  await answers("Keep them all on");
  await until(() => on.includes("Wash Buckler (Top)"), "the first half");
  await until(() => notice().includes("Wash Buckler (Top) is on the portal"), "the end of it");
  await pressSaved(menu, "Wash Buckler (Bottom)");
  await until(() => on.includes("Wash Buckler (Bottom)"), "the second half, without a question");
  check(theirs.slice(0, 2).every((name) => on.includes(name)), `what stands there: ${on}`);
});

test("A half whose old one couldn't be saved leaves the swapper whole", async () => {
  const pair = ["Blast Zone (Top)", "Blast Zone (Bottom)"];
  const menu = await portalMenu("swapforce", "wiiu", "none", [saved(pair[0], 2004), saved(pair[1], 1004), saved("Wash Buckler (Top)", 2015)], MADE);
  const on = workingPortal(["", "", "", ""]);
  for (const name of pair) {
    await pressSaved(menu, name);
    await until(() => notice().includes(`${name} is on the portal`), name);
  }
  // Off, but its file couldn't be written.
  answer("portal_clear", ({ slot }) => {
    on[slot] = "";
    throw "Couldn't save this figure. Check the drive it's on.";
  });
  await pressSaved(menu, "Wash Buckler");
  await answers("Blast Zone");
  await until(() => notice().includes("Couldn't save this figure") && on.filter(Boolean).length === 2, "the old half back");
  check(pair.every((name) => on.includes(name)) && !notice().includes("came off"), `${on}: ${notice()}`);
});

test("A game's saves are cleared only on the second press, and only when there are any", async () => {
  answer("get_settings", () => ({ copy_saves_after_play: true }));
  const copy = { made: 1_700_000_000, bytes: 8, saves: 1, automatic: false, replaced: false };
  let saves: unknown[] = [true, [], null];
  answer("game_saves", () => saves);
  answer("start_saves_over", () => {
    saves = [false, [copy], null];
    return copy;
  });
  await openSaves(OWNED, () => {});
  const sheet = document.querySelector(".sheet")!;
  const over = buttonSaying("Start over", sheet);
  over.click();
  check(!called.includes("start_saves_over"), "the first press asks");
  over.click();
  await until(() => sheet.textContent!.includes("Saves cleared."), "that they are cleared");
  check(called.filter((each) => each === "start_saves_over").length === 1, "asked for once");
  check(sheet.textContent!.includes("Put it back"), "the copy is there to put back");
  check(![...sheet.querySelectorAll("button")].some((each) => each.textContent === "Start over"), "nothing left to clear");
});

test("Only a Skylanders game speaks of Skylanders when it starts over", async () => {
  const portal = { ...OWNED, features: { ...OWNED.features, portal: true } };
  check(!aboutStartingOver({ ...portal, toy: null }).includes("Skylanders"), "another game on an emulator with a portal");
  check(aboutStartingOver({ ...portal, toy: "skylanders" }).includes("Skylanders"), "a Skylanders game");
});

test("Big Picture asks before it clears a game's saves", async () => {
  answer("get_settings", () => ({ copy_saves_after_play: true }));
  answer("game_saves", () => [true, [], null]);
  answer("start_saves_over", () => null);
  const { kit, show } = bigPictureKit();
  const asked: Parameters<Kit["ask"]>[0][] = [];
  kit.ask = (question) => void asked.push(question);
  const page = show(savesScreen(kit, OWNED, "home"));
  await until(() => page.querySelector('[data-key="save:over"]'), "the row");
  page.querySelector<HTMLElement>('[data-key="save:over"]')!.click();
  check(asked.length === 1 && !called.includes("start_saves_over"), "it asks first");
  await asked[0].run!();
  check(called.includes("start_saves_over"), "it clears them once told to");
});

/// The Downloads folder as each look finds it, the last one from then on.
function looksFind(...finds: object[]): { found: object } {
  const now = { found: finds[0] };
  let at = 0;
  answer("plugin:opener|open_url", () => null);
  answer("look_for_firmware", async () => {
    await new Promise((resolve) => setTimeout(resolve, 20));
    now.found = finds[Math.min(at++, finds.length - 1)];
    return now.found;
  });
  return now;
}
const NOTHING = { state: "nothing" };
const COMING = { state: "coming" };
const READY = { state: "ready", path: "E:\\Loads\\PS3UPDAT (1).PUP", version: "4.93" };
const HALF = { state: "unfit", says: "PS3UPDAT.PUP in your Downloads folder is cut short." };
const looks = () => called.filter((each) => each === "look_for_firmware").length;

/// Checks that no look follows, whatever one under way still finds.
async function looksNoMore(when: string): Promise<void> {
  await new Promise((resolve) => setTimeout(resolve, 100));
  const before = looks();
  await new Promise((resolve) => setTimeout(resolve, 200));
  check(looks() === before, `Omoio still looks in Downloads ${when}`);
}

test("One press gets the firmware from Sony's page into the game's emulator", async () => {
  store.setFirmwareVersion(null);
  looksFind(NOTHING, NOTHING, COMING, COMING, READY);
  let installed: string[] = [];
  let finish = (_: string) => {};
  answer("install_firmware", ({ path }) => {
    installed.push(path);
    return new Promise((resolve) => (finish = resolve));
  });
  // In a row, as Settings and the library have it.
  const { row: page, right } = row("PS3 firmware");
  right.append(firmwareActions());
  onScreen(page);
  await looksNoMore("before it is asked to");
  check(looks() === 0, "it looked before the button was pressed");
  buttonSaying("Add firmware").click();
  await until(() => called.includes("plugin:opener|open_url"), "Sony's page");
  await until(() => page.textContent!.includes("Press Download PS3 Update"), "what to press");
  check(Boolean(buttonSaying("Open Sony's page")), "the button says what it does now");
  await until(() => page.textContent!.includes("The file is coming in."), "that it is on its way");
  await until(() => page.textContent!.includes("Found firmware 4.93 in your Downloads folder. Installing it…"), "what it does");
  await until(() => installed.length > 0, "the install");
  check(buttonSaying("Add firmware").classList.contains("gone"), "a second install could be started");
  check(page.querySelector(".stage")!.clientWidth > 250, "the words are squeezed once the buttons are gone");
  finish("4.93");
  await until(() => store.get().firmwareVersion === "4.93", "the version");
  check(installed.join() === READY.path, installed.join());
  await looksNoMore("once it is installed");
});

test("A whole firmware file already there goes in without Sony's page", async () => {
  // As the backend answers for one: seen once, then seen unchanged.
  looksFind(COMING, READY);
  answer("install_firmware", () => "4.93");
  store.setFirmwareVersion(null);
  const page = onScreen(firmwareActions());
  buttonSaying("Add firmware").click();
  check(page.textContent!.includes("Looking in your Downloads folder…"), "it says what it does first");
  await until(() => store.get().firmwareVersion === "4.93", "the version");
  check(!called.includes("plugin:opener|open_url"), "Sony's page opened for nothing");

  // One that isn't whole or new enough still needs it, and only once.
  for (const finds of [[COMING, HALF], [COMING, COMING, HALF]]) {
    begin();
    looksFind(...finds);
    buttonSaying("Add firmware").click();
    await until(() => page.querySelector(".stage.bad")?.textContent === HALF.says, "what is wrong with it");
    check(called.filter((each) => each === "plugin:opener|open_url").length === 1, "the page opens once");
    buttonSaying("Stop").click();
    await looksNoMore("after Stop");
  }
});

test("A half firmware file is named, and looking goes on until Stop", async () => {
  const now = looksFind(HALF);
  const page = onScreen(firmwareActions());
  buttonSaying("Add firmware").click();
  await until(() => page.querySelector(".stage.bad")?.textContent === HALF.says, "what is wrong with it");
  const before = looks();
  await until(() => looks() > before + 1, "another look");
  check(now.found === HALF && !called.includes("install_firmware"), "it installed half a file");
  buttonSaying("Stop").click();
  check(!page.textContent!.includes("cut short"), "it still says so once stopped");
  await looksNoMore("after Stop");
});

test("Looking for the firmware ends when the page is left, and a file found then stays", async () => {
  looksFind(NOTHING);
  onScreen(firmwareActions());
  buttonSaying("Add firmware").click();
  await until(() => looks() > 1, "the looks");
  // Drawn again, it goes on.
  onScreen(firmwareActions());
  const before = looks();
  await until(() => looks() > before + 4, "the looks after the page was drawn again");
  looksFind(READY);
  onScreen(document.createElement("div"));
  await looksNoMore("on another page");
  check(!called.includes("install_firmware"), "it installed after the player left");
});

test("Looking for the firmware says why it can't, or why an install failed", async () => {
  looksFind(READY);
  answer("install_firmware", () => {
    throw "Close the game first.";
  });
  const page = onScreen(firmwareActions());
  buttonSaying("Add firmware").click();
  await until(() => page.querySelector(".stage.bad")?.textContent === "Close the game first.", "why it wasn't installed");
  await looksNoMore("after a failed install");
  answer("look_for_firmware", () => {
    throw "Omoio can't open your Downloads folder.";
  });
  buttonSaying("Add firmware").click();
  await until(() => page.querySelector(".stage.bad")?.textContent!.includes("can't open"), "that there is no folder");
  check(!buttonSaying("Choose the file").classList.contains("gone"), "the file can still be chosen");
});

test("Set-up goes on by itself once the firmware is in", async () => {
  store.setGames([]);
  answer("needs_setup", () => true);
  answer("emulator_versions", () => [{ console: "ps3", version: "0.0.40", chosen: false, official: true }]);
  answer("toy_versions", () => []);
  answer("get_firmware_version", () => null);
  answer("get_account", () => ({ username: "User", region: "eu-en" }));
  answer("list_regions", () => [{ id: "eu-en", name: "Europe", language: "English" }]);
  answer("old_emulators", () => []);
  looksFind(NOTHING, READY);
  answer("install_firmware", () => "4.93");
  void openSetupIfNeeded();
  const says = (heading: string) => until(() => document.querySelector(".setup-h")?.textContent === heading, heading);
  await says("What do you want to play?");
  buttonSaying("Continue").click();
  await says("PS3 firmware");
  buttonSaying("Add firmware").click();
  await says("Name and region");
  const step = [...document.querySelectorAll(".setup-steps li")].find((each) => each.textContent!.includes("PS3 firmware"));
  check(step?.className === "done", "the step is done");
});

test("Skipping the firmware in set-up ends the looking", async () => {
  answer("needs_setup", () => true);
  answer("emulator_versions", () => [{ console: "ps3", version: "0.0.40", chosen: false, official: true }]);
  answer("toy_versions", () => []);
  answer("get_firmware_version", () => null);
  answer("get_account", () => ({ username: "User", region: "eu-en" }));
  answer("list_regions", () => [{ id: "eu-en", name: "Europe", language: "English" }]);
  answer("old_emulators", () => []);
  looksFind(NOTHING);
  void openSetupIfNeeded();
  const says = (heading: string) => until(() => document.querySelector(".setup-h")?.textContent === heading, heading);
  await says("What do you want to play?");
  buttonSaying("Continue").click();
  await says("PS3 firmware");
  buttonSaying("Add firmware").click();
  await until(() => looks() > 1, "the looks");
  buttonSaying("Skip for now").click();
  await says("Name and region");
  await looksNoMore("after the step was skipped");
});

test("Big Picture gets the firmware from a game's page", async () => {
  answer("pads_connected", () => [PAD]);
  answer("get_settings", () => ({}));
  answer("portal_button", () => "Guide");
  const page = onScreen(renderBigPicture());
  store.setRpcs3Version("0.0.40");
  store.setFirmwareVersion(null);
  store.setGames([{ ...OWNED, features: { ...OWNED.features, settings: true }, set_up: true, available: true, last_played: 1_700_000_000, size_bytes: 0 } as Game]);
  document.body.classList.add("bp-on");
  store.setBigPicture({ on: true, suspended: false });
  await until(() => page.querySelector('[data-game="BLES00001"]'), "the game");
  page.querySelector<HTMLElement>('[data-game="BLES00001"]')!.click();
  await until(() => page.querySelector('[data-key="game:firmware"]'), "Sony's page on the game's");
  looksFind(NOTHING, NOTHING, READY);
  answer("install_firmware", () => "4.93");
  page.querySelector<HTMLElement>('[data-key="game:firmware"]')!.click();
  await until(() => page.textContent!.includes("Press Download PS3 Update"), "what to press");
  await until(() => store.get().firmwareVersion === "4.93", "the version");
  await until(() => !page.querySelector('[data-key="game:firmware"]'), "the page without the question");
  store.setBigPicture({ on: false, suspended: false });
  document.body.classList.remove("bp-on");
});

test("A 3DS game has No sound? too, without the game settings its emulator lacks", async () => {
  answer("pads_connected", () => [PAD]);
  answer("get_settings", () => ({}));
  answer("portal_button", () => "Guide");
  const page = onScreen(renderBigPicture());
  store.setGames([{ ...OWNED, title_id: "0004000000030800", console: "n3ds", features: { saves: true, quiet_behind: true }, set_up: true, available: true, last_played: 1_700_000_000, size_bytes: 0 } as Game]);
  document.body.classList.add("bp-on");
  store.setBigPicture({ on: true, suspended: false });
  const there = (key: string) => page.querySelector(`[data-key="game:${key}"][data-game="0004000000030800"]`);
  try {
    await until(() => page.querySelector('[data-game="0004000000030800"]'), "the game");
    page.querySelector<HTMLElement>('[data-game="0004000000030800"]')!.click();
    await until(() => there("sound"), "No sound?");
    check(!there("settings") && !there("slow"), "settings Azahar hasn't got");
  } finally {
    store.setBigPicture({ on: false, suspended: false });
    document.body.classList.remove("bp-on");
    store.setGames([]);
  }
});

/// The player's own portal, as real_portal.rs says it is.
const GONE = { state: "not-plugged-in", short: "Not plugged in", text: "", more: "", can: null };
const NEEDS = { state: "needs-getting-ready", short: "Needs getting ready", text: "Omoio can switch it.", more: "", can: "get-ready" };
const PORTAL_READY = { state: "ready", short: "Ready", text: "Choose My own portal.", more: "", can: "put-back" };
const XBOX = { state: "wrong-kind", short: "This portal won't work", text: "It is one for Xbox.", more: "", can: null };
let portalHere: object = GONE;
let watched = false;

const portalCard = () => {
  const card = document.querySelector<HTMLElement>(".real-portal");
  return card && !card.hidden ? card : null;
};
/// Long enough for a question to come that shouldn't.
const aMoment = () => new Promise((resolve) => setTimeout(resolve, 80));

/// Plugs a portal in, or another one in its place, as Windows tells of it.
async function plugIn(portal: object): Promise<void> {
  portalHere = portal;
  send("portal-plugged", true);
  await aMoment();
}

async function pullOut(): Promise<void> {
  portalHere = GONE;
  send("portal-plugged", false);
  await aMoment();
}

/// Omoio with no portal plugged in, and with `own` of two Skylanders games on
/// the player's own.
async function portalWatched(own = 0): Promise<void> {
  const counted = { all: 2, own, takes: "" };
  answer("get_settings", () => ({ ask_about_portal: true }));
  answer("real_portal", () => portalHere);
  answer("own_portal_games", () => ({ ...counted }));
  answer("set_own_portal_games", ({ own: on }) => ({ ...counted, own: (counted.own = on ? 2 : 0) }));
  answer("ask_about_portal", () => null);
  answer("list_games", () => []);
  if (!watched) watchForRealPortal({ say: sayOverBigPicture, ask: askOverBigPicture });
  watched = true;
  await pullOut();
}

test("A portal that needs getting ready is asked about once each time it is plugged in", async () => {
  portalHere = NEEDS;
  await portalWatched();
  check(!portalCard(), "a question with no portal");
  await plugIn(NEEDS);
  const words = portalCard()?.textContent ?? "";
  for (const each of ["Windows asks for permission first", "goes on working on your console", "Other programs on this PC may not find it"]) {
    check(words.includes(each), `not said: ${each}`);
  }
  check(!called.includes("get_portal_ready"), "nothing is switched before the press");
  buttonSaying("Not now", portalCard()!).click();
  check(!portalCard(), "Not now leaves it there");
  // Looked at again by a page, with nothing plugged in anew.
  send("portal-plugged", false);
  await aMoment();
  check(!portalCard(), "asked again for the same plugging in");
  // Out and in so fast that it was never seen to be gone.
  await plugIn(NEEDS);
  check(portalCard() !== null, "not asked when it was plugged in again");
  await pullOut();
  check(!portalCard(), "a question about a portal that is gone");
});

test("A portal that is ready, or that Omoio can't make ready, gets no question", async () => {
  await portalWatched();
  for (const portal of [PORTAL_READY, XBOX]) {
    await plugIn(portal);
    check(!portalCard(), "it is asked about");
    await pullOut();
  }
});

test("The question about a portal waits until the game has ended", async () => {
  await portalWatched();
  store.setPlaying({ title_id: "BLES00001", title: "A game", console: "ps3" } as never);
  called.length = 0;
  await plugIn(NEEDS);
  check(!portalCard() && !called.includes("real_portal"), "asked or looked for during a game");
  store.setPlaying(null);
  await until(portalCard, "the question after the game");
  // One that was pulled out during a game isn't asked about after it.
  store.setPlaying({ title_id: "BLES00001", title: "A game", console: "ps3" } as never);
  check(!portalCard(), "over a game");
  await pullOut();
  store.setPlaying(null);
  await aMoment();
  check(!portalCard(), "about a portal that is gone");
});

test("Don't ask again is for good, and Settings turns the question on again", async () => {
  await portalWatched();
  let kept: boolean | null = null;
  answer("ask_about_portal", ({ ask }) => void (kept = ask));
  await plugIn(NEEDS);
  buttonSaying("Don't ask again", portalCard()!).click();
  await until(() => kept === false, "that it is kept");
  await pullOut();
  await plugIn(NEEDS);
  check(!portalCard(), "asked again");
  const page = await controllersPage();
  const rowOf = (name: string) => [...page.querySelectorAll(".setting")].find((each) => each.querySelector(".setting-k")!.textContent === name)!;
  check(buttonSaying("Get it ready", rowOf("Your own Skylanders portal")) !== null, "it can still be got ready there");
  const ask = () => rowOf("Ask when a portal is plugged in").querySelector<HTMLButtonElement>(".switch")!;
  check(ask().getAttribute("aria-checked") === "false", "the switch is off");
  ask().click();
  await until(() => kept === true && ask().getAttribute("aria-checked") === "true", "the switch on again");
  await pullOut();
  await plugIn(NEEDS);
  check(portalCard() !== null, "not asked once it is on again");
});

test("A portal made ready offers the games to it, and one press sets them", async () => {
  await portalWatched();
  await plugIn(NEEDS);
  answer("get_portal_ready", () => {
    throw "Windows didn't get a yes, so nothing was changed.";
  });
  buttonSaying("Get it ready", portalCard()!).click();
  await until(() => portalCard()?.textContent!.includes("didn't get a yes"), "that nothing was changed");
  answer("get_portal_ready", () => (portalHere = PORTAL_READY));
  buttonSaying("Get it ready", portalCard()!).click();
  await until(() => portalCard()?.textContent!.includes("Your portal is ready"), "that it is ready");
  check(!called.includes("set_own_portal_games"), "the games are set before the press");
  buttonSaying("Play them on it", portalCard()!).click();
  await until(() => portalCard()?.textContent!.includes("use it now"), "that the games use it");
  buttonSaying("Close", portalCard()!).click();
  check(!portalCard(), "Close leaves it there");
});

test("A portal unplugged while its driver is switched is asked about when it is back", async () => {
  await portalWatched();
  await plugIn(NEEDS);
  answer("get_portal_ready", () => (portalHere = { ...GONE, text: "The portal was unplugged. Plug it in and try again." }));
  buttonSaying("Get it ready", portalCard()!).click();
  await until(() => portalCard()?.textContent!.includes("was unplugged"), "what happened");
  await plugIn(NEEDS);
  check(buttonSaying("Get it ready", portalCard()!) !== null, "not offered again");
});

test("Putting Windows' driver back ends the questions", async () => {
  await portalWatched();
  await plugIn(PORTAL_READY);
  const page = await controllersPage();
  answer("put_portal_back", () => (portalHere = NEEDS));
  buttonSaying("Put Windows' driver back", page).click();
  await until(() => page.textContent!.includes("Omoio can switch it."), "the usual driver");
  check(!portalCard(), "asked at once to get it ready again");
  await pullOut();
  await plugIn(NEEDS);
  check(!portalCard(), "asked at the next plugging in");
  [...page.querySelectorAll<HTMLButtonElement>(".switch")].pop()!.click();
  await aMoment();
});

test("Big Picture asks about the portal, and Back is Not now", async () => {
  await portalWatched();
  answer("pads_connected", () => [PAD]);
  answer("portal_button", () => "Guide");
  const page = onScreen(renderBigPicture());
  store.setGames([]);
  store.setBigPicture({ on: true, suspended: false });
  await until(() => page.querySelector(".nav"), "Big Picture");
  const dialog = () => page.querySelector<HTMLElement>(".bp-dialog.open");
  await plugIn(NEEDS);
  await until(dialog, "the question");
  check(!portalCard(), "the card is there too");
  check(dialog()!.textContent!.includes("You need a mouse or keyboard for that"), "what Windows' question needs");
  for (const label of ["Get it ready", "Not now", "Don't ask again"]) buttonSaying(label, dialog()!);
  await pullOut();
  check(!dialog(), "a question about a portal that is gone");
  await plugIn(NEEDS);
  await until(dialog, "the question again");
  document.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true, cancelable: true }));
  await until(() => !dialog(), "Back closes it");
  store.setBigPicture({ on: false, suspended: false });
  await aMoment();
  check(!portalCard(), "asked again in the window");
  // Asked in Big Picture and not answered, it is there in the window.
  store.setBigPicture({ on: true, suspended: false });
  await aMoment();
  await plugIn(NEEDS);
  await until(dialog, "the question once more");
  store.setBigPicture({ on: false, suspended: false });
  check(portalCard() !== null, "lost on the way to the window");
  await pullOut();
});

const STUCK = { title_id: "SKYP52", title: "Giants", emulator: "Dolphin", message: "Unplug the controller." };
const STARTED = { title_id: STUCK.title_id, title: STUCK.title, console: "wii" as Console };

test("A start that is stuck asks whether to wait, and closes nothing by itself", async () => {
  watchForHeldUp();
  answer("stop_game", () => null);
  const asked = () => document.querySelector<HTMLElement>(".scrim [role=alertdialog]:not([inert] *)");
  send("game-held-up", STUCK);
  check(asked()!.textContent!.includes("Giants hasn't started yet") && asked()!.textContent!.includes(STUCK.message), "what is asked");
  check(document.activeElement!.textContent === "Keep waiting", "Keep waiting has the focus");
  send("game-held-up", STUCK);
  check(document.querySelectorAll(".scrim [role=alertdialog]").length === 1, "asked twice at once");
  buttonSaying("Keep waiting", asked()!).click();
  check(!asked() && !called.includes("stop_game"), "waiting closes the question alone");
  send("game-held-up", STUCK);
  check(asked() !== null, "asked again later");
  send("game-started", STARTED);
  check(!asked() && !called.includes("stop_game"), "gone once the game is there");
  send("game-held-up", STUCK);
  buttonSaying("Close Dolphin", asked()!).click();
  check(called.includes("stop_game"), "Dolphin is closed when the player says so");
  send("game-stopped", STARTED);
  check(!asked(), "gone once Dolphin is");
});

const NOBODY_THERE = { side: null, step: "idle", asked: false, figures: false, duels: false, friendPad: false, hostPad: false };
const FOR_TWO = { title_id: "BLES00002", title: "A game for two", console: "ps3", friend: { ways: ["two"], tried: [], figures: false } } as unknown as Game;

test("Invite a player is in the bar of a game started alone, and changes with who is there", async () => {
  answer("coop_seated", () => null);
  answer("coop_waits", () => null);
  const playing = { title_id: FOR_TWO.title_id, title: FOR_TWO.title, console: "ps3" as Console };
  store.setGames(null as unknown as Game[]);
  store.setPlaying(playing);
  const bar = onScreen(renderPlayingBar(playing));
  const button = bar.querySelector<HTMLButtonElement>("#friend-card")!;
  check(button.classList.contains("gone"), "nothing is known of the game yet");
  store.setGames([FOR_TWO]);
  check(!button.classList.contains("gone") && button.textContent === "Invite a player", "in a game started alone");
  const host = { ...NOBODY_THERE, side: "host", way: "two", title: FOR_TWO.title };
  const says = (state: object, words: string) => {
    send("coop", { ...host, ...state });
    check(button.textContent === words && !button.classList.contains("gone"), `${JSON.stringify(state)} says ${button.textContent}`);
  };
  says({ step: "inviting", code: "KHQ-4MP-2X1" }, "KHQ-4MP-2X1");
  says({ step: "asked", name: "Mia" }, "Mia wants to join");
  says({ step: "playing", name: "Mia" }, "Mia");
  says({ step: "away", name: "Mia", problem: { text: "Mia left. The game goes on.", can: [] } }, "Invite a player");
  check(bar.textContent!.includes("Mia left. The game goes on."), "who left");
  send("coop", NOBODY_THERE);
  store.setPlaying(null);
});

test("A game that has to restart for a friend asks first, and is left alone until then", async () => {
  answer("coop_name", () => "Bertram");
  answer("coop_seated", () => null);
  answer("coop_waits", () => null);
  answer("pads_connected", () => [PAD]);
  answer("controller_view", () => controllers());
  answer("driver_state", () => ({ state: "ready" }));
  answer("coop_check", () => ({ plays_with: "Player 2 has a PS3 controller." }));
  answer("coop_restarts", () => true);
  store.setGames([FOR_TWO]);
  store.setPlaying({ title_id: FOR_TWO.title_id, title: FOR_TWO.title, console: "ps3" });
  friend.host(FOR_TWO);
  const restarted: string[] = [];
  const { kit, show } = bigPictureKit();
  const around = { menuFace: () => "Tab", start: () => {}, resume: () => {}, restart: (game: Game) => void restarted.push(game.title_id) };
  await until(() => friend.hostingNow()?.seat, "the friend's controller");
  const page = show(friendScreen(kit, around, "home"));
  check(!page.querySelector('[data-key="friend:invite"]'), "a code that nobody could use");
  page.querySelector<HTMLElement>('[data-key="friend:restart"]')!.click();
  check(restarted.length === 1 && !called.includes("stop_game") && !called.includes("coop_code"), "nothing stops without a yes");
  store.setPlaying(null);
});

test("A player who left can join again, stop asking, or type another code", async () => {
  answer("coop_seated", () => null);
  answer("coop_waits", () => null);
  answer("coop_again", () => null);
  answer("coop_not_now", () => null);
  const away = { ...NOBODY_THERE, side: "friend", step: "away", name: "Bertram", title: FOR_TWO.title, way: "two" };
  send("coop", away);
  const { kit, show } = bigPictureKit();
  const around = { menuFace: () => "Tab", start: () => {}, resume: () => {}, restart: () => {} };
  const page = () => show(friendScreen(kit, around, "home"));
  check(!friend.isOn(), "it keeps nobody from another game");
  page().querySelector<HTMLElement>('[data-key="friend:again"]')!.click();
  await until(() => called.includes("coop_again") && !friend.isBusy(), "asking");
  send("coop", { ...away, step: "asked" });
  page().querySelector<HTMLElement>('[data-key="friend:cancel"]')!.click();
  await until(() => called.includes("coop_not_now"), "asking no more");
  check(!called.includes("coop_cancel"), "the way back was given up");
  send("coop", NOBODY_THERE);
});

test("A player who left a friend's game can still host their own, and finds the way back", async () => {
  answer("coop_seated", () => null);
  answer("coop_waits", () => null);
  answer("coop_name", () => "Bertram");
  answer("pads_connected", () => [PAD]);
  answer("controller_view", () => controllers());
  answer("driver_state", () => ({ state: "ready" }));
  answer("coop_check", () => ({ plays_with: "Player 2 has a PS3 controller." }));
  answer("coop_restarts", () => false);
  store.setGames([FOR_TWO]);
  send("coop", { ...NOBODY_THERE, side: "friend", step: "playing", name: "Mia", title: "Hers", way: "turns" });
  send("coop", { ...NOBODY_THERE, side: "friend", step: "away", name: "Mia", title: "Hers", way: "turns" });
  const { kit, show } = bigPictureKit();
  const around = { menuFace: () => "Tab", start: () => {}, resume: () => {}, restart: () => {} };
  const page = () => show(friendScreen(kit, around, "home"));
  check(page().querySelector('[data-key="friend:again"]') !== null, "the way back comes first");
  friend.host(FOR_TWO);
  await until(() => friend.hostingNow()?.seat, "the friend's controller");
  const hosting = page();
  check(hosting.querySelector('[data-key="friend:invite"]') !== null && !hosting.textContent!.includes("Mia"), "inviting: " + hosting.textContent);
  await friend.cancel();
  check(!called.includes("coop_cancel"), "the way back was given up");
  friend.openJoin();
  check(page().querySelector('[data-key="friend:again"]') !== null, "the way back is where friends are joined");
  send("coop", NOBODY_THERE);
});

test("A friend is told when the host's Omoio gives up on the picture", async () => {
  const playing = after({ ...start, met: true, picture: true, host: "Mia" }, { t: "phase", now: "playing" });
  check(over(playing) === null, "nothing is over the picture");
  const gaveUp = after(playing, { t: "no-picture" });
  check(over(gaveUp)?.title === "Mia's PC can't send the picture any more", "said: " + over(gaveUp)?.title);
  const next = after(after(gaveUp, { t: "phase", now: "waiting" }), { t: "phase", now: "playing" });
  check(over(next) === null, "the next game begins afresh");
});

test("Cancel stops a friend the host has let in again", async () => {
  answer("coop_seated", () => null);
  answer("coop_waits", () => null);
  answer("coop_cancel", () => null);
  store.setGames([FOR_TWO]);
  friend.host(FOR_TWO);
  const host = { ...NOBODY_THERE, side: "host", name: "Mia", title: FOR_TWO.title, way: "two" };
  for (const step of ["playing", "away", "asked", "connecting"]) send("coop", { ...host, step });
  const { kit, show } = bigPictureKit();
  const around = { menuFace: () => "Tab", start: () => {}, resume: () => {}, restart: () => {} };
  show(friendScreen(kit, around, "home")).querySelector<HTMLElement>('[data-key="friend:cancel"]')!.click();
  await until(() => called.includes("coop_cancel"), "the end of it");
  check(!called.includes("coop_not_now"), "that is the friend's");
  send("coop", NOBODY_THERE);
});

test("A restart for a friend makes one code, and none once somebody is in", async () => {
  let seated: string | null = null;
  answer("coop_seated", () => seated);
  answer("coop_waits", () => null);
  answer("coop_name", () => "Bertram");
  answer("pads_connected", () => [PAD]);
  answer("controller_view", () => controllers());
  answer("driver_state", () => ({ state: "ready" }));
  answer("coop_check", () => ({ plays_with: "Player 2 has a PS3 controller." }));
  answer("coop_restarts", () => true);
  answer("coop_make_room", () => null);
  answer("coop_code", () => null);
  const playing = { title_id: FOR_TWO.title_id, title: FOR_TWO.title, console: "ps3" as Console };
  const codes = () => called.filter((command) => command === "coop_code").length;
  /// Long enough for a code to be asked for.
  const looked = () => new Promise((resolve) => setTimeout(resolve, 50));
  store.setGames([FOR_TWO]);
  store.setPlaying(playing);
  friend.host(FOR_TWO);
  await until(() => friend.hostingNow()?.seat, "the friend's controller");

  seated = FOR_TWO.title_id;
  check(await friend.makeRoom(), "a place in the next start");
  send("coop", { ...NOBODY_THERE, side: "host", step: "away", name: "Mia", title: FOR_TWO.title, way: "two" });
  send("coop", NOBODY_THERE);
  await looked();
  check(codes() === 0, "a code for the game that is about to stop");
  seated = null;
  store.setPlaying(null);
  await looked();
  seated = FOR_TWO.title_id;
  store.setPlaying(playing);
  await until(() => codes() === 1, "the code");
  await looked();

  check(await friend.makeRoom(), "a place once more");
  seated = null;
  store.setPlaying(null);
  await looked();
  // That start came to nothing. Later Mia is ready before the game is on.
  send("coop", { ...NOBODY_THERE, side: "host", step: "ready", name: "Mia", title: FOR_TWO.title, way: "two" });
  seated = FOR_TWO.title_id;
  store.setPlaying(playing);
  await looked();
  check(codes() === 1, "a new code, which ends it for Mia");
  store.setPlaying(null);
  send("coop", NOBODY_THERE);
});

/// The portal menu around the game modes, with `on` in its slots and, with
/// `friend`, a figure of a friend's own beside them.
function portal(on: string[], friend = false): string[] {
  onScreen(document.createElement("div")).id = "portal";
  const names = ["", "", "", ""].map((_, slot) => on[slot] ?? "");
  borrow({
    draw: () => {},
    names: () => names,
    skylanders: () => names.flatMap((name, slot) => (name ? [{ name, slots: [slot] }] : [])),
    friendOn: () => friend,
    tellJoining: () => false,
    close: () => {},
    show: () => {},
    plays: (slot: number) => Boolean(names[slot]),
    clearPortal: async () => (names.fill(""), true),
    change: async (_: object, job: () => Promise<{ names: string[] }>, said: () => Parameters<typeof notify>[0]) => {
      const now = await job();
      names.splice(0, names.length, ...now.names);
      notify(said());
      return true;
    },
    emblem: () => {},
    classCorner: () => null,
    elementOf: () => null,
  } as unknown as Host);
  return names;
}

const member = (id: number, name: string) =>
  ({ id, bottom: null, seat: null, name, versions: [id], element: "magic", class: null, state: "ready", words: null, on: false }) as unknown as RunMember;

/// An Unboxing of Spyro and Bash for one player, with Spyro on and the portal
/// menu that shows it. `two` is what Omoio knows of a second player.
async function unboxing(two: boolean, friend = false): Promise<{ names: string[]; did: unknown[]; bash: RunMember }> {
  const names = portal(["Spyro"], friend);
  const [spyro, bash] = [member(16, "Spyro"), member(4, "Bash")];
  const run = {
    id: String(Math.random()), title: "Unboxing", count: "2 of 60", setup: { mode: "unboxing", players: "one" }, own: false, guests_allowed: true,
    members: [spyro, bash], chapters: 0, seconds: 0, guests: 0, pack: null, last: 16, undo: null, can_fall: true, ended: null, rule: null,
  } as unknown as Run;
  const did: unknown[] = [];
  const now = () => ({ run, slots: names.flatMap((name, slot) => (name ? [[slot, name === "Spyro" ? 16 : 4, name]] : [])), others: [], unread: 0, two });
  answer("run_here", now);
  answer("run_pictures", ({ members }) => members.map(() => []));
  answer("run_do", ({ action }) => {
    did.push(action);
    if (action === "for_two") run.setup.players = "one_team";
    return now();
  });
  answer("run_put_on", ({ slots }) => {
    const after = names.map((name, slot) => (slot === slots[0] ? "Bash" : name));
    return { names: after, note: null, here: { ...now(), slots: [[slots[0], 4, "Bash"]] } };
  });
  await reload();
  return { names, did, bash };
}

const said = () => document.querySelector(".portal-notice")!.textContent!;

test("A second figure in a game mode for one player says why the first came off", async () => {
  const { names, bash } = await unboxing(false);
  check(runBody().textContent!.includes("One player"), "the page doesn't say for how many it is");
  check(await putOn(bash), "Bash goes on");
  check(names.filter(Boolean).join() === "Bash", names.join());
  check(said().includes("Spyro came off, as Unboxing is set to one player."), said());
  check(said().includes("choose More under Game modes, then Two players"), said());
});

test("The series picked in the menu takes the place of the one that is on", async () => {
  const { names, did } = await unboxing(false);
  Object.assign(host, {
    characterOf: ({ id, name, offer }: Pick) => offer ?? { id, name, variant: 0 },
    takeOffSlot: async (slot: number) => ((names[slot] = ""), await tookOff(slot, "Spyro"), true),
  });
  const series2 = { id: 16, name: "Series 2 Spyro", variant: 0x1801 };
  const pick = (each: typeof series2) => claims([16], "character", each.name, "South", [{ id: 16, name: each.name, offer: each as Offer }]);
  let asked: unknown[] = [];
  answer("run_put_on", ({ picked, slots }) => {
    asked = picked;
    return { names: [picked[0].name, "", "", ""], note: null, here: { ...here, slots: [[slots[0], 16, picked[0].name]] } };
  });
  check(await pick({ id: 16, name: "Spyro", variant: 0 }), "the run's own is the run's to put on");
  check(asked.length === 0 && said().includes("Spyro is already on the portal"), said());
  check(await pick(series2), "the run's own is the run's to put on");
  check(JSON.stringify(asked) === JSON.stringify([series2]), JSON.stringify(asked));
  check(names.filter(Boolean).join() === "Series 2 Spyro" && JSON.stringify(did) === '[{"off":{"id":16}}]', `${names} ${JSON.stringify(did)}`);
  check(said().includes("Series 2 Spyro is on the portal"), said());
});

test("With a second player there, a second figure can stay beside the first", async () => {
  const { names, did, bash } = await unboxing(true);
  const going = putOn(bash);
  await until(() => document.querySelector(".portal-rename-title")?.textContent === "Is Bash for player 2?", "the question");
  check(names[0] === "Spyro", "Spyro came off before the answer");
  pressAsk("South");
  check(await going, "Bash goes on");
  check(did.join() === "for_two" && names.slice(0, 2).join() === "Spyro,Bash", `${did} ${names}`);
});

test("One who says no is not asked again, and one who leaves changes nothing", async () => {
  const { names, did, bash } = await unboxing(true);
  let going = putOn(bash);
  await until(() => document.querySelector(".portal-rename-title"), "the question");
  pressAsk("East");
  check(!(await going) && names[0] === "Spyro", "leaving the question changed the portal");
  going = putOn(bash);
  await until(() => document.querySelector(".portal-rename-title"), "the question again");
  pressAsk("Down");
  pressAsk("South");
  check(await going, "Bash goes on");
  check(did.length === 0 && names.filter(Boolean).join() === "Bash", `${did} ${names}`);
  names.splice(0, 2, "Spyro", "");
  await reload();
  check(await putOn(bash), "Bash goes on without a question");
});

test("One that has fallen makes way without a question or a lesson", async () => {
  const { names, did, bash } = await unboxing(true);
  here.run!.members[0].state = "rests";
  check(await putOn(bash), "Bash goes on");
  check(did.length === 0 && names.filter(Boolean).join() === "Bash", `${did} ${names}`);
  check(!said().includes("one player"), said());
});

test("A fallen one that goes by another name makes way without a question too", async () => {
  const { names, did, bash } = await unboxing(true);
  here.run!.members[0].state = "rests";
  here.run!.members[0].name = "Dark Spyro";
  check(await putOn(bash), "Bash goes on");
  check(did.length === 0 && names.filter(Boolean).join() === "Bash", `${did} ${names}`);
});

test("With a friend's own figure on, the host's next one takes only the host's place", async () => {
  const one = await unboxing(true, true);
  check(await putOn(one.bash), "Bash goes on without a question");
  check(one.did.length === 0 && one.names.filter(Boolean).join() === "Bash", `${one.did} ${one.names}`);
  check(said().includes("Spyro came off") && !said().includes("For two"), said());

  const two = await unboxing(true, true);
  here.run!.setup.players = "one_team";
  const going = putOn(two.bash);
  await until(() => document.querySelector(".portal-rename-title")?.textContent === "Who comes off for Bash?", "who makes way");
  check(two.names.filter(Boolean).join() === "Spyro", "a third went on");
  pressAsk("East");
  check(!(await going), "leaving the question put it on");

  two.names.fill("");
  await reload();
  await playNow([here.run!.members[1], here.run!.members[0]]);
  check(two.names.filter(Boolean).join() === "Bash", `the draw put on ${two.names}`);
});

test("A guest in a game mode for one player asks who it is for, and says who came off", async () => {
  const { names } = await unboxing(true);
  const bring = () => claims([99], "character", "Eruptor");
  forgetGuest();
  check(await bring(), "the first press brought the guest");
  let going = bring();
  await until(() => document.querySelector(".portal-rename-title")?.textContent === "Is Eruptor for player 2?", "the question");
  pressAsk("Down");
  pressAsk("South");
  check(!(await going) && names.every((name) => !name), "the guest doesn't take the place");
  check((await arrived([99]))!.startsWith("Spyro came off, as Unboxing"), "why Spyro came off");

  await unboxing(true);
  check(await bring(), "the first press brought the guest");
  going = bring();
  await until(() => document.querySelector(".portal-rename-title"), "the question");
  pressAsk("South");
  check(!(await going) && here.run!.setup.players !== "one", "it isn't for two");
  check((await arrived([99])) === null, "nobody came off");
});

test("One player chosen with two there is not asked about again", async () => {
  const { names, bash } = await unboxing(true);
  const run = here.run!;
  answer("run_start", () => ({ run, slots: [], others: [], unread: 0, two: true }));
  setUp("unboxing", setupFacts(true));
  const word = [...modePage!.element.querySelectorAll<HTMLElement>(".modes-word")].find((each) => each.textContent!.startsWith("Two players"))!;
  word.dispatchEvent(new PointerEvent("pointerdown", { button: 0, bubbles: true }));
  modePage!.press("South");
  await until(() => !modePage?.element.querySelector(".modes-sentence"), "the start");
  turnTo(null);
  names.splice(0, 2, "Spyro", "");
  await reload();
  check(await putOn(bash), "Bash goes on without a question");
  check(names.filter(Boolean).join() === "Bash", names.join());
});

const setupFacts = (two: boolean) =>
  ({ game: "trap_team", without_senseis: false, elements: ["magic"], saved: 20, groups: [], timed: true, two, daily: { day: 1, rule: "in_order", next_at: 0, tried: false } }) as unknown as ModesSetup;

test("A game mode is set to two players when two play, and can be changed", async () => {
  const words = (mode: Mode, two: boolean) => {
    setUp(mode, setupFacts(two));
    return modePage!.element.querySelector(".modes-sentence")!.textContent!;
  };
  for (const mode of ["last_standing", "unboxing", "surprise", "one_element", "daily"] as Mode[]) {
    portal(["Spyro"]);
    check(words(mode, false).includes("One player"), `${mode} for one`);
    check(words(mode, true).includes("Two players"), `${mode} with a second player`);
    portal(["Spyro", "Bash"]);
    check(words(mode, false).includes("Two players"), `${mode} with two on the portal`);
  }
  const word = [...modePage!.element.querySelectorAll<HTMLElement>(".modes-word")].find((each) => each.textContent!.startsWith("Two players"))!;
  word.dispatchEvent(new PointerEvent("pointerdown", { button: 0, bubbles: true }));
  check(modePage!.element.querySelector(".modes-sentence")!.textContent!.includes("One player"), "it can't be changed back");
  turnTo(null);
});

test("Who can be drawn is chosen where the game has the groups, and a small one says what it does", async () => {
  portal([]);
  const facts = { ...setupFacts(false), groups: [{ group: "giants", all: 8, saved: 7 }, { group: "swappers", all: 16, saved: 2 }] } as ModesSetup;
  const says = () => modePage!.element.querySelector(".modes-middle")!.textContent!;
  const press = (word: string) =>
    [...modePage!.element.querySelectorAll<HTMLElement>(".modes-word")].find((each) => each.textContent!.startsWith(word))!.dispatchEvent(new PointerEvent("pointerdown", { button: 0, bubbles: true }));

  setUp("unboxing", setupFacts(false));
  check(!says().includes("can be drawn"), "Spyro's Adventure has no groups to choose from");
  setUp("one_element", facts);
  check(!says().includes("can be drawn"), "an element is chosen there instead");

  setUp("unboxing", facts);
  press("Anyone can be drawn");
  check(says().includes("Only Giants are drawn") && says().includes("There are 8 to draw, so the packs can run out after 5 chapters."), says());
  check(!says().includes("short run"), "nobody is lost yet");
  press("rests until");
  check(says().includes("this can be a short run"), says());
  press("One player");
  check(says().includes("after 3 chapters"), says());

  setUp("last_standing", facts);
  press("Anyone can be drawn");
  press("One player");
  check(says().includes("Only Giants are drawn"), "six Giants for two in one team");
  press("Two players, one team");
  check(says().includes("Anyone can be drawn") && says().includes("There are 8 Giants, too few for two teams of six."), says());
  press("six Skylanders");
  check(says().includes("Only Giants are drawn"), "the Giants chosen come back with room for them");

  setUp("surprise", facts);
  check(says().includes("and only then"), "the timer can be set");
  press("new at level 1");
  press("Anyone can be drawn");
  check(says().includes("There are 7 to draw. Once you have met them all, they come again."), says());
  press("Only Giants");
  check(says().includes("new at level 1") && says().includes("Of those you have 2 saved. Playing with your saved ones needs 6."), says());
  check(!says().includes("and only then"), "the timer brings no swapper");
  press("Only swappers");
  check(says().includes("your saved ones"), "the saved ones chosen come back where there are enough");
  press("your saved ones");
  press("Anyone can be drawn");
  press("Only Giants");

  let started: any;
  answer("run_start", ({ setup }) => {
    started = setup;
    throw new Error("Stop here");
  });
  modePage!.press("South");
  await until(() => started, "the start");
  check(started.group === "swappers", JSON.stringify(started));

  setUp("last_standing", facts, { ...started, mode: "last_standing", group: "giants", team: 3 });
  check(says().includes("Only Giants are drawn") && ![...modePage!.element.querySelectorAll(".modes-word")].some((each) => each.textContent!.includes("Giants")), "a code settles who can be drawn");
  notify(null);
  turnTo(null);
});

const PICKABLE = [
  [2015, "Wash Buckler", "water", 1015], [14, "Gill Grunt", "water"], [16, "Spyro", "magic"], [18, "Double Trouble", "magic"],
  [9, "Eruptor", "fire"], [112, "Tree Rex", "life"], [26, "Stealth Elf", "life"], [4, "Bash", "earth"],
].map(([id, name, element, bottom = null], index) => ({
  id, name, element, bottom, seat: null, versions: [id], class: id === 112 ? "giant" : null, state: "ready", words: null, on: false, saved: index < 4,
}));

/// The set-up of Last one standing, and how to press a word of it.
function setsUpATeam(facts: Partial<ModesSetup> = {}) {
  portal([]);
  Object.assign(host, { classCorner: () => null, className: () => "Giant" });
  answer("run_pictures", ({ members }) => members.map(() => []));
  setUp("last_standing", { ...setupFacts(false), groups: [{ group: "giants", all: 8, saved: 0 }], pickable: PICKABLE, ...facts } as unknown as ModesSetup);
  const says = () => modePage!.element.textContent!;
  const press = (word: string) =>
    [...modePage!.element.querySelectorAll<HTMLElement>(".modes-word")].find((each) => each.textContent!.startsWith(word))!.dispatchEvent(new PointerEvent("pointerdown", { button: 0, bubbles: true }));
  const tiles = () => [...modePage!.element.querySelectorAll<HTMLElement>(".modes-pick-wall .portal-name")].map((each) => each.textContent).join();
  const team = () => [...modePage!.element.querySelectorAll<HTMLElement>(".modes-pick-team .modes-row")].map((each) => each.querySelector("b")?.textContent ?? "").join();
  return { says, press, tiles, team };
}

/// What the start was asked for. Nothing starts.
function starts(): { asked: any } {
  const start = { asked: null as any };
  answer("run_start", (args) => {
    start.asked = args;
    throw "Stop here";
  });
  return start;
}

test("A team is picked by hand with the pad, a swapper whole, and plays in the order picked", async () => {
  const { says, press, tiles, team } = setsUpATeam();
  const start = starts();
  press("six Skylanders");
  check(says().includes("Omoio draws three Skylanders. Whoever falls is out.") && says().includes("Anyone can be drawn"), says());
  press("Omoio draws");
  check(says().includes("You pick three Skylanders. Whoever falls is out.") && !says().includes("can be drawn"), says());
  modePage!.press("South");
  check(tiles() === "Bash,Eruptor,Gill Grunt,Wash Buckler,Stealth Elf,Tree Rex,Double Trouble,Spyro", tiles());
  check(says().includes("They start new at level 1") && says().includes("0 of 3 picked"), says());

  modePage!.press("South");
  modePage!.press("Down");
  modePage!.press("RB");
  modePage!.press("Right");
  modePage!.press("South");
  check(team() === "Bash,Wash Buckler,", team());
  modePage!.press("Start");
  check(!start.asked, "two of three started");
  modePage!.press("LB");
  modePage!.press("LB");
  modePage!.press("LB");
  modePage!.press("South");
  check(team() === ",Wash Buckler,", `one picked again comes out: ${team()}`);
  modePage!.press("Down");
  modePage!.press("South");
  modePage!.press("RB");
  modePage!.press("South");
  check(team() === "Eruptor,Wash Buckler,Gill Grunt" && says().includes("3 of 3 picked"), team());
  modePage!.press("RB");
  modePage!.press("South");
  check(team() === "Eruptor,Wash Buckler,Gill Grunt" && said().includes("The team is full"), "a fourth one");

  // Back to the sentence and here again with the same ones.
  modePage!.press("East");
  check(says().includes("You pick three Skylanders"), says());
  modePage!.press("South");
  check(team() === "Eruptor,Wash Buckler,Gill Grunt", team());
  modePage!.press("Start");
  await until(() => start.asked, "the start");
  const { setup, own, team: asked } = start.asked;
  check(asked.map((one: any) => `${one.id}/${one.bottom}`).join() === "9/null,2015/1015,14/null", JSON.stringify(asked));
  check(setup.mode === "last_standing" && setup.team === 3 && setup.group === null && !own, JSON.stringify(start.asked));
  await until(() => said().includes("Stop here"), "why it didn't start");
  check(team() === "Eruptor,Wash Buckler,Gill Grunt", "a start that fails keeps the team");
  notify(null);
  turnTo(null);
});

test("A figure for the team is found by typing, and by its element or kind", async () => {
  const { says, press, tiles, team } = setsUpATeam();
  press("Omoio draws");
  modePage!.press("South");
  const field = modePage!.element.querySelector<HTMLInputElement>(".portal-search-field")!;
  const type = (text: string) => {
    field.value = text;
    field.dispatchEvent(new Event("input"));
  };
  type("water");
  check(tiles() === "Gill Grunt,Wash Buckler", tiles());
  type("giant");
  check(tiles() === "Tree Rex", tiles());
  field.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true, cancelable: true }));
  check(team().startsWith("Tree Rex"), team());
  type("nobody");
  check(says().includes("No figure found"), says());
  modePage!.press("East");
  check(field.value === "" && tiles().split(",").length === 8, "back clears what was typed first");
  modePage!.press("East");
  check(says().includes("You pick six Skylanders"), says());
  turnTo(null);
});

test("A picked team of saved ones offers only those, and only where there are enough", async () => {
  const { says, press, tiles, team } = setsUpATeam();
  press("Omoio draws");
  press("new at level 1");
  check(says().includes("new at level 1") && says().includes("You have 4 saved. Playing with your saved ones needs 6."), says());
  press("six Skylanders");
  press("new at level 1");
  check(says().includes("your saved ones"), says());
  modePage!.press("South");
  check(tiles() === "Gill Grunt,Wash Buckler,Double Trouble,Spyro" && says().includes("These are your saved ones"), tiles());
  modePage!.press("South");
  check(team().startsWith("Gill Grunt"), team());
  turnTo(null);
});

test("Two players with a team each pick one after the other, and nobody is in both", async () => {
  const { press, team, says } = setsUpATeam();
  const start = starts();
  press("Omoio draws");
  press("six Skylanders");
  press("One player");
  press("Two players, one team");
  modePage!.press("South");
  const tiles = [...modePage!.element.querySelectorAll<HTMLElement>(".modes-pick-wall .portal-item")];
  for (const index of [0, 1, 2, 3, 4, 5]) tiles[index].click();
  check(says().includes("Player 1") && says().includes("Player 2") && says().includes("6 of 6 picked"), says());
  check(new Set(team().split(",")).size === 6, team());
  modePage!.element.querySelector<HTMLElement>(".modes-go")!.click();
  await until(() => start.asked, "the start");
  check(start.asked.team.map((one: any) => one.seat).join() === "0,0,0,1,1,1", JSON.stringify(start.asked.team));
  await until(() => said().includes("Stop here"), "why it didn't start");
  notify(null);
  turnTo(null);
});

test("Only Last one standing lets the player pick the team, and a code never does", async () => {
  setsUpATeam();
  const facts = { ...setupFacts(false), pickable: PICKABLE } as unknown as ModesSetup;
  const sentence = () => modePage!.element.querySelector(".modes-sentence")!.textContent!;
  for (const mode of ["unboxing", "surprise", "one_element", "daily"] as Mode[]) {
    setUp(mode, facts);
    check(!sentence().includes("Omoio draws"), `${mode}: ${sentence()}`);
  }
  setUp("last_standing", facts, { mode: "last_standing", game: "giants", element: null, group: null, team: 3, falls: "out", minutes: null, players: "one", seed: 1 });
  check(sentence().includes("Omoio draws three") && ![...modePage!.element.querySelectorAll(".modes-word")].some((each) => each.textContent!.includes("draws")), "a code is a draw");
  turnTo(null);
});

test("A friend with no figures of their own reads who puts one on", async () => {
  answer("visit_figures", () => []);
  const now: Figures = { t: "figures", on: [], mine: [], said: null };
  const menu = figureMenu(now, { host: "Mia" }, [], (place) => place, () => {}, () => {});
  onScreen(menu.box);
  await until(() => menu.box.textContent!.includes("none for this game yet"), "what the menu is for");
  check(menu.box.textContent!.includes("Mia puts one on for you"), menu.box.textContent!);
  check(!menu.box.textContent!.includes("Then yours can go on"), "it says two things at once");
  check(menu.does() === "", "a button that does nothing is offered");
});

const offered = (id: number, name: string, element: string, more = {}) => ({ id, variant: 0, name, element, kind: "character", half: null, same_look: false, picture: null, ...more }) as OfferedFigure;

test("A friend picks any Skylander, and one saved already isn't made again", async () => {
  const bash = { path: "C:/figures/Bash.sky", name: "Bash", id: 4, variant: 0, element: "earth", kind: "character", picture: null } as OwnFigure;
  let saved: OwnFigure[] = [];
  const asked: string[] = [];
  answer("visit_figures", () => saved);
  answer("visit_make", ({ character }: any) => void asked.push(`make ${character.name}`));
  answer("visit_put", ({ path }: any) => void asked.push(`put ${path}`));
  answer("visit_off", ({ path }: any) => void asked.push(`off ${path}`));
  const now: Figures = { t: "figures", on: [], mine: [], said: null };
  const menu = figureMenu(now, { host: "Mia" }, [], (place) => place, () => {}, () => {});
  onScreen(menu.box);
  await until(() => menu.box.textContent!.includes("none for this game yet"), "the saved ones");
  check(Boolean(menu.box.querySelector<HTMLElement>(".visit-nav")!.hidden), "tabs with nothing in them");

  menu.offer([offered(4, "Bash", "earth"), offered(6, "Terrafin", "earth"), offered(0, "Whirlwind", "air"), offered(1000, "Blast Zone (Bottom)", "fire", { half: "bottom" }), offered(6, "Old Terrafin", "earth", { variant: 9, same_look: true })]);
  const labels = () => [...menu.box.querySelectorAll(".visit-tab")].map((each) => each.textContent).join();
  const names = () => [...menu.box.querySelectorAll(".visit-tile-name")].map((each) => each.textContent).join();
  check(labels() === "Saved,Air,Earth,Swappers", labels());
  check(names() === "Whirlwind", `it opens where there is something to pick: ${names()}`);
  menu.press("RB");
  check(names() === "Bash,Terrafin", names());
  check(menu.does() === "Put on", menu.does());
  menu.press("South");
  await until(() => asked.length === 1, "the first");
  check(asked[0] === "make Bash", asked.join());

  // On its way it can't be asked for twice.
  menu.told({ ...now, making: [4, 0] });
  check(menu.box.querySelector(".sel .visit-tile-state")!.textContent === "Going on", "that it is on its way");
  menu.press("South");
  // It is saved now, and out.
  saved = [bash];
  menu.told({ ...now, mine: [{ path: bash.path, slot: 1, leaving: false }] });
  await until(() => menu.does() === "Take off", "that it is on");
  menu.press("South");
  await until(() => asked.length === 2, "the second");
  check(asked[1] === `off ${bash.path}`, asked.join());
  menu.told(now);
  menu.press("South");
  await until(() => asked.length === 3, "the third");
  check(asked[2] === `put ${bash.path}`, asked.join());
});

test("A friend can pick from the host's list when it comes before the game is on", async () => {
  const asked: string[] = [];
  answer("visit_offers", ({ console, title, list }: any) => {
    asked.push(`${console}, ${title}: ${list.map((one: any) => one.name).join()}`);
    return list.map((one: any) => offered(one.id, one.name, "earth"));
  });
  const part = (part: number, id: number, name: string) => ({ t: "characters" as const, part, of: 2, list: [{ name, id, variant: 0 }] });
  const visit = after(start, { t: "welcome", v: 1, pc: "", name: "Mia", console: "wiiu", title_id: "", title: "Skylanders Trap Team" });
  check(visit.phase === "waiting", "the game isn't on yet");
  const offers = new Offers();
  check(!(await offers.hear(part(1, 4, "Bash"), visit)), "half the list isn't it");
  check(await offers.hear(part(2, 6, "Terrafin"), visit), "the whole list");
  check(asked.join("; ") === "wiiu, Skylanders Trap Team: Bash,Terrafin", asked.join("; "));
  check(offers.all.map((one) => one.name).join() === "Bash,Terrafin", "both can be picked");
});

test("A friend finds a Skylander by typing, and goes back from it", async () => {
  answer("visit_figures", () => []);
  const now: Figures = { t: "figures", on: [], mine: [], said: null };
  const menu = figureMenu(now, { host: "Mia" }, [offered(4, "Bash", "earth"), offered(6, "Old Terrafin", "earth", { variant: 9, same_look: true })], (place) => place, () => {}, () => {});
  onScreen(menu.box);
  // A sheet an earlier test left open holds the page behind it.
  document.getElementById("app")!.inert = false;
  await until(() => menu.does() === "Put on", "something to pick");
  check(!menu.back(), "nothing to go back from");
  check(menu.types(new KeyboardEvent("keydown", { key: "t" })), "a letter begins a search");
  const field = menu.box.querySelector<HTMLInputElement>(".visit-search")!;
  check(document.activeElement === field, "the letter goes in the box");
  field.value = "terra";
  field.oninput!(new Event("input") as InputEvent);
  check(menu.box.querySelector(".visit-tile-name")!.textContent === "Old Terrafin", "a special edition is found");
  check(document.activeElement === field, "typing goes on");
  check(!menu.types(new KeyboardEvent("keydown", { key: "Enter" })), "Enter puts it on");
  check(menu.back(), "out of the search");
  check(!field.value, "and nothing is typed any more");
  check(!menu.back(), "and then out of the menu");
});

test("A friend whose game takes no figures of theirs is told who puts them on", async () => {
  const visit = { ...start, host: "Mia", title: "Skylanders Giants", way: "two" as const, phase: "playing" as const };
  check(hostPuts(visit)!.startsWith("Mia puts the figures on for both of you."), "who puts them on");
  check(hostPuts({ ...visit, figures: true }) === null, "they have a menu for it");
  check(hostPuts({ ...visit, title: "Tekken 6" }) === null, "a game without figures");

  // The host's side of it, before anyone is invited.
  const line = (console: Console, figures: boolean) => toyLine({ console, toy: "skylanders", toy_menu: true } as Game, { ways: ["two"], tried: [], figures }, "two");
  check(line("wiiu", true) === "Your friend can put their own figures on the portal.", line("wiiu", true));
  for (const console of ["ps3", "wii"] as Console[]) {
    check(line(console, true) === `${line("wiiu", true)} The game may not hear your controller for a second as one goes on.`, line(console, true));
    check(line(console, false) === "You put on the figures for both of you.", line(console, false));
  }
});

test("A friend is told how player 2 gets into a Skylanders game", async () => {
  const of = (console: Console, title: string, figures: boolean) => {
    const met = after(start, { t: "welcome", v: 1, pc: "", name: "Mia", console, title_id: "", title });
    return after(after(met, { t: "plays", way: "two", figures }), { t: "phase", now: "playing" });
  };
  const trapTeam = of("wiiu", "Skylanders Trap Team", true);
  check(turnNote(trapTeam, joinWords(trapTeam, "Circle")) === "You are player 2. In the game, press Circle when it shows Join. Your Skylander goes on after that.", "the button by its name");
  check(joinWords(of("wiiu", "Skylanders SWAP Force", true), "B")!.startsWith("In the game, press B"), "SWAP Force has them join first too");
  check(joinWords(trapTeam, null) === null, "no button to name");
  const giants = of("ps3", "Skylanders Giants", false);
  check(joinWords(giants, "B")!.startsWith("In the story, your buttons work once Mia is in a level"), "nothing they press works yet");
  for (const own of [of("ps3", "Skylanders Trap Team", true), of("wii", "Skylanders Spyro's Adventure", true)]) {
    check(joinWords(own, "B")!.endsWith("your own Skylander is on. Choose one in the portal menu."), "they pick it themselves");
  }
  for (const other of [of("ps3", "Tekken 6", false), of("ps3", "LEGO Dimensions", false), { ...giants, way: "turns" as const }]) {
    check(joinWords(other, "B") === null, `${other.title}, ${other.way}`);
  }
  for (const title of ["Skylanders SuperChargers", "Skylanders Imaginators"]) {
    check(joinWords(of("ps3", title, false), "B")!.startsWith("In the story, "), `${title} has races too`);
  }
  const racing = of("wii", "Skylanders SuperChargers Racing", false);
  check(turnNote(racing, joinWords(racing, "B")) === "You are player 2. Press a button to join in.", "races only, with no level to wait for");
  check(turnNote(of("ps3", "Tekken 6", false), null) === "You are player 2. Press a button to join in.", "any button does");

  const ready = { ...NOBODY_THERE, side: "host", step: "ready", way: "two", name: "Mia", title: "Skylanders Giants" } as CoopState;
  const strip = (more: object) => stripSays({ ...ready, ...more }, { ...ready, ...more, step: "playing" }, undefined)!.text;
  check(strip({}) === "Mia is here as player 2. If only one Skylander is on, put one on for them.", strip({}));
  check(strip({ console: "wii", title: "Skylanders SuperChargers Racing" }) === "Mia is here as player 2.", "races only");
  check(strip({ figures: true }) === "Mia is here as player 2.", "they bring their own");
});

test("A villain on the Skylanders page says whether its quest is done and where it is", async () => {
  const quest = (chapter: number | null, place: string, giver: string | null) => ({ chapter, place, giver });
  const held = (name: string, more: object) => ({ name, path: `C:/${name}.sky`, id: 211, variant: 0x3000, element: "water", variant_form: false, evolved: false, of_run: false, older: false, ...more });
  const gulper = { id: 1009, name: "The Gulper", element: "water", caught: true, quest: quest(2, "Know-It-All Island", "Mags") };
  answer("skylanders_collection", () => ({ games: ["trapteam"], used: [], figures: [], pictures: {} }));
  answer("used_skylanders", () => []);
  answer("villains", () => [
    { ...gulper, trap: held("Flood Flask", { evolved: true }) },
    { ...gulper, trap: held("Hourglass", { older: true }) },
    { id: 1035, name: "Slobber Trap", element: "water", caught: true, quest: quest(2, "Know-It-All Island", "Gumbus"), trap: held("Tidal Tiki", {}) },
    { id: 1010, name: "Kaos", element: null, caught: false, quest: quest(null, "Skylanders Academy", null), trap: null },
  ]);
  const page = onScreen(skylandersPlace);
  store.setView("skylanders");
  const rail = () => [...page.querySelectorAll<HTMLButtonElement>("button")].find((each) => each.textContent!.startsWith("Villains"));
  await until(rail, "the villains in the rail");
  rail()!.click();
  const tiles = () => [...page.querySelectorAll<HTMLButtonElement>(".fig")];
  check(tiles().length === 3, `a trap it was moved out of counts: ${tiles().map((each) => each.textContent)}`);
  const open = (name: string) => {
    tiles().find((each) => each.title === name)!.click();
    return page.querySelector(".fig-body")!.textContent!;
  };
  const done = open("The Gulper");
  check(done.includes("QuestDone, evolved") && done.includes("Know-It-All Island · Chapter 2") && done.includes("Given byMags"), done);
  check(!done.includes("Switch to the villain"), "how to start a quest that is done");
  const left = open("Slobber Trap");
  check(left.includes("QuestNot done in this trap") && left.includes("Switch to the villain there"), left);
  const loose = open("Kaos");
  check(loose.includes("Quest is inSkylanders Academy") && !loose.includes("done") && !loose.includes("Chapter") && !loose.includes("Given by"), loose);
});

const NO_BONUS = { critical: 0, armor: 0, speed: 0, elemental: 0, health: 0, critical_damage: 0 };

/// A Skylander with a hat on, saved as `name`.
function wearing(name: string, id: number, more: Partial<UsedSkylander>): UsedSkylander {
  return {
    name, file: `C:/figures/${name}.sky`, id, variant: 0, element: "fire", kind: "character", class: null, half: null, picture: null, symbol: null,
    seconds: 600, level: 3, experience: 900, gold: 10, path: null, upgrades: null, nickname: null, hat: null, hat_id: null, trinket_id: null,
    hat_does: null, hat_picture: null, hero_points: null, last_used: null, ...more,
  };
}

type ReadHat = SkylanderHats["hats"][number];

/// A hat as read from these games, with what it adds in each.
function hatOf(id: number, name: string, read: ReadHat["read"], picture: string | null = null): ReadHat {
  return { id, name, picture, games: read.map(({ game }) => game), read, where: [] };
}

/// A game with pictures to read, never read before unless it says so, and what
/// the library has of it.
type Offered = { title_id: string; title: string; again?: boolean; missing?: boolean; console?: string; available?: boolean };

/// The Skylanders page at its hats, with these figures, what was read and
/// what the saves say.
async function atHats(used: UsedSkylander[], read: Omit<Partial<SkylanderHats>, "read_from"> & { read_from?: Offered[] }, collected: CollectedHats[] = []): Promise<HTMLElement> {
  const hats: SkylanderHats = { hats: [], names: {}, locked: null, ...read, read_from: (read.read_from ?? []).map((from) => ({ again: false, missing: false, ...from })) };
  const figure = (id: number) => {
    const saved = used.filter((each) => each.id === id).map(({ name, file }) => ({ name, file, at: 1 }));
    return { id, variant: 0, name: saved[0].name, kind: "character", element: "fire", class: null, half: null, games: ["giants"], nintendo_only: false, picture: null, saved } as unknown as CollectedFigure;
  };
  const figures = [...new Set(used.map(({ id }) => id))].map(figure);
  answer("skylanders_collection", () => ({ games: ["giants", "trapteam"], used: [], figures, pictures: {} }));
  answer("used_skylanders", () => used);
  answer("villains", () => []);
  answer("skylander_hats", () => hats);
  answer("collected_hats", () => collected);
  store.setGames(hats.read_from.map((from) => ({ ...OWNED, available: true, ...from }) as Game));
  store.setView("library");
  const page = onScreen(skylandersPlace);
  store.setView("skylanders");
  // A sheet an earlier test left open holds the page behind it.
  document.getElementById("app")!.inert = false;
  const rail = () => [...page.querySelectorAll<HTMLButtonElement>(".rail-item")].find((each) => each.textContent!.startsWith("Hats"));
  await until(() => rail() && called.includes("skylander_hats"), "the hats in the rail");
  await new Promise((resolve) => setTimeout(resolve, 20));
  rail()!.click();
  return page;
}

test("What a hat adds stands under it, with the game when it isn't the last one played", async () => {
  const hat = (figure: Partial<UsedSkylander>) => skylanderFacts(wearing("Bash", 4, figure)).find(([label]) => label === "Hat");
  const bonuses = { ...NO_BONUS, critical: 3, armor: 5 };
  check(hat({ hat: "Viking Helmet", hat_does: { bonuses, from: null } })!.slice(0, 3).join("|") === "Hat|Viking Helmet|+3 critical hit, +5 armor", "from the game last played");
  check(hat({ hat: "Viking Helmet", hat_does: { bonuses, from: "trapteam" } })![2] === "+3 critical hit, +5 armor in Trap Team", "from another");
  check(hat({ hat: "Viking Helmet", hat_does: { bonuses: NO_BONUS, from: null } })![2] === "No bonus", "one that adds nothing");
  check(hat({ hat: "Viking Helmet", hat_does: { bonuses: { ...NO_BONUS, health: 20, critical_damage: 10 }, from: null } })![2] === "+20 health, +10 critical damage", "what only the later games' hats add to");
  check(hat({ hat: "Viking Helmet" })![2] === undefined, "one not read has its name alone");
  check(hat({}) === undefined, "no hat");
});

const hatTiles = (page: HTMLElement) => [...page.querySelectorAll<HTMLButtonElement>(".hats .fig")];
const hatNames = (page: HTMLElement) => hatTiles(page).map((tile) => tile.querySelector(".fig-name")!.textContent).join();
const railItem = (page: HTMLElement, label: string) => [...page.querySelectorAll<HTMLButtonElement>(".rail-item")].find((each) => each.textContent!.startsWith(label))!;
const choose = (page: HTMLElement, label: string, value: string) => {
  const select = page.querySelector<HTMLSelectElement>(`select[aria-label="${label}"]`)!;
  select.value = value;
  select.dispatchEvent(new Event("change"));
};

/// Bash and Eruptor, three hats of two games, and Trap Team's save.
const rocky = () => wearing("Bash", 4, { hat: "Viking Helmet", hat_id: 12, nickname: "Rocky", hat_picture: "viking.png", hat_does: { bonuses: { ...NO_BONUS, critical: 3 }, from: null } });
const threeHats = () => [
  hatOf(1, "Combat Hat", [{ game: "trapteam", bonuses: { ...NO_BONUS, armor: 7 } }], "combat.png"),
  hatOf(12, "Viking Helmet", [{ game: "trapteam", bonuses: { ...NO_BONUS, armor: 2 } }, { game: "giants", bonuses: { ...NO_BONUS, critical: 3 } }], "viking.png"),
  hatOf(15, "Beret", [{ game: "giants", bonuses: { ...NO_BONUS, speed: 4 } }]),
];
const NO_FINDS = { trinkets: null, treasures: null };
const inTrapTeam = (has: number[], lacks: number[], whole = true): CollectedHats => ({ game: "trapteam", collected: { has, lacks }, whole, ...NO_FINDS });

test("Every hat has its picture, and those collected stand apart from those missing", async () => {
  const page = await atHats([rocky(), wearing("Eruptor", 10, {})], { hats: threeHats() }, [inTrapTeam([15], [1]), { game: "imaginators", collected: null, whole: true, ...NO_FINDS }]);
  check(hatNames(page) === "Beret,Viking Helmet,Combat Hat", `collected first: ${hatNames(page)}`);
  const [beret, viking, combat] = hatTiles(page);
  const picture = (tile: HTMLElement) => tile.querySelector<HTMLImageElement>(".hat-art > img");
  check(picture(viking)!.getAttribute("src") === "viking.png" && picture(viking)!.loading === "lazy", "its picture, as it comes near");
  check(beret.querySelector(".hat-art")!.textContent === "No picture" && !beret.querySelector(".hat-art > svg"), "said in words without one, and nothing drawn");
  check(Boolean(beret.querySelector(".fig-have") && viking.querySelector(".fig-have")), "one in a save and one worn are ticked");
  check(combat.classList.contains("not") && !combat.querySelector(".fig-have") && combat.querySelector(".fig-facts")!.textContent === "Missing · +7 armor", combat.textContent!);
  check(viking.getAttribute("aria-label")!.includes("Collected. +2 armor. Worn by Rocky") && viking.querySelectorAll(".hat-on .sky-art").length === 1, viking.getAttribute("aria-label")!);
  check(page.querySelector(".stage-h")!.textContent!.includes("2 of 3 collected"), page.querySelector(".stage-h")!.textContent!);
  check(railItem(page, "Hats").textContent!.endsWith("2/3"), railItem(page, "Hats").textContent!);
  check(page.querySelector(".hats-note")!.textContent === "Omoio can't see which hats you've collected in Imaginators, only the ones your Skylanders wear.", page.querySelector(".hats-note")!.textContent!);

  buttonSaying("Missing", page).click();
  check(hatNames(page) === "Combat Hat", `missing: ${hatNames(page)}`);
  buttonSaying("Have", page).click();
  check(hatNames(page) === "Beret,Viking Helmet", `had: ${hatNames(page)}`);
  buttonSaying("All", page).click();

  choose(page, "Sort", "armor");
  check(hatNames(page) === "Combat Hat,Viking Helmet,Beret", `by armor: ${hatNames(page)}`);
  check(hatTiles(page)[1].querySelector(".fig-facts")!.textContent === "+2 armor", "only what it goes by");
  check(hatTiles(page)[2].querySelector(".fig-facts")!.textContent === "+4 speed", "one without it isn't said to add nothing");
  choose(page, "Sort", "have");

  const search = page.querySelector<HTMLInputElement>(".search input")!;
  const type = (text: string) => {
    search.value = text;
    search.dispatchEvent(new Event("input"));
  };
  const before = hatTiles(page)[0];
  for (const text of ["r", "ro", "rocky"]) type(text);
  check(hatTiles(page)[0] === before, "the tiles made again while typing goes on");
  await until(() => hatNames(page) === "Viking Helmet", "the one found by who wears it");
  type("");
  check(hatTiles(page).length === 3, "all of them at once when the search is emptied");

  // The arrows move among them, and Tab goes past them all at once.
  const tiles = hatTiles(page);
  check(tiles.filter((tile) => tile.tabIndex === 0).length === 1, "one stop for Tab");
  tiles[0].focus();
  tiles[0].dispatchEvent(new KeyboardEvent("keydown", { key: "End", bubbles: true, cancelable: true }));
  check(document.activeElement === tiles[2], "to the last one");
});

test("The Skylanders page is drawn again only for something new", async () => {
  let worn: { hats: number[]; trinkets: number[] } = { hats: [], trinkets: [] };
  const page = await atHats([rocky()], { hats: threeHats() }, [inTrapTeam([15], [1])]);
  answer("collected_hats", (args) => {
    worn = args.worn;
    return [inTrapTeam([15], [1])];
  });
  const again = async () => {
    const asked = () => called.filter((each) => each === "collected_hats").length;
    const before = asked();
    store.setView("library");
    store.setView("skylanders");
    await until(() => asked() > before, "the hats asked for again");
    await new Promise((resolve) => setTimeout(resolve, 20));
  };
  const first = hatTiles(page)[0];
  await again();
  check(hatTiles(page)[0] === first && railItem(page, "Hats").isConnected, "the same answers");
  check(worn.hats.join() === "12" && worn.trinkets.length === 0, `what is worn is passed on: ${JSON.stringify(worn)}`);

  answer("collected_hats", () => [inTrapTeam([1, 15], [])]);
  await again();
  check(railItem(page, "Hats").textContent!.endsWith("3/3") && hatTiles(page).every((tile) => tile.querySelector(".fig-have")), "a hat collected since");

  answer("used_skylanders", () => [{ ...rocky(), nickname: "Pebble" }]);
  await again();
  check(hatTiles(page).some((tile) => tile.title.includes("Pebble")), "a figure renamed since");
});

test("A picture of a hat that won't load gives way to words, never to a drawing", async () => {
  const page = await atHats([], { hats: threeHats() }, [inTrapTeam([1], [12])]);
  const art = hatTiles(page)[0].querySelector(".hat-art")!;
  art.querySelector("img")!.dispatchEvent(new Event("error"));
  check(!art.querySelector("img") && !art.querySelector(":scope > svg") && art.textContent === "No picture" && art.querySelector(".fig-have") !== null, art.innerHTML);
});

test("A hat tells in the drawer what it adds, in which saves it is and who wears it", async () => {
  const page = await atHats([rocky()], { hats: threeHats() }, [inTrapTeam([15], [1, 12]), { game: "giants", collected: { has: [12], lacks: [] }, whole: true, ...NO_FINDS }]);
  const drawer = page.querySelector<HTMLElement>(".fig-drawer")!;
  const tile = (name: string) => hatTiles(page).find((each) => each.textContent!.includes(name))!;
  tile("Viking").click();
  check(tile("Viking").getAttribute("aria-pressed") === "true", "the one open");
  const said = drawer.textContent!;
  check(said.includes("What it addsTrap Team+2 armorGiants+3 critical hit"), said);
  check(said.includes("In your savesTrap TeamNot collected yetGiantsCollected") && said.includes("Worn byRocky"), said);
  tile("Combat").click();
  check(drawer.textContent!.startsWith("Combat HatNot collected yetWhere to find it") && drawer.textContent!.includes("What it addsArmor+7"), `the same in every game: ${drawer.textContent}`);

  // From the hat to who wears it, and back to the hat's place.
  tile("Viking").click();
  drawer.querySelector<HTMLButtonElement>(".hat-who")!.click();
  check(drawer.getAttribute("aria-label") === "Bash" && drawer.textContent!.includes("HatViking Helmet+3 critical hit"), `what the figure's own game says: ${drawer.textContent}`);
  check(drawer.querySelector(".fig-row-pic")!.getAttribute("src") === "viking.png", "with the hat's picture");
  drawer.querySelector<HTMLElement>(".d-close")!.focus();
  drawer.querySelector<HTMLElement>(".d-close")!.click();
  check(drawer.classList.contains("hidden") && document.activeElement === tile("Viking"), `on ${document.activeElement?.className}`);
  tile("Viking").click();
  tile("Viking").click();
  check(drawer.classList.contains("hidden"), "pressed again it closes");
});

test("With a game chosen, only its hats and what is collected in it are shown", async () => {
  const collected = [inTrapTeam([1], [12]), { game: "giants", collected: { has: [12], lacks: [15] }, whole: false } as CollectedHats];
  const page = await atHats([], { hats: threeHats() }, collected);
  check(hatNames(page) === "Combat Hat,Viking Helmet,Beret" && page.querySelector(".stage-h")!.textContent!.includes("2 of 3"), "had in any of them");
  choose(page, "Game", "trapteam");
  check(hatNames(page) === "Combat Hat,Viking Helmet" && hatTiles(page)[1].classList.contains("not"), `Trap Team's: ${hatNames(page)}`);
  check(!page.querySelector(".stage-h + .hats-note"), "all of it is known");
  check(page.querySelector(".finds-h")!.textContent === "Not found in Trap Team" && !page.querySelector(".stage-h")!.textContent!.includes("collected"), "neither can be found there, so neither counts");
  choose(page, "Game", "giants");
  check(hatNames(page) === "Viking Helmet,Beret" && hatTiles(page)[0].querySelector(".fig-facts")!.textContent === "+3 critical hit", "Giants' own number");
  check(page.querySelector(".hats-note")!.textContent!.startsWith("Not every save from Giants"), page.querySelector(".hats-note")!.textContent!);
  buttonSaying("Missing", page).click();
  check(!page.querySelector(".stage")!.textContent!.includes("No hat is missing"), "with one save unread");
  buttonSaying("All", page).click();
  hatTiles(page)[0].click();
  check(page.querySelector(".fig-drawer")!.textContent!.includes("Trap TeamNot collected yet"), "the drawer tells of every game");
  choose(page, "Game", "");
});

test("Where no save tells, a hat worn is had and the rest are not called missing", async () => {
  const page = await atHats([rocky()], { hats: threeHats() }, [{ game: "trapteam", collected: null, whole: false, ...NO_FINDS }, { game: "giants", collected: null, whole: true, ...NO_FINDS }]);
  check(page.querySelector(".stage-h")!.textContent!.includes("3 hats · 1 worn") && railItem(page, "Hats").textContent!.endsWith("s3"), page.querySelector(".stage-h")!.textContent!);
  check(!page.querySelector(".hats .not") && page.querySelectorAll(".hats .fig-have").length === 1, "only the one worn is ticked");
  check(page.querySelectorAll(".hats-note").length === 1 && page.querySelector(".hats-note")!.textContent!.includes("Trap Team and Giants"), "said once");
  buttonSaying("Missing", page).click();
  check(page.querySelector(".stage")!.textContent!.includes("Omoio can't tell which hats you're missing"), page.querySelector(".stage")!.textContent!);
  buttonSaying("All", page).click();
  hatTiles(page).find((tile) => tile.textContent!.includes("Beret"))!.click();
  check(page.querySelector(".fig-drawer")!.textContent!.includes("Omoio can't tell if you have it"), "nor in the drawer");
});

test("A hat isn't called missing, nor none missing, on the word of saves that weren't read", async () => {
  const part = await atHats([], { hats: threeHats() }, [{ game: "trapteam", collected: { has: [12], lacks: [] }, whole: false, ...NO_FINDS }]);
  buttonSaying("Missing", part).click();
  check(part.querySelector(".stage")!.textContent!.includes("Omoio can't tell which hats you're missing"), part.querySelector(".stage")!.textContent!);
  buttonSaying("All", part).click();

  // SWAP Force gives one hat and its saves can't be read. That Trap Team's
  // lack it says nothing, as it never gives it. The other is Trap Team's own.
  const zombeanie = hatOf(106, "Zombeanie Hat", [{ game: "trapteam", bonuses: NO_BONUS }], "z.png");
  const beetle = hatOf(155, "Beetle Hat", [{ game: "trapteam", bonuses: NO_BONUS }], "b.png");
  const page = await atHats([], { hats: [zombeanie, beetle, ...threeHats()] }, [inTrapTeam([1], [12, 106, 155]), { game: "swapforce", collected: null, whole: true, ...NO_FINDS }]);
  check([...page.querySelectorAll(".hats .fig.not .fig-name")].map((name) => name.textContent).join() === "Beetle Hat", "only what Trap Team gives is missing");
  hatTiles(page).find((tile) => tile.textContent!.includes("Zombeanie"))!.click();
  const drawer = page.querySelector<HTMLElement>(".fig-drawer")!;
  check(drawer.textContent!.includes("Omoio can't tell if you have it") && drawer.textContent!.includes("SWAP ForceOmoio can't tell"), drawer.textContent!);
  drawer.querySelector<HTMLButtonElement>(".d-close")!.click();

  answer("skylanders_collection", () => ({ games: ["swapforce", "trapteam"], used: [], figures: [], pictures: {} }));
  store.setView("library");
  store.setView("skylanders");
  await until(() => page.querySelector('select[aria-label="Game"] option[value="swapforce"]'), "SWAP Force among the games");
  choose(page, "Game", "swapforce");
  check(!page.querySelector(".hats .not") && !page.querySelector(".stage-h")!.textContent!.includes("collected"), `none by Trap Team's word: ${page.querySelector(".stage-h")!.textContent}`);
  buttonSaying("Missing", page).click();
  check(page.querySelector(".stage")!.textContent!.includes("Omoio can't tell which hats you're missing"), page.querySelector(".stage")!.textContent!);
  buttonSaying("All", page).click();
  choose(page, "Game", "");
});

const readBoxes = (page: HTMLElement) => [...page.querySelectorAll<HTMLElement>(".hats-read:not(.gone)")];
const readBox = (page: HTMLElement) => readBoxes(page)[0];
const reads = () => called.filter((command) => command === "get_figure_pictures").length;
/// Long enough for whatever starts by itself to have started.
const settle = () => new Promise((resolve) => setTimeout(resolve, 60));

/// A read under way, ended by the test.
function reading(): { end: (got: object) => void; fail: (why: string) => void } {
  const now = { end: (_: object) => {}, fail: (_: string) => {} };
  answer("may_read_by_itself", () => true);
  answer("stop_figure_pictures", () => now.fail("Stopped. The pictures from before are kept."));
  answer("get_figure_pictures", () => new Promise((resolve, reject) => Object.assign(now, { end: resolve, fail: reject })));
  return now;
}

test("The hats' pictures come by themselves, and a game that needs a copy is asked about", async () => {
  const imaginators = { title_id: "HATS1", title: "Skylanders Imaginators", console: "wiiu" };
  const trapTeam = { title_id: "HATS2", title: "Skylanders Trap Team" };
  const read = reading();
  const asked: object[] = [];
  answer("get_figure_pictures", (args) => {
    asked.push(args);
    if (args.titleId === "HATS1") return { copy: { need: 20 * 2 ** 30, free: 60 * 2 ** 30 } };
    return new Promise((resolve) => (read.end = resolve));
  });
  const page = await atHats([rocky()], { names: { 1: "Combat Hat", 15: "Beret" }, read_from: [imaginators, trapTeam] }, [inTrapTeam([15], [1])]);
  await until(() => asked.length === 2, "the next game, once the first needs a copy");
  await until(() => readBox(page)?.textContent!.includes("Taking the pictures from Skylanders Trap Team"), "what is going on");
  send("figure-pictures", { title_id: "HATS2", step: "read", done: 4, of: 10 });
  check(readBox(page).classList.contains("alone") && readBox(page).textContent!.includes("40%"), readBox(page).textContent!);
  check(readBox(page).querySelector('[role="progressbar"]')!.getAttribute("aria-valuenow") === "40", "for a screen reader too");
  // What is known already is there without any art.
  check(hatNames(page) === "Beret,Viking Helmet,Combat Hat" && !page.querySelector(".hats img, .hats .hat-art, .hats .fig > svg"), page.querySelector(".hats")!.innerHTML);

  // One that loads, since a hat's picture goes again when it doesn't.
  const loads = "data:image/gif;base64,R0lGODlhAQABAAAAACwAAAAAAQABAAA=";
  answer("skylander_hats", () => ({ hats: threeHats().map((hat) => ({ ...hat, picture: hat.picture && loads })), names: {}, read_from: [imaginators], locked: null }));
  read.end({ pictures: 9 });
  await until(() => page.querySelector(".hats .hat-art > img"), "the pictures");
  check(!readBox(page).classList.contains("alone") && readBox(page).textContent!.includes("haven't been taken from Skylanders Imaginators yet") && readBox(page).textContent!.includes("Cemu has to make a temporary copy") && readBox(page).textContent!.includes("20 GB"), readBox(page).textContent!);
  await settle();
  check(asked.length === 2, "no copy is made unasked");
  buttonSaying("Make a copy", page).click();
  await until(() => asked.length === 3, "the copy");
  check((asked[2] as { copy: boolean }).copy && (asked[2] as { titleId: string }).titleId === "HATS1", JSON.stringify(asked[2]));
});

test("A read of the hats that fails is told once and not begun again unasked", async () => {
  const read = reading();
  const from = { names: { 1: "Combat Hat" }, read_from: [{ title_id: "HATS3", title: "Skylanders Trap Team" }] };
  const page = await atHats([], from, [inTrapTeam([], [1])]);
  await until(() => reads() === 1, "the read");
  read.fail("Couldn't read the pictures out of the game.");
  await until(() => readBox(page).textContent!.includes("Couldn't take the pictures from Skylanders Trap Team"), "that it failed");
  check(readBox(page).textContent!.includes("Couldn't read the pictures out of the game."), "and why");
  store.setView("library");
  store.setView("skylanders");
  await settle();
  check(reads() === 1, "not again by itself");
  buttonSaying("Try again", page).click();
  await until(() => reads() === 2, "again when asked");
  read.fail("Couldn't read the pictures out of the game.");
  await settle();
});

test("Stop keeps the hats from being read by themselves again", async () => {
  const read = reading();
  const from = { names: { 1: "Combat Hat" }, read_from: [{ title_id: "HATS4", title: "Skylanders Trap Team" }, { title_id: "HATS5", title: "Skylanders Giants" }] };
  const page = await atHats([], from, [inTrapTeam([], [1])]);
  await until(() => reads() === 1, "the read");
  buttonSaying("Stop", page).click();
  await until(() => readBox(page).textContent!.includes("You stopped it."), "that it was stopped");
  check(localStorage.getItem("pictures-stopped-HATS4") === "yes", "kept for the next start");
  store.setView("library");
  store.setView("skylanders");
  await settle();
  check(reads() === 1, "nor another game's");
  buttonSaying("Get pictures", page).click();
  await until(() => reads() === 2, "when asked");
  check(localStorage.getItem("pictures-stopped-HATS4") === null, "it is wanted now");
  // Asked for again, so the next one goes on by itself.
  read.fail("over");
  await until(() => reads() === 3, "the next game");
  check(readBox(page).textContent!.includes("Taking the pictures from Skylanders Giants"), readBox(page).textContent!);
  // Nothing is left running for the next test.
  read.fail("over");
  await settle();
});

test("Hats an older read left without a picture offer the game again, in words of their own", async () => {
  localStorage.setItem("pictures-stopped-HATS12", "yes");
  const from = { hats: threeHats(), read_from: [{ title_id: "HATS12", title: "Skylanders Trap Team", again: true, missing: true }] };
  const page = await atHats([rocky()], from);
  check(readBox(page).textContent!.includes("Some pictures from Skylanders Trap Team are missing") && !readBox(page).classList.contains("alone"), readBox(page).textContent!);
  const read = reading();
  buttonSaying("Get pictures again", page).click();
  await until(() => reads() === 1, "the read");
  read.fail("over");
  await settle();
});

const COPY = { copy: { need: 20 * 2 ** 30, free: 60 * 2 ** 30 } };

test("A copy that was told of on a game's page isn't made by the Skylanders page, or by Get pictures", async () => {
  const asked: { titleId: string; copy: boolean }[] = [];
  answer("may_read_by_itself", () => true);
  answer("get_figure_pictures", (args) => {
    asked.push(args as (typeof asked)[number]);
    return COPY;
  });
  await readFigures("HATS10");
  const from = { read_from: [{ title_id: "HATS10", title: "Skylanders Imaginators", console: "wiiu" }] };
  const page = await atHats([rocky()], from);
  await settle();
  check(asked.length === 1, "the page asked again by itself");
  check(readBox(page).textContent!.includes("20 GB") && buttonSaying("Make a copy", page) !== null, readBox(page).textContent!);
  await readFigures("HATS10");
  check(asked.length === 2 && asked.every(({ copy }) => !copy), JSON.stringify(asked));
});

test("Big Picture asks before it makes a copy it already knew of", async () => {
  const asked: { copy: boolean }[] = [];
  answer("get_figure_pictures", (args) => {
    asked.push(args as (typeof asked)[number]);
    return COPY;
  });
  answer("figure_pictures", () => ({ folder: "", names: [], elsewhere: {}, to_get: true }));
  answer("pads_connected", () => [PAD]);
  answer("get_settings", () => ({}));
  answer("portal_button", () => "Guide");
  await readFigures("HATS11");
  const page = onScreen(renderBigPicture());
  store.setGames([{ ...OWNED, title_id: "HATS11", console: "wiiu", toy_menu: true, figure_pictures: true, set_up: true, available: true, last_played: 1_700_000_000, size_bytes: 0 } as Game]);
  document.body.classList.add("bp-on");
  store.setBigPicture({ on: true, suspended: false });
  const dialog = () => page.querySelector<HTMLElement>(".bp-dialog.open");
  try {
    await until(() => page.querySelector('[data-game="HATS11"]'), "the game");
    page.querySelector<HTMLElement>('[data-game="HATS11"]')!.click();
    const get = () => page.querySelector<HTMLElement>('[data-key="game:pictures"]:not(.gone)');
    await until(get, "Get pictures");
    get()!.click();
    await until(dialog, "the question");
    check(dialog()!.textContent!.includes("Make a temporary copy?") && asked.length === 2 && asked.every(({ copy }) => !copy), JSON.stringify(asked));
    buttonSaying("Make a copy", dialog()!).click();
    await until(() => asked.length === 3, "the copy");
    check(asked[2].copy, "once it was said yes to");
    await settle();
  } finally {
    document.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true, cancelable: true }));
    store.setBigPicture({ on: false, suspended: false });
    document.body.classList.remove("bp-on");
    store.setGames([]);
  }
});

test("A game stopped before Omoio was opened again says how asking for it went", async () => {
  for (const [id, title] of [["HATS12", "Skylanders Giants"], ["HATS13", "Skylanders Imaginators"]]) {
    localStorage.setItem(`pictures-stopped-${id}`, "yes");
    const read = reading();
    const page = await atHats([rocky()], { read_from: [{ title_id: id, title, console: "wiiu" }] });
    await settle();
    check(reads() === (id === "HATS12" ? 0 : 1) && readBox(page).textContent!.includes("You stopped it."), readBox(page).textContent!);
    buttonSaying("Get pictures", page).click();
    if (id === "HATS12") read.fail("No internet.");
    else read.end(COPY);
    await settle();
    check(!readBox(page).textContent!.includes("Taking"), "as if it were still read");
    if (id === "HATS12") check(readBox(page).textContent!.includes("No internet.") && buttonSaying("Try again", page) !== null, readBox(page).textContent!);
    else check(readBox(page).textContent!.includes("20 GB") && buttonSaying("Make a copy", page) !== null, readBox(page).textContent!);
    const before = reads();
    store.setView("library");
    store.setView("skylanders");
    await settle();
    check(reads() === before, "again by itself");
  }
});

test("A read that failed is told beside the game that waits for a copy", async () => {
  answer("may_read_by_itself", () => true);
  answer("get_figure_pictures", ({ titleId }) => {
    if (titleId === "HATS14") return COPY;
    throw "The disc is damaged.";
  });
  const from = [{ title_id: "HATS14", title: "Skylanders Imaginators", console: "wiiu" }, { title_id: "HATS15", title: "Skylanders Trap Team" }];
  const page = await atHats([rocky()], { read_from: from });
  await until(() => readBoxes(page).length === 2, "both");
  const [copy, failed] = readBoxes(page);
  check(copy.textContent!.includes("20 GB") && buttonSaying("Make a copy", copy) !== null, copy.textContent!);
  check(failed.textContent!.includes("The disc is damaged.") && buttonSaying("Try again", failed) !== null, failed.textContent!);
});

test("The hats wait for a game that runs, and go on after it", async () => {
  answer("may_read_by_itself", () => false);
  const from = { names: { 1: "Combat Hat" }, read_from: [{ title_id: "HATS6", title: "Skylanders Trap Team" }] };
  const page = await atHats([], from, [inTrapTeam([], [1])]);
  await until(() => readBox(page).textContent!.includes("once no game or emulator is open"), "why nothing happens");
  check(reads() === 0, "beside an open emulator");
  const read = reading();
  const comeBack = () => {
    store.setView("library");
    store.setView("skylanders");
  };
  comeBack();
  await until(() => reads() === 1, "once it is closed");
  store.setPlaying({ title_id: "X", title: "A game", console: "ps3" });
  check(called.includes("stop_figure_pictures"), "it gives way to a game");
  await settle();
  check(reads() === 1 && localStorage.getItem("pictures-stopped-HATS6") === null, "and isn't taken for a Stop");
  store.setPlaying(null);
  await until(() => reads() === 2, "after the game");
  read.fail("over");
  await settle();
});

test("Where no hat picture can come from is said plainly", async () => {
  answer("may_read_by_itself", () => true);
  const none = await atHats([rocky()], {}, []);
  check(readBox(none).textContent!.includes("Imaginators, SuperChargers, SWAP Force or Trap Team on Wii U, SWAP Force, Trap Team or Giants on PS3, or Spyro's Adventure on Wii") && !readBox(none).querySelector("button"), readBox(none).textContent!);
  const locked = await atHats([rocky()], { locked: "Skylanders Trap Team" }, []);
  check(readBox(locked).textContent!.includes("from Skylanders Trap Team") && readBox(locked).textContent!.includes("encrypted PS3 disc image") && !readBox(locked).textContent!.includes("your own copy"), readBox(locked).textContent!);
  const away = await atHats([rocky()], { read_from: [{ title_id: "HATS7", title: "Skylanders Trap Team", available: false }] }, []);
  check(readBox(away).textContent!.includes("Connect its drive"), readBox(away).textContent!);
  await settle();
  check(reads() === 0, "with its drive away");
});

test("Closing a Skylander among the hats keeps the keyboard's place", async () => {
  const page = await atHats([rocky(), wearing("Eruptor", 10, {})], {});
  const openThenClose = (first = () => {}) => {
    railItem(page, "Every element").click();
    page.querySelector<HTMLElement>('.fig[data-key="10-0"]')!.click();
    railItem(page, "Hats").click();
    first();
    const close = page.querySelector<HTMLElement>(".fig-drawer .d-close")!;
    close.focus();
    close.click();
  };
  openThenClose();
  check(document.activeElement === hatTiles(page)[0], `on ${document.activeElement?.className}`);
  openThenClose(() => buttonSaying("Missing", page).click());
  check(document.activeElement !== document.body && page.contains(document.activeElement), "with none listed");
  buttonSaying("All", page).click();
});

test("Hats read while another element is shown are there on the way back", async () => {
  const read = reading();
  const page = await atHats([rocky()], { read_from: [{ title_id: "HATS8", title: "Skylanders Giants" }] });
  await until(() => reads() === 1, "the read");
  railItem(page, "Every element").click();
  answer("skylander_hats", () => ({ hats: [hatOf(12, "Viking Helmet", [{ game: "giants", bonuses: { ...NO_BONUS, critical: 3 } }], "viking.png")], names: {}, read_from: [], locked: null }));
  const looks = () => called.filter((command) => command === "skylander_hats").length;
  const before = looks();
  read.end({ pictures: 5 });
  await until(() => looks() > before, "the hats read anew");
  await new Promise((resolve) => setTimeout(resolve, 20));
  railItem(page, "Hats").click();
  check(hatTiles(page)[0].textContent!.includes("+3") && hatTiles(page)[0].querySelector(".hat-art > img") !== null && !readBox(page), page.querySelector(".stage")!.textContent!);
});

test("The figures are shown before the hats have been looked for", async () => {
  let hatsRead!: (hats: SkylanderHats) => void;
  await atHats([rocky()], {});
  store.setView("library");
  answer("skylander_hats", () => new Promise((resolve) => (hatsRead = resolve)));
  answer("used_skylanders", () => [rocky(), wearing("Hex", 28, {})]);
  answer("skylanders_collection", () => ({
    games: ["giants"], used: [], pictures: {},
    figures: [{ id: 28, variant: 0, name: "Hex", kind: "character", element: "undead", class: null, half: null, games: ["giants"], nintendo_only: false, picture: null, saved: [{ name: "Hex", file: "C:/figures/Hex.sky", at: 1 }] }],
  }));
  store.setView("skylanders");
  await until(() => railItem(skylandersPlace, "Undead"), "the figures while the hats wait");
  hatsRead({ hats: [hatOf(1, "Combat Hat", [{ game: "giants", bonuses: NO_BONUS }])], names: {}, read_from: [], locked: null });
  await until(() => railItem(skylandersPlace, "Hats")?.textContent!.includes("1"), "the hats once they come");
});

/// Four basic upgrades and one on the left path, at level 8.
const played = (more: Partial<UsedSkylander> = {}) =>
  wearing("Bash", 4, { level: 8, gold: 4120, path: "left", upgrades: { basic: [true, true, true, true], path: [true, false, false], soul_gem: false, other_path: [], wow_pow: false }, ...more });

/// Omoio's answers about changing `figure`, which takes what is saved to it.
/// `sent` holds what each save asked for, and `more` is what else is known.
function changeable(figure: UsedSkylander, more: object = {}): { figure: UsedSkylander; sent: any[] } {
  const sent: any[] = [];
  answer("skylander_upgrades", () => null);
  answer("figure_change", () => ({ sum: "as read", most_level: 20, most_gold: 65000, can_change_path: true, can_change_soul_gem: true, now: { ...figure }, blocked: null, ...more }));
  answer("change_figure", (args) => {
    sent.push(args);
    const { level, gold, path, upgrades } = args.wanted;
    if (level) figure.level = level;
    if (gold !== undefined) figure.gold = gold;
    if (path) figure.path = path;
    if (upgrades) figure.upgrades = { ...figure.upgrades!, ...upgrades };
    return { copy: "C:/copies/before.sky", sum: "as changed" };
  });
  return { figure, sent };
}

const drawerOf = (page: HTMLElement) => page.querySelector<HTMLElement>(".fig-drawer")!;

/// The Skylanders page with the drawer of the figure `atHats` was given open.
async function atFigure(used: UsedSkylander[]): Promise<HTMLElement> {
  const page = await atHats(used, { hats: threeHats() });
  railItem(page, "Every element")!.click();
  const tile = page.querySelector<HTMLElement>(`.fig[data-key="${used[0].id}-0"]`)!;
  // Still open from another test, with what was said of it there.
  if (tile.getAttribute("aria-pressed") === "true") tile.click();
  tile.click();
  await until(() => drawerOf(page).textContent!.includes(used[0].name), "the drawer");
  return page;
}

test("An upgrade without its picture has its number, and the game is offered to get it from", async () => {
  const one = (order: number, icon: string | null) => ({ kind: "basic", path: null, order, name: `Name ${order}`, description: "What it does", price: 500, icon, bought: false });
  const paths = [{ name: "One way", description: "a" }, { name: "Another", description: "b" }];
  const from = { title_id: "ICONS1", title: "Skylanders Trap Team", again: true, missing: true };
  for (const nav of [false, true]) {
    answer("skylander_upgrades", () => ({ paths, upgrades: [one(1, "/nowhere.png"), one(2, null)], read_from: from }));
    const page = onScreen(upgradesPage((await findUpgrades(played()))!, () => {}, nav));
    const without = keyed("upgrade:basic::2", page);
    check(without.querySelector(".up-number")!.textContent === "2" && !without.querySelector("img") && without.textContent!.includes("Name 2"), without.textContent!);
    const offer = page.querySelector(".up-offer")!.textContent!;
    check(offer.includes("missing their picture") && offer.includes("Get pictures again"), offer);
    answer("skylander_upgrades", () => ({ paths: [], upgrades: [], read_from: from }));
    const numbered = upgradesPage((await findUpgrades(played()))!, () => {}, nav).querySelector(".up-offer")!.textContent!;
    check(numbered.includes("to see what these upgrades are"), numbered);
  }
});

const keyed = <T extends HTMLElement = HTMLButtonElement>(key: string, within: ParentNode = document) => within.querySelector<T>(`[data-key="${key}"]`)!;

/// The page to change it on, opened from the drawer.
async function atChange(page: HTMLElement): Promise<HTMLElement> {
  await until(() => page.querySelector(".change-figure"), "the button that changes it");
  page.querySelector<HTMLButtonElement>(".change-figure")!.click();
  await until(() => page.querySelector(".changing"), "the page to change it on");
  return page.querySelector<HTMLElement>(".changing")!;
}

const pickLevel = (level: string) => {
  const field = keyed<HTMLSelectElement>("change:level");
  field.value = level;
  field.dispatchEvent(new Event("change"));
};

test("A Skylander's level, gold and upgrades are changed only as they are saved, and can be undone", async () => {
  const { figure, sent } = changeable(played());
  const page = await atFigure([figure]);
  await atChange(page);
  const line = () => page.querySelector(".up-changes")!.textContent!;
  check(line() === "Press an upgrade to add it or take it away.", line());
  pickLevel("20");
  keyed("upgrade:path:left:2").click();
  check(line().startsWith("Level 8 to 20, 1 upgrade added.") && line().includes("keeps a copy of Bash"), line());
  check(keyed("upgrade:path:left:2").textContent!.includes("Added"), "the card says it is added");
  const gold = keyed<HTMLInputElement>("change:gold");
  gold.value = "99999999";
  gold.dispatchEvent(new Event("input"));
  gold.dispatchEvent(new Event("blur"));
  check(gold.value === (65000).toLocaleString("en") && line().includes("gold"), `more gold than it can carry: ${gold.value}`);
  check(sent.length === 0, "it was changed before Save changes");
  keyed("change:save").click();
  await until(() => drawerOf(page).textContent!.includes("Bash is changed."), "word of the change");
  check(sent[0].path === figure.file && sent[0].sum === "as read", "the figure that was looked at");
  check(JSON.stringify(sent[0].wanted) === JSON.stringify({ level: 20, gold: 65000, upgrades: { basic: [true, true, true, true], path: [true, true, false], soul_gem: false } }), JSON.stringify(sent[0].wanted));
  check(!page.querySelector(".changing") && drawerOf(page).querySelector(".fig-stats")!.textContent!.includes("20"), "the drawer as it is now");

  let back: any;
  answer("restore_figure", (args) => void ((back = args), (figure.level = 8)));
  buttonSaying("Undo", drawerOf(page)).click();
  await until(() => drawerOf(page).textContent!.includes("Bash is as it was."), "it back as it was");
  check(back.path === figure.file && back.copy === "C:/copies/before.sky" && back.left === "as changed", JSON.stringify(back));
  check(drawerOf(page).querySelector(".fig-stats")!.textContent!.includes("8"), "the level it had");

  changeable(figure, { blocked: "Close Skylanders Giants first." });
  store.setView("library");
  store.setView("skylanders");
  await until(() => drawerOf(page).textContent!.includes("Close Skylanders Giants first."), "why not now, beside what was done");
});

test("Undo is gone once the page has been left, as the figure may have been played since", async () => {
  const { figure } = changeable(played());
  const page = await atFigure([figure]);
  const change = async (level: string) => {
    await atChange(page);
    pickLevel(level);
    keyed("change:save").click();
    await until(() => drawerOf(page).textContent!.includes("Bash is changed."), "word of the change");
  };
  await change("20");
  const said = "Bash has been played since the change, so it stays as it is. The one from before is among its earlier copies.";
  answer("restore_figure", () => {
    figure.level = 13;
    throw said;
  });
  buttonSaying("Undo", drawerOf(page)).click();
  await until(() => drawerOf(page).textContent!.includes(said), "why it wasn't undone");
  check(drawerOf(page).querySelector(".fig-stats")!.textContent!.includes("13"), "the level it has now");
  for (const playedThen of [false, true]) {
    store.setView("library");
    if (playedThen) figure.gold = 4200;
    called.length = 0;
    store.setView("skylanders");
    await until(() => called.includes("figure_change") && !drawerOf(page).textContent!.includes("Undo"), "the page without it");
    await new Promise((resolve) => setTimeout(resolve, 20));
    check(!drawerOf(page).textContent!.includes("is changed") && drawerOf(page).querySelector(".change-figure") !== null, drawerOf(page).textContent!);
    if (!playedThen) await change("19");
  }
});

test("Of two files with one name, the one shown is the one that is changed", async () => {
  const bin = wearing("Spyro", 16, { ...played(), name: "Spyro", id: 16, file: "C:/figures/Spyro.bin", level: 5, seconds: 900 });
  const sky = { ...bin, file: "C:/figures/Spyro.sky", level: 12, seconds: 60 };
  const { sent } = changeable(bin);
  answer("figure_change", ({ path }) => ({ sum: path, most_level: 20, most_gold: 65000, can_change_path: true, can_change_soul_gem: true, now: { ...(path === bin.file ? bin : sky) }, blocked: null }));
  const page = await atFigure([bin, sky]);
  const shows = () => `${drawerOf(page).querySelector(".fig-stats b")!.textContent} ${[...drawerOf(page).querySelectorAll(".fig-file")].map((row) => row.getAttribute("aria-pressed")).join()}`;
  check(shows() === "5 true,false", shows());
  drawerOf(page).querySelectorAll<HTMLElement>(".fig-file")[1].click();
  check(shows() === "12 false,true", shows());
  await atChange(page);
  check(keyed<HTMLSelectElement>("change:level").value === "12", keyed<HTMLSelectElement>("change:level").value);
  pickLevel("20");
  keyed("change:save").click();
  await until(() => sent.length === 1, "the change");
  check(sent[0].path === sky.file && sent[0].sum === sky.file, JSON.stringify(sent[0]));
  await until(() => drawerOf(page).textContent!.includes("Spyro is changed."), "word of it");
});

test("What a figure can't hold says why, and choosing the other path turns to it", async () => {
  const { figure } = changeable(played({ upgrades: { basic: [true, true, true, true], path: [false, false, false], soul_gem: false, other_path: [], wow_pow: false } }));
  const page = await atFigure([figure]);
  await atChange(page);
  const line = () => page.querySelector(".up-changes")!.textContent!;
  keyed("upgrade:path:right:1").click();
  check(line() === "Choose this path first.", line());
  keyed("path:right").click();
  check(line().includes("path chosen") && keyed("path:right").offsetParent === null && keyed("path:left").offsetParent !== null, line());
  check(document.activeElement === keyed("upgrade:path:right:1"), "the keyboard lost its place");
  keyed("change:max").click();
  check(["1", "2", "3"].every((order) => keyed(`upgrade:path:right:${order}`).textContent!.includes("Added")) && line().includes("Level 8 to 20"), line());
  keyed("change:cancel").click();
  buttonSaying("Leave", [...document.querySelectorAll(".scrim")].pop()).click();
});

test("A path that has to stay says so, and nothing is chosen", async () => {
  const { figure } = changeable(played(), { can_change_path: false });
  const page = await atFigure([figure]);
  await atChange(page);
  check(keyed("path:right").getAttribute("aria-disabled") === "true", "it looks as if it could be pressed");
  keyed("path:right").click();
  const said = page.querySelector(".up-changes")!.textContent!;
  check(said.includes("can't change its path") && keyed("path:right").offsetParent !== null, said);
  keyed("change:cancel").click();
});

test("A Sensei has its level, path and upgrades changed, and never its Soul Gem", async () => {
  const pen = wearing("King Pen", 601, { ...played(), name: "King Pen", id: 601, file: "C:/figures/King Pen.sky", class: "sensei" });
  const { figure, sent } = changeable(pen, { can_change_soul_gem: false });
  const page = await atFigure([figure]);
  await atChange(page);
  const line = () => page.querySelector(".up-changes")!.textContent!;
  const stays = "Omoio can't change a Sensei's Soul Gem.";
  check(line() === `Press an upgrade to add it or take it away. ${stays}`, line());
  check(page.querySelector(".up-told")!.textContent!.includes("Imaginators goes to level 20."), page.querySelector(".up-told")!.textContent!);
  const gem = keyed("upgrade:soul_gem::1");
  check(!gem.hasAttribute("aria-pressed") && gem.dataset.hint === undefined, "it looks as if it could be added");
  gem.click();
  check(line() === stays && gem.textContent!.includes("Not bought"), line());
  keyed("path:right").click();
  keyed("change:max").click();
  check(gem.textContent!.includes("Not bought"), "Max out took the Soul Gem");
  check(line().startsWith("Level 8 to 20, gold 4,120 to 65,000"), line());
  keyed("change:save").click();
  await until(() => drawerOf(page).textContent!.includes("King Pen is changed."), "word of the change");
  const asked = { level: 20, gold: 65000, path: "right", upgrades: { basic: [true, true, true, true], path: [true, true, true], soul_gem: false } };
  check(JSON.stringify(sent[0].wanted) === JSON.stringify(asked), JSON.stringify(sent[0].wanted));
  check(page.querySelector(".change-figure")!.textContent === "Change level and upgrades", page.querySelector(".change-figure")!.textContent!);
});

test("Leaving with something chosen asks first, and leaving with nothing doesn't", async () => {
  const { figure, sent } = changeable(played());
  const page = await atFigure([figure]);
  await atChange(page);
  pickLevel("12");
  keyed("change:cancel").click();
  const asked = () => [...document.querySelectorAll(".scrim")].find((each) => each.textContent!.includes("Leave without saving?"));
  check(asked() !== undefined, "it asks");
  check(document.activeElement?.textContent === "Keep changing", "Enter would leave");
  buttonSaying("Keep changing").click();
  check(keyed<HTMLSelectElement>("change:level").value === "12", "what was chosen is gone");
  pickLevel("8");
  keyed("change:cancel").click();
  check(!page.querySelector(".changing"), "it asked about nothing");
  await atChange(page);
  pickLevel("12");
  keyed("change:cancel").click();
  buttonSaying("Leave", [...document.querySelectorAll(".scrim")].pop()).click();
  check(!page.querySelector(".changing") && sent.length === 0, "it stays, or was changed");
});

test("A figure played since is shown as it is now, and one left broken can be put back", async () => {
  const { figure } = changeable(played());
  const page = await atFigure([figure]);
  await atChange(page);
  pickLevel("20");
  answer("change_figure", () => {
    figure.level = 9;
    throw { why: "played", said: "Bash has been played since you opened this page, so nothing was changed. This is how it is now." };
  });
  keyed("change:save").click();
  const line = () => page.querySelector(".up-changes")!;
  await until(() => line().textContent!.includes("has been played"), "why it wasn't changed");
  check(keyed<HTMLSelectElement>("change:level").value === "9", "the level it has now");

  pickLevel("20");
  answer("change_figure", () => {
    throw { why: "broken", said: "Bash couldn't be written." };
  });
  answer("figure_copies", () => [{ path: "C:/copies/newest.sky", taken: 2, before_change: true, level: 9, gold: 1, upgrades: 5 }, { path: "C:/copies/older.sky", taken: 1, before_change: false, level: 7, gold: 1, upgrades: 5 }]);
  let back = "";
  answer("restore_figure", ({ copy }) => void (back = copy));
  keyed("change:save").click();
  await until(() => keyed("change:back"), "the way back");
  keyed("change:back").click();
  await until(() => drawerOf(page).textContent!.includes("Bash is as it was."), "it back");
  check(back === "C:/copies/newest.sky", back);
});

test("Why a figure can't be changed now stands with the button, and another kind has none", async () => {
  const why = "Close Skylanders Giants first.";
  const { figure } = changeable(played(), { blocked: why });
  const page = await atFigure([figure]);
  await until(() => page.querySelector(".change-figure") && drawerOf(page).textContent!.includes(why), "why not");
  const button = page.querySelector<HTMLButtonElement>(".change-figure")!;
  check(button.getAttribute("aria-disabled") === "true", "it looks as if it could be pressed");
  button.click();
  check(!page.querySelector(".changing"), "it opened all the same");
  await until(() => drawerOf(page).textContent!.includes(why), "why not, once more");

  // A visit to a friend's game ends with the page still up.
  changeable(figure);
  button.click();
  await until(() => page.querySelector(".change-figure")?.getAttribute("aria-disabled") === null, "a button that can be pressed again");
  check(!drawerOf(page).textContent!.includes(why), "why not, when it can be");

  store.setView("library");
  answer("figure_change", () => null);
  called.length = 0;
  store.setView("skylanders");
  await until(() => called.includes("figure_change"), "asked again");
  await new Promise((resolve) => setTimeout(resolve, 20));
  check(!page.querySelector(".change-figure"), "a figure that can't be changed has the button");
});

test("An earlier copy says what it holds, and is put back once the player has said so", async () => {
  const { figure } = changeable(played());
  answer("figure_copies", () => [{ path: "C:/copies/1.sky", taken: 1, before_change: true, level: 7, gold: 3020, upgrades: 4 }]);
  let back: any;
  answer("restore_figure", (args) => void (back = args));
  const page = await atFigure([figure]);
  buttonSaying("Earlier copies", drawerOf(page)).click();
  await until(() => document.querySelector(".scrim .setting"), "the copies");
  const sheet = document.querySelector<HTMLElement>(".scrim")!;
  check(sheet.textContent!.includes("Level 7 · 3,020 gold · 4 upgrades · Before you changed it"), sheet.textContent!);
  buttonSaying("Put it back", sheet).click();
  check(back === undefined, "put back at the first press");
  buttonSaying("Replace Bash?", sheet).click();
  await until(() => sheet.textContent!.includes("Bash is back as it was then."), "word of it");
  check(back.path === figure.file && back.copy === "C:/copies/1.sky", JSON.stringify(back));
});

test("One figure file that is added opens in the drawer, and more are told of one by one", async () => {
  const { figure } = changeable(played());
  const page = await atFigure([figure]);
  answer("shows_skylanders", () => true);
  answer("plugin:dialog|open", () => ["D:/dumps/bash.bin"]);
  let asked: any;
  answer("add_figures", (args) => ((asked = args), [{ file: "bash.bin", is: "added", name: "Bash", path: figure.file, toy: "skylanders" }]));
  drawerOf(page).querySelector<HTMLElement>(".d-close")!.click();
  buttonSaying("Add figures", page).click();
  await until(() => drawerOf(page).textContent!.includes("Bash is added. Your own file stays where it was."), "the new figure");
  check(asked.paths[0] === "D:/dumps/bash.bin" && asked.beside === false && !document.querySelector(".scrim"), JSON.stringify(asked));

  const files = ["a.bin", "b.bin", "c.bin"];
  answer("plugin:dialog|open", () => files);
  answer("add_figures", ({ paths, beside }) =>
    beside
      ? [{ file: paths[0], is: "added", name: "Bash 2", path: "C:/figures/Bash 2.sky", toy: "skylanders" }]
      : [
          { file: "a.bin", is: "added", name: "Hex", path: "C:/figures/Hex.sky", toy: "skylanders" },
          { file: "b.bin", is: "there", name: "Bash", path: figure.file, other_save: true, level: 8, level_in_file: 14 },
          { file: "c.bin", is: "left", said: "This file is damaged." },
        ]
  );
  buttonSaying("Add figures", page).click();
  await until(() => document.querySelector(".scrim .setting"), "what came of each");
  const sheet = document.querySelector<HTMLElement>(".scrim")!;
  const says = () => sheet.textContent!;
  check(says().includes("1 figure added.") && !says().includes("a.bin") && says().includes("as Bash at level 8. This file is at level 14.") && says().includes("This file is damaged."), says());
  buttonSaying("Add it too", sheet).click();
  await until(() => says().includes("Added as Bash 2."), "the second one");
  check(says().includes("2 figures added."), says());
});

test("Figure files dropped on the window go in with the figures, and a game beside them is imported", async () => {
  const { figure } = changeable(played());
  await atFigure([figure]);
  answer("shows_skylanders", () => true);
  answer("dropped_figures", ({ paths }) => paths.filter((path: string) => path.endsWith(".sky")).concat(paths.includes("D:\\figures") ? ["D:\\figures\\one.sky"] : []));
  const added: string[][] = [];
  answer("add_figures", ({ paths }) => (added.push(paths), paths.map((file: string) => ({ file, is: "left", said: "No." }))));
  await watchForDroppedGames();
  const position = { x: 1, y: 1 };
  const over = document.querySelector<HTMLElement>(".drop-over")!;
  try {
    send("tauri://drag-enter", { paths: ["D:\\bash.sky"], position });
    await until(() => over.textContent!.includes("Drop to add figures"), "what it will do");
    send("tauri://drag-enter", { paths: ["D:\\game.iso", "D:\\bash.sky"], position });
    await until(() => over.textContent!.includes("Drop to import"), "a game is imported");
    send("tauri://drag-drop", { paths: ["D:\\figures"], position });
    await until(() => added.length === 1, "the folder's figures");
    check(added[0].join() === "D:\\figures\\one.sky" && !over.classList.contains("on"), added.join());
    await until(() => document.querySelector(".scrim"), "what came of it");
    check(!called.includes("look_for_games") && !called.some((command) => command.startsWith("import")), called.join());
  } finally {
    over.remove();
  }
});

test("Big Picture says what a Skylander is besides its element", async () => {
  const pen = wearing("King Pen", 601, { ...played(), name: "King Pen", id: 601, file: "C:/figures/King Pen.sky", class: "sensei" });
  const { figure } = changeable(pen, { can_change_soul_gem: false });
  answer("used_skylanders", () => [figure]);
  answer("skylanders_collection", () => ({ games: ["imaginators"], used: [], figures: [], pictures: {} }));
  const { kit, show } = bigPictureKit();
  let opened: Screen | undefined;
  const page = show(skylandersScreen({ ...kit, open: (screen) => void (opened = screen) }, (input) => input));
  const tile = () => [...page.querySelectorAll<HTMLElement>(".nav")].find((each) => each.textContent!.includes("King Pen"));
  await until(tile, "King Pen");
  tile()!.click();
  const his = show(opened!);
  check(his.querySelector(".bp-figure .sky-element")?.textContent?.endsWith("Sensei") === true, his.querySelector(".sky-element")?.textContent ?? "no line");
});

test("Big Picture changes a Skylander, and asks before another place takes the page away", async () => {
  const { figure, sent } = changeable(played());
  answer("used_skylanders", () => [figure]);
  answer("skylanders_collection", () => ({ games: ["giants"], used: [], figures: [], pictures: {} }));
  answer("pads_connected", () => []);
  answer("get_settings", () => ({}));
  answer("portal_button", () => "Guide");
  answer("figure_copies", () => []);
  const page = onScreen(renderBigPicture());
  store.setPlaying(null);
  store.setGames([]);
  store.setShowsSkylanders(true);
  store.setBigPicture({ on: true, suspended: false });
  try {
    const nav = (words: string) => [...page.querySelectorAll<HTMLElement>(".nav")].find((each) => each.textContent!.includes(words));
    const press = async (words: string) => {
      await until(() => nav(words), words);
      nav(words)!.click();
    };
    await press("Skylanders");
    await press("Bash");
    await press("Change level and upgrades");
    await until(() => page.querySelector(".changing"), "the page to change it on");
    keyed("upgrade:path:left:2", page).click();
    check(keyed("upgrade:path:left:2", page).textContent!.includes("Added"), "it is added");
    keyed("top:library", page).click();
    await until(() => page.textContent!.includes("Leave without saving?"), "it asks");
    await press("Keep changing");
    check(page.querySelector(".changing") !== null && sent.length === 0, "it left");
    keyed("change:level", page).click();
    await press("15");
    await until(() => keyed("change:level", page).textContent === "Level 15", "the level picked");
    keyed("change:save", page).click();
    await until(() => page.textContent!.includes("Bash is changed."), "word of the change");
    check(sent[0].wanted.level === 15 && nav("Undo") !== undefined, JSON.stringify(sent));
    const said = "Bash has been played since the change, so it stays as it is. The one from before is among its earlier copies.";
    answer("restore_figure", () => {
      figure.gold = 4321;
      throw said;
    });
    await press("Undo");
    await until(() => page.querySelector(".bp-list-note")?.textContent === said, "why it wasn't undone");
    check(page.querySelector(".bp-figure")!.textContent!.includes("4,321"), "the gold it has now");
    let back = "";
    answer("restore_figure", ({ copy, left }) => void (back = `${copy} ${left}`));
    await press("Undo");
    await until(() => page.textContent!.includes("Bash is as it was."), "it back");
    check(back === "C:/copies/before.sky as changed", back);
  } finally {
    store.setBigPicture({ on: false, suspended: false });
  }
});

test("A game whose drive comes back is no longer Offline, without a restart", async () => {
  const game = (available: boolean) => ({ ...OWNED, set_up: true, available }) as Game;
  const reads = () => called.filter((command) => command === "list_games").length;
  const settled = () => new Promise((resolve) => setTimeout(resolve, 20));
  const clock = performance.now.bind(performance);
  let later = 0;
  performance.now = () => clock() + later;
  const comeBack = async () => {
    later += 6000;
    window.dispatchEvent(new Event("focus"));
    await settled();
  };
  try {
    store.setPlaying(null);
    store.setBigPicture({ on: false, suspended: false });
    let there = false;
    answer("list_games", () => [game(there)]);
    watchForOffline();

    store.setGames([game(true)]);
    await comeBack();
    check(reads() === 0, "looked with every game there");

    const shown = [game(false)];
    store.setGames(shown);
    await comeBack();
    check(reads() === 1 && store.get().games === shown, "a list that says the same isn't shown again");
    window.dispatchEvent(new Event("focus"));
    await settled();
    check(reads() === 1, "looked twice within a few seconds");

    there = true;
    store.setPlaying({ ...OWNED } as unknown as Parameters<typeof store.setPlaying>[0]);
    await comeBack();
    check(reads() === 1, "looked while a game runs");
    store.setPlaying(null);
    await comeBack();
    check(reads() === 2 && store.get().games![0].available, "it can be played again");

    store.setGames([game(false)]);
    later += 6000;
    store.setBigPicture({ on: true, suspended: false });
    await settled();
    check(reads() === 3 && store.get().games![0].available, "and in Big Picture, as it opens");
    store.setGames([game(false)]);
    await comeBack();
    check(reads() === 3, "looked from under Big Picture");

    store.setBigPicture({ on: false, suspended: false });
    let say!: (games: Game[]) => void;
    answer("list_games", () => new Promise<Game[]>((resolve) => (say = resolve)));
    const other = (there: boolean) => ({ ...game(there), title_id: "BLES00000" });
    store.setGames([game(false), other(false)]);
    await comeBack();
    check(reads() === 4, "looks again");
    const found = [game(true), other(false)];
    store.setGames(found);
    say([game(false), other(true)]);
    await settled();
    check(store.get().games === found, "a slow look put its old list over a newer one");
  } finally {
    performance.now = clock;
    store.setBigPicture({ on: false, suspended: false });
    store.setGames([]);
  }
});

test("Where a hat, trinket or treasure is found is said in whole sentences", wordsOnWhere);
for (const [name, how] of FINDS) test(name, how);

test("The portal menu offers the copy its pictures need, by keyboard, and it waits for the game to close", async () => {
  const large = { need: 18 * 2 ** 30, free: 60 * 2 ** 30 };
  const found = { folder: "", names: [], elsewhere: {}, to_get: true, by_itself: false, copy: large, unreadable: false, title_id: "PICT1" };
  const key = (name: string) => document.dispatchEvent(new KeyboardEvent("keydown", { key: name, bubbles: true, cancelable: true }));
  const line = (menu: HTMLElement) => menu.querySelector<HTMLElement>(".portal-get-pictures");
  const spyro = { name: "Spyro", path: "C:/Spyro.sky", id: 16, variant: 0, kind: "character", element: "magic", brought: false } as const;
  answer("figure_pictures", () => found);
  const menu = await portalMenu("swapforce", "wiiu", "none", [spyro], MADE);
  await until(() => line(menu)?.textContent!.includes("18 GB"), "the offer");
  check(!menu.querySelector(".portal-get-pictures .sel") && menu.querySelector(".portal-item.sel") !== null, "it starts on a figure");
  key("ArrowUp");
  check(menu.querySelector(".portal-get-pictures .sel") !== null && !menu.querySelector(".portal-item.sel"), "up goes to the button, and only there");
  key("ArrowDown");
  check(menu.querySelector(".portal-item.sel") !== null, "and down comes back");

  // Nothing done from the button may reach the figure under it.
  const saves = () => [...menu.querySelectorAll<HTMLElement>(".portal-tab")].find((tab) => tab.textContent!.startsWith("Saved"))!;
  saves().click();
  await until(() => menu.querySelector(".portal-foot")!.textContent!.includes("Hold to delete"), "a saved figure");
  key("ArrowUp");
  check(menu.querySelector(".portal-get-pictures .sel") !== null, "on the button again");
  check(!menu.querySelector(".portal-foot")!.textContent!.includes("Hold to delete"), "nothing to delete from there");
  key("F3");
  check(!menu.querySelector(".portal-get-pictures .sel"), "the search takes the selection along");
  menu.querySelector("input")!.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true, cancelable: true }));
  check(localStorage.getItem("pictures-copy-PICT1") === null, "Enter there says yes to no copy");
  key("Escape");

  key("ArrowUp");
  key("Enter");
  check(localStorage.getItem("pictures-copy-PICT1") === "yes" && !line(menu)!.querySelector("button"), "said yes to");
  check(line(menu)!.textContent!.includes("once you close the game") && !called.includes("get_figure_pictures"), line(menu)!.textContent!);
  localStorage.removeItem("pictures-copy-PICT1");

  answer("figure_pictures", () => ({ ...found, copy: { ...large, free: 2 ** 30 } }));
  await portalMenu("swapforce", "wiiu", "none", [spyro], MADE);
  await until(() => line(menu)?.textContent!.includes("only 1 GB is free"), "no room for it");
  check(!line(menu)!.querySelector("button"), "nothing to press then");

  answer("figure_pictures", () => ({ ...found, copy: null, to_get: false, unreadable: true }));
  await portalMenu("giants", "wii", "none", [spyro], MADE);
  await until(() => line(menu)?.textContent!.includes("your other Skylanders games"), "where they come from");
  answer("figure_pictures", () => ({ ...found, copy: null, to_get: false, unreadable: true, elsewhere: { "16-0000": "s.png" } }));
  await portalMenu("giants", "wii", "none", [spyro], MADE);
  await until(() => !line(menu), "nothing to say once another game gives them");
  answer("figure_pictures", () => ({ ...found, copy: null, to_get: false, unreadable: true, encrypted: true }));
  await portalMenu("giants", "ps3", "none", [spyro], MADE);
  await until(() => line(menu)?.textContent!.includes("encrypted PS3 disc image"), "why not");
  answer("figure_pictures", () => ({ ...found, copy: null, to_get: false }));
});

test("Figure pictures come by themselves, give way to a game, and take no large copy unasked", async () => {
  const game = (id: string) => ({ ...OWNED, title_id: id, toy: "skylanders", toy_menu: true, figure_pictures: true, set_up: true, available: true }) as Game;
  const ways: Record<string, object> = {
    AUTO1: { to_get: true, by_itself: true, copy: null },
    AUTO2: { to_get: true, by_itself: false, copy: { need: 2 ** 34, free: 2 ** 36 } },
    AUTO3: { to_get: false, by_itself: false, copy: null },
    AUTO4: { to_get: true, by_itself: false, copy: null },
    // A copy that may be of this game lies beside it.
    AUTO5: { to_get: true, by_itself: true, copy: { need: 2 ** 34, free: 2 ** 36 } },
  };
  let looked = 0;
  answer("figure_pictures", ({ titleId }) => {
    looked += 1;
    return { folder: "", names: [], elsewhere: {}, unreadable: false, title_id: titleId, ...ways[titleId] };
  });
  answer("list_games", () => store.get().games);
  const read = reading();
  const asked: { titleId: string; copy: boolean }[] = [];
  answer("get_figure_pictures", (args) => {
    asked.push(args as (typeof asked)[number]);
    return new Promise((resolve, reject) => Object.assign(read, { end: resolve, fail: reject }));
  });
  getPicturesByThemselves(0);
  try {
    store.setGames(["AUTO4", "AUTO2", "AUTO3", "AUTO1"].map(game));
    await until(() => asked.length === 1, "the read");
    check(asked[0].titleId === "AUTO1" && !asked[0].copy, JSON.stringify(asked));

    // Play is pressed: the read stops before the game is there.
    let started!: () => void;
    const start = whileStarting(() => new Promise<void>((resolve) => (started = resolve)));
    check(called.includes("stop_figure_pictures"), "it gives way as Play is pressed");
    await settle();
    store.setPlaying({ title_id: "X", title: "A game", console: "ps3" });
    started();
    await start;
    await settle();
    const before = looked;
    store.setGames(["AUTO4", "AUTO2", "AUTO3", "AUTO1"].map(game));
    await settle();
    check(asked.length === 1 && looked === before, "nor is a disc looked at beside the game");
    // Said yes to in the menu over it.
    localStorage.setItem("pictures-copy-AUTO2", "yes");
    store.setPlaying(null);
    await until(() => asked.length === 2, "after the game");
    check(asked[1].titleId === "AUTO2" && asked[1].copy, JSON.stringify(asked));
    read.end({ pictures: 9 });
    await until(() => asked.length === 3, "the one that made way");
    check(asked[2].titleId === "AUTO1" && localStorage.getItem("pictures-copy-AUTO2") === null, JSON.stringify(asked));
    read.fail("Couldn't read the pictures out of the game.");
    await settle();
    store.setGames(["AUTO4", "AUTO2", "AUTO3", "AUTO1"].map(game));
    await settle();
    check(asked.length === 3, "no game again");

    // One the player asks for goes first.
    store.setGames([game("AUTO5")]);
    await until(() => asked.length === 4, "one that may have a copy beside it");
    check(asked[3].titleId === "AUTO5" && !asked[3].copy, JSON.stringify(asked));
    const wanted = readFigures("ASKED1");
    await until(() => asked.length === 5, "the player's own");
    check(asked[4].titleId === "ASKED1", JSON.stringify(asked));
    read.end({ pictures: 3 });
    await wanted;
    check(figureRead("ASKED1").got === 3 && !wasTried("AUTO5"), "and the other is still to do");
  } finally {
    store.setPlaying(null);
    store.setGames([]);
  }
});

/// The last one, since the game's page goes on listening and wants more of a game
/// than the others here have.
test("A game's volume is kept from its page and from Big Picture, and one that can't be goes back", async () => {
  let kept: number | null = null;
  let refused = false;
  answer("game_volume", () => kept);
  answer("set_game_volume", ({ percent }) => {
    if (refused) throw "The drive is full.";
    kept = percent;
  });
  answer("game_modes", () => ({ offered: false, on: null, paused: null }));
  answer("get_settings", () => ({}));
  const game = { ...OWNED, set_up: true, available: true, features: {}, played_seconds: 0 } as unknown as Game;
  const page = onScreen(renderGamePage());
  store.setPlaying(null);
  store.setView("library");
  store.setGames([game]);
  store.setSelected(game.title_id);
  const line = page.querySelector<HTMLElement>("#detail-volume")!;
  const slider = line.querySelector("input")!;
  await until(() => line.textContent!.includes("Not set"), "that none is chosen");
  slider.value = "35";
  slider.dispatchEvent(new Event("input"));
  check(line.textContent!.includes("35%") && kept === null, "it follows the hand and waits to save");
  slider.dispatchEvent(new Event("change"));
  await until(() => kept === 35, "keeping it");

  const waiting: (() => void)[] = [];
  answer("set_game_volume", ({ percent }) => new Promise<void>((resolve) => waiting.push(() => resolve((kept = percent)))));
  const press = (percent: string) => {
    slider.value = percent;
    slider.dispatchEvent(new Event("change"));
  };
  await new Promise((resolve) => setTimeout(resolve, 20));
  press("40");
  press("45");
  press("50");
  check(waiting.length === 1, "one save at a time, or the older could land last");
  waiting[0]();
  await until(() => waiting.length === 2, "the one it ended on");
  waiting[1]();
  await until(() => kept === 50, "the last one kept");
  answer("set_game_volume", ({ percent }) => {
    if (refused) throw "The drive is full.";
    kept = percent;
  });
  await new Promise((resolve) => setTimeout(resolve, 20));
  press("35");
  await until(() => kept === 35, "back to 35");
  refused = true;
  slider.value = "80";
  slider.dispatchEvent(new Event("change"));
  await until(() => slider.value === "35", "the slider going back");
  check(page.querySelector("#detail-list-note")!.textContent === "The drive is full.", "and why");
  refused = false;

  answer("report_game", () => "Omoio report, A game.txt");
  const report = page.querySelector<HTMLButtonElement>("#detail-report")!;
  // A sheet an earlier test left keeps the page out of reach.
  document.getElementById("app")!.inert = false;
  report.focus();
  report.click();
  check(report.disabled, "one report at a time");
  await until(() => report.textContent!.includes("called Omoio report, A game.txt"), "where the report is");
  check(document.activeElement === report, "and back on the row the wait took the focus from");
  answer("report_game", () => {
    throw "Couldn't put the report on the desktop.";
  });
  report.click();
  slider.focus();
  await until(() => report.textContent!.includes("Couldn't put the report"), "why there is none");
  check(document.activeElement === slider, "the focus stays where someone moved it");
  store.setSelected(null);

  answer("pads_connected", () => [PAD]);
  answer("portal_button", () => "Guide");
  answer("first_start", () => null);
  const big = onScreen(renderBigPicture());
  document.body.classList.add("bp-on");
  store.setBigPicture({ on: true, suspended: false });
  // Home is drawn once more as Big Picture has come up.
  await until(() => big.querySelector(`[data-game="${game.title_id}"]`) && big.textContent!.includes(PAD.name), "Home");
  big.querySelector<HTMLElement>(`[data-game="${game.title_id}"]`)!.click();
  const button = () => big.querySelector<HTMLElement>('[data-key="game:volume"]');
  await until(() => button()?.textContent!.includes("35%"), "the volume on its button");
  button()!.click();
  await until(() => big.querySelector(".bp-pick.on"), "the list");
  check(big.querySelector(".bp-pick.on")!.textContent === "35%", "one between the steps is still the one it has");
  [...big.querySelectorAll<HTMLElement>(".bp-pick")].find((each) => each.textContent === "20%")!.click();
  await until(() => button()!.textContent!.includes("20%"), "the new one");
  check((kept as number | null) === 20, `kept ${kept}`);
  store.setBigPicture({ on: false, suspended: false });
  document.body.classList.remove("bp-on");
  store.setGames([]);
});

const results: { name: string; failed?: string }[] = [];
for (const { name, run } of tests) {
  begin();
  try {
    await run();
    results.push({ name });
  } catch (err) {
    results.push({ name, failed: err instanceof Error ? (err.stack ?? err.message) : String(err) });
  }
  // A sheet still open would keep the page behind it out of reach.
  for (const left of document.querySelectorAll(".scrim")) {
    document.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", cancelable: true }));
    left.remove();
  }
}
await fetch("/results", { method: "POST", body: JSON.stringify(results) });
