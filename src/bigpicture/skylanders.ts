import { convertFileSrc } from "@tauri-apps/api/core";
import { figureChange, figureCopies, restoreFigure, skylandersCollection, usedSkylanders, type ChangedFigure, type FigureChange, type FigureRefused, type SkylandersCollection, type UsedSkylander } from "../api";
import { aboutCopies } from "../components/earlierCopies";
import { asItWasText, changedText, changeLabel, copyText } from "../components/figureEditor";
import { upgradePath } from "../components/upgradePath";
import { image } from "../menu/dom";
import { momentText, playTimeText } from "../playTime";
import {
  CLASS_NAMES,
  NO_SKYLANDERS,
  SKYLANDER_GAMES,
  SKYLANDER_SORTS,
  SKYLANDERS_UNREAD,
  skylanderElement,
  skylanderFacts,
  skylanderNote,
  skylanderPicture,
  sortSkylanders,
  type SkylanderSort,
} from "../skylanders";
import { store } from "../state";
import { changeScreen } from "./changeFigure";
import { readThings, thingsRow, type Things } from "./finds";
import { upgradesScreen } from "./upgrades";
import { h, listPage, navButton, row, type Kit, type Screen } from "./kit";
import { locale, parts, t } from "../language";

/// The Skylanders the player has used, and each one's own page.

export function skylandersScreen(kit: Kit, cap: (input: string) => string): Screen {
  let all: UsedSkylander[] | null = null;
  /// How many of the Skylanders in the newest of the player's games, which
  /// takes those of the older ones too, have been used.
  let count: SkylandersCollection["used"][number] | undefined;
  /// The hats, trinkets and Legendary Treasures, null until they are read.
  let things: Things | null = null;
  let state: "" | "reading" | "failed" = "";
  let sort: SkylanderSort = "time";

  const show = (next: SkylanderSort) => {
    sort = next;
    screen.left = undefined;
    kit.redraw(screen);
  };

  const find = async () => {
    state = "reading";
    let games: SkylandersCollection["games"] = [];
    try {
      const [used, collection] = await Promise.all([usedSkylanders(), skylandersCollection().catch(() => null)]);
      all = used;
      count = collection?.used.slice(-1)[0];
      games = collection?.games ?? [];
      state = "";
    } catch {
      state = "failed";
    }
    kit.redraw(screen);
    if (!all) return;
    // On their own, since they can wait for a drive that sleeps.
    things = await readThings(all, games);
    kit.redraw(screen);
  };

  /// After one of them was changed, from its own page.
  const again = async () => {
    all = await usedSkylanders().catch(() => all ?? []);
    if (things) things = { ...things, used: all };
    return all;
  };

  const most = () => {
    const best = all && sortSkylanders(all, "time")[0];
    return best?.seconds ? best : null;
  };

  const screen: Screen = {
    section: "home",
    first: () => (!all?.length ? "sky:none" : most() ? "sky:most" : `sky:${sortSkylanders(all, sort)[0].file}`),
    draw() {
      const { page, list } = listPage("", "Skylanders");
      if (state === "failed") {
        list.append(row("sky:none", SKYLANDERS_UNREAD, t("Try again"), () => void find()));
        return page;
      }
      if (!all) {
        if (!state) void find();
        list.append(h("div", "bp-quiet", t("Reading…")));
        return page;
      }
      const added = h("p", "bp-quiet", t("Figure files are added on the desktop."));
      const more = things && thingsRow(things, { kit, cap, open: (figure) => kit.open(skylanderScreen(kit, figure, again)) });
      if (more) list.before(more);
      if (all.length === 0) {
        list.append(row("sky:none", NO_SKYLANDERS[0], "", undefined, NO_SKYLANDERS[1]), added);
        return page;
      }
      const tabs = h("div", "bp-tabs");
      tabs.innerHTML = cap("LB");
      for (const [id, label] of SKYLANDER_SORTS) {
        const tab = h("button", `bp-tab${id === sort ? " on" : ""}`, label);
        tab.tabIndex = -1;
        tab.onclick = () => show(id);
        tabs.append(tab);
      }
      tabs.insertAdjacentHTML("beforeend", cap("RB"));
      const head = page.querySelector(".bp-listpage-head")!;
      head.classList.add("bp-library-head");
      head.append(h("span", "bp-count", count ? t("{used} of the {count} in {game} used", { used: count.used, count: count.of, game: SKYLANDER_GAMES[count.game] }) : t("{n} used", { n: all.length })), tabs);

      const grid = h("div", "bp-figs");
      const open = (figure: UsedSkylander) => kit.open(skylanderScreen(kit, figure, again));
      grid.append(...sortSkylanders(all, sort).map((figure) => tile(figure, open)));
      const best = most();
      list.replaceWith(...(best ? [hero(best, open)] : []), grid, added);
      return page;
    },
    tab(step) {
      if (!all?.length) return;
      const at = SKYLANDER_SORTS.findIndex(([id]) => id === sort);
      show(SKYLANDER_SORTS[(at + step + SKYLANDER_SORTS.length) % SKYLANDER_SORTS.length][0]);
    },
    tabName: () => (all?.length ? t("Sort") : null),
  };
  return screen;
}

