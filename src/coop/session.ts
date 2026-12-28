import {
  controllerView,
  coopAgain,
  coopCancel,
  coopCheck,
  coopCode,
  coopDont,
  coopHands,
  coopInvite,
  coopJoin,
  coopLeave,
  coopLetIn,
  coopMakeRoom,
  coopName,
  coopNotNow,
  coopPasteReply,
  coopRemove,
  coopRestarts,
  coopSeated,
  coopSetName,
  coopState,
  coopWaits,
  coopTurn,
  driverCancel,
  driverInstall,
  coopSystem,
  driverState,
  onCoop,
  onCoopWaits,
  onDriver,
  padsConnected,
  type Game,
} from "../api";
import { store } from "../state";
import { linux } from "../system";
import type { CoopState, Driver, Place, Seat, Turn, Way } from "./types";
import { goneLine, visitedLine, useSystem } from "./words";
import { saidAs, t } from "../language";

/// Playing with a friend as the desktop and Big Picture both show it: what
/// Rust says of the session, and what the player has chosen on the way there.
/// Both draw from here, so a step begun in one goes on in the other.

const NONE: CoopState = { side: null, step: "idle", asked: false, figures: false, duels: false, friendPad: false, hostPad: false };

let now: CoopState = NONE;
/// When the time in `now.secondsLeft` is up, by this PC's clock.
let until: number | undefined;
const listeners = new Set<() => void>();
/// Where the friend screen is open. Pads and the driver are looked for only
/// while it is.
const open = new Set<"desktop" | "tv">();

/// What the host has chosen, for one game.
export interface Hosting {
  titleId: string;
  way: Way | null;
  seat: Seat | null;
  /// Why this game can't be played this way with a friend.
  refused: string;
  /// Null for a game that needs none, and until it has been looked for.
  driver: Driver | null;
  place: Place;
  /// The game runs, and has to start again before a friend can join it.
  restarts: boolean;
  /// Invite was pressed. Nothing is sent before the name is known.
  inviting: boolean;
}

let hosting: Hosting | null = null;
let joinOpen = false;
/// What the friend typed, kept while the screen is drawn again.
export const typed = { code: "", name: "" };

let myName: string | null | undefined;
let said = "";
let busy = false;
/// Who has pressed something since the two were connected.
let pressed = { host: false, friend: false };
/// What the player on this PC holds: a pad, the keyboard, or nothing found.
let holds: "pad" | "keys" | "none" | null = null;
let morePads = false;
let visitedSince: number | undefined;
let visited = "";
let gone = "";
/// The friend has left a game, or asks to come back into it.
let comesBack = false;
let waits = "";
/// The running game that keeps a place for a friend, by its id.
let seated: string | null = null;
/// A code is being asked for, which ends the one before it.
let making = false;

/// A problem the player has put away, which Rust may still say.
let putAway = "";
/// Which side of a session the problem came up on.
let problemOf: CoopState["side"] = null;
/// Whether it came up over a running game, and so is about that one.
let problemInGame = false;

export const session = (): CoopState => now;
/// The same for one side's screen, which knows nothing of a game somebody has
/// left on the other side.
export const sessionOf = (mine: "host" | "friend"): CoopState => (now.side && now.side !== mine ? NONE : now);
export const hostingNow = (): Hosting | null => hosting;
export const ownName = (): string | null | undefined => myName;
/// What went wrong with the last press, in words.
export const problemSaid = (): string => said;
export const isBusy = (): boolean => busy;
export const pressedOnce = () => pressed;
export const holding = () => holds;
export const hasSecondPad = (): boolean => morePads;
/// "You played … with …", after a visit.
export const visitSaid = (): string => visited;
/// What hasn't come home from an earlier session.
export const waitsSaid = (): string => waits;
/// The friend has gone while the host's game goes on.
export const goneSaid = (): string => (gone && waits ? `${gone} ${waits}` : gone);

