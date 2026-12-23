import type { CoopState, Driver, Turn, Way, WithFriend } from "./types";

/// What Omoio says about playing with a friend, for every kind of game. Why
/// a code or a line came to nothing is said by Rust, in `CoopState.problem`
/// and `codeNote`, and shown as it comes. What only a game with a toy says is
/// in toy.ts.
///
/// Names come from another PC, so all of this goes in through textContent.

/// Stands in a sentence for the button that opens the menu over a game, and
/// is drawn as it is printed on the pad in hand (`withButton`, button.ts).
export const BUTTON = "[button]";

export const PLAY_WITH = "Play with a friend";
export const JOIN = "Join a friend";

export const BETA_NOTE = "Playing over the internet is new. Some home networks can't connect.";

/// The friend's name, or words for a friend who hasn't said one.
export function friendName(state: CoopState): string {
  return state.name || "Your friend";
}

/// The host's name, on the friend's PC.
export function hostName(state: CoopState): string {
  return state.name || "your friend";
}

// ---- choosing how, on the host ----

export const WAYS: Record<Way, { name: string; line: string }> = {
  two: { name: "Two players", line: "Your friend is player 2. Works in games with two players on one TV." },
  turns: { name: "Take turns", line: "One controller, passed between you. Works in one-player games too." },
};

/// Whether this way was tried in this game, and when.
export function triedLine(friend: WithFriend, way: Way): string {
  const date = friend.tried.find(([tried]) => tried === way)?.[1];
  return date ? `Tried in this game on ${date}.` : "";
}

/// What is known of the game itself, under the choice.
export function gameLines(friend: WithFriend): string[] {
  const lines: string[] = [];
  if (friend.tried.length === 0) lines.push("Nobody has tried this game with a friend in Omoio yet.");
  if (friend.ways.length > 1 && !triedLine(friend, "two")) {
    lines.push("Omoio can't see how many can play this game. If it has no second player, choose Take turns.");
  }
  return lines;
}

export const STEP = {
  way: "How do you want to play?",
  seat: (way: Way | null) => (way === "turns" ? "The controller you share" : "Your friend's controller"),
  invite: "Invite your friend",
  letIn: (state: CoopState) => (state.name ? `Let ${state.name} in` : "Let your friend in"),
  pads: "Try both controllers",
};

export const SECOND_PAD = "Your own second controller waits while your friend plays, and works again afterwards.";

export const NAME_ASK = "What should your friend call you?";

// ---- the driver a PS3 game needs ----

export const DRIVER = {
  title: "One thing first",
  what: "PS3 games need a Windows driver before a friend can join. It makes your friend's controller look plugged in to this PC. Your friend doesn't need it.",
  facts: "ViGEmBus 1.22.0 · Nefarius · 6.3 MB",
  how: "Omoio downloads the makers' own installer from GitHub and opens it. Windows then asks for your permission, since a driver runs deeper in Windows than other programs. It stays until you remove it under Windows' apps.",
  old: "Its makers stopped updating it in 2023, so a security hole found in it now won't be fixed.",
  get: "Download and install",
  heard: "Other programs that use controllers, such as Steam, hear your friend's too. Close them before you play.",
  hands: "You need a mouse or keyboard for this step.",
  ready: "The driver is ready.",
};

const megabytes = (bytes: number) => (bytes / 1e6).toFixed(1);

/// Where the driver stands, or nothing while it is only missing.
export function driverLine(driver: Driver): string {
  switch (driver.state) {
    case "ready":
      return DRIVER.ready;
    case "missing":
      return "";
    case "fetching":
      return `Downloading, ${megabytes(driver.done)} of ${megabytes(driver.total)} MB`;
    case "checking":
      return "Checking the file";
    case "installing":
      return "Windows asks for permission. Say yes, then follow the installer.";
    case "declined":
      return "The driver wasn't installed.";
    case "wrong-file":
      return "The download isn't the file it should be, so Omoio deleted it. Try again later.";
    case "no-connection":
      return "Couldn't download the driver. Check your internet connection.";
    case "restart":
      return `Restart Windows to finish. Then choose ${PLAY_WITH} again.`;
    case "silent":
      return "The driver was installed but doesn't answer. Restart Windows, then try again.";
  }
}

