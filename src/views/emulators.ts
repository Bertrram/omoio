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
import { aboutOld, KEYS_ARE_FOR, openBringOver, pickOldEmulator } from "../components/bringOverSheet";
import { installer } from "../components/emulatorInstall";
import { updateEmulators } from "../components/emulatorUpdates";
import { firmwareActions } from "../components/firmware";
import { icon } from "../components/icons";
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
import { plural, said, t } from "../language";
import { endings } from "../fileEndings";

type Emulator = {
  name: string;
  console: string;
  /// The emulator's own icon, unchanged from its project. Each keeps its
  /// project's licence; src/icons/emulators/NOTICE.md says whose and which.
  /// A console whose emulator isn't chosen yet has none.
  icon?: string;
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
///
/// The Xbox 360 comes last and under its own name: it waits for the Linux
/// version, and its emulator isn't chosen yet (Bertram, 26 December 2026).
const EMULATORS: Emulator[] = [
  { name: "RPCS3", console: "PlayStation 3", icon: rpcs3Icon, runs: "ps3" },
  { name: "PCSX2", console: "PlayStation 2", icon: pcsx2Icon, needs: t("Your own BIOS") },
  { name: "Dolphin", console: t("Wii and GameCube"), icon: dolphinIcon, runs: "wii" },
  { name: "PPSSPP", console: "PSP", icon: ppssppIcon },
  { name: "DuckStation", console: "PlayStation", icon: duckstationIcon, needs: t("Your own BIOS") },
  { name: "Cemu", console: "Wii U", icon: cemuIcon, runs: "wiiu" },
  { name: "mGBA", console: "Game Boy Advance", icon: mgbaIcon },
  { name: t("Vita3K"), console: t("PS Vita"), icon: vita3kIcon, needs: t("Your own firmware") },
  { name: "melonDS", console: "Nintendo DS", icon: melondsIcon },
  { name: "Azahar", console: "Nintendo 3DS", icon: azaharIcon, runs: "n3ds" },
  { name: "Xbox 360", console: t("Once the Linux version runs") },
];

/// The emulator's icon on one plain tile, so the icons bring the colour.
function badge(emulator: Emulator): HTMLElement {
  const tile = document.createElement("div");
  tile.className = "emu-badge";
  if (!emulator.icon) {
    tile.innerHTML = icon("gamepad-2");
    return tile;
  }
  const picture = document.createElement("img");
  picture.src = emulator.icon;
  // The name sits right beside it, so the picture says nothing more.
  picture.alt = "";
  tile.appendChild(picture);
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
    needs.textContent = said(emulator.needs);
    box.appendChild(needs);
  }
  return box;
}

function reinstallRow(kind: Console): HTMLElement {
  const name = EMULATOR_OF[kind];
  const again = row(t("Reinstall {name}", { name }), t("Replaces {name} itself. Your games, saves and settings stay as they are.", { name }));
  again.right.append(installer(kind, t("Reinstall")));
  return again.row;
}

/// RPCS3 and its firmware, put right here when either breaks, and the way
/// back to an earlier RPCS3 for a game that got worse.
async function rpcs3Rows(): Promise<HTMLElement[]> {
  const [{ hold_rpcs3 }, previous] = await Promise.all([getSettings(), previousRpcs3()]);
  const held = row(t("Update RPCS3"), t("You went back to this version. It stays until you press Update."));
  held.right.append(installer("ps3", t("Update")));
  const again = hold_rpcs3 ? held.row : reinstallRow("ps3");
  const back = previous.map((version, at) => {
    const line = row(
      at === 0 ? t("Previous RPCS3") : t("Older RPCS3"),
      at === 0
        ? t("For when a game got worse after an update. RPCS3 then stays at this version until you press Update.")
        : t("For when the game was already worse in the previous one.")
    );
    line.right.append(
      value(version),
      button(t("Go back"), async (b) => {
        b.disabled = true;
        line.say(t("Going back…"));
        try {
          store.setRpcs3Version(await goBackRpcs3(version));
          store.setEmulators(await emulatorVersions());
        } catch (err) {
          line.say(typeof err === "string" ? err : t("Couldn't go back."));
          b.disabled = false;
        }
      })
    );
    return line.row;
  });
  const firmware = row(t("PS3 firmware"), t("Free from Sony. Omoio installs it from your Downloads folder, and opens Sony's page if it isn't there yet."));
  const { firmwareVersion } = store.get();
  // Unknown for a moment at start, which isn't the same as missing.
  if (firmwareVersion !== undefined) firmware.right.append(value(firmwareVersion ?? t("Not installed")));
  firmware.right.append(firmwareActions());
  return [again, ...back, firmware.row];
}

