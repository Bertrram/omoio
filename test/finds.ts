import type { CollectedFigure, CollectedHats, Find, SkylanderFinds, SkylanderHats, SkylandersGame, UsedSkylander } from "../src/api";
import type { Kit, Screen } from "../src/bigpicture/kit";
import { skylandersScreen } from "../src/bigpicture/skylanders";
import { store } from "../src/state";
import { skylandersPlace } from "../src/views/skylanders";
import { answer, begin } from "./backend";

/// The Skylanders page's trinkets and Legendary Treasures, where each thing
/// is found, and how far the player is. The names are made up, as the real
/// ones come from the player's own copy.

const find = (id: number, name: string, more: Partial<Find> = {}): Find => ({ id, name, picture: null, level: null, where: null, adds: [], price: null, rank: null, ...more });
const hat = (id: number, name: string, games: SkylandersGame[]): SkylanderHats["hats"][number] => ({ id, name, picture: null, games, read: [], where: [] });
const told = (has: number[], lacks: number[]) => ({ collected: { has, lacks }, whole: true });

const TRINKETS = [find(0, "Made-up Tie"), find(5, "Made-up Flower"), find(13, "Made-up Pipe")];
const TREASURES = [find(311, "Made-up Frog"), find(314, "Made-up Statue")];
const TRAP_TEAM: SkylanderFinds["games"][number] = { game: "trapteam", trinkets: TRINKETS, treasures: TREASURES };
const UNREAD: SkylanderFinds["games"][number] = { game: "trapteam", trinkets: [], treasures: [] };
const SWAP_FORCE: SkylanderFinds["games"][number] = {
  game: "swapforce",
  trinkets: null,
  treasures: [find(7, "Made-up Lamp", { where: "Hidden in Made-up Woods.", adds: [{ stat: "luck", amount: 15 }] })],
};
const SAVES: CollectedHats[] = [
  { game: "trapteam", ...told([170], [79]), trinkets: told([5], [0, 13]), treasures: told([311], [314]) },
  { game: "swapforce", collected: null, whole: true, trinkets: null, treasures: { collected: null, whole: true } },
];

interface Given {
  finds?: Partial<SkylanderFinds>;
  saves?: CollectedHats[];
  mine?: SkylandersGame[];
  hats?: SkylanderHats["hats"];
}

const settle = () => new Promise((resolve) => setTimeout(resolve, 40));
const say = (it: unknown, what: string) => {
  if (!it) throw new Error(what);
};
const within = (of: string) => skylandersPlace.querySelector<HTMLElement>(of)!;
const every = (of: string) => [...skylandersPlace.querySelectorAll<HTMLElement>(of)];
const names = () => every(".stage .fig .fig-name").map((name) => name.textContent).join();
const line = (label: string) => every(".rail-item").find((item) => item.textContent!.startsWith(label));
const tile = (name: string) => every(".stage .fig").find((each) => each.querySelector(".fig-name")!.textContent === name)!;
const pressed = (label: string) => every(".seg button").find((each) => each.textContent === label)!.click();
const stage = () => within(".stage").textContent!;
const drawer = () => within(".fig-drawer").textContent!;

async function search(text: string): Promise<void> {
  const input = within(".search input") as HTMLInputElement;
  input.value = text;
  input.dispatchEvent(new Event("input"));
  // The page waits for the typing to rest.
  if (text) await new Promise((resolve) => setTimeout(resolve, 130));
}

function choose(game: SkylandersGame | ""): void {
  const select = within('select[aria-label="Game"]') as HTMLSelectElement;
  select.value = game;
  select.dispatchEvent(new Event("change"));
}

async function open({ finds = {}, saves = SAVES, hats = [], mine = ["trapteam", "swapforce"] }: Given): Promise<void> {
  begin();
  const bash = { name: "Bash", file: "Bash", id: 4, variant: 0, element: "earth", kind: "character", class: null, half: null, picture: null, symbol: null, seconds: 60, level: 3, experience: 1, gold: 1, path: null, upgrades: null, nickname: null, hat: null, hat_id: null, trinket_id: 5, hat_does: null, hat_picture: null, hero_points: null, last_used: null } as unknown as UsedSkylander;
  const figure = { id: 4, variant: 0, name: "Bash", kind: "character", element: "earth", class: null, half: null, games: ["trapteam"], nintendo_only: false, picture: null, saved: [{ name: "Bash", file: "Bash", at: 1 }] } as unknown as CollectedFigure;
  const elsewhere = { ...figure, id: 5, name: "Saved elsewhere", games: ["superchargers"], saved: [{ name: "Other", file: "Other", at: 1 }] };
  answer("skylanders_collection", () => ({ games: mine, used: [], figures: [figure, elsewhere], pictures: {} }));
  answer("used_skylanders", () => [bash]);
  answer("villains", () => []);
  answer("skylander_hats", (): SkylanderHats => ({ hats, names: {}, read_from: [], locked: null }));
  answer("skylander_finds", (): SkylanderFinds => ({ games: [], read_from: [], locked: [], ...finds }));
  answer("collected_hats", () => saves);
  answer("may_read_by_itself", () => false);
  store.setGames([]);
  store.setView("library");
  document.getElementById("app")!.replaceChildren(skylandersPlace);
  store.setView("skylanders");
  // A sheet an earlier test left open holds the page behind it.
  document.getElementById("app")!.inert = false;
  await settle();
  line("Every element")!.click();
  await search("");
  if (mine.length > 1) choose("");
  pressed("All");
}

