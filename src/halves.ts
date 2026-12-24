/// Which swapper halves on the portal belong together, and who makes way for
/// a Skylander that comes back. The portal itself only knows slots.

export type Half = "top" | "bottom";

export interface OnSlot {
  slot: number;
  half: Half | null;
  /// The figure's file, when Omoio put it there.
  file?: string;
}

/// The Skylanders in `on`, each by its slots: one, or a swapper's top and
/// bottom. Halves put on as one (`mates`, the newest first) stand together,
/// so one whose partner came off doesn't take another player's. The rest go
/// by slot.
export function pairHalves(on: OnSlot[], mates: string[][]): number[][] {
  const tops = on.filter(({ half }) => half === "top");
  let bottoms = on.filter(({ half }) => half === "bottom");
  const under = new Map<number, number>();
  const pair = (top: OnSlot | undefined, bottom: OnSlot | undefined) => {
    if (!top || !bottom || under.has(top.slot)) return;
    under.set(top.slot, bottom.slot);
    bottoms = bottoms.filter((each) => each !== bottom);
  };
  for (const files of mates) {
    const isMate = ({ file }: OnSlot) => file !== undefined && files.includes(file);
    pair(tops.find(isMate), bottoms.find(isMate));
  }
  for (const top of tops) pair(top, bottoms[0]);
  const whole = on.filter(({ half }) => half !== "bottom").map(({ slot }) => (under.has(slot) ? [slot, under.get(slot)!] : [slot]));
  return [...whole, ...bottoms.map(({ slot }) => [slot])];
}

/// Which of the Skylanders in `on` one that comes back could take the place
/// of. Never one it stood beside, such as another player's, and none at all
/// for a swapper's `half` when the other half stands there alone.
export function couldMakeWay(on: number[][], half: Half | null, halfIn: (slot: number) => Half | null, stoodBeside: (slot: number) => boolean): number[][] {
  const waits = ([slot, other]: number[]) => other === undefined && halfIn(slot) !== null && halfIn(slot) !== half;
  if (half && on.some(waits)) return [];
  return on.filter((slots) => !slots.some(stoodBeside));
}
