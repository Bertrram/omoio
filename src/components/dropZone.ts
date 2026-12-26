import { getCurrentWebview } from "@tauri-apps/api/webview";
import { bringingOver } from "./bringOverSheet";
import { icon } from "./icons";
import { importDropped, importing } from "./importSheet";
import { store } from "../state";
import { t } from "../language";

/// Files dragged onto the window import the same way the Import button does.
///
/// The browser's own drag events never fire here: the window is native, so the
/// paths arrive from Tauri rather than from the DOM, and they are real paths
/// rather than File objects. That is what makes this work for a 19 GB folder.
export async function watchForDroppedGames(): Promise<void> {
  const overlay = document.createElement("div");
  overlay.className = "drop-over";
  overlay.innerHTML = `
    <div class="drop-card">
      ${icon("download")}
      <div class="drop-t">${t("Drop to import")}</div>
      <div class="drop-s">${t("A game folder, a disc image, a decrypted 3DS game, or a .7z or .zip archive. A community pack for a Wii U game works too.")}</div>
    </div>
  `;
  document.body.appendChild(overlay);

  const show = (on: boolean) => overlay.classList.toggle("on", on);

  await getCurrentWebview().onDragDropEvent((event) => {
    // Nothing is offered while a game is running: the window is the game's
    // picture then, and there is nowhere for this to land.
    // Nor while something is being imported, which the window is showing.
    if (store.get().playing || importing() || bringingOver()) return;

    if (event.payload.type === "enter") {
      show(event.payload.paths.length > 0);
    } else if (event.payload.type === "leave") {
      show(false);
    } else if (event.payload.type === "drop") {
      show(false);
      if (event.payload.paths.length > 0) {
        importDropped(event.payload.paths);
      }
    }
  });
}
