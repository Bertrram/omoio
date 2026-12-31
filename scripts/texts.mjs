// Checks the language files against the texts in the code.
//   node scripts/texts.mjs            what CI does
//   node scripts/texts.mjs --new de   the English that has no German yet
// Reads only.
import fs from "node:fs";
import path from "node:path";
import { parseSync } from "vite";
import { ownLetters, sayer } from "../src/sentences.ts";
import { sentences } from "../src/where/places.ts";

const ROOT = path.join(import.meta.dirname, "..");
const LANGUAGES = path.join(ROOT, "src/languages");
const problems = [];

const under = (dir, ending) =>
  fs.readdirSync(path.join(ROOT, dir), { recursive: true })
    .filter((name) => name.endsWith(ending))
    .map((name) => path.join(ROOT, dir, name));

function readJson(file) {
  const text = fs.readFileSync(path.join(LANGUAGES, file), "utf8");
  const read = JSON.parse(text);
  // JSON.parse takes the last of two alike without a word.
  const keys = [...text.matchAll(/^  "((?:[^"\\]|\\.)*)":/gm)].map((found) => JSON.parse(`"${found[1]}"`));
  keys.filter((key, at) => keys.indexOf(key) !== at).forEach((key) => problems.push(`${file} has this twice: ${key}`));
  return read;
}

/** Every text given to language.ts in src/, and where. */
function texts() {
  const found = new Map();
  for (const file of under("src", ".ts")) {
    const source = fs.readFileSync(file, "utf8");
    const { program, errors } = parseSync(file, source);
    if (errors.length) throw new Error(`${file}: ${errors[0].message}`);
    const where = (node) => `${path.relative(ROOT, file)}:${source.slice(0, node.start).split("\n").length}`;
    const names = new Set();
    const walk = (node) => {
      if (!node || typeof node !== "object") return;
      if (Array.isArray(node)) return node.forEach(walk);
      if (/^(Import|Export)/.test(node.type) && /(^|\/)language$/.test(node.source?.value)) {
        // Under another name its texts wouldn't be found here.
        const plain = (one) => one.type === "ImportSpecifier" && one.imported.name === one.local.name;
        if (!node.specifiers?.every(plain)) problems.push(`${where(node)}: import from language.ts by name, and keep the name`);
        else node.specifiers.forEach((one) => names.add(one.local.name));
      }
      const call = node.type === "CallExpression" && names.has(node.callee.name) && node.callee.name;
      // A helper of the page's own would only ever say it in English.
      if (["t", "plural", "parts"].includes(node.callee?.name) && !call) problems.push(`${where(node)}: take ${node.callee.name} from language.ts`);
      if (call === "t" || call === "plural" || call === "searchWords" || call === "parts") {
        const text = node.arguments[call === "plural" ? 2 : 0];
        if (typeof text?.value === "string") {
          const { where: at, counted, plain } = found.get(text.value) ?? { where: where(node) };
          const counts = call === "plural";
          found.set(text.value, { where: at, counted: counted || counts, plain: plain || !counts });
        } else problems.push(`${where(node)}: ${call} takes the text itself, or it can't be looked up`);
      }
      Object.values(node).forEach(walk);
    };
    walk(program);
  }
  // The few that stand in a page's own HTML, for language.ts to fill in.
  for (const file of under("src", ".html")) {
    for (const [, text] of fs.readFileSync(file, "utf8").matchAll(/<[^>]*\sdata-t[ >][^<]*?>?([^<>]+)</g)) {
      found.set(text.trim(), { where: path.relative(ROOT, file), plain: true, counted: found.get(text.trim())?.counted });
    }
  }
  return found;
}

/** The labels, such as "Omoio's note: ", that Rust cuts off a sentence, and where. */
const cuts = [];

/** The Rust files, by their path, without the tests: they keep old words that
 * nothing says any more. */
