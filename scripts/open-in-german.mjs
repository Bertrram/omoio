// Builds Omoio on GitHub's PC, opens it and reads its pages in German: every
// page waits for its language before it shows anything, so a fault in that is
// an empty window. It writes Omoio's settings, so it runs nowhere else.
import { execSync, spawn } from "node:child_process";
import fs from "node:fs";
import path from "node:path";

if (!process.env.GITHUB_ACTIONS) throw new Error("This replaces Omoio's settings, so it only runs on GitHub.");

// The same window as always, with a way in for this script.
const root = path.join(import.meta.dirname, "..");
const { app, version } = JSON.parse(fs.readFileSync(path.join(root, "src-tauri/tauri.conf.json"), "utf8"));
const windows = app.windows.map((window) => ({ ...window, additionalBrowserArgs: "--remote-debugging-port=9333" }));
const config = path.join(process.env.RUNNER_TEMP, "open-in-german.json");
fs.writeFileSync(config, JSON.stringify({ app: { windows } }));
execSync(`npx tauri build --debug --no-bundle --config "${config}"`, { cwd: root, stdio: "inherit" });

const SETTINGS = `document.dispatchEvent(new KeyboardEvent("keydown", { key: ",", ctrlKey: true }))`;

// Nothing to answer or read first, as a sheet takes the keys.
const given = { omoio_language: "de", set_up: true, seen_version: version, auto_update: false, auto_update_emulators: false };
const settings = path.join(process.env.APPDATA, "Omoio");
fs.mkdirSync(settings, { recursive: true });
fs.writeFileSync(path.join(settings, "settings.json"), JSON.stringify(given));

const omoio = spawn(path.join(root, "src-tauri/target/debug/omoio.exe"), { stdio: "inherit" });
const later = (ms) => new Promise((resolve) => setTimeout(resolve, ms));

/** Asks until the answer is there, for a minute. */
async function until(what, ask) {
  let last;
  for (const end = Date.now() + 60_000; Date.now() < end; await later(500)) {
    try {
      last = await ask();
      if (last) return last;
    } catch (err) {
      last = err;
    }
  }
  throw new Error(`${what}: ${last}`);
}

try {
  const page = await until("Omoio's page", async () => {
    const pages = await (await fetch("http://127.0.0.1:9333/json")).json();
    return pages.find((one) => one.type === "page" && one.url.includes("tauri.localhost"));
  });
  const line = new WebSocket(page.webSocketDebuggerUrl);
  await new Promise((resolve) => (line.onopen = resolve));
  let asked = 0;
  const run = (expression) =>
    new Promise((resolve, reject) => {
      const id = ++asked;
      const hear = ({ data }) => {
        const { id: of, result } = JSON.parse(data);
        if (of !== id) return;
        line.removeEventListener("message", hear);
        if (result?.exceptionDetails) reject(new Error(JSON.stringify(result.exceptionDetails)));
        else resolve(result?.result.value);
      };
      line.addEventListener("message", hear);
      line.send(JSON.stringify({ id, method: "Runtime.evaluate", params: { expression, awaitPromise: true, returnByValue: true } }));
    });
  const shows = (text, open = "") =>
    until(`"${text}"`, async () => {
      const all = await run(`${open}; document.documentElement.lang + " " + document.body.innerText`);
      if (!all.includes(text)) throw new Error(`the page says ${all}`);
      return true;
    });

  await shows("Spiele im Vollbild starten", SETTINGS);
  // A refusal made in Rust.
  await run(`(() => {
    const name = document.querySelector("input.text-in");
    name.value = "";
    name.onchange();
  })()`);
  await shows("Der Name braucht mindestens einen Buchstaben von A bis Z oder eine Zahl.");
  // The pick, saved by Rust and shown once the page has loaded again.
  await run(`(() => {
    const list = [...document.querySelectorAll("select")].find((one) => one.querySelector("option[value=en]"));
    list.value = "en";
    list.onchange();
  })()`);
  await shows("Start games in fullscreen");
  for (const id of ["es", "fr", "it", "da", "de"]) {
    const words = JSON.parse(fs.readFileSync(path.join(root, `src/languages/${id}.json`), "utf8"));
    await run(`window.__TAURI_INTERNALS__.invoke("set_language", { id: "${id}" })`);
    await run("location.reload()");
    await shows(words["Start games in fullscreen"], SETTINGS);
  }
  // The page for a friend's game may load and call the least of all.
  for (const other of ["visit", "strip", "portal", "infinity", "toypad", "friend"]) {
    await run(`location.href = "/${other}.html"`);
    await until(`${other}.html in German`, () => run(`location.pathname === "/${other}.html" && document.documentElement.lang === "de"`));
  }
  console.log("Omoio opened in German, changed to every language and back, and so did its other pages.");
} catch (err) {
  console.log(`Omoio ${omoio.exitCode === null ? "is still open" : `ended with ${omoio.exitCode}`}. Its log:`);
  console.log(fs.readFileSync(path.join(settings, "logs/omoio.log"), "utf8"));
  throw err;
} finally {
  omoio.kill();
}
process.exit(0);
