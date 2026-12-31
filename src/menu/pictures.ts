import { convertFileSrc } from "@tauri-apps/api/core";
import { figurePictures, type FigurePictures, type Toy } from "../api";
import { agreeToCopy, copyAgreed, ENCRYPTED, gigabytes, unreadableWords, wasStopped } from "../components/pictureChoices";
import { image, node } from "./dom";
import { MOVES } from "./input";
import { t } from "../language";

/// The pictures of the running game's pieces for the Disney Infinity base
/// menu and the LEGO Dimensions Toy Pad menu, read out of the player's own
/// copy of the game by the same program as the portal menu's, and named by
/// each piece's number as the emulators' lists give it
/// (src-tauri/src/figure_pictures.rs). Omoio's own drawing stands in for a
/// piece it has no picture of, and for one whose picture won't load.

let pictures: { folder: string; names: Set<string> } | null = null;
/// What Omoio knows of the running game's pictures, for the line below, and
/// whether the selection is on its button.
let known: FigurePictures | null = null;
let onLine = false;
/// Pictures that wouldn't load, so the menu, drawn again on every press,
/// goes straight to the drawing for them.
const broken = new Set<string>();

/// Read again each time the menu opens, since the pictures can come while the
/// game's page is open.
export async function readPictures(): Promise<FigurePictures | null> {
  onLine = false;
  known = await figurePictures().catch(() => null);
  pictures = known && { folder: known.folder, names: new Set(known.names) };
  return known;
}

/// Whether the large copy the pictures need is offered: it has the room, and
/// hasn't been said yes to. It waits for the game to close, since the
/// emulator can't make one while it runs.
function offersCopy(): boolean {
  return Boolean(known?.copy && known.copy.free >= known.copy.need && !copyAgreed(known.title_id));
}

function lineWords({ title_id: id, copy, by_itself, to_get }: FigurePictures): string {
  if (copy && copyAgreed(id)) return t("Omoio gets the game's own pictures once you close the game.");
  if (copy) {
    const [need, free] = [gigabytes(copy.need), gigabytes(copy.free)];
    return offersCopy()
      ? t("The game's own pictures aren't here yet. They take a temporary copy of {need}, and {free} is free. Omoio makes it once you close the game, and deletes it afterwards.", { need, free })
      : t("The game's own pictures aren't here yet. They take a temporary copy that needs {need} free, and only {free} is free. Free some room first.", { need, free });
  }
  if (by_itself && !wasStopped(id)) return t("The game's own pictures aren't here yet. Omoio gets them by itself once you close the game.");
  if (to_get) return t("The game's own pictures aren't here yet. To get them, close the game and press Get pictures on its page in Omoio.");
  return "";
}

/// Why a game's own pictures can't be read, and where a Skylanders game has
/// them from then, said only while there are none.
function whereFrom({ unreadable, encrypted, names, elsewhere }: FigurePictures, toy: Toy): string {
  const skylanders = toy === "skylanders";
  if (names.length || (skylanders && Object.keys(elsewhere).some((name) => /^\d/.test(name)))) return "";
  if (encrypted) return ENCRYPTED();
  return unreadable && skylanders ? unreadableWords(toy) : "";
}

/// The line under a menu's title while the game has no pictures yet, saying
/// how they come, with a button where they wait for the player's yes. Pressed
/// with the mouse here, and with the pad or keys through `pressPicturesLine`.
export function getPicturesLine(render: () => void, toy: Toy): HTMLElement | "" {
  const words = known && (lineWords(known) || whereFrom(known, toy));
  if (!words) return "";
  const line = node("div", "portal-get-pictures");
  line.append(node("p", "", words));
  if (offersCopy()) {
    const button = node("button", onLine ? "sel" : "", t("Get pictures"));
    button.onclick = () => agree(render);
    line.append(button);
  }
  return line;
}

function agree(render: () => void): void {
  if (known) agreeToCopy(known.title_id);
  onLine = false;
  render();
}

export function onPicturesLine(): boolean {
  return onLine;
}

/// Moves the selection up onto the line's button, from the top of what is
/// under it. Says whether there was one to go to.
export function toPicturesLine(): boolean {
  return (onLine = offersCopy());
}

/// A press while the selection is on the button. Says whether that was all it
/// did. Up leaves it with `up`, for what is over it, where there is any.
export function pressPicturesLine(input: string, render: () => void, up?: () => void): boolean {
  if (!onLine) return false;
  if (input === "South") {
    agree(render);
    return true;
  }
  const move = MOVES[input];
  if (move === "left" || move === "right" || (move === "up" && !up)) return true;
  // They would do something to a figure that isn't picked now.
  if (["West", "North", "Start", "Favourite"].includes(input)) return true;
  onLine = false;
  if (move === "up") up?.();
  if (move) render();
  return Boolean(move);
}

/// A click on a figure takes the selection there.
document.addEventListener("pointerdown", () => (onLine = false), true);

/// A piece's own picture by its number, or `null` when Omoio has none.
export function pictureOf(number: number | null | undefined): string | null {
  if (number == null || !pictures?.names.has(String(number))) return null;
  const source = convertFileSrc(`${pictures.folder}\\${number}.png`);
  return broken.has(source) ? null : source;
}

/// Puts a piece's picture first in `into`, with the class `pictured` on it,
/// or else `shape`, Omoio's drawing. A picture that fails to load gives way
/// to the drawing where it was.
export function drawPiece(into: HTMLElement, source: string | null, shape: string) {
  if (!source) {
    into.insertAdjacentHTML("afterbegin", shape);
    return;
  }
  const picture = image(source);
  picture.onerror = () => {
    broken.add(source);
    into.classList.remove("pictured");
    picture.insertAdjacentHTML("afterend", shape);
    picture.remove();
  };
  into.classList.add("pictured");
  into.prepend(picture);
}
