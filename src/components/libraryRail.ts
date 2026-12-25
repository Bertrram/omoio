import { CONSOLE_SHORT, type Console, type Game } from "../api";
import { pictureOf } from "./art";
import { icon } from "./icons";
import { keepFocus } from "./place";
import { rawgCredit } from "./rawgCredit";
import { moveWithArrows } from "./sidebar";
import { openJoin } from "../coop/screen";
import { follow, isAway, session } from "../coop/session";
import { JOIN, JOIN_AGAIN } from "../coop/words";
import { byPlay, LIBRARY_SORTS, type LibrarySort } from "../playTime";
import { store } from "../state";
import { t } from "../language";

/// The library as it is narrowed down and sorted, for the rail and the grid.
export function libraryGames(): { consoles: Console[]; only: Console | null; shown: Game[] } {
  const { games = [], search, libraryConsole, librarySort } = store.get();
  // In the same order every time, whichever game came in first.
  const consoles = (Object.keys(CONSOLE_SHORT) as Console[]).filter((kind) =>
    games.some((game) => game.console === kind)
  );
  // A console picked earlier whose last game has gone shows every game again,
  // rather than an empty library with no way back to the others.
  const only = libraryConsole && consoles.includes(libraryConsole) ? libraryConsole : null;
  const query = search.trim().toLowerCase();
  const shown = games
    .filter(
      (g) =>
        (!only || g.console === only) &&
        (!query || g.title.toLowerCase().includes(query) || g.title_id.toLowerCase().includes(query))
    )
    .sort(byPlay(librarySort));
  return { consoles, only, shown };
}

/// The rail beside the library and a game's page: search, sort, console and
/// every game. Built once, since rebuilding it would take the focus out of
/// the search box in the middle of a word.
export function renderLibraryRail(): HTMLElement {
  const rail = document.createElement("nav");
  rail.className = "rail";
  rail.setAttribute("aria-label", t("Library"));
  rail.innerHTML = `
    <div class="rail-head">
      <div class="search">${icon("search")}<input type="text" placeholder="${t("Search your games")}" aria-label="${t("Search your games")}" /></div>
      <select class="select" aria-label="${t("Sort")}">
        ${LIBRARY_SORTS.map(({ value, label }) => `<option value="${value}">${label}</option>`).join("")}
      </select>
      <div class="seg" role="group" aria-label="${t("Console")}"></div>
    </div>
    <div class="rail-list"></div>
    <div class="rail-foot"></div>
  `;
  const search = rail.querySelector<HTMLInputElement>(".search input")!;
  const sort = rail.querySelector<HTMLSelectElement>(".select")!;
  const seg = rail.querySelector<HTMLElement>(".seg")!;
  const list = rail.querySelector<HTMLElement>(".rail-list")!;
  const foot = rail.querySelector<HTMLElement>(".rail-foot")!;
  search.oninput = () => store.setSearch(search.value);
  sort.onchange = () => store.setLibrarySort(sort.value as LibrarySort);
  moveWithArrows(list);
  foot.append(rawgCredit());

  const joinWords = () => (isAway() && session().side === "friend" ? JOIN_AGAIN : JOIN);
  follow(() => {
    const words = list.querySelector('[data-key="join"] .rail-name');
    if (words) words.textContent = joinWords();
  });

  let drawn: unknown[] = [];
  let shownGame: string | undefined;
  store.subscribe((state) => {
    rail.classList.toggle("gone", state.playing !== null || state.view !== "library");
    // Big Picture sorts the same library.
    sort.value = state.librarySort;

    const inputs = [state.games, state.search, state.librarySort, state.libraryConsole, state.joining];
    if (inputs.some((input, at) => input !== drawn[at])) {
      drawn = inputs;
      const { consoles, only, shown } = libraryGames();
      const games = state.games ?? [];
      sort.classList.toggle("gone", games.length < 2);
      seg.classList.toggle("gone", consoles.length < 2);
      showConsoles(seg, consoles, only);
      foot.classList.toggle("gone", !games.some((game) => game.cover_source === "rawg"));

      const every = item(null, t("All games"));
      every.insertAdjacentHTML("afterbegin", icon("layout-grid"));
      const count = document.createElement("span");
      count.className = "rail-n";
      count.textContent = String(games.length);
      every.append(count);
      const join = document.createElement("button");
      join.className = "rail-item";
      join.dataset.key = "join";
      join.innerHTML = `${icon("user-round")}<span class="rail-name">${joinWords()}</span>`;
      join.onclick = openJoin;
      const heading = document.createElement("div");
      heading.className = "rail-h";
      heading.textContent = games.length > 0 && shown.length === 0 ? t("No match") : t("Your games");
      if (games.length === 0) heading.classList.add("gone");
      const twice = ownedTwice(games);
      keepFocus(list, () =>
        list.replaceChildren(every, ...(state.joining ? [join] : []), heading, ...shown.map((game) => gameItem(game, twice.has(plain(game)))))
      );
    }

    const items = [...list.querySelectorAll<HTMLButtonElement>(".rail-item")];
    const current = items.find((button) => !button.dataset.key && (button.dataset.game ?? null) === state.selected);
    for (const button of items) {
      // A search can leave the open game out of the list, which still needs
      // a way in for Tab.
      button.tabIndex = button === (current ?? items[0]) ? 0 : -1;
      if (button === current) button.setAttribute("aria-current", "page");
      else button.removeAttribute("aria-current");
    }
    if (current?.dataset.game !== shownGame) {
      shownGame = current?.dataset.game;
      current?.scrollIntoView({ block: "nearest" });
    }
  });

  return rail;
}

