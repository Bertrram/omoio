import { convertFileSrc } from "@tauri-apps/api/core";
import type { Game } from "../api";

/// Every title id gives the same number every time, so a game without art is
/// still recognisable rather than a grey box, and stays the same wherever it
/// appears.
function hashOf(titleId: string): number {
  let hash = 0;
  for (const ch of titleId) hash = (hash * 31 + ch.charCodeAt(0)) & 0xffff;
  return hash;
}

/// The two colours a game lends Big Picture's own screens.
export function tint(titleId: string): { back: string; front: string } {
  const hue = hashOf(titleId) % 360;
  return { back: `hsl(${hue} 32% 14%)`, front: `hsl(${(hue + 40) % 360} 58% 52%)` };
}

/// The large shape on a made tile, one of four by the title id.
const SHAPES: ((f: string) => string)[] = [
  (f) =>
    `<circle cx="118" cy="38" r="40" fill="none" stroke="${f}" stroke-width="12" opacity=".5"/><circle cx="118" cy="38" r="17" fill="${f}" opacity=".55"/>`,
  (f) => `<path d="M62 100L112 8l50 92z" fill="${f}" opacity=".36"/><path d="M100 100l34-60 34 60z" fill="${f}" opacity=".5"/>`,
  (f) => `<path d="M70 96L128-6h20L90 96zM102 96L160-6h20L122 96z" fill="${f}" opacity=".42"/>`,
  (f) =>
    `<path d="M124-4l42 42-42 42-42-42z" fill="${f}" opacity=".34"/><path d="M124 16l22 22-22 22-22-22z" fill="${f}" opacity=".5"/>`,
];

/// Two tiles of one game can be on screen at once, and a gradient is found
/// by an id the whole page shares.
let gradients = 0;

/// A tile for a game with no picture of its own, wide like the pictures games
/// do have, so every tile is the same shape. Shared by the library, the
/// catalogue and Big Picture so one game never looks like two. `words` off
/// leaves the initials out, for a tile blurred behind something.
export function placeholderArt(titleId: string, name: string, words = true): string {
  const hash = hashOf(titleId);
  const hue = hash % 360;
  const second = (hue + 46) % 360;
  const gradient = `made-art-${gradients++}`;
  const initials = name
    .replace(/[^A-Za-z0-9 ]/g, "")
    .split(" ")
    .filter((word) => word && !/^(of|the|and|s)$/i.test(word))
    .slice(0, 2)
    .map((word) => word[0].toUpperCase())
    .join("");
  return `
    <svg viewBox="0 0 160 90" preserveAspectRatio="xMidYMid slice" aria-hidden="true">
      <defs><linearGradient id="${gradient}" x1="0" y1="0" x2="1" y2="1">
        <stop stop-color="hsl(${hue} 46% 26%)"/><stop offset="1" stop-color="hsl(${second} 52% 11%)"/>
      </linearGradient></defs>
      <rect width="160" height="90" fill="url(#${gradient})"/>
      ${SHAPES[(hash >> 4) % SHAPES.length](`hsl(${second} 64% 58%)`)}
      ${words ? `<text x="11" y="77" fill="var(--on-brand)" font-family="system-ui" font-size="29" font-weight="750" letter-spacing="-1">${initials}</text>` : ""}
    </svg>`;
}

/// A library game's own picture, or a made one for a game without.
export function pictureOf(game: Game, words = true): string {
  return game.cover
    ? `<img class="cover" src="${convertFileSrc(game.cover)}" alt="" loading="lazy">`
    : placeholderArt(game.title_id, game.title, words);
}

/// Puts a game's picture, blurred by the stylesheet, behind its hero. It
/// fades in over the last one, which goes once it is covered.
export function showBehind(behind: HTMLElement, game: Game): void {
  const layer = document.createElement("div");
  layer.className = "arriving";
  layer.innerHTML = pictureOf(game, false);
  layer.onanimationend = () => {
    layer.classList.remove("arriving");
    while (layer.previousSibling) layer.previousSibling.remove();
  };
  behind.append(layer);
}

/// Narrower than this, a picture filling a 16:9 tile would lose too much of
/// itself. A Wii U game's icon is square; a PS3 icon, a Wii U boot picture
/// and RAWG's art are all wider and still fill the tile.
const NARROWEST_FILLING = 4 / 3;

/// Shows each cover in `root` that is narrower than its tile whole, centred
/// on a blurred, darkened copy of itself, rather than cut down to a strip.
/// A picture's shape is known only once it has loaded, so it is decided then.
export function fitCovers(root: ParentNode): void {
  for (const img of root.querySelectorAll<HTMLImageElement>("img.cover")) {
    const fit = () => {
      if (img.classList.contains("whole")) return;
      if (!img.naturalWidth || img.naturalWidth / img.naturalHeight >= NARROWEST_FILLING) return;
      const behind = img.cloneNode() as HTMLImageElement;
      behind.className = "cover-behind";
      img.classList.add("whole");
      img.before(behind);
    };
    if (img.complete) fit();
    else img.addEventListener("load", fit, { once: true });
  }
}