/// Whether a friend can be invited into the game that runs: nobody is in it
/// or on the way.
export function canInvite(): boolean {
  const { playing } = store.get();
  return playing !== null && Boolean(gameOf(playing.title_id)?.friend) && !isOn();
}

/// Whether the friend in either game has gone, and may ask to come back.
export const isAway = (): boolean => now.step === "away";

/// Whether that friend was in this PC's game.
export const friendIsAway = (): boolean => isAway() && now.side === "host";

/// Whether the host has a code out, or someone is on their way in.
export function isInviting(): boolean {
  return isOn() && now.side === "host" && !inGame();
}

/// What Rust says went wrong, until it is put away.
export function problem(): CoopState["problem"] {
  if (now.problem?.text === putAway || (problemOf && problemOf !== side())) return undefined;
  return now.problem && { ...now.problem, text: saidAs(now.problem.text, "person") };
}

/// Whether a session is on or on its way. One that somebody has left for now
/// keeps nobody from another.
export function isOn(): boolean {
  return now.side !== null && now.step !== "idle" && now.step !== "away";
}

/// Whether the session this PC hosts, or is about to, is in `game`.
export function isHosting(game: Game): boolean {
  if (!isOn() || now.side !== "host") return false;
  return hosting ? hosting.titleId === game.title_id : now.title === game.title;
}

/// Whether the friend is in the host's running game, or may come back to it.
export function inGame(state: CoopState = now): boolean {
  return state.side === "host" && (state.step === "playing" || state.step === "waiting" || state.step === "ending");
}

export function isLong(code: string): boolean {
  return code.includes("omoio1-");
}

export function secondsLeft(): number | undefined {
  return until === undefined ? undefined : Math.max(0, Math.round((until - Date.now()) / 1000));
}

/// Calls `draw` after every change, until what it gives back is called.
export function follow(draw: () => void): () => void {
  listeners.add(draw);
  return () => listeners.delete(draw);
}

export function onShow(where: "desktop" | "tv", on: boolean): void {
  if (on) open.add(where);
  else open.delete(where);
}

function tell(): void {
  for (const draw of [...listeners]) draw();
}

// ---- what Rust says ----

function take(next: CoopState): void {
  const was = now;
  // Linux: a code works once, and one left in the field after a visit that
  // ended is what gets pressed again, or typed after.
  if (linux && was.side === "friend" && was.step !== "idle" && next.step === "idle") typed.code = "";
  now = next;
  until = next.secondsLeft === undefined ? undefined : Date.now() + next.secondsLeft * 1000;
  if (next.problem?.text !== putAway) putAway = "";
  if (next.problem && next.problem.text !== was.problem?.text) {
    problemOf = next.side ?? was.side;
    problemInGame = store.get().playing !== null;
  }
  if (next.step === "idle" || next.step === "inviting") pressed = { host: false, friend: false };
  if (next.hostPad) pressed.host = true;
  if (next.friendPad) pressed.friend = true;
  if (next.step === "ready" && was.step !== "ready") void lookAtPads();

  if (next.step === "away") {
    comesBack = true;
    // The way back is what is shown first.
    if (was.step !== "away" && next.side === "friend") joinOpen = true;
  } else if (next.step !== "asked" && next.step !== "connecting") comesBack = false;
  if (next.side === "friend" && next.step === "playing") {
    visitedSince ??= Date.now();
    visited = "";
  }
  if (visitedSince !== undefined && (next.step === "idle" || next.step === "away")) {
    if (was.title && was.name) visited = visitedLine(was.title, was.name, Math.floor((Date.now() - visitedSince) / 60_000));
    visitedSince = undefined;
    typed.code = "";
  }
  if (inGame(was) && next.step === "idle") {
    gone = store.get().playing && was.name ? goneLine(was.name) : "";
  }
  if (next.step === "inviting" || inGame(next)) gone = "";
  // However it ended, no code is on its way any more.
  if (next.step !== was.step && (next.step === "idle" || next.step === "away") && hosting && !making) hosting.inviting = false;
  if (next.step !== was.step) {
    void lookAtSeat();
    void lookAtWaits();
  }
  tell();
}

