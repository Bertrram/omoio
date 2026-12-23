// The server itself, in Cloudflare's own runtime, over HTTPS on 127.0.0.1.
import assert from "node:assert/strict";
import { randomBytes } from "node:crypto";
import { after, before, describe, test } from "node:test";
import { connect } from "node:tls";
import * as c from "./client.mjs";
import { start } from "./local.mjs";

const nap = (ms) => new Promise((done) => setTimeout(done, ms));
const own = (n) => `198.51.${100 + (n >> 8)}.${n & 255}`;

/** Starts a server for the tests in one `describe`, and stops it after them. */
function running(options) {
  const on = {};
  before(async () => {
    Object.assign(on, await start(options));
    on.client = new c.Client(on);
    on.object = async () => {
      const objects = await on.server.getDurableObjectNamespace("MEET", "omoio-meet");
      return objects.get(objects.idFromName("1"));
    };
  });
  after(async () => {
    on.client.close();
    await on.server.dispose();
  });
  return on;
}

const isEmpty404 = ({ status, headers, body }, what) => {
  assert.equal(status, 404, what);
  assert.equal(body.length, 0, what);
  assert.equal(headers["content-type"], undefined, what);
};

/** Two PCs that do everything Omoio does, and what each of them got. */
async function meet(client, hostAt, friendAt) {
  const [host, friend] = [c.newTicket(), c.newTicket()];
  const [ke1, ke2, proof, invite, reply] = [96, 320, 144, 448, 448].map((n) => randomBytes(n));
  const atHost = (body) => client.ask(body, { from: hostAt });
  const atFriend = (body) => client.ask(body, { from: friendAt });
  const room = c.roomIn(Buffer.from(await atHost(c.open(host)), "hex"));
  const asked = atHost(c.wait(host, 0));
  assert.equal(await atFriend(c.join(friend, room, ke1)), c.NOTHING_YET);
  const answered = atFriend(c.wait(friend, 0));
  assert.equal(await asked, "4f4d0183" + ke1.toString("hex"));
  const proved = atHost(c.answer(host, ke2));
  assert.equal(await answered, "4f4d0184" + ke2.toString("hex"));
  const invited = atFriend(c.prove(friend, proof));
  assert.equal(await proved, "4f4d0185" + proof.toString("hex"));
  const replied = atHost(c.invite(host, invite));
  assert.equal(await invited, "4f4d0186" + invite.toString("hex"));
  assert.equal(await atFriend(c.reply(friend, reply)), c.TAKEN);
  assert.equal(await replied, "4f4d0187" + reply.toString("hex"));
  assert.equal(await atHost(c.end(host, 0)), c.TAKEN);
  assert.equal(await atHost(c.wait(host, 2)), c.ended(1));
  return room;
}

