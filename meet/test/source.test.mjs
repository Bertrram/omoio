// What the server must not have, read from its files.
import assert from "node:assert/strict";
import { readdirSync, readFileSync } from "node:fs";
import { test } from "node:test";
import { fileURLToPath } from "node:url";

process.env.WRANGLER_SEND_METRICS = "false";
process.env.WRANGLER_SEND_ERROR_REPORTS = "false";
const { experimental_readRawConfig: readSettings } = await import("wrangler");
const at = (path) => new URL(`../${path}`, import.meta.url);
const json = (path) => JSON.parse(readFileSync(at(path), "utf8"));

test("the server logs nothing, stores nothing and calls nobody", () => {
  const files = readdirSync(at("src")).sort();
  assert.deepEqual(files, ["index.js", "rooms.js", "wire.js"]);
  for (const file of files) {
    let source = readFileSync(at(`src/${file}`), "utf8");
    if (file === "index.js") {
      const handler = "async fetch(request, env) {";
      assert.equal(source.split(handler).length, 2);
      source = source.replace(handler, "");
    }
    for (const word of ["console", "storage", "fetch(", "caches", "WebSocket", "connect(", "waitUntil", "import(", "eval"])
      assert.ok(!source.includes(word), `${file} has ${word}`);
    for (const [, from] of source.matchAll(/\bfrom\s+"([^"]+)"/g))
      assert.ok(from.startsWith("./") || from === "cloudflare:workers", from);
  }
});

test("the settings are exactly these: no logs, no route, no account, no other storage", () => {
  const { $schema, ...settings } = readSettings({ config: fileURLToPath(at("wrangler.jsonc")) }).rawConfig;
  assert.deepEqual(settings, {
    name: "omoio-meet",
    main: "src/index.js",
    compatibility_date: "2026-12-01",
    workers_dev: true,
    preview_urls: false,
    send_metrics: false,
    observability: { enabled: false, logs: { enabled: false }, traces: { enabled: false } },
    vars: { SHORT_CODES: "on" },
    durable_objects: { bindings: [{ name: "MEET", class_name: "Meet" }] },
    exports: { Meet: { type: "durable-object", storage: "sqlite" } },
  });
});

test("there are no packages at run time, and one to develop with", () => {
  const { dependencies, optionalDependencies, peerDependencies, devDependencies } = json("package.json");
  assert.deepEqual([dependencies, optionalDependencies, peerDependencies], [undefined, undefined, undefined]);
  assert.deepEqual(devDependencies, { wrangler: "4.177.0" });
  for (const [name, { resolved, integrity, dev }] of Object.entries(json("package-lock.json").packages)) {
    if (name === "") continue;
    assert.ok(resolved.startsWith("https://registry.npmjs.org/") && integrity && dev, name);
  }
});
