import { collectedHats, skylanderFinds, skylanderHats, type CollectedHats, type SkylanderFinds, type SkylandersGame, type UsedSkylander } from "../api";
import {
  FIND_ICONS,
  FIND_KINDS,
  FIND_WORDS,
  findAdds,
  findCount,
  findGroups,
  findLocked,
  findNote,
  findsCount,
  findSources,
  findState,
  findThing,
  NO_FINDS,
  sortFinds,
  type FindKind,
  type FindRow,
} from "../components/finds";
import {
  facesOn,
  gamesWith,
  HAT_ICON,
  hatAdds,
  hatArt,
  hatRows,
  hatSaves,
  hatsCount,
  hatsIn,
  hatsNote,
  hatState,
  hatThing,
  inWords,
  neverWords,
  NO_HATS,
  sortHats,
  type HatRow,
  type HatsFound,
  type Have,
  type Thing,
} from "../components/hats";
import { icon } from "../components/icons";
import { list, t } from "../language";
import { SKYLANDER_GAMES, skylanderPicture } from "../skylanders";
import { whereCredit } from "../where/credit";
import { whereFound, type Found } from "../where/where";
import { h, heading, listPage, navButton, row, type Kit, type Screen } from "./kit";

/// The hats, trinkets and Legendary Treasures, and where each is found. Only
/// to look at: reading a game's files for them stays on the desktop.

type Kind = "hat" | FindKind;

/// All of it that is known, with the Skylanders that wear some of it.
export interface Things {
  hats: HatsFound;
  finds: SkylanderFinds;
  used: UsedSkylander[];
  games: SkylandersGame[];
}

interface Around {
  kit: Kit;
  /// The mark of a bumper.
  cap: (input: string) => string;
  open: (figure: UsedSkylander) => void;
}

export async function readThings(used: UsedSkylander[], games: SkylandersGame[]): Promise<Things> {
  const [hats, finds, collected] = await Promise.all([skylanderHats().catch(() => NO_HATS), skylanderFinds().catch(() => NO_FINDS), collectedHats(used).catch((): CollectedHats[] => [])]);
  return { hats: { hats, collected }, finds, used, games };
}

interface Tile {
  thing: Thing;
  /// Whether the player has it, in words.
  state: string;
  page: () => Screen;
}

interface Part {
  title?: string;
  note?: string;
  tiles: Tile[];
}

interface List {
  count: string;
  note: string;
  /// The notes of all its parts in one, for a list cut down to some of them,
  /// where a part can be left out with its own.
  unsaid?: string;
  parts: Part[];
  /// The games to choose between.
  games: SkylandersGame[];
}

const NAMES: Record<Kind, string> = { hat: t("Hats"), trinket: FIND_WORDS.trinket.name, treasure: FIND_WORDS.treasure.name };
const MARKS: Record<Kind, string> = { hat: HAT_ICON, ...FIND_ICONS };

function hatsOf(from: Things, game: SkylandersGame | "", around: Around): List {
  const { rows, counted, never } = hatsIn(from.hats, from.used, from.games, game);
  const every = new Map(hatRows(from.hats, from.used, "").map((each) => [each.id, each]));
  // Its page tells of every game, whichever is chosen.
  const tiles = (some: HatRow[]) =>
    sortHats(some, "have").map((each): Tile => ({ thing: hatThing(each, "have", null), state: hatState(each), page: () => hatPage(every.get(each.id) ?? each, from, game, around) }));
  const parts: Part[] = [{ tiles: tiles(rows) }];
  if (never.length > 0) {
    const [title, note] = neverWords(from.games, game);
    parts.push({ title, note, tiles: tiles(never) });
  }
  return { count: hatsCount(counted), note: rows.length > 0 ? hatsNote(from.hats, game) : "", parts, games: from.games };
}

function findsOf(kind: FindKind, from: Things, game: SkylandersGame | "", around: Around): List {
  const groups = findGroups(kind, from.finds, from.hats.collected, from.used, game);
  const tile = (each: FindRow): Tile => ({ thing: findThing(each), state: findState(each), page: () => findPage(each, around) });
  const several = groups.length > 1;
  return {
    count: findsCount(kind, groups),
    note: several ? "" : findNote(kind, groups),
    unsaid: several ? findNote(kind, groups) : "",
    parts: groups.map((group) => ({
      ...(several && { title: `${SKYLANDER_GAMES[group.game]} · ${findCount(group)}`, note: findNote(kind, [group]) }),
      tiles: sortFinds(group.rows, "have").map(tile),
    })),
    games: findGroups(kind, from.finds, from.hats.collected, from.used, "").map((group) => group.game),
  };
}

