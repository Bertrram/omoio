// The server with an object that can't be asked.
import worker, { Meet as Real } from "../../src/index.js";

export default worker;

export class Meet extends Real {
  async ask() {
    throw new Error("broken on purpose");
  }
}
