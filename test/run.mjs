// Opens the pages of Omoio's own window in Edge, which draws them as WebView2
// does, with the backend's answers written in the tests. Edge is on every
// Windows PC, so this needs nothing installed.
import { spawn } from "node:child_process";
import { existsSync, mkdtempSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { createServer } from "vite";

const WAIT_MS = 120_000;
const programs = [process.env["ProgramFiles(x86)"], process.env.ProgramFiles].filter(Boolean);
const edge = programs.map((at) => join(at, "Microsoft/Edge/Application/msedge.exe")).find(existsSync);
if (!edge) throw new Error("Microsoft Edge isn't where Windows keeps it.");

let answered;
const answer = new Promise((resolve) => (answered = resolve));
const server = await createServer({
  configFile: false,
  root: fileURLToPath(new URL(".", import.meta.url)),
  // The packages are modules already. Bundling one as it is met would load
  // the page again in the middle of a test.
  optimizeDeps: { noDiscovery: true, include: [] },
  server: { host: "127.0.0.1", port: 0, hmr: false, fs: { allow: [fileURLToPath(new URL("..", import.meta.url))] } },
  plugins: [
    {
      name: "results",
      configureServer: ({ middlewares }) => {
        middlewares.use("/results", (request, response) => {
          let body = "";
          request.on("data", (part) => (body += part));
          request.on("end", () => {
            response.end();
            answered(JSON.parse(body));
          });
        });
      },
    },
  ],
});
await server.listen();

const profile = mkdtempSync(join(tmpdir(), "omoio-screens-"));
const browser = spawn(
  edge,
  ["--headless=new", "--disable-gpu", "--no-first-run", `--user-data-dir=${profile}`, `http://127.0.0.1:${server.httpServer.address().port}/pictures.html`],
  { stdio: "ignore" }
);
const late = new Promise((resolve) =>
  setTimeout(() => resolve([{ name: "The tests ended", failed: `No answer in ${WAIT_MS / 1000} seconds.` }]), WAIT_MS)
);
const results = await Promise.race([answer, late]);

for (const { name, failed } of results) console.log(failed ? `FAILED  ${name}\n        ${failed}` : `ok      ${name}`);
browser.kill();
await server.close();
try {
  rmSync(profile, { recursive: true, force: true, maxRetries: 5 });
} catch {
  // Edge can hold its profile a moment longer. It is in the temporary folder.
}
process.exit(results.length > 0 && results.every(({ failed }) => !failed) ? 0 : 1);
