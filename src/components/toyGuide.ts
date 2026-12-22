import { openUrl } from "@tauri-apps/plugin-opener";
import { getSettings, portalButton, setToyGuideSeen, type Toy } from "../api";
import { nameOf } from "./padNames";

/// What a player needs to know before their first game of each toy, shown
/// once as they press Play and again from the game's page. It comes before
/// the game starts rather than over it, so it never takes the front from the
/// game.

const VIDEO = "https://www.youtube.com/watch?v=ZOjGMjNL6Dg";

const TAKE_OFF = "To take it off, go back to it in the menu. The line at the bottom says which button takes it off.";

export interface ToyGuide {
  title: string;
  steps: string[];
}

function guideFor(toy: Toy, button: string): ToyGuide {
  const opens = (menu: string) =>
    `Press ${button} on the controller, or Insert or Tab on the keyboard, to open the ${menu} over the game. The same closes it.`;
  switch (toy) {
    case "skylanders":
      return {
        title: "You don't need the toys to play",
        steps: [
          opens("portal menu"),
          "Pick a character and it goes on the portal, with its progress saved.",
          TAKE_OFF,
          "For two players, have both controllers in before you press Play, then put a second figure on.",
        ],
      };
    case "infinity":
      return {
        title: "You don't need the toys to play",
        steps: [
          opens("base menu"),
          "Pick a character, a play set or a power disc and it goes on the base, with its progress saved.",
          TAKE_OFF,
        ],
      };
    case "toypad":
      return {
        title: "You don't need the toys to play",
        steps: [
          opens("Toy Pad menu"),
          "Pick a minifigure and the place it goes on. When the game asks, move it to another place from the same menu.",
          "For a vehicle or gadget, put a Blank Tag on the centre pad and build it in the game.",
          TAKE_OFF,
        ],
      };
  }
}

export async function toyGuide(toy: Toy): Promise<ToyGuide> {
  const place = await portalButton().catch(() => "Guide");
  return guideFor(toy, place === "Guide" ? "the home button" : nameOf("generic", place));
}

/// Read since Omoio opened, so a settings file that can't be written never
/// keeps a game from starting.
const read = new Set<Toy>();

/// Whether this toy's guide has yet to be read.
export async function toyGuideDue(toy: Toy): Promise<boolean> {
  if (read.has(toy)) return false;
  try {
    return !(await getSettings()).toy_guides_seen.includes(toy);
  } catch (err) {
    console.warn("Couldn't read whether the guide was shown:", err);
    return true;
  }
}

/// Keeps that the guide was read, once the player goes on from it. Counted
/// as it came up, a second start asked for meanwhile would skip it.
export function toyGuideRead(toy: Toy): void {
  if (read.has(toy)) return;
  read.add(toy);
  setToyGuideSeen(toy).catch((err) => console.warn("Couldn't keep that the guide was shown:", err));
}

let closeOpen: (() => void) | null = null;

/// Takes the guide off the screen unread, as another start is asked for.
export function closeToyGuide(): void {
  closeOpen?.();
}

/// The guide as a sheet. `play` starts the game from it; without one it is
/// only being read again.
export async function openToyGuide(toy: Toy, play?: () => void): Promise<void> {
  const { title, steps } = await toyGuide(toy);
  const scrim = document.createElement("div");
  scrim.className = "scrim";
  const sheet = document.createElement("div");
  sheet.className = "sheet";
  sheet.setAttribute("role", "dialog");
  sheet.setAttribute("aria-label", title);
  if (play) sheet.dataset.startWaits = "";
  const heading = document.createElement("div");
  heading.className = "sheet-h";
  heading.textContent = title;
  sheet.append(heading);
  for (const step of steps) {
    const line = document.createElement("div");
    line.className = "sheet-p";
    line.textContent = step;
    sheet.append(line);
  }

  closeToyGuide();
  const close = () => {
    if (closeOpen === close) closeOpen = null;
    document.removeEventListener("keydown", onKey);
    scrim.classList.remove("on");
    setTimeout(() => scrim.remove(), 200);
  };
  const onKey = (event: KeyboardEvent) => {
    if (event.key === "Escape") close();
  };
  closeOpen = close;
  document.addEventListener("keydown", onKey);
  scrim.onclick = (event) => {
    if (event.target === scrim) close();
  };

  const actions = document.createElement("div");
  actions.className = "sheet-actions";
  // The guide video shows the Skylanders menu only.
  if (toy === "skylanders") {
    const watch = document.createElement("button");
    watch.className = "btn ghost";
    watch.textContent = "Watch the guide";
    watch.onclick = () => void openUrl(VIDEO);
    actions.append(watch);
  }
  const done = document.createElement("button");
  done.className = "btn solid";
  done.textContent = play ? "Play" : "Done";
  done.onclick = () => {
    close();
    toyGuideRead(toy);
    play?.();
  };
  actions.append(done);
  sheet.append(actions);
  scrim.append(sheet);
  document.body.append(scrim);
  requestAnimationFrame(() => scrim.classList.add("on"));
  done.focus();
}