void onCoop(take);
void coopState().then(take).catch(() => {});

void onCoopWaits(() => void lookAtWaits());
void lookAtWaits();

async function lookAtWaits(): Promise<void> {
  const found = (await coopWaits().catch(() => null)) ?? "";
  if (found === waits) return;
  waits = found;
  tell();
}

async function lookAtSeat(): Promise<void> {
  const found = await coopSeated().catch(() => null);
  if (found !== seated) {
    seated = found;
    tell();
  }
  inviteAfterRestart();
}

let played: string | undefined;
let known: Game[] | null | undefined;
store.subscribe(({ playing, games }) => {
  // Which games are for two may come in after one was started.
  const listed = games !== known && playing !== null;
  known = games;
  if (playing?.title_id === played) return void (listed && tell());
  played = playing?.title_id;
  if (restarted && !playing) restarted.stopped = true;
  void lookAtSeat();
  if (playing) return void tell();
  gone = "";
  if (problemInGame) putAway = now.problem?.text ?? "";
  tell();
});

/// A new pad, or one pulled out, while both controllers are being tried.
window.setInterval(() => {
  if (now.step === "ready" && open.size > 0 && !store.get().playing) void lookAtPads();
}, 3000);

async function lookAtPads(): Promise<void> {
  const found = await padsConnected().catch(() => null);
  if (!found) return;
  let next: typeof holds = found.length > 0 ? "pad" : "none";
  if (side() === "friend") {
    const hands = await coopHands().catch(() => null);
    next = hands === "keyboard" ? "keys" : hands ? "pad" : "none";
  } else if (hosting) {
    const first = (await controllerView(hosting.titleId).catch(() => null))?.players[0];
    if (first?.pad.handler === "Keyboard") next = "keys";
  }
  if (next === holds && morePads === found.length > 1) return;
  holds = next;
  morePads = found.length > 1;
  tell();
}

/// Does what was pressed, one thing at a time, and keeps what went wrong.
async function run(what: () => Promise<unknown>, failed: string): Promise<boolean> {
  if (busy) return false;
  busy = true;
  said = "";
  tell();
  try {
    await what();
    return true;
  } catch (err) {
    said = typeof err === "string" ? err : failed;
    return false;
  } finally {
    busy = false;
    tell();
  }
}

async function readName(): Promise<void> {
  if (myName !== undefined) return;
  myName = await coopName().catch(() => null);
  tell();
}

// ---- the host ----

const wayKey = (titleId: string) => `friend-way:${titleId}`;

/// The way this game was last played with a friend, to start from.
export function lastWay(game: Game): Way {
  const kept = localStorage.getItem(wayKey(game.title_id));
  return game.friend?.ways.find((way) => way === kept) ?? game.friend?.ways[0] ?? "two";
}

/// Opens the host's side for `game`. A session that is on keeps its own.
export function host(game: Game): void {
  if (isHosting(game) && hosting) return;
  void readName();
  void lookAtPads();
  joinOpen = false;
  said = "";
  if (hosting?.titleId !== game.title_id) {
    if (!isAway()) putAway = now.problem?.text ?? "";
    hosting = { titleId: game.title_id, way: null, seat: null, refused: "", driver: null, place: "elsewhere", restarts: false, inviting: false };
  } else {
    // Whether it has to restart is another matter once it runs.
    hosting = { ...hosting, seat: null, refused: "", inviting: false };
  }
  // Nothing to choose between.
  if (!hosting.way && game.friend?.ways.length === 1) return void chooseWay(game.friend.ways[0]);
  tell();
  if (hosting.way) void look();
}

export function chooseWay(way: Way): void {
  if (!hosting) return;
  hosting = { ...hosting, way, seat: null, refused: "", driver: null, restarts: false, inviting: false };
  localStorage.setItem(wayKey(hosting.titleId), way);
  said = "";
  tell();
  void look();
}