/// Big Picture's Skylanders, each screen on top of the one it was opened
/// from. `picked` is what is chosen from a list.
async function onTv(given: Given, picked = "") {
  await open(given);
  const host = document.createElement("div");
  document.getElementById("app")!.replaceChildren(host);
  const stack: Screen[] = [];
  const draw = () => host.replaceChildren(stack[stack.length - 1].draw());
  const kit: Kit = {
    open: (screen) => (stack.push(screen), draw()),
    redraw: (screen) => screen === stack[stack.length - 1] && draw(),
    ask: () => {},
    pick: async () => picked,
    record: async () => null,
    recordKey: async () => null,
    close: (screen) => (stack.splice(stack.indexOf(screen), 1), draw()),
    say: () => {},
    resize: () => {},
  };
  kit.open(skylandersScreen(kit, () => ""));
  await settle();
  return {
    screen: () => host.textContent!,
    first: () => stack[stack.length - 1].first(),
    tab: (step: number) => stack[stack.length - 1].tab!(step),
    tabName: () => stack[stack.length - 1].tabName!(),
    back: () => (stack.pop(), draw()),
    async press(key: string) {
      const there = [...host.querySelectorAll<HTMLElement>(".nav")].find((each) => each.dataset.key === key);
      say(there, `${key} isn't in ${host.textContent}`);
      there!.click();
      await settle();
    },
  };
}

