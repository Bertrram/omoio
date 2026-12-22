import { open } from "@tauri-apps/plugin-dialog";
import {
  addCemuKeys,
  cemuKeys,
  emulatorVersions,
  getSettings,
  openRetroAchievements,
  retroAchievements,
  setAutoUpdateEmulators,
  setRetroAchievements,
  type Console,
} from "../api";
import { installer } from "../components/emulatorInstall";
import { updateEmulators } from "../components/emulatorUpdates";
import { firmwareActions } from "../components/firmware";
import { openOwnCemu } from "../components/ownCemuSheet";
import { button, row, section, toggle, value } from "../components/settingRow";
import { store } from "../state";
import type { View } from "./view";
import rpcs3Icon from "../icons/emulators/rpcs3.svg";
import pcsx2Icon from "../icons/emulators/pcsx2.png";
import dolphinIcon from "../icons/emulators/dolphin.png";
import ppssppIcon from "../icons/emulators/ppsspp.png";
import duckstationIcon from "../icons/emulators/duckstation.png";
import cemuIcon from "../icons/emulators/cemu.png";
import mgbaIcon from "../icons/emulators/mgba.png";
import vita3kIcon from "../icons/emulators/vita3k.svg";
import melondsIcon from "../icons/emulators/melonds.svg";

type Emulator = {
  name: string;
  console: string;
  /// The emulator's own icon, unchanged from its project. Each keeps its
  /// project's licence; src/icons/emulators/NOTICE.md says whose and which.
  icon: string;
  /// One hue per family, so the grid reads by maker and kind at a glance.
  hue: number;
  needs?: string;
  /// The console Omoio runs it for, when Omoio can install it. Dolphin is
  /// known by the Wii, the first of its two.
  runs?: Console;
};

const SONY_HOME = 222;
const SONY_HANDHELD = 190;
const NINTENDO_HOME = 352;
const NINTENDO_HANDHELD = 268;

/// The most starred emulators on GitHub, counted on 11 September 2026.
/// Stars are the one measure of popularity anyone can check, which is why they
/// decide the order rather than a list of favourites.
///
/// Switch and 3DS emulators are absent on purpose. The big ones were shut down
/// after legal action, and they cannot run anything without decryption keys,
/// which Omoio never handles. shadPS4, the PS4's, is left out too: it runs only
/// games already decrypted, and a PS4 game someone bought is locked to Sony's
/// keys (Bertram dropped it, 2 October 2026).
const EMULATORS: Emulator[] = [
  { name: "RPCS3", console: "PlayStation 3", icon: rpcs3Icon, hue: SONY_HOME, runs: "ps3" },
  { name: "PCSX2", console: "PlayStation 2", icon: pcsx2Icon, hue: SONY_HOME, needs: "Your own BIOS" },
  { name: "Dolphin", console: "Wii and GameCube", icon: dolphinIcon, hue: NINTENDO_HOME, runs: "wii" },
  { name: "PPSSPP", console: "PSP", icon: ppssppIcon, hue: SONY_HANDHELD },
  { name: "DuckStation", console: "PlayStation", icon: duckstationIcon, hue: SONY_HOME, needs: "Your own BIOS" },
  { name: "Cemu", console: "Wii U", icon: cemuIcon, hue: NINTENDO_HOME, runs: "wiiu" },
  { name: "mGBA", console: "Game Boy Advance", icon: mgbaIcon, hue: NINTENDO_HANDHELD },
  { name: "Vita3K", console: "PS Vita", icon: vita3kIcon, hue: SONY_HANDHELD, needs: "Your own firmware" },
  { name: "melonDS", console: "Nintendo DS", icon: melondsIcon, hue: NINTENDO_HANDHELD },
];

