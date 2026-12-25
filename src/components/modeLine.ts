import { gameModes, setModeOn, type Game } from "../api";
import { MODE_KEEPS } from "../modes/names";
import { store } from "../state";
import { icon } from "./icons";
import { saysOn } from "./startGame";
import { t } from "../language";

/// The line under a Play button that says a game mode is on, and starts the
/// game without it. It comes with every Play button of a Skylanders game,
/// since closing the game doesn't leave a mode.

/// Every line there is. One can be off the page for a while and back later.
let lines: WeakRef<HTMLElement>[] = [];
const shows = new WeakMap<HTMLElement, () => Promise<void>>();

function showAll(): Promise<unknown> {
  lines = lines.filter((each) => each.deref());
  return Promise.all(lines.map((each) => shows.get(each.deref()!)!()));
}

// A mode can be started and left in the game, or in Big Picture, so the lines
// are read again whenever a page comes up.
let from = "";
store.subscribe(({ view, selected, playing, bigPicture }) => {
  const now = JSON.stringify([view, selected, playing !== null, bigPicture]);
  if (now === from) return;
  from = now;
  if (!playing && !bigPicture) void showAll();
});

/// The line for `play`, where `press` is what a press on it does. With
/// `offersBack` it also offers the mode that was left last.
export function modeLine(game: Game, play: HTMLButtonElement, press: () => Promise<void>, offersBack = false): HTMLElement {
  const line = document.createElement("div");
  line.className = "mode-line gone";
  if (!game.portal_menu || !game.set_up || !game.available) return line;

  // One that starts the game another way keeps its own words.
  const own = play.dataset.words;
  const show = async () => {
    const { on, paused } = await gameModes(game.title_id).catch(() => ({ on: null, paused: null }));
    const mode = on ?? (offersBack ? paused : null);
    line.classList.toggle("gone", !mode);
    if (!own) saysOn(play, on ? t("Play {title}", { title: on.title }) : t("Play"));
    if (!mode) return line.replaceChildren();
    line.innerHTML = `${icon("dices", "d-ico")}<span class="d-words"><b class="d-row-k"></b><span class="d-row-h"></span></span><button class="btn"></button>`;
    line.querySelector(".d-row-k")!.textContent = on ? t("Starts in the game mode {title}", { title: mode.title }) : t("{title} is paused", { title: mode.title });
    line.querySelector(".d-row-h")!.textContent = on ? MODE_KEEPS : t("Play starts the game normally.");
    const other = line.querySelector<HTMLButtonElement>(".btn")!;
    other.textContent = on ? t("Play normally") : t("Play {title}", { title: mode.title });
    other.onclick = async () => {
      // A start is under way already.
      if (play.disabled) return;
      other.disabled = true;
      try {
        await setModeOn(game.title_id, !on);
      } catch (err) {
        other.disabled = false;
        line.querySelector(".d-row-h")!.textContent = typeof err === "string" ? err : t("Couldn't change the game mode. Try again.");
        return;
      }
      await showAll();
      await press();
    };
  };
  lines.push(new WeakRef(line));
  shows.set(line, show);
  void show();
  return line;
}