// ---- the invite ----

export const GETTING_CODE = "Getting a code";
export const SHORT_NOTE = "Works for one friend. Give it only to someone you know.";
export const LONG_NOTE_HOME = "Send this to your friend in a private chat. It works once, for 10 minutes.";
export const LONG_NOTE = "This code holds your internet address, so send it only to your friend, in a private chat. It works once, for 10 minutes.";
export const LONG_BACK = "Your friend sends a code back. Copy it, then paste it here.";
export const SERVER_NOTE = "Short codes use a small server of ours, long codes don't. Over the internet, Omoio asks Cloudflare for your PC's address with either one.";
export const HOME_ASK = "Is your friend in the same home?";
export const HOME = "Play over your own network";
export const HOME_ON = "This code works on your own network only.";
export const ELSEWHERE = "Play over the internet";

/// "7:42 left to join".
export function joinLeft(seconds: number): string {
  return `${Math.floor(seconds / 60)}:${String(seconds % 60).padStart(2, "0")} left to join`;
}

// ---- letting in ----

export function asksLines(state: CoopState): string[] {
  const name = friendName(state);
  return [
    `${name} wants to join. Only let in someone you know.`,
    "Playing together shows you each other's internet address. Your friend also sees everything the game shows.",
  ];
}

// ---- both controllers ----

export interface PadWords {
  name: string;
  line: string;
}

export function hostPad(state: CoopState, own: string): PadWords {
  return { name: own || "You", line: state.way === "turns" ? "Starts with the controller" : "Player 1, this PC" };
}

export function friendPad(state: CoopState): PadWords {
  return { name: friendName(state), line: state.way === "turns" ? "Can be given it" : "Player 2, on their own PC" };
}

export const PRESS = "Press a button";
export const PAD_READY = "Ready";
export const KEYS = "Keyboard and mouse";
export const TRY_PAD = "Press a button. It lights up here.";
export const TRY_KEYS = "You play on the keyboard and mouse. Press a key you play with, and it lights up here.";
export const PLUG_IN = "Plug in a controller, then press a button on it.";
export const NO_PAD = "No controller plugged in";

export function turnsLines(state: CoopState): string[] {
  return [
    `Press ${BUTTON} in the game, then choose Give ${state.name || "your friend"} the controller. Press ${BUTTON} once to take it back.`,
    "Controllers don't rumble when you take turns.",
  ];
}

export function notPressed(state: CoopState): string {
  return `${friendName(state)} hasn't pressed a button yet.`;
}

// ---- joining ----

export const JOIN_ASK = "Type the code your friend gave you.";
export const JOIN_NOTE = "Joining shows you and your friend each other's internet address.";
export const WAITING_IN = "Waiting for your friend to let you in";

export function invitedTo(state: CoopState): string {
  return `${state.name || "Your friend"} invites you to ${state.title}`;
}

export function wayLine(state: CoopState): string {
  const where = `The game runs on ${state.name ? `${state.name}'s` : "your friend's"} PC.`;
  if (!state.way) return where;
  return `${state.way === "turns" ? "You take turns with one controller." : "You are player 2."} ${where}`;
}

// ---- while playing, on the host ----

/// The state of the line in words, never in colour alone.
export function lineWords(state: CoopState): string {
  if (state.step === "waiting" || state.line === "lost") return "Lost for now";
  const delay = state.delayMs === undefined ? "" : ` · ${state.delayMs} ms`;
  return (state.line === "slow" ? "Slow connection" : "Connected") + delay;
}

export function turnWords(state: CoopState): { label: string; short: string; to: Turn } | null {
  if (state.way !== "turns" || !state.turn || state.step !== "playing") return null;
  return state.turn === "host"
    ? { label: `Give ${state.name || "your friend"} the controller`, short: "Give controller", to: "friend" }
    : { label: "Take the controller back", short: "Take back", to: "host" };
}

export function removeAsk(state: CoopState): { title: string; text: string; confirm: string } {
  const name = state.name || "your friend";
  return {
    title: `Remove ${name}?`,
    text: `${friendName(state)} needs a new code to come back.${state.step === "ready" ? "" : " The game goes on."}`,
    confirm: `Remove ${name}`,
  };
}

