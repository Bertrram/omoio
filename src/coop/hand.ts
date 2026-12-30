/// The player's pad between Omoio, which reads it, and the host, who gets it.
/// Its 16 bytes are laid out in src-tauri/src/core/coop/pad.rs.

/// Bytes of the packet.
const FLAGS = 1;
const BUTTONS = 6;
const STICKS = 8;
const TRIGGERS = 12;

/// Omoio says how the pad is at least every tenth of a second. Silent for
/// this long, it has stopped reading it.
const SILENT = 300;

/// How far a stick goes before it moves through the card.
const FAR = 64;

/// The places the card listens to, by the button's bit.
const PLACES: Record<number, string> = { 4: "Up", 5: "Right", 6: "Down", 7: "Left", 10: "LB", 11: "RB", 13: "East", 14: "South" };
/// The bits of the triggers, which also have a byte each.
const TRIGGER_BITS = [8, 9];

export class Hand {
  private now = rest();
  private at = -Infinity;
  private kept = false;
  /// Held through the end of a quiet spell, so for nobody until let go.
  private withheld = 0;

  /// How the pad is, as Omoio read it at `at`. False when it is no pad.
  hear(bytes: number[], at: number): boolean {
    if (bytes.length !== 16 || bytes[0] !== 1) return false;
    this.now = Uint8Array.from(bytes);
    this.at = at;
    return true;
  }

  /// Keeps the pad from the host while `on`, for a menu or another window.
  quiet(on: boolean) {
    if (this.kept && !on) this.withheld = this.buttons();
    this.kept = on;
  }

  /// What the host gets, but for the packet's number.
  out(at: number): Uint8Array {
    this.withheld &= this.buttons();
    if (this.kept || at - this.at > SILENT) return rest();
    const bytes = this.now.slice();
    bytes[BUTTONS] &= ~this.withheld;
    bytes[BUTTONS + 1] &= ~(this.withheld >> 8);
    TRIGGER_BITS.forEach((bit, side) => {
      if (this.withheld & (1 << bit)) bytes[TRIGGERS + side] = 0;
    });
    return bytes;
  }

  /// The places held down, for the card.
  held(at: number): Set<string> {
    const held = new Set<string>();
    if (at - this.at > SILENT) return held;
    for (const [bit, place] of Object.entries(PLACES)) if (this.buttons() & (1 << Number(bit))) held.add(place);
    const up = this.now[STICKS + 1] - 128;
    if (up > FAR) held.add("Up");
    if (up < -FAR) held.add("Down");
    const right = this.now[STICKS] - 128;
    if (right > FAR) held.add("Right");
    if (right < -FAR) held.add("Left");
    return held;
  }

  private buttons(): number {
    return this.now[BUTTONS] | (this.now[BUTTONS + 1] << 8);
  }
}

function rest(): Uint8Array {
  const bytes = new Uint8Array(16);
  bytes[0] = 1;
  bytes[FLAGS] = 1;
  bytes.fill(128, STICKS, STICKS + 4);
  return bytes;
}
