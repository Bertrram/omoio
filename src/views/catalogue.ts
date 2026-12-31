import { convertFileSrc } from "@tauri-apps/api/core";
import { openUrl } from "@tauri-apps/plugin-opener";
import {
  cancelCompatibility,
  catalogue,
  getSettings,
  onCompatProgress,
  refreshCompatibility,
  type Console,
  type Listing,
} from "../api";
import { addListing } from "../components/addListing";
import { placeholderArt } from "../components/art";
import { coverFor, knownCover } from "../components/catalogueCovers";
import { offerConsoles } from "../components/catalogueRail";
import { openImportSheet } from "../components/importSheet";
import { rawgCredit } from "../components/rawgCredit";
import { CATALOGUE_PAGE, NO_FILTER, store } from "../state";
import { emptyState, type View } from "./view";
import { locale, plural, said, t } from "../language";

function tag(className: string, text: string): HTMLElement {
  const span = document.createElement("span");
  span.className = className;
  span.textContent = text;
  return span;
}

function card(listing: Listing, covers: boolean, region: string, selected: boolean): HTMLElement {
  // A div rather than a button: it holds the Add button, and a button cannot
  // hold another. Role and keys make it act like one.
  const card = document.createElement("div");
  card.className = selected ? "card on" : "card";
  card.dataset.key = listing.key;
  card.tabIndex = 0;
  card.setAttribute("role", "button");
  const open = () => store.setCatalogueSelected({ listing });
  card.onclick = open;
  card.onkeydown = (event) => {
    // The button on it takes its own keys.
    if (event.target !== card) return;
    if (event.key === "Enter" || event.key === " ") {
      event.preventDefault();
      open();
    }
  };

  card.innerHTML = `
    <div class="art">
      ${placeholderArt(listing.key, listing.name)}
    </div>
    <div class="card-name"></div>
    <div class="meta"></div>
  `;
  // A game's own name, so never through innerHTML.
  card.querySelector<HTMLElement>(".card-name")!.textContent = listing.name;

  // A game played with a toy can't be played without figures on it, so
  // whether Omoio's menu for the toy works in this version is said on its
  // tile. A Skylanders game's answer is the portal menu's own, as before.
  const works = listing.portal_menu ?? listing.toy_menu;
  if (works !== null) {
    const menuNote = said(listing.portal_note ?? listing.toy_note ?? "");
    // A menu that is offered and still has a note is one nobody has tested.
    const mark = !works
      ? tag("badge warn", t("Not in Omoio yet"))
      : listing.advice?.badge
        ? tag(`badge ${listing.advice.tone}`, said(listing.advice.badge))
        : menuNote
          ? tag("badge", t("Not tested yet"))
          : tag("badge go", t("Works in Omoio"));
    const why = works && listing.advice?.badge ? said(listing.advice.problem || listing.advice.says) : menuNote;
    if (why) mark.title = why;
    card.querySelector<HTMLElement>(".art")!.appendChild(mark);
  }

  // Every release and its id is in the side panel.
  const meta = card.querySelector<HTMLElement>(".meta")!;
  meta.appendChild(tag("region", listing.console_name));
  if (listing.regions.length > 0) {
    const lead = listing.regions.includes(region) ? region : listing.regions[0];
    const more = listing.regions.length - 1;
    meta.appendChild(tag("region", more > 0 ? `${lead} +${more}` : lead));
  }
  if (listing.status.label) {
    meta.appendChild(tag(`status ${listing.status.tone} tiny`, said(listing.status.label)));
  }
  // Beside the list's rating, which stays. A tile has no room for all of it,
  // so the rest is the tag's title; the side panel says it in full.
  if (listing.tested) {
    const played = tag("status go tiny played", t("Played"));
    played.title = `${said(listing.tested.label)}. ${said(listing.tested.reason)}`;
    meta.appendChild(played);
  }

  if (covers) {
    // RAWG's art is wide, like the tile, so it fills it.
    const art = card.querySelector<HTMLElement>(".art")!;
    const show = (path: string) => {
      art.querySelector("svg")?.remove();
      art.insertAdjacentHTML("afterbegin", `<img src="${convertFileSrc(path)}" alt="">`);
    };
    const known = knownCover(listing.key);
    if (known) {
      show(known);
    } else {
      // After this tick, once the view is on screen, so a tile that is about
      // to be replaced by the next keystroke is never asked about.
      setTimeout(() => {
        void coverFor(listing.key, listing.name, listing.console, () => card.isConnected).then(
          (path) => {
            if (path && card.isConnected) show(path);
          }
        );
      }, 0);
    }
  }

  const action = document.createElement("button");
  action.className = "small-btn wide";
  if (listing.owned) {
    action.textContent = t("In your library");
    action.disabled = true;
  } else if (listing.releases.length > 0) {
    action.textContent = t("Add to library");
    const note = document.createElement("div");
    note.className = "note";
    note.setAttribute("role", "status");
    card.appendChild(note);
    action.onclick = async (event) => {
      event.stopPropagation();
      action.disabled = true;
      note.textContent = "";
      try {
        await addListing(listing);
        action.textContent = t("In your library");
      } catch (err) {
        note.textContent = typeof err === "string" ? err : t("Couldn't add that game.");
        action.disabled = false;
      }
    };
  } else {
    // Without a title id there is nothing to note it down by, so the way in
    // is its own files.
    action.textContent = t("Import game");
    action.onclick = (event) => {
      event.stopPropagation();
      openImportSheet();
    };
  }
  card.appendChild(action);

  return card;
}

