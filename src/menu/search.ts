/// Finding a figure by typing. Each word typed must be in the figure's name
/// or in the words that go with it, in any order: "dark spyro", "christmas".

/// Letters and digits alone, of any language, so "jet vac" finds Jet-Vac.
function plain(text: string): string {
  return text
    .toLowerCase()
    .normalize("NFD")
    .replace(/[\u0300-\u036f'’]/g, "")
    .replace(/[^\p{L}\p{N}]+/gu, " ")
    .trim();
}

export function matches(query: string, words: (string | null | undefined)[]): boolean {
  const typed = plain(query);
  const text = plain(words.filter(Boolean).join(" "));
  return typed !== "" && typed.split(" ").every((word) => text.includes(word));
}
