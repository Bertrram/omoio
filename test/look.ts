import { answer, send } from "./backend";
import "../src/styles/tokens.css";
import "../src/styles/elements.css";
import "../src/styles/app.css";
import "../src/styles/bigpicture.css";
import "../src/styles/collection.css";
import names from "./hats.json";
// The servers have Windows' animations off, which fades every colour, and a page drawn in made-up time stops halfway.
document.head.append(Object.assign(document.createElement("style"), { textContent: "*{transition:none!important}" }));
const q = new URLSearchParams(location.search);
const all = (names as [number, string][]).filter(([id]) => id < 254);
const zero = { critical: 0, armor: 0, speed: 0, elemental: 0 };
const made = (id: number) => ({ critical: id % 3 === 0 ? 5 + (id % 4) * 5 : 0, armor: id % 2 === 0 ? 5 + (id % 5) * 5 : 0, speed: id % 5 === 0 ? 4 : 0, elemental: id % 7 === 0 ? 15 : 0 });
const colours = ["#c23b2e", "#2f2f33", "#d9a531", "#3a62b8", "#e9e4d8", "#5b8c3a", "#7a4fb0", "#6b4a2d", "#17171b", "#4aa3a8"];
const uri = (inside: string, size: number) => `data:image/svg+xml,${encodeURIComponent(`<svg xmlns="http://www.w3.org/2000/svg" width="${size}" height="${size}" viewBox="0 0 256 256">${inside}</svg>`)}`;
// Plain blocks that say what they stand for, one in four as dark as a black hat.
const drawn = (id: number) => uri(`<rect x="28" y="48" width="200" height="160" rx="10" fill="${id % 4 ? "#6b7079" : "#17171b"}"/><text x="128" y="138" text-anchor="middle" font-family="Segoe UI" font-size="30" fill="${id % 4 ? "#d5d8de" : "#565b66"}">picture</text>`, 256);
const face = (i: number) => uri(`<circle cx="128" cy="132" r="96" fill="${colours[(i * 2 + 3) % 10]}"/><circle cx="96" cy="118" r="16" fill="#fff"/><circle cx="160" cy="118" r="16" fill="#fff"/><path d="M84 168q44 36 88 0" stroke="#fff" stroke-width="12" fill="none"/>`, 256);
const nameOf = (id: number) => all.find(([n]) => n === id)?.[1] ?? null;
const figs = ["Spyro:16:magic:12", "Eruptor:10:fire:12", "Tree Rex:103:life:92", "Gill Grunt:14:water:0", "Trigger Happy:20:tech:35", "Bash:4:earth:0", "Drobot:22:tech:12", "Hex:28:undead:12"].map((x) => x.split(":"));
const used = figs.map(([name, id, element, hat], i) => ({ name, id: +id, variant: 0, element, kind: "character", class: null, half: null, picture: face(i), symbol: null, seconds: 6000 - i * 700, level: 9 - i, experience: 9000 - i, gold: 100, path: "left", upgrades: { basic: [true, true, false, false], path: [true, false, false], soul_gem: false, other_path: [], wow_pow: false }, nickname: i === 1 ? "Lava Boy" : null, hat: nameOf(+hat), hat_id: +hat || null, hat_picture: +hat && !q.has("unread") ? drawn(+hat) : null, hat_does: +hat ? { bonuses: made(+hat), from: i ? "trapteam" : null } : null, hero_points: 40, last_used: [2026, 12, 20] }));
const unread = q.has("unread");
const games = q.has("two") ? ["trapteam"] : ["giants", "swapforce", "trapteam"];
answer("skylanders_collection", () => ({ games, used: [], pictures: {}, figures: used.map(({ name, id, element, picture }) => ({ id, variant: 0, name, kind: "character", element, class: null, half: null, games: ["spyro", "giants", "trapteam"], nintendo_only: false, picture, saved: [{ name, at: 1 }] })) }));
answer("used_skylanders", () => used);
answer("villains", () => []);
answer("language", () => q.get("in") ?? "en");
const giants = (id: number) => id < 97;
const lacking = q.has("nopic") ? 12 : -1;
const state = q.get("state");
const TT = { title_id: "BLES02055", title: "Skylanders Trap Team", console: "ps3", available: state !== "away" };
const IMAG = { title_id: "WUD1", title: "Skylanders Imaginators", console: "wiiu", available: true };
const from = !state || state === "nogame" || state === "locked" ? [] : state === "both" ? [IMAG, TT] : state.startsWith("copy") || state === "full" ? [IMAG] : [TT];
answer("skylander_hats", () => ({
  hats: unread ? [] : all.map(([id, name]) => ({ id, name, picture: id === lacking ? null : drawn(id), games: giants(id) ? ["trapteam", "giants"] : ["trapteam"], read: [{ game: "trapteam", bonuses: made(id) }, ...(id === 92 || id === 12 ? [{ game: "giants", bonuses: { ...zero, critical: 15, armor: 15 } }] : [])] })),
  names: Object.fromEntries(names as [number, string][]),
  read_from: from,
  locked: state === "locked" ? "Skylanders Trap Team" : null,
}));
answer("may_read_by_itself", () => state !== "waiting");
answer("stop_figure_pictures", () => null);
answer("get_figure_pictures", ({ titleId }) => {
  if (state === "both") { if (titleId === "WUD1") return { copy: { need: 20 * 2 ** 30, free: 61 * 2 ** 30 } }; throw "Couldn't read the pictures out of the game."; }
  if (state === "copy") return { copy: { need: 20 * 2 ** 30, free: 61 * 2 ** 30 } };
  if (state === "full") return { copy: { need: 20 * 2 ** 30, free: 9 * 2 ** 30 } };
  if (state === "failed") throw "Couldn't read the pictures out of the game.";
  return new Promise(() => {});
});
if (state === "stopped") localStorage.setItem("pictures-stopped-BLES02055", "yes");
const has = all.map(([id]) => id).filter((id) => (id * 7) % 11 < 6);
const split = (some: number[]) => ({ has: some.filter((id) => has.includes(id)), lacks: some.filter((id) => !has.includes(id) && ![12, 92, 35, 94, 95, 96].includes(id)) });
answer("collected_hats", () => q.has("unknown") ? games.map((game) => ({ game, collected: null, whole: true })).reverse() : [
  { game: "trapteam", collected: split(all.map(([id]) => id)), whole: true },
  ...(q.has("two") ? [] : [{ game: "swapforce", collected: null, whole: false }, { game: "giants", collected: null, whole: true }]),
]);
const { store } = await import("../src/state");
const { skylandersPlace } = await import("../src/views/skylanders");
document.getElementById("app")!.append(skylandersPlace);
store.setGames(from as any);
store.setView("skylanders");
await new Promise((r) => setTimeout(r, 300));
if (state === "reading") send("figure-pictures", { title_id: "BLES02055", step: "read", done: 4, of: 10 });
if (state === "copying") send("figure-pictures", { title_id: "WUD1", step: "copy", done: 4, of: 10 });
[...document.querySelectorAll<HTMLButtonElement>(".rail-item")][1].click();
const tile = (id: string) => document.querySelector<HTMLButtonElement>(`.fig[data-key="hat-${id}"]`)!;
if (q.has("missing")) document.querySelectorAll<HTMLButtonElement>(".seg button")[2].click();
if (q.has("have")) document.querySelectorAll<HTMLButtonElement>(".seg button")[1].click();
if (q.has("sort")) { const m = document.querySelector<HTMLSelectElement>(".stage-h select")!; m.value = q.get("sort")!; m.dispatchEvent(new Event("change")); }
if (q.has("open")) tile(q.get("open")!).click();
if (q.has("who")) { document.querySelector<HTMLButtonElement>(".hat-who")!.click(); document.querySelector(".fig-drawer")!.scrollTop = 330; }
if (q.has("focus")) { const at = document.querySelectorAll<HTMLElement>(".hats .fig")[8]; at.dispatchEvent(new KeyboardEvent("keydown", { key: "x" })); at.focus({ focusVisible: true } as FocusOptions); }
if (q.has("down")) document.querySelector(".stage")!.scrollTop = 7000;

if (q.has("bp")) {
  const { skylandersScreen } = await import("../src/bigpicture/skylanders");
  const app = document.getElementById("app")!;
  const host = document.createElement("div");
  host.className = "bp";
  host.style.cssText = "position:fixed;inset:0;display:flex;flex-direction:column";
  app.replaceChildren(host);
  const draw = (screen: any) => host.replaceChildren(screen.draw());
  const kit: any = { open: draw, redraw: draw, ask() {}, say() {}, resize() {} };
  draw(skylandersScreen(kit, () => ""));
  await new Promise((r) => setTimeout(r, 300));
  host.querySelector<HTMLElement>(".bp-fig-hero")!.click();
}

if (q.has("late")) { await new Promise((r) => setTimeout(r, 1500)); (document.activeElement as HTMLElement)?.blur?.(); document.querySelector<HTMLElement>(".stage")!.scrollTop += 3; }