/// Lists being downloaded, by console, so a view rebuilt halfway through shows
/// the same download instead of starting another.
const fetching = new Map<string, Promise<void>>();

/// Lists already fetched without being asked this run. One that fails or is
/// stopped waits for the button rather than trying again on every redraw.
const startedAlone = new Set<string>();

function fetchList(key: string, console?: Console): Promise<void> {
  const job = refreshCompatibility(console)
    .finally(() => fetching.delete(key))
    .then(() => {
      drawn = null;
      store.redraw();
    });
  fetching.set(key, job);
  return job;
}

/// Downloads compatibility lists, with progress and a way to stop, since the
/// biggest takes around twenty seconds. With `start`, a list that is not here
/// is fetched without waiting for the button.
function listGetter(label: string, console?: Console, start = false): HTMLElement {
  const box = document.createElement("div");
  box.className = "list-getter";

  const get = document.createElement("button");
  get.className = "small-btn";
  get.textContent = label;

  const bar = document.createElement("div");
  bar.className = "progress-row gone";
  bar.innerHTML = `
    <div class="progress-label"><span>${t("Getting the list…")}</span><span class="pct"></span></div>
    <div class="progress"><div class="progress-fill" style="width:0%"></div></div>
  `;
  const fill = bar.querySelector<HTMLElement>(".progress-fill")!;
  const pct = bar.querySelector<HTMLElement>(".pct")!;

  const stop = document.createElement("button");
  stop.className = "link-btn gone";
  stop.textContent = t("Stop");
  stop.onclick = () => void cancelCompatibility();

  function watch(job: Promise<void>) {
    get.classList.add("gone");
    bar.classList.remove("gone");
    stop.classList.remove("gone");
    const unlisten = onCompatProgress((progress) => {
      const done =
        progress.total > 0 ? Math.min(100, Math.round((progress.bytes / progress.total) * 100)) : 0;
      fill.style.width = `${done}%`;
      pct.textContent = t("{done}%", { done });
    });
    void job
      .catch((err: unknown) => {
        bar.classList.add("gone");
        stop.classList.add("gone");
        get.classList.remove("gone");
        get.textContent = err === "cancelled" ? label : t("Couldn't get it. Try again");
      })
      .finally(() => void unlisten.then((stopListening) => stopListening()));
  }

  const key = console ?? "every";
  get.onclick = () => watch(fetchList(key, console));
  const running = fetching.get(key);
  if (running) {
    watch(running);
  } else if (start && !startedAlone.has(key)) {
    startedAlone.add(key);
    watch(fetchList(key, console));
  }

  box.append(get, bar, stop);
  return box;
}

/// The page on screen and what it was drawn from.
let drawn: { from: unknown[]; view: View } | null = null;
/// What was asked for last. The answers can come in another order.
let asked: unknown[] = [];

/// The page as it is while only the game open at the side changes, so the
/// tiles keep their scroll and their focus.
export async function renderCatalogue(): Promise<View> {
  const { catalogueQuery, catalogueFilter, games } = store.get();
  const from = [catalogueQuery, catalogueFilter, games];
  if (drawn?.view.content.isConnected && from.every((input, at) => input === drawn!.from[at])) {
    markPicked(drawn.view.content);
    return drawn.view;
  }
  asked = from;
  const view = await drawCatalogue();
  // The page leaves an answer that came late alone, and so must this.
  if (asked === from) drawn = { from, view };
  return view;
}

/// The open panel's listing was read when it was picked, and the game can
/// have come in since. Only the backend knows a game by its name, where the
/// list has no ids.
function refreshPicked(shown: Listing[]): void {
  const picked = store.get().catalogueSelected?.listing;
  const listing = shown.find(({ key }) => key === picked?.key);
  if (picked && listing && listing.owned && !picked.owned) store.setCatalogueSelected({ listing });
}

