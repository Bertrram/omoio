import { getSettings, setOwnFiguresOnly } from "../api";
import { t } from "../language";
import { notify, problem } from "./notices";

/// Whether the portal menu keeps to the figures made for the game being
/// played, and has the earlier games' in a tab of their own.
export let ownFiguresOnly = false;

/// Read each time the menu opens: it can be switched in Omoio's window too.
export async function readOwnFigures(): Promise<void> {
  ownFiguresOnly = await getSettings().then((settings) => settings.own_figures_only, () => ownFiguresOnly);
}

/// The switch as a row of the menus' View sheet.
export function ownFiguresRow(redraw: () => void) {
  return {
    label: t("Only the game's own figures"),
    value: () => (ownFiguresOnly ? t("On") : t("Off")),
    async press() {
      try {
        await setOwnFiguresOnly(!ownFiguresOnly);
        ownFiguresOnly = !ownFiguresOnly;
        redraw();
      } catch (err) {
        notify(problem(err, t("Couldn't save that. Try again.")));
      }
    },
  };
}
