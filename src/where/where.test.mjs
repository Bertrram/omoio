import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";
import { isGivenIn } from "./hats.ts";
import { ADVENTURE_PACKS, chapterOf, LISTS, placesOf, sentences } from "./places.ts";

const rust = readFileSync(new URL("../../src-tauri/src/core/hats.rs", import.meta.url), "utf8");
/// Every hat with a name in core/hats.rs, and the four the games have that
/// notes on the figures once disagreed on.
const KNOWN = new Set([...[...rust.matchAll(/\((\d+), "/g)].map(([, hat]) => Number(hat)), 152, 153, 154, 230]);
const upTo = (last) => [...KNOWN].filter((hat) => hat <= last).sort((a, b) => a - b);
const numbers = (kind, game) => [...LISTS[kind][game].each.keys()].sort((a, b) => a - b);
const every = Object.entries(LISTS).flatMap(([kind, games]) =>
  Object.entries(games).flatMap(([game, { each, rest }]) => [
    ...[...each].flatMap(([id, places]) => places.map((place) => ({ kind, game, id, place }))),
    ...rest.map((place) => ({ kind, game, id: null, place })),
  ])
);
const sold = (game, shop) => every.filter((one) => one.kind === "hat" && one.game === game && one.place.shop === shop).length;

test("every hat a game has is placed, and none Omoio doesn't know", () => {
  assert.equal(KNOWN.size, 266);
  const oneVersion = [9, 18, 43, 44, 45];
  assert.equal(upTo(45).length, 45);
  assert.deepEqual(numbers("hat", "spyro"), upTo(45).filter((hat) => !oneVersion.includes(hat)));
  for (const hat of oneVersion) assert.deepEqual(placesOf("hat", "spyro", hat), []);
  assert.equal(numbers("hat", "giants").length, 89);
  assert.deepEqual(numbers("hat", "giants"), upTo(96));
  assert.equal(numbers("hat", "swapforce").length, 147);
  assert.deepEqual(numbers("hat", "swapforce"), upTo(154));
  // SWAP Force's three from figures of its own never came to Trap Team.
  assert.equal(numbers("hat", "trapteam").length, 242);
  assert.deepEqual(numbers("hat", "trapteam"), upTo(253).filter((hat) => ![152, 153, 154].includes(hat)));
  for (const game of ["superchargers", "imaginators"]) {
    for (const hat of KNOWN) assert.ok(placesOf("hat", game, hat).length > 0, `${game} ${hat}`);
    for (const hat of numbers("hat", game)) assert.ok(KNOWN.has(hat), `${game} ${hat}`);
  }
});

test("no list takes a hat from another", () => {
  assert.deepEqual([sold("swapforce", "Tuk's Emporium"), sold("giants", "Auric"), sold("giants", "Hatterson")], [111, 34, 10]);
  assert.deepEqual([sold("trapteam", "Hatterson"), sold("trapteam", "Auric")], [20, 13]);
  assert.equal(every.filter(({ game, place }) => game === "trapteam" && place.task?.startsWith("Not found in this game.")).length, 124);
});

test("every trinket and treasure is placed by its game's own number", () => {
  assert.deepEqual(numbers("trinket", "trapteam"), [...Array(33).keys()]);
  assert.deepEqual(placesOf("trinket", "giants", 1), []);
  assert.deepEqual(numbers("treasure", "giants"), [...Array(16).keys()]);
  // 313 is Soda Springs, which has none.
  const levels = [300, 301, 302, 303, 304, 305, 306, 307, 308, 309, 310, 311, 312, 314, 316, 318, 319, 320, 325, 326, 327];
  assert.deepEqual(numbers("treasure", "trapteam"), levels);
  assert.equal(numbers("treasure", "swapforce").length, 48);
  for (const treasure of numbers("treasure", "swapforce")) assert.ok(Number.isInteger(treasure) && treasure > 0 && treasure < 2 ** 32, String(treasure));
  assert.equal(placesOf("treasure", "superchargers", 7).length, 1);
  for (const game of ["spyro", "imaginators"]) assert.deepEqual(placesOf("treasure", game, 1), []);
});

test("the two Giants levels whose numbers were once swapped are right", () => {
  assert.equal(placesOf("treasure", "giants", 11)[0].level, "Troll Home Security");
  assert.equal(placesOf("treasure", "giants", 8)[0].level, "Time of the Giants");
});

test("the hat that lies in a level and is sold too has both", () => {
  const [found, bought] = placesOf("hat", "trapteam", 215);
  assert.deepEqual([found.level, found.price, bought.level, bought.price], ["Soda Springs", undefined, "Skylanders Academy", 500]);
});

test("a price stands with what is sold, and only there", () => {
  for (const { game, id, place } of every) {
    // No source has what the ship's own shop in Giants asks.
    const unpriced = game === "giants" && place.shop === "Hatterson";
    assert.equal(place.price !== undefined, place.shop !== undefined && !unpriced, `${game} ${id}`);
    assert.ok(place.price === undefined || place.price > 0, `${game} ${id}`);
    assert.ok(place.rank === undefined || (place.rank > 0 && place.rank <= 80), `${game} ${id}`);
  }
});

test("each place says something, in a level that is one", () => {
  for (const { game, id, place } of every) {
    const { level, ...rest } = place;
    assert.ok(Object.keys(rest).length > 0 || ADVENTURE_PACKS.includes(level), `${game} ${id}`);
    if (level && ["spyro", "giants", "trapteam"].includes(game)) {
      const hub = ["Skylanders Academy", "The Dread-Yacht"].includes(level);
      assert.ok(hub || ADVENTURE_PACKS.includes(level) || chapterOf(game, level), level);
    }
  }
  assert.equal(chapterOf("trapteam", "Monster Marsh"), 7);
  assert.equal(chapterOf("swapforce", "Winter Keep"), null);
});

test("only the hats a game gives count towards having them all", () => {
  const given = (game, last) => Array.from({ length: last }, (_, at) => at + 1).filter((hat) => isGivenIn(game, hat)).length;
  assert.deepEqual([given("giants", 253), given("swapforce", 253), given("trapteam", 253)], [89, 147, 118]);
  // On the Wii, whose saves are the ones that can be read.
  assert.equal(given("spyro", 253), 41);
  assert.ok(isGivenIn("spyro", 45) && !isGivenIn("spyro", 9) && !isGivenIn("trapteam", 152) && isGivenIn("superchargers", 12));
});

test("the sentences are short and written as the rest of Omoio", () => {
  const all = sentences();
  assert.ok(all.length > 80 && all.length < 120, String(all.length));
  for (const text of all) {
    assert.ok(text.length <= 90, text);
    assert.match(text, /^[A-Z].*[^.]\.$/);
    assert.doesNotMatch(text, /[—–!]|\bsimply\b|\bjust\b/i);
  }
});
