import { open } from "@tauri-apps/plugin-dialog";
import {
  addCemuKeys,
  cemuKeys,
  EMULATOR_OF,
  emulatorVersions,
  getSettings,
  goBackRpcs3,
  installCemu,
  oldEmulators,
  openRetroAchievements,
  previousRpcs3,
  retroAchievements,
  setAutoUpdateEmulators,
  setRetroAchievements,
  type Console,
  type EmulatorVersion,
} from "../api";
import { namesOf, openBringOver, pickOldEmulator } from "../components/bringOverSheet";
import { installer } from "../components/emulatorInstall";
import { updateEmulators } from "../components/emulatorUpdates";
import { firmwareActions } from "../components/firmware";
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
import azaharIcon from "../icons/emulators/azahar.svg";
import melondsIcon from "../icons/emulators/melonds.svg";

type Emulator = {
  name: string;
  console: string;
  /// The emulator's own icon, unchanged from its project. Each keeps its
  /// project's licence; src/icons/emulators/NOTICE.md says whose and which.
  icon: string;
  needs?: string;
  /// The console Omoio runs it for, when Omoio can install it. Dolphin is
  /// known by the Wii, the first of its two.
  runs?: Console;
};

/// The most starred emulators on GitHub, counted on 11 September 2026.
/// Stars are the one measure of popularity anyone can check, which is why they
/// decide the order rather than a list of favourites.
///
/// Azahar was added on 22 December 2026, for games already decrypted: it has
/// taken over from the 3DS emulators that were shut down, and stands last as
/// its stars weren't counted. Switch emulators are absent on purpose. The big
/// ones were shut down after legal action, and they cannot run anything
/// without decryption keys, which Omoio never handles. shadPS4, the PS4's, is
/// left out too: it runs only games already decrypted, and a PS4 game someone
/// bought is locked to Sony's keys (Bertram dropped it, 2 October 2026).
const EMULATORS: Emulator[] = [
  { name: "RPCS3", console: "PlayStation 3", icon: rpcs3Icon, runs: "ps3" },
  { name: "PCSX2", console: "PlayStation 2", icon: pcsx2Icon, needs: "Your own BIOS" },
  { name: "Dolphin", console: "Wii and GameCube", icon: dolphinIcon, runs: "wii" },
  { name: "PPSSPP", console: "PSP", icon: ppssppIcon },
  { name: "DuckStation", console: "PlayStation", icon: duckstationIcon, needs: "Your own BIOS" },
  { name: "Cemu", console: "Wii U", icon: cemuIcon, runs: "wiiu" },
  { name: "mGBA", console: "Game Boy Advance", icon: mgbaIcon },
  { name: "Vita3K", console: "PS Vita", icon: vita3kIcon, needs: "Your own firmware" },
  { name: "melonDS", console: "Nintendo DS", icon: melondsIcon },
  { name: "Azahar", console: "Nintendo 3DS", icon: azaharIcon, runs: "n3ds" },
];

