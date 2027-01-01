import { padInput } from "../api";

/// How long a wait for a press lasts.
export const LISTEN_MS = 6000;

/// The mouse's buttons by `MouseEvent.button`, named as core/keys.rs names
/// them.
const MOUSE_BUTTON = ["MouseLeft", "MouseMiddle", "MouseRight", "MouseBack", "MouseForward"];

/// A second press soon after the click that started a wait is that click
/// made double, not an answer. Windows' own double-click time is 500 ms by
/// default.
const DOUBLE_CLICK_MS = 500;

/// Keeps the rest of a mouse press that answered a wait from doing anything
/// else: its release, the click after it, and the menu a right click opens,
/// which Windows sends a moment after the release.
function swallowRestOfPress(): void {
  const kinds = ["mouseup", "click", "auxclick", "contextmenu"];
  const done = () => {
    for (const kind of kinds) window.removeEventListener(kind, eat, true);
  };
  function eat(event: Event): void {
    event.preventDefault();
    event.stopPropagation();
    if (event.type === "mouseup") window.setTimeout(done, 250);
  }
  for (const kind of kinds) window.addEventListener(kind, eat, true);
  window.setTimeout(done, LISTEN_MS);
}

/// A wheel turned one notch sends several events. Once the first has
/// answered a wait, the rest don't scroll the screen.
function swallowRestOfWheel(): void {
  const eat = (event: Event) => event.preventDefault();
  window.addEventListener("wheel", eat, { capture: true, passive: false });
  window.setTimeout(() => window.removeEventListener("wheel", eat, true), 300);
}

export interface KeyWait {
  /// Where a click or a turn of the wheel is an answer. A click anywhere
  /// else does what it was meant to, and ends the wait.
  area: HTMLElement;
  /// Every key that can be given, by its KeyboardEvent.code.
  keys: string[];
  /// Those that can't, each with why.
  refused: [string, string][];
  took(input: string): void;
  /// A key that can't be given was pressed, with why when that is known. The
  /// wait goes on.
  refuses(why: string | null): void;
  /// Nothing came, or Escape.
  over(): void;
}

/// Waits for the next key pressed anywhere, or the next mouse button or turn
/// of the wheel in `area`. The press or click that started the wait is over
/// by then, as a button is picked once it is let go, and a key held down
/// repeating is not a new press. Returns what ends the wait without a word.
export function waitForKey({ area, keys, refused, took, refuses, over }: KeyWait): () => void {
  const since = Date.now();
  const stop = () => {
    window.clearTimeout(timer);
    window.removeEventListener("keydown", onKey, true);
    window.removeEventListener("mousedown", onMouse, true);
    window.removeEventListener("wheel", onWheel, true);
  };
  const end = () => {
    stop();
    over();
  };
  const take = (input: string) => {
    stop();
    took(input);
  };

  function onKey(event: KeyboardEvent): void {
    if (!area.isConnected) return stop();
    // Tab, Space and Backspace would otherwise move the focus, press the
    // button or scroll while the key is meant for the game.
    event.preventDefault();
    event.stopPropagation();
    if (event.repeat) return;
    if (event.code === "Escape") return end();
    const turnedDown = refused.find(([code]) => code === event.code);
    if (!turnedDown && keys.includes(event.code)) return take(event.code);
    window.clearTimeout(timer);
    timer = window.setTimeout(end, LISTEN_MS);
    refuses(turnedDown?.[1] ?? null);
  }

  const isInArea = (event: Event) => event.target instanceof Node && area.contains(event.target);

  function onMouse(event: MouseEvent): void {
    if (!area.isConnected) return stop();
    if (!isInArea(event)) return end();
    event.preventDefault();
    event.stopPropagation();
    swallowRestOfPress();
    if (event.detail > 1 && Date.now() - since < DOUBLE_CLICK_MS) return;
    const input = MOUSE_BUTTON[event.button];
    if (input) take(input);
  }

  function onWheel(event: WheelEvent): void {
    if (!area.isConnected) return stop();
    if (!isInArea(event) || event.deltaY === 0) return;
    event.preventDefault();
    swallowRestOfWheel();
    take(event.deltaY < 0 ? "WheelUp" : "WheelDown");
  }

  let timer = window.setTimeout(end, LISTEN_MS);
  window.addEventListener("keydown", onKey, true);
  window.addEventListener("mousedown", onMouse, true);
  window.addEventListener("wheel", onWheel, { capture: true, passive: false });
  return stop;
}

export interface PadWait {
  device: string;
  took(input: string): void;
  /// Nothing came, Escape, or the pad went.
  over(): void;
}

/// Waits for the next button pressed on that pad. One held down already is
/// no answer until it is let go, and nor is a stick, which can rest off its
/// middle. Returns what ends the wait without a word.
export function waitForPad({ device, took, over }: PadWait): () => void {
  let on = true;
  const stop = () => {
    on = false;
    window.removeEventListener("keydown", onKey, true);
  };
  const end = () => {
    stop();
    over();
  };
  function onKey(event: KeyboardEvent): void {
    if (event.code !== "Escape") return;
    event.preventDefault();
    event.stopPropagation();
    end();
  }
  window.addEventListener("keydown", onKey, true);
  void (async () => {
    const until = Date.now() + LISTEN_MS;
    let down: string[] | null = null;
    while (on && Date.now() < until) {
      const held: string[] | null = await padInput(device).catch(() => null);
      if (!on) return;
      if (!held) break;
      const before = down ?? held;
      const pressed = held.find((input) => !before.includes(input) && !/^(LS|RS) [XY][+-]$/.test(input));
      if (pressed) {
        stop();
        return took(pressed);
      }
      down = held;
      await new Promise((wait) => setTimeout(wait, 60));
    }
    if (on) end();
  })();
  return stop;
}
