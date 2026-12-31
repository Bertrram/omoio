import assert from "node:assert/strict";
import { test } from "node:test";
import { Takes } from "./coop/takes.ts";

/// Looks once a second. Each step is how many pictures came and how many were
/// decoded in that second, or null while none is meant to come.
function plays(steps) {
  const takes = new Takes();
  let pictures = { packets: 0, received: 100, decoded: 100, whole: 1, asked: 0 };
  takes.look(pictures, 0);
  return steps.flatMap((step, at) => {
    if (step) pictures = { ...pictures, received: pictures.received + step[0], decoded: pictures.decoded + step[1] };
    const asks = takes.look(step && pictures, (at + 1) * 1000);
    return asks ? [[at + 1, asks]] : [];
  });
}
const times = (count, step) => Array(count).fill(step);

test("a PC that keeps up asks for nothing, whatever the game draws", () => {
  assert.deepEqual(plays([...times(60, [60, 60]), ...times(60, [30, 30]), ...times(60, [10, 10]), ...times(60, [60, 57])]), []);
});

test("one that falls behind has half of them after three seconds, and tries all again", () => {
  assert.deepEqual(plays([...times(3, [60, 40]), ...times(30, [30, 30]), ...times(600, [60, 60])]), [[3, 30], [33, 60]]);
});

test("each try that doesn't go well makes the next one later", () => {
  // It shows 40 a second at most.
  const takes = new Takes();
  let pictures = { packets: 0, received: 0, decoded: 0, whole: 1, asked: 0 };
  const asked = [];
  for (let at = 0, fps = 60; at < 2_000; at++) {
    const asks = takes.look(pictures, at * 1000);
    if (asks) asked.push([at, (fps = asks)]);
    pictures = { ...pictures, received: pictures.received + fps, decoded: pictures.decoded + Math.min(fps, 40) };
  }
  const tries = asked.filter(([, fps]) => fps === 60).map(([at]) => at);
  assert.deepEqual(tries.map((at, index) => at - (tries[index - 1] ?? 0)), [33, 63, 123, 243, 483, 483, 483]);
});

test("after a good while the next time counts as the first", () => {
  const slow = times(3, [60, 40]);
  const steps = [...slow, ...times(30, [30, 30]), ...slow, ...times(60, [30, 30]), ...times(120, [60, 60]), ...slow, ...times(40, [30, 30])];
  const asked = plays(steps);
  assert.deepEqual(asked.slice(-2).map(([at]) => at), [219, 249]);
});

test("a moment that mends itself is nothing, nor is a lost picture", () => {
  assert.deepEqual(plays([[60, 0], [60, 10], [60, 110], [60, 0], [60, 60]]), []);
});

test("a game that was away counts from where it is again", () => {
  assert.deepEqual(plays([[60, 40], [60, 40], ...times(5, null), [60, 40], [60, 40], [60, 60]]), []);
});

test("a new connection begins with all of them, as the host has it", () => {
  const takes = new Takes();
  const at = (received, decoded) => ({ packets: 0, received, decoded, whole: 1, asked: 0 });
  takes.look(at(0, 0), 0);
  for (let second = 1; second < 3; second++) takes.look(at(second * 60, second * 40), second * 1000);
  assert.equal(takes.look(at(180, 120), 3_000), 30);
  assert.equal(takes.look(at(20, 20), 4_000), null);
  for (let second = 5; second < 7; second++) assert.equal(takes.look(at(second * 60, second * 40), second * 1000), null);
  assert.equal(takes.look(at(420, 200), 7_000), 30);
});
