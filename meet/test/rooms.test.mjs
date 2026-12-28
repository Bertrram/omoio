// The rules, on a clock that only moves when a test moves it.
import assert from "node:assert/strict";
import { randomBytes } from "node:crypto";
import { test } from "node:test";
import { Rooms } from "../src/rooms.js";
import * as wire from "../src/wire.js";
import * as c from "./client.mjs";

const SECOND = 1000;
const MINUTE = 60 * SECOND;
const HELD = "held";

class Clock {
  time = 1_800_000_000_000;
  timers = new Set();
  now() {
    return this.time;
  }
  after(ms, run) {
    const timer = { at: this.time + ms, run };
    this.timers.add(timer);
    return timer;
  }
  stop(timer) {
    this.timers.delete(timer);
  }
  move(ms) {
    const until = this.time + ms;
    for (;;) {
      const next = [...this.timers].filter(({ at }) => at <= until).sort((a, b) => a.at - b.at)[0];
      if (!next) break;
      this.timers.delete(next);
      this.time = next.at;
      next.run();
    }
    this.time = until;
  }
}

function server(draw = () => randomBytes(2).readUInt16LE() & 0x7fff) {
  const clock = new Clock();
  const rooms = new Rooms(clock, draw);
  /** Sends a request and gives an object whose `said` is the answer once there is one, and "held" until then. */
  const send = (bytes, from = "somewhere") => {
    const got = { said: HELD };
    const answer = rooms.ask(wire.read(new Uint8Array(bytes)), from);
    if (answer instanceof Promise) answer.then((later) => (got.said = c.hexOf(later)));
    else got.said = c.hexOf(answer);
    return got;
  };
  const isEmpty = () => rooms.rooms.size === 0 && rooms.seats.size === 0;
  return { clock, rooms, send, isEmpty };
}
/** Lets the answers that were given reach whoever waited for them. */
const settle = () => new Promise((done) => setImmediate(done));

/** Two PCs, brought to `step`. The host is always left waiting, and so is the friend until she has replied. */
function meeting(step, on = server()) {
  const host = c.newTicket();
  const friend = c.newTicket();
  const parts = {
    ke1: randomBytes(96),
    ke2: randomBytes(320),
    proof: randomBytes(144),
    invite: randomBytes(448),
    reply: randomBytes(448),
  };
  const room = c.roomIn(Buffer.from(on.send(c.open(host), "host's").said, "hex"));
  const last = { host: on.send(c.wait(host, 0)) };
  if (step >= 1) {
    on.send(c.join(friend, room, parts.ke1), "friend's");
    last.friend = on.send(c.wait(friend, 0));
  }
  if (step >= 2) last.host = on.send(c.answer(host, parts.ke2));
  if (step >= 3) last.friend = on.send(c.prove(friend, parts.proof));
  if (step >= 4) last.host = on.send(c.invite(host, parts.invite));
  if (step >= 5) last.friend = on.send(c.reply(friend, parts.reply));
  return { ...on, host, friend, room, parts, last };
}

test("a whole meeting", async () => {
  const s = server();
  const host = c.newTicket();
  const friend = c.newTicket();
  const [ke1, ke2, proof, invite, reply] = [96, 320, 144, 448, 448].map((n) => randomBytes(n));
  const opened = s.send(c.open(host));
  assert.match(opened.said, /^4f4d0181....$/);
  const room = c.roomIn(Buffer.from(opened.said, "hex"));

  let atHost = s.send(c.wait(host, 0));
  assert.equal(s.send(c.join(friend, room, ke1)).said, c.NOTHING_YET);
  await settle();
  assert.equal(atHost.said, "4f4d0183" + ke1.toString("hex"));

  let atFriend = s.send(c.wait(friend, 0));
  assert.equal(atFriend.said, HELD);
  atHost = s.send(c.answer(host, ke2));
  await settle();
  assert.equal(atFriend.said, "4f4d0184" + ke2.toString("hex"));

  atFriend = s.send(c.prove(friend, proof));
  await settle();
  assert.equal(atHost.said, "4f4d0185" + proof.toString("hex"));

  atHost = s.send(c.wait(host, 2));
  assert.equal(atHost.said, HELD);
  atHost = s.send(c.invite(host, invite));
  await settle();
  assert.equal(atFriend.said, "4f4d0186" + invite.toString("hex"));

  assert.equal(s.send(c.reply(friend, reply)).said, c.TAKEN);
  await settle();
  assert.equal(atHost.said, "4f4d0187" + reply.toString("hex"));

  assert.equal(s.send(c.end(host, 0)).said, c.TAKEN);
  assert.ok(s.isEmpty());
});

