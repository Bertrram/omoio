import { gameTrophies, type Game, type Trophies, type Trophy } from "../api";
import { fitCovers, pictureOf } from "../components/art";
import { icon } from "../components/icons";
import { place, railItem, roving, searchField, segmented, select, stageHead } from "../components/place";
import { hasTrophies, HIDDEN_TROPHY, trophyNote, trophyPicture, trophyProgress } from "../trophies";
import { node } from "../menu/dom";
import { whenText } from "../playTime";
import { store } from "../state";
import { emptyState } from "./view";

/// The trophies of every PS3 game in the library, with each trophy's own
/// picture out of the player's copy of the game.

type Grade = NonNullable<Trophy["grade"]>;
type Show = "all" | "earned" | "not";
type Sort = "last" | "closest" | "name";

/// A game that has trophies. `null` for ones that couldn't be read.
interface Row {
  game: Game;
  trophies: Trophies | null;
}

/// A trophy with the game and the set it is of.
interface Won {
  game: Game;
  set: string;
  trophy: Trophy;
}

const GRADES: Grade[] = ["platinum", "gold", "silver", "bronze"];
const UNREAD = "Couldn't read this game's trophies. Start the game once and look again.";

let rows: Row[] = [];
let read = false;
let query = "";
let sort: Sort = "last";
let shown: Show = "all";
/// The game on the stage, or `null` for every game.
let open: string | null = null;
/// The hidden trophies pressed, which show until the page is left.
const pressed = new Set<string>();

function all({ game, trophies }: Row): Won[] {
  return (trophies?.sets ?? []).flatMap((set) => set.trophies.map((trophy) => ({ game, set: set.id, trophy })));
}

/// The newest first, then the ones to come in the game's own order.
function newestFirst(a: Won, b: Won): number {
  return Number(b.trophy.unlocked) - Number(a.trophy.unlocked) || (b.trophy.unlocked_at ?? 0) - (a.trophy.unlocked_at ?? 0);
}

function percent(row: Row): number {
  return row.trophies ? trophyProgress(row.trophies).percent : 0;
}

function lastEarned(row: Row): number {
  return Math.max(0, ...all(row).map(({ trophy }) => trophy.unlocked_at ?? 0));
}

function inOrder(a: Row, b: Row): number {
  // A finished game is as close as it gets, and has nothing left to do.
  const closest = (row: Row) => (percent(row) === 100 ? -1 : percent(row));
  const by = sort === "last" ? lastEarned(b) - lastEarned(a) : sort === "closest" ? closest(b) - closest(a) : 0;
  return by || a.game.title.localeCompare(b.game.title);
}

function count(row: Row): string {
  if (!row.trophies || row.trophies.sets.length === 0) return "";
  const won = all(row);
  return `${won.filter(({ trophy }) => trophy.unlocked).length}/${won.length}`;
}

function cover(game: Game, className: string): HTMLElement {
  const spot = node("span", className);
  spot.innerHTML = pictureOf(game);
  fitCovers(spot);
  return spot;
}

function bar(share: number): HTMLElement {
  const track = node("span", "tro-bar");
  const fill = node("span", "");
  fill.style.width = `${share}%`;
  track.append(fill);
  return track;
}

function cup(grade: Grade): HTMLElement {
  const made = node("span", `tro-grade ${grade}`);
  made.innerHTML = icon("cup");
  made.append(node("span", "", grade[0].toUpperCase() + grade.slice(1)));
  return made;
}

/// How many of each grade, out of how many there are.
function grades(won: Won[]): HTMLElement {
  const line = node("div", "tro-grades");
  for (const grade of GRADES) {
    const each = won.filter(({ trophy }) => trophy.grade === grade);
    if (each.length === 0) continue;
    const one = cup(grade);
    one.append(node("b", "", `${each.filter(({ trophy }) => trophy.unlocked).length}/${each.length}`));
    line.append(one);
  }
  return line;
}

function day(seconds: number): string {
  return new Date(seconds * 1000).toLocaleDateString("en-GB", { day: "numeric", month: "short", year: "numeric" });
}

