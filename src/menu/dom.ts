/// The few helpers every menu over a game builds its page with.

export function node<K extends keyof HTMLElementTagNameMap>(tag: K, className: string, text?: string): HTMLElementTagNameMap[K] {
  const made = document.createElement(tag);
  made.className = className;
  if (text !== undefined) made.textContent = text;
  return made;
}

export function svg(shape: string): string {
  return `<svg viewBox="0 0 24 24" aria-hidden="true">${shape}</svg>`;
}

export function image(source: string): HTMLImageElement {
  const made = node("img", "");
  made.src = source;
  made.alt = "";
  made.decoding = "async";
  return made;
}

/// How a game draws its figures' pictures, told by their width, which each
/// game has one of: Trap Team in rounded squares with a soft white edge,
/// SuperChargers and Imaginators in discs. The rest stand free, or are left
/// as they are.
const SHAPES = new Map([
  [128, "square"],
  [88, "round"],
  [172, "round"],
]);
/// The shape of each picture seen, so a page drawn again has it at once.
const shapes = new Map<string, string | undefined>();

/// Puts the class of a picture's shape on the spot it is drawn in. It goes by
/// the picture and not by the game that runs, since one game's list also
/// shows pictures out of another.
export function shapeTo(picture: HTMLImageElement, spot: HTMLElement): void {
  const set = (shape: string | undefined) => shape && spot.classList.add(shape);
  if (shapes.has(picture.src)) set(shapes.get(picture.src));
  else
    picture.addEventListener("load", () => {
      shapes.set(picture.src, SHAPES.get(picture.naturalWidth));
      set(shapes.get(picture.src));
    });
}

/// Brings half a swapper to the middle of its spot. Only SWAP Force draws a
/// half where it sits on the whole figure, and only its pictures are this
/// large; the games after it draw each half on its own.
export function centreHalf(picture: HTMLImageElement, half: "top" | "bottom"): void {
  picture.addEventListener("load", () => {
    if (picture.naturalWidth >= 512) picture.classList.add(`half-${half}`);
  });
}
