// A made-up player for try-installer.ps1, and whether everything of theirs is
// still there.
//   seed <data> <games>          writes a library, settings and the rest, as 0.5.0 keeps them
//   library <data> <games>       every game, setting and session of the seed is still there, unchanged
//   note <file> <folder>...      notes every file and its SHA-256
//   same <file> <folder>...      fails unless each noted file is as it was
//   changes <file> <folder>...   says what differs, and fails if a file is gone, or a
//                                figure, a save or a game is not byte for byte what it was
//   answers <before> <after>     fails if Omoio's answers in one folder differ from the other's,
//                                but for what the new one adds and where its window was
import { createHash } from "node:crypto";
import { existsSync, mkdirSync, readdirSync, readFileSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";

const [what, ...rest] = process.argv.slice(2);

function sfo(values) {
  const keys = Object.keys(values).sort();
  let keyText = "", data = Buffer.alloc(0);
  const index = keys.map((key) => {
    const text = Buffer.from(values[key] + "\0");
    const room = Buffer.alloc(Math.ceil(text.length / 4) * 4);
    text.copy(room);
    const entry = Buffer.alloc(16);
    entry.writeUInt16LE(keyText.length, 0);
    entry.writeUInt16LE(0x0204, 2);
    entry.writeUInt32LE(text.length, 4);
    entry.writeUInt32LE(room.length, 8);
    entry.writeUInt32LE(data.length, 12);
    keyText += key + "\0";
    data = Buffer.concat([data, room]);
    return entry;
  });
  while (keyText.length % 4) keyText += "\0";
  const head = Buffer.alloc(20);
  head.write("\0PSF", 0, "latin1");
  head.writeUInt32LE(0x101, 4);
  head.writeUInt32LE(20 + 16 * keys.length, 8);
  head.writeUInt32LE(20 + 16 * keys.length + keyText.length, 12);
  head.writeUInt32LE(keys.length, 16);
  return Buffer.concat([head, ...index, Buffer.from(keyText), data]);
}

const player = (data, games) => ({
  library: {
    games: [
      { console: "ps3", title_id: "BLES99901", title: "Made-up Racer", version: "01.00", update_version: "01.02", path: join(games, "Made-up Racer"), size_bytes: 4096 },
      { console: "wiiu", title_id: "00050000ffff9902", title: "Pretend Quest Ærø", version: null, update_version: null, path: join(games, "Pretend Quest.wua"), size_bytes: 8192 },
      { console: "wii", title_id: "RZZE99", title: "Invented Party", version: null, update_version: null, path: join(games, "Invented Party.rvz"), size_bytes: 2048 },
      { console: "gamecube", title_id: "GZZE99", title: "Game on a drive that is unplugged", version: null, update_version: null, path: "Q:\\Games\\gone.iso", size_bytes: 1024 },
      { console: "ps3", title_id: "BLES99905", title: "Owned, not imported", version: null, update_version: null, path: "", size_bytes: 0 },
      { console: "ps3", title_id: "BLES01689", title: "Skylanders Giants", version: "01.00", update_version: null, path: join(games, "Skylanders Giants"), size_bytes: 4096 },
    ],
  },
  settings: {
    games_folder: games,
    start_fullscreen: true,
    start_in_big_picture: false,
    keep_sessions: 7,
    set_up: true,
    tuned: true,
    tuned_scale: 200,
    tuned_for: ["Dolphin"],
    covers: false,
    rawg_key: "made-up",
    applied_fixes: { BLES99901: ["A made-up fix"] },
    recent_figures: ["Made Up.sky"],
    recent_infinity: ["Made Up.bin"],
    portal_button: "Back",
    mouse_aims: { "00050000ffff9902": "Right stick" },
    vsyncs: { "00050000ffff9902": "On" },
    vsync_kept: "0",
    region: "eu-en",
    copy_saves_after_play: false,
    big_picture_text: "large",
    auto_update: false,
    auto_update_emulators: false,
    buttons_shown_as: "playstation",
  },
  // More than the kept sessions add up to, so it shows if it is counted anew.
  playtime: {
    BLES99901: { seconds: 9000, last: 1766000000 },
    "00050000ffff9902": { seconds: 1800, last: 1766000000 },
    BLES01689: { seconds: 7200, last: 1766100000 },
  },
  run: {
    id: "1766000000000",
    setup: { mode: "last_standing", game: "giants", element: null, team: 3, falls: "out", minutes: null, players: "one", seed: 12345 },
    on_in: "BLES01689",
    games: [{ title_id: "BLES01689", title: "Skylanders Giants", game: "giants" }],
    seconds: 600,
    steps: [{ at: 1766000000000, seconds: 0, did: { drew: [{ id: 16 }, { id: 9 }, { id: 26 }] } }],
  },
  sessions: [
    { console: "ps3", title_id: "BLES99901", title: "Made-up Racer", started: "1764000000", seconds: 5400, ending: "closed", machine: { rpcs3: null, cpu: null, os: null, gpu: null, renderer: null }, problems: [], log_file: join(data, "logs", "BLES99901-1764000000.log"), exit_code: 0, notes: [], summary: null },
    { console: "wiiu", title_id: "00050000ffff9902", title: "Pretend Quest Ærø", started: "1765000000", seconds: 1800, ending: "crashed", machine: { rpcs3: null, cpu: null, os: null, gpu: null, renderer: null }, problems: ["made-up problem"], log_file: join(data, "logs", "00050000ffff9902-1765000000.log"), exit_code: 1, notes: [], summary: "It ended on its own." },
  ],
});

// A Skylander as a game has not touched it yet: its id, its variant and the
// check over them, which no game encrypts.
function figure(id, variant) {
  const out = Buffer.alloc(1024);
  out.set([0x12, 0x34, 0x56, 0x78, 0x08], 0);
  out.writeUInt16LE(id, 0x10);
  out.writeUInt16LE(variant, 0x1c);
  let crc = 0xffff;
  for (const byte of out.subarray(0, 0x1e)) {
    crc ^= byte << 8;
    for (let bit = 0; bit < 8; bit++) crc = (crc & 0x8000 ? (crc << 1) ^ 0x1021 : crc << 1) & 0xffff;
  }
  out.writeUInt16LE(crc, 0x1e);
  return out;
}

function files(folder) {
  if (!existsSync(folder)) return [];
  return readdirSync(folder, { recursive: true, withFileTypes: true }).filter((one) => one.isFile()).map((one) => join(one.parentPath, one.name));
}
const hash = (file) => createHash("sha256").update(readFileSync(file)).digest("hex");
const noted = (folders) => Object.fromEntries(folders.flatMap(files).map((file) => [file, hash(file)]));
const put = (file, bytes) => { mkdirSync(dirname(file), { recursive: true }); writeFileSync(file, bytes); };
const bytes = (size, from) => Buffer.from(Array.from({ length: size }, (_, at) => (at * 31 + from) % 256));
const same = (a, b) => JSON.stringify(a) === JSON.stringify(b);
let wrong = 0;
const check = (right, text) => { console.log(`${right ? "ok   " : "WRONG"} ${text}`); if (!right) wrong++; };

if (what === "seed") {
  const [data, games] = rest;
  const one = player(data, games);
  put(join(games, "Made-up Racer", "PS3_DISC.SFB"), bytes(16, 0));
  put(join(games, "Made-up Racer", "PS3_GAME", "PARAM.SFO"), sfo({ TITLE: "Made-up Racer", TITLE_ID: "BLES99901", APP_VER: "01.00", VERSION: "01.00", CATEGORY: "DG" }));
  put(join(games, "Made-up Racer", "PS3_GAME", "USRDIR", "EBOOT.BIN"), bytes(4096, 1));
  put(join(games, "Pretend Quest.wua"), bytes(8192, 2));
  put(join(games, "Invented Party.rvz"), bytes(2048, 3));
  put(join(data, "library.json"), JSON.stringify(one.library, null, 2));
  put(join(data, "settings.json"), JSON.stringify(one.settings, null, 2));
  put(join(data, "logs", "sessions.json"), JSON.stringify(one.sessions, null, 2));
  for (const session of one.sessions) put(session.log_file, "a made-up log\r\n");
  put(join(data, "saves", "BLES99901", "1764005400", "00000001", "BLES99901-SAVE", "DATA.BIN"), bytes(512, 4));
  put(join(data, "saves", "BLES99901", "1766005400", "00000001", "BLES99901-SAVE", "DATA.BIN"), bytes(700, 9));
  put(join(data, "saves", "BLES99901", "1766005400", "omoio-automatic"), "");
  put(join(data, "figures", "Made Up.sky"), bytes(1024, 5));
  put(join(data, "figures", "Spyro.sky"), figure(16, 0));
  put(join(data, "figures", "Eruptor.sky"), figure(9, 0));
  put(join(data, "playtime.json"), JSON.stringify(one.playtime, null, 2));
  put(join(data, "runs", one.run.id, "run.json"), JSON.stringify(one.run, null, 2));
  put(join(games, "Skylanders Giants", "PS3_DISC.SFB"), bytes(16, 0));
  put(join(games, "Skylanders Giants", "PS3_GAME", "PARAM.SFO"), sfo({ TITLE: "Skylanders Giants", TITLE_ID: "BLES01689", APP_VER: "01.00", VERSION: "01.00", CATEGORY: "DG" }));
  put(join(games, "Skylanders Giants", "PS3_GAME", "USRDIR", "EBOOT.BIN"), bytes(4096, 1));
  put(join(data, "covers", "BLES99901.jpg"), bytes(256, 6));
  // What an emulator keeps: the game's own save, and a game kept in Omoio's folder.
  put(join(process.env.LOCALAPPDATA, "Omoio", "rpcs3", "dev_hdd0", "home", "00000001", "savedata", "BLES99901-SAVE", "DATA.BIN"), bytes(512, 7));
  put(join(process.env.LOCALAPPDATA, "Omoio", "rpcs3", "games", "My own game", "EBOOT.BIN"), bytes(512, 8));
  console.log("a made-up player is in place");
} else if (what === "library") {
  const [data, games] = rest;
  const want = player(data, games);
  const read = (...at) => JSON.parse(readFileSync(join(data, ...at), "utf8"));
  const now = read("library.json");
  check(now.games.length === want.library.games.length, `${now.games.length} games, of ${want.library.games.length}`);
  for (const game of want.library.games) {
    const has = now.games.find((one) => one.title_id === game.title_id) ?? {};
    const off = Object.keys(game).filter((key) => !same(game[key], has[key]));
    check(off.length === 0, `${game.title}${off.length ? `: ${off.map((key) => `${key} is ${JSON.stringify(has[key])}`).join(", ")}` : ""}`);
  }
  const settings = read("settings.json");
  for (const [key, value] of Object.entries(want.settings)) check(same(settings[key], value), `setting ${key}${same(settings[key], value) ? "" : ` is ${JSON.stringify(settings[key])}, was ${JSON.stringify(value)}`}`);
  const sessions = read("logs", "sessions.json");
  for (const session of want.sessions) {
    const has = sessions.find((one) => one.title_id === session.title_id && one.started === session.started);
    check(has && has.seconds === session.seconds && has.ending === session.ending && has.log_file === session.log_file, `session of ${session.title}`);
  }
  const played = existsSync(join(data, "playtime.json")) ? read("playtime.json") : {};
  for (const [id, { seconds, last }] of Object.entries(want.playtime)) check(played[id]?.seconds === seconds && played[id]?.last === last, `play time of ${id}: ${played[id]?.seconds} seconds`);
  const run = read("runs", want.run.id, "run.json");
  check(run.seconds === want.run.seconds && same(run.setup, want.run.setup), "the game mode that was under way");
} else if (what === "note") {
  const all = noted(rest.slice(1));
  writeFileSync(rest[0], JSON.stringify(all));
  console.log(`${Object.keys(all).length} files noted`);
} else if (what === "same" || what === "changes") {
  const before = JSON.parse(readFileSync(rest[0], "utf8"));
  const now = noted(rest.slice(1));
  // Omoio's own program, which an update replaces.
  const gone = Object.keys(before).filter((file) => !(file in now));
  const changed = Object.keys(before).filter((file) => file in now && now[file] !== before[file]);
  for (const file of gone) console.log(`gone     ${file}`);
  for (const file of changed) console.log(`changed  ${file}`);
  for (const file of Object.keys(now).filter((one) => !(one in before))) console.log(`new      ${file}`);
  if (what === "changes") {
    const theirs = changed.filter((file) => /[\\/](figures|saves|savedata|Games|games|covers)[\\/]/.test(file));
    check(theirs.length === 0, `no figure, save, game or cover is another than it was${theirs.map((file) => `: ${file}`).join("")}`);
  }
  check(gone.length === 0 && (what === "changes" || changed.length === 0), `${Object.keys(before).length} files noted, ${gone.length} gone, ${changed.length} changed`);
} else if (what === "answers") {
  // What 0.6.1 answers otherwise on purpose: a friend may bring figures of their
  // own, an empty name on the box is left out, and the question about support has been asked.
  const MEANT = [/\.friend\.figures: false -> true$/, /\.box_name: null -> undefined$/, /^\.support_asked: false -> true$/];
  const differ = (a, b, at) => {
    if (same(a, b)) return [];
    if (a && b && typeof a === "object" && typeof b === "object") return [...new Set([...Object.keys(a), ...Object.keys(b)])].flatMap((key) => differ(a[key], b[key], `${at}.${key}`));
    return [`${at}: ${JSON.stringify(a)?.slice(0, 200)} -> ${JSON.stringify(b)?.slice(0, 200)}`];
  };
  for (const name of readdirSync(rest[0])) {
    const read = (folder) => { try { return JSON.parse(readFileSync(join(folder, name), "utf8")); } catch { return readFileSync(join(folder, name), "utf8"); } };
    const off = differ(read(rest[0]), read(rest[1]), "");
    const wrong = off.filter((one) => !one.includes(": undefined -> ") && !/\.features\.\w+: false -> true$/.test(one) && !one.startsWith(".window") && !one.startsWith(".seen_version") && !MEANT.some((meant) => meant.test(one)));
    check(wrong.length === 0, `Omoio's answer to ${name}: ${off.length ? `${wrong.length} differences, ${off.length - wrong.length} expected` : "the same"}`);
    for (const one of off.slice(0, 25)) console.log(`        ${one}`);
  }
} else throw new Error("no such thing to do");
process.exitCode = wrong ? 1 : 0;
