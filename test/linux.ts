import { answer, begin, called, send } from "./backend";
import type { Game } from "../src/api";
import { savesScreen, settingsScreen } from "../src/bigpicture/settings";
import type { Kit, Screen } from "../src/bigpicture/kit";
import { renderTitlebar } from "../src/components/titlebar";
import { BUTTONS_AS_HELP } from "../src/components/padNames";
import { openWhatsNew } from "../src/components/whatsNew";
import { startUpdateChecks } from "../src/components/omoioUpdate";
import { settingsCards } from "../src/views/settings";
import { renderController } from "../src/views/controller";
import { DRIVER, driverLine } from "../src/coop/words";
import { pictureOf, readPictures } from "../src/menu/pictures";
import { asking, pressAsk } from "../src/menu/ask";
import { gameHint, openGame } from "../src/menu/game";
import { inviteHint, inviteWords, lookForFriends } from "../src/menu/invite";
import { dialogExtensions, linux } from "../src/system";
import { typed } from "../src/coop/session";
import { friendScreen, openJoin } from "../src/coop/screen";
import { store } from "../src/state";

/// What Omoio must never say to someone on Linux.
const FORBIDDEN = /Windows|Visual C\+\+|SmartScreen|Game Bar|DS4Windows|Task Manager|Recycle|\.exe\b|XInput|\b[A-Z]:\\/;

const results: { name: string; failed?: string }[] = [];

async function test(name: string, run: () => Promise<void>): Promise<void> {
  begin();
  try {
    await run();
    results.push({ name: `On Linux: ${name}` });
  } catch (err) {
    results.push({ name: `On Linux: ${name}`, failed: err instanceof Error ? (err.stack ?? err.message) : String(err) });
  }
  document.querySelectorAll(".scrim").forEach((left) => left.remove());
}

/// Every word a player can read or be told of an element.
function words(of: Element): string {
  const said = [of, ...of.querySelectorAll("*")].flatMap((each) =>
    ["title", "aria-label", "placeholder", "alt"].map((name) => each.getAttribute(name) ?? "")
  );
  return [of.textContent ?? "", ...said].join(" ");
}

function clean(text: string): void {
  const found = FORBIDDEN.exec(text);
  if (found) throw new Error(`Said "${text.slice(Math.max(0, found.index - 80), found.index + 80)}"`);
}

function onScreen(content: Element): Element {
  document.getElementById("app")!.replaceChildren(content);
  return content;
}

const PAD = { device: "Pad 1", name: "Xbox controller 1", handler: "SDL", family: "xbox" };

const PLACES = "South East West North Back Guide Start LB RB LT RT LS RS Up Down Left Right".split(" ").concat(
  ["LS", "RS"].flatMap((stick) => ["Y+", "Y-", "X-", "X+"].map((way) => `${stick} ${way}`))
);
const PLAIN = Object.fromEntries(PLACES.map((place) => [place, place]));

function controllers(more: object): object {
  const keyboard = { device: "Keyboard", name: "Keyboard and mouse", handler: "Keyboard", family: "keyboard" };
  return {
    connected: [PAD], players: [{ pad: PAD, connected: true, buttons: PLAIN, mouse: 100 }], pads: [PAD],
    saved: true, own: false, made_in: null, inputs: PLACES, consoles: [{ console: "ps3", name: "PS3", buttons: {} }],
    keyboard: { pad: keyboard, keys: [], refused: [], defaults: {}, mouse_range: [10, 300] },
    unread: 0, switch_2: false, in_doubt: [], ...more,
  };
}

await test("the system is told to the pages", async () => {
  if (!linux) throw new Error("the pages think they are on Windows");
  for (const text of Object.values(DRIVER)) clean(text);
  for (const state of ["ready", "missing", "no-permission", "no-module", "installing", "declined", "restart", "silent"] as const) {
    clean(driverLine({ state }));
  }
});

