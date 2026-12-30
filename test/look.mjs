import { createServer } from "vite"; import { spawn } from "node:child_process"; import { mkdirSync } from "node:fs"; import { resolve } from "node:path";
const s = await createServer({ configFile: false, root: resolve("test"), optimizeDeps: { noDiscovery: true, include: [] }, server: { host: "127.0.0.1", port: 5199, hmr: false, fs: { allow: [resolve(".")] } } }); await s.listen(); mkdirSync("out", { recursive: true });
for (const [n, w, h, q] of [
  ["01-reading-40", 1600, 900, "unread&two&state=reading"], ["02-copy-needed", 1600, 900, "unread&two&state=copy"], ["03-no-room-for-a-copy", 1280, 720, "unread&two&state=full"], ["04-making-the-copy", 1280, 720, "unread&two&state=copying"],
  ["05-failed", 1280, 720, "unread&two&state=failed"], ["06-stopped", 1280, 720, "unread&two&state=stopped"], ["07-waiting", 1280, 720, "unread&two&state=waiting"], ["08-drive-away", 1280, 720, "unread&two&state=away"], ["09-no-game-with-any", 1280, 720, "unread&two&state=nogame"],
  ["10-one-without-a-picture", 1600, 900, "two&nopic&sort=worn"], ["11-all-with-pictures", 1600, 900, "two"], ["12-missing-among-the-rest", 1600, 900, "two&sort=armor"], ["13-missing", 1600, 900, "two&missing"], ["14-a-newer-game-over-them", 1600, 900, "two&state=copy"], ["15-reading-over-them", 1280, 720, "two&state=reading"],
  ["16-hat-open", 1600, 900, "open=12"], ["17-missing-hat-open", 1600, 900, "sort=name&open=16"], ["18-open-without-pictures", 1600, 900, "unread&two&state=reading&open=12"], ["19-open-one-without", 1600, 900, "two&nopic&open=12"], ["20-figure", 1600, 900, "open=12&who"], ["21-big-picture", 1600, 900, "bp"], ["22-big-picture-none", 1600, 900, "bp&unread&state=reading"],
  ["23-german-copy", 1280, 720, "in=de&unread&two&state=copy"], ["24-german-line", 1000, 700, "in=de&two&state=copy"], ["25-smallest", 760, 640, "two&state=copy"], ["26-smallest-alone", 760, 640, "unread&two&state=reading"], ["27-danish", 1280, 720, "in=da&unread&two&state=copy"],
]) {
  await new Promise((r) => spawn("C:/Program Files (x86)/Microsoft/Edge/Application/msedge.exe", ["--headless=new", "--disable-gpu", "--no-first-run", `--user-data-dir=${resolve("p" + n)}`, `--window-size=${w},${h}`, "--virtual-time-budget=8000", `--screenshot=${resolve("out/" + n + ".png")}`, `http://127.0.0.1:5199/look.html?${q}`], { stdio: "inherit" }).on("exit", r));
}
process.exit(0);