test("a message is there for a wait that comes after it", async () => {
  const s = meeting(5);
  assert.equal(s.send(c.wait(s.host, 2)).said, "4f4d0187" + s.parts.reply.toString("hex"));
  assert.equal(s.send(c.wait(s.host, 2)).said, "4f4d0187" + s.parts.reply.toString("hex"), "and again");
});

// What the specification lets each side say at each step, and what it gets.
// Written out here, not taken from rooms.js.
const TABLE = {
  0: { host: { "Wait 0": HELD } },
  1: { host: { "Wait 0": "Asked", Answer: HELD }, friend: { "Wait 0": HELD } },
  2: { host: { "Wait 1": HELD }, friend: { "Wait 0": "Answered", Prove: HELD } },
  3: { host: { "Wait 1": "Proved", "Wait 2": HELD, Invite: HELD }, friend: { "Wait 1": HELD } },
  4: { host: { "Wait 2": HELD }, friend: { "Wait 1": "Invited", Reply: "Taken" } },
  5: { host: { "Wait 2": "Replied" }, friend: {} },
};
// What a side has already sent by then, and what sending it again gives.
const AGAIN = {
  0: { host: { Open: "Room" } },
  1: { host: { Open: "Room" }, friend: { Join: "Nothing yet" } },
  2: { host: { Open: "Room", Answer: HELD }, friend: { Join: "Nothing yet" } },
  3: { host: { Open: "Room", Answer: "Proved" }, friend: { Join: "Nothing yet", Prove: HELD } },
  4: { host: { Open: "Room", Answer: "Nothing yet", Invite: HELD }, friend: { Join: "Nothing yet", Prove: "Invited" } },
  5: {
    host: { Open: "Room", Answer: "Nothing yet", Invite: "Replied" },
    friend: { Join: "Nothing yet", Prove: "Nothing yet", Reply: "Taken" },
  },
};

test("each side may say what the table says at each step, and nothing else", async () => {
  let refused = 0;
  for (let step = 0; step <= 5; step++)
    for (const side of step === 0 ? ["host"] : ["host", "friend"]) {
      const sayings = {
        Open: (t) => c.open(t),
        Join: (t, room) => c.join(t, room),
        Answer: (t) => c.answer(t),
        Prove: (t) => c.prove(t),
        Invite: (t) => c.invite(t),
        Reply: (t) => c.reply(t),
      };
      for (const has of [0, 1, 2, 3, 255]) sayings[`Wait ${has}`] = (t) => c.wait(t, has);
      for (const why of [1, 5, 255]) sayings[`End ${why}`] = (t) => c.end(t, why);
      const allowed = { ...TABLE[step][side], ...AGAIN[step][side] };
      for (const [name, make] of Object.entries(sayings)) {
        const s = meeting(step);
        await settle();
        const before = structure(s.rooms);
        const got = s.send(make(s[side], s.room));
        const where = `${side} says ${name} at step ${step}`;
        if (!(name in allowed)) {
          assert.equal(got.said, c.ended(11), where);
          assert.equal(structure(s.rooms), before, `${where} changes nothing`);
          refused++;
          continue;
        }
        const { ke1, ke2, proof, invite, reply } = s.parts;
        const whole = {
          held: HELD,
          Room: `4f4d0181${Buffer.from([s.room & 255, s.room >> 8]).toString("hex")}`,
          "Nothing yet": c.NOTHING_YET,
          Asked: "4f4d0183" + ke1.toString("hex"),
          Answered: "4f4d0184" + ke2.toString("hex"),
          Proved: "4f4d0185" + proof.toString("hex"),
          Invited: "4f4d0186" + invite.toString("hex"),
          Replied: "4f4d0187" + reply.toString("hex"),
          Taken: c.TAKEN,
        };
        assert.equal(got.said, whole[allowed[name]], where);
      }
    }
  // 11 sides and steps, 14 sayings each, and the 15 and 21 above that fit.
  assert.equal(refused, 11 * 14 - 15 - 21);
});

/** Everything the server holds, spelled out. */
function structure(rooms) {
  return JSON.stringify(rooms, (key, value) => {
    if (key === "clock") return undefined;
    if (value instanceof Map) return [...value];
    if (key === "timer") return value.at;
    return value;
  });
}

