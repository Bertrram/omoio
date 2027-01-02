import type { UsedSkylander } from "../api";
import { findUpgrades, onlyNumbered, upgradeLanded, upgradesPage, type Found } from "../components/upgrades";
import { h, type Kit, type Screen } from "./kit";
import { t } from "../language";

/// A Skylander's upgrades across the screen, opened from its own page and
/// used with the pad.
export function upgradesScreen(kit: Kit, figure: UsedSkylander): Screen {
  let found: Found | null = null;
  const find = () =>
    void findUpgrades(figure).then((read) => {
      found = read;
      kit.redraw(screen);
    });
  const screen: Screen = {
    section: "home",
    // While they are only numbered, getting their names comes first.
    first: () => (found?.known.read_from && onlyNumbered(found.known) ? "upgrade:get" : "upgrade:basic::1"),
    draw() {
      const page = h("div", "bp-screen bp-scroll bp-listpage");
      if (found) page.append(upgradesPage(found, find, true));
      else page.append(h("div", "bp-quiet", t("Reading…")));
      return page;
    },
    landed: upgradeLanded,
  };
  find();
  return screen;
}
