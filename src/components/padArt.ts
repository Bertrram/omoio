import type { PadFamily } from "../api";
import { FAMILY_NAMES, nameOf, shownFamily } from "./padNames";

/// A point on the drawing, in the units of its viewBox.
export type Spot = [number, number];

/// The drawing's own size. It is drawn in millimetres, from the line down
/// the middle of the pad and the top of its body, so every size below is
/// about the size of the real thing. Anything placed beside it, such as the
/// labels on the Controllers screen, works in these units.
export const PAD_BOX = { x: -82, y: -8.5, width: 164, height: 109 };

/// Outlines as numbers: a start, then three points for each curve. Only the
/// right half is written down, and the left is the same curves mirrored, so
/// the two can never disagree.
interface Curves {
  body: number[];
  bumper: number[];
  trigger: number[];
  /// Where two parts of the shell meet.
  seam: number[];
}

/// Where things sit. Xbox and Nintendo pads put the left stick above the
/// d-pad; PlayStation pads put both sticks low and side by side, with a
/// touchpad between the middle buttons.
interface Layout {
  curves: Curves;
  ls: Spot;
  rs: Spot;
  dpad: Spot;
  face: Spot;
  /// From the middle of the face buttons to the middle of one of them.
  faceGap: number;
  back: Spot;
  start: Spot;
  guide: Spot;
  guideSize: number;
  /// Where the right shoulders' names are printed, on a pad with the room.
  names?: { trigger: Spot; bumper: Spot };
  /// Where a line to a right shoulder ends, clear of its name.
  trigger: Spot;
  bumper: Spot;
}

const XBOX: Layout = {
  curves: {
    body: [
      0, 0, 9.68, 0, 19.35, -1.17, 29, -0.4, 35.05, 0.08, 41.05, 1.33,
      46.5, 4, 50.88, 6.15, 54.78, 9.17, 57.8, 13, 61.73, 17.98, 63.93, 24.01,
      66, 30, 68.62, 37.58, 71.1, 45.21, 73, 53, 74.76, 60.23, 76.01, 67.58,
      76.5, 75, 76.83, 80.03, 76.75, 85.27, 74, 89.5, 71.78, 92.92, 68.06, 95.15,
      64, 95, 59.31, 94.83, 55.51, 91.63, 52.5, 88, 49.24, 84.07, 46.65, 79.58,
      43, 76, 39.63, 72.69, 35.49, 70.28, 31, 68.8, 21.06, 65.53, 10.43, 67,
      0, 67,
    ],
    bumper: [
      29, -0.4, 35.05, 0.08, 41.05, 1.33, 46.5, 4, 50.88, 6.15, 54.78, 9.17,
      57.8, 13, 60.63, 16.59, 62.56, 20.72, 64.19, 24.98, 58.72, 21.69, 54.53, 16.61,
      49, 13.4, 45.29, 11.24, 41.14, 10.03, 37, 8.9, 34.81, 8.3, 32.54, 7.68,
      31, 6, 29.44, 4.29, 29, 1.92, 29, -0.4,
    ],
    trigger: [
      29, -0.4, 29.07, -2.42, 30.64, -3.95, 32.4, -5, 34.56, -6.29, 36.99, -7.04,
      39.5, -7.2, 42.69, -7.41, 45.87, -6.66, 48.6, -5, 51.41, -3.28, 53.54, -0.71,
      55.4, 2, 57.19, 4.62, 58.78, 7.45, 59.2, 10.6, 59.46, 12.51, 59.24, 14.53,
      58, 16,
    ],
    seam: [
      64.19, 24.98, 63.11, 35.31, 63.25, 45.75, 61.6, 56, 59.95, 66.23, 56.45, 76.28,
      49.25, 83.73,
    ],
  },
  ls: [-37, 27],
  rs: [19.5, 49.5],
  dpad: [-19.5, 49.5],
  face: [37, 27],
  faceGap: 9.8,
  back: [-9.6, 27],
  start: [9.6, 27],
  guide: [0, 12],
  guideSize: 5.2,
  names: { trigger: [40.6, -1.2], bumper: [40.6, 7.4] },
  trigger: [51.6, -0.6],
  bumper: [55.2, 13.6],
};

