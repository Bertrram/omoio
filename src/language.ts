import { invoke } from "@tauri-apps/api/core";
import { fill, sayer, type RustTexts, type Words } from "./sentences";

/// Omoio's own language. The English stays in the code and is what a text is
/// looked up by, so a text without a translation is shown in English.
///
/// This module waits for its language file, and every module that imports it
/// waits with it, so `t` works in a text made as a page loads. It must never
/// import api.ts, which imports it.

export type LanguageId = "en" | "de";

/// By the name each has for itself, which is never translated. The same as
/// IDS in src-tauri/src/own_language.rs.
export const LANGUAGES: Record<LanguageId, string> = { en: "English", de: "Deutsch" };

const LOCALES: Record<LanguageId, string> = { en: "en-GB", de: "de-DE" };

const FILES = import.meta.glob<Words>("./languages/??.json", { import: "default" });

interface Read {
  language: LanguageId;
  words: Words;
  rust: RustTexts;
}

const ENGLISH: Read = { language: "en", words: {}, rust: {} };

/// English when Omoio doesn't answer or the file doesn't load, never an
/// empty window.
async function read(): Promise<Read> {
  try {
    const language = await invoke<LanguageId>("language");
    if (language !== "en") {
      const [words, rust] = await Promise.all([FILES[`./languages/${language}.json`](), import("./languages/rust.json")]);
      return { language, words, rust: rust.default as RustTexts };
    }
  } catch (err) {
    console.warn("Couldn't read Omoio's language:", err);
  }
  return ENGLISH;
}

const WAIT_MS = 3_000;

const { language, words, rust } = await Promise.race([
  read(),
  new Promise<Read>((resolve) => setTimeout(resolve, WAIT_MS, ENGLISH)),
]);
/// What this page is in. English after a wait that was too long, whatever was
/// picked.
export { language };
document.documentElement.lang = language;

const numbers = new Intl.NumberFormat(LOCALES[language]);
const counting = new Intl.PluralRules(LOCALES[language]);

/// The English of a text without the note to whoever translates it, as in
/// "Open ## a door, not a button".
const shown = (text: string) => text.split(" ## ")[0];

type Slot<S extends string> = S extends `${string}{${infer Name}}${infer Rest}` ? Name | Slot<Rest> : never;
type Values<S extends string> = [Slot<S>] extends [never] ? [] : [Record<Slot<S>, string | number>];

/// A text written here. The first argument is always the text itself, never
/// a variable, or scripts/texts.mjs can't find it.
export function t<S extends string>(text: S, ...[values]: Values<S>): string {
  const known = words[text];
  return fill(typeof known === "string" ? known : shown(text), values);
}

/// "1 game" or "4 games". It is looked up by `other`.
export function plural(n: number, one: string, other: string, values: Record<string, string | number> = {}): string {
  const known = words[other];
  const forms = typeof known === "object" ? known : { one, other: shown(other) };
  return fill(forms[counting.select(n)] ?? forms.other, { n: numbers.format(n), ...values });
}

/// The words a setting is searched by. The English ones go on working.
export function searchWords(text: string): string {
  const known = words[text];
  return typeof known === "string" ? `${shown(text)} ${known}` : shown(text);
}

/// A text that came from Rust as a finished sentence. Never for a title or
/// a name.
export const said: (text: string) => string = language === "en" ? (text) => text : sayer(words, rust);

/// The sentences of a text from a newer Omoio that this one has a
/// translation for. The whole text in English.
export function saidIfKnown(text: string): string {
  if (language === "en") return text;
  const known = text.split(/(?<=[.!?…])\s+/).map((sentence) => words[sentence]);
  return known.filter((sentence) => typeof sentence === "string").join(" ");
}
