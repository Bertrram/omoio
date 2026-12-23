// What the tests say to the server, and how they say it.
import { randomBytes } from "node:crypto";
import { request as overTls, Agent } from "node:https";
import { request as inTheOpen } from "node:http";
import { readFileSync } from "node:fs";

export const TYPE = "application/x-omoio-meet";
export const vectors = JSON.parse(readFileSync(new URL("../vectors.json", import.meta.url), "utf8"));
export const bytesOf = (hex) => new Uint8Array(Buffer.from(hex, "hex"));
export const hexOf = (bytes) => Buffer.from(bytes).toString("hex");
export const ended = (why) => `4f4d0189${why.toString(16).padStart(2, "0")}`;
export const NOTHING_YET = "4f4d0182";
export const TAKEN = "4f4d0188";
export const newTicket = () => randomBytes(16);
const u16 = (n) => Buffer.from([n & 255, n >> 8]);

/** One request's bytes, put together from the specification and not from src/. */
export function say(kind, ticket, body = [], version = 1) {
  return Buffer.concat([Buffer.from([0x4f, 0x4d, version, kind]), ticket, Buffer.from(body)]);
}
export const open = (ticket) => say(1, ticket);
export const wait = (ticket, has) => say(2, ticket, [has]);
export const join = (ticket, room, ke1 = randomBytes(96)) => say(3, ticket, Buffer.concat([u16(room), ke1]));
export const answer = (ticket, ke2 = randomBytes(320)) => say(4, ticket, ke2);
export const prove = (ticket, proof = randomBytes(144)) => say(5, ticket, proof);
export const invite = (ticket, locked = randomBytes(448)) => say(6, ticket, locked);
export const reply = (ticket, locked = randomBytes(448)) => say(7, ticket, locked);
export const end = (ticket, why) => say(8, ticket, [why]);
export const roomIn = (body) => Buffer.from(body).readUInt16LE(4);

export class Client {
  agent = new Agent({ keepAlive: true, maxSockets: 1200, maxFreeSockets: 1200 });

  constructor({ address, authority }) {
    this.address = address;
    this.authority = authority;
  }

  /** Sends `body` as the PC at `from`, and gives back the status, headers and bytes. */
  send(body, { from = "198.51.100.1", method = "POST", url = this.address, headers = {}, signal } = {}) {
    const secure = url.startsWith("https:");
    return new Promise((done, failed) => {
      const all = { "Content-Type": TYPE, "Content-Length": body.length, "CF-Connecting-IP": from, ...headers };
      for (const name of Object.keys(all)) if (all[name] === undefined) delete all[name];
      const options = { method, headers: all, signal, ...(secure && { agent: this.agent, ca: this.authority }) };
      const sent = (secure ? overTls : inTheOpen)(url, options, (response) => {
        const parts = [];
        response.on("data", (part) => parts.push(part)).on("error", failed);
        response.on("end", () =>
          done({ status: response.statusCode, headers: response.headers, body: Buffer.concat(parts) }),
        );
      });
      sent.on("error", failed).end(body);
    });
  }

  /** The bytes of an answer as hexadecimal, which has to be a 200. */
  async ask(body, options) {
    const { status, headers, body: said } = await this.send(body, options);
    if (status !== 200 || headers["content-type"] !== TYPE || headers["cache-control"] !== "no-store")
      throw new Error(`not an answer of ours: ${status} ${JSON.stringify(headers)}`);
    return said.toString("hex");
  }

  close() {
    this.agent.destroy();
  }
}