const listOf = (kind: Kind, from: Things, game: SkylandersGame | "", around: Around) => (kind === "hat" ? hatsOf(from, game, around) : findsOf(kind, from, game, around));

/// Why there are no pictures or names from some of the games, and what to do.
function unread(kind: Kind, { hats: { hats }, finds }: Things, game: SkylandersGame | ""): [string, string] | null {
  const sources = kind === "hat" ? hats.read_from : findSources(kind, finds, game);
  if (sources.length > 0) {
    // What isn't there at all before what is missing some. The PS3's copy and
    // the Wii U's have one title.
    const unread = sources.filter(({ missing }) => !missing);
    const game = list([...new Set((unread.length > 0 ? unread : sources).map(({ title }) => title))]);
    return [unread.length > 0 ? t("The pictures haven't been taken from {game} yet", { game }) : t("Some pictures from {game} are missing", { game }), t("Open the Skylanders page on the desktop to get them.")];
  }
  if (kind === "hat" && hats.hats.some(({ picture }) => picture)) return null;
  const locked = kind === "hat" ? hats.locked : findLocked(kind, finds, game);
  if (locked) return [t("Couldn't take the pictures from {game}", { game: locked }), t("Pictures can't be read from an encrypted PS3 disc image. A decrypted image or the game's folder gives them.")];
  return kind === "hat" ? [t("No hat pictures yet"), ""] : null;
}

/// A way to each list there is anything in, or could be. Null without any.
export function thingsRow(from: Things, around: Around): HTMLElement | null {
  const cards = (["hat", ...FIND_KINDS] as Kind[]).flatMap((kind) => {
    const { count } = listOf(kind, from, "", around);
    const waits = kind === "hat" ? from.hats.hats.read_from.length > 0 || from.hats.hats.locked !== null : unread(kind, from, "") !== null;
    if (!count && !waits) return [];
    const card = navButton("bp-card", `things:${kind}`, () => around.kit.open(thingsScreen(kind, from, around)), "things");
    card.dataset.hint = t("Open");
    card.innerHTML = `<span class="bp-card-icon">${MARKS[kind]}</span>`;
    const words = h("span", "bp-card-words");
    words.append(h("span", "bp-card-title", NAMES[kind]), h("span", "bp-card-sub", count || t("Not read yet")));
    card.append(words);
    return [card];
  });
  if (cards.length === 0) return null;
  const all = h("div", "bp-things");
  all.append(...cards);
  return all;
}

type Kept = "all" | Exclude<Have, "unknown">;

