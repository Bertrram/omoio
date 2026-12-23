// The server as it is, for the tests in Omoio, which play both PCs. FASTER is
// how many times too fast its clock runs. OMOIO is the version every request
// is made to say, for an older or a newer Omoio than there is. A GET gives
// what it has cost so far.
import { Meet as Watched } from "./fast.js";
import worker from "../../src/index.js";

let requests = 0;

export default {
  async fetch(request, env) {
    if (request.method === "GET")
      return Response.json({ requests, ...(await env.MEET.getByName("1").cost()) });
    requests++;
    if (env.OMOIO === undefined) return worker.fetch(request, env);
    const bytes = new Uint8Array(await request.arrayBuffer());
    bytes[2] = Number(env.OMOIO);
    return worker.fetch(new Request(request, { body: bytes }), env);
  },
};

export class Meet extends Watched {
  asks = 0;
  stores = 0;
  first = undefined;
  last = undefined;

  constructor(ctx, env) {
    super(ctx, env);
    const storage = ctx.storage;
    Object.defineProperty(ctx, "storage", { get: () => (this.stores++, storage) });
    // The timer that tidies keeps the object awake for as long as it is set.
    const { after } = this.rooms.clock;
    this.rooms.clock.after = (ms, run) =>
      after(ms, () => {
        run();
        this.last = this.rooms.clock.now();
      });
  }

  async ask(said, address) {
    this.asks++;
    this.first ??= this.rooms.clock.now();
    return super.ask(said, address);
  }

  cost() {
    const { asks, stores, rooms, first, last } = this;
    // Seconds on its own clock, from the first request to when nothing is
    // left that keeps it awake.
    const awake = rooms.tidying ? undefined : (last - first) / 1000;
    return { asks, stores, awake, codes: rooms.rooms.size, addresses: rooms.counts.size };
  }
}
