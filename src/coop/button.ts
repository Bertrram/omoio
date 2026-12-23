import { node } from "../menu/dom";
import { BUTTON } from "./words";

/// Puts a sentence into `into`, with `face` where it speaks of the menu
/// button: the button as it is printed on the pad, or a key's name. `face`
/// is Omoio's own drawing (padArt.ts), never anything from another PC.
export function withButton(into: HTMLElement, text: string, face: string): HTMLElement {
  into.replaceChildren(
    ...text.split(BUTTON).flatMap((part, at) => {
      if (at === 0) return [part];
      const key = node("kbd", "fr-key");
      key.innerHTML = face;
      return [key, part];
    }),
  );
  return into;
}
