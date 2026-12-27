import assert from "node:assert/strict";
import { test } from "node:test";
import { byGame, gameOfAll, isBefore, isOf } from "./ofGame.ts";

test("a figure is of the game played, of one before it, or of neither", () => {
  const where = (game) => [isOf("swapforce", game), isBefore("swapforce", game)];
  assert.deepEqual(where("swapforce"), [true, false]);
  assert.deepEqual(where("giants"), [false, true]);
  assert.deepEqual(where("spyro"), [false, true]);
  assert.deepEqual(where("trapteam"), [false, false], "a later game's file the player brought");
  assert.deepEqual(where(null), [true, false], "one Omoio doesn't know is always shown");
});

test("a swapper is of a game when both halves are", () => {
  assert.equal(gameOfAll(["trapteam", "trapteam"]), "trapteam");
  assert.equal(gameOfAll(["trapteam", "swapforce"]), "swapforce");
  assert.equal(gameOfAll(["swapforce", null]), null);
  assert.equal(gameOfAll([undefined]), null);
});

test("the figures from before go by game, the newest first", () => {
  const all = ["spyro", "giants", "spyro", null].map((game, at) => ({ game, at }));
  const groups = byGame(all, (each) => each.game).map(({ game, all }) => [game, all.map(({ at }) => at)]);
  assert.deepEqual(groups, [["giants", [1]], ["spyro", [0, 2]]]);
});
