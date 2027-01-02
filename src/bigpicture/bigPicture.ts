import { sizeText } from "../sizeText";
import "../styles/bigpicture.css";
import { convertFileSrc } from "@tauri-apps/api/core";
import { getCurrentWindow } from "@tauri-apps/api/window";
import {
  coopStartGame,
  onCoopOpenInvite,
  figurePictures,
  type FigurePictures,
  filesMissing,
  gameCompatibility,
  gameSettings,
  gameTrophies,
  gameVolume,
  getSettings,
  firstStart,
  gameModes,
  launchGame,
  launchWarning,
  onGameHeldUp,
  onGameRefused,
  onGameStarted,
  onGameStopped,
  onPadNotFound,
  padsConnected,
  padInput,
  padsHeld,
  portalButton,
  resumeGame,
  setBigPicture,
  setGameVolume,
  setModeOn,
  setStartInBigPicture,
  startModes,
  stopGame,
  useOpenGl,
  CONSOLE_SHORT,
  type Compatibility,
  type Console,
  type Game,
  type GameModes,
  type HeldUp,
  type Mode,
  type Pad,
  type PadFamily,
  type Refused,
  type Trophies,
} from "../api";
import { toyGuide, toyGuideDue, toyGuideRead } from "../components/toyGuide";
import { fitCovers, placeholderArt, tint } from "../components/art";
import { copyOffered, figureRead, followRead, gigabytes, picturesAnswered, picturesToOffer, readFigures, stopFigures } from "../components/figureRead";
import { picturesWords, unreadableWords } from "../components/pictureChoices";
import { filesCheck, pressFilesCheck } from "../components/filesCheck";
import { firmwareIs, firmwareSays, followFirmware, getFirmware, getFirmwareSays, stopLooking } from "../components/firmware";
import { icon, type IconName, MARK } from "../components/icons";
import { hasTrophies, trophyProgress } from "../trophies";
import { onePressAtATime } from "../components/settingRow";
import { missedUpdate, onUpdateChange, readyUpdate, restartToUpdate } from "../components/omoioUpdate";
import * as friend from "../coop/session";
import { rawgCredit } from "../components/rawgCredit";
import { INVITE, JOIN, JOIN_AGAIN, restartAsk, PLAY_WITH, friendName, joinLeft, sessionLine } from "../coop/words";
import { friendScreen, type FriendAround } from "./friend";
import { byPlay, LIBRARY_SORTS, playedText, playTimeText, lastLabel, whenText, type LibrarySort } from "../playTime";
import { isStarting, whileStarting } from "../starts";
import { PAUSES_THE_OTHER } from "../components/modesSheet";
import { MODE_KEEPS, MODES } from "../modes/names";
import { store } from "../state";
import { focusables, nearest, remember, revealInColumn, revealInRow } from "./focus";
import { listen, untilLetGo, type Action, type Source } from "./input";
import { keycap } from "./keys";
import { capFace } from "../components/padArt";
import { showButtonsAs } from "../components/padNames";
import { h, navButton, type Choice, type Kit, type Question, type Screen, type Section } from "./kit";
import { skylandersScreen } from "./skylanders";
import { gameOptionsScreen, packsScreen, savesScreen, settingsScreen, trophiesScreen, type Category } from "./settings";
import { helpScreen } from "./slow";
import { gameButtonsScreen } from "./gameButtons";
import { GAME_BUTTONS } from "../components/gameButtons";
import { waitForKey } from "../components/waitForPress";
import { PICTURE_AND_RATE, pictureAndRate } from "../components/gameSettingsSheet";
import { SLOW, SOUND } from "../components/slowSheet";
import { locale, parts, plural, said, saidAs, t } from "../language";

/// Big Picture: Omoio for the sofa. The whole screen, big type, and every
/// part of it reachable with the d-pad or left stick: the bottom face button
/// chooses, the right one goes back, Menu opens the side menu, the bumpers
/// change tabs. Keyboard and mouse work too.
///
/// While a game runs it covers all of this. View and Menu together bring
/// Big Picture back over it with the game still running, which is handled
/// by the backend since the game has the keyboard at that moment.

/// Something over the screen that takes every press until it is dealt with:
/// a question, a list to choose from, or a wait for a button.
interface Modal {
  cancel(): void;
  /// The key highlighted before it opened, to go back to.
  returnTo?: string;
  /// Recording a button: every press belongs to it.
  capture?: Source;
  /// The running game it is about.
  about?: string;
}

/// The narrowest picture shown sharp behind a game, in its own pixels.
const SHARP_WIDTH = 1280;

// ---- small helpers ----

function fillArt(box: HTMLElement, game: Game): void {
  box.innerHTML = game.cover
    ? `<img class="cover" src="${convertFileSrc(game.cover)}" alt="" decoding="async">`
    : placeholderArt(game.title_id, game.title);
  fitCovers(box);
}

function reducedMotion(): boolean {
  return window.matchMedia("(prefers-reduced-motion: reduce)").matches;
}

function playable(game: Game): boolean {
  return game.set_up && game.available;
}

const FIRMWARE_FIRST =
  t("Add PS3 firmware first, then you can play. It's free from Sony. Omoio installs it from your Downloads folder, and opens Sony's page if it isn't there yet. You need a mouse on Sony's page.");

/// A PS3 game won't start without the firmware. Not asked for before RPCS3
/// is there, and not while the version is still being read.
function needsFirmware(game: Game): boolean {
  const { rpcs3Version, firmwareVersion } = store.get();
  return game.console === "ps3" && Boolean(rpcs3Version) && firmwareVersion === null;
}

// ---- state ----

const root = h("div", "bp");
root.setAttribute("aria-label", t("Big Picture"));

const backdrop = h("div", "bp-backdrop");
const layers = [h("div", "bp-backdrop-layer"), h("div", "bp-backdrop-layer")];
backdrop.append(...layers);

const topBar = h("header", "bp-top");
const mainLayer = h("div", "bp-main");
const screenHost = h("div", "bp-host");
const hintsBar = h("footer", "bp-hints");
const menu = h("div", "bp-menu");
const dialogLayer = h("div", "bp-dialog");
const startingLayer = h("div", "bp-starting");
const toast = h("div", "bp-toast");
toast.setAttribute("role", "status");
const padBadge = h("span", "bp-pad");

mainLayer.append(topBar, screenHost);
root.append(backdrop, mainLayer, hintsBar, menu, dialogLayer, startingLayer, toast);

const stack: Screen[] = [];
let showing = false;
let current: HTMLElement | null = null;
let menuOpen = false;
let menuReturn: string | undefined;
let modal: Modal | null = null;
let starting: Game | null = null;
/// Why the start takes minutes, when it does.
let startingWhy = "";
let stopping = false;
/// The question whether to wait for the game being started, while it is asked.
let heldUp: HeldUp | null = null;
/// Why the emulator wouldn't start the game, kept until the game stops.
let refused: Refused | null = null;
let quitting = false;
let source: Source = "pad";
let family: PadFamily | null = null;
let pads: Pad[] = [];
/// The names of the pads low on battery.
let lowPads: string[] = [];
let startInBigPicture = false;
/// The console the library is narrowed to. Read it with `onlyConsole`.
let libraryConsole: Console | "" = "";
let drawnFor = "";
const compat = new Map<string, Promise<Compatibility>>();

function top(): Screen {
  return stack[stack.length - 1];
}

function games(): Game[] {
  return store.get().games ?? [];
}

function gameById(titleId: string | undefined): Game | undefined {
  return games().find((game) => game.title_id === titleId);
}

function compatibility(game: Game): Promise<Compatibility> | null {
  if (!game.features.compatibility) return null;
  let known = compat.get(game.title_id);
  if (!known) {
    known = gameCompatibility(game.title_id);
    compat.set(game.title_id, known);
  }
  return known;
}

/// The layer the highlight moves within: whatever sits on top.
function layer(): HTMLElement {
  if (starting) return startingLayer;
  if (modal) return dialogLayer;
  if (menuOpen) return menu;
  return mainLayer;
}

function byKey(key: string | undefined, within: HTMLElement = layer()): HTMLElement | null {
  if (!key) return null;
  return focusables(within).find((el) => el.dataset.key === key) ?? null;
}

/// A button on the pad in hand, drawn the way it is printed on it.
function cap(input: string): string {
  return keycap(input, family ?? "generic", "pad") ?? input;
}

// ---- the backdrop: the highlighted game's picture, behind everything ----

let backdropGame = "";
let backdropTimer: number | undefined;
let backdropAt = 0;

function showBackdrop(titleId: string): void {
  if (titleId === backdropGame) return;
  backdropGame = titleId;
  window.clearTimeout(backdropTimer);
  // After a pause, so running along a row doesn't flicker through every
  // picture on the way.
  backdropTimer = window.setTimeout(() => void swapBackdrop(titleId), 140);
}

async function swapBackdrop(titleId: string): Promise<void> {
  const game = gameById(titleId);
  const img = game?.cover ? h("img") : null;
  if (game?.cover && img) {
    img.alt = "";
    img.src = convertFileSrc(game.cover);
    await img.decode().catch(() => {});
    // Another game's picture may be up by now, on the layer that was free
    // when this one was asked for.
    if (backdropGame !== titleId) return;
  }
  const incoming = layers[1 - backdropAt];
  if (game?.cover && img) {
    // RAWG's pictures and a Wii U game's boot picture are large enough to
    // show sharp across a TV. A PS3 icon, 320 pixels wide, or a Wii U icon,
    // 128, is only ever shown blurred.
    incoming.classList.toggle("sharp", game.cover_source === "rawg" || img.naturalWidth >= SHARP_WIDTH);
    incoming.replaceChildren(img);
    incoming.style.background = "";
  } else {
    const { back, front } = tint(titleId);
    incoming.replaceChildren();
    incoming.style.background = `radial-gradient(ellipse at 70% 20%, ${front}, ${back} 70%)`;
  }
  layers[backdropAt].classList.remove("on");
  incoming.classList.add("on");
  backdropAt = 1 - backdropAt;
}

