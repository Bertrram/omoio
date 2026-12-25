// Pictures of where the portal shows, from the built screens with Omoio's own
// side played by the lists below. node lab/screens.mjs <address> <folder>
import { chromium } from "playwright-core";
import { mkdirSync } from "node:fs";

const [address, out] = process.argv.slice(2);
mkdirSync(out, { recursive: true });
const UNTRIED = "This hasn't been tried with a real portal yet.";
const NEEDS = { state: "needs-getting-ready", short: "Needs getting ready", can: "get-ready", text: `Omoio can switch it to a driver that comes with Windows, so your games can use it. Other programs may not find it until you put Windows' driver back. Windows asks for permission first, and says the publisher is unknown, because Omoio isn't code signed yet. ${UNTRIED}` };
const READY = { state: "ready", short: "Ready", can: "put-back", text: `A game that takes this portal plays with it when Portal is set to My own portal in its settings. Switch a wireless one on first. In another USB port it has to be made ready again. Other programs may not find it until you put Windows' driver back, so do that before you remove Omoio. ${UNTRIED}` };
const XBOX = { state: "wrong-kind", short: "This portal won't work", can: null, text: "It is one for Xbox, or the one sold for PC and Mac with the first game. Games need a portal for PlayStation, Wii or Wii U." };

const GONE = { state: "not-plugged-in", short: "Not plugged in", text: "x", can: null };
const REPLUG = { state: "replug", short: "Unplug it and plug it in again", text: "Windows isn't done with its driver.", can: null };

const PLACES = ["South", "East", "West", "North", "LB", "RB", "LT", "RT", "Back", "Start", "Guide", "LS", "RS", "Up", "Down", "Left", "Right", "LS X-", "LS X+", "LS Y+", "LS Y-", "RS X-", "RS X+", "RS Y+", "RS Y-"];
const same = Object.fromEntries(PLACES.map((place) => [place, place]));
const pad = { device: "XInput Pad #1", name: "Xbox controller 1", handler: "XInput", family: "xbox" };
const game = {
  title_id: "BLES01403", title: "Skylanders: Giants", version: "01.00", update_version: null, running_version: "01.00", played_seconds: 7200, last_played: 1766600000,
  path: "D:\\Games\\Giants", size_bytes: 9e9, available: true, looked_in: null, drive_away: false, cover: null, set_up: true, cover_source: null, console: "ps3", friend: null,
  features: { updates: true, packs: true, settings: true, saves: true, compatibility: false, portal: true, infinity: false, toypad: false, language: true, quiet_behind: true, mouse_aims: false },
  portal_menu: false, portal_note: null, toy: "skylanders", toy_menu: false, pictures: null, modes: false,
};
const answers = (portal, big) => ({
  real_portal: portal, list_games: [game], big_picture: { on: big, suspended: false }, needs_setup: false, whats_new_due: false, shows_skylanders: true,
  get_settings: { games_folder: "D:\\Games", start_fullscreen: true, start_in_big_picture: big, copy_saves_after_play: true, show_fps: false, big_picture_text: "standard", auto_update: false, auto_update_emulators: false, hold_rpcs3: false, hide_menu_from_capture: false, toy_guides_seen: ["skylanders"], portal_not_now: false, show_skylanders: true, keep_sessions: 20, tuned_scale: null, covers: false, rawg_key: null },
  controller_view: { connected: [pad], players: [0, 1, 2, 3].map((at) => ({ pad, connected: at === 0, buttons: same, mouse: 100 })), pads: [pad], saved: true, own: false, made_in: null, inputs: PLACES, consoles: [{ console: "ps3", name: "PS3", buttons: same }], keyboard: { pad: { ...pad, device: "Keyboard", name: "Keyboard and mouse", handler: "Keyboard" }, defaults: {}, mouse_range: [25, 400] }, unread: 0, switch_2: false },
  game_settings: { emulator: "RPCS3", options: [{ key: "Controls\nPortal", group: "Controls", name: "Portal", label: "Portal", hint: "Left on default, it is Omoio's, which the portal menu fills. Your own has to be a portal for PlayStation, Wii or Wii U, made ready below and plugged in before the game starts. An Xbox portal won't work. While your own is plugged in, the game uses it whatever is chosen here, so unplug it to use Omoio's. This hasn't been tried with a real portal yet.", kind: "choice", choices: ["Omoio's portal", "My own portal"], default: "", min: 0, max: 0, common: true }], chosen: { "Controls\nPortal": "My own portal" }, reasons: {}, omoio_defaults: [], common_groups: ["Controls"], picture: null, smooth: null },
  pads_connected: [pad], pad_batteries: { low: [], news: [] }, pad_input: [], pads_held: [], portal_button: "Guide", get_rpcs3_version: "0.0.37", get_firmware_version: "4.92", emulator_versions: [], list_sessions: [], list_languages: [], list_regions: [], prepared_graphics: 0,
  get_account: { username: "", region: "eu" }, game_saves: [false, [], null], game_trophies: { sets: [], waiting: false, missing: false }, community_packs: { packs: [] }, coop_state: { step: "idle" }, coop_waits: [], steam_running: false, pending_updates: [], skylanders_collection: [], game_modes: [],
});