describe("the server", { concurrency: false }, () => {
  const on = running();

  test("a whole meeting", async () => {
    await meet(on.client, "192.0.2.1", "192.0.2.2");
  });

  test("150 meetings at once", async () => {
    await Promise.all(Array.from({ length: 150 }, (_, i) => meet(on.client, own(2 * i), own(2 * i + 1))));
  });

  test("40 friends at once: one gets in", async () => {
    const host = c.newTicket();
    const room = c.roomIn(Buffer.from(await on.client.ask(c.open(host), { from: "192.0.2.3" }), "hex"));
    // 40 connections that are already open, or they would come one by one.
    await Promise.all(Array.from({ length: 40 }, () => on.client.ask(c.wait(c.newTicket(), 0))));
    const said = await Promise.all(
      Array.from({ length: 40 }, (_, i) => on.client.ask(c.join(c.newTicket(), room), { from: `192.0.3.${i}` })),
    );
    assert.equal(said.filter((one) => one === c.NOTHING_YET).length, 1);
    assert.equal(said.filter((one) => one === c.ended(1)).length, 39);
    await on.client.ask(c.end(host, 4));
  });

  test("anything but the one request it takes is an empty 404", async () => {
    const good = c.open(c.newTicket());
    const { client, address } = on;
    const origin = new URL(address).origin;
    const odd = {
      GET: [Buffer.alloc(0), { method: "GET" }],
      "GET with a body": [good, { method: "GET" }],
      HEAD: [Buffer.alloc(0), { method: "HEAD" }],
      OPTIONS: [Buffer.alloc(0), { method: "OPTIONS", headers: { "Access-Control-Request-Method": "POST" } }],
      PUT: [good, { method: "PUT" }],
      PATCH: [good, { method: "PATCH" }],
      DELETE: [good, { method: "DELETE" }],
      "the root": [good, { url: `${origin}/` }],
      "another path": [good, { url: `${origin}/meets` }],
      "a path below": [good, { url: `${origin}/meet/` }],
      "another case": [good, { url: `${origin}/Meet` }],
      "a path written another way": [good, { url: `${origin}/%6deet` }],
      "two slashes": [good, { url: `${origin}//meet` }],
      "a query": [good, { url: `${address}?a=1` }],
      Origin: [good, { headers: { Origin: "https://omoio.app" } }],
      "an Origin of null": [good, { headers: { Origin: "null" } }],
      "Sec-Fetch-Site": [good, { headers: { "Sec-Fetch-Site": "none" } }],
      "another Worker": [good, { headers: { "CF-Worker": "example.com" } }],
      "no content type": [good, { headers: { "Content-Type": undefined } }],
      JSON: [good, { headers: { "Content-Type": "application/json" } }],
      "plain text": [good, { headers: { "Content-Type": "text/plain" } }],
      "more after the content type": [good, { headers: { "Content-Type": `${c.TYPE}; charset=utf-8` } }],
      "http instead of https": [good, { headers: { "X-Forwarded-Proto": "http" } }],
      "no body": [Buffer.alloc(0), {}],
      "19 bytes": [good.subarray(0, 19), {}],
      "20 bytes that aren't ours": [Buffer.alloc(20), {}],
      "one wrong first byte": [Buffer.concat([Buffer.from("PM"), good.subarray(2)]), {}],
      "an address that isn't one": [good, { from: "example" }],
      "two addresses": [good, { from: "192.0.2.4, 192.0.2.5" }],
    };
    for (const [what, [body, options]] of Object.entries(odd)) isEmpty404(await client.send(body, options), what);
    assert.match(await client.ask(good), /^4f4d0181/, "and the same request without any of it is taken");
    await client.ask(c.end(good.subarray(4, 20), 4));
  });

  test("a request without the caller's address is an empty 404", async () => {
    // Past the local stand-in for Cloudflare's front, which always adds it.
    const worker = await on.server.getWorker("omoio-meet");
    const send = (headers) =>
      worker.fetch(on.address, {
        method: "POST",
        headers: { "Content-Type": c.TYPE, ...headers },
        body: c.open(c.newTicket()),
      });
    assert.equal((await send({})).status, 404);
    assert.equal((await send({ "CF-Connecting-IP": "192.0.2.6" })).status, 200);
  });

  test("every request in the examples gives what they say", async () => {
    const ticket = c.bytesOf(c.vectors.ticket);
    for (const { name, hex } of c.vectors.requests) {
      const said = await on.client.ask(c.bytesOf(hex), { from: "192.0.2.7" });
      if (name === "Open") {
        assert.match(said, /^4f4d0181/);
        await on.client.ask(c.end(ticket, 4));
      } else assert.equal(said, name.startsWith("End") ? c.TAKEN : c.ended(1), name);
    }
    for (const { name, hex, server_says } of c.vectors.refused_requests) {
      const got = await on.client.send(c.bytesOf(hex), { from: "192.0.2.7" });
      if (server_says === "404") isEmpty404(got, name);
      else assert.equal(got.body.toString("hex"), server_says, name);
    }
  });

  test("another version is told apart before anything else is looked at", async () => {
    const ticket = c.newTicket();
    for (const kind of [1, 99]) {
      assert.equal(await on.client.ask(c.say(kind, ticket, [], 0)), c.ended(9));
      for (const version of [2, 3, 255]) assert.equal(await on.client.ask(c.say(kind, ticket, [], version)), c.ended(10));
    }
  });

  test("the limits count an address, whichever way it is written", async () => {
    const guess = (from) => on.client.ask(c.join(c.newTicket(), 40000), { from });
    for (let i = 0; i < 10; i++) {
      assert.equal(await guess("203.0.113.50"), c.ended(1));
      assert.equal(await guess("::ffff:203.0.113.50"), c.ended(1));
    }
    assert.equal(await guess("203.0.113.50"), c.ended(6));
    assert.equal(await guess("::ffff:cb00:7132"), c.ended(6));
    assert.equal(await guess("203.0.113.51"), c.ended(1));
    for (let i = 0; i < 20; i++) assert.equal(await guess(`2001:db8:7:${i}::${i + 1}`), c.ended(1));
    assert.equal(await guess("2001:db8:7:ffff::1"), c.ended(6));
    assert.equal(await guess("2001:db8:8::1"), c.ended(1));
  });

  test("the 21st try is refused when 60 come at once", async () => {
    const said = await Promise.all(
      Array.from({ length: 60 }, () => on.client.ask(c.join(c.newTicket(), 40000), { from: "203.0.113.60" })),
    );
    assert.equal(said.filter((one) => one === c.ended(1)).length, 20);
    assert.equal(said.filter((one) => one === c.ended(6)).length, 40);
    const opens = await Promise.all(
      Array.from({ length: 30 }, () => on.client.ask(c.open(c.newTicket()), { from: "203.0.113.61" })),
    );
    assert.equal(opens.filter((one) => one.startsWith("4f4d0181")).length, 5);
    assert.equal(opens.filter((one) => one === c.ended(6)).length, 25);
  });

  test("5,000 requests of random bytes: no error, and a meeting still works after", async () => {
    let answers = 0;
    const one = async (i) => {
      const body = randomBytes(1 + (randomBytes(2).readUInt16LE() % 600));
      if (i % 3) body.set([0x4f, 0x4d, i % 5 ? 1 : body[2], 1 + (i % 9)].slice(0, body.length));
      const got = await on.client.send(body, { from: own(i % 400) });
      if (got.status === 200) {
        answers++;
        assert.match(got.body.toString("hex"), /^4f4d01(89..|88|81....)$/);
      } else isEmpty404(got, "random bytes");
    };
    for (let i = 0; i < 5000; i += 100) await Promise.all(Array.from({ length: 100 }, (_, j) => one(i + j)));
    assert.ok(answers > 1000);
    await meet(on.client, "192.0.2.10", "192.0.2.11");
  });

  // Straight onto the socket, since an HTTP library won't tell lies.
  const raw = (head, ...parts) => rawTo("/meet", head, ...parts);
  const rawTo = (path, head, ...parts) =>
    new Promise((done) => {
      const socket = connect({ port: on.port, host: "127.0.0.1", ca: on.authority, servername: "localhost" });
      let got = "";
      const from = performance.now();
      const finish = () => done({ status: Number(got.split(" ")[1]), text: got, took: performance.now() - from });
      socket.on("data", (data) => (got += data.toString("latin1"))).on("close", finish);
      socket.on("error", () => {});
      socket.on("secureConnect", async () => {
        socket.write(
          `POST ${path} HTTP/1.1\r\nHost: localhost\r\nContent-Type: ${c.TYPE}\r\nCF-Connecting-IP: 192.0.2.20\r\n` +
            `Connection: close\r\n${head}\r\n\r\n`,
        );
        for (const part of parts) {
          if (!socket.writable) break;
          socket.write(part);
          await nap(20);
        }
      });
    });
  const chunk = (bytes) => Buffer.concat([Buffer.from(`${bytes.length.toString(16)}\r\n`), bytes, Buffer.from("\r\n")]);
  const LAST_CHUNK = Buffer.from("0\r\n\r\n");
  const CHUNKED = "Transfer-Encoding: chunked";

  test("a path that isn't exactly /meet is refused, even with an empty query", async () => {
    const body = c.wait(c.newTicket(), 0);
    assert.equal((await rawTo("/meet", "Content-Length: 21", body)).status, 200);
    for (const path of ["/meet?", "/meet?a", "/meet;a", "/meet%20", "/meet%00", "/meet\\", "/meet.", "/", "*"])
      assert.notEqual((await rawTo(path, "Content-Length: 21", body)).status, 200, path);
  });

  test("469 bytes are refused with a true, a false and no Content-Length", async () => {
    const long = Buffer.concat([c.reply(c.newTicket()), Buffer.from([0])]);
    assert.equal(long.length, 469);
    const fits = long.subarray(0, 468);
    assert.equal((await raw("Content-Length: 468", fits)).status, 200);
    assert.equal((await raw(CHUNKED, chunk(fits), LAST_CHUNK)).status, 200);
    assert.equal((await raw(CHUNKED, chunk(fits.subarray(0, 200)), chunk(fits.subarray(200)), LAST_CHUNK)).status, 200);

    assert.equal((await raw("Content-Length: 469", long)).status, 404);
    assert.equal((await raw(CHUNKED, chunk(long), LAST_CHUNK)).status, 404);
    assert.equal((await raw(CHUNKED, chunk(fits), chunk(Buffer.from([0])), LAST_CHUNK)).status, 404);
    // Said to be 468, so that is where the runtime ends it, and the byte after isn't part of it.
    const lied = await raw("Content-Length: 468", long);
    assert.equal(lied.status, 200);
    assert.ok(lied.text.endsWith("OM\x01\x89\x01"));
  });

  test("a body said to be too long is refused before it comes", async () => {
    const got = await raw("Content-Length: 1000000000");
    assert.equal(got.status, 404);
    assert.ok(got.took < 2000, `${got.took} ms`);
  });

  test("a body that never ends is refused at 469 bytes", async () => {
    const got = await raw(CHUNKED, ...Array(20).fill(chunk(Buffer.alloc(400, "OM"))));
    assert.equal(got.status, 404);
    assert.ok(got.took < 2000, `${got.took} ms`);
  });

  test("a body of 5 MB is refused", async () => {
    isEmpty404(await on.client.send(Buffer.alloc(5_000_000, "OM")).catch(() => ({ status: 404, headers: {}, body: "" })));
  });

  test("a body that stops coming is refused after 10 seconds", async () => {
    // What came is a whole Open, which must not be taken for one.
    const got = await raw(CHUNKED, chunk(c.open(c.newTicket())));
    assert.equal(got.status, 404);
    assert.ok(got.took > 9000 && got.took < 13000, `${got.took} ms`);
  });

  test("a wait is held for 25 seconds", async () => {
    const host = c.newTicket();
    await on.client.ask(c.open(host), { from: "192.0.2.30" });
    const from = performance.now();
    assert.equal(await on.client.ask(c.wait(host, 0), { from: "192.0.2.30" }), c.NOTHING_YET);
    const took = performance.now() - from;
    assert.ok(took > 24_500 && took < 27_000, `${took} ms`);
    await on.client.ask(c.end(host, 4));
  });
});