function trophyRow({ game, set, trophy }: Won, named = false): HTMLElement {
  const key = `${game.title_id}.${set}.${trophy.id}`;
  const secret = trophy.hidden && !trophy.unlocked;
  const row = node(secret ? "button" : "div", `tro${trophy.unlocked ? "" : " not"}`);
  const draw = () => {
    const known = !secret || pressed.has(key);
    const { name, detail } = known ? trophy : HIDDEN_TROPHY;
    const picture = node("span", `tro-art ${trophy.grade ?? ""}`);
    // Omoio's own cup, for a set whose pictures can't be read.
    const drawn = () => (picture.innerHTML = icon(known ? "cup" : "lock"));
    if (known) {
      const own = trophyPicture(game.title_id, set, trophy);
      own.onerror = drawn;
      picture.append(own);
    } else {
      drawn();
    }
    const words = node("span", "tro-words");
    words.append(node("b", "", name), node("span", "", detail));
    if (named) words.append(node("span", "tro-of", game.title));
    const when = trophy.unlocked ? (trophy.unlocked_at ? day(trophy.unlocked_at) : "Earned") : "Not earned";
    row.replaceChildren(picture, words, ...(trophy.grade ? [cup(trophy.grade)] : []), node("span", "tro-when", when));
    if (secret) row.setAttribute("aria-expanded", String(known));
  };
  draw();
  if (secret) {
    row.onclick = () => {
      if (!pressed.delete(key)) pressed.add(key);
      draw();
    };
  }
  return row;
}

function trophyList(won: Won[], named = false): HTMLElement {
  const list = node("div", "tro-list");
  list.append(...won.map((each) => trophyRow(each, named)));
  return list;
}

function gameStage(row: Row): HTMLElement[] {
  const { game, trophies } = row;
  const won = all(row);
  const card = node("section", "tro-sum");
  const words = node("div", "tro-sum-words");
  const title = node("div", "tro-sum-h");
  title.append(node("h1", "view-title", game.title));
  card.append(cover(game, "tro-cover"), words);
  words.append(title);
  if (!trophies || trophies.sets.length === 0) {
    words.append(node("p", "", trophies ? trophyNote(trophies) : UNREAD));
    return [card];
  }
  title.append(node("span", "tro-count", trophyProgress(trophies).text));
  words.append(bar(percent(row)), grades(won));

  const head = node("div", "tro-h");
  head.append(
    node("h2", "", "Trophies"),
    segmented<Show>(
      "Show",
      [
        ["all", "All"],
        ["earned", "Earned"],
        ["not", "Not earned"],
      ],
      shown,
      (next) => {
        shown = next;
        fill();
      }
    )
  );
  const lists = node("div", "");
  const fill = () => {
    const parts = trophies.sets.flatMap((set) => {
      const some = won
        .filter((each) => each.set === set.id && (shown === "all" || each.trophy.unlocked === (shown === "earned")))
        .sort(newestFirst);
      if (some.length === 0) return [];
      // A disc of several games has a set for each.
      return [...(trophies.sets.length > 1 ? [node("h3", "tro-set", set.title)] : []), trophyList(some)];
    });
    lists.replaceChildren(
      ...(parts.length > 0
        ? parts
        : [shown === "earned" ? emptyState("None earned yet", "Play the game and they show up here.") : emptyState("Every one is earned", "There is nothing left to do in this game.")])
    );
  };
  fill();
  return [card, head, lists];
}

function everyGame(): HTMLElement[] {
  const won = rows.flatMap(all);
  const earned = won.filter(({ trophy }) => trophy.unlocked).sort(newestFirst);
  const head = stageHead("Trophies", won.length > 0 ? `${earned.length} of ${won.length} earned` : "");
  const parts: HTMLElement[] = [head, grades(won)];
  if (earned.length > 0) parts.push(node("h2", "tro-h2", "Latest"), trophyList(earned.slice(0, 5), true));
  const list = node("div", "tro-list");
  for (const row of [...rows].sort(inOrder)) {
    const line = node("button", "tro");
    const words = node("span", "tro-words");
    const last = lastEarned(row);
    const said = !row.trophies
      ? UNREAD
      : row.trophies.sets.length === 0
        ? trophyNote(row.trophies)
        : last
          ? `Last earned ${whenText(new Date(last * 1000))}`
          : "None earned yet";
    words.append(node("b", "", row.game.title), node("span", "", said));
    line.append(cover(row.game, "tro-thumb"), words);
    if (row.trophies?.sets.length) line.append(bar(percent(row)), node("span", "tro-when", trophyProgress(row.trophies).text));
    line.insertAdjacentHTML("beforeend", icon("chevron"));
    line.onclick = () => openGame(row.game.title_id);
    list.append(line);
  }
  parts.push(node("h2", "tro-h2", "Your PS3 games"), list);
  return parts;
}

