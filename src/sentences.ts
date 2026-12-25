/// Finds the English that a sentence was made from, and says it in another
/// language. It asks for nothing and knows no page, so scripts/texts.mjs
/// tests the very code the app runs.

/// A translation, or one for each way the language counts ("one", "other").
export type Words = Record<string, string | Record<string, string>>;

/// The texts Rust makes that a player can see, by their English. A slot
/// marked "phrase" holds words of Omoio's, which are translated too, "list" is
/// "A, B and C" and "size" is "1.5 GB". Any other holds a name or a number and
/// is never touched. "say" is a text only Windows or an offer shows, which Rust
/// itself translates (own_language.rs), so it may be too short to be told from
/// others. So may one with a group in "as": it is looked for only by `saidAs`.
export type RustTexts = Record<string, Record<string, string> | "say">;

/// How the language writes what a marked slot holds.
export interface Forms {
  list: (names: string[]) => string;
  size: (text: string) => string;
}
const AS_THEY_ARE: Forms = { list: (names) => names.join(", "), size: (text) => text };

const SLOT = /\{(\w+)\}/g;

/// The slots are filled in one go, so a player called "{name}" stays that.
export function fill(text: string, values: Record<string, string | number> = {}): string {
  return text.replace(SLOT, (slot, name: string) => (name in values ? String(values[name]) : slot));
}

/// The letters a pattern has of its own, outside its slots.
export function ownLetters(english: string): number {
  return english.replace(SLOT, "").match(/\p{L}/gu)?.length ?? 0;
}

interface Pattern {
  english: string;
  names: string[];
  shape: RegExp;
}

function pattern(english: string): Pattern {
  const names: string[] = [];
  const shape = english.split(/(\{\w+\})/).map((part) => {
    const name = /^\{(\w+)\}$/.exec(part)?.[1];
    if (!name) return part.replace(/[\\^$.*+?()[\]{}|/]/g, "\\$&");
    const at = names.indexOf(name);
    if (at >= 0) return `\\${at + 1}(?!\\d)`;
    names.push(name);
    return "(.+?)";
  });
  return { english, names, shape: new RegExp(`^${shape.join("")}$`, "su") };
}

/// A stop with a new sentence after it. A slot with one in it holds a title
/// such as "Dr. Mario 64", or has swallowed the sentence that followed.
const STOPS = /[.!?…]["”]?\s+["“]?[\p{Lu}\d]/gu;

/// What a sentence nobody knows costs, against 1 for each stop in a slot.
/// More, or "Couldn't copy Dr." is found and "Mario 64." is left over.
const UNKNOWN = 1.5;

interface Fit {
  said: string;
  cost: number;
}

/// What says a finished English sentence in the language of `words`. Text it
/// doesn't know comes back as it is.
export function sayer(words: Words, rust: RustTexts, forms = AS_THEY_ARE, group?: string): (text: string) => string {
  const patterns = Object.entries(rust)
    .filter(([english, kinds]) => kinds !== "say" && kinds.as === group && english.search(SLOT) >= 0)
    .map(([english]) => english)
    .sort((a, b) => ownLetters(b) - ownLetters(a) || b.length - a.length)
    .map(pattern);

  /// The text as one of the known ones: the pattern with the fewest stops in
  /// its slots, and of those the one with the most letters of its own.
  const fit = (text: string): Fit | undefined => {
    const known = words[text];
    if (typeof known === "string") return { said: known, cost: 0 };
    let best: { pattern: Pattern; found: string[]; cost: number } | undefined;
    for (const pattern of patterns) {
      const found = pattern.shape.exec(text)?.slice(1);
      if (!found) continue;
      const cost = found.reduce((stops, value) => stops + (value.match(STOPS)?.length ?? 0), 0);
      if (!best || cost < best.cost) best = { pattern, found, cost };
      if (cost === 0) break;
    }
    const translated = best && words[best.pattern.english];
    if (!best || typeof translated !== "string") return undefined;
    const { pattern, found, cost } = best;
    const kinds = rust[pattern.english] as Record<string, string>;
    const values = pattern.names.map((name, at) => [name, inSlot(kinds[name], found[at])]);
    return { said: fill(translated, Object.fromEntries(values)), cost };
  };

  const inSlot = (kind: string | undefined, value: string): string => {
    if (kind === "phrase") return say(value);
    if (kind === "size") return forms.size(value);
    return kind === "list" ? forms.list(value.split(/, | and /)) : value;
  };

  /// Rust puts sentences together, so when the text isn't one of the known
  /// ones it is taken apart in the way that costs least.
  const say = (text: string): string => {
    const whole = fit(text);
    if (whole?.cost === 0) return whole.said;
    // The sentences, with the space after each between them.
    const parts = text.split(/(?<=[.!?…]["”]?)(\s+)/);
    const best: Fit[] = [];
    best[parts.length + 1] = { said: "", cost: 0 };
    for (let from = parts.length - 1; from >= 0; from -= 2) {
      for (let to = parts.length; to > from; to -= 2) {
        const here = parts.slice(from, to).join("");
        const found = from === 0 && to === parts.length ? whole : fit(here);
        const one = found ?? (to === from + 1 ? { said: here, cost: UNKNOWN } : undefined);
        if (!one) continue;
        const cost = one.cost + best[to + 1].cost;
        if (!best[from] || cost < best[from].cost) best[from] = { said: one.said + (parts[to] ?? "") + best[to + 1].said, cost };
      }
    }
    return best[0].said;
  };
  return say;
}
