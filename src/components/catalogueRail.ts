import type { Console } from "../api";
import { NO_FILTER, store, type CatalogueChoice } from "../state";
import { icon } from "./icons";
import { select } from "./settingRow";
import { t } from "../language";

const REGIONS = [
  { value: "", label: t("Every region") },
  { value: "EU", label: t("Europe") },
  { value: "US", label: t("America") },
  { value: "JP", label: t("Japan") },
  { value: "Asia", label: t("Asia") },
  { value: "KR", label: t("Korea") },
];

/// By tone rather than by each list's own words, since every emulator rates
/// games on its own scale.
const RUNS = [
  { value: "", label: t("Any result") },
  { value: "go", label: t("Plays well") },
  { value: "warn", label: t("With problems") },
  { value: "bad", label: t("Doesn't run") },
];

const SORTS = [
  { value: "", label: t("A to Z") },
  { value: "runs", label: t("Runs best") },
];

const everyConsole = { value: "", label: t("Every console") };
const consoles = select([everyConsole], "");

/// The consoles with a list, which only the backend knows.
export function offerConsoles(known: { console: Console; name: string }[]): void {
  if (consoles.options.length === known.length + 1) return;
  const options = [everyConsole, ...known.map(({ console, name }) => ({ value: console, label: name }))];
  consoles.replaceChildren(...options.map(({ value, label }) => new Option(label, value)));
  consoles.value = store.get().catalogueFilter.console ?? "";
}

/// The rail beside the catalogue: its search and what it is narrowed to.
/// Built once, since rebuilding it would take the focus out of the search
/// box in the middle of a word.
export function renderCatalogueRail(): HTMLElement {
  const rail = document.createElement("nav");
  rail.className = "rail";
  rail.setAttribute("aria-label", t("Catalogue"));
  rail.innerHTML = `
    <div class="rail-head">
      <div class="search">${icon("search")}<input type="text" placeholder="${t("Search every game")}" aria-label="${t("Search every game")}" /></div>
    </div>
    <div class="rail-fields"></div>
  `;
  const search = rail.querySelector<HTMLInputElement>("input")!;
  const fields = rail.querySelector<HTMLElement>(".rail-fields")!;

  // Asked once you pause, as it holds thousands of games, so the grid does
  // not rebuild faster than it can be read.
  let pause: number | undefined;
  search.oninput = () => {
    window.clearTimeout(pause);
    pause = window.setTimeout(() => store.setCatalogueQuery(search.value), 200);
  };

  const field = (name: string, list: HTMLSelectElement, choice: (value: string) => Partial<CatalogueChoice>) => {
    const label = document.createElement("label");
    label.className = "rail-field";
    label.append(name, list);
    list.onchange = () => store.setCatalogueFilter(choice(list.value));
    fields.append(label);
    return list;
  };
  field(t("Console"), consoles, (value) => ({ console: (value || null) as Console | null }));
  const region = field(t("Region"), select(REGIONS, ""), (value) => ({ region: value }));
  const runs = field(t("How it runs"), select(RUNS, ""), (value) => ({ runs: value }));
  const sort = field(t("Sort"), select(SORTS, ""), (value) => ({ sort: value }));

  const demos = document.createElement("button");
  demos.className = "rail-switch";
  demos.setAttribute("role", "switch");
  demos.innerHTML = `${t("Hide demos")}<span class="switch"><span class="switch-dot"></span></span>`;
  demos.onclick = () => store.setCatalogueFilter({ hideDemos: !store.get().catalogueFilter.hideDemos });

  const clear = document.createElement("button");
  clear.className = "link-btn";
  clear.textContent = t("Clear filters");
  clear.onclick = () => {
    store.setCatalogueFilter(NO_FILTER);
    consoles.focus();
  };
  fields.append(demos, clear);

  store.subscribe(({ view, playing, catalogueFilter: choice }) => {
    rail.classList.toggle("gone", playing !== null || view !== "catalogue");
    consoles.value = choice.console ?? "";
    region.value = choice.region;
    runs.value = choice.runs;
    sort.value = choice.sort;
    demos.setAttribute("aria-checked", String(choice.hideDemos));
    demos.querySelector(".switch")!.classList.toggle("on", choice.hideDemos);
    clear.classList.toggle("gone", !choice.console && !choice.region && !choice.runs && !choice.hideDemos);
  });

  return rail;
}
