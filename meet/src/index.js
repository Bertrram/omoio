// The server behind short codes. It brings two PCs together and passes five
// messages between them that it can't read. It keeps nothing but what rooms.js
// holds in memory, writes nothing down and calls nobody.

import { DurableObject } from "cloudflare:workers";
import { Rooms } from "./rooms.js";
import * as wire from "./wire.js";

const TYPE = "application/x-omoio-meet";
const TO_SEND = 10_000;

const refused = (status = 404) => new Response(null, { status, headers: { "Cache-Control": "no-store" } });
const answered = (bytes) => new Response(bytes, { headers: { "Content-Type": TYPE, "Cache-Control": "no-store" } });

export default {
  async fetch(request, env) {
    const url = new URL(request.url);
    const headers = request.headers;
    if (
      url.protocol !== "https:" ||
      request.method !== "POST" ||
      // The whole address, so that even an empty query is one too many.
      url.href !== `${url.origin}/meet` ||
      headers.has("Origin") ||
      headers.has("Sec-Fetch-Site") ||
      // Another Cloudflare Worker, which may be able to choose the address it
      // seems to call from, and so get round the limits.
      headers.has("CF-Worker") ||
      headers.get("Content-Type") !== TYPE ||
      Number(headers.get("Content-Length")) > wire.LONGEST
    )
      return refused();

    const bytes = await bodyOf(request);
    if (!bytes || !wire.isOurs(bytes)) return refused();
    if (env.SHORT_CODES !== "on") return answered(wire.ended(wire.SWITCHED_OFF));
    const version = wire.versionOf(bytes);
    if (version < wire.VERSION) return answered(wire.ended(wire.TOO_OLD));
    if (version > wire.VERSION) return answered(wire.ended(wire.OTHER_VERSION));
    const said = wire.read(bytes);
    if (!said) return answered(wire.ended(wire.NOT_UNDERSTOOD));

    const address = wire.countedAs(headers.get("CF-Connecting-IP") ?? "");
    if (!address) return refused();
    // Only these two are counted, so the rest go on without the address.
    const counted = said.kind === wire.OPEN || said.kind === wire.JOIN;
    const ask = async () => env.MEET.getByName("1").ask(said, counted ? address : undefined);
    try {
      // Cloudflare starts the object again now and then, and that ends what it
      // was asked. Asking twice is safe: a new object says that it has no such
      // code, and the host gets another. One with too much to do is left alone.
      return answered(await ask().catch((error) => (error?.overloaded ? Promise.reject(error) : ask())));
    } catch {
      return refused(503);
    }
  },
};

/**
 * The body, or undefined when there is none, it is too long, or it takes too
 * long. It stops at the first byte too many, whatever the length was said to be.
 */
async function bodyOf(request) {
  if (!request.body) return undefined;
  const reader = request.body.getReader();
  let late = false;
  const timer = setTimeout(() => {
    late = true;
    reader.cancel().catch(() => {});
  }, TO_SEND);
  const bytes = new Uint8Array(wire.LONGEST);
  let length = 0;
  try {
    for (;;) {
      const { done, value } = await reader.read();
      if (late) return undefined;
      if (done) return bytes.subarray(0, length);
      if (length + value.length > wire.LONGEST) {
        reader.cancel().catch(() => {});
        return undefined;
      }
      bytes.set(value, length);
      length += value.length;
    }
  } catch {
    return undefined;
  } finally {
    clearTimeout(timer);
  }
}

const clock = {
  now: () => Date.now(),
  after: (ms, run) => setTimeout(run, ms),
  stop: (timer) => clearTimeout(timer),
};
const draw = () => crypto.getRandomValues(new Uint16Array(1))[0] & 0x7fff;

export class Meet extends DurableObject {
  rooms = new Rooms(clock, draw);
  // Made anew each time the object starts and never leaves it, so what an
  // address is scrambled into means nothing anywhere else.
  key = crypto.subtle.generateKey({ name: "HMAC", hash: "SHA-256" }, false, ["sign"]);

  async ask(said, address) {
    const from = address && (await this.scrambled(address));
    return this.rooms.ask(said, from);
  }

  async scrambled(address) {
    const mac = await crypto.subtle.sign("HMAC", await this.key, address);
    return wire.hex(new Uint8Array(mac, 0, 8));
  }
}
