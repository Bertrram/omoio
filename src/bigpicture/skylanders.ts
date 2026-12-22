import { usedSkylanders, type UsedSkylander } from "../api";
import { playTimeText } from "../playTime";
import {
  NO_SKYLANDERS,
  SKYLANDER_SORTS,
  skylanderElement,
  skylanderFacts,
  skylanderNote,
  skylanderPicture,
  skylanderUpgrades,
  sortSkylanders,
  type SkylanderSort,
} from "../skylanders";
import { h, heading, listPage, row, type Kit, type Screen } from "./kit";

/// The Skylanders the player has used, and each one's own page.

export function skylandersScreen(kit: Kit, cap: (input: string) => string): Screen {
  let all: UsedSkylander[] | null = null;
  let asked = false;
  let sort: SkylanderSort = "time";

  const show = (next: SkylanderSort) => {
    sort = next;
    screen.left = undefined;
    kit.redraw(screen);
  };

  const screen: Screen = {
    section: "home",
    first: () => (all?.length ? `sky:${sortSkylanders(all, sort)[0].name}` : "sky:none"),
    draw() {
      const { page, list } = listPage("", "Skylanders");
      if (!all) {
        if (!asked) {
          asked = true;
          usedSkylanders()
            .catch((): UsedSkylander[] => [])
            .then((found) => {
              all = found;
              kit.redraw(screen);
            });
        }
        list.append(h("div", "bp-quiet", "Reading…"));
        return page;
      }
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
      page.querySelector(".bp-listpage-head")!.append(tabs);
      for (const figure of sortSkylanders(all, sort)) {
        const line = row(
          `sky:${figure.name}`,
          figure.name,
          [figure.level === null ? "" : `Level ${figure.level}`, figure.seconds === null ? "" : playTimeText(figure.seconds)]
            .filter(Boolean)
            .join(" · "),
          () => kit.open(skylanderScreen(figure))
        );
        line.classList.add("sky");
        line.dataset.hint = "Open";
        line.querySelector(".bp-row-words")!.append(skylanderElement(figure));
        line.prepend(skylanderPicture(figure));
        list.append(line);
      }
      return page;
    },
    tab(step) {
      if (!all?.length) return;
      const at = SKYLANDER_SORTS.findIndex(([id]) => id === sort);
      show(SKYLANDER_SORTS[(at + step + SKYLANDER_SORTS.length) % SKYLANDER_SORTS.length][0]);
    },
    tabName: () => (all?.length ? "Sort" : null),
  };
  return screen;
}

function skylanderScreen(figure: UsedSkylander): Screen {
  const facts = skylanderFacts(figure);
  const upgrades = skylanderUpgrades(figure);
  return {
    section: "home",
    first: () => `fact:${[...facts, ...upgrades][0]?.[0]}`,
    draw() {
      const { page, list } = listPage("Skylanders", figure.name);
      const head = page.querySelector<HTMLElement>(".bp-listpage-head")!;
      head.classList.add("sky");
      head.prepend(skylanderPicture(figure));
      head.append(skylanderElement(figure));
      const note = skylanderNote(figure);
      if (note) list.append(h("p", "bp-list-note", note));
      list.append(...facts.map(([label, value]) => row(`fact:${label}`, label, value)));
      if (upgrades.length > 0) {
        list.append(heading("Upgrades"), ...upgrades.map(([label, value]) => row(`fact:${label}`, label, value)));
      }
      return page;
    },
  };
}