/// Back to the choice between the two ways.
export async function changeWay(): Promise<void> {
  if (now.side === "host" && isOn()) await cancel();
  if (hosting) hosting = { ...hosting, way: null, inviting: false };
  putAway = now.problem?.text ?? "";
  said = "";
  tell();
}

function gameOf(titleId: string): Game | undefined {
  return store.get().games?.find((game) => game.title_id === titleId);
}

/// Looks for what this way needs on this PC: the driver, for a PS3 game, and
/// a place in the game for the friend.
async function look(): Promise<void> {
  const asked = hosting;
  if (!asked?.way) return;
  try {
    if (gameOf(asked.titleId)?.console === "ps3") {
      const driver = await driverState();
      if (hosting !== asked) return;
      asked.driver = driver;
      if (driver.state !== "ready") return tell();
    }
    const [seat, restarts] = await Promise.all([coopCheck(asked.titleId, asked.way), coopRestarts(asked.titleId, asked.way)]);
    if (hosting !== asked) return;
    asked.restarts = restarts;
    asked.seat = seat;
  } catch (err) {
    if (hosting !== asked) return;
    asked.refused = typeof err === "string" ? err : t("Omoio couldn't see what your friend would play with.");
  }
  tell();
}

export function lookAgain(): void {
  if (hosting?.way) chooseWay(hosting.way);
}

/// Goes to the invite. The name is asked for there the first time.
export async function invite(kind: "short" | "long" = "short"): Promise<void> {
  const plan = hosting;
  if (!plan?.way) return;
  const { titleId, way, place } = plan;
  plan.inviting = true;
  said = "";
  await readName();
  if (!myName) return tell();
  making = true;
  // The code there is stops working before there is another.
  if (isInviting()) await coopCancel().catch(() => {});
  await run(() => (kind === "long" ? coopInvite : coopCode)(titleId, way, place), t("Couldn't make a code. Try again."));
  making = false;
}

/// The game that was stopped to make a place for a friend, who is invited
/// once it runs again.
let restarted: { titleId: string; stopped: boolean } | null = null;

/// Keeps a place in the game's next start. Stopping it and starting it again
/// comes after.
export async function makeRoom(): Promise<boolean> {
  const plan = hosting;
  if (!plan?.way) return false;
  const { titleId, way } = plan;
  const kept = await run(() => coopMakeRoom(titleId, way), t("Couldn't get the game ready for a friend. Try again."));
  restarted = kept ? { titleId, stopped: !store.get().playing } : null;
  return kept;
}

function inviteAfterRestart(): void {
  // Until it has stopped, it is still the game without a place.
  if (!restarted?.stopped || seated !== restarted.titleId || store.get().playing?.title_id !== seated) return;
  const { titleId } = restarted;
  restarted = null;
  // That start came to nothing, and this one is with a friend who is in.
  if (isOn() || making) return;
  if (hosting?.titleId === titleId) void invite();
}

export function inviteOver(place: Place): Promise<void> {
  if (hosting) hosting.place = place;
  return invite(isLong(now.code ?? "") ? "long" : "short");
}

/// Keeps the name friends see. Says whether it was kept.
export function keepName(name: string): Promise<boolean> {
  return run(async () => {
    myName = await coopSetName(name.trim());
  }, t("Couldn't keep that name. Try another."));
}

export function pasteReply(): Promise<boolean> {
  return run(coopPasteReply, t("Couldn't read the code. Copy it once more, then paste it here."));
}

export function letIn(): Promise<boolean> {
  return run(coopLetIn, t("Couldn't let your friend in. Try again."));
}

export function dontLetIn(): Promise<boolean> {
  return run(coopDont, t("That didn't work. Try again."));
}

/// Ends a code, or a try to join, and goes back a step.
export async function cancel(): Promise<void> {
  if (hosting) hosting.inviting = false;
  putAway = now.problem?.text ?? "";
  said = "";
  // Nothing was begun, and the way back for whoever has gone stays.
  if (!isAway() || making) await coopCancel().catch(() => {});
  tell();
}

export function pass(to: Turn): Promise<boolean> {
  return run(() => coopTurn(to), t("Couldn't pass the controller. Try again."));
}