type Open = (figure: UsedSkylander) => void;

function opens(className: string, key: string, figure: UsedSkylander, open: Open): HTMLButtonElement {
  const made = navButton(`${className} tint-${figure.element ?? "none"}`, key, () => open(figure), "sky");
  made.dataset.hint = t("Open");
  return made;
}

function tile(figure: UsedSkylander, open: Open): HTMLElement {
  const made = opens("bp-fig", `sky:${figure.file}`, figure, open);
  const far = [figure.level === null ? "" : t("Level {level}", { level: figure.level }), figure.seconds === null ? "" : playTimeText(figure.seconds)];
  made.append(skylanderPicture(figure), h("span", "bp-tile-name", figure.name), h("span", "bp-tile-meta", far.filter(Boolean).join(" · ")));
  return made;
}

/// The Skylander played the most, over everything else as on the desktop.
function hero(figure: UsedSkylander, open: Open): HTMLElement {
  const made = opens("bp-fig-hero", "sky:most", figure, open);
  const words = h("span", "bp-fig-hero-words");
  words.append(h("span", "bp-fig-label", t("Most played ## over one Skylander")), h("span", "bp-spot-title", figure.nickname ?? figure.name), skylanderElement(figure), stats(figure));
  made.append(words, skylanderPicture(figure));
  return made;
}

function stats(figure: UsedSkylander): HTMLElement {
  const made = h("span", "bp-fig-stats");
  const bold = (value: string | number) => h("b", "", String(value));
  for (const pieces of <((string | Node)[] | false | null | 0)[]>[
    figure.seconds !== null && parts("{time} played", { time: bold(playTimeText(figure.seconds)) }),
    figure.level && parts("Level {level}", { level: bold(figure.level) }),
    figure.gold && parts("{gold} gold", { gold: bold(figure.gold.toLocaleString(locale)) }),
  ]) {
    if (!pieces) continue;
    const one = h("span");
    one.append(...pieces.map((piece) => (typeof piece === "string" ? piece.trim() : piece)));
    made.append(one);
  }
  return made;
}

