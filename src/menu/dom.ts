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

/// Brings half a swapper to the middle of its spot. Only SWAP Force draws a
/// half where it sits on the whole figure, and only its pictures are this
/// large; the games after it draw each half on its own.
export function centreHalf(picture: HTMLImageElement, half: "top" | "bottom"): void {
  picture.addEventListener("load", () => {
    if (picture.naturalWidth >= 512) picture.classList.add(`half-${half}`);
  });
}