export function remove(): Promise<boolean> {
  return run(coopRemove, t("Couldn't remove your friend. Stop the game to end it."));
}

// ---- the driver ----

/// Where it can come from without Omoio's help, so it is looked for.
const WATCHED = ["missing", "no-permission", "no-module", "declined", "installing", "silent", "no-connection"];

function driverSaid(driver: Driver): void {
  const plan = hosting;
  if (!plan?.driver || plan.driver.state === "ready") return;
  plan.driver = driver;
  tell();
  if (driver.state !== "ready") return;
  // The player asked to host before the driver was there, so it goes on.
  void look().then(() => {
    if (hosting === plan && plan.seat) void invite();
  });
}

void onDriver(driverSaid);
// The driver's words are the system's.
void coopSystem()
  .then(useSystem)
  .catch(() => {});

window.setInterval(async () => {
  if (open.size === 0 || !hosting?.driver || !WATCHED.includes(hosting.driver.state)) return;
  const driver = await driverState().catch(() => null);
  if (driver?.state === "ready") driverSaid(driver);
}, 3000);

export function getDriver(): Promise<boolean> {
  return run(driverInstall, linux ? t("Couldn't start setting it up. Try again.") : t("Couldn't start the download. Try again."));
}

export function stopDriver(): Promise<boolean> {
  return run(driverCancel, linux ? t("Couldn't cancel setting it up.") : t("Couldn't stop the download."));
}

// ---- the friend ----

export function openJoin(): void {
  if (isOn()) return;
  joinOpen = true;
  said = "";
  void readName();
  tell();
}

/// Which side the friend screen shows.
export function side(): "host" | "friend" | null {
  // Somebody who has gone keeps nobody from the other side.
  if (now.side && now.step !== "idle" && !isAway()) return now.side;
  return joinOpen ? "friend" : hosting ? "host" : isAway() ? now.side : null;
}

export function join(): Promise<boolean> {
  visited = "";
  return run(async () => {
    if (!myName) myName = await coopSetName(typed.name.trim());
    await coopJoin(typed.code.trim());
  }, t("Couldn't join. Try again."));
}

/// Asks the host to be let in to the game this player left.
export function joinAgain(): Promise<boolean> {
  return run(coopAgain, t("Couldn't ask. Try again."));
}

/// Stops asking. It can be asked again.
export function notNow(): Promise<boolean> {
  return run(coopNotNow, t("That didn't work. Try again."));
}

/// Whether this player waits to come back into a friend's game.
export const isComingBack = (): boolean => comesBack && now.side === "friend";

export function leave(): Promise<boolean> {
  return run(coopLeave, t("Couldn't leave. Close the game's window."));
}

export function closeVisit(): void {
  visited = "";
  putAway = now.problem?.text ?? "";
  tell();
}

// ---- where each side is ----

export type HostStep = "way" | "seat" | "invite" | "let-in" | "pads" | "playing";

export function hostStep(): HostStep {
  if (now.side === "host") {
    if (inGame()) return "playing";
    if (now.step === "ready") return "pads";
    if (now.step === "asked" || now.step === "connecting") return "let-in";
    if (now.step === "inviting") return "invite";
  }
  if (!hosting?.way) return "way";
  if (problem() && !isAway()) return "invite";
  return hosting.inviting ? "invite" : "seat";
}

export type FriendStep = "away" | "code" | "joining" | "waiting" | "connecting" | "ready" | "playing" | "after";

export function friendStep(): FriendStep {
  if (now.side === "friend") {
    if (now.step === "away") return "away";
    if (now.step === "ready") return "ready";
    // The code to send back, which the host's PC waits for.
    if (now.code) return "connecting";
    // Whose code it is comes with the answer to it.
    if (now.step === "connecting") return now.name ? "connecting" : "joining";
    if (now.step === "asked" || now.step === "inviting") return "waiting";
    if (now.step !== "idle") return "playing";
  }
  if (busy) return "joining";
  return visited ? "after" : "code";
}