test("the first of a kind counts", async () => {
  const s = meeting(3);
  const other = randomBytes(144);
  s.send(c.prove(s.friend, other));
  assert.equal(s.send(c.wait(s.host, 1)).said, "4f4d0185" + s.parts.proof.toString("hex"));

  const joined = meeting(1);
  joined.send(c.join(joined.friend, joined.room));
  joined.send(c.join(joined.friend, (joined.room + 1) & 0x7fff));
  assert.equal(joined.send(c.wait(joined.host, 0)).said, "4f4d0183" + joined.parts.ke1.toString("hex"));
});

test("a request that waits gets nothing yet after 25 seconds, and not before", async () => {
  const kinds = {
    "Wait(0) from the host": [0, (s) => c.wait(s.host, 0)],
    "Wait(0) from the friend": [1, (s) => c.wait(s.friend, 0)],
    Answer: [1, (s) => c.answer(s.host)],
    Prove: [2, (s) => c.prove(s.friend)],
    Invite: [3, (s) => c.invite(s.host)],
  };
  for (const [name, [step, make]] of Object.entries(kinds)) {
    const s = meeting(step);
    const got = s.send(make(s));
    s.clock.move(25 * SECOND - 1);
    await settle();
    assert.equal(got.said, HELD, name);
    s.clock.move(1);
    await settle();
    assert.equal(got.said, c.NOTHING_YET, name);
  }
});

test("a newer request from the same PC frees the older one", async () => {
  const s = meeting(0);
  const newer = s.send(c.wait(s.host, 0));
  await settle();
  assert.equal(s.last.host.said, c.NOTHING_YET);
  assert.equal(newer.said, HELD);
  s.send(c.open(s.host));
  await settle();
  assert.equal(newer.said, c.NOTHING_YET);
});

test("two friends at once: one gets in", async () => {
  const s = meeting(0);
  const friends = Array.from({ length: 1000 }, () => c.newTicket());
  const said = friends.map((ticket, i) => s.send(c.join(ticket, s.room), `friend ${i}`).said);
  assert.equal(said[0], c.NOTHING_YET);
  assert.ok(said.slice(1).every((one) => one === c.ended(1)));
  assert.equal(s.rooms.seats.size, 2);
});

test("a code that never was, is in use, or is over gives the same bytes", () => {
  const s = server(() => 7);
  const never = s.send(c.join(c.newTicket(), 7)).said;
  const m = meeting(1, s);
  const used = s.send(c.join(c.newTicket(), 7)).said;
  s.send(c.end(m.host, 0));
  const over = s.send(c.join(c.newTicket(), 7)).said;
  const outside = s.send(c.join(c.newTicket(), 40000)).said;
  assert.deepEqual([never, used, over, outside], Array(4).fill(c.ended(1)));
});

test("an unknown ticket gives no such code, and End is taken", () => {
  const s = server();
  for (const make of [(t) => c.wait(t, 0), c.answer, c.prove, c.invite, c.reply])
    assert.equal(s.send(make(c.newTicket())).said, c.ended(1));
  assert.equal(s.send(c.end(c.newTicket(), 2)).said, c.TAKEN);
  assert.ok(s.isEmpty());
});

test("End deletes at once, at every step, and tells the other side why", async () => {
  for (let step = 0; step <= 5; step++)
    for (const side of step === 0 ? ["host"] : ["host", "friend"])
      for (const why of [0, 2, 3, 4]) {
        const s = meeting(step);
        const other = side === "host" ? "friend" : "host";
        await settle();
        const waited = step > 0 && s.last[other].said === HELD;
        assert.equal(s.send(c.end(s[side], why)).said, c.TAKEN);
        assert.ok(s.isEmpty(), `${side} ends at step ${step}`);
        await settle();
        if (waited) assert.equal(s.last[other].said, c.ended(why || 4));
        if (step > 0) assert.equal(s.send(c.wait(s[other], 0)).said, c.ended(1));
      }
});

/** Moves the clock while whoever is named keeps asking. Nobody else says a word. */
function pass(s, ms, ...asking) {
  for (const until = s.clock.time + ms; s.clock.time < until; ) {
    for (const [ticket, has] of asking) s.send(c.wait(ticket, has));
    s.clock.move(Math.min(20 * SECOND, until - s.clock.time));
  }
}