await test("the bar at the top and the controllers page name nothing of Windows", async () => {
  answer("pads_connected", () => []);
  clean(words(onScreen(renderTitlebar())));
  answer("get_settings", () => ({ buttons_shown_as: "" }));
  answer("steam_running", () => false);
  for (const more of [
    { connected: [], unread: 1 },
    { in_doubt: [{ name: "A pad", eight_bit_do: false }] },
    { in_doubt: [{ name: "A pad", eight_bit_do: true }] },
  ]) {
    answer("controller_view", () => controllers(more));
    const page = onScreen((await renderController()).content);
    clean(words(page));
  }
  clean(BUTTONS_AS_HELP);
});

await test("About offers no update of Omoio itself and says how one comes", async () => {
  answer("get_settings", () => ({ auto_update: true }));
  answer("plugin:app|version", () => "0.5.2");
  const about = document.createElement("div");
  about.append(...(await settingsCards("about")));
  const said = words(onScreen(about));
  clean(said);
  if (!said.includes("installing a newer package")) throw new Error(said);
  if (/Check for updates|Update Omoio automatically/.test(said)) throw new Error("the updater is still offered");
});

await test("no check for an update of Omoio is started", async () => {
  startUpdateChecks();
  if (document.querySelector(".omoio-update")) throw new Error("its prompt is in place");
});

await test("the news of a version leave out what was about Windows", async () => {
  answer("whats_new_seen", () => null);
  openWhatsNew();
  clean(words(document.querySelector(".scrim")!));
});

await test("Big Picture's settings and saved games name nothing of Windows", async () => {
  answer("get_settings", () => ({ copy_saves_after_play: true, auto_update: true }));
  answer("game_saves", () => [true, [], null]);
  const host = document.createElement("div");
  const draw = (screen: Screen) => host.replaceChildren(screen.draw());
  const kit: Kit = {
    open: () => {}, redraw: draw, ask: () => {}, pick: async () => null, record: async () => null, say: clean, resize: () => {},
  };
  const game = { title_id: "BLES00001", title: "A game", console: "ps3", features: { updates: false } } as Game;
  for (const screen of [settingsScreen(kit, (input) => input), savesScreen(kit, game, "home")]) {
    draw(screen);
    await new Promise((resolve) => setTimeout(resolve, 100));
    clean(words(onScreen(host)));
  }
});

await test("toy menu picture URLs use forward slashes on POSIX folders", async () => {
  answer("figure_pictures", () => ({
    folder: "/home/player/with\\backslash/ABC",
    names: ["42"],
    elsewhere: {},
    to_get: false,
  }));
  await readPictures();
  const src = pictureOf(42);
  if (!src) throw new Error("expected a picture URL");
  const decoded = decodeURIComponent(src);
  if (!decoded.endsWith("/ABC/42.png")) throw new Error(`unexpected path ${decoded}`);
});

await test("file dialog filters include uppercase extensions on Linux", async () => {
  const pup = dialogExtensions(["pup"]);
  if (!pup.includes("pup") || !pup.includes("PUP")) throw new Error(`missing PUP in ${pup.join(",")}`);
  const mix = dialogExtensions(["sky", "7z"]);
  if (!mix.includes("SKY") || !mix.includes("7Z")) throw new Error(`missing upper in ${mix.join(",")}`);
});

/// The menu over a game as far as a question needs it.
function menu(): Element {
  const root = document.createElement("div");
  root.id = "portal";
  return onScreen(root);
}

/// Lets the answers asked of the backend arrive.
const settled = () => new Promise((resolve) => setTimeout(resolve, 20));

const rows = () => [...document.querySelectorAll(".portal-copy")].map((row) => row.textContent);

await test("the menu over a fullscreen game leaves fullscreen with the pad", async () => {
  menu();
  answer("game_fills_screen", () => true);
  answer("set_game_fullscreen", (args) => {
    if (args.fullscreen !== false) throw new Error("asked to fill the screen");
  });
  answer("close_portal_menu", () => null);
  if (gameHint(() => true).length !== 1) throw new Error("no button says Game");
  const done = openGame(() => true);
  await settled();
  if (rows().join() !== "Leave fullscreen,Big Picture,Stop game") throw new Error(`offered ${rows().join()}`);
  pressAsk("South");
  await done;
  if (called.join() !== "game_fills_screen,set_game_fullscreen,close_portal_menu") throw new Error(called.join());
});