// ---- the highlight ----

function focus(el: HTMLElement | null | undefined, animate = true): void {
  if (!el) return;
  if (current !== el) current?.classList.remove("focused");
  current = el;
  el.classList.add("focused");
  if (document.activeElement !== el) el.focus({ preventScroll: true });
  remember(el);
  if (screenHost.contains(el)) {
    top().left = el.dataset.key;
    top().landed?.(el);
  }

  const track = el.parentElement;
  if (track?.classList.contains("bp-track")) {
    if (!animate) track.style.transition = "none";
    revealInRow(el);
    if (!animate) {
      void track.offsetWidth;
      track.style.transition = "";
    }
  }
  const scroller = el.closest<HTMLElement>(".bp-scroll");
  if (scroller) revealInColumn(el, scroller, animate && !reducedMotion());

  if (el.dataset.game) {
    showBackdrop(el.dataset.game);
    spotlight(el.dataset.game);
  }
  drawHints();
}

function move(action: Action): void {
  const candidates = focusables(layer());
  if (!current || !candidates.includes(current)) {
    focus(candidates[0]);
    return;
  }
  if (action === "up" || action === "down" || action === "left" || action === "right") {
    focus(nearest(current, candidates, action));
  }
}

/// A short press shape on the highlighted thing while the button is down.
function pressed(down: boolean): void {
  current?.classList.toggle("pressed", down);
}

// ---- actions ----

function act(action: Action, from: Source): void {
  if (modal?.capture) {
    // Every press belongs to the button being recorded. The one that has no
    // button to record can still back out.
    if (from !== modal.capture && action === "back") modal.cancel();
    return;
  }
  if (from !== source) {
    source = from;
    drawHints();
  }
  switch (action) {
    case "up":
    case "down":
    case "left":
    case "right":
      move(action);
      return;
    case "accept":
      if (current && layer().contains(current)) current.click();
      else focus(focusables(layer())[0]);
      return;
    case "back":
      if (heldUp) keepWaiting();
      else if (starting) void cancelStart();
      else if (modal) modal.cancel();
      else if (menuOpen) closeMenu();
      else back();
      return;
    case "menu":
      if (starting || modal) return;
      if (menuOpen) closeMenu();
      else void openMenu();
      return;
    case "prev":
    case "next":
      if (!starting && !modal && !menuOpen) top().tab?.(action === "next" ? 1 : -1);
  }
}

/// Does what takes the screen away, once the player has said that what they
/// chose on it can go.
function leaving(go: () => void): void {
  if (!top()?.asks?.(go)) go();
}

function close(screen: Screen): void {
  if (top() !== screen || stack.length < 2) return;
  stack.pop();
  if (showing) render(true);
}

function back(): void {
  if (stack.length > 1) {
    const screen = top();
    leaving(() => close(screen));
  } else if (top().section !== "home") {
    go("home");
  } else {
    void openMenu();
  }
}

function rootScreen(section: Section): Screen {
  if (section === "library") return library();
  if (section === "settings") return settingsScreen(kit, cap);
  return home();
}

function go(section: Section): void {
  stack.length = 0;
  stack.push(rootScreen(section));
  render(true);
}

function openSettings(category: Category): void {
  stack.length = 0;
  stack.push(settingsScreen(kit, cap, category));
  render(true);
}

function open(screen: Screen): void {
  stack.push(screen);
  render(true);
}

function openGame(titleId: string): void {
  open(gamePage(titleId, top().section));
}

let toastTimer: number | undefined;

function say(text: string): void {
  toast.textContent = text;
  toast.classList.add("on");
  window.clearTimeout(toastTimer);
  toastTimer = window.setTimeout(() => toast.classList.remove("on"), 5000);
}

/// Marks the pads low on battery at the top, and says what is new of them.
export function batteriesInBigPicture(low: string[], words: string): void {
  lowPads = low;
  if (!showing) return;
  drawPadBadge();
  if (words) say(words);
}

/// Said over whatever Big Picture shows, once it is up.
export function sayOverBigPicture(text: string): void {
  void Promise.resolve(arriving).then(() => say(text));
}

/// `launch` starts it another way than Play does.
async function play(game: Game, launch?: () => Promise<void>): Promise<void> {
  const { playing } = store.get();
  if (playing?.title_id === game.title_id) return resume();
  if (!playable(game)) return;
  if (playing) {
    ask({
      title: t("Quit {title}?", { title: playing.title }),
      text: t("{title} starts in its place. Anything not saved in {playing} is lost.", { title: game.title, playing: playing.title }),
      confirm: t("Quit and play"),
      run: () => void start(game, launch),
    });
    return;
  }
  await start(game, launch);
}

/// How a toy game is played without its toys: before the first one of each
/// toy starts, and again from the game's page.
async function showToyGuide(game: Game, run: () => void): Promise<void> {
  const toy = game.toy ?? "skylanders";
  const { title, steps } = await toyGuide(toy);
  ask({
    title,
    text: steps.join("\n"),
    confirm: t("Play"),
    starts: true,
    goesOn: true,
    run: () => {
      toyGuideRead(toy);
      run();
    },
  });
}

/// `launch` starts it another way than Play does.
function start(game: Game, launch?: () => Promise<void>): Promise<void> {
  return whileStarting(() => askThenBegin(game, launch));
}

/// A game with part of it gone, or that nobody can answer, says so first and
/// starts only if asked to.
async function askThenBegin(game: Game, launch?: () => Promise<void>): Promise<void> {
  if (game.toy_menu && (await toyGuideDue(game.toy ?? "skylanders"))) {
    return showToyGuide(game, () => void start(game, launch));
  }
  if (await picturesToOffer(game)) {
    return ask({
      title: t("Get the figures' pictures first?"),
      text: t("Omoio reads them from your copy of the game. Without them the menu shows Omoio's own drawings."),
      confirm: t("Get pictures"),
      other: {
        label: t("Start without them"),
        run: () => {
          picturesAnswered(game.title_id);
          void start(game, launch);
        },
      },
      starts: true,
      run: () => {
        picturesAnswered(game.title_id);
        void readPictures(game);
      },
    });
  }
  const warning = await launchWarning(game.title_id).catch(() => null);
  if (!warning) return begin(game, launch);
  ask({
    title: said(warning.title),
    text: said(warning.text),
    confirm: t("Start anyway"),
    starts: true,
    run: () => void begin(game, launch),
  });
}

/// Reads the figures' pictures, asking first when that takes a temporary
/// copy of the game. The game's page says how far it has come.
async function readPictures(game: Game, copy = false): Promise<void> {
  await readFigures(game.title_id, copy);
  const read = figureRead(game.title_id);
  if (!read.copy) return say(said(read.said) || plural(read.got ?? 0, "1 picture", "{n} pictures"));
  const [need, free] = [gigabytes(read.copy.need), gigabytes(read.copy.free)];
  if (!copyOffered(read)) return say(t("Reading the pictures needs {need} free for a few minutes, and {free} is free. Free some room first.", { need, free }));
  // Another question or the game may have come up during the wait. The next
  // press on Get pictures asks this again.
  if (modal || starting || !showing) return;
  ask({
    title: t("Make a temporary copy?"),
    text: t("The pictures are packed inside the disc image, so what holds them is copied out first. The copy needs {need} for a few minutes, and {free} is free. Omoio deletes it afterwards, and your game stays as it is.", { need, free }),
    confirm: t("Make a copy"),
    run: () => void readPictures(game, true),
  });
}

async function begin(game: Game, launch = () => launchGame(game.title_id)): Promise<void> {
  starting = game;
  startingWhy = "";
  stopping = false;
  refused = null;
  drawStarting();
  try {
    await whileStarting(launch);
    // Starting a game ends the one before it, and the new one is on screen.
    if (store.get().playing) store.setPlaying(null);
    store.setBigPicture({ on: true, suspended: false });
    // Cancel was pressed before there was a game to stop, as while the one
    // before it closed.
    if (stopping) return stopGame();
    const why = await firstStart().catch(() => null);
    if (why && starting === game) {
      startingWhy = why;
      drawStarting();
    }
  } catch (err) {
    starting = null;
    stopping = false;
    drawStarting();
    // Its game mode can have been left or gone back to on the way.
    render(false);
    if (err === "cancelled") return;
    say(typeof err === "string" ? err : t("Couldn't start this game."));
  }
}

/// Says why a game didn't start, and offers OpenGL when Vulkan was why.
/// It stays until it is read, since it can name something to do about it.
function sayRefused({ title_id, message, opengl }: Refused): void {
  const game = store.get().games?.find((g) => g.title_id === title_id);
  if (!game) return say(message);
  if (!opengl) return ask({ title: t("{title} didn't start", { title: game.title }), text: message, confirm: t("OK") });
  ask({
    title: t("Try OpenGL for {title}?", { title: game.title }),
    text: t("{message} OpenGL is Cemu's other way to draw. The game keeps it until you change it in its settings.", { message }),
    confirm: t("Try OpenGL"),
    run: () => void tryOpenGl(game),
  });
}

