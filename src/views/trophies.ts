import { gameTrophies, type Game, type Trophies, type Trophy } from "../api";
import { fitCovers, pictureOf } from "../components/art";
import { icon } from "../components/icons";
import { keepFocus, place, railItem, roving, searchField, segmented, select, stageHead } from "../components/place";
import { rawgCredit } from "../components/rawgCredit";
import {
  hasTrophies,
  HIDDEN_TROPHY,
  TROPHIES_UNREAD,
  trophyBar,
  trophyGrade,
  trophyGrades,
  trophyNote,
  trophyPicture,
  trophyProgress,
  trophyWhen,
} from "../trophies";
import { node } from "../menu/dom";
import { whenText } from "../playTime";
import { store } from "../state";
import { emptyState } from "./view";
import { plural, t } from "../language";

/// The trophies of every PS3 game in the library, with each trophy's own
/// picture out of the player's copy of the game.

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


let rows: Row[] = [];
let read = false;
let query = "";
let sort: Sort = "last";
let shown: Show = "all";
/// The game on the stage, or `null` for every game.
let open: string | null = null;
/// How many a search shows at first and with each Show more: a few letters can
/// match thousands across a library, and drawing them all held up the typing.
const FOUND_AT_ONCE = 100;
let foundShown = FOUND_AT_ONCE;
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

function trophyRow({ game, set, trophy }: Won, named = false): HTMLElement {
  const key = `${game.title_id}.${set}.${trophy.id}`;
  const secret = trophy.hidden && !trophy.unlocked;
  const row = node(secret ? "button" : "div", `tro${trophy.unlocked ? "" : " not"}`);
  const draw = () => {
    const known = !secret || pressed.has(key);
    const { name, detail } = known ? trophy : HIDDEN_TROPHY;
    const picture = node("span", `tro-art ${trophy.grade ?? ""}`);
    // Omoio's own cup, for a set whose pictures can't be read.
    const drawn = () => (picture.innerHTML = icon(known ? "trophy" : "lock"));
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
    const when = trophyWhen(trophy);
    row.replaceChildren(picture, words, ...(trophy.grade ? [trophyGrade(trophy.grade)] : []), node("span", "tro-when", when));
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
    words.append(node("p", "", trophies ? trophyNote(trophies) : TROPHIES_UNREAD));
    return [card];
  }
  title.append(node("span", "tro-count", trophyProgress(trophies).text));
  words.append(trophyBar(percent(row)), trophyGrades(won.map(({ trophy }) => trophy)));

  const head = node("div", "tro-h");
  head.append(
    node("h2", "", t("Trophies")),
    segmented<Show>(
      t("Show"),
      [
        ["all", t("All")],
        ["earned", t("Earned")],
        ["not", t("Not earned")],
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
        : [shown === "earned" ? emptyState(t("None earned yet"), t("Play the game and they show up here.")) : emptyState(t("Every one is earned"), t("There is nothing left to do in this game."))])
    );
  };
  fill();
  return [card, head, lists];
}

