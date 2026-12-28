import { linux } from "../system";
import type { PadFamily } from "../api";
import { t } from "../language";

/// What each place on a pad is called on each kind of pad, for anything that
/// names a button to the player. A place a kind does not name differently
/// falls through to COMMON.
export const FAMILY_NAMES: Record<PadFamily, Record<string, string>> = {
  xbox: {
    South: "A",
    East: "B",
    West: "X",
    North: "Y",
    LB: "LB",
    RB: "RB",
    LT: "LT",
    RT: "RT",
    Back: t("View"),
    Start: t("Menu"),
    Guide: t("Home"),
  },
  playstation: {
    South: t("Cross"),
    East: t("Circle"),
    West: t("Square"),
    North: t("Triangle"),
    LB: "L1",
    RB: "R1",
    LT: "L2",
    RT: "R2",
    LS: "L3",
    RS: "R3",
    Back: t("Share"),
    Start: t("Options"),
    Guide: t("Home"),
  },
  nintendo: {
    South: "B",
    East: "A",
    West: "Y",
    North: "X",
    LB: "L",
    RB: "R",
    LT: "ZL",
    RT: "ZR",
    Back: t("Minus"),
    Start: t("Plus"),
    Guide: t("Home"),
  },
  generic: {
    South: t("Bottom button"),
    East: t("Right button"),
    West: t("Left button"),
    North: t("Top button"),
    LB: t("Left bumper"),
    RB: t("Right bumper"),
    LT: t("Left trigger"),
    RT: t("Right trigger"),
    Back: t("Back"),
    Start: t("Start"),
    Guide: t("Home"),
  },
  // A keyboard player's places are named by what each console calls them,
  // so the keyboard has no names of its own.
  keyboard: {},
};

const COMMON: Record<string, string> = {
  LS: t("Left stick press"),
  RS: t("Right stick press"),
  Up: t("D-pad up"),
  Down: t("D-pad down"),
  Left: t("D-pad left"),
  Right: t("D-pad right"),
  "LS Y+": t("Left stick up"),
  "LS Y-": t("Left stick down"),
  "LS X-": t("Left stick left"),
  "LS X+": t("Left stick right"),
  "RS Y+": t("Right stick up"),
  "RS Y-": t("Right stick down"),
  "RS X-": t("Right stick left"),
  "RS X+": t("Right stick right"),
};

/// What the setting "Buttons shown as" offers, each value with its words.
export const BUTTONS_AS: { value: string; label: string }[] = [
  { value: "", label: t("Automatic") },
  { value: "xbox", label: "Xbox" },
  { value: "playstation", label: "PlayStation" },
  { value: "nintendo", label: t("Nintendo") },
];

export const BUTTONS_AS_HELP = linux
  ? t("Automatic goes by the controller the system reports. Steam reports an Xbox one.")
  : t("Automatic goes by the controller Windows reports. DS4Windows and Steam report an Xbox one.");

let buttonsAs: PadFamily | null = null;

/// Names and draws every pad as the kind the player chose, from here on.
export function showButtonsAs(chosen: string | null | undefined) {
  buttonsAs = chosen && BUTTONS_AS.some((each) => each.value === chosen) ? (chosen as PadFamily) : null;
}

/// The kind of pad to name and draw `family` as.
export function shownFamily(family: PadFamily): PadFamily {
  return family === "keyboard" ? family : (buttonsAs ?? family);
}

export function nameOf(family: PadFamily, input: string): string {
  return FAMILY_NAMES[shownFamily(family)][input] ?? COMMON[input] ?? input;
}

/// A pad's button as a sentence says to press it. The menus' button is any
/// pad's, so it has no kind of its own.
export function pressName(input: string): string {
  if (input === "Guide") return t("the home button ## after Press");
  if (input === "LS") return t("the left stick ## after Press");
  if (input === "RS") return t("the right stick ## after Press");
  return nameOf("generic", input);
}