/// The emulator's icon on a faint tile in its family's colour, so the grid
/// still reads by maker and kind at a glance. The colours are worked out from
/// the hue, the same way the library's placeholder art is.
function badge(emulator: Emulator): HTMLElement {
  const tile = document.createElement("div");
  tile.className = "emu-badge";
  tile.style.background = `radial-gradient(circle at 50% 35%, hsl(${emulator.hue} 55% 30% / 0.55), hsl(${emulator.hue} 60% 12% / 0.35))`;
  tile.style.borderColor = `hsl(${emulator.hue} 55% 42% / 0.4)`;
  const icon = document.createElement("img");
  icon.src = emulator.icon;
  // The name sits right beside it, so the picture says nothing more.
  icon.alt = "";
  tile.appendChild(icon);
  return tile;
}

function text(emulator: Emulator): HTMLElement {
  const box = document.createElement("div");
  box.className = "emu-text";
  const name = document.createElement("div");
  name.className = "emu-name";
  name.textContent = emulator.name;
  const sub = document.createElement("div");
  sub.className = "emu-sub";
  sub.textContent = emulator.console;
  box.append(name, sub);
  if (emulator.needs) {
    const needs = document.createElement("div");
    needs.className = "emu-needs";
    needs.textContent = emulator.needs;
    box.appendChild(needs);
  }
  return box;
}

/// RPCS3 and its firmware, put right here when either breaks.
function rpcs3Rows(): HTMLElement[] {
  const again = row("Reinstall RPCS3", "Replaces the emulator. Your games and saves are untouched.");
  again.right.append(installer("ps3", "Reinstall"));
  const firmware = row("PS3 firmware", "Sony publishes it free. Download it yourself, then choose the file here.");
  const { firmwareVersion } = store.get();
  // Unknown for a moment at start, which isn't the same as missing.
  if (firmwareVersion !== undefined) firmware.right.append(value(firmwareVersion ?? "Not installed"));
  firmware.right.append(firmwareActions());
  return [again.row, firmware.row];
}

/// Cemu reads a Wii U disc image with that disc's key, from a keys file the
/// user brings. Omoio adds the file's keys where Cemu looks and nothing more.
/// Omoio's Cemu is its own, apart from any the user already has, so keys and
/// saves in theirs don't show here until they are brought over.
async function cemuRows(): Promise<HTMLElement[]> {
  const keys = row(
    "Wii U disc keys",
    "For Wii U disc images from discs you own. Omoio doesn't supply keys or say where to find them, and pirated or unlicensed games don't belong here. Keeping your copies legal is up to you."
  );
  const counted = (n: number) => (n === 0 ? "No keys added" : n === 1 ? "1 key" : `${n} keys`);
  const count = value(counted(await cemuKeys()));
  keys.right.append(
    count,
    button("Add keys", async () => {
      const picked = await open({
        multiple: false,
        directory: false,
        title: "Choose your keys file",
        filters: [{ name: "Keys file", extensions: ["txt"] }],
      });
      if (typeof picked !== "string") return;
      try {
        const added = await addCemuKeys(picked);
        count.textContent = counted(await cemuKeys());
        keys.say(added === 0 ? "Nothing new in that file." : "");
      } catch (err) {
        keys.say(typeof err === "string" ? err : "Couldn't add those keys.");
      }
    })
  );

  const own = row("A Cemu of your own", "Copies its keys and saves over to the Cemu in Omoio.");
  own.right.append(
    button("Bring over keys and saves", async () => {
      const picked = await open({
        multiple: false,
        directory: true,
        title: "Choose the folder your Cemu.exe is in",
      });
      if (typeof picked !== "string") return;
      try {
        await openOwnCemu(picked, () => store.redraw());
        own.say("");
      } catch (err) {
        own.say(typeof err === "string" ? err : "Couldn't read that folder.");
      }
    })
  );
  return [keys.row, own.row];
}

