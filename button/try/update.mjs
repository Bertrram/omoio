// Helps try-update.ps1.
//   compare <before> <after>          every file kept before is there, and says the same
//   serve <pfx> <installer> <version> <notes>
//                                     stands in for github.com, on this PC only
import { existsSync, readdirSync, readFileSync, statSync } from "node:fs";
import { join, relative, basename } from "node:path";
import { createServer } from "node:https";
const [what, ...rest] = process.argv.slice(2);

if (what === "compare") {
  const [before, after] = rest;
  let wrong = 0, same = 0;
  const differ = (a, b, at) => {
    if (JSON.stringify(a) === JSON.stringify(b)) return [];
    if (a && b && typeof a === "object" && typeof b === "object") return Object.keys(a).flatMap((key) => differ(a[key], b[key], `${at}.${key}`));
    return [`${at}: ${JSON.stringify(a)} -> ${JSON.stringify(b)}`];
  };
  for (const one of readdirSync(before, { recursive: true, withFileTypes: true }).filter((e) => e.isFile())) {
    const file = relative(before, join(one.parentPath, one.name));
    // 0.2.2 knows no GameCube or Wii game, so it puts this library aside.
    if (/omoio\.(old\.)?log$|\.unreadable$/.test(file)) continue;
    const now = join(after, file);
    if (!existsSync(now)) { console.log(`GONE  ${file}`); wrong++; continue; }
    const a = readFileSync(join(before, file)), b = readFileSync(now);
    if (a.equals(b)) { same++; continue; }
    let off = ["other bytes"];
    if (file.endsWith(".json")) try { off = differ(JSON.parse(a), JSON.parse(b), ""); } catch { off = ["no JSON"]; }
    off = off.filter((one) => !/^\.(window|seen_version)/.test(one));
    if (off.length) { wrong++; console.log(`DIFFERS  ${file}: ${off.slice(0, 8).join("; ").slice(0, 700)}`); } else { same++; console.log(`only more in it  ${file}`); }
  }
  console.log(`${same} files say what they said, ${wrong} do not`);
  process.exitCode = wrong ? 1 : 0;
} else if (what === "serve") {
  const [pfx, installer, version, notes] = rest;
  const name = basename(installer);
  const manifest = JSON.stringify({
    version, notes, pub_date: "2026-12-25T12:00:00Z",
    platforms: { "windows-x86_64": { signature: readFileSync(installer + ".sig", "utf8"), url: `https://github.com/Bertrram/omoio/releases/download/v${version}/${name}` } },
  });
  createServer({ pfx: readFileSync(pfx), passphrase: "only here" }, (ask, answer) => {
    console.log(new Date().toISOString(), ask.method, ask.headers.host, ask.url);
    if (ask.url === "/Bertrram/omoio/releases/latest/download/latest.json") answer.end(manifest);
    else if (ask.url === `/Bertrram/omoio/releases/download/v${version}/${name}`) {
      answer.setHeader("content-length", statSync(installer).size);
      answer.end(readFileSync(installer));
    } else { answer.statusCode = 404; answer.end(); }
  }).listen(443, "127.0.0.1", () => console.log("standing in for github.com"));
} else throw new Error("no such thing to do");
