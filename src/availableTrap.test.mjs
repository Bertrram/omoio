import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";
import { availableTrap, fits, soldIn } from "./availableTrap.ts";

const rust = (file) => readFileSync(new URL(`../src-tauri/src/core/${file}`, import.meta.url), "utf8");
const villains = [...rust("villains.rs").matchAll(/villain\((\d+), "([^"]+)", (?:Some\((\w+)\)|None)\)/g)].map(([, id, name, element]) => ({
  id: Number(id),
  name,
  element: element?.toLowerCase() ?? null,
}));
/// The element of each trap id, 210 to 220 (`element` in figures.rs).
const ELEMENTS = ["magic", "water", "air", "undead", "tech", "fire", "earth", "life", "dark", "light", "kaos"];
const trap = (id, variant, more = {}) => ({ id, variant, element: ELEMENTS[id - 210], kind: "trap", ...more });
const named = [...rust("traps.rs").matchAll(/\((\d+), (0x\w+), "([^"]+)"\)/g)].map(([, id, variant, name]) => trap(Number(id), Number(variant), { name }));
const offers = [...named, trap(220, 0x301e, { name: "Kaos Trap" }), trap(220, 0x351f, { name: "Ultimate Kaos Trap" }), { id: 450, variant: 0x3000, element: "life", kind: "character", name: "Gusto" }];
const called = (name) => villains.find((each) => each.name === name);
const made = (name) => availableTrap(called(name), [], offers)?.offer.name;

test("every villain gets a trap that holds it, made new when there is none", () => {
  assert.equal(villains.length, 46);
  assert.equal(named.length, 58);
  for (const villain of villains) {
    const { offer } = availableTrap(villain, [], offers);
    assert.equal(offer.kind, "trap", villain.name);
    assert.equal(offer.element, villain.element ?? "kaos", villain.name);
    assert.equal(offer.id === 220, villain.name === "Kaos", villain.name);
  }
});

test("the six sold in a trap get that one, and the rest an ordinary one", () => {
  const six = ["Shield Shredder", "Brawl and Chain", "Shrednaught", "Broccoli Guy", "Lob Goblin", "Tussle Sprout"];
  assert.deepEqual(six.map(made), ["Emerald Energy", "Wet Walter", "Makers Mana", "Oak Eagle", "Shining Ship", "Spinning Sandstorm"]);
  assert.equal(villains.filter((villain) => offers.some((offer) => soldIn(villain, offer))).length, 6);
  const rest = ["Bomb Shell", "The Gulper", "Dreamcatcher", "Wolfgang", "Dr. Krankcase", "Chef Pepper Jack", "Golden Queen", "Chompy Mage", "Night Shade", "Luminous", "Kaos"];
  assert.deepEqual(rest.map(made), [
    "Axe of Illusion", "Tidal Tiki", "Breezy Bird", "Spirit Sphere", "Factory Flower", "Eternal Flame",
    "Rock Hawk", "Weed Whacker", "Shadow Spider", "Heavenly Hawk", "Kaos Trap",
  ]);
});

test("one that holds a villain, or may, is never picked", () => {
  for (const villain of villains) {
    const full = offers.filter((offer) => fits(villain, offer)).map((offer) => ({ ...offer, empty: false }));
    assert.ok(full.length > 0, villain.name);
    assert.equal(availableTrap(villain, full, []), null, villain.name);
    assert.ok("offer" in availableTrap(villain, full, offers), villain.name);
  }
});

test("a new one has a name the player's traps don't have, while there is one", () => {
  const full = (name) => ({ ...offers.find((offer) => offer.name === name), empty: false });
  const next = (villain, ...have) => availableTrap(called(villain), have.map(full), offers).offer;
  const second = next("Chompy Mage", "Weed Whacker");
  assert.equal(second.element, "life");
  assert.ok(!["Weed Whacker", "Emerald Energy", "Oak Eagle"].includes(second.name), second.name);
  assert.equal(next("Broccoli Guy", "Weed Whacker").name, "Oak Eagle", "the one it was sold in still goes first");
  assert.equal(availableTrap(called("Broccoli Guy"), [trap(217, 0x3003, { empty: false })], offers).offer.name, "Weed Whacker");
  assert.equal(next("Kaos", "Kaos Trap").name, "Kaos Trap");
  const all = offers.filter((offer) => offer.element === "life" && offer.kind === "trap").map((offer) => ({ ...offer, empty: false }));
  assert.equal(availableTrap(called("Chompy Mage"), all, offers).offer.name, "Weed Whacker", "the usual one again when all are there");
});

test("an empty one the player has goes before a new one", () => {
  const empty = (id, variant) => trap(id, variant, { empty: true });
  const pick = (name, saved) => availableTrap(called(name), saved, offers).saved?.variant;
  const water = [empty(217, 0x300a), empty(211, 0x3002), empty(211, 0x3006), empty(211, 0x3007)];
  assert.equal(pick("Brawl and Chain", water), 0x3002, "the one it was sold in");
  assert.equal(pick("The Gulper", water), 0x3006, "the one used last, leaving Brawl and Chain's");
  assert.equal(pick("The Gulper", water.slice(0, 2)), 0x3002, "Brawl and Chain's when it is the only one");
  assert.equal(pick("Bomb Shell", water), undefined, "none of its element");
  assert.equal(pick("Kaos", water), undefined);
});

test("a trap nobody knows the use of is left alone, and a short list still does", () => {
  const instant = [trap(211, 0x3004, { empty: true }), trap(217, 0x3002, { empty: true })];
  assert.equal(availableTrap(called("The Gulper"), instant, instant), null);
  assert.equal(availableTrap(called("The Gulper"), [], [trap(211, 0x3002), trap(211, 0x3006)]).offer.variant, 0x3006);
  assert.equal(availableTrap(called("The Gulper"), [], []), null);
});