/// What the keyboard's named keys and the mouse are called for people. The
/// keys that print a character are named by it instead (`keyName`).
const KEY_WORDS: Record<string, string> = {
  Backspace: t("Backspace"),
  Tab: "Tab",
  Enter: "Enter",
  ShiftLeft: t("Left Shift"),
  ShiftRight: t("Right Shift"),
  Space: t("Space"),
  CapsLock: t("Caps Lock"),
  NumpadMultiply: t("Num *"),
  NumpadSubtract: t("Num -"),
  NumpadAdd: t("Num +"),
  NumpadDecimal: t("Num ."),
  NumpadEnter: t("Num Enter"),
  NumpadDivide: t("Num /"),
  Home: t("Home"),
  End: t("End"),
  PageUp: t("Page Up"),
  PageDown: t("Page Down"),
  Delete: t("Delete"),
  ArrowUp: t("Up arrow"),
  ArrowDown: t("Down arrow"),
  ArrowLeft: t("Left arrow"),
  ArrowRight: t("Right arrow"),
  MouseLeft: t("Left click"),
  MouseRight: t("Right click"),
  MouseMiddle: t("Middle click"),
  MouseBack: t("Mouse back button"),
  MouseForward: t("Mouse forward button"),
  WheelUp: t("Wheel up"),
  WheelDown: t("Wheel down"),
  MouseMoveLeft: t("Mouse left"),
  MouseMoveRight: t("Mouse right"),
  MouseMoveUp: t("Mouse up"),
  MouseMoveDown: t("Mouse down"),
};

/// What the keys that print a character print on a US keyboard, for when
/// the keyboard's own layout can't be read.
const US_PRINTS: Record<string, string> = {
  Minus: "-",
  Equal: "=",
  BracketLeft: "[",
  BracketRight: "]",
  Semicolon: ";",
  Quote: "'",
  Backquote: "`",
  Backslash: "\\",
  IntlBackslash: "\\",
  Comma: ",",
  Period: ".",
  Slash: "/",
};

/// What each key prints on the keyboard in use, by `KeyboardEvent.code`.
export type KeyLayout = ReadonlyMap<string, string> | null;

type LayoutReader = { keyboard?: { getLayoutMap(): Promise<ReadonlyMap<string, string>> } };

/// The keyboard's own layout, so the key right of T reads Z on a German
/// keyboard. Null where the browser can't tell, and the keys then read as on
/// a US keyboard. It never holds the screen up for long.
export async function keyboardLayout(): Promise<KeyLayout> {
  try {
    const reader = (navigator as Navigator & LayoutReader).keyboard;
    if (!reader) return null;
    const late = new Promise<null>((done) => window.setTimeout(() => done(null), 300));
    return await Promise.race([reader.getLayoutMap(), late]);
  } catch {
    return null;
  }
}

/// A key or mouse input as people call it: "W", "Space", "Left click". A key
/// that prints a character is named by what it prints on this keyboard.
export function keyName(input: string, layout: KeyLayout): string {
  const named = KEY_WORDS[input];
  if (named) return named;
  if (input.startsWith("Numpad")) return t("Num {key}", { key: input.slice("Numpad".length) });
  const printed = layout?.get(input);
  // A dead key, such as the accent key on many European keyboards, may come
  // back as nothing or as more than one character.
  if (printed && [...printed].length === 1) {
    const upper = printed.toUpperCase();
    return [...upper].length === 1 ? upper : printed;
  }
  if (/^Key[A-Z]$/.test(input)) return input.slice("Key".length);
  if (/^Digit[0-9]$/.test(input)) return input.slice("Digit".length);
  return US_PRINTS[input] ?? input;
}

/// A place's inputs, kept separated by spaces, each as people call it.
export function keyNames(inputs: string, layout: KeyLayout): string[] {
  return inputs
    .split(" ")
    .filter((input) => input)
    .map((input) => keyName(input, layout));
}