function thingsScreen(kind: Kind, from: Things, around: Around): Screen {
  const { kit, cap } = around;
  let game: SkylandersGame | "" = "";
  let kept: Kept = "all";
  let first: string | undefined;

  const say = kind === "hat" ? null : FIND_WORDS[kind];
  const KEPT: [Kept, string][] = [
    ["all", t("All")],
    ["yes", say?.have ?? t("Have ## the hats you have")],
    ["no", say?.havent ?? t("Missing ## the hats you don't have")],
  ];
  /// Without a save that tells, there is nothing to choose between.
  const tells = ({ parts }: List) => parts.some(({ tiles }) => tiles.some(({ thing }) => thing.have !== "unknown"));

  const show = (next: Kept) => {
    kept = next;
    screen.left = undefined;
    kit.redraw(screen);
  };
  const choose = async (games: SkylandersGame[]) => {
    const picked = await kit.pick(t("Game"), [{ value: "", label: t("Every game") }, ...games.map((each) => ({ value: each, label: SKYLANDER_GAMES[each] }))], game);
    if (picked === null || picked === game) return;
    game = picked as SkylandersGame | "";
    kit.redraw(screen);
  };

  /// What to say in place of the tiles.
  const nothing = (unknown: boolean): [string, string] => {
    if (kept === "no" && unknown) return [say?.cantTell ?? t("Omoio can't tell which hats you're missing"), say?.readFrom ?? t("Omoio reads it from your saves in Trap Team, in Giants on PS3 and in Spyro's Adventure on Wii.")];
    if (kept === "no") return [say?.noneMissing ?? t("No hat is missing"), t("There is nothing here you don't have.")];
    if (!say && unknown) return [t("Omoio can't tell which hats you've collected"), t("Omoio reads it from your saves in Trap Team, in Giants on PS3 and in Spyro's Adventure on Wii.")];
    return [say?.noneYet ?? t("No hats collected yet"), t("Get one in the game. It shows here once the game has saved.")];
  };

  const screen: Screen = {
    section: "home",
    first: () => first,
    draw() {
      const { page, list } = listPage("Skylanders", NAMES[kind]);
      const all = listOf(kind, from, game, around);
      if (!tells(all)) kept = "all";
      const head = page.querySelector(".bp-listpage-head")!;
      head.classList.add("bp-library-head");
      // The game stands over the first tile, where up from it leads.
      const picks = h("div", "bp-things-picks");
      head.append(h("span", "bp-count", all.count), picks);
      if (all.games.length > 1) {
        const pick = navButton("bp-btn", "things:game", () => void choose(all.games));
        const now = game ? SKYLANDER_GAMES[game] : t("Every game");
        pick.append(h("span", "", now));
        pick.setAttribute("aria-label", `${t("Game")}: ${now}`);
        picks.append(pick);
      }
      if (tells(all)) {
        const tabs = h("div", "bp-tabs");
        tabs.innerHTML = cap("LB");
        for (const [id, label] of KEPT) {
          const tab = h("button", `bp-tab${id === kept ? " on" : ""}`, label);
          tab.tabIndex = -1;
          tab.setAttribute("aria-pressed", String(id === kept));
          tab.onclick = () => show(id);
          tabs.append(tab);
        }
        tabs.insertAdjacentHTML("beforeend", cap("RB"));
        picks.append(tabs);
      }

      const missing = unread(kind, from, game);
      const some = all.parts.flatMap(({ tiles }) => tiles);
      const parts = all.parts.map((part) => ({ ...part, tiles: part.tiles.filter(({ thing }) => kept === "all" || thing.have === kept) })).filter(({ tiles }) => tiles.length > 0);
      const shown = parts.flatMap(({ tiles }) => tiles);
      first = shown[0]?.thing.key ?? "none";
      if (missing && some.length > 0) list.append(h("p", "bp-list-note", missing.filter(Boolean).map((line) => (/[.]$/.test(line) ? line : `${line}.`)).join(" ")));
      const cut = kept !== "all" && all.unsaid;
      if (all.note || cut) list.append(h("p", "bp-list-note", all.note || all.unsaid));
      if (shown.length === 0) {
        const [title, text] = some.length === 0 && missing ? missing : nothing(some.some(({ thing }) => thing.have === "unknown"));
        list.append(row("none", title, "", undefined, text));
        return page;
      }
      const pictured = some.some(({ thing }) => thing.picture);
      const drawn = parts.flatMap(({ title, note, tiles }) => [
        ...(title ? [heading(title)] : []),
        ...(note && !cut ? [h("p", "bp-list-note", note)] : []),
        pictured ? grid(tiles, kit) : lines(tiles, kit),
      ]);
      // Its links are a mouse's. A pad lands on it so it can be read.
      const credit = h("div", "bp-credit nav");
      credit.tabIndex = -1;
      credit.dataset.key = "credit";
      credit.dataset.hint = "";
      credit.append(whereCredit());
      page.append(...drawn, credit);
      if (list.childElementCount === 0) list.remove();
      return page;
    },
    tab(step) {
      if (!tells(listOf(kind, from, game, around))) return;
      const at = KEPT.findIndex(([id]) => id === kept);
      show(KEPT[(at + step + KEPT.length) % KEPT.length][0]);
    },
    tabName: () => (tells(listOf(kind, from, game, around)) ? t("Show") : null),
  };
  return screen;
}

function grid(tiles: Tile[], kit: Kit): HTMLElement {
  const all = h("div", "bp-figs");
  all.append(
    ...tiles.map(({ thing, page }) => {
      const made = navButton("bp-fig", thing.key, () => kit.open(page()), "things-list");
      made.dataset.hint = t("Open");
      made.setAttribute("aria-label", inWords(thing).label);
      const art = hatArt(thing, "bp-thing-art");
      if (thing.have === "yes") art.insertAdjacentHTML("beforeend", `<span class="fig-have">${icon("check")}</span>`);
      if (thing.worn.length > 0) art.append(facesOn(thing.worn));
      made.append(art, h("span", "bp-tile-name", thing.name), h("span", "bp-tile-meta", thing.facts));
      return made;
    })
  );
  return all;
}