const browser = await chromium.launch({ channel: "msedge" });
async function open(portal, big = false) {
  const page = await browser.newPage({ viewport: { width: 1280, height: 800 } });
  page.on("pageerror", (error) => console.log("page error:", error.message));
  await page.addInitScript((known) => {
    let id = 0;
    const handlers = {};
    window.heard = {};
    window.asked = [];
    window.known = known;
    window.__TAURI_EVENT_PLUGIN_INTERNALS__ = { unregisterListener() {} };
    window.__TAURI_INTERNALS__ = {
      metadata: { currentWindow: { label: "main" }, currentWebview: { label: "main", windowLabel: "main" } },
      transformCallback: (handler) => { handlers[++id] = handler; return id; }, unregisterCallback() {}, convertFileSrc: (path) => path,
      async invoke(command, args) {
        if (command === "plugin:event|listen") window.heard[args.event] = handlers[args.handler];
        window.asked.push(command);
        if (command.startsWith("plugin:")) return command.includes("|listen") ? ++id : null;
        if (window.holds === command) await new Promise((go) => (window.goOn = go));
        if (window.fails?.[command]) throw window.fails[command];
        return window.known[command] ?? null;
      },
    };
  }, answers(portal, big));
  await page.goto(address);
  await page.waitForTimeout(2500);
  return page;
}
const shot = (page, name) => page.screenshot({ path: `${out}/${name}.png` });
async function tried(name, run) {
  try { await run(); console.log("ok", name); } catch (error) { console.log("FAILED", name, error.message.slice(0, 600)); process.exitCode = 1; }
}
const must = (right, what) => { if (!right) throw new Error(what); };

