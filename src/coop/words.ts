import { linux as systemLinux } from "../system";
import type { CoopState, Driver, Turn, Way, WithFriend } from "./types";
import { number, saidAs, t } from "../language";

/// What Omoio says about playing with a friend, for every kind of game. Why
/// a code or a line came to nothing is said by Rust, in `CoopState.problem`
/// and `codeNote`, and shown as it comes. What only a game with a toy says is
/// in toy.ts.
///
/// Names come from another PC, so all of this goes in through textContent.

/// Stands in a sentence for the button that opens the menu over a game, and
/// is drawn as it is printed on the pad in hand (`withButton`, button.ts).
export const BUTTON = "[button]";

export const PLAY_WITH = t("Play with a friend");
export const JOIN = t("Join a friend");

export const BETA_NOTE = t("Playing over the internet is new. Some home networks can't connect.");

/// The friend's name, or words for a friend who hasn't said one.
export function friendName(state: CoopState): string {
  return state.name || t("Your friend");
}

/// On the friend's PC, for the host to go on, or to start the game.
export function waitingFor({ name }: CoopState, start = false): string {
  if (start) return name ? t("Waiting for {name} to start the game", { name }) : t("Waiting for your friend to start the game");
  return name ? t("Waiting for {name}", { name }) : t("Waiting for your friend");
}

// ---- choosing how, on the host ----

export const WAYS: Record<Way, { name: string; line: string }> = {
  two: { name: t("Two players"), line: t("Your friend is player 2. Works in games with two players on one TV.") },
  turns: { name: t("Take turns"), line: t("One controller, passed between you. Works in one-player games too.") },
};

/// Whether this way was tried in this game, and when.
export function triedLine(friend: WithFriend, way: Way): string {
  const date = friend.tried.find(([tried]) => tried === way)?.[1];
  return date ? t("Tried in this game on {date}.", { date }) : "";
}

/// What is known of the game itself, under the choice.
export function gameLines(friend: WithFriend): string[] {
  const lines: string[] = [];
  if (friend.tried.length === 0) lines.push(t("Nobody has tried this game with a friend in Omoio yet."));
  if (friend.ways.length > 1 && !triedLine(friend, "two")) {
    lines.push(t("Omoio can't see how many can play this game. If it has no second player, choose Take turns."));
  }
  return lines;
}

export const STEP = {
  way: t("How do you want to play?"),
  seat: (way: Way | null) => (way === "turns" ? t("The controller you share") : t("Your friend's controller")),
  invite: t("Invite your friend"),
  letIn: (state: CoopState) => (state.name ? t("Let {name} in", { name: state.name }) : t("Let your friend in")),
  pads: t("Try both controllers"),
};

export const SECOND_PAD = t("Your own second controller waits while your friend plays, and works again afterwards.");

export const NAME_ASK = t("What should your friend call you?");

// ---- the driver a PS3 game needs ----

export const DRIVER = {
  title: t("One thing first"),
  what: t("PS3 games need a Windows driver before a friend can join. It makes your friend's controller look plugged in to this PC. Your friend doesn't need it."),
  facts: "ViGEmBus 1.22.0 · Nefarius · 6.3 MB",
  how: t("Omoio downloads the makers' own installer from GitHub and opens it. Windows then asks for your permission, since a driver runs deeper in Windows than other programs. It stays until you remove it under Windows' apps."),
  old: t("Its makers stopped updating it in 2023, so a security hole found in it now won't be fixed."),
  get: t("Download and install"),
  heard: t("Other programs that use controllers, such as Steam, hear your friend's too. Close them before you play."),
  hands: t("You need a mouse or keyboard for this step."),
  ready: t("The driver is ready."),
};

const megabytes = (bytes: number) => number(bytes / 1e6, 1);

/// What a PS3 game needs on Linux: nothing to download, only the right to
/// make a controller, which one rule gives.
const LINUX_DRIVER: typeof DRIVER = {
  title: t("One thing first"),
  what: t("PS3 games need one setting before a friend can join. It lets Omoio make your friend's controller look plugged in to this PC. Your friend doesn't need it."),
  facts: t("A udev rule and the uinput module · part of Omoio, nothing is downloaded"),
  how: t("Omoio adds its udev rule (which gives access to uinput, PlayStation and Nintendo controllers, and USB portals) and loads the uinput module. Linux asks for your password, since that is a change for the whole system. They stay until you delete them."),
  old: t("The files are 60-omoio-uinput.rules in /etc/udev/rules.d and omoio-uinput.conf in /etc/modules-load.d."),
  get: t("Set it up"),
  heard: DRIVER.heard,
  hands: DRIVER.hands,
  ready: t("Your friend's controller is set up."),
};

