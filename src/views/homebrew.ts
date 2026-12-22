import { open } from "@tauri-apps/plugin-dialog";
import {
  installPackage,
  installedPackages,
  removePackage,
  type InstalledPackage,
} from "../api";
import { button, factRow, section } from "../components/settingRow";
import { store } from "../state";
import { emptyState, type View } from "./view";

function formatSize(bytes: number): string {
  if (bytes <= 0) return "";
  const gb = bytes / 1024 ** 3;
  return gb >= 1 ? `${gb.toFixed(1)} GB` : `${Math.round(bytes / 1024 ** 2)} MB`;
}

function packageRow(installed: InstalledPackage): HTMLElement {
  const line = factRow(
    installed.title,
    [installed.title_id, installed.version ? `version ${installed.version}` : "", formatSize(installed.size_bytes)]
      .filter(Boolean)
      .join(" · ")
  );
  line.right.append(
    button("Remove", async (remove) => {
      remove.disabled = true;
      try {
        await removePackage(installed.title_id);
        store.redraw();
      } catch (err) {
        line.say(typeof err === "string" ? err : "Couldn't remove that.");
        remove.disabled = false;
      }
    })
  );
  return line.row;
}

export async function renderHomebrew(): Promise<View> {
  const packages = await installedPackages();

  const content = document.createElement("div");
  content.className = "hw";
  const note = document.createElement("div");
  note.className = "note plain";

  const install = document.createElement("button");
  install.className = "small-btn";
  install.textContent = "Install a package";
  install.onclick = async () => {
    const picked = await open({
      multiple: false,
      directory: false,
      filters: [{ name: "PS3 package", extensions: ["pkg"] }],
    });
    if (typeof picked !== "string") return;

    install.disabled = true;
    install.textContent = "Installing…";
    note.textContent = "This takes a few seconds.";
    try {
      await installPackage(picked);
      note.textContent = "";
      store.redraw();
    } catch (err) {
      note.textContent = typeof err === "string" ? err : "Couldn't install that package.";
    } finally {
      install.disabled = false;
      install.textContent = "Install a package";
    }
  };

  if (packages.length === 0) {
    const empty = emptyState(
      "Nothing installed",
      "Pick a .pkg file to put it on the emulated console. Homebrew, demos and add-ons all install this way."
    );
    install.style.marginTop = "14px";
    empty.append(install, note);
    content.appendChild(empty);
    return { title: "Homebrew", subtitle: "Nothing installed", content };
  }

  const bar = document.createElement("div");
  bar.className = "row-actions";
  bar.style.marginTop = "14px";
  bar.append(install, note);

  content.append(section(null, ...packages.map(packageRow)), bar);

  const total = packages.reduce((sum, one) => sum + one.size_bytes, 0);
  const subtitle = `${packages.length} installed${total > 0 ? ` · ${formatSize(total)}` : ""}`;
  return { title: "Homebrew", subtitle, content };
}