const PLAYSTATION: Layout = {
  curves: {
    body: [
      0, 0, 9.34, 0, 18.68, 0.15, 28, 0.7, 34.03, 1.05, 40.05, 1.57,
      46, 2.6, 50.91, 3.45, 55.83, 4.66, 60, 7.4, 63.8, 9.89, 66.72, 13.47,
      68.8, 17.5, 71.45, 22.64, 72.67, 28.34, 73.8, 34, 75.26, 41.31, 76.59, 48.65,
      77.8, 56, 78.95, 62.96, 79.99, 69.95, 80, 77, 80.01, 82.52, 79.37, 88.11,
      76.8, 93, 74.95, 96.53, 71.91, 99.56, 68, 99.5, 64.33, 99.44, 61.51, 96.64,
      59.5, 93.5, 56.82, 89.32, 55.24, 84.56, 53.3, 80, 51.66, 76.14, 49.69, 72.33,
      46.5, 69.6, 43.01, 66.61, 38.5, 65.28, 34, 64.4, 22.82, 62.22, 11.38, 62.6,
      0, 62.6,
    ],
    bumper: [
      31, 2.4, 33.34, 1.55, 35.6, 0.46, 38, -0.2, 41.25, -1.09, 44.65, -1.16,
      48, -0.8, 51.65, -0.41, 55.27, 0.48, 58.4, 2.4, 61.44, 4.26, 63.82, 6.96,
      66.2, 9.6, 68.51, 12.16, 70.89, 15.02, 70.4, 18.4, 70.21, 19.72, 69.56, 20.91,
      68.8, 22,
    ],
    trigger: [
      28, 2.4, 31.16, 1.12, 33.9, -1, 37, -2.4, 40.29, -3.89, 43.89, -4.53,
      47.5, -4.4, 51.23, -4.26, 54.91, -3.29, 58, -1.2, 60.59, 0.56, 62.6, 3,
      64.6, 5.4, 66.32, 7.47, 68.08, 9.78, 67.6, 12.4, 67.38, 13.59, 66.69, 14.61,
      66, 15.6,
    ],
    seam: [
      27, 24.4, 31.05, 27.13, 34.84, 30.27, 38, 34, 41.02, 37.56, 43.42, 41.61,
      45, 46, 46.39, 49.86, 47.13, 53.91, 47.4, 58, 47.65, 61.85, 47.48, 65.75,
      46.29, 69.42,
    ],
  },
  ls: [-25.5, 48],
  rs: [25.5, 48],
  dpad: [-51.5, 26],
  face: [51.5, 26],
  faceGap: 10.4,
  back: [-33, 11],
  start: [33, 11],
  guide: [0, 48],
  guideSize: 3.6,
  trigger: [54, -2.1],
  bumper: [61, 5.6],
};

