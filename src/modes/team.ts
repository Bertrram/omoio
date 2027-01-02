import type { Member, Pickable } from "../api";
import { lines } from "../components/icons";
import { node, svg } from "../menu/dom";
import { ELEMENT_NAMES, ELEMENTS } from "../menu/elements";
import { MOVES, named, type Move } from "../menu/input";
import { notify } from "../menu/notices";
import { matches } from "../menu/search";
import { elementLine, elementName, face, frame, getFaces, host, layers, page as shown, turnTo, type Page } from "./host";
import { tileOf } from "./run";
import { plural, t } from "../language";

/// Picking a team by hand: everyone the game has by element, and beside them
/// the places of the team, which fill in the order they are picked.

interface Team {
  /// How many each player has.
  size: number;
  /// With two, player 1's are the first.
  players: 1 | 2;
  /// Whether they play with the saved figures.
  own: boolean;
  /// Who was picked before, by place. Kept as it changes, so going back to
  /// the sentence loses nobody.
  places: (Pickable | null)[];
}

const SEARCH = lines("search");

/// `everyone` who may be in it. `back` is the page to go back to, and `start`
/// is given the team once it is whole and the player starts.
export function pickTeam(everyone: Pickable[], team: Team, back: Page, start: (team: Member[]) => void) {
  const { size, players, own, places } = team;
  // The sentence may have changed since: no more than there is room for, and
  // nobody who isn't saved when it is for those alone.
  const before = places.filter((one) => one && everyone.includes(one)).slice(0, size * players);
  places.splice(0, places.length, ...Array.from({ length: size * players }, (_, place) => before[place] ?? null));

  const parts = frame(t("Pick your team"), "modes-pick");
  parts.beside.setAttribute("role", "status");
  const field = node("input", "portal-search-field");
  field.type = "text";
  field.spellcheck = false;
  field.autocomplete = "off";
  field.placeholder = t("Find a figure");
  field.setAttribute("aria-label", t("Find a figure"));
  const search = node("label", "modes-pick-search");
  search.innerHTML = svg(SEARCH);
  const key = node("kbd", "");
  search.append(field, key);
  const wall = node("div", "modes-pick-wall");
  const from = node("div", "modes-pick-from");
  from.append(
    node("p", "modes-pick-note", own ? t("These are your saved ones. They play as they are, and the game saves to them.") : t("They start new at level 1. Your saved ones aren't used.")),
    search,
    wall,
  );
  const list = node("div", `modes-list${players === 2 ? " two" : ""}`);
  const go = node("button", "modes-go", t("Start ## begin a game mode"));
  const side = node("div", "modes-pick-team");
  side.append(list, go);
  parts.middle.append(from, side);

  // The names need wider tiles in the largest text and on a small screen.
  const across = (players === 2 ? 5 : 6) - (document.documentElement.dataset.text === "larger" ? 2 : window.innerWidth < 1200 ? 1 : 0);
  wall.style.setProperty("--across", String(across));

  /// The tiles in view, by element, and the one selected.
  let groups: Pickable[][] = [];
  let tiles = new Map<Pickable, HTMLElement>();
  let at = 0;
  const all = () => groups.flat();

  /// Who is called what is typed, or everyone.
  function find() {
    const query = field.value.trim();
    const found = query ? everyone.filter((one) => matches(query, [one.name, one.element && ELEMENT_NAMES.get(one.element), one.class && host.className(one.class)])) : everyone;
    const elements = [...ELEMENTS.map(([element]) => element), "kaos" as const];
    groups = elements
      .map((element) => found.filter((one) => one.element === element).sort((a, b) => a.name.localeCompare(b.name)))
      .filter((group) => group.length > 0);
    at = Math.min(at, Math.max(0, all().length - 1));
    fill();
  }

  function fill() {
    tiles = new Map();
    wall.replaceChildren();
    if (groups.length === 0) wall.append(node("p", "portal-quiet", t("No figure found. Try fewer letters.")));
    for (const group of groups) {
      const head = node("div", "portal-shelf-head");
      const element = group[0].element!;
      head.append(node("b", "", elementName(element)), node("span", "", plural(group.length, "1 figure", "{n} figures")));
      const row = node("div", "modes-team");
      for (const one of group) {
        const tile = tileOf(one);
        tile.onclick = () => {
          at = all().indexOf(one);
          toggle();
        };
        tiles.set(one, tile);
        row.append(tile);
      }
      wall.append(head, row);
    }
    mark();
  }

  /// Shows who is picked and which tile is selected, and keeps the tiles, so
  /// their pictures don't load again on every press.
  function mark() {
    const selected = all()[at];
    for (const [one, tile] of tiles) {
      const place = places.indexOf(one);
      tile.classList.toggle("sel", one === selected);
      tile.classList.toggle("picked", place >= 0);
      tile.setAttribute("aria-pressed", String(place >= 0));
      const art = tile.querySelector(".portal-art")!;
      art.querySelector(".modes-pick-number")?.remove();
      if (place >= 0) art.append(node("b", "modes-pick-number", players === 2 ? t("Player {seat}", { seat: Math.floor(place / size) + 1 }) : String(place + 1)));
    }
    const columns = players === 2 ? [0, 1].map((seat) => {
      const column = node("div", "modes-list");
      column.append(node("b", "", t("Player {seat}", { seat: seat + 1 })));
      return column;
    }) : [list];
    list.replaceChildren(...(players === 2 ? columns : []));
    places.forEach((one, place) => {
      const column = columns[players === 2 ? Math.floor(place / size) : 0];
      if (!one) return column.append(node("div", "modes-row", String((place % size) + 1)));
      const row = node("button", "modes-row filled");
      row.tabIndex = -1;
      row.setAttribute("aria-label", t("Take out {name}", { name: one.name }));
      const words = node("span", "modes-row-words");
      words.append(node("b", "", one.name), elementLine(one.element));
      row.append(face(one, "modes-row-face"), words);
      row.onclick = () => {
        places[place] = null;
        page.refresh();
      };
      column.append(row);
    });
    const n = places.filter(Boolean).length;
    parts.beside.textContent = t("{n} of {all} picked", { n, all: places.length });
    go.disabled = n < places.length;
  }

  function toggle() {
    const one = all()[at];
    if (!one) return;
    const place = places.indexOf(one);
    const free = places.indexOf(null);
    if (place >= 0) places[place] = null;
    else if (free >= 0) places[free] = one;
    // Of a team of one the next takes the place.
    else if (places.length === 1) places[0] = one;
    else return notify({ kind: "info", title: t("The team is full"), detail: t("Take one out first."), picture: layers(one) });
    notify(null);
    page.refresh();
  }

  function begin() {
    if (places.includes(null)) return;
    start(places.map((one, place) => ({ id: one!.id, bottom: one!.bottom, seat: players === 2 ? Math.floor(place / size) : null })));
  }
  go.onclick = begin;

  /// Through the rows of every element as one wall.
  function move(way: Move) {
    const rows: number[][] = [];
    let first = 0;
    for (const { length } of groups) {
      for (let row = 0; row < length; row += across) rows.push(Array.from({ length: Math.min(across, length - row) }, (_, column) => first + row + column));
      first += length;
    }
    const row = rows.findIndex((each) => each.includes(at));
    if (row < 0) return;
    const column = rows[row].indexOf(at);
    const next = way === "up" ? rows[row - 1] : way === "down" ? rows[row + 1] : rows[row];
    const to = way === "left" ? column - 1 : way === "right" ? column + 1 : Math.min(column, (next?.length ?? 1) - 1);
    at = next?.[to] ?? at;
  }

  /// To the first of the element before or after.
  function jump(by: number) {
    let first = 0;
    const firsts = groups.map(({ length }) => (first += length) - length);
    const group = firsts.filter((each) => each <= at).length - 1;
    at = firsts[Math.max(0, Math.min(firsts.length - 1, group + by))] ?? 0;
  }

  /// The selected tile in view, and with the first row its heading.
  function follow() {
    const tile = tiles.get(all()[at]);
    if (!tile) return;
    if (at < across) wall.scrollTop = 0;
    else tile.scrollIntoView({ block: "nearest" });
  }

  const clear = () => {
    field.value = "";
    field.blur();
    find();
    page.refresh();
    follow();
  };
  field.oninput = () => {
    at = 0;
    find();
    wall.scrollTop = 0;
    page.refresh();
  };
  field.onkeydown = (event) => {
    if (event.key === "Escape") clear();
    else if (event.key === "ArrowDown") field.blur();
    else if (event.key === "Enter") {
      if (!event.repeat) toggle();
    } else if (event.key !== "F3") return;
    event.preventDefault();
    event.stopPropagation();
  };

  const page: Page = {
    element: parts.element,
    refresh() {
      mark();
      key.textContent = named("RT");
      const one = all()[at];
      const hints: [string, string][] = [];
      if (one) hints.push(["South", places.includes(one) ? t("Take out {name}", { name: one.name }) : t("Pick {name}", { name: one.name })]);
      if (!places.includes(null)) hints.push(["Start", t("Start ## begin a game mode")]);
      if (groups.length > 1) hints.push(["RB", t("Next element")]);
      parts.hints([...hints, ["East", field.value ? t("Close search") : t("Back")]]);
    },
    press(input) {
      const way = MOVES[input];
      if (input === "RT") return field.focus();
      // A pad moves through what was found while the box still has the keyboard.
      field.blur();
      if (way) move(way);
      else if (input === "LB") jump(-1);
      else if (input === "RB") jump(1);
      else if (input === "South") return toggle();
      else if (input === "Start") return begin();
      else if (input === "East") return field.value ? clear() : turnTo(back);
      page.refresh();
      follow();
    },
  };
  find();
  turnTo(page);
  void getFaces(everyone).then(() => {
    if (shown !== page) return;
    fill();
    page.refresh();
    follow();
  });
}