test("nobody joined in 8 minutes: gone, with only the clock moved", async () => {
  const s = meeting(0);
  pass(s, 8 * MINUTE - 20 * SECOND, [s.host, 0]);
  const last = s.send(c.wait(s.host, 0));
  s.clock.move(20 * SECOND - 1);
  await settle();
  assert.equal(s.rooms.rooms.size, 1);
  assert.equal(last.said, HELD);
  s.clock.move(1 + 5 * SECOND);
  await settle();
  assert.ok(s.isEmpty());
  assert.equal(last.said, c.ended(5));
});

test("a player whose time ran out between two requests hears so", async () => {
  for (const [make, said] of [[(t) => c.wait(t, 0), c.ended(5)], [(t) => c.end(t, 4), c.TAKEN]]) {
    const s = meeting(0);
    pass(s, 7 * MINUTE + 40 * SECOND, [s.host, 0]);
    s.clock.move(8 * MINUTE - 1 - (s.clock.time - s.rooms.rooms.get(s.room).made));
    s.clock.time += 1;
    assert.equal(s.rooms.rooms.size, 1);
    assert.equal(s.send(make(s.host)).said, said);
    assert.ok(s.isEmpty());
    assert.equal(s.send(c.wait(s.host, 0)).said, c.ended(5));
  }
});

test("a friend between polls hears why the timer ended the meeting", async () => {
  const between = meeting(3);
  pass(between, 10 * MINUTE - 30 * SECOND, [between.host, 2], [between.friend, 1]);
  const poll = between.send(c.wait(between.friend, 1));
  between.clock.move(10 * SECOND);
  const held = between.send(c.wait(between.host, 2));
  between.clock.move(20 * SECOND);
  await settle();
  assert.ok(between.isEmpty());
  assert.equal(poll.said, c.NOTHING_YET);
  assert.equal(held.said, c.ended(5));
  assert.equal(between.send(c.wait(between.friend, 1)).said, c.ended(5));
  assert.equal(between.send(c.join(c.newTicket(), between.room)).said, c.ended(1));
  between.clock.move(30 * SECOND);
  assert.equal(between.send(c.wait(between.friend, 1)).said, c.ended(1));
});

test("nobody can join after 8 minutes, even before the timer comes round", () => {
  const s = meeting(0);
  s.rooms.tidyLater = () => {};
  s.clock.stop([...s.clock.timers][0]);
  s.clock.time += 8 * MINUTE;
  assert.equal(s.send(c.join(c.newTicket(), s.room)).said, c.ended(1));
});

test("over after 10 minutes, whatever the step, with only the clock moved", async () => {
  const asking = {
    1: (s) => [[s.host, 0], [s.friend, 0]],
    2: (s) => [[s.host, 1], [s.friend, 0]],
    3: (s) => [[s.host, 2], [s.friend, 1]],
    4: (s) => [[s.host, 2], [s.friend, 1]],
    5: (s) => [[s.host, 2]],
  };
  for (const [step, who] of Object.entries(asking)) {
    const s = meeting(Number(step));
    pass(s, 10 * MINUTE - 20 * SECOND, ...who(s));
    const last = who(s).map(([ticket, has]) => s.send(c.wait(ticket, has)));
    s.clock.move(20 * SECOND - 1);
    assert.equal(s.rooms.rooms.size, 1, `step ${step}`);
    const waiting = last.filter(({ said }) => said === HELD);
    s.clock.move(1 + 5 * SECOND);
    await settle();
    assert.ok(s.isEmpty(), `step ${step}`);
    for (const { said } of waiting) assert.equal(said, c.ended(5));
  }
});

test("a side that says nothing for 30 seconds has left, with only the clock moved", async () => {
  const alone = server();
  alone.send(c.open(c.newTicket()));
  alone.clock.move(30 * SECOND - 1);
  assert.equal(alone.rooms.rooms.size, 1);
  alone.clock.move(1 + 5 * SECOND);
  assert.ok(alone.isEmpty());

  for (const silent of ["host", "friend"]) {
    const s = meeting(3);
    s.send(c.wait(s.host, 2));
    // Both waits end after 25 s. From then on only one of the two asks.
    s.clock.move(25 * SECOND);
    const other = silent === "host" ? s.friend : s.host;
    const has = silent === "host" ? 1 : 2;
    s.send(c.wait(other, has));
    s.clock.move(25 * SECOND);
    const last = s.send(c.wait(other, has));
    s.clock.move(5 * SECOND - 1);
    assert.equal(s.rooms.rooms.size, 1, `${silent} is silent`);
    s.clock.move(1 + 5 * SECOND);
    await settle();
    assert.ok(s.isEmpty(), `${silent} is silent`);
    assert.equal(last.said, c.ended(4));
  }
});