describe("the server with a clock 40 times too fast", { concurrency: false }, () => {
  const on = running({ main: "test/worker/fast.js" });
  const look = async () => (await on.object()).look();

  test("an address is held only scrambled, and is gone after 10 minutes", async () => {
    const [mine, theirs] = ["203.0.113.77", "2001:db8:abcd:1::77"];
    const [host, friend] = [c.newTicket(), c.newTicket()];
    const room = c.roomIn(Buffer.from(await on.client.ask(c.open(host), { from: mine }), "hex"));
    await on.client.ask(c.join(friend, room), { from: theirs });
    const held = await look();
    assert.deepEqual([held.rooms, held.seats, held.counts], [1, 2, 2]);
    // It does see everything: the friend's ticket is there to be found.
    assert.ok(held.all.includes(friend.toString("hex")));
    for (const trace of [mine, "cb00714d", "203,0,113", "=203;1=0;2=113", theirs, "2001:db8", "20010db8abcd", "32,1,13,184", "=32;1=1;2=13"])
      assert.ok(!held.all.includes(trace), trace);
    await on.client.ask(c.end(host, 0));
    assert.deepEqual(await look().then(({ rooms, seats, counts }) => [rooms, seats, counts]), [0, 0, 2]);
    await nap(600_000 / 40 + 5_000 / 40 + 500);
    const left = await look();
    assert.deepEqual([left.rooms, left.seats, left.counts], [0, 0, 0]);
  });

  test("a code nobody asks about again is deleted by the timer alone", async () => {
    await on.client.ask(c.open(c.newTicket()), { from: "192.0.2.40" });
    assert.equal((await look()).rooms, 1);
    await nap((30_000 + 5_000) / 40 + 300);
    assert.equal((await look()).rooms, 0);
  });

  test("a host who keeps waiting is told when 8 minutes are over", async () => {
    const host = c.newTicket();
    await on.client.ask(c.open(host), { from: "192.0.2.41" });
    const from = performance.now();
    // So that no wait ends just as the 8 minutes do. Between two waits the
    // host would only hear that there is no such code. Omoio's own clock has
    // told the player by then.
    await nap(300);
    let said;
    do said = await on.client.ask(c.wait(host, 0), { from: "192.0.2.41" });
    while (said === c.NOTHING_YET);
    assert.equal(said, c.ended(5));
    const minutes = ((performance.now() - from) * 40) / 60_000;
    assert.ok(minutes > 7.9 && minutes < 8.5, `${minutes} minutes`);
  });

  test("a PC that goes away in the middle of a wait is noticed", async () => {
    const [host, friend] = [c.newTicket(), c.newTicket()];
    const room = c.roomIn(Buffer.from(await on.client.ask(c.open(host), { from: "192.0.2.42" }), "hex"));
    await on.client.ask(c.join(friend, room), { from: "192.0.2.43" });
    const gone = new AbortController();
    const waiting = on.client.ask(c.wait(friend, 0), { from: "192.0.2.43", signal: gone.signal });
    setTimeout(() => gone.abort(), 100);
    await assert.rejects(waiting);
    let said;
    do said = await on.client.ask(c.answer(host), { from: "192.0.2.42" });
    while (said === c.NOTHING_YET);
    assert.equal(said, c.ended(4));
    assert.equal((await look()).seats, 0);
  });

  test("nothing was ever stored", async () => {
    const { keys, tables } = await (await on.object()).stored();
    assert.equal(keys, 0);
    assert.deepEqual(tables.filter(({ name }) => !name.startsWith("_cf_")), []);
  });
});