/// What Omoio says over the game for a moment. `stays` while it still holds.
export interface Strip {
  text: string;
  stays: boolean;
}

/// Over this, the delay is worth a word.
const SLOW_MS = 100;

/// What changed from `was` to `now` that the host should see over the game.
/// Null when it is nothing new.
export function stripSays(was: CoopState, now: CoopState, left: number | undefined): Strip | null {
  if (now.side !== "host") return null;
  const name = friendName(now);
  if (now.step === "waiting") {
    const wait = left === undefined ? "" : `, ${left} s`;
    // Taking turns the controller has gone back to the host.
    return now.way === "turns" && was.step === "playing" && was.turn === "friend"
      ? { text: `Lost ${name} for now. You have the controller.`, stays: false }
      : { text: `Waiting for ${name}${wait}`, stays: true };
  }
  if (now.step === "asked") return { text: `${name} wants to join. Press ${BUTTON}.`, stays: true };
  if (now.step !== "playing") return now.problem && now.problem.text !== was.problem?.text ? { text: now.problem.text, stays: false } : null;
  if (now.problem && now.problem.text !== was.problem?.text) return { text: now.problem.text, stays: false };
  if (was.step === "waiting") return { text: `${name} is back.`, stays: false };
  if (was.step !== "playing") {
    return {
      text: now.way === "turns" ? `You have the controller. Press ${BUTTON} to give it to ${name}.` : `${name} is here as player 2.`,
      stays: false,
    };
  }
  if (now.turn !== was.turn) {
    return now.turn === "friend"
      ? { text: `${name} has the controller. Press ${BUTTON} to take it back.`, stays: false }
      : { text: "You have the controller.", stays: false };
  }
  if (now.asked) return { text: `${name} asks for the controller. Press ${BUTTON}.`, stays: true };
  if (now.line === "slow" && was.line !== "slow") {
    const delay = now.delayMs !== undefined && now.delayMs > SLOW_MS ? `, ${now.delayMs} ms` : "";
    return { text: `The connection is slow${delay}.`, stays: false };
  }
  return null;
}

/// One line on the host's page and in Big Picture, for a session that is on.
export function sessionLine(state: CoopState, left?: number): string {
  const name = friendName(state);
  switch (state.step) {
    case "idle":
      return "";
    case "inviting":
      return "Waiting for your friend to use the code";
    case "asked":
      return `${name} wants to join`;
    case "connecting":
      return `Connecting to ${state.name || "your friend"}`;
    case "ready":
      return `${name} is ready`;
    case "waiting":
      return `Waiting for ${name}${left === undefined ? "" : `, ${left} s`}`;
    case "ending":
      return `Saying goodbye to ${name}`;
    case "playing":
      if (state.way !== "turns" || !state.turn) return `${name} is playing with you`;
      return state.turn === "friend" ? `${name} has the controller` : state.asked ? `${name} asks for the controller` : "You have the controller";
  }
}

/// The same on the button over the running game, which has room for a few
/// words.
export function buttonLine(state: CoopState): string {
  if (state.step === "inviting") return state.code ? "Code is out" : GETTING_CODE;
  if (state.step === "asked") return `${friendName(state)} wants to join`;
  if (state.step === "connecting") return "Connecting";
  return friendName(state);
}

export const INVITE_AGAIN = "Invite again";
export const CANCEL_INVITE = "Cancel the invite";

// ---- afterwards ----

export function visitedLine(title: string, name: string, minutes: number): string {
  const [hours, rest] = [Math.floor(minutes / 60), minutes % 60];
  const time = minutes < 1 ? "" : hours ? ` for ${hours} h ${rest} min` : ` for ${minutes} min`;
  return `You played ${title} with ${name}${time}.`;
}

export function goneLine(name: string): string {
  return `${name} is gone. The game goes on.`;
}

/// The words on each thing a problem offers. "swap" needs the friend to
/// host, which starts on the friend's PC.
export const CAN: Record<"home" | "again" | "code" | "long", string> = {
  home: HOME,
  again: "Try again",
  code: "New code",
  long: "Use a long code",
};
