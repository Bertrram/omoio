import {
  OWN_PORTAL,
  OWN_TEXTURES,
  gameSettings,
  openOwnTextures,
  ownTextures,
  setGameSettings,
  setPicture,
  setSmooth,
  settingsToCome,
  type ChosenSettings,
  type GameOption,
  type GameSettings,
  type Picture,
  type Smooth,
} from "../api";
import { segmented } from "./place";
import { realPortalRow } from "./realPortal";
import { asksFirst, button, row, toggle } from "./settingRow";
import { openSheet } from "./sheet";
import { plural, said, t } from "../language";

export const GROUP_TITLES: Record<string, string> = {
  Video: t("Picture"),
  Core: t("Processor"),
  Audio: t("Sound"),
  Graphics: t("Picture"),
  CPU: t("Processor"),
};

/// Every control offers the emulator's own default and starts there. Choosing
/// it removes the setting rather than writing a value, so Omoio never states a
/// preference the user did not express.
const DEFAULT = "";

/// "RPCS3 default", "Cemu default": named for the emulator of the open sheet.
let defaultLabel = t("Default");

/// The settings of the open sheet whose default is Omoio's (`omoio_defaults`).
let omoioDefaults: string[] = [];

/// What such a setting stands on while nothing is chosen for it.
export const OMOIOS_CHOICE = t("Omoio's choice");

/// Said where a game's prepared graphics are cleared.
export const GRAPHICS_COME_BACK = t("The game makes them again. It may stutter the first time you play each part.");

export const SIXTY = t("60 frames a second");
export const FRAMES = t("Frames a second");

/// Whether 60 is all there is to choose, and a switch says it.
export function onlySixty(smooth: Smooth): boolean {
  return smooth.rates.join() === "60";
}

/// Not by a rate so near the screen's that nobody sees it: the packs' 244 is
/// meant for a screen of 240. As `past_screen` has it (backends/cemu/mod.rs).
export function pastScreen(smooth: Smooth, rate: number | null): boolean {
  return rate !== null && smooth.screen !== null && rate * 50 > smooth.screen * 51;
}

/// What the screen and the PC make of that rate.
export function rateWords(smooth: Smooth, rate: number | null): string {
  if (smooth.screen === null) return t("Higher rates need a faster PC.");
  if (!pastScreen(smooth, rate)) return t("This screen shows at most {most}. Higher rates need a faster PC.", { most: smooth.screen });
  return t("This screen shows at most {most}, so {rate} won't look smoother. It also needs a faster PC.", { most: smooth.screen, rate: rate! });
}

export const PICTURE_AND_RATE = t("Picture and frame rate");

/// Said where a game has no choice of one or the other. The packs, where its
/// emulator has them, can hold more than these two choices know of.
export const nothingLarger = (packs: boolean): string => orAPack(t("Omoio has no larger picture to offer for this game."), packs);
export const nothingFaster = (packs: boolean): string => orAPack(t("Omoio has no higher frame rate to offer for this game."), packs);
const orAPack = (text: string, packs: boolean) => (packs ? `${text} ${t("If other players made one, it's under Community packs.")}` : text);

export const PICTURE_NAMES = { original: t("Original"), fits: t("Fits your screen"), best: t("Best") };

/// What the picture stands on with these settings chosen, by its value.
export function pictureNow(picture: Picture, chosen: ChosenSettings): string {
  return picture.key === null ? picture.now : chosen[picture.key] ?? picture.standard;
}

/// What the game's own rate is called among the others.
export const ownRate = ({ own }: Smooth): string => (own === null ? PICTURE_NAMES.original : t("Original ({rate})", { rate: own }));

/// What both stand on in as few words as there are, "4K, 60".
export function pictureAndRate({ picture, smooth, chosen }: GameSettings): string {
  if (!picture && !smooth) return t("Nothing to choose");
  const now: string[] = [];
  if (picture) {
    const value = pictureNow(picture, chosen);
    const choice = picture.choices.find((each) => each.value === value);
    const [width, height] = (choice?.size ?? (value === picture.now ? picture.now_size : "")).split(" x ").map(Number);
    // A console drawn in 4:3 has a size nobody knows a screen by.
    const known = width * 9 === height * 16;
    const name = choice ? PICTURE_NAMES[choice.id] : t("Your own");
    now.push(choice?.id === "original" || !known ? name : height === 2160 ? "4K" : `${height}p`);
  }
  if (smooth?.now) now.push(String(smooth.now));
  return now.join(", ") || PICTURE_NAMES.original;
}