async function tryOpenGl(game: Game): Promise<void> {
  try {
    await useOpenGl(game.title_id);
  } catch (err) {
    say(typeof err === "string" ? err : t("Couldn't save this game's settings."));
    return;
  }
  await begin(game);
}

async function cancelStart(): Promise<void> {
  if (!starting || stopping) return;
  stopping = true;
  heldUp = null;
  drawStarting();
  await stopGame();
}

/// Asks whether to wait for a game whose emulator is stuck before it: in
/// place of the wait on the screen, or over Big Picture when the game was
/// started from the desktop.
function askToWait(asked: HeldUp): void {
  if (!store.get().bigPicture || stopping) return;
  if (starting) {
    if (starting.title_id !== asked.title_id || heldUp) return;
    heldUp = asked;
    drawStarting();
    return;
  }
  askOverBigPicture({
    title: t("{title} hasn't started yet", { title: asked.title }),
    text: asked.message,
    confirm: t("Close {emulator}", { emulator: asked.emulator }),
    other: { label: t("Keep waiting"), run: () => {} },
    about: asked.title_id,
    run: () => void stopGame(),
  });
}

function keepWaiting(): void {
  heldUp = null;
  drawStarting();
}

async function resume(): Promise<void> {
  // The game takes a button still held down as a press of its own.
  await untilLetGo();
  await resumeGame();
}

// ---- playing with a friend ----

/// The menu button as it is printed on the pad in hand, or its key.
let menuFace = "Tab";

async function readMenuFace(): Promise<void> {
  const place = await portalButton().catch(() => null);
  menuFace = family && place ? capFace(family, place) : "Tab";
}

const aroundFriend: FriendAround = {
  menuFace: () => menuFace,
  start: (game) => void askWhichWay(game, coopStartGame, (launch) => void start(game, launch)),
  resume: () => void resume(),
  restart: (game) =>
    ask({
      ...restartAsk(game.title),
      about: game.title_id,
      starts: true,
      run: () => void restart(game),
    }),
};

/// Stops the game and starts it again, now with a place for a friend.
async function restart(game: Game): Promise<void> {
  if (!(await friend.makeRoom())) return render(false);
  quitting = true;
  render(false);
  await stopGame();
  await new Promise<void>((done) => {
    if (!store.get().playing) return done();
    const stop = store.subscribe(({ playing }) => {
      if (playing) return;
      done();
      queueMicrotask(() => stop());
    });
  });
  await start(game);
}

void onCoopOpenInvite(() => {
  const { playing, games } = store.get();
  const game = games?.find((each) => each.title_id === playing?.title_id);
  if (game) void friendAsked(game);
});

/// The friend screen while it is open.
let friendPage: Screen | null = null;

function openFriend(game: Game | null): void {
  if (game) friend.host(game);
  else friend.openJoin();
  void readMenuFace();
  friendPage = friendScreen(kit, aroundFriend, top().section);
  open(friendPage);
}

/// Big Picture on the friend screen, over the running game.
export async function friendAsked(game: Game): Promise<void> {
  await setBigPicture(true);
  store.setBigPicture({ on: true, suspended: store.get().playing !== null });
  await arriving;
  if (showing) openFriend(game);
}

/// The Skylanders game modes: starts the game if it isn't running, and opens
/// the portal menu over it at the one picked.
async function openModes(game: Game): Promise<void> {
  const { on } = await gameModes(game.title_id).catch(() => ({ on: null }));
  const picked = await pick(
    t("Game modes"),
    [
      ...(on ? [{ value: "", label: t("Continue {title}", { title: said(on.title) }), about: saidAs(on.count, "run") }] : []),
      ...MODES.map(({ mode, name, line }) => ({ value: mode, label: name, about: line })),
    ],
    "none",
    on ? PAUSES_THE_OTHER : undefined
  );
  if (picked === null) return;
  const running = store.get().playing?.title_id === game.title_id;
  if (running) await resume();
  try {
    if (!(await startModes(game.title_id, (picked || null) as Mode | null))) await play(game);
  } catch (err) {
    say(typeof err === "string" ? err : t("Couldn't open the game modes."));
  }
}

/// Goes back to the game over the portal menu, which asks how to leave the
/// mode and takes its figures off.
async function leaveMode(game: Game): Promise<void> {
  await resume();
  await startModes(game.title_id, null, true).catch((err: unknown) => say(typeof err === "string" ? err : t("Couldn't open the portal menu.")));
}

/// `launch` without the game mode that is on, or with the one left last. It
/// is switched only as the game starts, so a question answered with Cancel
/// changes nothing.
function switching(game: Game, on: boolean, launch = () => launchGame(game.title_id)): () => Promise<void> {
  return async () => {
    await setModeOn(game.title_id, on);
    await launch();
  };
}

/// Begins a start from somewhere the game's page doesn't show, once the
/// player has said whether the game mode that is on goes with it.
async function askWhichWay(game: Game, launch: (() => Promise<void>) | undefined, run: (launch?: () => Promise<void>) => void): Promise<void> {
  const { on } = playable(game) ? await gameModes(game.title_id).catch(() => ({ on: null })) : { on: null };
  if (!on || store.get().playing?.title_id === game.title_id) return run(launch);
  ask({
    title: t("Go on with {title}?", { title: said(on.title) }),
    text: `${t("{title} starts in the game mode {mode}.", { title: game.title, mode: said(on.title) })} ${MODE_KEEPS}`,
    confirm: t("Play {title}", { title: said(on.title) }),
    other: { label: t("Play normally"), run: () => run(switching(game, false, launch)) },
    starts: true,
    goesOn: true,
    run: () => run(launch),
  });
}

function quitGame(): void {
  const { playing } = store.get();
  if (!playing) return;
  ask({
    title: t("Quit {title}?", { title: playing.title }),
    about: playing.title_id,
    text: t("Anything not saved in the game is lost."),
    confirm: t("Quit game"),
    run: () => {
      quitting = true;
      render(false);
      void stopGame();
    },
  });
}

/// Never while a game runs, so the item is only in the menu when none is.
async function updateOmoio(): Promise<void> {
  closeMenu();
  say(t("Restarting to update…"));
  const blocked = await restartToUpdate();
  if (blocked) say(blocked);
}

function quitOmoio(): void {
  const { playing } = store.get();
  const close = () => void getCurrentWindow().close();
  if (!playing) return close();
  ask({
    title: t("Quit Omoio?"),
    about: playing.title_id,
    text: t("{title} is closed too. Anything not saved in it is lost.", { title: playing.title }),
    confirm: t("Quit Omoio"),
    run: close,
  });
}

// ---- the side menu ----

function menuItem(key: string, label: string, run: () => void, value?: string): HTMLButtonElement {
  const item = navButton("bp-menu-item", key, run);
  item.append(h("span", "", label));
  if (value !== undefined) item.append(h("span", "bp-menu-value", value));
  return item;
}

function drawMenu(): void {
  const panel = h("nav", "bp-menu-panel");
  panel.setAttribute("aria-label", t("Menu"));
  const head = h("div", "bp-menu-head");
  head.innerHTML = MARK;
  head.append(h("span", "", "Omoio"));
  const goTo = (section: Section) => () => {
    closeMenu();
    leaving(() => go(section));
  };
  const leaves = (run: () => void) => () => leaving(run);
  const update = store.get().playing ? null : readyUpdate();
  panel.append(
    head,
    menuItem("menu:home", t("Home ## Big Picture's first page"), goTo("home")),
    menuItem("menu:library", t("Library"), goTo("library")),
    menuItem("menu:settings", t("Settings"), goTo("settings")),
    h("div", "bp-menu-rule"),
    menuItem(
      "menu:start",
      t("Open Omoio in Big Picture"),
      async () => {
        startInBigPicture = !startInBigPicture;
        await setStartInBigPicture(startInBigPicture);
        drawMenu();
        focus(byKey("menu:start", menu));
      },
      startInBigPicture ? t("On") : t("Off")
    ),
    menuItem("menu:exit", t("Exit Big Picture"), leaves(() => void setBigPicture(false))),
    ...(update ? [menuItem("menu:update", t("Restart to update"), leaves(() => void updateOmoio()), update.version)] : []),
    menuItem("menu:quit", t("Quit Omoio"), leaves(quitOmoio))
  );
  const scrim = h("div", "bp-menu-scrim");
  scrim.onclick = closeMenu;
  menu.replaceChildren(scrim, panel);
}

async function openMenu(): Promise<void> {
  menuOpen = true;
  menuReturn = current?.dataset.key;
  drawMenu();
  menu.classList.add("open");
  focus(byKey("menu:home", menu));
  // The setting may have been changed on the Settings screen meanwhile.
  const settings = await getSettings().catch(() => null);
  if (settings && menuOpen && settings.start_in_big_picture !== startInBigPicture) {
    startInBigPicture = settings.start_in_big_picture;
    const at = current?.dataset.key;
    drawMenu();
    focus(byKey(at, menu) ?? byKey("menu:home", menu));
  }
}

function closeMenu(): void {
  menuOpen = false;
  menu.classList.remove("open");
  focus(byKey(menuReturn, mainLayer) ?? focusables(mainLayer)[0]);
}

// ---- over the screen: questions, lists to choose from, a wait for a button ----

function openModal(card: HTMLElement, next: Modal, first?: HTMLElement | null): void {
  modal = { ...next, returnTo: current?.dataset.key };
  dialogLayer.replaceChildren(card);
  dialogLayer.classList.add("open");
  focus(first ?? focusables(dialogLayer)[0]);
  // A wait for a button has nothing to highlight, and the hints still change.
  drawHints();
}

