import { padsHeld, portalButton, setPortalButton } from "../api";
import { t } from "../language";
import { nameOf } from "./padNames";

/// The pad button that opens a toy's menu over a game, and what a keycap
/// says for it after "Press". One button opens every toy's menu.
export async function menuButton(): Promise<{ place: string; name: string }> {
  const place = await portalButton();
  return { place, name: place === "LS" ? t("Left stick") : place === "RS" ? t("Right stick") : nameOf("generic", place) };
}

export async function menuButtonName(): Promise<string> {
  return (await menuButton()).name;
}

let recording = false;

/// Waits a few seconds for a press on any pad and makes that the button,
/// with `key` saying so meanwhile. A stick pushed a little is not a press, so
/// a pad resting off centre never records. Returns what went wrong, if
/// anything did.
export async function pickMenuButton(key: HTMLElement): Promise<string | null> {
  if (recording) return null;
  recording = true;
  key.classList.add("on");
  key.textContent = t("Press a button…");
  try {
    const down = new Set(await padsHeld());
    const until = Date.now() + 6000;
    let pressed: string | undefined;
    while (!pressed && Date.now() < until) {
      await new Promise((resolve) => setTimeout(resolve, 60));
      const now = await padsHeld();
      pressed = now.find((input) => !down.has(input) && !/^(LS|RS) [XY][+-]$/.test(input));
      for (const input of [...down]) if (!now.includes(input)) down.delete(input);
    }
    if (pressed) await setPortalButton(pressed);
    return null;
  } catch (err) {
    return typeof err === "string" ? err : t("Couldn't save that button.");
  } finally {
    recording = false;
    key.classList.remove("on");
    key.textContent = await menuButtonName().catch(() => "");
  }
}
