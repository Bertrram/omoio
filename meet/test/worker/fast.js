// The server as it is, with a clock that runs 40 times too fast, or as many
// as FASTER says, and a way to look at what it holds.
import worker, { Meet as Real } from "../../src/index.js";

export default worker;

export class Meet extends Real {
  constructor(ctx, env) {
    super(ctx, env);
    const faster = Number(env.FASTER ?? 40);
    const { now, after, stop } = this.rooms.clock;
    this.rooms.clock = { now: () => now() * faster, after: (ms, run) => after(ms / faster, run), stop };
  }

  look() {
    const { rooms, seats, counts } = this.rooms;
    return { rooms: rooms.size, seats: seats.size, counts: counts.size, all: spelledOut(this.rooms) };
  }

  stored() {
    return { keys: [...this.ctx.storage.kv.list()].length, tables: this.ctx.storage.sql.exec("SELECT name FROM sqlite_master").toArray() };
  }
}

function spelledOut(value, seen = new Set()) {
  if (value === null || typeof value !== "object") return String(value);
  if (seen.has(value)) return "";
  seen.add(value);
  if (value instanceof Uint8Array) return Array.from(value, (b) => b.toString(16).padStart(2, "0")).join("");
  const entries = value instanceof Map ? [...value] : Object.entries(value);
  return entries.map(([key, inner]) => `${spelledOut(key, seen)}=${spelledOut(inner, seen)}`).join(";");
}