export const FINDS: [string, () => Promise<void>][] = [
  [
    "Without a game that has them, nothing is said of trinkets or treasures",
    async () => {
      await open({ saves: [] });
      say(!line("Trinkets") && !line("Legendary Treasures") && !within(".far"), within(".rail").textContent!);
    },
  ],
  [
    "Trinkets are listed as collected or missing, with the place under each",
    async () => {
      await open({ finds: { games: [TRAP_TEAM] } });
      say(line("Trinkets")!.textContent!.endsWith("1/3"), line("Trinkets")!.textContent!);
      line("Trinkets")!.click();
      say(names() === "Made-up Flower,Made-up Pipe,Made-up Tie", names());
      say(tile("Made-up Flower").textContent!.includes("Skylanders Academy") && !tile("Made-up Flower").classList.contains("not"), tile("Made-up Flower").textContent!);
      say(tile("Made-up Tie").textContent!.includes("Missing · Rank 26") && tile("Made-up Pipe").textContent!.includes("Missing · Auric"), stage());
      say(!within(".stage .fig img, .stage .hat-art") && within(".where-credit") !== null, "no drawing without a picture, and who found the places");
      pressed("Missing");
      say(names() === "Made-up Pipe,Made-up Tie", names());
      pressed("All");
      tile("Made-up Flower").click();
      const at = [drawer().indexOf("Collected"), drawer().indexOf("Where to find it"), drawer().indexOf("Worn byBash")];
      say(at.every((each, i) => each > (at[i - 1] ?? 0)), drawer());
      // From the trinket to who wears it, which names the trinket too.
      within(".fig-drawer .hat-who").click();
      say(drawer().includes("TrinketMade-up Flower"), drawer());
      within(".d-close").focus();
      within(".d-close").click();
      say(document.activeElement === tile("Made-up Flower"), "back at its tile");
    },
  ],
  [
    "Treasures of two games stand apart, and one whose saves don't tell is never called missing",
    async () => {
      await open({ finds: { games: [SWAP_FORCE, TRAP_TEAM] } });
      say(line("Legendary Treasures")!.textContent!.endsWith("3"), line("Legendary Treasures")!.textContent!);
      line("Legendary Treasures")!.click();
      const heads = every(".finds-h").map((head) => head.textContent).join();
      say(heads === "Trap Team1 of 2 found,SWAP Force1 treasure", heads);
      say(stage().includes("Omoio can't see which treasures you've found in SWAP Force."), stage());
      say(!tile("Made-up Lamp").textContent!.includes("Missing") && !tile("Made-up Lamp").querySelector(".fig-have"), tile("Made-up Lamp").outerHTML);
      pressed("Missing");
      say(names() === "Made-up Statue", names());
      pressed("All");
      tile("Made-up Lamp").click();
      say(drawer().includes("Omoio can't tell if you've found it") && drawer().includes("Hidden in Made-up Woods.") && drawer().includes("What it adds on showLuck+15"), drawer());
      within(".d-close").click();
      choose("swapforce");
      say(!within(".seg"), "nothing to choose between where no save tells");
      choose("");
    },
  ],
  [
    "A search for a level finds all that is hidden there",
    async () => {
      // The hat 170 is in Monster Marsh, and 79 elsewhere.
      await open({ finds: { games: [TRAP_TEAM] }, hats: [hat(170, "Made-up Hat", ["trapteam"]), hat(79, "Another Hat", ["trapteam"])] });
      await search("monster marsh");
      say(names() === "Made-up Hat,Made-up Frog", names());
      line("Legendary Treasures")!.click();
      say(names() === "Made-up Frog", names());
      line("Trinkets")!.click();
      say(stage().includes('No trinkets match "monster marsh"') && stage().includes("a shop."), stage());
      await search("auric");
      say(names() === "Made-up Pipe", names());
      await search("");
      // 215 is in Soda Springs, and Auric sells it too.
      await open({ hats: [hat(215, "Two-place Hat", ["trapteam"])] });
      const at = async (text: string) => (await search(text), tile("Two-place Hat").querySelector(".fig-facts")!.textContent);
      const both = [await at("auric"), await at("soda")].join();
      say(both === "Auric,Soda Springs", both);
      await search("");
    },
  ],
  [
    "How far the player is opens the list at what is missing",
    async () => {
      await open({ finds: { games: [TRAP_TEAM, SWAP_FORCE] } });
      say(within(".far").textContent!.includes("Trinkets1 of 3") && within(".far").textContent!.includes("Legendary Treasures1 of 2"), within(".far").textContent!);
      say(within(".far-note").textContent === "Omoio can't see it in your saves from SWAP Force.", within(".far-note").textContent!);
      every(".far-count").find((cell) => cell.textContent!.startsWith("Trinkets"))!.click();
      say(names() === "Made-up Pipe,Made-up Tie" && document.activeElement === tile("Made-up Pipe"), names());
      say((within('select[aria-label="Game"]') as HTMLSelectElement).value === "trapteam", "in that game");
      pressed("All");
      choose("");
    },
  ],
  [
    "With one game, the hats it never gives stand apart and the way back from a count is open",
    async () => {
      const [trapTeam] = SAVES;
      const hats = [hat(170, "Made-up Hat", ["trapteam"]), hat(11, "Another Hat", ["trapteam"])];
      await open({ mine: ["trapteam"], hats, saves: [{ ...trapTeam, ...told([], [170, 11]) }] });
      say(line("Hats")!.textContent!.endsWith("0/1") && within(".far").textContent!.includes("Hats0 of 1"), `${line("Hats")!.textContent} and ${within(".far").textContent}`);
      every(".far-count")[0].click();
      say(names() === "Made-up Hat,Another Hat" && within(".finds-h").textContent === "Not found in Trap Team", stage());
      pressed("All");
      line("Every element")!.click();
      say(names() === "Bash,Saved elsewhere", `the game wasn't chosen for good: ${names()}`);
    },
  ],
  [
    "The top hats Giants' save never tells of are listed and not counted",
    async () => {
      const hats = [hat(1, "Given Hat", ["giants"]), hat(12, "Had Hat", ["giants"]), hat(94, "Bronze Top Hat", ["giants"])];
      const saves: CollectedHats[] = [{ game: "giants", ...told([1, 12], []), trinkets: null, treasures: null }];
      for (const mine of [["giants"], ["giants", "trapteam"]] as SkylandersGame[][]) {
        await open({ mine, hats, saves });
        say(within(".far").textContent!.includes("Hats2 of 2"), within(".far").textContent!);
        every(".far-count")[0].click();
        say(line("Hats")!.textContent!.endsWith("2/2") && within(".stage-h").textContent!.includes("2 of 2 collected"), `${line("Hats")!.textContent} and ${stage()}`);
        say(names() === "Given Hat,Had Hat,Bronze Top Hat", names());
        if (mine.length > 1) choose("");
      }
      say(line("Hats")!.textContent!.endsWith("2/3"), `of every game: ${line("Hats")!.textContent}`);
      const { screen, press } = await onTv({ mine: ["giants", "trapteam"], hats, saves }, "giants");
      await press("things:hat");
      await press("things:game");
      say(screen().includes("2 of 2 collected") && screen().includes("Bronze Top Hat"), screen());
    },
  ],
  [
    "What only another version of Spyro's Adventure has doesn't count, and what no game here gives neither",
    async () => {
      const spyro: CollectedHats = { game: "spyro", ...told([12], [1, 9]), trinkets: null, treasures: null };
      const hats = [hat(1, "Given Hat", ["spyro"]), hat(9, "PS3 Hat", ["spyro"]), hat(12, "Had Hat", ["spyro"])];
      await open({ mine: ["spyro"], hats, saves: [spyro] });
      line("Hats")!.click();
      say(within(".stage-h").textContent!.includes("1 of 2 collected") && within(".finds-h").textContent === "In one version only" && names().endsWith(",PS3 Hat"), stage());
      // Trap Team knows both and gives neither: one is Spyro's Adventure's.
      await open({ mine: ["spyro", "trapteam"], hats: [hat(1, "Given Hat", ["trapteam"]), hat(100, "Volcano", ["trapteam"])], saves: [spyro, { ...SAVES[0], ...told([], [1, 100]) }] });
      line("Hats")!.click();
      say(within(".finds-h").textContent === "Not found in your games" && names().endsWith(",Volcano"), stage());
    },
  ],
  [
    "A save that couldn't be read leaves the count out",
    async () => {
      const [trapTeam] = SAVES;
      const part = { ...trapTeam, whole: false, trinkets: { ...trapTeam.trinkets!, whole: false }, treasures: { ...trapTeam.treasures!, whole: false } };
      await open({ finds: { games: [TRAP_TEAM] }, saves: [part] });
      say(!within(".far"), within(".far")?.textContent ?? "");
      line("Trinkets")!.click();
      say(stage().includes("Not every save from Trap Team could be read"), stage());
    },
  ],
  [
    "A copy that is locked, or not read yet, is said to be so",
    async () => {
      await open({ finds: { games: [UNREAD], locked: ["Skylanders Trap Team"] } });
      line("Legendary Treasures")!.click();
      say(stage().includes("Couldn't take the pictures from Skylanders Trap Team") && names() === "", stage());
      // An older one says so too, once it is chosen.
      const giants: SkylanderFinds["games"][number] = { game: "giants", trinkets: null, treasures: [] };
      await open({ mine: ["giants", "trapteam"], finds: { games: [UNREAD, giants], locked: ["Skylanders Trap Team", "Skylanders Giants"] } });
      choose("giants");
      line("Legendary Treasures")!.click();
      say(stage().includes("Couldn't take the pictures from Skylanders Giants"), stage());
      choose("");
      await open({ finds: { games: [UNREAD], read_from: [{ title_id: "FINDS1", title: "Skylanders Trap Team", again: false, missing: false }] } });
      line("Trinkets")!.click();
      say(stage().includes("The pictures haven't been taken from Skylanders Trap Team yet"), stage());
    },
  ],
  [
    "The arrows move among the tiles, and Tab goes past them all at once",
    async () => {
      await open({ finds: { games: [TRAP_TEAM] } });
      line("Trinkets")!.click();
      const tiles = every(".stage .fig");
      say(tiles.filter((each) => each.tabIndex === 0).length === 1, "one stop for Tab");
      tiles[0].focus();
      tiles[0].dispatchEvent(new KeyboardEvent("keydown", { key: "End", bubbles: true, cancelable: true }));
      say(document.activeElement === tiles[tiles.length - 1], "to the last one");
    },
  ],
  [
    "Big Picture leads to the trinkets, to where one is found and to who wears it, and back",
    async () => {
      const { screen, first, tab, back, press } = await onTv({ finds: { games: [TRAP_TEAM] } });
      say(screen().includes("Trinkets1 of 3 collected") && screen().includes("Legendary Treasures1 of 2 found"), screen());
      await press("things:trinket");
      say(first() === "trinket-trapteam-5" && screen().includes("Missing · Rank 26") && screen().includes("CC BY-SA 3.0"), `${first()}: ${screen()}`);
      await press("trinket-trapteam-5");
      const order = ["Made-up Flower", "Collected", "Where to find it", "Skylanders Academy", "Worn by", "Bash"].map((words) => screen().indexOf(words));
      say(first() === "where:trapteam:0" && order.every((each, i) => each > (order[i - 1] ?? -1)), `${first()}: ${screen()}`);
      await press("worn:Bash");
      say(screen().includes("Bash") && !screen().includes("Where to find it"), screen());
      back();
      back();
      tab(-1);
      say(first() === "trinket-trapteam-13" && !screen().includes("Made-up Flower"), `${first()}: ${screen()}`);
      back();
      say(first() === "sky:most", first()!);
    },
  ],
  [
    "Big Picture calls nothing missing that a save doesn't tell of, and lets a game be chosen",
    async () => {
      const untold = "Omoio can't see which treasures you've found in SWAP Force.";
      const { screen, first, tab, tabName, press } = await onTv({ finds: { games: [SWAP_FORCE, TRAP_TEAM] } }, "swapforce");
      await press("things:treasure");
      say(screen().includes("Trap Team · 1 of 2 found") && screen().includes("SWAP Force · 1 treasure") && screen().split(untold).length === 2, screen());
      tab(-1);
      say(screen().includes("Made-up Statue") && !screen().includes("Made-up Lamp") && screen().split(untold).length === 2, screen());
      await press("things:game");
      say(first() === "treasure-swapforce-7" && !screen().includes("Made-up Statue") && !screen().includes("Missing"), `${first()}: ${screen()}`);
      say(tabName() === null, "nothing to choose between where no save tells");
    },
  ],
  [
    "Big Picture lists the hats, and says which a game never gives",
    async () => {
      // 170 is given in Trap Team, and 11 isn't.
      const { screen, press } = await onTv({ hats: [hat(170, "Made-up Hat", ["trapteam"]), hat(11, "Another Hat", ["trapteam"])] }, "trapteam");
      await press("things:hat");
      await press("things:game");
      const order = ["Made-up Hat", "Not found in Trap Team", "Another Hat"].map((words) => screen().indexOf(words));
      say(order.every((each, i) => each > (order[i - 1] ?? -1)), screen());
      await press("hat-170");
      say(screen().includes("Where to find itMonster Marsh") && screen().includes("Trap Team"), screen());
      // SWAP Force has 97 and doesn't tell, so none is not known.
      const [trapTeam, swapForce] = SAVES;
      const tv = await onTv({ hats: [hat(170, "Made-up Hat", ["trapteam"]), hat(97, "Woods Hat", ["swapforce"])], saves: [{ ...trapTeam, ...told([], [170]) }, swapForce] });
      await tv.press("things:hat");
      tv.tab(1);
      say(tv.screen().includes("Omoio can't tell which hats you've collected"), tv.screen());
    },
  ],
  [
    "Big Picture sends the player to the desktop for a copy that isn't read yet",
    async () => {
      const { screen, first, press } = await onTv({ finds: { games: [UNREAD], read_from: [{ title_id: "FINDS1", title: "Skylanders Trap Team", again: false, missing: false }] } });
      await press("things:trinket");
      say(first() === "none" && screen().includes("The pictures haven't been taken from Skylanders Trap Team yet") && screen().includes("on the desktop"), `${first()}: ${screen()}`);
      const copy = (title_id: string) => ({ title_id, title: "Skylanders Trap Team", again: false, missing: false });
      const two = await onTv({ finds: { games: [UNREAD], read_from: [copy("FINDS1"), copy("FINDS2")] } });
      await two.press("things:trinket");
      say(two.screen().includes("haven't been taken from Skylanders Trap Team yet"), two.screen());
    },
  ],
  [
    "A list an older read left without some pictures offers the game again, and a whole one doesn't",
    async () => {
      const from = { title_id: "FINDS3", title: "Skylanders Trap Team", again: true, missing: true };
      const drawn = { ...TRAP_TEAM, treasures: TRAP_TEAM.treasures!.map((each) => ({ ...each, picture: "there.png" })) };
      const bare = { ...drawn, trinkets: TRAP_TEAM.trinkets!.map((each) => ({ ...each, picture: null })) };
      await open({ finds: { games: [bare], read_from: [from] } });
      line("Trinkets")!.click();
      say(stage().includes("Some pictures from Skylanders Trap Team are missing") && names() !== "", stage());
      line("Legendary Treasures")!.click();
      say(!stage().includes("are missing") && names() !== "", stage());
      const { screen, press, back } = await onTv({ finds: { games: [bare], read_from: [from] } });
      await press("things:trinket");
      say(screen().includes("Some pictures from Skylanders Trap Team are missing. Open the Skylanders page on the desktop"), screen());
      back();
      await press("things:treasure");
      say(!screen().includes("are missing."), screen());
    },
  ],
];