const NINTENDO: Layout = {
  curves: {
    body: [
      0, 0, 12, 0, 24.01, -0.23, 36, 0.2, 42.49, 0.43, 49.09, 0.88,
      55, 3.6, 59.81, 5.81, 63.86, 9.41, 66.5, 14, 69.81, 19.74, 70.61, 26.45,
      71.5, 33, 72.5, 40.34, 73.67, 47.65, 74.6, 55, 75.44, 61.64, 76.07, 68.31,
      76, 75, 75.95, 80.48, 75.34, 86.15, 72, 90.5, 69.48, 93.79, 65.61, 95.88,
      61.5, 95.5, 57.13, 95.1, 53.65, 92.03, 51, 88.5, 48.05, 84.57, 45.94, 80.02,
      42.5, 76.5, 39.35, 73.27, 35.31, 71.11, 31, 69.8, 21.01, 66.76, 10.41, 68.4,
      0, 68.4,
    ],
    bumper: [
      25, 2, 27.81, 0.98, 30.22, -0.91, 33, -2, 36.16, -3.25, 39.61, -3.41,
      43, -3.2, 47.16, -2.94, 51.29, -2.1, 55, -0.2, 58.28, 1.48, 61.07, 3.93,
      63.6, 6.6, 65.96, 9.09, 68.14, 11.99, 68, 15.4, 67.95, 16.69, 67.54, 17.94,
      66.8, 19,
    ],
    trigger: [
      23, 2, 26.45, 0.61, 28.83, -2.49, 32, -4.4, 35, -6.2, 38.51, -6.84,
      42, -6.9, 46.05, -6.97, 50.12, -6.26, 53.6, -4.2, 56.46, -2.51, 58.71, -0.01,
      61, 2.4, 62.97, 4.48, 65.04, 6.77, 64.8, 9.6, 64.69, 10.84, 64.12, 11.98,
      63.4, 13,
    ],
    seam: [
      70.65, 27.09, 68.75, 34.73, 67.57, 42.56, 65, 50, 61.05, 61.44, 54, 71.5,
      45.29, 79.9,
    ],
  },
  ls: [-40, 28],
  rs: [21, 50],
  dpad: [-21, 50],
  face: [40, 28],
  faceGap: 10,
  back: [-16.5, 15],
  start: [16.5, 15],
  guide: [9.5, 27],
  guideSize: 3.2,
  trigger: [51, -4],
  bumper: [58, 2.6],
};

/// A pad of no known kind gets the Xbox shape, the more common one.
function layoutOf(family: PadFamily): Layout {
  if (family === "playstation") return PLAYSTATION;
  return family === "nintendo" ? NINTENDO : XBOX;
}

const FACES = ["North", "East", "South", "West"];
const WAYS = ["Up", "Right", "Down", "Left"];

const mirrored = ([x, y]: Spot): Spot => [-x, y];

/// The middle of every place on the drawing, so a label can point at it.
/// A stick's directions all point at the stick, the d-pad's at their arm,
/// and `Dpad` and `Face` are the middles of the d-pad and the face buttons.
export function padSpots(family: PadFamily): Record<string, Spot> {
  const l = layoutOf(family);
  const [dx, dy] = l.dpad;
  const [fx, fy] = l.face;
  const arm = 7.6;
  const spots: Record<string, Spot> = {
    LT: mirrored(l.trigger),
    RT: l.trigger,
    LB: mirrored(l.bumper),
    RB: l.bumper,
    Back: l.back,
    Start: l.start,
    Guide: l.guide,
    Dpad: l.dpad,
    Face: l.face,
    LS: l.ls,
    RS: l.rs,
    Up: [dx, dy - arm],
    Down: [dx, dy + arm],
    Left: [dx - arm, dy],
    Right: [dx + arm, dy],
    North: [fx, fy - l.faceGap],
    East: [fx + l.faceGap, fy],
    South: [fx, fy + l.faceGap],
    West: [fx - l.faceGap, fy],
  };
  for (const stick of ["LS", "RS"]) {
    for (const way of ["X+", "X-", "Y+", "Y-"]) spots[`${stick} ${way}`] = spots[stick];
  }
  return spots;
}

/// The part of the drawing an input lights. A stick's four directions are
/// all the stick.
export function partOf(input: string): string {
  if (input.startsWith("LS")) return "LS";
  if (input.startsWith("RS")) return "RS";
  return input;
}

const line = ([x, y, ...rest]: number[]): string => `M${x} ${y}C${rest.join(" ")}`;
const flipped = (half: number[]): number[] => half.map((n, i) => (i % 2 ? n : -n));

/// The whole outline from its right half: down the right side, then back up
/// the left along the same curves.
function whole(half: number[]): string {
  const back: number[] = [];
  for (let i = half.length - 4; i >= 0; i -= 2) back.push(-half[i], half[i + 1]);
  return `${line(half)}H${-half[half.length - 2]}C${back.join(" ")}Z`;
}

const round = (n: number): number => Math.round(n * 100) / 100;

