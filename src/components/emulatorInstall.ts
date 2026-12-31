import {
  cancelAzaharInstall,
  cancelCemuInstall,
  cancelDolphinInstall,
  cancelRpcs3Install,
  emulatorVersions,
  installAzahar,
  installCemu,
  installDolphin,
  installRpcs3,
  onAzaharInstallProgress,
  onCemuInstallProgress,
  onDolphinInstallProgress,
  onRpcs3InstallProgress,
  EMULATOR_OF,
  type Console,
  type InstallProgress,
} from "../api";
import { store } from "../state";
import { t } from "../language";

/// Dolphin runs both of its consoles from one install.
const dolphin = { install: installDolphin, progress: onDolphinInstallProgress, cancel: cancelDolphinInstall, runtime: true };

/// How each emulator is downloaded, checked and unpacked. An update is the
/// same install as the first one. `runtime` is whether it needs Microsoft's
/// Visual C++ runtime.
export const INSTALL: Record<
  Console,
  {
    install: () => Promise<string>;
    progress: (handler: (progress: InstallProgress) => void) => Promise<() => void>;
    cancel: () => Promise<void>;
    runtime: boolean;
  }
> = {
  ps3: { install: installRpcs3, progress: onRpcs3InstallProgress, cancel: cancelRpcs3Install, runtime: true },
  wiiu: { install: () => installCemu(), progress: onCemuInstallProgress, cancel: cancelCemuInstall, runtime: true },
  wii: dolphin,
  gamecube: dolphin,
  n3ds: { install: installAzahar, progress: onAzaharInstallProgress, cancel: cancelAzaharInstall, runtime: false },
};

export const STAGE: Record<InstallProgress["stage"], string> = {
  checking: t("Starting"),
  runtime: t("Installing Microsoft's Visual C++ runtime"),
  downloading: t("Downloading"),
  verifying: t("Checking the download"),
  extracting: t("Unpacking"),
  copying: t("Copying…"),
  done: t("Done"),
};

/// How far a download has come, in percent, or null where nobody knows.
export function percentOf({ stage, bytes, total }: InstallProgress): number | null {
  const counted = (stage === "downloading" || stage === "runtime") && total > 0;
  return counted ? Math.min(100, Math.round((bytes / total) * 100)) : null;
}

/// Omoio's own reasons are whole sentences. Anything else comes from what it
/// is built on, and belongs in the log.
export function isReason(err: unknown): err is string {
  return typeof err === "string" && err.endsWith(".");
}

/// The emulators Omoio installs, by the console each is known by, and what
/// they are for.
export const EMULATORS: { console: Console; games: string; needIt: string }[] = [
  { console: "ps3", games: t("PS3 games"), needIt: t("Your PS3 games need it.") },
  { console: "wiiu", games: t("Wii U games"), needIt: t("Your Wii U games need it.") },
  { console: "wii", games: t("Wii and GameCube games"), needIt: t("Your Wii and GameCube games need it.") },
  { console: "n3ds", games: t("Nintendo 3DS games"), needIt: t("Your Nintendo 3DS games need it.") },
];

/// Cemu can also change to another of its builds, which is an install with a
/// button of its own: one for the official or the usual, one for the faster,
/// one for the earlier and back.
type Job = "install" | "switch" | "faster" | "earlier";

/// How far an install has come, or how the last one ended. Kept here rather
/// than with a button, since an install goes on while pages come and go.
interface Install {
  running: boolean;
  job: Job;
  stage: string;
  percent: number | null;
  said: string;
}
const installs = new Map<Console, Install>();
const listeners = new Set<() => void>();

function changed(kind: Console, install: Install): void {
  installs.set(kind, install);
  for (const listener of [...listeners]) listener();
}

export function isInstalling(kind: Console): boolean {
  return installs.get(kind)?.running ?? false;
}

/// Runs at every step of any install. The function returned stops it.
export function onInstalls(listener: () => void): () => void {
  listeners.add(listener);
  return () => listeners.delete(listener);
}

export async function installEmulator(kind: Console, job: Job = "install", install = INSTALL[kind].install): Promise<void> {
  if (isInstalling(kind)) return;
  const how = INSTALL[kind];
  const had = store.get().emulators?.some((one) => EMULATOR_OF[one.console] === EMULATOR_OF[kind] && one.version);
  const at = (stage: string, percent: number | null = null) =>
    changed(kind, { running: true, job, stage, percent, said: "" });
  at(STAGE.checking);
  const unlisten = await how.progress((progress) => {
    // The last word is the install's own answer, below.
    if (progress.stage !== "done") at(STAGE[progress.stage], percentOf(progress));
  });
  let said = "";
  try {
    const version = await install();
    if (kind === "ps3") store.setRpcs3Version(version);
    store.setEmulators(await emulatorVersions());
  } catch (err) {
    console.warn(`Couldn't install ${EMULATOR_OF[kind]}:`, err);
    said =
      err === "cancelled"
        ? had
          ? t("Stopped. {emulator} stays as it was.", { emulator: EMULATOR_OF[kind] })
          : t("Stopped. Nothing was installed.")
        : isReason(err)
          ? err
          : t("Couldn't install {emulator}. Restart Omoio and try again.", { emulator: EMULATOR_OF[kind] });
  } finally {
    unlisten();
    changed(kind, { running: false, job, stage: "", percent: null, said });
  }
}

/// A button that installs an emulator, with its progress and a way to stop in
/// the button's place while it does. Every one for the same emulator and job
/// shows the same install, and one for another job waits.
export function installer(
  kind: Console,
  label: string,
  job: Job = "install",
  how: () => Promise<string> = INSTALL[kind].install
): HTMLElement {
  const box = document.createElement("div");
  box.className = "install";
  box.innerHTML = `
    <button class="small-btn"></button>
    <div class="install-bar">
      <div class="progress-label"><span class="stage"></span><span class="pct"></span></div>
      <div class="progress"><div class="progress-fill"></div></div>
      <button class="link-btn">${t("Stop")}</button>
    </div>
    <div class="install-said" role="status"></div>
  `;
  const start = box.querySelector<HTMLButtonElement>(".small-btn")!;
  const bar = box.querySelector<HTMLElement>(".install-bar")!;
  const stop = box.querySelector<HTMLButtonElement>(".link-btn")!;
  const fill = box.querySelector<HTMLElement>(".progress-fill")!;
  start.onclick = () => {
    void installEmulator(kind, job, how);
    stop.focus();
  };
  stop.onclick = () => void INSTALL[kind].cancel();
  stop.setAttribute("aria-label", t("Stop getting {emulator}", { emulator: EMULATOR_OF[kind] }));

  let seen = false;
  const refresh = () => {
    // The page it was made for has gone.
    if (box.isConnected) seen = true;
    else if (seen) return forget();
    const last = installs.get(kind);
    const install = last?.job === job ? last : undefined;
    const running = install?.running ?? false;
    start.disabled = isInstalling(kind);
    start.classList.toggle("gone", running);
    bar.classList.toggle("gone", !running);
    start.textContent = install?.said ? t("Try again") : label;
    box.querySelector(".install-said")!.textContent = install?.said ?? "";
    box.querySelector(".stage")!.textContent = install?.stage ?? "";
    const percent = install?.percent ?? null;
    box.querySelector(".pct")!.textContent = percent === null ? "" : t("{percent}%", { percent });
    fill.classList.toggle("indeterminate", percent === null);
    fill.style.width = percent === null ? "" : `${percent}%`;
  };
  const forget = onInstalls(refresh);
  refresh();
  return box;
}
