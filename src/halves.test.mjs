import assert from "node:assert/strict";
import { test } from "node:test";
import { couldChange, couldMakeWay, pairHalves } from "./halves.ts";

const top = (slot, file) => ({ slot, half: "top", file });
const bottom = (slot, file) => ({ slot, half: "bottom", file });
const whole = (slot, file) => ({ slot, half: null, file });

/// Whom `half` could take the place of, with `beside` the files it stood with.
const makesWay = (on, mates, half, beside) =>
  couldMakeWay(
    pairHalves(on, mates),
    half,
    (slot) => on.find((one) => one.slot === slot).half,
    (slot) => beside.includes(on.find((one) => one.slot === slot).file)
  );

const two = [["blast top", "blast bottom"], ["wash top", "wash bottom"]];

test("halves put on together stand together, whatever their slots", () => {
  const on = [top(0, "blast top"), bottom(1, "wash bottom"), top(2, "wash top"), bottom(3, "blast bottom")];
  assert.deepEqual(pairHalves(on, two), [[0, 3], [2, 1]]);
});

test("a half whose partner came off doesn't take the other player's", () => {
  assert.deepEqual(pairHalves([top(0, "blast top"), top(2, "wash top"), bottom(3, "wash bottom")], two), [[0], [2, 3]]);
  assert.deepEqual(pairHalves([bottom(1, "blast bottom"), top(2, "wash top"), bottom(3, "wash bottom")], two), [[2, 3], [1]]);
});

test("halves Omoio knows nothing about go by slot", () => {
  assert.deepEqual(pairHalves([whole(0), top(1), bottom(2), top(3)], []), [[0], [1, 2], [3]]);
});

test("the newest pair counts when a half has stood with two", () => {
  const on = [top(0, "a"), bottom(1, "b"), bottom(2, "c")];
  assert.deepEqual(pairHalves(on, [["a", "c"], ["a", "b"]]), [[0, 2], [1]]);
});

test("a half that comes back joins the one that waits for it", () => {
  const on = [top(0, "blast top"), top(2, "wash top"), bottom(3, "wash bottom")];
  assert.deepEqual(makesWay(on, two, "bottom", ["wash bottom"]), []);
  assert.deepEqual(makesWay([whole(0, "spyro"), bottom(2, "blast bottom")], two, "top", ["spyro"]), []);
});

test("a half that was changed swaps back in its own swapper only", () => {
  const mates = [["blast top", "other bottom"], ...two];
  const on = [top(0, "blast top"), bottom(1, "other bottom"), top(2, "wash top"), bottom(3, "wash bottom")];
  assert.deepEqual(makesWay(on, mates, "bottom", ["wash bottom"]), [[0, 1]]);
});

test("a Skylander never takes the place of one it stood beside", () => {
  assert.deepEqual(makesWay([whole(0, "elf"), whole(1, "eruptor")], [], null, ["elf"]), [[1]]);
  assert.deepEqual(makesWay([whole(0, "elf"), whole(1, "eruptor")], [], null, []), [[0], [1]]);
});

test("a half put on beside a whole swapper goes into it, so three never stand", () => {
  const changes = (on, half) => couldChange(pairHalves(on, two), half, (slot) => on.find((one) => one.slot === slot).half);
  const blast = [top(0, "blast top"), bottom(1, "blast bottom")];
  assert.deepEqual(changes(blast, "top"), [[0, 1]]);
  assert.deepEqual(changes([...blast, whole(2, "spyro")], "bottom"), [[0, 1]]);
  assert.deepEqual(changes([...blast, top(2, "wash top"), bottom(3, "wash bottom")], "top"), [[0, 1], [2, 3]], "the player says which");
  assert.deepEqual(changes([...blast, top(2, "wash top")], "bottom"), [], "it joins the one that waits");
  assert.deepEqual(changes([top(0, "blast top")], "bottom"), []);
  assert.deepEqual(changes([whole(0, "spyro")], "top"), []);
  assert.deepEqual(changes([], "top"), []);
});