function closeModal(): void {
  const returnTo = modal?.returnTo;
  modal = null;
  dialogLayer.classList.remove("open");
  dialogLayer.replaceChildren();
  focus(byKey(returnTo, menuOpen ? menu : mainLayer) ?? focusables(layer())[0], false);
}

dialogLayer.addEventListener("click", (event) => {
  if (event.target === dialogLayer) modal?.cancel();
});

function ask(next: Question): void {
  const card = h("div", "bp-dialog-card");
  card.setAttribute("role", "alertdialog");
  card.setAttribute("aria-label", next.title);
  if (next.starts) card.dataset.startWaits = "";
  const actions = h("div", "bp-dialog-actions");
  const yes = navButton("bp-btn primary", "question:yes", () => {
    closeModal();
    (next.run ?? next.back)?.();
  });
  yes.textContent = next.confirm;
  onePressAtATime(yes);
  let no: HTMLButtonElement | undefined;
  if (next.run) {
    no = navButton("bp-btn", "question:no", () => {
      closeModal();
      next.other?.run();
    });
    no.textContent = next.other?.label ?? t("Cancel");
    onePressAtATime(no);
    actions.append(no);
  }
  const { third } = next;
  if (third) {
    const never = navButton("bp-btn", "question:third", () => {
      closeModal();
      third.run();
    });
    never.textContent = third.label;
    onePressAtATime(never);
    actions.append(never);
  }
  actions.append(yes);
  card.append(h("div", "bp-dialog-title", next.title), dialogText(next.text), actions);
  // On Cancel, so a press meant for the screen before answers nothing.
  const cancel = () => {
    closeModal();
    next.back?.();
  };
  openModal(card, { cancel, about: next.about }, next.goesOn ? yes : (no ?? yes));
}

/// A question that didn't come from a press here, until there is room for it.
let waiting: Question | null = null;
/// The one of those on the screen.
let outside: HTMLElement | null = null;

/// Asks this over whatever Big Picture shows, once nothing else is up and no
/// game runs. It takes the place of the one asked before, and null takes that
/// one back.
export function askOverBigPicture(next: Question | null): void {
  waiting = next;
  if (outside?.isConnected && modal) closeModal();
  outside = null;
  askWaiting();
}

function askWaiting(): void {
  if (!waiting || !showing || starting || modal || menuOpen || store.get().playing || !store.get().bigPicture) return;
  const next = waiting;
  waiting = null;
  // What was said on the way here is over.
  toast.classList.remove("on");
  ask(next);
  outside = dialogLayer.firstElementChild as HTMLElement;
}

/// How loud this game is, chosen from a list and heard at once in a game that
/// runs.
function volumeButton({ title_id }: Game): HTMLElement {
  const button = navButton("bp-btn", "game:volume", async () => {
    const steps = [100, 90, 80, 70, 60, 50, 40, 30, 20, 10, 0];
    // The desktop's slider has steps between these.
    if (now !== null && !steps.includes(now)) steps.push(now);
    const choices = steps.sort((a, b) => b - a).map((n) => ({ value: String(n), label: t("{percent}%", { percent: n }) }));
    const picked = await pick(t("Volume"), choices, String(now ?? ""), t("For this game only. The PC's own volume stays as it is."));
    if (picked === null) return;
    try {
      await setGameVolume(title_id, Number(picked));
      show(Number(picked));
    } catch (err) {
      say(typeof err === "string" ? err : t("Couldn't change the volume. Try again."));
    }
  });
  button.dataset.game = title_id;
  const count = h("span", "bp-btn-count");
  button.append(t("Volume"), count);
  let now: number | null = null;
  const show = (percent: number | null) => {
    now = percent;
    count.textContent = percent === null ? "" : t("{percent}%", { percent });
    count.classList.toggle("gone", percent === null);
  };
  show(null);
  void gameVolume(title_id).then(show).catch(() => {});
  return button;
}

function pick(title: string, choices: Choice[], chosen: string, note?: string): Promise<string | null> {
  return new Promise((resolve) => {
    const card = h("div", "bp-dialog-card bp-picker");
    card.setAttribute("role", "dialog");
    card.setAttribute("aria-label", title);
    const list = h("div", "bp-pick-list bp-scroll");
    let ticked: HTMLElement | null = null;
    choices.forEach((choice, at) => {
      const on = choice.value === chosen;
      const button = navButton(`bp-pick${on ? " on" : ""}`, `pick:${at}`, () => {
        closeModal();
        resolve(choice.value);
      });
      button.dataset.hint = t("Choose");
      const words = h("span", "", choice.label);
      if (choice.about) words.append(h("span", "bp-pick-about", choice.about));
      button.append(words);
      if (on) {
        button.insertAdjacentHTML("beforeend", icon("check"));
        ticked = button;
      }
      list.append(button);
    });
    card.append(h("div", "bp-dialog-title", title));
    if (note) card.append(h("div", "bp-dialog-text", note));
    card.append(list);
    openModal(
      card,
      {
        cancel: () => {
          closeModal();
          resolve(null);
        },
      },
      ticked
    );
  });
}

/// Each line of `text` as a paragraph of its own.
function dialogText(text: string): HTMLElement {
  const box = h("div", "bp-dialog-text");
  box.append(...text.split("\n").filter((line) => line).map((line) => h("p", "", line)));
  return box;
}

/// What a wait for a press says, with the time left running down once it is
/// on the screen.
function recordCard(title: string, text: string): { card: HTMLElement; words: HTMLElement; run(): void } {
  const card = h("div", "bp-dialog-card");
  card.setAttribute("role", "alertdialog");
  card.setAttribute("aria-label", title);
  const words = h("div", "bp-dialog-text", text);
  words.setAttribute("role", "status");
  const bar = h("div", "bp-record");
  bar.append(h("span", "bp-record-fill"));
  card.append(h("div", "bp-dialog-title", title), words, bar);
  const run = () => {
    bar.classList.remove("run");
    // Laid out full first, so the time left runs down from there.
    void bar.offsetWidth;
    bar.classList.add("run");
  };
  return { card, words, run };
}

function recordKey(title: string, text: string, keys: string[], refused: [string, string][]): Promise<string | null> {
  return new Promise((resolve) => {
    const { card, words, run } = recordCard(title, text);
    const finish = (input: string | null) => {
      stop();
      closeModal();
      resolve(input);
    };
    openModal(card, { cancel: () => finish(null), capture: "keyboard" });
    run();
    const stop = waitForKey({
      area: root,
      keys,
      refused,
      took: finish,
      refuses(why) {
        words.textContent = why ? said(why) : t("That key belongs to Windows or the emulators, so it can't be a button.");
        run();
      },
      over: () => finish(null),
    });
  });
}

/// Waits a few seconds for a press on `device`, or on any pad. A stick
/// pushed a little is not a press, so a pad resting off centre never records.
function record(title: string, text: string, device?: string): Promise<string | null> {
  return new Promise((resolve) => {
    const { card, run } = recordCard(title, text);
    let done = false;
    const finish = (input: string | null) => {
      if (done) return;
      done = true;
      closeModal();
      resolve(input);
    };
    openModal(card, { cancel: () => finish(null), capture: "pad" });
    run();
    const held = async (): Promise<string[]> =>
      (device ? await padInput(device).catch(() => null) : await padsHeld().catch(() => null)) ?? [];
    void (async () => {
      const down = new Set(await held());
      const until = Date.now() + 6000;
      while (!done && Date.now() < until) {
        await new Promise((wait) => setTimeout(wait, 60));
        const now = await held();
        const fresh = now.find((input) => !down.has(input) && !/^(LS|RS) [XY][+-]$/.test(input));
        if (fresh) return finish(fresh);
        for (const input of [...down]) if (!now.includes(input)) down.delete(input);
      }
      finish(null);
    })();
  });
}

const kit: Kit = {
  open,
  close,
  redraw(screen) {
    if (showing && top() === screen) render(false);
  },
  ask,
  pick,
  record,
  recordKey,
  say,
  resize: (size) => {
    root.dataset.text = size;
  },
};

// ---- starting a game ----

function drawStarting(): void {
  startingLayer.classList.toggle("open", Boolean(starting));
  if (!starting) {
    heldUp = null;
    startingLayer.replaceChildren();
    focus(byKey(top()?.left) ?? focusables(layer())[0], false);
    return;
  }
  const card = h("div", "bp-starting-card");
  const art = h("div", "bp-starting-art");
  fillArt(art, starting);
  if (heldUp) {
    const title = t("{title} hasn't started yet", { title: starting.title });
    card.setAttribute("role", "alertdialog");
    card.setAttribute("aria-label", title);
    const wait = navButton("bp-btn primary", "starting:wait", keepWaiting);
    wait.textContent = t("Keep waiting");
    const close = navButton("bp-btn", "starting:close", () => void cancelStart());
    close.textContent = t("Close {emulator}", { emulator: heldUp.emulator });
    const actions = h("div", "bp-dialog-actions");
    actions.append(close, wait);
    card.append(art, h("div", "bp-starting-title", title), h("div", "bp-starting-note", heldUp.message), actions);
    startingLayer.replaceChildren(card);
    focus(wait);
    drawHints();
    return;
  }
  const cancel = navButton("bp-btn", "starting:cancel", () => void cancelStart());
  cancel.textContent = stopping ? t("Stopping…") : t("Cancel");
  cancel.setAttribute("aria-disabled", String(stopping));
  card.append(
    art,
    h("div", "bp-starting-title", starting.title),
    h("div", "bp-spinner"),
    h("div", "bp-starting-note", stopping ? t("Stopping the game.") : startingWhy || t("Starting the game.")),
    chordNote(),
    cancel
  );
  startingLayer.replaceChildren(card);
  focus(cancel);
  drawHints();
}

