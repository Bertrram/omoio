// The server with an object that a GET resets, as Cloudflare does when new code
// is deployed. What the object held is gone, and so is every held request.
import worker, { Meet as Real } from "../../src/index.js";

export default {
  async fetch(request, env) {
    if (request.method !== "GET") return worker.fetch(request, env);
    return new Response(await env.MEET.getByName("1").reset().catch(String));
  },
};

export class Meet extends Real {
  async reset() {
    this.ctx.abort("Durable Object reset because its code was updated.");
  }
}