/// Achievements for Wii and GameCube games are Dolphin's own, and so is the
/// log in: Omoio opens Dolphin for it and never sees the password.
async function dolphinRows(): Promise<HTMLElement[]> {
  const { on, logged_in } = await retroAchievements();
  const failed = (err: unknown) => (typeof err === "string" ? err : "Couldn't reach Dolphin.");
  const achievements = row("RetroAchievements", "Achievements for Wii and GameCube games.");
  achievements.right.append(
    toggle(on, async (next) => {
      try {
        await setRetroAchievements(next);
        store.redraw();
      } catch (err) {
        achievements.say(failed(err));
        throw err;
      }
    })
  );
  if (!on) return [achievements.row];

  const account = row(
    "RetroAchievements account",
    "You log in in Dolphin's own window, so Omoio never sees your password. Hardcore mode is on until you turn it off there, and with it most community packs do nothing."
  );
  account.right.append(
    value(logged_in ? "Logged in" : "Not logged in"),
    button(logged_in ? "Open in Dolphin" : "Log in with Dolphin", async (b) => {
      b.disabled = true;
      try {
        await openRetroAchievements();
        store.redraw();
      } catch (err) {
        account.say(failed(err));
        b.disabled = false;
      }
    })
  );
  return [achievements.row, account.row];
}

/// What each installed emulator has to set, under its name.
const ROWS: Partial<Record<Console, () => HTMLElement[] | Promise<HTMLElement[]>>> = {
  ps3: rpcs3Rows,
  wiiu: cemuRows,
  wii: dolphinRows,
};

async function updateRow(): Promise<HTMLElement> {
  const settings = await getSettings();
  const auto = row(
    "Update emulators automatically",
    "Installs new versions when Omoio starts. When off, only when you press Update now."
  );
  auto.right.append(
    button("Update now", async (b) => {
      b.disabled = true;
      auto.say("Checking…");
      try {
        auto.say((await updateEmulators()) ? "" : "No newer versions found");
      } catch {
        auto.say("Couldn't check for updates. Try again.");
      }
      b.disabled = false;
    }),
    toggle(settings.auto_update_emulators, setAutoUpdateEmulators)
  );
  return auto.row;
}

export async function renderEmulators(): Promise<View> {
  const versions = await emulatorVersions();
  const versionOf = (runs?: string) => versions.find((v) => v.console === runs)?.version ?? null;
  const content = document.createElement("div");
  content.className = "hw";

  const mine = EMULATORS.filter((emulator) => versionOf(emulator.runs));
  for (const emulator of mine) {
    const head = document.createElement("div");
    head.className = "emu-head";
    const version = value(versionOf(emulator.runs)!);
    version.classList.add("emu-ver");
    head.append(badge(emulator), text(emulator), version);
    content.append(section(null, head, ...((await ROWS[emulator.runs!]?.()) ?? [])));
  }
  if (mine.length > 0) content.append(section("Updates", await updateRow()));

  // What isn't here yet. The first ones can be installed, the rest are to
  // come.
  const more = document.createElement("section");
  more.className = "set";
  more.innerHTML = `<h2></h2><div class="emu-grid"></div><div class="note plain"></div>`;
  more.querySelector("h2")!.textContent = mine.length > 0 ? "More emulators" : "Install one to play games for its console";
  const others = EMULATORS.filter((emulator) => !versionOf(emulator.runs));
  for (const emulator of [...others.filter((one) => one.runs), ...others.filter((one) => !one.runs)]) {
    const card = document.createElement("div");
    card.className = "emu-card";
    const words = text(emulator);
    card.append(badge(emulator), words);
    if (emulator.runs) {
      words.append(installer(emulator.runs, `Install ${emulator.name}`));
    } else {
      // Each gets its Install button once its downloads and licence have been
      // checked. Until then it says so, rather than showing a button that
      // does nothing.
      const soon = document.createElement("span");
      soon.className = "emu-soon";
      soon.textContent = "Coming";
      card.append(soon);
    }
    more.querySelector(".emu-grid")!.append(card);
  }
  more.querySelector(".note")!.textContent =
    "Each one is added once its downloads and licence have been checked. The icons are the emulators' own, under their projects' licences.";
  content.append(more);

  return { title: "Emulators", subtitle: `${mine.length} installed`, content };
}
