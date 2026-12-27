import { getSettings, setHideSpecialEditions, setOwnFiguresOnly } from "../api";
import { t } from "../language";
import { notify, problem } from "./notices";

/// Whether the portal menu keeps to the figures made for the game being
/// played, and has the earlier games' in a tab of their own.
export let ownFiguresOnly = false;

/// Whether it leaves out the special editions the player hasn't saved.
export let noSpecialEditions = false;

/// Read each time the menu opens: they can be switched in Omoio's window too.
export async function readFigureChoices(): Promise<void> {
  try {
    const settings = await getSettings();
    ownFiguresOnly = settings.own_figures_only;
    noSpecialEditions = settings.hide_special_editions;
  } catch {
    // As they were.
  }
}

/// A switch as a row of the menus' View sheet.
function row(label: string, on: () => boolean, save: (on: boolean) => Promise<void>, redraw: () => void) {
  return {
    label,
    value: () => (on() ? t("On") : t("Off")),
    async press() {
      try {
        await save(!on());
        redraw();
      } catch (err) {
        notify(problem(err, t("Couldn't save that. Try again.")));
      }
    },
  };
}

export function ownFiguresRow(redraw: () => void) {
  const save = async (on: boolean) => {
    await setOwnFiguresOnly(on);
    ownFiguresOnly = on;
  };
  return row(t("Only the game's own figures"), () => ownFiguresOnly, save, redraw);
}

export function specialEditionsRow(redraw: () => void) {
  const save = async (on: boolean) => {
    await setHideSpecialEditions(on);
    noSpecialEditions = on;
  };
  return row(t("Hide special editions"), () => noSpecialEditions, save, redraw);
}