/// A shape with straight sides and every corner rounded off.
function rounded(points: Spot[], radius: number): string {
  const toward = ([x, y]: Spot, [tx, ty]: Spot): string => {
    const k = Math.min(radius / Math.hypot(tx - x, ty - y), 0.5);
    return `${round(x + (tx - x) * k)} ${round(y + (ty - y) * k)}`;
  };
  const corners = points.map((at, i) => {
    const before = points[(i + points.length - 1) % points.length];
    const after = points[(i + 1) % points.length];
    return `${toward(at, before)}Q${round(at[0])} ${round(at[1])} ${toward(at, after)}`;
  });
  return `M${corners.join("L")}Z`;
}

/// Points drawn for the d-pad's upper arm, turned to the arm `quarter` turns
/// clockwise and moved to where the d-pad is.
function turned(points: Spot[], quarter: number, [x, y]: Spot): Spot[] {
  const cos = [1, 0, -1, 0][quarter];
  const sin = [0, 1, 0, -1][quarter];
  return points.map(([px, py]) => [x + px * cos - py * sin, y + px * sin + py * cos]);
}

/// One plus-shaped key. Its arms are drawn over it and only show when lit.
function crossKey(at: Spot): string {
  const w = 3.9;
  const long = 11;
  const arm: Spot[] = [[-w, -w], [-w, -long], [w, -long]];
  const key = rounded(WAYS.flatMap((_, q) => turned(arm, q, at)), 1.1);
  const arms = WAYS.map((way, q) => {
    const lit: Spot[] = [[0, 0], ...arm, [w, -w]];
    return `<path data-part="${way}" class="pad-arm" d="${rounded(turned(lit, q, at), 1.1)}"/>`;
  });
  return `<path class="pad-key pad-dpad" d="${key}"/>${arms.join("")}`;
}

/// Four keys on their own, each coming to a point at the middle.
function fourKeys(at: Spot): string {
  const key: Spot[] = [[0, -2.2], [-4, -6.2], [-4, -12.8], [4, -12.8], [4, -6.2]];
  return WAYS.map((way, q) => `<path data-part="${way}" class="pad-key pad-dpad" d="${rounded(turned(key, q, at), 1.4)}"/>`).join("");
}

function stick(part: string, [x, y]: Spot): string {
  return `
      <circle class="pad-well" cx="${x}" cy="${y}" r="12.4"/>
      <circle data-part="${part}" class="pad-key" cx="${x}" cy="${y}" r="9"/>
      <circle class="pad-ring" cx="${x}" cy="${y}" r="6.4"/>`;
}

const SHAPE: Record<string, (x: number, y: number) => string> = {
  North: (x, y) => `<path d="M${x} ${y - 5.5}L${x + 5.8} ${y + 4.2}H${x - 5.8}Z"/>`,
  East: (x, y) => `<circle cx="${x}" cy="${y}" r="5.2"/>`,
  South: (x, y) => `<path d="M${x - 4.6} ${y - 4.6}L${x + 4.6} ${y + 4.6}M${x + 4.6} ${y - 4.6}L${x - 4.6} ${y + 4.6}"/>`,
  West: (x, y) => `<rect x="${x - 4.6}" y="${y - 4.6}" width="9.2" height="9.2" rx="0.6"/>`,
};

/// What is printed on a face button: a letter, or on a PlayStation pad a
/// shape. A pad of no known kind gets the same diamonds as its labels, which
/// say where the button is rather than guess its name.
function faceMark(family: PadFamily, place: string, x: number, y: number): string {
  if (family === "playstation") {
    return `<g class="pad-glyph" transform="translate(${x} ${y}) scale(.46)">${SHAPE[place](0, 0)}</g>`;
  }
  if (family === "generic") return `<g class="pad-diamond" transform="translate(${x - 3.6} ${y - 3.6}) scale(.45)">${diamond(place)}</g>`;
  return `<text class="pad-face" x="${x}" y="${round(y + 1.95)}">${FAMILY_NAMES[family][place]}</text>`;
}

