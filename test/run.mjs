// Opens the pages of Omoio's own window in Edge, which draws them as WebView2
// does, with the backend's answers written in the tests. Edge is on every
// Windows PC, so this needs nothing installed. On Linux it takes the Chromium,
// Chrome or Edge it finds, or the one OMOIO_BROWSER names.
import { spawn } from "node:child_process";
import { existsSync, mkdtempSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { delimiter, join } from "node:path";
import { fileURLToPath } from "node:url";
import { createServer } from "vite";

const WAIT_MS = 120_000;
const programs = [process.env["ProgramFiles(x86)"], process.env.ProgramFiles].filter(Boolean);
const names = ["chromium", "chromium-browser", "google-chrome", "microsoft-edge"];
const found =
  process.platform === "win32"
    ? programs.map((at) => join(at, "Microsoft/Edge/Application/msedge.exe"))
    : [process.env.OMOIO_BROWSER, ...names.flatMap((name) => (process.env.PATH ?? "").split(delimiter).map((at) => join(at, name)))];
const edge = found.filter(Boolean).find(existsSync);
if (!edge) throw new Error(process.platform === "win32" ? "Microsoft Edge isn't where Windows keeps it." : "No Chromium, Chrome or Edge was found.");

let answered;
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

// One page for each system: what the pages say is settled as they load. The
// first opens the pictures test, which goes on to the others.
const results = [];
for (const page of ["pictures.html", "linux.html"]) {
  const answer = new Promise((resolve) => (answered = resolve));
  const profile = mkdtempSync(join(tmpdir(), "omoio-screens-"));
  const browser = spawn(
    edge,
    [...(process.getuid?.() === 0 ? ["--no-sandbox"] : []), "--headless=new", "--disable-gpu", "--no-first-run", `--user-data-dir=${profile}`, `http://127.0.0.1:${server.httpServer.address().port}/${page}`],
    { stdio: "ignore" }
  );
  const late = new Promise((resolve) =>
    setTimeout(() => resolve([{ name: "The tests ended", failed: `No answer in ${WAIT_MS / 1000} seconds.` }]), WAIT_MS)
  );
  const said = await Promise.race([answer, late]);
  if (said.length === 0) said.push({ name: "The tests ran", failed: `None on /${page}.` });
  results.push(...said);
  browser.kill();
  try {
    rmSync(profile, { recursive: true, force: true, maxRetries: 5 });
  } catch {
    // Edge can hold its profile a moment longer. It is in the temporary folder.
  }
}

for (const { name, failed } of results) console.log(failed ? `FAILED  ${name}\n        ${failed}` : `ok      ${name}`);
await server.close();
process.exit(results.length > 0 && results.every(({ failed }) => !failed) ? 0 : 1);