/// "View + Menu while you play…", with the buttons of the pad in hand.
function chordNote(): HTMLElement {
  const [view, menu] = [keycap("Back", family, "pad"), keycap("Start", family, "pad")];
  return view && menu ? capsNote(parts("{view} + {menu} while you play brings you back here.", { view: capped(view), menu: capped(menu) })) : h("div", "bp-chord");
}

/// The same two buttons, for the game waiting behind Big Picture.
function backNote(): HTMLElement {
  const [view, menu] = [keycap("Back", family, "pad"), keycap("Start", family, "pad")];
  return capsNote([...(view && menu ? [capped(view), "+", capped(menu)] : []), t("Back to game")]);
}

function capped(markup: string): Element {
  const holder = h("span");
  holder.innerHTML = markup;
  return holder.firstElementChild!;
}

/// Words with buttons drawn among them.
function capsNote(pieces: (string | Node)[]): HTMLElement {
  const note = h("div", "bp-chord");
  note.append(...pieces.map((piece) => (typeof piece === "string" ? h("span", "", piece.trim()) : piece)));
  return note;
}

/// The remote's moves a Wii game asks for, on the buttons Omoio gives them
/// (backends/dolphin/controllers.rs, `WII`), drawn as on the pad in hand.
function wiiMovesNote(): HTMLElement {
  return capsNote(parts("{shake} shakes the Wii Remote, {push} pushes it forward", { shake: capped(cap("RB")), push: capped(cap("RT")) }));
}

// ---- the top bar and the hints ----

const clock = h("span", "bp-clock");
const timeFormat = new Intl.DateTimeFormat(locale, { hour: "numeric", minute: "2-digit" });

function tick(): void {
  clock.textContent = timeFormat.format(new Date());
}

/// Which pads are plugged in, in the corner, as a console shows it.
function drawPadBadge(): void {
  padBadge.classList.toggle("none", pads.length === 0);
  // Which one it is was said as it came up.
  const low = lowPads.length > 0;
  padBadge.classList.toggle("low", low);
  padBadge.innerHTML = icon(low ? "battery-low" : "gamepad-2");
  if (low) return padBadge.append(h("span", "", t("Low battery")));
  padBadge.append(
    h("span", "", pads.length === 0 ? t("No controller") : pads.length === 1 ? pads[0].name : plural(pads.length, "1 controller", "{n} controllers"))
  );
}

function drawTop(): void {
  const brand = navButton("bp-brand", "top:menu", () => void openMenu());
  brand.setAttribute("aria-label", t("Menu"));
  brand.innerHTML = `${MARK}<span>Omoio</span>`;

  const sections = h("nav", "bp-sections");
  for (const [section, label] of [
    ["home", t("Home ## Big Picture's first page")],
    ["library", t("Library")],
    ["settings", t("Settings")],
  ] as const) {
    const tab = navButton(`bp-section${top().section === section ? " on" : ""}`, `top:${section}`, () => leaving(() => go(section)));
    tab.textContent = label;
    sections.append(tab);
  }

  const right = h("div", "bp-top-right");
  const { playing } = store.get();
  if (playing) {
    const now = navButton("bp-now", "top:now", () => openGame(playing.title_id));
    now.dataset.game = playing.title_id;
    now.append(h("span", "bp-now-dot"), h("span", "", friend.inGame() ? `${playing.title} · ${friendName(friend.session())}` : playing.title));
    right.append(now);
  }
  tick();
  drawPadBadge();
  right.append(padBadge, clock);
  topBar.replaceChildren(brand, sections, right);
}

function hint(input: string, words: string): HTMLElement | null {
  const shownCap = keycap(input, family, source);
  if (!shownCap || !words) return null;
  const el = h("span", "bp-hint");
  el.innerHTML = shownCap;
  el.append(h("span", "", words));
  return el;
}

function drawHints(): void {
  const shown: (HTMLElement | null)[] = [];
  if (heldUp) {
    shown.push(hint("South", t("Select")), hint("East", t("Keep waiting")));
  } else if (starting) {
    shown.push(hint("East", t("Cancel")));
  } else if (modal?.capture) {
    // On the pad being asked, that button is an answer as any other.
    if (modal.capture !== "pad" || source !== "pad") shown.push(hint("East", t("Cancel")));
  } else if (modal) {
    shown.push(hint("South", current?.dataset.hint ?? t("Select")), hint("East", t("Cancel")));
  } else if (menuOpen) {
    shown.push(hint("South", t("Select")), hint("East", t("Close")));
  } else {
    const deeper = stack.length > 1 || top()?.section !== "home";
    const off = current?.getAttribute("aria-disabled") === "true";
    shown.push(hint("South", off ? "" : (current?.dataset.hint ?? t("Select"))));
    if (deeper) shown.push(hint("East", t("Back")));
    else if (source === "keyboard") shown.push(hint("East", t("Menu")));
    const tabName = top()?.tab ? top().tabName?.() : null;
    if (tabName) {
      const bumpers = h("span", "bp-hint");
      bumpers.innerHTML = `${keycap("LB", family, source) ?? ""}${keycap("RB", family, source) ?? ""}`;
      bumpers.append(h("span", "", tabName));
      shown.push(bumpers);
    }
    shown.push(hint("Start", t("Menu")));
  }
  const left = h("div", "bp-hints-left");
  if (store.get().suspended && source === "pad" && family && !starting) left.append(backNote());
  if (store.get().games?.some((game) => game.cover_source === "rawg")) left.append(rawgCredit());
  hintsBar.replaceChildren(left, ...shown.filter((el): el is HTMLElement => el !== null));
}

// ---- tiles ----

function tile(game: Game, group: string, withMeta: boolean): HTMLButtonElement {
  const { playing } = store.get();
  const open = () => openGame(game.title_id);
  const card = navButton(`bp-tile${playable(game) ? "" : " ghost"}`, `${group}:${game.title_id}`, open, group);
  card.dataset.game = game.title_id;
  card.dataset.hint = t("Open");
  card.title = game.title;
  const art = h("span", "bp-art");
  fillArt(art, game);
  const badge =
    playing?.title_id === game.title_id
      ? [t("Playing ## badge on the game that is running"), "go"]
      : !game.set_up
        ? [t("Not set up"), ""]
        : !game.available
          ? [t("Offline"), "warn"]
          : null;
  if (badge) art.append(h("span", `bp-badge ${badge[1]}`, badge[0]));
  // The same tag as the desktop library's, so a game owned on two consoles
  // tells apart from the sofa too.
  const mixed = consoles().length > 1;
  if (mixed) art.append(h("span", `console-tag ${game.console}`, CONSOLE_SHORT[game.console]));
  card.append(art, h("span", "bp-tile-name", game.title));
  if (withMeta) {
    const played = [lastLabel(game, game.set_up ? t("Not played yet") : "")];
    if (game.last_played || game.played_seconds >= 60) played.push(playTimeText(game.played_seconds));
    const meta = [mixed ? "" : CONSOLE_SHORT[game.console], ...played].filter(Boolean).join(" · ");
    card.append(h("span", "bp-tile-meta", meta));
  }
  return card;
}

function consoles(): Console[] {
  const have = new Set(games().map((game) => game.console));
  return (Object.keys(CONSOLE_SHORT) as Console[]).filter((each) => have.has(each));
}

/// The console the library shows. One picked earlier whose last game has gone
/// shows every game again, as on the desktop.
function onlyConsole(): Console | "" {
  return libraryConsole && consoles().includes(libraryConsole) ? libraryConsole : "";
}

/// A row that slides along by itself rather than scrolling, with the wheel
/// moving the highlight along it for a mouse.
function shelf(title: string, items: HTMLElement[], className = ""): HTMLElement {
  const section = h("section", `bp-shelf ${className}`.trim());
  const rail = h("div", "bp-rail");
  const track = h("div", "bp-track");
  track.append(...items);
  rail.append(track);
  rail.addEventListener(
    "wheel",
    (event) => {
      if (!current || !track.contains(current)) return;
      event.preventDefault();
      move(event.deltaY + event.deltaX > 0 ? "right" : "left");
    },
    { passive: false }
  );
  section.append(h("h2", "bp-shelf-h", title), rail);
  return section;
}

// ---- Home ----

/// The game on the spotlight under the row on Home: its name and what is
/// known about it, for whichever tile is highlighted.
function spotlight(titleId: string): void {
  const spot = screenHost.querySelector<HTMLElement>(".bp-spot");
  const game = gameById(titleId);
  if (!spot || !game || spot.dataset.game === titleId) return;
  spot.dataset.game = titleId;
  // Its name is large under the row now, so its tile leaves it out.
  for (const each of screenHost.querySelectorAll<HTMLElement>(".bp-tile")) {
    each.classList.toggle("told", each.dataset.game === titleId);
  }
  const meta = h("div", "bp-spot-meta");
  meta.append(h("span", "", CONSOLE_SHORT[game.console]));
  if (game.last_played) meta.append(h("span", "", t("Played {when}", { when: whenText(new Date(game.last_played * 1000)) })));
  if (game.played_seconds >= 60) meta.append(h("span", "", t("{when} in all", { when: playTimeText(game.played_seconds) })));
  // Room for a word or two here, so a game played in Omoio says only that;
  // its page gives the reason.
  const played = game.tested ? h("span", "bp-status go", game.tested.label) : null;
  if (played) meta.append(played);
  spot.replaceChildren(h("div", "bp-spot-title", game.title), meta);
  void compatibility(game)?.then((result) => {
    if (spot.dataset.game !== titleId || !result.known) return;
    // The list's rating first, wherever it is shown.
    meta.insertBefore(h("span", `bp-status ${result.tone}`, said(result.label)), played);
  });
}