/// The emulator's icon on one plain tile, so the icons bring the colour.
function badge(emulator: Emulator): HTMLElement {
  const tile = document.createElement("div");
  tile.className = "emu-badge";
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

function reinstallRow(kind: Console): HTMLElement {
  const name = EMULATOR_OF[kind];
  const again = row(`Reinstall ${name}`, `Replaces ${name} itself. Your games, saves and settings stay as they are.`);
  again.right.append(installer(kind, "Reinstall"));
  return again.row;
}

/// RPCS3 and its firmware, put right here when either breaks, and the way
/// back to an earlier RPCS3 for a game that got worse.
async function rpcs3Rows(): Promise<HTMLElement[]> {
  const [{ hold_rpcs3 }, previous] = await Promise.all([getSettings(), previousRpcs3()]);
  const held = row("Update RPCS3", "You went back to this version. It stays until you press Update.");
  held.right.append(installer("ps3", "Update"));
  const again = hold_rpcs3 ? held.row : reinstallRow("ps3");
  const back = previous.map((version, at) => {
    const line = row(
      at === 0 ? "Previous RPCS3" : "Older RPCS3",
      at === 0
        ? "For when a game got worse after an update. RPCS3 then stays at this version until you press Update."
        : "For when the game was already worse in the previous one."
    );
    line.right.append(
      value(version),
      button("Go back", async (b) => {
        b.disabled = true;
        line.say("Going back…");
        try {
          store.setRpcs3Version(await goBackRpcs3(version));
          store.setEmulators(await emulatorVersions());
        } catch (err) {
          line.say(typeof err === "string" ? err : "Couldn't go back.");
          b.disabled = false;
        }
      })
    );
    return line.row;
  });
  const firmware = row("PS3 firmware", "Sony publishes it free. Download it yourself, then choose the file here.");
  const { firmwareVersion } = store.get();
  // Unknown for a moment at start, which isn't the same as missing.
  if (firmwareVersion !== undefined) firmware.right.append(value(firmwareVersion ?? "Not installed"));
  firmware.right.append(firmwareActions());
  return [again, ...back, firmware.row];
}

/// Cemu reads a Wii U disc image with that disc's key, from a keys file the
/// user brings. Omoio adds the file's keys where Cemu looks and nothing more.
/// Omoio's Cemu is its own, apart from any the user already has, so keys in
/// theirs don't show here until they are brought over.
async function cemuRows({ official, chosen }: EmulatorVersion): Promise<HTMLElement[]> {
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
        filters: [{ name: "Keys file", extensions: ["txt", "key", "keys"] }],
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

  // Omoio's own build of Cemu crashes as a game starts on some PCs, so the
  // official one can take its place. Updates leave that choice alone.
  const which = official
    ? row(
        "Using the official Cemu",
        `${chosen ? "Omoio doesn't update it." : "Omoio puts its own in its place the next time it updates Cemu."} Your saves, keys and settings stay when you switch.`
      )
    : row(
        "Does every Wii U game crash as it starts?",
        "Omoio normally uses its own version of Cemu. In the official one the portal menu is slower, Trap Team's portal makes no sound, and Imaginators' Mystery Chests and last two level pieces are missing. Your saves, keys and settings stay when you switch."
      );
  which.right.append(
    installer("wiiu", official ? "Switch to Omoio's Cemu" : "Switch to the official Cemu", "switch", () => installCemu(!official))
  );
  return [keys.row, which.row, reinstallRow("wiiu")];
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
  if (!on) return [achievements.row, reinstallRow("wii")];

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
      } finally {
        b.disabled = false;
      }
    })
  );
  return [achievements.row, account.row, reinstallRow("wii")];
}

/// What each installed emulator has to set, under its name.
const ROWS: Partial<Record<Console, (version: EmulatorVersion) => HTMLElement[] | Promise<HTMLElement[]>>> = {
  ps3: rpcs3Rows,
  wiiu: cemuRows,
  wii: dolphinRows,
  n3ds: () => [reinstallRow("n3ds")],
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
        auto.say((await updateEmulators(true)) ? "" : "No newer versions found");
      } catch {
        auto.say("Couldn't check for updates. Try again.");
      }
      b.disabled = false;
    }),
    toggle(settings.auto_update_emulators, setAutoUpdateEmulators)
  );
  return auto.row;
}

/// The way in for someone who played before Omoio.
async function bringOverRow(): Promise<HTMLElement> {
  const found = await oldEmulators().catch(() => []);
  const bring = row(
    "Bring over what you already have",
    found.length > 0
      ? `Omoio found ${namesOf(found)} on this PC. It can copy your saves, trophies and figures, and add your games from where they are.`
      : "Played with RPCS3, Dolphin or Cemu before? Choose the folder it is in."
  );
  bring.right.append(
    found.length > 0
      ? button("Bring over", () => void openBringOver())
      : button("Choose a folder", async () => {
          try {
            if (await pickOldEmulator()) await openBringOver();
            bring.say("");
          } catch (err) {
            bring.say(typeof err === "string" ? err : "Couldn't read that folder.");
          }
        })
  );
  return bring.row;
}

export async function renderEmulators(): Promise<View> {
  const [versions, bring] = await Promise.all([emulatorVersions(), bringOverRow()]);
  const installed = (runs?: Console) => versions.find((v) => v.console === runs && v.version);
  const content = document.createElement("div");
  content.className = "hw";
  content.append(section(null, bring));

  const mine = EMULATORS.filter((emulator) => installed(emulator.runs));
  for (const emulator of mine) {
    const head = document.createElement("div");
    head.className = "emu-head";
    const about = installed(emulator.runs)!;
    const version = value(about.version!);
    version.classList.add("emu-ver");
    head.append(badge(emulator), text(emulator), version);
    content.append(section(null, head, ...((await ROWS[emulator.runs!]?.(about)) ?? [])));
  }
  if (mine.length > 0) content.append(section("Updates", await updateRow()));

  // What isn't here yet. The first ones can be installed, the rest are to
  // come.
  const more = document.createElement("section");
  more.className = "set";
  more.innerHTML = `<h2></h2><div class="emu-grid"></div><div class="note plain"></div>`;
  more.querySelector("h2")!.textContent = mine.length > 0 ? "More emulators" : "Install one to play games for its console";
  const others = EMULATORS.filter((emulator) => !installed(emulator.runs));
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