/// The marks on the two small middle buttons.
function middleMark(family: PadFamily, place: "Back" | "Start", [x, y]: Spot): string {
  const mark = (d: string) => `<path class="pad-mark" transform="translate(${x} ${y})" d="${d}"/>`;
  if (family === "nintendo") return mark(place === "Start" ? "M-1.4 0H1.4M0 -1.4V1.4" : "M-1.4 0H1.4");
  if (family !== "xbox") return "";
  return mark(place === "Start" ? "M-1.4 -1.1H1.4M-1.4 0H1.4M-1.4 1.1H1.4" : "M-1.5 -.4H.5V1.3H-1.5ZM-.5 -1.3H1.5V.4");
}

/// The button that takes a picture sits across from Home. No game hears it,
/// so it is drawn but can't be lit or labelled.
const CAPTURE = '<rect class="pad-key" x="-12.3" y="24.2" width="5.6" height="5.6" rx="1.2"/>';

let drawn = 0;

/// The kind of pad this player has, in the app's colours. Each input carries
/// its place as `data-part`, so a label or a press can light it.
export function padArt(family: PadFamily): string {
  const l = layoutOf(family);
  const { body, bumper, trigger, seam } = l.curves;
  const spots = padSpots(family);
  const sony = family === "playstation";
  // Each drawing gets its own gradient name, so one taken off the page never
  // leaves another without its shading.
  const shade = `pad-shade-${++drawn}`;
  const pair = (left: string, right: string, half: number[], at?: Spot): string => {
    // A pad of no known kind spells its shoulders out, which is too long to fit.
    const name = (part: string) => (family === "generic" ? part : nameOf(family, part));
    const names = at
      ? `<text class="pad-label" x="${-at[0]}" y="${at[1]}">${name(left)}</text><text class="pad-label" x="${at[0]}" y="${at[1]}">${name(right)}</text>`
      : "";
    return `
      <path data-part="${left}" class="pad-key" d="${line(flipped(half))}Z"/>
      <path data-part="${right}" class="pad-key" d="${line(half)}Z"/>${names}`;
  };
  const bumpers = pair("LB", "RB", bumper, l.names?.bumper);
  const middle = (place: "Back" | "Start"): string => {
    const [x, y] = spots[place];
    // A PlayStation pad's slim middle buttons lean with the touchpad's sides.
    return sony
      ? `<rect data-part="${place}" class="pad-key" x="${x - 1.5}" y="${y - 3.4}" width="3" height="6.8" rx="1.5" transform="rotate(${x < 0 ? -5 : 5} ${x} ${y})"/>`
      : `<circle data-part="${place}" class="pad-key" cx="${x}" cy="${y}" r="3.2"/>${middleMark(family, place, [x, y])}`;
  };
  return `
    <svg class="pad-art" viewBox="${PAD_BOX.x} ${PAD_BOX.y} ${PAD_BOX.width} ${PAD_BOX.height}" aria-hidden="true">
      <defs>
        <linearGradient id="${shade}" x1="0" y1="0" x2="0" y2="1">
          <stop offset="0" class="pad-shade-top"/>
          <stop offset="1" class="pad-shade-foot"/>
        </linearGradient>
      </defs>
      ${pair("LT", "RT", trigger, l.names?.trigger)}
      ${l === XBOX ? "" : bumpers}
      <path class="pad-body" fill="url(#${shade})" d="${whole(body)}"/>
      <path class="pad-seam" d="${line(seam)}${line(flipped(seam))}"/>
      ${l === XBOX ? bumpers : ""}
      ${sony ? `<path class="pad-plate" d="M-28.4 .7L-26.8 26.4Q-26.5 30.6 -22.3 30.9Q0 32 22.3 30.9Q26.5 30.6 26.8 26.4L28.4 .7"/>` : ""}
      <circle data-part="Guide" class="pad-key" cx="${l.guide[0]}" cy="${l.guide[1]}" r="${l.guideSize}"/>
      ${family === "nintendo" ? CAPTURE : ""}
      ${middle("Back")}
      ${middle("Start")}
      ${stick("LS", l.ls)}
      ${stick("RS", l.rs)}
      ${family === "xbox" ? `<circle class="pad-well" cx="${l.dpad[0]}" cy="${l.dpad[1]}" r="13"/>` : ""}
      ${sony ? fourKeys(l.dpad) : crossKey(l.dpad)}
      ${FACES.map((place) => {
        const [x, y] = spots[place];
        return `<circle data-part="${place}" class="pad-key" cx="${round(x)}" cy="${round(y)}" r="5.3"/>${faceMark(family, place, round(x), round(y))}`;
      }).join("")}
    </svg>`;
}