/// What the driver's steps say on Linux.
const LINUX_LINES: Partial<Record<Driver["state"], string>> = {
  installing: t("Linux asks for your password. Type it in the window that opens."),
  declined: t("Nothing was changed."),
  restart: t("Restart your PC to finish. Then choose {button} again.", { button: PLAY_WITH }),
  silent: t("Setting it up didn't work. Restart your PC, then try again."),
};

let linux = false;

/// Says the driver's words for the system Omoio runs on, as Rust names it.
export function useSystem(system: string): void {
  linux = system === "linux";
  if (linux) Object.assign(DRIVER, LINUX_DRIVER);
}

if (systemLinux) useSystem("linux");

/// Whether nothing has been tried yet, so the button sets it up.
export function driverMissing(driver: Driver): boolean {
  return driver.state === "missing" || driver.state === "no-permission" || driver.state === "no-module";
}

/// Where the driver stands, or nothing while it is only missing.
export function driverLine(driver: Driver): string {
  const own = linux ? LINUX_LINES[driver.state] : undefined;
  if (own) return own;
  switch (driver.state) {
    case "ready":
      return DRIVER.ready;
    case "missing":
    case "no-permission":
      return "";
    case "no-module":
      return t("The uinput module isn't loaded yet.");
    case "fetching":
      return t("Downloading, {done} of {total} MB", { done: megabytes(driver.done), total: megabytes(driver.total) });
    case "checking":
      return t("Checking the file");
    case "installing":
      return t("Windows asks for permission. Say yes, then follow the installer.");
    case "declined":
      return t("The driver wasn't installed.");
    case "wrong-file":
      return t("The download isn't the file it should be, so Omoio deleted it. Try again later.");
    case "no-connection":
      return t("Couldn't download the driver. Check your internet connection.");
    case "restart":
      return t("Restart Windows to finish. Then choose Play with a friend again.");
    case "silent":
      return t("The driver was installed but doesn't answer. Restart Windows, then try again.");
  }
}

// ---- the invite ----

export const GETTING_CODE = t("Getting a code");
export const SHORT_NOTE = t("Works for one friend. Give it only to someone you know.");
export const LONG_NOTE_HOME = t("Send this to your friend in a private chat. It works once, for 10 minutes.");
export const LONG_NOTE = t("This code holds your internet address, so send it only to your friend, in a private chat. It works once, for 10 minutes.");
export const LONG_BACK = t("Your friend sends a code back. Copy it, then paste it here.");
export const SERVER_NOTE = t("Short codes use a small server of ours, long codes don't. Over the internet, Omoio asks Cloudflare for your PC's address with either one.");
export const HOME_ASK = t("Is your friend in the same home?");
export const HOME = t("Play over your own network");
export const HOME_ON = t("This code works on your own network only.");
export const ELSEWHERE = t("Play over the internet");

/// "7:42 left to join".
export function joinLeft(seconds: number): string {
  return t("{time} left to join", { time: clock(seconds) });
}

// ---- letting in ----

export function asksLines(state: CoopState): string[] {
  const name = friendName(state);
  return [
    t("{name} wants to join. Only let in someone you know.", { name }),
    t("Playing together shows you each other's internet address. Your friend also sees everything the game shows."),
  ];
}

// ---- both controllers ----

export interface PadWords {
  name: string;
  line: string;
}

export function hostPad(state: CoopState, own: string): PadWords {
  return { name: own || t("You"), line: state.way === "turns" ? t("Starts with the controller") : t("Player 1, this PC") };
}

export function friendPad(state: CoopState): PadWords {
  return { name: friendName(state), line: state.way === "turns" ? t("Can be given it") : t("Player 2, on their own PC") };
}