/// Whether the picture was changed somewhere the settings don't hold it.
const sizeKept = ({ picture }: GameSettings) => picture !== null && picture.key === null && picture.now !== picture.standard;

/// How many things are changed for this game, the picture and the frame rate
/// among them.
export function changedCount(settings: GameSettings): number {
  const kept = [sizeKept(settings), settings.smooth !== null && settings.smooth.now !== null];
  return Object.keys(settings.chosen).length + kept.filter(Boolean).length;
}

/// Puts all of that back, and `settings` with it.
export async function putAllBack(titleId: string, settings: GameSettings): Promise<void> {
  const { picture, smooth } = settings;
  await setGameSettings(titleId, {});
  settings.chosen = {};
  if (picture && sizeKept(settings)) {
    await setPicture(titleId, picture.standard);
    picture.now = picture.standard;
  }
  if (smooth && smooth.now !== null) {
    await setSmooth(titleId, null);
    smooth.now = null;
  }
}

/// The name and the line about it for that value. One the player set
/// elsewhere is none of the choices, and is left until one is picked.
export function pictureWords(picture: Picture, value: string): { name: string; hint: string; what: string } {
  const choice = picture.choices.find((each) => each.value === value);
  if (choice) {
    // The screen or the graphics card leaves the game's own size alone.
    const alone = picture.choices.length === 1 ? ` ${nothingLarger(false)}` : "";
    return { name: PICTURE_NAMES[choice.id], hint: said(choice.hint) + alone, what: choice.what };
  }
  const hint = value === picture.now
    ? t("{size}, a size you set yourself. It stays until you pick another.", { size: picture.now_size })
    : t("A size you set yourself. It stays until you pick another.");
  return { name: t("Your own"), hint, what: "" };
}

function control(
  option: GameOption,
  current: string,
  onChange: (value: string) => void
): HTMLElement {
  if (option.kind === "switch" || option.kind === "choice") {
    const select = document.createElement("select");
    select.className = "select";
    const untouched = omoioDefaults.includes(option.key) ? OMOIOS_CHOICE : defaultLabel;
    const values: [string, string][] =
      option.kind === "switch"
        ? [[DEFAULT, untouched], ["true", t("On")], ["false", t("Off")]]
        : [[DEFAULT, untouched], ...option.choices.map((c): [string, string] => [c, said(c)])];
    // One set elsewhere that isn't on offer is still what the game has.
    if (!values.some(([value]) => value === current)) values.push([current, current]);
    for (const [value, label] of values) {
      const opt = document.createElement("option");
      opt.value = value;
      opt.textContent = label;
      opt.selected = value === current;
      select.appendChild(opt);
    }
    select.onchange = () => onChange(select.value);
    return select;
  }

  const input = document.createElement("input");
  input.className = option.kind === "number" ? "number" : "text-in";
  input.value = current;
  // The emulator's own value, so leaving the field empty is visibly the same
  // as not setting it.
  input.placeholder = option.default === "" ? t("Default ## one choice in a list") : option.default;

  if (option.kind === "number") {
    input.type = "number";
    const bounded = option.max > option.min;
    if (bounded) {
      input.min = String(option.min);
      input.max = String(option.max);
    }
    input.onchange = () => {
      if (input.value === "") return onChange(DEFAULT);
      if (bounded) {
        input.value = String(Math.min(option.max, Math.max(option.min, Number(input.value))));
      }
      onChange(input.value);
    };
    return input;
  }

  input.type = "text";
  input.spellcheck = false;
  input.onchange = () => onChange(input.value.trim());
  return input;
}

