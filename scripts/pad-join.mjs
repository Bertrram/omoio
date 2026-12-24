// Tries who joins by pressing a button (src/components/padJoin.ts).
//   node --test scripts/pad-join.mjs
import assert from "node:assert/strict";
import { test } from "node:test";
import { PadJoin, TOGETHER_MS } from "../src/components/padJoin.ts";

/** Plays looks at the pads, 50 ms apart, and gives who joined in order. Each
    look is what every pad holds, in the order Omoio lists them. */
function joins(looks, join = new PadJoin()) {
  const seated = [];
  looks.forEach((pads, at) => {
    const device = join.look(Object.entries(pads).map(([device, held]) => ({ device, held })), at * 50);
    if (device) seated.push(device);
  });
  return seated;
}

const times = (n, look) => Array.from({ length: n }, () => look);
const long = TOGETHER_MS / 50 + 2;

test("one press joins once", () => {
  assert.deepEqual(joins([{ xbox: [] }, { xbox: ["South"] }, ...times(long, { xbox: [] })]), ["xbox"]);
  assert.deepEqual(joins([{ xbox: [] }, ...times(20, { xbox: ["South"] })]), ["xbox"]);
});

test("two join in the order they press, not the order they are listed", () => {
  const looks = [
    { xbox: [], sony: [] },
    ...times(2, { xbox: [], sony: ["South"] }),
    ...times(long, { xbox: [], sony: [] }),
    ...times(2, { xbox: ["Start"], sony: [] }),
    ...times(long, { xbox: [], sony: [] }),
  ];
  assert.deepEqual(joins(looks), ["sony", "xbox"]);
});

test("one controller listed twice joins once, as the pad listed first", () => {
  // The real one is heard a look before its stand-in.
  const press = [
    { standIn: [], real: ["South"] },
    { standIn: ["South"], real: ["South"] },
    { standIn: ["South"], real: [] },
    ...times(long, { standIn: [], real: [] }),
  ];
  assert.deepEqual(joins([{ standIn: [], real: [] }, ...press, ...press, ...press]), ["standIn"]);
});

test("a trigger the stand-in feels late is still the same hand", () => {
  const looks = [
    { standIn: [], real: [] },
    ...times(8, { standIn: [], real: ["LT"] }),
    ...times(8, { standIn: ["LT"], real: ["LT"] }),
    ...times(long, { standIn: [], real: [] }),
  ];
  assert.deepEqual(joins(looks), ["real"]);
});

test("two friends pressing at once give one place, and the other presses again", () => {
  const looks = [
    { a: [], b: [] },
    { a: ["South"], b: ["South"] },
    ...times(long, { a: [], b: [] }),
    { a: [], b: ["South"] },
    ...times(long, { a: [], b: [] }),
  ];
  assert.deepEqual(joins(looks), ["a", "b"]);
});

test("a button down from the start counts once it is let go and pressed", () => {
  const held = times(long, { xbox: ["South"] });
  assert.deepEqual(joins(held), []);
  assert.deepEqual(joins([...held, { xbox: [] }, ...held]), ["xbox"]);
});

test("a pad switched on with a button down doesn't join on it", () => {
  assert.deepEqual(joins([{}, ...times(long, { sony: ["Guide"] }), ...times(long, { sony: [] })]), []);
});

test("a stick doesn't join, nor keep others out", () => {
  assert.deepEqual(joins([{ xbox: [] }, ...times(long, { xbox: ["LS X-", "RS Y+"] })]), []);
  const drifting = [{ a: ["South"], b: [] }, ...times(long, { a: ["LS X-"], b: [] }), ...times(long, { a: ["LS X-"], b: ["South"] })];
  assert.deepEqual(joins([{ a: [], b: [] }, ...drifting]), ["a", "b"]);
});

test("a pad pulled out before its turn doesn't join", () => {
  assert.deepEqual(joins([{ xbox: [] }, { xbox: ["South"] }, ...times(long, {})]), []);
});

test("a pad that didn't get its place asks again", () => {
  const join = new PadJoin();
  const press = [{ xbox: [] }, ...times(long, { xbox: ["South"] })];
  assert.deepEqual(joins(press, join), ["xbox"]);
  join.leave("xbox");
  assert.equal(join.look([{ device: "xbox", held: [] }], 10_000), null);
  join.look([{ device: "xbox", held: ["South"] }], 10_050);
  assert.equal(join.look([{ device: "xbox", held: ["South"] }], 10_050 + TOGETHER_MS), "xbox");
});

test("after starting over the next press is the first again", () => {
  const join = new PadJoin();
  assert.deepEqual(joins([{ a: [], b: [] }, ...times(long, { a: ["South"], b: [] })], join), ["a"]);
  join.startOver();
  // `a` is still held down, which was an answer to the last question.
  const again = [...times(long, { a: ["South"], b: [] }), { a: [], b: [] }, ...times(long, { a: [], b: ["South"] })];
  assert.deepEqual(joins(again, join), ["b"]);
});