export const PRESS = t("Press a button");
export const PAD_READY = t("Ready");
export const KEYS = t("Keyboard and mouse");
export const TRY_PAD = t("Press a button. It lights up here.");
export const TRY_KEYS = t("You play on the keyboard and mouse. Press a key you play with, and it lights up here.");
export const PLUG_IN = t("Plug in a controller, then press a button on it.");
export const NO_PAD = t("No controller plugged in");

export function turnsLines(state: CoopState): string[] {
  return [
    state.name
      ? t("Press [button] in the game, then choose Give {name} the controller. Press [button] once to take it back.", { name: state.name })
      : t("Press [button] in the game, then choose Give your friend the controller. Press [button] once to take it back."),
    t("Controllers don't rumble when you take turns."),
  ];
}

export function notPressed(state: CoopState): string {
  return t("{name} hasn't pressed a button yet.", { name: friendName(state) });
}

// ---- joining ----

export const JOIN_ASK = t("Type the code your friend gave you.");
export const JOIN_NOTE = t("Joining shows you and your friend each other's internet address.");
export const WAITING_IN = t("Waiting for your friend to let you in");

export function invitedTo(state: CoopState): string {
  return t("{name} invites you to {title}", { name: friendName(state), title: state.title ?? "" });
}

export function wayLine(state: CoopState): string {
  const where = state.name ? t("The game runs on {name}'s PC.", { name: state.name }) : t("The game runs on your friend's PC.");
  if (!state.way) return where;
  return `${state.way === "turns" ? t("You take turns with one controller.") : t("You are player 2.")} ${where}`;
}

// ---- while playing, on the host ----

/// The state of the line in words, never in colour alone.
export function lineWords(state: CoopState): string {
  if (state.step === "waiting" || state.line === "lost") return t("Lost for now");
  const words = state.line === "slow" ? t("Slow connection") : t("Connected");
  return state.delayMs === undefined ? words : `${words} · ${state.delayMs} ms`;
}

export function turnWords(state: CoopState): { label: string; short: string; to: Turn } | null {
  if (state.way !== "turns" || !state.turn || state.step !== "playing") return null;
  return state.turn === "host"
    ? { label: (state.name ? t("Give {name} the controller", { name: state.name }) : t("Give your friend the controller")), short: t("Give controller"), to: "friend" }
    : { label: t("Take the controller back"), short: t("Take back"), to: "host" };
}

export function removeAsk(state: CoopState): { title: string; text: string; confirm: string } {
  const { name } = state;
  const back = t("{name} needs a new code to come back.", { name: friendName(state) });
  return {
    title: name ? t("Remove {name}?", { name }) : t("Remove your friend?"),
    text: state.step === "ready" ? back : `${back} ${t("The game goes on.")}`,
    confirm: name ? t("Remove {name}", { name }) : t("Remove your friend"),
  };
}

/// "4:38".
export const clock = (seconds: number): string => `${Math.floor(seconds / 60)}:${String(seconds % 60).padStart(2, "0")}`;

