import assert from "node:assert/strict";
import test from "node:test";
import { choosePath, draftOf, maxOut, press, upgradesTurned, wantedOf } from "./figureDraft.ts";

const bash = (more = {}) =>
  draftOf({ level: 8, experience: 20_000, gold: 4120, path: "left", upgrades: { basic: [true, true, true, true], path: [true, false, false], other_path: [], soul_gem: false, wow_pow: false }, ...more });
const basic = (order) => ({ kind: "basic", path: null, order });
const way = (path, order) => ({ kind: "path", path, order });

test("an upgrade is added and taken away, and only the change is asked for", () => {
  const from = bash();
  const added = press(from, way("left", 2));
  assert.deepEqual(added.way, [true, true, false]);
  assert.deepEqual(wantedOf(from, added), { upgrades: { basic: [true, true, true, true], path: [true, true, false], soul_gem: false } });
  assert.equal(wantedOf(from, press(added, way("left", 2))), null, "back to how it was");
  assert.deepEqual(wantedOf(from, { ...from, level: 20 }), { level: 20 });
});

test("what doesn't go together is refused with why", () => {
  assert.equal(press(bash(), way("right", 1)), "path");
  assert.equal(press(bash(), basic(1)), "basic");
  assert.equal(press(bash(), { kind: "wow_pow", path: null, order: 1 }), "pow");
  const none = bash({ path: null, upgrades: { basic: [true, false, false, false], path: [false, false, false], other_path: [], soul_gem: false, wow_pow: false } });
  assert.deepEqual(press(none, basic(1)).basic, [false, false, false, false]);
  assert.equal(press(none, way("left", 1)), "path");
});

test("a path takes the basic upgrades with it, and keeps how many were on the other", () => {
  const from = bash();
  assert.deepEqual(wantedOf(from, choosePath(from, "right")), { path: "right" });
  const none = { ...from, path: null, basic: [true, false, false, false], way: [false, false, false] };
  const chosen = choosePath(none, "left");
  assert.deepEqual(chosen.basic, [true, true, true, true]);
  assert.deepEqual(upgradesTurned(none, chosen), { added: 3, taken: 0 });
});

test("filling everything in leaves the paths while none is chosen", () => {
  const most = { most_level: 20, most_gold: 65_000, can_change_soul_gem: true };
  assert.deepEqual(maxOut(bash(), most), { level: 20, gold: 65_000, path: "left", basic: [true, true, true, true], way: [true, true, true], gem: true });
  assert.deepEqual(maxOut({ ...bash(), path: null }, most).way, [false, false, false]);
  const bottom = maxOut({ ...bash(), level: null, gold: null }, { most_level: null, most_gold: null, can_change_soul_gem: true });
  assert.equal(wantedOf({ ...bash(), level: null, gold: null }, bottom).level, undefined);
  for (const had of [false, true]) {
    const sensei = { ...bash(), gem: had };
    assert.deepEqual(wantedOf(sensei, maxOut(sensei, { ...most, can_change_soul_gem: false })).upgrades, { basic: [true, true, true, true], path: [true, true, true], soul_gem: had });
  }
});
