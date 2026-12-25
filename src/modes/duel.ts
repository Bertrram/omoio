import { convertFileSrc } from "@tauri-apps/api/core";
import { coopDuel, coopDuelPutOn, coopState, onCoop, runPictures } from "../api";
import { asked, DUEL_LINE, duelPage, FORMATS, type DuelPage } from "../coop/toyDuel";
import type { CoopState } from "../coop/types";
import { friendName } from "../coop/words";
import { lines } from "../components/icons";
import { ask } from "../menu/ask";
import { frame, host, page, turnTo, type Page } from "./host";
import { t } from "../language";

/// A duel with the friend who plays along, in the game modes' tab: its row,
/// and its page over the menu.

let state: CoopState | null = null;
let up: { page: Page; duel: DuelPage } | null = null;

export async function loadDuel() {
  state = await coopState().catch(() => null);
}

/// Whether the menu is to open on the duel.
export function duelWaits(): boolean {
  return Boolean(state?.duel);
}

/// The row for a duel, or none where there is nobody to have one with.
export function duelRow() {
  if (!state || !(state.duels || state.duel) || state.step !== "playing") return [];
  const name = friendName(state);
  const line = state.duel ? (asked(state.duel, name) ?? t("It is on.")) : DUEL_LINE;
  return [{ words: t("Duel with {name}", { name }), line, mark: lines("swords"), press: openDuel }];
}

async function openDuel() {
  if (!state) return;
  if (!state.duel) {
    const name = friendName(state);
    const picked = await ask(t("Duel with {name}", { name }), null, FORMATS.map(({ line }) => line), t("Offer it"));
    if (picked === null) return;
    await coopDuel({ start: FORMATS[picked].format });
    await loadDuel();
  }
  showDuel();
}

export function showDuel() {
  if (!state?.duel || up) return;
  const name = friendName(state);
  const { element, middle, hints } = frame(t("Duel with {name}", { name }), "modes-duel");
  const duel = duelPage(state.duel, name, {
    press: coopDuel,
    putOn: coopDuelPutOn,
    async pictures(cards) {
      const found = await runPictures(cards.map(({ id, bottom }) => ({ id, bottom, seat: null })));
      return found.map((layers) => layers.map(({ file }) => convertFileSrc(file)).reverse());
    },
    play: host.close,
    close: () => turnTo(null),
  });
  middle.append(duel.box);
  const made: Page = {
    element,
    press: (input) => (input === "East" ? turnTo(null) : duel.press(input)),
    refresh: () => hints([["South", t("Choose")], ["East", t("Menu")]]),
    left: () => (up = null),
  };
  up = { page: made, duel };
  turnTo(made);
}

void onCoop((now) => {
  const before = state;
  state = now;
  if (up && page === up.page) {
    if (!now.duel) turnTo(null);
    else {
      // The game is what the two look at now.
      const begins = now.duel.stage === "fighting" && before?.duel?.stage === "placing";
      up.duel.told(now.duel);
      if (begins) host.close();
    }
  } else if (before?.step !== now.step || Boolean(before?.duel) !== Boolean(now.duel)) host.draw();
});
