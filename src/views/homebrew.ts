import { sizeText } from "../sizeText";
import { open } from "@tauri-apps/plugin-dialog";
import {
  installPackage,
  installedPackages,
  removePackage,
  type InstalledPackage,
} from "../api";
import { button, confirming, factRow, row, section } from "../components/settingRow";
import { store } from "../state";
import { dialogExtensions } from "../system";
import type { View } from "./view";
import { plural, t } from "../language";

function packageRow(installed: InstalledPackage): HTMLElement {
  const line = factRow(
    installed.title,
    [installed.title_id, installed.version ? t("version {version}", { version: installed.version }) : "", sizeText(installed.size_bytes)]
      .filter(Boolean)
      .join(" · ")
  );
  line.right.append(
    // It isn't kept anywhere, so it asks first.
    confirming(t("Remove"), t("Delete for good?"), t("Removing…"), async () => {
      try {
        await removePackage(installed.folder);
        store.redraw();
      } catch (err) {
        line.say(typeof err === "string" ? err : t("Couldn't remove that."));
        throw err;
      }
    })
  );
  return line.row;
}

// Players took this for something their games needed.
const NOT_NEEDED = t("You don't need this to play your games. It installs PS3 packages you already have.");

/// An install goes on while the page is left or drawn again, so what the
/// page says of it is kept here.
let installing = false;
let said = "";

async function install(path: string): Promise<void> {
  installing = true;
  said = t("This takes a few seconds.");
  redraw();
  try {
    await installPackage(path);
    said = "";
  } catch (err) {
    said = typeof err === "string" ? err : t("Couldn't install that package.");
  }
  installing = false;
  redraw();
}

/// Left alone when another page is up, which it tells nothing.
function redraw(): void {
  if (store.get().view === "homebrew") store.redraw();
}

export async function renderHomebrew(): Promise<View> {
  const packages = await installedPackages();

  const content = document.createElement("div");
  content.className = "hw";
  const line = row(t("PS3 packages"), `${NOT_NEEDED} ${t("Homebrew, demos and add-ons come as a .pkg file.")}`);
  const pick = button(installing ? t("Installing…") : t("Install a package"), async () => {
    const picked = await open({
      multiple: false,
      directory: false,
      filters: [{ name: t("PS3 package"), extensions: dialogExtensions(["pkg"]) }],
    });
    if (typeof picked === "string" && !installing) await install(picked);
  });
  pick.disabled = installing;
  line.say(said);
  // Told once. Kept only while the install it is about goes on.
  if (!installing) said = "";
  line.right.append(pick);
  content.append(section(null, line.row));
  if (packages.length === 0) return { title: t("Homebrew"), subtitle: t("Nothing installed"), content };

  content.append(section(t("Installed"), ...packages.map(packageRow)));

  const total = packages.reduce((sum, one) => sum + one.size_bytes, 0);
  const subtitle = [plural(packages.length, "{n} installed", "{n} installed"), total > 0 ? sizeText(total) : ""].filter(Boolean).join(" · ");
  return { title: t("Homebrew"), subtitle, content };
}
