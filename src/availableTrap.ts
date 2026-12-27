import type { FigureElement, FigureKind } from "./api";

/// Which Trap Team trap to put on for a villain, so nobody has to go looking
/// for one. Any trap of a villain's element holds it, and the shape is looks
/// only; Kaos goes in his own and in no other (Skylanders Character List's
/// "Traps" and Outcyders' guide to the traps, read 27 December 2026).

interface Trap {
  id: number | null;
  variant: number | null;
  element: FigureElement | null;
  kind: FigureKind | null;
}

/// The villain, with `null` for Kaos's element.
interface Holds {
  id: number;
  element: FigureElement | null;
}

/// The six villains sold inside a trap, each as its variant form, and that
/// trap: Coleka's list of the traps with shop listings for each. The variant
/// belongs to the one toy, so a trap made new catches the ordinary villain.
/// Broccoli Guy's is put together from two sources, the seller's "Life Toucan"
/// and the lists that call that one Oak Eagle.
const SOLD_IN: Record<number, [id: number, variant: number]> = {
  1013: [217, 0x3005], // Shield Shredder, Emerald Energy
  1016: [211, 0x3002], // Brawl and Chain, Wet Walter
  1021: [214, 0x3016], // Shrednaught, Makers Mana
  1023: [217, 0x3003], // Broccoli Guy, Oak Eagle
  1025: [219, 0x3015], // Lob Goblin, Shining Ship
  1032: [216, 0x3012], // Tussle Sprout, Spinning Sandstorm
};

/// The trap made for any other villain of an element: an ordinary one that
/// Cemu's list, Dolphin's and Texthead1's all give the same number.
const PLAIN: Partial<Record<FigureElement, number>> = {
  magic: 0x300b, // Axe of Illusion
  water: 0x3001, // Tidal Tiki
  air: 0x3003, // Breezy Bird
  undead: 0x3004, // Spirit Sphere
  tech: 0x3009, // Factory Flower
  fire: 0x3005, // Eternal Flame
  earth: 0x3003, // Rock Hawk
  life: 0x300a, // Weed Whacker
  dark: 0x3014, // Shadow Spider
  light: 0x300f, // Heavenly Hawk
  kaos: 0x301e, // Kaos Trap
};

/// "Instant" traps in Texthead1's list. What they do in the game isn't known.
const UNKNOWN_USE = [
  [211, 0x3004],
  [217, 0x3002],
];

const is = (trap: Trap, [id, variant]: number[]) => trap.id === id && trap.variant === variant;

/// Whether a figure is a trap that can hold `villain`.
export function fits(villain: Holds, trap: Trap): boolean {
  return trap.kind === "trap" && trap.element === (villain.element ?? "kaos");
}

/// Whether it is the trap the villain was sold in.
export function soldIn(villain: Holds, trap: Trap): boolean {
  const own = SOLD_IN[villain.id];
  return own !== undefined && is(trap, own);
}

/// The trap for `villain`: an empty one of the player's own, the one it was
/// sold in first and the ones other villains were sold in last, or else what
/// to make a new one from. `null` when there is none of either. One that
/// isn't known to be empty is never picked.
export function availableTrap<S extends Trap & { empty: boolean }, O extends Trap>(villain: Holds, saved: S[], offers: O[]): { saved: S } | { offer: O } | null {
  const can = (trap: Trap) => fits(villain, trap) && !UNKNOWN_USE.some((each) => is(trap, each));
  const anothers = (trap: Trap) => Object.values(SOLD_IN).some((own) => is(trap, own)) && !soldIn(villain, trap);
  const empty = saved.filter((trap) => trap.empty && can(trap));
  const own = empty.find((trap) => soldIn(villain, trap)) ?? empty.find((trap) => !anothers(trap)) ?? empty[0];
  if (own) return { saved: own };
  const makes = offers.filter(can);
  const plain = PLAIN[villain.element ?? "kaos"];
  const offer = makes.find((trap) => soldIn(villain, trap)) ?? makes.find((trap) => trap.variant === plain) ?? makes.find((trap) => !anothers(trap)) ?? makes[0];
  return offer ? { offer } : null;
}