test("a PC that asks again within 30 seconds is still in", () => {
  const s = meeting(0);
  s.clock.move(25 * SECOND);
  s.clock.move(30 * SECOND - 1);
  assert.equal(s.send(c.wait(s.host, 0)).said, HELD);
});

test("the friend is not timed once she has replied", () => {
  const s = meeting(5);
  pass(s, 2 * MINUTE, [s.host, 2]);
  assert.equal(s.send(c.wait(s.host, 2)).said, "4f4d0187" + s.parts.reply.toString("hex"));
});

test("a message is dropped once its receiver has answered it", () => {
  // As JSON writes the bytes of a message after its first four.
  const written = (bytes) => JSON.stringify(Object.fromEntries([...bytes].map((byte, at) => [at + 4, byte])));
  const has = (s, part) => structure(s.rooms).includes(written(s.parts[part]).slice(1, -1));
  const steps = { ke1: 1, ke2: 2, proof: 3, invite: 4, reply: 5 };
  for (const [part, step] of Object.entries(steps))
    for (let now = step; now <= 5; now++)
      assert.equal(has(meeting(now), part), now === step, `${part} at step ${now}`);
});

test("one address opens 20 codes and joins 20 in 10 minutes, and not one more", () => {
  const s = server();
  const first = c.newTicket();
  for (let i = 0; i < 20; i++) {
    const ticket = i ? c.newTicket() : first;
    assert.match(s.send(c.open(ticket), "one").said, /^4f4d0181/, `code ${i + 1}`);
    s.send(c.open(ticket), "one");
    s.send(c.open(ticket), "one");
    s.send(c.end(ticket, 0));
  }
  assert.equal(s.send(c.open(c.newTicket()), "one").said, c.ended(6));
  assert.match(s.send(c.open(c.newTicket()), "another").said, /^4f4d0181/);
  for (let i = 0; i < 20; i++) assert.equal(s.send(c.join(c.newTicket(), 40000), "one").said, c.ended(1));
  assert.equal(s.send(c.join(c.newTicket(), 40000), "one").said, c.ended(6));
  assert.equal(s.send(c.join(c.newTicket(), 40000), "another").said, c.ended(1));
});

test("sending Join again is not another try", () => {
  const s = meeting(1);
  for (let i = 0; i < 100; i++) assert.equal(s.send(c.join(s.friend, s.room), "friend's").said, c.NOTHING_YET);
  assert.equal(s.rooms.counts.get("friend's").joins, 1);
});

test("a count is gone after 10 minutes, with only the clock moved", () => {
  const s = server();
  for (let i = 0; i < 21; i++) s.send(c.join(c.newTicket(), 40000), "one");
  s.clock.move(MINUTE);
  s.send(c.join(c.newTicket(), 40000), "another");
  s.clock.move(9 * MINUTE - 1);
  assert.equal(s.rooms.counts.size, 2);
  assert.equal(s.send(c.join(c.newTicket(), 40000), "one").said, c.ended(6));
  s.clock.move(1 + 5 * SECOND);
  assert.deepEqual([...s.rooms.counts.keys()], ["another"]);
  assert.equal(s.send(c.join(c.newTicket(), 40000), "one").said, c.ended(1));
  s.clock.move(10 * MINUTE + 5 * SECOND);
  assert.equal(s.rooms.counts.size, 0);
  assert.equal(s.clock.timers.size, 0, "and nothing goes on ticking");
});

test("one address has 5 codes at once, and not one more", () => {
  const s = server();
  const tickets = Array.from({ length: 5 }, () => c.newTicket());
  for (const ticket of tickets) assert.match(s.send(c.open(ticket), "one").said, /^4f4d0181/);
  assert.equal(s.send(c.open(c.newTicket()), "one").said, c.ended(6));
  s.send(c.end(tickets[2], 4));
  assert.match(s.send(c.open(c.newTicket()), "one").said, /^4f4d0181/);
});

