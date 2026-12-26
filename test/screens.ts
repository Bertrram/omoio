import { answer, begin, called, send } from "./backend";
import "../src/styles/tokens.css";
import "../src/styles/elements.css";
import "../src/styles/app.css";
import "../src/styles/bigpicture.css";
import "../src/styles/modes.css";
import type { Game, Listing, Mode, ModesSetup, Run, RunMember } from "../src/api";
import { renderBigPicture } from "../src/bigpicture/bigPicture";
import type { Kit, Screen } from "../src/bigpicture/kit";
import { padScreen } from "../src/bigpicture/pad";
import { savesScreen, settingsScreen } from "../src/bigpicture/settings";
import { renderDetail } from "../src/components/detail";
import { openGameSettings } from "../src/components/gameSettingsSheet";
import { importDropped, openImportSheet } from "../src/components/importSheet";
import { openSaves } from "../src/components/savesSheet";
import { renderTitlebar } from "../src/components/titlebar";
import { openUpdates } from "../src/components/updatesSheet";
import { figureMenu, hostPuts, type Figures } from "../src/coop/toyFigures";
import { start } from "../src/coop/visitWords";
import { pressAsk } from "../src/menu/ask";
import { notify } from "../src/menu/notices";
import { borrow, here, page as modePage, reload, turnTo, type Host } from "../src/modes/host";
import { arrived, claims, forgetGuest } from "../src/modes/modes";
import { playNow, putOn, runBody } from "../src/modes/run";
import { setUp } from "../src/modes/setup";
import { store } from "../src/state";
import { renderCatalogue } from "../src/views/catalogue";
import { renderController } from "../src/views/controller";
import { renderHomebrew } from "../src/views/homebrew";
import { renderLibrary } from "../src/views/library";
import { renderLogs } from "../src/views/logs";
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
    made_in: null,
    inputs: PLACES,
    consoles: [{ console: "ps3", name: "PS3", buttons: { South: "Cross", East: "Circle" } }],
    keyboard: { pad: { device: "Keyboard", name: "Keyboard and mouse", handler: "Keyboard", family: "keyboard" }, keys: [], refused: [], defaults: {}, mouse_range: [10, 300] },
    unread: 0,
    switch_2: false,
    in_doubt: [],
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
    redraw: draw,
    ask: () => {},
    pick: async () => null,
    record: async () => null,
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
    title: titleId, console: "ps3", console_name: "PS3", portal: "", rating: "It doesn't start yet.", problem: "", figures: "", better: "",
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

const OWNED = { title_id: "BLES00001", title: "A game", console: "ps3", features: { updates: false } } as Game;
const UNREAD = "Omoio couldn't read the copies.";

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
  ({ game: "trap_team", without_senseis: false, elements: ["magic"], saved: 20, timed: true, two, daily: { day: 1, rule: "in_order", next_at: 0, tried: false } }) as unknown as ModesSetup;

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

test("A friend with no figures of their own reads who puts one on", async () => {
  answer("visit_figures", () => []);
  const now: Figures = { t: "figures", on: [], mine: [], said: null };
  const menu = figureMenu(now, { host: "Mia" }, () => {}, () => {});
  onScreen(menu.box);
  await until(() => menu.box.textContent!.includes("none for this game yet"), "what the menu is for");
  check(menu.box.textContent!.includes("Mia puts one on for you"), menu.box.textContent!);
  check(!menu.box.textContent!.includes("Then yours can go on"), "it says two things at once");
  check(menu.does() === "", "a button that does nothing is offered");
});

test("A friend whose game takes no figures of theirs is told who puts them on", async () => {
  const visit = { ...start, host: "Mia", title: "Skylanders Giants", way: "two" as const, phase: "playing" as const };
  check(hostPuts(visit)!.startsWith("Mia puts the figures on for both of you."), "who puts them on");
  check(hostPuts({ ...visit, figures: true }) === null, "they have a menu for it");
  check(hostPuts({ ...visit, title: "Tekken 6" }) === null, "a game without figures");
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
