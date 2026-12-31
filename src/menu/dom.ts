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

/// The part of a picture with something drawn in it: how far in it starts from
/// the top, right, bottom and left, each as a share of the picture.
type Margins = [number, number, number, number];

/// Kept by picture, since a menu is drawn again on every press and measuring
/// a full tab of them takes longer than a frame.
const margins = new Map<string, Margins>();

function marginsOf(picture: HTMLImageElement): Margins {
  const size = 128;
  const canvas = document.createElement("canvas");
  canvas.width = canvas.height = size;
  const pen = canvas.getContext("2d", { willReadFrequently: true })!;
  pen.drawImage(picture, 0, 0, size, size);
  const { data } = pen.getImageData(0, 0, size, size);
  let [top, right, bottom, left] = [size, 0, 0, size];
  for (let y = 0; y < size; y++) {
    for (let x = 0; x < size; x++) {
      // A glow fades out over many pixels, and its faintest ones aren't seen.
      if (data[(y * size + x) * 4 + 3] < 24) continue;
      top = Math.min(top, y);
      bottom = Math.max(bottom, y + 1);
      left = Math.min(left, x);
      right = Math.max(right, x + 1);
    }
  }
  return top === size ? [0, 0, 0, 0] : [top / size, 1 - right / size, 1 - bottom / size, left / size];
}

/// A figure's picture with the empty edge around it cut away, so that every
/// figure fills its spot alike. The games leave each its own room: SWAP Force
/// draws half a swapper where it sits on the whole one, in a third of the
/// picture. Several are layers of one, such as a swapper's two halves, and
/// are cut alike so they still meet.
export function figureLayers(sources: string[]): HTMLImageElement[] {
  const layers = sources.map((source) => {
    const layer = image(source);
    // Omoio's files come from an address of their own, and without this the
    // page may show a picture but not read its pixels.
    layer.crossOrigin = "anonymous";
    return layer;
  });
  const fit = () => {
    const each = sources.map((source) => margins.get(source));
    if (!each.every((one) => one !== undefined)) return;
    const inset = [0, 1, 2, 3].map((side) => `${Math.min(...each.map((one) => one[side])) * 100}%`).join(" ");
    for (const layer of layers) layer.style.setProperty("object-view-box", `inset(${inset})`);
  };
  layers.forEach((layer, index) =>
    layer.addEventListener("load", () => {
      if (!margins.has(sources[index])) margins.set(sources[index], marginsOf(layer));
      fit();
    })
  );
  fit();
  return layers;
}