function everyGame(): HTMLElement[] {
  const won = rows.flatMap(all);
  const earned = won.filter(({ trophy }) => trophy.unlocked).sort(newestFirst);
  const head = stageHead(t("Trophies"), !read ? READING : won.length > 0 ? t("{n} of {all} earned", { n: earned.length, all: won.length }) : "");
  const parts: HTMLElement[] = [head, trophyGrades(won.map(({ trophy }) => trophy))];
  if (earned.length > 0) parts.push(node("h2", "tro-h2", t("Latest")), trophyList(earned.slice(0, 5), true));
  const list = node("div", "tro-list");
  for (const row of [...rows].sort(inOrder)) {
    const line = node("button", "tro");
    const words = node("span", "tro-words");
    const last = lastEarned(row);
    const said = !row.trophies
      ? TROPHIES_UNREAD
      : row.trophies.sets.length === 0
        ? trophyNote(row.trophies)
        : last
          ? t("Last earned {when}", { when: whenText(new Date(last * 1000)) })
          : t("None earned yet");
    words.append(node("b", "", row.game.title), node("span", "", said));
    line.append(cover(row.game, "tro-thumb"), words);
    if (row.trophies?.sets.length) line.append(trophyBar(percent(row)), node("span", "tro-when", trophyProgress(row.trophies).text));
    line.insertAdjacentHTML("beforeend", icon("chevron-right"));
    line.onclick = () => openGame(row.game.title_id);
    list.append(line);
  }
  parts.push(node("h2", "tro-h2", t("Your PS3 games")), list);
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

/// `top` for another page, which starts at its top.
function drawStage(top = true): void {
  const at = stage.scrollTop;
  keepFocus(stage, fillStage);
  stage.scrollTop = top ? 0 : at;
}

function fillStage(): void {
  if (query) {
    const found = rows.flatMap(matches).sort(newestFirst);
    stage.replaceChildren(stageHead(t("Trophies"), read ? plural(found.length, "{n} found", "{n} found ## trophies") : READING));
    if (found.length > 0) stage.append(trophyList(found.slice(0, foundShown), true));
    else if (read) stage.append(emptyState(t("No trophies match \"{query}\"", { query }), t("Try another word.")));
    if (found.length > foundShown) {
      const more = node("button", "small-btn", t("Show more"));
      more.onclick = () => {
        foundShown += FOUND_AT_ONCE;
        drawStage(false);
      };
      stage.append(more);
    }
  } else if (rows.length === 0) {
    stage.replaceChildren(stageHead(t("Trophies"), read ? "" : READING));
    if (read) stage.append(emptyState(t("No trophies yet"), t("Play a PS3 game with trophies and they show up here.")));
  } else {
    const row = rows.find(({ game }) => game.title_id === open);
    stage.replaceChildren(...(row ? gameStage(row) : everyGame()));
  }
}

function drawRail(): void {
  const words = query.toLowerCase();
  const some = rows.filter((row) => !words || row.game.title.toLowerCase().includes(words) || matches(row).length > 0).sort(inOrder);
  const every = rows.flatMap(all);
  const total = `${every.filter(({ trophy }) => trophy.unlocked).length}/${every.length}`;
  const items = [
    ...(rows.length > 0 ? [railItem(icon("trophy"), t("Every game"), total, open === null, () => openGame(null))] : []),
    ...(some.length > 0 ? [node("div", "rail-h", t("Your PS3 games"))] : []),
    ...some.map((row) =>
      railItem(cover(row.game, "thumb"), row.game.title, count(row), row.game.title_id === open, () => openGame(row.game.title_id))
    ),
  ];
  keepFocus(list, () => list.replaceChildren(...items));
  foot.classList.toggle("gone", !rows.some(({ game }) => game.cover_source === "rawg"));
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

const READING = t("Reading trophies…");
/// How often the page is drawn again while games answer the first time.
const DRAW_EVERY = 400;

let asked = 0;

/// Read again each time the page comes up, since the game may have given
/// one. What is on the screen stays until the answers are there. The first
/// time nothing is, so each game shows as it answers rather than waiting for
/// one on a drive that is slow to wake.
async function arrived(): Promise<void> {
  hide();
  const ask = ++asked;
  const games = (store.get().games ?? []).filter((game) => game.console === "ps3" && game.set_up);
  const answered: Row[] = [];
  const take = () => (rows = answered.filter(({ trophies }) => !trophies || hasTrophies(trophies)));
  const first = !read;
  let drawing = 0;
  if (first) drawStage(false);
  await Promise.all(
    games.map(async (game) => {
      answered.push({ game, trophies: await gameTrophies(game.title_id).catch(() => null) });
      if (!first || drawing || ask !== asked) return;
      drawing = window.setTimeout(() => {
        drawing = 0;
        if (ask !== asked) return;
        take();
        drawRail();
        drawStage(false);
      }, DRAW_EVERY);
    })
  );
  clearTimeout(drawing);
  if (ask !== asked) return;
  // In the library's order, not the one they answered in, so the same
  // answers are known for the same.
  answered.sort((a, b) => games.indexOf(a.game) - games.indexOf(b.game));
  const before = JSON.stringify([rows, open]);
  take();
  // A game's page can ask for its trophies before they are read, so only
  // here is it known that a game has none.
  if (!rows.some(({ game }) => game.title_id === open)) open = null;
  read = true;
  if (!first && JSON.stringify([rows, open]) === before) return;
  drawRail();
  drawStage(false);
}

/// Hides the hidden trophies pressed again.
function hide(): void {
  if (pressed.size === 0) return;
  pressed.clear();
  drawStage(false);
}

const { root, head, list, stage } = place("trophies", t("Trophies"), () => void arrived(), hide);
const foot = node("div", "rail-foot gone");
foot.append(rawgCredit());
list.after(foot);
const stopInRail = roving(list);
head.append(
  searchField(t("Search trophies"), (text) => {
    query = text;
    foundShown = FOUND_AT_ONCE;
    drawRail();
    drawStage();
  }),
  select<Sort>(
    t("Sort"),
    [
      ["last", t("Last earned")],
      ["closest", t("Closest to done")],
      ["name", t("Name")],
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