function settingRow(
  option: GameOption,
  chosen: ChosenSettings,
  onChanged: () => void,
  showKey: boolean,
  reasons: Record<string, string>
): HTMLElement {
  const row = document.createElement("div");
  row.className = "setting";

  const left = document.createElement("div");
  const name = document.createElement("div");
  name.className = "setting-k";
  name.textContent = showKey ? option.label : said(option.label);
  left.appendChild(name);

  // Where we have renamed a setting, the emulator's name for it is shown
  // underneath, because that is the name in any advice you have been given.
  // Where we have not, the name above is already the emulator's own and
  // repeating it says nothing.
  if (showKey && option.label !== option.name) {
    const path = document.createElement("div");
    path.className = "setting-path";
    path.textContent = option.key.split("\n").join(" / ");
    left.appendChild(path);
  }
  if (option.hint) {
    const hint = document.createElement("div");
    hint.className = "setting-hint";
    hint.textContent = said(option.hint);
    left.appendChild(hint);
  }
  const why = reasons[option.key];
  if (why) {
    const set = document.createElement("div");
    set.className = "setting-hint";
    set.textContent = t("Omoio sets this for this game. {why}", { why: said(why) });
    left.appendChild(set);
  }

  const right = document.createElement("div");
  right.className = "row-actions";
  right.appendChild(
    control(option, chosen[option.key] ?? DEFAULT, (value) => {
      if (value === DEFAULT) delete chosen[option.key];
      else chosen[option.key] = value;
      row.classList.toggle("changed", option.key in chosen);
      onChanged();
    })
  );

  row.classList.toggle("changed", option.key in chosen);
  row.append(left, right);
  return row;
}

/// The folder the player's own texture files go in, and how many are there.
function texturesRow(titleId: string): HTMLElement {
  const folder = row(t("Textures folder"), " ");
  const hint = folder.row.querySelector<HTMLElement>(".setting-hint")!;
  const count = async () => {
    try {
      const n = await ownTextures(titleId);
      hint.textContent = n === 0 ? t("No textures in it yet.") : plural(n, "{n} texture in it.", "{n} textures in it.");
    } catch (err) {
      console.warn("Couldn't count a game's textures:", err);
    }
  };
  const open = button(t("Open folder"), async () => {
    try {
      await openOwnTextures(titleId);
    } catch (err) {
      hint.textContent = typeof err === "string" ? said(err) : t("Couldn't open the folder.");
    }
  });
  folder.right.append(open);
  // Back from Explorer, where files may have gone in.
  const back = () => (folder.row.isConnected ? void count() : removeEventListener("focus", back));
  addEventListener("focus", back);
  void count();
  return folder.row;
}

function groupInto(
  titleId: string,
  pane: HTMLElement,
  options: GameOption[],
  chosen: ChosenSettings,
  onChanged: () => void,
  showKeys: boolean,
  reasons: Record<string, string>
): { group: HTMLElement; rows: { row: HTMLElement; text: string }[] }[] {
  const built: { group: HTMLElement; rows: { row: HTMLElement; text: string }[] }[] = [];
  let current = "";
  let section: HTMLElement | null = null;
  let rows: { row: HTMLElement; text: string }[] = [];

  for (const option of options) {
    if (option.group !== current || !section) {
      current = option.group;
      section = document.createElement("div");
      section.className = "sec";
      const heading = document.createElement("div");
      heading.className = "sec-h";
      heading.textContent = showKeys
        ? current
        : GROUP_TITLES[current] ?? said(current);
      section.appendChild(heading);
      pane.appendChild(section);
      rows = [];
      built.push({ group: section, rows });
    }
    const row = settingRow(option, chosen, onChanged, showKeys, reasons);
    const text = `${option.group} ${option.name} ${option.label} ${said(option.label)}`.toLowerCase();
    section.appendChild(row);
    rows.push({ row, text });
    if (option.key === OWN_PORTAL) {
      const portal = realPortalRow();
      section.appendChild(portal);
      rows.push({ row: portal, text });
    }
    if (option.key === OWN_TEXTURES) {
      const folder = texturesRow(titleId);
      section.appendChild(folder);
      rows.push({ row: folder, text });
    }
  }
  return built;
}

