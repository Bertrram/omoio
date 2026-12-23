import { open } from "@tauri-apps/plugin-dialog";
import { openUrl } from "@tauri-apps/plugin-opener";
import { installFirmware } from "../api";
import { store } from "../state";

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

/// Asks for the file and installs it, with `started` called once a file is
/// picked. The store hears about the new version, so anything drawn from it
/// redraws. False when nothing was installed, and `firmwareFailed` says why
/// if there is a reason.
export async function chooseFirmware(started: () => void): Promise<boolean> {
  const picked = await open({
    multiple: false,
    directory: false,
    title: "Choose the PS3 firmware file",
    filters: [{ name: "PS3 firmware", extensions: ["pup"] }],
  });
  if (typeof picked !== "string" || installing) return false;
  installing = true;
  failed = undefined;
  started();
  try {
    const version = await installFirmware(picked);
    installing = false;
    store.setFirmwareVersion(version);
    return true;
  } catch (err) {
    console.error("Firmware install failed:", err);
    installing = false;
    failed = typeof err === "string" ? err : "Couldn't install that firmware.";
    // A prompt drawn while this one was installing shows the reason too.
    store.redraw();
    return false;
  }
}

export function firmwareFailed(): string {
  return failed ?? "";
}

/// The bar while RPCS3 unpacks it, which it doesn't say how far it is with.
export const FIRMWARE_BAR = `
  <div class="progress-row firmware-bar">
    <div class="progress-label"><span>Installing firmware…</span></div>
    <div class="progress"><div class="progress-fill indeterminate"></div></div>
  </div>
`;

/// The way to add the firmware from wherever it turned out to be missing, in
/// two steps: Sony's page, then the file.
export function firmwareActions(): HTMLElement {
  const actions = document.createElement("div");
  actions.className = "row-actions";

  const show = () => {
    if (installing) {
      actions.innerHTML = FIRMWARE_BAR;
      return;
    }
    actions.innerHTML = `
      <button class="small-btn" data-firmware="sony">Open Sony's page</button>
      <button class="small-btn" data-firmware="pick">Choose the file</button>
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