test("there are 1,000 codes at once, and not one more", () => {
  const s = server();
  const drawn = new Set();
  let first;
  for (let i = 0; i < 1000; i++) {
    const ticket = c.newTicket();
    first ??= ticket;
    const { said } = s.send(c.open(ticket), `host ${i % 200}`);
    assert.match(said, /^4f4d0181/);
    drawn.add(said);
  }
  assert.equal(drawn.size, 1000, "each its own room");
  assert.equal(s.send(c.open(c.newTicket()), "another").said, c.ended(7));
  s.send(c.end(first, 4));
  assert.match(s.send(c.open(c.newTicket()), "another").said, /^4f4d0181/);
});

test("20,000 addresses are counted, and not one more", () => {
  const s = server();
  for (let i = 0; i < 20000; i++) assert.equal(s.send(c.join(c.newTicket(), 40000), `one ${i}`).said, c.ended(1));
  assert.equal(s.rooms.counts.size, 20000);
  assert.equal(s.send(c.join(c.newTicket(), 40000), "one more").said, c.ended(7));
  assert.equal(s.send(c.open(c.newTicket()), "one more").said, c.ended(7));
  assert.equal(s.send(c.join(c.newTicket(), 40000), "one 0").said, c.ended(1));
  assert.equal(s.rooms.counts.size, 20000);
});

test("a room that is taken is drawn again", () => {
  const draws = [5, 5, 5, 9];
  const s = server(() => draws.shift());
  assert.equal(s.send(c.open(c.newTicket())).said, "4f4d01810500");
  assert.equal(s.send(c.open(c.newTicket())).said, "4f4d01810900");
});

test("300,000 requests in any order: nothing breaks and nothing is left behind", async () => {
  // Few rooms and few tickets, so that they often meet.
  let seed = 20261222;
  const random = (below) => {
    seed = (Math.imul(seed ^ (seed >>> 15), 0x2c1b3c6d) + 0x9e3779b9) | 0;
    return ((seed ^ (seed >>> 13)) >>> 0) % below;
  };
  const s = server(() => random(64));
  const tickets = Array.from({ length: 40 }, () => c.newTicket());
  const bodies = Object.fromEntries([96, 320, 144, 448].map((n) => [n, randomBytes(n)]));
  const seen = new Set();
  /** What an honest PC would say next in one of the rooms, so that some meetings get all the way. */
  const next = () => {
    const room = [...s.rooms.rooms.values()][random(s.rooms.rooms.size)];
    const [host, friend] = [room?.host, room?.friend].map((player) => player && Buffer.from(player.ticket, "hex"));
    return [
      () => c.join(tickets[random(40)], room.number, bodies[96]),
      () => c.answer(host, bodies[320]),
      () => c.prove(friend, bodies[144]),
      () => c.invite(host, bodies[448]),
      () => c.reply(friend, bodies[448]),
      () => c.wait(host, 2),
    ][room?.step]?.();
  };
  for (let i = 0; i < 300_000; i++) {
    const t = tickets[random(40)];
    const make = [
      () => c.open(t),
      () => c.wait(t, random(4)),
      () => c.wait(t, random(3)),
      () => c.join(t, random(64), bodies[96]),
      () => c.answer(t, bodies[320]),
      () => c.prove(t, bodies[144]),
      () => c.invite(t, bodies[448]),
      () => c.reply(t, bodies[448]),
      () => c.end(t, random(6)),
    ][random(random(6) ? 8 : 9)];
    const { said } = s.send((random(3) === 0 && next()) || make(), `from ${random(10)}`);
    seen.add(said === HELD ? HELD : said.slice(0, said.startsWith("4f4d0189") ? 10 : 8));
    if (random(50) === 0) s.clock.move(random(30_000));
    const { rooms, seats } = s.rooms;
    let players = 0;
    for (const [number, room] of rooms) {
      players += room.friend ? 2 : 1;
      assert.equal(number, room.number);
      assert.equal(room.step > 0, room.friend !== undefined);
      assert.ok(s.clock.time - room.made < 10 * MINUTE + 5 * SECOND);
    }
    assert.equal(seats.size, players);
  }
  // Every kind of answer came up, apart from "full", which has its own tests.
  const every = ["held", ...[0x81, 0x82, 0x83, 0x84, 0x85, 0x86, 0x87, 0x88].map((k) => `4f4d01${k.toString(16)}`)];
  for (const one of [...every, c.ended(1), c.ended(6), c.ended(11)]) assert.ok(seen.has(one), one);
  s.clock.move(10 * MINUTE + 5 * SECOND);
  assert.ok(s.isEmpty());
  assert.equal(s.rooms.counts.size, 0);
  assert.equal(s.clock.timers.size, 0);
});