await test("the menu over a game in a window stops it only once confirmed", async () => {
  menu();
  answer("game_fills_screen", () => false);
  answer("close_portal_menu", () => null);
  answer("stop_game", () => null);
  for (const sure of [false, true]) {
    const done = openGame(() => true);
    await settled();
    if (rows().join() !== "Big Picture,Stop game") throw new Error(`offered ${rows().join()}`);
    pressAsk("Down");
    pressAsk("South");
    await settled();
    if (rows().join() !== "Cancel,Stop game") throw new Error(`asked ${rows().join()}`);
    if (called.includes("stop_game")) throw new Error("stopped before it was asked");
    if (sure) pressAsk("Down");
    pressAsk("South");
    await done;
    if (called.includes("stop_game") !== sure) throw new Error(called.join());
  }
  if (called.indexOf("close_portal_menu") > called.indexOf("stop_game")) throw new Error(called.join());
});

await test("the menu over a game goes to Big Picture without stopping it", async () => {
  menu();
  answer("game_fills_screen", () => false);
  answer("set_big_picture", (args) => {
    if (args.on !== true) throw new Error("asked to leave it");
  });
  const done = openGame(() => true);
  await settled();
  pressAsk("South");
  await done;
  if (called.join() !== "game_fills_screen,set_big_picture") throw new Error(called.join());
});

await test("a menu that closed meanwhile asks nothing about the game", async () => {
  menu();
  answer("game_fills_screen", () => true);
  await openGame(() => false);
  if (asking()) throw new Error("a question came up in a closed menu");
});

await test("Game in a menu holds the invite, which the same button gives on Windows", async () => {
  menu();
  answer("coop_state", () => ({ side: null, step: "idle" }));
  answer("coop_for_friends", () => true);
  answer("game_fills_screen", () => false);
  answer("coop_open_invite", () => null);
  await lookForFriends(() => {});
  if (inviteHint().length !== 0) throw new Error("the button is named twice");
  const done = openGame(() => true);
  await settled();
  if (rows().join() !== `${inviteWords()},Big Picture,Stop game`) throw new Error(`offered ${rows().join()}`);
  pressAsk("South");
  await done;
  if (!called.includes("coop_open_invite")) throw new Error(called.join());
});

await test("a friend's code is gone from the field once its visit ends", async () => {
  typed.code = "ABC123DEF";
  send("coop", { side: "friend", step: "connecting" });
  if (typed.code !== "ABC123DEF") throw new Error("gone while it was being used");
  send("coop", { side: "friend", step: "idle", problem: { text: "You are on the same network.", can: [] } });
  if (typed.code) throw new Error("still in the field");
  // One that never became a visit, mistyped, stays to be corrected.
  typed.code = "ABC";
  send("coop", { side: null, step: "idle" });
  if (typed.code !== "ABC") throw new Error("a code that was never used went");
});

await test("no key a friend tries can press Leave or Cancel", async () => {
  for (const step of ["asked", "ready"]) {
    send("coop", { side: "friend", step: "idle" });
    openJoin();
    store.setView("friend");
    onScreen(friendScreen);
    send("coop", { side: "friend", step, way: "two", name: "Mia", title: "One game" });
    await settled();
    const has = document.activeElement?.textContent ?? "";
    if (!/Leave|Cancel/.test(friendScreen.textContent ?? "")) throw new Error(`not on the step: ${step}`);
    if (document.activeElement?.tagName === "BUTTON" && /Leave|Cancel/.test(has)) throw new Error(`${has} has the keyboard on ${step}`);
  }
});

await fetch("/results", { method: "POST", body: JSON.stringify(results) });