function rustSources() {
  const sources = new Map(under("src-tauri/src", ".rs").map((file) => [file, fs.readFileSync(file, "utf8")]));
  for (const [file, source] of sources) {
    const home = /^(mod|lib|main)\.rs$/.test(path.basename(file)) ? path.dirname(file) : file.slice(0, -3);
    const rest = source.replace(/^#\[cfg\(test\)\]\s+(?:#\[.*\]\s+)*(?:pub(?:\(\w+\))? )?mod (\w+)(?:;| \{[\s\S]*?^\})/gm, (all, name) => {
      if (!all.endsWith(";")) return "";
      const gone = path.join(home, name);
      for (const other of sources.keys()) if (other === `${gone}.rs` || other.startsWith(gone + path.sep)) sources.delete(other);
      return "";
    });
    if (sources.has(file)) sources.set(file, rest);
  }
  return sources;
}

/** The English given to own_language::say, and where. */
const spoken = new Map();

/** The string literals in the Rust code, as rust.json writes them. */
function rustLiterals() {
  const token = /\/\/[^\n]*|\/\*[\s\S]*?\*\/|\br(#*)"([\s\S]*?)"\1|'(?:\\[^']+|[^\\'])'|"((?:[^"\\]|\\[\s\S])*)"/g;
  const found = new Set();
  for (const [file, source] of rustSources()) {
    const where = path.relative(ROOT, file);
    // Outside its own file it is always called by its whole name.
    const say = path.basename(file) === "own_language.rs" ? "(?<!fn )\\bsay" : "own_language::say";
    for (const [, literal, name] of source.matchAll(new RegExp(`${say}\\([^,]*,\\s*(?:"([^"]*)"|([A-Z_]+)\\b)`, "g"))) {
      const text = literal ?? new RegExp(`const ${name}: &str =\\s*"([^"]*)"`).exec(source)?.[1];
      spoken.set(text ?? name, where);
    }
    for (const [, cut] of source.matchAll(/\.(?:strip_prefix|trim_start_matches)\(\s*"([^"\\]*\p{L}[^"\\]*: )"/gu)) {
      cuts.push({ cut, where });
    }
    for (const [, , raw, plain] of source.matchAll(token)) {
      const text = raw ?? plain?.replace(/\\\r?\n\s*/g, "").replace(/\\n/g, "\n").replace(/\\(["\\])/g, "$1");
      let unnamed = 0;
      if (text) found.add(text.trim().replace(/\{\{(\w+)\}\}/g, "{$1}").replace(/\{(\w*)(:[^{}]*)?\}/g, (_, name) => `{${name || ++unnamed}}`));
    }
  }
  // What is left of a sentence is what the page looks up.
  for (const { cut } of cuts) {
    for (const text of [...found]) if (text.startsWith(cut)) found.add(text.slice(cut.length));
  }
  return found;
}

/** Whether Rust says this: as one text, as whole sentences of a longer one,
 * or as one with others of its own in its slots, such as "Couldn't rename that
 * {noun}." with "tag" in it. */
function saysThis(literals) {
  const plain = (text) => text.trim().replace(/\{\w+\}/g, "{}");
  const known = new Set(["", "{}"]);
  for (const literal of literals) {
    const sentences = plain(literal).split(/(?<=[.?])\s+/);
    for (let from = 0; from < sentences.length; from++) {
      for (let to = from + 1; to <= sentences.length; to++) known.add(sentences.slice(from, to).join(" "));
    }
    const start = plain(literal).split("{}")[0].trim();
    if (ownLetters(start) >= 8) known.add(start);
  }
  const shapes = [...known].filter((text) => text.includes("{}") && /[^{}\s]/.test(text)).map((text) => text.split("{}"));
  const fills = (text, [part, ...rest]) => {
    if (rest.length === 0) return known.has(text.slice(0, text.length - part.length).trim()) && text.endsWith(part);
    for (let at = text.indexOf(part), last = -1; at > last; [last, at] = [at, text.indexOf(part, at + 1)]) {
      if (known.has(text.slice(0, at).trim()) && fills(text.slice(at + part.length), rest)) return true;
    }
    return false;
  };
  return (english) => {
    const text = plain(english);
    return known.has(text) || shapes.some(([first, ...rest]) => text.startsWith(first) && fills(text.slice(first.length), rest));
  };
}

const marks = (text) => [...text.matchAll(/\{\w+\}|\[button\]|<[^>]*>/g)].map(([mark]) => mark).sort().join(" ");
const ending = (text) => /[.:…?]$/.exec(text)?.[0] ?? "";

/** What is wrong with one translation, if anything. "A game" may stand for
 * "1 game" where `uncounted`. */
function wrongWith(english, translated, uncounted = false) {
  const from = english.split(" ## ")[0];
  if (!translated.trim()) return "is empty";
  if (translated.includes("##")) return "still has the note to whoever translates it";
  const inPlace = uncounted && !translated.includes("{n}") ? from.replace("{n}", "") : from;
  if (marks(inPlace) !== marks(translated)) return `should have the same marks: ${marks(from) || "none"}`;
  if (ending(from) !== ending(translated)) return `should end as the English does: ${ending(from) || "without a stop"}`;
  if (/[—–!]/.test(translated)) return "has a dash or an exclamation mark, which Omoio doesn't use";
  for (const sign of ["<", ">", "&", '"']) {
    if (translated.includes(sign) && !from.includes(sign)) return `has a ${sign} the English hasn't`;
  }
}

const inCode = texts();
const rust = readJson("rust.json");
const says = saysThis(rustLiterals());
for (const [english, where] of spoken) {
  if (!(english in rust)) problems.push(`${where}: own_language::say is given this, which isn't in rust.json: ${english}`);
}
for (const [english, kinds] of Object.entries(rust)) {
  for (const [slot, kind] of kinds === "say" ? [] : Object.entries(kinds)) {
    if (slot === "as") continue;
    if (!english.includes(`{${slot}}`)) problems.push(`rust.json: there is no {${slot}} in this: ${english}`);
    if (!["phrase", "list", "size"].includes(kind)) problems.push(`rust.json: "${kind}" is no kind of slot: ${english}`);
  }
  if (!says(english)) problems.push(`rust.json: no Rust code says this any more: ${english}`);
  for (const { cut, where } of cuts) {
    if (english.startsWith(cut)) problems.push(`rust.json: ${where} cuts "${cut}" off this before it is shown, so list it without: ${english}`);
  }
  if (kinds !== "say" && !kinds.as && /\{\w+\}/.test(english) && ownLetters(english) < 7) problems.push(`rust.json: too short to be told from other texts: ${english}`);
}

// Each Rust text, filled in, has to be found by its own English.
const marked = Object.fromEntries(Object.keys(rust).map((key) => [key, key.replace(/\{(\w+)\}/g, "<$1={$1}>")]));
const groups = new Map();
for (const [english, kinds] of Object.entries(rust)) groups.set(kinds.as, { ...groups.get(kinds.as), [english]: kinds.as ? { as: kinds.as } : {} });
const finders = new Map([...groups].map(([group, texts]) => [group, sayer(marked, texts, undefined, group)]));
for (const english of Object.keys(rust).filter((english) => rust[english] !== "say")) {
  // With a slot on each side of a stop, no name with a stop in it can be told.
  const name = english.includes("}. {") ? "Ω $1" : "Dr. Ω $1";
  const sample = english.replace(/\{(\w+)\}/g, name);
  if (finders.get(rust[english].as)(sample) !== marked[english].replace(/\{(\w+)\}/g, name)) {
    problems.push(`rust.json: another text is found in place of this one: ${english}`);
  }
}

// Sentences Rust put together are told from a title with a stop in it.
const two = sayer({ "Try again.": "[again]", "Couldn't copy {name}.": "[copy {name}]" }, { "Couldn't copy {name}.": {} });
for (const [english, translated] of [
  ["Couldn't copy Dr. Mario 64.", "[copy Dr. Mario 64]"],
  ["Couldn't copy Dr. Mario 64. Try again.", "[copy Dr. Mario 64] [again]"],
  ["Try again. Words of an emulator's own.", "[again] Words of an emulator's own."],
  ["Couldn't copy {name}.", "[copy {name}]"],
  ["Nothing Omoio knows", "Nothing Omoio knows"],
]) {
  if (two(english) !== translated) problems.push(`src/sentences.ts: "${english}" became "${two(english)}"`);
}

// Written in English with the release, or among the facts on where things
// are found, and shown as Rust's sentences are.
const news = JSON.parse(fs.readFileSync(path.join(ROOT, "src/whats-new.json"), "utf8"));
const finished = new Map([
  ...Object.keys(rust).map((english) => [english, "rust.json"]),
  ...[...news.lines, ...news.earlier.lines].map((english) => [english, "src/whats-new.json"]),
  ...sentences().map((english) => [english, "src/where"]),
]);
const wanted = new Map(inCode);
for (const [english, where] of finished) {
  const { where: at = where, counted } = inCode.get(english) ?? {};
  wanted.set(english, { where: at, counted, plain: true });
}
for (const [english, { where, counted, plain }] of wanted) {
  if (counted && plain) problems.push(`${where}: this is used both with plural and without, and has one place in a language file. Give it a note after ## in one of them: ${english}`);
}
const asked = process.argv[2] === "--new" ? process.argv[3] : null;
for (const file of fs.readdirSync(LANGUAGES).filter((name) => /^..\.json$/.test(name))) {
  const id = file.slice(0, 2);
  const words = readJson(file);
  const counting = new Intl.PluralRules(id);
  // French says "one" of 0 as well, so there the number has to be said.
  const oneIsOne = counting.select(0) !== "one";
  const missing = [...wanted.keys()].filter((english) => !(english in words));
  if (asked === id) console.log(JSON.stringify(Object.fromEntries(missing.map((english) => [english, ""])), null, 2));
  missing.forEach((english) => problems.push(`${file} hasn't got this, from ${wanted.get(english).where}: ${english}`));
  for (const [english, translated] of Object.entries(words)) {
    const { counted } = wanted.get(english) ?? {};
    if (!wanted.has(english)) {
      problems.push(`${file}: nothing in Omoio says this any more: ${english}`);
    } else if (!counted === (typeof translated === "object")) {
      problems.push(`${file}: ${counted ? "wants one and other" : "wants one text"}: ${english}`);
    } else if (typeof translated === "object") {
      const forms = counting.resolvedOptions().pluralCategories.filter((form) => form !== "many");
      forms.filter((form) => !translated[form]).forEach((form) => problems.push(`${file}: wants "${form}" too: ${english}`));
    }
    for (const [form, text] of Object.entries(typeof translated === "object" ? translated : { other: translated })) {
      const wrong = wrongWith(english, text, form === "one" && oneIsOne);
      if (wrong) problems.push(`${file}: the text for "${english}" ${wrong}`);
    }
  }
}

// Tauri puts a byte order mark in its copy of each, and NSIS stops at a second one.
const INSTALLER = path.join(ROOT, "src-tauri/installer");
for (const file of fs.readdirSync(INSTALLER).filter((name) => name.endsWith(".nsh"))) {
  if (fs.readFileSync(path.join(INSTALLER, file), "utf8").startsWith("\uFEFF")) problems.push(`${file}: starts with a byte order mark, so the installer can't be built`);
}

if (!asked) {
  problems.forEach((problem) => console.error(problem));
  console.log(problems.length ? `${problems.length} to put right.` : `${wanted.size} texts, all in order.`);
  process.exitCode = problems.length ? 1 : 0;
}
