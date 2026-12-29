import assert from "node:assert/strict";
import { test } from "node:test";
import { Still } from "./coop/still.ts";

/// Looks once a second. Each step is how many pictures came and how many were
/// decoded in that second, or null while none is meant to come.
function plays(steps) {
  const still = new Still();
  let pictures = { packets: 100, received: 100, decoded: 100, whole: 1, asked: 0 };
  still.look(pictures, 0);
  return steps.flatMap((step, at) => {
    if (step) {
      const [received, decoded] = step;
      pictures = { ...pictures, packets: pictures.packets + received * 4, received: pictures.received + received, decoded: pictures.decoded + decoded };
    }
    const said = still.look(step && pictures, (at + 1) * 1000);
    return said ? [[at + 1, said.how, said.seconds]] : [];
  });
}
const times = (count, step) => Array(count).fill(step);

test("a game that plays or stands still sets nothing off", () => {
  assert.deepEqual(plays([...times(60, [60, 60]), ...times(60, [10, 10])]), []);
});

test("pictures that come and aren't decoded count after four seconds, and once a minute", () => {
  assert.deepEqual(plays(times(70, [60, 0])), [[5, "undecoded", 4], [65, "undecoded", 64]]);
});

test("pictures that stop coming are never for a new connection", () => {
  // An encoder that hung gives way within seven seconds.
  assert.deepEqual(plays([...times(7, [0, 0]), [30, 30]]), [[5, "none", 4], [8, "back", 7]]);
  // The host's picture has ended for good.
  assert.deepEqual(plays(times(600, [0, 0])), [[5, "none", 4]]);
});

test("a moment that mends itself is nothing", () => {
  assert.deepEqual(plays([...times(4, [60, 0]), [60, 60], ...times(4, [0, 0]), [60, 60]]), []);
  // The last ones that came before the picture stopped weren't decoded.
  assert.deepEqual(plays([[60, 0], [60, 0], [0, 0], [60, 0], [60, 0], [0, 0]]), []);
});

test("nothing is counted across a time without pictures, such as between two games", () => {
  assert.deepEqual(plays([...times(4, [0, 0]), ...times(600, null), ...times(4, [0, 0]), [60, 60]]), []);
  assert.deepEqual(plays([...times(4, [60, 0]), null, ...times(4, [60, 0])]), []);
});

test("a new connection counts from nothing", () => {
  const still = new Still();
  const at = (received, decoded) => ({ packets: received * 4, received, decoded, whole: 1, asked: 0 });
  still.look(at(500, 500), 0);
  for (let second = 1; second <= 4; second++) still.look(at(500, 500), second * 1000);
  assert.equal(still.look(at(20, 0), 5_000), null);
  assert.equal(still.look(at(80, 60), 6_000), null);
});