await tried("card", async () => {
  const page = await open(NEEDS);
  const card = page.locator(".real-portal");
  must(await card.isVisible(), "no card");
  await shot(page, "card");
  await page.evaluate(() => (window.fails = { get_portal_ready: "Windows didn't get a yes, so nothing was changed." }));
  await card.getByText("Get it ready").click();
  await page.waitForTimeout(200);
  must((await card.innerText()).includes("didn't get a yes"), "the no isn't said");
  await shot(page, "card-no");
  await page.evaluate((ready) => { window.fails = {}; window.known.get_portal_ready = ready; window.known.real_portal = ready; }, READY);
  await card.getByText("Get it ready").click();
  await page.waitForTimeout(200);
  must((await card.innerText()).includes("ready") && (await card.getByText("Close").isVisible()), "ready isn't said");
  await shot(page, "card-ready");
  await card.getByText("Close").click();
  must(!(await card.isVisible()), "Close leaves it");
});
await tried("while it is switched, and plugged in again", async () => {
  const page = await open(NEEDS);
  const card = page.locator(".real-portal");
  const says = async (words) => must((await card.isVisible()) && (await card.innerText()).includes(words), `not said: ${words}`);
  await says("under Controllers");
  await says("publisher is unknown");
  await page.evaluate((replug) => { window.holds = "get_portal_ready"; window.known.get_portal_ready = replug; }, REPLUG);
  await card.getByText("Get it ready").click();
  await page.waitForTimeout(200);
  await says("Windows is asking");
  await page.evaluate(() => window.heard["portal-switching"]({ payload: null }));
  await page.waitForTimeout(200);
  await says("Switching the driver");
  await shot(page, "card-switching");
  await page.evaluate(() => window.goOn());
  // Windows still says it is on the usual driver, look after look.
  await page.waitForTimeout(7000);
  await says("Unplug it and plug it in again");
  must(!(await card.getByText("Get it ready").isVisible()), "offered again");
  await shot(page, "card-replug");
  await page.evaluate((gone) => (window.known.real_portal = gone), GONE);
  await page.waitForTimeout(3500);
  must(!(await card.isVisible()), "a card with no portal");
  await page.evaluate((ready) => (window.known.real_portal = ready), READY);
  await page.waitForTimeout(3500);
  await says("Your portal is ready");
});
await tried("unplugged in the middle", async () => {
  const page = await open(NEEDS);
  const card = page.locator(".real-portal");
  await page.evaluate((gone) => { window.known.get_portal_ready = { ...gone, text: "The portal was unplugged. Plug it in and try again." }; window.known.real_portal = gone; }, GONE);
  await card.getByText("Get it ready").click();
  await page.waitForTimeout(7000);
  must((await card.isVisible()) && (await card.innerText()).includes("was unplugged"), "gone after a look");
  await page.evaluate((needs) => (window.known.real_portal = needs), NEEDS);
  await page.waitForTimeout(3500);
  must(await card.getByText("Get it ready").isVisible(), "not offered again");
});
await tried("one that won't work", async () => {
  const page = await open(XBOX);
  const card = page.locator(".real-portal");
  must((await card.innerText()).includes("won't work"), "not said");
  must(!(await card.getByText("Get it ready").isVisible()), "offered");
  await shot(page, "card-xbox");
  await card.getByText("Close").click();
  await page.reload();
  await page.waitForTimeout(2500);
  must(!(await card.isVisible()), "said again");
});
await tried("not now, unplugged and back", async () => {
  const page = await open(NEEDS);
  const card = page.locator(".real-portal");
  await card.getByText("Not now").click();
  must((await page.evaluate(() => window.asked)).includes("portal_not_now"), "not kept");
  await page.evaluate(() => (window.known.real_portal = { state: "not-plugged-in", short: "Not plugged in", text: "x", can: null }));
  await page.waitForTimeout(3500);
  await page.evaluate((needs) => (window.known.real_portal = needs), NEEDS);
  await page.waitForTimeout(3500);
  must(!(await card.isVisible()), "asked again after Not now");
  const quiet = await open({ state: "not-plugged-in", short: "Not plugged in", text: "x", can: null });
  must(!(await quiet.locator(".real-portal").isVisible()), "a card with no portal");
  await quiet.evaluate((needs) => (window.known.real_portal = needs), NEEDS);
  await quiet.waitForTimeout(3500);
  must(await quiet.locator(".real-portal").isVisible(), "not seen as it was plugged in");
});
for (const [name, portal] of [["needs", NEEDS], ["ready", READY], ["xbox", XBOX]]) {
  await tried(`controllers ${name}`, async () => {
    const page = await open(portal);
    if (name !== "ready") await page.locator(".real-portal").getByText(name === "needs" ? "Not now" : "Close").click();
    await page.keyboard.press("Control+,");
    await page.getByText("Controllers", { exact: true }).first().click();
    await page.waitForTimeout(800);
    const row = page.getByText("Your own Skylanders portal").first();
    await row.scrollIntoViewIfNeeded();
    await shot(page, `controllers-${name}`);
  });
}
await tried("game settings", async () => {
  const page = await open(NEEDS);
  await page.locator(".real-portal").getByText("Not now").click();
  await page.getByText("Open game page").click();
  await page.waitForTimeout(800);
  await shot(page, "game");
  await page.locator("#detail-settings-top:visible, #detail-settings:visible").first().click();
  await page.waitForTimeout(800);
  must(await page.locator(".settings-scroll").getByText("Your own Skylanders portal").first().isVisible(), "no portal row");
  await shot(page, "game-settings");
});
await tried("a game runs", async () => {
  const page = await open({ state: "not-plugged-in", short: "Not plugged in", text: "x", can: null });
  await page.evaluate(() => (window.known.playing_game = { title_id: "BLES01403", title: "Skylanders: Giants", console: "ps3" }));
  // Drawn as a start from the game's own page does it.
  await page.evaluate(() => window.heard["game-started"]({ payload: window.known.playing_game }));
  await page.evaluate((needs) => { window.known.real_portal = needs; window.asked.length = 0; }, NEEDS);
  await page.waitForTimeout(7000);
  must(!(await page.locator(".real-portal").isVisible()), "a card over a game");
  must(!(await page.evaluate(() => window.asked)).includes("real_portal"), "looked for a portal during a game");
  await page.evaluate(() => { window.known.playing_game = null; window.heard["game-stopped"]({ payload: { title_id: "BLES01403" } }); });
  await page.waitForTimeout(3500);
  must(await page.locator(".real-portal").isVisible(), "not said after the game");
});
await tried("play held up", async () => {
  const page = await open(READY);
  await page.evaluate(() => (window.known.launch_warning = { title: "Your own portal is plugged in", text: "Your own portal is plugged in, and this game takes it in place of Omoio's, so the portal menu won't work. Unplug it, or choose My own portal under Portal in this game's settings." }));
  await page.getByText("Open game page").click();
  await page.waitForTimeout(500);
  await page.locator("button:visible", { hasText: "Play" }).first().click();
  await page.waitForTimeout(800);
  await shot(page, "play-held-up");
  must(await page.getByText("Start anyway").first().isVisible(), "nothing is asked");
});
await tried("big picture", async () => {
  const page = await open(NEEDS, true);
  await shot(page, "big-picture");
  const keys = async (...list) => { for (const key of list) { await page.keyboard.press(key); await page.waitForTimeout(250); } };
  await page.locator(".bp").getByText("Settings", { exact: true }).first().click();
  await page.waitForTimeout(500);
  await page.locator('[data-key="cat:controllers"]').focus();
  await page.waitForTimeout(600);
  await keys("ArrowRight");
  for (let i = 0; i < 12 && (await page.evaluate(() => document.activeElement?.dataset?.key)) !== "portal:own"; i++) await keys("ArrowDown");
  must((await page.evaluate(() => document.activeElement?.dataset?.key)) === "portal:own", "the arrows don't reach it");
  await shot(page, "big-picture-controllers");
  await keys("Enter");
  await shot(page, "big-picture-question");
  await page.evaluate((ready) => { window.known.get_portal_ready = ready; window.known.real_portal = ready; }, READY);
  await keys("ArrowRight", "Enter");
  await page.waitForTimeout(500);
  await shot(page, "big-picture-ready");
  must((await page.evaluate(() => window.asked)).includes("get_portal_ready"), "not asked for");
});
await browser.close();
