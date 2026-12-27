// Drives the test Omoio through its DevTools port. Steps run in order:
//   node drive.mjs [--page portal] <step> [<step> ...]
//   pages                     what is open
//   shot=<file.png>           a picture of the page
//   click=<css or text=...>   a real mouse click in its middle
//   key=<Escape>  type=<text>  wait=<ms>  js=<expression>
//   invoke=<command>[:<json>] one of Omoio's own commands
//   text                      the words on the page
//   errors=<ms>               console errors from a reload, for so long
import { writeFileSync } from "node:fs";
const args = process.argv.slice(2);
let want = "index";
if (args[0] === "--page") { want = args[1]; args.splice(0, 2); }
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
let pages;
try { pages = (await (await fetch(`http://127.0.0.1:${process.env.OMOIO_TEST_PORT ?? 9555}/json`)).json()).filter((p) => p.type === "page"); }
catch { console.error("nothing answers on port 9555"); process.exit(1); }
const name = (p) => new URL(p.url).pathname.replace(/^\/|\.html$/g, "") || "index";
if (args[0] === "pages") { for (const p of pages) console.log(name(p), "|", p.title, "|", p.url); process.exit(0); }
const page = pages.find((p) => name(p) === want);
if (!page) { console.error("no page called", want, "among", pages.map(name).join(", ")); process.exit(1); }
if (!/^(https?:\/\/tauri\.localhost|tauri:)/.test(page.url)) { console.error("that isn't Omoio:", page.url); process.exit(1); }
const ws = new WebSocket(page.webSocketDebuggerUrl);
await new Promise((ok, no) => { ws.onopen = ok; ws.onerror = no; });
let id = 0, failed = false;
const waiting = new Map(), errors = [];
ws.onmessage = (event) => {
  const m = JSON.parse(event.data);
  if (m.id) { waiting.get(m.id)?.(m); waiting.delete(m.id); }
  if (m.method === "Runtime.exceptionThrown") errors.push("exception: " + (m.params.exceptionDetails.exception?.description ?? m.params.exceptionDetails.text));
  if (m.method === "Runtime.consoleAPICalled" && ["error", "warning"].includes(m.params.type)) errors.push(m.params.type + ": " + m.params.args.map((a) => a.value ?? a.description).join(" "));
  if (m.method === "Log.entryAdded" && ["error", "warning"].includes(m.params.entry.level)) errors.push(m.params.entry.level + ": " + m.params.entry.text + " " + (m.params.entry.url ?? ""));
};
const send = (method, params = {}) => new Promise((ok, no) => {
  waiting.set(++id, (m) => (m.error ? no(new Error(method + ": " + m.error.message)) : ok(m.result)));
  ws.send(JSON.stringify({ id, method, params }));
});
const js = async (expression) => {
  const r = await send("Runtime.evaluate", { expression, awaitPromise: true, returnByValue: true });
  if (r.exceptionDetails) throw new Error(r.exceptionDetails.exception?.description ?? String(r.exceptionDetails.exception?.value ?? r.exceptionDetails.text));
  return r.result.value;
};
const CODES = { Escape: 27, Enter: 13, Tab: 9, " ": 32, ArrowLeft: 37, ArrowUp: 38, ArrowRight: 39, ArrowDown: 40, Backspace: 8, PageUp: 33, PageDown: 34, F11: 122 };
const show = (v) => console.log(typeof v === "string" ? v : JSON.stringify(v, null, 1));
await send("Runtime.enable"); await send("Log.enable"); await send("Page.enable");
for (const step of args) {
  const cut = step.indexOf("="), what = cut < 0 ? step : step.slice(0, cut), rest = cut < 0 ? "" : step.slice(cut + 1);
  try {
    if (what === "shot") { writeFileSync(rest, Buffer.from((await send("Page.captureScreenshot", { format: "png" })).data, "base64")); console.log(rest); }
    else if (what === "click") {
      const find = rest.startsWith("text=")
        ? `[...document.querySelectorAll("button,a,[role=button],[role=tab],[role=menuitem],label,summary,li")].filter((e) => e.offsetParent && ((e.innerText || "").trim() === ${JSON.stringify(rest.slice(5))} || e.getAttribute("aria-label") === ${JSON.stringify(rest.slice(5))}))[0]`
        : `document.querySelector(${JSON.stringify(rest)})`;
      const at = await js(`(() => { const e = ${find}; if (!e) return null; e.scrollIntoView({ block: "nearest" }); const r = e.getBoundingClientRect(); const x = r.x + r.width / 2, y = r.y + r.height / 2; const top = document.elementFromPoint(x, y); return { x, y, off: !!e.disabled, under: e.contains(top) || top?.contains(e) ? "" : (top?.outerHTML ?? "nothing").slice(0, 120) }; })()`);
      if (!at) throw new Error("nothing to click: " + rest);
      if (at.off) throw new Error("it is switched off: " + rest);
      if (at.under) throw new Error("something lies over it: " + at.under);
      for (const type of ["mouseMoved", "mousePressed", "mouseReleased"]) { await send("Input.dispatchMouseEvent", { type, x: at.x, y: at.y, button: type === "mouseMoved" ? "none" : "left", clickCount: type === "mouseMoved" ? 0 : 1 }); await sleep(60); }
      console.log("clicked", rest); await sleep(400);
    }
    else if (what === "key") { for (const type of ["keyDown", "keyUp"]) await send("Input.dispatchKeyEvent", { type, key: rest, code: rest === " " ? "Space" : rest.length === 1 ? "Key" + rest.toUpperCase() : rest, windowsVirtualKeyCode: CODES[rest] ?? rest.toUpperCase().charCodeAt(0), ...(type === "keyDown" && rest === "Enter" ? { text: "\r" } : {}) }); await sleep(200); }
    else if (what === "type") { await send("Input.insertText", { text: rest }); await sleep(200); }
    else if (what === "wait") await sleep(Number(rest));
    else if (what === "js") show(await js(rest));
    else if (what === "text") show(await js("document.body.innerText"));
    else if (what === "invoke") { const c = rest.indexOf(":"); show(await js(`window.__TAURI_INTERNALS__.invoke(${JSON.stringify(c < 0 ? rest : rest.slice(0, c))}, ${c < 0 ? "{}" : rest.slice(c + 1)})`)); }
    else if (what === "errors") { errors.length = 0; await send("Page.reload"); await sleep(Number(rest) || 5000); console.log(errors.length ? errors.join("\n") : "no console errors"); errors.length = 0; }
    else throw new Error("no such step");
  } catch (why) { console.error(step.slice(0, 80) + " -> " + why.message); failed = true; break; }
}
// Apart from the answer, which the scripts read.
if (errors.length) console.error("console: " + [...new Set(errors)].join("\n"));
process.exitCode = failed ? 1 : 0;
await new Promise((ok) => { ws.onclose = ok; ws.close(); setTimeout(ok, 1000); });
