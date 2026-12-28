import { open } from "@tauri-apps/plugin-dialog";
import { openUrl } from "@tauri-apps/plugin-opener";
import {
  cancelRpcs3Install,
  installFirmware,
  lookForFirmware,
  onRpcs3InstallProgress,
  type FoundFirmware,
  type InstallProgress,
} from "../api";
import { store } from "../state";
import { dialogExtensions } from "../system";
import { percentOf } from "./emulatorInstall";
import { t } from "../language";

const SONY = "https://www.playstation.com/en-us/support/hardware/ps3/system-software/";

/// Counted from when something last came into the folder.
const LOOK_FOR_MS = 30 * 60_000;

// Kept outside any one prompt: the page around it is drawn afresh whenever the
// store changes, and a prompt drawn mid-install has to show the install, not
// offer to start a second one.
let installing: { version?: string } | null = null;
let failed = "";
/// How far Microsoft's runtime is, while RPCS3 waits for it.
let runtime: InstallProgress | undefined;
/// The looking going on, what it last found, and whether Sony's page is open
/// for it.
let looking: { found: FoundFirmware; until: number; opened: boolean } | null = null;

/// Every place that asks for the firmware. One left for another page can come
/// back, so they are drawn on the page or not.
let prompts: { el: WeakRef<HTMLElement>; draw: () => void }[] = [];

/// Draws `el` now and whenever something about the firmware changes. While one
/// of them is on screen, Omoio may look for the file.
export function followFirmware(el: HTMLElement, draw: () => void): void {
  prompts.push({ el: new WeakRef(el), draw });
  draw();
}

function changed(): void {
  prompts = prompts.filter(({ el }) => el.deref());
  for (const { draw } of prompts) draw();
}

const askedFor = () => prompts.some(({ el }) => el.deref()?.isConnected && el.deref()!.checkVisibility());

/// Installs the firmware from the Downloads folder. When it isn't there, the
/// page Sony publishes it on opens. We never fetch it: the player downloads it
/// there, and Omoio waits for it.
export function getFirmware(): void {
  if (installing) return;
  // The page can be opened again without starting over.
  if (looking) openSony(looking);
  else void look();
}

function openSony(waiting: NonNullable<typeof looking>): void {
  waiting.opened = true;
  waiting.until = Date.now() + LOOK_FOR_MS;
  void openUrl(SONY);
  changed();
}

export function stopLooking(): void {
  if (!looking) return;
  looking = null;
  changed();
}

async function look(): Promise<void> {
  const mine = { found: { state: "nothing" } as FoundFirmware, until: Date.now() + LOOK_FOR_MS, opened: false };
  looking = mine;
  failed = "";
  changed();
  let away = false;
  for (let begin = true; ; begin = false) {
    let found: FoundFirmware;
    try {
      found = await lookForFirmware(begin);
    } catch (err) {
      if (looking !== mine) return;
      if (!mine.opened) openSony(mine);
      failed = typeof err === "string" ? err : t("Omoio can't look in your Downloads folder. Choose the file yourself.");
      return stopLooking();
    }
    if (looking !== mine) return;
    // A page being drawn again is gone for a moment, so once isn't leaving.
    if (!askedFor()) {
      if (away) return stopLooking();
      away = true;
      continue;
    }
    away = false;
    if (found.state === "ready") {
      looking = null;
      await install(found.path, found.version);
      return;
    }
    // A file there has to be seen twice before it is known to be whole.
    if (!mine.opened && !(begin && found.state === "coming")) openSony(mine);
    if (found.state === "coming") mine.until = Date.now() + LOOK_FOR_MS;
    else if (Date.now() > mine.until) {
      failed = t("No firmware came into your Downloads folder, so Omoio stopped looking. If you saved it somewhere else, choose the file.");
      return stopLooking();
    }
    if (JSON.stringify(found) !== JSON.stringify(mine.found)) {
      mine.found = found;
      changed();
    }
  }
}

/// Asks for the file, for whoever has it somewhere else, and installs it.
async function chooseFirmware(): Promise<void> {
  const picked = await open({
    multiple: false,
    directory: false,
    title: t("Choose the PS3 firmware file"),
    filters: [{ name: t("PS3 firmware"), extensions: dialogExtensions(["pup"]) }],
  });
  if (typeof picked !== "string" || installing) return;
  looking = null;
  await install(picked);
}

