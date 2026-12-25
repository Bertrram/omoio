import { open } from "@tauri-apps/plugin-dialog";
import { openUrl } from "@tauri-apps/plugin-opener";
import { cancelRpcs3Install, installFirmware, onRpcs3InstallProgress, type InstallProgress } from "../api";
import { store } from "../state";
import { percentOf } from "./emulatorInstall";
import { t } from "../language";

/// Sony publishes the firmware free but we never fetch it: the user downloads
/// the PUP from here themselves and points us at it, as RPCS3 has them do.
export function openSonyPage(): void {
  void openUrl("https://www.playstation.com/en-us/support/hardware/ps3/system-software/");
}

// Kept outside any one prompt: the page around it is drawn afresh whenever the
// store changes, and a prompt drawn mid-install has to show the install, not
// offer to start a second one.
let installing = false;
let failed: string | undefined;
/// How far Microsoft's runtime is, while RPCS3 waits for it.
let runtime: InstallProgress | undefined;

/// Asks for the file and installs it, with `started` called once a file is
/// picked. The store hears about the new version, so anything drawn from it
/// redraws. False when nothing was installed, and `firmwareFailed` says why
/// if there is a reason.
export async function chooseFirmware(started: () => void): Promise<boolean> {
  const picked = await open({
    multiple: false,
    directory: false,
    title: t("Choose the PS3 firmware file"),
    filters: [{ name: t("PS3 firmware"), extensions: ["pup"] }],
  });
  if (typeof picked !== "string" || installing) return false;
  installing = true;
  failed = undefined;
  runtime = undefined;
  started();
  const unlisten = await onRpcs3InstallProgress((progress) => {
    runtime = progress.stage === "runtime" ? progress : undefined;
    document.querySelectorAll<HTMLElement>(".firmware-bar").forEach(drawBar);
  });
  try {
    const version = await installFirmware(picked);
    installing = false;
    store.setFirmwareVersion(version);
    return true;
  } catch (err) {
    console.error("Firmware install failed:", err);
    installing = false;
    failed =
      err === "cancelled"
        ? t("Stopped. The firmware wasn't installed.")
        : typeof err === "string"
          ? err
          : t("Couldn't install that firmware.");
    // A prompt drawn while this one was installing shows the reason too.
    store.redraw();
    return false;
  } finally {
    unlisten();
  }
}

export function firmwareFailed(): string {
  return failed ?? "";
}

/// The bar while RPCS3 unpacks it, which it doesn't say how far it is with.
/// Where Microsoft's runtime has to go in first, it shows that and can be
/// stopped.
export function firmwareBar(): HTMLElement {
  const bar = document.createElement("div");
  bar.className = "progress-row firmware-bar";
  bar.innerHTML = `
    <div class="progress-label"><span class="stage"></span><span class="pct"></span></div>
    <div class="progress"><div class="progress-fill"></div></div>
    <button class="link-btn">${t("Stop")}</button>
  `;
  const stop = bar.querySelector("button")!;
  stop.setAttribute("aria-label", t("Stop installing the firmware"));
  stop.onclick = () => void cancelRpcs3Install();
  drawBar(bar);
  return bar;
}

function drawBar(bar: HTMLElement): void {
  const percent = runtime ? percentOf(runtime) : null;
  bar.querySelector(".stage")!.textContent = runtime
    ? t("Installing Microsoft's Visual C++ runtime first. Windows asks for permission.")
    : t("Installing firmware…");
  bar.querySelector(".pct")!.textContent = percent === null ? "" : t("{percent}%", { percent });
  const fill = bar.querySelector<HTMLElement>(".progress-fill")!;
  fill.classList.toggle("indeterminate", percent === null);
  fill.style.width = percent === null ? "" : `${percent}%`;
  bar.querySelector("button")!.classList.toggle("gone", !runtime);
}

/// The way to add the firmware from wherever it turned out to be missing, in
/// two steps: Sony's page, then the file.
export function firmwareActions(): HTMLElement {
  const actions = document.createElement("div");
  actions.className = "row-actions";

  const show = () => {
    if (installing) {
      actions.replaceChildren(firmwareBar());
      return;
    }
    actions.innerHTML = `
      <button class="small-btn" data-firmware="sony">${t("Open Sony's page")}</button>
      <button class="small-btn" data-firmware="pick">${t("Choose the file")}</button>
      <div class="progress-error" role="status"></div>
    `;
    // Set through textContent, so the reason given is never treated as markup.
    actions.querySelector<HTMLElement>(".progress-error")!.textContent = firmwareFailed();
    actions.querySelector<HTMLButtonElement>('[data-firmware="sony"]')!.onclick = openSonyPage;
    actions.querySelector<HTMLButtonElement>('[data-firmware="pick"]')!.onclick = async () => {
      await chooseFirmware(show);
      show();
    };
  };

  show();
  return actions;
}