function nowPlaying(): HTMLElement | null {
  const { playing } = store.get();
  if (!playing) return null;
  const game = gameById(playing.title_id);
  const banner = h("section", "bp-now-banner");
  const art = h("div", "bp-now-art");
  if (game) fillArt(art, game);
  const words = h("div", "bp-now-words");
  words.append(h("div", "bp-now-label", t("Now playing")), h("div", "bp-now-title", playing.title));
  if (friend.inGame()) words.append(h("div", "bp-now-friend", sessionLine(friend.session())));
  const actions = h("div", "bp-now-actions");
  const resumeButton = navButton("bp-btn primary", "now:resume", () => void resume(), "now");
  resumeButton.innerHTML = `${icon("play")}<span>${t("Resume")}</span>`;
  resumeButton.dataset.hint = t("Resume");
  const quit = navButton("bp-btn", "now:quit", quitGame, "now");
  quit.textContent = quitting ? t("Quitting…") : t("Quit game");
  if (quitting) {
    resumeButton.setAttribute("aria-disabled", "true");
    quit.setAttribute("aria-disabled", "true");
  }
  for (const button of [resumeButton, quit]) button.dataset.game = playing.title_id;
  actions.append(resumeButton, quit);
  banner.append(art, words, actions);
  return banner;
}

/// The row of everything that isn't a game and has no place in the bar at
/// the top.
function moreRow(): HTMLElement {
  const cards: [string, string, string, IconName, () => void][] = [
    [
      "controllers",
      t("Controllers"),
      pads.length === 0 ? t("None plugged in") : pads.length === 1 ? pads[0].name : plural(pads.length, "1 plugged in", "{n} plugged in"),
      "gamepad-2",
      () => openSettings("controllers"),
    ],
    ["system", t("System"), t("Computer and emulators"), "cpu", () => openSettings("system")],
  ];
  if (store.get().joining && (friend.side() !== "host" || !friend.isOn())) {
    cards.unshift(["join", JOIN, friend.isOn() ? t("Joining a friend") : friend.isAway() && friend.session().side === "friend" ? JOIN_AGAIN : t("Type their code"), "user-round", () => openFriend(null)]);
  }
  if (store.get().showsSkylanders) {
    cards.unshift(["skylanders", "Skylanders", t("Levels and time played"), "person-standing", () => open(skylandersScreen(kit, cap))]);
  }
  const items = cards.map(([id, title, sub, mark, run]) => {
    const card = navButton("bp-card", `more:${id}`, run, "more");
    card.innerHTML = `<span class="bp-card-icon">${icon(mark)}</span>`;
    const words = h("span", "bp-card-words");
    words.append(h("span", "bp-card-title", title), h("span", "bp-card-sub", sub));
    card.append(words);
    return card;
  });
  return shelf(t("More"), items, "bp-more");
}

function emptyLibrary(): HTMLElement {
  const empty = h("div", "bp-empty");
  const exit = navButton("bp-btn", "empty:exit", () => void setBigPicture(false));
  exit.textContent = t("Exit Big Picture");
  empty.append(
    h("div", "bp-empty-title", t("No games yet")),
    h(
      "div",
      "bp-empty-text",
      t("Games are added from the desktop: drop a game onto Omoio's window, or use Import game. Played with RPCS3, Dolphin, Cemu, Azahar or Citra before? Use Bring over there, in Settings, under Emulators.")
    ),
    exit
  );
  return empty;
}

function home(): Screen {
  return {
    section: "home",
    first() {
      const { playing, suspended } = store.get();
      if (playing && suspended) return "now:resume";
      const first = homeGames()[0];
      return first ? `home:${first.title_id}` : "empty:exit";
    },
    draw() {
      const screen = h("div", "bp-screen bp-scroll bp-home");
      const banner = nowPlaying();
      if (banner) screen.append(banner);
      const list = homeGames();
      if (list.length === 0) screen.append(emptyLibrary());
      else screen.append(shelf(t("Your games"), list.map((game) => tile(game, "home", false))), h("div", "bp-spot"));
      screen.append(moreRow());
      return screen;
    },
  };
}

/// Games that can be played, the ones played most lately first.
function homeGames(): Game[] {
  return games()
    .filter((game) => game.set_up)
    .sort(byPlay("last"));
}

// ---- Library ----

function library(): Screen {
  const screen: Screen = {
    section: "library",
    first() {
      const first = libraryGames()[0];
      return first ? `library:${first.title_id}` : "empty:exit";
    },
    draw() {
      const page = h("div", "bp-screen bp-scroll bp-library");
      const head = h("div", "bp-library-head");
      const all = games();
      const shown = libraryGames();
      head.append(
        h("h1", "bp-page-title", t("Library")),
        h("span", "bp-count", plural(shown.length, "1 game", "{n} games"))
      );
      if (all.length > 1) {
        const { librarySort } = store.get();
        const sort = navButton("bp-btn", "library:sort", async () => {
          const picked = await pick(t("Sort by"), LIBRARY_SORTS, librarySort);
          if (picked) store.setLibrarySort(picked as LibrarySort);
          render(false);
        });
        sort.textContent = t("Sort: {order}", { order: LIBRARY_SORTS.find(({ value }) => value === librarySort)!.label });
        head.append(sort);
      }
      const kinds = consoles();
      if (kinds.length > 1) {
        // Changed with the bumpers, and clicked with a mouse; the highlight
        // stays on the games.
        const tabs = h("div", "bp-tabs");
        tabs.innerHTML = keycap("LB", family, source) ?? "";
        for (const kind of ["", ...kinds] as (Console | "")[]) {
          const tab = h("button", `bp-tab${kind === onlyConsole() ? " on" : ""}`, kind ? CONSOLE_SHORT[kind] : t("All"));
          tab.tabIndex = -1;
          tab.onclick = () => {
            libraryConsole = kind;
            screen.left = undefined;
            render(false);
          };
          tabs.append(tab);
        }
        tabs.insertAdjacentHTML("beforeend", keycap("RB", family, source) ?? "");
        head.append(tabs);
      }
      page.append(head);
      if (all.length === 0) {
        page.append(emptyLibrary());
        return page;
      }
      const grid = h("div", "bp-grid");
      grid.append(...shown.map((game) => tile(game, "library", true)));
      page.append(grid);
      return page;
    },
    tab(step) {
      const kinds: (Console | "")[] = ["", ...consoles()];
      if (kinds.length < 3) return;
      const at = kinds.indexOf(onlyConsole());
      libraryConsole = kinds[(at + step + kinds.length) % kinds.length];
      screen.left = undefined;
      render(false);
    },
    tabName: () => (consoles().length > 1 ? t("Console") : null),
  };
  return screen;
}

/// Every game, those that can be played first, each group by name.
function libraryGames(): Game[] {
  const only = onlyConsole();
  return games()
    .filter((game) => !only || game.console === only)
    .sort((a, b) => Number(b.set_up) - Number(a.set_up) || byPlay(store.get().librarySort)(a, b));
}

// ---- a game's page ----