describe("with every code in use", () => {
  const on = running();
  test("1,000 hosts wait at once, the next is told it is full, and one of them can still meet", async () => {
    const hosts = Array.from({ length: 1000 }, (_, i) => ({ ticket: c.newTicket(), from: own(i % 200) }));
    // Windows turns some away when a thousand connect in one go, so they
    // connect 100 at a time and stay.
    for (let i = 100; i <= 1000; i += 100)
      await Promise.all(Array.from({ length: i }, () => on.client.ask(c.wait(c.newTicket(), 0))));
    await Promise.all(
      hosts.map(async (host) => {
        host.room = c.roomIn(Buffer.from(await on.client.ask(c.open(host.ticket), host), "hex"));
      }),
    );
    assert.equal(new Set(hosts.map(({ room }) => room)).size, 1000);
    const waiting = hosts.map((host) => on.client.ask(c.wait(host.ticket, 0), host));
    assert.equal(await on.client.ask(c.open(c.newTicket()), { from: "192.0.2.50" }), c.ended(7));

    const from = performance.now();
    const ke1 = randomBytes(96);
    assert.equal(await on.client.ask(c.join(c.newTicket(), hosts[500].room, ke1), { from: "192.0.2.50" }), c.NOTHING_YET);
    assert.equal(await waiting[500], "4f4d0183" + ke1.toString("hex"));
    assert.ok(performance.now() - from < 2000);

    await Promise.all(hosts.map((host) => on.client.ask(c.end(host.ticket, 4), host)));
    await Promise.all(waiting);
    await meet(on.client, "192.0.2.51", "192.0.2.52");
  });
});