/// `only` leaves the picture and the frame rate alone on the sheet, with
/// whether the game's emulator has packs.
export async function openGameSettings(
  titleId: string,
  title: string,
  onSaved: () => void,
  only?: { packs: boolean }
): Promise<void> {
  const settings = await gameSettings(titleId);
  const { emulator, options, chosen: saved, reasons, common_groups, picture, smooth } = settings;
  defaultLabel = t("{emulator} default", { emulator });
  omoioDefaults = settings.omoio_defaults;
  // Worked on as a copy, so Cancel really does leave things as they were.
  const chosen: ChosenSettings = { ...saved };

  const name = only ? PICTURE_AND_RATE : t("Game settings");
  const { sheet, close } = openSheet(name, () => close(), "wide");

  const head = document.createElement("div");
  head.innerHTML = `
    <div class="sheet-h">${name}</div>
    <div class="sheet-p"></div>
  `;
  head.querySelector<HTMLElement>(".sheet-p")!.textContent = only
    ? t("Only for {title}. It counts from the next time the game starts.", { title })
    : t("Only for {title}. Anything left on default is left to {emulator}.", { title, emulator });
  sheet.appendChild(head);

  const countLine = document.createElement("span");
  countLine.className = "cfg-v";
  function refreshCount() {
    const n = changedCount({
      ...settings,
      chosen,
      picture: picture && { ...picture, now: sizePicked ?? picture.now },
      smooth: smooth && { ...smooth, now: smoothPicked === undefined ? smooth.now : smoothPicked },
    });
    countLine.textContent = n === 0 ? t("Nothing changed") : t("{n} changed", { n });
    showSize();
  }

  /// Picked here and not saved yet, where the picture isn't one of the
  /// settings below.
  let sizePicked: string | null = null;
  const sizeRow = document.createElement("div");
  sizeRow.className = "setting picture";
  sizeRow.innerHTML = `<div><div class="setting-k">${t("Picture")}</div><div class="setting-hint"></div><div class="setting-path"></div></div>`;
  /// Follows the resolution when it is changed further down.
  function showSize() {
    if (!picture) return;
    const now = sizePicked ?? pictureNow(picture, chosen);
    const { name, hint, what } = pictureWords(picture, now);
    sizeRow.querySelector(".setting-hint")!.textContent = hint;
    sizeRow.querySelector(".setting-path")!.textContent = what;
    const names = picture.choices.map((choice): [string, string] => [choice.value, PICTURE_NAMES[choice.id]]);
    if (!names.some(([value]) => value === now)) names.push([now, name]);
    const had = sizeRow.querySelector<HTMLElement>(".seg");
    const focused = had?.contains(document.activeElement);
    had?.remove();
    const choices = segmented(t("Picture"), names, now, pickSize);
    sizeRow.append(choices);
    // Drawn anew under the key that picked it.
    if (focused) choices.querySelector<HTMLElement>('[aria-pressed="true"]')?.focus();
  }
  function pickSize(value: string) {
    const key = picture!.key;
    if (key === null) {
      sizePicked = value;
    } else {
      if (value === picture!.standard) delete chosen[key];
      else chosen[key] = value;
      fillPanes();
    }
    refreshCount();
  }
  if (picture) sheet.appendChild(sizeRow);
  else if (only) sheet.appendChild(row(t("Picture"), nothingLarger(only.packs)).row);

  /// Null is the game's own rate.
  let smoothPicked: number | null | undefined;
  if (smooth) {
    const pick = (rate: number | null) => {
      smoothPicked = rate;
      frames.say(rateWords(smooth, rate));
      refreshCount();
    };
    const frames = row(onlySixty(smooth) ? SIXTY : FRAMES, said(smooth.about));
    if (onlySixty(smooth)) {
      const on = toggle(smooth.now !== null, async (on) => pick(on ? 60 : null));
      on.setAttribute("aria-label", SIXTY);
      frames.right.append(on);
    } else {
      const rates = smooth.rates.map((rate): [string, string] => [String(rate), String(rate)]);
      // On one line, as the picture's is.
      frames.row.classList.add("picture");
      frames.right.replaceWith(segmented(FRAMES, [["", ownRate(smooth)], ...rates], String(smooth.now ?? ""), (rate) => pick(rate === "" ? null : Number(rate))));
    }
    frames.say(rateWords(smooth, smooth.now));
    frames.row.classList.add("frames");
    sheet.appendChild(frames.row);
  } else if (only) {
    sheet.appendChild(row(FRAMES, nothingFaster(only.packs)).row);
  }

  const tabs = document.createElement("div");
  tabs.className = "tabs";
  const commonTab = document.createElement("button");
  commonTab.className = "tab on";
  commonTab.textContent = t("Common");
  const advancedTab = document.createElement("button");
  advancedTab.className = "tab";
  advancedTab.textContent = t("Advanced ({n})", { n: options.length });
  tabs.append(commonTab, advancedTab);

  const commonPane = document.createElement("div");
  commonPane.className = "settings-scroll";
  const advancedPane = document.createElement("div");
  advancedPane.className = "settings-scroll gone";

  const search = document.createElement("input");
  search.type = "search";
  search.className = "text-in search";
  search.placeholder = t("Search all settings");
  search.spellcheck = false;
  const searchWrap = document.createElement("div");
  searchWrap.className = "sheet-search gone";
  searchWrap.appendChild(search);
  if (!only) sheet.append(tabs, searchWrap, commonPane, advancedPane);

  // Emulators list the processor first. Picture is what people come here to
  // change, so each emulator names its groups for Common starting with it.
  const common = common_groups.flatMap((group) => options.filter((o) => o.common && o.group === group));
  const noMatch = document.createElement("div");
  noMatch.className = "sheet-p gone";
  noMatch.textContent = t("No setting by that name.");
  let advanced: ReturnType<typeof groupInto> = [];
  /// Built again when the picture is picked above, so the resolution in
  /// them says the same.
  function fillPanes() {
    if (only) return;
    commonPane.replaceChildren();
    advancedPane.replaceChildren();
    if (settingsToCome(settings)) {
      const empty = document.createElement("div");
      empty.className = "sheet-p";
      empty.textContent = t("Start a game once and the full list of settings appears here.");
      commonPane.appendChild(empty);
    }
    groupInto(titleId, commonPane, common, chosen, refreshCount, false, reasons);
    advanced = groupInto(titleId, advancedPane, options, chosen, refreshCount, true, reasons);
    advancedPane.appendChild(noMatch);
    filter();
  }

  function filter() {
    const q = search.value.trim().toLowerCase();
    let hits = 0;
    for (const { group, rows } of advanced) {
      let shown = 0;
      for (const { row, text } of rows) {
        const match = q === "" || text.includes(q);
        row.classList.toggle("gone", !match);
        if (match) shown += 1;
      }
      group.classList.toggle("gone", shown === 0);
      hits += shown;
    }
    noMatch.classList.toggle("gone", hits > 0);
  }
  search.oninput = filter;
  fillPanes();

  function showTab(advancedOn: boolean) {
    commonTab.classList.toggle("on", !advancedOn);
    advancedTab.classList.toggle("on", advancedOn);
    commonPane.classList.toggle("gone", advancedOn);
    advancedPane.classList.toggle("gone", !advancedOn);
    searchWrap.classList.toggle("gone", !advancedOn);
    if (advancedOn) search.focus();
  }
  commonTab.onclick = () => showTab(false);
  advancedTab.onclick = () => showTab(true);

  const actions = document.createElement("div");
  actions.className = "sheet-actions";
  const reset = document.createElement("button");
  reset.className = "btn ghost";
  reset.textContent = t("Reset all");
  asksFirst(reset, t("Put every setting back?"), t("Resetting…"), () => keep(() => putAllBack(titleId, settings), t("Couldn't reset these settings.")));
  const cancel = document.createElement("button");
  cancel.className = "btn ghost";
  cancel.textContent = t("Cancel");
  cancel.onclick = close;
  const save = document.createElement("button");
  save.className = "btn solid";
  save.textContent = t("Save");
  const saveAll = async () => {
    await setGameSettings(titleId, chosen);
    if (sizePicked !== null) await setPicture(titleId, sizePicked);
    if (smoothPicked !== undefined) await setSmooth(titleId, smoothPicked);
  };
  save.onclick = () => void keep(saveAll, t("Couldn't save these settings.")).catch(() => {});

  const failed = document.createElement("div");
  failed.className = "note gone";
  failed.setAttribute("role", "alert");

  /// The sheet stays open with what was picked in it when it can't be saved,
  /// and says why before this fails.
  async function keep(change: () => Promise<void>, otherwise: string) {
    save.disabled = reset.disabled = true;
    failed.classList.add("gone");
    try {
      await change();
    } catch (err) {
      failed.textContent = typeof err === "string" ? err : otherwise;
      failed.classList.remove("gone");
      save.disabled = reset.disabled = false;
      throw err;
    }
    onSaved();
    close();
  }

  const foot = document.createElement("div");
  foot.className = "sheet-foot";
  // They count and reset the settings that aren't on the sheet too.
  if (only) {
    foot.classList.add("lined");
    actions.append(cancel);
    if (picture || smooth) actions.append(save);
    else cancel.textContent = t("Close");
  } else {
    foot.append(countLine);
    actions.append(reset, cancel, save);
  }
  foot.append(actions);
  sheet.append(failed, foot);

  refreshCount();
}