/// The tiles are laid out anew as the panel opens and closes, which can take
/// the picked one off the screen. Closing it goes back to that tile, unless
/// the focus has gone somewhere else.
function markPicked(content: HTMLElement): void {
  const picked = store.get().catalogueSelected?.listing.key;
  const last = content.querySelector<HTMLElement>(".card.on");
  if (last?.dataset.key === picked) return;
  last?.classList.remove("on");
  if (picked) {
    const card = content.querySelector(`.card[data-key="${CSS.escape(picked)}"]`);
    card?.classList.add("on");
    card?.scrollIntoView({ block: "nearest" });
  } else {
    last?.scrollIntoView({ block: "nearest" });
    if (document.activeElement === document.body || document.activeElement?.closest(".detail")) last?.focus();
  }
}

async function drawCatalogue(): Promise<View> {
  const { catalogueQuery, catalogueFilter: choice } = store.get();
  const query = catalogueQuery ?? "";
  const [view, settings] = await Promise.all([
    catalogue({
      query,
      console: choice.console,
      region: choice.region,
      runs: choice.runs,
      hide_demos: choice.hideDemos,
      sort: choice.sort,
      limit: choice.limit,
    }),
    getSettings(),
  ]);
  offerConsoles(view.consoles);
  refreshPicked(view.shown);
  const covers = settings.covers && Boolean(settings.rawg_key);

  if (!view.have_list) {
    const content = emptyState(
      t("No list yet"),
      t("The catalogue comes from each emulator's compatibility list. Omoio fetches them by itself, and after that it works offline.")
    );
    content.appendChild(listGetter(t("Get the lists"), undefined, true));
    return { title: t("Catalogue"), subtitle: t("Nothing to browse yet"), content };
  }

  const content = document.createElement("div");

  // A console whose list is not here yet is said plainly, rather than looking
  // like a console with no games.
  const waitingFor = view.missing.filter((console) => !choice.console || choice.console === console);
  for (const console of waitingFor) {
    const name = view.consoles.find((c) => c.console === console)?.name ?? "";
    const row = document.createElement("div");
    row.className = "missing-row";
    row.append(
      tag("missing-text", t("{name} games aren't in the catalogue yet.", { name })),
      listGetter(t("Get the {name} list", { name }), console, true)
    );
    content.appendChild(row);
  }

  if (view.shown.length === 0) {
    if (waitingFor.length === 0) {
      const narrowed = choice.console || choice.region || choice.runs || choice.hideDemos;
      const none = query
        ? emptyState(t("No games match \"{query}\"", { query }), narrowed ? t("Try a different name, or clear the filters.") : t("Try a different name or title ID."))
        : emptyState(t("No games match these filters"), t("Clear them to see every game."));
      if (narrowed) {
        const clear = document.createElement("button");
        clear.className = "btn";
        clear.textContent = t("Clear filters");
        clear.onclick = () => store.setCatalogueFilter(NO_FILTER);
        none.append(clear);
      }
      content.append(none);
    }
    return { title: t("Catalogue"), subtitle: t("No matches"), content };
  }

  const grid = document.createElement("div");
  grid.className = "grid";
  const picked = store.get().catalogueSelected?.listing.key;
  for (const listing of view.shown) {
    grid.appendChild(card(listing, covers, choice.region, listing.key === picked));
  }
  content.appendChild(grid);

  if (view.total > view.shown.length) {
    const row = document.createElement("div");
    row.className = "more-row";
    const more = document.createElement("button");
    more.className = "small-btn";
    more.textContent = t("Show {min} more", { min: Math.min(CATALOGUE_PAGE, view.total - view.shown.length) });
    more.onclick = () => {
      // The next Tab goes to the first of the new ones.
      (grid.lastElementChild as HTMLElement).focus({ preventScroll: true });
      store.setCatalogueFilter({ limit: choice.limit + CATALOGUE_PAGE });
    };
    row.appendChild(more);
    content.appendChild(row);
  }

  const credits = document.createElement("div");
  credits.className = "credits";
  for (const source of view.sources) {
    const link = document.createElement("button");
    link.className = "link-btn";
    link.textContent = said(source.label);
    link.onclick = () => void openUrl(source.url);
    credits.appendChild(link);
  }
  if (covers) credits.appendChild(rawgCredit());
  content.appendChild(credits);

  const subtitle =
    view.total > view.shown.length
      ? t("{n} of {all}", { n: view.shown.length, all: view.total.toLocaleString(locale) })
      : plural(view.total, "1 game", "{n} games");

  return { title: t("Catalogue"), subtitle, content };
}
