import { convertFileSrc } from "@tauri-apps/api/core";
import { visitFigures, visitOff, visitPut, type OwnFigure } from "../api";
import { image, node, svg } from "../menu/dom";
import { ELEMENT_MARKS } from "../menu/elements";
import { hostPutsSecond } from "./toySecond";
import type { CoopState, ToPage } from "./types";
import type { Visit } from "./visitWords";
import { list, said, t } from "../language";

/// A friend's own figures in the host's game: the portal menu in the window
/// with the picture, and what the other screens say of them. The rest of
/// playing with a friend speaks of any game.

export const MENU = t("Portal menu");

/// Under the friend's own steps, while they wait for the game to start.
export const BRING = t("Your saved figures can come along. Once the game is on, open the menu in its window and choose Portal menu.");

/// Added to the question whether to leave.
export const HOME_FIRST = t("Your figures come home first.");

/// Whether this player can bring any, as the host has said.
export function brings(state: CoopState): boolean {
  return state.side === "friend" && state.figures;
}

export type Figures = Extract<ToPage, { t: "figures" }>;

export const NONE: Figures = { t: "figures", on: [], mine: [], said: null };

/// Who puts the figures on, for a player who can bring none into this game.
/// `null` where they can, before the game, and in a game without figures.
export function hostPuts(visit: Visit): string | null {
  if (visit.figures || !visit.way || visit.phase === "waiting" || !/skylanders|disney infinity|lego dimensions/i.test(visit.title)) return null;
  return t("{host} puts the figures on for both of you. Say which one you want.", { host: visit.host ?? t("Your friend") });
}

/// How this player gets into the game, where pressing any button isn't how.
/// `button` is what the right face button is called on what they play with.
/// Trap Team on the Wii U takes only the Wii U's A for it, and shows only now
/// and then that it does (tried 25 December 2026). In the others player 2 is
/// in once there is a Skylander for them, and no story answers them before a
/// level. Imaginators and SuperChargers have races too, where that isn't so.
export function joinWords(visit: Visit, button: string | null): string | null {
  if (visit.way === "two" && visit.console === "wiiu" && /trap team/i.test(visit.title)) {
    return button && t("In the game, press {button} when it shows Join Game.", { button });
  }
  if (!hostPutsSecond(visit)) return null;
  return t("In the story, your buttons work once {host} is in a level and has put a second Skylander on.", { host: visit.host ?? t("Your friend") });
}

/// What the host has on the portal, in a line. `none` when this player has no
/// figure to put on after it.
function hostHas(now: Figures, host: string, none: boolean): string {
  const names = now.on.filter((slot) => slot.owner === "host").map((slot) => slot.name);
  if (names.length === 0 && none) return t("{host} has nothing on the portal yet.", { host });
  if (names.length === 0) return t("{host} puts a Skylander on first. Then yours can go on.", { host });
  return t("{host} has {names} on the portal.", { host, names: list(names) });
}

export interface FigureMenu {
  box: HTMLElement;
  /// A press of a place on the pad, or of the key for it.
  press(place: string): void;
  told(now: Figures): void;
  /// What the bottom face button does to the one picked, or nothing with no
  /// figure there.
  does(): string;
}

/// The menu, with `now` in it. `drawn` is called when what the buttons do has
/// changed.
export function figureMenu(first: Figures, visit: Pick<Visit, "host">, drawn: () => void, failed: (words: string) => void): FigureMenu {
  const host = visit.host ?? t("Your friend");
  let now = first;
  let own: OwnFigure[] | null = null;
  let at = 0;
  const box = node("div", "visit-figures");
  const line = node("p", "visit-card-line");
  const told = node("p", "visit-said");
  told.setAttribute("role", "status");
  const grid = node("div", "visit-tiles");
  box.append(line, told, grid);

  const outOf = (figure: OwnFigure | undefined) => now.mine.find((one) => one.path === figure?.path);

  function state(figure: OwnFigure): string {
    const out = outOf(figure);
    if (!out) return "";
    if (out.leaving) return t("Coming home");
    return out.slot === null ? t("Going on") : t("On the portal");
  }

  function draw() {
    line.textContent = hostHas(now, host, own?.length === 0);
    told.textContent = said(now.said ?? "");
    const tiles = (own ?? []).map((figure, index) => {
      const says = state(figure);
      const tile = node("button", `visit-tile${index === at ? " sel" : ""}${says ? " out" : ""}`);
      const picture = node("span", `visit-tile-picture tint-${figure.element ?? "none"}`);
      if (figure.picture) picture.append(image(convertFileSrc(figure.picture)));
      else picture.innerHTML = svg(ELEMENT_MARKS[figure.element ?? "figure"] ?? ELEMENT_MARKS.figure);
      tile.append(picture, node("span", "visit-tile-name", figure.name), node("span", "visit-tile-state", says));
      tile.setAttribute("aria-pressed", String(says !== ""));
      tile.onclick = (event) => {
        if (event.detail > 1) return;
        select(index);
        choose();
      };
      return tile;
    });
    if (own === null) grid.replaceChildren(node("p", "visit-card-line", t("Reading your figures")));
    else if (tiles.length === 0) {
      grid.replaceChildren(
        node("p", "visit-card-line", t("This menu shows the figures saved on your PC, and there are none for this game yet. {host} puts one on for you in the portal menu on their own PC. Say which one you want.", { host })),
        node("p", "visit-card-line", t("To bring your own next time, play a Skylanders game in Omoio on this PC. The figures you use there are saved.")),
      );
    } else grid.replaceChildren(...tiles);
    grid.querySelector<HTMLElement>(".sel")?.focus({ preventScroll: true });
    drawn();
  }

  function select(to: number) {
    const tiles = [...grid.querySelectorAll<HTMLElement>(".visit-tile")];
    if (tiles.length === 0) return;
    tiles[at]?.classList.remove("sel");
    at = Math.max(0, Math.min(tiles.length - 1, to));
    tiles[at].classList.add("sel");
    tiles[at].focus({ preventScroll: true });
    tiles[at].scrollIntoView({ block: "nearest" });
    drawn();
  }

  /// How many tiles are in a row now.
  function across(): number {
    const tiles = [...grid.querySelectorAll<HTMLElement>(".visit-tile")];
    const below = tiles.findIndex((tile) => tile.offsetTop > tiles[0].offsetTop);
    return below < 0 ? Math.max(1, tiles.length) : below;
  }

  function choose() {
    const figure = own?.[at];
    if (!figure) return;
    const out = outOf(figure);
    // On its way in or home: it says so, and there is nothing to add.
    if (out && (out.slot === null || out.leaving)) return;
    (out ? visitOff : visitPut)(figure.path).catch(() => failed(t("Omoio couldn't do that. Try again.")));
  }

  void visitFigures().then(
    (figures) => {
      // Those that are out come first, so they are there to take back.
      const isOut = (figure: OwnFigure) => now.mine.some((one) => one.path === figure.path);
      own = [...figures.filter(isOut), ...figures.filter((figure) => !isOut(figure))];
      draw();
    },
    () => failed(t("Omoio couldn't read your figures. Try again.")),
  );
  draw();

  return {
    box,
    press(place) {
      if (place === "South") choose();
      else if (place === "Left") select(at - 1);
      else if (place === "Right") select(at + 1);
      else if (place === "Up" && at >= across()) select(at - across());
      else if (place === "Down") select(at + across());
    },
    told(message) {
      now = message;
      draw();
    },
    does: () => (!own?.length ? "" : outOf(own?.[at]) ? t("Take off") : t("Put on")),
  };
}