/// Cemu reads a Wii U disc image with that disc's key, from a keys file the
/// user brings. Omoio adds the file's keys where Cemu looks and nothing more.
/// Omoio's Cemu is its own, apart from any the user already has, so keys in
/// theirs don't show here until they are brought over.
async function cemuRows({ official, chosen, faster, earlier }: EmulatorVersion): Promise<HTMLElement[]> {
  const keys = row(t("Wii U disc keys"), KEYS_ARE_FOR);
  const counted = (n: number) => (n === 0 ? t("No keys added") : plural(n, "1 key", "{n} keys"));
  const count = value(counted(await cemuKeys()));
  keys.right.append(
    count,
    button(t("Add keys"), async () => {
      const picked = await open({
        multiple: false,
        directory: false,
        title: t("Choose your keys file"),
        filters: [{ name: t("Keys file"), extensions: endings("txt", "key", "keys") }],
      });
      if (typeof picked !== "string") return;
      try {
        const added = await addCemuKeys(picked);
        count.textContent = counted(await cemuKeys());
        keys.say(added === 0 ? t("Nothing new in that file.") : "");
      } catch (err) {
        keys.say(typeof err === "string" ? err : t("Couldn't add those keys."));
      }
    })
  );

  if (faster) {
    const using = row(
      t("Using the faster Cemu"),
      t("It is still being tested, and controllers may not work in it. Your saves, keys and settings stay when you switch back.")
    );
    using.right.append(installer("wiiu", t("Switch to Omoio's usual Cemu"), "switch", () => installCemu("omoio")));
    return [keys.row, using.row, reinstallRow("wiiu")];
  }

  if (official === null) return [keys.row, reinstallRow("wiiu")];

  // Omoio's own build of Cemu crashes as a game starts on some PCs, so the
  // official one can take its place. Updates leave that choice alone.
  const which = official
    ? row(
        t("Using the official Cemu"),
        chosen
          ? t("Omoio doesn't update it. Your saves, keys and settings stay when you switch.")
          : t("Omoio puts its own in its place the next time it updates Cemu. Your saves, keys and settings stay when you switch.")
      )
    : row(
        t("Does every Wii U game crash as it starts?"),
        t("Omoio normally uses its own version of Cemu. In the official one the portal menu is slower, Trap Team's portal makes no sound, and Imaginators' Mystery Chests and last two level pieces are missing. Your saves, keys and settings stay when you switch.")
      );
  which.right.append(
    installer("wiiu", official ? t("Switch to Omoio's Cemu") : t("Switch to the official Cemu"), "switch", () => installCemu(official ? "omoio" : "official"))
  );
  const rows = [keys.row, which.row];
  if (faster === false) {
    const offer = row(
      t("Faster Cemu, still being tested"),
      t("Some Wii U games run faster in it, but controllers may not work and other things may go wrong. You can switch back here, and your saves, keys and settings stay.")
    );
    offer.right.append(installer("wiiu", t("Switch to the faster Cemu"), "faster", () => installCemu("faster")));
    rows.push(offer.row);
  }
  if (earlier) {
    const using = row(t("Using the earlier Cemu"), t("Omoio doesn't update it. Your saves, keys and settings stay when you switch."));
    using.right.append(installer("wiiu", t("Switch to Omoio's usual Cemu"), "earlier", () => installCemu("omoio")));
    rows.push(using.row);
  } else if (earlier === false) {
    const back = row(
      t("Earlier Cemu"),
      t("Some controllers may work better in it. Omoio won't update it while you use it. Your saves, keys and settings stay when you switch.")
    );
    back.right.append(installer("wiiu", t("Switch to the earlier Cemu"), "earlier", () => installCemu("earlier")));
    rows.push(back.row);
  }
  return [...rows, reinstallRow("wiiu")];
}