/// A plain list, for as long as none of them has a picture.
function lines(tiles: Tile[], kit: Kit): HTMLElement {
  const all = h("div", "bp-list");
  all.append(
    ...tiles.map(({ thing, state, page }) => {
      const line = row(thing.key, thing.name, [thing.have === "yes" && state, thing.facts].filter(Boolean).join(" · "), () => kit.open(page()));
      line.dataset.hint = t("Open");
      return line;
    })
  );
  return all;
}

// ---- one of them ----

/// Where it is found, a line for each way to get it. The game isn't named
/// for a thing that is in one alone.
function placeRows(games: { game: SkylandersGame; found: Found[] }[], named: boolean): HTMLElement[] {
  const rows = games.flatMap(({ game, found }) =>
    found.flatMap(({ level, lines }, at) => {
      const [first, ...rest] = level ? [level, ...lines] : lines;
      return first ? [row(`where:${game}:${at}`, first, named ? SKYLANDER_GAMES[game] : "", undefined, rest.join(" "))] : [];
    })
  );
  return rows.length > 0 ? [heading(t("Where to find it")), ...rows] : [];
}

function factRows(title: string, facts: [string, string][]): HTMLElement[] {
  return facts.length > 0 ? [heading(title), ...facts.map(([label, value]) => row(`fact:${title}:${label}`, label, value))] : [];
}

function wearerRows(title: string, worn: UsedSkylander[], open: (figure: UsedSkylander) => void): HTMLElement[] {
  if (worn.length === 0) return [];
  const rows = worn.map((figure) => {
    const line = row(`worn:${figure.file}`, figure.nickname ?? figure.name, "", () => open(figure));
    line.dataset.hint = t("Open");
    const art = h("span", "bp-row-art");
    art.append(skylanderPicture(figure));
    line.prepend(art);
    return line;
  });
  return [heading(title), ...rows];
}

function hatPage(hat: HatRow, from: Things, game: SkylandersGame | "", { open }: Around): Screen {
  const places = gamesWith(hat, from.games, game).map((each) => ({ game: each, found: whereFound("hat", each, hat.id, { where: hat.where[each] }) }));
  const adds = hatAdds(hat);
  return thingPage(NAMES.hat, hat, hatState(hat), () => [
    ...placeRows(places, true),
    ...(hat.adds.length > 0 && adds.length === 0 ? [heading(t("What it adds")), row("fact:none", t("No bonus"), "")] : factRows(t("What it adds"), adds)),
    ...wearerRows(t("Worn by ## the Skylanders that wear a hat"), hat.worn, open),
    ...factRows(t("In your saves"), hatSaves(hat)),
  ]);
}

function findPage(each: FindRow, { open }: Around): Screen {
  const { kind, game, find, have, worn } = each;
  return thingPage(`${FIND_WORDS[kind].one} · ${SKYLANDER_GAMES[game]}`, { name: find.name, picture: find.picture, have }, findState(each), () => [
    ...placeRows([{ game, found: whereFound(kind, game, find.id, find) }], false),
    ...factRows(t("What it adds on show"), findAdds(each)),
    ...wearerRows(t("Worn by ## the Skylanders that wear a trinket"), worn, open),
  ]);
}

function thingPage(over: string, { name, picture, have }: Pick<Thing, "name" | "picture" | "have">, state: string, rows: () => HTMLElement[]): Screen {
  let first: string | undefined;
  return {
    section: "home",
    first: () => first,
    draw() {
      const page = h("div", `bp-screen bp-scroll bp-thing ${picture ? "bp-figure" : "bp-listpage"}`);
      const side = h("div", "bp-figure-side");
      const list = h("div", "bp-list");
      list.append(...rows());
      side.append(h("div", "bp-listpage-over", over), h("h1", "bp-page-title", name));
      // The highlight needs something to land on.
      if (list.childElementCount === 0) list.append(row("state", state, ""));
      else {
        const said = h("p", "bp-thing-state", state);
        if (have === "yes") said.insertAdjacentHTML("afterbegin", icon("check"));
        side.append(said);
      }
      first = list.querySelector<HTMLElement>(".nav")?.dataset.key;
      side.append(list);
      if (picture) page.append(hatArt({ picture, have }, "bp-thing-art"));
      page.append(side);
      return page;
    },
  };
}
