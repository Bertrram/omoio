import type { FigureCopy } from "../api";
import { ask } from "./ask";
import { locale, t } from "../language";

/// The box a player picks an earlier copy of a saved figure in, over the
/// Skylanders menu, for a figure that has lost what it earned.

/// Opens the box on the copies of the figure called `name`, newest first,
/// and gives the one chosen, or `null`.
export async function chooseCopy(name: string, copies: FigureCopy[]): Promise<FigureCopy | null> {
  const picked = await ask(
    t("Put back an earlier copy of {name}", { name }),
    t("Omoio kept these before the figure went on the portal, or before you changed it. The figure as it is now is kept too."),
    copies.map((copy) => when(copy.taken)),
    t("Put this copy back"),
  );
  return picked === null ? null : copies[picked];
}

function when(seconds: number): string {
  return new Date(seconds * 1000).toLocaleString(locale, {
    weekday: "short",
    day: "numeric",
    month: "long",
    hour: "2-digit",
    minute: "2-digit",
    second: "2-digit",
  });
}