function gamePage(titleId: string, section: Section): Screen {
  let trophies: Trophies = { sets: [], waiting: false, missing: false };
  let modes: GameModes = { offered: false, on: null, paused: null };
  /// Play, or the first thing on the page that can be pressed when it can't.
  let landing = "game:primary";
  const screen: Screen = {
    section,
    first: () => landing,
    draw() {
      landing = "game:primary";
      const page = h("div", "bp-screen bp-scroll bp-page");
      const game = gameById(titleId);
      if (!game) {
        page.append(h("div", "bp-empty-title", t("This game isn't in your library any more.")));
        return page;
      }
      const { playing } = store.get();
      const running = playing?.title_id === titleId;

      const art = h("div", "bp-page-art");
      fillArt(art, game);

      const info = h("div", "bp-page-info");
      const meta = h("div", "bp-page-meta");
      meta.append(h("span", "", CONSOLE_SHORT[game.console]), h("span", "bp-mono", game.title_id));
      const version = game.running_version;
      if (version) meta.append(h("span", "bp-mono", `v${version}`));
      if (game.set_up && game.size_bytes > 0) meta.append(h("span", "bp-mono", sizeText(game.size_bytes)));

      const actions = h("div", "bp-page-actions");
      // Another press while the first one gets the game going is nothing.
      const starts = (launch?: () => Promise<void>) => void (isStarting() || play(game, launch));
      const primary = navButton("bp-btn primary big", "game:primary", () => (running ? void resume() : starts()));
      primary.dataset.game = titleId;
      const { on } = modes;
      const goes = running ? t("Resume") : on ? t("Play {title}", { title: said(on.title) }) : t("Play");
      primary.innerHTML = `${icon("play")}<span>${goes}</span>`;
      primary.dataset.hint = goes;
      if (!running && !playable(game)) primary.setAttribute("aria-disabled", "true");
      actions.append(primary);
      if (running) {
        const quit = navButton("bp-btn big", "game:quit", quitGame);
        quit.dataset.game = titleId;
        quit.textContent = quitting ? t("Quitting…") : t("Quit game");
        if (quitting) {
          quit.setAttribute("aria-disabled", "true");
          primary.setAttribute("aria-disabled", "true");
        }
        actions.append(quit);
        if (on) {
          const leave = navButton("bp-btn big", "game:leave", () => void leaveMode(game));
          leave.dataset.game = titleId;
          leave.textContent = t("Leave {title}", { title: said(on.title) });
          actions.append(leave);
        }
      }

      // The game mode it starts in, and the way round it. Read again each time
      // the page is drawn, since one can have been started or left in the game.
      if (game.portal_menu && playable(game)) {
        void gameModes(titleId)
          .then((found) => {
            if (JSON.stringify(found) === JSON.stringify(modes)) return;
            modes = found;
            kit.redraw(screen);
          })
          .catch(() => {});
      }
      const mode = on ?? (running ? null : modes.paused);
      if (mode && !running) {
        const other = navButton("bp-btn big", on ? "game:normally" : "game:mode", () => starts(switching(game, !on)));
        other.dataset.game = titleId;
        other.textContent = on ? t("Play normally") : t("Play {title}", { title: said(mode.title) });
        actions.append(other);
      }

      const now = friend.session();
      const theirs = friend.isHosting(game);
      if (theirs || (game.friend && playable(game) && !running)) {
        const button = navButton("bp-btn big", "game:friend", () => openFriend(game));
        button.dataset.game = titleId;
        button.dataset.hint = t("Open");
        button.textContent = theirs ? (friend.inGame() ? t("Playing with {name}", { name: friendName(now) }) : sessionLine(now)) : PLAY_WITH;
        actions.append(button);
      } else if (running && friend.canInvite()) {
        const button = navButton("bp-btn big", "game:friend", () => openFriend(game));
        button.dataset.game = titleId;
        button.textContent = INVITE;
        actions.append(button);
      }

      // Only what this game's emulator offers, as on the desktop.
      const extras = h("div", "bp-page-actions bp-page-extras");
      const offers: [boolean, string, string, () => Screen][] = [
        [game.features.settings, "picture", PICTURE_AND_RATE, () => gameOptionsScreen(kit, game, section, "picture")],
        [game.features.settings, "settings", t("Settings"), () => gameOptionsScreen(kit, game, section)],
        [game.features.actions, "buttons", GAME_BUTTONS, () => gameButtonsScreen(kit, game, section)],
        [game.features.settings, "slow", SLOW.title, () => helpScreen(SLOW, kit, game, section, openGame)],
        // Windows has a volume for every emulator.
        [true, "sound", SOUND.title, () => helpScreen(SOUND, kit, game, section, openGame)],
        [game.features.packs, "packs", t("Community packs"), () => packsScreen(kit, game, section)],
        [game.features.saves, "saves", t("Saved games"), () => savesScreen(kit, game, section)],
      ];
      for (const [offered, id, label, make] of offers) {
        if (!offered || !game.set_up) continue;
        const button = navButton("bp-btn", `game:${id}`, () => open(make()));
        button.dataset.game = titleId;
        button.textContent = label;
        if (id === "sound") extras.append(volumeButton(game));
        extras.append(button);
        if (id === "picture") {
          void gameSettings(titleId)
            .then((settings) => button.append(h("span", "bp-btn-count", pictureAndRate(settings))))
            // Its screen says why.
            .catch(() => {});
        }
      }
      if (game.toy_menu && playable(game) && !running) {
        const guide = navButton("bp-btn", "game:toy-guide", () => void showToyGuide(game, () => void play(game)));
        guide.dataset.game = titleId;
        guide.textContent = t("How to play without the toys");
        extras.append(guide);
      }
      // Read again each time the page is drawn, since coming back from the
      // game can bring a new one, and drawn again only when that changes it.
      if (game.set_up) {
        void gameTrophies(titleId).then((found) => {
          if (JSON.stringify(found) === JSON.stringify(trophies)) return;
          trophies = found;
          kit.redraw(screen);
        }).catch((err: unknown) => console.warn("Couldn't read a game's trophies:", err));
      }
      if (hasTrophies(trophies)) {
        const shown = trophies;
        const button = navButton("bp-btn", "game:trophies", () => open(trophiesScreen(kit, game, section, shown)));
        button.dataset.game = titleId;
        button.append(t("Trophies"));
        if (shown.sets.length > 0) button.append(h("span", "bp-btn-count", trophyProgress(shown).text));
        extras.append(button);
      }

      if (game.portal_menu && playable(game)) {
        const button = navButton("bp-btn", "game:modes", () => void openModes(game));
        button.dataset.game = titleId;
        button.textContent = t("Game modes");
        extras.append(button);
      }

      const notes = h("div", "bp-page-notes");
      const note = !game.set_up
        ? t("Import this game's files from the desktop to play it.")
        : !game.available
          ? game.drive_away
            ? t("Connect the drive this game is on to play it.")
            : t("This game's files aren't where they were. Show Omoio where they are now with Find game on the desktop.")
          : needsFirmware(game)
            ? FIRMWARE_FIRST
            : running && !game.features.quiet_behind
            ? t("The game still hears the controller while Big Picture is open.")
            : "";
      if (note) notes.append(h("p", "bp-page-note", note));
      // Choosing the file takes a file picker, which belongs on the desktop.
      if (needsFirmware(game) && playable(game)) {
        const sony = navButton("bp-btn", "game:firmware", getFirmware);
        const stop = navButton("bp-btn", "game:firmware-stop", stopLooking);
        stop.textContent = t("Stop looking");
        for (const button of [sony, stop]) button.dataset.game = titleId;
        extras.prepend(sony, stop);
        const says = h("p", "bp-page-note");
        says.setAttribute("role", "status");
        notes.append(says);
        followFirmware(says, () => {
          const now = firmwareIs();
          sony.textContent = getFirmwareSays();
          sony.classList.toggle("gone", now === "installing");
          stop.classList.toggle("gone", now !== "looking");
          const { text } = firmwareSays();
          if (says.textContent !== text) says.textContent = text;
          says.classList.toggle("gone", !text);
          if ((current === sony || current === stop) && current.classList.contains("gone")) {
            focus(sony.classList.contains("gone") ? primary : sony);
          }
        });
      }
      const menuNote = said(game.portal_note ?? game.toy_note ?? "");
      if (menuNote) notes.append(h("p", "bp-page-note", menuNote));
      if (game.advice?.problem) notes.append(h("p", "bp-page-note", said(game.advice.problem)));
      if (game.advice?.says) notes.append(h("p", "bp-page-note", said(game.advice.says)));
      if (game.figures_note) notes.append(h("p", "bp-page-note", said(game.figures_note)));
      if (game.toy_menu && game.figure_pictures && playable(game)) {
        const button = navButton("bp-btn gone", "game:pictures", () =>
          void (figureRead(titleId).running ? stopFigures(titleId) : readPictures(game))
        );
        button.dataset.game = titleId;
        extras.append(button);
        const pictures = h("p", "bp-page-note");
        notes.append(pictures);
        let found: FigurePictures | null = null;
        const draw = () => {
          const read = figureRead(titleId);
          const toGet = found?.to_get && read.got === null;
          button.classList.toggle("gone", !read.running && !toGet);
          button.textContent = read.running ? t("Stop reading pictures") : t("Get pictures");
          pictures.textContent = read.running
            ? read.step === "copy"
              ? t("Making a temporary copy of the game, {percent}%", { percent: read.percent })
              : t("Reading the pictures from your game, {percent}%", { percent: read.percent })
            : (found && !found.names.length && read.got === null && picturesWords(titleId, found)) ||
              (toGet ? t("The menu shows Omoio's own drawings of the figures. Get pictures reads the game's own.") : "");
          pictures.classList.toggle("gone", !pictures.textContent);
          if (current === button && button.classList.contains("gone")) focus(primary);
        };
        followRead(button, draw);
        void figurePictures(titleId)
          .then((now) => {
            found = now;
            draw();
          })
          .catch(() => {});
      } else if (game.toy_menu && playable(game)) notes.append(h("p", "bp-page-note", unreadableWords(game.toy)));
      if (playable(game)) {
        const missing = h("p", "bp-page-note gone");
        notes.prepend(missing);
        void filesMissing(titleId)
          .then((why) => {
            missing.textContent = why;
            missing.classList.toggle("gone", !why);
          })
          .catch(() => {});
        const button = navButton("bp-btn", "game:files", () => void pressFilesCheck(titleId));
        button.dataset.game = titleId;
        extras.append(button);
        const says = h("p", "bp-page-note");
        notes.append(says);
        followRead(button, () => {
          const { running, percent, said: how } = filesCheck(titleId);
          button.textContent = running ? t("Stop checking files") : t("Check the game's files");
          says.textContent = running ? t("Reading every file, {percent}%. A large game can take a while.", { percent }) : how;
          says.classList.toggle("gone", !says.textContent);
        });
      }
      const when = playedText(game);
      if (when) notes.append(h("p", "bp-page-quiet", when));
      const runs = h("div", "bp-page-runs");
      notes.append(runs);
      void compatibility(game)?.then((result) => {
        if (!result.known || !runs.isConnected) return;
        runs.append(h("span", `bp-status ${result.tone}`, said(result.label)), h("span", "", said(result.explanation)));
      });
      // Said with or without a rating above it, as on the desktop.
      if (game.tested) {
        const played = h("div", "bp-page-runs");
        played.append(h("span", "bp-status go", said(game.tested.label)), h("span", "", said(game.tested.reason)));
        notes.append(played);
      }
      if (game.console === "wii") notes.append(wiiMovesNote());
      if (playable(game) && family) notes.append(chordNote());

      info.append(meta, h("h1", "bp-page-title", game.title), actions);
      if (!running && !playable(game)) landing = extras.querySelector<HTMLElement>(".nav:not(.gone)")?.dataset.key ?? landing;
      if (mode) {
        info.append(
          h(
            "p",
            "bp-page-note bp-page-mode",
            running
              ? t("{title} is on. To leave it, the portal menu opens over the game and takes its Skylanders off.", { title: said(mode.title) })
              : on
                ? `${t("Starts in the game mode {title}.", { title: said(mode.title) })} ${MODE_KEEPS}`
                : t("{title} is paused. Play starts the game normally.", { title: said(mode.title) }),
          ),
        );
      }
      if (extras.childElementCount > 0) info.append(extras);
      info.append(notes);
      page.append(art, info);
      return page;
    },
  };
  return screen;
}

