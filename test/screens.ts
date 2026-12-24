import { answer, begin, called, send } from "./backend";
import "../src/styles/tokens.css";
import "../src/styles/elements.css";
import "../src/styles/app.css";
import "../src/styles/bigpicture.css";

const tests: { name: string; run: () => Promise<void> }[] = [];

function test(name: string, run: () => Promise<void>): void {
  tests.push({ name, run });
}

function check(right: boolean, what: string): void {
  if (!right) throw new Error(what);
}

/// Waits for something a page does by itself.
async function until(there: () => unknown, what: string, ms = 3000): Promise<void> {
  const end = Date.now() + ms;
  while (!there()) {
    if (Date.now() > end) throw new Error(`Never came: ${what}`);
    await new Promise((resolve) => setTimeout(resolve, 10));
  }
}

function buttonSaying(text: string, within: ParentNode = document): HTMLButtonElement {
  const found = [...within.querySelectorAll("button")].find((each) => each.textContent!.trim() === text);
  if (!found) throw new Error(`No button says "${text}"`);
  return found;
}

/// A page as the window shows it.
function onScreen(content: HTMLElement): HTMLElement {
  document.getElementById("app")!.replaceChildren(content);
  return content;
}

const results: { name: string; failed?: string }[] = [];
for (const { name, run } of tests) {
  begin();
  try {
    await run();
    results.push({ name });
  } catch (err) {
    results.push({ name, failed: err instanceof Error ? (err.stack ?? err.message) : String(err) });
  }
  document.querySelectorAll(".scrim").forEach((left) => left.remove());
}
await fetch("/results", { method: "POST", body: JSON.stringify(results) });
