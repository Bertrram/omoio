import { convertFileSrc } from "@tauri-apps/api/core";
import { skylandersCollection, usedSkylanders, type SkylandersCollection, type UsedSkylander } from "../api";
import { upgradePath } from "../components/upgradePath";
import { image } from "../menu/dom";
import { playTimeText } from "../playTime";
import {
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

  const most = () => {
    const best = all && sortSkylanders(all, "time")[0];
    return best?.seconds ? best : null;
  };

  const screen: Screen = {
    section: "home",
    first: () => (!all?.length ? "sky:none" : most() ? "sky:most" : `sky:${sortSkylanders(all, sort)[0].name}`),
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
      const more = things && thingsRow(things, { kit, cap, open: (figure) => kit.open(skylanderScreen(kit, figure)) });
      if (more) list.before(more);
      if (all.length === 0) {
        list.append(row("sky:none", NO_SKYLANDERS[0], "", undefined, NO_SKYLANDERS[1]));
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
      grid.append(...sortSkylanders(all, sort).map((figure) => tile(kit, figure)));
      const best = most();
      list.replaceWith(...(best ? [hero(kit, best)] : []), grid);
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

function opens(className: string, key: string, kit: Kit, figure: UsedSkylander): HTMLButtonElement {
  const made = navButton(`${className} tint-${figure.element ?? "none"}`, key, () => kit.open(skylanderScreen(kit, figure)), "sky");
  made.dataset.hint = t("Open");
  return made;
}

function tile(kit: Kit, figure: UsedSkylander): HTMLElement {
  const made = opens("bp-fig", `sky:${figure.name}`, kit, figure);
  const far = [figure.level === null ? "" : t("Level {level}", { level: figure.level }), figure.seconds === null ? "" : playTimeText(figure.seconds)];
  made.append(skylanderPicture(figure), h("span", "bp-tile-name", figure.name), h("span", "bp-tile-meta", far.filter(Boolean).join(" · ")));
  return made;
}

/// The Skylander played the most, over everything else as on the desktop.
function hero(kit: Kit, figure: UsedSkylander): HTMLElement {
  const made = opens("bp-fig-hero", "sky:most", kit, figure);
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

function skylanderScreen(kit: Kit, figure: UsedSkylander): Screen {
  const facts = skylanderFacts(figure).filter(([label]) => ![t("Level"), t("Gold"), t("Time played")].includes(label));
  const path = upgradePath(figure);
  return {
    section: "home",
    first: () => (path ? "upgrades" : facts[0] && `fact:${facts[0][0]}`),
    draw() {
      const page = h("div", `bp-screen bp-scroll bp-figure tint-${figure.element ?? "none"}`);
      const side = h("div", "bp-figure-side");
      side.append(h("div", "bp-listpage-over", "Skylanders"), h("h1", "bp-page-title", figure.name), skylanderElement(figure), stats(figure));
      const note = skylanderNote(figure);
      if (note) side.append(h("p", "bp-list-note", note));
      if (path) {
        const open = navButton("bp-btn", "upgrades", () => kit.open(upgradesScreen(kit, figure)));
        open.textContent = t("Show upgrades");
        open.dataset.hint = t("Open");
        side.append(path, open);
      }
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
        })
      );
      side.append(list);
      page.append(skylanderPicture(figure), side);
      return page;
    },
  };
}
