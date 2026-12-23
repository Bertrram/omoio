import assert from "node:assert/strict";
import { test } from "node:test";
import * as wire from "../src/wire.js";
import { bytesOf, ended, hexOf, vectors } from "./client.mjs";
import { onDisk, text } from "./vectors.mjs";

test("vectors.json is what vectors.mjs makes", () => {
  assert.equal(onDisk(), text);
});

test("every request is read as what it is", () => {
  const { ticket, room } = vectors;
  const KINDS = { Open: 1, Wait: 2, Join: 3, Answer: 4, Prove: 5, Invite: 6, Reply: 7, End: 8 };
  assert.equal(vectors.requests.length, 13);
  for (const { name, size, hex } of vectors.requests) {
    const bytes = bytesOf(hex);
    assert.equal(bytes.length, size, name);
    assert.ok(wire.isOurs(bytes));
    const said = wire.read(bytes);
    assert.equal(said.kind, KINDS[name.split(",")[0]], name);
    assert.equal(said.ticket, ticket, name);
    if (said.kind === wire.JOIN) assert.equal(said.room, room);
    if (said.body) assert.equal(hexOf(said.body), hex.slice(said.kind === wire.JOIN ? 44 : 40), name);
  }
});

test("a request one byte short or long is refused", () => {
  assert.equal(vectors.refused_requests.length, 26);
  for (const { name, hex, server_says } of vectors.refused_requests) {
    const bytes = bytesOf(hex);
    if (server_says === "404") assert.ok(bytes.length < wire.SHORTEST || bytes.length > wire.LONGEST, name);
    else {
      assert.equal(server_says, ended(11));
      assert.equal(wire.read(bytes), undefined, name);
    }
  }
});

test("no other kind and size belong together", () => {
  const fits = new Set(vectors.requests.map(({ hex, size }) => `${parseInt(hex.slice(6, 8), 16)} ${size}`));
  for (let kind = 0; kind < 256; kind++)
    for (let size = 20; size <= 468; size++) {
      const bytes = new Uint8Array(size);
      bytes[3] = kind;
      assert.equal(wire.read(bytes) !== undefined, fits.has(`${kind} ${size}`), `kind ${kind}, ${size} bytes`);
    }
});

test("every answer is written as the examples say", () => {
  const body = (name) => bytesOf(vectors.answers.find((a) => a.name === name).hex.slice(8));
  const made = {
    Room: wire.room(vectors.room),
    "Nothing yet": wire.nothingYet(),
    Asked: wire.answer(wire.ASKED, body("Asked")),
    Answered: wire.answer(wire.ANSWERED, body("Answered")),
    Proved: wire.answer(wire.PROVED, body("Proved")),
    Invited: wire.answer(wire.INVITED, body("Invited")),
    Replied: wire.answer(wire.REPLIED, body("Replied")),
    Taken: wire.taken(),
  };
  const whys = [
    wire.NO_SUCH_CODE,
    wire.WRONG_CODE,
    wire.NOT_LET_IN,
    wire.OTHER_LEFT,
    wire.TIME_RAN_OUT,
    wire.TOO_MANY_TRIES,
    wire.FULL,
    wire.SWITCHED_OFF,
    wire.TOO_OLD,
    wire.OTHER_VERSION,
    wire.NOT_UNDERSTOOD,
  ];
  const endings = vectors.answers.filter(({ name }) => name.startsWith("Ended"));
  assert.deepEqual(
    endings.map(({ hex }) => hex),
    whys.map((why) => hexOf(wire.ended(why))),
  );
  assert.equal(vectors.answers.length, Object.keys(made).length + whys.length);
  for (const [name, bytes] of Object.entries(made))
    assert.equal(hexOf(bytes), vectors.answers.find((a) => a.name === name).hex, name);
});

test("an address is counted by the right bytes", () => {
  assert.equal(vectors.addresses.length, 10);
  for (const { address, counts_as } of vectors.addresses)
    assert.equal(hexOf(wire.countedAs(address)), counts_as, address);
  for (const { address } of vectors.refused_addresses) assert.equal(wire.countedAs(address), undefined, address);
});
