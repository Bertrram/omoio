import {
  coopCard,
  coopTurn,
  firstStart,
  listGames,
  openPortalMenu,
  padsConnected,
  playingGame,
  portalButton as menuPadButton,
  setBigPicture,
  setGameFullscreen,
  stopGame,
  type Playing,
  type Toy,
} from "../api";
import { friendAsked } from "../bigpicture/bigPicture";
import { icon, MARK } from "./icons";
import { capFace } from "./padArt";
import * as friend from "../coop/session";
import { buttonLine, friendName, INVITE, lineWords, sessionLine, turnWords } from "../coop/words";
import { store } from "../state";
import { linux } from "../system";
import { t } from "../language";

/// The button over a game whose toy's menu works, by the toy, and what it
/// says when the menu won't open.
const MENU_BUTTON: Record<Toy, { label: string; failed: string }> = {
  skylanders: { label: t("Portal menu"), failed: t("Couldn't open the portal menu.") },
  infinity: { label: t("Base menu"), failed: t("Couldn't open the base menu.") },
  toypad: { label: t("Toy Pad menu"), failed: t("Couldn't open the Toy Pad menu.") },
};

/// What the bar at the top holds while a game is running. The game picture
/// sits below it, so this is the only part of Omoio visible mid-game and it
/// stays deliberately small.
export function renderPlayingBar(playing: Playing): HTMLElement {
  const bar = document.createElement("div");
  bar.className = "playing-bar";
  bar.setAttribute("data-tauri-drag-region", "");
  bar.innerHTML = `
    ${MARK}
    <span class="playing-dot"></span>
    <span class="playing-name" data-tauri-drag-region></span>
    <span class="playing-time" data-tauri-drag-region></span>
    <span class="playing-note" role="status" data-tauri-drag-region></span>
    <div class="playing-actions">
      <button class="btn playing-turn gone" id="friend-turn"><span class="long"></span><span class="short" aria-hidden="true"></span></button>
      <button class="btn playing-friend gone" id="friend-card"><span class="friend-dot"></span><span></span></button>
      <button class="btn gone" id="open-portal" title="${t("Insert or Tab on the keyboard opens and closes it too.")}">
        ${icon("toy-brick")}<span class="playing-menu"></span><span class="cap" id="portal-pad"></span><span class="cap">${t("Insert")}</span>
      </button>
      <button class="btn" id="to-big-picture" aria-label="${t("Big Picture")}" title="${t("Big Picture, with the game still running. View and Menu together on the pad do the same.")}${linux ? " " + t("The game sees that press; Game in the portal menu does this without.") : ""}">${icon("tv")}<span class="wide-only">${t("Big Picture")}</span></button>
      <button class="btn" id="toggle-fullscreen"><span></span><span class="cap">F11</span></button>
      <button class="btn danger" id="stop-game">${t("Stop")}</button>
    </div>
  `;
  const name = bar.querySelector<HTMLElement>(".playing-name")!;
  name.textContent = name.title = playing.title;

  const time = bar.querySelector<HTMLElement>(".playing-time")!;
  // Added up look by look, so a PC put to sleep over the game doesn't count
  // the night. A window out of sight may be let look only once a minute.
  const ASLEEP = 120_000;
  let played = 0;
  let looked = Date.now();
  const showTime = () => {
    const since = Date.now() - looked;
    looked += since;
    if (since > 0 && since < ASLEEP) played += since;
    time.textContent = playedFor(played);
  };
  showTime();
  const ticking = window.setInterval(() => {
    if (bar.isConnected) showTime();
    else window.clearInterval(ticking);
  }, 10_000);

  // The toy's menu, the portal menu or another, for a player whose pad
  // Omoio can't read, only in a game the menu works in. Insert opens and
  // closes it too while the game or Omoio is in front, and Tab while the
  // game or the menu is (MENU_KEY and SECOND_MENU_KEY in
  // src-tauri/src/portal_menu.rs), which also works once the picture covers
  // the screen and this button is behind it.
  // The list of games may come in after the bar is drawn, as when a game
  // is started from Big Picture before the library was ever shown, so the
  // button is shown once it does. The bar goes when the game ends.
  const portalButton = bar.querySelector<HTMLButtonElement>("#open-portal")!;
  const portalLabel = bar.querySelector<HTMLElement>(".playing-menu")!;
  let menu = MENU_BUTTON.skylanders;
  portalButton.onclick = async () => {
    try {
      await openPortalMenu();
    } catch (err) {
      showPlayingNote(typeof err === "string" ? err : menu.failed);
    }
  };
  bar.querySelector<HTMLButtonElement>("#to-big-picture")!.onclick = () => void setBigPicture(true);
  const fullscreenButton = bar.querySelector<HTMLButtonElement>("#toggle-fullscreen")!;
  const fullscreenLabel = fullscreenButton.querySelector("span")!;
  fullscreenButton.onclick = async () => {
    const next = !store.get().gameFullscreen;
    await setGameFullscreen(next);
    store.setGameFullscreen(next);
  };

  void showMenuKey(bar.querySelector<HTMLElement>("#portal-pad")!);
  const stopWatching = store.subscribe(({ games, playing: now, gameFullscreen }) => {
    if (now?.title_id !== playing.title_id) {
      queueMicrotask(() => stopWatching());
      return;
    }
    const game = games?.find((each) => each.title_id === playing.title_id);
    menu = MENU_BUTTON[game?.toy ?? "skylanders"];
    portalLabel.textContent = menu.label;
    portalButton.classList.toggle("gone", !game?.toy_menu);
    // The key is on the button because once the picture covers the screen the
    // button is behind it, and F11 is then the only way back.
    fullscreenLabel.textContent = gameFullscreen ? t("Leave fullscreen") : t("Fullscreen");
  });

  followFriend(bar, playing);

  const stopButton = bar.querySelector<HTMLButtonElement>("#stop-game")!;
  stopButton.onclick = async () => {
    // The emulator is given a few seconds to finish what it is writing and
    // close by itself.
    stopButton.textContent = t("Stopping…");
    await stopGame();
    store.setGameFullscreen(false);
    store.setPlaying(null);
    store.setGames(await listGames());
  };

  void sayFirstStart(bar.querySelector<HTMLElement>(".playing-note")!);
  return bar;
}

