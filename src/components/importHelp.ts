import { getFirmwareVersion, type Console } from "../api";
import { store } from "../state";
import { EMULATORS } from "./emulatorInstall";

/// What each console's games look like on the disk, and what else they need.
/// Omoio finds the console by itself, so this only helps the player choose.
const HELP: { console: Console; name: string; takes: string; more: string[]; files: RegExp }[] = [
  {
    console: "ps3",
    name: "PS3",
    takes: "A .iso file, or a folder with PS3_GAME in it",
    more: [
      "The folder has PS3_DISC.SFB and PS3_GAME side by side. Choose PS3_DISC.SFB to pick the whole folder.",
      "An encrypted .iso needs its .dkey file in the same folder, with the same name.",
    ],
    files: /\.(dkey|pkg|rap|sfb|sfo)$/i,
  },
  {
    console: "wiiu",
    name: "Wii U",
    takes: "A .wua, .wux or .wud file, or a folder with code, content and meta in it",
    more: [
      "To pick a folder, open its code folder and choose the file ending in .rpx.",
      "A .wux or .wud needs your keys, which you add in Settings, under Emulators. A .wua or a folder needs none.",
      "An update or add-ons come in a folder of their own. Import the game first, then press Choose a folder and pick that one.",
    ],
    files: /\.(wua|wux|wud|rpx|tmd)$/i,
  },
  {
    console: "wii",
    name: "Wii and GameCube",
    takes: "A disc image, such as .rvz, .iso or .wbfs",
    more: ["One file for the whole disc. These work too: .gcm, .gcz, .ciso, .wia and .tgc."],
    files: /\.(rvz|wbfs|gcm|gcz|ciso|wia|tgc)$/i,
  },
  {
    console: "n3ds",
    name: "Nintendo 3DS",
    takes: "A .3ds, .cci, .cxi, .cia or .3dsx file",
    more: ["One file for the whole game. It has to be decrypted already, since Omoio can't read an encrypted one."],
    files: /\.(3ds|cci|cxi|cia|3dsx)$/i,
  },
];

const FIRMWARE = "PS3 games also need Sony's firmware, which you add in Settings, under Emulators.";

/// The console a file is for, by its ending. A .iso or a .key can be more than
/// one console's, so those say nothing.
export function helpFor(path: string): Console | undefined {
  return HELP.find((one) => one.files.test(path))?.console;
}

/// The console to help with before one is picked, when only one is played.
export function onlyConsole(): Console | undefined {
  const installed = EMULATORS.filter(({ console: kind }) => store.get().emulators?.some((one) => one.console === kind && one.version));
  return installed.length === 1 ? installed[0].console : undefined;
}

/// A row for each console, the picked one open.
export function importHelp(open: Console | undefined, picked: (kind: Console) => void): HTMLElement {
  const rows = document.createElement("div");
  rows.className = "import-help";
  rows.setAttribute("role", "radiogroup");
  rows.setAttribute("aria-label", "What to choose for each console");
  for (const { console: kind, name, takes, more } of HELP) {
    const pick = document.createElement("label");
    pick.className = "pick";
    pick.innerHTML = `<input type="radio" name="import-console"><span><span class="setting-k"></span><span class="setting-hint"></span><span class="pick-more"></span></span>`;
    pick.querySelector(".setting-k")!.textContent = name;
    pick.querySelector(".setting-hint")!.textContent = takes;
    const lines = pick.querySelector(".pick-more")!;
    const say = (words: string) => {
      const line = document.createElement("span");
      line.className = "setting-hint";
      line.textContent = words;
      lines.append(line);
    };
    more.forEach(say);
    if (kind === "ps3") void getFirmwareVersion().then((version) => version || say(FIRMWARE), () => {});
    const box = pick.querySelector("input")!;
    box.checked = kind === open;
    box.onchange = () => {
      picked(kind);
      pick.scrollIntoView({ block: "nearest" });
    };
    rows.append(pick);
  }
  return rows;
}
