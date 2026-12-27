import { answer } from "./backend";
import "../src/styles/tokens.css";
import "../src/styles/elements.css";
import "../src/styles/visit.css";
import { figureMenu } from "../src/coop/toyFigures";
import { node } from "../src/menu/dom";
document.documentElement.dataset.ok = "1"; answer("language", () => "en");
const what = new URLSearchParams(location.search).get("w")!;
const N: Record<string, string[]> = { air: ["Jet-Vac","Lightning Rod","Pop Thorn","Sonic Boom","Warnado","Whirlwind","Blades","Fling Kong"], earth: ["Bash","Bouncer","Crusher","Dino-Rang","Fist Bump","Flashwing","Prism Break","Rocky Roll","Scorp","Slobber Tooth","Terrafin","Wallop"], fire: ["Eruptor","Flameslinger","Hot Dog","Hot Head","Ignitor","Ka-Boom","Smolderdash","Sunburn","Trail Blazer"], water: ["Chill","Gill Grunt"], life: ["Camo","Stealth Elf"], undead: ["Chop Chop","Cynder"], magic: ["Spyro","Wrecking Ball"], tech: ["Boomer","Drobot"], light: ["Knight Light"], dark: ["Blackout"] };
let id = 0;
const o = (name: string, element: any, kind: any = "character", half: any = null) => ({ id: id++, variant: 0, name, element, kind, half, same_look: false, picture: null });
const offers = [...Object.entries(N).flatMap(([e, all]) => all.map((n) => o(n, e))), o("Tempest Timer", "air", "trap"), o("Blast Zone (Top)", "fire", "character", "top"), o("Anvil Rain", null, "item"), o("Pirate Seas", null, "adventure")];
const own = what === "old" || what === "none" ? [] : ["Bash", "Spyro", "Jet-Vac"].map((n) => { const f = offers.find((x) => x.name === n)!; return { ...f, path: n }; });
answer("visit_figures", () => own);
const now: any = { t: "figures", on: [{ slot: 0, owner: "host", id: 1, variant: 0, name: "Trigger Happy" }], mine: what === "on" ? [{ path: "Bash", slot: 1, leaving: false }] : [], said: what === "on" ? "Bash is on the portal" : null };
if (what === "on") now.making = [offers.find((x) => x.name === "Terrafin")!.id, 0];
const cap = (p: string) => (what === "keys" ? ({ LB: "Page Up", RB: "Page Down" } as any)[p] : p);
const menu = figureMenu(now, { host: "Mia" }, what === "old" ? [] : offers, cap, () => {}, () => {});
const back = node("div", "visit-card-back"), inner = node("div", "visit-card wide");
inner.append(node("h1", "visit-card-title", "Portal menu"), menu.box);
back.append(inner); document.querySelector(".visit-view")!.append(back);
await new Promise((r) => setTimeout(r, 300));
if (what === "on") { menu.press("RB"); menu.press("RB"); menu.press("RB"); }
if (what === "search") { const f = document.querySelector<HTMLInputElement>(".visit-search")!; f.focus(); f.value = "ro"; f.oninput!(new Event("input") as any); }
