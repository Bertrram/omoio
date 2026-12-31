/// Games being started. Until the emulator runs, the backend knows of no
/// game, so what must not come between Play and the game asks here.
let underWay = 0;
const before = new Set<() => void>();

/// Calls `then` as each start begins, for work that has to make way for it.
export function beforeStart(then: () => void): void {
  before.add(then);
}

/// Runs what a press on Play sets off, from the checks before the start to
/// the moment the backend knows the game as running.
export async function whileStarting<T>(run: () => Promise<T>): Promise<T> {
  underWay += 1;
  for (const then of before) then();
  try {
    return await run();
  } finally {
    underWay -= 1;
  }
}

export function isStarting(): boolean {
  return underWay > 0;
}

/// Whether a start is under way, or waits for its player's answer to
/// something on screen, which is marked with `data-start-waits`. A game's
/// page and the library keep what they held when hidden.
export function startWaits(): boolean {
  if (isStarting()) return true;
  const marked = document.querySelectorAll("[data-start-waits]");
  return [...marked].some((element) => !element.closest(".gone"));
}
