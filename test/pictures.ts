import { answer } from "./backend";

const DOT = "data:image/gif;base64,R0lGODlhAQABAAAAACH5BAEKAAEALAAAAAABAAEAAAICTAEAOw==";
const figure = (name: string, id: number) => ({ name, path: `C:/${name}.sky`, id, variant: 0, kind: "character", element: "fire", brought: false });

answer("portal_menu_family", () => "keyboard");
answer("pads_held", () => []);
answer("portal_menu_note", () => null);
answer("portal_game", () => "giants");
answer("playing_game", () => ({ console: "ps3" }));
answer("portal_made_figures", () => ({ check: "none", pack: "" }));
answer("portal_figures", () => ["", ""]);
answer("figures", () => [figure("Eruptor", 10), figure("Flameslinger", 9)]);
answer("figure_characters", () => []);
answer("figure_pictures", () => ({ folder: "/nowhere", names: ["10-0000"], elsewhere: { "9-0000": DOT }, to_get: false }));

const art = (name: string) =>
  [...document.querySelectorAll(".portal-item")].find((tile) => tile.textContent!.includes(name))?.querySelector(".portal-art");
let tried = false;
new MutationObserver(() => (tried ||= !!art("Eruptor")?.querySelector("img"))).observe(document.body, { childList: true, subtree: true });

await import("../src/portal");
const end = Date.now() + 5000;
while (!(tried && art("Eruptor")?.querySelector("svg") && !art("Eruptor")?.querySelector("img"))) {
  if (Date.now() > end) throw new Error(`Never came: the drawing. The tile has ${art("Eruptor")?.innerHTML}`);
  await new Promise((resolve) => setTimeout(resolve, 10));
}
if (!art("Flameslinger")?.querySelector("img")) throw new Error("A picture that loads went too");
