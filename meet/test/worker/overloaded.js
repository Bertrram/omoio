// The server with an object that has too much to do, which Cloudflare says
// with a property on the error. A GET gives how often it was asked.
import worker from "../../src/index.js";

export { Meet } from "../../src/index.js";

let asked = 0;
const MEET = {
  getByName: () => ({
    async ask() {
      asked++;
      throw Object.assign(new Error("Durable Object is overloaded."), { overloaded: true });
    },
  }),
};

export default {
  fetch: (request, env) =>
    request.method === "GET" ? new Response(String(asked)) : worker.fetch(request, { ...env, MEET }),
};
