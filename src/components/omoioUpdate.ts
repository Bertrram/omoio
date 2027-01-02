import { check, type Update } from "@tauri-apps/plugin-updater";
import { openUrl } from "@tauri-apps/plugin-opener";
import { getSettings, noteUpdate, playingGame, restartBlocked, updateMissed, updateStarts } from "../api";
import { said, saidIfKnown, t } from "../language";
import { ON_LINUX } from "../linux";
import { isStarting } from "../starts";
import { store } from "../state";

/// Omoio's own updates. GitHub is asked a little after the library loads and
/// every few hours while Omoio stays open, unless Settings says not to. A newer release is downloaded in
/// the background and checked against the public key in tauri.conf.json
/// before it is offered. Installing it closes Omoio, so it is only ever
/// offered, and never while a game is running.

const FIRST_LOOK_MS = 8_000;
const LOOK_EVERY_MS = 4 * 60 * 60 * 1000;

export type UpdatePhase = "idle" | "checking" | "downloading";

let phase: UpdatePhase = "idle";
let ready: Update | null = null;
let looking: Promise<Update | null> | null = null;
/// "Later" was pressed. It lasts until Omoio next starts.
let later = false;
/// The version whose installer was started before this Omoio opened, and that
/// didn't go in.
let missed: string | null = null;
const listeners = new Set<() => void>();

function changed(): void {
  for (const listener of listeners) listener();
}

function setPhase(next: UpdatePhase): void {
  phase = next;
  changed();
}

/// What the release says of itself. It is written in English, after this
/// Omoio was made.
const news = () => saidIfKnown(ready?.body ?? "");

/// The update downloaded and waiting for a restart, if there is one.
export function readyUpdate(): Update | null {
  return ready;
}

export function missedUpdate(): string | null {
  return missed;
}

/// Omoio's log is where a player's update that went wrong can be followed.
/// One that can't be written stops nothing.
function note(what: string): void {
  void noteUpdate(what).catch((err) => console.warn("Couldn't log the update:", err));
}

/// Runs whenever a check starts or ends. The function returned stops it.
export function onUpdateChange(listener: () => void): () => void {
  listeners.add(listener);
  return () => listeners.delete(listener);
}

/// Resolves to the downloaded update, or null when Omoio is up to date.
/// Rejects when GitHub can't be reached or the download fails its check.
/// A second call while one is out waits for the same answer.
export function lookForUpdate(): Promise<Update | null> {
  looking ??= look().finally(() => {
    looking = null;
    setPhase("idle");
  });
  return looking;
}

async function look(): Promise<Update | null> {
  setPhase("checking");
  const found = await check({ timeout: 30_000 }).catch((err: unknown) => {
    note(`couldn't look for one: ${err}`);
    throw err;
  });
  if (!found) {
    // Only possible with an update waiting when the release behind it was
    // taken down, and then it shouldn't be installed either.
    void ready?.close();
    ready = null;
    return null;
  }
  if (found.version === ready?.version) {
    void found.close();
    return ready;
  }
  setPhase("downloading");
  note(`${found.version} found, downloading`);
  try {
    await found.download(undefined, { timeout: 15 * 60_000 });
  } catch (err) {
    void found.close();
    note(`couldn't download ${found.version}: ${err}`);
    throw err;
  }
  void ready?.close();
  ready = found;
  note(`${found.version} downloaded`);
  return found;
}

/// Closes Omoio and runs the downloaded installer, which shows its progress
/// and starts Omoio again when it is done. On Windows the promise never
/// settles when it works, because Omoio has exited. When it can't be done
/// the reason comes back, worded for the player: something is in the way
/// now, or Windows wouldn't start the installer.
export async function restartToUpdate(): Promise<string> {
  if (!ready) return "";
  const { version } = ready;
  note(`restart to ${version} pressed`);
  try {
    // Until its emulator runs, nothing else here knows of it.
    if (isStarting()) {
      note("held back: a game is starting");
      return t("A game is starting. Restart when it has closed.");
    }
    // The store can be a moment behind a game that is only now starting.
    if (store.get().playing || (await playingGame())) {
      note("held back: a game is running");
      return t("A game is running. Restart when it has closed.");
    }
    // The installer ends Omoio at once, whatever it is in the middle of.
    const blocked = await restartBlocked();
    if (blocked) {
      note(`held back: ${blocked}`);
      return said(blocked);
    }
    await updateStarts(version);
    note(`starting the installer of ${version}`);
    await ready.install();
    return "";
  } catch (err) {
    note(`the installer of ${version} didn't start: ${err}`);
    await updateStarts(null).catch(() => undefined);
    return t("The update couldn't start. Windows or an antivirus program may have stopped it. Try again, or download Omoio from omoio.app.");
  }
}

/// Asks once whether the last update went in.
async function askMissed(): Promise<void> {
  missed = await updateMissed().catch(() => null);
  if (missed) changed();
}

