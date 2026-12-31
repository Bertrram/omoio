import { getCurrentWebview } from "@tauri-apps/api/webview";
import { droppedFigures } from "../api";
import { bringingOver } from "./bringOverSheet";
import { icon } from "./icons";
import { importDropped, importing } from "./importSheet";
import { store } from "../state";
import { t } from "../language";
import { bringFigures } from "../views/skylanders";

/// Files dragged onto the window import the same way the Import button does,
/// and figure files go in with the player's figures.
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
      <div class="drop-t"></div>
      <div class="drop-s"></div>
    </div>
  `;
  const [title, words] = [".drop-t", ".drop-s"].map((spot) => overlay.querySelector(spot)!);
  document.body.appendChild(overlay);

  const show = (on: boolean) => overlay.classList.toggle("on", on);
  const say = (figures: boolean) => {
    title.textContent = figures ? t("Drop to add figures") : t("Drop to import");
    words.textContent = figures
      ? t("Omoio copies them. Your own files stay as they are.")
      : t("A game folder, a disc image, a decrypted 3DS game, or a .7z or .zip archive. A community pack for a Wii U game works too.");
  };
  /// Which of the paths are figures, or folders of them, and which are not.
  const sorted = async (paths: string[]) => {
    const figures = await droppedFigures(paths, store.get().view === "skylanders").catch((): string[] => []);
    const holds = (path: string) => figures.some((figure) => figure === path || figure.startsWith(`${path}\\`));
    return { figures, rest: paths.filter((path) => !holds(path)) };
  };
  /// What is over the window now, so a slow answer about the last isn't said.
  let over = 0;

  const take = async (paths: string[]) => {
    if (paths.length === 0) return;
    const { figures, rest } = await sorted(paths);
    if (figures.length > 0) await bringFigures(figures);
    if (rest.length > 0) importDropped(rest);
  };

  await getCurrentWebview().onDragDropEvent((event) => {
    // Nothing is offered while a game is running: the window is the game's
    // picture then, and there is nowhere for this to land.
    // Nor while something is being imported, which the window is showing.
    if (store.get().playing || importing() || bringingOver()) return;

    if (event.payload.type === "enter") {
      const { paths } = event.payload;
      const now = ++over;
      say(false);
      show(paths.length > 0);
      void sorted(paths).then(({ figures, rest }) => now === over && say(figures.length > 0 && rest.length === 0));
    } else if (event.payload.type === "leave") {
      over++;
      show(false);
    } else if (event.payload.type === "drop") {
      over++;
      show(false);
      void take(event.payload.paths);
    }
  });
}
