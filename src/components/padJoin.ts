/// Who joins by pressing a button: the first pad pressed, then the next.
/// Apart from the page and importing nothing, so scripts/pad-join.mjs can
/// try it.

/// What is held on a pad plugged in, by SDL name.
export interface Held {
  device: string;
  held: string[];
}

/// With DS4Windows or Steam open, one controller can be listed as two that
/// both answer the same press. Presses this close together are taken for one
/// hand's. The time is Omoio's own choice, a little over two looks at the pads.
export const TOGETHER_MS = 150;

/// A stick pushed is not a press, so a pad resting off centre never joins.
export function isPress(input: string): boolean {
  return !/^(LS|RS) [XY][+-]$/.test(input);
}

export class PadJoin {
  /// What each pad held at the last look. A pad seen for the first time
  /// holds only what was down before anyone was asked.
  private before = new Map<string, string[]>();
  private joined = new Set<string>();
  /// When a pad that is in last had a button down.
  private inUse = -Infinity;
  /// Pads pressed and not in yet, and when the first of them was.
  private asking: { since: number; devices: Set<string> } | null = null;

  /// Takes one look at every pad plugged in, listed the way Omoio seats
  /// them, and gives the one that joins now. It comes a moment after its
  /// press, once it is clear which pads answered that press. A press that
  /// comes while a pad that is in is held is that pad's, heard twice.
  look(pads: Held[], now: number): string | null {
    const last = this.before;
    this.before = new Map();
    for (const { device, held } of pads) {
      const down = held.filter(isPress);
      this.before.set(device, down);
      if (this.joined.has(device)) {
        if (down.length > 0) this.inUse = now;
        continue;
      }
      const was = last.get(device);
      if (!was || down.every((input) => was.includes(input))) continue;
      this.asking ??= { since: now, devices: new Set() };
      this.asking.devices.add(device);
    }
    if (!this.asking) return null;
    if (now - this.inUse < TOGETHER_MS) {
      this.asking = null;
      return null;
    }
    if (now - this.asking.since < TOGETHER_MS) return null;
    const { devices } = this.asking;
    this.asking = null;
    const first = pads.find((pad) => devices.has(pad.device))?.device ?? null;
    if (first) this.joined.add(first);
    return first;
  }

  /// `device` didn't get its place, so its next press asks again.
  leave(device: string): void {
    this.joined.delete(device);
  }

  /// Nobody is in, and what is down now has to be let go before it counts.
  startOver(): void {
    this.before.clear();
    this.joined.clear();
    this.inUse = -Infinity;
    this.asking = null;
  }
}
