import {
  cancelAzaharInstall,
  cancelCemuInstall,
  cancelDolphinInstall,
  cancelRpcs3Install,
  emulatorUpdates,
  getSettings,
  installAzahar,
  installCemu,
  installDolphin,
  installRpcs3,
  onAzaharInstallProgress,
  onCemuInstallProgress,
  onDolphinInstallProgress,
  onRpcs3InstallProgress,
  playingGame,
  type Console,
  type EmulatorUpdate,
  type InstallProgress,
} from "../api";
import { startWaits } from "../starts";
import { store } from "../state";

/// Dolphin runs both of its consoles from one install.
const dolphin = { install: installDolphin, progress: onDolphinInstallProgress, cancel: cancelDolphinInstall };

/// The same install each emulator gets the first time, so an update is
/// downloaded, checked and unpacked exactly like a fresh one.
const INSTALL: Record<
  Console,
  {
    install: () => Promise<string>;
    progress: (handler: (progress: InstallProgress) => void) => Promise<() => void>;
    cancel: () => Promise<void>;
  }
> = {
  ps3: { install: installRpcs3, progress: onRpcs3InstallProgress, cancel: cancelRpcs3Install },
  wiiu: { install: installCemu, progress: onCemuInstallProgress, cancel: cancelCemuInstall },
  wii: dolphin,
  gamecube: dolphin,
  n3ds: { install: installAzahar, progress: onAzaharInstallProgress, cancel: cancelAzaharInstall },
};

const STAGE: Record<InstallProgress["stage"], string> = {
  checking: "Starting",
  runtime: "Installing Microsoft's Visual C++ runtime",
  downloading: "Downloading",
  verifying: "Checking the download",
  extracting: "Unpacking",
  done: "Done",
};

/// Updates the emulators without asking, once each time Omoio starts, unless
/// Settings says not to.
export async function updateEmulatorsInBackground(): Promise<void> {
  try {
    if ((await getSettings()).auto_update_emulators) await updateEmulators(false);
  } catch (err) {
    console.warn("Couldn't check for emulator updates:", err);
  }
}

/// Brings every installed emulator up to its newest official release and
/// says how many were behind. It never begins one while a game runs. An
/// RPCS3 the player went back to is updated only when they `asked`.
export async function updateEmulators(asked: boolean): Promise<number> {
  const behind = await emulatorUpdates(asked);
  for (const update of behind) {
    let held = false;
    do {
      // A game being started, or waiting for its player to read the guide or
      // answer a question, would meet its own emulator being replaced.
      while (startWaits()) await new Promise((after) => setTimeout(after, 1000));
      // The store hears of a game only once its window is there.
      if (store.get().playing || (await playingGame())) return behind.length;
      // The player can have gone back to an older RPCS3 while the ones before
      // it were downloading.
      held = !asked && update.console === "ps3" && (await getSettings()).hold_rpcs3;
      // Play can have been pressed while those two were answered.
    } while (startWaits());
    if (!held) await updateOne(update);
  }
  return behind.length;
}

async function updateOne(update: EmulatorUpdate): Promise<void> {
  const how = INSTALL[update.console];

  const box = document.createElement("div");
  box.className = "emu-updating";
  box.setAttribute("role", "status");
  box.innerHTML = `
    <div class="progress-label"><span class="stage"></span><span class="pct"></span></div>
    <div class="progress"><div class="progress-fill indeterminate"></div></div>
    <button class="link-btn">Stop</button>
  `;
  const stage = box.querySelector<HTMLElement>(".stage")!;
  const pct = box.querySelector<HTMLElement>(".pct")!;
  const fill = box.querySelector<HTMLElement>(".progress-fill")!;
  box.querySelector<HTMLButtonElement>(".link-btn")!.onclick = () => void how.cancel();
  stage.textContent = `Updating ${update.name}`;
  document.body.appendChild(box);

  const unlisten = await how.progress((progress) => {
    stage.textContent = `Updating ${update.name} · ${STAGE[progress.stage]}`;
    if (progress.stage === "downloading" && progress.total > 0) {
      const done = Math.min(100, Math.round((progress.bytes / progress.total) * 100));
      fill.classList.remove("indeterminate");
      fill.style.width = `${done}%`;
      pct.textContent = `${done}%`;
    } else {
      fill.classList.add("indeterminate");
      fill.style.width = "";
      pct.textContent = "";
    }
  });

  let said: string;
  try {
    const version = await how.install();
    if (update.console === "ps3") store.setRpcs3Version(version);
    said = `${update.name} is updated to ${version}.`;
    store.redraw();
  } catch (err) {
    // A stop comes during the download, before anything is replaced.
    said =
      err === "cancelled"
        ? `Stopped. ${update.name} stays as it was.`
        : `Couldn't update ${update.name}. Omoio tries again next time it starts.`;
  } finally {
    unlisten();
  }

  box.replaceChildren(Object.assign(document.createElement("div"), { textContent: said }));
  setTimeout(() => box.remove(), 6000);
}
