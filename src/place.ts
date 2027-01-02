import "./styles/tokens.css";
import "./styles/place.css";
import { onPlaceLine, placeLine } from "./api";
import { t } from "./language";

/// The line over a game that asks for a figure: the button that opens the
/// menu, and what it does, as the game's own lines say theirs.

const box = document.getElementById("place")!;

function show(signs: string[]): void {
  box.classList.toggle("on", signs.length > 0);
  // The words stay while they fade.
  if (signs.length === 0) return;
  const drawn = signs.flatMap((svg, at) => {
    const sign = document.createElement("span");
    sign.className = "sign";
    sign.innerHTML = svg;
    // Either of two keys, not both at once.
    return at === 0 ? [sign] : ["/", sign];
  });
  const words = document.createElement("span");
  words.textContent = t("Open the Skylanders menu");
  box.replaceChildren(...drawn, words);
}

// Heard from first, so nothing said while the answer is on its way is missed.
let told = false;
await onPlaceLine((signs) => {
  told = true;
  show(signs);
});
const signs = await placeLine().catch(() => []);
if (!told) show(signs);
