import { slowChange, slowSteps, type Game, type Slow, type SlowRow } from "../api";
import { store } from "../state";
import { h, listPage, row, type Kit, type Screen, type Section } from "./kit";
import { gameOptionsScreen } from "./settings";
import { t } from "../language";

/// "Runs slowly?" as a list for the pad. The same rows as on the desktop
/// (components/slowSheet.ts), from the same answer.
export function slowScreen(kit: Kit, game: Game, section: Section, openGame: (titleId: string) => void): Screen {
  let slow: Slow | null = null;
  let failed = "";
  let busy = false;

  function read(): void {
    if (busy) return;
    busy = true;
    slowSteps(game.title_id)
      .then((found) => {
        slow = found;
      })
      .catch((err) => {
        failed = typeof err === "string" ? err : t("Couldn't read this game's settings.");
      })
      .finally(() => {
        busy = false;
        kit.redraw(screen);
      });
  }

  async function press({ id, opens }: SlowRow): Promise<void> {
    if (opens && opens !== "settings") return openGame(opens);
    if (opens) {
      // Read again on the way back, since the settings may have changed.
      slow = null;
      return kit.open(gameOptionsScreen(kit, game, section));
    }
    if (busy) return;
    busy = true;
    try {
      slow = await slowChange(game.title_id, id);
      if (slow.said) kit.say(slow.said);
    } catch (err) {
      kit.say(typeof err === "string" ? err : t("Couldn't change that. Try again."));
    }
    busy = false;
    kit.redraw(screen);
  }

  const screen: Screen = {
    section,
    first: () => {
      const found = slow?.rows.find((each) => each.button) ?? slow?.rows[0];
      return `slow:${found?.id ?? "none"}`;
    },
    draw() {
      const { page, list } = listPage(game.title, t("Runs slowly?"));
      if (failed) {
        list.append(row("slow:none", failed, ""));
        return page;
      }
      if (!slow) {
        read();
        list.append(h("div", "bp-quiet", t("Looking at this game…")));
        return page;
      }
      if (store.get().playing?.title_id === game.title_id) {
        list.append(h("p", "bp-list-note", t("Changes take effect the next time the game starts.")));
      }
      list.append(h("p", "bp-list-note", t("Try one thing, play for a while, and come back if it didn't help.")));
      list.append(row("slow:stutters", t("Short stutters"), "", undefined, slow.about));
      for (const each of slow.rows) {
        const line = row(`slow:${each.id}`, each.name, each.now || each.button, each.button ? () => void press(each) : undefined, each.text);
        // The button bar says what A does here.
        if (each.button) line.dataset.hint = each.button;
        list.append(line);
      }
      if (slow.note) list.append(row("slow:none", slow.note, ""));
      return page;
    },
  };
  return screen;
}