/// The buttons stay while the consoles do, so the one just pressed keeps the
/// focus.
function showConsoles(seg: HTMLElement, consoles: Console[], only: Console | null): void {
  const kinds = [null, ...consoles];
  const buttons = () => [...seg.children] as HTMLButtonElement[];
  if (buttons().map((button) => button.dataset.console).join() !== kinds.map((kind) => kind ?? "").join()) {
    seg.replaceChildren(
      ...kinds.map((kind) => {
        const button = document.createElement("button");
        button.dataset.console = kind ?? "";
        button.textContent = kind ? CONSOLE_SHORT[kind] : t("All");
        button.onclick = () => store.setLibraryConsole(kind);
        return button;
      })
    );
  }
  for (const button of buttons()) button.setAttribute("aria-pressed", String(button.dataset.console === (only ?? "")));
}

/// A line of the list: a game, or every game.
function item(titleId: string | null, name: string): HTMLButtonElement {
  const button = document.createElement("button");
  button.className = "rail-item";
  if (titleId) button.dataset.game = titleId;
  const words = document.createElement("span");
  words.className = "rail-name";
  words.textContent = name;
  button.append(words);
  button.onclick = () => store.setSelected(titleId);
  return button;
}

/// A game's name without what one console spells differently from another:
/// "Skylanders - Trap Team" and "Skylanders Trap Team" are one game.
function plain(game: Game): string {
  return game.title.toLowerCase().replace(/[^\p{L}\p{N}]/gu, "");
}

function ownedTwice(games: Game[]): Set<string> {
  const names = games.map(plain);
  return new Set(names.filter((name, at) => names.indexOf(name) !== at));
}

/// A game owned on two consoles is in the list twice, so there it says which.
function gameItem(game: Game, sayConsole: boolean): HTMLElement {
  const button = item(game.title_id, game.title);
  button.title = game.title;
  button.classList.toggle("off", !game.set_up || !game.available);
  button.insertAdjacentHTML("afterbegin", `<span class="thumb">${pictureOf(game)}</span>`);
  if (sayConsole) button.insertAdjacentHTML("beforeend", `<span class="rail-n">${CONSOLE_SHORT[game.console]}</span>`);
  return button;
}