/// The store hears about the new version, so anything drawn from it redraws.
async function install(path: string, version?: string): Promise<void> {
  installing = { version };
  failed = "";
  runtime = undefined;
  changed();
  const unlisten = await onRpcs3InstallProgress((progress) => {
    runtime = progress.stage === "runtime" ? progress : undefined;
    changed();
  });
  try {
    const now = await installFirmware(path);
    installing = null;
    store.setFirmwareVersion(now);
  } catch (err) {
    console.error("Firmware install failed:", err);
    installing = null;
    failed =
      err === "cancelled"
        ? t("Stopped. The firmware wasn't installed.")
        : typeof err === "string"
          ? err
          : t("Couldn't install that firmware.");
  } finally {
    unlisten();
    changed();
  }
}

/// What there is to say now, and whether it is something wrong.
export function firmwareSays(): { text: string; bad: boolean } {
  if (installing) {
    const { version } = installing;
    return {
      text: runtime
        ? t("Installing Microsoft's Visual C++ runtime first. Windows asks for permission.")
        : version
          ? t("Found firmware {version} in your Downloads folder. Installing it…", { version })
          : t("Installing firmware…"),
      bad: false,
    };
  }
  if (!looking) return { text: failed, bad: true };
  const { found, opened } = looking;
  if (!opened) return { text: t("Looking in your Downloads folder…"), bad: false };
  if (found.state === "unfit") return { text: found.says, bad: true };
  return {
    text:
      found.state === "coming"
        ? t("The file is coming in. Omoio installs it when the download is finished.")
        : t("Press Download PS3 Update on Sony's page, and Keep if your browser asks. Omoio does the rest."),
    bad: false,
  };
}

/// What a press on the button that runs `getFirmware` does now.
export const getFirmwareSays = () => (looking ? t("Open Sony's page") : t("Add firmware"));

export const firmwareIs = () => (installing ? "installing" : looking ? "looking" : "missing");

/// The way to add the firmware from wherever it turned out to be missing: one
/// button that finds it or opens Sony's page, and the file for whoever saved it
/// somewhere else.
export function firmwareActions(): HTMLElement {
  const actions = document.createElement("div");
  actions.className = "row-actions firmware-get";
  actions.innerHTML = `
    <button class="small-btn" data-firmware="sony"></button>
    <button class="small-btn" data-firmware="pick">${t("Choose the file")}</button>
    <button class="link-btn" data-firmware="stop">${t("Stop")}</button>
    <div class="firmware-now">
      <div class="progress-label"><span class="stage" role="status"></span><span class="pct"></span></div>
      <div class="progress"><div class="progress-fill"></div></div>
    </div>
  `;
  const part = <T extends HTMLElement>(which: string) => actions.querySelector<T>(which)!;
  const [sony, pick, stop] = ["sony", "pick", "stop"].map((name) => part<HTMLButtonElement>(`[data-firmware="${name}"]`));
  sony.onclick = getFirmware;
  pick.onclick = () => void chooseFirmware();
  stop.onclick = () => (installing ? void cancelRpcs3Install() : stopLooking());

  followFirmware(actions, () => {
    const now = firmwareIs();
    const { text, bad } = firmwareSays();
    const had = document.activeElement;
    sony.textContent = getFirmwareSays();
    sony.classList.toggle("gone", now === "installing");
    pick.classList.toggle("gone", now === "installing");
    // RPCS3 can't be stopped while it unpacks, only the runtime before it.
    stop.classList.toggle("gone", now === "missing" || (now === "installing" && !runtime));
    stop.setAttribute("aria-label", now === "installing" ? t("Stop installing the firmware") : t("Stop looking for the firmware"));
    // The keyboard stays here when the button it was on goes.
    if (had === stop && stop.classList.contains("gone")) sony.focus();
    const percent = runtime ? percentOf(runtime) : null;
    const stage = part(".stage");
    if (stage.textContent !== text) stage.textContent = text;
    stage.classList.toggle("bad", bad);
    part(".pct").textContent = now !== "installing" || percent === null ? "" : t("{percent}%", { percent });
    part(".progress").classList.toggle("gone", now === "missing" || (now === "looking" && bad));
    const fill = part(".progress-fill");
    fill.classList.toggle("indeterminate", percent === null);
    fill.style.width = percent === null ? "" : `${percent}%`;
    part(".firmware-now").classList.toggle("gone", !text);
  });
  return actions;
}