// ---- drawing ----

/// Draws the screen on top again. `entering` plays the way in, for a screen
/// newly opened; a redraw of the same screen keeps still and keeps its place.
function render(entering: boolean): void {
  const screen = top();
  if (!screen) return;
  const scrolled = entering
    ? []
    : [...screenHost.querySelectorAll<HTMLElement>(".bp-scroll")].map((el) => el.scrollTop);
  friend.onShow("tv", screen === friendPage);
  root.classList.toggle("hero", stack.length === 1 && screen.section === "home");
  drawTop();
  const el = screen.draw();
  if (entering && !reducedMotion()) el.classList.add("entering");
  screenHost.replaceChildren(el);
  screenHost.querySelectorAll<HTMLElement>(".bp-scroll").forEach((scroller, at) => {
    scroller.scrollTop = scrolled[at] ?? 0;
  });
  drawnFor = drawnFrom();
  if (layer() === mainLayer) {
    focus(byKey(screen.left) ?? byKey(screen.first()) ?? focusables(mainLayer)[0], entering);
  } else {
    drawHints();
  }
}

/// What the screens are drawn from, so a change elsewhere in the app that
/// doesn't touch them never redraws them.
function drawnFrom(): string {
  const { games: all, playing, suspended, showsSkylanders, joining, rpcs3Version, firmwareVersion } = store.get();
  return JSON.stringify([
    all?.map((game) => [game.title_id, game.title, game.cover, game.available, game.set_up, game.played_seconds]),
    playing?.title_id,
    suspended,
    showsSkylanders,
    joining,
    quitting,
    rpcs3Version,
    firmwareVersion,
    friend.session(),
    friend.canInvite(),
    friend.isAway(),
    pads.map((pad) => pad.device),
  ]);
}

async function readPads(): Promise<void> {
  const found = await padsConnected().catch((): Pad[] => []);
  const changed = found.map((pad) => pad.device).join() !== pads.map((pad) => pad.device).join();
  pads = found;
  const next = pads[0]?.family ?? null;
  if (next !== family) {
    family = next;
    if (showing) drawHints();
  }
  if (!changed || !showing) return;
  drawPadBadge();
  for (const screen of stack) screen.padsChanged?.();
  if (drawnFrom() !== drawnFor) render(false);
}

/// Opens the page of the game a desktop shortcut asked for and starts it, or
/// says why it can't be.
export async function playAsked(titleId: string | null, problem: string): Promise<void> {
  if (starting && titleId === starting.title_id) return;
  if (starting && !problem) {
    const other = gameById(titleId ?? undefined)?.title;
    return say(
      other
        ? t("Cancel {title} first, then start {other}.", { title: starting.title, other })
        : t("Cancel {title} first, then start the other one.", { title: starting.title })
    );
  }
  if (!titleId) return say(said(problem));
  const { playing, suspended } = store.get();
  if (playing && !suspended) {
    if (playing.title_id === titleId) return;
    // The question whether to quit the game on the screen would be behind it.
    await setBigPicture(true);
    store.setBigPicture({ on: true, suspended: true });
  }
  // Waited for, so nothing takes the start for over before it has begun.
  await arriving;
  if (!showing) return;
  const game = gameById(titleId);
  if (!game) return;
  if (modal) modal.cancel();
  if (menuOpen) closeMenu();
  openGame(titleId);
  await askWhichWay(game, undefined, (launch) => void play(game, launch));
}

/// Set while Big Picture is coming up.
let arriving: Promise<void> | null = null;

/// Big Picture coming up: over a game waiting behind it, on that game's page
/// with Resume ready, otherwise on Home.
async function arrive(): Promise<void> {
  const [settings] = await Promise.all([getSettings().catch(() => null), readPads()]);
  const { bigPicture: on, playing, suspended } = store.get();
  if (!on) return;
  startInBigPicture = settings?.start_in_big_picture ?? false;
  root.dataset.text = settings?.big_picture_text;
  showButtonsAs(settings?.buttons_shown_as);
  stack.length = 0;
  stack.push(home());
  if (playing && suspended) stack.push(gamePage(playing.title_id, "home"));
  showing = true;
  render(true);
  askWaiting();
}

export function renderBigPicture(): HTMLElement {
  // The desktop says it in the bar over the game, which Big Picture covers.
  void onPadNotFound((message) => {
    if (message && store.get().bigPicture) say(message);
  });

  listen(
    act,
    () => {
      const { bigPicture, playing, suspended } = store.get();
      return bigPicture && showing && !(playing && !suspended && !starting);
    },
    pressed
  );

  // The mouse and Tab move the highlight too.
  root.addEventListener("focusin", (event) => {
    const target = (event.target as HTMLElement).closest<HTMLElement>(".nav");
    if (target && target !== current && layer().contains(target)) focus(target);
  });

  window.setInterval(() => {
    if (showing) tick();
  }, 10_000);
  window.setInterval(() => {
    if (!showing) return;
    void readPads();
    askWaiting();
  }, 4000);

  friend.follow(() => {
    if (!showing || starting) return;
    // More of it is on its own screen than the others say.
    if (top() === friendPage || drawnFrom() !== drawnFor) render(false);
  });
  window.setInterval(() => {
    const left = friend.secondsLeft();
    if (!showing || left === undefined) return;
    for (const each of screenHost.querySelectorAll<HTMLElement>("[data-left]")) each.textContent = joinLeft(left);
  }, 1000);

  let wasSuspended = false;
  store.subscribe((state) => {
    if (!state.bigPicture) {
      showing = false;
      friend.onShow("tv", false);
      menuOpen = false;
      menu.classList.remove("open");
      wasSuspended = false;
      return;
    }
    if (!showing) {
      wasSuspended = state.suspended;
      arriving ??= arrive().finally(() => (arriving = null));
      return;
    }
    if (starting && state.playing?.title_id === starting.title_id) {
      starting = null;
      drawStarting();
    }
    // Brought up over a game that was on the screen: straight to its page.
    if (state.suspended && !wasSuspended && state.playing) {
      wasSuspended = true;
      if (menuOpen) closeMenu();
      if (modal) modal.cancel();
      const page = top().section;
      stack.length = 0;
      stack.push(home(), gamePage(state.playing.title_id, page === "settings" ? "home" : page));
      render(true);
      return;
    }
    wasSuspended = state.suspended;
    if (drawnFrom() !== drawnFor) render(false);
  });

  // Why the emulator wouldn't start the game, which comes right before the
  // game stops, said in place of the guess below.
  // A reason read from the emulator's log comes right after the stop, and is
  // said then: kept, it would be said when the next game stops.
  void onGameRefused((why) => {
    const now = starting ?? store.get().playing;
    if (now?.title_id === why.title_id) refused = why;
    else if (!now && store.get().bigPicture) sayRefused(why);
  });

  void onGameHeldUp(askToWait);
  void onGameStarted((started) => {
    if (waiting?.about === started.title_id) waiting = null;
    if (outside?.isConnected && modal?.about === started.title_id) modal.cancel();
  });

  void onGameStopped((stopped) => {
    if (waiting?.about === stopped.title_id) waiting = null;
    if (modal?.about === stopped.title_id) modal.cancel();
    // Quit and play ends the game before once the new one is asked for,
    // which says nothing about the new one.
    if (starting && starting.title_id !== stopped.title_id) {
      quitting = false;
      return;
    }
    const cancelled = stopping;
    const why = refused;
    refused = null;
    quitting = false;
    stopping = false;
    if (starting) {
      starting = null;
      drawStarting();
      if (!cancelled && why) sayRefused(why);
      else if (!cancelled) say(t("The game closed before it started. Its log is under Logs on the desktop."));
    } else if (why && store.get().bigPicture) {
      sayRefused(why);
    }
    if (showing) render(false);
  });

  // Said once and never over a game. Big Picture doesn't stop for a question
  // about it; the restart waits in the menu.
  let toldOf = "";
  let toldMissed = false;
  onUpdateChange(() => {
    const missed = missedUpdate();
    if (missed && !toldMissed && showing && !store.get().playing) {
      toldMissed = true;
      say(t("Omoio {version} wasn't installed. Try again in Settings on the desktop, or download it from omoio.app.", { version: missed }));
    }
    const update = readyUpdate();
    if (!update || update.version === toldOf || !showing || store.get().playing) return;
    toldOf = update.version;
    say(t("Omoio {version} is ready. Restart to update is in the menu.", { version: update.version }));
  });

  return root;
}