/// The friend in the running game: whose turn it is and how the line is, the
/// way to invite them again once they have gone, and how that goes.
function followFriend(bar: HTMLElement, playing: Playing): void {
  const turn = bar.querySelector<HTMLButtonElement>("#friend-turn")!;
  const card = bar.querySelector<HTMLButtonElement>("#friend-card")!;
  const dot = card.querySelector<HTMLElement>(".friend-dot")!;
  const name = card.querySelector<HTMLElement>("span:last-child")!;
  const failed = (err: unknown, words: string) => showPlayingNote(typeof err === "string" ? err : words);
  let said = "";

  const draw = () => {
    const now = friend.session();
    const on = friend.inGame(now);
    const pass = on ? turnWords(now) : null;
    turn.classList.toggle("gone", !pass);
    if (pass) {
      turn.querySelector(".long")!.textContent = pass.label;
      turn.querySelector(".short")!.textContent = pass.short;
      turn.setAttribute("aria-label", pass.label);
      turn.classList.toggle("solid", now.asked);
      turn.onclick = () => void coopTurn(pass.to).catch((err) => failed(err, t("Couldn't pass the controller.")));
    }

    const inviting = friend.isInviting();
    const gone = on || inviting ? "" : friend.goneSaid();
    card.classList.toggle("gone", !on && !inviting && !friend.canInvite());
    card.classList.toggle("solid", now.step === "asked");
    dot.classList.toggle("gone", !on);
    dot.className = `friend-dot ${now.step === "waiting" ? "lost" : (now.line ?? "good")}${on ? "" : " gone"}`;
    name.textContent = on ? friendName(now) : inviting ? buttonLine(now) : INVITE;
    const words = on ? `${sessionLine(now, friend.secondsLeft())}. ${lineWords(now)}.` : inviting ? `${sessionLine(now)}.` : gone;
    card.title = words;
    card.setAttribute("aria-label", on ? `${friendName(now)}. ${words}` : inviting ? `${buttonLine(now)}. ${words}` : `${gone} ${INVITE}`.trim());
    // The desktop's screen for it is behind the game, so Big Picture's is
    // where another code is made and seen.
    card.onclick = () => {
      // The code, or who asks to come in, is over the game too.
      if (on || (inviting && now.code) || now.step === "asked") return void coopCard(true).catch((err) => failed(err, t("Couldn't open this.")));
      const game = store.get().games?.find((each) => each.title_id === playing.title_id);
      if (game) void friendAsked(game);
    };

    // Said once, and not over a problem with the game itself.
    const problem = gone || (friend.session().side === "host" ? (friend.problem()?.text ?? "") : "");
    if (problem === said) return;
    const note = bar.querySelector<HTMLElement>(".playing-note")!;
    if (!note.textContent || note.textContent === said) {
      note.textContent = note.title = problem;
      note.classList.toggle("brief", problem !== "");
    }
    said = problem;
  };
  draw();
  const stop = friend.follow(() => {
    if (store.get().playing?.title_id === playing.title_id) draw();
    else stop();
  });
}

