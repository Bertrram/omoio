// Starts the server on this PC only, on 127.0.0.1 with HTTPS, with the
// settings in wrangler.jsonc.
//
//   node test/local.mjs [what start() below takes, as JSON]
//
// It prints one line of JSON, {"address", "authority"}: where the server is
// and the file with the certificate a client has to trust. It stops when its
// standard input closes, so it never outlives the test that started it.
import { mkdtempSync, readdirSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";
import { makeCertificate } from "./certificate.mjs";

process.env.WRANGLER_SEND_METRICS = "false";
process.env.WRANGLER_SEND_ERROR_REPORTS = "false";
const { Miniflare, convertV4MiniflareOptions } = await import("miniflare");
const { unstable_getMiniflareWorkerOptions: workerOptions } = await import("wrangler");

const HERE = fileURLToPath(new URL("..", import.meta.url));

export async function start({ port = 0, main = "src/index.js", vars = {}, https = true } = {}) {
  const made = makeCertificate();
  const files = ["src/index.js", "src/rooms.js", "src/wire.js"];
  if (!files.includes(main)) files.push(...readdirSync(join(HERE, "test/worker")).map((file) => `test/worker/${file}`));
  const settings = workerOptions(join(HERE, "wrangler.jsonc")).workerOptions;
  const server = new Miniflare({
    ...convertV4MiniflareOptions({
      ...settings,
      name: "omoio-meet",
      bindings: { ...settings.bindings, ...vars },
      modulesRules: undefined,
      modulesRoot: HERE,
      modules: [main, ...files.filter((file) => file !== main)].map((file) => ({
        type: "ESModule",
        path: join(HERE, file),
      })),
      host: "127.0.0.1",
      port,
      ...(https && { httpsKey: made.key, httpsCert: made.certificate }),
      // Otherwise it asks Cloudflare where this PC is.
      cf: false,
      telemetry: { enabled: false },
    }),
    // Otherwise it notes itself in a folder shared by every such server here.
    enableDevRegistry: false,
    logRequests: false,
  });
  const url = await server.ready;
  return { server, port: Number(url.port), address: `${url.origin}/meet`, authority: made.authority };
}

if (import.meta.url === pathToFileURL(process.argv[1]).href) {
  const { server, address, authority } = await start(JSON.parse(process.argv[2] ?? "{}"));
  const own = mkdtempSync(join(tmpdir(), "omoio-meet-"));
  const file = join(own, "authority.pem");
  writeFileSync(file, authority);
  console.log(JSON.stringify({ address, authority: file }));
  const stop = async () => {
    await server.dispose();
    rmSync(own, { recursive: true, force: true });
    process.exit(0);
  };
  process.stdin.on("end", stop).on("error", stop).resume();
  process.on("SIGINT", stop);
}