/// `again` reads every Skylander anew, after this one was changed.
function skylanderScreen(kit: Kit, first: UsedSkylander, again: () => Promise<UsedSkylander[]>): Screen {
  let figure = first;
  /// Whether it can be changed, null for one that can't be at all.
  let change: Pick<FigureChange, "blocked"> | null = null;
  /// The game that ran when that was asked.
  let askedIn: string | null | undefined;
  /// What was done to it, and the copy it was before.
  let told: { text: string; undo?: ChangedFigure } | null = null;

  const ask = async () => {
    askedIn = store.get().playing?.title_id ?? null;
    change = await figureChange(figure.file).catch((err: Partial<FigureRefused>) => ({ blocked: err?.said ?? t("Couldn't look at that figure. Close it and try again.") }));
    kit.redraw(screen);
  };

  const changed = async (text: string, undo?: ChangedFigure) => {
    told = { text, undo };
    figure = (await again()).find(({ file }) => file === figure.file) ?? figure;
    screen.left = "change";
    await ask();
  };

  const putBack = async (copy: string, text: string, left?: string) => {
    try {
      await restoreFigure(figure.file, copy, left);
      await changed(text);
    } catch (err) {
      const why = typeof err === "string" ? err : t("Couldn't put that copy back.");
      // It may have been played since, so it is shown as it is now.
      if (left) await changed(why, told?.undo);
      else kit.say(why);
    }
  };

  const pickCopy = async () => {
    const { name, file } = figure;
    const copies = await figureCopies(file).catch((err: unknown) => (typeof err === "string" ? err : t("Couldn't find that figure's copies.")));
    if (typeof copies === "string") return kit.say(copies);
    const title = t("Earlier copies of {name}", { name });
    if (copies.length === 0) return kit.ask({ title: t("No earlier copies of {name}", { name }), text: aboutCopies, confirm: t("Close") });
    const picked = await kit.pick(title, copies.map((copy) => ({ value: copy.path, label: momentText(copy.taken), about: copyText(copy) })), "", aboutCopies);
    if (!picked) return;
    kit.ask({
      title: t("Replace {name}?", { name }),
      text: t("The one you have now is kept as a copy."),
      confirm: t("Put it back"),
      run: () => void putBack(picked, t("{name} is back as it was then. The one you had is the newest copy.", { name })),
    });
  };

  const openChange = () => {
    const page = changeScreen(kit, figure, {
      saved: (done) => void (done && changed(changedText(figure.name), done)),
      putBack: () => void changed(asItWasText(figure.name)),
      openCopies: () => void pickCopy(),
      refused() {
        told = null;
        void ask();
      },
    });
    kit.open(page);
  };

  const screen: Screen = {
    section: "home",
    first: () => (upgradePath(figure) ? "upgrades" : "copies"),
    draw() {
      if (askedIn !== (store.get().playing?.title_id ?? null)) void ask();
      const facts = skylanderFacts(figure).filter(([label]) => ![t("Level"), t("Gold"), t("Time played")].includes(label));
      const path = upgradePath(figure);
      const page = h("div", `bp-screen bp-scroll bp-figure tint-${figure.element ?? "none"}`);
      const side = h("div", "bp-figure-side");
      const about = skylanderElement(figure);
      if (figure.class) about.append(h("span", "bp-figure-class", CLASS_NAMES[figure.class]));
      side.append(h("div", "bp-listpage-over", "Skylanders"), h("h1", "bp-page-title", figure.name), about, stats(figure));
      const note = told?.text ?? change?.blocked ?? skylanderNote(figure);
      if (note) {
        const line = h("p", "bp-list-note", note);
        line.setAttribute("role", "status");
        side.append(line);
      }
      if (path) side.append(path);
      const actions = h("div", "bp-figure-actions");
      const { undo } = told ?? {};
      if (undo) {
        const back = navButton("bp-btn", "undo", () => void putBack(undo.copy, asItWasText(figure.name), undo.sum));
        back.textContent = t("Undo");
        actions.append(back);
      }
      if (path) {
        const open = navButton("bp-btn", "upgrades", () => kit.open(upgradesScreen(kit, figure)));
        open.textContent = t("Show upgrades");
        open.dataset.hint = t("Open");
        actions.append(open);
      }
      if (change) {
        const { blocked } = change;
        const open = navButton("bp-btn", "change", openChange);
        open.textContent = changeLabel(figure);
        open.dataset.hint = t("Open");
        if (blocked) {
          open.setAttribute("aria-disabled", "true");
          // A visit to a friend's game ends with this page still up.
          open.onclick = () => void ask().then(() => change?.blocked && kit.say(change.blocked));
        }
        actions.append(open);
      }
      if (actions.childElementCount > 0) side.append(actions);
      const list = h("div", "bp-list");
      list.append(
        ...facts.map(([label, value, more, picture]) => {
          const line = row(`fact:${label}`, label, value, undefined, more);
          if (picture) {
            const art = h("span", "bp-row-art");
            const shown = image(convertFileSrc(picture));
            shown.onerror = () => art.remove();
            art.append(shown);
            line.prepend(art);
          }
          return line;
        }),
        row("copies", t("Earlier copies"), "", () => void pickCopy(), t("Go back to how it was before."))
      );
      side.append(list);
      page.append(skylanderPicture(figure), side);
      return page;
    },
  };
  return screen;
}