describe("switched off", () => {
  for (const value of ["off", "", "ON", "on ", "true"])
    describe(`by "${value}"`, () => {
      const on = running({ vars: { SHORT_CODES: value } });
      test("every request of ours says so", async () => {
        for (const body of [c.open(c.newTicket()), c.wait(c.newTicket(), 0), c.say(1, c.newTicket(), [], 2)])
          assert.equal(await on.client.ask(body), c.ended(8));
        isEmpty404(await on.client.send(Buffer.alloc(0), { method: "GET" }));
        isEmpty404(await on.client.send(Buffer.alloc(20)));
      });
    });
});

describe("over plain HTTP", () => {
  const on = running({ https: false });
  test("nothing is answered", async () => {
    assert.ok(on.address.startsWith("http:"));
    isEmpty404(await on.client.send(c.open(c.newTicket())));
  });
});

describe("with an object that is reset, as Cloudflare does when the code is deployed", () => {
  const on = running({ main: "test/worker/reset.js" });
  test("a wait held at that moment hears that the code is gone, and a new one works", async () => {
    const host = c.newTicket();
    await on.client.ask(c.open(host), { from: "192.0.2.60" });
    const held = on.client.ask(c.wait(host, 0), { from: "192.0.2.60" });
    await nap(300);
    const { body } = await on.client.send(Buffer.alloc(0), { method: "GET" });
    assert.match(body.toString(), /reset/);
    assert.equal(await held, c.ended(1));
    await meet(on.client, "192.0.2.60", "192.0.2.61");
  });
});

describe("with an object that has too much to do", () => {
  const on = running({ main: "test/worker/overloaded.js" });
  test("it is asked once and not again, and the answer is an empty 503", async () => {
    const { status, body } = await on.client.send(c.open(c.newTicket()));
    assert.deepEqual([status, body.length], [503, 0]);
    const asked = await on.client.send(Buffer.alloc(0), { method: "GET" });
    assert.equal(asked.body.toString(), "1");
  });
});

describe("with an object that can't be asked", () => {
  const on = running({ main: "test/worker/failing.js" });
  test("an empty 503", async () => {
    const { status, body } = await on.client.send(c.open(c.newTicket()));
    assert.equal(status, 503);
    assert.equal(body.length, 0);
  });
});