/// Achievements for Wii and GameCube games are Dolphin's own, and so is the
/// log in: Omoio opens Dolphin for it and never sees the password.
async function dolphinRows(): Promise<HTMLElement[]> {
  const { on, logged_in } = await retroAchievements();
  const failed = (err: unknown) => (typeof err === "string" ? err : t("Couldn't reach Dolphin."));
  const achievements = row(t("RetroAchievements"), t("Achievements for Wii and GameCube games."));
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
    t("RetroAchievements account"),
    t("You log in in Dolphin's own window, so Omoio never sees your password. Hardcore mode is on until you turn it off there, and with it most community packs do nothing.")
  );
  account.right.append(
    value(logged_in ? t("Logged in") : t("Not logged in")),
    button(logged_in ? t("Open in Dolphin") : t("Log in with Dolphin"), async (b) => {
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
    t("Update emulators automatically"),
    t("Installs new versions when Omoio starts. When off, only when you press Update now.")
  );
  auto.right.append(
    button(t("Update now"), async (b) => {
      b.disabled = true;
      auto.say(t("Checking…"));
      try {
        auto.say((await updateEmulators(true)) ? "" : t("No newer versions found"));
      } catch {
        auto.say(t("Couldn't check for updates. Try again."));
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
  const bring = row(t("Bring over what you already have"), aboutOld(found));
  bring.right.append(
    found.length > 0
      ? button(t("Bring over"), () => void openBringOver())
      : button(t("Choose a folder"), async () => {
          try {
            if (await pickOldEmulator()) await openBringOver();
            bring.say("");
          } catch (err) {
            bring.say(typeof err === "string" ? err : t("Couldn't read that folder."));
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
  if (mine.length > 0) content.append(section(t("Updates"), await updateRow()));

  // What isn't here yet. The first ones can be installed, the rest are to
  // come.
  const more = document.createElement("section");
  more.className = "set";
  more.innerHTML = `<h2></h2><div class="emu-grid"></div><div class="note plain"></div>`;
  more.querySelector("h2")!.textContent = mine.length > 0 ? t("More emulators") : t("Install one to play games for its console");
  const others = EMULATORS.filter((emulator) => !installed(emulator.runs));
  for (const emulator of [...others.filter((one) => one.runs), ...others.filter((one) => !one.runs)]) {
    const card = document.createElement("div");
    card.className = "emu-card";
    const words = text(emulator);
    card.append(badge(emulator), words);
    if (emulator.runs) {
      words.append(installer(emulator.runs, t("Install {name}", { name: emulator.name })));
    } else {
      // Each gets its Install button once its downloads and licence have been
      // checked. Until then it says so, rather than showing a button that
      // does nothing.
      const soon = document.createElement("span");
      soon.className = "emu-soon";
      soon.textContent = t("Coming");
      card.append(soon);
    }
    more.querySelector(".emu-grid")!.append(card);
  }
  more.querySelector(".note")!.textContent =
    t("Each one is added once its downloads and licence have been checked. The icons are the emulators' own, under their projects' licences.");
  content.append(more);

  return { title: t("Emulators"), subtitle: plural(mine.length, "{n} installed", "{n} installed"), content };
}