/// Says that the game is being prepared, until it has been. Anything said
/// there meanwhile stays.
async function sayFirstStart(note: HTMLElement): Promise<void> {
  const said = await firstStart().catch(() => null);
  if (!said || note.textContent) return;
  note.textContent = said;
  while (note.isConnected && (await firstStart().catch(() => null))) {
    await new Promise((done) => setTimeout(done, 5000));
  }
  if (note.textContent === said) note.textContent = "";
}

/// What the library says while a starting game hasn't opened its window.
let waiting: string | null = null;

/// Says that a game is being prepared for its first start, and why another
/// game asked for meanwhile isn't started, when one was.
export async function noticeStarting(asked = ""): Promise<void> {
  const [first, starting] = await Promise.all([firstStart().catch(() => null), playingGame().catch(() => null)]);
  if (store.get().playing) return asked ? showPlayingNote(asked) : undefined;
  if (!starting) return asked ? store.setNotice(asked) : undefined;
  if (!first && !asked) return;
  waiting = [first, asked].filter(Boolean).join(" ");
  store.setStartingNotice(waiting, starting.title);
}

/// Takes it away again when the game stopped before it opened.
export function dropFirstStart(): void {
  if (waiting && store.get().notice === waiting) store.setNotice(null);
  waiting = null;
}

/// "24 min", then "1 h 5 min".
function playedFor(ms: number): string {
  const minutes = Math.floor(ms / 60_000);
  return minutes < 60 ? t("{n} min", { n: minutes }) : t("{floor} h {minutes} min", { floor: Math.floor(minutes / 60), minutes: minutes % 60 });
}

/// The pad button that opens the menu, as it is printed on the pad in hand.
async function showMenuKey(cap: HTMLElement): Promise<void> {
  const [button, pads] = await Promise.all([menuPadButton(), padsConnected()]).catch(() => [null, []] as const);
  if (!button) cap.remove();
  else cap.innerHTML = capFace(pads[0]?.family ?? "generic", button);
}

/// Says what went wrong with the running game beside its name, the one place
/// it can be read without leaving the game. It stays until the game stops.
export function showPlayingNote(message: string): void {
  const note = document.querySelector<HTMLElement>(".playing-note");
  if (!note) return;
  note.textContent = note.title = message;
  note.classList.remove("brief");
}