const secondsLeft = (left?: number): string => (left === undefined ? "" : left > 60 ? `, ${clock(left)}` : t(", {n} s", { n: left }));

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
    // Taking turns the controller has gone back to the host.
    return now.way === "turns" && was.step === "playing" && was.turn === "friend"
      ? { text: now.name ? t("Lost {name} for now. You have the controller.", { name: now.name }) : t("Lost your friend for now. You have the controller."), stays: false }
      : { text: waitingFor(now) + secondsLeft(left), stays: true };
  }
  if (now.step === "asked") return { text: t("{name} wants to join. Press [button].", { name }), stays: true };
  if (now.step === "inviting" && now.code && now.code !== was.code && !now.code.includes("omoio1-")) return { text: t("Code for your friend: {code}", { code: now.code }), stays: false };
  if (now.step !== "playing") return now.problem && now.problem.text !== was.problem?.text ? { text: saidAs(now.problem.text, "person"), stays: false } : null;
  if (now.problem && now.problem.text !== was.problem?.text) return { text: saidAs(now.problem.text, "person"), stays: false };
  if (was.step === "waiting") return { text: t("{name} is back.", { name }), stays: false };
  if (was.step !== "playing") {
    return {
      text: now.way === "turns" ? (now.name ? t("You have the controller. Press [button] to give it to {name}.", { name: now.name }) : t("You have the controller. Press [button] to give it to your friend.")) : t("{name} is here as player 2.", { name }),
      stays: false,
    };
  }
  if (now.turn !== was.turn) {
    return now.turn === "friend"
      ? { text: t("{name} has the controller. Press [button] to take it back.", { name }), stays: false }
      : { text: t("You have the controller."), stays: false };
  }
  if (now.asked) return { text: t("{name} asks for the controller. Press [button].", { name }), stays: true };
  if (now.line === "slow" && was.line !== "slow") {
    const far = now.delayMs !== undefined && now.delayMs > SLOW_MS;
    return { text: far ? t("The connection is slow, {ms} ms.", { ms: now.delayMs! }) : t("The connection is slow."), stays: false };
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
      return t("Waiting for your friend to use the code");
    case "asked":
      return t("{name} wants to join", { name });
    case "connecting":
      return state.name ? t("Connecting to {name}", { name: state.name }) : t("Connecting to your friend");
    case "ready":
      return t("{name} is ready", { name });
    case "waiting":
      return waitingFor(state) + secondsLeft(left);
    case "away":
      return state.side === "host" ? t("{name} is gone for now", { name }) : awayLines(state)[0];
    case "ending":
      return state.name ? t("Saying goodbye to {name}", { name: state.name }) : t("Saying goodbye to your friend");
    case "playing":
      if (state.way !== "turns" || !state.turn) return t("{name} is playing with you", { name });
      return state.turn === "friend" ? t("{name} has the controller", { name }) : state.asked ? t("{name} asks for the controller", { name }) : t("You have the controller");
  }
}

/// The same on the button over the running game, which has room for a few
/// words.
export function buttonLine(state: CoopState): string {
  if (state.step === "inviting") return !state.code ? GETTING_CODE : state.code.includes("omoio1-") ? t("Code is out") : state.code;
  if (state.step === "asked") return t("{name} wants to join", { name: friendName(state) });
  if (state.step === "connecting") return t("Connecting");
  return friendName(state);
}

/// Wherever a friend is asked into a game that runs.
export const INVITE = t("Invite a player");
export const JOIN_AGAIN = t("Join again");
/// Gives up the way back, for a code to somewhere else.
export const OTHER_CODE = t("Type another code");

/// Before the game stops and starts again with a place for a friend.
export function restartAsk(title: string): { title: string; text: string; confirm: string } {
  return {
    title: t("Restart {title}?", { title }),
    text: t("Everything since you last saved in the game is lost. Then you get a code for your friend."),
    confirm: t("Restart the game"),
  };
}

export const RESTART_WHY = t("This game gives out its controllers when it starts, so it has to restart before a friend can join. Save in the game first.");

/// On the host, for a friend who has gone and can ask to come back.
export function canAsk(state: CoopState): string {
  return state.name
    ? t("{name} can ask to join again while the game runs. Inviting someone else ends that.", { name: state.name })
    : t("Your friend can ask to join again while the game runs. Inviting someone else ends that.");
}

/// On the friend's PC, for a game they can come back into.
export function awayLines(state: CoopState): string[] {
  return [
    state.name ? t("You are out of {name}'s game.", { name: state.name }) : t("You are out of your friend's game."),
    t("You can join again without a new code while the game runs. Your friend lets you in."),
  ];
}

export const CANCEL_INVITE = t("Cancel the invite");

// ---- afterwards ----

export function visitedLine(title: string, name: string, minutes: number): string {
  const [hours, rest] = [Math.floor(minutes / 60), minutes % 60];
  if (minutes < 1) return t("You played {title} with {name}.", { title, name });
  const time = hours ? t("{hours} h {minutes} min", { hours, minutes: rest }) : t("{n} min", { n: minutes });
  return t("You played {title} with {name} for {time}.", { title, name, time });
}

export function goneLine(name: string): string {
  return t("{name} is gone. The game goes on.", { name });
}

/// The words on each thing a problem offers. "swap" needs the friend to
/// host, which starts on the friend's PC.
export const CAN: Record<"home" | "again" | "code" | "long", string> = {
  home: HOME,
  again: t("Try again"),
  code: t("New code"),
  long: t("Use a long code"),
};