/// What a search finds: a trophy by its name or what it takes. A hidden one
/// not earned is left out, as its name is the secret.
function matches(row: Row): Won[] {
  const words = query.toLowerCase();
  return all(row).filter(
    ({ trophy }) => (!trophy.hidden || trophy.unlocked) && `${trophy.name} ${trophy.detail}`.toLowerCase().includes(words)
  );
}

function drawStage(): void {
  if (query) {
    const found = rows.flatMap(matches).sort(newestFirst);
    stage.replaceChildren(
      stageHead("Trophies", `${found.length} found`),
      found.length > 0 ? trophyList(found, true) : emptyState(`No trophies match "${query}"`, "Try another word.")
    );
  } else if (rows.length === 0) {
    if (read) stage.replaceChildren(stageHead("Trophies", ""), emptyState("No trophies yet", "Play a PS3 game with trophies and they show up here."));
  } else {
    const row = rows.find(({ game }) => game.title_id === open);
    stage.replaceChildren(...(row ? gameStage(row) : everyGame()));
  }
  stage.scrollTop = 0;
}

function drawRail(): void {
  const words = query.toLowerCase();
  const some = rows.filter((row) => !words || row.game.title.toLowerCase().includes(words) || matches(row).length > 0).sort(inOrder);
  const total = rows.flatMap(all).filter(({ trophy }) => trophy.unlocked).length;
  // A game's page can ask for it before anything is read.
  if (read && !rows.some(({ game }) => game.title_id === open)) open = null;
  list.replaceChildren(
    ...(rows.length > 0 ? [railItem(icon("cup"), "Every game", String(total), open === null, () => openGame(null))] : []),
    ...(some.length > 0 ? [node("div", "rail-h", "Your PS3 games")] : []),
    ...some.map((row) =>
      railItem(cover(row.game, "thumb"), row.game.title, count(row), row.game.title_id === open, () => openGame(row.game.title_id))
    )
  );
  stopInRail(list.querySelector<HTMLElement>("[aria-current]") ?? list.querySelector<HTMLElement>("button") ?? undefined);
}

function openGame(titleId: string | null): void {
  open = titleId;
  if (query) {
    query = "";
    head.querySelector("input")!.value = "";
  }
  drawRail();
  drawStage();
  // The rail was drawn again under the keyboard.
  if (document.activeElement === document.body) list.querySelector<HTMLElement>("[aria-current]")?.focus();
}

let asked = 0;

/// Read again each time the page comes up, since the game may have given
/// one. What is on the screen stays until the answers are there.
async function arrived(): Promise<void> {
  const ask = ++asked;
  const games = (store.get().games ?? []).filter((game) => game.console === "ps3" && game.set_up);
  const found = await Promise.all(
    games.map(async (game): Promise<Row> => ({ game, trophies: await gameTrophies(game.title_id).catch(() => null) }))
  );
  if (ask !== asked) return;
  const before = JSON.stringify(rows);
  rows = found.filter(({ trophies }) => !trophies || hasTrophies(trophies));
  const first = !read;
  read = true;
  if (!first && JSON.stringify(rows) === before) return;
  drawRail();
  drawStage();
}

const { root, head, list, stage } = place("trophies", "Trophies", () => void arrived(), () => pressed.clear());
const stopInRail = roving(list);
head.append(
  searchField("Search trophies", (text) => {
    query = text;
    drawRail();
    drawStage();
  }),
  select<Sort>(
    "Sort",
    [
      ["last", "Last earned"],
      ["closest", "Closest to done"],
      ["name", "Name"],
    ],
    sort,
    (next) => {
      sort = next;
      drawRail();
      if (open === null && !query) drawStage();
    }
  )
);

export const trophiesPlace = root;

/// Opens the page on one game, as its own page's See all does.
export function openTrophies(titleId: string): void {
  openGame(titleId);
  store.setView("trophies");
}
