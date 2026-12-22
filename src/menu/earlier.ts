import type { FigureCopy } from "../api";
import { ask } from "./ask";

/// The box a player picks an earlier copy of a saved figure in, over the
/// Skylanders menu, for a figure that has lost what it earned.

/// Opens the box on the copies of the figure called `name`, newest first,
/// and gives the one chosen, or `null`.
export async function chooseCopy(name: string, copies: FigureCopy[]): Promise<FigureCopy | null> {
  const picked = await ask(
    `Put back an earlier copy of ${name}`,
    "Omoio kept these before the figure went on the portal. The figure as it is now is kept too.",
    copies.map((copy) => when(copy.taken)),
    "Put this copy back",
  );
  return picked === null ? null : copies[picked];
}

function when(seconds: number): string {
  return new Date(seconds * 1000).toLocaleString(undefined, {
    weekday: "short",
    day: "numeric",
    month: "long",
    hour: "2-digit",
    minute: "2-digit",
    second: "2-digit",
  });
}