/// A quiet card in the corner once an update has downloaded. Hidden while a
/// game runs and in Big Picture, and by the stylesheet while a sheet or an
/// emulator update is on screen, since restarting would cut those short.
function renderPrompt(): HTMLElement {
  const box = document.createElement("div");
  box.className = "omoio-update";
  box.setAttribute("role", "status");
  box.hidden = true;
  box.innerHTML = `
    <div class="omoio-update-h"></div>
    <div class="omoio-update-p"></div>
    <div class="sheet-actions">
      <button class="btn solid"></button>
      <button class="btn ghost"></button>
    </div>
  `;
  const heading = box.querySelector<HTMLElement>(".omoio-update-h")!;
  const notes = box.querySelector<HTMLElement>(".omoio-update-p")!;
  const [restart, dismiss] = box.querySelectorAll<HTMLButtonElement>("button");

  let showing = "";
  const refresh = () => {
    const { playing, bigPicture } = store.get();
    box.hidden = !(missed || (ready && !later)) || !!playing || bigPicture;
    // An update that didn't go in is told first and stays until it is
    // closed: the same update is soon ready again, and its button would
    // otherwise come up under the pointer.
    const now = missed ? `missed ${missed}` : (ready?.version ?? "");
    if (now === showing) return;
    showing = now;
    box.classList.toggle("missed", Boolean(missed));
    heading.textContent = missed ? t("Omoio {version} wasn't installed", { version: missed }) : t("Omoio {version} is ready", { version: ready?.version ?? "" });
    notes.textContent = missed ? t("Windows or an antivirus program may have stopped it. Try again in Settings, under About and updates, or download Omoio from omoio.app.") : news();
    restart.textContent = missed ? t("Open omoio.app") : t("Restart to update");
    dismiss.textContent = missed ? t("Close") : t("Later");
  };

  restart.onclick = async () => {
    if (missed) return void openUrl("https://omoio.app/");
    restart.disabled = dismiss.disabled = true;
    restart.textContent = t("Restarting…");
    const why = await restartToUpdate();
    notes.textContent = why || news();
    // All of it is worth reading, where the news is cut to three lines.
    box.classList.toggle("missed", why !== "");
    restart.disabled = dismiss.disabled = false;
    restart.textContent = t("Restart to update");
    refresh();
  };
  dismiss.onclick = () => {
    if (missed) missed = null;
    else later = true;
    refresh();
  };

  onUpdateChange(refresh);
  store.subscribe(refresh);
  return box;
}

/// Starts the checks and puts the prompt in place. Called once, after the
/// library has loaded. A failed check is only logged: being offline is not
/// something to tell anyone about.
export function startUpdateChecks(): void {
  // There is no updater there (lib.rs).
  if (ON_LINUX) return;
  document.body.appendChild(renderPrompt());
  void askMissed();
  // Read each time, so switching it off counts from the next look. Settings
  // that can't be read mean no look.
  const quietly = async () => {
    try {
      if ((await getSettings()).auto_update) await lookForUpdate();
    } catch (err) {
      console.warn("Couldn't check for an Omoio update:", err);
    }
  };
  window.setTimeout(quietly, FIRST_LOOK_MS);
  window.setInterval(quietly, LOOK_EVERY_MS);
}

/// The Settings line: what is happening, and a button that checks now or,
/// once an update is ready, restarts to install it.
export function updateControls(): HTMLElement[] {
  const status = document.createElement("span");
  status.className = "update-said";
  if (ON_LINUX) {
    status.textContent = t("Omoio can't update itself on Linux yet.");
    return [status];
  }
  const button = document.createElement("button");
  button.className = "small-btn";
  /// What the last press came to. A failure stays until the next press; "Up
  /// to date" gives way to an update found later.
  let answer = "";
  let failed = false;
  let seen = false;

  const refresh = () => {
    // The listener outlives the Settings screen it was made for.
    if (button.isConnected) seen = true;
    else if (seen) {
      stop();
      return;
    }
    button.disabled = phase !== "idle";
    button.textContent = ready ? t("Restart to update") : t("Check for updates");
    if (phase === "checking") status.textContent = t("Checking…");
    else if (phase === "downloading") status.textContent = t("Downloading the update…");
    else if (ready && !failed) status.textContent = t("{version} is ready", { version: ready.version });
    else status.textContent = answer;
  };
  const stop = onUpdateChange(refresh);

  button.onclick = async () => {
    answer = "";
    failed = false;
    if (ready) {
      button.disabled = true;
      status.textContent = t("Restarting…");
      answer = await restartToUpdate();
      failed = answer !== "";
    } else {
      try {
        if (!(await lookForUpdate())) answer = t("Up to date");
      } catch (err) {
        console.warn("Couldn't check for an Omoio update:", err);
        answer = t("Couldn't reach GitHub. Check your internet connection and try again.");
        failed = true;
      }
    }
    refresh();
  };

  refresh();
  return [status, button];
}