const MENU_ICON =
  '<svg viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round"><path d="M3.5 4.5h9M3.5 8h9M3.5 11.5h9"/></svg>';
const VIEW_ICON =
  '<svg viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.4"><rect x="2.5" y="5.5" width="7.5" height="6" rx="1"/><path d="M6 3.5h6.5a1 1 0 0 1 1 1V9"/></svg>';
const DPAD =
  '<svg viewBox="0 0 16 16"><path d="M6 2.5h4v3.5h3.5v4H10v3.5H6V10H2.5V6H6z" fill="none" stroke="currentColor" stroke-width="1.3" stroke-linejoin="round"/></svg>';
const ARROW: Record<string, string> = { Up: "M8 4l4 6H4z", Down: "M8 12l4-6H4z", Left: "M4 8l6-4v8z", Right: "M12 8L6 4v8z" };
const WAY: Record<string, string> = { "Y+": "Up", "Y-": "Down", "X-": "Left", "X+": "Right" };

/// The four face buttons as a diamond with one filled in, for a pad whose
/// markings Omoio doesn't know.
function diamond(place: string): string {
  const spots: [string, number, number][] = [
    ["North", 8, 3.2],
    ["East", 12.8, 8],
    ["South", 8, 12.8],
    ["West", 3.2, 8],
  ];
  return spots
    .map(([at, x, y]) =>
      at === place
        ? `<circle cx="${x}" cy="${y}" r="2.4" fill="currentColor"/>`
        : `<circle cx="${x}" cy="${y}" r="2" fill="none" stroke="currentColor" stroke-width="1.1"/>`
    )
    .join("");
}

/// What goes on a key standing for one input of the pad in hand: what is
/// printed on the button, its shape on a PlayStation pad, an arrow for a
/// direction, or a cross for the whole d-pad (`Dpad`).
export function capFace(pad: PadFamily, input: string): string {
  const family = shownFamily(pad);
  if (family === "xbox" && input === "Start") return MENU_ICON;
  if (family === "xbox" && input === "Back") return VIEW_ICON;
  if (family === "nintendo" && input === "Start") return "+";
  if (family === "nintendo" && input === "Back") return "−";
  if (family === "playstation" && SHAPE[input]) {
    return `<svg viewBox="0 0 16 16" class="cap-shape">${SHAPE[input](8, 8.4)}</svg>`;
  }
  if (family === "generic" && SHAPE[input]) return `<svg viewBox="0 0 16 16">${diamond(input)}</svg>`;
  // Spelled out, a pad of no known kind's shoulders are too long for a key.
  if (family === "generic" && ["LB", "RB", "LT", "RT"].includes(input)) return input;
  if (input === "Dpad") return DPAD;
  if (ARROW[input]) return `<svg viewBox="0 0 16 16"><path d="${ARROW[input]}" fill="currentColor"/></svg>`;
  const [stickName, way] = input.split(" ");
  if (way && WAY[way]) {
    const press = nameOf(family, stickName);
    const short = press.length <= 3 ? press : stickName;
    return `${short}<svg viewBox="0 0 16 16"><path d="${ARROW[WAY[way]]}" fill="currentColor"/></svg>`;
  }
  if (input === "LS" || input === "RS") {
    const press = nameOf(family, input);
    return press.length <= 3 ? press : input;
  }
  return nameOf(family, input);
}
