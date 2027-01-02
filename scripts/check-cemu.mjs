// Whether the Cemu Omoio installs still has what Omoio reaches for in it: the
// menu items and windows found by their text, the portal server's commands,
// and the figures in src-tauri/src/backends/cemu/figures.json. In 0.6.2 a
// renamed menu item left new players without figures, and every test passed.
//
//   node scripts/check-cemu.mjs           the builds release.rs names
//   node scripts/check-cemu.mjs v2.6-8    one that isn't in there yet
//   node scripts/check-cemu.mjs <branch>  what the next one is made from
//
// Reads Cemu's source at the tag from GitHub. It can't see whether a build
// works: that still has to be tried in the games, also as a new player whose
// Omoio folder has no saved figure lists.

import { readFileSync } from "node:fs";

const CEMU = new URL("../src-tauri/src/backends/cemu/", import.meta.url);
const read = (name) => readFileSync(new URL(name, CEMU), "utf8");
const release = read("release.rs");
const portal = read("portal.rs");

const constant = (name) => {
  const found = portal.match(new RegExp(`const ${name}: &str = "([^"]+)"`));
  if (!found) throw new Error(`portal.rs has no ${name} any more. Mend this check along with it.`);
  return found[1];
};
const named = (name) => release.match(new RegExp(`pub const ${name}: Release = Release \\{\\s*tag: "([^"]+)"`))?.[1];

const GUI = ["src/gui/wxgui/", "src/gui/"];
const SERVER = "src/Cafe/OS/libs/nsyshid/SkylanderPortalIPC.cpp";

async function source(tag, path) {
  const got = await fetch(`https://raw.githubusercontent.com/Bertrram/Cemu/${tag}/${path}`);
  if (got.status === 404) return null;
  if (!got.ok) throw new Error(`GitHub answered ${got.status} for ${path} at ${tag}`);
  // Some names in Cemu's list are in its old one-byte encoding.
  return new TextDecoder("utf-8").decode(await got.arrayBuffer());
}

async function gui(tag, path) {
  for (const folder of GUI) {
    const found = await source(tag, folder + path);
    if (found) return found;
  }
  return "";
}

async function faults(tag) {
  const [menu, devices, input, titles, server, figures] = await Promise.all([
    gui(tag, "MainWindow.cpp"),
    gui(tag, "EmulatedUSBDevices/EmulatedUSBDeviceFrame.cpp"),
    gui(tag, "input/InputSettings2.cpp"),
    gui(tag, "TitleManager.cpp"),
    source(tag, SERVER),
    source(tag, "src/Cafe/OS/libs/nsyshid/Skylander.cpp"),
  ]);
  const wrong = [];
  const needs = (where, text, what) => where?.includes(text) || wrong.push(what);
  const label = (text) => new RegExp(`_\\("${[...text].map((c) => c.replace(/[^\w ]/, "\\$&")).join("&?")}"\\)`);
  const item = (text) => label(text).test(menu.replace(/_\("&/g, '_("'));

  if (!item(constant("WINDOW")) && !item(constant("WINDOW_ITEM_SINCE_MAIN")))
    wrong.push("no menu item opens the window the portal is in");
  if (!item(constant("INPUT_SETTINGS"))) wrong.push("the menu has no Input settings");
  if (!item("Title Manager")) wrong.push("the menu has no Title Manager");
  for (const name of ["WINDOW", "OPEN_FIGURE", "CREATOR", "SAVE_FIGURE"])
    needs(devices, `_("${constant(name)}")`, `no window is titled "${constant(name)}"`);
  needs(input, `_("${constant("INPUT_SETTINGS")}")`, "the input settings window has another title");
  needs(titles, '_("Title Manager")', "the title manager has another title");
  needs(server, "ok cemu-portal 1", "the portal server answers hello with something else");
  for (const command of ["status", "load", "remove", "clear", "create", "hush", "infinity", "toypad"])
    needs(server, `"${command}"`, `the portal server has no "${command}"`);
  // The build that first shows a player's own buttons is also the first that
  // says when Trap Team asks for a Skylander (waiting.rs).
  const shows = Number(release.match(/const SHOWS_BUTTONS: u32 = (\d+)/)?.[1]);
  if (!shows) throw new Error("release.rs has no SHOWS_BUTTONS any more. Mend this check along with it.");
  if (Number(tag.match(/^v2\.6-(\d+)/)?.[1]) >= shows || !tag.startsWith("v"))
    for (const command of ["icons", "watch"]) needs(server, `"${command}"`, `the portal server has no "${command}"`);
  // A friend's controller, which the earlier Cemu players can go back to never had.
  if (tag !== named("OMOIO")) needs(server, '"controller"', 'the portal server has no "controller"');

  const key = (id, variant) => `${Number(id)} ${Number(variant)}`;
  const ours = new Set(JSON.parse(read("figures.json")).map((figure) => key(figure.id, figure.variant)));
  const entry = /\{\{(0x[\da-f]+|\d+),\s*(0x[\da-f]+|\d+)\},\s*"/gi;
  const theirs = new Set([...(figures ?? "").matchAll(entry)].map((found) => key(found[1], found[2])));
  const missing = [...theirs].filter((figure) => !ours.has(figure));
  const gone = [...ours].filter((figure) => !theirs.has(figure));
  if (missing.length || gone.length)
    wrong.push(`figures.json isn't its list: ${missing.length} missing (${missing.slice(0, 5)}), ${gone.length} it doesn't have (${gone.slice(0, 5)})`);
  return wrong;
}

const tags = process.argv.length > 2 ? process.argv.slice(2) : ["NEXT", "OMOIO"].map(named).filter(Boolean);
let bad = tags.length === 0;
if (bad) console.log("release.rs names no build. Mend this check along with it.");
for (const tag of tags) {
  const wrong = await faults(tag);
  bad ||= wrong.length > 0;
  console.log(wrong.length ? `${tag}\n  ${wrong.join("\n  ")}` : `${tag} has all Omoio reaches for.`);
}
process.exitCode = bad ? 1 : 0;
